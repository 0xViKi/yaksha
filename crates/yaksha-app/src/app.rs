//! The states of the app, and moving between them.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use yaksha_crypto::KdfParams;
use yaksha_vault::{HistoryLimit, NewVault, Recovery, Replacement, Vault, VaultError};
use zeroize::Zeroizing;

use crate::backup::{BackupStatus, Trouble, remove_leftovers};
use crate::browser::{Browsers, PairingView};
use crate::health::HealthCache;
use crate::history::Waiting;
use crate::keys::{self, KeyCheck, KeyPurpose, PendingKey};
use crate::places::{Looked, Picked, check_folder};
use crate::seen::SeenFiles;
use crate::send::PlaceProblem;
use crate::settings::{
    HistoryState, Preferences, Settings, VaultEntry, WindowSize, hex, write_json,
};
use crate::throttle::Throttle;
use crate::tray::Destination;
use crate::wishes::WishView;
use crate::{AppError, Code, page_types};

/// Time to write down a new recovery key before the app locks.
const KEY_TIME: Duration = Duration::from_secs(900);

/// Where the app keeps its files.
pub struct Dirs {
    /// Vaults, backups and the record of seen versions.
    pub data: PathBuf,
    pub config: PathBuf,
}

/// What happens when the window closes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Closing {
    /// The window stays, and says once that Yaksha keeps running without it.
    Explain,
    /// The window goes, and Yaksha stays.
    Hide,
    Quit,
}

page_types! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
    #[serde(rename_all = "snake_case")]
    pub enum Screen {
        /// No vault yet.
        Welcome,
        Locked,
        /// A new recovery key waits to be confirmed.
        ConfirmKey,
        Open,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
    #[serde(rename_all = "snake_case")]
    pub enum LockReason {
        User,
        Idle,
        Sleep,
        ScreenLocked,
        ScreenOff,
        Minimised,
        Closing,
    }

    /// Something to tell the user on the lock screen.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
    #[serde(tag = "kind", content = "value", rename_all = "snake_case")]
    pub enum Notice {
        Locked(LockReason),
        /// Setup was interrupted, so there is no vault and the key shown is useless.
        SetupCancelled,
        /// A key change was interrupted, so the old password and recovery key still work.
        KeyChangeCancelled,
        Restored,
    }

    #[derive(Debug, Serialize)]
    pub struct Status {
        pub screen: Screen,
        pub vaults: Vec<VaultView>,
        pub current: u32,
        pub notice: Option<Notice>,
        /// The open file is older than one this device saw before.
        pub older_file: bool,
        /// Versions kept for each item, or `None` for all.
        pub history_limit: Option<u32>,
        pub preferences: Preferences,
        pub backup: BackupStatus,
        /// A browser waits to be allowed.
        pub pairing: Option<PairingView>,
        /// Something else that a browser asked for.
        pub wish: Option<WishView>,
    }

    #[derive(Debug, Serialize)]
    pub struct VaultView {
        pub name: String,
        /// For the user to read. The page cannot send a path back.
        pub location: String,
    }
}

pub(crate) struct Open {
    pub(crate) vault: Vault,
    pub(crate) health: HealthCache,
    pub(crate) older_file: bool,
    replacement: Option<Replacement>,
}

enum State {
    Locked,
    Creating { new: Box<NewVault>, entry: Box<VaultEntry>, backups: Option<Option<PathBuf>> },
    Recovering(Box<Recovery>),
    Open(Box<Open>),
}

pub struct App {
    pub(crate) dirs: Dirs,
    pub(crate) settings: Settings,
    pub(crate) seen: SeenFiles,
    pub(crate) trouble: Option<Trouble>,
    pub(crate) picked_backup: Option<PathBuf>,
    /// What went wrong with a place, and when.
    /// What the places looked like, or `None` to look at once.
    pub(crate) looked: Option<Looked>,
    pub(crate) place_trouble: BTreeMap<PathBuf, (PlaceProblem, i64)>,
    pub(crate) waiting: Option<Waiting>,
    /// A job for the places is running.
    pub(crate) sending: bool,
    pub(crate) notice: Option<Notice>,
    pub(crate) setup: Picked,
    /// Where the recovery key goes, if the user says so again.
    pub(crate) held_sheet: Option<PathBuf>,
    /// The file that the vault was moved away from, until the user decides about it.
    pub(crate) moved_from: Option<PathBuf>,
    pub(crate) browsers: Browsers,
    /// Chosen in the tray menu, until the page goes there.
    pub(crate) destination: Option<Destination>,
    state: State,
    throttle: Throttle,
    last_input: Instant,
    choose_kdf: fn() -> KdfParams,
    kdf: Option<KdfParams>,
}

impl App {
    /// `choose_kdf` picks the password hashing settings, and runs when they are first needed.
    pub fn new(dirs: Dirs, choose_kdf: fn() -> KdfParams) -> io::Result<Self> {
        for folder in [&dirs.data, &dirs.config] {
            fs::create_dir_all(folder)?;
            keep_private(folder)?;
        }
        fs::create_dir_all(dirs.vaults())?;
        fs::create_dir_all(dirs.backups())?;
        remove_leftovers(&dirs.vaults());
        remove_leftovers(&dirs.backups());
        Ok(Self {
            settings: Settings::load(&dirs.settings(), &dirs.vaults()),
            seen: SeenFiles::load(dirs.data.join("seen.json")),
            dirs,
            trouble: None,
            looked: None,
            place_trouble: BTreeMap::new(),
            waiting: None,
            sending: false,
            picked_backup: None,
            notice: None,
            setup: Picked::default(),
            held_sheet: None,
            moved_from: None,
            browsers: Browsers::default(),
            destination: None,
            state: State::Locked,
            throttle: Throttle::default(),
            last_input: Instant::now(),
            choose_kdf,
            kdf: None,
        })
    }

    pub(crate) fn screen(&self) -> Screen {
        match &self.state {
            State::Creating { .. } | State::Recovering(_) => Screen::ConfirmKey,
            State::Open(open) if open.replacement.is_some() => Screen::ConfirmKey,
            State::Open(_) => Screen::Open,
            State::Locked if self.settings.vaults.is_empty() => Screen::Welcome,
            State::Locked => Screen::Locked,
        }
    }

    pub fn status(&self) -> Status {
        let open = self.open().ok();
        Status {
            screen: self.screen(),
            vaults: self.settings.vaults.iter().map(VaultView::from).collect(),
            current: self.settings.current as u32,
            notice: self.notice,
            older_file: open.is_some_and(|open| open.older_file),
            history_limit: open.and_then(|open| match open.vault.history_limit() {
                HistoryLimit::R10 => Some(10),
                HistoryLimit::R25 => Some(25),
                HistoryLimit::R50 => Some(50),
                HistoryLimit::R100 => Some(100),
                HistoryLimit::Unlimited => None,
            }),
            preferences: self.settings.preferences.clone(),
            backup: self.backup_status(),
            pairing: self.pairing(),
            wish: self.wish(),
        }
    }

    // Vault files

    /// Chooses which vault the lock screen opens.
    pub fn select_vault(&mut self, index: usize) -> Result<(), AppError> {
        self.require_locked()?;
        if index >= self.settings.vaults.len() {
            return Err(AppError::invalid("That vault is no longer in the list."));
        }
        self.settings.current = index;
        self.notice = None;
        self.save_settings()
    }

    /// Adds a vault file that the user picked, and selects it.
    pub fn add_vault(&mut self, path: PathBuf) -> Result<(), AppError> {
        self.require_locked()?;
        if path.to_str().is_none() {
            return Err(AppError::invalid("Yaksha can't use this file name. Rename the file."));
        }
        self.settings.select(VaultEntry::new(path));
        self.notice = None;
        self.save_settings()
    }

    /// Takes the selected vault off the list. The file stays where it is.
    pub fn forget_vault(&mut self) -> Result<(), AppError> {
        self.require_locked()?;
        if self.settings.current().is_some() {
            self.settings.vaults.remove(self.settings.current);
            self.settings.current = 0;
        }
        self.notice = None;
        self.save_settings()
    }

    // Opening

    /// Prepares a new vault. Nothing is saved until `confirm_key`.
    pub fn create(&mut self, name: &str, password: &str) -> Result<(), AppError> {
        self.require_locked()?;
        let name = name.trim();
        if name.is_empty() || name.chars().count() > 60 || name.contains(char::is_control) {
            return Err(AppError::invalid("Give the vault a name of up to 60 characters."));
        }
        let path = self.new_vault_path(&self.setup_vault_folder(), name)?;
        let new = Box::new(NewVault::prepare(password, self.kdf())?);
        let entry = Box::new(VaultEntry { name: name.into(), ..VaultEntry::new(path) });
        let backups = self.setup.backups.clone();
        self.enter(State::Creating { new, entry, backups });
        Ok(())
    }

    pub fn unlock(&mut self, password: &str) -> Result<(), AppError> {
        self.require_locked()?;
        let path = self.selected()?.path.clone();
        let opened = self.guarded(|app| Ok(Vault::open(&path, password, &app.seen.at(&path))?))?;
        self.opened(opened.vault, opened.older_than_seen)
    }

    /// Opens the vault with its recovery key. `confirm_key` must follow, for a new one.
    pub fn recover(&mut self, recovery_key: &str, new_password: &str) -> Result<(), AppError> {
        self.require_locked()?;
        let path = self.selected()?.path.clone();
        let (key, kdf) = (keys::plain_dashes(recovery_key), self.kdf());
        let recovery = self.guarded(|_| Ok(Recovery::begin(&path, &key, new_password, kdf)?))?;
        self.enter(State::Recovering(Box::new(recovery)));
        Ok(())
    }

    // The new recovery key

    pub fn pending_key(&self) -> Result<PendingKey, AppError> {
        let (purpose, key) = match &self.state {
            State::Creating { new, .. } => (KeyPurpose::Create, new.recovery_display()),
            State::Recovering(recovery) => (KeyPurpose::Recover, recovery.recovery_display()),
            State::Open(open) => match &open.replacement {
                Some(new) => (KeyPurpose::Replace, new.recovery_display()),
                None => return Err(no_key()),
            },
            State::Locked => return Err(no_key()),
        };
        let vault_name = match &self.state {
            State::Creating { entry, .. } => entry.name.clone(),
            _ => self.selected()?.name.clone(),
        };
        Ok(PendingKey { purpose, vault_name, key })
    }

    pub fn check_key(&self, typed: &str) -> Result<KeyCheck, AppError> {
        Ok(keys::check(&self.pending_key()?.key, typed))
    }

    /// Saves the new vault, or the new password and keys, if the typed key is right.
    pub fn confirm_key(&mut self, typed: &str) -> Result<(), AppError> {
        let typed = keys::plain_dashes(typed);
        let matches = match &self.state {
            State::Creating { new, .. } => new.recovery_matches(&typed),
            State::Recovering(recovery) => recovery.recovery_matches(&typed),
            State::Open(open) => match &open.replacement {
                Some(new) => new.recovery_matches(&typed),
                None => return Err(no_key()),
            },
            State::Locked => return Err(no_key()),
        };
        if !matches {
            return Err(VaultError::RecoveryMismatch.into());
        }
        if let State::Open(open) = &mut self.state {
            let Some(mut new) = open.replacement.take() else { return Err(no_key()) };
            let keys = open.vault.keys_around(&mut new);
            self.relock_history(keys);
            self.change(|vault| vault.commit_replacement(new, &typed))?;
            // Somebody may know the old password, which opens the old copies.
            self.replace_all_copies(now());
            self.use_relocked_history();
            return self.save_settings();
        }
        // The user has written the key down by now. A drive that is gone must not cost that work.
        if let State::Creating { entry, backups, .. } = &self.state {
            check_folder(entry.folder())?;
            backups.iter().flatten().try_for_each(|folder| check_folder(folder))?;
        }
        match std::mem::replace(&mut self.state, State::Locked) {
            State::Creating { new, entry, backups } => {
                let vault = new.confirm(&typed, &entry.path)?;
                self.settings.select(*entry);
                if let Some(folder) = backups.flatten()
                    && !self.place_folders().contains(&folder)
                {
                    self.look_now(&folder);
                    self.settings.places.push(folder);
                }
                self.setup = Picked::default();
                self.opened(vault, false)
            }
            State::Recovering(mut recovery) => {
                let keys = recovery.keys_around();
                self.relock_history(keys);
                let path = self.selected()?.path.clone();
                let older = recovery.older_than_seen(&self.seen.at(&path));
                let vault = recovery.finish(&typed)?;
                self.opened(vault, older)?;
                self.use_relocked_history();
                Ok(())
            }
            State::Locked | State::Open(_) => Err(no_key()),
        }
    }

    /// Gives up the new key. Nothing was saved, so the old password and key still work.
    pub fn cancel_key(&mut self) {
        if let State::Open(open) = &mut self.state {
            open.replacement = None;
        } else {
            self.state = State::Locked;
        }
        self.notice = None;
        self.touch();
    }

    /// The file of the vault that the new recovery key is for.
    pub(crate) fn pending_vault_path(&self) -> Result<&Path, AppError> {
        self.pending_key()?;
        match &self.state {
            State::Creating { entry, .. } => Ok(&entry.path),
            _ => Ok(&self.selected()?.path),
        }
    }

    // Locking

    /// Closes the vault. Returns whether there was anything to close.
    pub fn lock(&mut self, reason: LockReason) -> bool {
        let cancelled = self.pending_key().ok().map(|key| key.purpose);
        let was_locked = matches!(self.state, State::Locked);
        self.state = State::Locked;
        (self.held_sheet, self.moved_from) = (None, None);
        self.destination = None;
        self.browsers.locked();
        if !was_locked {
            self.notice = Some(match cancelled {
                Some(KeyPurpose::Create) => Notice::SetupCancelled,
                Some(_) => Notice::KeyChangeCancelled,
                None => Notice::Locked(reason),
            });
        }
        !was_locked
    }

    /// What closing the window should do now.
    pub fn closing(&mut self) -> Closing {
        let keep = self.settings.preferences.keep_running;
        // Without a vault there is nothing to wait for, and a new key must not stay around.
        if !keep || matches!(self.status().screen, Screen::Welcome | Screen::ConfirmKey) {
            return Closing::Quit;
        }
        if !self.settings.closing_explained {
            // Noted before it is shown, so that the next try closes the window in any case.
            self.settings.closing_explained = true;
            let _ = self.save_settings();
            return Closing::Explain;
        }
        self.destination = None;
        Closing::Hide
    }

    /// Notes that the user did something.
    pub fn touch(&mut self) {
        self.last_input = Instant::now();
    }

    /// Time left before the vault locks by itself. `None` if it is locked or never does.
    pub fn locks_in(&self, now: Instant) -> Option<Duration> {
        if matches!(self.state, State::Locked) {
            return None;
        }
        let limit = Duration::from_secs(self.settings.preferences.lock_after?.into());
        let limit = if self.pending_key().is_ok() { limit.max(KEY_TIME) } else { limit };
        Some(limit.saturating_sub(now.saturating_duration_since(self.last_input)))
    }

    /// The monitors went dark. Without a time limit, this is what locks. With one, the user chose
    /// how long the vault stays open. Returns whether it locked.
    pub fn screen_off(&mut self) -> bool {
        self.settings.preferences.lock_after.is_none() && self.lock(LockReason::ScreenOff)
    }

    /// Locks if the time is up. Returns whether it did.
    pub fn tick(&mut self, now: Instant) -> bool {
        self.locks_in(now).is_some_and(|left| left.is_zero()) && self.lock(LockReason::Idle)
    }

    // Settings

    pub fn preferences(&self) -> &Preferences {
        &self.settings.preferences
    }

    pub fn update_preferences(&mut self, new: Preferences) -> Result<(), AppError> {
        new.check()?;
        self.touch();
        self.settings.preferences = new;
        self.save_settings()
    }

    pub fn window_size(&self) -> WindowSize {
        self.settings.window
    }

    /// A size that can't be right is ignored. So is a failure, because nobody waits for this.
    pub fn remember_window(&mut self, size: WindowSize) {
        self.settings.set_window(size);
        let _ = self.save_settings();
    }

    /// Changes the master password. If someone else may know the old one, every key is replaced
    /// too, and `confirm_key` must follow. Returns whether it must.
    pub fn change_password(
        &mut self,
        current: &str,
        new: &str,
        may_be_known: bool,
    ) -> Result<bool, AppError> {
        self.open()?;
        let kdf = self.kdf();
        self.guarded(|app| {
            let open = app.open_mut()?;
            if may_be_known {
                open.replacement = Some(open.vault.prepare_full_replacement(current, new, kdf)?);
            } else {
                open.vault.change_password(current, new, kdf)?;
            }
            Ok(())
        })?;
        self.record_seen();
        Ok(may_be_known)
    }

    /// Lowering the limit removes older versions at once, so the page asks first.
    pub fn set_history_limit(&mut self, limit: Option<u32>) -> Result<(), AppError> {
        let limit = match limit {
            Some(10) => HistoryLimit::R10,
            Some(25) => HistoryLimit::R25,
            Some(50) => HistoryLimit::R50,
            Some(100) => HistoryLimit::R100,
            None => HistoryLimit::Unlimited,
            Some(_) => return Err(AppError::invalid("That setting isn't allowed.")),
        };
        self.change(|vault| vault.set_history_limit(limit))
    }

    /// The user read the warning about an older file and wants to go on.
    pub fn accept_older_file(&mut self) -> Result<(), AppError> {
        self.open_mut()?.older_file = false;
        Ok(())
    }

    // Shared by the other parts

    pub(crate) fn open(&self) -> Result<&Open, AppError> {
        match &self.state {
            State::Open(open) => Ok(open),
            _ => Err(AppError::locked()),
        }
    }

    pub(crate) fn open_mut(&mut self) -> Result<&mut Open, AppError> {
        self.touch();
        self.open_quietly()
    }

    /// For work that the app does by itself, which must not put off the automatic lock.
    pub(crate) fn open_quietly(&mut self) -> Result<&mut Open, AppError> {
        match &mut self.state {
            State::Open(open) => Ok(open),
            _ => Err(AppError::locked()),
        }
    }

    /// Saves a change and notes the new version of the file.
    pub(crate) fn change<T>(
        &mut self,
        save: impl FnOnce(&mut Vault) -> Result<T, VaultError>,
    ) -> Result<T, AppError> {
        let value = save(&mut self.open_mut()?.vault)?;
        self.record_seen();
        Ok(value)
    }

    /// Runs something that checks a password or recovery key, and slows down repeated mistakes.
    pub(crate) fn guarded<T>(
        &mut self,
        check: impl FnOnce(&mut Self) -> Result<T, AppError>,
    ) -> Result<T, AppError> {
        self.throttle.check(Instant::now())?;
        let result = check(self);
        self.throttle.note(&result, Instant::now());
        self.touch();
        result
    }

    pub(crate) fn require_locked(&self) -> Result<(), AppError> {
        if matches!(self.state, State::Locked) {
            return Ok(());
        }
        Err(AppError::invalid("Lock the vault first."))
    }

    pub(crate) fn selected(&self) -> Result<&VaultEntry, AppError> {
        self.settings.current().ok_or_else(|| AppError::invalid("Choose a vault first."))
    }

    /// Call it only with an open vault, which is always the selected one.
    pub(crate) fn history_state(&mut self) -> &mut HistoryState {
        &mut self.settings.current_mut().expect("an open vault is selected").history
    }

    pub(crate) fn save_settings(&self) -> Result<(), AppError> {
        write_json(&self.dirs.settings(), &self.settings).map_err(|_| {
            AppError::new(Code::Other, "Yaksha couldn't save its settings. Is the disk full?")
        })
    }

    /// An unused file name for a vault called `name`.
    pub(crate) fn new_vault_path(&self, folder: &Path, name: &str) -> Result<PathBuf, AppError> {
        let stem = file_stem(name);
        for number in 1..1000 {
            let number = if number == 1 { String::new() } else { format!(" {number}") };
            let path = folder.join(format!("{stem}{number}.yaksha"));
            if !path.try_exists().unwrap_or(true) {
                return Ok(path);
            }
        }
        Err(AppError::invalid("There are too many vaults with this name. Choose another."))
    }

    fn opened(&mut self, vault: Vault, older_file: bool) -> Result<(), AppError> {
        let id = hex(vault.id());
        self.enter(State::Open(Box::new(Open {
            vault,
            health: HealthCache::default(),
            older_file,
            replacement: None,
        })));
        self.record_seen();
        (self.trouble, self.waiting) = (None, None);
        if let Some(entry) = self.settings.current_mut() {
            entry.id = Some(id);
        }
        // The vault is open, so a failure here must not look like a failed unlock.
        let _ = self.save_settings();
        Ok(())
    }

    fn enter(&mut self, state: State) {
        self.state = state;
        self.notice = None;
        self.touch();
    }

    pub(crate) fn record_seen(&self) {
        if let (Ok(open), Ok(entry)) = (self.open(), self.selected()) {
            open.vault.record_seen(&self.seen.at(&entry.path));
        }
    }

    fn kdf(&mut self) -> KdfParams {
        *self.kdf.get_or_insert_with(self.choose_kdf)
    }
}

impl Dirs {
    pub(crate) fn vaults(&self) -> PathBuf {
        self.data.join("vaults")
    }

    pub(crate) fn backups(&self) -> PathBuf {
        self.data.join("backups")
    }

    fn settings(&self) -> PathBuf {
        self.config.join("settings.json")
    }
}

impl From<&VaultEntry> for VaultView {
    fn from(entry: &VaultEntry) -> Self {
        Self { name: entry.name.clone(), location: entry.path.to_string_lossy().into_owned() }
    }
}

fn no_key() -> AppError {
    AppError::invalid("There is no new recovery key to confirm.")
}

/// Vault and backup names are not encrypted, so other users of the computer should not see them.
fn keep_private(folder: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(folder, fs::Permissions::from_mode(0o700))?;
    }
    #[cfg(not(unix))]
    let _ = folder;
    Ok(())
}

/// A file name that every system accepts.
pub(crate) fn file_stem(name: &str) -> String {
    let allowed = |c: char| c.is_alphanumeric() || " -_".contains(c);
    let clean: String = name.chars().map(|c| if allowed(c) { c } else { ' ' }).take(60).collect();
    let clean = clean.split_whitespace().collect::<Vec<_>>().join(" ");
    let reserved = ["con", "prn", "aux", "nul", "com", "lpt"];
    let base = clean.trim_end_matches(|c: char| c.is_ascii_digit()).to_lowercase();
    if clean.is_empty() || reserved.contains(&base.as_str()) {
        return format!("Vault {clean}").trim_end().into();
    }
    clean
}

/// Unix seconds.
pub(crate) fn now() -> i64 {
    let elapsed = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    i64::try_from(elapsed.as_secs()).unwrap_or(i64::MAX)
}

/// Text that leaves the app only through the clipboard.
pub type CopyText = Zeroizing<String>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_names_suit_every_system() {
        assert_eq!(file_stem("Family / home: 2027?"), "Family home 2027");
        assert_eq!(file_stem("../../etc"), "etc");
        assert_eq!(file_stem("यक्ष"), file_stem("यक्ष"));
        assert_eq!(file_stem("con"), "Vault con");
        assert_eq!(file_stem("LPT1"), "Vault LPT1");
        assert_eq!(file_stem("..."), "Vault");
    }
}
