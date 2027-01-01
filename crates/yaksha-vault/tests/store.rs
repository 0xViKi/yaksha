use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use rusqlite::Connection;
use tempfile::TempDir;
use yaksha_crypto::{KdfParams, Sealed};
use yaksha_vault::format::*;
use yaksha_vault::store::{Change, Meta, Store, StoreError};

fn sealed(byte: u8, length: usize) -> Sealed {
    Sealed { nonce: [byte; 24], ciphertext: vec![byte; length] }
}

fn slots(byte: u8) -> [SlotRow; 2] {
    let slot = |slot_type, kdf, salt| SlotRow {
        slot_type,
        kdf,
        salt,
        check_value: [byte; 32],
        wrapped: sealed(byte, 48),
    };
    [
        slot(SlotType::Password, KdfParams { memory_kib: 65_536, passes: 3, lanes: 4 }, [byte; 16]),
        slot(SlotType::Recovery, KdfParams { memory_kib: 0, passes: 0, lanes: 0 }, [0; 16]),
    ]
}

fn meta(generation: u64) -> Meta {
    Meta { vault_id: [1; 16], generation, manifest_tag: [generation as u8; 32] }
}

fn record(item: u8, revision: u64) -> RecordRow {
    RecordRow {
        id: RecordId { item_id: [item; 16], revision, kind: Kind::Item, state: State::Live },
        body: Some(RecordBody {
            key: sealed(item, 48),
            summary: sealed(item, 272),
            secret: sealed(item, 528),
        }),
    }
}

fn deleted(item: u8, revision: u64) -> RecordRow {
    let mut row = record(item, revision);
    row.id.state = State::Deleted;
    row.body = None;
    row
}

struct Fixture {
    _folder: TempDir,
    path: PathBuf,
}

/// A store at generation 2 with three records.
fn fixture() -> Fixture {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("test.yaksha");
    let mut store = Store::create(&path, &meta(1), &slots(9), [Ok(record(1, 1))]).unwrap();
    let put = vec![record(2, 1), deleted(3, 7)];
    store.commit(&Change { put, ..Change::to(meta(2)) }).unwrap();
    Fixture { _folder: folder, path }
}

fn rows(store: &Store) -> Vec<RecordRow> {
    let mut all = Vec::new();
    store
        .for_each_record(|row| {
            all.push(row);
            Ok(())
        })
        .unwrap();
    all.sort_by_key(|r| (r.id.item_id, r.id.revision));
    all
}

fn open_error(path: &std::path::Path) -> StoreError {
    Store::open(path).err().expect("the file should be refused")
}

#[test]
fn round_trip() {
    let f = fixture();
    let store = Store::open(&f.path).unwrap();
    assert_eq!(store.meta().unwrap(), meta(2));
    assert_eq!(store.slots().unwrap(), slots(9));
    assert_eq!(rows(&store), [record(1, 1), record(2, 1), deleted(3, 7)]);
    assert_eq!(store.record(&[2; 16], 1).unwrap(), record(2, 1));
    drop(store);

    let raw = Connection::open(&f.path).unwrap();
    let pragma = |name| raw.pragma_query_value(None, name, |r| r.get::<_, i64>(0)).unwrap();
    assert_eq!(pragma("application_id"), 0x594B_5348);
    assert_eq!(pragma("user_version"), 1);
}

#[test]
fn commit_replaces_slots_keys_and_rows() {
    let f = fixture();
    let mut store = Store::open(&f.path).unwrap();
    let change = Change {
        slots: Some(slots(8)),
        put: vec![record(2, 2)],
        remove: vec![([2; 16], 1)],
        rewrap: vec![([1; 16], 1, sealed(7, 48))],
        ..Change::to(meta(3))
    };
    store.commit(&change).unwrap();
    drop(store);

    let store = Store::open(&f.path).unwrap();
    let mut rewrapped = record(1, 1);
    rewrapped.body.as_mut().unwrap().key = sealed(7, 48);
    assert_eq!(store.meta().unwrap(), meta(3));
    assert_eq!(store.slots().unwrap(), slots(8));
    assert_eq!(rows(&store), [rewrapped, record(2, 2), deleted(3, 7)]);
}

#[test]
fn never_overwrites() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("mine.yaksha");
    fs::write(&path, b"something else").unwrap();
    let result = Store::create(&path, &meta(1), &slots(9), [Ok(record(1, 1))]);
    assert!(matches!(result, Err(StoreError::AlreadyExists)));
    assert_eq!(fs::read(&path).unwrap(), b"something else");

    let f = fixture();
    let store = Store::open(&f.path).unwrap();
    assert!(matches!(store.copy_to(&path), Err(StoreError::AlreadyExists)));
    assert_eq!(fs::read(&path).unwrap(), b"something else");
}

#[test]
fn second_open_is_in_use() {
    let f = fixture();
    let first = Store::open(&f.path).unwrap();
    let before = fs::read(&f.path).unwrap();
    let started = Instant::now();
    assert!(matches!(open_error(&f.path), StoreError::InUse));
    assert!(matches!(Store::open_read_only(&f.path), Err(StoreError::InUse)));
    assert!(started.elapsed() < Duration::from_secs(4), "two attempts of at most 2 seconds");
    drop(first);
    assert_eq!(fs::read(&f.path).unwrap(), before);
    Store::open(&f.path).unwrap();
}

#[test]
fn opening_changes_nothing() {
    let f = fixture();
    let before = fs::read(&f.path).unwrap();
    drop(Store::open(&f.path).unwrap());
    drop(Store::open_read_only(&f.path).unwrap());
    assert_eq!(fs::read(&f.path).unwrap(), before);
}

#[test]
fn newer_version_refused() {
    let f = fixture();
    Connection::open(&f.path).unwrap().pragma_update(None, "user_version", 2).unwrap();
    assert!(matches!(open_error(&f.path), StoreError::NewerVersion));
}

#[test]
fn other_files_refused() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("x.yaksha");
    assert!(matches!(open_error(&path), StoreError::NotFound));
    for content in [&b""[..], b"hello", &[0; 4096]] {
        fs::write(&path, content).unwrap();
        assert!(matches!(open_error(&path), StoreError::NotAVault));
        assert_eq!(fs::read(&path).unwrap(), content);
    }
    fs::remove_file(&path).unwrap();
    Connection::open(&path).unwrap().execute_batch("CREATE TABLE t(a)").unwrap();
    assert!(matches!(open_error(&path), StoreError::NotAVault));
}

#[test]
fn bad_shape_refused() {
    let cases = [
        // Wrong column type.
        "UPDATE meta SET vault_id = '0123456789abcdef'",
        "UPDATE records SET revision = 'x' WHERE item_id = zeroblob(16) OR 1 = rowid",
        "UPDATE records SET summary_ct = CAST(summary_ct AS TEXT) WHERE rowid = 1",
        "UPDATE slots SET lanes = 4.5 WHERE slot_type = 1",
        // Wrong length or value.
        "UPDATE meta SET manifest_tag = zeroblob(31)",
        "UPDATE meta SET format_version = 2",
        "UPDATE meta SET generation = 0",
        "UPDATE meta SET generation = -1",
        "UPDATE slots SET salt = zeroblob(17) WHERE slot_type = 1",
        "UPDATE slots SET wrapped_vault_key = zeroblob(49) WHERE slot_type = 2",
        "UPDATE slots SET memory_kib = 4294967296 WHERE slot_type = 1",
        "UPDATE slots SET passes = 1 WHERE slot_type = 2",
        "UPDATE slots SET salt = randomblob(16) WHERE slot_type = 2",
        "UPDATE slots SET slot_type = 3 WHERE slot_type = 2",
        "UPDATE records SET revision = 0 WHERE rowid = 1",
        "UPDATE records SET kind = 3 WHERE rowid = 1",
        "UPDATE records SET state = 3 WHERE rowid = 1",
        "UPDATE records SET state = 2 WHERE rowid = 1",
        "UPDATE records SET state = 0 WHERE state = 2",
        "UPDATE records SET key_nonce = zeroblob(23) WHERE rowid = 1",
        "UPDATE records SET summary_ct = zeroblob(271) WHERE rowid = 1",
        "UPDATE records SET secret_ct = zeroblob(1048849) WHERE rowid = 1",
        "UPDATE records SET secret_ct = zeroblob(1049104) WHERE rowid = 1",
        "UPDATE records SET secret_ct = zeroblob(50000000) WHERE rowid = 1",
        // Wrong tables and rows.
        "DROP TABLE slots",
        "ALTER TABLE records ADD COLUMN extra",
        "CREATE TABLE extra(a)",
        "CREATE INDEX extra ON records(state)",
        "CREATE TRIGGER t AFTER INSERT ON records BEGIN DELETE FROM records; END",
        "CREATE VIEW v AS SELECT * FROM records",
        "INSERT INTO slots SELECT 3, memory_kib, passes, lanes, salt, check_value, nonce, wrapped_vault_key FROM slots WHERE slot_type = 1",
        "DELETE FROM slots WHERE slot_type = 2",
        "INSERT INTO meta SELECT * FROM meta",
        "DELETE FROM meta",
        "PRAGMA journal_mode = WAL",
    ];
    for sql in cases {
        let f = fixture();
        {
            let raw = Connection::open(&f.path).unwrap();
            raw.execute_batch(sql).unwrap_or_else(|e| panic!("{sql}: {e}"));
        }
        let error = open_error(&f.path);
        assert!(matches!(error, StoreError::Malformed), "{sql}: {error:?}");
    }
}

#[test]
fn truncated_file_refused() {
    let f = fixture();
    let bytes = fs::read(&f.path).unwrap();
    fs::write(&f.path, &bytes[..bytes.len() - 4096]).unwrap();
    assert!(matches!(open_error(&f.path), StoreError::Malformed));
}

#[test]
fn failed_commit_changes_nothing() {
    let bad = [
        Change {
            slots: Some(slots(8)),
            put: vec![record(4, 1), record(1, 1)],
            remove: vec![([2; 16], 1)],
            ..Change::to(meta(3))
        },
        Change { remove: vec![([2; 16], 1), ([2; 16], 5)], ..Change::to(meta(3)) },
        Change { rewrap: vec![([2; 16], 5, sealed(7, 48))], ..Change::to(meta(3)) },
        Change { put: vec![record(4, 1)], ..Change::to(meta(4)) },
        Change { put: vec![record(4, u64::MAX)], ..Change::to(meta(3)) },
    ];
    for change in bad {
        let f = fixture();
        let mut store = Store::open(&f.path).unwrap();
        assert!(store.commit(&change).is_err());
        let unchanged = |store: &Store| {
            assert_eq!(store.meta().unwrap(), meta(2));
            assert_eq!(store.slots().unwrap(), slots(9));
            assert_eq!(rows(store), [record(1, 1), record(2, 1), deleted(3, 7)]);
        };
        unchanged(&store);
        drop(store);
        unchanged(&Store::open(&f.path).unwrap());
    }
}

#[test]
fn copy_matches() {
    let f = fixture();
    let copy = f.path.with_file_name("copy.yaksha");
    let store = Store::open(&f.path).unwrap();
    store.copy_to(&copy).unwrap();
    let copied = Store::open(&copy).unwrap();
    assert_eq!(copied.meta().unwrap(), store.meta().unwrap());
    assert_eq!(copied.slots().unwrap(), store.slots().unwrap());
    assert_eq!(rows(&copied), rows(&store));
}

#[test]
fn errors_do_not_show_the_path() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("SECRETNAME").join("x.yaksha");
    for error in [
        open_error(&path),
        Store::create(&path, &meta(1), &slots(9), [Ok(record(1, 1))]).err().unwrap(),
    ] {
        assert!(!format!("{error} {error:?}").contains("SECRETNAME"));
    }
}

/// Runs `work` on another thread and fails if it takes too long.
fn in_time<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::spawn(move || send.send(work()));
    receive.recv_timeout(Duration::from_secs(20)).expect("finishes in time")
}

/// Found by fuzzing: rows out of order made salvage start over forever.
#[test]
fn salvage_does_not_loop_on_rows_out_of_order() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("x.yaksha");
    fs::write(&path, include_bytes!("data/salvage-loop.bin")).unwrap();
    assert!(matches!(open_error(&path), StoreError::Malformed));
    let visits = in_time(move || {
        let mut visits = 0;
        Store::open_read_only(&path).unwrap().for_each_readable(|_| visits += 1).unwrap();
        visits
    });
    assert!(visits < 100, "{visits}");
}

const PAGE: usize = 4096;
const CHILDREN: usize = 300;

/// An interior table page that lists `first` once and `child` 300 times.
fn repeating_page(header: usize, first: usize, child: usize) -> Vec<u8> {
    let mut page = vec![0; PAGE];
    page[header] = 5;
    page[header + 3..header + 5].copy_from_slice(&(CHILDREN as u16).to_be_bytes());
    let start = PAGE - CHILDREN * 5;
    page[header + 5..header + 7].copy_from_slice(&(start as u16).to_be_bytes());
    page[header + 8..header + 12].copy_from_slice(&(child as u32).to_be_bytes());
    for cell in 0..CHILDREN {
        let (at, pointer) = (start + cell * 5, header + 12 + cell * 2);
        let target = if cell == 0 { first } else { child };
        page[pointer..pointer + 2].copy_from_slice(&(at as u16).to_be_bytes());
        page[at..at + 4].copy_from_slice(&(target as u32).to_be_bytes());
        page[at + 4] = 1;
    }
    page
}

/// Appends three levels above `leaf` and returns the number of the top page.
fn repeat_leaf(bytes: &mut Vec<u8>, leaf: Vec<u8>) -> usize {
    bytes.extend(leaf);
    for _ in 0..3 {
        let child = bytes.len() / PAGE;
        bytes.extend(repeating_page(0, child, child));
    }
    bytes.len() / PAGE
}

fn refused_in_time(path: PathBuf, mut bytes: Vec<u8>) {
    let pages = (bytes.len() / PAGE) as u32;
    bytes[28..32].copy_from_slice(&pages.to_be_bytes());
    fs::write(&path, &bytes).unwrap();
    in_time(move || {
        assert!(matches!(open_error(&path), StoreError::Malformed));
        if let Ok(store) = Store::open_read_only(&path) {
            let mut visits = 0;
            store.for_each_readable(|_| visits += 1).unwrap();
            assert!(visits < 10_000, "{visits}");
        }
    });
}

/// A small file can list the same pages again and again, for billions of rows.
#[test]
fn repeated_table_pages_do_not_hang() {
    for table in ["records", "slots", "meta"] {
        let f = fixture();
        let root: u32 = Connection::open(&f.path)
            .unwrap()
            .query_row("SELECT rootpage FROM sqlite_schema WHERE name = ?1", [table], |r| r.get(0))
            .unwrap();
        let root = (root as usize - 1) * PAGE..root as usize * PAGE;
        let mut bytes = fs::read(&f.path).unwrap();
        let leaf = bytes[root.clone()].to_vec();
        let top = repeat_leaf(&mut bytes, leaf);
        bytes[root].copy_from_slice(&repeating_page(0, top, top));
        refused_in_time(f.path.clone(), bytes);
    }
}

/// The same in the list of tables, which SQLite reads before anything can be checked.
#[test]
fn repeated_schema_pages_do_not_hang() {
    let f = fixture();
    let mut bytes = fs::read(&f.path).unwrap();
    // The schema leaf sits behind the 100-byte file header. Move it to a page of its own.
    let mut whole = bytes[..PAGE].to_vec();
    whole.copy_within(100..1000, 0);
    let cells = u16::from_be_bytes([whole[3], whole[4]]) as usize;
    assert_eq!(cells, 4);
    // Then a second leaf with only the row for the automatic index, which may repeat.
    let index_cell = (0..cells)
        .map(|c| [whole[8 + c * 2], whole[9 + c * 2]])
        .find(|at| {
            let at = u16::from_be_bytes(*at) as usize;
            whole[at..at + 20].windows(5).any(|w| w == b"index")
        })
        .unwrap();
    let mut only_index = whole.clone();
    only_index[3..5].copy_from_slice(&1u16.to_be_bytes());
    only_index[8..10].copy_from_slice(&index_cell);

    bytes.extend(whole);
    let first = bytes.len() / PAGE;
    let top = repeat_leaf(&mut bytes, only_index);
    let root = repeating_page(100, first, top);
    bytes[100..PAGE].copy_from_slice(&root[100..]);
    refused_in_time(f.path.clone(), bytes);
}
