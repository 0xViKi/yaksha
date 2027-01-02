mod common;

use std::fs;
use std::path::{Path, PathBuf};

use common::{Home, NEW_PASSWORD, PASSWORD, code, login, names, rows, titles};
use yaksha_app::{
    App, Attention, BackupKind, BackupSource, Change, Code, Found, HistoryNotice, LockReason,
    Notice, Now, PlaceProblem, PlaceView, PlaceWarning, View,
};

const DAY: i64 = 86_400;

/// The real time plus an offset, because the vault uses the real clock.
fn at(seconds: i64) -> i64 {
    std::time::UNIX_EPOCH.elapsed().unwrap().as_secs() as i64 + seconds
}

/// What the app does by itself every second, until there is nothing left to do.
fn tick(app: &mut App, now: i64) {
    for _ in 0..4 {
        let Some(job) = app.backup_tick(now) else { return };
        let sent = job.run();
        app.sent(sent, now);
    }
    panic!("it never comes to rest");
}

fn place(app: &App, index: usize) -> PlaceView {
    app.status().backup.places.into_iter().nth(index).unwrap()
}

/// A vault with a second place on a drive.
fn with_drive() -> (Home, App, PathBuf, String) {
    let home = Home::new();
    let (mut app, key) = home.with_vault();
    let drive = home.path("drive");
    fs::create_dir(&drive).unwrap();
    app.add_place(drive.clone()).unwrap();
    app.save(&login("Library")).unwrap();
    tick(&mut app, at(0));
    (home, app, drive, key)
}

fn unplug(drive: &Path) -> PathBuf {
    let away = drive.with_extension("away");
    fs::rename(drive, &away).unwrap();
    away
}

/// The history file in a folder.
fn history_in(folder: &Path) -> PathBuf {
    let found = names(folder).into_iter().find(|name| name.ends_with(".yaksha-history")).unwrap();
    folder.join(found)
}

#[test]
fn snapshots_follow_changes() {
    let home = Home::new();
    let (mut app, _) = home.with_vault();
    tick(&mut app, at(0));
    assert_eq!(app.snapshots().unwrap().len(), 1, "a new vault gets one at once");
    tick(&mut app, at(5000));
    assert_eq!(app.snapshots().unwrap().len(), 1, "nothing changed");

    app.save(&login("Library")).unwrap();
    tick(&mut app, at(5001));
    tick(&mut app, at(5059));
    assert_eq!(app.snapshots().unwrap().len(), 1, "the user may still be busy");
    tick(&mut app, at(5061));
    let snapshots = app.snapshots().unwrap();
    assert_eq!((snapshots.len(), snapshots[0].changed, snapshots[0].items), (2, Some(1), 1));
    assert_eq!(snapshots[1].changed, None);
    assert_ne!(snapshots[0].fingerprint, snapshots[1].fingerprint);

    for i in 0..32 {
        app.save(&login(&format!("Shop {i}"))).unwrap();
        tick(&mut app, at(6000 + i * 30));
    }
    assert_eq!(app.snapshots().unwrap().len(), 3, "at least every 15 minutes");

    app.save(&login("Zoo")).unwrap();
    app.lock(LockReason::User);
    tick(&mut app, at(9000));
    assert_eq!(app.snapshots().unwrap().len(), 3, "locked, but the list can be read");
    app.unlock(PASSWORD).unwrap();
    tick(&mut app, at(9001));
    tick(&mut app, at(9100));
    assert_eq!(app.snapshots().unwrap().len(), 4, "the change before locking");

    let off = yaksha_app::Preferences { automatic_backups: false, ..app.preferences().clone() };
    app.update_preferences(off).unwrap();
    app.save(&login("Park")).unwrap();
    tick(&mut app, at(99_000));
    tick(&mut app, at(99_999));
    assert_eq!(app.snapshots().unwrap().len(), 4);
    app.take_snapshot(" before the move ", at(100_000)).unwrap();
    let newest = &app.snapshots().unwrap()[0];
    assert!(newest.manual && newest.note.as_ref().unwrap().as_str() == "before the move");
    assert_eq!(code(app.take_snapshot(&"x".repeat(201), at(100_001))), Code::Invalid);
    app.lock(LockReason::User);
    assert!(app.snapshots().unwrap()[0].note.is_none(), "notes are encrypted");
}

#[test]
fn old_snapshots_and_copies_thin_out() {
    let home = Home::new();
    let (mut app, _) = home.with_vault();
    app.take_snapshot("keep", at(0)).unwrap();
    for hour in 1..=72 {
        app.save(&login(&format!("Item {hour}"))).unwrap();
        tick(&mut app, at(hour * 3600));
        tick(&mut app, at(hour * 3600 + 100));
    }
    let snapshots = app.snapshots().unwrap();
    assert!((26..=29).contains(&snapshots.len()), "{}", snapshots.len());
    assert!(snapshots.last().unwrap().manual);
    assert_eq!(app.check_history().unwrap().run().snapshots as usize, snapshots.len());

    // Copies of older versions of the app, which listed them in the same folder.
    let folder = home.path("data/backups");
    let made = app.backups().unwrap()[0].file.clone();
    let stamp = made.split(' ').nth(3).unwrap();
    let year = |file: &str| file.replace(stamp, "2001-01-01");
    let (auto, manual) = (made.replace("full", "auto"), made.replace("full", "manual"));
    let other = auto.replace("Home backup ", "Home backup f");
    for file in [&auto, &year(&auto), &year(&manual), &year(&other)] {
        fs::write(folder.join(file), "old").unwrap();
    }
    app.save(&login("Library")).unwrap();
    tick(&mut app, at(11 * DAY));
    tick(&mut app, at(11 * DAY + 100));
    let left = home.files("data/backups");
    assert!(!left.contains(&year(&auto)));
    assert!(left.contains(&year(&manual)) && left.contains(&year(&other)));
    let full = app.backups().unwrap().into_iter().filter(|b| b.kind == BackupKind::Full);
    assert_eq!(full.count(), 2, "one a week");
}

#[test]
fn places_get_everything_and_catch_up() {
    let (home, mut app, drive, _) = with_drive();
    let own = home.path("data/backups");
    assert_eq!(names(&own), names(&drive), "the history and a full copy");
    let view = place(&app, 1);
    assert!(view.complete && view.tested.is_some() && !view.test_failed && view.problem.is_none());
    assert!(place(&app, 0).own && place(&app, 0).tested.is_some());
    assert!(app.status().backup.same_disk);
    assert_eq!(code(app.add_place(drive.clone())), Code::Invalid, "twice");

    let away = unplug(&drive);
    for name in ["Museum", "Zoo"] {
        app.save(&login(name)).unwrap();
        app.take_snapshot("", at(10)).unwrap();
    }
    tick(&mut app, at(100));
    assert_eq!(place(&app, 1).problem, Some(PlaceProblem::Away));
    assert!(!place(&app, 1).complete && !drive.exists(), "no folder where a drive should be");
    assert_eq!(app.status().backup.problem, None, "drives are often away");
    assert_eq!(app.check_history().unwrap().run().places[0].found, Found::Away);

    fs::rename(&away, &drive).unwrap();
    assert_eq!(app.check_history().unwrap().run().places[0].found, Found::Behind);
    tick(&mut app, at(200));
    assert!(place(&app, 1).complete);
    let check = app.check_history().unwrap().run();
    assert_eq!((check.snapshots, check.places[0].found), (3, Found::Good));

    app.remove_place(1).unwrap();
    assert_eq!(app.status().backup.places.len(), 1);
    assert!(names(&drive).len() == 2, "its files stay");
    assert_eq!(code(app.remove_place(0)), Code::Invalid, "the own folder stays");
}

#[test]
fn a_check_waits_while_a_place_is_brought_up_to_date() {
    let (_home, mut app, _drive, _) = with_drive();
    for second in 1..=30 {
        app.take_snapshot("", at(second)).unwrap();
        let check = app.check_history().unwrap();
        let send = app.backup_tick(at(second)).unwrap();
        let sending = std::thread::spawn(|| send.run());
        let found = check.run().places[0].found;
        assert!(matches!(found, Found::Good | Found::Behind), "{found:?} in round {second}");
        app.sent(sending.join().unwrap(), at(second));
        assert_eq!(place(&app, 1).problem, None, "round {second}");
    }
}

/// The window asks beside the app, because a network drive may take minutes to answer.
#[test]
fn a_place_that_does_not_answer_holds_nothing_up() {
    let (_home, mut app, drive, _) = with_drive();
    app.looked(Default::default());
    app.save(&login("Museum")).unwrap();
    app.take_snapshot("", at(10)).unwrap();
    tick(&mut app, at(10));
    assert_eq!(place(&app, 1).problem, Some(PlaceProblem::Away), "nobody has looked yet");
    assert!(!place(&app, 1).complete);
    let looked = app.look_job().run();
    app.looked(looked);
    tick(&mut app, at(11));
    assert!(place(&app, 1).complete && place(&app, 1).same_disk);
    unplug(&drive);
    let looked = app.look_job().run();
    app.looked(looked);
    assert_eq!(place(&app, 1).problem, Some(PlaceProblem::Away));
    let other = drive.with_file_name("other");
    fs::create_dir(&other).unwrap();
    app.add_place(other).unwrap();
    assert_eq!(place(&app, 2).problem, None, "the user just chose it");
}

#[test]
fn a_place_that_is_behind_for_two_weeks_is_mentioned() {
    let (_home, app, drive, _) = with_drive();
    drop(app);
    unplug(&drive);
    let settings = drive.with_file_name("config/settings.json");
    let text = fs::read_to_string(&settings).unwrap();
    let mut value: serde_json::Value = serde_json::from_str(&text).unwrap();
    let state = &mut value["vaults"][0]["history"]["places"][1];
    state["complete"] = (at(0) - 15 * DAY).into();
    state["newest"]["sequence"] = 0.into();
    fs::write(&settings, value.to_string()).unwrap();
    let app = _home.start();
    assert!(place(&app, 1).overdue);
    assert!(app.status().backup.problem.unwrap().contains("two weeks"));
    assert_eq!(app.tray().attention, Some(Attention::Backups));
}

#[test]
fn what_happened_to_a_place_is_told() {
    let (home, mut app, drive, _) = with_drive();
    let file = history_in(&drive);
    let old = fs::read(&file).unwrap();
    let mut now = 0;
    let mut change = |app: &mut App| {
        now += 100;
        app.save(&login(&format!("Item {now}"))).unwrap();
        app.take_snapshot("", at(now)).unwrap();
        tick(app, at(now));
    };
    change(&mut app);
    assert_eq!(place(&app, 1).warning, None);

    fs::write(&file, &old).unwrap();
    change(&mut app);
    assert_eq!(place(&app, 1).warning, Some(PlaceWarning::WentBack));
    assert!(place(&app, 1).complete && app.status().backup.problem.is_some());
    app.dismiss_warning(1).unwrap();
    assert_eq!(app.status().backup.problem, None);

    fs::remove_file(&file).unwrap();
    change(&mut app);
    assert_eq!(place(&app, 1).warning, Some(PlaceWarning::Gone));

    let mut bytes = fs::read(&file).unwrap();
    let middle = bytes.len() / 2;
    bytes[middle..middle + 4096].fill(0x5a);
    fs::write(&file, bytes).unwrap();
    change(&mut app);
    assert_eq!(place(&app, 1).warning, Some(PlaceWarning::Damaged));
    assert!(names(&drive).iter().any(|name| name.contains(" aside ")));
    assert_eq!(app.check_history().unwrap().run().places[0].found, Found::Good);

    // Another copy of the app's files went on and sent its own snapshot there.
    drop(app);
    let other = Home::new();
    copy_folder(&home.path(""), &other.path(""));
    let mut app = home.start();
    app.unlock(PASSWORD).unwrap();
    change(&mut app);
    let sent = fs::read(&file).unwrap();
    drop(app);
    let mut app = other.start();
    app.unlock(PASSWORD).unwrap();
    change(&mut app);
    fs::write(&file, &sent).unwrap();
    change(&mut app);
    assert_eq!(place(&app, 1).problem, Some(PlaceProblem::Conflict));
    assert_eq!(fs::read(&file).unwrap(), sent, "nothing was changed there");
    app.reset_place(1).unwrap();
    tick(&mut app, at(5000));
    assert!(place(&app, 1).complete && place(&app, 1).problem.is_none());
}

fn copy_folder(from: &Path, to: &Path) {
    for file in fs::read_dir(from).unwrap().flatten() {
        let target = to.join(file.file_name());
        if file.path().is_dir() {
            fs::create_dir_all(&target).unwrap();
            copy_folder(&file.path(), &target);
        } else {
            fs::copy(file.path(), target).unwrap();
        }
    }
}

#[test]
fn the_own_history_comes_back_from_a_place() {
    let (home, mut app, drive, _) = with_drive();
    let file = history_in(&home.path("data/backups"));
    let old = fs::read(&file).unwrap();
    app.take_snapshot("one", at(10)).unwrap();
    tick(&mut app, at(10));

    // An older state of the own file. The place has more, and nothing is lost.
    fs::write(&file, &old).unwrap();
    app.take_snapshot("two", at(20)).unwrap();
    assert_eq!((place(&app, 0).warning, app.snapshots().unwrap().len()), (None, 3));
    tick(&mut app, at(20));
    assert!(place(&app, 1).complete);

    // The same while the drive is away.
    let away = unplug(&drive);
    fs::write(&file, &old).unwrap();
    app.take_snapshot("two again", at(40)).unwrap();
    assert_eq!(place(&app, 0).warning, Some(PlaceWarning::WentBack));
    fs::rename(&away, &drive).unwrap();
    tick(&mut app, at(110));
    assert_eq!(place(&app, 1).problem, Some(PlaceProblem::Conflict), "both went on");
    app.reset_place(1).unwrap();
    app.dismiss_warning(0).unwrap();
    tick(&mut app, at(100));

    fs::write(&file, "damaged").unwrap();
    app.take_snapshot("three", at(200)).unwrap();
    assert_eq!(app.status().backup.notice, Some(HistoryNotice::Repaired));
    assert_eq!(app.snapshots().unwrap().len(), 3);
    app.dismiss_warning(0).unwrap();
    assert_eq!(app.status().backup.notice, None);

    fs::remove_file(&file).unwrap();
    unplug(&drive);
    app.take_snapshot("four", at(300)).unwrap();
    assert_eq!(app.status().backup.notice, Some(HistoryNotice::Restarted));
    assert_eq!(app.snapshots().unwrap().len(), 1);
}

/// The files in a folder that hold any of these parts.
fn holds(folder: &Path, parts: &[Vec<u8>]) -> Vec<String> {
    let mut found = names(folder);
    found.retain(|name| {
        let file = fs::read(folder.join(name)).unwrap();
        parts.iter().any(|part| file.windows(part.len()).any(|other| other == part))
    });
    found
}

/// Parts of a long encrypted item, from the middle of pages that it fills alone.
fn encrypted_parts(home: &Home, app: &mut App) -> Vec<Vec<u8>> {
    app.lock(LockReason::User);
    let file = fs::read(home.path("data/vaults/Home.yaksha")).unwrap();
    let before = fs::read(home.path("before.yaksha")).unwrap();
    app.unlock(PASSWORD).unwrap();
    let dense = |page: &&[u8]| page.iter().filter(|byte| **byte == 0).count() < 40;
    let parts = file.chunks(4096).filter(dense).map(|page| page[2000..2032].to_vec());
    let new = |part: &Vec<u8>| !before.windows(32).any(|old| old == part);
    let parts: Vec<_> = parts.filter(new).collect();
    assert!(parts.len() >= 4);
    parts
}

#[test]
fn a_forgotten_item_leaves_every_place() {
    let (home, mut app, drive, _) = with_drive();
    app.lock(LockReason::User);
    fs::copy(home.path("data/vaults/Home.yaksha"), home.path("before.yaksha")).unwrap();
    app.unlock(PASSWORD).unwrap();
    let mut secret = login("Secret plan");
    secret.tags = vec!["hidden".into()];
    secret.notes = "x".repeat(20_000).into();
    let id = app.save(&secret).unwrap().id;
    app.take_snapshot("with it", at(10)).unwrap();
    tick(&mut app, at(10));
    let bytes = encrypted_parts(&home, &mut app);
    let own = home.path("data/backups");
    assert!(!holds(&own, &bytes).is_empty() && !holds(&drive, &bytes).is_empty());

    let away = unplug(&drive);
    app.trash(&id).unwrap();
    assert_eq!(code(app.delete_forever(&id, NEW_PASSWORD, true)), Code::WrongPassword);
    app.delete_forever(&id, PASSWORD, true).unwrap();
    assert_eq!(holds(&own, &bytes), [""; 0]);
    fs::rename(&away, &drive).unwrap();
    tick(&mut app, at(20));
    assert_eq!(holds(&drive, &bytes), [""; 0]);
    assert!(place(&app, 1).complete);

    let snapshots = app.snapshots().unwrap();
    for snapshot in &snapshots {
        let source = BackupSource::Snapshot(snapshot.sequence);
        let report = app.test_backup(&source, PASSWORD, false).unwrap();
        assert_eq!(report.items, snapshot.items);
        let items = app.snapshot_items(snapshot.sequence).unwrap();
        assert!(items.iter().all(|item| item.title.as_str() != "Secret plan"));
    }
    assert_eq!(app.check_history().unwrap().run().places[0].found, Found::Good);
}

#[test]
fn deleting_without_forgetting_keeps_it_in_the_history() {
    let (_home, mut app, _, _) = with_drive();
    let id = rows(&app, View::All, "")[0].id.clone();
    app.trash(&id).unwrap();
    app.delete_forever(&id, PASSWORD, false).unwrap();
    app.take_snapshot("", at(10)).unwrap();
    let items = app.snapshot_items(1).unwrap();
    assert_eq!((items[0].title.as_str(), items[0].now), ("Library", Now::Gone));
    let new = app.bring_back(1, &items[0].id).unwrap();
    assert!(new != id && titles(&app, View::All, "") == ["Library"]);
}

#[test]
fn a_known_password_opens_nothing_any_more() {
    let (home, mut app, drive, old_key) = with_drive();
    app.take_snapshot("noted", at(10)).unwrap();
    tick(&mut app, at(10));
    let away = unplug(&drive);
    app.change_password(PASSWORD, NEW_PASSWORD, true).unwrap();
    let key = app.pending_key().unwrap().key.to_string();
    app.confirm_key(&key).unwrap();
    tick(&mut app, at(20));
    fs::rename(&away, &drive).unwrap();
    tick(&mut app, at(30));
    assert!(place(&app, 1).complete);

    let snapshots = app.snapshots().unwrap();
    assert_eq!(snapshots.len(), 3);
    assert_eq!(snapshots[0].changed, Some(0), "the same items, with other locks");
    assert!(snapshots[1].note.as_ref().unwrap().as_str() == "noted");
    for folder in [home.path("data/backups"), drive] {
        for name in names(&folder) {
            app.pick_backup(folder.join(&name));
            let source = if name.ends_with("history") {
                BackupSource::PickedSnapshot(1)
            } else {
                BackupSource::Picked
            };
            assert_eq!(app.test_backup(&source, NEW_PASSWORD, false).unwrap().items, 1, "{name}");
            app.test_backup(&source, &key, true).unwrap();
            assert_eq!(code(app.test_backup(&source, &old_key, true)), Code::WrongRecoveryKey);
        }
        assert_eq!(names(&folder).len(), 2);
    }
}

#[test]
fn the_history_survives_a_forgotten_password_and_a_routine_change() {
    let (_home, mut app, _, key) = with_drive();
    app.change_password(PASSWORD, NEW_PASSWORD, false).unwrap();
    app.take_snapshot("", at(10)).unwrap();
    let changes = app.snapshot_changes(2).unwrap();
    assert!(changes.locks && changes.items.is_empty());
    let old = BackupSource::Snapshot(1);
    app.test_backup(&old, PASSWORD, false).unwrap();
    assert_eq!(code(app.test_backup(&old, NEW_PASSWORD, false)), Code::WrongPassword);

    app.lock(LockReason::User);
    app.recover(&key, "a third made up phrase").unwrap();
    let new = app.pending_key().unwrap().key.to_string();
    app.confirm_key(&new).unwrap();
    app.lock(LockReason::User);
    assert_eq!(app.snapshots().unwrap().len(), 3);
    assert_eq!(app.status().backup.notice, None);
    app.test_backup(&old, "a third made up phrase", false).unwrap();
}

#[test]
fn a_snapshot_says_what_changed_and_gives_items_back() {
    let (_home, mut app, _, _) = with_drive();
    let saved = app.save(&login("Museum")).unwrap();
    app.take_snapshot("", at(10)).unwrap();
    let mut edited = login("City museum");
    (edited.id, edited.revision, edited.favourite) = (Some(saved.id.clone()), 1, true);
    app.save(&edited).unwrap();
    let library = rows(&app, View::All, "Library")[0].id.clone();
    app.trash(&library).unwrap();
    app.save(&login("Zoo")).unwrap();
    app.take_snapshot("", at(20)).unwrap();

    let changes = app.snapshot_changes(3).unwrap();
    let list: Vec<_> = changes.items.iter().map(|c| (c.title.as_str(), c.change)).collect();
    let expected =
        [("City museum", Change::Changed), ("Library", Change::Trashed), ("Zoo", Change::Added)];
    assert_eq!(list, expected);
    assert!(changes.folders && !changes.locks);
    assert_eq!(app.snapshot_changes(1).unwrap().items.len(), 1);
    assert_eq!(code(app.snapshot_changes(9).map(drop)), Code::MissingFile);

    let items = app.snapshot_items(2).unwrap();
    let now: Vec<_> = items.iter().map(|item| (item.title.as_str(), item.now)).collect();
    assert_eq!(now, [("Library", Now::InTrash), ("Museum", Now::Different)]);
    assert_eq!(app.bring_back(2, &items[0].id).unwrap(), library);
    assert_eq!(app.bring_back(2, &items[1].id).unwrap(), saved.id);
    assert!(app.snapshot_items(2).unwrap().iter().all(|item| item.now == Now::Same));
    assert_eq!(titles(&app, View::All, ""), ["Library", "Museum", "Zoo"]);
    assert_eq!(app.history(&saved.id).unwrap().len(), 3, "the version in between stays");
}

#[test]
fn locking_does_not_wait_for_a_place() {
    let (_home, mut app, _, _) = with_drive();
    app.take_snapshot("", at(10)).unwrap();
    let job = app.backup_tick(at(10)).unwrap();
    assert!(app.backup_tick(at(11)).is_none(), "one at a time");
    app.lock(LockReason::User);
    let sent = job.run();
    app.sent(sent, at(12));
    assert!(place(&app, 1).complete);
    app.unlock(PASSWORD).unwrap();

    // The drive goes away in the middle.
    app.take_snapshot("", at(20)).unwrap();
    let job = app.backup_tick(at(20)).unwrap();
    let drive = PathBuf::from(place(&app, 1).folder);
    unplug(&drive);
    let sent = job.run();
    app.sent(sent, at(21));
    assert!(!place(&app, 1).complete && !drive.exists());
}

#[test]
fn testing_a_backup_leaves_nothing_behind() {
    let (home, mut app, _, key) = with_drive();
    let before = home.files("data/backups");
    let listed = BackupSource::Listed(app.backups().unwrap()[0].file.clone());
    for source in [listed, BackupSource::Snapshot(1)] {
        let report = app.test_backup(&source, PASSWORD, false).unwrap();
        assert!(report.items == 1 && report.last_modified.is_some());
        assert_eq!(app.test_backup(&source, &key, true).unwrap(), report);
        assert_eq!(code(app.test_backup(&source, NEW_PASSWORD, false)), Code::WrongPassword);
    }
    assert_eq!(home.files("data/backups"), before);
    for outside in ["../vaults/Home.yaksha", "missing"] {
        let outside = BackupSource::Listed(outside.into());
        assert_eq!(code(app.test_backup(&outside, PASSWORD, false)), Code::MissingFile);
    }
    app.pick_backup(home.path("nothing here"));
    assert_eq!(code(app.test_backup(&BackupSource::Picked, PASSWORD, false)), Code::MissingFile);
    assert_eq!(code(app.picked_snapshots()), Code::MissingFile);
}

#[test]
fn restoring_makes_a_second_vault() {
    let (_home, mut app, _, _) = with_drive();
    app.save(&login("Museum")).unwrap();
    let source = BackupSource::Snapshot(1);
    assert_eq!(code(app.restore_backup(&source, PASSWORD, false)), Code::Invalid, "lock first");
    app.lock(LockReason::User);
    app.restore_backup(&source, PASSWORD, false).unwrap();

    let status = app.status();
    assert_eq!((status.notice, status.vaults.len()), (Some(Notice::Restored), 2));
    assert!(status.vaults[status.current as usize].name.starts_with("Home (restored 20"));
    app.unlock(PASSWORD).unwrap();
    assert!(!app.status().older_file, "the user chose an older vault");
    assert_eq!(titles(&app, View::All, ""), ["Library"]);
    tick(&mut app, at(100));
    assert_eq!(app.snapshots().unwrap().len(), 1, "it gets a history of its own");
    app.lock(LockReason::User);
    app.select_vault(0).unwrap();
    app.unlock(PASSWORD).unwrap();
    assert_eq!(titles(&app, View::All, ""), ["Library", "Museum"]);
    assert_eq!(app.snapshots().unwrap().len(), 1);
}

/// A new computer, a drive with backups, a forgotten password and a recovery key.
#[test]
fn a_drive_and_the_recovery_key_are_enough() {
    let (_home, app, drive, key) = with_drive();
    drop(app);
    for file in names(&drive) {
        let other = Home::new();
        let mut app = other.start();
        let history = file.ends_with("history");
        app.pick_backup(drive.join(&file));
        let picked = app.status().backup.picked.unwrap();
        assert_eq!((picked.name, picked.history), (file.clone(), history));
        let source = if history {
            BackupSource::PickedSnapshot(app.picked_snapshots().unwrap()[0].sequence)
        } else {
            assert_eq!(code(app.picked_snapshots()), Code::Damaged);
            BackupSource::Picked
        };
        app.restore_backup(&source, &key, true).unwrap();
        assert!(app.status().vaults[0].name.starts_with("Home (restored"));
        app.recover(&key, NEW_PASSWORD).unwrap();
        let new_key = app.pending_key().unwrap().key.to_string();
        app.confirm_key(&new_key).unwrap();
        assert_eq!(titles(&app, View::All, ""), ["Library"]);
    }
}

#[test]
fn older_settings_keep_their_folder() {
    let home = Home::new();
    let (mut app, _) = home.with_vault();
    let drive = home.path("drive");
    fs::create_dir(&drive).unwrap();
    app.lock(LockReason::User);
    drop(app);
    let settings = home.path("config/settings.json");
    let mut value: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&settings).unwrap()).unwrap();
    value.as_object_mut().unwrap().remove("places");
    value["backup_folder"] = drive.to_str().unwrap().into();
    value["vaults"][0]["last_backup"] = serde_json::json!({ "generation": 1, "at": 5 });
    value["vaults"][0].as_object_mut().unwrap().remove("history");
    fs::write(&settings, value.to_string()).unwrap();
    let mut app = home.start();
    app.unlock(PASSWORD).unwrap();
    tick(&mut app, at(0));
    assert_eq!(place(&app, 1).folder, drive.to_str().unwrap());
    assert!(place(&app, 1).complete);
    drop(app);
    assert_eq!(home.start().status().backup.places.len(), 2, "moved over once");
}

#[test]
fn leftovers_of_a_crash_are_removed() {
    let home = Home::new();
    drop(home.with_vault());
    let vaults = home.path("data/vaults");
    fs::write(vaults.join(format!(".yaksha-{}.tmp", "0a".repeat(16))), "").unwrap();
    fs::write(vaults.join(".yaksha-notes.tmp"), "").unwrap();
    fs::create_dir(vaults.join(".test-abc")).unwrap();
    fs::create_dir(home.path("data/backups/.send-abc")).unwrap();
    home.start();
    assert_eq!(home.files("data/vaults"), [".yaksha-notes.tmp", "Home.yaksha"]);
    assert_eq!(home.files("data/backups"), [""; 0]);
}
