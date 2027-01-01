//! A history of one vault: snapshots that share their encrypted rows, chained by fingerprints
//! and sealed with a key that only the open vault has.
//!
//! The file layout is fixed by `docs/superpowers/specs/2027-01-01-desktop-round-two-design.md`.
//! This crate is unaudited: use test data only.
#![forbid(unsafe_code)]

mod chain;
mod file;
mod history;
mod rewrite;

pub use chain::{Fingerprint, Kind, Snapshot};
pub use history::{Checked, Difference, History, HistoryError, Relation};
pub use rewrite::Rewrite;
