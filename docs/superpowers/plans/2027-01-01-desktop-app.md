# Yaksha Desktop App Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Build the desktop app that lets someone create, use, lock, back up and recover a Yaksha vault.

**Architecture:** `yaksha-app` holds every rule and has no window. `yaksha-screen` reports sleep and screen lock. `apps/desktop` is a Tauri 2 window whose commands call `yaksha-app`, with React screens on top.

**Tech Stack:** Rust 1.100, Tauri 2, React 19, TypeScript, Vite, Lucide, `arboard`, `zbus`, `zxcvbn`, WebKitWebDriver for window tests.

**Spec:** `docs/superpowers/specs/2027-01-01-desktop-app-design.md`

## Global Constraints

- Keys never leave `yaksha-vault`. The page gets a secret only from `reveal` or `edit`.
- Never open a vault file with other code while a `Vault` is open. Call `record_seen` after every save. Check typed recovery keys before `confirm`, `finish` or `commit_replacement`. Ask before lowering the history limit.
- The page never sends a file path. Messages never contain item content or secrets.
- No network access. Test data is invented.
- Auto-lock 300 s, clipboard 10 s, hide secrets 30 s, backup every 900 s, key confirmation at least 900 s.
- `#![forbid(unsafe_code)]` everywhere except `yaksha-screen`.

## Review Focus

1. The computer sleeps while a new recovery key is on screen: nothing changed, and the lock screen says the old key still works (Task 1).
2. The backup drive is unplugged: saving still works and the app warns (Task 2).
3. A vault file was moved or deleted: a clear message and a way to restore, not a wrong-password message (Task 1).
4. The recovery key is pasted from a document that changed its dashes: accepted (Task 1).
5. 10,000 items: the list scrolls and search answers without freezing (Task 5).

## Tasks

### Task 1: Session, items and settings (`crates/yaksha-app`)

**Files:** `src/{lib,app,items,view,settings,seen,error,throttle}.rs`, `tests/{session,items}.rs`

**Produces:** `App::new(Dirs, KdfChoice)`, and methods that take `&mut self` and return `Result<_, AppError>`: `status`, `create`, `unlock`, `recover`, `pending_key`, `check_key`, `confirm_key`, `cancel_key`, `lock(LockReason)`, `touch`, `tick(Instant)`, `browse`, `item`, `reveal`, `edit`, `save`, `set_favourite`, `trash`, `untrash`, `delete_forever`, `history`, `restore_version`, folder methods, `change_password`, `set_history_limit`, `update_settings`. Every type sent to the page derives `ts_rs::TS` in tests and is exported to `apps/desktop/src/bindings`.

- [x] Tests: create, confirm with a wrong then a right key, lock, unlock; wrong password and waiting; recovery sets a new password and key, and the old ones stop working; lock during each pending state keeps the old credentials; idle and pending timers; older file warning, and none after a restore; missing file; dashes; items keep unknown data; folder deletion moves content up; history names changed parts
- [x] Implement until they pass, then commit

### Task 2: Backups (`src/backup.rs`, `tests/backups.rs`)

**Produces:** `backup_now`, `backup_if_due(now)`, `backups`, `test_backup`, `restore_backup`, and the pure function `expired(&[Stamp], now) -> Vec<Stamp>`.

- [x] Tests: due only after a change and 15 minutes; names parse and foreign files stay; retention over two simulated years, never the newest or manual ones; missing folder warns and saving works; test leaves no file; restore by password and by key makes a new file
- [x] Implement until they pass, then commit

### Task 3: Generator (`src/generator.rs`)

**Produces:** `generate(&GeneratorOptions) -> Result<Generated, AppError>`, `strength(&str) -> Strength`.

- [x] Tests: length, each chosen kind present, lookalikes absent, word count, entropy value, even distribution, impossible options refused
- [x] Implement until they pass, then commit

### Task 4: Sleep and screen lock (`crates/yaksha-screen`)

**Produces:** `watch(impl Fn(Event) + Send + Sync + 'static)` with `Event::{Sleep, ScreenLocked}`.

- [x] Tests: a clock jump counts as sleep; `watch` starts on every system; on Linux a private D-Bus with a fake screen saver triggers the event
- [x] Implement until they pass, then commit

### Task 5: The window (`apps/desktop`)

- [x] Tauri shell, commands, clipboard, content policy, lock on sleep, minimise and close
- [x] Theme, backgrounds, fonts, shared controls
- [x] Setup, lock, recover and restore screens
- [x] Vault, editor, history, generator and settings screens
- [x] Window tests on the real app: the whole family journey, locking, the clipboard, 10,000 items, keyboard only, axe-core in both themes

### Task 6: Checks and documents

- [x] CI: build, lint and test on three systems, window tests on Linux, generated types up to date, unsigned test builds kept for 14 days
- [x] README, roadmap, security limits, verification list, decision record 0002
