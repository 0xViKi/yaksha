//! Snapshots and the fingerprints that chain them.

use sha2::{Digest, Sha256};
use yaksha_crypto::Sealed;
use yaksha_vault::format::{FORMAT_VERSION, label};

pub type Fingerprint = [u8; 32];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Automatic = 1,
    /// Made by the user, and never thinned out.
    Manual = 2,
}

/// The vault at one moment. Everything but `thinned` is covered by the fingerprint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot {
    /// 1 for the first one in a history.
    pub sequence: u64,
    /// The fingerprint of the one before, or zeros.
    pub parent: Fingerprint,
    /// Unix seconds.
    pub made: i64,
    pub kind: Kind,
    /// The generation of the vault.
    pub generation: u64,
    /// Items that were not permanently deleted.
    pub items: u32,
    /// SHA-256 of what the vault's manifest covers.
    pub state_hash: [u8; 32],
    pub manifest_tag: [u8; 32],
    pub note: Option<Sealed>,
    /// Its rows are gone, and only this stub is left.
    pub thinned: bool,
    pub seal: [u8; 32],
}

/// Which history a snapshot belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Identity {
    pub(crate) vault_id: [u8; 16],
    pub(crate) history_id: [u8; 16],
    pub(crate) edition: u32,
}

impl Snapshot {
    pub(crate) fn fingerprint(&self, id: &Identity) -> Fingerprint {
        let note = self.note.as_ref();
        let note = Sha256::new()
            .chain_update(note.map_or(&[][..], |n| &n.nonce))
            .chain_update(note.map_or(&[][..], |n| &n.ciphertext))
            .finalize();
        Sha256::new()
            .chain_update(label("ykv1/snapshot"))
            .chain_update(FORMAT_VERSION.to_le_bytes())
            .chain_update(id.vault_id)
            .chain_update(id.history_id)
            .chain_update(id.edition.to_le_bytes())
            .chain_update(self.sequence.to_le_bytes())
            .chain_update(self.parent)
            .chain_update(self.made.to_le_bytes())
            .chain_update([self.kind as u8])
            .chain_update(self.generation.to_le_bytes())
            .chain_update(self.items.to_le_bytes())
            .chain_update(self.state_hash)
            .chain_update(self.manifest_tag)
            .chain_update(note)
            .finalize()
            .into()
    }
}
