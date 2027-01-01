use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

use crate::{CryptoError, Key32, same};

const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
const SYMBOLS: usize = 56;
const GROUP: usize = 4;

/// A random key the user keeps on paper. It opens the vault without the master password.
pub struct RecoveryKey(Key32);

impl RecoveryKey {
    pub fn generate() -> Result<Self, CryptoError> {
        Key32::generate().map(Self)
    }

    /// The key and its checksum in Crockford Base32, as 14 groups of 4.
    pub fn to_display(&self) -> Zeroizing<String> {
        let mut bytes = Zeroizing::new([0u8; 35]);
        bytes[..32].copy_from_slice(self.0.bytes());
        bytes[32..].copy_from_slice(&checksum(&self.0));

        let mut text = Zeroizing::new(String::with_capacity(SYMBOLS + SYMBOLS / GROUP));
        for symbol in 0..SYMBOLS {
            if symbol > 0 && symbol % GROUP == 0 {
                text.push('-');
            }
            let value = (0..5).fold(0, |value, offset| {
                let bit = symbol * 5 + offset;
                value << 1 | (bytes[bit / 8] >> (7 - bit % 8)) & 1
            });
            text.push(char::from(ALPHABET[usize::from(value)]));
        }
        text
    }

    /// Reads a typed key. Case, spaces and dashes are ignored, `O` means `0`, and `I` and `L`
    /// mean `1`.
    pub fn parse(text: &str) -> Result<Self, CryptoError> {
        let mut bytes = Zeroizing::new([0u8; 35]);
        let mut symbols = 0;
        for c in text.chars().filter(|c| *c != '-' && !c.is_whitespace()) {
            let c = match c.to_ascii_uppercase() {
                'O' => '0',
                'I' | 'L' => '1',
                other => other,
            };
            let value = ALPHABET
                .iter()
                .position(|a| char::from(*a) == c)
                .filter(|_| symbols < SYMBOLS)
                .ok_or(CryptoError::RecoveryChecksum)?;
            for offset in 0..5 {
                let bit = symbols * 5 + offset;
                bytes[bit / 8] |= ((value >> (4 - offset)) as u8 & 1) << (7 - bit % 8);
            }
            symbols += 1;
        }
        let mut key = Key32::zeroed();
        key.bytes_mut().copy_from_slice(&bytes[..32]);
        if symbols != SYMBOLS || checksum(&key) != bytes[32..] {
            return Err(CryptoError::RecoveryChecksum);
        }
        Ok(Self(key))
    }

    /// Whether `typed` is this key.
    pub fn matches(&self, typed: &str) -> bool {
        Self::parse(typed).is_ok_and(|typed| same(typed.0.bytes(), self.0.bytes()))
    }

    pub fn as_key(&self) -> &Key32 {
        &self.0
    }

    #[cfg(feature = "test-vectors")]
    pub fn from_test_key(key: Key32) -> Self {
        Self(key)
    }
}

/// Catches typing mistakes. It does not protect against anyone who chose the key on purpose.
fn checksum(key: &Key32) -> [u8; 3] {
    let hash = Sha256::new()
        .chain_update(b"yaksha/v1/recovery-checksum")
        .chain_update(key.bytes())
        .finalize();
    [hash[0], hash[1], hash[2]]
}
