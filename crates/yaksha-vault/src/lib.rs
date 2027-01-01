//! The encrypted Yaksha vault file.
//!
//! The byte layouts are fixed by `docs/superpowers/specs/2027-01-01-local-vault-design.md`.
//! This crate is unaudited: use test data only.
#![forbid(unsafe_code)]

pub mod format;
mod model;
pub mod policy;
mod seen;
pub mod store;
mod vault;

pub use model::{Field, Folder, FolderId, HistoryLimit, ItemId, Organiser, Secret, Summary};
pub use seen::SeenGenerations;
pub use vault::{NewVault, Opened, Vault, VaultError};
