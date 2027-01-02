mod common;

use std::time::{Duration, Instant};

use common::{Home, NEW_PASSWORD, PASSWORD, code, login, titles};
use yaksha_app::{
    Attention, Closing, Code, Destination, KeyPurpose, LockReason, Notice, Screen, View,
};

#[test]
fn create_confirm_lock_and_unlock() {
    let home = Home::new();
    let mut app = home.start();
    assert_eq!(app.status().screen, Screen::Welcome);
    assert_eq!(code(app.create("Home", "short")), Code::WeakPassword);
    app.create("  Home ", PASSWORD).unwrap();
    assert_eq!(app.status().screen, Screen::ConfirmKey);

    let pending = app.pending_key().unwrap();
    assert_eq!((pending.purpose, pending.vault_name.as_str()), (KeyPurpose::Create, "Home"));
    let wrong = pending.key.replace(['0', '2', '7'], "3").replace('A', "B");
    assert_eq!(code(app.confirm_key(&wrong)), Code::KeyMismatch);
    assert!(home.files("data/vaults").is_empty(), "nothing is saved before the key is confirmed");
    assert_eq!(*app.pending_key().unwrap().key, *pending.key, "a mistake keeps the key");

    // Lowercase, with the dashes that a word processor makes.
    let typed = pending.key.to_lowercase().replace('-', "–");
    assert!(app.check_key(&typed).unwrap().complete);
    app.confirm_key(&typed).unwrap();
    assert_eq!(app.status().screen, Screen::Open);
    assert_eq!(home.files("data/vaults"), ["Home.yaksha"]);

    app.save(&login("Library")).unwrap();
    assert!(app.lock(LockReason::User));
    assert!(!app.lock(LockReason::Idle));
    assert_eq!(app.status().notice, Some(Notice::Locked(LockReason::User)));
    assert_eq!(code(app.edit("00")), Code::Invalid);
    assert_eq!(code(app.save(&login("x"))), Code::Locked);

    let mut app = home.start();
    assert_eq!(app.status().screen, Screen::Locked);
    assert_eq!(code(app.unlock(NEW_PASSWORD)), Code::WrongPassword);
    app.unlock(PASSWORD).unwrap();
    assert_eq!(titles(&app, View::All, ""), ["Library"]);
    assert!(!app.status().older_file);
}

#[test]
fn repeated_wrong_passwords_must_wait() {
    let home = Home::new();
    let (mut app, _) = home.with_vault();
    app.lock(LockReason::User);
    for _ in 0..3 {
        assert_eq!(code(app.unlock(NEW_PASSWORD)), Code::WrongPassword);
    }
    let error = app.unlock(PASSWORD).unwrap_err();
    assert_eq!((error.code, error.wait), (Code::Wait, Some(1)));
    std::thread::sleep(Duration::from_millis(1100));
    app.unlock(PASSWORD).unwrap();
}

#[test]
fn recovery_replaces_the_password_and_the_key() {
    let home = Home::new();
    let (mut app, old_key) = home.with_vault();
    app.save(&login("Library")).unwrap();
    app.lock(LockReason::User);

    assert_eq!(code(app.recover("not a key", NEW_PASSWORD)), Code::WrongRecoveryKey);
    app.recover(&old_key.replace('-', "—"), NEW_PASSWORD).unwrap();
    assert_eq!(app.pending_key().unwrap().purpose, KeyPurpose::Recover);
    assert_eq!(code(app.confirm_key(&old_key)), Code::KeyMismatch);
    let new_key = app.pending_key().unwrap().key.to_string();
    app.confirm_key(&new_key).unwrap();
    assert_eq!(titles(&app, View::All, ""), ["Library"]);

    app.lock(LockReason::User);
    assert_eq!(code(app.unlock(PASSWORD)), Code::WrongPassword);
    assert_eq!(code(app.recover(&old_key, PASSWORD)), Code::WrongRecoveryKey);
    app.unlock(NEW_PASSWORD).unwrap();
}

/// The user may have written the new key down already, so the app must say that it is void.
#[test]
fn locking_before_confirmation_changes_nothing() {
    let home = Home::new();
    let mut app = home.start();
    app.create("Home", PASSWORD).unwrap();
    assert!(app.lock(LockReason::Sleep));
    assert_eq!(app.status().notice, Some(Notice::SetupCancelled));
    assert_eq!(app.status().screen, Screen::Welcome);
    assert!(home.files("data/vaults").is_empty());

    let (mut app, key) = home.with_vault();
    assert!(app.change_password(PASSWORD, NEW_PASSWORD, true).unwrap());
    assert_eq!(app.status().screen, Screen::ConfirmKey);
    app.lock(LockReason::Sleep);
    assert_eq!(app.status().notice, Some(Notice::KeyChangeCancelled));

    app.recover(&key, NEW_PASSWORD).unwrap();
    app.lock(LockReason::ScreenLocked);
    assert_eq!(app.status().notice, Some(Notice::KeyChangeCancelled));
    app.unlock(PASSWORD).unwrap();
}

#[test]
fn password_changes() {
    let home = Home::new();
    let (mut app, key) = home.with_vault();
    assert_eq!(
        code(app.change_password(NEW_PASSWORD, "another long one", false)),
        Code::WrongPassword
    );
    assert!(!app.change_password(PASSWORD, NEW_PASSWORD, false).unwrap());
    app.lock(LockReason::User);
    app.unlock(NEW_PASSWORD).unwrap();

    // Giving up a full change keeps everything as it was.
    app.change_password(NEW_PASSWORD, PASSWORD, true).unwrap();
    app.cancel_key();
    assert_eq!(app.status().screen, Screen::Open);

    app.change_password(NEW_PASSWORD, PASSWORD, true).unwrap();
    let new_key = app.pending_key().unwrap().key.to_string();
    app.confirm_key(&new_key).unwrap();
    assert_eq!(app.status().screen, Screen::Open);
    app.lock(LockReason::User);
    assert_eq!(code(app.recover(&key, NEW_PASSWORD)), Code::WrongRecoveryKey);
    app.unlock(PASSWORD).unwrap();
}

#[test]
fn locks_when_idle() {
    let home = Home::new();
    let (mut app, _) = home.with_vault();
    let start = Instant::now();
    let after = |seconds| start + Duration::from_secs(seconds);
    assert!(!app.tick(after(299)));
    app.touch();
    assert!(app.locks_in(Instant::now()).unwrap() > Duration::from_secs(299));
    assert!(app.tick(after(302)));
    assert_eq!(app.status().notice, Some(Notice::Locked(LockReason::Idle)));
    assert!(!app.tick(after(9_999)));

    // Writing down a key takes longer than reading a password.
    app.unlock(PASSWORD).unwrap();
    app.change_password(PASSWORD, NEW_PASSWORD, true).unwrap();
    assert!(!app.tick(after(890)));
    assert!(app.tick(after(920)));

    app.unlock(PASSWORD).unwrap();
    let never = yaksha_app::Preferences { lock_after: None, ..app.preferences().clone() };
    app.update_preferences(never).unwrap();
    assert!(!app.tick(after(1_000_000)));
    assert!(app.lock(LockReason::Sleep), "sleep still locks");

    app.unlock(PASSWORD).unwrap();
    assert!(app.screen_off());
    assert_eq!(app.status().notice, Some(Notice::Locked(LockReason::ScreenOff)));
    assert!(!app.screen_off(), "it is locked already");

    app.unlock(PASSWORD).unwrap();
    app.update_preferences(yaksha_app::Preferences::default()).unwrap();
    assert!(!app.screen_off(), "the time limit decides");
}

#[test]
fn closing_the_window() {
    let home = Home::new();
    let mut app = home.start();
    assert_eq!(app.closing(), Closing::Quit, "there is no vault yet");
    app.create("Home", PASSWORD).unwrap();
    assert_eq!(app.closing(), Closing::Quit, "the key is not confirmed");
    let key = app.pending_key().unwrap().key.to_string();
    app.confirm_key(&key).unwrap();
    assert_eq!(app.closing(), Closing::Explain);
    assert_eq!(app.closing(), Closing::Hide);
    app.lock(LockReason::User);
    assert_eq!(app.closing(), Closing::Hide);

    let mut app = home.start();
    assert_eq!(app.closing(), Closing::Hide, "it is explained only once");
    let ends = yaksha_app::Preferences { keep_running: false, ..app.preferences().clone() };
    app.update_preferences(ends).unwrap();
    assert_eq!(app.closing(), Closing::Quit);
}

#[test]
fn preferences_are_kept_and_checked() {
    let home = Home::new();
    let mut app = home.start();
    let mut wanted = app.preferences().clone();
    wanted.lock_after = Some(60);
    app.update_preferences(wanted.clone()).unwrap();
    for bad in [Some(0), Some(29), Some(3601)] {
        let bad = yaksha_app::Preferences { lock_after: bad, ..wanted.clone() };
        assert_eq!(code(app.update_preferences(bad)), Code::Invalid);
    }
    assert_eq!(*home.start().preferences(), wanted);
}

#[test]
fn a_damaged_settings_file_does_not_hide_the_vault() {
    let home = Home::new();
    drop(home.with_vault());
    std::fs::write(home.path("config/settings.json"), "{ broken").unwrap();
    let mut app = home.start();
    assert_eq!(app.status().vaults.len(), 1);
    app.unlock(PASSWORD).unwrap();
    assert!(home.files("config").contains(&"settings.damaged.json".into()));
}

#[test]
fn a_missing_vault_file_is_not_a_wrong_password() {
    let home = Home::new();
    drop(home.with_vault());
    std::fs::rename(home.path("data/vaults/Home.yaksha"), home.path("moved.yaksha")).unwrap();
    let mut app = home.start();
    assert_eq!(code(app.unlock(PASSWORD)), Code::MissingFile);

    app.add_vault(home.path("moved.yaksha")).unwrap();
    assert_eq!(app.status().current, 1);
    app.unlock(PASSWORD).unwrap();
    assert_eq!(code(app.forget_vault()), Code::Invalid, "only while locked");
    app.lock(LockReason::User);
    app.forget_vault().unwrap();
    assert!(home.path("moved.yaksha").exists());
    assert_eq!(app.status().vaults.len(), 1);
}

#[test]
fn an_older_file_gives_a_warning() {
    let home = Home::new();
    let (mut app, _) = home.with_vault();
    let (file, old) = (home.path("data/vaults/Home.yaksha"), home.path("old.yaksha"));
    app.lock(LockReason::User);
    std::fs::copy(&file, &old).unwrap();
    app.unlock(PASSWORD).unwrap();
    app.save(&login("Library")).unwrap();
    app.lock(LockReason::User);

    std::fs::copy(&old, &file).unwrap();
    app.unlock(PASSWORD).unwrap();
    assert!(app.status().older_file);
    assert_eq!(app.tray().attention, Some(Attention::OlderFile));
    app.accept_older_file().unwrap();
    assert!(!app.status().older_file);
    assert_eq!(app.tray().attention, None);
    app.lock(LockReason::User);

    // The same old file in another place.
    app.add_vault(old).unwrap();
    app.unlock(PASSWORD).unwrap();
    assert!(app.status().older_file);
}

#[test]
fn a_page_chosen_in_the_tray() {
    let home = Home::new();
    let (mut app, _) = home.with_vault();
    app.go_to(Some(Destination::Settings));
    assert_eq!(app.destination().unwrap(), Some(Destination::Settings));
    assert_eq!(app.destination().unwrap(), None, "only once");

    app.go_to(Some(Destination::Settings));
    app.lock(LockReason::User);
    assert!(!app.tray().unlocked);
    app.go_to(Some(Destination::Generator));
    assert_eq!(code(app.destination()), Code::Locked);
    app.unlock(PASSWORD).unwrap();
    assert!(app.tray().unlocked);
    assert_eq!(app.destination().unwrap(), Some(Destination::Generator), "it waits for the vault");

    app.go_to(Some(Destination::Settings));
    app.lock(LockReason::Idle);
    app.unlock(PASSWORD).unwrap();
    assert_eq!(app.destination().unwrap(), None, "locking forgets it");

    app.lock(LockReason::User);
    app.go_to(Some(Destination::Settings));
    while app.closing() != Closing::Hide {}
    app.unlock(PASSWORD).unwrap();
    assert_eq!(app.destination().unwrap(), None, "so does closing the window");
}

#[test]
fn two_vaults_with_one_name() {
    let home = Home::new();
    drop(home.with_vault());
    let (mut app, _) = home.with_vault();
    assert_eq!(home.files("data/vaults"), ["Home 2.yaksha", "Home.yaksha"]);
    assert_eq!(app.status().current, 1);
    app.lock(LockReason::User);
    app.select_vault(0).unwrap();
    assert_eq!(code(app.select_vault(2)), Code::Invalid);
    app.unlock(PASSWORD).unwrap();
}

/// Names of vaults are in this folder.
#[cfg(unix)]
#[test]
fn other_users_cannot_look() {
    use std::os::unix::fs::PermissionsExt;
    let home = Home::new();
    drop(home.with_vault());
    for folder in ["data", "config"] {
        let mode = std::fs::metadata(home.path(folder)).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o700);
    }
}

#[test]
fn settings_from_before_the_new_look_still_load() {
    let home = Home::new();
    drop(home.with_vault());
    let file = home.path("config/settings.json");
    let mut old: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    let preferences = old["preferences"].as_object_mut().unwrap();
    for new in [
        "light_from",
        "light_to",
        "accent",
        "density",
        "sidebar",
        "explorer_shut",
        "views",
        "list_width",
        "widgets",
        "normal_window",
    ] {
        assert!(preferences.remove(new).is_some(), "{new}");
    }
    // What the look before this one wrote.
    for (gone, value) in [("accent", "violet"), ("panels", "neon"), ("layout", "focus")] {
        preferences.insert(gone.into(), value.into());
    }
    preferences.insert("lock_after".into(), 60.into());
    old.as_object_mut().unwrap().remove("window");
    std::fs::write(&file, old.to_string()).unwrap();

    let app = home.start();
    let defaults = yaksha_app::Preferences::default();
    assert_eq!(*app.preferences(), yaksha_app::Preferences { lock_after: Some(60), ..defaults });
    assert_eq!(app.window_size(), yaksha_app::WindowSize::default());
}

#[test]
fn only_choices_that_the_page_offers_are_kept() {
    use yaksha_app::{ExplorerPart, ItemsMode, PlaceKind, Preferences, Widget, WidgetKind};
    let home = Home::new();
    let (mut app, _) = home.with_vault();
    let usual = Preferences::default;
    let widget = |size| Widget { id: WidgetKind::Health, size };
    let good = Preferences {
        light_from: "22:30".into(),
        light_to: "06:05".into(),
        explorer_shut: vec![ExplorerPart::All, ExplorerPart::Folders],
        list_width: 136,
        views: [(PlaceKind::Folder, ItemsMode::Grid)].into(),
        widgets: vec![widget(3)],
        ..usual()
    };
    app.update_preferences(good.clone()).unwrap();
    for bad in [
        Preferences { light_from: "24:00".into(), ..usual() },
        Preferences { light_to: "7:00".into(), ..usual() },
        Preferences { light_to: "+7:00".into(), ..usual() },
        Preferences { light_to: String::new(), ..usual() },
        Preferences { explorer_shut: vec![ExplorerPart::All; 2], ..usual() },
        Preferences { list_width: 0, ..usual() },
        Preferences { widgets: vec![widget(0)], ..usual() },
        Preferences { widgets: vec![widget(4)], ..usual() },
        Preferences { widgets: vec![widget(1), widget(2)], ..usual() },
    ] {
        assert_eq!(code(app.update_preferences(bad)), Code::Invalid);
    }
    assert_eq!(*app.preferences(), good);
    drop(app);
    assert_eq!(*home.start().preferences(), good);
}

#[test]
fn the_window_keeps_a_sensible_size() {
    let home = Home::new();
    let mut app = home.start();
    let size = |width, height| yaksha_app::WindowSize { width, height, maximised: false };
    assert_eq!(app.window_size(), size(1280, 820));
    app.remember_window(size(1000, 700));
    for bad in [size(0, 0), size(100, 700), size(1000, 20_000)] {
        app.remember_window(bad);
    }
    assert_eq!(home.start().window_size(), size(1000, 700));
}
