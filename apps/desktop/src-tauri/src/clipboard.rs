//! Copying, and clearing what was copied.

use std::time::{Duration, Instant};

#[cfg(target_os = "macos")]
use arboard::SetExtApple;
#[cfg(target_os = "linux")]
use arboard::SetExtLinux;
#[cfg(windows)]
use arboard::SetExtWindows;
use yaksha_app::{AppError, Code};
use zeroize::Zeroizing;

#[derive(Default)]
pub struct Clipboard {
    /// Kept open, because on Linux the program that copied must stay to hand out the text.
    system: Option<arboard::Clipboard>,
    copied: Option<Copied>,
}

struct Copied {
    text: Zeroizing<String>,
    clear_at: Option<Instant>,
}

impl Clipboard {
    /// Copies, and clears it again after `seconds`, or only on locking if that is `None`.
    pub fn copy(&mut self, text: Zeroizing<String>, seconds: Option<u32>) -> Result<(), AppError> {
        let failed = |_| AppError::new(Code::Other, "Yaksha couldn't use the clipboard.");
        if self.system.is_none() {
            self.system = Some(arboard::Clipboard::new().map_err(failed)?);
        }
        let Some(system) = &mut self.system else { return Ok(()) };
        // Asks clipboard managers and cloud clipboards not to keep it. Not all of them listen.
        let set = system.set().exclude_from_history();
        #[cfg(windows)]
        let set = set.exclude_from_cloud().exclude_from_monitoring();
        set.text(text.as_str()).map_err(failed)?;
        let clear_at = seconds.map(|s| Instant::now() + Duration::from_secs(s.into()));
        self.copied = Some(Copied { text, clear_at });
        Ok(())
    }

    /// Clears the clipboard if it still holds what Yaksha copied.
    pub fn clear(&mut self) {
        let (Some(system), Some(copied)) = (&mut self.system, self.copied.take()) else { return };
        if system.get_text().map(Zeroizing::new).is_ok_and(|now| *now == *copied.text) {
            let _ = system.clear();
        }
    }

    pub fn clear_if_due(&mut self) {
        let clear_at = self.copied.as_ref().and_then(|copied| copied.clear_at);
        if clear_at.is_some_and(|at| at <= Instant::now()) {
            self.clear();
        }
    }
}
