//! Connections from browsers, through the bridge. What they get is decided in `yaksha-app`.

use std::collections::BTreeMap;
use std::env::{self, consts::EXE_SUFFIX};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use yaksha_app::{AppError, BrowsersView, Code, Connection, LockReason, Outcome};
use yaksha_browser::{
    Answer, Ask, Hosts, LIMIT, Listener, Refusal, Reply, Roots, Stream, listen, parse_request,
    read_question, write_frame,
};
use zeroize::Zeroizing;

use crate::{Yaksha, unix_time, window};

/// Each browser profile has one. More would be a mistake or an attack.
const MOST_CONNECTIONS: usize = 32;
/// Messages that may wait for a slow browser.
const WAITING: usize = 64;

type Message = Zeroizing<Vec<u8>>;

pub struct Browsers {
    /// `None` if this computer does not say where the user's folders are.
    hosts: Option<Hosts>,
    /// The app's private folder, which the bridge knows too.
    folder: PathBuf,
    listening: Mutex<bool>,
    senders: Mutex<BTreeMap<Connection, SyncSender<Message>>>,
    /// What the page knows.
    shown: Mutex<String>,
}

impl Browsers {
    pub fn new(folder: PathBuf) -> Self {
        Self {
            hosts: Roots::here().map(|roots| Hosts { roots, folder: folder.clone() }),
            folder,
            listening: Mutex::default(),
            senders: Mutex::default(),
            shown: Mutex::default(),
        }
    }

    fn senders(&self) -> MutexGuard<'_, BTreeMap<Connection, SyncSender<Message>>> {
        self.senders.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The bridge beside the app. An AppImage is somewhere else with each start, so there it is
    /// copied to a place that stays.
    fn bridge(&self) -> io::Result<PathBuf> {
        let name = format!("yaksha-bridge{EXE_SUFFIX}");
        let bridge = env::current_exe()?.with_file_name(&name);
        if env::var_os("APPIMAGE").is_none() {
            return if bridge.is_file() { Ok(bridge) } else { Err(io::ErrorKind::NotFound.into()) };
        }
        let (copy, new) = (self.folder.join(&name), self.folder.join(format!("{name}.new")));
        // In one step, because a browser may be using the old one.
        std::fs::copy(bridge, &new)?;
        std::fs::rename(new, &copy)?;
        Ok(copy)
    }
}

/// Tells the browsers that are on where the bridge is, and waits for them. Called at the start,
/// because the app may have moved, and with every change.
pub fn refresh(handle: &AppHandle) -> Result<(), AppError> {
    let browsers = handle.state::<Browsers>();
    let on = handle.state::<Yaksha>().app().browsers_on().clone();
    let set = || {
        let hosts = browsers.hosts.as_ref().ok_or(io::ErrorKind::NotFound)?;
        if on.is_empty() {
            return hosts.set(&on, Path::new(""));
        }
        hosts.set(&on, &browsers.bridge()?)?;
        let mut listening = browsers.listening.lock().unwrap_or_else(PoisonError::into_inner);
        if !*listening {
            let app = env::var_os("APPIMAGE").map_or_else(env::current_exe, |path| Ok(path.into()));
            let listener = listen(&browsers.folder, &app?)?;
            *listening = true;
            let handle = handle.clone();
            thread::spawn(move || accept(&handle, &listener));
        }
        Ok(())
    };
    set().map_err(|_| {
        AppError::new(Code::Other, "Yaksha couldn't set up the connection to your browsers.")
    })
}

fn accept(handle: &AppHandle, listener: &Listener) {
    loop {
        let Ok(stream) = listener.accept() else {
            thread::sleep(Duration::from_secs(1));
            continue;
        };
        let full = handle.state::<Browsers>().senders().len() >= MOST_CONNECTIONS;
        if full || handle.state::<Yaksha>().app().browsers_on().is_empty() {
            continue;
        }
        let handle = handle.clone();
        thread::spawn(move || serve(&handle, Arc::new(stream)));
    }
}

/// Runs until the browser is gone. Another thread writes, so that a browser that does not read
/// holds up nothing else.
fn serve(handle: &AppHandle, stream: Arc<Stream>) {
    let (sender, messages) = sync_channel(WAITING);
    let writer = Arc::clone(&stream);
    thread::spawn(move || write(&writer, &messages));
    let connection = handle.state::<Yaksha>().app().browser_connected();
    handle.state::<Browsers>().senders().insert(connection, sender.clone());
    while let Ok(Some(message)) = read_question(&mut &*stream) {
        let (answer, close) = match parse_request(&message) {
            Ok(request) => {
                let saves = matches!(request.ask, Ask::Save { .. } | Ask::AddKey { .. });
                let (id, outcome) = (request.id, {
                    let yaksha = handle.state::<Yaksha>();
                    let mut app = yaksha.app();
                    app.browser_ask(connection, request.ask, unix_time())
                });
                let close = matches!(outcome, Outcome::Close(_));
                if saves && matches!(outcome, Outcome::Reply(_)) {
                    let _ = handle.emit("items", ());
                }
                (carry_out(handle, id, outcome), close)
            }
            Err(Some(answer)) => (answer, false),
            Err(None) => break,
        };
        if sender.send(frame(&answer)).is_err() || close {
            break;
        }
        tell(handle);
    }
    handle.state::<Browsers>().senders().remove(&connection);
    handle.state::<Yaksha>().app().browser_gone(connection);
    tell(handle);
}

fn write(stream: &Stream, messages: &Receiver<Message>) {
    while let Ok(message) = messages.recv() {
        let mut stream = stream;
        if write_frame(&mut stream, &message).is_err() {
            return;
        }
    }
}

fn carry_out(handle: &AppHandle, id: u32, outcome: Outcome) -> Answer {
    let reply = match outcome {
        Outcome::Reply(reply) => reply,
        Outcome::Refuse(error) | Outcome::Close(error) => return Answer::Error { id, error },
        Outcome::Show(reply) => {
            crate::show(handle);
            reply
        }
        Outcome::Generator(reply) => {
            let preferences = handle.state::<Yaksha>().app().preferences().clone();
            if window::open_generator(handle, &preferences).is_err() {
                return Answer::error(id, Refusal::Failed, "Yaksha couldn't open its generator.");
            }
            reply
        }
        Outcome::Lock => {
            crate::lock(handle, LockReason::User);
            Reply::Done {}
        }
        Outcome::Copy(text) => match handle.state::<Yaksha>().copy(text) {
            Ok(clears_in) => Reply::Copied { clears_in },
            Err(error) => return Answer::error(id, Refusal::Failed, &error.message),
        },
    };
    let answer = Answer::Reply { id, reply };
    if frame(&answer).len() > LIMIT {
        return Answer::error(id, Refusal::Failed, "This is too long for a browser.");
    }
    answer
}

fn frame(message: &impl Serialize) -> Message {
    // With room for all of it, so that no part of a password stays behind in freed memory.
    let mut bytes = Zeroizing::new(Vec::with_capacity(LIMIT));
    let _ = serde_json::to_writer(&mut *bytes, message);
    bytes
}

/// Tells them, and has the page load its items again.
pub fn saved(handle: &AppHandle) {
    let _ = handle.emit("items", ());
    tell(handle);
}

/// Tells the browsers and the page what changed.
pub fn tell(handle: &AppHandle) {
    let (yaksha, browsers) = (handle.state::<Yaksha>(), handle.state::<Browsers>());
    let (generator, news, shown) = {
        let mut app = yaksha.app();
        let news = app.browser_news(unix_time());
        (
            app.generator_wanted(),
            news,
            serde_json::to_string(&(
                app.status().pairing,
                app.status().wish,
                app.browsers(&[]).ok(),
            )),
        )
    };
    if !generator {
        window::close_generator(handle);
    }
    for (connection, event) in news {
        let senders = browsers.senders();
        if let Some(sender) = senders.get(&connection) {
            // A browser that reads nothing at all misses it.
            let _ = sender.try_send(frame(&event));
        }
    }
    let shown = shown.unwrap_or_default();
    let mut known = browsers.shown.lock().unwrap_or_else(PoisonError::into_inner);
    if *known != shown {
        *known = shown;
        let _ = handle.emit("browsers", ());
    }
}

/// For the page.
pub fn view(handle: &AppHandle) -> Result<BrowsersView, AppError> {
    let hosts = handle.state::<Browsers>();
    let found = hosts.hosts.as_ref().map(Hosts::found).unwrap_or_default();
    handle.state::<Yaksha>().app().browsers(&found)
}
