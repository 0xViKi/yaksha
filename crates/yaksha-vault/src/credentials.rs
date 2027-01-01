//! Changing the master password, the recovery key and the vault key.

use std::path::Path;
use std::sync::Arc;

use yaksha_crypto::{KdfParams, RecoveryKey};
use zeroize::Zeroizing;

use crate::VaultError;
use crate::format::SlotRow;
use crate::policy::{PasswordProblem, check_new_password};
use crate::seen::SeenGenerations;
use crate::store::Store;
use crate::vault::{Edit, Keys, Rewrapped, Vault, unlock_with_recovery};

/// New keys that wait for the user to confirm the new recovery key. Dropping it cancels.
pub struct Replacement {
    pub(crate) vault_id: [u8; 16],
    pub(crate) keys: Arc<Keys>,
    recovery: RecoveryKey,
    pub(crate) slots: [SlotRow; 2],
    /// The record keys under `keys`, if a history needed them already, and for which generation.
    pub(crate) rewrapped: Option<(u64, Arc<Rewrapped>)>,
}

impl Replacement {
    pub fn recovery_display(&self) -> Zeroizing<String> {
        self.recovery.to_display()
    }

    /// Checks what the user typed without giving up this key. Use it before committing.
    pub fn recovery_matches(&self, typed_recovery: &str) -> bool {
        self.recovery.matches(typed_recovery)
    }
}

impl Vault {
    /// Routine change: replaces the password slot only.
    ///
    /// This is not enough if someone may know the current password, because an old copy of the
    /// file would still give them the vault key. Use `prepare_full_replacement` then.
    pub fn change_password(
        &mut self,
        current: &str,
        new: &str,
        kdf: KdfParams,
    ) -> Result<(), VaultError> {
        check_new_password(new)?;
        self.check_password(current)?;
        let password = self.keys.password_slot(self.id(), new, kdf)?;
        let recovery = self.slots[1].clone();
        self.commit(Edit { slots: Some([password, recovery]), ..Edit::default() })
    }

    /// For a password or recovery key that may be exposed. Nothing is saved until
    /// `commit_replacement`.
    pub fn prepare_full_replacement(
        &self,
        current: &str,
        new: &str,
        kdf: KdfParams,
    ) -> Result<Replacement, VaultError> {
        check_new_password(new)?;
        self.check_password(current)?;
        self.new_credentials(new, kdf)
    }

    fn new_credentials(&self, new: &str, kdf: KdfParams) -> Result<Replacement, VaultError> {
        match self.check_password(new) {
            Ok(()) => return Err(PasswordProblem::Unchanged.into()),
            Err(VaultError::WrongPasswordOrDamagedSlot) => {}
            Err(other) => return Err(other),
        }
        let vault_id = *self.id();
        let keys = Keys::generate(&vault_id)?;
        let recovery = RecoveryKey::generate()?;
        let slots =
            [keys.password_slot(&vault_id, new, kdf)?, keys.recovery_slot(&vault_id, &recovery)?];
        Ok(Replacement { vault_id, keys: Arc::new(keys), recovery, slots, rewrapped: None })
    }

    /// Switches to the new vault key, password and recovery key in one step.
    pub fn commit_replacement(
        &mut self,
        r: Replacement,
        typed_recovery: &str,
    ) -> Result<(), VaultError> {
        if r.vault_id != *self.id() {
            return Err(VaultError::WrongState);
        }
        if !r.recovery.matches(typed_recovery) {
            return Err(VaultError::RecoveryMismatch);
        }
        let rewrapped = match r.rewrapped {
            Some((generation, rewrapped)) if generation == self.generation() => rewrapped,
            _ => Arc::new(self.rewrapped(&r.keys)?),
        };
        self.commit(Edit {
            slots: Some(r.slots),
            rekey: Some((r.keys, rewrapped)),
            ..Edit::default()
        })
    }
}

/// A vault opened with the recovery key. It shows no items until new credentials are saved.
pub struct Recovery {
    pub(crate) vault: Vault,
    pub(crate) replacement: Replacement,
}

impl Recovery {
    pub fn begin(
        path: &Path,
        recovery: &str,
        new_password: &str,
        kdf: KdfParams,
    ) -> Result<Self, VaultError> {
        check_new_password(new_password)?;
        let recovery = RecoveryKey::parse(recovery)?;
        let vault = Vault::load(Store::open(path)?, |slots, vault_id| {
            unlock_with_recovery(slots, vault_id, &recovery)
        })?;
        let replacement = vault.new_credentials(new_password, kdf)?;
        Ok(Self { vault, replacement })
    }

    /// Whether the file is older than one this device saw before. Warn the user if so.
    pub fn older_than_seen(&self, seen: &dyn SeenGenerations) -> bool {
        self.vault.older_than_seen(seen)
    }

    pub fn recovery_display(&self) -> Zeroizing<String> {
        self.replacement.recovery_display()
    }

    /// Checks what the user typed without giving up this key. Use it before `finish`.
    pub fn recovery_matches(&self, typed_recovery: &str) -> bool {
        self.replacement.recovery_matches(typed_recovery)
    }

    pub fn finish(mut self, typed_recovery: &str) -> Result<Vault, VaultError> {
        self.vault.commit_replacement(self.replacement, typed_recovery)?;
        Ok(self.vault)
    }
}
