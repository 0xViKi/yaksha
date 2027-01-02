//! What the app remembers between runs. It holds no secrets.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use yaksha_browser::Browser;

use crate::browser::Allowed;
use crate::{AppError, page_types};

page_types! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
    #[serde(rename_all = "snake_case")]
    pub enum Theme {
        #[default]
        System,
        Dark,
        Light,
        /// Light between two times of the day.
        Scheduled,
    }

    /// Pairs of accent colours. The names of older versions still load, as the nearest pair.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
    #[serde(rename_all = "snake_case")]
    pub enum Accent {
        #[default]
        #[serde(alias = "violet", alias = "cyan")]
        Fusion,
        #[serde(alias = "plasma", alias = "magenta")]
        Synth,
        Arctic,
        #[serde(alias = "lime")]
        Matrix,
        #[serde(alias = "solar")]
        Ember,
    }

    /// How much room rows, forms and cards take.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
    #[serde(rename_all = "snake_case")]
    pub enum Density {
        Compact,
        #[default]
        Comfortable,
        Spacious,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
    #[serde(rename_all = "snake_case")]
    pub enum SidebarWidth {
        #[default]
        Full,
        Compact,
    }

    /// How the vault lists its items.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
    #[serde(rename_all = "snake_case")]
    pub enum ItemsMode {
        #[default]
        Split,
        List,
        Grid,
        Table,
    }

    /// The kind of place that is listed. It never says which folder or tag.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
    #[serde(rename_all = "snake_case")]
    pub enum PlaceKind {
        All,
        Favourites,
        Recent,
        Folder,
        Tag,
        Type,
        Weak,
        Reused,
        Old,
        Trash,
    }

    /// The parts of the explorer that can be closed.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(rename_all = "snake_case")]
    pub enum ExplorerPart {
        /// The explorer itself.
        All,
        Folders,
        Collections,
        Categories,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(rename_all = "snake_case")]
    pub enum WidgetKind {
        Health,
        Quick,
        Recent,
        Favourites,
        Activity,
        Generator,
        Summary,
    }

    /// A card on the dashboard.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
    pub struct Widget {
        pub id: WidgetKind,
        /// In columns, from 1 to 3.
        pub size: u8,
    }

    /// Choices the page may change. Times are in seconds, and `None` means never.
    /// This file is not encrypted, so nothing here may come from the vault, such as a folder's name.
    #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(default)]
    pub struct Preferences {
        pub theme: Theme,
        /// When the scheduled theme is light, such as 07:00.
        pub light_from: String,
        pub light_to: String,
        pub accent: Accent,
        pub density: Density,
        pub sidebar: SidebarWidth,
        /// What is closed in the explorer.
        pub explorer_shut: Vec<ExplorerPart>,
        pub views: BTreeMap<PlaceKind, ItemsMode>,
        /// Width of the list beside the open item, in quarters of a rem.
        pub list_width: u32,
        pub widgets: Vec<Widget>,
        /// With the system's frame, and never see-through.
        pub normal_window: bool,
        pub solid_panels: bool,
        pub less_motion: bool,
        /// Percent.
        pub text_size: u32,
        pub lock_after: Option<u32>,
        pub lock_on_minimise: bool,
        /// Whether Yaksha stays in the tray when its window closes.
        pub keep_running: bool,
        pub lock_on_close: bool,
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
            light_from: "07:00".into(),
            light_to: "19:00".into(),
            accent: Accent::Fusion,
            density: Density::Comfortable,
            sidebar: SidebarWidth::Full,
            explorer_shut: Vec::new(),
            views: BTreeMap::new(),
            list_width: 88,
            widgets: [
                (WidgetKind::Health, 2),
                (WidgetKind::Quick, 1),
                (WidgetKind::Recent, 2),
                (WidgetKind::Favourites, 1),
                (WidgetKind::Activity, 2),
                (WidgetKind::Generator, 1),
            ]
            .map(|(id, size)| Widget { id, size })
            .into(),
            normal_window: false,
            solid_panels: false,
            less_motion: false,
            text_size: 100,
            lock_after: Some(300),
            lock_on_minimise: false,
            keep_running: true,
            lock_on_close: false,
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
            && (90..=150).contains(&self.text_size)
            && is_time(&self.light_from)
            && is_time(&self.light_to)
            && (68..=136).contains(&self.list_width)
            && are_different(&self.explorer_shut)
            && are_different(&self.widgets.iter().map(|widget| widget.id).collect::<Vec<_>>())
            && self.widgets.iter().all(|widget| (1..=3).contains(&widget.size));
        if valid { Ok(()) } else { Err(AppError::invalid("That setting isn't allowed.")) }
    }
}

/// Whether this is a time of the day, such as 07:00.
fn is_time(text: &str) -> bool {
    let number = |part: &str| {
        let plain = part.len() == 2 && part.bytes().all(|byte| byte.is_ascii_digit());
        part.parse::<u32>().ok().filter(|_| plain)
    };
    let Some((hours, minutes)) = text.split_once(':') else { return false };
    number(hours).is_some_and(|n| n < 24) && number(minutes).is_some_and(|n| n < 60)
}

fn are_different<T: PartialEq>(all: &[T]) -> bool {
    all.iter().enumerate().all(|(i, one)| !all[..i].contains(one))
}

page_types! {
    /// What happened to the history in the app's own folder.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(rename_all = "snake_case")]
    pub enum HistoryNotice {
        /// It was damaged or gone, and a place had it.
        Repaired,
        /// It could not be used, so a new one began. The old file is still there.
        Restarted,
    }

    /// Something in a place was not as the app left it.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(rename_all = "snake_case")]
    pub enum PlaceWarning {
        /// The history there was older than the one sent before.
        WentBack,
        /// The history was no longer there.
        Gone,
        /// It was damaged, and was set aside.
        Damaged,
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
    pub(crate) history: HistoryState,
}

/// What the app remembers about the history of one vault. It names no items.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct HistoryState {
    /// The file name, which is the same in every place.
    pub(crate) file: Option<String>,
    /// The newest snapshot.
    pub(crate) taken: Option<LastBackup>,
    /// The newest full copy.
    pub(crate) full: Option<LastBackup>,
    /// IDs of deleted items that still have to leave the history.
    pub(crate) forget: Vec<String>,
    /// Something happened to the file in the app's own folder.
    pub(crate) notice: Option<HistoryNotice>,
    pub(crate) places: Vec<PlaceState>,
}

/// What is known about one place. The app's own folder is one of them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct PlaceState {
    pub(crate) folder: PathBuf,
    pub(crate) added: i64,
    /// The newest snapshot that was there.
    #[serde(default)]
    pub(crate) newest: Option<Newest>,
    /// When it last had everything.
    #[serde(default)]
    pub(crate) complete: Option<i64>,
    #[serde(default)]
    pub(crate) tested: Option<i64>,
    #[serde(default)]
    pub(crate) test_failed: bool,
    /// Full copies from before this time hold something that should be gone.
    #[serde(default)]
    pub(crate) replace_copies: Option<i64>,
    #[serde(default)]
    pub(crate) warning: Option<PlaceWarning>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Newest {
    pub(crate) edition: u32,
    pub(crate) sequence: u64,
    pub(crate) fingerprint: String,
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
    /// Whether the user was told that closing the window does not end Yaksha.
    pub(crate) closing_explained: bool,
    pub(crate) vaults: Vec<VaultEntry>,
    /// Position in `vaults`.
    pub(crate) current: usize,
    /// Folders besides the app's own that get a copy of every history.
    pub(crate) places: Vec<PathBuf>,
    /// The only folder for backups in older settings.
    #[serde(skip_serializing)]
    backup_folder: Option<PathBuf>,
    pub(crate) window: WindowSize,
    /// Those that are told where the bridge is.
    pub(crate) browsers: BTreeSet<Browser>,
    /// Extensions that the user allowed.
    pub(crate) allowed_browsers: Vec<Allowed>,
}

impl Settings {
    /// Reads the settings. A damaged file is set aside, and vaults in the app's folder are
    /// found again.
    pub(crate) fn load(file: &Path, vault_folder: &Path) -> Self {
        let mut settings: Self = read_json(file).unwrap_or_default();
        if settings.preferences.check().is_err() {
            settings.preferences = Preferences::default();
        }
        settings.places.extend(settings.backup_folder.take());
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
        Self { name, path, id: None, history: HistoryState::default() }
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
