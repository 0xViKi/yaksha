//! Snapshots of real vaults. Every password here is invented.
#![cfg(feature = "test-hooks")]

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::PathBuf;

use tempfile::TempDir;
use yaksha_crypto::KdfParams;
use yaksha_history::{History, HistoryError, Kind, Relation, Rewrite};
use yaksha_vault::{Field, ItemId, NewVault, Organiser, Secret, Summary, Vault};
use zeroize::Zeroizing;

const PASSWORD: &str = "made up words for tests";
const KDF: KdfParams = KdfParams { memory_kib: 65_536, passes: 3, lanes: 4 };
const ID: [u8; 16] = [7; 16];

struct Home {
    vault: Vault,
    password: String,
    recovery: String,
    /// Last, so that the vault is closed before its file goes. Another test's new file could
    /// otherwise get the same file number, and would then count as the open vault.
    folder: TempDir,
}

impl Home {
    fn new() -> Self {
        let folder = tempfile::tempdir().unwrap();
        let new = NewVault::prepare(PASSWORD, KDF).unwrap();
        let recovery = new.recovery_display().to_string();
        let vault = new.confirm(&recovery, &folder.path().join("home.yaksha")).unwrap();
        Self { vault, password: PASSWORD.into(), recovery, folder }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.folder.path().join(name)
    }

    fn history(&self, name: &str) -> History {
        History::create(&self.path(name), self.vault.id(), &ID).unwrap()
    }

    fn add(&mut self, title: &str) -> ItemId {
        self.vault.add(summary(title), secret(title)).unwrap()
    }

    fn snap(&self, history: &mut History) -> u64 {
        let made = history.newest().map_or(1000, |s| s.made + 60);
        history.append(&self.vault, made, Kind::Automatic, None).unwrap()
    }

    /// Everything in a snapshot, read from a rebuilt file with the recovery key.
    fn content(&self, history: &History, sequence: u64) -> Vec<Entry> {
        let path = self.path("rebuilt.yaksha");
        let _ = fs::remove_file(&path);
        history.rebuild(sequence, &path).unwrap();
        content(&Vault::open_with_recovery_key_for_test(&path, &self.recovery).unwrap())
    }

    fn relock(&mut self, history: &History, path: &str, password: &str) -> History {
        let mut new = self.vault.prepare_full_replacement(&self.password, password, KDF).unwrap();
        let (old_keys, new_keys) = self.vault.keys_around(&mut new).unwrap();
        let change =
            Rewrite { keys: &old_keys, new_keys: Some(&new_keys), forget: &BTreeSet::new() };
        let next = history.rewrite(&self.path(path), &change).unwrap();
        self.recovery = new.recovery_display().to_string();
        self.vault.commit_replacement(new, &self.recovery).unwrap();
        self.password = password.into();
        next
    }
}

/// An item with the secrets of all its versions, and whether the folders mention it.
type Entry = (ItemId, String, Vec<String>, bool);

fn content(vault: &Vault) -> Vec<Entry> {
    let mut all: Vec<Entry> = [vault.list(), vault.list_trash()]
        .concat()
        .into_iter()
        .map(|(id, _, summary)| {
            let versions = vault.history(id).unwrap().into_iter().map(|(revision, _)| {
                vault.reveal(id, Some(revision)).unwrap().fields[0].value.to_string()
            });
            let favourite = vault.organiser().favourites.contains(&id);
            (id, summary.title.clone(), versions.collect(), favourite)
        })
        .collect();
    all.sort();
    all
}

fn summary(title: &str) -> Summary {
    Summary {
        title: title.into(),
        username: "robin".into(),
        urls: vec![],
        item_type: "login".into(),
        created: 1,
        modified: 1,
        trashed: None,
        extra: Default::default(),
    }
}

fn secret(value: &str) -> Secret {
    let field = Field {
        name: "password".into(),
        value: Zeroizing::new(value.into()),
        concealed: true,
        extra: Default::default(),
    };
    Secret { fields: vec![field], notes: String::new(), extra: Default::default() }
}

#[test]
fn a_snapshot_stores_only_what_changed() {
    let mut home = Home::new();
    for i in 0..40 {
        home.add(&format!("Item {i}"));
    }
    let mut history = home.history("h");
    home.snap(&mut history);
    let size = || fs::metadata(home.path("h")).unwrap().len();
    let first = size();
    for _ in 0..20 {
        home.snap(&mut history);
    }
    assert!(size() < first + first / 2, "{first} to {}", size());

    let id = home.add("Library");
    home.snap(&mut history);
    home.vault.change_password(PASSWORD, "another made up phrase", KDF).unwrap();
    home.snap(&mut history);
    let differences = history.differences().unwrap();
    assert_eq!(differences[&1].items.len(), 41, "the items, and the folders and tags");
    assert!(differences[&2].items.is_empty() && !differences[&2].locks);
    assert_eq!(differences[&22].items, BTreeSet::from([*id.as_bytes()]));
    assert!(differences[&23].locks && differences[&23].items.is_empty());

    drop(history);
    let history = History::open(&home.path("h")).unwrap();
    assert_eq!(history.check(Some(&home.vault.snapshot_keys())).unwrap().snapshots, 23);
    // Old snapshots keep the password of their time.
    let old = home.path("old.yaksha");
    history.rebuild(22, &old).unwrap();
    let seen = NoSeen;
    assert!(Vault::open(&old, PASSWORD, &seen).is_ok());
}

struct NoSeen;
impl yaksha_vault::SeenGenerations for NoSeen {
    fn highest(&self, _: &[u8; 16]) -> Option<u64> {
        None
    }
    fn record(&self, _: &[u8; 16], _: u64) {}
}

#[test]
fn notes_open_only_with_the_keys() {
    let home = Home::new();
    let mut history = home.history("h");
    history.append(&home.vault, 5, Kind::Manual, Some("before the move")).unwrap();
    history.append(&home.vault, 6, Kind::Manual, Some("")).unwrap();
    let keys = home.vault.snapshot_keys();
    let note = history.snapshots()[0].note.as_ref().unwrap();
    assert_eq!(keys.open_note(&ID, 1, note).unwrap().as_str(), "before the move");
    assert!(history.snapshots()[1].note.is_none());

    let other = Home::new();
    let result = history.append(&other.vault, 7, Kind::Manual, None);
    assert_eq!(result.unwrap_err(), HistoryError::OtherKeys);
    let check = history.check(Some(&other.vault.snapshot_keys()));
    assert_eq!(check.unwrap_err(), HistoryError::OtherKeys);
}

/// A small generator, so that a failure can be repeated from its seed.
struct Random(u64);
impl Random {
    fn below(&mut self, limit: usize) -> usize {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963);
        (self.0 >> 33) as usize % limit
    }
}

/// Random work on a vault. After each part, every snapshot that is left must hold exactly what
/// the vault held at that time, here and in a second place that is often away.
#[test]
fn every_snapshot_stays_what_it_was() {
    std::thread::scope(|threads| {
        for seed in 1..=6 {
            threads.spawn(move || random_work(seed));
        }
    });
}

fn random_work(seed: u64) {
    let mut random = Random(seed);
    let mut home = Home::new();
    let mut history = home.history("h1");
    let mut place = home.history("p1");
    let mut expected: BTreeMap<u64, Vec<Entry>> = BTreeMap::new();
    let (mut edition, mut names) = (1, 0);
    for round in 0..60 {
        let live: Vec<ItemId> = home.vault.list().iter().map(|(id, ..)| *id).collect();
        let trash: Vec<ItemId> = home.vault.list_trash().iter().map(|(id, ..)| *id).collect();
        names += 1;
        let name = format!("seed {seed} name {names}");
        match random.below(12) {
            0..=3 => drop(home.add(&name)),
            4 | 5 if !live.is_empty() => {
                let id = live[random.below(live.len())];
                let revision = home.vault.list().iter().find(|(i, ..)| *i == id).unwrap().1;
                home.vault.update(id, revision, summary(&name), secret(&name)).unwrap();
            }
            6 if !live.is_empty() => home.vault.trash(live[random.below(live.len())]).unwrap(),
            7 if !live.is_empty() => {
                let mut organiser = Organiser::default();
                organiser.favourites =
                    live.iter().copied().filter(|_| random.below(2) == 0).collect();
                home.vault.set_organiser(organiser).unwrap();
            }
            8 | 9 if !trash.is_empty() => {
                let id = trash[random.below(trash.len())];
                home.vault.delete_permanently(id, &home.password).unwrap();
                if random.below(2) == 0 {
                    let keys = home.vault.snapshot_keys();
                    let change =
                        Rewrite { keys: &keys, new_keys: None, forget: &BTreeSet::from([id]) };
                    edition += 1;
                    history = history.rewrite(&home.path(&format!("h{edition}")), &change).unwrap();
                    expected.values_mut().for_each(|entries| entries.retain(|e| e.0 != id));
                }
            }
            10 if random.below(3) == 0 => {
                edition += 1;
                history =
                    home.relock(&history, &format!("h{edition}"), &format!("{name} password"));
            }
            11 => {
                let gone: BTreeSet<u64> =
                    expected.keys().copied().filter(|_| random.below(4) == 0).collect();
                history.thin(&gone).unwrap();
                let newest = history.newest().map_or(0, |s| s.sequence);
                expected.retain(|sequence, _| !gone.contains(sequence) || *sequence == newest);
            }
            _ => {}
        }
        if random.below(2) == 0 {
            let sequence = home.snap(&mut history);
            expected.insert(sequence, content(&home.vault));
        }
        if random.below(5) == 0 {
            if history.relation(&place) == Relation::OlderEdition {
                drop(place);
                let path = home.path(&format!("copy {round}"));
                history.copy_to(&path).unwrap();
                place = History::open(&path).unwrap();
            }
            place.pull(&history).unwrap();
            assert_eq!(history.relation(&place), Relation::Same);
            assert_eq!(place.check(None).unwrap(), history.check(None).unwrap());
        }
    }
    let keys = home.vault.snapshot_keys();
    assert_eq!(history.check(Some(&keys)).unwrap().snapshots, expected.len());
    for (sequence, entries) in &expected {
        assert_eq!(&home.content(&history, *sequence), entries, "seed {seed} snapshot {sequence}");
        let snapshot = &history.snapshots()[*sequence as usize - 1];
        assert_eq!(snapshot.items as usize, entries.len());
    }
}

#[test]
fn places_are_compared_before_they_are_touched() {
    let mut home = Home::new();
    let (mut a, mut b) = (home.history("a"), home.history("b"));
    assert_eq!(a.relation(&b), Relation::Same);
    home.snap(&mut a);
    home.add("Library");
    home.snap(&mut a);
    assert_eq!((a.relation(&b), b.relation(&a)), (Relation::Behind, Relation::Ahead));
    assert_eq!(a.pull(&b).unwrap_err(), HistoryError::OutOfStep);
    b.pull(&a).unwrap();
    b.pull(&a).unwrap();
    home.snap(&mut a);
    b.append(&home.vault, 99_999, Kind::Automatic, None).unwrap();
    assert_eq!(a.relation(&b), Relation::Diverged);
    assert_eq!(b.pull(&a).unwrap_err(), HistoryError::OutOfStep);

    let other = History::create(&home.path("c"), home.vault.id(), &[8; 16]).unwrap();
    assert_eq!(a.relation(&other), Relation::Unrelated);
    let keys = home.vault.snapshot_keys();
    let change = Rewrite { keys: &keys, new_keys: None, forget: &BTreeSet::new() };
    let next = a.rewrite(&home.path("d"), &change).unwrap();
    assert_eq!(a.relation(&next), Relation::NewerEdition);
    assert_eq!(next.relation(&a), Relation::OlderEdition);
}

#[test]
fn a_full_disk_changes_nothing() {
    let mut home = Home::new();
    let (mut a, mut b) = (home.history("a"), home.history("b"));
    home.snap(&mut a);
    b.pull(&a).unwrap();
    home.add("Library");
    a.fail_next_commit();
    assert!(a.append(&home.vault, 5, Kind::Automatic, None).is_err());
    assert_eq!(a.snapshots().len(), 1);
    home.snap(&mut a);
    a.fail_next_commit();
    assert!(a.thin(&BTreeSet::from([1])).is_err());
    b.fail_next_commit();
    assert!(b.pull(&a).is_err());
    assert_eq!(a.relation(&b), Relation::Behind);
    b.pull(&a).unwrap();
    for history in [a, b] {
        assert_eq!(history.check(Some(&home.vault.snapshot_keys())).unwrap().snapshots, 2);
    }
}

#[test]
fn a_forgotten_item_is_in_no_byte_of_the_file() {
    let mut home = Home::new();
    let id = home.add("Secret plan");
    let mut history = home.history("h");
    home.snap(&mut history);
    let row = home.vault.encrypted(*id.as_bytes(), 1).unwrap().body.unwrap();
    home.vault.trash(id).unwrap();
    home.vault.delete_permanently(id, PASSWORD).unwrap();
    home.snap(&mut history);
    let keys = home.vault.snapshot_keys();
    let change = Rewrite { keys: &keys, new_keys: None, forget: &BTreeSet::from([id]) };
    drop(history.rewrite(&home.path("next"), &change).unwrap());
    drop(history);
    let holds = |name: &str| {
        let bytes = fs::read(home.path(name)).unwrap();
        bytes.windows(64).any(|part| part == &row.secret.ciphertext[..64])
    };
    assert!(holds("h") && !holds("next"));
    let next = History::open(&home.path("next")).unwrap();
    assert_eq!(next.edition(), 2);
    assert_eq!((next.snapshots()[0].items, next.snapshots()[1].items), (0, 0));
}

/// Changes bytes all over the file. Each change must be found, or leave everything as it was.
#[test]
fn every_changed_byte_is_found_or_harmless() {
    let mut home = Home::new();
    for name in ["Library", "Museum", "Zoo"] {
        home.add(name);
    }
    let mut history = home.history("h");
    home.snap(&mut history);
    home.add("Park");
    history.append(&home.vault, 2000, Kind::Manual, Some("a note")).unwrap();
    history.append(&home.vault, 3000, Kind::Automatic, None).unwrap();
    history.thin(&BTreeSet::from([1])).unwrap();
    let keys = home.vault.snapshot_keys();
    let truth = |history: &History| {
        let spans = (2..=3).map(|s| history.current(s).unwrap()).collect::<Vec<_>>();
        let mut snapshots = history.snapshots().to_vec();
        // Marking a stub or a snapshot as thinned is like removing it, which nothing can prevent.
        snapshots.iter_mut().for_each(|s| s.thinned = false);
        (snapshots, spans)
    };
    let original = truth(&history);
    drop(history);
    let bytes = fs::read(home.path("h")).unwrap();
    let path = home.path("changed");
    let found = RefCell::new(0);
    // A prime step visits every kind of place.
    for at in (0..bytes.len()).step_by(37) {
        let mut changed = bytes.clone();
        changed[at] ^= 1 << (at % 8);
        fs::write(&path, &changed).unwrap();
        let _ = fs::remove_file(home.path("changed-journal"));
        let Ok(history) = History::open(&path) else {
            *found.borrow_mut() += 1;
            continue;
        };
        match history.check(Some(&keys)) {
            Err(_) => *found.borrow_mut() += 1,
            Ok(_) if history.snapshots().iter().filter(|s| s.thinned).count() == 1 => {
                assert!(truth(&history) == original, "byte {at} changed something unseen");
            }
            Ok(_) => {}
        }
    }
    assert!(*found.borrow() > 100);
}

#[test]
fn other_files_are_refused() {
    let home = Home::new();
    let history = home.history("h");
    assert!(History::open(&home.path("h")).is_err(), "it is in use");
    drop(history);
    let copy = home.path("copy.yaksha");
    home.vault.copy_to(&copy).unwrap();
    assert!(History::open(&copy).is_err(), "a vault is not a history");
    assert!(Vault::open_with_recovery_key_for_test(&home.path("h"), &home.recovery).is_err());
    fs::write(home.path("empty"), b"").unwrap();
    assert!(History::open(&home.path("empty")).is_err());
    assert!(History::create(&home.path("h"), &[1; 16], &ID).is_err(), "nothing is replaced");
}
