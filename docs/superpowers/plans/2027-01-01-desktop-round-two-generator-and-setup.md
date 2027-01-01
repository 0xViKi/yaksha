# Generator and setup: plan

**Goal:** the fuller generator, a setup that asks where the vault and the backups go, and moving a vault later.

**Spec:** [round two design](../specs/2027-01-01-desktop-round-two-design.md), sections "Generator" and "Setup".

## Constraints

- The page never sends a path. Rust opens the pickers and remembers what was picked.
- Nothing is saved until the recovery key is typed back.
- Own words and letter case add nothing to the strength.
- One backup place for now. The history in pull request 3 brings several.

## Review focus

1. Every chosen group emptied by "never use these": an explanation, not an endless loop.
2. Typed characters that are invisible, repeated or already in a group: skipped, and not counted twice.
3. A picked drive that is unplugged before the last step: the setup stays, with an error that says why.
4. The recovery file next to the vault or its backups, also through a link: a question before it is written.
5. Moving a vault onto a full or read-only drive: the old file stays in use.

## Tasks

- [x] **1. Generator rules**, `crates/yaksha-app/src/generator.rs`, `data/bip39-english.txt`
  - `GeneratorOptions::{Characters { length, groups, own, never }, Words { words, own, separator, letters, number }, Seed { words, letters }}`, `Group` (nine kinds), `LetterCase::{Lower, Upper, Title, Mixed}`
  - Tests: published BIP-39 examples (12, 18 and 24 words), checksum of all five sizes; every group alone; limits; rare groups may be absent and basic ones may not; own words present and not counted; even choice
- [x] **2. Places**, new `crates/yaksha-app/src/places.rs`, `app.rs`, `backup.rs`
  - `setup_places(name) -> SetupPlaces { vault: Place, backups: Place, same_disk }`, `Place { path, own, synced }`, `set_setup_vault`, `set_setup_backups`, `hold_sheet(file) -> Option<SheetRisk>`, `held_sheet`
  - Tests: nothing written before the key is typed; missing folder keeps the setup; cloud folders by name; each risk
- [x] **3. Moving a vault**, `crates/yaksha-vault/src/copy.rs` (`Vault::copy_and_open`), `App::move_vault(folder)`, `App::remove_moved_file()`
  - Tests: same items, password, recovery key and history after moving; a failure leaves the old file in use; the old file goes only when asked
- [x] **4. Window commands**, `commands.rs`: `setup_places`, `pick_setup_folder(vault)`, `reset_setup_folder(vault)`, `save_recovery_sheet(anyway)`, `move_vault`, `remove_moved_file`
- [x] **5. Screens:** `Generator.tsx`, `Create.tsx` in steps, `ConfirmKey.tsx` with the same steps and a last screen, Settings section "Vault file"
- [x] **6. Window tests, documents, pictures, pull request**
