use chacha20poly1305::aead::{Aead, Payload};
use chacha20poly1305::{KeyInit, XChaCha20Poly1305};
use zeroize::Zeroizing;

use crate::{CryptoError, Key32, random_bytes, wipe_used_stack};

/// An XChaCha20-Poly1305 ciphertext, with its tag at the end, and the nonce it used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sealed {
    pub nonce: [u8; 24],
    pub ciphertext: Vec<u8>,
}

/// Encrypts with a new random nonce and ties the result to `aad`.
pub fn seal(key: &Key32, aad: &[u8], plaintext: &[u8]) -> Result<Sealed, CryptoError> {
    let mut nonce = [0; 24];
    random_bytes(&mut nonce)?;
    encrypt(key, nonce, aad, plaintext)
}

#[cfg(feature = "test-vectors")]
pub fn seal_with_nonce(
    key: &Key32,
    nonce: [u8; 24],
    aad: &[u8],
    plaintext: &[u8],
) -> Result<Sealed, CryptoError> {
    encrypt(key, nonce, aad, plaintext)
}

fn encrypt(
    key: &Key32,
    nonce: [u8; 24],
    aad: &[u8],
    plaintext: &[u8],
) -> Result<Sealed, CryptoError> {
    let result = XChaCha20Poly1305::new(key.bytes().into())
        .encrypt(&nonce.into(), Payload { msg: plaintext, aad });
    wipe_used_stack();
    let ciphertext = result.map_err(|_| CryptoError::TooLarge)?;
    Ok(Sealed { nonce, ciphertext })
}

/// Decrypts. Any change to the key, `aad`, nonce or ciphertext is an error.
pub fn open(key: &Key32, aad: &[u8], sealed: &Sealed) -> Result<Zeroizing<Vec<u8>>, CryptoError> {
    let result = XChaCha20Poly1305::new(key.bytes().into())
        .decrypt(&sealed.nonce.into(), Payload { msg: &sealed.ciphertext, aad });
    wipe_used_stack();
    result.map(Zeroizing::new).map_err(|_| CryptoError::Authentication)
}

/// Encrypts one key under another.
pub fn wrap(key: &Key32, aad: &[u8], inner: &Key32) -> Result<Sealed, CryptoError> {
    seal(key, aad, inner.bytes())
}

/// Decrypts a wrapped key.
pub fn unwrap(key: &Key32, aad: &[u8], sealed: &Sealed) -> Result<Key32, CryptoError> {
    let plaintext = open(key, aad, sealed)?;
    if plaintext.len() != 32 {
        return Err(CryptoError::Authentication);
    }
    let mut inner = Key32::zeroed();
    inner.bytes_mut().copy_from_slice(&plaintext);
    Ok(inner)
}
