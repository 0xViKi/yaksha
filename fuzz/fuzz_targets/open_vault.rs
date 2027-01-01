//! Opens arbitrary files, both normally and for salvage. Start it with `samples/` as a corpus:
//! the recovery key of `basic` gets past the slots, so the code behind them runs too.
#![no_main]

use std::cell::RefCell;
use std::fs;

use libfuzzer_sys::fuzz_target;
use tempfile::TempDir;
use yaksha_vault::{Vault, salvage_with_recovery_key};

thread_local! {
    static RECOVERY: String = {
        let expected: serde_json::Value =
            serde_json::from_str(include_str!("../../samples/expected.json")).unwrap();
        expected["basic.yaksha"]["recovery_key"].as_str().unwrap().into()
    };
    static FOLDER: RefCell<TempDir> = RefCell::new(tempfile::tempdir().unwrap());
}

fuzz_target!(|data: &[u8]| {
    let recovery = RECOVERY.with(Clone::clone);
    FOLDER.with_borrow(|folder| {
        let path = folder.path().join("fuzz.yaksha");
        fs::write(&path, data).unwrap();
        if let Ok(mut vault) = Vault::open_with_recovery_key_for_test(&path, &recovery) {
            // The manifest held, so every item must be readable and the vault must be usable.
            let items: Vec<_> = vault.list().into_iter().map(|(id, ..)| id).collect();
            for id in items {
                vault.reveal(id, None).unwrap();
                vault.trash(id).unwrap();
            }
        }
        let _ = salvage_with_recovery_key(&path, &recovery);
    });
});
