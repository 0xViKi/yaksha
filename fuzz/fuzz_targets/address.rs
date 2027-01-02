#![no_main]

use libfuzzer_sys::fuzz_target;
use yaksha_browser::Site;

fuzz_target!(|text: &str| {
    // Only one `www.` makes no difference, so a second one would be dropped here.
    if let Some(page) = Site::page(text).filter(|page| !page.name().starts_with("www.")) {
        // What is shown is the whole address as far as it matters.
        let scheme = if page.is_encrypted() { "https" } else { "http" };
        assert_eq!(Site::page(&format!("{scheme}://{}/", page.name())), Some(page));
    }
    let _ = Site::saved(text);
});
