#![no_main]

use libfuzzer_sys::fuzz_target;
use yaksha_vault::format::{pad, unpad};

fuzz_target!(|data: &[u8]| {
    // Only one encoding of each text is accepted.
    if let Ok(json) = unpad(data) {
        assert_eq!(pad(json).unwrap().as_slice(), data);
    }
});
