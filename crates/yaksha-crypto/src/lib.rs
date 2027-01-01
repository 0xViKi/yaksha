//! Keys, password hashing and encryption for Yaksha.
//!
//! This crate only wraps published algorithms from the RustCrypto project. It is unaudited.
//! Nothing here returns key bytes, except through the `test-vectors` feature.
#![forbid(unsafe_code)]

use zeroize::Zeroize;

mod aead;
mod kdf;
mod key;
mod recovery;

#[cfg(feature = "test-vectors")]
pub use aead::seal_with_nonce;
pub use aead::{Sealed, open, seal, unwrap, wrap};
pub use kdf::{KdfParams, calibrate, password_secret};
pub use key::{Key32, Purpose, check_value, derive, manifest_mac, same};
pub use recovery::RecoveryKey;

/// Fills `buffer` from the operating system's random generator.
pub fn random_bytes(buffer: &mut [u8]) -> Result<(), CryptoError> {
    getrandom::fill(buffer).map_err(|_| CryptoError::Random)
}

/// Overwrites the stack that a function called just before this one used.
///
/// The cipher leaves the last blocks of the plaintext there, out of reach of its own wiping.
#[inline(never)]
pub(crate) fn wipe_used_stack() {
    let mut used = [0u8; 16 * 1024];
    used.zeroize();
    std::hint::black_box(&used);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum CryptoError {
    #[error("the operating system's random generator failed")]
    Random,
    #[error("the password settings are outside the allowed limits")]
    KdfLimits,
    #[error("there is not enough memory to check the password")]
    KdfMemory,
    #[error("the data could not be authenticated")]
    Authentication,
    #[error("the recovery key has a typing mistake")]
    RecoveryChecksum,
    #[error("the data is too large to encrypt")]
    TooLarge,
}
