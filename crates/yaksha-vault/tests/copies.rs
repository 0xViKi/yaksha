mod common;

use std::fs;

use common::*;
use rusqlite::Connection;
use yaksha_vault::store::StoreError;
use yaksha_vault::{
    Recovery, Upgrade, Vault, VaultError, restore_copy, restore_copy_with_recovery_key, salvage,
    salvage_with_recovery_key, upgrade, upgrade_for_test,
};

fn five_items() -> Fixture {
    let f = fixture();
    let mut vault = open(&f.path);
    for (i, title) in ["a", "b", "c", "d", "e"].into_iter().enumerate() {
        let mut summary = summary(title);
        summary.modified += i as i64;
        vault.add(summary, secret(&format!("pw-{title}"))).unwrap();
    }
    f
}

#[test]
fn copy_is_verified() {
    let f = five_items();
    let copy = f.path.with_file_name("copy.yaksha");
    let mut vault = open(&f.path);
    let (trashed, ..) = vault.list()[0];
    vault.trash(trashed).unwrap();
    let report = vault.copy_to(&copy).unwrap();
    assert_eq!((report.items, report.last_modified), (5, 1_800_000_004));
    assert!(matches!(vault.copy_to(&copy), Err(VaultError::Store(StoreError::AlreadyExists))));

    // The original can stay open, and later changes do not reach the copy.
    add(&mut vault, "later");
    let copied = open(&copy);
    assert_eq!((copied.list().len(), copied.list_trash().len()), (4, 1));
    copied.lock();
    Recovery::begin(&copy, &f.recovery, "test only: copper lantern 77", KDF).unwrap();
    assert_eq!(
        fs::read_dir(f.folder.path())
            .unwrap()
            .filter(|e| {
                !e.as_ref().unwrap().file_name().to_string_lossy().ends_with("-journal")
            })
            .count(),
        2
    );
}

#[test]
fn restore_never_replaces() {
    let f = five_items();
    let (copy, target) =
        (f.path.with_file_name("copy.yaksha"), f.path.with_file_name("restored.yaksha"));
    open(&f.path).copy_to(&copy).unwrap();
    let copy_bytes = fs::read(&copy).unwrap();

    fs::write(&target, b"mine").unwrap();
    assert!(matches!(
        restore_copy(&copy, PASSWORD, &target),
        Err(VaultError::Store(StoreError::AlreadyExists))
    ));
    assert_eq!(fs::read(&target).unwrap(), b"mine");
    fs::remove_file(&target).unwrap();

    assert!(matches!(
        restore_copy(&copy, "test only: wrong password", &target),
        Err(VaultError::WrongPasswordOrDamagedSlot)
    ));
    assert!(!target.exists());

    // Copies may sit on read-only media.
    let mut permissions = fs::metadata(&copy).unwrap().permissions();
    permissions.set_readonly(true);
    fs::set_permissions(&copy, permissions).unwrap();
    let report = restore_copy(&copy, PASSWORD, &target).unwrap();
    assert_eq!((report.items, report.last_modified), (5, 1_800_000_004));
    let mut restored = open(&target);
    assert_eq!(restored.list().len(), 5);
    add(&mut restored, "writable");
    assert_eq!(fs::read(&copy).unwrap(), copy_bytes);
}

#[test]
fn damaged_copy_is_not_restored() {
    let f = five_items();
    let target = f.path.with_file_name("restored.yaksha");
    damage_item(&f);
    assert!(matches!(restore_copy(&f.path, PASSWORD, &target), Err(VaultError::DamagedOrModified)));
    assert_eq!(fs::read_dir(f.folder.path()).unwrap().count(), 1);
}

fn damage_item(f: &Fixture) {
    Connection::open(&f.path)
        .unwrap()
        .execute("UPDATE records SET secret_ct = zeroblob(length(secret_ct)) WHERE rowid = 3", [])
        .unwrap();
}

#[test]
fn salvage_reads_what_it_can() {
    for damage in [
        "UPDATE records SET secret_ct = zeroblob(length(secret_ct)) WHERE rowid = 3",
        "UPDATE records SET summary_ct = zeroblob(5) WHERE rowid = 3",
        "UPDATE records SET revision = 7 WHERE rowid = 3",
        "UPDATE records SET state = 1 WHERE rowid = 3",
    ] {
        let f = five_items();
        Connection::open(&f.path).unwrap().execute(damage, []).unwrap();
        let before = fs::read(&f.path).unwrap();
        assert!(matches!(try_open(&f.path, PASSWORD), Err(VaultError::DamagedOrModified)));

        let salvaged = salvage(&f.path, PASSWORD).unwrap();
        let mut titles: Vec<_> =
            salvaged.readable.iter().map(|(_, s, _)| s.title.as_str()).collect();
        titles.sort_unstable();
        assert_eq!(titles, ["a", "c", "d", "e"], "{damage}");
        assert_eq!(salvaged.unreadable, 1, "{damage}");
        assert!(salvaged.readable.iter().all(|(_, s, x)| *x == secret(&format!("pw-{}", s.title))));
        assert_eq!(fs::read(&f.path).unwrap(), before);
        assert_eq!(fs::read_dir(f.folder.path()).unwrap().count(), 1);
    }
}

#[test]
fn salvage_falls_back_to_an_older_revision() {
    let f = fixture();
    let mut vault = open(&f.path);
    let id = add(&mut vault, "old");
    vault.update(id, 1, summary("new"), secret("new")).unwrap();
    vault.lock();
    assert_eq!(salvage(&f.path, PASSWORD).unwrap().readable[0].1.title, "new");
    damage_item(&f);
    let salvaged = salvage(&f.path, PASSWORD).unwrap();
    assert_eq!((salvaged.readable.len(), salvaged.unreadable), (1, 1));
    assert_eq!(salvaged.readable[0].1.title, "old");
}

#[test]
fn salvage_works_without_the_password_slot() {
    let f = five_items();
    Connection::open(&f.path)
        .unwrap()
        .execute("UPDATE slots SET wrapped_vault_key = zeroblob(48) WHERE slot_type = 1", [])
        .unwrap();
    assert!(matches!(salvage(&f.path, PASSWORD), Err(VaultError::WrongPasswordOrDamagedSlot)));
    let salvaged = salvage_with_recovery_key(&f.path, &f.recovery).unwrap();
    assert_eq!((salvaged.readable.len(), salvaged.unreadable), (5, 0));
}

#[test]
fn salvage_survives_a_broken_page() {
    let f = fixture();
    let mut vault = open(&f.path);
    for i in 0..40 {
        add(&mut vault, &format!("item {i}"));
    }
    vault.lock();
    let original = fs::read(&f.path).unwrap();
    let mut best = 0;
    for page in 1..original.len() / 4096 {
        let mut bytes = original.clone();
        bytes[page * 4096..(page + 1) * 4096].fill(0xa5);
        fs::write(&f.path, &bytes).unwrap();
        assert!(try_open(&f.path, PASSWORD).is_err(), "page {page}");
        if let Ok(salvaged) = salvage(&f.path, PASSWORD) {
            best = best.max(salvaged.readable.len());
        }
    }
    assert!(best > 30, "only {best} of 40 items could be rescued");
}

#[test]
fn current_version_needs_no_upgrade() {
    let f = five_items();
    let before = fs::read(&f.path).unwrap();
    assert!(matches!(upgrade(&f.path, PASSWORD), Ok(Upgrade::AlreadyCurrent)));
    assert_eq!(fs::read(&f.path).unwrap(), before);
    assert_eq!(fs::read_dir(f.folder.path()).unwrap().count(), 1);
}

/// Version 0 exists only in tests. It differs from version 1 in its version number alone.
fn version_0() -> Fixture {
    let f = five_items();
    Connection::open(&f.path).unwrap().pragma_update(None, "user_version", 0).unwrap();
    f
}

#[test]
fn upgrade_refuses_without_copy() {
    let f = version_0();
    let before = fs::read(&f.path).unwrap();
    let damage = |copy: &std::path::Path| {
        Connection::open(copy)
            .unwrap()
            .execute("UPDATE records SET secret_nonce = zeroblob(24) WHERE rowid = 3", [])
            .unwrap();
    };
    assert!(upgrade_for_test(&f.path, PASSWORD, damage).is_err());
    assert_eq!(fs::read(&f.path).unwrap(), before);
    assert_eq!(fs::read_dir(f.folder.path()).unwrap().count(), 1);
}

#[test]
fn upgrade_keeps_a_copy() {
    let f = version_0();
    let before = fs::read(&f.path).unwrap();
    assert!(try_open(&f.path, PASSWORD).is_err());
    assert!(upgrade_for_test(&f.path, "test only: wrong password", |_| {}).is_err());
    assert_eq!(fs::read(&f.path).unwrap(), before);

    let Upgrade::Upgraded { copy } = upgrade_for_test(&f.path, PASSWORD, |_| {}).unwrap() else {
        panic!("version 0 is not current");
    };
    assert_eq!(open(&f.path).list().len(), 5);
    assert_eq!(salvage_version(&copy), 0);
    assert_eq!(fs::read_dir(f.folder.path()).unwrap().count(), 2);
}

fn salvage_version(path: &std::path::Path) -> i64 {
    let raw = Connection::open(path).unwrap();
    raw.pragma_query_value(None, "user_version", |r| r.get(0)).unwrap()
}

#[test]
fn vault_can_move_between_threads() {
    fn is_send<T: Send>() {}
    is_send::<Vault>();
}

#[test]
fn restore_with_the_recovery_key_alone() {
    let f = five_items();
    let target = f.path.with_file_name("restored.yaksha");
    let before = fs::read(&f.path).unwrap();
    let other = fixture().recovery;
    assert!(matches!(
        restore_copy_with_recovery_key(&f.path, &other, &target),
        Err(VaultError::WrongRecoveryOrDamagedSlot)
    ));
    assert!(!target.exists());
    let report = restore_copy_with_recovery_key(&f.path, &f.recovery, &target).unwrap();
    assert_eq!(report.items, 5);
    assert_eq!(fs::read(&f.path).unwrap(), before);

    let recovery =
        Recovery::begin(&target, &f.recovery, "test only: copper lantern 77", KDF).unwrap();
    let shown = recovery.recovery_display();
    assert_eq!(recovery.finish(&shown).unwrap().list().len(), 5);
}

#[test]
fn salvage_reports_and_returns_the_organiser() {
    let f = five_items();
    let mut vault = open(&f.path);
    let mut organiser = vault.organiser().clone();
    let favourite = vault.list()[2].0;
    organiser.favourites.insert(favourite);
    vault.set_organiser(organiser.clone()).unwrap();
    vault.lock();

    let salvaged = salvage(&f.path, PASSWORD).unwrap();
    assert!(salvaged.organiser.as_ref() == Some(&organiser));
    assert!(salvaged.readable.iter().any(|(id, ..)| *id == favourite));
    assert_eq!(salvaged.unreadable, 0);

    Connection::open(&f.path)
        .unwrap()
        .execute("UPDATE records SET summary_ct = zeroblob(length(summary_ct)) WHERE kind = 2", [])
        .unwrap();
    let salvaged = salvage(&f.path, PASSWORD).unwrap();
    assert!(salvaged.organiser.is_none());
    assert_eq!((salvaged.readable.len(), salvaged.unreadable), (5, 2));
}
