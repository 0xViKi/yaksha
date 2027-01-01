//! Linux desktops announce sleep and screen locks on D-Bus.

use std::sync::Arc;
use std::thread;

use futures_util::StreamExt;
use zbus::{
    Connection, MatchRule, MessageStream, OwnedFd, OwnedObjectPath, Proxy, Result, block_on,
};

use crate::Event;

/// The screen savers of GNOME, KDE and others, Cinnamon and MATE. Each says when it starts.
const SCREEN_SAVERS: [&str; 4] = [
    "org.gnome.ScreenSaver",
    "org.freedesktop.ScreenSaver",
    "org.cinnamon.ScreenSaver",
    "org.mate.ScreenSaver",
];

/// A desktop without one of these services still locks the vault by the timer and the clock.
pub(crate) fn watch<F: Fn(Event) + Send + Sync + 'static>(on_event: &Arc<F>) {
    let handler = Arc::clone(on_event);
    thread::spawn(move || block_on(watch_sleep(&*handler)));
    let handler = Arc::clone(on_event);
    thread::spawn(move || block_on(watch_session(&*handler)));
    for name in SCREEN_SAVERS {
        let handler = Arc::clone(on_event);
        thread::spawn(move || block_on(watch_screen_saver(name, &*handler)));
    }
}

async fn login_manager(connection: &Connection) -> Result<Proxy<'static>> {
    let (name, path) = ("org.freedesktop.login1", "/org/freedesktop/login1");
    Proxy::new(connection, name, path, "org.freedesktop.login1.Manager").await
}

async fn watch_sleep(on_event: &(impl Fn(Event) + Sync)) -> Result<()> {
    let manager = login_manager(&Connection::system().await?).await?;
    // Sleep waits while this file is open. Without it, the vault still locks, but maybe later.
    let hold = async || -> Option<OwnedFd> {
        let why = ("sleep", "Yaksha", "Locking the vault", "delay");
        manager.call("Inhibit", &why).await.ok()
    };
    let mut signals = manager.receive_signal("PrepareForSleep").await?;
    let mut held = hold().await;
    while let Some(signal) = signals.next().await {
        if signal.body().deserialize::<bool>()? {
            on_event(Event::Sleep);
            held = None;
        } else {
            held = hold().await;
        }
    }
    drop(held);
    Ok(())
}

/// Some desktops, and `loginctl lock-session`, ask the login manager to lock the session.
async fn watch_session(on_event: &(impl Fn(Event) + Sync)) -> Result<()> {
    let connection = Connection::system().await?;
    let path: OwnedObjectPath =
        login_manager(&connection).await?.call("GetSessionByPID", &(std::process::id(),)).await?;
    let session =
        Proxy::new(&connection, "org.freedesktop.login1", path, "org.freedesktop.login1.Session")
            .await?;
    let mut signals = session.receive_signal("Lock").await?;
    while signals.next().await.is_some() {
        on_event(Event::ScreenLocked);
    }
    Ok(())
}

async fn watch_screen_saver(
    interface: &'static str,
    on_event: &(impl Fn(Event) + Sync),
) -> Result<()> {
    let rule = MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .interface(interface)
        .member("ActiveChanged")
        .build()?;
    let connection = Connection::session().await?;
    let mut signals = MessageStream::for_match_rule(rule, &connection, None).await?;
    while let Some(signal) = signals.next().await {
        // Any program on the session bus can send this. The worst it can do is lock the vault.
        if signal?.body().deserialize::<bool>().unwrap_or(false) {
            on_event(Event::ScreenLocked);
        }
    }
    Ok(())
}
