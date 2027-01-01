//! Places for backups, full copies, and testing and restoring them.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use time::macros::format_description;
use time::{OffsetDateTime, PrimitiveDateTime, format_description::BorrowedFormatItem};
use yaksha_history::{History, HistoryError, Kind};
use yaksha_vault::store::StoreError;
use yaksha_vault::{CopyReport, restore_copy, restore_copy_with_recovery_key};

use crate::app::{App, Notice, file_stem, now};
use crate::history::{SnapshotView, history_error, snapshot_views};
use crate::keys::plain_dashes;
use crate::places::{check_folder, real};
use crate::send::{PlaceProblem, SendJob, Sent, Task};
use crate::settings::{HistoryNotice, PlaceWarning, VaultEntry};
use crate::{AppError, Code, page_types};

/// Seconds before trying a place again after a failure.
const RETRY: i64 = 60;
/// Seconds between test restores.
const TEST_EVERY: i64 = 7 * DAY;
/// Seconds after which the app reminds the user of a place that is behind.
const OVERDUE: i64 = 14 * DAY;
const DAY: i64 = 86_400;
/// UTC, so that a change of time zone or summer time cannot reorder backups.
const STAMP: &[BorrowedFormatItem<'_>] =
    format_description!("[year]-[month]-[day] [hour]-[minute]-[second]");
const STAMP_LENGTH: usize = 19;

page_types! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
    #[serde(rename_all = "snake_case")]
    pub enum BackupKind {
        /// Made by the timer of older versions, and removed when it gets old.
        Automatic,
        /// Made by the user in older versions, and never removed.
        Manual,
        /// A weekly copy beside the history.
        Full,
    }

    /// A full copy: an ordinary vault file.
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
        /// The app's own folder first.
        pub places: Vec<PlaceView>,
        /// No place is on another disk than the vault.
        pub same_disk: bool,
        /// The newest snapshot.
        #[cfg_attr(test, ts(type = "number | null"))]
        pub last: Option<i64>,
        /// Something the user should look at.
        pub problem: Option<String>,
        pub notice: Option<HistoryNotice>,
        /// The file the user picked, if any.
        pub picked: Option<PickedView>,
    }

    #[derive(Debug, Serialize)]
    pub struct PickedView {
        pub name: String,
        /// A history with snapshots to choose from.
        pub history: bool,
    }

    #[derive(Debug, Serialize)]
    pub struct PlaceView {
        pub folder: String,
        /// The app's own folder, which always has the history.
        pub own: bool,
        pub same_disk: bool,
        /// Has every snapshot.
        pub complete: bool,
        /// When it last had every snapshot.
        #[cfg_attr(test, ts(type = "number | null"))]
        pub sent: Option<i64>,
        pub problem: Option<PlaceProblem>,
        pub warning: Option<PlaceWarning>,
        /// Behind for two weeks.
        pub overdue: bool,
        /// When a vault was last restored from it as a test.
        #[cfg_attr(test, ts(type = "number | null"))]
        pub tested: Option<i64>,
        pub test_failed: bool,
    }

    #[derive(Debug, Clone, Deserialize)]
    #[serde(tag = "kind", content = "value", rename_all = "snake_case")]
    #[cfg_attr(test, derive(Serialize))]
    pub enum BackupSource {
        /// The file name of a full copy.
        Listed(String),
        /// A snapshot in the history of the selected vault.
        Snapshot(u32),
        /// The vault file the user picked with the system's file picker.
        Picked,
        /// A snapshot in the history the user picked.
        PickedSnapshot(u32),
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
    pub(crate) at: i64,
    pub(crate) message: String,
}

impl App {
    pub(crate) fn backup_status(&self) -> BackupStatus {
        let now = now();
        let entry = self.settings.current();
        let history = entry.map(|entry| &entry.history);
        let places: Vec<PlaceView> =
            self.place_folders().iter().map(|folder| self.place_view(folder, now)).collect();
        let picked = self.picked_backup.as_deref();
        let problem = if let Some(trouble) = &self.trouble {
            Some(trouble.message.clone())
        } else if places.iter().any(|place| place.test_failed) {
            Some("A backup could not be restored in a test. Look at your places.".into())
        } else if places.iter().any(|p| p.problem.is_some_and(|p| p != PlaceProblem::Away)) {
            Some("Yaksha couldn't bring a backup place up to date.".into())
        } else if places.iter().any(|place| place.overdue) {
            Some("A backup place has been behind for two weeks. Connect its drive.".into())
        } else if places.iter().any(|place| place.warning.is_some()) {
            Some("A backup place was not as Yaksha left it.".into())
        } else {
            None
        };
        BackupStatus {
            same_disk: places.iter().all(|place| place.same_disk),
            places,
            last: history.and_then(|history| history.taken).map(|taken| taken.at),
            problem,
            notice: history.and_then(|history| history.notice),
            picked: picked.and_then(|path| {
                let name = path.file_name()?.to_string_lossy().into_owned();
                Some(PickedView { history: is_history(path), name })
            }),
        }
    }

    fn place_view(&self, folder: &Path, now: i64) -> PlaceView {
        let own = self.dirs.backups();
        let entry = self.settings.current();
        let states = entry.map_or(&[][..], |entry| &entry.history.places);
        let find = |folder: &Path| states.iter().find(|place| place.folder == folder);
        let (state, newest) = (find(folder), find(&own).and_then(|own| own.newest.as_ref()));
        let behind = newest.is_some() && state.and_then(|state| state.newest.as_ref()) != newest;
        let look = self.look(folder);
        let since = state.map(|state| state.complete.unwrap_or(state.added));
        PlaceView {
            folder: folder.to_string_lossy().into_owned(),
            own: folder == own,
            // A drive that is away is not the one with the vault.
            same_disk: entry.is_some_and(|entry| look.same_disk(&entry.path)),
            complete: newest.is_some() && !behind,
            sent: state.and_then(|state| state.complete),
            problem: match self.place_trouble.get(folder) {
                _ if !look.there => Some(PlaceProblem::Away),
                Some((problem, _)) => Some(*problem).filter(|p| *p != PlaceProblem::Away),
                None => None,
            },
            warning: state.and_then(|state| state.warning),
            overdue: behind && since.is_some_and(|since| now - since > OVERDUE),
            tested: state.and_then(|state| state.tested),
            test_failed: state.is_some_and(|state| state.test_failed),
        }
    }

    // Places

    /// Keeps a copy of every history in this folder too.
    pub fn add_place(&mut self, folder: PathBuf) -> Result<(), AppError> {
        self.open_mut()?;
        check_folder(&folder)?;
        let known = self.place_folders();
        if known.iter().any(|place| real(place) == real(&folder)) {
            return Err(AppError::invalid("Yaksha already keeps backups in that folder."));
        }
        self.look_now(&folder);
        self.settings.places.push(folder);
        self.save_settings()
    }

    /// Stops sending backups to a place. What is there stays there.
    pub fn remove_place(&mut self, index: usize) -> Result<(), AppError> {
        self.open_mut()?;
        let folder = self.place(index)?;
        self.settings.places.retain(|place| *place != folder);
        for entry in &mut self.settings.vaults {
            entry.history.places.retain(|place| place.folder != folder);
        }
        self.place_trouble.remove(&folder);
        self.save_settings()
    }

    /// Sets the history in a place aside, and sends this one instead.
    pub fn reset_place(&mut self, index: usize) -> Result<(), AppError> {
        self.open_mut()?;
        let folder = self.place(index)?;
        let file = self.selected()?.history.file.clone().unwrap_or_default();
        let path = folder.join(file);
        if path.is_file() {
            crate::send::set_aside(&path, now()).map_err(|_| {
                AppError::new(Code::Other, "Yaksha couldn't rename the file in that place.")
            })?;
        }
        let state = self.place_state(&folder, now());
        (state.newest, state.warning) = (None, None);
        self.place_trouble.remove(&folder);
        self.save_settings()
    }

    /// The user has read what was wrong, in a place or with the history itself.
    pub fn dismiss_warning(&mut self, index: usize) -> Result<(), AppError> {
        self.open_mut()?;
        let folder = self.place_folders().get(index).cloned().ok_or_else(no_place)?;
        self.place_state(&folder, now()).warning = None;
        if index == 0 {
            self.history_state().notice = None;
        }
        self.save_settings()
    }

    /// The folder of a place, to show it to the user.
    pub fn place_folder(&self, index: usize) -> Result<PathBuf, AppError> {
        self.open()?;
        self.place_folders().get(index).cloned().ok_or_else(no_place)
    }

    /// A place that is not the app's own folder.
    fn place(&self, index: usize) -> Result<PathBuf, AppError> {
        let place = index.checked_sub(1).and_then(|index| self.settings.places.get(index));
        place.cloned().ok_or_else(no_place)
    }

    // By itself

    /// Takes a snapshot if one is due, and returns what the places need. Run the job without
    /// holding the app, and then call `sent`.
    pub fn backup_tick(&mut self, now: i64) -> Option<SendJob> {
        if self.snapshot_due(now) {
            let _ = self.take(Kind::Automatic, None, now);
        }
        if self.sending || self.open().is_err() {
            return None;
        }
        let job = self.send_job(now)?;
        self.sending = true;
        Some(job)
    }

    fn send_job(&mut self, now: i64) -> Option<SendJob> {
        let own = self.dirs.backups();
        let path = self.history_path()?;
        let file = self.selected().ok()?.history.file.clone()?;
        let newest = self.place_state(&own, now).newest.clone()?;
        let entry = self.selected().ok()?;
        let generation = self.open().ok()?.vault.generation();
        // Only then can a rebuilt vault be compared with the open one.
        let current = entry.history.taken.is_some_and(|taken| taken.generation == generation);
        let mut tasks = vec![];
        for folder in self.places_there() {
            let recent = |at: i64, wait: i64| (0..wait).contains(&(now - at));
            let trouble = self.place_trouble.get(&folder).map(|(_, at)| *at);
            if trouble.is_some_and(|at| recent(at, RETRY)) {
                continue;
            }
            let state = self.place_state(&folder, now);
            let test = current && state.tested.is_none_or(|at| !recent(at, TEST_EVERY));
            let behind = state.newest.as_ref() != Some(&newest);
            if test || folder != own && (behind || state.replace_copies.is_some()) {
                let (known, replace_copies) = (state.newest.clone(), state.replace_copies);
                tasks.push(Task { folder, known, replace_copies, test });
            }
        }
        if tasks.is_empty() {
            return None;
        }
        let source = self.temporary(".send-").ok()?;
        History::open(&path).ok()?.copy_to(&source.path().join(&file)).ok()?;
        let entry = self.selected().ok()?;
        Some(SendJob {
            vault: entry.path.clone(),
            vault_id: entry.id.clone()?,
            source,
            file,
            own,
            tasks,
            now,
        })
    }

    /// Notes what a job did, and opens the vaults it rebuilt as a test.
    pub fn sent(&mut self, sent: Sent, now: i64) {
        self.sending = false;
        let Sent { vault, results, source } = sent;
        // The user may have locked this vault, or opened another one.
        let same = self.selected().is_ok_and(|entry| entry.path == vault);
        for (folder, arrival) in results {
            let known = self.place_folders().contains(&folder);
            if !same || !known {
                continue;
            }
            let tested =
                arrival.rebuilt.and_then(|rebuilt| self.test_rebuilt(rebuilt, &arrival.result));
            let state = self.place_state(&folder, now);
            if arrival.warning.is_some() {
                state.warning = arrival.warning;
            }
            if let Some(works) = tested {
                (state.tested, state.test_failed) = (Some(now), !works);
            }
            match arrival.result {
                Ok(newest) => {
                    (state.newest, state.complete) = (Some(newest), Some(now));
                    if folder != self.dirs.backups() {
                        self.place_state(&folder, now).replace_copies = None;
                    }
                    self.place_trouble.remove(&folder);
                }
                Err(problem) => drop(self.place_trouble.insert(folder, (problem, now))),
            }
        }
        drop(source);
        let _ = self.save_settings();
    }

    /// Whether a rebuilt vault opens like the real one. `None` if that can't be said now.
    fn test_rebuilt(
        &self,
        rebuilt: Result<PathBuf, ()>,
        result: &Result<crate::settings::Newest, PlaceProblem>,
    ) -> Option<bool> {
        let vault = &self.open().ok()?.vault;
        let Ok(path) = rebuilt else { return Some(false) };
        let history = &self.selected().ok()?.history;
        let own = history.places.iter().find(|place| place.folder == self.dirs.backups())?;
        // The password or the keys may have changed in the meantime.
        let current = history.taken?.generation == vault.generation()
            && result.as_ref().ok() == own.newest.as_ref();
        current.then(|| vault.test_copy(&path).is_ok())
    }

    // Full copies, testing and restoring

    /// Full copies of the selected vault in all places, newest first.
    pub fn backups(&self) -> Result<Vec<BackupView>, AppError> {
        let Some(id) = self.selected()?.id.as_deref() else { return Ok(vec![]) };
        let all = self.places_there().into_iter().flat_map(|folder| copies_in(&folder, id));
        let by_name: BTreeMap<String, BackupView> = all.map(|c| (c.file.clone(), c)).collect();
        let mut backups: Vec<BackupView> = by_name.into_values().collect();
        backups.sort_by_key(|backup| Reverse((backup.made, backup.kind)));
        Ok(backups)
    }

    /// Remembers a backup file that the user picked.
    pub fn pick_backup(&mut self, path: PathBuf) {
        self.picked_backup = Some(path);
    }

    /// The snapshots in a history that the user picked, newest first.
    pub fn picked_snapshots(&self) -> Result<Vec<SnapshotView>, AppError> {
        let path = self.picked_backup.as_deref().ok_or_else(no_backup)?;
        snapshot_views(&open_picked(path)?, None)
    }

    /// Restores a backup to a temporary file to prove that it works, then removes that file.
    pub fn test_backup(
        &mut self,
        source: &BackupSource,
        secret: &str,
        recovery_key: bool,
    ) -> Result<Report, AppError> {
        let folder = self.temporary(".test-")?;
        let backup = self.backup_file(source, folder.path())?;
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
        let folder = self.temporary(".test-")?;
        let backup = self.backup_file(source, folder.path())?;
        let known = match source {
            BackupSource::Listed(_) | BackupSource::Snapshot(_) => {
                self.settings.current().map(|entry| entry.name.clone())
            }
            BackupSource::Picked | BackupSource::PickedSnapshot(_) => None,
        };
        let name = known.unwrap_or_else(|| {
            let picked = self.picked_backup.as_deref().unwrap_or(&backup);
            let stem = picked.file_stem().unwrap_or_default().to_string_lossy().into_owned();
            let name = stem.split(" backup ").next().unwrap_or_default();
            name.split(" history ").next().unwrap_or_default().to_owned()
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

    /// The vault file to restore. A snapshot is first rebuilt in `folder`.
    fn backup_file(&self, source: &BackupSource, folder: &Path) -> Result<PathBuf, AppError> {
        let rebuild = |history: History, sequence: u32| {
            let path = folder.join("snapshot.yaksha");
            history.rebuild(u64::from(sequence), &path).map_err(history_error)?;
            Ok(path)
        };
        match source {
            BackupSource::Picked => self.picked_backup.clone().ok_or_else(no_backup),
            BackupSource::PickedSnapshot(sequence) => {
                let picked = self.picked_backup.as_deref().ok_or_else(no_backup)?;
                rebuild(open_picked(picked)?, *sequence)
            }
            BackupSource::Snapshot(sequence) => {
                let path = self.history_path().ok_or_else(no_backup)?;
                rebuild(History::open(&path).map_err(history_error)?, *sequence)
            }
            BackupSource::Listed(file) => {
                if !self.backups()?.iter().any(|backup| backup.file == *file) {
                    return Err(no_backup());
                }
                let mut paths = self.places_there().into_iter().map(|folder| folder.join(file));
                paths.find(|path| path.is_file()).ok_or_else(no_backup)
            }
        }
    }
}

fn no_backup() -> AppError {
    AppError::new(Code::MissingFile, "That backup is no longer there.")
}

fn no_place() -> AppError {
    AppError::invalid("That place is no longer in the list.")
}

fn is_history(path: &Path) -> bool {
    path.extension().is_some_and(|extension| extension == "yaksha-history")
}

fn open_picked(path: &Path) -> Result<History, AppError> {
    History::open(path).map_err(|error| match error {
        HistoryError::Damaged | HistoryError::Store(StoreError::NotAVault) => AppError::new(
            Code::Damaged,
            "This history is damaged or isn't from Yaksha. Try a full copy, which ends in “.yaksha”.",
        ),
        other => history_error(other),
    })
}

/// Full copies of one vault in a folder. A folder that is away has none.
pub(crate) fn copies_in(folder: &Path, id: &str) -> Vec<BackupView> {
    let files = fs::read_dir(folder).into_iter().flatten().flatten();
    files
        .filter_map(|file| {
            let name = file.file_name().into_string().ok()?;
            let (kind, made) = parse_name(&name, id)?;
            let data = file.metadata().ok().filter(|data| data.is_file())?;
            Some(BackupView { file: name, kind, made, bytes: data.len() })
        })
        .collect()
}

/// The names of full copies that are too old to keep. Copies made by the user stay.
pub(crate) fn expired_copies(copies: &[BackupView], now: i64) -> BTreeSet<&str> {
    let times = |kind| -> Vec<i64> {
        copies.iter().filter(|copy| copy.kind == kind).map(|copy| copy.made).collect()
    };
    let automatic = expired(&times(BackupKind::Automatic), now);
    let full = expired_full(&times(BackupKind::Full), now);
    let old = copies.iter().filter(|copy| match copy.kind {
        BackupKind::Automatic => automatic.contains(&copy.made),
        BackupKind::Full => full.contains(&copy.made),
        BackupKind::Manual => false,
    });
    old.map(|copy| copy.file.as_str()).collect()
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

pub(crate) fn backup_name(vault: &str, id: &str, made: i64, kind: BackupKind) -> String {
    let stamp = time_stamp(made);
    let kind = match kind {
        BackupKind::Automatic => "auto",
        BackupKind::Manual => "manual",
        BackupKind::Full => "full",
    };
    format!("{} backup {} {stamp} {kind}.yaksha", file_stem(vault), &id[..8])
}

/// Reads a name made by `backup_name` for this vault. Any other file is left alone.
fn parse_name(name: &str, id: &str) -> Option<(BackupKind, i64)> {
    let name = name.strip_suffix(".yaksha")?;
    let (rest, kind) = name.rsplit_once(' ')?;
    let kind = match kind {
        "auto" => BackupKind::Automatic,
        "manual" => BackupKind::Manual,
        "full" => BackupKind::Full,
        _ => return None,
    };
    let (rest, stamp) = rest.split_at_checked(rest.len().checked_sub(STAMP_LENGTH)?)?;
    rest.strip_suffix(&format!(" backup {} ", id.get(..8)?)).filter(|name| !name.is_empty())?;
    let made = PrimitiveDateTime::parse(stamp, STAMP).ok()?;
    Some((kind, made.assume_utc().unix_timestamp()))
}

pub(crate) fn time_stamp(unix: i64) -> String {
    date(unix).format(STAMP).unwrap_or_default()
}

/// Which full copies to remove: all but the newest four and the last of each month for a year.
fn expired_full(times: &[i64], now: i64) -> BTreeSet<i64> {
    let mut newest_first = times.to_vec();
    newest_first.sort_unstable_by(|a, b| b.cmp(a));
    let mut months = BTreeSet::new();
    let mut expired = BTreeSet::new();
    for (i, &made) in newest_first.iter().enumerate() {
        let day = date(made).date();
        let last_of_month = months.insert((day.year(), day.month() as u8));
        if i >= 4 && !(last_of_month && now - made < 365 * DAY) {
            expired.insert(made);
        }
    }
    expired
}

/// Which automatic backups to remove.
///
/// Kept are: everything from the last 24 hours, the last of each day for 30 days, of each week
/// for 12 weeks and of each month for 12 months, anything from the future, and the newest.
pub(crate) fn expired(times: &[i64], now: i64) -> BTreeSet<i64> {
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
        } else if name.starts_with(".test-") || name.starts_with(".send-") {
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
        for kind in [BackupKind::Automatic, BackupKind::Manual, BackupKind::Full] {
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
    fn four_full_copies_and_one_a_month_stay() {
        let weekly: Vec<i64> = (0..104).map(|week| START + week * 7 * DAY).collect();
        let now = weekly[103];
        let gone = expired_full(&weekly, now);
        let kept: Vec<i64> = weekly.iter().copied().filter(|made| !gone.contains(made)).collect();
        assert!(kept.ends_with(&weekly[100..]));
        assert!((14..=16).contains(&kept.len()), "{}", kept.len());
        assert!(expired_full(&weekly[..1], now + 999 * DAY).is_empty());
    }

    #[test]
    fn the_newest_and_future_backups_stay() {
        assert!(expired(&[START], START + 9_000 * DAY).is_empty());
        assert!(expired(&[START + DAY, START + 2 * DAY], START).is_empty());
    }
}
