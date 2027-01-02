#![no_main]

use libfuzzer_sys::fuzz_target;
use yaksha_browser::{PICTURE_LIMIT, parse_request, read_question};

/// What a browser sends, with the lengths in front.
fuzz_target!(|bytes: &[u8]| {
    let mut stream = bytes;
    while let Ok(Some(message)) = read_question(&mut stream) {
        assert!(message.len() <= PICTURE_LIMIT);
        let _ = parse_request(&message);
    }
    let _ = parse_request(bytes);
});
