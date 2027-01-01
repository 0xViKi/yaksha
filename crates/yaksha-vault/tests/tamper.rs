//! An attacker who can rewrite the file but has no key. Every change must be refused, and the
//! records must also defend themselves when salvage skips the manifest.

mod common;

use std::fs;
use std::path::Path;

use common::*;
use rusqlite::Connection;
use yaksha_vault::{ItemId, VaultError, salvage};

fn run(path: &Path, sql: &str) {
    Connection::open(path).unwrap().execute_batch(sql).unwrap_or_else(|e| panic!("{sql}: {e}"));
}

/// Items "a" and "b", where "a" has three revisions. Row 1 is the organiser.
fn two_items() -> (Fixture, ItemId) {
    let f = fixture();
    let mut vault = open(&f.path);
    let a = add(&mut vault, "a");
    add(&mut vault, "b");
    vault.update(a, 1, summary("a2"), secret("a2")).unwrap();
    vault.update(a, 2, summary("a3"), secret("a3")).unwrap();
    (f, a)
}

fn refused(path: &Path) {
    assert!(matches!(try_open(path, PASSWORD), Err(VaultError::DamagedOrModified)));
}

fn salvaged_titles(path: &Path) -> Vec<String> {
    let mut titles: Vec<_> =
        salvage(path, PASSWORD).unwrap().readable.iter().map(|(_, s, _)| s.title.clone()).collect();
    titles.sort();
    titles
}

const BODY: [&str; 6] =
    ["key_nonce", "wrapped_key", "summary_nonce", "summary_ct", "secret_nonce", "secret_ct"];

/// SQL that swaps columns between rows 2 ("a") and 3 ("b").
fn swap(columns: &[&str]) -> String {
    let set: Vec<_> = columns
        .iter()
        .map(|c| format!("{c} = (SELECT {c} FROM copy WHERE id = 5 - records.rowid)"))
        .collect();
    format!(
        "CREATE TEMP TABLE copy AS SELECT rowid AS id, * FROM records;
         UPDATE records SET {} WHERE rowid IN (2, 3);",
        set.join(", ")
    )
}

#[test]
fn swapped_records() {
    for columns in [&BODY[..], &BODY[..2], &BODY[2..4], &BODY[4..]] {
        let (f, _) = two_items();
        run(&f.path, &swap(columns));
        refused(&f.path);
        // "b" has one revision, and it no longer opens. "a" still has its newest one.
        assert_eq!(salvaged_titles(&f.path), ["a3"], "{columns:?}");
    }
}

#[test]
fn swapped_summary_and_secret() {
    let (f, _) = two_items();
    run(
        &f.path,
        "UPDATE records SET summary_nonce = secret_nonce, summary_ct = secret_ct, \
         secret_nonce = summary_nonce, secret_ct = summary_ct WHERE rowid = 3",
    );
    refused(&f.path);
    assert_eq!(salvaged_titles(&f.path), ["a3"]);
}

#[test]
fn record_from_another_vault() {
    let ((f, _), (other, _)) = (two_items(), two_items());
    let other_path = other.path.to_str().unwrap().replace('\'', "''");
    run(
        &f.path,
        &format!(
            "ATTACH '{other_path}' AS other;
             DELETE FROM records WHERE rowid = 3;
             INSERT INTO records SELECT * FROM other.records WHERE rowid = 3;"
        ),
    );
    refused(&f.path);
    assert_eq!(salvaged_titles(&f.path), ["a3"]);
}

#[test]
fn old_revision_promoted() {
    // Renumbered as the newest.
    let (f, _) = two_items();
    run(&f.path, "UPDATE records SET revision = 9 WHERE rowid = 2");
    refused(&f.path);
    assert_eq!(salvaged_titles(&f.path), ["a3", "b"]);

    // Newer ones removed.
    let (f, _) = two_items();
    run(&f.path, "DELETE FROM records WHERE rowid > 3");
    refused(&f.path);
}

#[test]
fn state_changed() {
    for state in [1, 2] {
        let (f, _) = two_items();
        let empty =
            if state == 2 { BODY.map(|c| format!(", {c} = x''")).concat() } else { String::new() };
        run(&f.path, &format!("UPDATE records SET state = {state}{empty} WHERE rowid = 3"));
        refused(&f.path);
    }
}

#[test]
fn older_slot_put_back() {
    let (f, _) = two_items();
    let old = f.path.with_file_name("old.yaksha");
    fs::copy(&f.path, &old).unwrap();
    let new_password = "test only: copper lantern 77";
    open(&f.path).change_password(PASSWORD, new_password, KDF).unwrap();
    let old_path = old.to_str().unwrap().replace('\'', "''");
    run(
        &f.path,
        &format!(
            "ATTACH '{old_path}' AS old;
             REPLACE INTO slots SELECT * FROM old.slots WHERE slot_type = 1;"
        ),
    );
    // The old slot itself opens, so only the manifest can notice.
    refused(&f.path);
    assert!(matches!(try_open(&f.path, new_password), Err(VaultError::WrongPasswordOrDamagedSlot)));
}

#[test]
fn old_meta_put_back() {
    let (f, a) = two_items();
    let old = f.path.with_file_name("old.yaksha");
    fs::copy(&f.path, &old).unwrap();
    open(&f.path).trash(a).unwrap();
    let old_path = old.to_str().unwrap().replace('\'', "''");
    run(
        &f.path,
        &format!(
            "ATTACH '{old_path}' AS old; DELETE FROM meta; INSERT INTO meta SELECT * FROM old.meta;"
        ),
    );
    refused(&f.path);
}

#[test]
fn change_behind_an_open_vault_is_caught() {
    let (f, a) = two_items();
    let vault = open(&f.path);
    // Overwrite the file directly, ignoring the lock.
    let mut bytes = fs::read(&f.path).unwrap();
    for byte in &mut bytes[4096..] {
        *byte ^= 0x01;
    }
    fs::write(&f.path, bytes).unwrap();
    // Either SQLite's cache still has the good row, or the change is noticed.
    if let Ok(found) = vault.reveal(a, None) {
        assert!(found == secret("a3"));
    }
}
