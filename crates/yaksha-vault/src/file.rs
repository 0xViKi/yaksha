//! Opening and making files with care. Vaults and histories share this.
//!
//! Files are untrusted. Opening one checks its shape without loading large fields, and changes
//! nothing.

use std::collections::BTreeSet;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::time::Duration;

use rusqlite::config::DbConfig;
use rusqlite::limits::Limit;
use rusqlite::{Connection, ErrorCode, OpenFlags, Row};
use yaksha_crypto::random_bytes;

pub use crate::claim::Claim;

/// SQLite's code for a file that needs its journal played back, but is open only for reading.
const READONLY_ROLLBACK: i32 = 776;
const BUSY_TIMEOUT: Duration = Duration::from_millis(1000);
/// No value or row in a valid file is this large, so SQLite refuses to load one that is.
const SQLITE_LENGTH_LIMIT: i32 = 3 * 1024 * 1024;
/// Every record takes more bytes than this, even a permanently deleted one.
pub(crate) const MIN_ROW: u64 = 16;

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

pub(crate) fn copy_bytes(mut from: File, mut to: File) -> Result<(), StoreError> {
    io::copy(&mut from, &mut to)?;
    Ok(to.sync_all()?)
}

/// SQLite would play a journal with this name into a new vault and ruin it. It is not removed
/// here, because it may be the only way to repair the vault it belongs to.
pub fn refuse_leftover_journal(path: &Path) -> Result<(), StoreError> {
    for suffix in ["-journal", "-wal"] {
        if beside(path, suffix).try_exists()? {
            return Err(StoreError::LeftoverJournal);
        }
    }
    Ok(())
}

/// The name SQLite uses for a file that belongs to the one at `path`.
pub(crate) fn beside(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    name.into()
}

/// Claims the name, runs `fill`, and removes the file again if that fails.
pub fn new_file<T>(
    path: &Path,
    fill: impl FnOnce(&Path) -> Result<T, StoreError>,
) -> Result<T, StoreError> {
    refuse_leftover_journal(path)?;
    File::create_new(path)?;
    fill(path).inspect_err(|_| remove_vault_file(path))
}

/// Removes a file this library just made, with its rollback journal.
pub fn remove_vault_file(path: &Path) {
    let _ = fs::remove_file(path);
    let _ = fs::remove_file(beside(path, "-journal"));
}

/// A file under a temporary name in the target folder. It is removed unless published.
pub struct PendingFile {
    pub path: PathBuf,
}

impl PendingFile {
    pub fn new(target: &Path) -> Result<Self, StoreError> {
        if target.try_exists()? {
            return Err(StoreError::AlreadyExists);
        }
        refuse_leftover_journal(target)?;
        Self::beside(target)
    }

    /// Picks an unused name in the same folder as `path`.
    pub fn beside(path: &Path) -> Result<Self, StoreError> {
        let name = format!(".yaksha-{}.tmp", random_name()?);
        Ok(Self { path: path.with_file_name(name) })
    }

    /// Gives the file its final name, without ever replacing another file.
    pub fn publish(self, target: &Path) -> Result<(), StoreError> {
        refuse_leftover_journal(target)?;
        // A hard link cannot replace a file, unlike a rename. `drop` removes the other name.
        match fs::hard_link(&self.path, target) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => return Err(e.into()),
            Err(_) => {
                // Some filesystems have no hard links. Claim the name first, then replace
                // the empty file made here.
                OpenOptions::new().write(true).create_new(true).open(target)?;
                fs::rename(&self.path, target).inspect_err(|_| {
                    let _ = fs::remove_file(target);
                })?;
            }
        }
        sync_folder(target)
    }
}

impl PendingFile {
    /// Gives the file the name of another one, which it replaces in one step.
    pub fn replace(self, target: &Path) -> Result<(), StoreError> {
        fs::rename(&self.path, target)?;
        sync_folder(target)
    }
}

/// Makes a new or changed file name survive a power cut, where the system allows it.
pub fn sync_folder(file: &Path) -> Result<(), StoreError> {
    #[cfg(unix)]
    {
        let folder = file.parent().filter(|p| !p.as_os_str().is_empty());
        fs::File::open(folder.unwrap_or(Path::new(".")))?.sync_all()?;
    }
    #[cfg(not(unix))]
    let _ = file;
    Ok(())
}

impl Drop for PendingFile {
    fn drop(&mut self) {
        remove_vault_file(&self.path);
    }
}

/// 32 hexadecimal digits.
fn random_name() -> Result<String, StoreError> {
    let mut bytes = [0u8; 16];
    random_bytes(&mut bytes).map_err(|_| StoreError::Io(io::ErrorKind::Other))?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

/// Checks identity and version from the raw header, before SQLite touches the file.
pub fn check_header(
    _: &Claim,
    path: &Path,
    application_id: u32,
    newest: u32,
    expected: u32,
) -> Result<(), StoreError> {
    let mut header = [0; 100];
    match File::open(path)?.read_exact(&mut header) {
        Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => return Err(StoreError::NotAVault),
        result => result?,
    }
    let integer = |at: usize| u32::from_be_bytes(header[at..at + 4].try_into().expect("4 bytes"));
    if !header.starts_with(b"SQLite format 3\0") || integer(68) != application_id {
        return Err(StoreError::NotAVault);
    }
    let version = integer(60);
    if version > newest {
        return Err(StoreError::NewerVersion);
    }
    // Bytes 18 and 19 are 1 for a rollback journal and 2 for a write-ahead log.
    if version != expected || header[18..20] != [1, 1] {
        return Err(StoreError::Malformed);
    }
    Ok(())
}

/// Connects with a limit on work, because even the settings below make SQLite read the file.
pub fn connect(path: &Path, flags: OpenFlags) -> Result<Connection, StoreError> {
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

/// Visits each page once, while a hostile file can make an ordinary read repeat pages almost
/// forever. It also matters for saving: a broken page structure could destroy good records.
pub fn check_structure(conn: &Connection) -> Result<(), StoreError> {
    let structure: String = conn.query_row("PRAGMA integrity_check(1)", [], |row| row.get(0))?;
    if structure == "ok" { Ok(()) } else { Err(StoreError::Malformed) }
}

pub fn lift_work_limit(conn: &mut Connection) -> Result<(), StoreError> {
    Ok(conn.progress_handler(0, None::<fn() -> bool>)?)
}

/// A table and the SQL that makes it. Its primary key gets an index with a fixed name, except
/// for a whole number.
pub type Table = (&'static str, &'static str, bool);

/// The tables must be exactly ours, so a file cannot bring its own triggers or views.
pub fn check_tables(conn: &Connection, tables: &[Table]) -> Result<(), StoreError> {
    let mut query = conn.prepare("SELECT type, name, tbl_name, sql FROM sqlite_schema LIMIT 20")?;
    let found = query
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, Option<String>>(3)?,
            ))
        })?
        .collect::<Result<BTreeSet<_>, _>>()?;
    let mut ours = BTreeSet::new();
    for (name, sql, index) in tables {
        ours.insert(("table".into(), (*name).into(), (*name).into(), Some((*sql).into())));
        if *index {
            let index = format!("sqlite_autoindex_{name}_1");
            ours.insert(("index".into(), index, (*name).into(), None));
        }
    }
    if found == ours { Ok(()) } else { Err(StoreError::Malformed) }
}

pub fn integer(column: &str) -> String {
    format!("typeof({column}) = 'integer'")
}

pub fn blob(column: &str, length: usize) -> String {
    format!("typeof({column}) = 'blob' AND length({column}) = {length}")
}

/// SQLite integers are signed, so larger values cannot be stored.
pub fn signed(value: u64) -> Result<i64, StoreError> {
    i64::try_from(value).map_err(|_| StoreError::Conflict)
}

pub fn unsigned(row: &Row, column: usize) -> rusqlite::Result<u64> {
    let value: i64 = row.get(column)?;
    u64::try_from(value).map_err(|_| rusqlite::Error::IntegralValueOutOfRange(column, value))
}
