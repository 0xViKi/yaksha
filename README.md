<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/brand/logo/svg/logo-horizontal-on-dark.svg">
  <img src="assets/brand/logo/svg/logo-horizontal-on-light.svg" alt="Yaksha" width="320">
</picture>

# Yaksha

A password manager that works fully offline, lets you edit anywhere, and will sync through a server you host yourself.

**Status: the desktop app works for everyday use on one computer. Nothing has been independently audited. Use test data only.**

In the old stories, a yaksha guards hidden treasure and questions anyone who approaches.

## Start here

| Document | What it covers |
| --- | --- |
| [Roadmap](docs/ROADMAP.md) | What gets built, in order |
| [Vault design](docs/superpowers/specs/2027-01-01-local-vault-design.md) | Encryption, file format and verification checklist |
| [Vault build plan](docs/superpowers/plans/2027-01-01-local-vault.md) | The 11 tasks for the first piece |
| [Desktop app design](docs/superpowers/specs/2027-01-01-desktop-app-design.md) | Locking, recovery, backups and limits of the app |
| [Desktop app, round two](docs/superpowers/specs/2027-01-01-desktop-round-two-design.md) | The generator, setup and backup history. Its look is replaced by the next one |
| [Obsidian Nexus](docs/superpowers/specs/2027-01-02-obsidian-nexus-design.md) | The desktop app's look, side bar, dashboard, Security Centre and settings |
| [Browser extension design](docs/superpowers/specs/2027-01-02-browser-extension-design.md) | Filling logins and codes on websites, one-time codes and the tray. Built, waiting for [verification](docs/VERIFICATION.md) |
| [Decisions](docs/adr/) | Choices made so far and why |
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

The desktop app also needs [Node.js](https://nodejs.org) 22 or newer and the [system packages for Tauri](https://tauri.app/start/prerequisites/). In `apps/desktop`:

```text
npm ci
npm run tauri dev       # run it
npm run tauri build     # make an installer
npm run bridge          # only the small program for browsers, before `cargo` is used in src-tauri
npm run e2e             # drive a debug build as a user would, on Linux
```

The browser extension is in `apps/browser-extension`:

```text
npm ci
npm run build           # writes dist/chromium and dist/firefox
npm test                # which fields it finds on made-up pages, and how the bar fits
npm run e2e             # the real extension, bridge and app, on Linux, after a debug build of the app
```

To try it, turn on your browser in Yaksha's Settings, under Browsers. Then load the built folder:

- **Chrome, Edge, Brave, Vivaldi, Chromium:** open `chrome://extensions`, turn on Developer mode, press Load unpacked and choose `dist/chromium`.
- **Firefox:** open `about:debugging#/runtime/this-firefox`, press Load Temporary Add-on and choose `dist/firefox/manifest.json`. Firefox forgets it at every restart, until there is a signed version.

Pages that were open before need to be loaded again.

Every pull request also keeps unsigned test installers for Linux, Windows and macOS for 14 days, at the bottom of its CI run.

| Folder | What it holds |
| --- | --- |
| `crates/yaksha-crypto` | Keys, password hashing, encryption and the recovery key |
| `crates/yaksha-vault` | The vault file: items, history, Trash, password changes, copies and rescue |
| `crates/yaksha-history` | The backup history: linked snapshots of encrypted records |
| `crates/yaksha-app` | The rules of the desktop app, without a window |
| `crates/yaksha-browser` | Messages between browser and app, and which website an address belongs to |
| `crates/yaksha-bridge` | The small program that a browser starts to reach the app |
| `crates/yaksha-screen` | Notices that the computer sleeps or its screen locks |
| `apps/desktop` | The desktop app: a Tauri window and React screens |
| `apps/browser-extension` | The browser extension: icon, popup, and the bar that fills logins and codes |
| `crates/yaksha-samples` | Writes the sample vaults |
| `fuzz` | Feeds damaged and hostile files to the reader |
| `assets/brand` | The Aurora logo, icons and theme |

The `test-vectors` and `test-hooks` features expose keys for testing. Never enable them in an application.

## Licence

Code is under [Apache 2.0](LICENSE). The future server and admin console are planned under AGPL v3, and documentation under CC BY 4.0. The name and logo have not been cleared for trade marks.
