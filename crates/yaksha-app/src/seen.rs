//! The newest save this device saw of each vault file, to notice when a file gets older.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use yaksha_vault::SeenGenerations;

use crate::settings::{hex, read_json, write_json};

#[derive(Default, Serialize, Deserialize)]
struct Seen {
    vault_id: String,
    generation: u64,
}

pub(crate) struct SeenFiles {
    file: PathBuf,
    by_path: RefCell<BTreeMap<String, Seen>>,
}

impl SeenFiles {
    pub(crate) fn load(file: PathBuf) -> Self {
        let by_path = RefCell::new(read_json(&file).unwrap_or_default());
        Self { file, by_path }
    }

    /// Expects an older vault at this path, because the user restored it on purpose.
    pub(crate) fn allow_older(&self, path: &Path) {
        self.by_path.borrow_mut().insert(key(path), Seen::default());
        self.write();
    }

    pub(crate) fn at<'a>(&'a self, path: &Path) -> SeenAt<'a> {
        SeenAt { files: self, path: key(path) }
    }

    fn write(&self) {
        // The record only serves a warning, so a failure must not stop the user's work.
        let _ = write_json(&self.file, &*self.by_path.borrow());
    }
}

fn key(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

pub(crate) struct SeenAt<'a> {
    files: &'a SeenFiles,
    path: String,
}

impl SeenGenerations for SeenAt<'_> {
    fn highest(&self, vault_id: &[u8; 16]) -> Option<u64> {
        let id = hex(vault_id);
        let all = self.files.by_path.borrow();
        match all.get(&self.path) {
            Some(seen) if seen.vault_id == id => Some(seen.generation),
            Some(seen) if seen.vault_id.is_empty() => None,
            // A file opened from a new place is compared with every place it was seen in.
            _ => all.values().filter(|seen| seen.vault_id == id).map(|seen| seen.generation).max(),
        }
    }

    fn record(&self, vault_id: &[u8; 16], generation: u64) {
        let seen = Seen { vault_id: hex(vault_id), generation };
        self.files.by_path.borrow_mut().insert(self.path.clone(), seen);
        self.files.write();
    }
}
