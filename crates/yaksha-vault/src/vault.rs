//! Creating, opening and changing a vault.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use unicode_normalization::UnicodeNormalization;
use yaksha_crypto::{
    CryptoError, KdfParams, Key32, Purpose, RecoveryKey, Sealed, check_value, derive, open,
    password_secret, random_bytes, same, seal, unwrap, wrap,
};
use zeroize::Zeroizing;

use crate::copy::CopyReport;
use crate::format::{
    FormatError, Kind, Part, RecordBody, RecordDigest, RecordId, RecordRow, SlotRow, SlotType,
    State, digest, manifest_tag, pad, record_aad, slot_aad, unpad,
};
use crate::model::{Empty, HistoryLimit, ItemId, Organiser, Secret, Summary, decode, encode};
use crate::policy::{PasswordProblem, check_new_password};
use crate::seen::SeenGenerations;
use crate::store::{Change, Meta, Store, StoreError, refuse_leftover_journal, remove_vault_file};

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum VaultError {
    #[error("Wrong master password, or the vault's password slot is damaged.")]
    WrongPasswordOrDamagedSlot,
    #[error("Wrong recovery key, or the vault's recovery slot is damaged.")]
    WrongRecoveryOrDamagedSlot,
    #[error("the vault is damaged or was modified outside Yaksha")]
    DamagedOrModified,
    #[error("the recovery key does not match the one shown")]
    RecoveryMismatch,
    #[error("the vault is in use by another window or program")]
    InUse,
    #[error("the vault was made by a newer version of Yaksha")]
    NewerVersion,
    #[error("this password cannot be used: {0}")]
    Password(PasswordProblem),
    #[error("the content is larger than 1 MiB")]
    TooLarge,
    #[error("the content cannot be stored")]
    InvalidContent,
    #[error("the item or revision does not exist")]
    NotFound,
    #[error("the item is not in the right place for this action")]
    WrongState,
    #[error("the item was changed since it was read")]
    Changed,
    #[error(transparent)]
    Crypto(CryptoError),
    #[error(transparent)]
    Store(StoreError),
}

impl From<StoreError> for VaultError {
    fn from(error: StoreError) -> Self {
        match error {
            StoreError::InUse => Self::InUse,
            StoreError::NewerVersion => Self::NewerVersion,
            StoreError::Malformed => Self::DamagedOrModified,
            other => Self::Store(other),
        }
    }
}

impl From<CryptoError> for VaultError {
    fn from(error: CryptoError) -> Self {
        match error {
            CryptoError::Authentication => Self::DamagedOrModified,
            other => Self::Crypto(other),
        }
    }
}

impl From<PasswordProblem> for VaultError {
    fn from(problem: PasswordProblem) -> Self {
        Self::Password(problem)
    }
}

/// The vault key and the two keys derived from it.
pub(crate) struct Keys {
    vault: Key32,
    item: Key32,
    manifest: Key32,
}

impl Keys {
    pub(crate) fn new(vault_key: Key32, vault_id: &[u8; 16]) -> Self {
        Self {
            item: derive(&vault_key, vault_id, Purpose::ItemWrap),
            manifest: derive(&vault_key, vault_id, Purpose::Manifest),
            vault: vault_key,
        }
    }

    pub(crate) fn generate(vault_id: &[u8; 16]) -> Result<Self, CryptoError> {
        Ok(Self::new(Key32::generate()?, vault_id))
    }

    pub(crate) fn password_slot(
        &self,
        vault_id: &[u8; 16],
        password: &str,
        kdf: KdfParams,
    ) -> Result<SlotRow, CryptoError> {
        let mut salt = [0; 16];
        random_bytes(&mut salt)?;
        let secret = password_secret(password, &salt, &kdf)?;
        self.slot(vault_id, SlotType::Password, &secret, kdf, salt)
    }

    pub(crate) fn recovery_slot(
        &self,
        vault_id: &[u8; 16],
        recovery: &RecoveryKey,
    ) -> Result<SlotRow, CryptoError> {
        let none = KdfParams { memory_kib: 0, passes: 0, lanes: 0 };
        self.slot(vault_id, SlotType::Recovery, recovery.as_key(), none, [0; 16])
    }

    fn slot(
        &self,
        vault_id: &[u8; 16],
        slot_type: SlotType,
        input: &Key32,
        kdf: KdfParams,
        salt: [u8; 16],
    ) -> Result<SlotRow, CryptoError> {
        let (wrap_purpose, check_purpose) = purposes(slot_type);
        let wrap_key = derive(input, vault_id, wrap_purpose);
        Ok(SlotRow {
            slot_type,
            kdf,
            salt,
            check_value: check_value(input, vault_id, check_purpose),
            wrapped: wrap(&wrap_key, &slot_aad(vault_id, slot_type, &kdf, &salt), &self.vault)?,
        })
    }

    /// Encrypts both parts under a new record key.
    fn seal_record(
        &self,
        vault_id: &[u8; 16],
        id: RecordId,
        summary: &[u8],
        secret: &[u8],
    ) -> Result<RecordRow, VaultError> {
        let record_key = Key32::generate()?;
        let part = |part, json| -> Result<_, VaultError> {
            let padded = pad(json).map_err(|e| match e {
                FormatError::TooLarge => VaultError::TooLarge,
                FormatError::Padding => VaultError::InvalidContent,
            })?;
            Ok(seal(&record_key, &record_aad(part, vault_id, &id), &padded)?)
        };
        let body = RecordBody {
            key: wrap(&self.item, &record_aad(Part::RecordKey, vault_id, &id), &record_key)?,
            summary: part(Part::Summary, summary)?,
            secret: part(Part::Secret, secret)?,
        };
        Ok(RecordRow { id, body: Some(body) })
    }

    fn record_key(&self, vault_id: &[u8; 16], row: &RecordRow) -> Result<Key32, VaultError> {
        let body = row.body.as_ref().ok_or(VaultError::NotFound)?;
        Ok(unwrap(&self.item, &record_aad(Part::RecordKey, vault_id, &row.id), &body.key)?)
    }

    /// Decrypts one part and passes its JSON to `read`.
    fn open_part<T: serde::de::DeserializeOwned>(
        &self,
        vault_id: &[u8; 16],
        row: &RecordRow,
        part: Part,
    ) -> Result<T, VaultError> {
        let body = row.body.as_ref().ok_or(VaultError::NotFound)?;
        let sealed = match part {
            Part::RecordKey => &body.key,
            Part::Summary => &body.summary,
            Part::Secret => &body.secret,
        };
        let record_key = self.record_key(vault_id, row)?;
        let padded = open(&record_key, &record_aad(part, vault_id, &row.id), sealed)?;
        decode(unpad(&padded).map_err(|_| VaultError::DamagedOrModified)?)
    }

    pub(crate) fn open_summary(
        &self,
        vault_id: &[u8; 16],
        row: &RecordRow,
    ) -> Result<Summary, VaultError> {
        self.open_part(vault_id, row, Part::Summary)
    }

    pub(crate) fn open_organiser(
        &self,
        vault_id: &[u8; 16],
        row: &RecordRow,
    ) -> Result<Organiser, VaultError> {
        self.open_part(vault_id, row, Part::Summary)
    }

    pub(crate) fn open_secret(
        &self,
        vault_id: &[u8; 16],
        row: &RecordRow,
    ) -> Result<Secret, VaultError> {
        self.open_part(vault_id, row, Part::Secret)
    }
}

fn purposes(slot_type: SlotType) -> (Purpose, Purpose) {
    match slot_type {
        SlotType::Password => (Purpose::PasswordWrap, Purpose::PasswordCheck),
        SlotType::Recovery => (Purpose::RecoveryWrap, Purpose::RecoveryCheck),
    }
}

/// Unwraps the vault key, or returns `None` if `input` is not the slot's key.
fn open_slot(slot: &SlotRow, vault_id: &[u8; 16], input: &Key32) -> Option<Keys> {
    let (wrap_purpose, check_purpose) = purposes(slot.slot_type);
    if !same(&check_value(input, vault_id, check_purpose), &slot.check_value) {
        return None;
    }
    let wrap_key = derive(input, vault_id, wrap_purpose);
    let aad = slot_aad(vault_id, slot.slot_type, &slot.kdf, &slot.salt);
    let vault_key = unwrap(&wrap_key, &aad, &slot.wrapped).ok()?;
    Some(Keys::new(vault_key, vault_id))
}

pub(crate) fn unlock_with_password(
    slots: &[SlotRow; 2],
    vault_id: &[u8; 16],
    password: &str,
) -> Result<Arc<Keys>, VaultError> {
    let slot = &slots[0];
    let secret = password_secret(password, &slot.salt, &slot.kdf)?;
    open_slot(slot, vault_id, &secret).map(Arc::new).ok_or(VaultError::WrongPasswordOrDamagedSlot)
}

pub(crate) fn unlock_with_recovery(
    slots: &[SlotRow; 2],
    vault_id: &[u8; 16],
    recovery: &RecoveryKey,
) -> Result<Arc<Keys>, VaultError> {
    open_slot(&slots[1], vault_id, recovery.as_key())
        .map(Arc::new)
        .ok_or(VaultError::WrongRecoveryOrDamagedSlot)
}

/// A vault that waits for the user to confirm the recovery key. Nothing is on disk yet.
pub struct NewVault {
    password: Zeroizing<String>,
    recovery: RecoveryKey,
    vault_id: [u8; 16],
    keys: Arc<Keys>,
    slots: [SlotRow; 2],
}

impl NewVault {
    pub fn prepare(password: &str, kdf: KdfParams) -> Result<Self, VaultError> {
        check_new_password(password)?;
        let mut vault_id = [0; 16];
        random_bytes(&mut vault_id)?;
        let keys = Arc::new(Keys::generate(&vault_id)?);
        let recovery = RecoveryKey::generate()?;
        let slots = [
            keys.password_slot(&vault_id, password, kdf)?,
            keys.recovery_slot(&vault_id, &recovery)?,
        ];
        Ok(Self { password: Zeroizing::new(password.into()), recovery, vault_id, keys, slots })
    }

    pub fn recovery_display(&self) -> Zeroizing<String> {
        self.recovery.to_display()
    }

    /// Checks what the user typed without giving up this key. Use it before `confirm`.
    pub fn recovery_matches(&self, typed_recovery: &str) -> bool {
        self.recovery.matches(typed_recovery)
    }

    /// Writes the vault, once the user has shown that they have the recovery key.
    pub fn confirm(self, typed_recovery: &str, path: &Path) -> Result<Vault, VaultError> {
        if !self.recovery.matches(typed_recovery) {
            return Err(VaultError::RecoveryMismatch);
        }
        let id = RecordId {
            item_id: ItemId::generate()?.0,
            revision: 1,
            kind: Kind::Organiser,
            state: State::Live,
        };
        let first = self.keys.seal_record(
            &self.vault_id,
            id,
            &encode(&Organiser::default())?,
            &encode(&Empty::new())?,
        )?;
        let tag =
            manifest_tag(&self.keys.manifest, &self.vault_id, 1, &self.slots, &[digest(&first)]);
        let meta = Meta { vault_id: self.vault_id, generation: 1, manifest_tag: tag };

        let pending = PendingFile::new(path)?;
        drop(Store::create(&pending.path, &meta, &self.slots, &first)?);
        let (password, recovery) = (&self.password, &self.recovery);
        Vault::load(Store::open(&pending.path)?, |s, id| unlock_with_password(s, id, password))?;
        Vault::load(Store::open(&pending.path)?, |s, id| unlock_with_recovery(s, id, recovery))?;
        pending.publish(path)?;
        Vault::load(Store::open(path)?, |s, id| unlock_with_recovery(s, id, recovery))
    }
}

/// A file under a temporary name in the target folder. It is removed unless published.
pub(crate) struct PendingFile {
    pub(crate) path: PathBuf,
}

impl PendingFile {
    pub(crate) fn new(target: &Path) -> Result<Self, VaultError> {
        if target.try_exists().map_err(StoreError::from)? {
            return Err(StoreError::AlreadyExists.into());
        }
        refuse_leftover_journal(target)?;
        Self::beside(target)
    }

    /// Picks an unused name in the same folder as `path`.
    pub(crate) fn beside(path: &Path) -> Result<Self, VaultError> {
        let name = format!(".yaksha-{}.tmp", ItemId::generate()?);
        Ok(Self { path: path.with_file_name(name) })
    }

    /// Gives the file its final name, without ever replacing another file.
    pub(crate) fn publish(self, target: &Path) -> Result<(), StoreError> {
        refuse_leftover_journal(target)?;
        // A hard link cannot replace a file, unlike a rename. `drop` removes the other name.
        match fs::hard_link(&self.path, target) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => return Err(e.into()),
            Err(_) => {
                // Some filesystems have no hard links. Claim the name first, then replace
                // the empty file made here.
                OpenOptions::new().write(true).create_new(true).open(target)?;
                fs::rename(&self.path, target).inspect_err(|_| {
                    let _ = fs::remove_file(target);
                })?;
            }
        }
        sync_folder(target)
    }
}

/// Makes a new or changed file name survive a power cut, where the system allows it.
pub(crate) fn sync_folder(file: &Path) -> Result<(), StoreError> {
    #[cfg(unix)]
    {
        let folder = file.parent().filter(|p| !p.as_os_str().is_empty());
        fs::File::open(folder.unwrap_or(Path::new(".")))?.sync_all()?;
    }
    #[cfg(not(unix))]
    let _ = file;
    Ok(())
}

impl Drop for PendingFile {
    fn drop(&mut self) {
        remove_vault_file(&self.path);
    }
}

pub struct Opened {
    pub vault: Vault,
    /// The file is older than one this device saw before. Warn the user before continuing.
    pub older_than_seen: bool,
}

/// The current revision of an item that is not permanently deleted.
struct Current {
    revision: u64,
    state: State,
    summary: Summary,
}

/// An open vault. Dropping or locking it wipes the keys and summaries.
///
/// Never open the vault's file with other code while this exists, not even to read it. On Linux
/// and macOS, closing that handle would silently let other programs change the vault.
pub struct Vault {
    pub(crate) store: Store,
    meta: Meta,
    pub(crate) slots: [SlotRow; 2],
    pub(crate) keys: Arc<Keys>,
    /// Every stored revision, including deleted markers and the organiser.
    digests: BTreeMap<([u8; 16], u64), [u8; 32]>,
    items: BTreeMap<ItemId, Current>,
    organiser_id: ItemId,
    organiser_revision: u64,
    organiser: Organiser,
}

impl Vault {
    pub fn open(
        path: &Path,
        password: &str,
        seen: &dyn SeenGenerations,
    ) -> Result<Opened, VaultError> {
        let vault = Self::load(Store::open(path)?, |slots, vault_id| {
            unlock_with_password(slots, vault_id, password)
        })?;
        let older_than_seen = vault.older_than_seen(seen);
        vault.record_seen(seen);
        Ok(Opened { vault, older_than_seen })
    }

    /// Unlocks, verifies the manifest, and only then decrypts summaries.
    pub(crate) fn load(
        store: Store,
        unlock: impl FnOnce(&[SlotRow; 2], &[u8; 16]) -> Result<Arc<Keys>, VaultError>,
    ) -> Result<Self, VaultError> {
        let meta = store.meta()?;
        let slots = store.slots()?;
        let keys = unlock(&slots, &meta.vault_id)?;

        let mut records = Vec::new();
        let mut latest: BTreeMap<ItemId, RecordId> = BTreeMap::new();
        store.for_each_record(|row| {
            records.push(digest(&row));
            let current = latest.entry(ItemId(row.id.item_id)).or_insert(row.id);
            if row.id.revision > current.revision {
                *current = row.id;
            }
            Ok(())
        })?;
        let tag = manifest_tag(&keys.manifest, &meta.vault_id, meta.generation, &slots, &records);
        if !same(&tag, &meta.manifest_tag) {
            return Err(VaultError::DamagedOrModified);
        }

        let mut vault = Self {
            store,
            meta,
            slots,
            keys,
            digests: records.iter().map(|r| ((r.item_id, r.revision), r.sha256)).collect(),
            items: BTreeMap::new(),
            organiser_id: ItemId([0; 16]),
            organiser_revision: 0,
            organiser: Organiser::default(),
        };
        for (id, RecordId { revision, kind, state, .. }) in latest {
            if state == State::Deleted {
                continue;
            }
            let row = vault.row(id, revision)?;
            match kind {
                Kind::Item => {
                    let summary = vault.keys.open_summary(&vault.meta.vault_id, &row)?;
                    vault.items.insert(id, Current { revision, state, summary });
                }
                Kind::Organiser if vault.organiser_revision == 0 => {
                    vault.organiser = vault.keys.open_organiser(&vault.meta.vault_id, &row)?;
                    vault.organiser_id = id;
                    vault.organiser_revision = revision;
                }
                Kind::Organiser => return Err(VaultError::DamagedOrModified),
            }
        }
        if vault.organiser_revision == 0 {
            return Err(VaultError::DamagedOrModified);
        }
        Ok(vault)
    }

    /// Items that are not permanently deleted, and the newest `modified` time among them.
    pub(crate) fn report(&self) -> CopyReport {
        CopyReport {
            items: self.items.len() as u64,
            last_modified: self.items.values().map(|c| c.summary.modified).max().unwrap_or(0),
        }
    }

    /// Closes the file and wipes the keys and summaries, as far as Rust allows.
    pub fn lock(self) {}

    pub fn id(&self) -> &[u8; 16] {
        &self.meta.vault_id
    }

    /// Increases by one with every saved change.
    pub fn generation(&self) -> u64 {
        self.meta.generation
    }

    pub fn older_than_seen(&self, seen: &dyn SeenGenerations) -> bool {
        seen.highest(&self.meta.vault_id).is_some_and(|highest| highest > self.meta.generation)
    }

    /// Notes this generation if it is the newest so far. Call it after saving changes.
    pub fn record_seen(&self, seen: &dyn SeenGenerations) {
        if seen.highest(&self.meta.vault_id).is_none_or(|h| h < self.meta.generation) {
            seen.record(&self.meta.vault_id, self.meta.generation);
        }
    }

    /// Adds an item and returns its ID. Its first revision is 1.
    pub fn add(&mut self, summary: Summary, secret: Secret) -> Result<ItemId, VaultError> {
        let id = ItemId::generate()?;
        self.save(id, 1, State::Live, summary, &secret)?;
        Ok(id)
    }

    /// Saves a new revision and returns its number. `expected_revision` is the one the user edited.
    pub fn update(
        &mut self,
        id: ItemId,
        expected_revision: u64,
        summary: Summary,
        secret: Secret,
    ) -> Result<u64, VaultError> {
        let current = self.current(id, State::Live)?;
        if current != expected_revision {
            return Err(VaultError::Changed);
        }
        self.save(id, current + 1, State::Live, summary, &secret)
    }

    /// Live items with their current revision.
    pub fn list(&self) -> Vec<(ItemId, u64, &Summary)> {
        self.list_state(State::Live)
    }

    pub fn list_trash(&self) -> Vec<(ItemId, u64, &Summary)> {
        self.list_state(State::Trash)
    }

    fn list_state(&self, state: State) -> Vec<(ItemId, u64, &Summary)> {
        self.items
            .iter()
            .filter(|(_, c)| c.state == state)
            .map(|(id, c)| (*id, c.revision, &c.summary))
            .collect()
    }

    /// Decrypts the secret part of the current revision, or of an older one.
    pub fn reveal(&self, id: ItemId, revision: Option<u64>) -> Result<Secret, VaultError> {
        let current = self.items.get(&id).ok_or(VaultError::NotFound)?.revision;
        let row = self.row(id, revision.unwrap_or(current))?;
        self.keys.open_secret(&self.meta.vault_id, &row)
    }

    /// Every stored revision, oldest first, ending with the current one.
    pub fn history(&self, id: ItemId) -> Result<Vec<(u64, Summary)>, VaultError> {
        if !self.items.contains_key(&id) {
            return Err(VaultError::NotFound);
        }
        self.revisions(id)
            .map(|revision| {
                let row = self.row(id, revision)?;
                Ok((revision, self.keys.open_summary(&self.meta.vault_id, &row)?))
            })
            .collect()
    }

    /// Saves an old revision's content as a new revision, so nothing newer is lost.
    pub fn restore_revision(&mut self, id: ItemId, revision: u64) -> Result<u64, VaultError> {
        let current = self.current(id, State::Live)?;
        let row = self.row(id, revision)?;
        let mut summary = self.keys.open_summary(&self.meta.vault_id, &row)?;
        let secret = self.keys.open_secret(&self.meta.vault_id, &row)?;
        summary.modified = now();
        self.save(id, current + 1, State::Live, summary, &secret)
    }

    /// Live items whose title, username, URL or tag contains the text. Secrets are not searched.
    pub fn search(&self, query: &str) -> Vec<ItemId> {
        let query = fold(query.trim());
        let matches = |text: &String| fold(text).contains(query.as_str());
        self.items
            .iter()
            .filter(|(_, c)| c.state == State::Live)
            .filter(|(id, c)| {
                matches(&c.summary.title)
                    || matches(&c.summary.username)
                    || c.summary.urls.iter().any(matches)
                    || self.organiser.tags.get(id).is_some_and(|tags| tags.iter().any(matches))
            })
            .map(|(id, _)| *id)
            .collect()
    }

    pub fn organiser(&self) -> &Organiser {
        &self.organiser
    }

    /// Replaces folders, tags and favourites. The history limit stays as it is.
    pub fn set_organiser(&mut self, mut value: Organiser) -> Result<(), VaultError> {
        value.history_limit = self.organiser.history_limit;
        if !value.is_valid(|id| self.items.contains_key(id)) {
            return Err(VaultError::InvalidContent);
        }
        let row = self.organiser_row(&value)?;
        let remove = self.pruned(self.organiser_id, 1, value.history_limit);
        self.commit(Edit { put: vec![row], remove, ..Edit::default() })?;
        self.organiser = value;
        self.organiser_revision += 1;
        Ok(())
    }

    /// Moves an item to Trash. It is never removed from there automatically.
    pub fn trash(&mut self, id: ItemId) -> Result<(), VaultError> {
        self.change_state(id, State::Live, State::Trash)
    }

    pub fn restore_from_trash(&mut self, id: ItemId) -> Result<(), VaultError> {
        self.change_state(id, State::Trash, State::Live)
    }

    /// Items that have been in Trash for `days`. This only suggests: a wrong clock is harmless.
    pub fn suggested_for_removal(&self, now: i64, days: u32) -> Vec<ItemId> {
        let limit = i64::from(days) * 86_400;
        self.items
            .iter()
            .filter(|(_, c)| c.state == State::Trash)
            .filter(|(_, c)| c.summary.trashed.is_some_and(|t| now.saturating_sub(t) >= limit))
            .map(|(id, _)| *id)
            .collect()
    }

    /// Removes an item in Trash and its history, leaving only a marker. This cannot be undone.
    ///
    /// Older copies of the vault file still contain the item, and storage hardware may keep old
    /// data.
    pub fn delete_permanently(&mut self, id: ItemId, password: &str) -> Result<(), VaultError> {
        let revision = self.current(id, State::Trash)? + 1;
        self.check_password(password)?;
        let marker = RecordId { item_id: id.0, revision, kind: Kind::Item, state: State::Deleted };
        let mut put = vec![RecordRow { id: marker, body: None }];
        let mut remove: Vec<_> = self.revisions(id).map(|r| (id.0, r)).collect();

        // Older organiser revisions can still hold the item's folder and tags.
        let organiser_id = self.organiser_id;
        let old_organisers = self.revisions(organiser_id).map(|r| (organiser_id.0, r));
        let mut organiser = self.organiser.clone();
        let changed = organiser.remove_item(&id);
        if changed {
            remove.extend(old_organisers);
            put.push(self.organiser_row(&organiser)?);
        } else {
            remove.extend(old_organisers.filter(|(_, r)| *r != self.organiser_revision));
        }

        self.commit(Edit { put, remove, ..Edit::default() })?;
        self.items.remove(&id);
        if changed {
            self.organiser = organiser;
            self.organiser_revision += 1;
        }
        Ok(())
    }

    pub fn history_limit(&self) -> HistoryLimit {
        self.organiser.history_limit
    }

    /// Sets how many revisions to keep, and removes any above the new limit at once.
    pub fn set_history_limit(&mut self, limit: HistoryLimit) -> Result<(), VaultError> {
        let mut organiser = self.organiser.clone();
        organiser.history_limit = limit;
        let row = self.organiser_row(&organiser)?;
        let mut remove = self.pruned(self.organiser_id, 1, limit);
        for id in self.items.keys() {
            remove.extend(self.pruned(*id, 0, limit));
        }
        self.commit(Edit { put: vec![row], remove, ..Edit::default() })?;
        self.organiser = organiser;
        self.organiser_revision += 1;
        Ok(())
    }

    /// The current revision, if the item is in the expected state.
    fn current(&self, id: ItemId, state: State) -> Result<u64, VaultError> {
        let current = self.items.get(&id).ok_or(VaultError::NotFound)?;
        if current.state == state { Ok(current.revision) } else { Err(VaultError::WrongState) }
    }

    fn change_state(&mut self, id: ItemId, from: State, to: State) -> Result<(), VaultError> {
        let revision = self.current(id, from)?;
        let secret = self.reveal(id, None)?;
        let summary = self.items[&id].summary.clone();
        self.save(id, revision + 1, to, summary, &secret)?;
        Ok(())
    }

    fn save(
        &mut self,
        id: ItemId,
        revision: u64,
        state: State,
        mut summary: Summary,
        secret: &Secret,
    ) -> Result<u64, VaultError> {
        summary.trashed = (state == State::Trash).then(now);
        let record = RecordId { item_id: id.0, revision, kind: Kind::Item, state };
        let row = self.keys.seal_record(
            &self.meta.vault_id,
            record,
            &encode(&summary)?,
            &encode(secret)?,
        )?;
        let remove = self.pruned(id, 1, self.organiser.history_limit);
        self.commit(Edit { put: vec![row], remove, ..Edit::default() })?;
        self.items.insert(id, Current { revision, state, summary });
        Ok(revision)
    }

    fn organiser_row(&self, organiser: &Organiser) -> Result<RecordRow, VaultError> {
        let id = RecordId {
            item_id: self.organiser_id.0,
            revision: self.organiser_revision + 1,
            kind: Kind::Organiser,
            state: State::Live,
        };
        let (summary, secret) = (encode(organiser)?, encode(&Empty::new())?);
        self.keys.seal_record(&self.meta.vault_id, id, &summary, &secret)
    }

    /// Stored revision numbers, oldest first.
    fn revisions(&self, id: ItemId) -> impl Iterator<Item = u64> {
        self.digests.range((id.0, 0)..=(id.0, u64::MAX)).map(|((_, revision), _)| *revision)
    }

    /// The oldest revisions to remove so that `adding` more fit within the limit.
    fn pruned(&self, id: ItemId, adding: u64, limit: HistoryLimit) -> Vec<([u8; 16], u64)> {
        let Some(limit) = limit.count() else { return vec![] };
        let excess = (self.revisions(id).count() as u64 + adding).saturating_sub(limit);
        self.revisions(id).take(excess as usize).map(|revision| (id.0, revision)).collect()
    }

    /// Reads one stored revision and checks that it is the one the manifest covered.
    fn row(&self, id: ItemId, revision: u64) -> Result<RecordRow, VaultError> {
        let expected = self.digests.get(&(id.0, revision)).ok_or(VaultError::NotFound)?;
        let row = match self.store.record(&id.0, revision) {
            Err(StoreError::NotFound) => return Err(VaultError::DamagedOrModified),
            result => result?,
        };
        if digest(&row).sha256 == *expected { Ok(row) } else { Err(VaultError::DamagedOrModified) }
    }

    pub(crate) fn check_password(&self, password: &str) -> Result<(), VaultError> {
        unlock_with_password(&self.slots, &self.meta.vault_id, password).map(drop)
    }

    /// Wraps every record key under `keys`, leaving the content as it is.
    pub(crate) fn rewrapped(&self, keys: &Keys) -> Result<Vec<RewrappedKey>, VaultError> {
        let vault_id = &self.meta.vault_id;
        let mut all = Vec::new();
        for (item_id, revision) in self.digests.keys() {
            let mut row = self.row(ItemId(*item_id), *revision)?;
            if row.body.is_none() {
                continue;
            }
            let record_key = self.keys.record_key(vault_id, &row)?;
            let aad = record_aad(Part::RecordKey, vault_id, &row.id);
            let key = wrap(&keys.item, &aad, &record_key)?;
            if let Some(body) = &mut row.body {
                body.key = key.clone();
            }
            all.push(RewrappedKey { digest: digest(&row), key });
        }
        Ok(all)
    }

    /// Every stored revision as the manifest lists it.
    fn record_digests(&self) -> impl Iterator<Item = RecordDigest> {
        self.digests.iter().map(|((item_id, revision), sha256)| RecordDigest {
            item_id: *item_id,
            revision: *revision,
            sha256: *sha256,
        })
    }

    /// Saves a change with its new manifest. In-memory state changes only if that succeeds.
    pub(crate) fn commit(&mut self, edit: Edit) -> Result<(), VaultError> {
        let Edit { put, remove, slots, rekey } = edit;
        let (keys, rewrapped) = match rekey {
            Some((keys, rewrapped)) => (keys, rewrapped),
            None => (Arc::clone(&self.keys), vec![]),
        };
        let mut changed: Vec<RecordDigest> = put.iter().map(digest).collect();
        let mut rewrap = Vec::with_capacity(rewrapped.len());
        for RewrappedKey { digest, key } in rewrapped {
            changed.push(digest);
            rewrap.push((digest.item_id, digest.revision, key));
        }

        // Everything that is removed or replaced, so the rest carries over unchanged.
        let mut outdated: BTreeSet<_> = remove.iter().copied().collect();
        outdated.extend(changed.iter().map(|d| (d.item_id, d.revision)));
        let mut records: Vec<RecordDigest> = self
            .record_digests()
            .filter(|d| !outdated.contains(&(d.item_id, d.revision)))
            .collect();
        records.extend(&changed);

        let vault_id = self.meta.vault_id;
        let generation = self.meta.generation + 1;
        let slots_now = slots.as_ref().unwrap_or(&self.slots);
        let manifest_tag = manifest_tag(&keys.manifest, &vault_id, generation, slots_now, &records);
        let meta = Meta { vault_id, generation, manifest_tag };
        let change = Change { meta, slots, put, remove, rewrap };
        self.store.commit(&change)?;

        self.meta = change.meta;
        self.keys = keys;
        if let Some(slots) = change.slots {
            self.slots = slots;
        }
        for key in &outdated {
            self.digests.remove(key);
        }
        self.digests.extend(changed.iter().map(|d| ((d.item_id, d.revision), d.sha256)));
        Ok(())
    }
}

/// What one commit changes.
#[derive(Default)]
pub(crate) struct Edit {
    pub(crate) put: Vec<RecordRow>,
    pub(crate) remove: Vec<([u8; 16], u64)>,
    pub(crate) slots: Option<[SlotRow; 2]>,
    /// A new vault key, with every record key wrapped under it.
    pub(crate) rekey: Option<(Arc<Keys>, Vec<RewrappedKey>)>,
}

/// A record key wrapped again, and the digest its row will then have.
pub(crate) struct RewrappedKey {
    digest: RecordDigest,
    key: Sealed,
}

fn now() -> i64 {
    let elapsed = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    i64::try_from(elapsed.as_secs()).unwrap_or(i64::MAX)
}

/// Makes text comparable without regard to case or Unicode form.
fn fold(text: &str) -> Zeroizing<String> {
    let folded = || text.nfc().flat_map(char::to_lowercase);
    let mut out = Zeroizing::new(String::with_capacity(folded().map(char::len_utf8).sum()));
    out.extend(folded());
    out
}

#[cfg(feature = "test-hooks")]
impl Vault {
    /// Opens without password hashing, so crash and fuzz tests can run many times.
    pub fn open_with_recovery_key_for_test(
        path: &Path,
        recovery: &str,
    ) -> Result<Self, VaultError> {
        let recovery = RecoveryKey::parse(recovery)?;
        Self::load(Store::open(path)?, |s, id| unlock_with_recovery(s, id, &recovery))
    }

    /// Damages an item's secret part, under a correct manifest.
    pub fn corrupt_for_test(&mut self, id: ItemId) -> Result<(), VaultError> {
        let revision = self.items[&id].revision;
        let mut row = self.row(id, revision)?;
        row.id.revision += 1;
        self.commit(Edit { put: vec![row], ..Edit::default() })
    }

    pub fn keys_for_test(&self) -> KeysForTest {
        KeysForTest(Arc::clone(&self.keys))
    }

    /// Whether these keys match the manifest, or open any record key, in the current file.
    pub fn opens_with_for_test(&self, keys: &KeysForTest) -> bool {
        let records: Vec<_> = self.record_digests().collect();
        let meta = self.store.meta().unwrap();
        let tag =
            manifest_tag(&keys.0.manifest, &meta.vault_id, meta.generation, &self.slots, &records);
        same(&tag, &meta.manifest_tag)
            || self.digests.keys().any(|(item_id, revision)| {
                let row = self.row(ItemId(*item_id), *revision).unwrap();
                keys.0.record_key(&meta.vault_id, &row).is_ok()
            })
    }

    pub fn fail_next_commit_for_test(&mut self) {
        self.store.fail_next_commit();
    }
}

/// The keys a vault had at some moment.
#[cfg(feature = "test-hooks")]
pub struct KeysForTest(Arc<Keys>);

#[cfg(feature = "test-hooks")]
impl KeysForTest {
    /// Each key's name and bytes, for searching memory.
    pub fn expose(&self) -> [(&'static str, [u8; 32]); 3] {
        let Keys { vault, item, manifest } = &*self.0;
        [("vault", vault), ("item", item), ("manifest", manifest)]
            .map(|(name, key)| (name, *key.expose_for_test()))
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    /// Catches a broken random generator, not every weakness.
    #[test]
    fn nonces_do_not_repeat() {
        let keys = Keys::generate(&[1; 16]).unwrap();
        let mut nonces = HashSet::new();
        for revision in 1..=100_000 {
            let id = RecordId { item_id: [2; 16], revision, kind: Kind::Item, state: State::Live };
            let body = keys.seal_record(&[1; 16], id, b"{}", b"{}").unwrap().body.unwrap();
            for sealed in [body.key, body.summary, body.secret] {
                assert!(nonces.insert(sealed.nonce));
            }
        }
        assert_eq!(nonces.len(), 300_000);
    }
}
