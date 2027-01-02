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

- [x] `crates/yaksha-app/src/generator.rs`: types of characters that can be combined (upper, lower,
      digits, symbols, signs, punctuation, quotes, dashes and slashes, maths, brackets, extended ASCII,
      Greek, currency, space), `look` (leave out look-alikes), `every` (each chosen type at least once,
      drawn evenly from all passwords that fit), length 4 to 128.
- [x] `src/vault/Generator.tsx`, `src/Amount.tsx`: the new page, and a section "Password generator" in
      Settings.
- [x] `src/locked/QuickGenerator.tsx`, `window.rs`, `wishes.rs`: the window of its own. Cleared after 10
      seconds, no copying, Save and fill through the existing `make_login`, the master password first
      when locked.
- [x] `engine.rs`: on Linux, the web engine uses the system's memory functions, which wipe what is given
      back. Proved by `memory.test.mjs`.
- [x] `e2e/quick.test.mjs`: the ten seconds, the locked start, a page without a login field, and that the
      clipboard is never touched.
