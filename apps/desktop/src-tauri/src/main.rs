//! The window around `yaksha-app`. It decides nothing by itself. Unaudited: test data only.
#![forbid(unsafe_code)]
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod browsers;
mod clipboard;
mod commands;
#[cfg(target_os = "linux")]
mod engine;
mod tray;
mod window;

use std::alloc::System;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant, UNIX_EPOCH};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, RunEvent, WindowEvent};
use yaksha_app::{App, AppError, Closing, Destination, Dirs, LockReason, Looked};
use yaksha_screen::Event;
use zeroize::Zeroizing;
use zeroizing_alloc::ZeroAlloc;

use browsers::Browsers;
use clipboard::Clipboard;
use tray::Tray;
use window::{LABEL as WINDOW, Shape};

/// Wipes all memory of the Rust side as it is given back. What the page sends passes through
/// buffers of Tauri and serde, which don't wipe them.
#[global_allocator]
static WIPED: ZeroAlloc<System> = ZeroAlloc(System);

pub struct Yaksha {
    app: Mutex<App>,
    clipboard: Mutex<Clipboard>,
    /// The state of the backups that the page knows.
    backups: Mutex<String>,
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
    tray::refresh(handle);
    browsers::tell(handle);
    start_pages_again(handle);
}

/// Every window shows the same vault, so all of them start again when it opens or closes.
pub fn start_pages_again(handle: &AppHandle) {
    for (label, window) in handle.webview_windows() {
        // The generator's page starts again when its window opens.
        if label != window::GENERATOR || window.is_visible().unwrap_or(false) {
            window::start_page_again(&window);
        }
    }
}

/// Brings the window back, wherever it is.
fn show(handle: &AppHandle) {
    if let Some(window) = handle.get_webview_window(WINDOW) {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

/// Brings the window back at a page, or as it was. A locked vault opens first.
fn go_to(handle: &AppHandle, destination: Option<Destination>) {
    handle.state::<Yaksha>().app().go_to(destination);
    show(handle);
    let _ = handle.emit_to(WINDOW, "destination", ());
}

fn remember_size(handle: &AppHandle) {
    if let Some(window) = handle.get_webview_window(WINDOW) {
        handle.state::<Shape>().closing(&window, &handle.state::<Yaksha>().app);
    }
}

/// Ends Yaksha. `RunEvent::Exit` locks the vault.
fn quit(handle: &AppHandle) {
    remember_size(handle);
    handle.exit(0);
}

/// Somebody closes the window. Returns whether it may really go, which ends Yaksha.
fn closing(handle: &AppHandle) -> bool {
    remember_size(handle);
    let (closing, locks) = {
        let yaksha = handle.state::<Yaksha>();
        let mut app = yaksha.app();
        (app.closing(), app.preferences().lock_on_close)
    };
    let Some(window) = handle.get_webview_window(WINDOW) else { return true };
    match closing {
        Closing::Quit => return true,
        Closing::Explain => {
            let _ = window.emit("closing", ());
        }
        Closing::Hide => {
            let _ = window.hide();
            if locks {
                lock(handle, LockReason::Closing);
            }
        }
    }
    false
}

fn every_second(handle: &AppHandle) {
    let yaksha = handle.state::<Yaksha>();
    yaksha.clipboard().clear_if_due();
    let (locked, minimise_locks, clock, job, backups) = {
        let mut app = yaksha.app();
        let locked = app.tick(Instant::now());
        let job = app.backup_tick(unix_time());
        let clock = Clock {
            locks_in: app.locks_in(Instant::now()).map(|left| left.as_secs_f64().ceil() as u32),
        };
        let backups = serde_json::to_string(&app.status().backup).unwrap_or_default();
        (locked, app.preferences().lock_on_minimise, clock, job, backups)
    };
    if let Some(job) = job {
        // A drive can be slow, and the vault must still lock in time.
        let handle = handle.clone();
        thread::spawn(move || {
            let sent = job.run();
            handle.state::<Yaksha>().app().sent(sent, unix_time());
        });
    }
    if locked {
        return after_lock(handle);
    }
    tray::refresh(handle);
    browsers::tell(handle);
    let Some(window) = handle.get_webview_window(WINDOW) else { return };
    if minimise_locks && window.is_minimized().unwrap_or(false) {
        lock(handle, LockReason::Minimised);
    } else {
        let _ = window.emit("clock", clock);
        let mut known = yaksha.backups.lock().unwrap_or_else(PoisonError::into_inner);
        if *known != backups {
            *known = backups;
            let _ = window.emit("backups", ());
        }
    }
}

pub fn unix_time() -> i64 {
    UNIX_EPOCH.elapsed().unwrap_or_default().as_secs() as i64
}

/// Asks every two seconds which places for backups are connected. A network drive that does not
/// answer holds up only this thread.
fn watch_places(handle: &AppHandle) {
    loop {
        let looked = handle.state::<Yaksha>().app().look_job().run();
        handle.state::<Yaksha>().app().looked(looked);
        thread::sleep(Duration::from_secs(2));
    }
}

fn set_up(tauri: &mut tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    let paths = tauri.path();
    let dirs = Dirs { data: paths.app_data_dir()?.join("data"), config: paths.app_config_dir()? };
    let browsers = Browsers::new(dirs.data.clone());
    let mut app = App::new(dirs, yaksha_crypto::calibrate)?;
    app.looked(Looked::default());
    let preferences = app.preferences().clone();
    tauri.manage(Yaksha {
        app: Mutex::new(app),
        clipboard: Mutex::default(),
        backups: Mutex::default(),
    });
    tauri.manage(browsers);
    tauri.manage(Tray::new(tauri));
    tauri.manage(window::build(tauri, &preferences)?);

    let handle = tauri.handle().clone();
    yaksha_screen::watch(move |event| match event {
        Event::Sleep => lock(&handle, LockReason::Sleep),
        Event::ScreenLocked => lock(&handle, LockReason::ScreenLocked),
        Event::ScreenOff => {
            let locked = handle.state::<Yaksha>().app().screen_off();
            if locked {
                after_lock(&handle);
            }
        }
    });
    if let Err(error) = browsers::refresh(tauri.handle()) {
        eprintln!("{error}");
    }
    let handle = tauri.handle().clone();
    thread::spawn(move || watch_places(&handle));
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
    // Before anything else, because it may start the program again.
    #[cfg(target_os = "linux")]
    engine::choose();
    let app = tauri::Builder::default()
        // First, so that a second start only brings the first window back.
        .plugin(
            tauri_plugin_single_instance::Builder::new()
                .callback(|handle, _, _| show(handle))
                // The app's identifier, but D-Bus allows no part that starts with a digit.
                .dbus_id("io.github._0xviki.yaksha")
                .build(),
        )
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(set_up)
        .invoke_handler(tauri::generate_handler![
            commands::accept_older_file,
            commands::add_place,
            commands::allow_browser,
            commands::make_login,
            commands::use_here,
            commands::dismiss_wish,
            commands::backups,
            commands::bring_back,
            commands::browse,
            commands::browsers,
            commands::cancel_key,
            commands::change_password,
            commands::check_history,
            commands::check_key,
            commands::confirm_key,
            commands::copy_field,
            commands::copy_item,
            commands::copy_text,
            commands::create,
            commands::create_folder,
            commands::delete_folder,
            commands::delete_forever,
            commands::destination,
            commands::dismiss_warning,
            commands::edit,
            commands::fit_window,
            commands::forget_vault,
            commands::generate,
            commands::health,
            commands::history,
            commands::item,
            commands::lock,
            commands::move_vault,
            commands::one_time_code,
            commands::open_website,
            commands::pending_key,
            commands::pick_backup,
            commands::pick_setup_folder,
            commands::pick_vault,
            commands::picked_snapshots,
            commands::print_recovery_sheet,
            commands::quit,
            commands::recover,
            commands::refuse_browser,
            commands::remove_browser,
            commands::remove_moved_file,
            commands::remove_place,
            commands::rename_folder,
            commands::reset_place,
            commands::reset_setup_folder,
            commands::restore_backup,
            commands::restore_version,
            commands::reveal,
            commands::save,
            commands::save_recovery_sheet,
            commands::select_vault,
            commands::set_browser,
            commands::set_favourite,
            commands::set_history_limit,
            commands::setup_places,
            commands::show_place,
            commands::show_vault,
            commands::snapshot_changes,
            commands::snapshot_items,
            commands::snapshots,
            commands::start_page_again,
            commands::start_setup,
            commands::status,
            commands::strength,
            commands::take_snapshot,
            commands::test_backup,
            commands::touch,
            commands::trash,
            commands::unlock,
            commands::untrash,
            commands::update_preferences,
        ])
        .build(tauri::generate_context!());
    match app {
        Ok(app) => app.run(|handle, event| match event {
            RunEvent::WindowEvent {
                label, event: WindowEvent::CloseRequested { api, .. }, ..
            } => {
                if label == window::GENERATOR {
                    api.prevent_close();
                    handle.state::<Yaksha>().app().close_generator();
                    window::close_generator(handle);
                } else if closing(handle) {
                    window::end_generator(handle);
                } else {
                    api.prevent_close();
                }
            }
            // A click on the icon in the Dock.
            #[cfg(target_os = "macos")]
            RunEvent::Reopen { .. } => show(handle),
            RunEvent::Exit => {
                let yaksha = handle.state::<Yaksha>();
                yaksha.app().lock(LockReason::Closing);
                yaksha.clipboard().clear();
            }
            _ => {}
        }),
        Err(error) => {
            eprintln!("Yaksha could not start: {error}");
            std::process::exit(1);
        }
    }
}
