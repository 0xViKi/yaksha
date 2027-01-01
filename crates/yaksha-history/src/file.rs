//! The SQLite file of a history. Like a vault, it is untrusted until its content is checked.

use std::path::Path;

use rusqlite::{Connection, OpenFlags, Row, TransactionBehavior, params};
use yaksha_crypto::Sealed;
use yaksha_vault::file::{
    Claim, StoreError, Table, blob, check_header, check_structure, check_tables, connect, integer,
    lift_work_limit, signed, unsigned,
};

use crate::chain::{Identity, Kind, Snapshot};

const APPLICATION_ID: u32 = 0x594B_4853;
const USER_VERSION: u32 = 1;
const FORMAT_VERSION: u16 = 1;
/// The largest encoded record: both parts at their limit, and their headers.
const MAX_ROW: usize = 2 * (1024 * 1024 + 512) + 512;
/// A note of 1,000 bytes, padded and encrypted.
const MAX_NOTE: usize = 1040;
/// `last` of a row that is still in the newest snapshot.
pub(crate) const STILL: i64 = i64::MAX;

pub(crate) const TABLES: [Table; 4] = [
    (
        "meta",
        "CREATE TABLE meta (format_version INTEGER NOT NULL, vault_id BLOB NOT NULL, \
         history_id BLOB NOT NULL, edition INTEGER NOT NULL)",
        false,
    ),
    (
        "snapshots",
        "CREATE TABLE snapshots (sequence INTEGER PRIMARY KEY, parent BLOB NOT NULL, \
         made INTEGER NOT NULL, kind INTEGER NOT NULL, generation INTEGER NOT NULL, \
         items INTEGER NOT NULL, state_hash BLOB NOT NULL, manifest_tag BLOB NOT NULL, \
         note_nonce BLOB NOT NULL, note_ct BLOB NOT NULL, thinned INTEGER NOT NULL, \
         seal BLOB NOT NULL)",
        false,
    ),
    ("objects", "CREATE TABLE objects (hash BLOB PRIMARY KEY, row BLOB NOT NULL)", true),
    (
        "spans",
        "CREATE TABLE spans (item_id BLOB NOT NULL, revision INTEGER NOT NULL, \
         hash BLOB NOT NULL, first INTEGER NOT NULL, last INTEGER NOT NULL, \
         PRIMARY KEY (item_id, revision, first))",
        true,
    ),
];

/// One row of the vault, and the snapshots that have it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Span {
    pub(crate) item_id: [u8; 16],
    /// For a slot, whose `item_id` is zero, its type.
    pub(crate) revision: u64,
    pub(crate) first: u64,
    /// Inclusive, or `STILL`.
    pub(crate) last: u64,
    pub(crate) hash: [u8; 32],
}

/// Fills a file that exists and is empty.
pub(crate) fn create(path: &Path, id: &Identity) -> Result<(Connection, Claim), StoreError> {
    let claim = Claim::take(path)?;
    let mut conn = connect(path, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
    lift_work_limit(&mut conn)?;
    conn.pragma_update(None, "application_id", APPLICATION_ID)?;
    conn.pragma_update(None, "user_version", USER_VERSION)?;
    let tx = conn.transaction_with_behavior(TransactionBehavior::Exclusive)?;
    for (_, sql, _) in TABLES {
        tx.execute(sql, [])?;
    }
    tx.execute(
        "INSERT INTO meta VALUES (?1, ?2, ?3, ?4)",
        params![FORMAT_VERSION, id.vault_id, id.history_id, id.edition],
    )?;
    tx.commit()?;
    Ok((conn, claim))
}

pub(crate) fn open(path: &Path) -> Result<(Connection, Claim), StoreError> {
    let claim = Claim::take(path)?;
    check_header(&claim, path, APPLICATION_ID, USER_VERSION, USER_VERSION)?;
    let mut conn = connect(path, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
    conn.execute_batch("BEGIN EXCLUSIVE; COMMIT")?;
    check_tables(&conn, &TABLES)?;
    check_structure(&conn)?;
    check_rows(&conn)?;
    lift_work_limit(&mut conn)?;
    Ok((conn, claim))
}

/// Every field has its type and length. `length` does not load the field.
fn check_rows(conn: &Connection) -> Result<(), StoreError> {
    let count: i64 =
        conn.query_row("SELECT count(*) FROM (SELECT 1 FROM meta LIMIT 2)", [], |r| r.get(0))?;
    let meta = format!(
        "{} AND format_version = {FORMAT_VERSION} AND {} AND {} AND {} AND edition BETWEEN 1 AND {}",
        integer("format_version"),
        blob("vault_id", 16),
        blob("history_id", 16),
        integer("edition"),
        u32::MAX,
    );
    let numbers = ["sequence", "made", "kind", "generation", "items", "thinned"];
    let snapshots = format!(
        "{} AND sequence >= 1 AND kind IN (1, 2) AND generation >= 1 AND items BETWEEN 0 AND {} \
         AND thinned IN (0, 1) AND {} AND {} AND {} AND {} AND (({} AND {}) OR ({} \
         AND typeof(note_ct) = 'blob' AND length(note_ct) BETWEEN 272 AND {MAX_NOTE} \
         AND length(note_ct) % 256 = 16))",
        numbers.map(integer).join(" AND "),
        u32::MAX,
        blob("parent", 32),
        blob("state_hash", 32),
        blob("manifest_tag", 32),
        blob("seal", 32),
        blob("note_nonce", 0),
        blob("note_ct", 0),
        blob("note_nonce", 24),
    );
    let objects = format!(
        "{} AND typeof(row) = 'blob' AND length(row) BETWEEN 1 AND {MAX_ROW}",
        blob("hash", 32)
    );
    let spans = format!(
        "{} AND {} AND {} AND first >= 1 AND last >= first",
        blob("item_id", 16),
        blob("hash", 32),
        ["revision", "first", "last"].map(integer).join(" AND "),
    );
    let rules = [("meta", meta), ("snapshots", snapshots), ("objects", objects), ("spans", spans)];
    for (table, rule) in rules {
        let bad: bool = conn.query_row(
            &format!(
                "SELECT EXISTS (SELECT 1 FROM {table} NOT INDEXED WHERE ({rule}) IS NOT TRUE)"
            ),
            [],
            |row| row.get(0),
        )?;
        if bad {
            return Err(StoreError::Malformed);
        }
    }
    if count == 1 { Ok(()) } else { Err(StoreError::Malformed) }
}

pub(crate) fn identity(conn: &Connection) -> Result<Identity, StoreError> {
    Ok(conn.query_row("SELECT vault_id, history_id, edition FROM meta", [], |row| {
        Ok(Identity { vault_id: row.get(0)?, history_id: row.get(1)?, edition: row.get(2)? })
    })?)
}

/// All snapshots in order, with their fingerprints. Fails if the chain is broken.
pub(crate) fn snapshots(conn: &Connection, id: &Identity) -> Result<Vec<Snapshot>, StoreError> {
    let mut query = conn.prepare(
        "SELECT sequence, parent, made, kind, generation, items, state_hash, manifest_tag, \
         note_nonce, note_ct, thinned, seal FROM snapshots ORDER BY sequence",
    )?;
    let mut rows = query.query([])?;
    let (mut all, mut parent) = (Vec::new(), [0; 32]);
    while let Some(row) = rows.next()? {
        let ciphertext: Vec<u8> = row.get(9)?;
        let note = match ciphertext.is_empty() {
            true => None,
            false => Some(Sealed { nonce: row.get(8)?, ciphertext }),
        };
        let snapshot = Snapshot {
            sequence: unsigned(row, 0)?,
            parent: row.get(1)?,
            made: row.get(2)?,
            kind: if row.get::<_, i64>(3)? == 1 { Kind::Automatic } else { Kind::Manual },
            generation: unsigned(row, 4)?,
            items: row.get(5)?,
            state_hash: row.get(6)?,
            manifest_tag: row.get(7)?,
            note,
            thinned: row.get(10)?,
            seal: row.get(11)?,
        };
        if snapshot.sequence != all.len() as u64 + 1 || snapshot.parent != parent {
            return Err(StoreError::Malformed);
        }
        parent = snapshot.fingerprint(id);
        all.push(snapshot);
    }
    Ok(all)
}

pub(crate) fn insert_snapshot(conn: &Connection, s: &Snapshot) -> Result<(), StoreError> {
    let note = s.note.as_ref();
    conn.prepare("INSERT INTO snapshots VALUES (?,?,?,?,?,?,?,?,?,?,?,?)")?.execute(params![
        signed(s.sequence)?,
        s.parent,
        s.made,
        s.kind as u8,
        signed(s.generation)?,
        s.items,
        s.state_hash,
        s.manifest_tag,
        note.map_or(&[][..], |n| &n.nonce),
        note.map_or(&[][..], |n| &n.ciphertext),
        s.thinned,
        s.seal,
    ])?;
    Ok(())
}

pub(crate) fn spans(conn: &Connection) -> Result<Vec<Span>, StoreError> {
    let mut query = conn.prepare("SELECT item_id, revision, hash, first, last FROM spans")?;
    let spans = query.query_map([], read_span)?.collect::<Result<_, _>>()?;
    Ok(spans)
}

/// The rows of the newest snapshot.
pub(crate) fn open_spans(conn: &Connection) -> Result<Vec<Span>, StoreError> {
    let mut query =
        conn.prepare("SELECT item_id, revision, hash, first, last FROM spans WHERE last = ?1")?;
    let spans = query.query_map([STILL], read_span)?.collect::<Result<_, _>>()?;
    Ok(spans)
}

fn read_span(row: &Row) -> rusqlite::Result<Span> {
    Ok(Span {
        item_id: row.get(0)?,
        revision: unsigned(row, 1)?,
        hash: row.get(2)?,
        first: unsigned(row, 3)?,
        last: unsigned(row, 4)?,
    })
}

pub(crate) fn insert_span(conn: &Connection, span: &Span) -> Result<(), StoreError> {
    conn.prepare(
        "INSERT INTO spans (item_id, revision, hash, first, last) VALUES (?1, ?2, ?3, ?4, ?5)",
    )?
    .execute(params![
        span.item_id,
        signed(span.revision)?,
        span.hash,
        signed(span.first)?,
        signed(span.last)?
    ])?;
    Ok(())
}

pub(crate) fn remove_span(conn: &Connection, span: &Span) -> Result<(), StoreError> {
    conn.prepare("DELETE FROM spans WHERE item_id = ?1 AND revision = ?2 AND first = ?3")?
        .execute(params![span.item_id, signed(span.revision)?, signed(span.first)?])?;
    Ok(())
}

pub(crate) fn object(conn: &Connection, hash: &[u8; 32]) -> Result<Vec<u8>, StoreError> {
    let mut query = conn.prepare("SELECT row FROM objects WHERE hash = ?1")?;
    match query.query_row([hash], |row| row.get(0)).map_err(StoreError::from) {
        Err(StoreError::NotFound) => Err(StoreError::Malformed),
        result => result,
    }
}

pub(crate) fn insert_object(
    conn: &Connection,
    hash: &[u8; 32],
    row: &[u8],
) -> Result<(), StoreError> {
    conn.prepare("INSERT OR REPLACE INTO objects VALUES (?1, ?2)")?.execute(params![hash, row])?;
    Ok(())
}

/// Removes what no remaining snapshot needs.
pub(crate) fn sweep(conn: &Connection) -> Result<(), StoreError> {
    conn.execute(
        "DELETE FROM spans WHERE NOT EXISTS (SELECT 1 FROM snapshots \
         WHERE sequence BETWEEN spans.first AND spans.last AND thinned = 0)",
        [],
    )?;
    conn.execute("DELETE FROM objects WHERE hash NOT IN (SELECT hash FROM spans)", [])?;
    Ok(())
}
