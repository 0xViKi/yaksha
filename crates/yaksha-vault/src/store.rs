//! The SQLite file: schema, settings and transactions. Nothing here can decrypt anything.
//!
//! Files are untrusted. Opening one checks its shape without loading large fields, and changes
//! nothing. Whether the content is authentic is decided later, by the manifest.

use std::collections::BTreeSet;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::time::Duration;

use rusqlite::backup::{Backup, StepResult};
use rusqlite::config::DbConfig;
use rusqlite::limits::Limit;
use rusqlite::{Connection, ErrorCode, OpenFlags, Row, TransactionBehavior, params};
use yaksha_crypto::{KdfParams, Sealed};

use crate::claim::Claim;
use crate::format::{
    FORMAT_VERSION, Kind, MAX_CIPHERTEXT, RecordBody, RecordId, RecordRow, SlotRow, SlotType, State,
};

const APPLICATION_ID: u32 = 0x594B_5348;
pub(crate) const USER_VERSION: u32 = 1;
/// SQLite's code for a file that needs its journal played back, but is open only for reading.
const READONLY_ROLLBACK: i32 = 776;
const BUSY_TIMEOUT: Duration = Duration::from_millis(1000);
/// No value or row in a valid vault is this large, so SQLite refuses to load one that is.
const SQLITE_LENGTH_LIMIT: i32 = 3 * 1024 * 1024;

/// Every record takes more bytes than this, even a permanently deleted one.
const MIN_ROW: u64 = 16;

const TABLES: [(&str, &str); 3] = [
    (
        "meta",
        "CREATE TABLE meta (format_version INTEGER NOT NULL, vault_id BLOB NOT NULL, \
         generation INTEGER NOT NULL, manifest_tag BLOB NOT NULL)",
    ),
    (
        "slots",
        "CREATE TABLE slots (slot_type INTEGER PRIMARY KEY, memory_kib INTEGER NOT NULL, \
         passes INTEGER NOT NULL, lanes INTEGER NOT NULL, salt BLOB NOT NULL, \
         check_value BLOB NOT NULL, nonce BLOB NOT NULL, wrapped_vault_key BLOB NOT NULL)",
    ),
    (
        "records",
        "CREATE TABLE records (item_id BLOB NOT NULL, revision INTEGER NOT NULL, \
         kind INTEGER NOT NULL, state INTEGER NOT NULL, key_nonce BLOB NOT NULL, \
         wrapped_key BLOB NOT NULL, summary_nonce BLOB NOT NULL, summary_ct BLOB NOT NULL, \
         secret_nonce BLOB NOT NULL, secret_ct BLOB NOT NULL, PRIMARY KEY (item_id, revision))",
    ),
];

const RECORD_COLUMNS: &str = "item_id, revision, kind, state, key_nonce, wrapped_key, \
     summary_nonce, summary_ct, secret_nonce, secret_ct";

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum StoreError {
    #[error("a file with this name already exists")]
    AlreadyExists,
    #[error("the file was not found")]
    NotFound,
    #[error("this is not a Yaksha vault")]
    NotAVault,
    #[error("the vault is in use by another window or program")]
    InUse,
    #[error("the vault was made by a newer version of Yaksha")]
    NewerVersion,
    #[error("the vault file is damaged")]
    Malformed,
    /// Open the vault normally, which finishes or undoes the interrupted save.
    #[error("the vault was interrupted while saving, so open it normally first")]
    Interrupted,
    /// Joining it to another vault would ruin that vault. The old vault may still need it.
    #[error("a journal file left by another vault with this name is in the way")]
    LeftoverJournal,
    #[error("the disk is full")]
    DiskFull,
    #[error("the change does not fit the current state of the vault")]
    Conflict,
    #[error("the file could not be read or written ({0})")]
    Io(io::ErrorKind),
    #[error("the vault database reported error {0}")]
    Database(i32),
}

impl From<io::Error> for StoreError {
    fn from(error: io::Error) -> Self {
        match error.kind() {
            io::ErrorKind::AlreadyExists => Self::AlreadyExists,
            io::ErrorKind::NotFound => Self::NotFound,
            io::ErrorKind::StorageFull => Self::DiskFull,
            kind => Self::Io(kind),
        }
    }
}

/// Keeps only the error code, because SQLite messages can contain file paths.
impl From<rusqlite::Error> for StoreError {
    fn from(error: rusqlite::Error) -> Self {
        let rusqlite::Error::SqliteFailure(failure, _) = error else {
            return match error {
                rusqlite::Error::QueryReturnedNoRows => Self::NotFound,
                _ => Self::Malformed,
            };
        };
        match failure.code {
            ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked => Self::InUse,
            ErrorCode::DiskFull => Self::DiskFull,
            ErrorCode::NotADatabase => Self::NotAVault,
            ErrorCode::DatabaseCorrupt | ErrorCode::TooBig | ErrorCode::OperationInterrupted => {
                Self::Malformed
            }
            ErrorCode::ConstraintViolation => Self::Conflict,
            ErrorCode::ReadOnly if failure.extended_code.get() == READONLY_ROLLBACK => {
                Self::Interrupted
            }
            _ => Self::Database(failure.extended_code.get()),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Meta {
    pub vault_id: [u8; 16],
    pub generation: u64,
    pub manifest_tag: [u8; 32],
}

/// One committed change. `meta.generation` must be exactly one above the stored one.
#[derive(Debug)]
pub struct Change {
    pub meta: Meta,
    pub slots: Option<[SlotRow; 2]>,
    pub put: Vec<RecordRow>,
    pub remove: Vec<([u8; 16], u64)>,
    /// New wrapped record keys for revisions whose content stays the same.
    pub rewrap: Vec<([u8; 16], u64, Sealed)>,
}

impl Change {
    /// A change to `meta` alone.
    pub fn to(meta: Meta) -> Self {
        Self { meta, slots: None, put: vec![], remove: vec![], rewrap: vec![] }
    }
}

/// An open vault file. It holds the exclusive lock until it is dropped.
pub struct Store {
    // Dropped in this order: the claim must outlast the connection.
    conn: Connection,
    _claim: Claim,
    #[cfg(feature = "test-hooks")]
    fail_next_commit: bool,
}

impl Store {
    /// Creates a new file, which must not exist yet.
    pub fn create(
        path: &Path,
        meta: &Meta,
        slots: &[SlotRow; 2],
        first: &RecordRow,
    ) -> Result<Self, StoreError> {
        new_file(path, |path| {
            let claim = Claim::take(path)?;
            let mut conn = connect(path, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
            lift_work_limit(&mut conn)?;
            conn.pragma_update(None, "application_id", APPLICATION_ID)?;
            conn.pragma_update(None, "user_version", USER_VERSION)?;
            let tx = conn.transaction_with_behavior(TransactionBehavior::Exclusive)?;
            for (_, sql) in TABLES {
                tx.execute(sql, [])?;
            }
            tx.execute(
                "INSERT INTO meta VALUES (?1, ?2, ?3, ?4)",
                params![FORMAT_VERSION, meta.vault_id, signed(meta.generation)?, meta.manifest_tag],
            )?;
            write_slots(&tx, slots)?;
            insert_record(&tx, first)?;
            tx.commit()?;
            Ok(Self::new(conn, claim))
        })
    }

    /// Opens a file for changes and takes the exclusive lock.
    pub fn open(path: &Path) -> Result<Self, StoreError> {
        Self::open_version(path, USER_VERSION)
    }

    pub(crate) fn open_version(path: &Path, version: u32) -> Result<Self, StoreError> {
        let claim = Claim::take(path)?;
        check_header(&claim, path, version)?;
        let mut conn = connect(path, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
        // With exclusive locking, the lock outlives this empty transaction.
        conn.execute_batch("BEGIN EXCLUSIVE; COMMIT")?;
        check_shape(&conn)?;
        lift_work_limit(&mut conn)?;
        Ok(Self::new(conn, claim))
    }

    /// Opens a damaged file for salvage. Only `meta` and `slots` are known to be well formed.
    pub fn open_read_only(path: &Path) -> Result<Self, StoreError> {
        let claim = Claim::take(path)?;
        check_header(&claim, path, USER_VERSION)?;
        let conn = connect(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        check_tables(&conn)?;
        check_meta_and_slots(&conn)?;
        Ok(Self::new(conn, claim))
    }

    fn new(conn: Connection, claim: Claim) -> Self {
        Self {
            conn,
            _claim: claim,
            #[cfg(feature = "test-hooks")]
            fail_next_commit: false,
        }
    }

    pub fn meta(&self) -> Result<Meta, StoreError> {
        let meta = self.conn.query_row(
            "SELECT vault_id, generation, manifest_tag FROM meta",
            [],
            |row| {
                Ok(Meta {
                    vault_id: row.get(0)?,
                    generation: unsigned(row, 1)?,
                    manifest_tag: row.get(2)?,
                })
            },
        )?;
        Ok(meta)
    }

    /// The password slot, then the recovery slot.
    pub fn slots(&self) -> Result<[SlotRow; 2], StoreError> {
        let mut query = self.conn.prepare(
            "SELECT slot_type, memory_kib, passes, lanes, salt, check_value, nonce, \
             wrapped_vault_key FROM slots ORDER BY slot_type LIMIT 3",
        )?;
        let slots = query
            .query_map([], |row| {
                Ok(SlotRow {
                    slot_type: match row.get(0)? {
                        1 => SlotType::Password,
                        2 => SlotType::Recovery,
                        other => return Err(rusqlite::Error::IntegralValueOutOfRange(0, other)),
                    },
                    kdf: KdfParams {
                        memory_kib: row.get(1)?,
                        passes: row.get(2)?,
                        lanes: row.get(3)?,
                    },
                    salt: row.get(4)?,
                    check_value: row.get(5)?,
                    wrapped: Sealed { nonce: row.get(6)?, ciphertext: row.get(7)? },
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        slots.try_into().map_err(|_| StoreError::Malformed)
    }

    /// Visits every revision, one at a time, in no particular order.
    pub fn for_each_record(
        &self,
        mut f: impl FnMut(RecordRow) -> Result<(), StoreError>,
    ) -> Result<(), StoreError> {
        let sql = format!("SELECT {RECORD_COLUMNS} FROM records NOT INDEXED");
        let mut query = self.conn.prepare(&sql)?;
        let mut rows = query.query([])?;
        while let Some(row) = rows.next()? {
            f(read_record(row)?)?;
        }
        Ok(())
    }

    /// Visits what it can in a damaged file. A row that is not well formed is `None`.
    ///
    /// A broken or hostile file can list the same pages endlessly, so the work is limited by
    /// the size of the file.
    pub fn for_each_readable(
        &self,
        mut f: impl FnMut(Option<RecordRow>),
    ) -> Result<(), StoreError> {
        let size: u64 = self.conn.query_row(
            "SELECT page_count * page_size FROM pragma_page_count, pragma_page_size",
            [],
            |row| unsigned(row, 0),
        )?;

        // Read all row numbers first. Reading records in between can restart the list.
        let mut ids = BTreeSet::new();
        let mut complete = true;
        {
            let mut query = self.conn.prepare("SELECT rowid FROM records NOT INDEXED")?;
            let mut rows = query.query([])?;
            let mut steps = 0;
            loop {
                match rows.next() {
                    Ok(Some(row)) if steps < size / MIN_ROW => {
                        ids.insert(row.get::<_, i64>(0)?);
                        steps += 1;
                    }
                    Ok(None) => break,
                    _ => {
                        complete = false;
                        break;
                    }
                }
            }
        }

        let sql = format!(
            "SELECT {RECORD_COLUMNS} FROM records NOT INDEXED WHERE rowid = ?1 AND ({})",
            record_rule()
        );
        let mut one = self.conn.prepare(&sql)?;
        let mut unread = size;
        for id in ids {
            let row = one.query_row([id], read_record).ok();
            let length = row.as_ref().and_then(|r| r.body.as_ref()).map_or(0, |body| {
                (body.summary.ciphertext.len() + body.secret.ciphertext.len()) as u64
            });
            if length > unread {
                complete = false;
                break;
            }
            unread -= length;
            f(row);
        }
        // What could not be reached counts as at least one loss.
        if !complete {
            f(None);
        }
        Ok(())
    }

    pub fn record(&self, item_id: &[u8; 16], revision: u64) -> Result<RecordRow, StoreError> {
        let sql =
            format!("SELECT {RECORD_COLUMNS} FROM records WHERE item_id = ?1 AND revision = ?2");
        let mut query = self.conn.prepare(&sql)?;
        Ok(query.query_row(params![item_id, signed(revision)?], read_record)?)
    }

    /// Saves the whole change or nothing.
    pub fn commit(&mut self, change: &Change) -> Result<(), StoreError> {
        let generation = signed(change.meta.generation)?;
        #[cfg(feature = "test-hooks")]
        let fail = std::mem::take(&mut self.fail_next_commit);

        // Dropping the transaction on any error rolls it back.
        let tx = self.conn.transaction_with_behavior(TransactionBehavior::Exclusive)?;
        one_row(tx.execute(
            "UPDATE meta SET generation = ?1, manifest_tag = ?2 \
             WHERE vault_id = ?3 AND generation = ?1 - 1",
            params![generation, change.meta.manifest_tag, change.meta.vault_id],
        )?)?;
        if let Some(slots) = &change.slots {
            tx.execute("DELETE FROM slots", [])?;
            write_slots(&tx, slots)?;
        }
        {
            let mut remove =
                tx.prepare("DELETE FROM records WHERE item_id = ?1 AND revision = ?2")?;
            for (item_id, revision) in &change.remove {
                one_row(remove.execute(params![item_id, signed(*revision)?])?)?;
            }
            let mut rewrap = tx.prepare(
                "UPDATE records SET key_nonce = ?3, wrapped_key = ?4 \
                 WHERE item_id = ?1 AND revision = ?2 AND state <> 2",
            )?;
            for (item_id, revision, key) in &change.rewrap {
                one_row(rewrap.execute(params![
                    item_id,
                    signed(*revision)?,
                    key.nonce,
                    key.ciphertext
                ])?)?;
            }
        }
        for record in &change.put {
            insert_record(&tx, record)?;
        }
        #[cfg(feature = "test-hooks")]
        if fail {
            return Err(StoreError::DiskFull);
        }
        tx.commit()?;
        Ok(())
    }

    /// Writes an identical vault to a new file, which must not exist yet.
    pub fn copy_to(&self, path: &Path) -> Result<(), StoreError> {
        new_file(path, |path| {
            let mut target = connect(path, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
            lift_work_limit(&mut target)?;
            match Backup::new(&self.conn, &mut target)?.step(-1)? {
                StepResult::Done => {}
                _ => return Err(StoreError::InUse),
            }
            target.close().map_err(|(_, error)| error)?;
            Ok(())
        })
    }

    #[cfg(feature = "test-hooks")]
    pub(crate) fn mark_current(&self) -> Result<(), StoreError> {
        Ok(self.conn.pragma_update(None, "user_version", USER_VERSION)?)
    }

    /// Makes the next commit write everything, then fail as if the disk were full.
    #[cfg(feature = "test-hooks")]
    pub fn fail_next_commit(&mut self) {
        self.fail_next_commit = true;
    }
}

/// Copies a closed vault byte for byte to a new file, without opening it as a database.
///
/// If a save was interrupted, its journal comes along, so that the copy can be repaired.
pub(crate) fn duplicate_file(from: &Path, to: &Path) -> Result<(), StoreError> {
    let claim = Claim::take(from)?;
    check_header(&claim, from, USER_VERSION)?;
    new_file(to, |to| {
        copy_bytes(File::open(from)?, OpenOptions::new().write(true).open(to)?)?;
        match File::open(beside(from, "-journal")) {
            Ok(journal) => copy_bytes(journal, File::create_new(beside(to, "-journal"))?),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e.into()),
        }
    })
}

fn copy_bytes(mut from: File, mut to: File) -> Result<(), StoreError> {
    io::copy(&mut from, &mut to)?;
    Ok(to.sync_all()?)
}

/// SQLite would play a journal with this name into a new vault and ruin it. It is not removed
/// here, because it may be the only way to repair the vault it belongs to.
pub(crate) fn refuse_leftover_journal(path: &Path) -> Result<(), StoreError> {
    for suffix in ["-journal", "-wal"] {
        if beside(path, suffix).try_exists()? {
            return Err(StoreError::LeftoverJournal);
        }
    }
    Ok(())
}

/// The name SQLite uses for a file that belongs to the one at `path`.
fn beside(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    name.into()
}

/// Claims the name, runs `fill`, and removes the file again if that fails.
fn new_file<T>(
    path: &Path,
    fill: impl FnOnce(&Path) -> Result<T, StoreError>,
) -> Result<T, StoreError> {
    refuse_leftover_journal(path)?;
    File::create_new(path)?;
    fill(path).inspect_err(|_| remove_vault_file(path))
}

/// Removes a file this library just made, with its rollback journal.
pub(crate) fn remove_vault_file(path: &Path) {
    let _ = fs::remove_file(path);
    let _ = fs::remove_file(beside(path, "-journal"));
}

/// Checks identity and version from the raw header, before SQLite touches the file.
pub(crate) fn check_header(_: &Claim, path: &Path, expected: u32) -> Result<(), StoreError> {
    let mut header = [0; 100];
    match File::open(path)?.read_exact(&mut header) {
        Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => return Err(StoreError::NotAVault),
        result => result?,
    }
    let integer = |at: usize| u32::from_be_bytes(header[at..at + 4].try_into().expect("4 bytes"));
    if !header.starts_with(b"SQLite format 3\0") || integer(68) != APPLICATION_ID {
        return Err(StoreError::NotAVault);
    }
    let version = integer(60);
    if version > USER_VERSION {
        return Err(StoreError::NewerVersion);
    }
    // Bytes 18 and 19 are 1 for a rollback journal and 2 for a write-ahead log.
    if version != expected || header[18..20] != [1, 1] {
        return Err(StoreError::Malformed);
    }
    Ok(())
}

/// Connects with a limit on work, because even the settings below make SQLite read the file.
fn connect(path: &Path, flags: OpenFlags) -> Result<Connection, StoreError> {
    let mut conn = Connection::open_with_flags(path, flags | OpenFlags::SQLITE_OPEN_NO_MUTEX)?;
    limit_work(&mut conn, path)?;
    conn.busy_timeout(BUSY_TIMEOUT)?;
    conn.set_limit(Limit::SQLITE_LIMIT_LENGTH, SQLITE_LENGTH_LIMIT)?;
    conn.set_limit(Limit::SQLITE_LIMIT_ATTACHED, 0)?;
    conn.set_db_config(DbConfig::SQLITE_DBCONFIG_DEFENSIVE, true)?;
    conn.set_db_config(DbConfig::SQLITE_DBCONFIG_TRUSTED_SCHEMA, false)?;
    conn.set_db_config(DbConfig::SQLITE_DBCONFIG_ENABLE_TRIGGER, false)?;
    conn.set_db_config(DbConfig::SQLITE_DBCONFIG_ENABLE_VIEW, false)?;
    conn.execute_batch(
        "PRAGMA locking_mode = EXCLUSIVE;
         PRAGMA synchronous = EXTRA;
         PRAGMA fullfsync = ON;
         PRAGMA secure_delete = ON;
         PRAGMA temp_store = MEMORY;
         PRAGMA cell_size_check = ON;
         PRAGMA mmap_size = 0;",
    )?;
    Ok(conn)
}

/// Stops SQLite when it has done far more work than a file of this size can need.
///
/// A hostile file can list the same pages over and over, even in the schema, which SQLite reads
/// before anything here can check it.
fn limit_work(conn: &mut Connection, path: &Path) -> Result<(), StoreError> {
    const INTERVAL: i32 = 1000;
    const STEPS_PER_ROW: u64 = 1000;
    let rows = fs::metadata(path)?.len() / MIN_ROW;
    let mut calls_left = 1000 + rows * STEPS_PER_ROW / INTERVAL as u64;
    let stop = move || {
        calls_left = calls_left.saturating_sub(1);
        calls_left == 0
    };
    Ok(conn.progress_handler(INTERVAL, Some(stop))?)
}

fn lift_work_limit(conn: &mut Connection) -> Result<(), StoreError> {
    Ok(conn.progress_handler(0, None::<fn() -> bool>)?)
}

fn check_shape(conn: &Connection) -> Result<(), StoreError> {
    check_tables(conn)?;
    // This must come before reading any table in full. It visits each page once, while a
    // hostile file can make an ordinary read repeat pages almost forever. It also matters for
    // saving: a broken page structure could destroy good records.
    let structure: String = conn.query_row("PRAGMA integrity_check(1)", [], |row| row.get(0))?;
    if structure != "ok" {
        return Err(StoreError::Malformed);
    }
    check_meta_and_slots(conn)?;
    // `IS NOT TRUE` also catches a rule that is NULL.
    let bad: bool = conn.query_row(
        &format!(
            "SELECT EXISTS (SELECT 1 FROM records NOT INDEXED WHERE ({}) IS NOT TRUE)",
            record_rule()
        ),
        [],
        |row| row.get(0),
    )?;
    if bad { Err(StoreError::Malformed) } else { Ok(()) }
}

/// The tables must be exactly ours, so a file cannot bring its own triggers or views.
fn check_tables(conn: &Connection) -> Result<(), StoreError> {
    let mut query = conn.prepare(
        "SELECT name, sql FROM sqlite_schema WHERE name <> 'sqlite_autoindex_records_1' \
         OR type <> 'index' OR tbl_name <> 'records' OR sql IS NOT NULL LIMIT 4",
    )?;
    let found = query
        .query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))?
        .collect::<Result<Vec<_>, _>>()?;
    let ours = found.len() == TABLES.len()
        && TABLES.iter().all(|(name, sql)| found.iter().any(|(n, s)| n == name && s == sql));
    if ours { Ok(()) } else { Err(StoreError::Malformed) }
}

fn check_meta_and_slots(conn: &Connection) -> Result<(), StoreError> {
    let meta = format!(
        "{} AND format_version = {FORMAT_VERSION} AND {} AND {} AND generation >= 1 AND {}",
        integer("format_version"),
        blob("vault_id", 16),
        integer("generation"),
        blob("manifest_tag", 32),
    );
    let settings = ["memory_kib", "passes", "lanes"];
    let slot = format!(
        "slot_type IN (1, 2) AND {} AND {} AND {} AND {} AND {} \
         AND (slot_type = 1 OR (memory_kib = 0 AND passes = 0 AND lanes = 0 \
              AND salt = zeroblob(16)))",
        settings
            .map(|s| format!("{} AND {s} BETWEEN 0 AND {}", integer(s), u32::MAX))
            .join(" AND "),
        blob("salt", 16),
        blob("check_value", 32),
        blob("nonce", 24),
        blob("wrapped_vault_key", 48),
    );
    for (table, rows, rule) in [("meta", 1, meta), ("slots", 2, slot)] {
        let (all, good): (i64, i64) = conn.query_row(
            &format!(
                "SELECT count(*), count(*) FILTER (WHERE {rule}) \
                 FROM (SELECT * FROM {table} LIMIT 3)"
            ),
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        if (all, good) != (rows, rows) {
            return Err(StoreError::Malformed);
        }
    }
    Ok(())
}

fn integer(column: &str) -> String {
    format!("typeof({column}) = 'integer'")
}

fn blob(column: &str, length: usize) -> String {
    format!("typeof({column}) = 'blob' AND length({column}) = {length}")
}

/// SQL that is true for a well-formed record. `length` does not load the field.
fn record_rule() -> String {
    let ciphertext = |column: &str| {
        format!(
            "typeof({column}) = 'blob' AND length({column}) BETWEEN 272 AND {MAX_CIPHERTEXT} \
             AND length({column}) % 256 = 16"
        )
    };
    let empty =
        ["key_nonce", "wrapped_key", "summary_nonce", "summary_ct", "secret_nonce", "secret_ct"]
            .map(|column| blob(column, 0))
            .join(" AND ");
    format!(
        "{} AND {} AND revision >= 1 AND {} AND kind IN (1, 2) AND {} AND ((state = 2 AND {empty}) \
         OR (state IN (0, 1) AND {} AND {} AND {} AND {} AND {} AND {}))",
        blob("item_id", 16),
        integer("revision"),
        integer("kind"),
        integer("state"),
        blob("key_nonce", 24),
        blob("wrapped_key", 48),
        blob("summary_nonce", 24),
        ciphertext("summary_ct"),
        blob("secret_nonce", 24),
        ciphertext("secret_ct"),
    )
}

fn read_record(row: &Row) -> rusqlite::Result<RecordRow> {
    let sealed = |nonce, ciphertext| -> rusqlite::Result<Sealed> {
        Ok(Sealed { nonce: row.get(nonce)?, ciphertext: row.get(ciphertext)? })
    };
    let out_of_range = rusqlite::Error::IntegralValueOutOfRange;
    let state = match row.get(3)? {
        0 => State::Live,
        1 => State::Trash,
        2 => State::Deleted,
        other => return Err(out_of_range(3, other)),
    };
    Ok(RecordRow {
        id: RecordId {
            item_id: row.get(0)?,
            revision: unsigned(row, 1)?,
            kind: match row.get(2)? {
                1 => Kind::Item,
                2 => Kind::Organiser,
                other => return Err(out_of_range(2, other)),
            },
            state,
        },
        body: match state {
            State::Deleted => None,
            _ => Some(RecordBody {
                key: sealed(4, 5)?,
                summary: sealed(6, 7)?,
                secret: sealed(8, 9)?,
            }),
        },
    })
}

fn insert_record(conn: &Connection, record: &RecordRow) -> Result<(), StoreError> {
    let sql = format!("INSERT INTO records ({RECORD_COLUMNS}) VALUES (?,?,?,?,?,?,?,?,?,?)");
    let mut insert = conn.prepare(&sql)?;
    let id = &record.id;
    let (item_id, revision) = (id.item_id, signed(id.revision)?);
    let (kind, state) = (id.kind as u8, id.state as u8);
    match &record.body {
        Some(RecordBody { key, summary, secret }) => insert.execute(params![
            item_id,
            revision,
            kind,
            state,
            key.nonce,
            key.ciphertext,
            summary.nonce,
            summary.ciphertext,
            secret.nonce,
            secret.ciphertext,
        ])?,
        None => {
            let empty: [u8; 0] = [];
            insert.execute(params![
                item_id, revision, kind, state, empty, empty, empty, empty, empty, empty
            ])?
        }
    };
    Ok(())
}

fn write_slots(conn: &Connection, slots: &[SlotRow; 2]) -> Result<(), StoreError> {
    for slot in slots {
        conn.execute(
            "INSERT INTO slots VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                slot.slot_type as u8,
                slot.kdf.memory_kib,
                slot.kdf.passes,
                slot.kdf.lanes,
                slot.salt,
                slot.check_value,
                slot.wrapped.nonce,
                slot.wrapped.ciphertext,
            ],
        )?;
    }
    Ok(())
}

fn one_row(changed: usize) -> Result<(), StoreError> {
    if changed == 1 { Ok(()) } else { Err(StoreError::Conflict) }
}

/// SQLite integers are signed, so larger values cannot be stored.
fn signed(value: u64) -> Result<i64, StoreError> {
    i64::try_from(value).map_err(|_| StoreError::Conflict)
}

fn unsigned(row: &Row, column: usize) -> rusqlite::Result<u64> {
    let value: i64 = row.get(column)?;
    u64::try_from(value).map_err(|_| rusqlite::Error::IntegralValueOutOfRange(column, value))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// These cannot be noticed by killing a process, only by a power cut or a disk image.
    #[test]
    fn durability_and_wiping_are_on() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("x");
        File::create(&path).unwrap();
        let conn = connect(&path, OpenFlags::SQLITE_OPEN_READ_WRITE).unwrap();
        for (name, expected) in [
            ("synchronous", 3),
            ("fullfsync", 1),
            ("secure_delete", 1),
            ("temp_store", 2),
            ("cell_size_check", 1),
        ] {
            let found: i64 = conn.pragma_query_value(None, name, |r| r.get(0)).unwrap();
            assert_eq!(found, expected, "{name}");
        }
        for (name, expected) in [("journal_mode", "delete"), ("locking_mode", "exclusive")] {
            let found: String = conn.pragma_query_value(None, name, |r| r.get(0)).unwrap();
            assert_eq!(found, expected, "{name}");
        }
    }
}
