use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;
use yaksha_crypto::KdfParams;
use yaksha_samples::{NotSeen, describe};
use yaksha_vault::{Recovery, Vault};

fn samples() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../samples")
}

fn expected() -> Value {
    serde_json::from_slice(&fs::read(samples().join("expected.json")).unwrap()).unwrap()
}

#[test]
fn samples_open() {
    let expected = expected();
    assert_eq!(expected.as_object().unwrap().len(), 3);
    let folder = tempfile::tempdir().unwrap();
    for (name, expected) in expected.as_object().unwrap() {
        // Work on a copy, because opening a vault locks it.
        let path = folder.path().join(name);
        fs::copy(samples().join(name), &path).unwrap();
        let password = expected["password"].as_str().unwrap();
        assert_eq!(describe(&path, password).unwrap(), expected["content"], "{name}");

        let recovery = expected["recovery_key"].as_str().unwrap();
        let kdf = KdfParams { memory_kib: 65_536, passes: 3, lanes: 4 };
        let recovery = Recovery::begin(&path, recovery, "test only: reset password", kdf).unwrap();
        let shown = recovery.recovery_display();
        recovery.finish(&shown).unwrap().lock();
        let mut content = describe(&path, "test only: reset password").unwrap();
        content["generation"] = expected["content"]["generation"].clone();
        assert_eq!(content, expected["content"], "{name} after recovery");
    }
}

#[test]
fn samples_cover_what_they_promise() {
    let expected = expected();
    let content = |name: &str| expected[name]["content"].clone();
    let count = |value: &Value| value.as_array().unwrap().len();

    let basic = content("basic.yaksha");
    let mut types: Vec<_> = basic["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["revisions"][0]["summary"]["type"].as_str().unwrap())
        .collect();
    types.sort_unstable();
    assert_eq!(types, ["api_key", "custom", "login", "note"]);

    let history = content("history.yaksha");
    assert_eq!((count(&history["items"]), count(&history["deleted"])), (2, 1));
    assert!(history["items"].as_array().unwrap().iter().any(|i| i["state"] == "trash"));
    assert!(history["items"].as_array().unwrap().iter().any(|i| count(&i["revisions"]) == 4));

    let replaced = &expected["replaced.yaksha"];
    assert!(count(&replaced["content"]["items"]) > 0);
    let old = replaced["old_password"].as_str().unwrap();
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("replaced.yaksha");
    fs::copy(samples().join("replaced.yaksha"), &path).unwrap();
    assert!(Vault::open(&path, old, &NotSeen).is_err());
}
