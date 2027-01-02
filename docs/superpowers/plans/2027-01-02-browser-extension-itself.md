# The extension itself: plan

**Goal:** someone with Yaksha open signs in to a website with one click, in Chromium browsers and Firefox. This is pull request 3 of 4.

**Spec:** [browser extension design](../specs/2027-01-02-browser-extension-design.md), sections "What the user sees", "Which page gets a login", "Clicks that a page tries to steal", "Filling and saving".

## Constraints

- The page's address comes from the browser (`sender.url`), never from the page or the content script.
- Nothing is filled, and no password leaves the app, before a real click or key in the bar.
- Only the top page runs the script. It looks into frames of the same origin, and into no others.
- The content script never gets the key, and a page never sees what is in the bar: it is in a closed shadow root.
- Typed logins stay in the background's memory for at most two minutes.
- Plain TypeScript and CSS. Colours come from the desktop app's `theme.css`.

## Left for part 4

Choosing fields by hand, the generator button, QR codes, related and look-alike addresses. Until then, "Find fields" only looks again and shows what it found.

## Review focus

1. A page makes the bar see-through, covers it, moves it or clicks it by script: nothing is filled.
2. The vault locks, or the app ends, while the bar shows: the bar goes, and a click that was under way fills nothing.
3. A hidden, tiny or off-screen password field is not filled, and a frame of another site is not touched.
4. A newsletter or search field does not bring up the bar.
5. The browser stops the background script, or the extension is updated: pages that are open don't break.

## Tasks

- [x] **1. App:** `Ask::Check`, `Ask::Save`, codes that are only shown, logins used since unlocking first, solid panels in the look, TypeScript types from Rust
- [x] **2. Background, icon and popup:** one native port, the key, a state for each tab, the badge, the strip
- [x] **3. Fields and filling:** `fields.ts`, `fill.ts`, tested on a list of forms
- [x] **4. The bar:** shards, list, code, save, locked, keyboard, the checks before a click counts
- [x] **5. Tests in real browsers,** with the real app and bridge: Chromium, a shorter run in Firefox, hostile pages
- [x] **6. Documents, pictures, CI, pull request**
