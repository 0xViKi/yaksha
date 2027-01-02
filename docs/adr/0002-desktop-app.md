# 0002: Desktop app decisions

Date: 1 January 2027. Status: accepted where V is named. The rest are Claude's calls, which V can change.

| Decision | Reason | Consequence |
| --- | --- | --- |
| Backups have no password of their own (**V**) | One password fewer to lose | A backup opens with the master password or recovery key that the vault had at that time |
| Neon glass with the colours and hover effect of V's NoAd project (**V**) | V's choice, after four rounds of pictures | Seven accents, three panel shapes, four button shapes and a calm mode are settings. A test checks the contrast of every combination of accent and theme |
| While locked, the window is only the glass box (**V**) | V's choice | The window has no system frame and draws its own buttons. "Use a normal window" and solid panels bring the frame back. Without a compositor the corners of the box have a solid ground |
| Every vault layout stays: Hub, Tiles, Focus and Table (**V**) | People look for things in different ways | Each layout is tested with the keyboard alone |
| Setup asks where the vault and its backups go (**V**) | The user knows their drives | The choices are checked again just before the vault is written. Yaksha's own folders stay the default |
| The recovery key can be saved as an unencrypted file (**V**) | Not everybody has a printer | Yaksha asks again if the folder holds the vault or its backups, or looks synced. Only the user's account can read the file on Linux and macOS |
| Own words, letter case and own characters in the generator (**V**) | People remember their own words better | Own words and letter case count as no strength. The amount of random words can't go below three, which the page calls poor |
| Seed phrases follow BIP-39 | Wallets check them | Only 12, 15, 18, 21 or 24 words, and a warning for every letter case but lower |
| Every rule lives in `yaksha-app`, without a window | Locking and backups can be tested in milliseconds | The Tauri side only passes calls on |
| `apps/desktop/src-tauri` is its own Cargo workspace | The vault builds and is checked without a browser engine | Two lock files |
| The page never gets a key or a file path | A fault in the page should reach as little as possible | File pickers and copying are in Rust |
| Lock after 5 minutes and clear the clipboard after 10 seconds | From the approved pictures | Both are settings |
| No 10 minute delay before recovery | Without a server, anyone with the file and key could skip it | Differs from the product specification |
| Keep automatic backups for 24 hours, then daily for 30 days, weekly for 12 weeks and monthly for 12 months | Covers a mistake that is noticed late, with little space | Snapshots the user takes are never removed |
| Backups are a history with git's ideas, not a git repository (**V**) | Git cannot forget, has no seal and makes thousands of files | One SQLite file with linked, sealed snapshots, and a weekly full copy in case it is damaged |
| Yaksha's own folder always has the history, and places are copies of it | A snapshot never waits for a drive, and places can't drift apart | There is always one backup on the same disk, so the app keeps asking for another place |
| Old snapshots open with the password they had, unless it is forgotten or may be known (**V**) | Changing a password should not rewrite everything without a reason | After a leak or a recovery the whole history is locked again, in each place as soon as it is connected |
| Forgetting an item in all backups is a choice when deleting it, and it is off at first | Most people delete to tidy up, and a mistake should stay repairable | Without it, an item can come back from an older snapshot |
| Vault health is counted in pieces of at most 40 ms | 10,000 passwords take seconds to judge | The app answers in between. Results are kept only until the vault locks |
| "Until the screen sleeps or locks" replaces "Never" as the choice without a time limit (**V**) | The vault should stay open while its user is there | A dark screen locks only with this choice. With a time limit, the limit decides |
| Unlocking and locking end the page's process on Linux | Nothing else wipes a typed password from a web engine | The page loads again behind the opening animation, which got shorter. Tests that use the driver can't follow, so they only load the page again, and `memory.test.mjs` checks the rest from outside |
| The Rust side wipes all memory it gives back | Tauri and serde copy what the page sends, and don't wipe it | One more small dependency, from 1Password |
| On Linux, the web engine uses the system's memory functions, which wipe what is given back | The engine keeps its own store of memory and doesn't wipe it. A copy of the master password stayed there in about one of three runs under load | The app starts itself again once, as it does without a graphics chip. Resizing and changing pages take the same time. Programs that Yaksha opens don't get these settings |
| The generator for a browser is a window of its own (**V**) | It should not cover or change what the user does in the vault | It shows a password for 10 seconds after the last press or key, and can only save it. On Linux it is hidden instead of closed, because Tauri can't make a second private window twice |
| Without a graphics chip, WebKitGTK is told to draw plainly | It pretends to have one otherwise, which took about five times as much work | The app starts itself again once, because the choice is read from the environment. `WEBKIT_DISABLE_DMABUF_RENDERER` set by the user wins |
| The items used since unlocking are never saved | They would tell what somebody does with the vault | After unlocking, the list shows what changed last |
| Plain CSS and few packages | Less code from others next to secrets | The controls are our own |
