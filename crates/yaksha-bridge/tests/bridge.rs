//! The real program, between a pretend browser and a pretend app.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tempfile::TempDir;
use yaksha_browser::{LIMIT, Roots, Stream, listen, read_frame, write_frame};

const WAIT: Duration = Duration::from_secs(20);

struct Browser {
    bridge: Child,
    input: Option<ChildStdin>,
    output: Receiver<Value>,
}

impl Browser {
    fn start(home: &Path) -> Self {
        let mut bridge = Command::new(env!("CARGO_BIN_EXE_yaksha-bridge"))
            .arg("chrome-extension://cgjiogipppbonampglbpaamgpllipfgd/")
            .env("HOME", home)
            .env("XDG_DATA_HOME", home.join("data"))
            .env("APPDATA", home.join("data"))
            .env("LOCALAPPDATA", home.join("config"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut stdout = bridge.stdout.take().unwrap();
        let (to, output) = channel();
        thread::spawn(move || {
            while let Ok(Some(message)) = read_frame(&mut stdout) {
                let _ = to.send(serde_json::from_slice(&message).unwrap());
            }
        });
        Self { input: bridge.stdin.take(), bridge, output }
    }

    fn send(&mut self, message: &[u8]) {
        write_frame(self.input.as_mut().unwrap(), message).unwrap();
    }

    fn ask(&mut self, ask: Value) {
        self.send(json!({"id": 1, "ask": ask}).to_string().as_bytes());
    }

    fn hear(&self) -> Value {
        self.output.recv_timeout(WAIT).unwrap()
    }

    fn ends(mut self) {
        let started = Instant::now();
        while self.bridge.try_wait().unwrap().is_none() {
            assert!(started.elapsed() < WAIT, "the bridge stays");
            thread::sleep(Duration::from_millis(20));
        }
    }
}

impl Drop for Browser {
    fn drop(&mut self) {
        let _ = self.bridge.kill();
        let _ = self.bridge.wait();
    }
}

/// Short, because the path of a socket has a limit, which macOS' usual folder would pass.
fn home_folder() -> TempDir {
    let folder = if cfg!(windows) { std::env::temp_dir() } else { "/tmp".into() };
    tempfile::Builder::new().prefix("y").tempdir_in(folder).unwrap()
}

/// The app's folder, as the bridge finds it below this home.
fn app_folder(home: &Path) -> PathBuf {
    let data = if cfg!(target_os = "macos") {
        home.join("Library/Application Support")
    } else {
        home.join("data")
    };
    let roots = Roots { home: home.into(), config: PathBuf::new(), data, registry: String::new() };
    std::fs::create_dir_all(roots.app_data()).unwrap();
    roots.app_data()
}

fn hear(app: &Stream) -> Value {
    let mut app = app;
    serde_json::from_slice(&read_frame(&mut app).unwrap().unwrap()).unwrap()
}

#[test]
fn messages_pass_while_the_app_comes_and_goes() {
    let home = home_folder();
    let folder = app_folder(home.path());
    let mut browser = Browser::start(home.path());
    assert_eq!(browser.hear(), json!({"event": "app", "running": false}));
    browser.ask(json!({"type": "lock"}));
    assert_eq!(browser.hear()["error"]["error"]["code"], "off");

    for _ in 0..2 {
        let listener = listen(&folder, Path::new("yaksha")).unwrap();
        let app = listener.accept().unwrap();
        assert_eq!(browser.hear(), json!({"event": "app", "running": true}));
        // Passed on as it is, also if the bridge doesn't know it.
        browser.ask(json!({"type": "from a newer version"}));
        assert_eq!(hear(&app)["ask"]["type"], "from a newer version");
        let large = json!({"text": "x".repeat(LIMIT - 100)});
        write_frame(&mut &app, large.to_string().as_bytes()).unwrap();
        assert_eq!(browser.hear(), large);
        drop((app, listener));
        assert_eq!(browser.hear(), json!({"event": "app", "running": false}));
    }
}

#[test]
fn it_ends_with_the_browser() {
    let home = home_folder();
    let folder = app_folder(home.path());
    let listener = listen(&folder, Path::new("yaksha")).unwrap();
    let mut browser = Browser::start(home.path());
    let app = listener.accept().unwrap();
    drop(browser.input.take());
    browser.ends();
    match read_frame(&mut &app) {
        Ok(None) => {}
        Err(error) => assert_ne!(error.kind(), ErrorKind::InvalidData),
        Ok(Some(_)) => panic!("the bridge said something by itself"),
    }
}

#[test]
fn wrong_messages() {
    let home = home_folder();
    app_folder(home.path());
    let mut browser = Browser::start(home.path());
    browser.hear();
    browser.send(b"not a message");
    browser.ask(json!({"type": "list"}));
    assert_eq!(browser.hear()["error"]["error"]["code"], "invalid");
    // It can't know where the next message begins, so it gives up.
    use std::io::Write;
    browser.input.as_mut().unwrap().write_all(&u32::MAX.to_le_bytes()).unwrap();
    browser.ends();
}

#[test]
fn it_starts_the_app() {
    let home = home_folder();
    let folder = app_folder(home.path());
    let mut browser = Browser::start(home.path());
    browser.hear();
    browser.ask(json!({"type": "open"}));
    assert_eq!(browser.hear()["error"]["error"]["code"], "off", "it never ran here");

    // Any program will do, as long as it ends by itself.
    drop(listen(&folder, Path::new(env!("CARGO_BIN_EXE_yaksha-bridge"))).unwrap());
    browser.ask(json!({"type": "open"}));
    assert_eq!(browser.hear()["reply"]["reply"]["type"], "done");
}
