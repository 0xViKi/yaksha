# Round Two, Step 1: Look and Vault Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [x]`) syntax for tracking.

**Goal:** Give the desktop app its new look, its frameless windows and the four vault layouts.

**Architecture:** `yaksha-app` gains settings, copying by kind and vault health. The Tauri side gains one window command. The page is rebuilt around one list component with three shapes, one detail area and a command bar, and every colour is a token that a test checks.

**Tech Stack:** Rust 1.100, Tauri 2.13, React 19, plain CSS, `@fontsource/inter`, vitest, WebKitWebDriver.

**Spec:** `docs/superpowers/specs/2027-01-01-desktop-round-two-design.md`

## Global Constraints

- The vault file format does not change. Old settings files load with the new defaults.
- Defaults: violet, Notch, Light edge, outline logo, dimming on, lively motion, Hub with tiles.
- The page gets no new access to keys, secrets or paths. New window permissions: drag, minimise, maximise, close.
- The content policy stays as it is: no inline styles or scripts.
- Text contrast is at least 4.5:1 in every accent and theme, also on dimmed panels. Outlines of controls and the logo reach 3:1.
- The locked and unlocked states never depend on the accent.
- Health: weak is `VeryWeak` or `Weak`, old is a password unchanged for 365 days, reused is the same password in two live items.
- Large type and shown secrets hide after `hide_secrets_after`. The draining light starts 30 s before an automatic lock.

## Review Focus

1. A vault with 10,000 items: health is counted in short pieces, so locking and typing never wait for it (Tasks 1 and 6).
2. A screen lower than the recovery-key box: the window stays on the screen and the box scrolls (Task 2).
3. Ctrl+C while text is selected or a field has the focus: normal copying, never the password (Task 5).
4. The password field is missing or the website is empty: the copy key says so and the clipboard stays as it was (Tasks 1 and 5).
5. 150% text in a 600 px window: nothing is wider than the window, and the window buttons stay reachable (Task 6).

## Tasks

### Task 1: Rules (`crates/yaksha-app`)

**Files:** `src/settings.rs`, `src/health.rs` (new), `src/items.rs`, `src/view.rs`, `src/app.rs`; tests in `tests/items.rs`, `tests/health.rs` (new), `tests/session.rs`

**Produces:**

- `Preferences` gains `accent: Accent`, `panels: Panels`, `buttons: Buttons`, `logo: LogoStyle`, `dimming: bool`, `layout: Layout`, `hub_list: HubList`, `normal_window: bool`. `less_motion` is Calm.
- `App::window_size() -> WindowSize { width, height, maximised }`, `App::remember_window(WindowSize)`. Sizes outside 480 to 10,000 are ignored. Default 1280 × 820.
- `App::copy_text_of(id, What) -> Result<CopyText, AppError>` with `What::{Username, Password, Website}`. The password of an item is its field `password`, else `key`, else the first hidden field.
- `Row` gains `website`, `modified`, `has_username`, `has_password`, `strength: Option<Strength>`.
- `View::{Weak, Reused, Old}`.
- `App::health() -> Result<Health, AppError>`, `Health { checked, total, strong, weak, reused, old }`, all counts. Each call works for at most 40 ms. Results are kept by item and version, in memory only. Passwords are compared through a hash with a random key for each unlock.

- [x] Failing tests: old settings load; unknown sizes are ignored; each kind is copied, and a missing one gives `Code::Invalid`; the three health views; a changed note does not make an old password young; a changed password does; results vanish on lock; items in Trash do not count
- [x] Implement, regenerate the bindings, run `cargo test -p yaksha-app`, commit

### Task 2: Windows (`apps/desktop/src-tauri`)

**Files:** `src/window.rs` (new), `src/main.rs`, `src/commands.rs`, `Cargo.toml`, `tauri.conf.json`, `capabilities/main.json`

**Produces:** commands `fit_window(width, height, framed) -> bool` (whether the window is see-through), `copy_item(id, what)`, `health()`. `window::place(old, new, screen) -> Rect` keeps the middle and stays on the screen.

- [x] Failing unit tests for `place`: grows around the middle; never leaves the screen; never larger than the screen
- [x] Implement: see-through and frameless unless `normal_window` or `solid_panels`; locked size comes from the page and is limited; open size comes from `App::window_size`, and is remembered on locking and closing
- [x] `cargo test`, `cargo clippy`, commit

### Task 3: Colours and shapes (`apps/desktop/src`)

**Files:** `theme.css` (new), `styles.css`, `Mark.tsx` (new, replaces `Logo.tsx`), `ui.tsx`, `contrast.test.ts` (new)

**Produces:** tokens per theme and accent in `theme.css`; `Mark({ size, open })`; `.panel` with `Notch`, `Neon` and `Frame`; four button styles; `Segments`, `Swatches`, `CopyButton`.

- [x] Failing test: `contrast.test.ts` resolves every token for 7 accents × 2 themes and checks each text and ground pair, plain and dimmed
- [x] Implement until it passes, commit

### Task 4: Locked screens

**Files:** `locked/*.tsx`, `App.tsx`

- [x] The box reports its size, its eyes follow the pointer, close while a hidden password is typed, and open on unlock; own close button; ring of light on locking and unlocking; a normal window paints its own ground

### Task 5: Vault

**Files:** `vault/{Vault,Rail,Bar,Hub,Items,CommandBar,LargeType,Detail,Settings}.tsx`, `vault/hexagon.ts`, `vault/hexagon.test.ts`

**Produces:** the four layouts from one `Items` component (`tiles`, `table`, `focus`), one detail area, the command bar, keys Ctrl+K B C U Shift+U F N G L and arrows, draining light, look settings with a live change.

- [x] Failing test for the hexagon's arcs; implement; commit

### Task 6: Window tests and documents

**Files:** `e2e/*.mjs`, `README.md`, `docs/VERIFICATION.md`, `docs/adr/0002-desktop-app.md`

- [x] Adapt the 27 tests. Add: each layout by keyboard alone, the command bar, copy keys, large type, health lists, every look setting against axe, window sizes when locked and open, 10,000 items in tiles and table
- [x] Full checks once, pictures in dark and light, pull request
