# Yaksha local vault design

Jan 1, 2027 · @V

## Purpose and scope

Yaksha is a password manager for V, V’s family and anyone else who wants one. It works fully offline, lets people edit anywhere, and will later sync through a server they host themselves. This document covers the first piece only: the encrypted vault file and the Rust library that reads and writes it.

**Goals**

- A stolen vault file reveals no titles, URLs, usernames, notes or passwords without the master password or recovery key.
- Any change made to the file without the vault key is detected.
- A crash, full disk or failed write never loses a previously saved item.
- The format is documented well enough that a separate Python tool can open a vault from this document alone.

**Not in this piece**

- Desktop interface, browser extension, sync, family sharing, attachments, breach checks, importers, PIN and biometric unlock.
- Scheduled backups and a separate backup password. This piece includes only a verified encrypted copy and restore.

**What would make it a failure**

- Showing an empty or partial vault as if nothing were wrong.
- Describing it as secure or audited because its own tests pass.

**Release rule:** test data only until the verification checklist passes. After that, V and informed family members may use it, labelled unaudited, with a second copy of their passwords elsewhere. Independent review comes before it is promoted to the public.

## Approaches

V chose a purpose-built format over reusing the KeePass format or a Bitwarden-compatible server. It allows item-level keys and later item-level sync, at the cost of more design to check and no existing phone apps.

Within that choice, the vault could be stored three ways:

| Storage | Strength | Cost | Decision |
| --- | --- | --- | --- |
| SQLite file, each record encrypted by Yaksha | Saves one item at a time; easy to read from Python; suits later sync | Record count, approximate sizes and edit patterns are visible | Chosen |
| SQLite encrypted as a whole (SQLCipher) | Hides the database structure | Extra native dependency; sync would still need item encryption | Not now |
| One encrypted blob | Simplest to reason about | Rewrites everything on each save; poor fit for item sync | Rejected |

## Threats and limits

The design protects a vault file that has been stolen or altered. It cannot protect an unlocked vault on a computer that an attacker controls.

| Threat | ATT&CK | Design response | What remains |
| --- | --- | --- | --- |
| Vault file stolen and guessed offline | T1555.005, T1110.002 | Argon2id, 12-character minimum, common passwords rejected | A weak master password can still be guessed |
| Records edited, swapped, added or removed | T1565.001 | Authenticated records and an authenticated list of all records | An attacker can still destroy the file |
| Whole file replaced with an older copy | T1565.001 | Warning when the file is older than this device last saw | No warning on a new device, or if the local record is also altered |
| Secrets left in logs, temporary files or crash dumps | T1552.001 | No secret logging; temporary storage in memory; crash dumps disabled where possible | The operating system may still write memory to swap or hibernation |
| Malware while unlocked | T1056.001, T1115 | Secrets decrypted only when needed; keys wiped on lock | Keylogging and memory reading still work |
| Compromised dependency or build | T1195 | Pinned versions, few dependencies, vulnerability scanning | Risk is reduced, not removed |

**Visible without a password:** that the file is a Yaksha vault, the number of records and revisions, record states, rounded sizes, and the password-hashing settings.

## Keys and algorithms

A random vault key protects everything. The master password and the recovery key each unlock their own wrapped copy of it.

```text
master password --Argon2id--> password secret --HKDF--> password wrap key --+
                                                                            |
recovery key (random) -------------------------HKDF--> recovery wrap key ---+
                                                                            |
                                                                  unwraps   v
                                                               vault key (random)
                                                                 |            |
                                                               HKDF         HKDF
                                                                 v            v
                                                        item wrap key    manifest key
                                                                 |            |
                                                         unwraps v            v
                                                        record keys      detects added,
                                                        (random)         removed or
                                                                 |       swapped records
                                                                 v
                                                        summary + secret
```

| Purpose | Choice |
| --- | --- |
| Password hashing | Argon2id version 0x13, 16-byte salt, 32-byte output |
| Key derivation | HKDF-SHA-256, 32-byte output |
| Encryption | XChaCha20-Poly1305, random 24-byte nonce for every encryption |
| Manifest | HMAC-SHA-256 |
| Randomness | Operating system generator; stop if it fails |

**Password settings.** New vaults start at 256 MiB, 3 passes and 4 lanes, then passes increase until unlocking takes about one second. The app never creates or opens a vault below 64 MiB, 3 passes and 4 lanes, which is the [second recommended option in RFC 9106](https://www.rfc-editor.org/rfc/rfc9106). It refuses more than 1 GiB, 16 passes or 8 lanes, so a hostile file cannot exhaust memory.

**Password text.** Convert to Unicode NFC, then UTF-8. Do not trim spaces or shorten it. Require at least 12 characters, allow up to 1,024 bytes, and reject entries on a bundled list of common passwords.

**HKDF inputs.** The salt is always the 16-byte vault ID. The info value is one of these ASCII strings:

| Output | Input key | Info |
| --- | --- | --- |
| Password wrap key | Password secret | `yaksha/v1/password-wrap` |
| Password check value | Password secret | `yaksha/v1/password-check` |
| Recovery wrap key | Recovery key | `yaksha/v1/recovery-wrap` |
| Recovery check value | Recovery key | `yaksha/v1/recovery-check` |
| Item wrap key | Vault key | `yaksha/v1/item-wrap` |
| Manifest key | Vault key | `yaksha/v1/manifest` |

The check value is stored and compared in constant time before unwrapping. It ties each slot to one key, because this cipher alone does not guarantee that a ciphertext opens under only one key.

**Recovery key.** Generate 32 random bytes. Append the first 3 bytes of SHA-256 over `yaksha/v1/recovery-checksum` followed by the key. Encode the 35 bytes in Crockford Base32, most significant bit first, giving 56 characters shown as 14 groups of 4. The checksum catches typing mistakes only.

## File format, version 1

A vault is one SQLite file ending in `.yaksha`. SQLite’s `application_id` is `0x594B5348` and `user_version` is `1`. All integers inside encoded byte strings are unsigned and little-endian. IDs are 16 random bytes.

### Tables

| Table | Columns, in encoding order |
| --- | --- |
| `meta` (one row) | `format_version` u16, `vault_id` 16 bytes, `generation` u64, `manifest_tag` 32 bytes |
| `slots` (two rows) | `slot_type` u8, `memory_kib` u32, `passes` u32, `lanes` u32, `salt` 16 bytes, `check_value` 32 bytes, `nonce` 24 bytes, `wrapped_vault_key` 48 bytes |
| `records` | `item_id` 16 bytes, `revision` u64, `kind` u8, `state` u8, `key_nonce`, `wrapped_key`, `summary_nonce`, `summary_ct`, `secret_nonce`, `secret_ct` |

- `slot_type`: 1 is password, 2 is recovery. Recovery slots set all Argon2 settings and the salt to zero.
- `kind`: 1 is an item, 2 is the organiser.
- `state`: 0 is live, 1 is in Trash, 2 is permanently deleted.
- The primary key of `records` is `item_id` plus `revision`. Revisions start at 1, increase by 1 and are never reused. The highest revision is the current one.
- Empty fields are zero-length blobs, not NULL. In the manifest each one still has its length, which is 0.
- The table definitions must match `TABLES` in `crates/yaksha-vault/src/store.rs` exactly, so a file cannot bring its own triggers, views or indexes.
- SQLite integers are signed, so any `revision` or `generation` above 2^63 - 1 is invalid.

### Records

Each revision gets a new random record key, which encrypts exactly two things:

- **Summary:** title, username, URLs, item type and timestamps. Decrypted on unlock for listing and search.
- **Secret:** passwords, API keys, notes and custom fields. Decrypted only when the user opens or copies them.

Folders, tags and favourites live in a single organiser record, so moving an item never re-encrypts it. Its secret part is an empty JSON object.

A permanently deleted record keeps only `item_id`, `revision`, `kind` and `state`; the other six fields are empty. Its earlier revisions are removed.

### Plaintext encoding

Summary and secret are UTF-8 JSON objects with a `schema` number. Before encryption, each becomes: length of JSON as u32, the JSON bytes, then zero bytes up to the next multiple of 256. The JSON may not exceed 1 MiB, and larger stored fields are refused before decryption. When reading, reject a bad length, non-zero padding or invalid JSON. Unknown JSON fields are kept when an item is saved.

### JSON fields

Every listed field is always present. A repeated name is an error. Times are UTC Unix seconds. IDs are 32 lowercase hexadecimal digits.

| Object | Fields |
| --- | --- |
| Item summary | `schema` (1), `title`, `username`, `urls` (list), `type` (`login`, `note`, `api_key` or `custom`), `created`, `modified`, `trashed` (time, or null when not in Trash) |
| Item secret | `schema` (1), `fields` (list of `name`, `value`, `concealed`), `notes` |
| Organiser summary | `schema` (1), `folders` (list of `id`, `name`, `parent` or null), `placement` (item ID to folder ID), `tags` (item ID to list), `favourites` (list of item IDs), `history_limit` (10, 25, 50, 100, or null for unlimited) |
| Organiser secret | None, not even `schema`: the JSON is `{}` |

The organiser is one object, so the 1 MiB limit applies to all folders, tags and favourites together. Filing an item in a folder takes about 70 bytes, which allows roughly 10,000 filed items with few tags. A larger vault needs a new organiser layout in a later format version.

### Associated data

Every encryption is bound to its place in the vault. `L(x)` means one length byte followed by the ASCII text `x`; `||` joins bytes.

```text
slot        = L("ykv1/slot") || format_version || vault_id || slot_type
              || memory_kib || passes || lanes || salt

record_id   = format_version || vault_id || item_id || revision || kind || state
record key  = L("ykv1/record-key") || record_id
summary     = L("ykv1/summary")    || record_id
secret      = L("ykv1/secret")     || record_id
```

### Manifest

The manifest covers both slots and every revision. It is the HMAC-SHA-256, under the manifest key, of:

```text
L("ykv1/manifest") || format_version || vault_id || generation
|| slot_count (u8)    || SHA-256(each encoded slot, by slot_type)
|| record_count (u64) || for each record, by item_id then revision:
                         item_id || revision || SHA-256(encoded record)
```

An encoded row is its columns in the order listed above. Integers use their listed width. Every byte field, including fixed-length ones, is preceded by its length as u32. IDs sort as raw bytes. `generation` starts at 1 and increases by 1 with each committed change.

## Operations

Every change is one database transaction that also updates the manifest. Either all of it is saved or none of it is.

### Create

1. Generate the vault ID, vault key and recovery key.
2. Show the recovery key and require the user to enter it in full, or scan their saved copy. Never copy it to the clipboard automatically.
3. Write the file under a temporary name, reopen it with both the password and the recovery key, then rename it into place. Never overwrite an existing file.

### Open

1. Take the exclusive lock and change no vault data until step 3 passes. Check the file’s ID, version, table structure, field lengths and password settings. Limit the work SQLite may do by the size of the file, because a hostile file can list the same pages almost endlessly.
2. Derive the password secret and compare the check value. On a mismatch, say: “Wrong master password, or the vault’s password slot is damaged.”
3. Unwrap the vault key and verify the manifest before decrypting any record.
4. Decrypt summaries into memory for search.
5. Compare the generation with the highest one this device has seen. If the file is older, warn and ask before continuing.

### Save, history and deletion

- Saving adds a revision with a new record key and new nonces. Older revisions stay as history.
- Keep 50 revisions per item by default, configurable as 10, 25, 50, 100 or unlimited.
- Deleting moves an item to Trash. After 30 days by default, the app suggests removing it but never does so by itself, so a wrong computer clock cannot destroy anything. Permanent deletion needs confirmation and the master password. Only an item in Trash can be permanently deleted. Older organiser revisions are removed with it, because they may hold its folder and tags.
- Lowering the history limit removes older revisions of every item at once, so the app must ask first.
- Permanent deletion cannot reach older copies of the file, and storage hardware may keep old data. The app says so.

### Change the password or recovery key

A routine password change replaces only the password slot. That is not enough after a suspected leak: someone with an old file and its old password already has the vault key.

| Action | What changes |
| --- | --- |
| Routine password change | New salt and password slot |
| “My password or recovery key may be exposed” | New vault key, both slots rebuilt, all record keys rewrapped, new recovery key |
| Open with the recovery key | New master password required, then the full exposed-key process |

The app asks “Could someone else know your current password?” on every password change. “Yes” or “Not sure” runs the full process. The new recovery key must be confirmed before anything is committed. The full process refuses the vault’s current password as the new one. Items already visible to an attacker stay exposed, so those passwords must be changed on their websites.

### Lock

Locking clears the vault key, derived keys, summaries and open secrets, and closes the file. This is best effort: the operating system or libraries may hold copies. The library exposes a lock command; the desktop design will decide when to call it.

### Copy and restore

An encrypted copy is made with SQLite’s backup function, then reopened and verified. Restore always creates a separate file, verifies it and shows its date and item count. It never replaces a healthy vault automatically. It accepts the password or the recovery key. Creating, copying and restoring refuse a name that has a leftover SQLite journal beside it, because SQLite would play that journal into the new vault. A copy uses the same password and recovery key as the vault at that moment.

### Failures

| Situation | Behaviour |
| --- | --- |
| Manifest or record check fails | Say the vault is damaged or modified; never repair or write automatically |
| User chooses salvage | Read-only view of records that still verify individually, with a count of those that do not; warn that some may be missing or out of date. Salvage also accepts the recovery key, in case the password slot is the damaged part |
| Disk full or crash while saving | Previous saved state remains; report that the change was not saved |
| Newer format version | Refuse to open; ask for an app update |
| Second app instance | Refuse write access while the first holds the lock |
| Format upgrade | Make and verify a copy first, then upgrade a new file |

SQLite runs with the rollback journal, `synchronous=EXTRA`, `secure_delete=ON`, `temp_store=MEMORY` and an exclusive lock. `fullfsync=ON` makes macOS really write to the disk.

## Verification checklist for V

The first piece is finished only when every item passes and its evidence is saved in the repository. Use invented secrets throughout.

### Algorithms and format

- [ ] Run the [Wycheproof](https://github.com/C2SP/wycheproof) vectors for XChaCha20-Poly1305, HKDF and HMAC, plus the RFC 9106 Argon2id vector. Pass: no unexpected results.
- [ ] Write a Python decryptor from this document without reading the Rust code. Pass: it verifies the manifest and recovers every item in three sample vaults.
- [ ] Open the same vaults with the recovery key from Python. Pass: results match.
- [ ] Create 100,000 records and compare all nonces. Pass: no repeats. This catches a broken generator, not every weakness.

For Python, use `argon2-cffi` for Argon2id, `PyNaCl` for XChaCha20-Poly1305 and the standard library for HMAC. PyNaCl’s own Argon2id cannot be used because it supports one lane only.

### Tampering

- [ ] Change one byte in every stored field, one at a time. Pass: each change is rejected.
- [ ] Swap records, swap summary with secret, and move a record between vaults. Pass: all rejected.
- [ ] Delete a record, restore an old revision as current, and replace a slot with an older one. Pass: all rejected.
- [ ] Open an older copy of the whole file. Pass: a warning appears on the device that saw the newer one.
- [ ] Set extreme password-hashing values. Pass: refused before memory is allocated.
- [ ] Fuzz the file reader for 24 hours. Pass: no crash, hang or unbounded memory use.

### Data safety

- [ ] Kill the process at random during 1,000 saves. Pass: every reopened vault holds the last confirmed save or the complete new one.
- [ ] Fill the disk during a save and during a password change. Pass: the old state still opens.
- [ ] Restore a copy on another machine using only the file and recovery key. Pass: counts and contents match.
- [ ] After the exposed-password process, try the old password slot and old vault key on the new file. Pass: neither opens it.

### Forensics

- [ ] Plant unique marker values in titles, URLs, usernames, notes and passwords. Search the vault, journals, temporary folders and logs in UTF-8 and UTF-16. Pass: no hits.
- [ ] Dump process memory while unlocked. Record which markers appear. Unopened passwords should not.
- [ ] Dump memory after locking, 20 times, and search for markers and the test vault’s keys. Pass: no hits; any hit is investigated and documented.
- [ ] Check swap, hibernation files and crash dumps on each platform. Record what remains as a known limit.

Passing shows that the code matches this design and resists these tests. It does not prove that the design has no flaw.

## Decisions to check

V decided on a purpose-built format, self-directed checking, and an extension that always works with the desktop app. The choices below are proposals and can be changed before approval:

- **Visible record count and rounded sizes** are accepted in exchange for a simpler format that is easier to check.
- **Any failed integrity check blocks normal use.** Salvage is a separate, read-only choice.
- **“Not sure” on a password change** triggers the full key replacement and a new recovery key.
- **No separate backup password yet.** The original specification requires one; it belongs with scheduled backups.
- **Device rollback warnings are advisory**, because an offline device has no trusted outside record.

## Left to the builder

- Rust library interfaces, error types and code structure, provided the library never logs or returns keys.
- Exact dependency versions, after checking maintenance, licences and advisories. Starting candidates are the RustCrypto crates, `rusqlite` and `zeroize`.
- The JSON field names for login, secure note, API key and custom items, published with the sample vaults.
- Performance targets, set from measurements on a 10,000-item vault.

Any change to keys, encodings or associated data needs an update here first and a new format version once real vaults exist.

## Sources

- [RFC 9106: Argon2](https://www.rfc-editor.org/rfc/rfc9106)
- [Wycheproof test vectors: coverage](https://packagist.org/packages/c2sp/wycheproof)
