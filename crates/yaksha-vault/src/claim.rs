//! One use of a vault file at a time within this process.
//!
//! SQLite's lock keeps other processes out. On Linux and macOS, though, closing any handle to a
//! file drops every lock this process has on it. So before opening a vault file in any way, the
//! code must first claim it here, which opens nothing.

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::{Mutex, MutexGuard, PoisonError};

use crate::store::StoreError;

/// Device and file number, so that links to one file count as the same file.
type FileId = (u64, u64);

static CLAIMED: Mutex<BTreeSet<FileId>> = Mutex::new(BTreeSet::new());

/// The right to open one vault file. Drop it only after closing every handle.
pub(crate) struct Claim(Option<FileId>);

impl Claim {
    /// Fails with `InUse` if this process already uses the file.
    pub(crate) fn take(path: &Path) -> Result<Self, StoreError> {
        let id = file_id(path)?;
        if id.is_some_and(|id| !claimed().insert(id)) {
            return Err(StoreError::InUse);
        }
        Ok(Self(id))
    }
}

impl Drop for Claim {
    fn drop(&mut self) {
        if let Some(id) = self.0 {
            claimed().remove(&id);
        }
    }
}

fn claimed() -> MutexGuard<'static, BTreeSet<FileId>> {
    CLAIMED.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(unix)]
fn file_id(path: &Path) -> Result<Option<FileId>, StoreError> {
    use std::os::unix::fs::MetadataExt;
    let metadata = std::fs::metadata(path)?;
    Ok(Some((metadata.dev(), metadata.ino())))
}

/// Windows locks belong to one handle, so SQLite's lock is enough there.
#[cfg(not(unix))]
fn file_id(path: &Path) -> Result<Option<FileId>, StoreError> {
    std::fs::metadata(path)?;
    Ok(None)
}
