<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/brand/logo/svg/logo-horizontal-on-dark.svg">
  <img src="assets/brand/logo/svg/logo-horizontal-on-light.svg" alt="Yaksha" width="320">
</picture>

# Yaksha

A password manager that works fully offline, lets you edit anywhere, and will sync through a server you host yourself.

**Status: the encrypted vault library works, but there is no app yet. Nothing has been independently audited. Use test data only.**

In the old stories, a yaksha guards hidden treasure and questions anyone who approaches.

## Start here

| Document | What it covers |
| --- | --- |
| [Roadmap](docs/ROADMAP.md) | What gets built, in order |
| [Vault design](docs/superpowers/specs/2027-01-01-local-vault-design.md) | Encryption, file format and verification checklist |
| [Vault build plan](docs/superpowers/plans/2027-01-01-local-vault.md) | The 11 tasks for the first piece |
| [Decisions](docs/adr/0001-founding-decisions.md) | Choices made so far and why |
| [Product specification](docs/PRODUCT_SPEC.md) | The original long-term vision |
| [Verification](docs/VERIFICATION.md) | What must be checked before anyone stores a real password |
| [Sample vaults](samples/README.md) | Files for checking the format with another program |
| [Security](SECURITY.md) | Current limits and how to report a problem |

If these disagree, follow the vault design first, then the decisions, then the product specification.

## Build and test

Install [Rust](https://rustup.rs), then:

```text
cargo test --workspace --all-features --release
```

| Folder | What it holds |
| --- | --- |
| `crates/yaksha-crypto` | Keys, password hashing, encryption and the recovery key |
| `crates/yaksha-vault` | The vault file: items, history, Trash, password changes, copies and rescue |
| `crates/yaksha-samples` | Writes the sample vaults |
| `fuzz` | Feeds damaged and hostile files to the reader |
| `assets/brand` | The Aurora logo, icons and theme |

The `test-vectors` and `test-hooks` features expose keys for testing. Never enable them in an application.

## Licence

Code is under [Apache 2.0](LICENSE). The future server and admin console are planned under AGPL v3, and documentation under CC BY 4.0. The name and logo have not been cleared for trade marks.
