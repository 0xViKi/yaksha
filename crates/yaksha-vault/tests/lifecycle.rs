mod common;

use std::fs;

use common::*;
use rusqlite::{Connection, types::Value};
use yaksha_crypto::KdfParams;
use yaksha_vault::policy::PasswordProblem;
use yaksha_vault::{NewVault, Vault, VaultError};

#[test]
fn create_then_open() {
    let f = fixture();
    let vault = open(&f.path);
    assert!(vault.list().is_empty());
    vault.lock();
    let files: Vec<_> =
        fs::read_dir(f.folder.path()).unwrap().map(|e| e.unwrap().file_name()).collect();
    assert_eq!(files, ["test.yaksha"], "no temporary files are left");
}

#[test]
fn wrong_password() {
    let f = fixture();
    let before = fs::read(&f.path).unwrap();
    for password in ["test only: violet heron 43", "", "test only: violet heron 42 "] {
        assert!(matches!(try_open(&f.path, password), Err(VaultError::WrongPasswordOrDamagedSlot)));
    }
    assert_eq!(fs::read(&f.path).unwrap(), before);
}

#[test]
fn bad_new_password_or_settings_refused() {
    assert!(matches!(
        NewVault::prepare("too short", KDF),
        Err(VaultError::Password(PasswordProblem::TooShort))
    ));
    let weak = KdfParams { memory_kib: 1024, ..KDF };
    assert!(matches!(NewVault::prepare(PASSWORD, weak), Err(VaultError::Crypto(_))));
}

#[test]
fn unconfirmed_recovery_writes_nothing() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("test.yaksha");
    let new = NewVault::prepare(PASSWORD, KDF).unwrap();
    let other = NewVault::prepare(PASSWORD, KDF).unwrap().recovery_display();
    let shown = new.recovery_display();
    assert!(new.recovery_matches(&shown.to_lowercase()));
    assert!(!new.recovery_matches(&other));
    assert!(!new.recovery_matches(""));
    assert!(matches!(new.confirm(&other, &path), Err(VaultError::RecoveryMismatch)));

    let new = NewVault::prepare(PASSWORD, KDF).unwrap();
    assert!(matches!(new.confirm("mistyped", &path), Err(VaultError::RecoveryMismatch)));
    assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 0);
}

#[test]
fn create_never_overwrites() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("test.yaksha");
    fs::write(&path, b"mine").unwrap();
    let new = NewVault::prepare(PASSWORD, KDF).unwrap();
    let recovery = new.recovery_display();
    assert!(new.confirm(&recovery, &path).is_err());
    assert_eq!(fs::read(&path).unwrap(), b"mine");
    assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 1);
}

#[test]
fn already_open_is_in_use() {
    let f = fixture();
    let _vault = open(&f.path);
    assert!(matches!(try_open(&f.path, PASSWORD), Err(VaultError::InUse)));
}

#[test]
fn any_changed_field_is_caught() {
    let f = fixture();
    let mut vault = open(&f.path);
    add(&mut vault, "one");
    vault.lock();
    let original = fs::read(&f.path).unwrap();

    let mut targets = Vec::new();
    {
        let raw = Connection::open(&f.path).unwrap();
        for table in ["meta", "slots", "records"] {
            let columns: Vec<String> = raw
                .prepare(&format!("SELECT name FROM pragma_table_info('{table}')"))
                .unwrap()
                .query_map([], |r| r.get(0))
                .unwrap()
                .map(Result::unwrap)
                .collect();
            let rowids: Vec<i64> = raw
                .prepare(&format!("SELECT rowid FROM {table}"))
                .unwrap()
                .query_map([], |r| r.get(0))
                .unwrap()
                .map(Result::unwrap)
                .collect();
            for rowid in rowids {
                targets.extend(columns.iter().map(|c| (table, c.clone(), rowid)));
            }
        }
    }
    assert_eq!(targets.len(), 4 + 2 * 8 + 2 * 10);

    for (table, column, rowid) in targets {
        fs::write(&f.path, &original).unwrap();
        {
            let raw = Connection::open(&f.path).unwrap();
            let select = format!("SELECT {column} FROM {table} WHERE rowid = {rowid}");
            let changed = match raw.query_row(&select, [], |r| r.get(0)).unwrap() {
                Value::Integer(i) => Value::Integer(i + 1),
                Value::Blob(mut bytes) => {
                    bytes[0] ^= 1;
                    Value::Blob(bytes)
                }
                other => panic!("unexpected {other:?}"),
            };
            let update = format!("UPDATE {table} SET {column} = ?1 WHERE rowid = {rowid}");
            if raw.execute(&update, [changed]).is_err() {
                // The next slot type is taken, so swap this one out of range instead.
                raw.execute("UPDATE slots SET slot_type = 0 WHERE slot_type = 1", []).unwrap();
            }
        }
        assert!(try_open(&f.path, PASSWORD).is_err(), "{table}.{column} row {rowid}");
    }
    fs::write(&f.path, &original).unwrap();
    open(&f.path);
}

#[test]
fn missing_record_is_caught() {
    let f = fixture();
    let mut vault = open(&f.path);
    add(&mut vault, "one");
    add(&mut vault, "two");
    vault.lock();
    for rowid in 1..=3 {
        let original = fs::read(&f.path).unwrap();
        Connection::open(&f.path)
            .unwrap()
            .execute("DELETE FROM records WHERE rowid = ?1", [rowid])
            .unwrap();
        assert!(matches!(try_open(&f.path, PASSWORD), Err(VaultError::DamagedOrModified)));
        fs::write(&f.path, original).unwrap();
    }
}

#[test]
fn hostile_password_settings_refused_at_once() {
    let f = fixture();
    for (column, value) in
        [("memory_kib", u32::MAX), ("passes", u32::MAX), ("lanes", 9), ("memory_kib", 1024)]
    {
        let original = fs::read(&f.path).unwrap();
        Connection::open(&f.path)
            .unwrap()
            .execute(&format!("UPDATE slots SET {column} = ?1 WHERE slot_type = 1"), [value])
            .unwrap();
        let started = std::time::Instant::now();
        assert!(matches!(try_open(&f.path, PASSWORD), Err(VaultError::Crypto(_))));
        assert!(started.elapsed().as_millis() < 500);
        fs::write(&f.path, original).unwrap();
    }
}

#[test]
fn older_file_warns() {
    let f = fixture();
    let seen = Seen::default();
    let mut opened = Vault::open(&f.path, PASSWORD, &seen).unwrap();
    assert!(!opened.older_than_seen);
    add(&mut opened.vault, "one");
    let id = *opened.vault.id();
    opened.vault.lock();
    let second = fs::read(&f.path).unwrap();

    let mut opened = Vault::open(&f.path, PASSWORD, &seen).unwrap();
    assert_eq!(seen.0.borrow()[&id], 2);
    add(&mut opened.vault, "two");
    opened.vault.record_seen(&seen);
    assert_eq!(opened.vault.generation(), 3);
    opened.vault.lock();
    assert_eq!(seen.0.borrow()[&id], 3);
    assert!(!Vault::open(&f.path, PASSWORD, &seen).unwrap().older_than_seen);

    fs::write(&f.path, second).unwrap();
    let opened = Vault::open(&f.path, PASSWORD, &seen).unwrap();
    assert!(opened.older_than_seen);
    assert_eq!(seen.0.borrow()[&id], 3);
}
