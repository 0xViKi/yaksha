# The app gets ready for the browser: plan

**Goal:** one-time codes, a tray icon that keeps Yaksha running, and the new lock control. This is pull request 1 of 4.

**Spec:** [browser extension design](../specs/2027-01-02-browser-extension-design.md), sections "The app" and "One-time codes". QR codes come in pull request 4.

## Constraints

- The vault format stays the same. A code key is a concealed field named `one-time code` that holds an `otpauth://` link.
- The page gets codes, and the key only for editing. Copying is done in Rust.
- Showing a code does not count as using the vault, so the lock timer keeps running.
- Every rule is in `yaksha-app`, where it is tested without a window.
- The state never depends on colour or eyes alone: the word and the padlock stay.

## Review focus

1. A login with a code key but no password: "Copy password" must not copy the key.
2. Somebody types the six digits instead of the key: a message that says what a key looks like.
3. A Linux computer without the tray library: Yaksha starts anyway, and starting it again brings the window back.
4. The window is closed during setup, before the recovery key is typed back: Yaksha ends, as before.
5. The vault locks while the window is hidden: the window comes back locked, in the size of the lock screen.

## Tasks

- [x] **1. Codes**, new `crates/yaksha-app/src/one_time.rs`
  - `CODE_FIELD = "one-time code"`, `CodeKey::parse(text) -> Result<CodeKey, AppError>`, `CodeKey::code_at(unix) -> CodeView { code, ends, period }`, `link_for(text, title, username) -> Result<Zeroizing<String>, AppError>`
  - Tests: every example of RFC 6238, all three hashes; 6 to 8 digits; 15 to 120 seconds; spaces, dashes, small letters and padding in typed keys; HOTP, Steam, wrong letters and cut-off keys refused with their own messages
- [x] **2. Codes in items**, `items.rs`, `health.rs`, `view.rs`
  - `App::one_time_code(id, revision) -> CodeView`, `What::Code`, `FieldView::one_time`, `Row::has_code`
  - Tests: saving turns a typed key into a link; a second key is refused; a key is never the main secret; reading a code leaves the lock timer alone
- [x] **3. Codes on the screen**, `Detail.tsx` (`CodeRow`), `Editor.tsx`, `actions.tsx`, Ctrl+T
- [x] **4. Closing**, `app.rs`: `App::closing() -> Closing::{Explain, Hide, Quit}`, `Preferences::{keep_running, lock_on_close}`
  - Tests: explained once; ends during setup and when `keep_running` is off; old settings files get the new defaults
- [x] **5. Tray**, new `src-tauri/src/tray.rs`, `main.rs`, `commands.rs` (`quit`), `App.tsx` (the explanation), `Settings.tsx`, Ctrl+Q
- [x] **6. Lock control**, new `LockControl.tsx`, `Bar.tsx`, `styles.css`, `theme.css`
- [x] **7. Window tests, documents, pictures, pull request**
