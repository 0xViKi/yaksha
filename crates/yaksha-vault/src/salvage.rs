//! Reading what is left of a damaged vault. Nothing here writes to the file.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use yaksha_crypto::RecoveryKey;

use crate::VaultError;
use crate::format::{Kind, SlotRow};
use crate::model::{ItemId, Organiser, Secret, Summary};
use crate::store::Store;
use crate::vault::{Keys, unlock_with_password, unlock_with_recovery};

/// The records that could still be verified one by one.
///
/// The list as a whole is not verified. Warn the user that items may be missing or out of date,
/// and that deleted items may reappear.
pub struct Salvage {
    /// The newest readable revision of each item, including items in Trash.
    pub readable: Vec<(ItemId, Summary, Secret)>,
    /// The newest readable folders, tags and favourites. They can mention items that are missing
    /// from `readable`.
    pub organiser: Option<Organiser>,
    /// Stored revisions that could not be read.
    pub unreadable: u64,
}

pub fn salvage(path: &Path, password: &str) -> Result<Salvage, VaultError> {
    read(path, |slots, vault_id| unlock_with_password(slots, vault_id, password))
}

/// For a vault whose password slot is damaged, or whose password is lost as well.
pub fn salvage_with_recovery_key(path: &Path, recovery: &str) -> Result<Salvage, VaultError> {
    let recovery = RecoveryKey::parse(recovery)?;
    read(path, |slots, vault_id| unlock_with_recovery(slots, vault_id, &recovery))
}

fn read(
    path: &Path,
    unlock: impl FnOnce(&[SlotRow; 2], &[u8; 16]) -> Result<Arc<Keys>, VaultError>,
) -> Result<Salvage, VaultError> {
    let store = Store::open_read_only(path)?;
    let vault_id = store.meta()?.vault_id;
    let keys = unlock(&store.slots()?, &vault_id)?;

    let mut newest: BTreeMap<[u8; 16], (u64, Summary, Secret)> = BTreeMap::new();
    let mut organiser: Option<(u64, Organiser)> = None;
    let mut unreadable = 0;
    store.for_each_readable(|row| {
        let Some(row) = row else {
            unreadable += 1;
            return;
        };
        if row.body.is_none() {
            return;
        }
        if row.id.kind == Kind::Organiser {
            match keys.open_organiser(&vault_id, &row) {
                Ok(found) if organiser.as_ref().is_none_or(|(r, _)| *r < row.id.revision) => {
                    organiser = Some((row.id.revision, found));
                }
                Ok(_) => {}
                Err(_) => unreadable += 1,
            }
            return;
        }
        let parts = (keys.open_summary(&vault_id, &row), keys.open_secret(&vault_id, &row));
        let (Ok(summary), Ok(secret)) = parts else {
            unreadable += 1;
            return;
        };
        let revision = row.id.revision;
        if newest.get(&row.id.item_id).is_none_or(|(other, ..)| *other < revision) {
            newest.insert(row.id.item_id, (revision, summary, secret));
        }
    })?;
    let readable = newest
        .into_iter()
        .map(|(id, (_, summary, secret))| (ItemId(id), summary, secret))
        .collect();
    Ok(Salvage { readable, organiser: organiser.map(|(_, o)| o), unreadable })
}
