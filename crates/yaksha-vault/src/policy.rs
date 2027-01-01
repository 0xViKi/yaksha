//! Rules for a new master password. They are not applied when opening a vault.

use unicode_normalization::UnicodeNormalization;
use zeroize::Zeroizing;

const MIN_CHARS: usize = 12;
const MAX_BYTES: usize = 1024;
/// Sorted by code point, lowercase and NFC.
const COMMON: &str = include_str!("../data/common-passwords.txt");

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum PasswordProblem {
    #[error("use at least 12 characters")]
    TooShort,
    #[error("use at most 1,024 bytes")]
    TooLong,
    #[error("this password is on a list of common passwords")]
    Common,
    #[error("choose a password this vault does not use now")]
    Unchanged,
}

pub fn check_new_password(password: &str) -> Result<(), PasswordProblem> {
    let (mut chars, mut bytes, mut lowercase_bytes) = (0, 0, 0);
    for c in password.nfc() {
        chars += 1;
        bytes += c.len_utf8();
        lowercase_bytes += c.to_lowercase().map(char::len_utf8).sum::<usize>();
    }
    if chars < MIN_CHARS {
        return Err(PasswordProblem::TooShort);
    }
    if bytes > MAX_BYTES {
        return Err(PasswordProblem::TooLong);
    }
    let mut lowercase = Zeroizing::new(String::with_capacity(lowercase_bytes));
    lowercase.extend(password.nfc().flat_map(char::to_lowercase));
    if COMMON.lines().any(|common| common == *lowercase) {
        return Err(PasswordProblem::Common);
    }
    Ok(())
}
