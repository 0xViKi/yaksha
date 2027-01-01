//! Scheduled copies of the vault, testing them and restoring them.

use std::cmp::Reverse;
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use time::macros::format_description;
use time::{OffsetDateTime, PrimitiveDateTime, format_description::BorrowedFormatItem};
use yaksha_vault::{CopyReport, restore_copy, restore_copy_with_recovery_key};

use crate::app::{App, Notice, file_stem, now};
use crate::keys::plain_dashes;
use crate::places::{check_folder, same_disk};
use crate::settings::{LastBackup, VaultEntry};
use crate::{AppError, Code, page_types};

/// Seconds between automatic backups.
const EVERY: i64 = 900;
/// Seconds before trying again after a failure.
const RETRY: i64 = 60;
const DAY: i64 = 86_400;
/// UTC, so that a change of time zone or summer time cannot reorder backups.
const STAMP: &[BorrowedFormatItem<'_>] =
    format_description!("[year]-[month]-[day] [hour]-[minute]-[second]");
const STAMP_LENGTH: usize = 19;

page_types! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
    #[serde(rename_all = "snake_case")]
    pub enum BackupKind {
        /// Made by the timer, and removed when it gets old.
        Automatic,
        /// Made by the user, and never removed.
        Manual,
    }

    #[derive(Debug, Clone, PartialEq, Eq, Serialize)]
    pub struct BackupView {
        /// The file name, which also identifies it.
        pub file: String,
        pub kind: BackupKind,
        #[cfg_attr(test, ts(type = "number"))]
        pub made: i64,
        #[cfg_attr(test, ts(type = "number"))]
        pub bytes: u64,
    }

    #[derive(Debug, Serialize)]
    pub struct BackupStatus {
        pub folder: String,
        pub own_folder: bool,
        /// A broken disk would take the vault and its backups.
        pub same_disk: bool,
        #[cfg_attr(test, ts(type = "number | null"))]
        pub last: Option<i64>,
        /// Why the last try failed.
        pub problem: Option<String>,
        /// The name of the file the user picked, if any.
        pub picked: Option<String>,
    }

    #[derive(Debug, Clone, Deserialize)]
    #[serde(tag = "kind", content = "value", rename_all = "snake_case")]
    #[cfg_attr(test, derive(Serialize))]
    pub enum BackupSource {
        /// A file name from the list.
        Listed(String),
        /// The file the user picked with the system's file picker.
        Picked,
    }

    /// What a backup holds.
    #[derive(Debug, PartialEq, Eq, Serialize)]
    pub struct Report {
        pub items: u32,
        /// The newest change in it, or `None` if it is empty.
        #[cfg_attr(test, ts(type = "number | null"))]
        pub last_modified: Option<i64>,
    }
}

pub(crate) struct Trouble {
    at: i64,
    message: String,
}

impl App {
    pub(crate) fn backup_status(&self) -> BackupStatus {
        let picked = self.picked_backup.as_deref().and_then(Path::file_name);
        let folder = self.backup_folder();
        BackupStatus {
            same_disk: self.selected().is_ok_and(|entry| same_disk(&entry.path, &folder)),
            folder: folder.to_string_lossy().into_owned(),
            own_folder: self.settings.backup_folder.is_none(),
            last: self.settings.current().and_then(|entry| entry.last_backup).map(|b| b.at),
            problem: self.trouble.as_ref().map(|trouble| trouble.message.clone()),
            picked: picked.map(|name| name.to_string_lossy().into_owned()),
        }
    }

    /// Keeps future backups in `folder`, or in the app's own folder.
    pub fn set_backup_folder(&mut self, folder: Option<PathBuf>) -> Result<(), AppError> {
        self.open_mut()?;
        folder.as_deref().map(check_folder).transpose()?;
        self.settings.backup_folder = folder;
        self.trouble = None;
        // Forces a copy into the new folder soon, even if nothing changes.
        if let Some(entry) = self.settings.current_mut() {
            entry.last_backup = None;
        }
        self.save_settings()
    }

    pub fn backup_now(&mut self) -> Result<Report, AppError> {
        self.open_mut()?;
        self.back_up(BackupKind::Manual, now())
    }

    /// Makes a copy if something changed and the last one is old enough. Returns whether it tried.
    pub fn backup_if_due(&mut self, now: i64) -> bool {
        let Ok(open) = self.open() else { return false };
        let generation = open.vault.generation();
        let last = self.settings.current().and_then(|entry| entry.last_backup);
        // A time in the future means that the clock was wrong, so it says nothing.
        let recent = |at: i64, wait: i64| (0..wait).contains(&(now - at));
        let due = self.settings.preferences.automatic_backups
            && last.is_none_or(|last| last.generation != generation && !recent(last.at, EVERY))
            && !self.trouble.as_ref().is_some_and(|trouble| recent(trouble.at, RETRY));
        if due {
            let _ = self.back_up(BackupKind::Automatic, now);
        }
        due
    }

    /// Backups of the selected vault, newest first.
    pub fn backups(&self) -> Result<Vec<BackupView>, AppError> {
        let Some(id) = self.selected()?.id.as_deref() else { return Ok(vec![]) };
        let files = fs::read_dir(self.backup_folder()).map_err(|_| missing_folder())?;
        let mut backups: Vec<BackupView> = files
            .flatten()
            .filter_map(|file| {
                let name = file.file_name().into_string().ok()?;
                let (kind, made) = parse_name(&name, id)?;
                let data = file.metadata().ok().filter(|data| data.is_file())?;
                Some(BackupView { file: name, kind, made, bytes: data.len() })
            })
            .collect();
        backups.sort_by_key(|backup| Reverse((backup.made, backup.kind)));
        Ok(backups)
    }

    /// Remembers a backup file that the user picked.
    pub fn pick_backup(&mut self, path: PathBuf) {
        self.picked_backup = Some(path);
    }

    /// Restores a backup to a temporary file to prove that it works, then removes that file.
    pub fn test_backup(
        &mut self,
        source: &BackupSource,
        secret: &str,
        recovery_key: bool,
    ) -> Result<Report, AppError> {
        let backup = self.backup_path(source)?;
        let folder = tempfile::Builder::new()
            .prefix(".test-")
            .tempdir_in(self.dirs.vaults())
            .map_err(|_| AppError::new(Code::Other, "Yaksha couldn't make a temporary file."))?;
        let target = folder.path().join("test.yaksha");
        self.guarded(|_| copy_back(&backup, &target, secret, recovery_key))
    }

    /// Restores a backup as a new vault and selects it. No other vault is changed.
    pub fn restore_backup(
        &mut self,
        source: &BackupSource,
        secret: &str,
        recovery_key: bool,
    ) -> Result<Report, AppError> {
        self.require_locked()?;
        let backup = self.backup_path(source)?;
        let known = match source {
            BackupSource::Listed(_) => self.settings.current().map(|entry| entry.name.clone()),
            BackupSource::Picked => None,
        };
        let name = known.unwrap_or_else(|| {
            let stem = backup.file_stem().unwrap_or_default().to_string_lossy().into_owned();
            stem.split(" backup ").next().unwrap_or_default().to_owned()
        });
        let name = name.split(" (restored").next().unwrap_or_default().trim();
        let day = date(now()).date();
        let path = self.new_vault_path(&self.dirs.vaults(), &format!("{name} restored {day}"))?;
        let report = self.guarded(|_| copy_back(&backup, &path, secret, recovery_key))?;
        self.seen.allow_older(&path);
        let name = format!("{name} (restored {day})");
        self.settings.select(VaultEntry { name, ..VaultEntry::new(path) });
        self.picked_backup = None;
        self.notice = Some(Notice::Restored);
        self.save_settings()?;
        Ok(report)
    }

    pub(crate) fn backup_folder(&self) -> PathBuf {
        self.settings.backup_folder.clone().unwrap_or_else(|| self.dirs.backups())
    }

    fn backup_path(&self, source: &BackupSource) -> Result<PathBuf, AppError> {
        let gone = || AppError::new(Code::MissingFile, "That backup is no longer there.");
        match source {
            BackupSource::Picked => self.picked_backup.clone().ok_or_else(gone),
            BackupSource::Listed(file) => {
                let listed = self.backups()?.iter().any(|backup| backup.file == *file);
                if listed { Ok(self.backup_folder().join(file)) } else { Err(gone()) }
            }
        }
    }

    fn back_up(&mut self, kind: BackupKind, now: i64) -> Result<Report, AppError> {
        let result = self.copy_vault(kind, now);
        self.trouble = match &result {
            Ok(_) => None,
            Err(error) => Some(Trouble { at: now, message: error.message.clone() }),
        };
        result
    }

    fn copy_vault(&mut self, kind: BackupKind, now: i64) -> Result<Report, AppError> {
        let folder = self.backup_folder();
        // Not created here: a missing folder can mean that its drive is not connected.
        if !folder.is_dir() {
            return Err(missing_folder());
        }
        let vault = &self.open()?.vault;
        let id = crate::settings::hex(vault.id());
        let name = backup_name(&self.selected()?.name, &id, now, kind);
        let report = vault.copy_to(&folder.join(name))?;
        let generation = vault.generation();
        if let Some(entry) = self.settings.current_mut() {
            entry.last_backup = Some(LastBackup { generation, at: now });
        }
        self.save_settings()?;

        // The new copy is verified, so old ones may go.
        let automatic: Vec<BackupView> =
            self.backups()?.into_iter().filter(|b| b.kind == BackupKind::Automatic).collect();
        let times: Vec<i64> = automatic.iter().map(|backup| backup.made).collect();
        let expired = expired(&times, now);
        for backup in automatic.iter().filter(|backup| expired.contains(&backup.made)) {
            let _ = fs::remove_file(folder.join(&backup.file));
        }
        Ok(report.into())
    }
}

impl From<CopyReport> for Report {
    fn from(report: CopyReport) -> Self {
        let last_modified = (report.items > 0).then_some(report.last_modified);
        Self { items: report.items as u32, last_modified }
    }
}

fn copy_back(
    backup: &Path,
    target: &Path,
    secret: &str,
    recovery_key: bool,
) -> Result<Report, AppError> {
    let result = if recovery_key {
        restore_copy_with_recovery_key(backup, &plain_dashes(secret), target)
    } else {
        restore_copy(backup, secret, target)
    };
    result.map(Report::from).map_err(|error| {
        let error = AppError::from(error);
        let message = match error.code {
            Code::WrongPassword => "That password doesn't open this backup. Use the master password the vault had when the backup was made.",
            Code::MissingFile => "That backup is no longer there.",
            Code::Damaged => "This backup is damaged or isn't a Yaksha vault. Try another one.",
            _ => return error,
        };
        AppError::new(error.code, message)
    })
}

fn missing_folder() -> AppError {
    let message = "Yaksha can't find the backup folder. Is its drive connected?";
    AppError::new(Code::MissingFile, message)
}

fn backup_name(vault: &str, id: &str, made: i64, kind: BackupKind) -> String {
    let stamp = date(made).format(STAMP).unwrap_or_default();
    let kind = match kind {
        BackupKind::Automatic => "auto",
        BackupKind::Manual => "manual",
    };
    format!("{} backup {} {stamp} {kind}.yaksha", file_stem(vault), &id[..8])
}

/// Reads a name made by `backup_name` for this vault. Any other file is left alone.
fn parse_name(name: &str, id: &str) -> Option<(BackupKind, i64)> {
    let name = name.strip_suffix(".yaksha")?;
    let (rest, kind) = match name.strip_suffix(" auto") {
        Some(rest) => (rest, BackupKind::Automatic),
        None => (name.strip_suffix(" manual")?, BackupKind::Manual),
    };
    let (rest, stamp) = rest.split_at_checked(rest.len().checked_sub(STAMP_LENGTH)?)?;
    rest.strip_suffix(&format!(" backup {} ", id.get(..8)?)).filter(|name| !name.is_empty())?;
    let made = PrimitiveDateTime::parse(stamp, STAMP).ok()?;
    Some((kind, made.assume_utc().unix_timestamp()))
}

/// Which automatic backups to remove.
///
/// Kept are: everything from the last 24 hours, the last of each day for 30 days, of each week
/// for 12 weeks and of each month for 12 months, anything from the future, and the newest.
fn expired(times: &[i64], now: i64) -> BTreeSet<i64> {
    let mut newest_first: Vec<i64> = times.to_vec();
    newest_first.sort_unstable_by(|a, b| b.cmp(a));
    let (mut days, mut weeks, mut months) = (BTreeSet::new(), BTreeSet::new(), BTreeSet::new());
    let mut expired = BTreeSet::new();
    for (i, &made) in newest_first.iter().enumerate() {
        let (day, age) = (date(made).date(), now - made);
        let (year, week, _) = day.to_iso_week_date();
        // Each set gets every backup, so only the last one of a period counts as its first.
        let last_of_day = days.insert(day);
        let last_of_week = weeks.insert((year, week));
        let last_of_month = months.insert((day.year(), day.month() as u8));
        let keep = i == 0
            || age < DAY
            || last_of_day && age < 30 * DAY
            || last_of_week && age < 84 * DAY
            || last_of_month && age < 365 * DAY;
        if !keep {
            expired.insert(made);
        }
    }
    expired
}

fn date(unix: i64) -> OffsetDateTime {
    OffsetDateTime::from_unix_timestamp(unix).unwrap_or(OffsetDateTime::UNIX_EPOCH)
}

/// Removes files and test folders that a crash left behind. They are encrypted, but useless.
///
/// Only one copy of the app runs at a time, so nothing else is using them.
pub(crate) fn remove_leftovers(folder: &Path) {
    for file in fs::read_dir(folder).into_iter().flatten().flatten() {
        let name = file.file_name();
        let Some(name) = name.to_str() else { continue };
        let middle = name.strip_prefix(".yaksha-").and_then(|n| n.strip_suffix(".tmp"));
        if middle.is_some_and(|m| m.len() == 32 && m.bytes().all(|b| b.is_ascii_hexdigit())) {
            let _ = fs::remove_file(file.path());
        } else if name.starts_with(".test-") {
            let _ = fs::remove_dir_all(file.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "0123456789abcdef0123456789abcdef";
    const START: i64 = 1_798_800_000;

    #[test]
    fn names_are_read_back_and_others_ignored() {
        for kind in [BackupKind::Automatic, BackupKind::Manual] {
            let name = backup_name("Home: backup 2", ID, START, kind);
            assert_eq!(parse_name(&name, ID), Some((kind, START)));
            assert_eq!(parse_name(&name, &ID.replace('0', "f")), None);
            assert_eq!(parse_name(&format!("copy of {name}.bak"), ID), None);
        }
        for other in ["Home.yaksha", " auto.yaksha", "é auto.yaksha", "ééééééééééé manual.yaksha"]
        {
            assert_eq!(parse_name(other, ID), None);
        }
    }

    /// Two years of a copy every 15 minutes during two hours a day.
    #[test]
    fn old_backups_thin_out() {
        let mut kept: Vec<i64> = vec![];
        for slot in 0..730 * 96 {
            if slot % 96 >= 8 {
                continue;
            }
            let now = START + slot * 900;
            kept.push(now);
            let gone = expired(&kept, now);
            assert!(!gone.contains(&now));
            kept.retain(|made| !gone.contains(made));
        }
        let now = *kept.last().unwrap();
        let younger = |days: i64| kept.iter().filter(|made| now - *made < days * DAY).count();
        assert!((8..=16).contains(&younger(1)), "{}", younger(1));
        assert!((36..=46).contains(&younger(30)), "{}", younger(30));
        assert!((44..=56).contains(&younger(84)), "{}", younger(84));
        assert!((52..=66).contains(&kept.len()), "{}", kept.len());
        assert!(kept.iter().all(|made| now - made <= 366 * DAY));
    }

    #[test]
    fn the_newest_and_future_backups_stay() {
        assert!(expired(&[START], START + 9_000 * DAY).is_empty());
        assert!(expired(&[START + DAY, START + 2 * DAY], START).is_empty());
    }
}
