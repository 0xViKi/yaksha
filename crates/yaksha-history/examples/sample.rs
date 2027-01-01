//! Writes `samples/small.yaksha-history`, from which fuzzing starts. Everything in it is made up.

use std::path::Path;

use yaksha_crypto::KdfParams;
use yaksha_history::{History, Kind};
use yaksha_vault::{NewVault, Organiser};

fn main() {
    let folder = tempfile::tempdir().unwrap();
    let kdf = KdfParams { memory_kib: 65_536, passes: 3, lanes: 4 };
    let new = NewVault::prepare("made up words for tests", kdf).unwrap();
    let recovery = new.recovery_display();
    let mut vault = new.confirm(&recovery, &folder.path().join("v.yaksha")).unwrap();
    let path = Path::new("samples/small.yaksha-history");
    let mut history = History::create(path, vault.id(), &[7; 16]).unwrap();
    for made in 1..=3 {
        history.append(&vault, made, Kind::Manual, (made == 2).then_some("a note")).unwrap();
        vault.set_organiser(Organiser::default()).unwrap();
    }
    history.thin(&[1].into()).unwrap();
}
