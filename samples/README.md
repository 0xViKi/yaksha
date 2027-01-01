# Sample vaults

Three vaults for checking the file format with another program. All content is invented, and the
passwords are public, so never store anything in them.

| File | Contains |
| --- | --- |
| `basic.yaksha` | One item of each type, folders, tags, a favourite and a field from a "future" version |
| `history.yaksha` | An item with four revisions, one in Trash and one permanently deleted |
| `replaced.yaksha` | A vault whose password, recovery key and vault key were all replaced |

`expected.json` has each vault's password, recovery key and complete decrypted content. For
`replaced.yaksha` it also has the old password and old recovery key, which must not open it. The
password of `basic.yaksha` has an accent typed as a separate character, so it only works after
conversion to NFC.

The JSON inside the vaults is described in the
[vault design](../docs/superpowers/specs/2027-01-01-local-vault-design.md#json-fields). In
`expected.json`, `summary`, `secret` and `organiser` are those JSON objects unchanged. JSON objects
have no order, so compare them as values and not as text.

`small.yaksha-history` is a backup history with three snapshots of an empty vault, from which fuzzing
starts. Its format is in the
[round two design](../docs/superpowers/specs/2027-01-01-desktop-round-two-design.md#history-file-version-1).

Opening a vault locks it, so work on a copy. To write new samples into an empty folder:

```text
cargo run --release -p yaksha-samples -- FOLDER
```

Keys and IDs are random, so new samples always differ from these.
