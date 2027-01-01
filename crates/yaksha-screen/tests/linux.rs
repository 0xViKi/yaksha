//! Runs on a private D-Bus. Without one, as on Windows and macOS, there is nothing to test.
#![cfg(target_os = "linux")]

use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use yaksha_screen::{Event, watch};
use zbus::{block_on, connection};

struct Bus(Child);

impl Drop for Bus {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

const ADDRESS: &str = "DBUS_SESSION_BUS_ADDRESS";

/// The address is read from the environment, which a program should not change while it runs.
/// So this test starts itself again with the right one.
#[test]
fn a_locked_screen_is_noticed() {
    if std::env::var("YAKSHA_PRIVATE_BUS").is_ok() {
        return notices_the_signal();
    }
    let started = Command::new("dbus-daemon")
        .args(["--session", "--nofork", "--print-address"])
        .stdout(Stdio::piped())
        .spawn();
    let Ok(child) = started else {
        eprintln!("skipped: dbus-daemon is not installed");
        return;
    };
    let mut bus = Bus(child);
    let mut address = String::new();
    BufReader::new(bus.0.stdout.take().unwrap()).read_line(&mut address).unwrap();
    let status = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "a_locked_screen_is_noticed"])
        .env("YAKSHA_PRIVATE_BUS", "1")
        .env(ADDRESS, address.trim())
        .status()
        .unwrap();
    assert!(status.success());
}

fn notices_the_signal() {
    let (sender, events) = mpsc::channel();
    watch(move |event| sender.send(event).unwrap());
    let address = std::env::var(ADDRESS).unwrap();
    let saver = block_on(connection::Builder::address(address.as_str()).build()).unwrap();
    let say = |active: bool| {
        let name = "org.gnome.ScreenSaver";
        let path = "/org/gnome/ScreenSaver";
        let signal = saver.emit_signal(None::<&str>, path, name, "ActiveChanged", &(active,));
        block_on(signal).unwrap();
    };
    // Repeated, because the watcher needs a moment to start.
    let noticed = (0..50).any(|_| {
        say(false);
        say(true);
        events.recv_timeout(Duration::from_millis(200)) == Ok(Event::ScreenLocked)
    });
    assert!(noticed);

    while events.recv_timeout(Duration::from_millis(300)).is_ok() {}
    say(false);
    assert!(events.recv_timeout(Duration::from_millis(500)).is_err(), "unlocking is not locking");
}
