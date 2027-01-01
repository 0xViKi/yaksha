mod common;

use std::fs;

use common::{Home, NEW_PASSWORD, PASSWORD, code, login, titles};
use yaksha_app::{App, BackupKind, BackupSource, Code, LockReason, Notice, View};

/// The real time plus an offset, because the vault uses the real clock.
fn at(seconds: i64) -> i64 {
    std::time::UNIX_EPOCH.elapsed().unwrap().as_secs() as i64 + seconds
}

fn newest(app: &App) -> BackupSource {
    BackupSource::Listed(app.backups().unwrap()[0].file.clone())
}

#[test]
fn backups_follow_changes() {
    let home = Home::new();
    let (mut app, _) = home.with_vault();
    assert!(app.backup_if_due(at(0)), "a new vault has no backup yet");
    assert!(!app.backup_if_due(at(5000)), "nothing changed");
    app.save(&login("Library")).unwrap();
    assert!(!app.backup_if_due(at(800)), "too soon");
    assert!(app.backup_if_due(at(1000)));
    assert_eq!(app.backups().unwrap().len(), 2);
    assert!(app.status().backup.last.is_some());

    app.save(&login("Museum")).unwrap();
    app.lock(LockReason::User);
    assert!(!app.backup_if_due(at(9000)), "locked");
    app.unlock(PASSWORD).unwrap();
    assert!(app.backup_if_due(at(9000)), "the change before locking is backed up now");

    app.save(&login("Zoo")).unwrap();
    let off = yaksha_app::Preferences { automatic_backups: false, ..app.preferences().clone() };
    app.update_preferences(off).unwrap();
    assert!(!app.backup_if_due(at(99_000)));
    app.backup_now().unwrap();
    assert!(app.backups().unwrap().iter().any(|backup| backup.kind == BackupKind::Manual));
}

#[test]
fn old_backups_go_and_other_files_stay() {
    let home = Home::new();
    let (mut app, _) = home.with_vault();
    app.backup_if_due(at(0));
    let folder = home.path("data/backups");
    let made = app.backups().unwrap()[0].file.clone();
    let stamp = made.split(' ').nth(3).unwrap();
    let year = |file: &str| file.replace(stamp, "2001-01-01");
    let manual = made.replace("auto", "manual");
    let other = made.replace("Home backup ", "Home backup f");
    for file in [year(&made), year(&manual), year(&other), "2001 auto.yaksha".into()] {
        fs::write(folder.join(file), "old").unwrap();
    }
    app.save(&login("Library")).unwrap();
    app.backup_if_due(at(1000));
    let left = home.files("data/backups");
    assert!(!left.contains(&year(&made)));
    assert!(left.contains(&year(&manual)) && left.contains(&year(&other)));
    assert_eq!(left.len(), 5);
}

#[test]
fn a_missing_folder_warns_but_does_not_stop_work() {
    let home = Home::new();
    let (mut app, _) = home.with_vault();
    let drive = home.path("drive");
    fs::create_dir(&drive).unwrap();
    app.set_backup_folder(Some(drive.clone())).unwrap();
    app.backup_if_due(at(0));
    assert_eq!(app.backups().unwrap().len(), 1);

    fs::remove_dir_all(&drive).unwrap();
    app.save(&login("Library")).unwrap();
    assert!(app.backup_if_due(at(1000)));
    assert!(app.status().backup.problem.unwrap().contains("drive"));
    assert!(!drive.exists(), "a folder is not made where a drive should be");
    assert_eq!(code(app.backups()), Code::MissingFile);
    assert!(!app.backup_if_due(at(1030)), "waits before trying again");

    fs::create_dir(&drive).unwrap();
    assert!(app.backup_if_due(at(1100)));
    assert_eq!(app.status().backup.problem, None);
}

#[test]
fn testing_a_backup_leaves_nothing_behind() {
    let home = Home::new();
    let (mut app, key) = home.with_vault();
    app.save(&login("Library")).unwrap();
    app.backup_now().unwrap();
    let source = newest(&app);
    let report = app.test_backup(&source, PASSWORD, false).unwrap();
    assert_eq!(report.items, 1);
    assert!(report.last_modified.is_some());
    assert_eq!(app.test_backup(&source, &key, true).unwrap(), report);
    assert_eq!(code(app.test_backup(&source, NEW_PASSWORD, false)), Code::WrongPassword);
    // The open vault has a journal beside it.
    assert_eq!(home.files("data/vaults"), ["Home.yaksha", "Home.yaksha-journal"]);
    app.lock(LockReason::User);
    assert_eq!(home.files("data/vaults"), ["Home.yaksha"]);

    for outside in ["../vaults/Home.yaksha", "missing"] {
        let outside = BackupSource::Listed(outside.into());
        assert_eq!(code(app.test_backup(&outside, PASSWORD, false)), Code::MissingFile);
    }
    app.pick_backup(home.path("nothing here"));
    assert_eq!(code(app.test_backup(&BackupSource::Picked, PASSWORD, false)), Code::MissingFile);
}

#[test]
fn restoring_makes_a_second_vault() {
    let home = Home::new();
    let (mut app, _) = home.with_vault();
    app.save(&login("Library")).unwrap();
    app.backup_now().unwrap();
    app.save(&login("Museum")).unwrap();
    let source = newest(&app);
    assert_eq!(code(app.restore_backup(&source, PASSWORD, false)), Code::Invalid, "lock first");
    app.lock(LockReason::User);
    app.restore_backup(&source, PASSWORD, false).unwrap();

    let status = app.status();
    assert_eq!((status.notice, status.vaults.len()), (Some(Notice::Restored), 2));
    assert!(status.vaults[status.current as usize].name.starts_with("Home (restored 20"));
    app.unlock(PASSWORD).unwrap();
    assert!(!app.status().older_file, "the user chose an older vault");
    assert_eq!(titles(&app, View::All, ""), ["Library"]);
    app.lock(LockReason::User);
    app.select_vault(0).unwrap();
    app.unlock(PASSWORD).unwrap();
    assert_eq!(titles(&app, View::All, ""), ["Library", "Museum"]);
}

/// A new computer, a backup file, a forgotten password and a recovery key.
#[test]
fn a_backup_and_the_recovery_key_are_enough() {
    let home = Home::new();
    let (mut app, key) = home.with_vault();
    app.save(&login("Library")).unwrap();
    app.backup_now().unwrap();
    let file = home.path("data/backups").join(&app.backups().unwrap()[0].file);

    let other = Home::new();
    let mut app = other.start();
    app.pick_backup(file);
    assert!(app.status().backup.picked.unwrap().starts_with("Home backup "));
    app.restore_backup(&BackupSource::Picked, &key, true).unwrap();
    app.recover(&key, NEW_PASSWORD).unwrap();
    let new_key = app.pending_key().unwrap().key.to_string();
    app.confirm_key(&new_key).unwrap();
    assert_eq!(titles(&app, View::All, ""), ["Library"]);
}

#[test]
fn leftovers_of_a_crash_are_removed() {
    let home = Home::new();
    drop(home.with_vault());
    let vaults = home.path("data/vaults");
    fs::write(vaults.join(format!(".yaksha-{}.tmp", "0a".repeat(16))), "").unwrap();
    fs::write(vaults.join(".yaksha-notes.tmp"), "").unwrap();
    fs::create_dir(vaults.join(".test-abc")).unwrap();
    home.start();
    assert_eq!(home.files("data/vaults"), [".yaksha-notes.tmp", "Home.yaksha"]);
}
