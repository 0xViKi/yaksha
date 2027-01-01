//! Opens arbitrary history files and reads everything in them without the keys. Start it with
//! `samples/` as a corpus.
#![no_main]

use std::cell::RefCell;
use std::fs;

use libfuzzer_sys::fuzz_target;
use tempfile::TempDir;
use yaksha_history::History;

thread_local! {
    static FOLDER: RefCell<TempDir> = RefCell::new(tempfile::tempdir().unwrap());
}

fuzz_target!(|data: &[u8]| {
    FOLDER.with_borrow(|folder| {
        let path = folder.path().join("fuzz.yaksha-history");
        fs::write(&path, data).unwrap();
        let Ok(mut history) = History::open(&path) else { return };
        let checked = history.check(None).is_ok();
        let differences = history.differences();
        let left: Vec<u64> =
            history.snapshots().iter().filter(|s| !s.thinned).map(|s| s.sequence).collect();
        for sequence in &left {
            let target = folder.path().join("rebuilt.yaksha");
            let _ = fs::remove_file(&target);
            let rebuilt = history.rebuild(*sequence, &target);
            let current = history.current(*sequence);
            assert!(!checked || (rebuilt.is_ok() && current.is_ok() && differences.is_ok()));
        }
        // After thinning, what is left must still hold.
        let thinned = history.thin(&left.into_iter().collect());
        assert!(!checked || (thinned.is_ok() && history.check(None).is_ok()));
    });
});
