# Obsidian Nexus: the desktop app's redesign

Approved by V on 2 January 2027. It replaces the look and the vault layouts of
[round two](2027-01-01-desktop-round-two-design.md). Encryption, unlocking, automatic locking and
clipboard clearing stay exactly as they are.

## What changes, in short

Dark obsidian surfaces, a side bar that holds the vault explorer, a dashboard each person arranges, and
a Security Centre. The floating panels and painted backgrounds go.

## Look

- **Colours:** obsidian, graphite and slate surfaces, a main accent and a second one. Green, amber, red
  and blue are kept for meaning, always with an icon or a word.
- **Five accents:** Cyber Fusion (cyan and violet, the default), Neon Synth, Arctic, Matrix and Ember.
- **Theme:** Dark, Light, System, or Scheduled between two times. Light has its own colours.
- **Density:** Compact, Comfortable or Spacious.
- **Type:** Space Grotesk for titles, Inter for text, JetBrains Mono for secrets.
- **Kept:** the guardian logo, the eyes on the lock control, the see-through unlock box, and the Lively
  or Calm motion choice. The product name sits in one place in the code, `src/product.ts`.

## Hover and motion

Every movement answers something the person did, is over in about a quarter of a second, and is off in
Calm.

- **Navigation:** the lit mark glides to the chosen page, folder, setting or choice.
- **Cards:** two opposite corners light up, one in each accent colour.
- **Rows:** a bar of light grows at the edge, and the copy buttons slide in.
- **Buttons:** a line of light runs along the lower edge, and the icon answers.
- **Showing a password:** it resolves from left to right, digits and symbols in their own colours.
- **Password health:** a gauge of ticks. Pointing at weak, reused or old keeps only those ticks lit.
- **Command palette:** the typed letters light up in each result.
- **Customising the Dashboard:** the cards glide to their new places.

## Screens

| Screen | What it does |
| --- | --- |
| Unlock | Only the box, on the desktop. A wrong password is explained there |
| Dashboard | Password health, quick actions, used recently, favourites, activity and three new passwords: the strongest, one to remember and one to type. Each part can be moved, made wider or hidden, and reset |
| Vault | Split, List, Grid and Table views, with sorting, a filter and a divider that can be dragged |
| Item details | Every field with copy, show and large type, plus strength, age and older versions |
| Security Centre | Weak, reused and old passwords with the most urgent first, and the protection that is switched on |
| Settings | Twelve sections, one page each |

- **Side bar:** folds to icons; pointing at the Vault icon then opens the explorer beside it.
- **Command palette (Ctrl+K):** finds items, pages and actions, also when letters are missing.

## Vault explorer

One inset surface under Vault in the side bar. All items, Favourites and Recently used come first.
Folders are a tree, Collections are small labels, Categories are four tiles with their counts. Each part
folds on its own, and so does the whole explorer. A closed part shows how many entries it holds, and the
app remembers what was closed.

Collections are the tags the vault already has. Categories are its item kinds.

## Generator window for the browser

The extension's generator button opens a small window of its own, in the style of the unlock box. The
main window stays as it is.

- **Save and fill:** the login is saved in the vault first and then filled in the page.
- **Cleared after 10 seconds:** a line runs out below the password. Each press or key starts the ten
  seconds again. After that the window holds nothing, and one button makes a new password.
- **Never on the clipboard:** there is no copy button, and the text can't be selected.
- **Choices:** password or passphrase, length, and four character types. The full generator stays in
  the app.
- **When the vault is locked,** the same window asks for the master password first.
- **On a page without a login field,** the button reads Save in the vault.

## Tray icon

Approved by V on 2 January 2027, with the guardian logo instead of an abstract shield.

| State | Icon |
| --- | --- |
| Locked | Grey face, crown folded down, eyes shut |
| Unlocked | Crown spread wide, emerald eyes and jewel |
| Something waits | An amber dot on either of them: a browser asks something, or the backups need a look |
| Alert | Crimson exclamation mark: the vault file was replaced with an older one |

- **Sizes:** drawn by hand for 16, 20 and 24 pixels, without the water. Windows gets the size it asks for.
- **Ground:** none on Windows, with other colours for a light taskbar. Linux panels don't say whether they
  are light or dark, so the icon has an obsidian tile there. macOS colours the shape itself.
- **Menu:** the state in words, Open Yaksha, Lock or Unlock Vault, Quick Search, Password Generator, Settings
  and Exit. A page chosen while the vault is locked opens after it is unlocked. The first line names no
  website and no login.
- **The system draws the menu,** not Yaksha: on Linux a tray icon can have no other one.

## What the app cannot do yet

The interface says so plainly wherever one of these would appear: quick unlock with a PIN, fingerprint
or face; checking for leaked passwords; a log of failed unlock attempts; sync and a list of other
devices; own item types for cards, identities and Wi-Fi.

## What is stored

Layout choices are kept in the app's settings file, outside the vault and not encrypted. They hold no
item, folder or tag names and no secrets. The view chosen for folders, for example, counts for all
folders.

## Speed

Measured in the real app on a computer without a graphics chip, the slowest case. The pull requests
have to stay near these numbers.

| What | Before | Obsidian Nexus |
| --- | --- | --- |
| Frames drawn in 1.2 seconds of resizing | 140 | 134 to 138 |
| Processor time for ten changes of page | 1.2 to 1.5 s | 1.1 to 1.3 s |

So: no shadow on panels inside the window, no container queries around the vault, no movement of large
surfaces, and page titles that do not slide in.

## Left out

There is no free colour picker, as the brief asks. Hub, Tiles and Focus, the backgrounds, the Glass
slider and the choices for panel and button shapes go. The browser extension gets the same theme in a
pull request of its own.
