use std::time::{Duration, Instant};

use argon2::{Algorithm, Argon2, Block, Params, Version};
use unicode_normalization::UnicodeNormalization;
use zeroize::{Zeroize, Zeroizing};

use crate::{CryptoError, Key32, wipe_used_stack};

/// Argon2id settings. They come from an untrusted file, so they are checked before use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KdfParams {
    pub memory_kib: u32,
    pub passes: u32,
    pub lanes: u32,
}

impl KdfParams {
    /// Checks the limits for both creating and opening a vault.
    pub fn check(&self) -> Result<(), CryptoError> {
        let allowed = (65_536..=1_048_576).contains(&self.memory_kib)
            && (3..=16).contains(&self.passes)
            && (4..=8).contains(&self.lanes);
        if allowed { Ok(()) } else { Err(CryptoError::KdfLimits) }
    }
}

/// Turns a master password into a secret with Argon2id, after converting it to Unicode NFC.
pub fn password_secret(
    password: &str,
    salt: &[u8; 16],
    p: &KdfParams,
) -> Result<Key32, CryptoError> {
    p.check()?;
    let params = Params::new(p.memory_kib, p.passes, p.lanes, Some(32))
        .map_err(|_| CryptoError::KdfLimits)?;

    let mut memory = Vec::new();
    memory.try_reserve_exact(params.block_count()).map_err(|_| CryptoError::KdfMemory)?;
    memory.resize(params.block_count(), Block::default());

    let password = nfc(password);
    let mut secret = Key32::zeroed();
    let result = Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password_into_with_memory(
            password.as_bytes(),
            salt,
            secret.bytes_mut(),
            memory.as_mut_slice(),
        );
    memory.iter_mut().for_each(Zeroize::zeroize);
    wipe_used_stack();
    result.map_err(|_| CryptoError::KdfLimits)?;
    Ok(secret)
}

/// Converts to NFC in a buffer of the exact size, so growing it leaves no stray copies.
pub(crate) fn nfc(text: &str) -> Zeroizing<String> {
    let length = text.nfc().map(char::len_utf8).sum();
    let mut out = Zeroizing::new(String::with_capacity(length));
    out.extend(text.nfc());
    out
}

/// Picks settings for a new vault: 256 MiB, 4 lanes, and enough passes for about one second.
pub fn calibrate() -> KdfParams {
    const TARGET: Duration = Duration::from_secs(1);
    let base = KdfParams { memory_kib: 262_144, passes: 3, lanes: 4 };
    let started = Instant::now();
    if password_secret("calibration only", &[0; 16], &base).is_err() {
        return base;
    }
    let per_pass = started.elapsed().as_secs_f64() / f64::from(base.passes);
    let passes = (TARGET.as_secs_f64() / per_pass).round();
    KdfParams { passes: passes.clamp(3.0, 16.0) as u32, ..base }
}
