//! Bringing places up to date. This runs beside the app, without keys and without holding
//! anything up, because a drive can be slow.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use serde::Serialize;
use tempfile::TempDir;
use yaksha_history::{Checked, History, HistoryError, Relation};
use yaksha_vault::file::PendingFile;
use yaksha_vault::store::{StoreError, duplicate_file};

use crate::backup::{BackupKind, copies_in, expired_copies, remove_leftovers, time_stamp};
use crate::page_types;
use crate::settings::{Newest, PlaceWarning, hex};

const EXTENSION: &str = "yaksha-history";

/// Held while a job uses a place. Only one at a time can open the history there, and a check would
/// otherwise say that it could not be read while it is being brought up to date.
static PLACE: Mutex<()> = Mutex::new(());

page_types! {
    /// Why a place could not be brought up to date.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
    #[serde(rename_all = "snake_case")]
    pub enum PlaceProblem {
        /// The folder is not there, which usually means that its drive is not connected.
        Away,
        Full,
        /// Another program uses the file there.
        InUse,
        /// The history there went on without this one, so nothing was changed.
        Conflict,
        Failed,
    }
}

/// A copy of the history, and the places that need it.
pub struct SendJob {
    pub(crate) vault: PathBuf,
    pub(crate) vault_id: String,
    /// Removed when the job ends.
    pub(crate) source: TempDir,
    pub(crate) file: String,
    pub(crate) own: PathBuf,
    pub(crate) tasks: Vec<Task>,
    pub(crate) now: i64,
}

pub(crate) struct Task {
    pub(crate) folder: PathBuf,
    pub(crate) known: Option<Newest>,
    pub(crate) replace_copies: Option<i64>,
    /// Rebuild the newest snapshot, to see whether it opens.
    pub(crate) test: bool,
}

/// What a job did, for `App::sent`.
pub struct Sent {
    pub(crate) vault: PathBuf,
    pub(crate) results: Vec<(PathBuf, Arrival)>,
    /// Holds the rebuilt vaults until they are tested.
    pub(crate) source: TempDir,
}

pub(crate) struct Arrival {
    pub(crate) result: Result<Newest, PlaceProblem>,
    pub(crate) warning: Option<PlaceWarning>,
    /// The rebuilt vault, or `Err` if the place's own history could not give one.
    pub(crate) rebuilt: Option<Result<PathBuf, ()>>,
}

impl SendJob {
    pub fn run(self) -> Sent {
        let source = History::open(&self.source.path().join(&self.file));
        let results = (self.tasks.iter().enumerate())
            .map(|(number, task)| {
                let arrival = match &source {
                    Ok(source) => self.send(source, task, number),
                    Err(error) => Arrival::failed(problem(error)),
                };
                (task.folder.clone(), arrival)
            })
            .collect();
        drop(source);
        Sent { vault: self.vault, results, source: self.source }
    }

    fn send(&self, source: &History, task: &Task, number: usize) -> Arrival {
        let _place = PLACE.lock().unwrap_or_else(PoisonError::into_inner);
        if !task.folder.is_dir() {
            return Arrival::failed(PlaceProblem::Away);
        }
        let own = task.folder == self.own;
        let (mut arrival, target) =
            (Arrival::failed(PlaceProblem::Failed), task.folder.join(&self.file));
        let history = if own {
            History::open(&target)
        } else {
            remove_leftovers(&task.folder);
            self.bring(source, task, &target, &mut arrival)
        };
        let history = match history {
            Ok(history) => history,
            Err(error) => {
                arrival.result = Err(problem(&error));
                return arrival;
            }
        };
        if !own && let Err(problem) = self.copies(task, &target) {
            arrival.result = Err(problem);
            return arrival;
        }
        if task.test
            && let Some(newest) = history.newest()
        {
            let path = self.source.path().join(format!("test {number}.yaksha"));
            let rebuilt = history.rebuild(newest.sequence, &path);
            arrival.rebuilt = Some(rebuilt.map(|()| path).map_err(drop));
        }
        arrival.result = newest(&history).ok_or(PlaceProblem::Failed);
        arrival
    }

    /// Makes the history at `target` the same as `source`, without losing anything there.
    fn bring(
        &self,
        source: &History,
        task: &Task,
        target: &Path,
        arrival: &mut Arrival,
    ) -> Result<History, HistoryError> {
        match History::open(target) {
            Ok(mut there) => {
                if task.known.as_ref().is_some_and(|known| went_back(&there, known)) {
                    arrival.warning = Some(PlaceWarning::WentBack);
                }
                match source.relation(&there) {
                    Relation::Same | Relation::Behind => match there.pull(source) {
                        Ok(()) => return Ok(there),
                        Err(HistoryError::Damaged) => {
                            drop(there);
                            self.set_aside(target, task)?;
                            arrival.warning = Some(PlaceWarning::Damaged);
                        }
                        Err(error) => return Err(error),
                    },
                    Relation::OlderEdition => {
                        drop(there);
                        let pending = PendingFile::beside(target)?;
                        source.copy_to(&pending.path)?;
                        History::open(&pending.path)?.check(None)?;
                        pending.replace(target)?;
                        return History::open(target);
                    }
                    Relation::Ahead
                    | Relation::NewerEdition
                    | Relation::Diverged
                    | Relation::Unrelated => {
                        return Err(HistoryError::OutOfStep);
                    }
                }
            }
            Err(HistoryError::Store(StoreError::NotFound)) => {
                if task.known.is_some() {
                    arrival.warning = Some(PlaceWarning::Gone);
                }
            }
            Err(HistoryError::Damaged | HistoryError::Store(StoreError::NotAVault)) => {
                self.set_aside(target, task)?;
                arrival.warning = Some(PlaceWarning::Damaged);
            }
            Err(error) => return Err(error),
        }
        let pending = PendingFile::new(target)?;
        source.copy_to(&pending.path)?;
        History::open(&pending.path)?.check(None)?;
        pending.publish(target)?;
        History::open(target)
    }

    /// Keeps a damaged file under another name, or removes it if it holds something that the
    /// user wants to be gone.
    fn set_aside(&self, target: &Path, task: &Task) -> Result<(), StoreError> {
        if task.replace_copies.is_some() {
            return Ok(fs::remove_file(target)?);
        }
        set_aside(target, self.now)
    }

    /// Full copies: sends the newest one, and removes old ones.
    fn copies(&self, task: &Task, history: &Path) -> Result<(), PlaceProblem> {
        let newest = copies_in(&self.own, &self.vault_id)
            .into_iter()
            .filter(|copy| copy.kind == BackupKind::Full)
            .max_by_key(|copy| copy.made);
        let Some(newest) = newest else { return Ok(()) };
        let target = task.folder.join(&newest.file);
        if !target.exists() {
            let send = || -> Result<(), StoreError> {
                let pending = PendingFile::new(&target)?;
                duplicate_file(&self.own.join(&newest.file), &pending.path)?;
                pending.publish(&target)
            };
            send().map_err(|error| problem(&error.into()))?;
        }
        let there = copies_in(&task.folder, &self.vault_id);
        let old: BTreeSet<&str> = match task.replace_copies {
            // The newest one was made after the time from which copies are clean.
            Some(before) if newest.made >= before => {
                remove_set_aside(history);
                there.iter().filter(|c| c.file != newest.file).map(|c| c.file.as_str()).collect()
            }
            Some(_) => return Err(PlaceProblem::Failed),
            None => expired_copies(&there, self.now),
        };
        for file in old {
            fs::remove_file(task.folder.join(file)).map_err(|_| PlaceProblem::Failed)?;
        }
        Ok(())
    }
}

impl Arrival {
    fn failed(problem: PlaceProblem) -> Self {
        Self { result: Err(problem), warning: None, rebuilt: None }
    }
}

pub(crate) fn newest(history: &History) -> Option<Newest> {
    let newest = history.newest()?;
    Some(Newest {
        edition: history.edition(),
        sequence: newest.sequence,
        fingerprint: hex(&history.fingerprint(newest)),
    })
}

/// Whether a history no longer has a snapshot that was in it. Another edition has others.
pub(crate) fn went_back(history: &History, known: &Newest) -> bool {
    history.edition() < known.edition
        || history.edition() == known.edition
            && history.fingerprint_at(known.sequence).map(|f| hex(&f)).as_ref()
                != Some(&known.fingerprint)
}

pub(crate) fn set_aside(file: &Path, now: i64) -> Result<(), StoreError> {
    let stem = file.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let name = format!("{stem} aside {}.{EXTENSION}", time_stamp(now));
    Ok(fs::rename(file, file.with_file_name(name))?)
}

pub(crate) fn remove_set_aside(history: &Path) {
    let stem = history.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let Some(folder) = history.parent() else { return };
    for file in fs::read_dir(folder).into_iter().flatten().flatten() {
        let name = file.file_name();
        let Some(name) = name.to_str() else { continue };
        if name.starts_with(&format!("{stem} aside ")) && name.ends_with(EXTENSION) {
            let _ = fs::remove_file(file.path());
        }
    }
}

pub(crate) fn problem(error: &HistoryError) -> PlaceProblem {
    match error {
        HistoryError::Store(StoreError::DiskFull) => PlaceProblem::Full,
        HistoryError::Store(StoreError::InUse) => PlaceProblem::InUse,
        HistoryError::OutOfStep => PlaceProblem::Conflict,
        _ => PlaceProblem::Failed,
    }
}

page_types! {
    /// The result of checking every snapshot.
    #[derive(Debug, Serialize)]
    pub struct CheckView {
        pub snapshots: u32,
        /// Encrypted rows that were read and compared with their hashes.
        pub rows: u32,
        /// For each place besides the app's own folder.
        pub places: Vec<PlaceCheck>,
    }

    #[derive(Debug, PartialEq, Eq, Serialize)]
    pub struct PlaceCheck {
        pub folder: String,
        pub found: Found,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
    #[serde(rename_all = "snake_case")]
    pub enum Found {
        /// Complete and unchanged.
        Good,
        /// Unchanged, but without the newest snapshots.
        Behind,
        Away,
        Damaged,
        /// It could not be read, or it is another history.
        Other,
    }
}

/// Checks the places, after the app has proven its own history.
pub struct CheckJob {
    pub(crate) checked: Checked,
    pub(crate) source: TempDir,
    pub(crate) file: String,
    pub(crate) places: Vec<PathBuf>,
}

impl CheckJob {
    pub fn run(self) -> CheckView {
        let source = History::open(&self.source.path().join(&self.file));
        let places = (self.places.iter())
            .map(|folder| PlaceCheck {
                folder: folder.to_string_lossy().into_owned(),
                found: source.as_ref().map_or(Found::Other, |source| self.look(source, folder)),
            })
            .collect();
        CheckView {
            snapshots: self.checked.snapshots as u32,
            rows: self.checked.rows as u32,
            places,
        }
    }

    fn look(&self, source: &History, folder: &Path) -> Found {
        let _place = PLACE.lock().unwrap_or_else(PoisonError::into_inner);
        if !folder.is_dir() {
            return Found::Away;
        }
        let there = match History::open(&folder.join(&self.file)) {
            Ok(there) => there,
            Err(HistoryError::Damaged) => return Found::Damaged,
            Err(HistoryError::Store(StoreError::NotFound)) => return Found::Behind,
            Err(_) => return Found::Other,
        };
        match (there.check(None), source.relation(&there)) {
            (Err(HistoryError::Damaged), _) => Found::Damaged,
            (Ok(_), Relation::Same) => Found::Good,
            (Ok(_), Relation::Behind | Relation::OlderEdition) => Found::Behind,
            _ => Found::Other,
        }
    }
}
