//! One use of a vault file at a time within this process.
//!
//! SQLite's lock keeps other processes out. On Linux and macOS, though, closing any handle to a
//! file drops every lock this process has on it. So before opening a vault file in any way, the
//! code must first claim it here, which opens nothing on those systems.

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::{Mutex, MutexGuard, PoisonError};

use crate::store::StoreError;

/// Device and file number, so that links to one file count as the same file.
#[cfg(unix)]
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
struct FileId(u64, u64);

/// The full path with symbolic links followed. Windows locks belong to one handle, so finding the
/// path cannot drop SQLite's lock, which also covers a vault opened through a hard link.
#[cfg(not(unix))]
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
struct FileId(std::path::PathBuf);

static CLAIMED: Mutex<BTreeSet<FileId>> = Mutex::new(BTreeSet::new());

/// The right to open one vault file. Drop it only after closing every handle.
pub(crate) struct Claim(FileId);

impl Claim {
    /// Fails with `InUse` if this process already uses the file.
    pub(crate) fn take(path: &Path) -> Result<Self, StoreError> {
        let id = file_id(path)?;
        if !claimed().insert(id.clone()) {
            return Err(StoreError::InUse);
        }
        Ok(Self(id))
    }
}

impl Drop for Claim {
    fn drop(&mut self) {
        claimed().remove(&self.0);
    }
}

fn claimed() -> MutexGuard<'static, BTreeSet<FileId>> {
    CLAIMED.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(unix)]
fn file_id(path: &Path) -> Result<FileId, StoreError> {
    use std::os::unix::fs::MetadataExt;
    let metadata = std::fs::metadata(path)?;
    Ok(FileId(metadata.dev(), metadata.ino()))
}

#[cfg(not(unix))]
fn file_id(path: &Path) -> Result<FileId, StoreError> {
    Ok(FileId(std::fs::canonicalize(path)?))
}
