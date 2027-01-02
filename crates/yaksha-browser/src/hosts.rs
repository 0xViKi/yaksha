//! Which browsers are on this computer, and telling them where the bridge is.
//!
//! A browser starts the bridge only for the extension that the bridge's file names.

use std::collections::BTreeSet;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::{env, fs, io};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{CHROMIUM_EXTENSION, FIREFOX_EXTENSION, HOST};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Browser {
    Chrome,
    Edge,
    Firefox,
    Vivaldi,
    Brave,
    Chromium,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Found {
    pub browser: Browser,
    /// It is there as a normal package or download.
    pub usable: bool,
    /// It is there as a Flatpak or Snap, which can't start the bridge.
    pub sandboxed: bool,
}

/// The folders in which browsers keep their things.
#[derive(Debug, Clone)]
pub struct Roots {
    pub home: PathBuf,
    /// `~/.config`, `~/Library/Application Support` or `%LOCALAPPDATA%`.
    pub config: PathBuf,
    /// `~/.local/share`, `~/Library/Application Support` or `%APPDATA%`.
    pub data: PathBuf,
    /// Where the browsers' keys begin in the user's part of the registry.
    pub registry: String,
}

impl Roots {
    pub fn here() -> Option<Self> {
        let home = env::home_dir().filter(|home| home.is_absolute())?;
        let set = |name| env::var_os(name).map(PathBuf::from).filter(|path| path.is_absolute());
        let (config, data) = if cfg!(windows) {
            (set("LOCALAPPDATA")?, set("APPDATA")?)
        } else if cfg!(target_os = "macos") {
            let support = home.join("Library/Application Support");
            (support.clone(), support)
        } else {
            (
                set("XDG_CONFIG_HOME").unwrap_or_else(|| home.join(".config")),
                set("XDG_DATA_HOME").unwrap_or_else(|| home.join(".local/share")),
            )
        };
        Some(Self { home, config, data, registry: "Software".into() })
    }

    /// The app's private folder, as the bridge has to find it without the app.
    pub fn app_data(&self) -> PathBuf {
        self.data.join(HOST).join("data")
    }
}

pub struct Hosts {
    pub roots: Roots,
    /// Where files go that no browser looks for by itself.
    pub folder: PathBuf,
}

impl Browser {
    pub const ALL: [Self; 6] =
        [Self::Chrome, Self::Edge, Self::Firefox, Self::Vivaldi, Self::Brave, Self::Chromium];

    pub fn name(self) -> &'static str {
        match self {
            Self::Chrome => "Chrome",
            Self::Edge => "Edge",
            Self::Firefox => "Firefox",
            Self::Vivaldi => "Vivaldi",
            Self::Brave => "Brave",
            Self::Chromium => "Chromium",
        }
    }

    /// The folder with the user's profiles, which exists once the browser has run.
    fn profiles(self, roots: &Roots) -> Vec<PathBuf> {
        if cfg!(windows) {
            return vec![match self {
                Self::Chrome => roots.config.join(r"Google\Chrome\User Data"),
                Self::Edge => roots.config.join(r"Microsoft\Edge\User Data"),
                Self::Firefox => roots.data.join(r"Mozilla\Firefox"),
                Self::Vivaldi => roots.config.join(r"Vivaldi\User Data"),
                Self::Brave => roots.config.join(r"BraveSoftware\Brave-Browser\User Data"),
                Self::Chromium => roots.config.join(r"Chromium\User Data"),
            }];
        }
        let mac = cfg!(target_os = "macos");
        let config =
            |linux: &str, other: &str| vec![roots.config.join(if mac { other } else { linux })];
        match self {
            Self::Chrome => config("google-chrome", "Google/Chrome"),
            Self::Edge => config("microsoft-edge", "Microsoft Edge"),
            Self::Vivaldi => config("vivaldi", "Vivaldi"),
            Self::Brave => config("BraveSoftware/Brave-Browser", "BraveSoftware/Brave-Browser"),
            Self::Chromium => config("chromium", "Chromium"),
            Self::Firefox if mac => vec![roots.config.join("Firefox")],
            // New profiles are in the second one since version 147.
            Self::Firefox => {
                vec![roots.home.join(".mozilla/firefox"), roots.config.join("mozilla/firefox")]
            }
        }
    }

    /// Folders of packages that are separated from other programs.
    fn sandboxes(self) -> &'static [&'static str] {
        match self {
            Self::Chrome => &[".var/app/com.google.Chrome"],
            Self::Edge => &[".var/app/com.microsoft.Edge"],
            Self::Firefox => &[".var/app/org.mozilla.firefox", "snap/firefox"],
            Self::Vivaldi => &[".var/app/com.vivaldi.Vivaldi", "snap/vivaldi"],
            Self::Brave => &[".var/app/com.brave.Browser", "snap/brave"],
            Self::Chromium => &[".var/app/org.chromium.Chromium", "snap/chromium"],
        }
    }

    fn manifest(self, bridge: &Path) -> Value {
        let mut manifest = json!({
            "name": HOST,
            "description": "Connects the browser with the Yaksha app",
            "path": bridge,
            "type": "stdio",
        });
        match self {
            Self::Firefox => manifest["allowed_extensions"] = json!([FIREFOX_EXTENSION]),
            _ => {
                manifest["allowed_origins"] =
                    json!([format!("chrome-extension://{CHROMIUM_EXTENSION}/")]);
            }
        }
        manifest
    }
}

impl Hosts {
    pub fn found(&self) -> Vec<Found> {
        let found = |browser: Browser| Found {
            browser,
            usable: browser.profiles(&self.roots).iter().any(|folder| folder.is_dir()),
            sandboxed: cfg!(target_os = "linux")
                && browser.sandboxes().iter().any(|f| self.roots.home.join(f).is_dir()),
        };
        Browser::ALL.into_iter().map(found).collect()
    }

    /// Tells exactly these browsers where the bridge is. Called with each start too, because the
    /// app may have moved. One that fails does not keep the others from being told.
    pub fn set(&self, on: &BTreeSet<Browser>, bridge: &Path) -> io::Result<()> {
        let mut result = Ok(());
        for browser in Browser::ALL {
            let done = if on.contains(&browser) {
                self.turn_on(browser, bridge)
            } else {
                self.turn_off(browser, on)
            };
            result = result.and(done);
        }
        result
    }
}

fn write(file: &Path, manifest: &Value) -> io::Result<()> {
    let folder = file.parent().ok_or(io::ErrorKind::InvalidInput)?;
    fs::create_dir_all(folder)?;
    let text = serde_json::to_vec_pretty(manifest)?;
    if fs::read(file).is_ok_and(|now| now == text) {
        return Ok(());
    }
    let mut temporary = tempfile::NamedTempFile::new_in(folder)?;
    temporary.write_all(&text)?;
    temporary.persist(file)?;
    Ok(())
}

fn remove(file: &Path) -> io::Result<()> {
    match fs::remove_file(file) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

#[cfg(not(windows))]
impl Hosts {
    fn file(&self, browser: Browser) -> PathBuf {
        let folder = match browser {
            Browser::Firefox if cfg!(target_os = "macos") => {
                self.roots.config.join("Mozilla/NativeMessagingHosts")
            }
            // Every version looks here, and newer ones look in `~/.config/mozilla` first.
            Browser::Firefox => self.roots.home.join(".mozilla/native-messaging-hosts"),
            other => other.profiles(&self.roots)[0].join("NativeMessagingHosts"),
        };
        folder.join(format!("{HOST}.json"))
    }

    fn turn_on(&self, browser: Browser, bridge: &Path) -> io::Result<()> {
        write(&self.file(browser), &browser.manifest(bridge))
    }

    fn turn_off(&self, browser: Browser, _: &BTreeSet<Browser>) -> io::Result<()> {
        remove(&self.file(browser))
    }
}

#[cfg(windows)]
impl Hosts {
    /// Brave and Vivaldi look where Chrome does.
    fn key(&self, browser: Browser) -> String {
        let maker = match browser {
            Browser::Chrome | Browser::Brave | Browser::Vivaldi => r"Google\Chrome",
            Browser::Edge => r"Microsoft\Edge",
            Browser::Chromium => "Chromium",
            Browser::Firefox => "Mozilla",
        };
        format!(r"{}\{maker}\NativeMessagingHosts\{HOST}", self.roots.registry)
    }

    fn file(&self, browser: Browser) -> PathBuf {
        let kind = if browser == Browser::Firefox { "firefox" } else { "chromium" };
        self.folder.join(format!("bridge-{kind}.json"))
    }

    fn turn_on(&self, browser: Browser, bridge: &Path) -> io::Result<()> {
        let file = self.file(browser);
        write(&file, &browser.manifest(bridge))?;
        let file = file.to_str().ok_or(io::ErrorKind::InvalidFilename)?;
        let key =
            windows_registry::CURRENT_USER.create(self.key(browser)).map_err(io::Error::from)?;
        // The value without a name is the key's own.
        key.set_string("", file).map_err(io::Error::from)
    }

    fn turn_off(&self, browser: Browser, on: &BTreeSet<Browser>) -> io::Result<()> {
        let key = self.key(browser);
        if !on.iter().any(|other| self.key(*other) == key)
            && windows_registry::CURRENT_USER.open(&key).is_ok()
        {
            windows_registry::CURRENT_USER.remove_tree(&key).map_err(io::Error::from)?;
        }
        let file = self.file(browser);
        if on.iter().any(|other| self.file(*other) == file) { Ok(()) } else { remove(&file) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hosts(folder: &Path) -> Hosts {
        let name = folder.file_name().unwrap().to_str().unwrap();
        Hosts {
            roots: Roots {
                home: folder.join("home"),
                config: folder.join("config"),
                data: folder.join("data"),
                registry: format!(r"Software\YakshaTest{name}"),
            },
            folder: folder.to_owned(),
        }
    }

    /// The manifest that this browser would find.
    fn told(hosts: &Hosts, browser: Browser) -> Option<Value> {
        #[cfg(windows)]
        let file = {
            let key = windows_registry::CURRENT_USER.open(hosts.key(browser)).ok()?;
            PathBuf::from(key.get_string("").unwrap())
        };
        #[cfg(not(windows))]
        let file = hosts.file(browser);
        Some(serde_json::from_slice(&fs::read(file).ok()?).unwrap())
    }

    #[test]
    fn browsers_are_told_where_the_bridge_is() {
        let folder = tempfile::tempdir().unwrap();
        let hosts = hosts(folder.path());
        let set = |on: &[Browser], bridge: &str| {
            hosts.set(&on.iter().copied().collect(), Path::new(bridge)).unwrap();
            Browser::ALL.into_iter().filter(|b| told(&hosts, *b).is_some()).collect::<Vec<_>>()
        };
        assert!(set(&[], "/a").is_empty());
        assert_eq!(
            set(&[Browser::Firefox, Browser::Edge], "/a"),
            [Browser::Edge, Browser::Firefox]
        );
        let firefox = told(&hosts, Browser::Firefox).unwrap();
        assert_eq!(firefox["name"], HOST);
        assert_eq!(firefox["allowed_extensions"], json!([FIREFOX_EXTENSION]));
        assert!(firefox.get("allowed_origins").is_none());
        let edge = told(&hosts, Browser::Edge).unwrap();
        let origin = "chrome-extension://cgjiogipppbonampglbpaamgpllipfgd/";
        assert_eq!(edge["allowed_origins"], json!([origin]));

        assert_eq!(set(&[Browser::Edge], "/b"), [Browser::Edge]);
        assert_eq!(told(&hosts, Browser::Edge).unwrap()["path"], "/b", "the app moved");

        // On Windows these three share one entry, which stays as long as one of them is on.
        let shared = [Browser::Chrome, Browser::Vivaldi, Browser::Brave];
        let both = set(&[Browser::Brave, Browser::Chrome], "/a");
        let one = set(&[Browser::Brave], "/a");
        if cfg!(windows) {
            assert_eq!((both, one), (shared.to_vec(), shared.to_vec()));
        } else {
            assert_eq!(both, [Browser::Chrome, Browser::Brave]);
            assert_eq!(one, [Browser::Brave]);
        }
        assert!(set(&[], "/a").is_empty());
        #[cfg(windows)]
        windows_registry::CURRENT_USER.remove_tree(&hosts.roots.registry).unwrap();
    }

    #[test]
    fn browsers_are_found_by_their_profiles() {
        let folder = tempfile::tempdir().unwrap();
        let hosts = hosts(folder.path());
        assert!(hosts.found().iter().all(|found| !found.usable && !found.sandboxed));
        for browser in Browser::ALL {
            fs::create_dir_all(browser.profiles(&hosts.roots).last().unwrap()).unwrap();
        }
        fs::create_dir_all(hosts.roots.home.join("snap/firefox")).unwrap();
        for found in hosts.found() {
            assert!(found.usable, "{found:?}");
            let snap = cfg!(target_os = "linux") && found.browser == Browser::Firefox;
            assert_eq!(found.sandboxed, snap, "{found:?}");
        }
    }

    #[test]
    fn the_id_belongs_to_the_key() {
        use sha2::{Digest, Sha256};
        // Chromium's rule: the first 16 bytes of the hash, with the letters a to p for 0 to f.
        let values =
            crate::EXTENSION_KEY.bytes().filter(|byte| *byte != b'=').map(|byte| match byte {
                b'A'..=b'Z' => byte - b'A',
                b'a'..=b'z' => byte - b'a' + 26,
                b'0'..=b'9' => byte - b'0' + 52,
                b'+' => 62,
                _ => 63,
            });
        let (mut key, mut held, mut bits) = (Vec::new(), 0u32, 0);
        for value in values {
            held = (held << 6 | u32::from(value)) & 0xffff;
            bits += 6;
            if bits >= 8 {
                bits -= 8;
                key.push((held >> bits) as u8);
            }
        }
        let hash = Sha256::digest(&key);
        let letter = |half: u8| char::from(b'a' + half);
        let id: String =
            hash[..16].iter().flat_map(|byte| [letter(byte >> 4), letter(byte & 15)]).collect();
        assert_eq!(id, CHROMIUM_EXTENSION);
    }
}
