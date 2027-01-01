//! Writing a whole history again, without some items or with new keys.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use yaksha_vault::format::{Kind, encode_record, encode_slot};
use yaksha_vault::{ItemId, SnapshotKeys};

use crate::chain::Identity;
use crate::file;
use crate::history::{History, HistoryError, Result, SLOT, is_deleted, manifest, sha256, walk};

/// What becomes different in the next edition of a history.
pub struct Rewrite<'a> {
    /// The keys that the history has now.
    pub keys: &'a SnapshotKeys,
    /// The keys it gets. Every snapshot then opens with the password and recovery key that
    /// belong to them.
    pub new_keys: Option<&'a SnapshotKeys>,
    /// Items to remove from every snapshot. Only the markers of their deletion stay.
    pub forget: &'a BTreeSet<ItemId>,
}

impl History {
    /// Writes the next edition of this history to a new file, and checks it completely. This one
    /// stays as it is.
    pub fn rewrite(&self, path: &Path, change: &Rewrite) -> Result<History> {
        self.check(Some(change.keys))?;
        let id = Identity { edition: self.id.edition + 1, ..self.id };
        let keys = change.new_keys.unwrap_or(change.keys);
        let mut next = History::create_edition(path, id)?;
        let written = self.write_next(&mut next, change, keys);
        let checked = written.and_then(|()| next.check(Some(keys)));
        if let Err(error) = checked {
            drop(next);
            yaksha_vault::file::remove_vault_file(path);
            return Err(error);
        }
        Ok(next)
    }

    fn write_next(&self, next: &mut History, change: &Rewrite, keys: &SnapshotKeys) -> Result<()> {
        let id = next.id;
        let forgotten: BTreeSet<[u8; 16]> = change.forget.iter().map(|id| *id.as_bytes()).collect();
        // The hash of each old row, and of the row that replaces it, if any.
        let mut rows: BTreeMap<[u8; 32], Option<[u8; 32]>> = BTreeMap::new();
        let old_spans = self.spans()?;
        let snapshots = next.transaction(|conn| {
            let mut spans = Vec::with_capacity(old_spans.len());
            for span in &old_spans {
                let new = match rows.get(&span.hash) {
                    Some(new) => *new,
                    None => {
                        let bytes =
                            self.next_row(span.item_id == SLOT, &span.hash, change, &forgotten)?;
                        let new = bytes.as_ref().map(|bytes| sha256(bytes));
                        if let (Some(hash), Some(bytes)) = (&new, &bytes) {
                            file::insert_object(conn, hash, bytes)?;
                        }
                        rows.insert(span.hash, new);
                        new
                    }
                };
                if let Some(hash) = new {
                    let span = file::Span { hash, ..*span };
                    file::insert_span(conn, &span)?;
                    spans.push(span);
                }
            }

            // How many items each snapshot had that are now gone.
            let mut fewer = BTreeMap::new();
            self.walk(|snapshot, rows, _| {
                let mut count = 0;
                for item_id in &forgotten {
                    let current = rows.range((*item_id, 0)..=(*item_id, u64::MAX)).next_back();
                    if let Some((_, hash)) = current {
                        count += u32::from(!is_deleted(&self.record(hash)?));
                    }
                }
                fewer.insert(snapshot.sequence, count);
                Ok(())
            })?;
            let mut states = BTreeMap::new();
            walk(self.snapshots(), spans, |snapshot, rows, _| {
                let message = manifest(&id.vault_id, snapshot.generation, rows)?;
                states.insert(snapshot.sequence, (sha256(&message), keys.tag(&message)));
                Ok(())
            })?;

            let mut snapshots = self.snapshots().to_vec();
            let mut parent = [0; 32];
            for snapshot in &mut snapshots {
                let sequence = snapshot.sequence;
                if let Some((state_hash, manifest_tag)) = states.get(&sequence) {
                    (snapshot.state_hash, snapshot.manifest_tag) = (*state_hash, *manifest_tag);
                }
                let fewer = fewer.get(&sequence).copied().unwrap_or(0);
                snapshot.items = snapshot.items.checked_sub(fewer).ok_or(HistoryError::Damaged)?;
                if let (Some(note), Some(new)) = (&snapshot.note, change.new_keys) {
                    let text = change.keys.open_note(&id.history_id, sequence, note)?;
                    snapshot.note = Some(new.seal_note(&id.history_id, sequence, &text)?);
                }
                snapshot.parent = parent;
                parent = snapshot.fingerprint(&id);
                snapshot.seal = keys.seal(&parent);
                file::insert_snapshot(conn, snapshot)?;
            }
            Ok(snapshots)
        })?;
        *next.snapshots_mut() = snapshots;
        Ok(())
    }

    fn next_row(
        &self,
        slot: bool,
        hash: &[u8; 32],
        change: &Rewrite,
        forgotten: &BTreeSet<[u8; 16]>,
    ) -> Result<Option<Vec<u8>>> {
        if slot {
            let old = self.slot(hash)?;
            let new = change.new_keys.map(|new| &new.slots()[old.slot_type as usize - 1]);
            return Ok(Some(encode_slot(new.unwrap_or(&old))));
        }
        let mut row = self.record(hash)?;
        if row.id.kind == Kind::Organiser {
            if let Some(without) = change.keys.without(&row, change.forget)? {
                row = without;
            }
        } else if forgotten.contains(&row.id.item_id) && !is_deleted(&row) {
            return Ok(None);
        }
        if let Some(new) = change.new_keys {
            row = change.keys.relocked(&row, new)?;
        }
        Ok(Some(encode_record(&row)))
    }
}
