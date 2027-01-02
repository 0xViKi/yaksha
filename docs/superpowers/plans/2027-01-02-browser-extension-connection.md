# The connection between browser and app: plan

**Goal:** a browser can start the bridge, be allowed in the app, and get a login or a code for the address it names. This is pull request 2 of 4. The extension itself comes in number 3, so a small script plays the browser.

**Spec:** [browser extension design](../specs/2027-01-02-browser-extension-design.md), sections "How it connects" and "Which page gets a login" (points 1 to 3).

## Constraints

- No network port. The socket is in the app's own folder, which only the user's account can open. On Windows it is a pipe with the same limit and a name that changes with each start.
- The bridge decides nothing and stores nothing.
- There is no message that lists the vault, and none that returns more than one password.
- Looking for logins does not count as use. Getting one does.
- Messages over 64 KB, unknown types and unknown fields end the connection or are refused. They never panic.

## Left for later

Saving logins comes with the bar in number 3. Chosen fields, the generator button, QR codes, related and look-alike addresses come in number 4.

## Review focus

1. `example.com.evil.test`, `example.com@evil.test`, other ports and letters that look alike: no login.
2. A browser asks to be allowed while the vault is locked: the question waits until the vault is open.
3. Two browsers ask at once: the second is refused until the first is answered.
4. A browser is removed in the app while it is connected: it loses access at once.
5. The app is closed or starts again while the browser runs: the bridge says so and connects again by itself.

## Tasks

- [x] **1. Addresses, messages and frames**, new crate `crates/yaksha-browser`
  - `Site::saved(text) -> Option<Site>`, `Site::page(url) -> Option<Site>`, equality, `is_encrypted()`; `Request { id, ask: Ask }`, `Answer { id, reply | error }`, `Event::{App, State}`; `read_frame`, `write_frame`
  - Tests: a table of good and hostile addresses; each message type; wrong types, unknown fields, sizes, cut-off frames. Fuzz targets `browser_message` and `address`
- [x] **2. Browsers on this computer**, `crates/yaksha-browser/src/hosts.rs`, `channel.rs`
  - `Browser` (six), `Hosts::{found, set, refresh}`, `Channel::{listen, connect}`
  - Tests: files for each browser; off removes only its own; Windows' shared entry; a round trip in both directions at once
- [x] **3. Bridge**, new crate `crates/yaksha-bridge`
  - Tests: the real program with a pretend app: passes frames on, says when the app goes and comes, answers by itself without the app, ends with the browser
- [x] **4. Rules**, `crates/yaksha-app/src/browser.rs`
  - `App::browser_ask(&mut BrowserSession, Ask, now) -> Outcome`, `pairing`, `allow_browser(code)`, `refuse_browser`, `remove_browser`, `browsers`
  - Tests: nothing before it is allowed; only the exact address; the timer; 20 addresses a minute; locking ends the list of filled sites
- [x] **5. Window side**, `src-tauri/src/browsers.rs`, commands, the bridge beside the app in every build
- [x] **6. Screens:** the question with the code, Settings section "Browsers"
- [x] **7. Window tests with `e2e/pretend-browser.mjs`, documents, pictures, pull request**
