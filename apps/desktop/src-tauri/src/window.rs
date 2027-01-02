//! The window is a small box while the vault is locked, and grows when it opens.

use std::env;
use std::sync::{Mutex, PoisonError};

use tauri::{
    App, AppHandle, LogicalSize, Manager, PhysicalPosition, PhysicalSize, WebviewUrl,
    WebviewWindow, WebviewWindowBuilder, Wry,
};
use yaksha_app::{Preferences, WindowSize};

pub const LABEL: &str = "main";
/// The generator's own window, for a browser.
pub const GENERATOR: &str = "generator";

/// The smallest and largest box the page may ask for, in logical pixels.
const SMALLEST_BOX: (f64, f64) = (280.0, 200.0);
const LARGEST_BOX: (f64, f64) = (1000.0, 1400.0);

pub struct Shape {
    /// Decided when the window is made. It can't change later.
    pub see_through: bool,
    /// Whether it has the size of an open vault.
    grown: Mutex<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Rect {
    x: i32,
    y: i32,
    width: u32,
    height: u32,
}

/// Solid panels exist for easier reading, so nothing behind the window should show either.
fn framed(preferences: &Preferences) -> bool {
    preferences.normal_window || preferences.solid_panels
}

pub fn build(tauri: &App, preferences: &Preferences) -> tauri::Result<Shape> {
    window(tauri, LABEL, "Yaksha", preferences)?;
    let see_through = !framed(preferences);
    Ok(Shape { see_through, grown: Mutex::new(false) })
}

/// Opens the generator's window, or brings it to the front.
pub fn open_generator(handle: &AppHandle, preferences: &Preferences) -> tauri::Result<()> {
    let window = if let Some(window) = handle.get_webview_window(GENERATOR) {
        if !window.is_visible()? {
            start_page_again(&window);
        }
        window
    } else {
        window(handle, GENERATOR, "Yaksha generator", preferences)?
    };
    window.unminimize()?;
    window.show()?;
    window.set_focus()
}

/// Whether the generator's window is only hidden when it closes. On Linux, Tauri can't make a
/// second private window with the same name that finds its page.
fn is_kept() -> bool {
    cfg!(target_os = "linux") && !driven()
}

/// Ends the page that showed the password, and its window.
pub fn close_generator(handle: &AppHandle) {
    let Some(window) = handle.get_webview_window(GENERATOR) else { return };
    if !is_kept() {
        let _ = window.destroy();
    } else if window.is_visible().unwrap_or(true) {
        let _ = window.hide();
        #[cfg(target_os = "linux")]
        let _ = window.with_webview(|webview| {
            webkit2gtk::WebViewExt::terminate_web_process(&webview.inner());
        });
    }
}

/// A hidden window would keep Yaksha running after the last one that shows is closed.
pub fn end_generator(handle: &AppHandle) {
    if let Some(window) = handle.get_webview_window(GENERATOR) {
        let _ = window.destroy();
    }
}

fn window<M: Manager<Wry>>(
    manager: &M,
    label: &str,
    title: &str,
    preferences: &Preferences,
) -> tauri::Result<WebviewWindow> {
    let framed = framed(preferences);
    let mut builder = WebviewWindowBuilder::new(manager, label, WebviewUrl::default());
    if label == GENERATOR && is_kept() {
        // Tauri offers the page once for each of these folders, and the main window has the first.
        // A private window writes nothing into it.
        builder = builder.data_directory(manager.path().app_cache_dir()?.join(label));
    }
    builder
        .title(title)
        .inner_size(480.0, 640.0)
        .center()
        .transparent(!framed)
        .decorations(framed)
        // A system shadow would follow the window, not the box that is drawn in it.
        .shadow(framed)
        .content_protected(preferences.block_screenshots)
        // Nothing of the page is written to disk. Such a window can't be driven by a program, which
        // the end-to-end tests need, so a debug build may turn it off.
        .incognito(!driven())
        .on_navigation(|url| {
            matches!(url.host_str(), Some("localhost" | "tauri.localhost"))
                && (url.scheme() == "tauri" || url.port().is_none() || cfg!(debug_assertions))
        })
        .build()
}

/// Whether an end-to-end test drives this window. Never in a release build.
fn driven() -> bool {
    cfg!(debug_assertions) && env::var_os("TAURI_WEBVIEW_AUTOMATION").is_some()
}

/// Starts the page again, empty. What was typed or shown in it is gone.
///
/// A page that only loads again leaves old text in the memory of the web engine. So on Linux its
/// process ends, and the system wipes all it had. Elsewhere Tauri offers no way to do that.
pub fn start_page_again(window: &WebviewWindow) {
    // The program that drives a test takes an ended process for a crash, and gives up.
    #[cfg(target_os = "linux")]
    if !driven() {
        let _ = window.with_webview(|webview| {
            use webkit2gtk::WebViewExt;
            let webview = webview.inner();
            webview.terminate_web_process();
            webview.reload();
        });
        return;
    }
    let _ = window.reload();
}

impl Shape {
    /// Fits the window around a box of this size, or gives it the size of an open vault.
    /// `solid` is the system's wish for less transparency, which only the page can see.
    pub fn fit(
        &self,
        window: &WebviewWindow,
        app: &Mutex<yaksha_app::App>,
        boxed: Option<(f64, f64)>,
        solid: bool,
    ) -> tauri::Result<()> {
        // The generator's window is always a box, and leaves the size of the other one alone.
        let mut own = false;
        let mut shared = self.grown.lock().unwrap_or_else(PoisonError::into_inner);
        let grown = if window.label() == GENERATOR { &mut own } else { &mut *shared };
        if *grown && boxed.is_some() {
            remember(window, app);
        }
        let (framed, vault) = {
            let app = app.lock().unwrap_or_else(PoisonError::into_inner);
            (framed(app.preferences()) || solid, app.window_size())
        };
        if window.is_decorated()? != framed {
            window.set_decorations(framed)?;
        }
        let was_grown = std::mem::replace(grown, boxed.is_none());
        match boxed {
            Some((width, height)) => {
                if window.is_maximized()? {
                    window.unmaximize()?;
                }
                let limit = |value: f64, least, most| {
                    if value.is_finite() { value.clamp(least, most) } else { least }
                };
                let width = limit(width, SMALLEST_BOX.0, LARGEST_BOX.0);
                let height = limit(height, SMALLEST_BOX.1, LARGEST_BOX.1);
                resize(window, (width, height), SMALLEST_BOX)
            }
            None if was_grown => Ok(()),
            None => {
                let (width, height) = WindowSize::SMALLEST;
                let size = (vault.width.into(), vault.height.into());
                resize(window, size, (width.into(), height.into()))?;
                if vault.maximised { window.maximize() } else { Ok(()) }
            }
        }
    }

    /// Called before the window closes.
    pub fn closing(&self, window: &WebviewWindow, app: &Mutex<yaksha_app::App>) {
        if *self.grown.lock().unwrap_or_else(PoisonError::into_inner) {
            remember(window, app);
        }
    }
}

fn remember(window: &WebviewWindow, app: &Mutex<yaksha_app::App>) {
    let (Ok(size), Ok(scale), Ok(maximised)) =
        (window.inner_size(), window.scale_factor(), window.is_maximized())
    else {
        return;
    };
    let size = size.to_logical::<u32>(scale);
    let mut app = app.lock().unwrap_or_else(PoisonError::into_inner);
    // A maximised window goes back to the size it had before.
    let size = if maximised {
        WindowSize { maximised, ..app.window_size() }
    } else {
        WindowSize { width: size.width, height: size.height, maximised }
    };
    app.remember_window(size);
}

fn resize(window: &WebviewWindow, size: (f64, f64), least: (f64, f64)) -> tauri::Result<()> {
    window.set_min_size(Some(LogicalSize::new(least.0, least.1)))?;
    let wanted: PhysicalSize<u32> =
        LogicalSize::new(size.0, size.1).to_physical(window.scale_factor()?);
    let Some(monitor) = window.current_monitor()? else {
        return window.set_size(wanted);
    };
    let (place, now, area) = (window.outer_position()?, window.inner_size()?, monitor.work_area());
    let rect = |place: PhysicalPosition<i32>, size: PhysicalSize<u32>| Rect {
        x: place.x,
        y: place.y,
        width: size.width,
        height: size.height,
    };
    let old = rect(place, now);
    let new = fitted(old, wanted.into(), rect(area.position, area.size));
    if (new.width, new.height) != (old.width, old.height) {
        window.set_size(PhysicalSize::new(new.width, new.height))?;
        window.set_position(PhysicalPosition::new(new.x, new.y))?;
    }
    Ok(())
}

/// Grows or shrinks around the middle, and stays on the screen.
fn fitted(old: Rect, (width, height): (u32, u32), screen: Rect) -> Rect {
    let along = |at: i32, old: u32, new: u32, start: i32, room: u32| {
        let new = new.min(room);
        let at = i64::from(at) + (i64::from(old) - i64::from(new)) / 2;
        let last = i64::from(start) + i64::from(room - new);
        (at.clamp(start.into(), last) as i32, new)
    };
    let (x, width) = along(old.x, old.width, width, screen.x, screen.width);
    let (y, height) = along(old.y, old.height, height, screen.y, screen.height);
    Rect { x, y, width, height }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn rect(x: i32, y: i32, width: u32, height: u32) -> Rect {
        Rect { x, y, width, height }
    }
    const SCREEN: Rect = rect(0, 30, 1920, 1050);

    #[test]
    fn it_grows_and_shrinks_around_the_middle() {
        let small = rect(720, 230, 480, 640);
        let large = fitted(small, (1280, 820), SCREEN);
        assert_eq!(large, rect(320, 140, 1280, 820));
        assert_eq!(fitted(large, (480, 640), SCREEN), small);
    }

    #[test]
    fn it_stays_on_the_screen() {
        let corner = rect(1500, 500, 400, 560);
        assert_eq!(fitted(corner, (1280, 820), SCREEN), rect(640, 260, 1280, 820));
        let outside = rect(-900, -900, 400, 400);
        assert_eq!(fitted(outside, (600, 600), SCREEN), rect(0, 30, 600, 600));
        let second = rect(1920, 0, 1366, 768);
        assert_eq!(fitted(rect(2300, 100, 400, 500), (700, 900), second), rect(2150, 0, 700, 768));
    }

    #[test]
    fn it_is_never_larger_than_the_screen() {
        assert_eq!(fitted(rect(100, 100, 400, 400), (5000, 5000), SCREEN), SCREEN);
    }
}
