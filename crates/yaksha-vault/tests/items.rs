mod common;

use std::collections::{BTreeMap, BTreeSet};

use common::*;
use rusqlite::{Connection, types::Value as Sql};
use serde_json::{Map, json};
use yaksha_vault::{Folder, FolderId, Organiser, Secret, Summary, VaultError};

fn extra(name: &str) -> Map<String, serde_json::Value> {
    Map::from_iter([(name.to_string(), json!({"kept": [1, 2.5, "three", null]}))])
}

#[test]
fn items_survive_reopen() {
    let f = fixture();
    let mut vault = open(&f.path);
    let mut expected = Vec::new();
    for (item_type, title) in [
        ("login", "Bank 🏦"),
        ("note", ""),
        ("api_key", "\"Quotes\"\n\0 and ünïcode"),
        ("custom", "x"),
    ] {
        let mut summary = summary(title);
        summary.item_type = item_type.into();
        let mut secret = secret("pässwörd 🔑 \\ \"");
        if item_type == "note" {
            secret.notes = "n".repeat(900 * 1024);
        }
        let id = vault.add(summary.clone(), secret.clone()).unwrap();
        expected.push((id, summary, secret));
    }
    vault.lock();

    let vault = open(&f.path);
    assert_eq!(vault.list().len(), 4);
    for (id, summary, secret) in &expected {
        let listed = vault.list().into_iter().find(|(i, ..)| i == id).unwrap();
        assert!(listed.1 == 1 && listed.2 == summary);
        assert!(vault.reveal(*id, None).unwrap() == *secret);
    }
}

#[test]
fn too_large_is_refused() {
    let f = fixture();
    let mut vault = open(&f.path);
    // Find the size of everything except the note, then fill up to one byte over 1 MiB.
    let overhead = {
        let mut empty = secret("x");
        empty.notes.clear();
        serde_json::to_vec(&empty).unwrap().len()
    };
    let with_note = |length: usize| {
        let mut secret = secret("x");
        secret.notes = "n".repeat(length);
        secret
    };
    let limit = 1024 * 1024 - overhead;
    assert!(matches!(vault.add(summary("big"), with_note(limit + 1)), Err(VaultError::TooLarge)));
    let id = vault.add(summary("just fits"), with_note(limit)).unwrap();
    vault.lock();
    assert_eq!(open(&f.path).reveal(id, None).unwrap().notes.len(), limit);
}

#[test]
fn stale_update_refused() {
    let f = fixture();
    let mut vault = open(&f.path);
    let id = add(&mut vault, "one");
    assert_eq!(vault.update(id, 1, summary("two"), secret("2")).unwrap(), 2);
    assert!(matches!(vault.update(id, 1, summary("three"), secret("3")), Err(VaultError::Changed)));
    assert_eq!(vault.list()[0].2.title, "two");
}

#[test]
fn restoring_keeps_newer() {
    let f = fixture();
    let mut vault = open(&f.path);
    let id = add(&mut vault, "first");
    vault.update(id, 1, summary("second"), secret("2")).unwrap();
    vault.update(id, 2, summary("third"), secret("3")).unwrap();
    assert_eq!(vault.restore_revision(id, 1).unwrap(), 4);
    assert_eq!(revisions(&vault, id), [1, 2, 3, 4]);
    assert_eq!(vault.list()[0].2.title, "first");
    assert!(vault.reveal(id, None).unwrap() == secret("pw-first"));
    assert!(vault.reveal(id, Some(3)).unwrap() == secret("3"));
    assert!(matches!(vault.reveal(id, Some(9)), Err(VaultError::NotFound)));
    assert!(matches!(vault.restore_revision(id, 9), Err(VaultError::NotFound)));
}

fn raw_rows(path: &std::path::Path, kind: i64) -> Vec<Vec<Sql>> {
    let raw = Connection::open(path).unwrap();
    let mut query = raw.prepare("SELECT * FROM records WHERE kind = ?1").unwrap();
    let rows = query
        .query_map([kind], |r| (0..10).map(|i| r.get(i)).collect::<Result<Vec<Sql>, _>>())
        .unwrap();
    rows.map(Result::unwrap).collect()
}

#[test]
fn moving_folder_leaves_item_untouched() {
    let f = fixture();
    let mut vault = open(&f.path);
    let id = add(&mut vault, "one");
    vault.lock();
    let before = raw_rows(&f.path, 1);

    let mut vault = open(&f.path);
    let work = FolderId::generate().unwrap();
    let mut organiser = vault.organiser().clone();
    organiser.folders.push(Folder {
        id: work,
        name: "Work".into(),
        parent: None,
        extra: Map::new(),
    });
    organiser.placement.insert(id, work);
    organiser.tags.insert(id, vec!["urgent".into()]);
    organiser.favourites.insert(id);
    vault.set_organiser(organiser.clone()).unwrap();
    vault.lock();

    assert_eq!(raw_rows(&f.path, 1), before);
    assert!(*open(&f.path).organiser() == organiser);
}

#[test]
fn broken_organiser_refused() {
    let f = fixture();
    let mut vault = open(&f.path);
    let id = add(&mut vault, "one");
    let (a, b) = (FolderId::generate().unwrap(), FolderId::generate().unwrap());
    let folder = |id, parent| Folder { id, name: "F".into(), parent, extra: Map::new() };
    let make = |folders, placement| {
        let mut organiser = Organiser::default();
        organiser.folders = folders;
        organiser.placement = placement;
        organiser
    };
    let unknown_item = {
        let mut other = Organiser::default();
        other.favourites = BTreeSet::from([add(&mut open(&fixture().path), "elsewhere")]);
        other
    };
    for bad in [
        make(vec![], BTreeMap::from([(id, a)])),
        make(vec![folder(a, Some(b))], BTreeMap::new()),
        make(vec![folder(a, Some(b)), folder(b, Some(a))], BTreeMap::new()),
        make(vec![folder(a, None), folder(a, None)], BTreeMap::new()),
        unknown_item,
    ] {
        assert!(matches!(vault.set_organiser(bad), Err(VaultError::InvalidContent)));
    }
    vault
        .set_organiser(make(vec![folder(a, None), folder(b, Some(a))], BTreeMap::from([(id, b)])))
        .unwrap();
}

#[test]
fn search_excludes_secrets() {
    let f = fixture();
    let mut vault = open(&f.path);
    let mut bank = summary("Örebro BANK");
    bank.username = "Robin".into();
    bank.urls = vec!["https://MyBank.test".into()];
    let mut hidden = secret("needle-value");
    hidden.notes = "needle-note".into();
    hidden.fields.push(field("needle-name", "x"));
    let id = vault.add(bank, hidden).unwrap();
    add(&mut vault, "Other");
    let mut organiser = vault.organiser().clone();
    organiser.tags.insert(id, vec!["Money".into()]);
    vault.set_organiser(organiser).unwrap();

    for query in ["bank", "örebro", "O\u{308}REBRO", "robin\u{20}", "mybank.TEST", "money"] {
        let found = vault.search(query);
        assert!(found.contains(&id), "{query}");
        // The other item's username also starts with "robin".
        assert_eq!(found.len(), if query.trim() == "robin" { 2 } else { 1 }, "{query}");
    }
    for query in ["needle", "needle-value", "needle-note", "needle-name", "A note"] {
        assert!(vault.search(query).is_empty(), "{query}");
    }
    assert_eq!(vault.search("").len(), 2);
}

#[test]
fn unknown_fields_kept() {
    let f = fixture();
    let mut vault = open(&f.path);
    let (mut s, mut x) = (summary("one"), secret("1"));
    s.extra = extra("from_the_future");
    x.extra = extra("also_new");
    x.fields[0].extra = extra("inside_a_field");
    let id = vault.add(s.clone(), x.clone()).unwrap();
    let mut organiser = vault.organiser().clone();
    organiser.extra = extra("organiser_too");
    vault.set_organiser(organiser.clone()).unwrap();
    vault.lock();

    let mut vault = open(&f.path);
    assert!(vault.list()[0].2.extra == s.extra);
    assert!(vault.reveal(id, None).unwrap() == x);
    assert!(*vault.organiser() == organiser);
    let mut edited: Summary = vault.list()[0].2.clone();
    edited.title = "renamed".into();
    let revealed = vault.reveal(id, None).unwrap();
    vault.update(id, 1, edited, revealed).unwrap();
    vault.lock();

    let vault = open(&f.path);
    assert!(vault.list()[0].2.extra == s.extra);
    assert!(vault.reveal(id, None).unwrap() == x);
}

#[test]
fn unreadable_content_is_refused_before_saving() {
    let f = fixture();
    let mut vault = open(&f.path);
    // Would be written twice under the same JSON name.
    let mut clash = summary("one");
    clash.extra = extra("title");
    assert!(matches!(vault.add(clash, secret("1")), Err(VaultError::InvalidContent)));
    let mut clash: Secret = secret("1");
    clash.extra = extra("schema");
    assert!(matches!(vault.add(summary("one"), clash), Err(VaultError::InvalidContent)));
    // Nested deeper than the JSON reader accepts.
    let mut deep = summary("one");
    let nested = (0..200).fold(json!(1), |inner, _| json!([inner]));
    deep.extra.insert("deep".into(), nested);
    assert!(matches!(vault.add(deep, secret("1")), Err(VaultError::InvalidContent)));
    assert!(vault.list().is_empty());
}

#[test]
fn damaged_item_is_not_skipped() {
    let f = fixture();
    let mut vault = open(&f.path);
    add(&mut vault, "fine");
    let id = add(&mut vault, "broken");
    // The manifest is correct, so only decryption can notice.
    vault.corrupt_for_test(id).unwrap();
    vault.lock();
    assert!(matches!(try_open(&f.path, PASSWORD), Err(VaultError::DamagedOrModified)));
}

#[test]
fn failed_save_keeps_the_old_state() {
    let f = fixture();
    let mut vault = open(&f.path);
    let id = add(&mut vault, "one");
    vault.fail_next_commit_for_test();
    assert!(vault.update(id, 1, summary("two"), secret("2")).is_err());
    assert_eq!(vault.list()[0].2.title, "one");
    assert_eq!(vault.generation(), 2);
    // The next save works, and matches the file.
    vault.update(id, 1, summary("two"), secret("2")).unwrap();
    vault.lock();
    assert_eq!(open(&f.path).list()[0].2.title, "two");
}
