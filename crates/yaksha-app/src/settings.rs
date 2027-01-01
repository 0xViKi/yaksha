//! What the app remembers between runs. It holds no secrets.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::{AppError, page_types};

page_types! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
    #[serde(rename_all = "snake_case")]
    pub enum Theme {
        #[default]
        System,
        Dark,
        Light,
    }

    /// Names follow the colours of NoAd.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
    #[serde(rename_all = "snake_case")]
    pub enum Accent {
        #[default]
        Violet,
        Cyan,
        Lime,
        Plasma,
        Magenta,
        Solar,
        Ember,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
    #[serde(rename_all = "snake_case")]
    pub enum Panels {
        #[default]
        Notch,
        Neon,
        Frame,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
    #[serde(rename_all = "snake_case")]
    pub enum Buttons {
        #[default]
        Edge,
        Soft,
        Capsule,
        Slant,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
    #[serde(rename_all = "snake_case")]
    pub enum LogoStyle {
        #[default]
        Outline,
        Filled,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
    #[serde(rename_all = "snake_case")]
    pub enum Layout {
        #[default]
        Hub,
        Tiles,
        Focus,
        Table,
    }

    /// How the hub lists all items.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
    #[serde(rename_all = "snake_case")]
    pub enum HubList {
        #[default]
        Tiles,
        Table,
    }

    /// Choices the page may change. Times are in seconds, and `None` means never.
    #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(default)]
    pub struct Preferences {
        pub theme: Theme,
        pub accent: Accent,
        pub panels: Panels,
        pub buttons: Buttons,
        pub logo: LogoStyle,
        /// Whether the other panels step back while one is under the pointer.
        pub dimming: bool,
        pub layout: Layout,
        pub hub_list: HubList,
        /// With the system's frame, and never see-through.
        pub normal_window: bool,
        pub solid_panels: bool,
        pub less_motion: bool,
        /// Percent.
        pub text_size: u32,
        pub lock_after: Option<u32>,
        pub lock_on_minimise: bool,
        pub clear_clipboard_after: Option<u32>,
        pub hide_secrets_after: u32,
        pub block_screenshots: bool,
        pub automatic_backups: bool,
    }
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            theme: Theme::System,
            accent: Accent::Violet,
            panels: Panels::Notch,
            buttons: Buttons::Edge,
            logo: LogoStyle::Outline,
            dimming: true,
            layout: Layout::Hub,
            hub_list: HubList::Tiles,
            normal_window: false,
            solid_panels: false,
            less_motion: false,
            text_size: 100,
            lock_after: Some(300),
            lock_on_minimise: false,
            clear_clipboard_after: Some(10),
            hide_secrets_after: 30,
            block_screenshots: true,
            automatic_backups: true,
        }
    }
}

impl Preferences {
    /// The page offers only these values, so anything else is a mistake or an attack.
    pub(crate) fn check(&self) -> Result<(), AppError> {
        let valid = self.lock_after.is_none_or(|s| (30..=3600).contains(&s))
            && self.clear_clipboard_after.is_none_or(|s| (5..=300).contains(&s))
            && (5..=300).contains(&self.hide_secrets_after)
            && (90..=150).contains(&self.text_size);
        if valid { Ok(()) } else { Err(AppError::invalid("That setting isn't allowed.")) }
    }
}

/// The size of the window with the open vault, in logical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowSize {
    pub width: u32,
    pub height: u32,
    pub maximised: bool,
}

impl WindowSize {
    pub const SMALLEST: (u32, u32) = (480, 560);

    fn is_sensible(self) -> bool {
        let (width, height) = Self::SMALLEST;
        (width..=10_000).contains(&self.width) && (height..=10_000).contains(&self.height)
    }
}

impl Default for WindowSize {
    fn default() -> Self {
        Self { width: 1280, height: 820, maximised: false }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct VaultEntry {
    pub(crate) name: String,
    pub(crate) path: PathBuf,
    /// Known after the first unlock.
    #[serde(default)]
    pub(crate) id: Option<String>,
    #[serde(default)]
    pub(crate) last_backup: Option<LastBackup>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub(crate) struct LastBackup {
    pub(crate) generation: u64,
    /// Unix seconds.
    pub(crate) at: i64,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Settings {
    pub(crate) preferences: Preferences,
    pub(crate) vaults: Vec<VaultEntry>,
    /// Position in `vaults`.
    pub(crate) current: usize,
    /// `None` is the app's own folder.
    pub(crate) backup_folder: Option<PathBuf>,
    pub(crate) window: WindowSize,
}

impl Settings {
    /// Reads the settings. A damaged file is set aside, and vaults in the app's folder are
    /// found again.
    pub(crate) fn load(file: &Path, vault_folder: &Path) -> Self {
        let mut settings: Self = read_json(file).unwrap_or_default();
        if settings.preferences.check().is_err() {
            settings.preferences = Preferences::default();
        }
        settings.set_window(settings.window);
        if settings.vaults.is_empty() {
            let files = fs::read_dir(vault_folder).into_iter().flatten().flatten();
            let paths = files.map(|f| f.path()).filter(|p| {
                p.extension().is_some_and(|e| e == "yaksha")
                    && !p.file_name().is_some_and(|n| n.as_encoded_bytes().starts_with(b"."))
            });
            settings.vaults = paths.map(VaultEntry::new).collect();
            settings.vaults.sort_by(|a, b| a.path.cmp(&b.path));
        }
        settings.current = settings.current.min(settings.vaults.len().saturating_sub(1));
        settings
    }

    /// Keeps the present size if the new one can't be right.
    pub(crate) fn set_window(&mut self, size: WindowSize) {
        if size.is_sensible() {
            self.window = size;
        } else if !self.window.is_sensible() {
            self.window = WindowSize::default();
        }
    }

    pub(crate) fn current(&self) -> Option<&VaultEntry> {
        self.vaults.get(self.current)
    }

    pub(crate) fn current_mut(&mut self) -> Option<&mut VaultEntry> {
        self.vaults.get_mut(self.current)
    }

    /// Selects the vault at `path`, adding it if it is new.
    pub(crate) fn select(&mut self, entry: VaultEntry) {
        let known = self.vaults.iter().position(|v| v.path == entry.path);
        self.current = known.unwrap_or_else(|| {
            self.vaults.push(entry);
            self.vaults.len() - 1
        });
    }
}

impl VaultEntry {
    pub(crate) fn new(path: PathBuf) -> Self {
        let name = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        Self { name, path, id: None, last_backup: None }
    }
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// `None` if there is no usable file. A damaged one is kept under another name.
pub(crate) fn read_json<T: DeserializeOwned>(file: &Path) -> Option<T> {
    let bytes = fs::read(file).ok()?;
    let value = serde_json::from_slice(&bytes).ok();
    if value.is_none() {
        let _ = fs::rename(file, file.with_extension("damaged.json"));
    }
    value
}

/// Replaces the file in one step, so a crash leaves the old or the new one.
pub(crate) fn write_json(file: &Path, value: &impl Serialize) -> io::Result<()> {
    let folder = file.parent().ok_or(io::ErrorKind::InvalidInput)?;
    let mut temporary = tempfile::NamedTempFile::new_in(folder)?;
    serde_json::to_writer_pretty(&mut temporary, value)?;
    temporary.as_file().sync_all()?;
    temporary.persist(file)?;
    Ok(())
}
