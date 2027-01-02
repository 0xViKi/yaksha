//! Linux's web engine draws with the graphics chip. Without one it pretends to have one, which
//! takes about five times as much work as drawing plainly, and makes the window lag.

use std::env;
use std::ffi::OsStr;
use std::fs;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::Command;

/// Read by WebKitGTK. Anyone can set it before starting Yaksha to choose for themselves.
const PLAIN: &str = "WEBKIT_DISABLE_DMABUF_RENDERER";

/// Starts this program again with plain drawing if the computer needs it. It keeps its process.
///
/// The engine only reads the choice from the environment, and a running program can't change its
/// own environment safely. If starting again fails, Yaksha goes on as it is.
pub fn choose() {
    if env::var_os(PLAIN).is_some() || has_graphics(Path::new("/dev/dri")) {
        return;
    }
    let Ok(program) = env::current_exe() else { return };
    let error = Command::new(program).args(env::args_os().skip(1)).env(PLAIN, "1").exec();
    eprintln!("{error}");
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
