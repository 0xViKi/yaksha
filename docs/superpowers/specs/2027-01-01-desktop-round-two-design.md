# Yaksha desktop, round two: design

Date: 1 January 2027. Status: V approved the look, the layouts, the six ideas and the backup additions from the mockups. This document turns them into a build. Choices marked **Claude's call** are new here and can still be changed.

## What changes

Yaksha gets a new look, a faster way to reach passwords, a fuller generator, a setup that asks where things are kept, and backups with a history that can be checked. It stays offline. The vault file format does not change, so existing vaults and backups keep working.

**Not in this round:** sync, browser filling, auto-type, one-time codes, sharing, breach checks (they need the internet), and a phone layout.

**It would be a failure if** the new look made a secret easier to see by accident, the locked and unlocked states became hard to tell apart, or a backup said it was fine when it could not be restored.

## Look

| Part | Default | Other choices in Settings |
| --- | --- | --- |
| Accent colour | Violet | Cyan, lime, plasma, magenta, solar, ember, with NoAd's values |
| Panels | Notch: two cut corners | Neon, Frame |
| Buttons | Light edge: rounded, with a line of light that spreads | Soft, Capsule, Slant |
| Logo in the app | Outline in the accent, eyes in its opposite colour | Filled |
| Hover | The panel under the pointer ignites and its neighbours dim | Dimming off |
| Motion | Lively | Calm |
| Theme | Follow the system | Dark, light |

- The dark theme uses NoAd's dark tones. The light theme uses NoAd's light tones and its darker accent shades. The mockups show only dark, so the first pull request includes pictures of the light theme.
- Headings use Chakra Petch, everything else Inter, secrets JetBrains Mono. All are bundled.
- The app icon on the desktop and taskbar stays Aurora. It cannot follow the accent on every system.
- **Locked and unlocked** never depend on the accent. The unlocked label keeps its pink-to-ice gradient, a padlock and the word.
- Calm also applies when the system asks for less motion. Glows are drawn once and faded in, because animating them live is slow in Linux's web engine.
- Text contrast meets WCAG 2.2 AA in every accent, in both themes, also on dimmed panels. A test checks all combinations.

## Windows

- **Locked:** a small window without a frame, see-through around the glass box. It can be dragged and has its own close button. On unlock the window grows and the vault appears. On locking it shrinks back.
- **Unlocked:** still without the system's frame. The bar at the top holds minimise, maximise and close, and can be dragged.
- The vault window reopens at its last size. On Wayland, the desktop decides where a window appears.
- The box is tinted dark enough to read on any wallpaper. Blur behind it depends on the system.
- **If see-through windows don't work**, the corners around the box could turn black. Settings therefore has **Use a normal window**, which also applies when the user or system asks for solid panels. macOS needs a private Apple interface for see-through windows, which would only matter for its App Store (**Claude's call** to use it).

**The guardian:** its eyes follow the pointer, close while a hidden password is typed, and open on unlock. A ring of light runs out on locking and unlocking. In the last 30 seconds before an automatic lock, the colours drain and the eyes narrow. The countdown also appears as text.

## Vault

A narrow rail on the left leads to Home, All items, Favourites, folders, tags, Trash, Generator, Backups and Settings. The bar at the top has the state, the command bar, New and Lock.

| Layout | Opens on |
| --- | --- |
| **Hub** (default) | Favourites with copy buttons, recent items, vault health, backup state. All items switches between Tiles and Table |
| **Tiles** | Every item as a tile with its copy buttons. Details slide in |
| **Focus** | A slim list and one large item |
| **Table** | Sortable rows, copy buttons in the bar, a preview below |

- **Copy buttons** for username, password and website are on tiles, in lists and in the bar. Only the kinds an item has are shown. A burning line shows the time until the clipboard clears.
- **Command bar, Ctrl+K:** finds items and commands. Enter copies the password, Shift+Enter opens the item. It searches the same encrypted summaries as today, never secrets.
- **Keys:** Ctrl+B copies the username, Ctrl+C the password when no text is selected, Ctrl+U opens the website, Ctrl+Shift+U copies it, Ctrl+N makes an item, Ctrl+L locks, arrows move. A list of keys is in Settings.
- **Large type** shows a password big, with numbered characters. Like any shown secret, it hides after 30 seconds.
- **Recent items** are those used since unlocking, then the newest changes. Use is not written down, so nothing new is stored about habits (**Claude's call**).
- **Vault health** counts weak, reused and old passwords, and opens each list. Old means unchanged for a year. Rust compares the passwords in memory after unlocking, and the page receives only which items are affected.

## Generator

| Mode | Choices |
| --- | --- |
| Characters, 8 to 128 | a to z, A to Z, 0 to 9, symbols, brackets and marks, extended ASCII, Greek, currency, space, your own characters, characters never to use |
| Words, 4 to 20 | Up to 5 own words mixed in, separator, letter case, a number |
| Seed phrase, 12, 15, 18, 21 or 24 | Letter case |

- The amount is set by slider, minus and plus, arrow keys or typing. A number that is not possible is explained and replaced.
- Letter case is lower, UPPER, Title or mIxEd.
- At least one character comes from each chosen basic group: lower, upper, digits, symbols. The other groups only join the pool, because forcing all ten into a short password would make it more predictable.
- Invisible characters, such as the soft hyphen, are never used. Rare characters bring a warning that some websites refuse them.
- The strength counts only what is random. Own words and letter case add nothing to it.
- Seed phrases use the 2,048 English words of [BIP-39](https://github.com/bitcoin/bips/blob/master/bip-0039.mediawiki) (MIT licence), with a correct checksum. Another letter case is for use as a password only, and the app says so.
- Words start at 4, not 3 as in the mockup. Three random words are only about 39 bits.

## Setup

1. **Password:** vault name and master password, as today.
2. **Vault:** this computer, or a folder the user picks.
3. **Backups:** this computer's history is always on. The user adds one or more places, such as a USB drive. The app warns if every copy is on the vault's disk.
4. **Recovery key:** save as a file, print or write down, then type it back in full, as today. Saving next to the vault or into a backup place brings a warning, because that file opens the vault without the password.
5. **Ready:** shows where everything is.

Folders are picked in windows that Rust opens, so the page never sends a path. Nothing is saved until step 4 is complete. A vault in a folder that looks cloud-synced brings a warning, because two computers could change the file at once. Settings can move the vault later: the app copies it, checks the copy, switches to it, and only then asks about the old file.

## Backups

### What the user sees

- A **snapshot** is the vault at one moment. It has a time, a fingerprint, an optional note and a list of what changed. Names of changed items are shown only while the vault is open.
- **Snapshots are automatic:** one minute after the last change, and at least every 15 minutes while changes continue. Locking never waits for one.
- **Check all** proves that every snapshot is complete, unchanged and in order.
- **Bring back** returns one item to an older version, as its newest version. An item that is gone returns as a new item.
- **Restore the whole vault** always makes a new vault beside the current one.
- **Places:** the history is always in Yaksha's own folder, and every other place gets a complete copy of it. A place that was unplugged is marked as behind, and catches up by itself when it returns. The app reminds the user if a place is behind for 14 days (**Claude's call**).

### How it works

| Part | Purpose |
| --- | --- |
| One history file per vault, copied to each place | Snapshots store only records that changed, already encrypted by the vault |
| A chain of fingerprints | Each SHA-256 fingerprint covers the snapshot and the one before it, so damage and reordering show |
| A seal | A key made from the vault's key signs each fingerprint, so nobody can rewrite the history and recalculate it |
| Full copies | Separate, ordinary vault files, made weekly when something changed. Damage to the history file cannot reach them |
| Remembered fingerprint | The app remembers the newest fingerprint sent to each place, and warns if the place has gone back in time |

- **Kept:** the same schedule as today (all for 24 hours, then daily for 30 days, weekly for 12 weeks, monthly for 12 months). Snapshots made by the user stay. A removed snapshot leaves a stub of about 200 bytes, so that the chain can still be checked. Of the full copies, the newest four and the last of each month for a year stay.
- **Test restores:** once a week, for each connected place, the app rebuilds the newest snapshot in a temporary file, opens every record and compares the password and recovery locks with the vault's own. It then removes the file. A failure shows on Home.
- **Forget for good:** permanent deletion offers to remove the item from the history too. Every connected place is rewritten and resealed, and full copies that could hold it are replaced by a new one. Unplugged places are done when they return. Copies made outside Yaksha, and traces on the drive itself, are out of reach, and the app says so.
- **Password changes:** old snapshots open with the password they had. If the user says the old password may be known, the history is locked again with the new key in every connected place. A place that returns later gets the new file, so nobody has to type the old password. The same happens after recovery with the recovery key, because the old password is forgotten. Full copies can't be locked again, so a fresh one replaces them if the password may be known.
- **Existing backups** stay where they are, are listed as full copies, and thin out by their present rules. The present folder becomes a place beside Yaksha's own folder.
- **Two computers with one vault** each keep their own history file, so they cannot overwrite each other.
- **A file that is not as Yaksha left it:** an older one gets the missing snapshots, with a warning. A missing or damaged one is sent again, and the damaged file stays under another name. One with snapshots that this computer doesn't have is left alone until the user decides. If Yaksha's own file is older or damaged, it is repaired from a place.
- **Slow drives:** sending and looking at drives happen beside the app, so a drive that does not answer cannot delay locking.

### Limits

- Someone who already copied an old backup and knows its password can still open that copy. Re-locking cannot change it.
- Without the password, a history file shows how many records there are, their sizes and the snapshot times, as the vault file does now.
- Backups on the same computer do not help if its disk fails or ransomware strikes. That is why setup asks for a second place.

## Approaches for the history

| Approach | For | Against | Result |
| --- | --- | --- | --- |
| One SQLite history file per place, plus separate full copies | Saves whole or not at all, uses code the vault already trusts, easy to thin out | One file to damage, which the full copies cover | Chosen |
| One small file per change, like git | Damage stays small | Thousands of files, slow on USB drives, hard to thin out safely | Rejected |
| A real git repository | Known tools | V decided against it. Git cannot forget, and has no seal | Rejected |

## Parts

| Part | Change |
| --- | --- |
| `crates/yaksha-crypto` | Two more purposes for derived keys: history seal and snapshot note |
| `crates/yaksha-vault` | Hands out encrypted records and seals, rebuilds a vault from records. Keys stay inside it |
| `crates/yaksha-history` (new) | History file, chain, thinning, checking, sending, rewriting. No window and no `unsafe` |
| `crates/yaksha-app` | Places, schedule, health, generator, new settings. Old settings files still load |
| `apps/desktop` | Window, looks, layouts, command bar, setup |

The page gets no new access to keys, secrets or paths. The only new window permissions are dragging, minimising, maximising and closing.

## History file, version 1

A history is a SQLite file ending in `.yaksha-history`, with `application_id` `0x594B4853` and `user_version` `1`. It is opened with the same checks as a vault: exact table definitions, field lengths and size limits. `L(x)`, integers and encoded rows are as in the [vault design](2027-01-01-local-vault-design.md).

| Table | Columns |
| --- | --- |
| `meta` (one row) | `format_version` u16, `vault_id` 16 bytes, `history_id` 16 random bytes, `edition` u32 |
| `snapshots` | `sequence` u64, `parent` 32 bytes, `made` i64, `kind` u8, `generation` u64, `items` u32, `state_hash` 32 bytes, `manifest_tag` 32 bytes, `note_nonce`, `note_ct`, `thinned` u8, `seal` 32 bytes |
| `objects` | `hash` 32 bytes, `row`: an encoded slot or record |
| `spans` | `item_id`, `revision`, `hash`, `first`, `last`: the sequences in which that row was part of the vault. A row that is still part of it has 2^63 - 1 as `last`. Slots use an all-zero `item_id` and their type as `revision` |

```text
state_hash  = SHA-256(the bytes that the vault's manifest covers)
fingerprint = SHA-256(L("ykv1/snapshot") || format_version || vault_id || history_id
              || edition || sequence || parent || made || kind || generation || items
              || state_hash || manifest_tag || SHA-256(note_nonce || note_ct))
seal        = HMAC-SHA-256(history key, fingerprint)
```

- The first snapshot has an all-zero `parent`. Fingerprints are computed, never trusted from the file. The app shows the first 7 hex digits.
- The history key and note key come from the vault key by HKDF, with the purposes `yaksha/v1/history` and `yaksha/v1/history-note`. Notes use XChaCha20-Poly1305 with a random nonce, bound to `L("ykv1/note") || vault_id || history_id || sequence`.
- **Rebuilding** snapshot *n* takes every row whose span contains *n*, checks each row's hash, rebuilds the manifest and compares `state_hash` and `manifest_tag`. The result must then open as a normal vault.
- **Thinning** marks a snapshot as thinned and removes rows that no remaining snapshot needs.
- **Forgetting** removes every row of the item. Older folder and tag records that mention it are encrypted again without it, with a new record key, because a vault whose folders point to a missing item does not open.
- **Forgetting and re-locking** write a new file with `edition` + 1, check it and rename it into place. A place with a lower edition is replaced. A place with a higher one is left alone, with a warning.
- **Full re-locking** unwraps each record key with the old vault key and wraps it with the new one while both are in memory. Records themselves are not encrypted again.

## Testing

- **History:** random sequences of edits, deletions, thinning, forgetting and re-locking, where every remaining snapshot must rebuild the vault exactly as it was. Every single changed byte must be found or make no difference. A drive removed at any write must leave the old or the new state. Hostile files must not crash or use unlimited memory.
- **Forgetting:** the removed item's encrypted bytes must not be in any file of any connected place, and every older snapshot must still open.
- **Generator:** published BIP-39 examples, every group and limit, and even distribution.
- **Window:** the present 27 tests adapted, plus each layout by keyboard alone, the command bar, setup with places, and each look setting.
- **By a person:** see-through windows on V's Linux desktop, Windows and macOS, a real USB drive pulled out during a snapshot, and a screen reader. `docs/VERIFICATION.md` gets these rows.

## Order of work

Each step is a pull request that V merges, and the app works after every one.

1. **Look and vault:** colours, panels, buttons, logo, window, layouts, command bar, copy buttons, large type, health.
2. **Generator and setup:** all modes, vault place, recovery file warnings. Setup step 3 uses the present backups until step 3 is ready.
3. **Backups:** history, places, checks, forgetting, re-locking, test restores.

Use made-up passwords only until the phase 1 checks are complete. Like the vault, the history format has not been reviewed by an independent expert.
