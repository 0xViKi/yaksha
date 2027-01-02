//! The program that a browser starts for Yaksha's extension. It passes messages between the two,
//! tells when the app goes or comes, and starts the app when asked. It decides and keeps nothing.
//!
//! Its output belongs to the browser, so nothing else may be printed there. Unaudited: test data
//! only.
#![forbid(unsafe_code)]

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{self, Command, Stdio};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use serde_json::to_vec;
use yaksha_browser::{
    Answer, Ask, Event, Refusal, Reply, Roots, Stream, Whereabouts, connect, parse_request,
    read_frame, read_question, write_frame,
};

/// Between two tries to reach the app.
const PAUSE: Duration = Duration::from_millis(500);

/// The app, while it runs.
type App = Arc<Mutex<Option<Arc<Stream>>>>;

fn main() {
    let Some(roots) = Roots::here() else {
        eprintln!("Yaksha's bridge can't find your home folder.");
        process::exit(1);
    };
    let folder = roots.app_data();
    let app = App::default();
    thread::spawn({
        let (folder, app) = (folder.clone(), Arc::clone(&app));
        move || listen_to_app(&folder, &app)
    });
    listen_to_browser(&folder, &app);
}

/// Passes on what the app says, and connects again whenever it comes back.
fn listen_to_app(folder: &Path, app: &App) {
    let mut told = false;
    loop {
        if let Ok(stream) = connect(folder) {
            let stream = Arc::new(stream);
            set(app, Some(Arc::clone(&stream)));
            tell(&Event::App { running: true });
            while let Ok(Some(message)) = read_frame(&mut &*stream) {
                to_browser(&message);
            }
            set(app, None);
            told = false;
        }
        if !told {
            tell(&Event::App { running: false });
            told = true;
        }
        thread::sleep(PAUSE);
    }
}

/// Returns when the browser is done, which ends the program.
fn listen_to_browser(folder: &Path, app: &App) {
    let mut browser = io::stdin().lock();
    while let Ok(Some(message)) = read_question(&mut browser) {
        let running = app.lock().unwrap_or_else(PoisonError::into_inner).clone();
        if running.is_some_and(|app| write_frame(&mut &*app, &message).is_ok()) {
            continue;
        }
        let answer = match parse_request(&message) {
            Ok(request) if matches!(request.ask, Ask::Open {}) => match start(folder) {
                Ok(()) => Answer::Reply { id: request.id, reply: Reply::Done {} },
                Err(_) => off(request.id, "Yaksha couldn't be started. Open it yourself."),
            },
            Ok(request) => off(request.id, "Yaksha isn't running."),
            Err(Some(answer)) => answer,
            Err(None) => continue,
        };
        if let Ok(answer) = to_vec(&answer) {
            to_browser(&answer);
        }
    }
}

fn off(id: u32, message: &str) -> Answer {
    Answer::error(id, Refusal::Off, message)
}

fn set(app: &App, stream: Option<Arc<Stream>>) {
    *app.lock().unwrap_or_else(PoisonError::into_inner) = stream;
}

fn tell(event: &Event) {
    if let Ok(event) = to_vec(event) {
        to_browser(&event);
    }
}

/// Without a browser to talk to there is nothing left to do.
fn to_browser(message: &[u8]) {
    let mut browser = io::stdout().lock();
    if write_frame(&mut browser, message).and_then(|()| browser.flush()).is_err() {
        process::exit(0);
    }
}

/// Starts the app so that it stays when the browser ends.
fn start(folder: &Path) -> io::Result<()> {
    let app: PathBuf = Whereabouts::read(folder)?.app;
    let mut child = spawn(&app)?;
    // Somebody has to take note when it ends.
    thread::spawn(move || child.wait());
    Ok(())
}

fn command(app: &Path) -> Command {
    let mut command = Command::new(app);
    command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    command
}

#[cfg(unix)]
fn spawn(app: &Path) -> io::Result<process::Child> {
    use std::os::unix::process::CommandExt;
    command(app).process_group(0).spawn()
}

#[cfg(windows)]
fn spawn(app: &Path) -> io::Result<process::Child> {
    use std::os::windows::process::CommandExt;
    /// Firefox ends every program in its job together with the bridge.
    const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x0100_0000;
    // Not every job lets a program go. Then it is better started than not.
    command(app).creation_flags(CREATE_BREAKAWAY_FROM_JOB).spawn().or_else(|_| command(app).spawn())
}
