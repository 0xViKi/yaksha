//! The encrypted Yaksha vault file.
//!
//! The byte layouts are fixed by `docs/superpowers/specs/2027-01-01-local-vault-design.md`.
//! This crate is unaudited: use test data only.
#![forbid(unsafe_code)]

pub mod format;
pub mod policy;
pub mod store;
