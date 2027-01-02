//! What a browser may ask, and what it gets.
//!
//! Each connection starts with nothing. The user allows a browser once, by comparing four digits,
//! and it shows a key from then on. Even then it gets one login at a time, and only for the exact
//! address that it names.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::time::Instant;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use yaksha_browser::{
    Ask, Browser, Event, Found, Kinship, Login, Look, Near, Problem, Refusal, Reply, Site, State,
    lookalike, related,
};
use yaksha_crypto::random_bytes;
use yaksha_vault::{ItemId, Secret, Summary, Vault};
use zeroize::Zeroizing;

use crate::app::{App, CopyText, Screen};
use crate::items::parse_id;
use crate::one_time::key_of;
use crate::settings::{Theme, hex};
use crate::view::DraftField;
use crate::wishes::{ReadKey, Wish, new_login, places_of};
use crate::{AppError, page_types};

/// Seconds to compare the digits.
const PAIRING_LASTS: i64 = 300;
/// Seconds after a "no" until anyone may ask again.
const QUIET: i64 = 30;
/// More different addresses than this in a minute are not a person signing in.
const SITES_A_MINUTE: usize = 20;
/// Logins shown for one address, and entries in the list of what was filled.
const MOST_LOGINS: usize = 50;
/// Logins of nearly the same address.
const MOST_NEAR: usize = 10;
const MOST_FILLED: usize = 100;
/// Bytes of a username or password that somebody typed on a page.
pub(crate) const LONGEST_TYPED: usize = 4096;
/// The time of the automatic lock moves with every key press. Smaller changes are not told.
const WORTH_TELLING: i64 = 2;

page_types! {
    /// A browser asks to be allowed. Its name is only what it says.
    #[derive(Debug, Clone, PartialEq, Eq, Serialize)]
    pub struct PairingView {
        pub name: String,
        pub code: String,
    }

    /// Everything on the settings page about browsers.
    #[derive(Debug, Serialize)]
    pub struct BrowsersView {
        pub browsers: Vec<BrowserView>,
        pub allowed: Vec<AllowedView>,
        /// What went to browsers since the vault was opened, newest first.
        pub filled: Vec<FilledView>,
    }

    /// A browser on this computer.
    #[derive(Debug, Serialize)]
    pub struct BrowserView {
        pub id: String,
        pub name: String,
        pub on: bool,
        /// It is there as a normal package or download.
        pub usable: bool,
        /// It is there as a Flatpak or Snap, which can't reach Yaksha.
        pub sandboxed: bool,
    }

    /// An extension that the user allowed.
    #[derive(Debug, Serialize)]
    pub struct AllowedView {
        pub id: String,
        pub name: String,
        #[cfg_attr(test, ts(type = "number"))]
        pub added: i64,
        pub connected: bool,
    }

    #[derive(Debug, Clone, Serialize)]
    pub struct FilledView {
        pub browser: String,
        pub site: String,
        pub title: String,
        /// The one-time code, not the password.
        pub code: bool,
        #[cfg_attr(test, ts(type = "number"))]
        pub at: i64,
    }
}

/// What the settings keep of an allowed browser. The key itself is only in the browser.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Allowed {
    id: String,
    name: String,
    key_hash: String,
    added: i64,
}

/// What the window has to do for a question.
pub enum Outcome {
    Reply(Reply),
    Refuse(Problem),
    /// Bring the window to the front, then answer.
    Show(Reply),
    /// Open the generator's own window, then answer.
    Generator(Reply),
    /// Lock the vault, then answer that it is done.
    Lock,
    /// Copy this, then answer how long it stays.
    Copy(CopyText),
    /// Answer, then end the connection.
    Close(Problem),
}

/// One running connection. The number comes from `browser_connected`.
pub type Connection = u64;

#[derive(Default)]
pub(crate) struct Browsers {
    connections: BTreeMap<Connection, Session>,
    last: Connection,
    pub(crate) pairing: Option<Pairing>,
    quiet_until: i64,
    /// Addresses that each allowed browser got something for. A new connection changes nothing.
    sites: BTreeMap<String, VecDeque<(i64, Site)>>,
    filled: VecDeque<FilledView>,
    /// When each login was last given to a browser, to offer it first.
    used: BTreeMap<ItemId, i64>,
    /// What a browser asked for that only the user can do, in the window.
    pub(crate) wish: Option<Wish>,
    pub(crate) wishes: u32,
}

#[derive(Default)]
pub(crate) struct Session {
    /// The ID of an allowed browser, once the key was right.
    allowed: Option<String>,
    greeted: bool,
    told: Option<State>,
    /// A key for one-time codes that was read from a page's QR code.
    pub(crate) key: Option<ReadKey>,
    /// Messages that wait to be sent.
    news: Vec<Event>,
}

pub(crate) struct Pairing {
    connection: Connection,
    name: String,
    code: String,
    ends: i64,
}

impl App {
    pub fn browser_connected(&mut self) -> Connection {
        self.browsers.last += 1;
        self.browsers.connections.insert(self.browsers.last, Session::default());
        self.browsers.last
    }

    pub fn browser_gone(&mut self, connection: Connection) {
        self.browsers.connections.remove(&connection);
        if self.browsers.pairing.as_ref().is_some_and(|p| p.connection == connection) {
            self.browsers.pairing = None;
        }
        self.browsers.wish.take_if(|wish| wish.connection == connection);
    }

    /// Answers one question. `now` is in Unix seconds.
    pub fn browser_ask(&mut self, connection: Connection, ask: Ask, now: i64) -> Outcome {
        let was_allowed = self.is_allowed(connection);
        match self.answer(connection, ask, now) {
            Ok(outcome) => outcome,
            // It asked for too much.
            Err(problem) if was_allowed && !self.is_allowed(connection) => Outcome::Close(problem),
            Err(problem) => Outcome::Refuse(problem),
        }
    }

    /// Messages for connections that did not ask: a changed state, or the user's decision.
    pub fn browser_news(&mut self, now: i64) -> Vec<(Connection, Event)> {
        if self.browsers.pairing.as_ref().is_some_and(|pairing| pairing.ends <= now) {
            self.end_pairing();
        }
        let state = self.state_for_browsers(now);
        let mut news = Vec::new();
        for (connection, session) in &mut self.browsers.connections {
            news.extend(session.news.drain(..).map(|event| (*connection, event)));
            let state = if session.allowed.is_some() { state.clone() } else { nothing() };
            if session.greeted && session.told.as_ref().is_none_or(|told| differs(told, &state)) {
                session.told = Some(state.clone());
                news.push((*connection, Event::State(state)));
            }
        }
        news
    }

    // For the app's own page

    /// The browser that waits to be allowed. While the vault is locked, the question waits too.
    pub(crate) fn pairing(&self) -> Option<PairingView> {
        let pairing = self.browsers.pairing.as_ref().filter(|_| self.screen() == Screen::Open)?;
        Some(PairingView { name: pairing.name.clone(), code: pairing.code.clone() })
    }

    /// Allows the browser that waits. `code` is the one that the page showed, so that a click
    /// can't count for another browser that asked in the meantime.
    pub fn allow_browser(&mut self, code: &str, now: i64) -> Result<(), AppError> {
        self.open_mut()?;
        let waits = |pairing: &mut Pairing| pairing.code == code && pairing.ends > now;
        let Some(Pairing { connection, name, .. }) = self.browsers.pairing.take_if(waits) else {
            return Err(AppError::invalid("This browser no longer waits. Connect it again."));
        };
        let (key, id) = (random::<32>()?, random::<8>()?);
        let key_hash = hash(&key);
        self.settings.allowed_browsers.push(Allowed {
            id: id.to_string(),
            name,
            key_hash,
            added: now,
        });
        if let Err(error) = self.save_settings() {
            self.settings.allowed_browsers.pop();
            self.browsers.tell(connection, Event::Refused {});
            return Err(error);
        }
        self.browsers.tell(connection, Event::Allowed { key });
        if let Some(session) = self.browsers.connections.get_mut(&connection) {
            session.allowed = Some(id.to_string());
            session.greeted = true;
        }
        Ok(())
    }

    pub fn refuse_browser(&mut self, now: i64) {
        self.touch();
        self.browsers.quiet_until = now + QUIET;
        self.end_pairing();
    }

    /// Takes the permission away, also from connections that are open.
    pub fn remove_browser(&mut self, id: &str) -> Result<(), AppError> {
        self.settings.allowed_browsers.retain(|browser| browser.id != id);
        self.browsers.sites.remove(id);
        for session in self.browsers.connections.values_mut() {
            session.allowed.take_if(|allowed| allowed == id);
        }
        self.save_settings()
    }

    /// The browsers that may start the bridge.
    pub fn browsers_on(&self) -> &BTreeSet<Browser> {
        &self.settings.browsers
    }

    pub fn set_browser(&mut self, id: &str, on: bool) -> Result<(), AppError> {
        let browser: Browser = parse_id(id)?;
        if on {
            self.settings.browsers.insert(browser);
        } else {
            self.settings.browsers.remove(&browser);
        }
        self.save_settings()
    }

    /// `found` is what is on this computer.
    pub fn browsers(&self, found: &[Found]) -> Result<BrowsersView, AppError> {
        self.open()?;
        let connected = |id: &String| {
            self.browsers.connections.values().any(|session| session.allowed.as_ref() == Some(id))
        };
        let browsers = found.iter().map(|found| BrowserView {
            id: id_of(&found.browser),
            name: found.browser.name().into(),
            on: self.settings.browsers.contains(&found.browser),
            usable: found.usable,
            sandboxed: found.sandboxed,
        });
        let allowed = self.settings.allowed_browsers.iter().map(|browser| AllowedView {
            id: browser.id.clone(),
            name: browser.name.clone(),
            added: browser.added,
            connected: connected(&browser.id),
        });
        Ok(BrowsersView {
            browsers: browsers.collect(),
            allowed: allowed.collect(),
            filled: self.browsers.filled.iter().rev().cloned().collect(),
        })
    }

    // Answers

    fn answer(&mut self, from: Connection, ask: Ask, now: i64) -> Result<Outcome, Problem> {
        match ask {
            Ask::Open {} => return Ok(Outcome::Show(Reply::Done {})),
            Ask::Hello { key } => {
                let hash = key.map(|key| hash(&key));
                let known = self.settings.allowed_browsers.iter();
                let known = known.filter(|browser| Some(&browser.key_hash) == hash.as_ref());
                let allowed = known.map(|browser| browser.id.clone()).next();
                if let Some(session) = self.browsers.connections.get_mut(&from) {
                    *session = Session { allowed, greeted: true, ..Session::default() };
                }
                return Ok(Outcome::Reply(Reply::Done {}));
            }
            Ask::Connect { name } => {
                let code = self.start_pairing(from, &name, now)?;
                return Ok(Outcome::Show(Reply::Compare { code }));
            }
            _ => {}
        }
        if !self.is_allowed(from) {
            return Err(problem(Refusal::NotAllowed, "Allow this browser in Yaksha first."));
        }
        if matches!(ask, Ask::Lock {}) {
            return Ok(Outcome::Lock);
        }
        // The generator's window asks for the master password itself.
        let waits = matches!(ask, Ask::Generate { .. }) && self.screen() == Screen::Locked;
        if self.screen() != Screen::Open && !waits {
            return Err(problem(Refusal::Locked, "The vault is locked."));
        }
        Ok(match ask {
            Ask::Logins { url } => Outcome::Reply(self.logins(&url)?),
            Ask::Login { url, login } => {
                let (username, secret) = self.hand_out(from, &url, &login, false, now)?;
                let password = password(&secret).unwrap_or_default();
                Outcome::Reply(Reply::Login { username, password })
            }
            Ask::Code { url, login, fill } => {
                let (_, secret) = if fill {
                    self.hand_out(from, &url, &login, true, now)?
                } else {
                    // Watching a code is not using the vault, in the app too.
                    let (_, _, username, secret) = self.find_login(from, &url, &login, now)?;
                    (username, secret)
                };
                let view = key_of(&secret.fields).ok_or_else(no_code)?.code_at(now);
                Outcome::Reply(Reply::Code {
                    code: view.code,
                    ends: view.ends,
                    period: view.period,
                })
            }
            Ask::CopyCode { url, login } => {
                let (_, secret) = self.hand_out(from, &url, &login, true, now)?;
                Outcome::Copy(key_of(&secret.fields).ok_or_else(no_code)?.code_at(now).code)
            }
            Ask::Check { url, username, password, login } => {
                let (page, id) = self.typed_on(from, &url, &username, &password, login, now)?;
                Outcome::Reply(self.compare(&page, &username, &password, id)?)
            }
            Ask::Save { url, username, password, login } => {
                let (page, id) = self.typed_on(from, &url, &username, &password, login, now)?;
                self.save_typed(&page, username, password, id)?;
                Outcome::Reply(Reply::Done {})
            }
            Ask::Remember { url, places } => {
                self.remember_places(from, &url, places, now)?;
                Outcome::Reply(Reply::Done {})
            }
            Ask::Generate { url, username } => {
                self.wish_login(from, url, &username)?;
                Outcome::Generator(Reply::Done {})
            }
            Ask::UseHere { url, login } => {
                self.wish_use_here(from, url, &login, now)?;
                Outcome::Show(Reply::Done {})
            }
            Ask::ReadKey { url, width, points } => {
                self.read_key(from, &url, width, &points, now)?;
                Outcome::Reply(Reply::Key {})
            }
            Ask::AddKey { url, login } => {
                self.add_key(from, &url, &login, now)?;
                Outcome::Reply(Reply::Done {})
            }
            Ask::Hello { .. } | Ask::Connect { .. } | Ask::Open {} | Ask::Lock {} => {
                unreachable!("answered above")
            }
        })
    }

    /// Finding them is not using the vault, or a page that stays open would keep it open.
    fn logins(&mut self, url: &str) -> Result<Reply, Problem> {
        let used = self.browsers.used.clone();
        let vault = &self.open_quietly().map_err(failed)?.vault;
        let Some(page) = Site::page(url) else {
            return Ok(Reply::Logins { logins: Vec::new(), places: None, near: Vec::new() });
        };
        let favourites = &vault.organiser().favourites;
        let mut found = logins_of(vault, &page);
        found.sort_by_key(|(id, summary)| {
            let used = used.get(id).copied().unwrap_or_default();
            (Reverse(used), !favourites.contains(id), Reverse(summary.modified), *id)
        });
        let found = found.into_iter().take(MOST_LOGINS);
        let logins = found.map(|(id, summary)| Ok(view(id, summary, &vault.reveal(id, None)?)));
        let logins = logins.collect::<Result<Vec<_>, AppError>>().map_err(failed)?;
        let near = if logins.is_empty() { nearly(vault, &page).map_err(failed)? } else { vec![] };
        Ok(Reply::Logins {
            logins,
            places: places_of(vault.organiser(), &page).map(Box::new),
            near,
        })
    }

    /// The username and secrets of one login, if it belongs to this address. This is use of the vault.
    fn hand_out(
        &mut self,
        from: Connection,
        url: &str,
        login: &str,
        code: bool,
        now: i64,
    ) -> Result<(String, Secret), Problem> {
        let (id, title, username, secret) = self.find_login(from, url, login, now)?;
        if code && key_of(&secret.fields).is_none() {
            return Err(no_code());
        }
        self.touch();
        let browser = self.name_of(from);
        self.browsers.used.insert(id, now);
        let filled = &mut self.browsers.filled;
        if filled.len() == MOST_FILLED {
            filled.pop_front();
        }
        let site = Site::page(url).map(|page| page.name()).unwrap_or_default();
        filled.push_back(FilledView { browser, site, title, code, at: now });
        Ok((username, secret))
    }

    /// The ID, title, username and secrets of a login, if it belongs to this address.
    fn find_login(
        &mut self,
        from: Connection,
        url: &str,
        login: &str,
        now: i64,
    ) -> Result<(ItemId, String, String, Secret), Problem> {
        let page = Site::page(url).ok_or_else(gone)?;
        let id: ItemId = parse_id(login).map_err(|_| gone())?;
        self.count_site(from, &page, now)?;
        let vault = &self.open_quietly().map_err(failed)?.vault;
        let found = logins_of(vault, &page).into_iter().find(|(other, _)| *other == id);
        let (_, summary) = found.ok_or_else(gone)?;
        let (title, username) = (summary.title.clone(), summary.username.clone());
        let secret = vault.reveal(id, None).map_err(|error| failed(error.into()))?;
        Ok((id, title, username, secret))
    }

    /// Checks what somebody typed on a page, and where.
    fn typed_on(
        &mut self,
        from: Connection,
        url: &str,
        username: &str,
        password: &str,
        login: Option<String>,
        now: i64,
    ) -> Result<(Site, Option<ItemId>), Problem> {
        let page = Site::page(url);
        let sizes = username.len() <= LONGEST_TYPED && password.len() <= LONGEST_TYPED;
        let Some(page) = page.filter(|_| sizes && !password.is_empty()) else {
            return Err(problem(Refusal::Invalid, "Yaksha can't save this login."));
        };
        self.count_site(from, &page, now)?;
        Ok((page, login.and_then(|id| parse_id(&id).ok())))
    }

    /// `filled` is the login that was filled on this page before. It decides if the form has no
    /// username, as when somebody changes a password.
    fn compare(
        &mut self,
        page: &Site,
        username: &str,
        typed: &str,
        filled: Option<ItemId>,
    ) -> Result<Reply, Problem> {
        let vault = &self.open_quietly().map_err(failed)?.vault;
        let username = username.trim().to_lowercase();
        let found = logins_of(vault, page);
        let same_name = |summary: &Summary| summary.username.trim().to_lowercase() == username;
        for (id, summary) in &found {
            let known = username.is_empty() || same_name(summary) || filled == Some(*id);
            if known {
                let secret = vault.reveal(*id, None).map_err(|error| failed(error.into()))?;
                if password(&secret).is_some_and(|saved| *saved == *typed) {
                    return Ok(Reply::Known {});
                }
            }
        }
        let changed = if username.is_empty() {
            let filled = found.iter().find(|(id, _)| filled == Some(*id));
            filled.or(found.first().filter(|_| found.len() == 1))
        } else {
            found.iter().find(|(_, summary)| same_name(summary))
        };
        let Some((id, summary)) = changed else { return Ok(Reply::New {}) };
        let secret = vault.reveal(*id, None).map_err(|error| failed(error.into()))?;
        Ok(Reply::Changed { login: view(*id, summary, &secret) })
    }

    fn save_typed(
        &mut self,
        page: &Site,
        username: String,
        typed: Zeroizing<String>,
        login: Option<ItemId>,
    ) -> Result<(), Problem> {
        let kept = |error: AppError| problem(Refusal::Failed, &error.message);
        let field = |value| DraftField { name: "password".into(), value, concealed: true };
        let draft = if let Some(id) = login {
            let vault = &self.open_quietly().map_err(failed)?.vault;
            if !logins_of(vault, page).iter().any(|(other, _)| *other == id) {
                return Err(gone());
            }
            let mut draft = self.edit(&id.to_string()).map_err(kept)?;
            match draft.fields.iter_mut().find(|field| field.name == "password") {
                Some(field) => field.value = typed,
                None => draft.fields.insert(0, field(typed)),
            }
            draft
        } else {
            // A second click must not save it twice.
            if matches!(self.compare(page, &username, &typed, None)?, Reply::Known {}) {
                return Ok(());
            }
            new_login(page, username, typed)
        };
        self.save(&draft).map(|_| ()).map_err(kept)
    }

    /// A browser that asks for too many addresses has to be allowed again.
    pub(crate) fn count_site(
        &mut self,
        from: Connection,
        page: &Site,
        now: i64,
    ) -> Result<(), Problem> {
        let Some(id) = self.browsers.connections.get(&from).and_then(|s| s.allowed.clone()) else {
            return Err(problem(Refusal::NotAllowed, "Allow this browser in Yaksha first."));
        };
        let sites = self.browsers.sites.entry(id.clone()).or_default();
        // A clock that went back must not keep old entries for ever.
        sites.retain(|(at, site)| (now - 59..=now).contains(at) && site != page);
        if sites.len() >= SITES_A_MINUTE {
            // It is gone from memory in any case, which is what counts while Yaksha runs.
            let _ = self.remove_browser(&id);
            return Err(problem(
                Refusal::Busy,
                "This browser asked for too many websites at once. Allow it again in Yaksha.",
            ));
        }
        sites.push_back((now, page.clone()));
        Ok(())
    }

    fn start_pairing(&mut self, from: Connection, name: &str, now: i64) -> Result<String, Problem> {
        if self.is_allowed(from) {
            return Err(problem(Refusal::Invalid, "This browser is already allowed."));
        }
        match &mut self.browsers.pairing {
            Some(pairing) if pairing.ends <= now => self.end_pairing(),
            Some(pairing) if pairing.connection == from => return Ok(pairing.code.clone()),
            Some(_) => {
                return Err(problem(
                    Refusal::Busy,
                    "Another browser waits to be allowed. Answer that in Yaksha first.",
                ));
            }
            None => {}
        }
        // A clock that went back must not make this longer.
        if (0..=QUIET).contains(&(self.browsers.quiet_until - now - 1)) {
            return Err(problem(Refusal::Busy, "You just said no in Yaksha. Wait half a minute."));
        }
        let mut digits = [0; 4];
        random_bytes(&mut digits).map_err(|_| failed(AppError::invalid("")))?;
        let code = format!("{:04}", u32::from_le_bytes(digits) % 10_000);
        let visible = name.chars().filter(|c| !c.is_control() && !is_invisible(*c));
        let name = short(visible.collect::<String>().trim(), 40);
        let name = if name.is_empty() { "A browser".into() } else { name };
        self.browsers.pairing =
            Some(Pairing { connection: from, name, code: code.clone(), ends: now + PAIRING_LASTS });
        Ok(code)
    }

    fn end_pairing(&mut self) {
        if let Some(pairing) = self.browsers.pairing.take() {
            self.browsers.tell(pairing.connection, Event::Refused {});
        }
    }

    fn is_allowed(&self, connection: Connection) -> bool {
        self.browsers.connections.get(&connection).is_some_and(|s| s.allowed.is_some())
    }

    fn name_of(&self, connection: Connection) -> String {
        let id = self.browsers.connections.get(&connection).and_then(|s| s.allowed.as_ref());
        let known = self.settings.allowed_browsers.iter().find(|browser| Some(&browser.id) == id);
        known.map(|browser| browser.name.clone()).unwrap_or_default()
    }

    fn state_for_browsers(&self, now: i64) -> State {
        let open = self.screen() == Screen::Open;
        let preferences = &self.settings.preferences;
        let left = self.locks_in(Instant::now()).filter(|_| open);
        State {
            allowed: true,
            open,
            vault: self.settings.current().map(|vault| vault.name.clone()),
            locks_at: left.map(|left| now + left.as_secs() as i64),
            look: Some(Look {
                // Browsers don't know the schedule, so they follow the computer.
                theme: match preferences.theme {
                    Theme::Scheduled => id_of(&Theme::System),
                    theme => id_of(&theme),
                },
                accent: id_of(&preferences.accent),
                logo: "outline".into(),
                less_motion: preferences.less_motion,
                solid_panels: preferences.solid_panels,
            }),
        }
    }
}

impl Browsers {
    pub(crate) fn locked(&mut self) {
        self.filled.clear();
        self.used.clear();
        self.wish = None;
        for session in self.connections.values_mut() {
            session.key = None;
        }
    }

    pub(crate) fn session(&mut self, connection: Connection) -> Option<&mut Session> {
        self.connections.get_mut(&connection)
    }

    pub(crate) fn tell(&mut self, connection: Connection, event: Event) {
        if let Some(session) = self.connections.get_mut(&connection) {
            session.news.push(event);
        }
    }
}

/// Only logins, because other items say nothing about where their secrets may go.
fn belongs(summary: &Summary, page: &Site) -> bool {
    summary.item_type == "login"
        && summary.urls.iter().any(|url| Site::saved(url).as_ref() == Some(page))
}

pub(crate) fn logins_of<'a>(vault: &'a Vault, page: &Site) -> Vec<(ItemId, &'a Summary)> {
    let live = vault.list().into_iter().filter(|(_, _, summary)| belongs(summary, page));
    live.map(|(id, _, summary)| (id, summary)).collect()
}

/// Logins of addresses that are nearly this one. Related ones come first.
fn nearly(vault: &Vault, page: &Site) -> Result<Vec<Near>, AppError> {
    let mut found = Vec::new();
    for (id, _, summary) in vault.list() {
        let sites = summary.urls.iter().filter_map(|url| Site::saved(url));
        let kind = |site: &Site| {
            if related(site, page) {
                Some(Kinship::Related)
            } else {
                lookalike(site, page).then_some(Kinship::Lookalike)
            }
        };
        let Some((site, kinship)) =
            sites.filter_map(|site| kind(&site).map(|kinship| (site, kinship))).next()
        else {
            continue;
        };
        if summary.item_type == "login" {
            found.push((kinship, id, summary, site));
        }
    }
    found.sort_by_key(|(kinship, id, summary, _)| {
        (*kinship == Kinship::Lookalike, Reverse(summary.modified), *id)
    });
    let found = found.into_iter().take(MOST_NEAR);
    let near = found.map(|(kinship, id, summary, site)| {
        let login = view(id, summary, &vault.reveal(id, None)?);
        Ok(Near { login, site: site.name(), kinship })
    });
    near.collect()
}

fn view(id: ItemId, summary: &Summary, secret: &Secret) -> Login {
    Login {
        id: id.to_string(),
        title: short(&summary.title, 200),
        username: short(&summary.username, 200),
        has_password: password(secret).is_some(),
        has_code: key_of(&secret.fields).is_some(),
    }
}

fn password(secret: &Secret) -> Option<Zeroizing<String>> {
    let named = secret.fields.iter().find(|f| f.name == "password" && !f.value.is_empty());
    named.map(|field| field.value.clone())
}

fn nothing() -> State {
    State { allowed: false, open: false, vault: None, locks_at: None, look: None }
}

fn differs(old: &State, new: &State) -> bool {
    let near = match (old.locks_at, new.locks_at) {
        (Some(old), Some(new)) => (old - new).abs() <= WORTH_TELLING,
        (old, new) => old == new,
    };
    !near || *old != State { locks_at: old.locks_at, ..new.clone() }
}

/// The name that JSON and the page use for it.
fn id_of(value: &impl Serialize) -> String {
    let name = serde_json::to_value(value).ok();
    name.as_ref().and_then(|name| name.as_str()).unwrap_or_default().into()
}

pub(crate) fn short(text: &str, most: usize) -> String {
    text.chars().take(most).collect()
}

/// Characters that turn text around or hide in it.
pub(crate) fn is_invisible(c: char) -> bool {
    matches!(c, '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}')
}

fn random<const N: usize>() -> Result<Zeroizing<String>, AppError> {
    let mut bytes = Zeroizing::new([0; N]);
    random_bytes(bytes.as_mut_slice())
        .map_err(|_| AppError::invalid("This computer gave no random numbers. Try again."))?;
    Ok(Zeroizing::new(hex(bytes.as_slice())))
}

/// A plain hash is enough, because nobody can guess 256 random bits.
fn hash(key: &str) -> String {
    hex(&Sha256::digest(key.as_bytes()))
}

pub(crate) fn problem(code: Refusal, message: &str) -> Problem {
    Problem { code, message: message.into() }
}

pub(crate) fn gone() -> Problem {
    problem(Refusal::NotFound, "This login is no longer there for this address.")
}

fn no_code() -> Problem {
    problem(Refusal::NotFound, "This login has no one-time codes.")
}

/// The cause is for the app's own screens.
pub(crate) fn failed(_: AppError) -> Problem {
    problem(Refusal::Failed, "Yaksha couldn't read this login. Look in the app.")
}
