//! What a history of the vault needs: encrypted rows, seals, and making a vault file from rows.
//!
//! The history itself never gets a key. It asks [`SnapshotKeys`], which ends with the vault.

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Arc;

use yaksha_crypto::{Key32, Purpose, Sealed, derive, manifest_mac, open, same, seal};
use zeroize::Zeroizing;

use crate::copy::CopyReport;
use crate::credentials::{Recovery, Replacement};
use crate::format::{
    Kind, RecordDigest, RecordRow, SlotRow, digest, label, manifest_message, pad, slot_digest,
    unpad,
};
use crate::model::{ItemId, Organiser, Secret, Summary};
use crate::store::{Meta, Store};
use crate::vault::{Keys, Rewrapped, Vault, VaultError};

/// Everything that is in the vault at this moment, without the content.
pub struct Manifest {
    pub meta: Meta,
    pub slots: [SlotRow; 2],
    pub records: Vec<RecordDigest>,
    pub report: CopyReport,
}

impl Manifest {
    /// The bytes that the manifest tag covers.
    pub fn message(&self) -> Vec<u8> {
        let slots = self.slots.each_ref().map(|slot| (slot.slot_type as u8, slot_digest(slot)));
        manifest_message(&self.meta.vault_id, self.meta.generation, slots, &self.records)
    }
}

/// The keys of a vault at one moment, and the two slots that lead to them. Drop it soon: it
/// keeps the keys in memory, even if the vault locks.
pub struct SnapshotKeys {
    vault_id: [u8; 16],
    keys: Arc<Keys>,
    slots: [SlotRow; 2],
    /// Record keys that the vault has already locked with `keys`, by the digest of the old row.
    rewrapped: Arc<Rewrapped>,
}

impl SnapshotKeys {
    pub fn vault_id(&self) -> &[u8; 16] {
        &self.vault_id
    }

    pub fn slots(&self) -> &[SlotRow; 2] {
        &self.slots
    }

    /// The manifest tag for these bytes.
    pub fn tag(&self, message: &[u8]) -> [u8; 32] {
        manifest_mac(&self.keys.manifest, message)
    }

    pub fn proves(&self, message: &[u8], tag: &[u8; 32]) -> bool {
        same(&self.tag(message), tag)
    }

    /// Signs the fingerprint of a snapshot.
    pub fn seal(&self, fingerprint: &[u8; 32]) -> [u8; 32] {
        manifest_mac(&self.derived(Purpose::History), fingerprint)
    }

    pub fn sealed(&self, fingerprint: &[u8; 32], seal: &[u8; 32]) -> bool {
        same(&self.seal(fingerprint), seal)
    }

    pub fn seal_note(
        &self,
        history_id: &[u8; 16],
        sequence: u64,
        note: &str,
    ) -> Result<Sealed, VaultError> {
        let padded = pad(note.as_bytes()).map_err(|_| VaultError::TooLarge)?;
        let aad = self.note_aad(history_id, sequence);
        Ok(seal(&self.derived(Purpose::HistoryNote), &aad, &padded)?)
    }

    pub fn open_note(
        &self,
        history_id: &[u8; 16],
        sequence: u64,
        note: &Sealed,
    ) -> Result<Zeroizing<String>, VaultError> {
        let aad = self.note_aad(history_id, sequence);
        let padded = open(&self.derived(Purpose::HistoryNote), &aad, note)?;
        let text = unpad(&padded).ok().and_then(|text| str::from_utf8(text).ok());
        Ok(Zeroizing::new(text.ok_or(VaultError::DamagedOrModified)?.to_owned()))
    }

    pub fn summary(&self, row: &RecordRow) -> Result<Summary, VaultError> {
        self.expect(row, Kind::Item)?;
        self.keys.open_summary(&self.vault_id, row)
    }

    pub fn secret(&self, row: &RecordRow) -> Result<Secret, VaultError> {
        self.expect(row, Kind::Item)?;
        self.keys.open_secret(&self.vault_id, row)
    }

    pub fn organiser(&self, row: &RecordRow) -> Result<Organiser, VaultError> {
        self.expect(row, Kind::Organiser)?;
        self.keys.open_organiser(&self.vault_id, row)
    }

    /// The same record with its key locked by `new`. The content is not encrypted again.
    pub fn relocked(&self, row: &RecordRow, new: &Self) -> Result<RecordRow, VaultError> {
        let mut row = row.clone();
        if let (Some((_, key)), Some(body)) =
            (new.rewrapped.get(&digest(&row).sha256), &mut row.body)
        {
            body.key = key.clone();
            return Ok(row);
        }
        self.keys.relocked(&self.vault_id, &row, &new.keys)
    }

    /// An organiser record that no longer mentions `items`, or `None` if it did not before.
    pub fn without(
        &self,
        row: &RecordRow,
        items: &BTreeSet<ItemId>,
    ) -> Result<Option<RecordRow>, VaultError> {
        let mut organiser = self.organiser(row)?;
        let removed = items.iter().filter(|id| organiser.remove_item(id)).count();
        if removed == 0 {
            return Ok(None);
        }
        self.keys.organiser_row(&self.vault_id, row.id, &organiser).map(Some)
    }

    fn expect(&self, row: &RecordRow, kind: Kind) -> Result<(), VaultError> {
        if row.id.kind == kind { Ok(()) } else { Err(VaultError::NotFound) }
    }

    fn derived(&self, purpose: Purpose) -> Key32 {
        derive(&self.keys.vault, &self.vault_id, purpose)
    }

    fn note_aad(&self, history_id: &[u8; 16], sequence: u64) -> Vec<u8> {
        let mut aad = label("ykv1/note");
        aad.extend_from_slice(&self.vault_id);
        aad.extend_from_slice(history_id);
        aad.extend_from_slice(&sequence.to_le_bytes());
        aad
    }
}

impl Vault {
    pub fn snapshot_keys(&self) -> SnapshotKeys {
        let keys = Arc::clone(&self.keys);
        let rewrapped = Arc::default();
        SnapshotKeys { vault_id: *self.id(), keys, slots: self.slots.clone(), rewrapped }
    }

    pub fn manifest(&self) -> Manifest {
        Manifest {
            meta: self.meta().clone(),
            slots: self.slots.clone(),
            records: self.record_digests().collect(),
            report: self.report(),
        }
    }

    /// One stored revision, still encrypted.
    pub fn encrypted(&self, item_id: [u8; 16], revision: u64) -> Result<RecordRow, VaultError> {
        self.row(ItemId(item_id), revision)
    }

    /// Saves the content of an older record as the newest version of its item. An item that was
    /// permanently deleted returns as a new one. Returns its ID.
    pub fn bring_back(&mut self, row: &RecordRow) -> Result<ItemId, VaultError> {
        let keys = self.snapshot_keys();
        self.save_again(ItemId(row.id.item_id), keys.summary(row)?, keys.secret(row)?)
    }

    /// Opens a copy with the keys of this vault and reads every record in it. The copy must also
    /// have the same password and recovery locks, so that the user can open it too.
    pub fn test_copy(&self, path: &Path) -> Result<CopyReport, VaultError> {
        let copy = self.open_copy(path)?;
        let keys = copy.snapshot_keys();
        for record in copy.record_digests() {
            let row = copy.encrypted(record.item_id, record.revision)?;
            match row.id.kind {
                _ if row.body.is_none() => {}
                Kind::Item => drop((keys.summary(&row)?, keys.secret(&row)?)),
                Kind::Organiser => drop(keys.organiser(&row)?),
            }
        }
        Ok(copy.report())
    }
}

impl Vault {
    /// The keys the vault has now, and the ones it gets with `commit_replacement`, to lock a
    /// history again. Records that are still in the vault get the same row in both.
    pub fn keys_around(
        &self,
        new: &mut Replacement,
    ) -> Result<(SnapshotKeys, SnapshotKeys), VaultError> {
        let rewrapped = Arc::new(self.rewrapped(&new.keys)?);
        new.rewrapped = Some((self.generation(), Arc::clone(&rewrapped)));
        let keys = Arc::clone(&new.keys);
        let slots = new.slots.clone();
        let new = SnapshotKeys { vault_id: new.vault_id, keys, slots, rewrapped };
        Ok((self.snapshot_keys(), new))
    }
}

impl Recovery {
    /// Like `Vault::keys_around`, before `finish`.
    pub fn keys_around(&mut self) -> Result<(SnapshotKeys, SnapshotKeys), VaultError> {
        self.vault.keys_around(&mut self.replacement)
    }

    pub fn manifest(&self) -> Manifest {
        self.vault.manifest()
    }
}

/// Writes a vault file from its parts. Nothing is checked here: open the file afterwards.
pub fn rebuild(
    path: &Path,
    meta: &Meta,
    slots: &[SlotRow; 2],
    rows: impl IntoIterator<Item = Result<RecordRow, crate::store::StoreError>>,
) -> Result<(), crate::store::StoreError> {
    Store::create(path, meta, slots, rows).map(drop)
}
