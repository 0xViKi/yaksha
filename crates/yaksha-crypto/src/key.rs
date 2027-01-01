use hkdf::Hkdf;
use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;
use subtle::ConstantTimeEq;
use zeroize::Zeroizing;

use crate::{CryptoError, random_bytes, wipe_used_stack};

/// A 256-bit key. It is wiped when dropped and its bytes never leave this crate.
///
/// The bytes live on the heap, so moving the key does not leave copies on the stack.
pub struct Key32(Box<Zeroizing<[u8; 32]>>);

impl Key32 {
    pub fn generate() -> Result<Self, CryptoError> {
        let mut key = Self::zeroed();
        random_bytes(key.bytes_mut())?;
        Ok(key)
    }

    pub(crate) fn zeroed() -> Self {
        Self(Box::new(Zeroizing::new([0; 32])))
    }

    pub(crate) fn bytes(&self) -> &[u8; 32] {
        &self.0
    }

    pub(crate) fn bytes_mut(&mut self) -> &mut [u8; 32] {
        &mut self.0
    }

    #[cfg(feature = "test-vectors")]
    pub fn from_test_bytes(bytes: [u8; 32]) -> Self {
        Self(Box::new(Zeroizing::new(bytes)))
    }

    #[cfg(feature = "test-vectors")]
    pub fn expose_for_test(&self) -> &[u8; 32] {
        self.bytes()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Purpose {
    PasswordWrap,
    PasswordCheck,
    RecoveryWrap,
    RecoveryCheck,
    ItemWrap,
    Manifest,
    History,
    HistoryNote,
}

impl Purpose {
    fn info(self) -> &'static [u8] {
        match self {
            Self::PasswordWrap => b"yaksha/v1/password-wrap",
            Self::PasswordCheck => b"yaksha/v1/password-check",
            Self::RecoveryWrap => b"yaksha/v1/recovery-wrap",
            Self::RecoveryCheck => b"yaksha/v1/recovery-check",
            Self::ItemWrap => b"yaksha/v1/item-wrap",
            Self::Manifest => b"yaksha/v1/manifest",
            Self::History => b"yaksha/v1/history",
            Self::HistoryNote => b"yaksha/v1/history-note",
        }
    }
}

fn expand(input: &Key32, vault_id: &[u8; 16], purpose: Purpose, out: &mut [u8; 32]) {
    Hkdf::<Sha256>::new(Some(vault_id), input.bytes())
        .expand(purpose.info(), out)
        .expect("32 bytes is a valid HKDF-SHA-256 output length");
    wipe_used_stack();
}

/// Derives the key for one purpose.
pub fn derive(input: &Key32, vault_id: &[u8; 16], purpose: Purpose) -> Key32 {
    let mut key = Key32::zeroed();
    expand(input, vault_id, purpose, key.bytes_mut());
    key
}

/// Derives the public value that ties a slot to one key.
///
/// # Panics
///
/// If `purpose` is not one of the two check purposes, because the result is not secret.
pub fn check_value(input: &Key32, vault_id: &[u8; 16], purpose: Purpose) -> [u8; 32] {
    assert!(
        matches!(purpose, Purpose::PasswordCheck | Purpose::RecoveryCheck),
        "check purposes only"
    );
    let mut value = [0; 32];
    expand(input, vault_id, purpose, &mut value);
    value
}

/// HMAC-SHA-256 under the manifest key or the history key.
pub fn manifest_mac(key: &Key32, message: &[u8]) -> [u8; 32] {
    let mut mac = Hmac::<Sha256>::new_from_slice(key.bytes()).expect("HMAC accepts any key length");
    mac.update(message);
    mac.finalize().into_bytes().into()
}

/// Compares two values in constant time.
pub fn same(a: &[u8; 32], b: &[u8; 32]) -> bool {
    a.ct_eq(b).into()
}
