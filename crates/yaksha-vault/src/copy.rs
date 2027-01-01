//! Encrypted copies, restoring them, and format upgrades.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use yaksha_crypto::RecoveryKey;

use crate::VaultError;
use crate::claim::Claim;
use crate::format::SlotRow;
#[cfg(feature = "test-hooks")]
use crate::store::StoreError;
use crate::store::{Store, USER_VERSION, check_header, duplicate_file};
use crate::vault::{Keys, PendingFile, Vault, unlock_with_password, unlock_with_recovery};

/// What a verified copy holds, for the user to compare.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CopyReport {
    /// Items that are not permanently deleted, including those in Trash.
    pub items: u64,
    /// The newest `modified` time, or 0 for an empty vault.
    pub last_modified: i64,
}

impl Vault {
    /// Writes an encrypted copy and verifies it. An existing file is never replaced.
    ///
    /// The copy opens with the password and recovery key the vault has now.
    pub fn copy_to(&self, path: &Path) -> Result<CopyReport, VaultError> {
        let pending = PendingFile::new(path)?;
        self.store.copy_to(&pending.path)?;
        let copy = Self::load(Store::open(&pending.path)?, |slots, vault_id| {
            if *slots == self.slots && vault_id == self.id() {
                Ok(Arc::clone(&self.keys))
            } else {
                Err(VaultError::DamagedOrModified)
            }
        })?;
        let report = copy.report();
        if copy.generation() != self.generation() || report != self.report() {
            return Err(VaultError::DamagedOrModified);
        }
        copy.lock();
        pending.publish(path)?;
        Ok(report)
    }
}

impl Vault {
    /// Like `copy_to`, and opens the copy with the keys of this vault. To move a vault, use the
    /// copy from then on.
    pub fn copy_and_open(&self, path: &Path) -> Result<Vault, VaultError> {
        self.copy_to(path)?;
        let same_keys = |slots: &[SlotRow; 2], vault_id: &[u8; 16]| {
            if *slots == self.slots && vault_id == self.id() {
                Ok(Arc::clone(&self.keys))
            } else {
                Err(VaultError::DamagedOrModified)
            }
        };
        let opened = Store::open(path).map_err(Into::into).and_then(|s| Self::load(s, same_keys));
        if opened.is_err() {
            // Made above, and useless now.
            let _ = std::fs::remove_file(path);
        }
        opened
    }
}

/// Verifies a copy and restores it to a new file. The copy is only read.
pub fn restore_copy(
    copy: &Path,
    password: &str,
    new_path: &Path,
) -> Result<CopyReport, VaultError> {
    restore(copy, new_path, |slots, vault_id| unlock_with_password(slots, vault_id, password))
}

/// Like `restore_copy`, for a forgotten password. Use `Recovery` on the new file afterwards, so
/// that the copy itself stays as it is.
pub fn restore_copy_with_recovery_key(
    copy: &Path,
    recovery: &str,
    new_path: &Path,
) -> Result<CopyReport, VaultError> {
    let recovery = RecoveryKey::parse(recovery)?;
    restore(copy, new_path, |slots, vault_id| unlock_with_recovery(slots, vault_id, &recovery))
}

fn restore(
    copy: &Path,
    new_path: &Path,
    unlock: impl FnOnce(&[SlotRow; 2], &[u8; 16]) -> Result<Arc<Keys>, VaultError>,
) -> Result<CopyReport, VaultError> {
    let pending = PendingFile::new(new_path)?;
    duplicate_file(copy, &pending.path)?;
    let restored = Vault::load(Store::open(&pending.path)?, unlock)?;
    let report = restored.report();
    restored.lock();
    pending.publish(new_path)?;
    Ok(report)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Upgrade {
    /// Nothing was changed.
    AlreadyCurrent,
    /// The vault uses the current format. `copy` is a verified copy from before the upgrade.
    Upgraded { copy: PathBuf },
}

/// Brings a vault to the current format. Version 1 is the first, so there is nothing to do yet.
pub fn upgrade(path: &Path, _password: &str) -> Result<Upgrade, VaultError> {
    check_header(&Claim::take(path)?, path, USER_VERSION)?;
    Ok(Upgrade::AlreadyCurrent)
}

/// Upgrades from version 0, which exists only to test the rule that a verified copy comes first.
#[cfg(feature = "test-hooks")]
pub fn upgrade_for_test(
    path: &Path,
    password: &str,
    after_copy: impl FnOnce(&Path),
) -> Result<Upgrade, VaultError> {
    let load = |path: &Path, version| {
        Vault::load(Store::open_version(path, version)?, |slots, vault_id| {
            unlock_with_password(slots, vault_id, password)
        })
    };
    let old = load(path, 0)?;
    let copy = path.with_extension("before-upgrade.yaksha");
    let pending = PendingFile::new(&copy)?;
    old.store.copy_to(&pending.path)?;
    after_copy(&pending.path);
    load(&pending.path, 0)?;

    let new = PendingFile::beside(path)?;
    old.store.copy_to(&new.path)?;
    load(&new.path, 0)?.store.mark_current()?;
    load(&new.path, USER_VERSION)?;
    pending.publish(&copy)?;
    old.lock();
    std::fs::rename(&new.path, path).map_err(StoreError::from)?;
    crate::vault::sync_folder(path)?;
    Ok(Upgrade::Upgraded { copy })
}
