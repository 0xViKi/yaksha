//! Choosing where things go during setup, and moving the vault later.

mod common;

use std::fs;
use std::path::PathBuf;

use common::{Home, NEW_PASSWORD, PASSWORD, code, login, names, titles};
use yaksha_app::{App, Code, Screen, SheetRisk, View};

fn folder(home: &Home, name: &str) -> PathBuf {
    let folder = home.path(name);
    fs::create_dir_all(&folder).unwrap();
    folder
}

fn key(app: &App) -> String {
    app.pending_key().unwrap().key.to_string()
}

#[test]
fn setup_uses_the_picked_folders() {
    let home = Home::new();
    let (vaults, backups) = (folder(&home, "my vaults"), folder(&home, "usb"));
    let mut app = home.start();
    let places = app.setup_places("Home").unwrap();
    assert!(places.vault.own && places.backups.own && places.same_disk);
    assert!(places.vault.path.ends_with("Home.yaksha"));

    app.set_setup_vault(Some(vaults.clone())).unwrap();
    app.set_setup_backups(Some(backups.clone())).unwrap();
    let places = app.setup_places("Home").unwrap();
    assert!(!places.vault.own && !places.backups.own);
    assert_eq!(places.vault.path, vaults.join("Home.yaksha").to_str().unwrap());

    // Nothing is saved before the key is typed back.
    app.create("Home", PASSWORD).unwrap();
    assert!(names(&vaults).is_empty() && names(&backups).is_empty());
    assert!(!home.path("config/settings.json").exists());
    let key = key(&app);
    app.confirm_key(&key).unwrap();
    assert_eq!(names(&vaults), ["Home.yaksha"]);
    assert!(home.files("data/vaults").is_empty());
    let job = app.backup_tick(0).unwrap();
    app.sent(job.run(), 0);
    assert_eq!(names(&backups).len(), 2, "the history and a full copy");

    drop(app);
    let mut app = home.start();
    app.unlock(PASSWORD).unwrap();
    assert_eq!(app.backups().unwrap().len(), 1);
}

#[test]
fn a_given_up_setup_is_forgotten() {
    let home = Home::new();
    let mut app = home.start();
    app.set_setup_vault(Some(folder(&home, "elsewhere"))).unwrap();
    app.set_setup_backups(Some(folder(&home, "usb"))).unwrap();
    app.start_setup();
    let places = app.setup_places("Home").unwrap();
    assert!(places.vault.own && places.backups.own);
}

#[test]
fn a_drive_that_is_gone_does_not_cost_the_key() {
    let home = Home::new();
    let usb = folder(&home, "usb");
    let mut app = home.start();
    app.set_setup_backups(Some(usb.clone())).unwrap();
    app.create("Home", PASSWORD).unwrap();
    let key = key(&app);
    fs::remove_dir(&usb).unwrap();
    assert_eq!(code(app.confirm_key(&key)), Code::MissingFile);
    assert_eq!(app.status().screen, Screen::ConfirmKey);
    assert!(home.files("data/vaults").is_empty());
    fs::create_dir(&usb).unwrap();
    app.confirm_key(&key).unwrap();
    assert_eq!(app.status().screen, Screen::Open);
}

#[test]
fn unusable_folders_are_refused_at_once() {
    let home = Home::new();
    let mut app = home.start();
    assert_eq!(code(app.set_setup_vault(Some(home.path("missing")))), Code::MissingFile);
    fs::write(home.path("file"), "").unwrap();
    assert!(app.set_setup_backups(Some(home.path("file"))).is_err());
    assert!(app.setup_places("Home").unwrap().vault.own);
}

#[test]
fn the_recovery_file_should_be_elsewhere() {
    let home = Home::new();
    let (usb, safe) = (folder(&home, "usb"), folder(&home, "safe"));
    let cloud = folder(&home, "Dropbox/notes");
    let mut app = home.start();
    assert!(app.hold_sheet(safe.join("key.txt")).is_err(), "there is no key yet");
    app.set_setup_backups(Some(usb.clone())).unwrap();
    app.create("Home", PASSWORD).unwrap();
    let mut risk = |file: PathBuf| app.hold_sheet(file).unwrap();
    let own = home.path("data/vaults/key.txt");
    assert_eq!(risk(own), Some(SheetRisk::BesideVault));
    fs::create_dir(usb.join("deeper")).unwrap();
    assert_eq!(risk(usb.join("deeper/key.txt")), Some(SheetRisk::InBackups));
    assert_eq!(risk(cloud.join("key.txt")), Some(SheetRisk::Synced));
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&usb, home.path("link")).unwrap();
        assert_eq!(risk(home.path("link/key.txt")), Some(SheetRisk::InBackups));
    }
    assert_eq!(risk(safe.join("key.txt")), None);
    assert_eq!(app.held_sheet(), Some(safe.join("key.txt")));
    assert_eq!(app.held_sheet(), None);
}

#[test]
fn a_vault_moves_with_everything_in_it() {
    let home = Home::new();
    let (mut app, key) = home.with_vault();
    app.save(&login("Library")).unwrap();
    let new = folder(&home, "new place");
    let old = home.path("data/vaults/Home.yaksha");
    assert!(app.move_vault(&home.path("data/vaults")).is_err(), "it is there already");
    app.move_vault(&new).unwrap();
    assert!(old.exists(), "the old file stays until the user decides");

    app.save(&login("Bakery")).unwrap();
    app.remove_moved_file().unwrap();
    assert!(!old.exists());
    assert!(app.remove_moved_file().is_err());

    drop(app);
    let mut app = home.start();
    assert!(app.status().vaults[0].location.ends_with("Home.yaksha"));
    app.unlock(PASSWORD).unwrap();
    assert!(!app.status().older_file);
    assert_eq!(titles(&app, View::All, ""), ["Bakery", "Library"]);
    drop(app);
    let mut app = home.start();
    app.recover(&key, NEW_PASSWORD).unwrap();
}

#[test]
fn a_failed_move_changes_nothing() {
    let home = Home::new();
    let (mut app, _) = home.with_vault();
    let new = folder(&home, "new place");
    fs::write(new.join("Home.yaksha"), "something else").unwrap();
    assert!(app.move_vault(&new).is_err());
    assert_eq!(code(app.move_vault(&home.path("missing"))), Code::MissingFile);
    assert!(app.remove_moved_file().is_err());
    app.save(&login("Library")).unwrap();
    assert_eq!(fs::read(new.join("Home.yaksha")).unwrap(), b"something else");
    // After locking, nobody asks about the old file any more, so it stays.
    app.move_vault(&folder(&home, "other")).unwrap();
    app.lock(yaksha_app::LockReason::User);
    app.unlock(PASSWORD).unwrap();
    assert!(app.remove_moved_file().is_err());
    assert!(home.path("data/vaults/Home.yaksha").exists());
}
