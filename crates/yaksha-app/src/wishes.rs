//! What a browser may ask beyond filling: a new login from the generator, a login of a related
//! address, the key in a QR code, and which fields of a website take a login.
//!
//! New logins and new addresses are decided in the window, never by the browser.

use std::panic::catch_unwind;

use data_encoding::BASE64;
use rqrr::PreparedImage;
use serde::Serialize;
use serde_json::{Map, Value, json};
use yaksha_browser::{Event, Places, Problem, Refusal, Site, related};
use yaksha_vault::{ItemId, Organiser};
use zeroize::Zeroizing;

use crate::app::{App, Screen};
use crate::browser::{
    Connection, LONGEST_TYPED, failed, gone, is_invisible, logins_of, problem, short,
};
use crate::items::parse_id;
use crate::one_time::{CODE_FIELD, CodeKey};
use crate::view::{Draft, DraftField};
use crate::{AppError, page_types};

/// Where the organiser keeps the fields. Older versions keep it without using it.
const PLACES: &str = "browser_places";
const MOST_PLACES: usize = 200;
/// Bytes that describe one field.
const LONGEST_PLACE: usize = 500;
/// Seconds that a key from a QR code waits for its login.
const KEY_WAITS: i64 = 120;
/// Points across a picture. Enough for the largest code that holds a key.
const WIDEST: usize = 600;

page_types! {
    /// Something that a browser asked for, and the user decides.
    #[derive(Debug, Clone, PartialEq, Eq, Serialize)]
    pub struct WishView {
        /// Each one has another number, so that a click can't count for the next.
        pub number: u32,
        pub kind: WishKind,
        /// The website, or nothing if only the generator is wanted.
        pub site: Option<String>,
        /// For a new login: what was typed on the page. Otherwise the login's own.
        pub username: String,
        /// The login to use here too, and where it was saved.
        pub title: String,
        pub saved: String,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
    #[serde(rename_all = "snake_case")]
    pub enum WishKind {
        NewLogin,
        UseHere,
    }
}

pub(crate) struct Wish {
    pub(crate) connection: Connection,
    /// As the browser wrote it, to find the page again.
    url: String,
    page: Option<Site>,
    login: Option<ItemId>,
    pub(crate) view: WishView,
}

pub(crate) struct ReadKey {
    link: Zeroizing<String>,
    page: Site,
    ends: i64,
}

impl App {
    // For the window

    pub(crate) fn wish(&self) -> Option<WishView> {
        let wish = self.browsers.wish.as_ref().filter(|_| self.screen() == Screen::Open)?;
        Some(wish.view.clone())
    }

    /// Whether a browser waits for the generator. True while the vault is locked, too.
    pub fn generator_wanted(&self) -> bool {
        self.browsers.wish.as_ref().is_some_and(|wish| wish.view.kind == WishKind::NewLogin)
    }

    /// The user closed the generator's window.
    pub fn close_generator(&mut self) {
        self.browsers.wish.take_if(|wish| wish.view.kind == WishKind::NewLogin);
    }

    /// Saves the login that the user made for a website, and tells the browser. Without a website,
    /// it needs a title.
    pub fn make_login(
        &mut self,
        number: u32,
        title: &str,
        username: String,
        password: Zeroizing<String>,
    ) -> Result<(), AppError> {
        let wish = self.take_wish(number, WishKind::NewLogin)?;
        let title = title.trim();
        let draft = match &wish.page {
            _ if password.is_empty() => Err("There is nothing to save."),
            Some(page) => Ok(new_login(page, username, password)),
            None if title.is_empty() => Err("Type a name first."),
            None => Ok(login(title.into(), Vec::new(), username, password)),
        };
        match draft.map_err(AppError::invalid).and_then(|draft| self.save(&draft)) {
            Ok(saved) => {
                let Wish { connection, url, page, .. } = wish;
                if page.is_some() {
                    self.browsers.tell(connection, Event::Made { url, login: saved.id });
                }
                Ok(())
            }
            Err(error) => {
                // The password is still in the window, for another try.
                self.browsers.wish = Some(wish);
                Err(error)
            }
        }
    }

    /// Adds the address of the page to the login.
    pub fn use_here(&mut self, number: u32) -> Result<(), AppError> {
        let wish = self.take_wish(number, WishKind::UseHere)?;
        let (Some(page), Some(login)) = (wish.page, wish.login) else { return Err(over()) };
        let mut draft = self.edit(&login.to_string())?;
        // It may have been changed while the question was open.
        let still = |url: &String| Site::saved(url).is_some_and(|saved| related(&saved, &page));
        if !draft.urls.iter().any(still) {
            return Err(over());
        }
        draft.urls.push(page.address());
        self.save(&draft)?;
        self.browsers.tell(wish.connection, Event::Changed {});
        Ok(())
    }

    pub fn dismiss_wish(&mut self, number: u32) {
        self.touch();
        self.browsers.wish.take_if(|wish| wish.view.number == number);
    }

    fn take_wish(&mut self, number: u32, kind: WishKind) -> Result<Wish, AppError> {
        self.open_mut()?;
        let meant = |wish: &mut Wish| wish.view.number == number && wish.view.kind == kind;
        self.browsers.wish.take_if(meant).ok_or_else(over)
    }

    // For browsers

    pub(crate) fn wish_login(
        &mut self,
        from: Connection,
        url: Option<String>,
        username: &str,
    ) -> Result<(), Problem> {
        let page = url.as_deref().and_then(Site::page);
        if url.is_some() && page.is_none() || username.len() > LONGEST_TYPED {
            return Err(problem(Refusal::Invalid, "Yaksha can't make a login for this page."));
        }
        let visible = username.chars().filter(|c| !c.is_control() && !is_invisible(*c));
        let view = WishView {
            number: 0,
            kind: WishKind::NewLogin,
            site: page.as_ref().map(Site::name),
            username: visible.collect::<String>().trim().into(),
            title: String::new(),
            saved: String::new(),
        };
        self.wait_for(from, url.unwrap_or_default(), page, None, view);
        Ok(())
    }

    pub(crate) fn wish_use_here(
        &mut self,
        from: Connection,
        url: String,
        login: &str,
        now: i64,
    ) -> Result<(), Problem> {
        let page = Site::page(&url).ok_or_else(gone)?;
        let id: ItemId = parse_id(login).map_err(|_| gone())?;
        self.count_site(from, &page, now)?;
        let vault = &self.open_quietly().map_err(failed)?.vault;
        let found = vault.list().into_iter().find(|(other, _, _)| *other == id);
        let (_, _, summary) =
            found.filter(|(_, _, summary)| summary.item_type == "login").ok_or_else(gone)?;
        let mut sites = summary.urls.iter().filter_map(|url| Site::saved(url));
        let saved = sites.find(|saved| related(saved, &page)).ok_or_else(gone)?;
        let view = WishView {
            number: 0,
            kind: WishKind::UseHere,
            site: Some(page.name()),
            username: short(&summary.username, 200),
            title: short(&summary.title, 200),
            saved: saved.name(),
        };
        self.wait_for(from, url, Some(page), Some(id), view);
        Ok(())
    }

    /// The newest wish counts, because it is the one that the user just clicked.
    fn wait_for(
        &mut self,
        connection: Connection,
        url: String,
        page: Option<Site>,
        login: Option<ItemId>,
        view: WishView,
    ) {
        self.browsers.wishes = self.browsers.wishes.wrapping_add(1);
        let view = WishView { number: self.browsers.wishes, ..view };
        self.browsers.wish = Some(Wish { connection, url, page, login, view });
    }

    pub(crate) fn read_key(
        &mut self,
        from: Connection,
        url: &str,
        width: usize,
        points: &str,
        now: i64,
    ) -> Result<(), Problem> {
        let none = || problem(Refusal::NotFound, "There is no key for one-time codes in it.");
        let page = Site::page(url).ok_or_else(none)?;
        self.count_site(from, &page, now)?;
        let link = key_in(width, points).ok_or_else(none)?;
        CodeKey::parse(&link).map_err(|error| problem(Refusal::Invalid, &error.message))?;
        if let Some(session) = self.browsers.session(from) {
            session.key = Some(ReadKey { link, page, ends: now + KEY_WAITS });
        }
        Ok(())
    }

    pub(crate) fn add_key(
        &mut self,
        from: Connection,
        url: &str,
        login: &str,
        now: i64,
    ) -> Result<(), Problem> {
        let page = Site::page(url).ok_or_else(gone)?;
        let id: ItemId = parse_id(login).map_err(|_| gone())?;
        self.count_site(from, &page, now)?;
        let vault = &self.open_quietly().map_err(failed)?.vault;
        if !logins_of(vault, &page).iter().any(|(other, _)| *other == id) {
            return Err(gone());
        }
        let key = self.browsers.session(from).and_then(|session| session.key.take());
        let fits = |key: &ReadKey| key.page == page && (now..=now + KEY_WAITS).contains(&key.ends);
        let key = key.filter(fits).ok_or_else(|| {
            problem(Refusal::NotFound, "That took too long. Press Find fields to read it again.")
        })?;
        let kept = |error: AppError| problem(Refusal::Failed, &error.message);
        let mut draft = self.edit(login).map_err(kept)?;
        match draft.fields.iter_mut().find(|field| field.name == CODE_FIELD) {
            Some(field) => field.value = key.link,
            None => draft.fields.push(DraftField {
                name: CODE_FIELD.into(),
                value: key.link,
                concealed: true,
            }),
        }
        self.save(&draft).map(|_| ()).map_err(kept)
    }

    pub(crate) fn remember_places(
        &mut self,
        from: Connection,
        url: &str,
        places: Option<Places>,
        now: i64,
    ) -> Result<(), Problem> {
        let wrong = || problem(Refusal::Invalid, "Yaksha can't remember these fields.");
        let page = Site::page(url).ok_or_else(wrong)?;
        self.count_site(from, &page, now)?;
        if let Some(Places { username, password, code }) = &places {
            let all = [username, password, code];
            let long = |place: &&Option<String>| {
                place.as_ref().is_some_and(|place| place.len() > LONGEST_PLACE)
            };
            if all.iter().any(long) || all.iter().all(|place| place.is_none()) {
                return Err(wrong());
            }
        }
        let kept = |error: AppError| problem(Refusal::Failed, &error.message);
        let change = |organiser: &mut Organiser| {
            let all = organiser.extra.entry(PLACES).or_insert_with(|| json!({}));
            if !all.is_object() {
                *all = json!({});
            }
            let Some(all) = all.as_object_mut() else { return };
            all.remove(&page.address());
            if let Some(places) = places {
                while all.len() >= MOST_PLACES {
                    let Some(oldest) = oldest(all) else { break };
                    all.remove(&oldest);
                }
                all.insert(page.address(), json!({ "fields": places, "at": now }));
            }
        };
        self.organise(change).map_err(kept)
    }
}

fn oldest(all: &Map<String, Value>) -> Option<String> {
    let at = |value: &Value| value["at"].as_i64().unwrap_or_default();
    all.iter().min_by_key(|(_, value)| at(value)).map(|(address, _)| address.clone())
}

pub(crate) fn places_of(organiser: &Organiser, page: &Site) -> Option<Places> {
    let kept = organiser.extra.get(PLACES)?.get(page.address())?.get("fields")?;
    serde_json::from_value(kept.clone()).ok()
}

/// The link in the QR codes of a picture, if one is for one-time codes.
fn key_in(width: usize, points: &str) -> Option<Zeroizing<String>> {
    let points = Zeroizing::new(BASE64.decode(points.as_bytes()).ok()?);
    if !(21..=WIDEST).contains(&width) || !points.len().is_multiple_of(width) {
        return None;
    }
    let height = points.len() / width;
    if !(21..=WIDEST).contains(&height) {
        return None;
    }
    let read = || {
        let mut picture =
            PreparedImage::prepare_from_greyscale(width, height, |x, y| points[y * width + x]);
        let grids = picture.detect_grids();
        let mut texts = grids.iter().filter_map(|grid| grid.decode().ok());
        let (_, text) = texts.find(|(_, text)| text.starts_with("otpauth://"))?;
        Some(Zeroizing::new(text))
    };
    // A website draws the picture. If the reader ever fails on one, the vault must stay open.
    catch_unwind(read).ok().flatten()
}

pub(crate) fn new_login(page: &Site, username: String, password: Zeroizing<String>) -> Draft {
    login(page.name(), vec![page.address()], username, password)
}

fn login(title: String, urls: Vec<String>, username: String, password: Zeroizing<String>) -> Draft {
    Draft {
        id: None,
        revision: 0,
        item_type: "login".into(),
        title,
        username,
        urls,
        fields: vec![DraftField { name: "password".into(), value: password, concealed: true }],
        notes: Zeroizing::default(),
        favourite: false,
        folder: None,
        tags: Vec::new(),
    }
}

fn over() -> AppError {
    AppError::invalid("The browser no longer waits for this. Ask again there.")
}
