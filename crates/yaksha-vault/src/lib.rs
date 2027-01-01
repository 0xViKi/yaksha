//! The encrypted Yaksha vault file.
//!
//! The byte layouts are fixed by `docs/superpowers/specs/2027-01-01-local-vault-design.md`.
//! This crate is unaudited: use test data only.
#![forbid(unsafe_code)]

mod claim;
mod copy;
mod credentials;
pub mod file;
pub mod format;
mod model;
pub mod policy;
mod salvage;
mod seen;
mod snapshot;
pub mod store;
mod text;
mod vault;

#[cfg(feature = "test-hooks")]
pub use copy::upgrade_for_test;
pub use copy::{CopyReport, Upgrade, restore_copy, restore_copy_with_recovery_key, upgrade};
pub use credentials::{Recovery, Replacement};
pub use model::{Field, Folder, FolderId, HistoryLimit, ItemId, Organiser, Secret, Summary};
pub use salvage::{Salvage, salvage, salvage_with_recovery_key};
pub use seen::SeenGenerations;
pub use snapshot::{Manifest, SnapshotKeys, rebuild};
#[cfg(feature = "test-hooks")]
pub use vault::KeysForTest;
pub use vault::{NewVault, Opened, Vault, VaultError};
