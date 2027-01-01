//! The history of the open vault: taking snapshots, looking into them and bringing items back.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;
use yaksha_history::{History, HistoryError, Kind, Relation, Rewrite, Snapshot};
use yaksha_vault::file::{StoreError, remove_vault_file, sync_folder};
use yaksha_vault::format::{Kind as RecordKind, State};
use yaksha_vault::{ItemId, SnapshotKeys, VaultError};
use zeroize::Zeroizing;

use crate::app::{App, file_stem, now};
use crate::backup::{BackupKind, Trouble, copies_in, expired, expired_copies};
use crate::items::parse_id;
use crate::send::{CheckJob, newest, set_aside, went_back};
use crate::settings::{HistoryNotice, LastBackup, PlaceState, PlaceWarning, hex};
use crate::{AppError, Code, page_types};

/// Seconds without a change before a snapshot.
const QUIET: i64 = 60;
/// Seconds between snapshots while changes go on.
const EVERY: i64 = 900;
const WEEK: i64 = 7 * 86_400;
/// Characters in a note.
const NOTE: usize = 200;

page_types! {
    #[derive(Debug, Serialize)]
    pub struct SnapshotView {
        pub sequence: u32,
        #[cfg_attr(test, ts(type = "number"))]
        pub made: i64,
        pub manual: bool,
        /// Only while the vault is open.
        #[cfg_attr(test, ts(type = "string | null"))]
        pub note: Option<Zeroizing<String>>,
        pub items: u32,
        /// Items that are not as in the snapshot before, or `None` for the first one.
        pub changed: Option<u32>,
        /// The start of the fingerprint.
        pub fingerprint: String,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
    #[serde(rename_all = "snake_case")]
    pub enum Change {
        Added,
        Changed,
        Trashed,
        Restored,
        Deleted,
    }

    #[derive(Serialize)]
    pub struct ChangeView {
        #[cfg_attr(test, ts(type = "string"))]
        pub title: Zeroizing<String>,
        pub change: Change,
    }

    /// What a snapshot changed.
    #[derive(Serialize)]
    pub struct Changes {
        pub items: Vec<ChangeView>,
        /// Folders, tags or favourites.
        pub folders: bool,
        /// The password or the recovery key.
        pub locks: bool,
    }

    /// How an item in a snapshot compares with the vault.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
    #[serde(rename_all = "snake_case")]
    pub enum Now {
        Same,
        Different,
        InTrash,
        Gone,
    }

    #[derive(Serialize)]
    pub struct PastItem {
        pub id: String,
        #[cfg_attr(test, ts(type = "string"))]
        pub title: Zeroizing<String>,
        #[cfg_attr(test, ts(type = "string"))]
        pub username: Zeroizing<String>,
        #[cfg_attr(test, ts(type = "number"))]
        pub modified: i64,
        pub now: Now,
    }
}

/// Changes that no snapshot has yet.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Waiting {
    generation: u64,
    first: i64,
    last: i64,
}

impl App {
    /// Takes a snapshot that is never thinned out.
    pub fn take_snapshot(&mut self, note: &str, now: i64) -> Result<(), AppError> {
        self.open_mut()?;
        let note = note.trim();
        if note.chars().count() > NOTE || note.contains(char::is_control) {
            return Err(AppError::invalid("A note can have up to 200 characters."));
        }
        self.take(Kind::Manual, Some(note), now)
    }

    /// Whether the vault has changes that should go into a snapshot now.
    pub(crate) fn snapshot_due(&mut self, now: i64) -> bool {
        let Ok(open) = self.open() else {
            self.waiting = None;
            return false;
        };
        let generation = open.vault.generation();
        let Ok(entry) = self.selected() else { return false };
        // A time in the future means that the clock was wrong, so it says nothing.
        let recent = |at: i64, wait: i64| (0..wait).contains(&(now - at));
        if self.trouble.as_ref().is_some_and(|trouble| recent(trouble.at, QUIET)) {
            return false;
        }
        if !entry.history.forget.is_empty() {
            return true;
        }
        let Some(taken) = entry.history.taken else {
            return self.settings.preferences.automatic_backups;
        };
        if taken.generation == generation {
            self.waiting = None;
            return false;
        }
        let waiting = self.waiting.get_or_insert(Waiting { generation, first: now, last: now });
        if waiting.generation != generation {
            (waiting.generation, waiting.last) = (generation, now);
        }
        let due = !recent(waiting.last, QUIET) || !recent(waiting.first, EVERY);
        due && self.settings.preferences.automatic_backups
    }

    pub(crate) fn take(
        &mut self,
        kind: Kind,
        note: Option<&str>,
        now: i64,
    ) -> Result<(), AppError> {
        let result = self.add_snapshot(kind, note, now);
        self.trouble = match &result {
            Ok(()) => None,
            Err(error) => Some(Trouble { at: now, message: error.message.clone() }),
        };
        let saved = self.save_settings();
        result.and(saved)
    }

    fn add_snapshot(&mut self, kind: Kind, note: Option<&str>, now: i64) -> Result<(), AppError> {
        let mut history = self.local_history(now)?;
        let forget = &self.selected()?.history.forget;
        if !forget.is_empty() {
            let forget = forget.iter().filter_map(|id| parse_id(id).ok()).collect();
            history = self.forget_items(history, &forget)?;
            self.history_state().forget.clear();
        }
        let vault = &self.open()?.vault;
        history.append(vault, now, kind, note).map_err(history_error)?;
        let taken = LastBackup { generation: vault.generation(), at: now };

        // The new snapshot is saved, so old ones may go.
        let automatic: Vec<&Snapshot> = history
            .snapshots()
            .iter()
            .filter(|s| !s.thinned && s.kind == Kind::Automatic)
            .collect();
        let old = expired(&automatic.iter().map(|s| s.made).collect::<Vec<_>>(), now);
        let old: BTreeSet<u64> =
            automatic.iter().filter(|s| old.contains(&s.made)).map(|s| s.sequence).collect();
        history.thin(&old).map_err(history_error)?;

        let own = self.dirs.backups();
        let newest = newest(&history);
        self.waiting = None;
        self.history_state().taken = Some(taken);
        let state = self.place_state(&own, now);
        (state.newest, state.complete) = (newest, Some(now));
        drop(history);
        self.full_copy(now)
    }

    /// Makes an ordinary vault file beside the history once a week, which damage to the history
    /// cannot reach.
    fn full_copy(&mut self, now: i64) -> Result<(), AppError> {
        let own = self.dirs.backups();
        let replace = self.place_state(&own, now).replace_copies.is_some();
        let (entry, vault) = (self.selected()?, &self.open()?.vault);
        let generation = vault.generation();
        let due = entry.history.full.is_none_or(|full| {
            full.generation != generation && !(0..WEEK).contains(&(now - full.at))
        });
        if !due && !replace {
            return Ok(());
        }
        let id = hex(vault.id());
        // Two copies in one second would have one name.
        let (made, file) = (now..)
            .map(|made| {
                (made, crate::backup::backup_name(&entry.name, &id, made, BackupKind::Full))
            })
            .find(|(_, name)| !own.join(name).exists())
            .ok_or_else(|| AppError::invalid("There is no free file name."))?;
        vault.copy_to(&own.join(&file))?;
        self.history_state().full = Some(LastBackup { generation, at: made });

        let copies = copies_in(&own, &id);
        let old: BTreeSet<&str> = if replace {
            copies.iter().filter(|copy| copy.file != file).map(|copy| copy.file.as_str()).collect()
        } else {
            expired_copies(&copies, now)
        };
        let mut left = false;
        for old in old {
            left |= fs::remove_file(own.join(old)).is_err();
        }
        if replace && !left {
            if let Some(path) = self.history_path() {
                crate::send::remove_set_aside(&path);
            }
            self.place_state(&own, now).replace_copies = None;
        }
        Ok(())
    }

    /// The history in the app's own folder. If it cannot be used, it comes back from a place, or
    /// a new one begins.
    fn local_history(&mut self, now: i64) -> Result<History, AppError> {
        let keys = self.open()?.vault.snapshot_keys();
        let own = self.dirs.backups();
        let Some(path) = self.history_path() else { return self.new_history(&keys) };
        let waiting = relocked(&path);
        match History::open(&path) {
            Ok(mut history) if history.sealed_by(&keys) => {
                remove_vault_file(&waiting);
                let known = self.place_state(&own, now).newest.clone();
                let back =
                    |history: &History| known.as_ref().is_some_and(|k| went_back(history, k));
                // The app's files were put back to an older state. A place can have the rest.
                for folder in &self.places_there()[1..] {
                    if !back(&history) {
                        break;
                    }
                    let Ok(there) = History::open(&folder.join(file_name(&path))) else { continue };
                    if history.relation(&there) == Relation::Ahead
                        && there.check(Some(&keys)).is_ok()
                    {
                        let _ = history.pull(&there);
                    }
                }
                if back(&history) {
                    self.place_state(&own, now).warning = Some(PlaceWarning::WentBack);
                }
                return Ok(history);
            }
            Ok(history) => {
                drop(history);
                // The keys of the vault changed. The history with the new ones may be ready.
                if let Ok(next) = History::open(&waiting)
                    && next.sealed_by(&keys)
                {
                    drop(next);
                    return replace_history(&waiting, &path);
                }
            }
            Err(HistoryError::Damaged | HistoryError::Store(StoreError::NotAVault)) => {
                if self.copy_from_a_place(&path, &keys)? {
                    set_aside(&path, now).map_err(store_error)?;
                    self.history_state().notice = Some(HistoryNotice::Repaired);
                    return replace_history(&waiting, &path);
                }
            }
            Err(HistoryError::Store(StoreError::NotFound)) => {
                if self.copy_from_a_place(&path, &keys)? {
                    self.history_state().notice = Some(HistoryNotice::Repaired);
                    return replace_history(&waiting, &path);
                }
            }
            Err(error) => return Err(history_error(error)),
        }
        self.history_state().notice = Some(HistoryNotice::Restarted);
        self.new_history(&keys)
    }

    /// Looks for the history of this vault in the places, and copies it to the name of a history
    /// that waits. Returns whether one was found.
    fn copy_from_a_place(&self, path: &Path, keys: &SnapshotKeys) -> Result<bool, AppError> {
        let waiting = relocked(path);
        for folder in &self.places_there()[1..] {
            let Ok(there) = History::open(&folder.join(file_name(path))) else {
                continue;
            };
            if there.check(Some(keys)).is_ok() {
                remove_vault_file(&waiting);
                there.copy_to(&waiting).map_err(history_error)?;
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn new_history(&mut self, keys: &SnapshotKeys) -> Result<History, AppError> {
        let history_id = ItemId::generate()?;
        let vault = hex(keys.vault_id());
        let name = file_stem(&self.selected()?.name);
        let id = history_id.to_string();
        let file = format!("{name} history {} {}.yaksha-history", &vault[..8], &id[..8]);
        let path = self.dirs.backups().join(&file);
        let history = History::create(&path, keys.vault_id(), history_id.as_bytes())
            .map_err(history_error)?;
        let state = self.history_state();
        (state.file, state.taken) = (Some(file), None);
        // The other places keep the old file, and get the new one beside it.
        for place in &mut state.places {
            (place.newest, place.complete, place.tested) = (None, None, None);
        }
        // Known before the first snapshot, so that a crash does not leave a nameless file.
        self.save_settings()?;
        Ok(history)
    }

    fn forget_items(
        &self,
        history: History,
        forget: &BTreeSet<ItemId>,
    ) -> Result<History, AppError> {
        let keys = self.open()?.vault.snapshot_keys();
        let path = self.history_path().ok_or_else(no_history)?;
        let next = relocked(&path);
        remove_vault_file(&next);
        let change = Rewrite { keys: &keys, new_keys: None, forget };
        drop(history.rewrite(&next, &change).map_err(history_error)?);
        drop(history);
        replace_history(&next, &path)
    }

    /// Prepares the history for the new keys of the vault. It takes effect once the vault has
    /// them. If this fails, a new history begins then, because the keys matter more.
    pub(crate) fn relock_history(&self, keys: Result<(SnapshotKeys, SnapshotKeys), VaultError>) {
        let (Ok((old, new)), Some(path)) = (keys, self.history_path()) else { return };
        let next = relocked(&path);
        remove_vault_file(&next);
        let change = Rewrite { keys: &old, new_keys: Some(&new), forget: &BTreeSet::new() };
        let _ = History::open(&path).and_then(|history| history.rewrite(&next, &change));
    }

    /// The vault has its new keys, so the history that opens with the old ones goes at once.
    pub(crate) fn use_relocked_history(&mut self) {
        if self.history_path().is_some() {
            // If this fails, the next snapshot does it, and the status says why.
            let _ = self.take(Kind::Automatic, None, now());
        }
    }

    /// Makes every place get new full copies, and give up the ones it has.
    pub(crate) fn replace_all_copies(&mut self, now: i64) {
        for folder in self.place_folders() {
            let state = self.place_state(&folder, now);
            state.replace_copies = Some(now);
        }
        // The next snapshot is due at once.
        self.history_state().taken = None;
    }

    /// Snapshots that can still be restored, newest first. This also works while locked.
    pub fn snapshots(&self) -> Result<Vec<SnapshotView>, AppError> {
        let Some(path) = self.history_path() else { return Ok(vec![]) };
        let history = match History::open(&path) {
            Err(HistoryError::Store(StoreError::NotFound)) => return Ok(vec![]),
            result => result.map_err(history_error)?,
        };
        let keys = self.open().ok().map(|open| open.vault.snapshot_keys());
        snapshot_views(&history, keys.as_ref())
    }

    /// The names of what changed in a snapshot.
    pub fn snapshot_changes(&mut self, sequence: u32) -> Result<Changes, AppError> {
        let history = self.read_history()?;
        let keys = self.open()?.vault.snapshot_keys();
        let differences = history.differences().map_err(history_error)?;
        let sequence = u64::from(sequence);
        let Some(difference) = differences.get(&sequence) else { return Err(gone()) };
        let before = match differences.range(..sequence).next_back() {
            Some((before, _)) => history.current(*before).map_err(history_error)?,
            None => BTreeMap::new(),
        };
        let after = history.current(sequence).map_err(history_error)?;

        let mut changes = Changes {
            items: vec![],
            folders: false,
            locks: difference.locks && !before.is_empty(),
        };
        for id in &difference.items {
            let row = |rows: &BTreeMap<_, _>| {
                rows.get(id).map(|hash| history.record(hash)).transpose().map_err(history_error)
            };
            let (before, after) = (row(&before)?, row(&after)?);
            let state = |row: &Option<yaksha_vault::format::RecordRow>| {
                row.as_ref().map_or(State::Deleted, |row| row.id.state)
            };
            let change = match (state(&before), state(&after)) {
                (State::Deleted, State::Deleted) => continue,
                (State::Deleted, _) => Change::Added,
                (_, State::Deleted) => Change::Deleted,
                (State::Live, State::Trash) => Change::Trashed,
                (State::Trash, State::Live) => Change::Restored,
                _ => Change::Changed,
            };
            let named = if change == Change::Deleted { before } else { after };
            let Some(row) = named else { continue };
            if row.id.kind == RecordKind::Organiser {
                changes.folders |= change == Change::Changed;
                continue;
            }
            let title = keys.summary(&row)?.title.clone();
            changes.items.push(ChangeView { title: Zeroizing::new(title), change });
        }
        changes.items.sort_by(|a, b| by_title(&a.title, &b.title));
        Ok(changes)
    }

    /// The items in a snapshot, and how each one compares with the vault now.
    pub fn snapshot_items(&mut self, sequence: u32) -> Result<Vec<PastItem>, AppError> {
        let history = self.read_history()?;
        let vault = &self.open()?.vault;
        let keys = vault.snapshot_keys();
        let mut newest = BTreeMap::new();
        for record in vault.manifest().records {
            // In order of their revisions, so the last one stays.
            newest.insert(record.item_id, (record.revision, record.sha256));
        }
        let mut items = vec![];
        for (id, hash) in history.current(u64::from(sequence)).map_err(history_error)? {
            let row = history.record(&hash).map_err(history_error)?;
            if row.id.kind != RecordKind::Item || row.body.is_none() {
                continue;
            }
            let summary = keys.summary(&row)?;
            let now = match newest.get(&id) {
                None => Now::Gone,
                Some((_, now)) if *now == hash => Now::Same,
                Some((revision, _)) => {
                    let now = vault.encrypted(id, *revision)?;
                    if now.body.is_none() {
                        Now::Gone
                    } else if now.id.state == State::Trash {
                        Now::InTrash
                    } else {
                        let other = keys.summary(&now)?;
                        let same = (&other.title, &other.username, &other.urls, &other.item_type)
                            == (
                                &summary.title,
                                &summary.username,
                                &summary.urls,
                                &summary.item_type,
                            )
                            && keys.secret(&now)? == keys.secret(&row)?;
                        if same { Now::Same } else { Now::Different }
                    }
                }
            };
            items.push(PastItem {
                id: hex(&id),
                title: Zeroizing::new(summary.title.clone()),
                username: Zeroizing::new(summary.username.clone()),
                modified: summary.modified,
                now,
            });
        }
        items.sort_by(|a, b| by_title(&a.title, &b.title));
        Ok(items)
    }

    /// Saves an item as it was in a snapshot, as its newest version. Returns its ID, which is
    /// new if the item was deleted for good.
    pub fn bring_back(&mut self, sequence: u32, id: &str) -> Result<String, AppError> {
        let history = self.read_history()?;
        let id: ItemId = parse_id(id)?;
        let rows = history.current(u64::from(sequence)).map_err(history_error)?;
        let hash = rows.get(id.as_bytes()).ok_or_else(gone)?;
        let row = history.record(hash).map_err(history_error)?;
        drop(history);
        Ok(self.change(|vault| vault.bring_back(&row))?.to_string())
    }

    /// Proves every snapshot with the keys of the vault. The job then compares the places.
    pub fn check_history(&mut self) -> Result<CheckJob, AppError> {
        let history = self.read_history()?;
        let keys = self.open()?.vault.snapshot_keys();
        let checked = history.check(Some(&keys)).map_err(history_error)?;
        let source = self.temporary(".send-")?;
        let file = self.selected()?.history.file.clone().ok_or_else(no_history)?;
        history.copy_to(&source.path().join(&file)).map_err(history_error)?;
        Ok(CheckJob { checked, source, file, places: self.settings.places.clone() })
    }

    /// Opens the history to read it. The vault must be open.
    pub(crate) fn read_history(&mut self) -> Result<History, AppError> {
        self.open_mut()?;
        let path = self.history_path().ok_or_else(no_history)?;
        let history = History::open(&path).map_err(history_error)?;
        if history.sealed_by(&self.open()?.vault.snapshot_keys()) {
            Ok(history)
        } else {
            Err(history_error(HistoryError::OtherKeys))
        }
    }

    pub(crate) fn history_path(&self) -> Option<PathBuf> {
        let file = self.selected().ok()?.history.file.as_ref()?;
        Some(self.dirs.backups().join(file))
    }

    pub(crate) fn temporary(&self, prefix: &str) -> Result<tempfile::TempDir, AppError> {
        tempfile::Builder::new()
            .prefix(prefix)
            .tempdir_in(self.dirs.backups())
            .map_err(|_| AppError::new(Code::Other, "Yaksha couldn't make a temporary file."))
    }

    /// The app's own folder first, and then the others.
    pub(crate) fn place_folders(&self) -> Vec<PathBuf> {
        [&[self.dirs.backups()], self.settings.places.as_slice()].concat()
    }

    /// What is remembered about a place for the selected vault.
    pub(crate) fn place_state(&mut self, folder: &Path, now: i64) -> &mut PlaceState {
        let places = &mut self.history_state().places;
        let known = places.iter().position(|place| place.folder == folder);
        let index = known.unwrap_or_else(|| {
            places.push(PlaceState {
                folder: folder.to_path_buf(),
                added: now,
                newest: None,
                complete: None,
                tested: None,
                test_failed: false,
                replace_copies: None,
                warning: None,
            });
            places.len() - 1
        });
        &mut places[index]
    }
}

pub(crate) fn snapshot_views(
    history: &History,
    keys: Option<&SnapshotKeys>,
) -> Result<Vec<SnapshotView>, AppError> {
    let differences = history.differences().map_err(history_error)?;
    let first = differences.keys().next().copied();
    let left = history.snapshots().iter().rev().filter(|snapshot| !snapshot.thinned);
    left.map(|snapshot| {
        let sequence = snapshot.sequence;
        let note = match (&snapshot.note, keys) {
            (Some(note), Some(keys)) => keys.open_note(history.history_id(), sequence, note).ok(),
            _ => None,
        };
        let changed = differences.get(&sequence).filter(|_| first != Some(sequence));
        Ok(SnapshotView {
            sequence: u32::try_from(sequence).map_err(|_| gone())?,
            made: snapshot.made,
            manual: snapshot.kind == Kind::Manual,
            note,
            items: snapshot.items,
            changed: changed.map(|difference| difference.items.len() as u32),
            fingerprint: hex(&history.fingerprint(snapshot))[..7].into(),
        })
    })
    .collect()
}

fn file_name(path: &Path) -> &std::ffi::OsStr {
    path.file_name().unwrap_or_default()
}

fn by_title(a: &str, b: &str) -> Ordering {
    let lower = |title: &str| Zeroizing::new(title.to_lowercase());
    lower(a).as_str().cmp(lower(b).as_str())
}

/// The name for the next edition of a history until it takes its place.
fn relocked(path: &Path) -> PathBuf {
    path.with_extension("next-history")
}

fn replace_history(next: &Path, path: &Path) -> Result<History, AppError> {
    fs::rename(next, path).map_err(|error| store_error(error.into()))?;
    sync_folder(path).map_err(store_error)?;
    History::open(path).map_err(history_error)
}

fn store_error(error: StoreError) -> AppError {
    history_error(error.into())
}

pub(crate) fn history_error(error: HistoryError) -> AppError {
    let (code, message) = match error {
        HistoryError::Vault(error) => return error.into(),
        HistoryError::NoSnapshot => return gone(),
        HistoryError::Damaged => (
            Code::Damaged,
            "The backup history is damaged. Yaksha repairs it with the next snapshot if one of your other places has it.",
        ),
        HistoryError::OtherKeys => {
            (Code::Damaged, "This backup history belongs to other keys, so Yaksha can't trust it.")
        }
        HistoryError::Store(StoreError::DiskFull) => {
            (Code::Other, "The disk is full, so Yaksha couldn't save a snapshot.")
        }
        HistoryError::Store(StoreError::InUse) => {
            (Code::InUse, "Another program uses the backup history. Close it and try again.")
        }
        HistoryError::Store(StoreError::NotFound) => return no_history(),
        other => return AppError::new(Code::Other, format!("The backup failed: {other}.")),
    };
    AppError::new(code, message)
}

fn no_history() -> AppError {
    AppError::new(Code::MissingFile, "There is no backup history yet.")
}

fn gone() -> AppError {
    AppError::new(Code::MissingFile, "That snapshot is no longer there.")
}
