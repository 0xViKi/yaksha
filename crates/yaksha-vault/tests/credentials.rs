mod common;

use std::fs;

use common::*;
use rusqlite::{Connection, types::Value};
use yaksha_vault::policy::PasswordProblem;
use yaksha_vault::{Recovery, VaultError};

const NEW: &str = "test only: copper lantern 77";

fn slot(path: &std::path::Path, slot_type: i64) -> Vec<Value> {
    Connection::open(path)
        .unwrap()
        .query_row("SELECT * FROM slots WHERE slot_type = ?1", [slot_type], |r| {
            (0..8).map(|i| r.get(i)).collect()
        })
        .unwrap()
}

/// A closed vault with two revisions, a Trash item and a deleted item.
fn busy_fixture() -> (Fixture, yaksha_vault::ItemId, yaksha_vault::ItemId) {
    let f = fixture();
    let mut vault = open(&f.path);
    let id = add(&mut vault, "one");
    vault.update(id, 1, summary("two"), secret("second")).unwrap();
    let (trashed, deleted) = (add(&mut vault, "trashed"), add(&mut vault, "deleted"));
    vault.trash(trashed).unwrap();
    vault.trash(deleted).unwrap();
    vault.delete_permanently(deleted, PASSWORD).unwrap();
    (f, id, trashed)
}

fn assert_contents(
    vault: &yaksha_vault::Vault,
    id: yaksha_vault::ItemId,
    trashed: yaksha_vault::ItemId,
) {
    assert!(vault.reveal(id, Some(1)).unwrap() == secret("pw-one"));
    assert!(vault.reveal(id, Some(2)).unwrap() == secret("second"));
    assert_eq!(vault.history(id).unwrap()[0].1.title, "one");
    assert!(vault.reveal(trashed, None).unwrap() == secret("pw-trashed"));
    assert_eq!((vault.list().len(), vault.list_trash().len()), (1, 1));
}

#[test]
fn routine_change() {
    let (f, id, trashed) = busy_fixture();
    let recovery_slot = slot(&f.path, 2);
    let mut vault = open(&f.path);
    assert!(matches!(
        vault.change_password("test only: wrong password", NEW, KDF),
        Err(VaultError::WrongPasswordOrDamagedSlot)
    ));
    assert!(matches!(
        vault.change_password(PASSWORD, "short", KDF),
        Err(VaultError::Password(PasswordProblem::TooShort))
    ));
    vault.change_password(PASSWORD, NEW, KDF).unwrap();
    // The open vault already uses the new password.
    assert!(vault.change_password(PASSWORD, NEW, KDF).is_err());
    vault.lock();

    assert!(matches!(try_open(&f.path, PASSWORD), Err(VaultError::WrongPasswordOrDamagedSlot)));
    assert_contents(&try_open(&f.path, NEW).unwrap(), id, trashed);
    assert_eq!(slot(&f.path, 2), recovery_slot);
}

#[test]
fn cancelled_replacement_changes_nothing() {
    let (f, ..) = busy_fixture();
    let before = fs::read(&f.path).unwrap();
    let mut vault = open(&f.path);
    drop(vault.prepare_full_replacement(PASSWORD, NEW, KDF).unwrap());

    let replacement = vault.prepare_full_replacement(PASSWORD, NEW, KDF).unwrap();
    assert!(!replacement.recovery_matches(&f.recovery));
    assert!(matches!(
        vault.commit_replacement(replacement, &f.recovery),
        Err(VaultError::RecoveryMismatch)
    ));
    vault.lock();
    drop(Recovery::begin(&f.path, &f.recovery, NEW, KDF).unwrap());
    let recovery = Recovery::begin(&f.path, &f.recovery, NEW, KDF).unwrap();
    assert!(matches!(recovery.finish("mistyped"), Err(VaultError::RecoveryMismatch)));

    assert_eq!(fs::read(&f.path).unwrap(), before);
    open(&f.path);
}

#[test]
fn full_replacement() {
    let (f, id, trashed) = busy_fixture();
    let old_slots = (slot(&f.path, 1), slot(&f.path, 2));
    let mut vault = open(&f.path);
    assert!(matches!(
        vault.prepare_full_replacement("test only: wrong password", NEW, KDF),
        Err(VaultError::WrongPasswordOrDamagedSlot)
    ));
    // Keeping an exposed password would leave the new file open to it.
    assert!(matches!(
        vault.prepare_full_replacement(PASSWORD, PASSWORD, KDF),
        Err(VaultError::Password(PasswordProblem::Unchanged))
    ));
    let old_key = vault.keys_for_test();
    assert!(vault.opens_with_for_test(&old_key));
    let replacement = vault.prepare_full_replacement(PASSWORD, NEW, KDF).unwrap();
    let recovery = replacement.recovery_display();
    assert!(replacement.recovery_matches(&recovery));
    vault.commit_replacement(replacement, &recovery).unwrap();
    assert_contents(&vault, id, trashed);
    assert!(!vault.opens_with_for_test(&old_key));
    assert!(vault.opens_with_for_test(&vault.keys_for_test()));
    // Saving still works under the new keys.
    vault.update(id, 2, summary("three"), secret("third")).unwrap();
    vault.lock();

    assert!(matches!(try_open(&f.path, PASSWORD), Err(VaultError::WrongPasswordOrDamagedSlot)));
    assert!(matches!(
        Recovery::begin(&f.path, &f.recovery, "test only: another one", KDF),
        Err(VaultError::WrongRecoveryOrDamagedSlot)
    ));
    let vault = try_open(&f.path, NEW).unwrap();
    assert_eq!(vault.list()[0].2.title, "three");
    assert!(vault.reveal(id, Some(1)).unwrap() == secret("pw-one"));
    vault.lock();
    Recovery::begin(&f.path, &recovery, "test only: another one", KDF).unwrap();

    // Putting either old slot back does not help.
    for old in [old_slots.0, old_slots.1] {
        let current = fs::read(&f.path).unwrap();
        Connection::open(&f.path)
            .unwrap()
            .execute(
                "REPLACE INTO slots VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                rusqlite::params_from_iter(old),
            )
            .unwrap();
        assert!(try_open(&f.path, PASSWORD).is_err());
        assert!(Recovery::begin(&f.path, &f.recovery, "test only: another one", KDF).is_err());
        assert!(try_open(&f.path, NEW).is_err());
        fs::write(&f.path, current).unwrap();
    }
}

#[test]
fn recovery_completes() {
    let (f, id, trashed) = busy_fixture();
    assert!(matches!(
        Recovery::begin(&f.path, &f.recovery.replace('-', "")[1..], NEW, KDF),
        Err(VaultError::Crypto(_))
    ));
    assert!(matches!(
        Recovery::begin(&f.path, &f.recovery, PASSWORD, KDF),
        Err(VaultError::Password(PasswordProblem::Unchanged))
    ));
    let recovery = Recovery::begin(&f.path, &f.recovery.to_lowercase(), NEW, KDF).unwrap();
    let shown = recovery.recovery_display();
    assert!(recovery.recovery_matches(&shown));
    let vault = recovery.finish(&shown).unwrap();
    assert_contents(&vault, id, trashed);
    vault.lock();

    assert_contents(&try_open(&f.path, NEW).unwrap(), id, trashed);
    assert!(try_open(&f.path, PASSWORD).is_err());
    assert!(matches!(
        Recovery::begin(&f.path, &f.recovery, "test only: another one", KDF),
        Err(VaultError::WrongRecoveryOrDamagedSlot)
    ));
}

#[test]
fn interrupted_replacement() {
    let (f, id, trashed) = busy_fixture();
    let mut vault = open(&f.path);
    let replacement = vault.prepare_full_replacement(PASSWORD, NEW, KDF).unwrap();
    let recovery = replacement.recovery_display();
    vault.fail_next_commit_for_test();
    assert!(vault.commit_replacement(replacement, &recovery).is_err());
    assert_contents(&vault, id, trashed);
    vault.fail_next_commit_for_test();
    assert!(vault.change_password(PASSWORD, NEW, KDF).is_err());
    vault.lock();

    assert!(try_open(&f.path, NEW).is_err());
    assert_contents(&open(&f.path), id, trashed);
    Recovery::begin(&f.path, &f.recovery, NEW, KDF).unwrap();
}

#[test]
fn replacement_covers_later_saves_and_only_its_own_vault() {
    let (f, id, _) = busy_fixture();
    let other = fixture();
    let mut vault = open(&f.path);
    let replacement = vault.prepare_full_replacement(PASSWORD, NEW, KDF).unwrap();
    let recovery = replacement.recovery_display();
    assert!(open(&other.path).commit_replacement(replacement, &recovery).is_err());

    let replacement = vault.prepare_full_replacement(PASSWORD, NEW, KDF).unwrap();
    let recovery = replacement.recovery_display();
    vault.update(id, 2, summary("saved meanwhile"), secret("3")).unwrap();
    vault.commit_replacement(replacement, &recovery).unwrap();
    vault.lock();
    let vault = try_open(&f.path, NEW).unwrap();
    assert!(vault.reveal(id, Some(3)).unwrap() == secret("3"));
}
