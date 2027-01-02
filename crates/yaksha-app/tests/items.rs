mod common;

use std::time::{Duration, Instant};

use common::{Home, NEW_PASSWORD, PASSWORD, code, field, login, rows, titles};
use yaksha_app::{App, Code, LockReason, Query, Strength, View, What};

fn browse(app: &App) -> yaksha_app::Browse {
    app.browse(&Query { view: View::All, text: String::new() }).unwrap()
}

#[test]
fn views_and_search() {
    let home = Home::new();
    let (mut app, _) = home.with_vault();
    let travel = app.create_folder("Travel", None).unwrap();
    let trains = app.create_folder("Trains", Some(&travel)).unwrap();
    app.create_folder("Bank", None).unwrap();

    let mut metro = login("metro pass");
    metro.folder = Some(trains.clone());
    metro.tags = vec![" city ".into(), "city".into(), "".into()];
    app.save(&metro).unwrap();
    let mut note = login("Door code");
    note.item_type = "note".into();
    note.favourite = true;
    note.username = "".into();
    app.save(&note).unwrap();
    app.save(&login("Airline")).unwrap();

    assert_eq!(titles(&app, View::All, ""), ["Airline", "Door code", "metro pass"]);
    assert_eq!(titles(&app, View::All, "CITY"), ["metro pass"], "tags are searched");
    assert_eq!(titles(&app, View::All, "river-Anvil"), [""; 0], "secrets are not");
    assert_eq!(titles(&app, View::Favourites, ""), ["Door code"]);
    assert_eq!(titles(&app, View::Type("note".into()), ""), ["Door code"]);
    assert_eq!(titles(&app, View::Folder(travel), ""), ["metro pass"]);
    assert_eq!(titles(&app, View::Tag("city".into()), ""), ["metro pass"]);
    assert_eq!(rows(&app, View::All, "door")[0].subtitle, "https://example.test");

    let all = browse(&app);
    assert_eq!((all.counts.all, all.counts.login, all.counts.note), (3, 2, 1));
    let folders: Vec<_> = all.folders.iter().map(|f| (f.name.as_str(), f.depth, f.count)).collect();
    assert_eq!(folders, [("Bank", 0, 0), ("Travel", 0, 1), ("Trains", 1, 1)]);
    assert_eq!((all.tags[0].name.as_str(), all.tags.len()), ("city", 1));
}

#[test]
fn one_time_codes() {
    let home = Home::new();
    let (mut app, _) = home.with_vault();
    let mut draft = login("Tea shop");
    draft.fields.push(field("one-time code", "jbsw y3dp ehpk 3pxp", true));
    let id = app.save(&draft).unwrap().id;

    let link = app.reveal(&id, None, 1).unwrap();
    assert!(link.starts_with("otpauth://totp/Tea%20shop:robin%40example.test?secret=JBSWY3DP"));
    let item = app.item(&id, None).unwrap();
    assert!(item.fields[1].value.is_none() && item.fields[1].one_time && !item.fields[0].one_time);
    let view = app.one_time_code(&id, None).unwrap();
    assert_eq!((view.code.len(), view.period), (6, 30));
    assert!(view.code.bytes().all(|b| b.is_ascii_digit()));
    // The next code may have begun in between.
    let copied = app.copy_text_of(&id, What::Code).unwrap();
    assert!(copied == view.code || app.one_time_code(&id, None).unwrap().ends > view.ends);

    assert!(!rows(&app, View::All, "")[0].has_code);
    app.health().unwrap();
    assert!(rows(&app, View::All, "")[0].has_code);

    // Saving again without a change makes no new version.
    let same = app.edit(&id).unwrap();
    app.save(&same).unwrap();
    assert_eq!(app.item(&id, None).unwrap().versions, 1);

    let mut two = app.edit(&id).unwrap();
    two.fields.push(field("one-time code", "JBSWY3DPEHPK3PXP", true));
    assert_eq!(code(app.save(&two)), Code::Invalid);
    let mut wrong = app.edit(&id).unwrap();
    wrong.fields[1] = field("one-time code", "492039", true);
    assert!(app.save(&wrong).unwrap_err().message.contains("not the 6 digits"));
}

#[test]
fn a_code_key_is_never_the_password() {
    let home = Home::new();
    let (mut app, _) = home.with_vault();
    let mut draft = login("Only codes");
    draft.fields = vec![field("one-time code", "JBSWY3DPEHPK3PXP", false)];
    let id = app.save(&draft).unwrap().id;
    assert!(app.item(&id, None).unwrap().fields[0].value.is_none(), "it is always hidden");
    assert_eq!(code(app.copy_text_of(&id, What::Password)), Code::Invalid);
    assert_eq!(app.health().unwrap().total, 0);
    assert!(!rows(&app, View::All, "")[0].has_password);

    let other = app.save(&login("No codes")).unwrap().id;
    assert_eq!(code(app.copy_text_of(&other, What::Code)), Code::Invalid);
    assert_eq!(code(app.one_time_code(&other, None)), Code::Invalid);
}

#[test]
fn watching_a_code_does_not_keep_the_vault_open() {
    let home = Home::new();
    let (mut app, _) = home.with_vault();
    let mut draft = login("Tea shop");
    draft.fields.push(field("one-time code", "JBSWY3DPEHPK3PXP", true));
    let id = app.save(&draft).unwrap().id;
    let later = Instant::now() + Duration::from_secs(600);
    let before = app.locks_in(later - Duration::from_secs(400)).unwrap();
    std::thread::sleep(Duration::from_millis(20));
    app.one_time_code(&id, None).unwrap();
    assert_eq!(app.locks_in(later - Duration::from_secs(400)).unwrap(), before);
    assert!(app.tick(later));
    assert_eq!(code(app.one_time_code(&id, None)), Code::Locked);
}

#[test]
fn concealed_values_need_a_request() {
    let home = Home::new();
    let (mut app, _) = home.with_vault();
    let mut draft = login("Library");
    draft.fields.push(field("card number", "0042", false));
    draft.fields.push(field("", "", false));
    let id = app.save(&draft).unwrap().id;

    let item = app.item(&id, None).unwrap();
    assert_eq!(item.fields.len(), 2);
    assert!(item.fields[0].value.is_none());
    assert_eq!(item.fields[1].value.as_ref().unwrap().as_str(), "0042");
    assert!(item.strength.unwrap() >= Strength::Fair);
    assert_eq!(*app.reveal(&id, None, 0).unwrap(), "river-Anvil-60");
    assert_eq!(code(app.reveal(&id, None, 9)), Code::Invalid);
    assert_eq!(app.edit(&id).unwrap().fields[0].value.as_str(), "river-Anvil-60");
}

#[test]
fn bad_drafts_are_refused() {
    let home = Home::new();
    let (mut app, _) = home.with_vault();
    let mut nameless = login(" ");
    assert_eq!(code(app.save(&nameless)), Code::Invalid);
    nameless.title = "Library".into();
    nameless.fields.push(field(" ", "value", true));
    assert_eq!(code(app.save(&nameless)), Code::Invalid);
    let mut lost = login("Library");
    lost.folder = Some("no folder".into());
    assert_eq!(code(app.save(&lost)), Code::Invalid);
    assert!(rows(&app, View::All, "").is_empty(), "no half-saved item");
}

#[test]
fn history_names_changes_and_restores() {
    let home = Home::new();
    let (mut app, _) = home.with_vault();
    let id = app.save(&login("Library")).unwrap().id;

    let mut draft = app.edit(&id).unwrap();
    let stale = draft.clone();
    draft.fields[0].value = "second-password".to_owned().into();
    draft.username = "sam@example.test".into();
    app.save(&draft).unwrap();
    assert_eq!(code(app.save(&stale_edit(stale))), Code::Changed);

    // A mark is not a new version of the item.
    let mut draft = app.edit(&id).unwrap();
    draft.favourite = true;
    draft.tags = vec!["books".into()];
    assert!(app.save(&draft).unwrap().filed);
    let history = app.history(&id).unwrap();
    assert_eq!(history.len(), 2);
    assert!(history[0].current && !history[1].current);
    assert_eq!(history[0].changed, ["username", "password"]);
    assert!(history[1].changed.is_empty());

    assert_eq!(*app.reveal(&id, Some(1), 0).unwrap(), "river-Anvil-60");
    assert!(!app.item(&id, Some(1)).unwrap().current);
    app.restore_version(&id, 1).unwrap();
    assert_eq!(*app.reveal(&id, None, 0).unwrap(), "river-Anvil-60");
    assert_eq!(app.history(&id).unwrap().len(), 3);

    app.set_history_limit(Some(10)).unwrap();
    assert_eq!(app.status().history_limit, Some(10));
    assert_eq!(code(app.set_history_limit(Some(3))), Code::Invalid);
}

fn stale_edit(mut draft: yaksha_app::Draft) -> yaksha_app::Draft {
    draft.title = "Old window".into();
    draft
}

#[test]
fn trash_and_permanent_deletion() {
    let home = Home::new();
    let (mut app, _) = home.with_vault();
    let id = app.save(&login("Library")).unwrap().id;
    app.trash(&id).unwrap();
    assert!(titles(&app, View::All, "").is_empty());
    assert_eq!(titles(&app, View::Trash, "libr"), ["Library"]);
    assert!(titles(&app, View::Trash, "nothing").is_empty());
    assert!(app.item(&id, None).unwrap().trashed.is_some());
    assert_eq!(app.history(&id).unwrap()[0].changed, ["moved to Trash"]);
    app.untrash(&id).unwrap();
    assert_eq!(code(app.delete_forever(&id, PASSWORD, false)), Code::Invalid, "only from Trash");

    app.trash(&id).unwrap();
    assert_eq!(code(app.delete_forever(&id, NEW_PASSWORD, false)), Code::WrongPassword);
    app.delete_forever(&id, PASSWORD, false).unwrap();
    assert!(titles(&app, View::Trash, "").is_empty());
    assert_eq!(code(app.item(&id, None)), Code::Invalid);
    app.lock(LockReason::User);
    app.unlock(PASSWORD).unwrap();
    assert!(!app.status().older_file);
}

#[test]
fn deleting_a_folder_moves_its_content_up() {
    let home = Home::new();
    let (mut app, _) = home.with_vault();
    let top = app.create_folder("Top", None).unwrap();
    let middle = app.create_folder("Middle", Some(&top)).unwrap();
    let bottom = app.create_folder("Bottom", Some(&middle)).unwrap();
    let mut draft = login("Library");
    draft.folder = Some(middle.clone());
    let id = app.save(&draft).unwrap().id;
    app.rename_folder(&bottom, "Deep").unwrap();

    app.delete_folder(&middle).unwrap();
    assert_eq!(app.item(&id, None).unwrap().folder.as_ref(), Some(&top));
    let folders = browse(&app).folders;
    assert_eq!((folders[1].name.as_str(), folders[1].parent.as_ref()), ("Deep", Some(&top)));
    app.delete_folder(&top).unwrap();
    assert_eq!(app.item(&id, None).unwrap().folder, None);
}

/// Data that a newer version of Yaksha added must survive an edit here.
#[test]
fn unknown_data_is_kept() {
    use serde_json::json;
    use yaksha_vault::{Field, Secret, Summary, Vault};

    let home = Home::new();
    let (mut app, _) = home.with_vault();
    app.lock(LockReason::User);
    let extra = |name: &str| json!({ name: true }).as_object().unwrap().clone();
    let path = home.path("data/vaults/Home.yaksha");
    struct Unseen;
    impl yaksha_vault::SeenGenerations for Unseen {
        fn highest(&self, _: &[u8; 16]) -> Option<u64> {
            None
        }
        fn record(&self, _: &[u8; 16], _: u64) {}
    }
    let mut vault = Vault::open(&path, PASSWORD, &Unseen).unwrap().vault;
    let summary = Summary {
        title: "Ticket".into(),
        username: "".into(),
        urls: vec![],
        item_type: "passkey".into(),
        created: 1,
        modified: 1,
        trashed: None,
        extra: extra("a"),
    };
    let pin = Field {
        name: "pin".into(),
        value: "1234".to_owned().into(),
        concealed: true,
        extra: extra("b"),
    };
    let secret = Secret { fields: vec![pin], notes: "".into(), extra: extra("c") };
    let id = vault.add(summary, secret).unwrap();
    vault.lock();

    app.unlock(PASSWORD).unwrap();
    assert_eq!(titles(&app, View::Type("custom".into()), ""), ["Ticket"]);
    let mut draft = app.edit(&id.to_string()).unwrap();
    draft.notes = "new".to_owned().into();
    app.save(&draft).unwrap();
    app.lock(LockReason::User);

    let vault = Vault::open(&path, PASSWORD, &Unseen).unwrap().vault;
    let listed = vault.list();
    let (_, revision, summary) = &listed[0];
    assert_eq!((*revision, summary.item_type.as_str()), (2, "passkey"));
    let secret = vault.reveal(id, None).unwrap();
    assert!(summary.extra == extra("a") && secret.extra == extra("c"));
    assert!(secret.fields[0].extra == extra("b"));
}
