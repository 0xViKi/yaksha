//! Tells the app when the computer goes to sleep or its screen locks.
//!
//! This is the only Yaksha crate with unsafe code, for two calls into Windows and macOS.

use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant, SystemTime};

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
#[path = "macos.rs"]
mod system;
#[cfg(windows)]
#[path = "windows.rs"]
mod system;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    Sleep,
    ScreenLocked,
}

const EVERY: Duration = Duration::from_secs(1);
/// A pause this long between two checks means that the computer slept.
const GAP: Duration = Duration::from_secs(10);

/// Calls `on_event` from other threads for as long as the program runs.
///
/// On Linux, sleep waits until `on_event` returns, or until the system loses patience after
/// about five seconds.
pub fn watch(on_event: impl Fn(Event) + Send + Sync + 'static) {
    let on_event = Arc::new(on_event);
    #[cfg(target_os = "linux")]
    linux::watch(&on_event);
    thread::spawn(move || {
        let mut last = Moment::now();
        #[cfg(any(windows, target_os = "macos"))]
        let mut was_locked = system::screen_is_locked();
        loop {
            thread::sleep(EVERY);
            let now = Moment::now();
            if now.slept_since(&last) {
                on_event(Event::Sleep);
            }
            last = now;
            #[cfg(any(windows, target_os = "macos"))]
            {
                let locked = system::screen_is_locked();
                if locked && !was_locked {
                    on_event(Event::ScreenLocked);
                }
                was_locked = locked;
            }
        }
    });
}

/// Some systems stop one of these clocks during sleep, and some stop the other.
struct Moment {
    running: Instant,
    wall: SystemTime,
}

impl Moment {
    fn now() -> Self {
        Self { running: Instant::now(), wall: SystemTime::now() }
    }

    fn slept_since(&self, last: &Self) -> bool {
        // A wall clock that was set back gives an error, which is not sleep.
        let wall = self.wall.duration_since(last.wall).unwrap_or_default();
        self.running.saturating_duration_since(last.running).max(wall) > GAP
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_gap_on_either_clock_is_sleep() {
        let start = Moment::now();
        let later = |running: u64, wall: u64| Moment {
            running: start.running + Duration::from_secs(running),
            wall: start.wall + Duration::from_secs(wall),
        };
        assert!(!later(1, 1).slept_since(&start));
        assert!(!later(9, 9).slept_since(&start), "a busy computer is not asleep");
        assert!(later(1, 600).slept_since(&start));
        assert!(later(600, 600).slept_since(&start));
        assert!(!start.slept_since(&later(1, 600)), "the clock was set back");
    }

    /// Automated checks run without a locked screen. This mainly proves that the call works.
    #[cfg(any(windows, target_os = "macos"))]
    #[test]
    fn the_system_answers() {
        assert!(!system::screen_is_locked());
    }
}
