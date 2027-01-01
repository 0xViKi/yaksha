mod common;

use common::{Home, PASSWORD, code, field, login, titles};
use serde_json::Map;
use yaksha_app::{App, Code, Draft, Health, LockReason, Strength, View, What};
use yaksha_vault::{Field, Secret, SeenGenerations, Summary, Vault};
use zeroize::Zeroizing;

const DAY: i64 = 86_400;
const STRONG: [&str; 3] =
    ["violet heron rides 42 trams", "copper Otter~77 naps", "quiet-Maple 93 drum"];

fn with(title: &str, password: &str) -> Draft {
    Draft { fields: vec![field("password", password, true)], ..login(title) }
}

/// Asks until everything is counted, as the page does.
fn health(app: &mut App) -> Health {
    loop {
        let health = app.health().unwrap();
        if health.checked == health.total_items {
            return health;
        }
    }
}

struct Unseen;
impl SeenGenerations for Unseen {
    fn highest(&self, _: &[u8; 16]) -> Option<u64> {
        None
    }
    fn record(&self, _: &[u8; 16], _: u64) {}
}

/// A title, and the versions of the item as (days ago, password, notes).
type Aged<'a> = (&'a str, &'a [(i64, &'a str, &'a str)]);

/// Adds items as if they had been saved earlier.
fn add_old(home: &Home, items: &[Aged]) {
    let now = std::time::UNIX_EPOCH.elapsed().unwrap().as_secs() as i64;
    let file = home.path("data/vaults/Home.yaksha");
    let mut vault = Vault::open(&file, PASSWORD, &Unseen).unwrap().vault;
    for (title, versions) in items {
        let mut saved = None;
        for (days, password, notes) in *versions {
            let at = now - days * DAY;
            let summary = Summary {
                title: (*title).into(),
                username: String::new(),
                urls: vec![],
                item_type: "login".into(),
                created: at,
                modified: at,
                trashed: None,
                extra: Map::new(),
            };
            let password = Field {
                name: "password".into(),
                value: Zeroizing::new((*password).into()),
                concealed: true,
                extra: Map::new(),
            };
            let secret =
                Secret { fields: vec![password], notes: (*notes).into(), extra: Map::new() };
            saved = Some(match saved {
                None => (vault.add(summary, secret).unwrap(), 1),
                Some((id, revision)) => (id, vault.update(id, revision, summary, secret).unwrap()),
            });
        }
    }
}

#[test]
fn weak_and_reused_passwords_are_found() {
    let home = Home::new();
    let (mut app, _) = home.with_vault();
    app.save(&with("Weak", "password1")).unwrap();
    app.save(&with("Strong", STRONG[0])).unwrap();
    app.save(&with("Twin A", STRONG[1])).unwrap();
    let twin = app.save(&with("Twin B", STRONG[1])).unwrap().id;
    app.save(&Draft { item_type: "note".into(), fields: vec![], ..login("Note") }).unwrap();
    app.save(&with("Empty", "")).unwrap();

    let found = health(&mut app);
    assert_eq!((found.total, found.good, found.weak, found.reused, found.old), (4, 1, 1, 2, 0));
    assert_eq!(titles(&app, View::Weak, ""), ["Weak"]);
    assert_eq!(titles(&app, View::Reused, ""), ["Twin A", "Twin B"]);
    assert_eq!(titles(&app, View::Reused, "twin b"), ["Twin B"], "the filter works there too");
    assert_eq!(titles(&app, View::Old, ""), [""; 0]);

    // Trash does not count, so the other one is unique again.
    app.trash(&twin).unwrap();
    let found = health(&mut app);
    assert_eq!((found.total, found.good, found.reused), (3, 2, 0));
}

#[test]
fn a_password_ages_from_its_own_last_change() {
    let home = Home::new();
    let (mut app, _) = home.with_vault();
    app.lock(LockReason::User);
    add_old(
        &home,
        &[
            ("Note changed", &[(700, STRONG[0], ""), (10, STRONG[0], "a new note")]),
            ("Password changed", &[(700, STRONG[0], ""), (10, STRONG[1], "")]),
            ("Nearly", &[(360, STRONG[2], "")]),
        ],
    );
    app.unlock(PASSWORD).unwrap();
    assert_eq!(health(&mut app).old, 1);
    assert_eq!(titles(&app, View::Old, ""), ["Note changed"]);
}

#[test]
fn health_needs_an_open_vault_and_does_not_keep_it_open() {
    let home = Home::new();
    let (mut app, _) = home.with_vault();
    app.save(&with("Weak", "password1")).unwrap();
    health(&mut app);
    let later = std::time::Instant::now() + std::time::Duration::from_secs(100);
    let before = app.locks_in(later).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(20));
    health(&mut app);
    assert_eq!(app.locks_in(later).unwrap(), before, "counting is not use");

    app.lock(LockReason::User);
    assert_eq!(code(app.health()), Code::Locked);
    app.unlock(PASSWORD).unwrap();
    assert_eq!(titles(&app, View::Weak, ""), [""; 0], "nothing is kept over a lock");
}

#[test]
fn rows_say_what_can_be_copied() {
    let home = Home::new();
    let (mut app, _) = home.with_vault();
    let site = app.save(&with("Site", STRONG[0])).unwrap().id;
    let note = Draft {
        item_type: "note".into(),
        username: String::new(),
        urls: vec![],
        fields: vec![],
        ..login("Note")
    };
    let note = app.save(&note).unwrap().id;
    let wifi = Draft {
        item_type: "custom".into(),
        fields: vec![field("network", "Hall", false), field("passphrase", "made up", true)],
        ..login("Wi-Fi")
    };
    let wifi = app.save(&wifi).unwrap().id;
    health(&mut app);

    let rows = common::rows(&app, View::All, "");
    let can: Vec<_> = rows
        .iter()
        .map(|r| (r.title.as_str(), r.has_username, r.has_password, r.website.as_str(), r.strength))
        .collect();
    assert_eq!(can[0], ("Note", false, false, "", None));
    assert_eq!(can[1], ("Site", true, true, "https://example.test", Some(Strength::VeryStrong)));
    assert_eq!((can[2].0, can[2].2), ("Wi-Fi", true));

    assert_eq!(*app.copy_text_of(&site, What::Username).unwrap(), "robin@example.test");
    assert_eq!(*app.copy_text_of(&site, What::Password).unwrap(), STRONG[0]);
    assert_eq!(*app.copy_text_of(&site, What::Website).unwrap(), "https://example.test");
    assert_eq!(*app.copy_text_of(&wifi, What::Password).unwrap(), "made up");
    for what in [What::Username, What::Password, What::Website] {
        assert_eq!(code(app.copy_text_of(&note, what)), Code::Invalid);
    }
}
