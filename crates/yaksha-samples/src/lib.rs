//! Describes a vault's whole content as JSON, for `samples/expected.json`.
#![forbid(unsafe_code)]

use std::error::Error;
use std::path::Path;

use serde_json::{Value, json};
use yaksha_vault::format::State;
use yaksha_vault::store::Store;
use yaksha_vault::{SeenGenerations, Vault};

pub struct NotSeen;

impl SeenGenerations for NotSeen {
    fn highest(&self, _: &[u8; 16]) -> Option<u64> {
        None
    }
    fn record(&self, _: &[u8; 16], _: u64) {}
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Everything in the vault except its credentials: live items, Trash, history and markers.
pub fn describe(path: &Path, password: &str) -> Result<Value, Box<dyn Error>> {
    let vault = Vault::open(path, password, &NotSeen)?.vault;
    let mut items = Vec::new();
    for (state, listed) in [("live", vault.list()), ("trash", vault.list_trash())] {
        for (id, revision, _) in listed {
            let mut revisions = Vec::new();
            for (revision, summary) in vault.history(id)? {
                let secret = vault.reveal(id, Some(revision))?;
                revisions.push(json!({"revision": revision, "summary": summary, "secret": secret}));
            }
            items.push(json!({
                "item_id": id.to_string(),
                "state": state,
                "current_revision": revision,
                "revisions": revisions,
            }));
        }
    }
    let mut description = json!({
        "vault_id": hex(vault.id()),
        "generation": vault.generation(),
        "items": items,
        "organiser": vault.organiser(),
    });
    vault.lock();

    let mut deleted = Vec::new();
    Store::open(path)?.for_each_record(|row| {
        if row.id.state == State::Deleted {
            deleted.push(json!({"item_id": hex(&row.id.item_id), "revision": row.id.revision}));
        }
        Ok(())
    })?;
    description["deleted"] = deleted.into();
    Ok(description)
}
