use serde::Serialize;
use yaksha_crypto::CryptoError;
use yaksha_vault::VaultError;
use yaksha_vault::store::StoreError;

use crate::page_types;

page_types! {
    /// What went wrong, for the page to act on.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
    #[serde(rename_all = "snake_case")]
    pub enum Code {
        WrongPassword,
        WrongRecoveryKey,
        KeyMismatch,
        Wait,
        WeakPassword,
        Locked,
        MissingFile,
        Damaged,
        InUse,
        Changed,
        Invalid,
        Other,
    }

    /// An error in words the user can act on. It never holds vault content or a file path.
    #[derive(Debug, Clone, PartialEq, Eq, Serialize, thiserror::Error)]
    #[error("{message}")]
    pub struct AppError {
        pub code: Code,
        pub message: String,
        /// Seconds to wait before the next try.
        pub wait: Option<u32>,
    }
}

impl AppError {
    pub fn new(code: Code, message: impl Into<String>) -> Self {
        Self { code, message: message.into(), wait: None }
    }

    pub(crate) fn invalid(message: &str) -> Self {
        Self::new(Code::Invalid, message)
    }

    pub(crate) fn locked() -> Self {
        Self::new(Code::Locked, "The vault is locked.")
    }
}

/// SQLite's code for a file that may not be written, without its extended part.
const READ_ONLY: i32 = 8;

impl From<VaultError> for AppError {
    fn from(error: VaultError) -> Self {
        use std::io::ErrorKind::{PermissionDenied, ReadOnlyFilesystem};
        let (code, message) = match error {
            VaultError::WrongPasswordOrDamagedSlot => {
                (Code::WrongPassword, "That isn't the master password for this vault.")
            }
            VaultError::WrongRecoveryOrDamagedSlot => (
                Code::WrongRecoveryKey,
                "That recovery key doesn't open this vault. Check that it is the newest one.",
            ),
            VaultError::Crypto(CryptoError::RecoveryChecksum) => (
                Code::WrongRecoveryKey,
                "The recovery key has a typing mistake. It is 14 groups of 4 characters.",
            ),
            VaultError::RecoveryMismatch => {
                (Code::KeyMismatch, "This doesn't match the recovery key shown.")
            }
            VaultError::DamagedOrModified | VaultError::Store(StoreError::Malformed) => (
                Code::Damaged,
                "This vault file is damaged or was changed outside Yaksha. Restore a backup.",
            ),
            VaultError::InUse => {
                (Code::InUse, "This vault is open in another program. Close it there first.")
            }
            VaultError::NewerVersion => {
                (Code::Other, "This vault was made by a newer version of Yaksha. Update the app.")
            }
            VaultError::Password(problem) => {
                let text = problem.to_string();
                let mut letters = text.chars();
                let first = letters.next().map(|c| c.to_ascii_uppercase());
                let text: String = first.into_iter().chain(letters).chain(['.']).collect();
                return Self::new(Code::WeakPassword, text);
            }
            VaultError::TooLarge => (Code::Invalid, "This is too large. An item can hold 1 MB."),
            VaultError::Changed => {
                (Code::Changed, "This item changed since you opened it. Open it again to edit it.")
            }
            VaultError::NotFound => (Code::Invalid, "That item is no longer there."),
            VaultError::Crypto(CryptoError::KdfMemory) => (
                Code::Other,
                "There isn't enough free memory to check the password. Close some programs.",
            ),
            VaultError::Store(StoreError::NotFound) => (
                Code::MissingFile,
                "The vault file isn't where it was. Reconnect its drive, find the file, or restore a backup.",
            ),
            VaultError::Store(StoreError::NotAVault) => {
                (Code::Damaged, "This file isn't a Yaksha vault.")
            }
            VaultError::Store(StoreError::AlreadyExists) => {
                (Code::Other, "A file with this name already exists.")
            }
            VaultError::Store(StoreError::DiskFull) => {
                (Code::Other, "The disk is full. Nothing was changed.")
            }
            VaultError::Store(StoreError::Interrupted) => (
                Code::Other,
                "This file was interrupted while saving. Open it as a vault once, then try again.",
            ),
            VaultError::Store(StoreError::LeftoverJournal) => (
                Code::Other,
                "A leftover file ending in “-journal” is in the way. Move both files to a new folder.",
            ),
            VaultError::Store(StoreError::Database(code)) if code & 0xff == READ_ONLY => {
                (Code::Other, "Yaksha isn't allowed to change this file.")
            }
            VaultError::Store(StoreError::Io(PermissionDenied | ReadOnlyFilesystem)) => {
                (Code::Other, "Yaksha isn't allowed to read or write in that folder.")
            }
            VaultError::InvalidContent | VaultError::WrongState => {
                (Code::Invalid, "Yaksha can't save this. Open the item again and retry.")
            }
            other => return Self::new(Code::Other, format!("Something went wrong: {other}.")),
        };
        Self::new(code, message)
    }
}

impl From<CryptoError> for AppError {
    fn from(error: CryptoError) -> Self {
        VaultError::from(error).into()
    }
}
