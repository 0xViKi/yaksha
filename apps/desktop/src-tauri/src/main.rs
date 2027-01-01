//! The window around `yaksha-app`. It decides nothing by itself. Unaudited: test data only.
#![forbid(unsafe_code)]
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod clipboard;
mod commands;

use std::env;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant, UNIX_EPOCH};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, RunEvent, WebviewUrl, WebviewWindowBuilder};
use yaksha_app::{App, AppError, Dirs, LockReason};
use yaksha_screen::Event;
use zeroize::Zeroizing;

use clipboard::Clipboard;

const WINDOW: &str = "main";

pub struct Yaksha {
    app: Mutex<App>,
    clipboard: Mutex<Clipboard>,
}

impl Yaksha {
    /// A panic in another thread must not stop the vault from locking.
    fn app(&self) -> MutexGuard<'_, App> {
        self.app.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn clipboard(&self) -> MutexGuard<'_, Clipboard> {
        self.clipboard.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn copy(&self, text: Zeroizing<String>) -> Result<Option<u32>, AppError> {
        let seconds = self.app().preferences().clear_clipboard_after;
        self.clipboard().copy(text, seconds)?;
        Ok(seconds)
    }
}

/// Sent every second while the vault is open.
#[derive(Clone, Serialize)]
struct Clock {
    /// Seconds until the vault locks by itself.
    locks_in: Option<u32>,
    backup_problem: Option<String>,
}

/// Closes the vault and clears the clipboard, then makes the page start again empty.
fn lock(handle: &AppHandle, reason: LockReason) {
    let yaksha = handle.state::<Yaksha>();
    if yaksha.app().lock(reason) {
        after_lock(handle);
    }
}

fn after_lock(handle: &AppHandle) {
    handle.state::<Yaksha>().clipboard().clear();
    if let Some(window) = handle.get_webview_window(WINDOW) {
        let _ = window.reload();
    }
}

fn every_second(handle: &AppHandle) {
    let yaksha = handle.state::<Yaksha>();
    yaksha.clipboard().clear_if_due();
    let (locked, minimise_locks, clock) = {
        let mut app = yaksha.app();
        let locked = app.tick(Instant::now());
        app.backup_if_due(UNIX_EPOCH.elapsed().unwrap_or_default().as_secs() as i64);
        let clock = Clock {
            locks_in: app.locks_in(Instant::now()).map(|left| left.as_secs_f64().ceil() as u32),
            backup_problem: app.status().backup.problem,
        };
        (locked, app.preferences().lock_on_minimise, clock)
    };
    if locked {
        return after_lock(handle);
    }
    let Some(window) = handle.get_webview_window(WINDOW) else { return };
    if minimise_locks && window.is_minimized().unwrap_or(false) {
        lock(handle, LockReason::Minimised);
    } else {
        let _ = window.emit("clock", clock);
    }
}

fn set_up(tauri: &mut tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    let paths = tauri.path();
    let dirs = Dirs { data: paths.app_data_dir()?.join("data"), config: paths.app_config_dir()? };
    let app = App::new(dirs, yaksha_crypto::calibrate)?;
    let hide = app.preferences().block_screenshots;
    tauri.manage(Yaksha { app: Mutex::new(app), clipboard: Mutex::default() });

    WebviewWindowBuilder::new(tauri, WINDOW, WebviewUrl::default())
        .title("Yaksha")
        .inner_size(1280.0, 820.0)
        .min_inner_size(480.0, 560.0)
        .content_protected(hide)
        // Nothing of the page is written to disk. Such a window can't be driven by a program, which
        // the end-to-end tests need, so a debug build may turn it off.
        .incognito(!(cfg!(debug_assertions) && env::var_os("TAURI_WEBVIEW_AUTOMATION").is_some()))
        .on_navigation(|url| {
            matches!(url.host_str(), Some("localhost" | "tauri.localhost"))
                && (url.scheme() == "tauri" || url.port().is_none() || cfg!(debug_assertions))
        })
        .build()?;

    let handle = tauri.handle().clone();
    yaksha_screen::watch(move |event| {
        let reason = match event {
            Event::Sleep => LockReason::Sleep,
            Event::ScreenLocked => LockReason::ScreenLocked,
        };
        lock(&handle, reason);
    });
    let handle = tauri.handle().clone();
    thread::spawn(move || {
        loop {
            thread::sleep(Duration::from_secs(1));
            every_second(&handle);
        }
    });
    Ok(())
}

fn main() {
    let app = tauri::Builder::default()
        // First, so that a second start only brings the first window forward.
        .plugin(
            tauri_plugin_single_instance::Builder::new()
                .callback(|handle, _, _| {
                    if let Some(window) = handle.get_webview_window(WINDOW) {
                        let _ = window.unminimize();
                        let _ = window.set_focus();
                    }
                })
                // The app's identifier, but D-Bus allows no part that starts with a digit.
                .dbus_id("io.github._0xviki.yaksha")
                .build(),
        )
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(set_up)
        .invoke_handler(tauri::generate_handler![
            commands::accept_older_file,
            commands::backup_now,
            commands::backups,
            commands::browse,
            commands::cancel_key,
            commands::change_password,
            commands::check_key,
            commands::confirm_key,
            commands::copy_field,
            commands::copy_text,
            commands::create,
            commands::create_folder,
            commands::delete_folder,
            commands::delete_forever,
            commands::edit,
            commands::forget_vault,
            commands::generate,
            commands::history,
            commands::item,
            commands::lock,
            commands::open_website,
            commands::pending_key,
            commands::pick_backup,
            commands::pick_backup_folder,
            commands::pick_vault,
            commands::print_recovery_sheet,
            commands::recover,
            commands::rename_folder,
            commands::restore_backup,
            commands::restore_version,
            commands::reveal,
            commands::save,
            commands::save_recovery_sheet,
            commands::select_vault,
            commands::set_favourite,
            commands::set_history_limit,
            commands::show_files,
            commands::status,
            commands::strength,
            commands::test_backup,
            commands::touch,
            commands::trash,
            commands::unlock,
            commands::untrash,
            commands::update_preferences,
            commands::use_own_backup_folder,
        ])
        .build(tauri::generate_context!());
    match app {
        Ok(app) => app.run(|handle, event| {
            if matches!(event, RunEvent::Exit) {
                let yaksha = handle.state::<Yaksha>();
                yaksha.app().lock(LockReason::Closing);
                yaksha.clipboard().clear();
            }
        }),
        Err(error) => {
            eprintln!("Yaksha could not start: {error}");
            std::process::exit(1);
        }
    }
}
