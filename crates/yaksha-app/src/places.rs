//! Where the vault, its backups and the recovery key file are kept.

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::app::App;
use crate::keys::KeyPurpose;
use crate::settings::VaultEntry;
use crate::{AppError, Code, page_types};

page_types! {
    /// Where setup puts things. The page shows this, and cannot send a path back.
    #[derive(Debug, Serialize)]
    pub struct SetupPlaces {
        pub vault: Place,
        pub backups: Place,
        /// A broken disk would take the vault and its backups.
        pub same_disk: bool,
    }

    #[derive(Debug, Serialize)]
    pub struct Place {
        pub path: String,
        /// The app's own folder.
        pub own: bool,
        /// The service that seems to copy this folder to the internet.
        pub synced: Option<String>,
    }

    /// Why the file with the recovery key should be somewhere else.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
    #[serde(rename_all = "snake_case")]
    pub enum SheetRisk {
        BesideVault,
        InBackups,
        Synced,
    }
}

/// Folders picked during setup. `None` is the app's own.
#[derive(Debug, Default, Clone)]
pub(crate) struct Picked {
    pub(crate) vault: Option<PathBuf>,
    /// `None` outside means that nothing was picked, so the present folder stays.
    pub(crate) backups: Option<Option<PathBuf>>,
}

impl App {
    /// Where a new vault called `name` and its backups would go.
    pub fn setup_places(&self, name: &str) -> Result<SetupPlaces, AppError> {
        let vault = self.new_vault_path(&self.setup_vault_folder(), name)?;
        let backups = self.setup_backup_folder();
        Ok(SetupPlaces {
            same_disk: same_disk(&vault, &backups),
            vault: Place::new(&vault, self.setup.vault.is_none()),
            backups: Place::new(&backups, backups == self.dirs.backups()),
        })
    }

    /// Forgets what was picked in a setup that was given up.
    pub fn start_setup(&mut self) {
        self.setup = Picked::default();
    }

    pub fn set_setup_vault(&mut self, folder: Option<PathBuf>) -> Result<(), AppError> {
        self.require_locked()?;
        folder.as_deref().map(check_folder).transpose()?;
        self.setup.vault = folder;
        Ok(())
    }

    pub fn set_setup_backups(&mut self, folder: Option<PathBuf>) -> Result<(), AppError> {
        self.require_locked()?;
        folder.as_deref().map(check_folder).transpose()?;
        self.setup.backups = Some(folder);
        Ok(())
    }

    pub(crate) fn setup_vault_folder(&self) -> PathBuf {
        self.setup.vault.clone().unwrap_or_else(|| self.dirs.vaults())
    }

    fn setup_backup_folder(&self) -> PathBuf {
        match &self.setup.backups {
            Some(picked) => picked.clone().unwrap_or_else(|| self.dirs.backups()),
            None => self.settings.places.first().cloned().unwrap_or_else(|| self.dirs.backups()),
        }
    }

    /// Notes where the user wants the recovery key, and returns what speaks against it.
    pub fn hold_sheet(&mut self, file: PathBuf) -> Result<Option<SheetRisk>, AppError> {
        let creating = self.pending_key()?.purpose == KeyPurpose::Create;
        let vault = self.pending_vault_path()?.to_path_buf();
        let mut backups = self.place_folders();
        if creating {
            backups.push(self.setup_backup_folder());
        }
        let parent = |path: &Path| real(path.parent().unwrap_or(path));
        let (folder, vault) = (parent(&file), parent(&vault));
        let risk = if folder == vault {
            Some(SheetRisk::BesideVault)
        } else if backups.iter().any(|backups| folder.starts_with(real(backups))) {
            Some(SheetRisk::InBackups)
        } else {
            synced(&file).map(|_| SheetRisk::Synced)
        };
        self.held_sheet = Some(file);
        Ok(risk)
    }

    /// The file from `hold_sheet`, once.
    pub fn held_sheet(&mut self) -> Option<PathBuf> {
        self.held_sheet.take()
    }

    /// Moves the open vault to another folder. The old file stays until `remove_moved_file`.
    pub fn move_vault(&mut self, folder: &Path) -> Result<(), AppError> {
        if self.pending_key().is_ok() {
            return Err(AppError::invalid("Confirm or cancel the new recovery key first."));
        }
        self.open_mut()?;
        check_folder(folder)?;
        let old = self.selected()?.path.clone();
        if old.parent().map(real) == Some(real(folder)) {
            return Err(AppError::invalid("The vault is already in that folder."));
        }
        let new = folder.join(old.file_name().unwrap_or(OsStr::new("Vault.yaksha")));
        if new.try_exists().unwrap_or(true) {
            let message = "That folder already has a file with the vault's name. Choose another.";
            return Err(AppError::invalid(message));
        }
        // Checked against the old file, which closes only when the new one is open.
        let moved = self.open()?.vault.copy_and_open(&new)?;
        self.open_mut()?.vault = moved;
        if let Some(entry) = self.settings.current_mut() {
            entry.path = new;
        }
        self.record_seen();
        self.moved_from = Some(old);
        self.save_settings()
    }

    /// Deletes the file that the vault was moved away from.
    pub fn remove_moved_file(&mut self) -> Result<(), AppError> {
        self.open_mut()?;
        let Some(old) = self.moved_from.take() else {
            return Err(AppError::invalid("There is no old vault file to remove."));
        };
        // Never the last one, whatever happened in between.
        if !self.selected()?.path.is_file() || self.selected()?.path == old {
            return Err(AppError::invalid(
                "The moved vault file is missing, so the old one stays.",
            ));
        }
        fs::remove_file(&old).map_err(|_| {
            AppError::new(Code::Other, "Yaksha couldn't remove the old file. It is still there.")
        })
    }
}

impl Place {
    fn new(path: &Path, own: bool) -> Self {
        Self { path: path.to_string_lossy().into_owned(), own, synced: synced(path) }
    }
}

impl VaultEntry {
    pub(crate) fn folder(&self) -> &Path {
        self.path.parent().unwrap_or(&self.path)
    }
}

/// Finds out now rather than after the recovery key is written down.
pub(crate) fn check_folder(folder: &Path) -> Result<(), AppError> {
    if folder.to_str().is_none() {
        return Err(AppError::invalid("Yaksha can't use this folder name. Choose another."));
    }
    if !folder.is_dir() {
        let message = "Yaksha can't find that folder. Is its drive connected?";
        return Err(AppError::new(Code::MissingFile, message));
    }
    tempfile::tempfile_in(folder).map(drop).map_err(|_| {
        AppError::new(Code::Other, "Yaksha can't save anything in that folder. Choose another.")
    })
}

pub(crate) fn real(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}

/// Whether both are on one disk, as far as the system says. A missing folder says nothing.
pub(crate) fn same_disk(vault: &Path, backups: &Path) -> bool {
    Look::at(backups).same_disk(vault)
}

/// What a folder for backups looks like. Asking can take long, for example if a network drive
/// does not answer, so the app remembers the last answer instead of waiting for a new one.
#[derive(Debug, Clone, Default)]
pub(crate) struct Look {
    pub(crate) there: bool,
    disk: Option<Disk>,
}

impl Look {
    pub(crate) fn at(folder: &Path) -> Self {
        Self { there: folder.is_dir(), disk: disk(folder) }
    }

    pub(crate) fn same_disk(&self, vault: &Path) -> bool {
        self.disk.is_some() && disk(vault.parent().unwrap_or(vault)) == self.disk
    }
}

/// Looks at the places without holding the app. Hand the result to `App::looked`.
pub struct LookJob(Vec<PathBuf>);

/// What the places looked like.
#[derive(Default)]
pub struct Looked(BTreeMap<PathBuf, Look>);

impl LookJob {
    pub fn run(self) -> Looked {
        Looked(self.0.into_iter().map(|folder| (folder.clone(), Look::at(&folder))).collect())
    }
}

impl App {
    pub fn look_job(&self) -> LookJob {
        LookJob(self.settings.places.clone())
    }

    /// From the first call on, the app no longer looks at places by itself. A place that is not
    /// in `looked` counts as away.
    pub fn looked(&mut self, looked: Looked) {
        self.looked = Some(looked);
    }

    pub(crate) fn look(&self, folder: &Path) -> Look {
        match &self.looked {
            Some(looked) if *folder != self.dirs.backups() => {
                looked.0.get(folder).cloned().unwrap_or_default()
            }
            _ => Look::at(folder),
        }
    }

    /// The user just chose this folder, so it answers.
    pub(crate) fn look_now(&mut self, folder: &Path) {
        if let Some(looked) = &mut self.looked {
            looked.0.insert(folder.to_owned(), Look::at(folder));
        }
    }

    /// The places that are connected, the app's own folder first.
    pub(crate) fn places_there(&self) -> Vec<PathBuf> {
        let mut folders = self.place_folders();
        let own = self.dirs.backups();
        folders.retain(|folder| *folder == own || self.look(folder).there);
        folders
    }
}

#[cfg(unix)]
type Disk = u64;
#[cfg(not(unix))]
type Disk = std::ffi::OsString;

#[cfg(unix)]
fn disk(folder: &Path) -> Option<Disk> {
    use std::os::unix::fs::MetadataExt;
    fs::metadata(folder).ok().map(|data| data.dev())
}

/// The drive letter or network share.
#[cfg(not(unix))]
fn disk(folder: &Path) -> Option<Disk> {
    let first = folder.canonicalize().ok()?;
    first.components().next().map(|part| part.as_os_str().to_ascii_uppercase())
}

/// Recognises the usual folder names of these services, and what some leave in their folders.
fn synced(path: &Path) -> Option<String> {
    const NAMES: [(&str, &str); 13] = [
        ("dropbox", "Dropbox"),
        ("onedrive", "OneDrive"),
        ("google drive", "Google Drive"),
        ("googledrive", "Google Drive"),
        ("my drive", "Google Drive"),
        ("icloud", "iCloud"),
        ("iclouddrive", "iCloud"),
        ("com~apple~clouddocs", "iCloud"),
        ("nextcloud", "Nextcloud"),
        ("owncloud", "ownCloud"),
        ("pcloud", "pCloud"),
        ("syncthing", "Syncthing"),
        ("proton drive", "Proton Drive"),
    ];
    let named = path
        .parent()?
        .components()
        .chain(path.extension().is_none().then(|| path.components().next_back()).flatten());
    for part in named {
        let part = part.as_os_str().to_string_lossy().to_lowercase();
        if let Some((_, name)) = NAMES.iter().find(|(name, _)| {
            // Also "OneDrive - Work" and "Dropbox (Personal)".
            let rest = part.strip_prefix(name);
            rest.is_some_and(|rest| !rest.starts_with(char::is_alphanumeric))
        }) {
            return Some((*name).into());
        }
    }
    let marked = |mark: &str| path.ancestors().any(|folder| folder.join(mark).exists());
    marked(".stfolder").then(|| "Syncthing".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn synced_folders_are_recognised() {
        let name = |path: &str| synced(Path::new(path));
        assert_eq!(name("/home/a/Dropbox/keys/Home.yaksha").as_deref(), Some("Dropbox"));
        assert_eq!(name("/home/a/OneDrive - Work").as_deref(), Some("OneDrive"));
        assert_eq!(
            name("/Users/a/Library/Mobile Documents/com~apple~CloudDocs").as_deref(),
            Some("iCloud")
        );
        // A vault may be called anything.
        assert_eq!(name("/home/a/vaults/Dropbox.yaksha"), None);
        assert_eq!(name("/home/a/Documents"), None);
        assert_eq!(name("/home/a/My drivers"), None);
    }

    #[test]
    fn disks_are_compared() {
        let folder = tempfile::tempdir().unwrap();
        assert!(same_disk(&folder.path().join("a.yaksha"), folder.path()));
        assert!(!same_disk(&folder.path().join("a.yaksha"), &folder.path().join("missing")));
    }
}
