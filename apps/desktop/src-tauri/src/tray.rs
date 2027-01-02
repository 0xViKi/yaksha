//! The icon near the clock. It shows whether the vault is open, also while the window is closed.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, Ordering};

use tauri::image::Image;
use tauri::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use tauri::{App, AppHandle, Manager, Wry, include_image};
use yaksha_app::LockReason;

#[cfg(target_os = "macos")]
const ICONS: [Image<'static>; 2] = [
    include_image!("../../../assets/brand/tray/macTemplate-locked@2x.png"),
    include_image!("../../../assets/brand/tray/macTemplate-unlocked@2x.png"),
];
#[cfg(not(target_os = "macos"))]
const ICONS: [Image<'static>; 2] = [
    include_image!("../../../assets/brand/tray/locked-48.png"),
    include_image!("../../../assets/brand/tray/unlocked-48.png"),
];

const OPEN: &str = "open";
const LOCK: &str = "lock";
const QUIT: &str = "quit";

pub struct Tray {
    /// `None` if this computer can't show one. Starting Yaksha again then brings the window back.
    shown: Option<(TrayIcon, MenuItem<Wry>)>,
    unlocked: AtomicBool,
}

impl Tray {
    pub fn new(tauri: &App) -> Self {
        // On Linux the library for it may be missing, and the crate that loads it then panics.
        let shown = catch_unwind(AssertUnwindSafe(|| build(tauri))).ok().and_then(Result::ok);
        if shown.is_none() {
            eprintln!("Yaksha has no tray icon here. Start it again to get its window back.");
        }
        Self { shown, unlocked: AtomicBool::new(false) }
    }

    /// Shows whether the vault is open. Call it without holding the app, because it waits for the
    /// window's thread.
    pub fn show(&self, unlocked: bool) {
        if self.unlocked.swap(unlocked, Ordering::SeqCst) == unlocked {
            return;
        }
        let Some((icon, lock)) = &self.shown else { return };
        let _ = icon.set_icon_with_as_template(
            Some(ICONS[usize::from(unlocked)].clone()),
            cfg!(target_os = "macos"),
        );
        let _ = icon.set_tooltip(Some(tooltip(unlocked)));
        let _ = lock.set_enabled(unlocked);
    }
}

fn tooltip(unlocked: bool) -> &'static str {
    if unlocked { "Yaksha: unlocked" } else { "Yaksha: locked" }
}

fn build(tauri: &App) -> tauri::Result<(TrayIcon, MenuItem<Wry>)> {
    let open = MenuItem::with_id(tauri, OPEN, "Open Yaksha", true, None::<&str>)?;
    let lock = MenuItem::with_id(tauri, LOCK, "Lock now", false, None::<&str>)?;
    let quit = MenuItem::with_id(tauri, QUIT, "Quit", true, None::<&str>)?;
    let line = PredefinedMenuItem::separator(tauri)?;
    let icon = TrayIconBuilder::with_id("yaksha")
        .icon(ICONS[0].clone())
        .icon_as_template(cfg!(target_os = "macos"))
        .tooltip(tooltip(false))
        .menu(&Menu::with_items(tauri, &[&open, &lock, &line, &quit])?)
        // On Windows a click opens the window. Linux sends no clicks, only the menu.
        .show_menu_on_left_click(cfg!(target_os = "macos"))
        .on_menu_event(chosen)
        .on_tray_icon_event(|icon, event| {
            let left = matches!(
                event,
                TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                }
            );
            if left && cfg!(windows) {
                crate::show(icon.app_handle());
            }
        })
        .build(tauri)?;
    Ok((icon, lock))
}

fn chosen(handle: &AppHandle, event: MenuEvent) {
    match event.id().as_ref() {
        OPEN => crate::show(handle),
        LOCK => crate::lock(handle, LockReason::User),
        QUIT => crate::quit(handle),
        _ => {}
    }
}
