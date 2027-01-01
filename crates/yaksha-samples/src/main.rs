//! Writes the sample vaults: `cargo run -p yaksha-samples -- FOLDER`.
//!
//! All content is invented. The files differ on every run, because keys and IDs are random.
#![forbid(unsafe_code)]

use std::error::Error;
use std::path::{Path, PathBuf};
use std::{env, fs};

use serde_json::{Map, Value, json};
use yaksha_crypto::KdfParams;
use yaksha_samples::describe;
use yaksha_vault::{Field, Folder, FolderId, ItemId, NewVault, Secret, Summary, Vault};
use zeroize::Zeroizing;

type Result<T> = std::result::Result<T, Box<dyn Error>>;

const SMALL: KdfParams = KdfParams { memory_kib: 65_536, passes: 3, lanes: 4 };
const LARGER: KdfParams = KdfParams { memory_kib: 131_072, passes: 4, lanes: 5 };
const TIME: i64 = 1_798_761_600; // 1 January 2027, 00:00 UTC

fn main() -> Result<()> {
    let folder: PathBuf = env::args_os().nth(1).ok_or("usage: yaksha-samples FOLDER")?.into();
    fs::create_dir_all(&folder)?;
    let expected = json!({
        "basic.yaksha": basic(&folder.join("basic.yaksha"))?,
        "history.yaksha": history(&folder.join("history.yaksha"))?,
        "replaced.yaksha": replaced(&folder.join("replaced.yaksha"))?,
    });
    fs::write(folder.join("expected.json"), format!("{expected:#}\n"))?;
    Ok(())
}

fn create(path: &Path, password: &str, kdf: KdfParams) -> Result<(Vault, String)> {
    let new = NewVault::prepare(password, kdf)?;
    let recovery = new.recovery_display();
    Ok((new.confirm(&recovery, path)?, recovery.to_string()))
}

fn expected(path: &Path, password: &str, recovery: &str) -> Result<Value> {
    Ok(json!({
        "password": password,
        "recovery_key": recovery,
        "content": describe(path, password)?,
    }))
}

fn add(
    vault: &mut Vault,
    item_type: &str,
    title: &str,
    username: &str,
    urls: &[&str],
    fields: &[(&str, &str, bool)],
    notes: &str,
) -> Result<ItemId> {
    let (summary, secret) = item(item_type, title, username, urls, fields, notes);
    Ok(vault.add(summary, secret)?)
}

fn item(
    item_type: &str,
    title: &str,
    username: &str,
    urls: &[&str],
    fields: &[(&str, &str, bool)],
    notes: &str,
) -> (Summary, Secret) {
    let summary = Summary {
        title: title.into(),
        username: username.into(),
        urls: urls.iter().map(|u| (*u).into()).collect(),
        item_type: item_type.into(),
        created: TIME,
        modified: TIME,
        trashed: None,
        extra: Map::new(),
    };
    let fields = fields
        .iter()
        .map(|(name, value, concealed)| Field {
            name: (*name).into(),
            value: Zeroizing::new((*value).into()),
            concealed: *concealed,
            extra: Map::new(),
        })
        .collect();
    (summary, Secret { fields, notes: notes.into(), extra: Map::new() })
}

/// One item of each type, filed in folders, with text that is easy to get wrong.
fn basic(path: &Path) -> Result<Value> {
    // The accent is typed as a separate character, so a reader must convert to NFC.
    let password = "test data cafe\u{301} 1";
    let (mut vault, recovery) = create(path, password, SMALL)?;
    let login = add(
        &mut vault,
        "login",
        "Test data: Example shop 🛒",
        "robin@example.test",
        &["https://shop.example.test/login", "https://example.test"],
        &[("password", "pässwörd \"quoted\" \\ 🔑", true)],
        "Line one\nLine two\ttabbed",
    )?;
    let note =
        add(&mut vault, "note", "Test data: note", "", &[], &[], &"Long note. ".repeat(500))?;
    add(
        &mut vault,
        "api_key",
        "Test data: API key",
        "ci-robot",
        &["https://api.example.test"],
        &[("key", "not-a-real-key-0001", true), ("scope", "read", false)],
        "",
    )?;
    let custom = add(&mut vault, "custom", "", "", &[], &[("Colour", "violet", false)], "")?;
    // A field from a future version, which readers must keep.
    let mut summary = vault.list().into_iter().find(|(id, ..)| *id == custom).unwrap().2.clone();
    summary.extra.insert("future_field".into(), json!({"kept": [1, true, null]}));
    let secret = vault.reveal(custom, None)?;
    vault.update(custom, 1, summary, secret)?;

    let mut organiser = vault.organiser().clone();
    let (home, shops) = (FolderId::generate()?, FolderId::generate()?);
    for (id, name, parent) in [(home, "Home", None), (shops, "Shops", Some(home))] {
        organiser.folders.push(Folder { id, name: name.into(), parent, extra: Map::new() });
    }
    organiser.placement.insert(login, shops);
    organiser.tags.insert(note, vec!["test".into(), "données".into()]);
    organiser.favourites.insert(login);
    vault.set_organiser(organiser)?;
    vault.lock();
    expected(path, password, &recovery)
}

/// An item with four revisions, one in Trash and one permanently deleted.
fn history(path: &Path) -> Result<Value> {
    let password = "test data: paper moth 2";
    let (mut vault, recovery) = create(path, password, LARGER)?;
    let version = |n: u64| {
        let secret = format!("old-password-{n}");
        let (mut summary, secret) = item(
            "login",
            &format!("Test data: v{n}"),
            "sam",
            &[],
            &[("password", &secret, true)],
            "",
        );
        summary.modified += n as i64;
        (summary, secret)
    };
    let (summary, secret) = version(1);
    let edited = vault.add(summary, secret)?;
    for n in 2..=3 {
        let (summary, secret) = version(n);
        vault.update(edited, n - 1, summary, secret)?;
    }
    vault.restore_revision(edited, 1)?;
    let trashed = add(&mut vault, "note", "Test data: in Trash", "", &[], &[], "Still readable")?;
    vault.trash(trashed)?;
    let deleted = add(&mut vault, "note", "Test data: deleted", "", &[], &[], "Gone")?;
    vault.trash(deleted)?;
    vault.delete_permanently(deleted, password)?;
    vault.lock();
    expected(path, password, &recovery)
}

/// A vault that has been through the full replacement for an exposed password.
fn replaced(path: &Path) -> Result<Value> {
    let (old, password) = ("test data: exposed 3", "test data: glass otter 3");
    let (mut vault, old_recovery) = create(path, old, SMALL)?;
    let fields = [("password", "survives-the-change", true)];
    let id = add(&mut vault, "login", "Test data: kept", "kim", &[], &fields, "")?;
    let (summary, secret) = item("login", "Test data: kept, edited", "kim", &[], &fields, "");
    vault.update(id, 1, summary, secret)?;
    let replacement = vault.prepare_full_replacement(old, password, SMALL)?;
    let recovery = replacement.recovery_display();
    vault.commit_replacement(replacement, &recovery)?;
    vault.lock();
    let mut expected = expected(path, password, &recovery)?;
    expected["old_password"] = old.into();
    expected["old_recovery_key"] = old_recovery.into();
    Ok(expected)
}
