# Yaksha desktop app design

Date: 1 January 2027. Status: V asked for this phase and approved the Aurora glass look. The choices marked **Claude's call** can still be changed.

## What it is for

Someone in V's family can create, use, lock and recover a vault without help, on Linux, Windows or macOS, fully offline. The app is a screen on top of the [vault library](2027-01-01-local-vault-design.md). It adds no cryptography and no file format.

**Included:** setup, unlock, automatic locking, recovery, browsing and editing items, folders, tags, favourites, version history, Trash, search, a password and passphrase generator, a clipboard that clears itself, scheduled backups with a test and a restore, settings, dark and light themes, full keyboard use.

**Not included:** browser filling, sync, sharing, breach and reuse checks, import and export, one-time codes, attachments, PIN and biometric unlock, tray icon, command palette, rescue of single items from a damaged file, signed installers and automatic updates. The approved pictures show a few of these (Family, Security check, sync status, one-time code, Open and fill). The app leaves them out until they work, rather than showing buttons that do nothing.

**It would be a failure if** the app lost a change without saying so, left the vault open after the computer sleeps, or let someone finish setup without having their recovery key.

## Approaches

| Approach | For | Against | Result |
| --- | --- | --- | --- |
| Tauri 2 with React; all rules in a Rust library without Tauri | Matches the approved direction; rules are testable without a window; keys never reach the web page | Two languages | Chosen |
| Same, with the rules in Tauri commands | Fewer files | Locking and backups could be tested only through a window | Rejected |
| A native Rust interface | No web page at all | The glass look and screen reader support would have to be built by hand | Rejected |

## Parts

| Part | Does | May use `unsafe` |
| --- | --- | --- |
| `crates/yaksha-app` | Every rule: which state the app is in, items, timers, backups, settings, generator, messages | No |
| `crates/yaksha-screen` | Tells the app that the computer sleeps or its screen locks | Yes, for Windows and macOS calls only |
| `apps/desktop/src-tauri` | The window, clipboard, file pickers, and thin commands that call `yaksha-app` | No |
| `apps/desktop/src` | The screens | |

`apps/desktop/src-tauri` is its own Cargo workspace. The vault library can then be built and checked without a browser engine, and its strict supply-chain rules do not have to be loosened for the window libraries.

## Trust

The web page is treated as less trusted than the Rust side.

- It never receives a key. It receives titles, usernames and addresses of the items, and a secret only when the user shows or edits it. Copying happens in Rust, so a copied password does not pass through the page.
- It names files only by choosing from a list or a system file picker that Rust opens. It cannot send a path.
- A strict content policy blocks all network access, remote content and inline scripts. The app makes no network connection.
- On locking, Rust closes the vault first and then reloads the page, so that the page's old content is dropped. Typed passwords and shown secrets can stay in the browser engine's memory until it reuses it. This is a known limit that Yaksha cannot fix.

## States

```text
            create                      confirm key
 Locked ───────────────► New vault ───────────────────► Open
   │  unlock                                             │ ▲
   ├──────────────────────────────────────────────────►  │ │ confirm key
   │  recovery key + new password         confirm key    ▼ │
   └──────────────► Recovering ─────────────────────►  Open, replacing keys
```

Anything that locks goes back to **Locked** from every state. Nothing is saved before the new recovery key is confirmed, so an interrupted setup, recovery or key change leaves the old password and key working. The lock screen then says so, because the user may have written down a key that was never used.

**Confirming a recovery key** needs the whole key, typed or pasted. The page marks which groups of four are right, so that one mistake in 56 characters is easy to find. The key is never copied for the user. They can write it down, print it, or save a sheet, with a warning that the sheet is not encrypted.

## Locking

- After 5 minutes without input (**Claude's call**, from the approved picture). Choices: 30 seconds, 1, 2, 5, 10, 15, 30 or 60 minutes, or never. While a new recovery key is waiting to be confirmed, at least 15 minutes.
- Always when the computer sleeps, its screen locks, the app closes, or the user presses **Lock now** or Ctrl+L. Optionally when minimised.
- On Linux, sleep is held back for a moment until the vault is closed. On every system, a jump in the clock also counts as sleep, in case the system did not tell the app.
- Rust runs the timer. A frozen page cannot keep the vault open.
- Unsaved edits are lost on locking. A warning appears 30 seconds before the timer ends, and typing resets the timer.
- After three wrong passwords, each further try waits 1, 2, 4 and up to 30 seconds. Restarting the app resets this. The slow password hashing is the real protection.
- The 10 minute recovery delay in the product specification is left out (**Claude's call**). Without a server, anyone holding the file and key could skip it.

## Items

Types: login, note, API key and custom. A login's password is a concealed field named `password`. An API key's key is a concealed field named `key`. Users can add fields, each concealed or not.

Lists and search use only the encrypted summaries, as the vault library does. Notes and secrets are not searched. Deleting a folder moves its items and subfolders to the folder above. Each version in the history names which parts changed, never the values.

## Copying and showing

Copied text is cleared after 10 seconds, on locking and on closing, but only if it is still what Yaksha copied. The clipboard is asked to keep the text out of its history and cloud sync. Another program may already have read it, and the settings say so. Shown secrets hide again after 30 seconds. On Windows and macOS the window is hidden from screenshots and screen sharing unless the user turns that off. Linux has no such control.

## Backups

- **What:** a whole verified copy made by the vault library. It opens with the master password or recovery key that the vault had at that moment.
- **Separate backup password:** none. The product specification and the vault design place one here, but V decided on 1 January 2027 to use the vault's own password and recovery key, because a forgotten backup password makes every backup useless.
- **When:** every 15 minutes if something changed, while the vault is open. A change made just before locking is backed up after the next unlock. Locking never waits for a backup.
- **Kept (Claude's call):** every copy for 24 hours, then the last of each day for 30 days, of each week for 12 weeks, and of each month for 12 months. The specification keeps 15-minute copies for 7 days, but assumes small increments instead of whole files. Copies the user makes are never removed. The newest copy is never removed, and old ones only go after a new one is verified.
- **Where:** a folder inside the app's own data at first. The app says that this does not protect against losing the disk, and asks for another drive.
- **Warnings:** if the last copy failed, or the folder is missing.
- **Test:** restores a copy to a temporary file, checks it, shows its date and item count, and removes the temporary file.
- **Restore:** always to a new vault file. The current vault stays. This works from the first screen and the lock screen too, with the password or the recovery key.

## Older file warning

The app remembers the highest save number it saw for each vault, and warns when a file is older. Restoring a backup on purpose does not trigger it.

## Look

The approved Aurora pictures and `assets/brand/theme`. The city is drawn once to an image, because drawing its glow live is slow. The unlocked and locked states always show a padlock and the word. Panels are solid if the user or system asks for less transparency, and motion stops if asked. Interface text in Chakra Petch, secrets in JetBrains Mono, both bundled.

Every action works from the keyboard, focus is always visible, and colour never carries meaning alone. The target is WCAG 2.2 AA in both themes.

## Settings file

Plain JSON in the app's settings folder: the list of vault files, timers, theme and backup folder. It holds no secrets, but it does show where vaults are.

## Known limits

- The Windows and macOS screen lock code is compiled and called in automated checks, but no person has tried it.
- Window tests run on Linux only.
- Installers are unsigned, so Windows and macOS will warn.
- A file added by another program to the backup folder is never touched unless its name has exactly Yaksha's pattern and this vault's ID.
