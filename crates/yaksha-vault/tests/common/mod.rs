//! Shared helpers. Every secret here is invented.
#![allow(dead_code)]

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde_json::Map;
use tempfile::TempDir;
use yaksha_crypto::KdfParams;
use yaksha_vault::{Field, ItemId, NewVault, Secret, SeenGenerations, Summary, Vault, VaultError};
use zeroize::Zeroizing;

pub const PASSWORD: &str = "test only: violet heron 42";
pub const KDF: KdfParams = KdfParams { memory_kib: 65_536, passes: 3, lanes: 4 };

#[derive(Default)]
pub struct Seen(pub RefCell<HashMap<[u8; 16], u64>>);

impl SeenGenerations for Seen {
    fn highest(&self, vault_id: &[u8; 16]) -> Option<u64> {
        self.0.borrow().get(vault_id).copied()
    }
    fn record(&self, vault_id: &[u8; 16], generation: u64) {
        self.0.borrow_mut().insert(*vault_id, generation);
    }
}

pub struct Fixture {
    pub folder: TempDir,
    pub path: PathBuf,
    pub recovery: String,
}

/// A new vault, closed.
pub fn fixture() -> Fixture {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("test.yaksha");
    let new = NewVault::prepare(PASSWORD, KDF).unwrap();
    let recovery = new.recovery_display().to_string();
    new.confirm(&recovery, &path).unwrap().lock();
    Fixture { folder, path, recovery }
}

pub fn open(path: &Path) -> Vault {
    try_open(path, PASSWORD).unwrap()
}

pub fn try_open(path: &Path, password: &str) -> Result<Vault, VaultError> {
    Vault::open(path, password, &Seen::default()).map(|opened| opened.vault)
}

pub fn summary(title: &str) -> Summary {
    Summary {
        title: title.into(),
        username: "robin@example.test".into(),
        urls: vec!["https://example.test/login".into()],
        item_type: "login".into(),
        created: 1_800_000_000,
        modified: 1_800_000_000,
        trashed: None,
        extra: Map::new(),
    }
}

pub fn secret(password: &str) -> Secret {
    Secret { fields: vec![field("password", password)], notes: "A note".into(), extra: Map::new() }
}

pub fn field(name: &str, value: &str) -> Field {
    Field {
        name: name.into(),
        value: Zeroizing::new(value.into()),
        concealed: true,
        extra: Map::new(),
    }
}

pub fn add(vault: &mut Vault, title: &str) -> ItemId {
    vault.add(summary(title), secret(&format!("pw-{title}"))).unwrap()
}

/// Revisions stored for an item, oldest first.
pub fn revisions(vault: &Vault, id: ItemId) -> Vec<u64> {
    vault.history(id).unwrap().into_iter().map(|(revision, _)| revision).collect()
}
