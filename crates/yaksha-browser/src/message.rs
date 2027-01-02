//! Every message there is. The extension asks, the app answers, and both the app and the bridge
//! tell when something changed.

use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use crate::LIMIT;

/// One question from the extension.
#[derive(Deserialize)]
#[cfg_attr(test, derive(Debug))]
#[serde(deny_unknown_fields)]
pub struct Request {
    /// Chosen by the extension, and repeated in the answer.
    pub id: u32,
    pub ask: Ask,
}

/// Types without content are written with braces, because serde would let unknown fields pass.
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/browser-extension/src/bindings/")
)]
#[derive(Deserialize)]
#[cfg_attr(test, derive(Debug))]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Ask {
    /// The first message of each connection. `key` is what `Reply::Allowed` gave it once.
    Hello {
        #[cfg_attr(test, ts(type = "string | null"))]
        key: Option<Zeroizing<String>>,
    },
    /// Asks the user to allow this browser. Its name is only a claim.
    Connect {
        name: String,
    },
    /// The logins for the page at this address, without their passwords.
    Logins {
        url: String,
    },
    /// One of them, with its password.
    Login {
        url: String,
        login: String,
    },
    /// Its one-time code of this moment. `fill` is false while the bar only shows it.
    Code {
        url: String,
        login: String,
        fill: bool,
    },
    /// Copies that code, for a page without a field for it.
    CopyCode {
        url: String,
        login: String,
    },
    /// Whether the vault already has what was typed on this page. `login` is the one that was
    /// filled there before, if any.
    Check {
        url: String,
        username: String,
        #[cfg_attr(test, ts(type = "string"))]
        password: Zeroizing<String>,
        login: Option<String>,
    },
    /// Saves it, as a new login or as a new password of `login`.
    Save {
        url: String,
        username: String,
        #[cfg_attr(test, ts(type = "string"))]
        password: Zeroizing<String>,
        login: Option<String>,
    },
    /// Keeps which fields of this website take a login, or forgets them.
    Remember {
        url: String,
        places: Option<Places>,
    },
    /// Opens the app's generator, for a new login of this website if there is one.
    Generate {
        url: Option<String>,
        username: String,
    },
    /// Uses a login of a related address here too. The user has to agree in the app.
    UseHere {
        url: String,
        login: String,
    },
    /// Looks for the key for one-time codes in a picture of a QR code: one byte of brightness for
    /// each point, row by row, in Base64.
    ReadKey {
        url: String,
        width: usize,
        #[cfg_attr(test, ts(type = "string"))]
        points: Zeroizing<String>,
    },
    /// Adds the key that was read last to this login.
    AddKey {
        url: String,
        login: String,
    },
    Lock {},
    /// Brings the app to the front, or starts it. The master password is typed only there.
    Open {},
}

#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/browser-extension/src/bindings/")
)]
#[derive(Serialize, Deserialize)]
#[cfg_attr(test, derive(Debug, PartialEq))]
#[serde(rename_all = "snake_case")]
pub enum Answer {
    Reply { id: u32, reply: Reply },
    Error { id: u32, error: Problem },
}

#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/browser-extension/src/bindings/")
)]
#[derive(Serialize, Deserialize)]
#[cfg_attr(test, derive(Debug, PartialEq))]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Reply {
    Done {},
    /// The user must see the same digits in the app.
    Compare {
        code: String,
    },
    Logins {
        logins: Vec<Login>,
        /// Which fields the user chose here.
        places: Option<Box<Places>>,
        /// Logins of addresses that are nearly this one, if none fits.
        near: Vec<Near>,
    },
    Login {
        username: String,
        #[cfg_attr(test, ts(type = "string"))]
        password: Zeroizing<String>,
    },
    Code {
        #[cfg_attr(test, ts(type = "string"))]
        code: Zeroizing<String>,
        #[cfg_attr(test, ts(type = "number"))]
        ends: i64,
        /// Seconds that each code lasts.
        period: u32,
    },
    /// Nothing to save.
    Known {},
    /// There is no such login yet.
    New {},
    /// Only the password is new.
    Changed {
        login: Login,
    },
    /// The picture holds a key.
    Key {},
    /// Seconds until the clipboard is cleared, or `None` for when the vault locks.
    Copied {
        clears_in: Option<u32>,
    },
}

#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/browser-extension/src/bindings/")
)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Login {
    pub id: String,
    pub title: String,
    pub username: String,
    pub has_password: bool,
    pub has_code: bool,
}

#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/browser-extension/src/bindings/")
)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Problem {
    pub code: Refusal,
    /// For people to read.
    pub message: String,
}

#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/browser-extension/src/bindings/")
)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Refusal {
    /// The app does not run.
    Off,
    /// The user did not allow this browser, or removed it.
    NotAllowed,
    Locked,
    /// Too many addresses in a short time, or another browser waits to be allowed.
    Busy,
    /// There is no such login for this address.
    NotFound,
    /// The message itself is wrong.
    Invalid,
    Failed,
}

/// Sent without being asked.
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/browser-extension/src/bindings/")
)]
#[derive(Serialize, Deserialize)]
#[cfg_attr(test, derive(Debug, PartialEq))]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum Event {
    /// From the bridge: whether the app runs.
    App { running: bool },
    /// From the app, after `Hello` and with every change.
    State(State),
    /// The user allowed this browser. The key is sent only once.
    Allowed {
        #[cfg_attr(test, ts(type = "string"))]
        key: Zeroizing<String>,
    },
    /// A login was made for this address, as `Generate` asked.
    Made { url: String, login: String },
    /// The logins for open pages may have changed.
    Changed {},
    /// The user said no, or did not answer in time.
    Refused {},
}

#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/browser-extension/src/bindings/")
)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct State {
    /// If not, the rest is empty.
    pub allowed: bool,
    pub open: bool,
    pub vault: Option<String>,
    /// Unix seconds at which the vault locks if nobody uses it.
    #[cfg_attr(test, ts(type = "number | null"))]
    pub locks_at: Option<i64>,
    pub look: Option<Look>,
}

/// How the app looks, by the names that its own page uses.
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/browser-extension/src/bindings/")
)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Look {
    pub theme: String,
    pub accent: String,
    pub logo: String,
    pub less_motion: bool,
    pub solid_panels: bool,
}

#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/browser-extension/src/bindings/")
)]
/// How the extension finds fields again. The app only keeps it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Places {
    pub username: Option<String>,
    pub password: Option<String>,
    pub code: Option<String>,
}

#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/browser-extension/src/bindings/")
)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Near {
    pub login: Login,
    /// Where it was saved.
    pub site: String,
    pub kinship: Kinship,
}

#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/browser-extension/src/bindings/")
)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kinship {
    /// Both addresses belong to the same owner.
    Related,
    /// It only looks like the address of the login.
    Lookalike,
}

/// Reads a question. A wrong one gets an answer if at least its number can be read.
pub fn parse_request(message: &[u8]) -> Result<Request, Option<Answer>> {
    #[derive(Deserialize)]
    struct Numbered {
        id: u32,
    }
    let fits =
        |request: &Request| message.len() <= LIMIT || matches!(request.ask, Ask::ReadKey { .. });
    serde_json::from_slice(message).ok().filter(fits).ok_or_else(|| {
        let Numbered { id } = serde_json::from_slice(message).ok()?;
        // Without the reason, which could repeat a password.
        Some(Answer::error(id, Refusal::Invalid, "Yaksha doesn't understand this browser."))
    })
}

impl Answer {
    pub fn error(id: u32, code: Refusal, message: &str) -> Self {
        Self::Error { id, error: Problem { code, message: message.into() } }
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use serde_json::json;

    use super::*;

    fn parse(value: &serde_json::Value) -> Result<Request, Option<Answer>> {
        parse_request(value.to_string().as_bytes())
    }

    #[test]
    fn every_question_is_understood() {
        for ask in [
            json!({"type": "hello", "key": null}),
            json!({"type": "hello", "key": "ab"}),
            json!({"type": "connect", "name": "Firefox"}),
            json!({"type": "logins", "url": "https://example.com"}),
            json!({"type": "login", "url": "https://example.com", "login": "1"}),
            json!({"type": "code", "url": "https://example.com", "login": "1", "fill": true}),
            json!({"type": "check", "url": "u", "username": "", "password": "p", "login": null}),
            json!({"type": "save", "url": "u", "username": "", "password": "p", "login": "1"}),
            json!({"type": "copy_code", "url": "https://example.com", "login": "1"}),
            json!({"type": "remember", "url": "u", "places": null}),
            json!({"type": "remember", "url": "u",
                "places": {"username": "a", "password": null, "code": null}}),
            json!({"type": "generate", "url": null, "username": ""}),
            json!({"type": "use_here", "url": "u", "login": "1"}),
            json!({"type": "read_key", "url": "u", "width": 2, "points": "A".repeat(LIMIT)}),
            json!({"type": "add_key", "url": "u", "login": "1"}),
            json!({"type": "lock"}),
            json!({"type": "open"}),
        ] {
            assert_eq!(parse(&json!({"id": 7, "ask": ask})).unwrap().id, 7, "{ask}");
        }
    }

    #[test]
    fn everything_else_is_refused() {
        for ask in [
            json!({"type": "list"}),
            json!({"type": "Lock"}),
            json!({"type": "lock", "more": 1}),
            json!({"type": "logins"}),
            json!({"type": "logins", "url": "a".repeat(LIMIT)}),
            json!({"type": "logins", "url": 5}),
            json!({"type": "logins", "url": null}),
            json!({"type": "logins", "url": "https://example.com", "all": true}),
            json!({"type": "login", "url": "https://example.com", "login": ["1", "2"]}),
            json!({}),
            json!([]),
            json!("lock"),
            json!(null),
        ] {
            let answer = parse(&json!({"id": 7, "ask": ask})).unwrap_err();
            let Some(Answer::Error { id: 7, error }) = answer else { panic!("{ask}") };
            assert_eq!(error.code, Refusal::Invalid);
        }
        assert!(parse(&json!({"id": 1, "ask": {"type": "lock"}, "more": 1})).is_err());
        for bad in ["", "{", "[]", "7", r#"{"id":-1}"#, r#"{"id":4294967296}"#, "\u{0}"] {
            assert!(matches!(parse_request(bad.as_bytes()), Err(None)), "{bad}");
        }
        let deep = "[".repeat(50_000);
        assert!(matches!(parse_request(deep.as_bytes()), Err(None)));
    }

    #[test]
    fn a_wrong_message_is_not_repeated() {
        let wrong = json!({"id": 1, "ask": {"type": "login", "url": "u", "password": "hunter2"}});
        let answer = serde_json::to_string(&parse(&wrong).unwrap_err()).unwrap();
        assert!(!answer.contains("hunter2"));
    }

    #[test]
    fn what_the_extension_sees() {
        assert_eq!(
            text(&Answer::Reply { id: 1, reply: Reply::Compare { code: "0420".into() } }),
            r#"{"reply":{"id":1,"reply":{"type":"compare","code":"0420"}}}"#
        );
        assert_eq!(
            text(&Answer::error(2, Refusal::NotFound, "No.")),
            r#"{"error":{"id":2,"error":{"code":"not_found","message":"No."}}}"#
        );
        assert_eq!(text(&Event::App { running: true }), r#"{"event":"app","running":true}"#);
        let state = State { allowed: false, open: false, vault: None, locks_at: None, look: None };
        assert!(text(&Event::State(state)).starts_with(r#"{"event":"state","allowed":false"#));
    }

    fn text(value: &impl Serialize) -> String {
        serde_json::to_string(value).unwrap()
    }

    proptest! {
        #[test]
        fn nothing_makes_it_panic(bytes in proptest::collection::vec(any::<u8>(), 0..300)) {
            let _ = parse_request(&bytes);
        }
    }
}
