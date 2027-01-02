#![no_main]

use libfuzzer_sys::fuzz_target;
use yaksha_browser::{LIMIT, parse_request, read_frame};

/// What a browser sends, with the lengths in front.
fuzz_target!(|bytes: &[u8]| {
    let mut stream = bytes;
    while let Ok(Some(message)) = read_frame(&mut stream) {
        assert!(message.len() <= LIMIT);
        let _ = parse_request(&message);
    }
    let _ = parse_request(bytes);
});
