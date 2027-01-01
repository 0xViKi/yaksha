#![no_main]

use libfuzzer_sys::fuzz_target;
use yaksha_crypto::RecoveryKey;

fuzz_target!(|text: &str| {
    if let Ok(key) = RecoveryKey::parse(text) {
        assert!(key.matches(&key.to_display()));
        assert!(key.matches(text));
    }
});
