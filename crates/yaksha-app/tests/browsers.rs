//! What a browser gets, and above all what it doesn't.

mod common;

use std::time::{Duration, Instant};

use data_encoding::BASE64;
use qrcode::QrCode;

use common::{Home, PASSWORD, field, login};
use yaksha_app::{
    App, Attention, Connection, LockReason, Outcome, Preferences, Query, View, WishKind,
};
use yaksha_browser::{Ask, Event, Kinship, Login, Places, Refusal, Reply, State};

const NOW: i64 = 1_800_000_000;
const PAGE: &str = "https://example.test/login";

fn hello(app: &mut App, key: Option<&str>) -> Connection {
    let connection = app.browser_connected();
    let key = key.map(|key| key.to_owned().into());
    assert!(matches!(app.browser_ask(connection, Ask::Hello { key }, NOW), Outcome::Reply(_)));
    connection
}

fn connect(app: &mut App, connection: Connection, now: i64) -> Result<String, Refusal> {
    match app.browser_ask(connection, Ask::Connect { name: "Firefox".into() }, now) {
        Outcome::Show(Reply::Compare { code }) => Ok(code),
        Outcome::Refuse(problem) | Outcome::Close(problem) => Err(problem.code),
        _ => panic!("another answer"),
    }
}

/// Allows a new browser, and returns its connection and key.
fn allowed(app: &mut App) -> (Connection, String) {
    let connection = hello(app, None);
    let code = connect(app, connection, NOW).unwrap();
    app.allow_browser(&code, NOW).unwrap();
    let news = app.browser_news(NOW);
    let key = news.into_iter().find_map(|(to, event)| match event {
        Event::Allowed { key } if to == connection => Some(key.to_string()),
        _ => None,
    });
    (connection, key.unwrap())
}

fn logins(app: &mut App, from: Connection, url: &str) -> Result<Vec<Login>, Refusal> {
    match app.browser_ask(from, Ask::Logins { url: url.into() }, NOW) {
        Outcome::Reply(Reply::Logins { logins, .. }) => Ok(logins),
        Outcome::Refuse(problem) => Err(problem.code),
        _ => panic!("another answer"),
    }
}

fn password(
    app: &mut App,
    from: Connection,
    url: &str,
    login: &str,
    now: i64,
) -> Result<String, Refusal> {
    match app.browser_ask(from, Ask::Login { url: url.into(), login: login.into() }, now) {
        Outcome::Reply(Reply::Login { password, .. }) => Ok(password.to_string()),
        Outcome::Refuse(problem) | Outcome::Close(problem) => Err(problem.code),
        _ => panic!("another answer"),
    }
}

fn states(app: &mut App, connection: Connection) -> Vec<State> {
    let news = app.browser_news(NOW).into_iter().filter(|(to, _)| *to == connection);
    news.filter_map(|(_, event)| if let Event::State(state) = event { Some(state) } else { None })
        .collect()
}

#[test]
fn nothing_before_it_is_allowed() {
    let home = Home::new();
    let (mut app, _) = home.with_vault();
    let id = app.save(&login("Example")).unwrap().id;
    let wrong = "0".repeat(64);
    for key in [None, Some(""), Some(wrong.as_str())] {
        let browser = hello(&mut app, key);
        let state = states(&mut app, browser).remove(0);
        // Not even the name of the vault, or whether it is open.
        assert!(!state.allowed && !state.open && state.vault.is_none() && state.look.is_none());
        assert_eq!(logins(&mut app, browser, PAGE), Err(Refusal::NotAllowed));
        assert_eq!(password(&mut app, browser, PAGE, &id, NOW), Err(Refusal::NotAllowed));
        let answer = app.browser_ask(browser, Ask::Lock {}, NOW);
        assert!(matches!(answer, Outcome::Refuse(p) if p.code == Refusal::NotAllowed));
    }
    let silent = app.browser_connected();
    assert!(states(&mut app, silent).is_empty(), "it has not said hello");
}

#[test]
fn allowing_a_browser() {
    let home = Home::new();
    let (mut app, _) = home.with_vault();
    app.save(&login("Example")).unwrap();
    let browser = hello(&mut app, None);
    let code = connect(&mut app, browser, NOW).unwrap();
    assert!(code.len() == 4 && code.bytes().all(|digit| digit.is_ascii_digit()));
    assert_eq!(connect(&mut app, browser, NOW).unwrap(), code, "asking again changes nothing");
    let pairing = app.status().pairing.unwrap();
    assert_eq!((pairing.name.as_str(), pairing.code.as_str()), ("Firefox", code.as_str()));

    let other = hello(&mut app, None);
    assert_eq!(connect(&mut app, other, NOW), Err(Refusal::Busy));
    let wrong = if code == "0000" { "1111" } else { "0000" };
    assert!(app.allow_browser(wrong, NOW).is_err());
    app.allow_browser(&code, NOW).unwrap();
    assert!(app.allow_browser(&code, NOW).is_err(), "only once");
    assert!(app.status().pairing.is_none());

    let news = app.browser_news(NOW);
    let [(to, Event::Allowed { key }), (also, Event::State(state))] = &news[..2] else { panic!() };
    assert_eq!((to, also), (&browser, &browser));
    assert!(state.allowed && state.open);
    assert_eq!(state.vault.as_deref(), Some("Home"));
    assert_eq!(state.look.as_ref().unwrap().accent, "fusion");
    assert_eq!(key.len(), 64);
    assert_eq!(logins(&mut app, browser, PAGE).unwrap().len(), 1);
    assert_eq!(logins(&mut app, other, PAGE), Err(Refusal::NotAllowed));
    let settings = std::fs::read_to_string(home.path("config/settings.json")).unwrap();
    assert!(settings.contains("Firefox") && !settings.contains(key.as_str()));

    // The key works after a restart too.
    let key = key.to_string();
    drop(app);
    let mut app = home.start();
    let browser = hello(&mut app, Some(&key));
    let state = states(&mut app, browser).remove(0);
    assert!(state.allowed && !state.open && state.locks_at.is_none());
    assert_eq!(logins(&mut app, browser, PAGE), Err(Refusal::Locked));
}

#[test]
fn a_question_waits_for_the_vault_and_ends() {
    let home = Home::new();
    let (mut app, _) = home.with_vault();
    app.lock(LockReason::User);
    let browser = hello(&mut app, None);
    let code = connect(&mut app, browser, NOW).unwrap();
    assert!(app.status().pairing.is_none());
    assert_eq!(app.tray().attention, Some(Attention::Browser), "the tray says so at once");
    assert!(app.allow_browser(&code, NOW).is_err());
    app.unlock(PASSWORD).unwrap();
    assert_eq!(app.status().pairing.unwrap().code, code);

    let refused = |app: &mut App, now| {
        let news = app.browser_news(now);
        news.iter().any(|(to, event)| *to == browser && matches!(event, Event::Refused {}))
    };
    assert!(!refused(&mut app, NOW + 299));
    assert!(app.allow_browser(&code, NOW + 300).is_err());
    assert!(refused(&mut app, NOW + 300));
    assert!(app.status().pairing.is_none());
    assert_eq!(app.tray().attention, None);

    connect(&mut app, browser, NOW + 300).unwrap();
    app.refuse_browser(NOW + 310);
    assert!(refused(&mut app, NOW + 310));
    assert_eq!(connect(&mut app, browser, NOW + 339), Err(Refusal::Busy), "no nagging");
    connect(&mut app, browser, NOW + 340).unwrap();
    app.browser_gone(browser);
    assert!(app.status().pairing.is_none());
}

#[test]
fn names_are_cleaned() {
    let home = Home::new();
    let (mut app, _) = home.with_vault();
    let long = "x".repeat(500);
    for (claimed, shown) in
        [("Fire\u{202e}fox\n", "Firefox"), (" \u{200b} ", "A browser"), (&long, &long[..40])]
    {
        let browser = app.browser_connected();
        app.browser_ask(browser, Ask::Connect { name: claimed.into() }, NOW);
        assert_eq!(app.status().pairing.unwrap().name, shown);
        app.browser_gone(browser);
    }
}

#[test]
fn only_logins_for_this_address() {
    let home = Home::new();
    let (mut app, _) = home.with_vault();
    let id = app.save(&login("Example")).unwrap().id;
    let mut other = login("Other");
    other.urls = vec!["https://other.test".into()];
    let other = app.save(&other).unwrap().id;
    let mut note = login("Note");
    note.item_type = "note".into();
    let note = app.save(&note).unwrap().id;
    let gone = app.save(&login("Gone")).unwrap().id;
    app.trash(&gone).unwrap();
    let mut codes = login("Codes");
    codes.fields = vec![field("one-time code", "JBSWY3DPEHPK3PXP", true)];
    codes.favourite = true;
    let codes = app.save(&codes).unwrap().id;
    let (browser, _) = allowed(&mut app);

    let found = logins(&mut app, browser, PAGE).unwrap();
    assert_eq!(found.iter().map(|l| &l.id).collect::<Vec<_>>(), [&codes, &id]);
    assert_eq!([found[0].has_password, found[0].has_code], [false, true]);
    assert_eq!([found[1].has_password, found[1].has_code], [true, false]);
    assert!(!format!("{found:?}").contains("river-Anvil-60"));

    assert_eq!(password(&mut app, browser, PAGE, &id, NOW).unwrap(), "river-Anvil-60");
    for wrong in [&other, &note, &gone, "", "no id", &id[1..]] {
        let answer = password(&mut app, browser, PAGE, wrong, NOW);
        assert_eq!(answer, Err(Refusal::NotFound), "{wrong}");
    }
    for page in [
        "http://example.test/",
        "https://example.test:444/",
        "https://example.test.evil.test/",
        "https://example.test@evil.test/",
        "https://login.example.test/",
        "javascript:1",
        "",
    ] {
        assert!(logins(&mut app, browser, page).unwrap().is_empty(), "{page}");
        assert_eq!(password(&mut app, browser, page, &id, NOW), Err(Refusal::NotFound), "{page}");
    }

    let ask = |app: &mut App, login: &str, copy| {
        let (url, login) = (PAGE.into(), login.into());
        let ask =
            if copy { Ask::CopyCode { url, login } } else { Ask::Code { url, login, fill: true } };
        app.browser_ask(browser, ask, NOW)
    };
    let Outcome::Reply(Reply::Code { code, ends, .. }) = ask(&mut app, &codes, false) else {
        panic!()
    };
    assert!(code.len() == 6 && (NOW + 1..=NOW + 30).contains(&ends));
    assert!(matches!(ask(&mut app, &codes, true), Outcome::Copy(copied) if *copied == *code));
    assert!(matches!(ask(&mut app, &id, false), Outcome::Refuse(p) if p.code == Refusal::NotFound));

    let filled = app.browsers(&[]).unwrap().filled;
    let filled: Vec<_> = filled.iter().map(|f| (f.title.as_str(), f.code)).collect();
    assert_eq!(filled, [("Codes", true), ("Codes", true), ("Example", false)]);
    app.lock(LockReason::User);
    assert_eq!(logins(&mut app, browser, PAGE), Err(Refusal::Locked));
    assert_eq!(password(&mut app, browser, PAGE, &id, NOW), Err(Refusal::Locked));
    app.unlock(PASSWORD).unwrap();
    assert!(app.browsers(&[]).unwrap().filled.is_empty(), "the list ends with the lock");
}

#[test]
fn only_filling_puts_off_the_lock() {
    let home = Home::new();
    let (mut app, _) = home.with_vault();
    let id = app.save(&login("Example")).unwrap().id;
    app.update_preferences(Preferences { lock_after: Some(30), ..Preferences::default() }).unwrap();
    let (browser, _) = allowed(&mut app);
    std::thread::sleep(Duration::from_millis(1200));
    let left = |app: &App| app.locks_in(Instant::now()).unwrap().as_secs_f64();
    logins(&mut app, browser, PAGE).unwrap();
    password(&mut app, browser, PAGE, "", NOW).unwrap_err();
    assert!(left(&app) < 29.0);
    password(&mut app, browser, PAGE, &id, NOW).unwrap();
    assert!(left(&app) > 29.0);
}

#[test]
fn too_many_addresses() {
    let home = Home::new();
    let (mut app, _) = home.with_vault();
    let mut many = login("Many");
    many.urls = (0..30).map(|n| format!("https://site{n}.test")).collect();
    let id = app.save(&many).unwrap().id;
    let (browser, key) = allowed(&mut app);
    let get = |app: &mut App, from, site: usize, now| {
        password(app, from, &format!("https://site{site}.test/"), &id, now)
    };
    for now in [NOW, NOW + 60] {
        for site in 0..20 {
            get(&mut app, browser, site, now).unwrap();
            get(&mut app, browser, site, now).unwrap();
        }
    }
    // Connecting again does not start a new count.
    let again = hello(&mut app, Some(&key));
    assert_eq!(get(&mut app, again, 20, NOW + 119), Err(Refusal::Busy));
    for connection in [browser, again, hello(&mut app, Some(&key))] {
        assert_eq!(get(&mut app, connection, 1, NOW + 119), Err(Refusal::NotAllowed));
    }
    assert!(app.browsers(&[]).unwrap().allowed.is_empty());
}

#[test]
fn a_removed_browser_loses_access_at_once() {
    let home = Home::new();
    let (mut app, _) = home.with_vault();
    app.save(&login("Example")).unwrap();
    let (browser, key) = allowed(&mut app);
    let (stays, _) = allowed(&mut app);
    let view = app.browsers(&[]).unwrap();
    assert!(view.allowed.len() == 2 && view.allowed.iter().all(|b| b.connected));
    app.remove_browser(&view.allowed[0].id).unwrap();
    assert!(!states(&mut app, browser).remove(0).allowed);
    assert_eq!(logins(&mut app, browser, PAGE), Err(Refusal::NotAllowed));
    let again = hello(&mut app, Some(&key));
    assert_eq!(logins(&mut app, again, PAGE), Err(Refusal::NotAllowed));
    assert!(logins(&mut app, stays, PAGE).is_ok());
}

#[test]
fn changes_are_told_once() {
    let home = Home::new();
    let (mut app, _) = home.with_vault();
    let (browser, _) = allowed(&mut app);
    assert!(states(&mut app, browser).is_empty(), "nothing changed");
    let other = Preferences { accent: yaksha_app::Accent::Arctic, ..app.preferences().clone() };
    app.update_preferences(other).unwrap();
    assert_eq!(states(&mut app, browser).remove(0).look.unwrap().accent, "arctic");
    app.lock(LockReason::User);
    let state = states(&mut app, browser).remove(0);
    assert!(state.allowed && !state.open);
    assert!(states(&mut app, browser).is_empty());
}

#[test]
fn which_browsers_are_on() {
    let home = Home::new();
    let (mut app, _) = home.with_vault();
    assert!(app.browsers_on().is_empty());
    app.set_browser("firefox", true).unwrap();
    app.set_browser("edge", true).unwrap();
    app.set_browser("edge", false).unwrap();
    assert!(app.set_browser("../firefox", true).is_err());
    drop(app);
    let app = home.start();
    assert_eq!(app.browsers_on().iter().map(|b| b.name()).collect::<Vec<_>>(), ["Firefox"]);
    assert!(app.browsers(&[]).is_err(), "the page is behind the lock");
}

#[test]
fn a_code_can_be_watched() {
    let home = Home::new();
    let (mut app, _) = home.with_vault();
    let mut codes = login("Codes");
    codes.fields = vec![field("one-time code", "JBSWY3DPEHPK3PXP", true)];
    let id = app.save(&codes).unwrap().id;
    let (browser, _) = allowed(&mut app);
    std::thread::sleep(Duration::from_millis(50));
    let left = app.locks_in(Instant::now()).unwrap();
    let ask = Ask::Code { url: PAGE.into(), login: id, fill: false };
    let answer = app.browser_ask(browser, ask, NOW);
    assert!(matches!(answer, Outcome::Reply(Reply::Code { .. })));
    assert!(app.locks_in(Instant::now()).unwrap() <= left, "this is not use");
    assert!(app.browsers(&[]).unwrap().filled.is_empty());
}

#[test]
fn the_last_used_login_comes_first() {
    let home = Home::new();
    let (mut app, _) = home.with_vault();
    let first = app.save(&login("First")).unwrap().id;
    let mut second = login("Second");
    second.favourite = true;
    app.save(&second).unwrap();
    let (browser, _) = allowed(&mut app);
    let order = |app: &mut App| {
        let found = logins(app, browser, PAGE).unwrap();
        found.into_iter().map(|login| login.title).collect::<Vec<_>>()
    };
    assert_eq!(order(&mut app), ["Second", "First"]);
    password(&mut app, browser, PAGE, &first, NOW).unwrap();
    assert_eq!(order(&mut app), ["First", "Second"]);
    app.lock(LockReason::User);
    app.unlock(PASSWORD).unwrap();
    assert_eq!(order(&mut app), ["Second", "First"], "forgotten with the lock");
}

#[test]
fn saving_what_was_typed() {
    let home = Home::new();
    let (mut app, _) = home.with_vault();
    let (browser, _) = allowed(&mut app);
    let check = |app: &mut App, username: &str, password: &str, login: Option<&str>| {
        let (username, password) = (username.into(), password.to_owned().into());
        let ask = Ask::Check { url: PAGE.into(), username, password, login: login.map(Into::into) };
        match app.browser_ask(browser, ask, NOW) {
            Outcome::Reply(reply) => reply,
            _ => panic!("another answer"),
        }
    };
    let save = |app: &mut App, url: &str, username: &str, password: &str, login: Option<&str>| {
        let (username, password) = (username.into(), password.to_owned().into());
        let ask = Ask::Save { url: url.into(), username, password, login: login.map(Into::into) };
        match app.browser_ask(browser, ask, NOW) {
            Outcome::Reply(Reply::Done {}) => Ok(()),
            Outcome::Refuse(problem) => Err(problem.code),
            _ => panic!("another answer"),
        }
    };
    assert!(matches!(check(&mut app, "robin", "one", None), Reply::New {}));
    save(&mut app, PAGE, "robin", "one", None).unwrap();
    save(&mut app, PAGE, "robin", "one", None).unwrap();
    let found = logins(&mut app, browser, PAGE).unwrap();
    assert_eq!(found.len(), 1, "a second click saves nothing");
    let id = found[0].id.as_str();
    let item = app.item(id, None).unwrap();
    assert_eq!(
        (item.title.as_str(), item.urls[0].as_str()),
        ("example.test", "https://example.test")
    );

    assert!(matches!(check(&mut app, " Robin", "one", None), Reply::Known {}));
    assert!(matches!(check(&mut app, "", "one", None), Reply::Known {}));
    assert!(matches!(check(&mut app, "mara", "one", None), Reply::New {}));
    assert!(
        matches!(check(&mut app, "robin", "two", None), Reply::Changed { login } if login.id == id)
    );
    assert!(matches!(check(&mut app, "", "two", None), Reply::Changed { login } if login.id == id));
    save(&mut app, PAGE, "robin", "two", Some(id)).unwrap();
    assert_eq!(password(&mut app, browser, PAGE, id, NOW).unwrap(), "two");
    assert_eq!(app.item(id, None).unwrap().versions, 2, "the old password is kept");

    // With two logins and no username, only the one that was filled can be meant.
    save(&mut app, PAGE, "mara", "three", None).unwrap();
    assert!(matches!(check(&mut app, "", "four", None), Reply::New {}));
    assert!(
        matches!(check(&mut app, "", "four", Some(id)), Reply::Changed { login } if login.id == id)
    );

    let elsewhere = "https://evil.test/";
    assert_eq!(save(&mut app, elsewhere, "robin", "x", Some(id)), Err(Refusal::NotFound));
    assert_eq!(save(&mut app, PAGE, "robin", "", None), Err(Refusal::Invalid));
    assert_eq!(save(&mut app, "file:///a", "robin", "x", None), Err(Refusal::Invalid));
    assert_eq!(save(&mut app, PAGE, "robin", &"x".repeat(5000), None), Err(Refusal::Invalid));
    app.lock(LockReason::User);
    assert_eq!(save(&mut app, PAGE, "robin", "x", None), Err(Refusal::Locked));
}

fn nearly(app: &mut App, browser: Connection, url: &str) -> Vec<(String, Kinship)> {
    match app.browser_ask(browser, Ask::Logins { url: url.into() }, NOW) {
        Outcome::Reply(Reply::Logins { near, .. }) => {
            near.into_iter().map(|near| (near.site, near.kinship)).collect()
        }
        _ => panic!("another answer"),
    }
}

#[test]
fn a_related_address_is_added_only_in_the_window() {
    let home = Home::new();
    let (mut app, _) = home.with_vault();
    let mut item = login("Shop");
    item.urls = vec!["https://example.com".into()];
    let id = app.save(&item).unwrap().id;
    let (browser, _) = allowed(&mut app);
    let (here, fake) = ("https://accounts.example.com", "https://examp1e.com");
    assert_eq!(nearly(&mut app, browser, "https://example.com"), []);
    assert_eq!(nearly(&mut app, browser, here), [("example.com".into(), Kinship::Related)]);
    assert_eq!(nearly(&mut app, browser, fake), [("example.com".into(), Kinship::Lookalike)]);

    let ask = |app: &mut App, url: &str| {
        let ask = Ask::UseHere { url: url.into(), login: id.clone() };
        app.browser_ask(browser, ask, NOW)
    };
    assert!(matches!(ask(&mut app, fake), Outcome::Refuse(_)), "only for related ones");
    assert!(matches!(ask(&mut app, here), Outcome::Show(_)));
    assert!(password(&mut app, browser, here, &id, NOW).is_err(), "nobody said yes yet");
    let wish = app.status().wish.unwrap();
    assert_eq!((wish.kind, wish.title.as_str()), (WishKind::UseHere, "Shop"));
    assert_eq!(
        (wish.site.as_deref(), wish.saved.as_str()),
        (Some("accounts.example.com"), "example.com")
    );
    assert!(app.use_here(wish.number + 1).is_err());
    assert!(app.make_login(wish.number, "", String::new(), "x".to_owned().into()).is_err());
    app.use_here(wish.number).unwrap();
    assert!(app.status().wish.is_none() && app.use_here(wish.number).is_err());
    let news = app.browser_news(NOW);
    assert!(news.iter().any(|(_, event)| matches!(event, Event::Changed {})));
    password(&mut app, browser, here, &id, NOW).unwrap();
    assert_eq!(app.item(&id, None).unwrap().urls.len(), 2);

    ask(&mut app, "https://shop.example.com");
    app.lock(LockReason::User);
    app.unlock(PASSWORD).unwrap();
    assert!(app.status().wish.is_none(), "forgotten with the lock");
}

#[test]
fn a_new_login_from_the_generator() {
    let home = Home::new();
    let (mut app, _) = home.with_vault();
    let (browser, _) = allowed(&mut app);
    let url = Some("https://www.trains.example:8443".to_owned());
    let ask = Ask::Generate { url, username: " mara\u{202e}".into() };
    assert!(matches!(app.browser_ask(browser, ask, NOW), Outcome::Generator(_)));
    assert_eq!(app.tray().attention, None, "its window is already open");
    let wish = app.status().wish.unwrap();
    assert_eq!(
        (wish.site.as_deref(), wish.username.as_str()),
        (Some("trains.example:8443"), "mara")
    );
    assert!(app.make_login(wish.number, "", "mara".into(), String::new().into()).is_err());
    assert!(app.status().wish.is_some(), "still there for another try");
    app.make_login(wish.number, "", "mara".into(), "made".to_owned().into()).unwrap();
    let news = app.browser_news(NOW);
    let made = news.into_iter().find_map(|(_, event)| match event {
        Event::Made { url, login } => Some((url, login)),
        _ => None,
    });
    let (url, id) = made.unwrap();
    assert_eq!(url, "https://www.trains.example:8443", "as the browser wrote it");
    assert_eq!(password(&mut app, browser, &url, &id, NOW).unwrap(), "made");

    let ask = Ask::Generate { url: Some("file:///a".into()), username: String::new() };
    assert!(matches!(app.browser_ask(browser, ask, NOW), Outcome::Refuse(_)));
    let ask = Ask::Generate { url: None, username: String::new() };
    assert!(matches!(app.browser_ask(browser, ask, NOW), Outcome::Generator(_)));
    let wish = app.status().wish.unwrap();
    assert!(wish.site.is_none());
    assert!(app.make_login(wish.number, " ", "".into(), "made".to_owned().into()).is_err());
    app.make_login(wish.number, "Router", "admin".into(), "made".to_owned().into()).unwrap();
    assert!(!app.generator_wanted());
    let news = app.browser_news(NOW);
    assert!(!news.iter().any(|(_, event)| matches!(event, Event::Made { .. })), "nothing to fill");
    let found = app.browse(&Query { view: View::All, text: "Router".into() }).unwrap().rows;
    let item = app.item(&found[0].id, None).unwrap();
    assert_eq!((found.len(), item.username.as_str(), item.urls.len()), (1, "admin", 0));

    let ask = || Ask::Generate { url: None, username: String::new() };
    app.browser_ask(browser, ask(), NOW);
    app.close_generator();
    assert!(app.status().wish.is_none());
    app.browser_ask(browser, ask(), NOW);
    app.browser_gone(browser);
    assert!(!app.generator_wanted(), "the browser is gone");
}

#[test]
fn the_generator_waits_for_the_master_password() {
    let home = Home::new();
    let (mut app, _) = home.with_vault();
    let (browser, _) = allowed(&mut app);
    let stranger = app.browser_connected();
    app.lock(LockReason::User);
    let ask = || Ask::Generate { url: Some(PAGE.into()), username: "mara".into() };
    assert!(matches!(app.browser_ask(stranger, ask(), NOW), Outcome::Refuse(_)), "not allowed");
    assert!(!app.generator_wanted());
    assert!(matches!(app.browser_ask(browser, ask(), NOW), Outcome::Generator(_)));
    assert!(app.generator_wanted());
    assert!(app.status().wish.is_none(), "the locked window says nothing about it");
    app.unlock(PASSWORD).unwrap();
    assert_eq!(app.status().wish.unwrap().username, "mara");
    app.lock(LockReason::User);
    assert!(!app.generator_wanted(), "forgotten with the lock");
}

/// A picture of a QR code as the extension sends it.
fn picture(text: &str) -> (usize, String) {
    let code = QrCode::new(text).unwrap();
    let (cells, dot, edge) = (code.width(), 4, 16);
    let width = cells * dot + 2 * edge;
    let mut points = vec![255u8; width * width];
    for (i, color) in code.to_colors().into_iter().enumerate() {
        for place in 0..dot * dot {
            let x = edge + i % cells * dot + place % dot;
            let y = edge + i / cells * dot + place / dot;
            points[y * width + x] = color.select(20, 240);
        }
    }
    (width, BASE64.encode(&points))
}

#[test]
fn a_key_from_a_qr_code() {
    let home = Home::new();
    let (mut app, _) = home.with_vault();
    let id = app.save(&login("Shop")).unwrap().id;
    let (browser, _) = allowed(&mut app);
    let read = |app: &mut App, (width, points): (usize, String)| {
        app.browser_ask(
            browser,
            Ask::ReadKey { url: PAGE.into(), width, points: points.into() },
            NOW,
        )
    };
    let add = |app: &mut App, url: &str, now| {
        let ask = Ask::AddKey { url: url.into(), login: id.clone() };
        matches!(app.browser_ask(browser, ask, now), Outcome::Reply(Reply::Done {}))
    };
    assert!(!add(&mut app, PAGE, NOW), "nothing was read");
    let link = "otpauth://totp/Shop:robin?secret=JBSWY3DPEHPK3PXP&issuer=Shop";
    for wrong in [
        picture("https://example.test"),
        picture("otpauth://hotp/Shop?secret=JBSWY3DPEHPK3PXP&counter=1"),
        picture("otpauth-migration://offline?data=abc"),
        (0, String::new()),
        (7, BASE64.encode(&[0; 49])),
        (100, BASE64.encode(&[0; 10_001])),
        (100, BASE64.encode(&[128; 10_000])),
        (100, "not base64".into()),
        (usize::MAX, BASE64.encode(&[0; 100])),
    ] {
        assert!(matches!(read(&mut app, wrong), Outcome::Refuse(_)));
    }
    assert!(matches!(read(&mut app, picture(link)), Outcome::Reply(Reply::Key {})));
    assert!(!add(&mut app, PAGE, NOW + 200), "too late");
    read(&mut app, picture(link));
    assert!(add(&mut app, PAGE, NOW));
    assert!(!add(&mut app, PAGE, NOW), "only once");
    assert!(logins(&mut app, browser, PAGE).unwrap()[0].has_code);
    read(&mut app, picture(link));
    app.lock(LockReason::User);
    app.unlock(PASSWORD).unwrap();
    assert!(!add(&mut app, PAGE, NOW), "forgotten with the lock");
}

#[test]
fn chosen_fields_are_kept_in_the_vault() {
    let home = Home::new();
    let (mut app, _) = home.with_vault();
    let (browser, _) = allowed(&mut app);
    let chosen =
        |name: &str| Some(Places { username: Some(name.into()), password: None, code: None });
    let keep = |app: &mut App, url: &str, places, now| {
        let ask = Ask::Remember { url: url.into(), places };
        matches!(app.browser_ask(browser, ask, now), Outcome::Reply(Reply::Done {}))
    };
    let kept = |app: &mut App, url: &str| match app.browser_ask(
        browser,
        Ask::Logins { url: url.into() },
        NOW,
    ) {
        Outcome::Reply(Reply::Logins { places, .. }) => places.map(|places| *places),
        _ => panic!("another answer"),
    };
    assert!(keep(&mut app, PAGE, chosen("a"), NOW));
    assert!(!keep(&mut app, PAGE, chosen(&"a".repeat(501)), NOW));
    assert!(!keep(
        &mut app,
        PAGE,
        Some(Places { username: None, password: None, code: None }),
        NOW
    ));
    app.lock(LockReason::User);
    app.unlock(PASSWORD).unwrap();
    assert_eq!(kept(&mut app, PAGE), chosen("a"));
    assert_eq!(kept(&mut app, "https://other.test"), None);
    for i in 0..200 {
        assert!(keep(&mut app, &format!("https://s{i}.test"), chosen("b"), NOW + 100 * i));
    }
    assert_eq!(kept(&mut app, PAGE), None, "the oldest makes room");
    assert_eq!(kept(&mut app, "https://s0.test"), chosen("b"));
    assert!(keep(&mut app, "https://s0.test", None, NOW + 100_000));
    assert_eq!(kept(&mut app, "https://s0.test"), None);
}
