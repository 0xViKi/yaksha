//! The icon near the clock. It shows whether the vault is open and whether something waits for the
//! user, also while the window is closed.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Mutex, PoisonError};

use tauri::image::Image;
use tauri::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use tauri::{App, AppHandle, Manager, Wry};
use yaksha_app::{Attention, Destination, LockReason, TrayView};

use crate::Yaksha;

/// Locked, unlocked, both again with something waiting, and the alert.
type Icons = [&'static [u8]; 5];

macro_rules! icons {
    ($folder:literal, $end:literal) => {
        icons!(@ $folder, $end, "locked", "unlocked", "locked-notification", "unlocked-notification", "critical")
    };
    (@ $folder:literal, $end:literal, $($name:literal),*) => {
        [$(include_bytes!(concat!("../../../../assets/brand/tray/", $folder, "/", $name, $end))),*]
    };
}

/// For each size in pixels that Windows asks for, on a dark and on a light taskbar.
#[cfg(windows)]
const ICONS: [(u32, Icons, Icons); 4] = [
    (16, icons!("dark", "-16.png"), icons!("light", "-16.png")),
    (20, icons!("dark", "-20.png"), icons!("light", "-20.png")),
    (24, icons!("dark", "-24.png"), icons!("light", "-24.png")),
    (32, icons!("dark", "-32.png"), icons!("light", "-32.png")),
];
#[cfg(target_os = "macos")]
const ICONS: Icons = icons!("macTemplate", "@2x.png");
/// A Linux panel doesn't say whether it is light or dark, so the icon brings its own ground.
#[cfg(not(any(windows, target_os = "macos")))]
const ICONS: Icons = icons!("tile", ".png");

const STATE: &str = "state";
const OPEN: &str = "open";
const LOCK: &str = "lock";
const SEARCH: &str = "search";
const GENERATOR: &str = "generator";
const SETTINGS: &str = "settings";
const QUIT: &str = "quit";

pub struct Tray {
    /// `None` if this computer can't show one. Starting Yaksha again then brings the window back.
    shown: Option<Shown>,
    now: Mutex<Look>,
}

struct Shown {
    icon: TrayIcon,
    state: MenuItem<Wry>,
    lock: MenuItem<Wry>,
    search: MenuItem<Wry>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Look {
    view: TrayView,
    taskbar: Taskbar,
}

/// What the icon has to fit. Only Windows says so.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct Taskbar {
    #[cfg(windows)]
    light: bool,
    /// The width of the icon in pixels.
    #[cfg(windows)]
    size: u32,
}

impl Taskbar {
    #[cfg(windows)]
    fn of(handle: &AppHandle) -> Self {
        const COLOURS: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";
        let light = windows_registry::CURRENT_USER
            .open(COLOURS)
            .and_then(|colours| colours.get_u32("SystemUsesLightTheme"))
            .is_ok_and(|light| light != 0);
        let scale = handle.primary_monitor().ok().flatten().map_or(1.0, |m| m.scale_factor());
        Self { light, size: (16.0 * scale).round() as u32 }
    }

    #[cfg(not(windows))]
    fn of(_: &AppHandle) -> Self {
        Self::default()
    }

    fn icons(self) -> Icons {
        #[cfg(windows)]
        {
            let fits = ICONS.iter().find(|(size, ..)| *size >= self.size);
            let (_, dark, light) = fits.unwrap_or(&ICONS[ICONS.len() - 1]);
            if self.light { *light } else { *dark }
        }
        #[cfg(not(windows))]
        ICONS
    }
}

impl Look {
    fn icon(self) -> tauri::Result<Image<'static>> {
        let which = match self.view {
            TrayView { attention: Some(attention), .. } if attention.is_critical() => 4,
            TrayView { attention: Some(_), unlocked } => 2 + usize::from(unlocked),
            TrayView { attention: None, unlocked } => usize::from(unlocked),
        };
        Image::from_bytes(self.taskbar.icons()[which])
    }

    /// The first line of the menu, because a Linux panel shows no tooltip.
    fn state(self) -> String {
        let state = if self.view.unlocked { "Unlocked" } else { "Locked" };
        match self.view.attention {
            Some(attention) => format!("{state}. {}", attention.text()),
            None => state.into(),
        }
    }

    fn tooltip(self) -> String {
        format!("Yaksha. {}", self.state())
    }

    fn lock(self) -> &'static str {
        if self.view.unlocked { "Lock Vault" } else { "Unlock Vault" }
    }
}

impl Tray {
    pub fn new(tauri: &App) -> Self {
        let view = TrayView { unlocked: false, attention: None };
        let look = Look { view, taskbar: Taskbar::of(tauri.handle()) };
        // On Linux the library for it may be missing, and the crate that loads it then panics.
        let shown = catch_unwind(AssertUnwindSafe(|| build(tauri, look))).ok().and_then(Result::ok);
        if shown.is_none() {
            eprintln!("Yaksha has no tray icon here. Start it again to get its window back.");
        }
        Self { shown, now: Mutex::new(look) }
    }
}

/// Shows how things are now. Call it without holding the app, because it waits for the window's
/// thread.
pub fn refresh(handle: &AppHandle) {
    let tray = handle.state::<Tray>();
    let Some(Shown { icon, state, lock, search }) = &tray.shown else { return };
    let view = handle.state::<Yaksha>().app().tray();
    let look = Look { view, taskbar: Taskbar::of(handle) };
    {
        // Given back before the window's thread is asked, which may want it too.
        let mut now = tray.now.lock().unwrap_or_else(PoisonError::into_inner);
        if *now == look {
            return;
        }
        *now = look;
    }
    if let Ok(image) = look.icon() {
        let _ = icon.set_icon_templated(Some(image));
    }
    let _ = icon.set_tooltip(Some(look.tooltip()));
    let _ = state.set_text(look.state());
    let _ = state.set_enabled(view.attention.is_some());
    let _ = lock.set_text(look.lock());
    let _ = search.set_enabled(view.unlocked);
}

fn build(tauri: &App, look: Look) -> tauri::Result<Shown> {
    let item = |id, text: &str, enabled| MenuItem::with_id(tauri, id, text, enabled, None::<&str>);
    let line = || PredefinedMenuItem::separator(tauri);
    let state = item(STATE, &look.state(), false)?;
    let lock = item(LOCK, look.lock(), true)?;
    let search = item(SEARCH, "Quick Search", false)?;
    let menu = Menu::with_items(
        tauri,
        &[
            &state,
            &line()?,
            &item(OPEN, "Open Yaksha", true)?,
            &lock,
            &line()?,
            &search,
            &item(GENERATOR, "Password Generator", true)?,
            &line()?,
            &item(SETTINGS, "Settings", true)?,
            &item(QUIT, "Exit", true)?,
        ],
    )?;
    let icon = TrayIconBuilder::with_id("yaksha")
        .icon_templated(look.icon()?)
        .tooltip(look.tooltip())
        .menu(&menu)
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
                crate::go_to(icon.app_handle(), None);
            }
        })
        .build(tauri)?;
    Ok(Shown { icon, state, lock, search })
}

fn chosen(handle: &AppHandle, event: MenuEvent) {
    let destination = match event.id().as_ref() {
        OPEN => None,
        STATE => {
            let attention = handle.state::<Yaksha>().app().tray().attention;
            // The window asks about everything else by itself.
            (attention == Some(Attention::Backups)).then_some(Destination::Backups)
        }
        LOCK => {
            if handle.state::<Yaksha>().app().tray().unlocked {
                return crate::lock(handle, LockReason::User);
            }
            None
        }
        SEARCH => Some(Destination::Search),
        GENERATOR => Some(Destination::Generator),
        SETTINGS => Some(Destination::Settings),
        QUIT => return crate::quit(handle),
        _ => return,
    };
    crate::go_to(handle, destination);
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn look(unlocked: bool, attention: Option<Attention>) -> Look {
        let taskbar = Taskbar {
            #[cfg(windows)]
            light: false,
            #[cfg(windows)]
            size: 16,
        };
        Look { view: TrayView { unlocked, attention }, taskbar }
    }

    #[test]
    fn every_state_has_its_own_icon() {
        let states = [
            look(false, None),
            look(true, None),
            look(false, Some(Attention::Backups)),
            look(true, Some(Attention::Browser)),
            look(true, Some(Attention::OlderFile)),
        ];
        let icons = states.map(|look| look.icon().unwrap().rgba().to_vec());
        for (i, icon) in icons.iter().enumerate() {
            assert!(!icons[..i].contains(icon), "{:?}", states[i]);
        }
    }

    #[cfg(windows)]
    #[test]
    fn the_icon_fits_the_taskbar() {
        for (size, wanted) in [(16, 16), (20, 20), (24, 24), (28, 32), (32, 32), (48, 32)] {
            for light in [false, true] {
                let icon = Look { taskbar: Taskbar { light, size }, ..look(true, None) }.icon();
                assert_eq!(icon.unwrap().width(), wanted);
            }
        }
    }

    #[test]
    fn the_state_in_words() {
        assert_eq!(look(false, None).tooltip(), "Yaksha. Locked");
        assert_eq!(
            look(true, Some(Attention::Browser)).state(),
            "Unlocked. A browser is waiting for you"
        );
        assert_eq!(
            (look(false, None).lock(), look(true, None).lock()),
            ("Unlock Vault", "Lock Vault")
        );
    }
}
