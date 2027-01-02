# Verification of the local vault

This is the checklist from the [vault design](superpowers/specs/2027-01-01-local-vault-design.md#verification-checklist-for-v).
V ticks an item after checking it, and links the evidence. Until every item passes, use invented
data only.

Passing shows that the code matches the design and resists these tests. It does not prove that the
design has no flaw, and it is not an independent audit.

**Automated** names the test that covers a check on every pull request, on Linux, Windows and macOS
unless it says otherwise. Run them all with `cargo test --workspace --all-features --release`.

## Algorithms and format

| Done | Check | Automated | Date | Platform | Evidence |
| --- | --- | --- | --- | --- | --- |
| [ ] | Wycheproof vectors for XChaCha20-Poly1305, HKDF and HMAC, and the RFC 9106 Argon2id vector. Pass: no unexpected results. | `vectors.rs` | | | |
| [ ] | A Python decryptor written from the design, without reading the Rust code. Pass: it verifies the manifest and recovers every item in the three [sample vaults](../samples/README.md). | No, V writes it in `tools/verify-python/` | | | |
| [ ] | Open the same vaults with the recovery key from Python. Pass: results match. | No | | | |
| [ ] | 100,000 records, comparing all nonces. Pass: no repeats. | `nonces_do_not_repeat` | | | |

## Tampering

| Done | Check | Automated | Date | Platform | Evidence |
| --- | --- | --- | --- | --- | --- |
| [ ] | Change one byte in every stored field, one at a time. Pass: each change is rejected. | `any_changed_field_is_caught` | | | |
| [ ] | Swap records, swap summary with secret, and move a record between vaults. Pass: all rejected. | `tamper.rs` | | | |
| [ ] | Delete a record, restore an old revision as current, and replace a slot with an older one. Pass: all rejected. | `tamper.rs`, `missing_record_is_caught` | | | |
| [ ] | Open an older copy of the whole file. Pass: a warning on the device that saw the newer one. | `older_file_warns` | | | |
| [ ] | Extreme password-hashing values. Pass: refused before memory is allocated. | `kdf_limits_refused`, `hostile_password_settings_refused_at_once` | | | |
| [ ] | Fuzz the file reader for 24 hours. Pass: no crash, hang or unbounded memory use. | 60 seconds for each target, on Linux | | | |

For the 24-hour run, on Linux or macOS with `cargo install cargo-fuzz` and a nightly toolchain:

```text
mkdir -p fuzz/corpus/open_vault
cargo +nightly fuzz run open_vault fuzz/corpus/open_vault samples -- -max_total_time=86400 -timeout=10 -rss_limit_mb=2048
```

## Data safety

| Done | Check | Automated | Date | Platform | Evidence |
| --- | --- | --- | --- | --- | --- |
| [ ] | Kill the process at random during 1,000 saves. Pass: every reopened vault holds the last confirmed save or the complete new one. | `killed_saves_keep_the_last_confirmed_state` | | | |
| [ ] | Fill the disk during a save and during a password change. Pass: the old state still opens. | `full_disk_keeps_the_old_state`, on Linux | | | |
| [ ] | Restore a copy on another machine using only the file and recovery key. Pass: counts and contents match. | On one machine: `restore_with_the_recovery_key_alone` | | | |
| [ ] | After the exposed-password process, try the old password slot and old vault key on the new file. Pass: neither opens it. | `full_replacement` | | | |

Killing a process is not the same as cutting the power, which this checklist does not test.

## Forensics

Steps are in [scripts/forensics](../scripts/forensics/README.md).

| Done | Check | Automated | Date | Platform | Evidence |
| --- | --- | --- | --- | --- | --- |
| [ ] | Plant unique markers in titles, URLs, usernames, notes and passwords. Search the vault, journals, temporary folders and logs in UTF-8 and UTF-16. Pass: no hits. | `nothing_leaks_to_disk_or_logs` | | | |
| [ ] | Dump process memory while unlocked. Record which markers appear. Unopened passwords should not. | No | | | |
| [ ] | Dump memory after locking, 20 times, and search for markers and the test vault's keys. Pass: no hits; any hit is investigated and documented. | Part of it, on Linux: `closed_secrets_are_not_left_in_memory` | | | |
| [ ] | Check swap, hibernation files and crash dumps on each platform. Record what remains as a known limit. | No | | | |

## Desktop app

From the [desktop app design](superpowers/specs/2027-01-01-desktop-app-design.md). "Window tests" drive
the real app on Linux, in `apps/desktop/e2e`.

| Done | Check | Automated | Date | Platform | Evidence |
| --- | --- | --- | --- | --- | --- |
| [ ] | Someone who has not seen Yaksha creates, uses, locks and recovers a vault without help. Pass: no questions asked. | The steps, not the person: `journey.test.mjs` | | | |
| [ ] | Put the computer to sleep with the vault open. Pass: locked when it wakes. Try it on each platform. | No. `linux.rs` covers the screen lock signal | | | |
| [ ] | Lock the computer's screen. Pass: the vault is locked. Try it on each platform and Linux desktop you use. | `locking.test.mjs`, with one kind of signal | | | |
| [ ] | In Settings, under Security, choose "Until the screen sleeps or locks", and let the monitor turn off by itself. Pass: the vault stays open until then, and is locked when the monitor is back. Try it on each platform. | The rule: `session.rs`. The monitor: no | | | |
| [ ] | Move the window by its top bar, resize it and change pages. Pass: it follows the mouse without jumping. | Moving: `look.test.mjs`. Smoothness: no | | | |
| [ ] | Copy a password and wait. Pass: nothing to paste after 10 seconds, and nothing in the clipboard history. | Clearing: `journey.test.mjs`. History: no | | | |
| [ ] | Add a USB drive as a place for backups, unplug it, and change some items. Pass: Backups says it is not connected, the changes are saved, and the drive catches up by itself when it returns. | With a folder: `backups.test.mjs` | | | |
| [ ] | Pull the USB drive out while a snapshot is sent, several times. Pass: the vault locks and unlocks as always, and "Check all" finds the drive complete soon after it returns. | Without a drive: `backups.rs` | | | |
| [ ] | Delete an item forever and forget it in every backup, with one drive away. Connect the drive. Pass: no snapshot on any drive shows the item. | `backups.rs`, which also searches the files | | | |
| [ ] | Put an older history file back on the drive. Pass: Yaksha says so, and repairs it. | `backups.test.mjs` | | | |
| [ ] | Restore a backup on another computer. Pass: counts and contents match. | On one computer: `journey.test.mjs`, `backups.test.mjs` | | | |
| [ ] | Use the app with a screen reader: NVDA, VoiceOver or Orca. Pass: every control says what it does. | Rules a program can check: axe-core in the window tests | | | |
| [ ] | Unlock and lock on your own desktop. Pass: while locked only the glass box shows, with your desktop around it, the window grows and shrinks around its middle without a white or coloured flash, and it can be moved by its top bar. Try it on each platform. | Size and position: `look.test.mjs` and `window.rs`. See-through: no | | | |
| [ ] | Set up a vault with its file on one drive and its backups on another, and save the recovery key on a third. Pass: each file is where you chose, and nothing was written before you typed the key back. Try it on each platform. | On Linux: `places.test.mjs` | | | |
| [ ] | Move the vault to a USB drive in Settings, and unplug the drive halfway through a second try. Pass: Yaksha always has a vault that opens. | Without a drive: `places.rs` | | | |
| [ ] | Add the same key for one-time codes to Yaksha and to another authenticator. Pass: both show the same code, and a website accepts it. | The code: `codes.test.mjs` and the examples of RFC 6238. A website: no | | | |
| [ ] | Close the window with the vault open. Pass: the tray icon shows an open vault, folds its crown when the vault locks, and its menu opens, locks, searches, leads to the generator and settings, and ends Yaksha. The vault still locks after its time, on sleep and with the screen. Try it on each platform and Linux desktop you use, and on a light and a dark Windows taskbar. | The menu on Linux: `tray.test.mjs`. The icon: in Xfce's panel, by Claude | | | |
| [ ] | In Settings, under Browsers, turn on a browser, run `node e2e/pretend-browser.mjs` in `apps/desktop`, and type `connect`. Pass: both show the same number. After you allow it, `logins` finds only logins saved for exactly that address, and nothing once the vault is locked or the browser is removed. Try it on each platform. | On Linux: `browsers.test.mjs` | | | |
| [ ] | Load the extension in your browser and sign in to three real websites with test accounts: one page, two pages, and one with a code. Pass: the bar shows the right account, nothing is filled before you press Fill, and the website accepts it. Try it in each browser you use. | On made-up pages, in Chromium and Firefox on Linux: `extension.test.mjs`, `firefox.test.mjs` | | | |
| [ ] | Point at the bar where it offers a login. Pass: it opens to the left and shows the username, and Fill stays under the pointer. Try it with each theme and accent you like, and in a narrow window. | `bar.test.mjs`, in Chromium with one accent | | | |
| [ ] | Make an account on a website by typing, and change its password later. Pass: Yaksha offers Save, then Update, and a wrong password is not offered. | `extension.test.mjs` | | | |
| [ ] | Lock the vault from the popup, then quit the app. Pass: the icon closes its eyes, then turns grey, and the bar is gone at once. | `extension.test.mjs`, without the icon | | | |
| [ ] | Use the bar with the keyboard (Alt+Shift+Y) and a screen reader. Pass: every control says what it does. | The keys: `extension.test.mjs`. A screen reader: no | | | |
| [ ] | On a website where nothing is found, press Find fields in the popup, then Choose, and click the fields. Pass: after a reload the bar offers your login, and fills the fields you clicked. | `extension.test.mjs` | | | |
| [ ] | On a page for a new account, press Generator in the popup, with the vault open and with it locked. Pass: a small window opens, the main one stays as it is, the password is gone 10 seconds after your last press or key, and nothing of it is in the clipboard history. Save and fill puts it in the vault and in both password fields. | `quick.test.mjs`, `extension.test.mjs`. Clipboard history: no | | | |
| [ ] | Turn on two-factor codes for a test account on a real website. Pass: the bar offers to add the codes while the QR code is in view, and the website accepts the next code. | On made-up pages, in Chromium and Firefox | | | |
| [ ] | Open another part of a website, such as `accounts.` in front of its name. Pass: nothing is filled until you agree in the app. | `extension.test.mjs` | | | |
| [ ] | Print the recovery key. Pass: only the key sheet is printed, and it is readable. | No | | | |

## Runs by Claude

These do not replace V's own checks.

- 1 January 2027, Linux x86-64: `memory-lab` searched at each of its three stops, in 20 processes. After
  locking, no marker and none of the three vault keys were found. Before that, the unopened password
  was never found. Fields that this version does not know can still leave traces if they contain
  escaped characters.
- 1 January 2027, Linux x86-64: 60 seconds of fuzzing for each target. An earlier run found a file that
  made salvage loop forever. It is fixed, and `salvage_does_not_loop_on_rows_out_of_order` and the two
  `repeated_*_pages_do_not_hang` tests keep it fixed.
- 1 January 2027, Linux x86-64, 10,000 items: 1 ms to save, 24 ms to search, and about 0.2 seconds to open
  with the smallest allowed password settings. `cargo run --release -p yaksha-vault --example timing`
  repeats this.
- 1 January 2027, Linux x86-64, desktop app with 10,000 items: 0.13 seconds to list all of them, and about
  0.35 seconds to type a search and see its result.
- 1 January 2027, Linux x86-64, desktop app with 10,000 items and the new look: 0.12 seconds to list all of
  them, and about 2 seconds to judge every password, in pieces.
- 2 January 2027, Linux x86-64: the tray menu used over the message bus, as a panel does, and the app
  started with a broken tray library.
- 2 January 2027, Linux x86-64: the new tray icon in Xfce's panel, locked, unlocked and with the alert for
  an older vault file, and its menu opened with the mouse. Not tried on Windows, macOS, GNOME or KDE.
- 1 January 2027, Linux x86-64, Openbox with the picom compositor: unlocking and locking recorded at 30
  pictures a second. The desktop shows around the box, and there was no flash while the window changed.
- 2 January 2027, Linux x86-64 without a graphics chip, 60 items: resizing the window for 1.2 seconds drew 14
  frames before and about 90 after the changes for speed. Ten changes of page took 6.4 and 1.1 seconds of processor time.
- 2 January 2027, Linux x86-64: after unlocking, `memory.test.mjs` found no copy of the master password in the
  app or the web engine. Before, two or more stayed.
