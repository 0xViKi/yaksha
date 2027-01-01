//! Taking snapshots, checking them, and keeping copies of a history in step.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use rusqlite::backup::{Backup, StepResult};
use rusqlite::{Connection, OpenFlags, TransactionBehavior, params};
use sha2::{Digest, Sha256};
use yaksha_vault::file::{Claim, StoreError, connect, lift_work_limit, new_file, signed};
use yaksha_vault::format::{
    RecordDigest, RecordRow, SlotRow, State, decode_record, decode_slot, encode_record,
    encode_slot, manifest_message,
};
use yaksha_vault::store::Meta;
use yaksha_vault::{SnapshotKeys, Vault, VaultError, rebuild};

use crate::chain::{Fingerprint, Identity, Kind, Snapshot};
use crate::file::{self, STILL, Span};

/// The `item_id` of the password and recovery slots. Items have random ones.
pub(crate) const SLOT: [u8; 16] = [0; 16];

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum HistoryError {
    #[error("the history is damaged or was modified outside Yaksha")]
    Damaged,
    #[error("the history was made with other keys")]
    OtherKeys,
    #[error("there is no such snapshot, or it was thinned out")]
    NoSnapshot,
    #[error("the two histories are not in step")]
    OutOfStep,
    #[error(transparent)]
    Vault(VaultError),
    #[error(transparent)]
    Store(StoreError),
}

impl From<StoreError> for HistoryError {
    fn from(error: StoreError) -> Self {
        match error {
            StoreError::Malformed => Self::Damaged,
            other => Self::Store(other),
        }
    }
}

impl From<rusqlite::Error> for HistoryError {
    fn from(error: rusqlite::Error) -> Self {
        StoreError::from(error).into()
    }
}

impl From<VaultError> for HistoryError {
    fn from(error: VaultError) -> Self {
        match error {
            VaultError::Store(error) => error.into(),
            VaultError::DamagedOrModified => Self::Damaged,
            other => Self::Vault(other),
        }
    }
}

pub(crate) type Result<T, E = HistoryError> = std::result::Result<T, E>;

/// How another history relates to this one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Relation {
    Same,
    /// The other one only misses the newest snapshots.
    Behind,
    /// The other one has everything in this one, and more.
    Ahead,
    /// The other one was not yet rewritten.
    OlderEdition,
    NewerEdition,
    /// The same history, but with different snapshots.
    Diverged,
    /// Made for another vault or by another computer.
    Unrelated,
}

/// What a complete check found to be right.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Checked {
    /// Snapshots that can still be restored.
    pub snapshots: usize,
    /// Encrypted rows they are made of.
    pub rows: usize,
}

/// What changed since the snapshot before, leaving out thinned ones.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Difference {
    /// Items with another current version, and the folders and tags.
    pub items: BTreeSet<[u8; 16]>,
    /// The password or the recovery key.
    pub locks: bool,
}

/// The rows of one snapshot, by item and revision.
type Rows = BTreeMap<([u8; 16], u64), [u8; 32]>;

/// An open history file. It holds the exclusive lock until it is dropped.
pub struct History {
    // Dropped in this order: the claim must outlast the connection.
    conn: Connection,
    _claim: Claim,
    pub(crate) id: Identity,
    snapshots: Vec<Snapshot>,
    #[cfg(feature = "test-hooks")]
    fail_next_commit: bool,
}

impl History {
    /// Creates an empty history in a new file.
    pub fn create(path: &Path, vault_id: &[u8; 16], history_id: &[u8; 16]) -> Result<Self> {
        let id = Identity { vault_id: *vault_id, history_id: *history_id, edition: 1 };
        Self::create_edition(path, id)
    }

    pub(crate) fn create_edition(path: &Path, id: Identity) -> Result<Self> {
        let (conn, claim) = new_file(path, |path| file::create(path, &id))?;
        Ok(Self::new(conn, claim, id, vec![]))
    }

    /// Opens a history and checks the chain. `check` proves the rest.
    pub fn open(path: &Path) -> Result<Self> {
        let (conn, claim) = file::open(path)?;
        let id = file::identity(&conn)?;
        let snapshots = file::snapshots(&conn, &id)?;
        Ok(Self::new(conn, claim, id, snapshots))
    }

    fn new(conn: Connection, claim: Claim, id: Identity, snapshots: Vec<Snapshot>) -> Self {
        Self {
            conn,
            _claim: claim,
            id,
            snapshots,
            #[cfg(feature = "test-hooks")]
            fail_next_commit: false,
        }
    }

    pub fn vault_id(&self) -> &[u8; 16] {
        &self.id.vault_id
    }

    pub fn history_id(&self) -> &[u8; 16] {
        &self.id.history_id
    }

    /// Goes up when the whole history is rewritten.
    pub fn edition(&self) -> u32 {
        self.id.edition
    }

    /// Every snapshot, oldest first, with the stubs of thinned ones.
    pub fn snapshots(&self) -> &[Snapshot] {
        &self.snapshots
    }

    pub fn newest(&self) -> Option<&Snapshot> {
        self.snapshots.last()
    }

    pub fn fingerprint(&self, snapshot: &Snapshot) -> Fingerprint {
        snapshot.fingerprint(&self.id)
    }

    /// The fingerprint of the snapshot with this number, if there is one.
    pub fn fingerprint_at(&self, sequence: u64) -> Option<Fingerprint> {
        self.at(sequence).map(|snapshot| snapshot.fingerprint(&self.id))
    }

    /// Whether the newest snapshot was sealed with these keys. True for an empty history.
    pub fn sealed_by(&self, keys: &SnapshotKeys) -> bool {
        self.id.vault_id == *keys.vault_id()
            && self.newest().is_none_or(|s| keys.sealed(&s.fingerprint(&self.id), &s.seal))
    }

    fn at(&self, sequence: u64) -> Option<&Snapshot> {
        self.snapshots.get(usize::try_from(sequence.checked_sub(1)?).ok()?)
    }

    fn restorable(&self, sequence: u64) -> Result<&Snapshot> {
        self.at(sequence).filter(|s| !s.thinned).ok_or(HistoryError::NoSnapshot)
    }

    // Writing

    /// Adds the vault as it is now. Only rows that are not in the newest snapshot are written.
    pub fn append(
        &mut self,
        vault: &Vault,
        made: i64,
        kind: Kind,
        note: Option<&str>,
    ) -> Result<u64> {
        let keys = vault.snapshot_keys();
        if !self.sealed_by(&keys) {
            return Err(HistoryError::OtherKeys);
        }
        let sequence = self.snapshots.len() as u64 + 1;
        let manifest = vault.manifest();
        let slots = manifest.slots.each_ref().map(encode_slot);
        let mut missing: Rows = manifest
            .records
            .iter()
            .map(|r| ((r.item_id, r.revision), r.sha256))
            .chain(
                manifest
                    .slots
                    .iter()
                    .zip(&slots)
                    .map(|(s, b)| ((SLOT, s.slot_type as u64), sha256(b))),
            )
            .collect();
        if missing.len() != manifest.records.len() + 2 {
            return Err(HistoryError::Damaged);
        }

        let note = note.filter(|note| !note.is_empty());
        let note = note.map(|n| keys.seal_note(&self.id.history_id, sequence, n)).transpose()?;
        let mut snapshot = Snapshot {
            sequence,
            parent: self.newest().map_or([0; 32], |s| s.fingerprint(&self.id)),
            made,
            kind,
            generation: manifest.meta.generation,
            items: u32::try_from(manifest.report.items).map_err(|_| HistoryError::Damaged)?,
            state_hash: sha256(&manifest.message()),
            manifest_tag: manifest.meta.manifest_tag,
            note,
            thinned: false,
            seal: [0; 32],
        };
        snapshot.seal = keys.seal(&snapshot.fingerprint(&self.id));

        self.transaction(|conn| {
            for span in file::open_spans(conn)? {
                let key = (span.item_id, span.revision);
                if missing.get(&key) == Some(&span.hash) {
                    missing.remove(&key);
                } else {
                    file::remove_span(conn, &span)?;
                    file::insert_span(conn, &Span { last: sequence - 1, ..span })?;
                }
            }
            for ((item_id, revision), hash) in &missing {
                let bytes = if *item_id == SLOT {
                    slots[*revision as usize - 1].clone()
                } else {
                    encode_record(&vault.encrypted(*item_id, *revision)?)
                };
                file::insert_object(conn, hash, &bytes)?;
                let (item_id, revision, hash) = (*item_id, *revision, *hash);
                let span = Span { item_id, revision, hash, first: sequence, last: STILL as u64 };
                file::insert_span(conn, &span)?;
            }
            file::insert_snapshot(conn, &snapshot)
                .and_then(|()| file::sweep(conn))
                .map_err(Into::into)
        })?;
        self.snapshots.push(snapshot);
        Ok(sequence)
    }

    /// Gives up snapshots and the rows that only they have. The newest one always stays.
    pub fn thin(&mut self, sequences: &BTreeSet<u64>) -> Result<()> {
        let newest = self.snapshots.len() as u64;
        let gone: Vec<u64> = (self.snapshots.iter())
            .filter(|s| !s.thinned && s.sequence != newest && sequences.contains(&s.sequence))
            .map(|s| s.sequence)
            .collect();
        if gone.is_empty() {
            return Ok(());
        }
        self.transaction(|conn| mark_thinned(conn, &gone))?;
        for sequence in gone {
            self.snapshots[sequence as usize - 1].thinned = true;
        }
        Ok(())
    }

    /// How `other` relates to this history.
    pub fn relation(&self, other: &Self) -> Relation {
        if (self.id.vault_id, self.id.history_id) != (other.id.vault_id, other.id.history_id) {
            return Relation::Unrelated;
        }
        if other.id.edition != self.id.edition {
            let newer = other.id.edition > self.id.edition;
            return if newer { Relation::NewerEdition } else { Relation::OlderEdition };
        }
        let (mine, theirs) = (self.snapshots.len(), other.snapshots.len());
        let common = mine.min(theirs) as u64;
        if common > 0 && self.fingerprint_at(common) != other.fingerprint_at(common) {
            return Relation::Diverged;
        }
        match theirs.cmp(&mine) {
            std::cmp::Ordering::Less => Relation::Behind,
            std::cmp::Ordering::Equal => Relation::Same,
            std::cmp::Ordering::Greater => Relation::Ahead,
        }
    }

    /// Takes over everything that `source` has, including what it thinned out. This history must
    /// not have anything else. Every row is checked against its hash on the way.
    pub fn pull(&mut self, source: &Self) -> Result<()> {
        if !matches!(source.relation(self), Relation::Same | Relation::Behind) {
            return Err(HistoryError::OutOfStep);
        }
        let theirs: BTreeSet<Span> = file::spans(&source.conn)?.into_iter().collect();
        let mine: BTreeSet<Span> = file::spans(&self.conn)?.into_iter().collect();
        let new = &source.snapshots[self.snapshots.len()..];
        let thinned: Vec<u64> = (self.snapshots.iter().zip(&source.snapshots))
            .filter(|(mine, theirs)| theirs.thinned && !mine.thinned)
            .map(|(mine, _)| mine.sequence)
            .collect();
        if theirs == mine && new.is_empty() && thinned.is_empty() {
            return Ok(());
        }
        let have: BTreeSet<[u8; 32]> = mine.iter().map(|span| span.hash).collect();
        self.transaction(|conn| {
            for span in mine.difference(&theirs) {
                file::remove_span(conn, span)?;
            }
            for span in theirs.difference(&mine) {
                if !have.contains(&span.hash) {
                    file::insert_object(conn, &span.hash, &source.object(&span.hash)?)?;
                }
                file::insert_span(conn, span)?;
            }
            for snapshot in new {
                file::insert_snapshot(conn, snapshot)?;
            }
            mark_thinned(conn, &thinned)
        })?;
        self.snapshots = source.snapshots.clone();
        Ok(())
    }

    /// Writes an identical history to a new file.
    pub fn copy_to(&self, path: &Path) -> Result<()> {
        Ok(new_file(path, |path| {
            let mut target = connect(path, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
            lift_work_limit(&mut target)?;
            match Backup::new(&self.conn, &mut target)?.step(-1)? {
                StepResult::Done => {}
                _ => return Err(StoreError::InUse),
            }
            Ok(target.close().map_err(|(_, error)| error)?)
        })?)
    }

    /// Saves everything or nothing.
    pub(crate) fn transaction<T>(
        &mut self,
        write: impl FnOnce(&Connection) -> Result<T>,
    ) -> Result<T> {
        #[cfg(feature = "test-hooks")]
        let fail = std::mem::take(&mut self.fail_next_commit);
        let tx = self.conn.transaction_with_behavior(TransactionBehavior::Exclusive)?;
        let value = write(&tx)?;
        #[cfg(feature = "test-hooks")]
        if fail {
            return Err(StoreError::DiskFull.into());
        }
        tx.commit()?;
        Ok(value)
    }

    /// Makes the next change write everything, then fail as if the disk were full.
    #[cfg(feature = "test-hooks")]
    pub fn fail_next_commit(&mut self) {
        self.fail_next_commit = true;
    }

    pub(crate) fn snapshots_mut(&mut self) -> &mut Vec<Snapshot> {
        &mut self.snapshots
    }

    // Reading

    /// Checks every row and every snapshot that is left. With the keys of the vault, it also
    /// proves that Yaksha made them, and not somebody who recalculated the fingerprints.
    pub fn check(&self, keys: Option<&SnapshotKeys>) -> Result<Checked> {
        if let Some(keys) = keys {
            let all = self.snapshots.iter();
            let mut sealed = all.map(|s| keys.sealed(&s.fingerprint(&self.id), &s.seal));
            if self.id.vault_id != *keys.vault_id() || !sealed.all(|sealed| sealed) {
                return Err(HistoryError::OtherKeys);
            }
        }
        let mut hashes = BTreeSet::new();
        for span in file::spans(&self.conn)? {
            hashes.insert(span.hash);
            if span.item_id == SLOT {
                let slot = self.slot(&span.hash)?;
                if slot.slot_type as u64 != span.revision {
                    return Err(HistoryError::Damaged);
                }
            } else {
                let row = self.record(&span.hash)?;
                if (row.id.item_id, row.id.revision) != (span.item_id, span.revision) {
                    return Err(HistoryError::Damaged);
                }
            }
        }
        let rows: i64 = self.conn.query_row("SELECT count(*) FROM objects", [], |r| r.get(0))?;
        if rows != hashes.len() as i64 {
            return Err(HistoryError::Damaged);
        }

        let mut snapshots = 0;
        self.walk(|snapshot, rows, _| {
            let message = self.message(snapshot, rows)?;
            let proven = keys.is_none_or(|keys| keys.proves(&message, &snapshot.manifest_tag));
            if sha256(&message) != snapshot.state_hash || !proven {
                return Err(HistoryError::Damaged);
            }
            snapshots += 1;
            Ok(())
        })?;
        Ok(Checked { snapshots, rows: hashes.len() })
    }

    /// What each remaining snapshot changed.
    pub fn differences(&self) -> Result<BTreeMap<u64, Difference>> {
        let mut current: BTreeMap<[u8; 16], (u64, [u8; 32])> = BTreeMap::new();
        let mut locks = Rows::new();
        let mut all = BTreeMap::new();
        self.walk(|snapshot, rows, touched| {
            let mut difference = Difference::default();
            for item_id in touched {
                let of_item = || rows.range((*item_id, 0)..=(*item_id, u64::MAX));
                if *item_id == SLOT {
                    let now = of_item().map(|(key, hash)| (*key, *hash)).collect();
                    difference.locks = locks != now;
                    locks = now;
                    continue;
                }
                let now = of_item().next_back().map(|((_, revision), hash)| (*revision, *hash));
                let before = match now {
                    Some(now) => current.insert(*item_id, now),
                    None => current.remove(item_id),
                };
                if before != now {
                    difference.items.insert(*item_id);
                }
            }
            all.insert(snapshot.sequence, difference);
            Ok(())
        })?;
        Ok(all)
    }

    /// The current version of each item in a snapshot, and of the folders and tags.
    pub fn current(&self, sequence: u64) -> Result<BTreeMap<[u8; 16], [u8; 32]>> {
        self.restorable(sequence)?;
        let rows = self.rows(sequence)?;
        // Later revisions come later, and replace earlier ones.
        Ok(rows
            .into_iter()
            .filter(|((id, _), _)| *id != SLOT)
            .map(|((id, _), h)| (id, h))
            .collect())
    }

    /// One encrypted record.
    pub fn record(&self, hash: &[u8; 32]) -> Result<RecordRow> {
        decode_record(&self.object(hash)?).ok_or(HistoryError::Damaged)
    }

    pub(crate) fn slot(&self, hash: &[u8; 32]) -> Result<SlotRow> {
        decode_slot(&self.object(hash)?).ok_or(HistoryError::Damaged)
    }

    /// The bytes of a row, which must fit its hash.
    fn object(&self, hash: &[u8; 32]) -> Result<Vec<u8>> {
        let bytes = file::object(&self.conn, hash)?;
        if sha256(&bytes) == *hash { Ok(bytes) } else { Err(HistoryError::Damaged) }
    }

    /// Writes a snapshot as an ordinary vault file, which must not exist yet. Open that file to
    /// prove that it is genuine: it has the password of that time.
    pub fn rebuild(&self, sequence: u64, path: &Path) -> Result<()> {
        let snapshot = self.restorable(sequence)?;
        let rows = self.rows(sequence)?;
        if sha256(&self.message(snapshot, &rows)?) != snapshot.state_hash {
            return Err(HistoryError::Damaged);
        }
        let slots = [1, 2].map(|slot_type| rows.get(&(SLOT, slot_type)));
        let [Some(password), Some(recovery)] = slots else { return Err(HistoryError::Damaged) };
        let slots = [self.slot(password)?, self.slot(recovery)?];
        let meta = Meta {
            vault_id: self.id.vault_id,
            generation: snapshot.generation,
            manifest_tag: snapshot.manifest_tag,
        };
        let records = rows.iter().filter(|((id, _), _)| *id != SLOT).map(|(_, hash)| {
            self.record(hash).map_err(|error| match error {
                HistoryError::Store(error) => error,
                _ => StoreError::Malformed,
            })
        });
        Ok(rebuild(path, &meta, &slots, records)?)
    }

    fn rows(&self, sequence: u64) -> Result<Rows> {
        let mut query = self.conn.prepare(
            "SELECT item_id, revision, hash FROM spans WHERE first <= ?1 AND last >= ?1",
        )?;
        let mut found = query.query(params![signed(sequence)?])?;
        let mut rows = Rows::new();
        while let Some(row) = found.next()? {
            let revision: i64 = row.get(1)?;
            if rows.insert((row.get(0)?, revision as u64), row.get(2)?).is_some() {
                return Err(HistoryError::Damaged);
            }
        }
        Ok(rows)
    }

    fn message(&self, snapshot: &Snapshot, rows: &Rows) -> Result<Vec<u8>> {
        manifest(&self.id.vault_id, snapshot.generation, rows)
    }

    /// Visits every remaining snapshot in order, with its rows and the items whose rows are not
    /// the same as in the visit before.
    pub(crate) fn walk(
        &self,
        visit: impl FnMut(&Snapshot, &Rows, &BTreeSet<[u8; 16]>) -> Result<()>,
    ) -> Result<()> {
        walk(&self.snapshots, file::spans(&self.conn)?, visit)
    }

    pub(crate) fn spans(&self) -> Result<Vec<Span>> {
        Ok(file::spans(&self.conn)?)
    }
}

pub(crate) fn walk(
    snapshots: &[Snapshot],
    mut spans: Vec<Span>,
    mut visit: impl FnMut(&Snapshot, &Rows, &BTreeSet<[u8; 16]>) -> Result<()>,
) -> Result<()> {
    spans.sort_by_key(|span| span.first);
    let mut coming = spans.iter().peekable();
    let mut ends: BTreeSet<(u64, [u8; 16], u64)> = BTreeSet::new();
    let (mut rows, mut touched) = (Rows::new(), BTreeSet::new());
    for snapshot in snapshots {
        while let Some(end) = ends.first().copied().filter(|end| end.0 < snapshot.sequence) {
            ends.remove(&end);
            rows.remove(&(end.1, end.2));
            touched.insert(end.1);
        }
        while let Some(span) = coming.next_if(|span| span.first <= snapshot.sequence) {
            if span.last < snapshot.sequence {
                return Err(HistoryError::Damaged);
            }
            if rows.insert((span.item_id, span.revision), span.hash).is_some() {
                return Err(HistoryError::Damaged);
            }
            ends.insert((span.last, span.item_id, span.revision));
            touched.insert(span.item_id);
        }
        if !snapshot.thinned {
            visit(snapshot, &rows, &touched)?;
            touched.clear();
        }
    }
    // A span must end with a snapshot that exists, or still be open.
    let newest = snapshots.len() as u64;
    let valid = |span: &Span| span.last == STILL as u64 || span.last < newest;
    if coming.next().is_some() || !spans.iter().all(valid) {
        return Err(HistoryError::Damaged);
    }
    Ok(())
}

/// What the manifest of a vault with these rows covers.
pub(crate) fn manifest(vault_id: &[u8; 16], generation: u64, rows: &Rows) -> Result<Vec<u8>> {
    let slot = |slot_type| rows.get(&(SLOT, slot_type)).copied().ok_or(HistoryError::Damaged);
    let slots = [(1, slot(1)?), (2, slot(2)?)];
    let records: Vec<RecordDigest> = rows
        .iter()
        .filter(|((item_id, _), _)| *item_id != SLOT)
        .map(|((item_id, revision), sha256)| RecordDigest {
            item_id: *item_id,
            revision: *revision,
            sha256: *sha256,
        })
        .collect();
    if records.len() + 2 != rows.len() {
        return Err(HistoryError::Damaged);
    }
    Ok(manifest_message(vault_id, generation, slots, &records))
}

pub(crate) fn is_deleted(row: &RecordRow) -> bool {
    row.id.state == State::Deleted
}

fn mark_thinned(conn: &Connection, sequences: &[u64]) -> Result<()> {
    let mut mark = conn.prepare("UPDATE snapshots SET thinned = 1 WHERE sequence = ?1")?;
    for sequence in sequences {
        mark.execute([signed(*sequence)?])?;
    }
    Ok(file::sweep(conn)?)
}

pub(crate) fn sha256(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}
