mod common;

use common::*;
use rusqlite::Connection;
use yaksha_vault::{HistoryLimit, VaultError};

const YEAR: i64 = 365 * 86_400;

fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64
}

#[test]
fn trash_round_trip() {
    let f = fixture();
    let mut vault = open(&f.path);
    let id = add(&mut vault, "one");
    vault.trash(id).unwrap();
    vault.lock();

    let mut vault = open(&f.path);
    assert!(vault.list().is_empty());
    assert!(vault.search("one").is_empty());
    assert_eq!(vault.list_trash().len(), 1);
    assert!(vault.list_trash()[0].2.trashed.is_some());
    assert!(vault.reveal(id, None).unwrap() == secret("pw-one"));
    assert!(matches!(vault.trash(id), Err(VaultError::WrongState)));
    assert!(matches!(vault.update(id, 2, summary("x"), secret("x")), Err(VaultError::WrongState)));
    assert!(matches!(vault.restore_revision(id, 1), Err(VaultError::WrongState)));

    vault.restore_from_trash(id).unwrap();
    assert!(matches!(vault.restore_from_trash(id), Err(VaultError::WrongState)));
    vault.lock();
    let vault = open(&f.path);
    assert!(*vault.list()[0].2 == summary("one"));
    assert!(vault.reveal(id, None).unwrap() == secret("pw-one"));
    assert!(vault.list_trash().is_empty());
}

#[test]
fn clock_jump_deletes_nothing() {
    let f = fixture();
    let mut vault = open(&f.path);
    let (old, live) = (add(&mut vault, "old"), add(&mut vault, "live"));
    vault.trash(old).unwrap();
    assert!(vault.suggested_for_removal(now(), 30).is_empty());
    assert!(vault.suggested_for_removal(now() - YEAR, 30).is_empty());
    assert_eq!(vault.suggested_for_removal(now() + YEAR, 30), [old]);
    assert_eq!(vault.suggested_for_removal(i64::MAX, u32::MAX), [old]);
    assert!(vault.suggested_for_removal(i64::MIN, 0).is_empty());
    vault.lock();
    let mut vault = open(&f.path);
    vault.restore_from_trash(old).unwrap();
    assert_eq!(vault.list().len(), 2);
    assert!(vault.reveal(live, None).is_ok());
}

#[test]
fn permanent_delete_needs_password() {
    let f = fixture();
    let mut vault = open(&f.path);
    let id = add(&mut vault, "one");
    // Only something already in Trash can go.
    assert!(matches!(vault.delete_permanently(id, PASSWORD), Err(VaultError::WrongState)));
    vault.trash(id).unwrap();
    let generation = vault.generation();
    assert!(matches!(
        vault.delete_permanently(id, "test only: wrong password"),
        Err(VaultError::WrongPasswordOrDamagedSlot)
    ));
    assert_eq!(vault.generation(), generation);
    vault.restore_from_trash(id).unwrap();
}

#[test]
fn permanent_delete_leaves_marker_only() {
    let f = fixture();
    let mut vault = open(&f.path);
    let (id, other) = (add(&mut vault, "one"), add(&mut vault, "two"));
    let mut organiser = vault.organiser().clone();
    organiser.tags.insert(id, vec!["tag".into()]);
    organiser.favourites.extend([id, other]);
    vault.set_organiser(organiser).unwrap();
    vault.update(id, 1, summary("newer"), secret("2")).unwrap();
    vault.trash(id).unwrap();
    vault.delete_permanently(id, PASSWORD).unwrap();
    assert!(matches!(vault.reveal(id, None), Err(VaultError::NotFound)));
    assert!(matches!(vault.history(id), Err(VaultError::NotFound)));
    assert!(matches!(vault.restore_from_trash(id), Err(VaultError::NotFound)));
    vault.lock();

    let vault = open(&f.path);
    assert!(vault.organiser().tags.is_empty());
    assert!(vault.organiser().favourites.iter().eq([&other]));
    assert_eq!((vault.list().len(), vault.list_trash().len()), (1, 0));
    vault.lock();

    let raw = Connection::open(&f.path).unwrap();
    let marker: (i64, i64, i64) = raw
        .query_row(
            "SELECT count(*), max(revision), \
             sum(length(key_nonce) + length(wrapped_key) + length(summary_nonce) \
                 + length(summary_ct) + length(secret_nonce) + length(secret_ct)) \
             FROM records WHERE item_id = (SELECT item_id FROM records WHERE state = 2)",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap();
    assert_eq!(marker, (1, 4, 0));
    // Older organiser revisions named the deleted item's tags, so they are gone too.
    let organisers: i64 =
        raw.query_row("SELECT count(*) FROM records WHERE kind = 2", [], |r| r.get(0)).unwrap();
    assert_eq!(organisers, 1);
}

#[test]
fn history_limit() {
    let f = fixture();
    let mut vault = open(&f.path);
    let id = add(&mut vault, "one");
    for revision in 1..=60 {
        vault.update(id, revision, summary("one"), secret("x")).unwrap();
    }
    assert_eq!(revisions(&vault, id), (12..=61).collect::<Vec<_>>());

    vault.set_history_limit(HistoryLimit::Unlimited).unwrap();
    for revision in 61..=70 {
        vault.update(id, revision, summary("one"), secret("x")).unwrap();
    }
    assert_eq!(revisions(&vault, id).len(), 60);
    vault.lock();

    let mut vault = open(&f.path);
    assert_eq!(vault.history_limit(), HistoryLimit::Unlimited);
    // Replacing the organiser does not reset the limit.
    vault.set_organiser(Default::default()).unwrap();
    assert_eq!(vault.history_limit(), HistoryLimit::Unlimited);
    vault.set_history_limit(HistoryLimit::R10).unwrap();
    assert_eq!(revisions(&vault, id), (62..=71).collect::<Vec<_>>());
    vault.lock();
    assert_eq!(revisions(&open(&f.path), id).len(), 10);
}

#[test]
fn deleted_ciphertext_is_gone_from_the_file() {
    let f = fixture();
    let mut vault = open(&f.path);
    let id = add(&mut vault, "one");
    vault.lock();
    let ciphertext: Vec<u8> = Connection::open(&f.path)
        .unwrap()
        .query_row("SELECT secret_ct FROM records WHERE kind = 1", [], |r| r.get(0))
        .unwrap();
    let stored = || {
        let file = std::fs::read(&f.path).unwrap();
        file.windows(32).any(|w| w == &ciphertext[..32] || w == &ciphertext[200..232])
    };
    assert!(stored());
    let mut vault = open(&f.path);
    vault.trash(id).unwrap();
    vault.delete_permanently(id, PASSWORD).unwrap();
    vault.lock();
    assert!(!stored());
}
