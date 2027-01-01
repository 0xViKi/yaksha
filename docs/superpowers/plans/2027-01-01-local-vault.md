# Yaksha Local Vault Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Build and test the Rust library that creates, opens, changes, copies and recovers an encrypted `.yaksha` vault file.

**Architecture:** `yaksha-crypto` wraps the approved algorithms and holds all key types. `yaksha-vault` turns items into encrypted records, authenticates the whole file with a manifest, and stores it in SQLite. Nothing outside these crates ever receives a key.

**Tech Stack:** Rust (edition 2024), SQLite through `rusqlite` (bundled), RustCrypto crates, `proptest`, `cargo-fuzz`.

**Spec:** `docs/superpowers/specs/2027-01-01-local-vault-design.md`

## Global Constraints

- The spec's byte layouts are exact. Change the spec first if one must change.
- Use the operating system's random generator only. Return an error if it fails.
- Key types have no `Debug`, `Display`, `Clone`, `Serialize` or public byte access, and are wiped on drop.
- Errors and logs never contain item content, passwords, keys or full file paths.
- `#![forbid(unsafe_code)]` in both crates.
- Password settings on open: 65,536 to 1,048,576 KiB, 3 to 16 passes, 4 to 8 lanes.
- Passwords: NFC, then UTF-8; at least 12 characters and at most 1,024 bytes.
- Each plaintext JSON object is at most 1 MiB.
- Every change is one SQLite transaction that includes the new manifest.
- Commit `Cargo.lock`. Starting versions: `argon2` 0.6, `chacha20poly1305` 0.11, `hkdf` 0.13, `hmac` 0.13, `sha2` 0.11, `getrandom` 0.4, `zeroize` 1.9, `subtle` 2.6, `unicode-normalization` 0.1, `rusqlite` 0.44, `serde_json` 1, `thiserror` 2, `proptest` 1.
- Use invented secrets in every test. Label the project unaudited.

## Review Focus

1. The same accented password typed on macOS and Windows arrives in different Unicode forms: both must unlock (Task 1).
2. A recovery key typed in lowercase, without dashes, or with `O` for `0` and `I` or `L` for `1`: accepted (Task 2).
3. The vault is already open in another window: a clear "in use" error, with no damage and no wrong-password message (Task 4).
4. The computer's clock jumps forward a year: nothing in Trash is deleted (Task 7).
5. The user cancels while being shown a new recovery key: the old password and old key still work (Task 8).

## File Map

| File | Responsibility |
| --- | --- |
| `crates/yaksha-crypto/src/{key,kdf,aead,recovery}.rs` | Key type and HKDF; Argon2id; encryption; recovery key text |
| `crates/yaksha-vault/src/policy.rs` | Master password rules |
| `crates/yaksha-vault/src/format.rs` | Padding, associated data, row encoding, manifest |
| `crates/yaksha-vault/src/store.rs` | SQLite schema, settings and transactions only |
| `crates/yaksha-vault/src/model.rs` | Summary, secret and organiser types |
| `crates/yaksha-vault/src/vault.rs` | Create, open, lock and item operations |
| `crates/yaksha-vault/src/credentials.rs` | Password, recovery and vault key changes |
| `crates/yaksha-vault/src/{copy,salvage,seen}.rs` | Verified copies; read-only rescue; rollback warning |
| `crates/yaksha-samples/` | Program that writes the sample vaults for independent checking |
| `fuzz/` | Fuzz targets |

---

### Task 1: Keys, password hashing and encryption

**Files:** Create the workspace `Cargo.toml`, `rust-toolchain.toml`, `.github/workflows/ci.yml`, `crates/yaksha-crypto/src/{lib,key,kdf,aead}.rs`. Test: `crates/yaksha-crypto/tests/vectors.rs`.

**Interfaces — produces:**

```rust
pub struct Key32(/* private Zeroizing<[u8; 32]> */);
impl Key32 { pub fn generate() -> Result<Self, CryptoError>; }
pub enum Purpose { PasswordWrap, PasswordCheck, RecoveryWrap, RecoveryCheck, ItemWrap, Manifest }
pub fn derive(input: &Key32, vault_id: &[u8; 16], purpose: Purpose) -> Key32;
pub fn check_value(input: &Key32, vault_id: &[u8; 16], purpose: Purpose) -> [u8; 32]; // *Check purposes only
pub struct KdfParams { pub memory_kib: u32, pub passes: u32, pub lanes: u32 }
pub fn password_secret(password: &str, salt: &[u8; 16], p: &KdfParams) -> Result<Key32, CryptoError>;
pub fn calibrate() -> KdfParams; // 262,144 KiB, 4 lanes, 3+ passes, about one second
pub struct Sealed { pub nonce: [u8; 24], pub ciphertext: Vec<u8> }
pub fn seal(key: &Key32, aad: &[u8], plaintext: &[u8]) -> Result<Sealed, CryptoError>;
pub fn open(key: &Key32, aad: &[u8], sealed: &Sealed) -> Result<Zeroizing<Vec<u8>>, CryptoError>;
pub fn wrap(key: &Key32, aad: &[u8], inner: &Key32) -> Result<Sealed, CryptoError>;
pub fn unwrap(key: &Key32, aad: &[u8], sealed: &Sealed) -> Result<Key32, CryptoError>;
pub fn manifest_mac(key: &Key32, message: &[u8]) -> [u8; 32];
pub fn same(a: &[u8; 32], b: &[u8; 32]) -> bool; // constant time
```

A non-default `test-vectors` feature adds `Key32::from_test_bytes`, `Key32::expose_for_test` and `seal_with_nonce`. CI fails if a release build enables it.

- [ ] **Step 1: Write failing tests** using key bytes `00..1f` and vault ID `11` × 16. These values were calculated separately in Python:
  - `hkdf_matches_reference`: `PasswordWrap` = `3dc783cee9f4daeea845e3e8add1014073f34511dc4d4acae010199fbe69203a`; `PasswordCheck` = `e898a7929681eb3e7140086a71e89f72c9a3963f8b4ab4ca3e01b147bdddcaaf`; `RecoveryWrap` = `8bb58e9123bcc261bc313037558fa7cf523dd7436114f152da63a646aafc3984`; `RecoveryCheck` = `7a307df1f7eec823cdeaa00bb718c8524659049c8812b218dc57eec8d8f334cb`; `ItemWrap` = `d2adcf4e267c3f9319a299ce5fd44f1aa3001ecd13795de126e11057f8c2869e`; `Manifest` = `f02890f87eff955e36abf8b0b83f69c8e461f0426dabf7ab673985f529fe9cfa`.
  - `password_hash_matches_reference`: `correct horse battery`, salt `22` × 16, 65,536 KiB, 3 passes, 4 lanes = `be772e1345e9f688eb5019d75146b25022d6f4c8bc8d09cc4f64ceac460d65f7`.
  - `argon2_matches_rfc9106`: section 5.3 inputs, called on the crate directly = `0d640df58d78766c08c037a34a8b53c9d01ef0452d75b65eb52520e96b01e659`.
  - `unicode_forms_unlock_alike`: `"caf\u{e9} au lait!"` and `"cafe\u{301} au lait!"` give the same secret.
  - `trailing_space_matters`: adding a space gives a different secret.
  - `kdf_limits_refused`: each value just outside the six limits returns `CryptoError::KdfLimits` in under 50 ms.
  - `wrong_key_aad_nonce_or_byte_fails`: changing any one returns `CryptoError::Authentication`.
  - `wycheproof_*`: XChaCha20-Poly1305, HKDF-SHA-256 and HMAC-SHA-256 files, stored in `tests/vectors/` with their source commit.
- [ ] **Step 2: Run** `cargo test -p yaksha-crypto --features test-vectors`. Expected: compile failure, missing items.
- [ ] **Step 3: Implement** the interface. Check `KdfParams` before allocating memory.
- [ ] **Step 4: Run** the same command, then `cargo clippy --workspace --all-targets -- -D warnings`. Expected: all pass, no warnings.
- [ ] **Step 5: Add CI** for Linux, Windows and macOS: formatting, clippy, tests, `cargo audit` and `cargo deny check licenses`. Commit: `add crypto primitives with reference vectors`.

### Task 2: Recovery key and password rules

**Files:** Create `crates/yaksha-crypto/src/recovery.rs`, `crates/yaksha-vault/src/{lib,policy}.rs`, `crates/yaksha-vault/data/common-passwords.txt` with its source and licence. Test: `recovery.rs` and `policy.rs` in each crate's `tests/`.

**Interfaces — produces:** `RecoveryKey::generate() -> Result<Self, CryptoError>`, `RecoveryKey::to_display(&self) -> Zeroizing<String>`, `RecoveryKey::parse(&str) -> Result<Self, CryptoError>`, `RecoveryKey::as_key(&self) -> &Key32`, `policy::check_new_password(&str) -> Result<(), PasswordProblem>` where `PasswordProblem` is `TooShort`, `TooLong` or `Common`.

- [ ] **Step 1: Write failing tests:**
  - `display_matches_reference`: key bytes `00..1f` show as `000G-40R4-0M30-E209-185G-R38E-1W81-24GK-2GAH-C5RR-34D1-P70X-3RFR-5753`.
  - `forgiving_input`: that text in lowercase, without dashes, with spaces, with `O` for `0`, and with `I` and `L` for `1`, all parse to the same key.
  - `typing_mistake_reported`: changing any single character returns `CryptoError::RecoveryChecksum`.
  - `password_rules`: 11 characters `TooShort`; 12 accepted; 1,025 bytes `TooLong`; `password1234` `Common`; a 1,024-byte password accepted.
- [ ] **Step 2: Run** `cargo test --workspace --all-features`. Expected: compile failure.
- [ ] **Step 3: Implement.** Count characters after NFC. Compare common passwords without regard to case.
- [ ] **Step 4: Run** again. Expected: pass. Commit: `add recovery key and password rules`.

### Task 3: File encoding and manifest

**Files:** Create `crates/yaksha-vault/src/format.rs`. Test: `crates/yaksha-vault/tests/format.rs`.

**Interfaces — produces:**

```rust
pub enum SlotType { Password = 1, Recovery = 2 }
pub enum Kind { Item = 1, Organiser = 2 }
pub enum State { Live = 0, Trash = 1, Deleted = 2 }
pub struct SlotRow { pub slot_type: SlotType, pub kdf: KdfParams, pub salt: [u8; 16], pub check_value: [u8; 32], pub wrapped: Sealed }
pub struct RecordId { pub item_id: [u8; 16], pub revision: u64, pub kind: Kind, pub state: State }
pub struct RecordBody { pub key: Sealed, pub summary: Sealed, pub secret: Sealed }
pub struct RecordRow { pub id: RecordId, pub body: Option<RecordBody> } // None when permanently deleted
pub fn pad(json: &[u8]) -> Result<Zeroizing<Vec<u8>>, FormatError>;
pub fn unpad(padded: &[u8]) -> Result<&[u8], FormatError>;
pub fn slot_aad(vault_id: &[u8; 16], slot_type: SlotType, kdf: &KdfParams, salt: &[u8; 16]) -> Vec<u8>;
pub enum Part { RecordKey, Summary, Secret }
pub fn record_aad(part: Part, vault_id: &[u8; 16], id: &RecordId) -> Vec<u8>;
pub struct RecordDigest { pub item_id: [u8; 16], pub revision: u64, pub sha256: [u8; 32] }
pub fn digest(row: &RecordRow) -> RecordDigest;
pub fn manifest_tag(key: &Key32, vault_id: &[u8; 16], generation: u64, slots: &[SlotRow; 2], records: &[RecordDigest]) -> [u8; 32];
```

- [ ] **Step 1: Write failing tests** (vault ID `11` × 16):
  - `slot_aad_matches_reference`: password slot, 65,536 / 3 / 4, salt `22` × 16 = `09796b76312f736c6f740100111111111111111111111111111111110100000100030000000400000022222222222222222222222222222222`.
  - `summary_aad_matches_reference`: item `33` × 16, revision 7, live = `0c796b76312f73756d6d6172790100111111111111111111111111111111113333333333333333333333333333333307000000000000000100`.
  - `manifest_matches_reference`: key `derive(00..1f, Manifest)`, generation 5; password slot as above with check value `44` × 32, nonce `55` × 24, wrapped `66` × 48; recovery slot with check value `77` × 32, nonce `88` × 24, wrapped `99` × 48; one deleted item `33` × 16 at revision 8 = `7e67548ba68997d62e111bc35fa7d77eed254b25553ddbaf7068c1ca4ae73149`.
  - `record_order_does_not_matter`: shuffled digests give the same tag.
  - `padding`: lengths 0, 252, 253 and 1 MiB round-trip to multiples of 256; 1 MiB + 1 is refused; non-zero padding, a length past the end and an extra 256-byte block are refused.
  - `pad_round_trip`: property test over random bytes up to 4 KiB.
- [ ] **Step 2: Run** `cargo test -p yaksha-vault --all-features --test format`. Expected: compile failure.
- [ ] **Step 3: Implement** from the spec's "File format, version 1".
- [ ] **Step 4: Run** again. Expected: pass. Commit: `add vault encoding and manifest`.

### Task 4: SQLite storage

**Files:** Create `crates/yaksha-vault/src/store.rs`. Test: `crates/yaksha-vault/tests/store.rs`.

**Interfaces — consumes:** Task 3 row types. **Produces:**

```rust
pub struct Meta { pub vault_id: [u8; 16], pub generation: u64, pub manifest_tag: [u8; 32] }
pub struct Store;
impl Store {
    pub fn create(path: &Path, meta: &Meta, slots: &[SlotRow; 2], first: &RecordRow) -> Result<Self, StoreError>;
    pub fn open(path: &Path) -> Result<Self, StoreError>;
    pub fn meta(&self) -> Result<Meta, StoreError>;
    pub fn slots(&self) -> Result<[SlotRow; 2], StoreError>;
    pub fn for_each_record(&self, f: impl FnMut(RecordRow) -> Result<(), StoreError>) -> Result<(), StoreError>;
    pub fn record(&self, item_id: &[u8; 16], revision: u64) -> Result<RecordRow, StoreError>;
    pub fn commit(&mut self, change: &Change) -> Result<(), StoreError>;
    pub fn copy_to(&self, path: &Path) -> Result<(), StoreError>;
}
pub struct Change { pub meta: Meta, pub slots: Option<[SlotRow; 2]>, pub put: Vec<RecordRow>, pub remove: Vec<([u8; 16], u64)> }
```

- [ ] **Step 1: Write failing tests:**
  - `round_trip`: a created store reopens with identical rows; `application_id` is `0x594B5348` and `user_version` is 1.
  - `never_overwrites`: creating at an existing path returns `StoreError::AlreadyExists` and leaves its bytes unchanged.
  - `second_open_is_in_use`: a second open returns `StoreError::InUse` within 2 seconds.
  - `newer_version_refused`: `user_version` 2 returns `StoreError::NewerVersion`.
  - `bad_shape_refused`: wrong column type, wrong fixed length, missing table, extra slot, revision 0, and ciphertext above 1,048,848 bytes each return `StoreError::Malformed` without loading the large field.
  - `failed_commit_changes_nothing`: a `Change` with a duplicate key returns an error and every old row remains.
- [ ] **Step 2: Run** `cargo test -p yaksha-vault --all-features --test store`. Expected: compile failure.
- [ ] **Step 3: Implement** with the spec's settings: rollback journal, `synchronous=EXTRA`, `secure_delete=ON`, `temp_store=MEMORY`, exclusive lock. Check field sizes with SQL `length()` first.
- [ ] **Step 4: Run** again. Expected: pass. Commit: `add vault storage`.

### Task 5: Create, open and lock

**Files:** Create `crates/yaksha-vault/src/{vault,model,seen}.rs`. Test: `crates/yaksha-vault/tests/lifecycle.rs`.

**Interfaces — produces:**

```rust
pub struct NewVault; // holds the unconfirmed recovery key; nothing is on disk yet
impl NewVault {
    pub fn prepare(password: &str, kdf: KdfParams) -> Result<Self, VaultError>;
    pub fn recovery_display(&self) -> Zeroizing<String>;
    pub fn confirm(self, typed_recovery: &str, path: &Path) -> Result<Vault, VaultError>;
}
pub struct Vault;
impl Vault {
    pub fn open(path: &Path, password: &str, seen: &dyn SeenGenerations) -> Result<Opened, VaultError>;
    pub fn lock(self);
}
pub struct Opened { pub vault: Vault, pub older_than_seen: bool }
pub trait SeenGenerations { fn highest(&self, vault_id: &[u8; 16]) -> Option<u64>; fn record(&self, vault_id: &[u8; 16], generation: u64); }
```

`VaultError` includes `WrongPasswordOrDamagedSlot`, `DamagedOrModified`, `RecoveryMismatch`, `InUse` and `NewerVersion`.

- [ ] **Step 1: Write failing tests:**
  - `create_then_open`; `wrong_password` returns `WrongPasswordOrDamagedSlot`.
  - `unconfirmed_recovery_writes_nothing`: a mistyped key returns `RecoveryMismatch` and the folder stays empty.
  - `any_changed_field_is_caught`: change one byte of every column in every table; each open returns an error, never an opened vault.
  - `missing_record_is_caught`: deleting a `records` row returns `DamagedOrModified`.
  - `older_file_warns`: after generation 3 is recorded, opening a saved generation 2 copy sets `older_than_seen`, and the recorded value stays 3.
- [ ] **Step 2: Run** `cargo test -p yaksha-vault --all-features --test lifecycle`. Expected: compile failure.
- [ ] **Step 3: Implement** the spec's "Create" and "Open" steps in order. Create a live organiser record with the vault. `lock` drops every key and summary.
- [ ] **Step 4: Run** again. Expected: pass. Commit: `create, open and lock vaults`.

### Task 6: Items, history, organiser and search

**Files:** Modify `vault.rs` and `model.rs`. Test: `crates/yaksha-vault/tests/items.rs`.

**Interfaces — produces:**

```rust
pub struct Summary { pub title: String, pub username: String, pub urls: Vec<String>, pub item_type: String, pub created: i64, pub modified: i64, pub extra: Map<String, Value> }
pub struct Secret { pub fields: Vec<Field>, pub notes: String, pub extra: Map<String, Value> }
pub struct Field { pub name: String, pub value: Zeroizing<String>, pub concealed: bool }
pub struct Organiser { pub folders: Vec<Folder>, pub placement: BTreeMap<ItemId, FolderId>, pub tags: BTreeMap<ItemId, Vec<String>>, pub favourites: BTreeSet<ItemId>, pub extra: Map<String, Value> }
pub struct Folder { pub id: FolderId, pub name: String, pub parent: Option<FolderId> }
impl Vault {
    pub fn add(&mut self, summary: Summary, secret: Secret) -> Result<ItemId, VaultError>;
    pub fn update(&mut self, id: ItemId, expected_revision: u64, summary: Summary, secret: Secret) -> Result<u64, VaultError>;
    pub fn list(&self) -> Vec<(ItemId, u64, &Summary)>;
    pub fn reveal(&self, id: ItemId, revision: Option<u64>) -> Result<Secret, VaultError>;
    pub fn history(&self, id: ItemId) -> Result<Vec<(u64, Summary)>, VaultError>;
    pub fn restore_revision(&mut self, id: ItemId, revision: u64) -> Result<u64, VaultError>;
    pub fn search(&self, query: &str) -> Vec<ItemId>;
    pub fn organiser(&self) -> &Organiser;
    pub fn set_organiser(&mut self, value: Organiser) -> Result<(), VaultError>;
}
```

`ItemId` and `FolderId` wrap `[u8; 16]`. Built-in types are `login`, `note`, `api_key` and `custom`. Timestamps are UTC Unix seconds.

- [ ] **Step 1: Write failing tests:**
  - `items_survive_reopen`: one of each type, including emoji, an empty title and a 900 KB note.
  - `too_large_is_refused`: a 1 MiB + 1 JSON object returns `VaultError::TooLarge` and the vault still opens.
  - `stale_update_refused`: an old `expected_revision` returns `VaultError::Changed`.
  - `restoring_keeps_newer`: restoring revision 1 of 3 creates revision 4; all four remain.
  - `moving_folder_leaves_item_untouched`: the item's stored row is byte-identical afterwards.
  - `search_excludes_secrets`: finds title, username, URL and tag without regard to case; never a field value or note.
  - `unknown_fields_kept`: an unknown JSON field survives open and update.
  - `damaged_item_is_not_skipped`: a record that fails to decrypt returns `DamagedOrModified`.
- [ ] **Step 2: Run** `cargo test -p yaksha-vault --all-features --test items`. Expected: compile failure.
- [ ] **Step 3: Implement.** Every save uses a new record key and new nonces. Update in-memory state only after the transaction commits.
- [ ] **Step 4: Run** again. Expected: pass. Commit: `add items, history and search`.

### Task 7: Trash, permanent deletion and history limits

**Files:** Modify `vault.rs`. Test: `crates/yaksha-vault/tests/deletion.rs`.

**Interfaces — produces:** `Vault::trash(id)`, `Vault::restore_from_trash(id)`, `Vault::suggested_for_removal(now: i64, days: u32) -> Vec<ItemId>`, `Vault::delete_permanently(id, password: &str)`, `Vault::set_history_limit(HistoryLimit)` where `HistoryLimit` is `R10`, `R25`, `R50`, `R100` or `Unlimited`. Changing methods return `Result<(), VaultError>`. Store the limit in the organiser.

- [ ] **Step 1: Write failing tests:**
  - `trash_round_trip`: content is unchanged after trash and restore.
  - `clock_jump_deletes_nothing`: `now` one year ahead lists the item as suggested; it still restores.
  - `permanent_delete_needs_password`: a wrong password changes nothing.
  - `permanent_delete_leaves_marker_only`: one row remains, `Deleted`, at the next revision, with six empty fields; organiser references are gone.
  - `history_limit`: 60 updates at the default leave the newest 50; `Unlimited` keeps all.
- [ ] **Step 2: Run** `cargo test -p yaksha-vault --all-features --test deletion`. Expected: compile failure.
- [ ] **Step 3: Implement.** Keep pruning in the same transaction as the save that causes it.
- [ ] **Step 4: Run** again. Expected: pass. Commit: `add trash and history limits`.

### Task 8: Password, recovery and exposed-key changes

**Files:** Create `crates/yaksha-vault/src/credentials.rs`. Test: `crates/yaksha-vault/tests/credentials.rs`.

**Interfaces — produces:**

```rust
impl Vault {
    pub fn change_password(&mut self, current: &str, new: &str, kdf: KdfParams) -> Result<(), VaultError>;
    pub fn prepare_full_replacement(&self, current: &str, new: &str, kdf: KdfParams) -> Result<Replacement, VaultError>;
    pub fn commit_replacement(&mut self, r: Replacement, typed_recovery: &str) -> Result<(), VaultError>;
}
impl Replacement { pub fn recovery_display(&self) -> Zeroizing<String>; }
pub struct Recovery; // opened with the recovery key; exposes no items until finished
impl Recovery {
    pub fn begin(path: &Path, recovery: &str, new_password: &str, kdf: KdfParams) -> Result<Self, VaultError>;
    pub fn recovery_display(&self) -> Zeroizing<String>;
    pub fn finish(self, typed_recovery: &str) -> Result<Vault, VaultError>;
}
```

- [ ] **Step 1: Write failing tests:**
  - `routine_change`: the old password fails, the new one opens, the recovery slot is unchanged, and item contents match.
  - `cancelled_replacement_changes_nothing`: dropping `Replacement`, or mistyping its key, leaves the file byte-identical.
  - `full_replacement`: the old password, old recovery key, old slots and old vault key all fail on the new file; every revision is readable with the new ones.
  - `recovery_completes`: recovering sets a new password and recovery key, and the used key stops working.
  - `interrupted_replacement`: a simulated disk error at commit leaves the old credentials working.
- [ ] **Step 2: Run** `cargo test -p yaksha-vault --all-features --test credentials`. Expected: compile failure.
- [ ] **Step 3: Implement.** Rewrap record keys with new nonces; leave item ciphertext alone. Use one transaction.
- [ ] **Step 4: Run** again. Expected: pass. Commit: `add password and recovery changes`.

### Task 9: Verified copies and rescue

**Files:** Create `crates/yaksha-vault/src/{copy,salvage}.rs`. Test: `crates/yaksha-vault/tests/copies.rs`.

**Interfaces — produces:** `Vault::copy_to(&self, path: &Path) -> Result<CopyReport, VaultError>`, `restore_copy(copy: &Path, password: &str, new_path: &Path) -> Result<CopyReport, VaultError>` with `CopyReport { items: u64, last_modified: i64 }`, and `salvage(path: &Path, password: &str) -> Result<Salvage, VaultError>` with `Salvage { readable: Vec<(Summary, Secret)>, unreadable: u64 }`.

- [ ] **Step 1: Write failing tests:**
  - `copy_is_verified`: counts match and the copy opens with the password and with the recovery key.
  - `restore_never_replaces`: an existing target is refused and unchanged.
  - `salvage_reads_what_it_can`: with one of five items damaged, returns four and reports one; the source file is byte-identical.
  - `upgrade_refuses_without_copy`: the version upgrade entry point refuses to run if its copy fails verification.
- [ ] **Step 2: Run** `cargo test -p yaksha-vault --all-features --test copies`. Expected: compile failure.
- [ ] **Step 3: Implement.** Salvage opens the file read-only, skips only the manifest check, and has no save methods. Add `upgrade(path, password)`; version 1 returns `AlreadyCurrent` after making no changes, and a test-only version 0 exercises the copy rule.
- [ ] **Step 4: Run** again. Expected: pass. Commit: `add verified copies and read-only rescue`.

### Task 10: Hostile-condition tests

**Files:** Create `crates/yaksha-vault/tests/{tamper,crash}.rs`, `fuzz/fuzz_targets/{open_vault,unpad,recovery_key}.rs`, `scripts/forensics/README.md`.

- [ ] **Step 1: Tampering.** `tamper.rs` covers swapping records, swapping summary with secret, moving a record between vaults, promoting an old revision and replacing a slot. Expected: every case refused.
- [ ] **Step 2: Crashes.** `crash.rs` starts a child process that saves in a loop and prints each confirmed generation; the test kills it 1,000 times. Expected: every reopened vault holds the last confirmed generation or the next complete one. Add a full-disk test on a small temporary filesystem, marked Linux-only.
- [ ] **Step 3: Nonces.** `nonces_do_not_repeat` seals 100,000 records. Expected: no duplicates.
- [ ] **Step 4: Fuzzing.** Run each target for 60 seconds in CI with `-max_total_time=60 -rss_limit_mb=2048`. V runs 24 hours before release. Expected: no crash.
- [ ] **Step 5: Leak scan.** An automated test plants markers in every field, then searches the vault, its folder, the temporary folder and captured logs in UTF-8 and UTF-16. Expected: no hits. Write V's memory-dump steps in `scripts/forensics/README.md`.
- [ ] **Step 6: Run** `cargo test --workspace --all-features --release`. Expected: pass. Commit: `test tampering, crashes and leaks`.

### Task 11: Sample vaults for V's independent check

**Files:** Create `crates/yaksha-samples/src/main.rs`, `samples/README.md`, `samples/{basic,history,replaced}.yaksha`, `samples/expected.json`, `docs/VERIFICATION.md`.

- [ ] **Step 1: Write a failing test** `samples_open`: each sample opens with its published password and its recovery key, and matches `expected.json`.
- [ ] **Step 2: Implement** the generator. `basic` has one item of each type; `history` has revisions, Trash and a permanently deleted item; `replaced` has been through the full replacement. All content is invented and marked as test data.
- [ ] **Step 3: Copy** the spec's verification checklist into `docs/VERIFICATION.md` with a place for the date, platform and evidence of each check.
- [ ] **Step 4: Run** the full test suite. Expected: pass. Commit: `add sample vaults`.
- [ ] **Step 5: Hand over to V.** V writes `tools/verify-python/` from the spec without reading the Rust code. Claude does not write it, because its value is being independent. Record each place the spec was unclear and fix the spec.

**Finished when:** every task passes on Windows, macOS and Linux, and V has completed `docs/VERIFICATION.md`. The vault stays test-data-only until then.
