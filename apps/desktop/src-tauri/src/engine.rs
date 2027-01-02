//! What Linux's web engine reads from the environment when it starts.
//!
//! **Drawing:** it uses the graphics chip. Without one it pretends to have one, which takes about
//! five times as much work as drawing plainly, and makes the window lag.
//!
//! **Memory:** what the page sends, such as the master password, passes through buffers of the
//! engine inside this process. It gives them back without wiping them. With the system's own
//! memory functions instead of the engine's, the system can wipe all that is given back.

use std::env;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::io;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::Command;
use std::thread;

/// Read by WebKitGTK. Anyone can set it before starting Yaksha to choose for themselves.
const PLAIN: &str = "WEBKIT_DISABLE_DMABUF_RENDERER";
/// Has WebKitGTK use the system's memory functions.
const SYSTEM_MEMORY: &str = "Malloc";
/// Read by the GNU C library. Without `tcache_count=0`, the newest pieces would not be wiped.
const TUNABLES: &str = "GLIBC_TUNABLES";
const WIPE: &str = "glibc.malloc.perturb=165:glibc.malloc.tcache_count=0";

/// Starts this program again with what the engine should read. It keeps its process.
///
/// A running program can't change its own environment safely. If starting again fails, Yaksha goes
/// on as it is.
pub fn choose() {
    // Set by the first start, so that there is only one more.
    if env::var_os(SYSTEM_MEMORY).is_some() {
        return;
    }
    let Ok(program) = env::current_exe() else { return };
    let mut again = Command::new(program);
    again.args(env::args_os().skip(1)).env(SYSTEM_MEMORY, "1").env(TUNABLES, tunables());
    if env::var_os(PLAIN).is_none() && !has_graphics(Path::new("/dev/dri")) {
        again.env(PLAIN, "1");
    }
    eprintln!("{}", again.exec());
}

/// Ours, after what the user may have set. The last one counts.
fn tunables() -> OsString {
    let mut all = env::var_os(TUNABLES).unwrap_or_default();
    if !all.is_empty() {
        all.push(":");
    }
    all.push(WIPE);
    all
}

/// Opens a website or folder with the user's own program, which gets none of these settings.
pub fn open(what: impl AsRef<OsStr>) -> io::Result<()> {
    let mut problem = io::ErrorKind::NotFound.into();
    for mut command in open::commands(what) {
        match command.env_remove(SYSTEM_MEMORY).env_remove(TUNABLES).env_remove(PLAIN).spawn() {
            Ok(mut started) => {
                // It may run for as long as the browser does.
                thread::spawn(move || started.wait());
                return Ok(());
            }
            Err(error) => problem = error,
        }
    }
    Err(problem)
}

/// Whether a graphics chip that can draw has a driver.
fn has_graphics(devices: &Path) -> bool {
    fs::read_dir(devices)
        .is_ok_and(|entries| entries.flatten().any(|entry| is_drawing_device(&entry.file_name())))
}

fn is_drawing_device(name: &OsStr) -> bool {
    name.to_string_lossy().starts_with("renderD")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_device_that_draws_counts() {
        let devices = env::temp_dir().join(format!("yaksha-drawing-{}", std::process::id()));
        fs::create_dir(&devices).unwrap();
        assert!(!has_graphics(&devices.join("missing")));
        fs::write(devices.join("card0"), "").unwrap();
        assert!(!has_graphics(&devices), "a screen without a chip, as in a virtual machine");
        fs::write(devices.join("renderD128"), "").unwrap();
        assert!(has_graphics(&devices));
        fs::remove_dir_all(devices).unwrap();
    }
}
