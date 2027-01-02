# Obsidian Nexus build plan

From the [design](../specs/2027-01-02-obsidian-nexus-design.md). Two pull requests. The first holds
every page at once, because the old and the new look share one style sheet and can't live side by side.

**Rules for both:** no change to cryptography, unlocking, locking or clipboard clearing. Nothing from
the vault goes into the settings file. The page never sends a path and never gets a key. No secret is
shown before the person asks.

## Part 1: the interface

- [x] `crates/yaksha-app/src/settings.rs`: theme with a schedule, five accents (old names still load),
      density, side bar, view per kind of place, folded explorer parts, list width, dashboard parts.
      Proved by `tests/session.rs`.
- [x] `src/theme.css`, `src/styles.css`: the colours and one style sheet in layers `base, parts, modes`.
      Proved by `contrast.test.ts` for every accent, dark and light.
- [x] `src/frame.tsx`, `src/vault/Bar.tsx`, `Sidebar.tsx`, `CommandBar.tsx`: title bar, side bar with the
      explorer, command palette.
- [x] `src/vault/Dashboard.tsx`, `Security.tsx`, `Items.tsx`, `Detail.tsx`, `Settings.tsx`: the pages.
- [x] `src/locked/Scene.tsx`: the unlock box in the new look, its window exactly as large as the box.
- [x] `e2e/look.test.mjs` rewritten, the other window tests follow the new names.

## Part 2: the generator and its window

- [ ] `crates/yaksha-app`: groups of characters that can be combined (upper, lower, digits, symbols,
      Latin, logograms, punctuation, quotes, slashes, mathematical, braces, Greek, currency, space),
      `look` (leave out look-alikes), `every` (each chosen group at least once), `never`, own
      characters, hexadecimal; length 4 to 128.
- [ ] `src/vault/Generator.tsx`: the new page, and a section "Password generator" in Settings.
- [ ] `src/locked/QuickGenerator.tsx` and its window: cleared after 10 seconds, no copying, Save and
      fill through the existing `make_login`, the master password first when locked.
- [ ] Window tests: the ten seconds, the locked start, a page without a login field, and that the
      clipboard is never touched.
