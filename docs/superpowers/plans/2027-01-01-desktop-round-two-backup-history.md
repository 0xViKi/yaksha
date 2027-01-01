# Backup history: plan

**Goal:** a history of snapshots that can be checked, compared and brought back, sent to several places, with forgetting and re-locking.

**Spec:** [round two design](../specs/2027-01-01-desktop-round-two-design.md), sections "Backups" and "History file, version 1".

## Decisions made while planning

- Yaksha always keeps the history in its own folder, and every place is a copy of it. So a snapshot never waits for a drive, and two places cannot drift apart. Setup's "This computer" means no other place.
- A place that missed a forgetting or re-locking gets the new file when it returns. Nobody has to type the old password for it.
- A row that is still in the vault has the largest integer as `last`, so a snapshot writes only what changed.
- An object's bytes are exactly what the vault's row digest covers. `hash` is therefore the digest in the manifest.
- Sending runs without the app's lock and without keys, so a slow drive never blocks the window or delays locking.
- Forgetting and re-locking finish after a crash: pending forgets are in the settings, and a re-locked history waits beside the old one until the vault has its new keys.

## Constraints

- Keys stay in `yaksha-vault`. `yaksha-history` sees only encrypted rows, and the page sees no path or key.
- History files are untrusted: same opening checks, length limits and work limits as a vault.
- Old settings and old backups keep working.

## Review focus

1. A drive pulled out in the middle of a send: the file there is the old or the new one.
2. A place with a file that is older, newer, damaged, or from another computer: never overwritten without being set aside or proven to be a prefix.
3. Two snapshots whose vaults contain the same revision number with different bytes, after an older vault file was put back.
4. An item forgotten while it is in a folder, in old organiser revisions and in Trash.
5. Locking while a send is running.

## Tasks

- [ ] **1. Vault side**, `yaksha-crypto/src/key.rs`, `yaksha-vault/src/{file.rs, format.rs, snapshot.rs, store.rs}`
  - `Purpose::{History, HistoryNote}`; `format::{encode_record, decode_record, encode_slot, decode_slot, manifest_message}`
  - `Manifest { vault_id, generation, tag, slots, records }`, `Vault::{manifest, encrypted, verifies, seal_history, seal_note, open_note, read_summary, read_organiser, bring_back, test_copy, history_keys}`, `rebuild(path, manifest, rows)`
  - Tests: encoding equals digest input; every changed byte is refused; rebuilt file equals the original; foreign rows are refused
- [ ] **2. History file**, new crate `yaksha-history`
  - `History::{create, open, snapshots, state, changes, append, thin, check, check_file, pull, rewrite}`
  - Tests: random edits against a model; each changed byte is found or harmless; damaged and hostile files; failure during every step; fuzz target `open_history`
- [ ] **3. App side**, `yaksha-app/src/{backup.rs, history.rs, places.rs, settings.rs}`
  - Snapshot one minute after the last change and at least every 15 minutes, weekly full copies, thinning, several places, `SendJob::run()`, weekly test restores, remembered fingerprint, 14-day reminder, forgetting, re-locking
- [ ] **4. Window:** Backups screen with timeline, changes, bring back, check, places; restoring a snapshot while locked; "forget for good" when deleting
- [ ] **5. Window tests, documents, pictures, pull request**
