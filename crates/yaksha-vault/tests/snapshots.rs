//! Rows, seals and rebuilding, which a history of the vault is made of.

mod common;

use std::collections::BTreeSet;
use std::path::PathBuf;

use common::{Fixture, PASSWORD, add, open, secret, summary};
use yaksha_vault::format::{
    Kind, RecordRow, decode_record, decode_slot, digest, encode_record, encode_slot, slot_digest,
};
use yaksha_vault::store::StoreError;
use yaksha_vault::{Organiser, Vault, VaultError, rebuild};

struct Open {
    vault: Vault,
    path: PathBuf,
    _closed: Fixture,
}

fn fixture() -> Open {
    let closed = common::fixture();
    Open { vault: open(&closed.path), path: closed.path.clone(), _closed: closed }
}

fn sha256(bytes: &[u8]) -> [u8; 32] {
    use sha2::Digest;
    sha2::Sha256::digest(bytes).into()
}

#[test]
fn encoded_rows_are_what_the_manifest_covers() {
    let mut f = fixture();
    let gone = add(&mut f.vault, "Gone");
    add(&mut f.vault, "Library");
    f.vault.trash(gone).unwrap();
    f.vault.delete_permanently(gone, PASSWORD).unwrap();
    let manifest = f.vault.manifest();
    for record in &manifest.records {
        let row = f.vault.encrypted(record.item_id, record.revision).unwrap();
        let bytes = encode_record(&row);
        assert_eq!(sha256(&bytes), record.sha256);
        assert_eq!(digest(&row), *record);
        assert_eq!(decode_record(&bytes), Some(row));
        assert_eq!(decode_record(&bytes[..bytes.len() - 1]), None);
        assert_eq!(decode_record(&[&bytes[..], &[0]].concat()), None);
    }
    for slot in &manifest.slots {
        let bytes = encode_slot(slot);
        assert_eq!(sha256(&bytes), slot_digest(slot));
        assert_eq!(decode_slot(&bytes).as_ref(), Some(slot));
        assert_eq!(decode_slot(&bytes[1..]), None);
    }
    assert!(f.vault.snapshot_keys().proves(&manifest.message(), &manifest.meta.manifest_tag));
}

#[test]
fn a_vault_is_rebuilt_from_its_rows() {
    let mut f = fixture();
    let id = add(&mut f.vault, "Library");
    f.vault.update(id, 1, summary("City library"), secret("new")).unwrap();
    let manifest = f.vault.manifest();
    let rows = |skip: usize| {
        let records = manifest.records.iter().skip(skip);
        records.map(|r| Ok::<_, StoreError>(f.vault.encrypted(r.item_id, r.revision).unwrap()))
    };
    let path = f.path.with_file_name("rebuilt.yaksha");
    rebuild(&path, &manifest.meta, &manifest.slots, rows(0)).unwrap();
    assert_eq!(f.vault.test_copy(&path).unwrap(), manifest.report);
    let rebuilt = open(&path);
    assert_eq!(rebuilt.history(id).unwrap().len(), 2);
    drop(rebuilt);

    let broken = f.path.with_file_name("broken.yaksha");
    rebuild(&broken, &manifest.meta, &manifest.slots, rows(1)).unwrap();
    assert!(matches!(f.vault.test_copy(&broken), Err(VaultError::DamagedOrModified)));
}

#[test]
fn seals_and_notes_belong_to_one_place_in_one_history() {
    let f = fixture();
    let keys = f.vault.snapshot_keys();
    let seal = keys.seal(&[1; 32]);
    assert!(keys.sealed(&[1; 32], &seal) && !keys.sealed(&[2; 32], &seal));
    assert_ne!(seal, keys.tag(&[1; 32]), "one key must not serve two purposes");

    let note = keys.seal_note(&[3; 16], 7, "before the move").unwrap();
    assert_eq!(keys.open_note(&[3; 16], 7, &note).unwrap().as_str(), "before the move");
    assert!(keys.open_note(&[3; 16], 8, &note).is_err());
    assert!(keys.open_note(&[4; 16], 7, &note).is_err());

    let other = fixture();
    assert!(!other.vault.snapshot_keys().sealed(&[1; 32], &seal));
}

#[test]
fn an_older_version_comes_back_from_its_row() {
    let mut f = fixture();
    let id = add(&mut f.vault, "Library");
    let old = f.vault.encrypted(*id.as_bytes(), 1).unwrap();
    f.vault.update(id, 1, summary("City library"), secret("new")).unwrap();

    assert_eq!(f.vault.bring_back(&old).unwrap(), id);
    assert!(f.vault.list()[0].2.title == "Library" && f.vault.list()[0].1 == 3);
    f.vault.trash(id).unwrap();
    assert_eq!(f.vault.bring_back(&old).unwrap(), id);
    assert!(f.vault.list_trash().is_empty());

    f.vault.trash(id).unwrap();
    f.vault.delete_permanently(id, PASSWORD).unwrap();
    let new = f.vault.bring_back(&old).unwrap();
    assert!(new != id && f.vault.list()[0].2.title == "Library");

    let organiser = f.vault.manifest().records.into_iter().find_map(|r| {
        Some(f.vault.encrypted(r.item_id, r.revision).unwrap())
            .filter(|row| row.id.kind == Kind::Organiser)
    });
    assert!(f.vault.bring_back(&organiser.unwrap()).is_err());
    let mut other = fixture();
    assert!(other.vault.bring_back(&old).is_err(), "a row of another vault");
}

fn organiser_id(row: &RecordRow) -> [u8; 16] {
    row.id.item_id
}

#[test]
fn records_are_relocked_and_organisers_forget() {
    let mut f = fixture();
    let id = add(&mut f.vault, "Library");
    let mut organiser = Organiser::default();
    organiser.favourites.insert(id);
    organiser.tags.insert(id, vec!["city".into()]);
    f.vault.set_organiser(organiser).unwrap();
    let old = f.vault.snapshot_keys();
    let rows = |vault: &Vault| -> Vec<_> {
        let records = vault.manifest().records;
        records.iter().map(|r| vault.encrypted(r.item_id, r.revision).unwrap()).collect()
    };
    let row = rows(&f.vault).into_iter().rfind(|r| r.id.kind == Kind::Organiser).unwrap();
    let items = BTreeSet::from([id]);
    let without = old.without(&row, &items).unwrap().unwrap();
    assert_eq!(without.id, row.id);
    assert!(old.organiser(&without).unwrap().favourites.is_empty());
    assert!(old.without(&without, &items).unwrap().is_none());

    let item = f.vault.encrypted(*id.as_bytes(), 1).unwrap();
    let kdf = common::KDF;
    let gone = f.vault.encrypted(organiser_id(&row), 1).unwrap();
    let mut replacement =
        f.vault.prepare_full_replacement(PASSWORD, "another made up phrase", kdf).unwrap();
    let (_, new) = f.vault.keys_around(&mut replacement).unwrap();
    let relocked = old.relocked(&item, &new).unwrap();
    assert!(old.summary(&relocked).is_err());
    assert!(new.summary(&relocked).unwrap().title == "Library");
    assert!(new.organiser(&old.relocked(&gone, &new).unwrap()).is_ok());
    assert!(relocked.body.as_ref().unwrap().secret == item.body.unwrap().secret);
    let typed = replacement.recovery_display().to_string();
    f.vault.commit_replacement(replacement, &typed).unwrap();
    assert!(f.vault.encrypted(*id.as_bytes(), 1).unwrap() == relocked, "one row in both");
}
