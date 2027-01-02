# Yaksha browser extension design

Date: 2 January 2027. Status: **approved by V on 2 January 2027.** V chose the look and behaviour in seven rounds of mockups, and a new look for the bar and the popup, in the app's theme Obsidian Nexus, in three more rounds later that day. Decisions marked **V** are V's. The rest are Claude's calls, which V can change.

## What it is for

Someone opens a login page, sees which account Yaksha has for it, and signs in with one click. The password comes from the desktop app each time. The browser keeps none.

**Included:** the bar on the page, the popup, filling logins and one-time codes, saving new and changed logins, finding or choosing fields, and the app's generator for websites. In the desktop app: one-time codes, a tray icon, the new lock control, and a Browsers page in Settings.

**Browsers (V):** Chrome, Edge, Firefox, Vivaldi, Brave and Chromium, installed as normal packages or downloads.

**Not included:** passkeys, import, phones, reader mode, a context menu, credit cards and addresses, stores and signed releases. Codes sent by text message or email, approvals on a phone and hardware keys can't be filled by any password manager that works offline.

**It would be a failure if** a login reached a site it was not saved for, a page could read a password before the user pressed Fill, or the extension kept working as if the vault were open after it locked.

## Approaches

| Approach | For | Against | Result |
| --- | --- | --- | --- |
| The extension asks the desktop app through the browser's native messaging | The vault stays in one program. No network port. The browser names the extension that is calling | Needs a small helper program and a file for each browser | Chosen |
| The app runs a local web server | No helper program | Any website and any program on the computer can try to reach it | Rejected |
| The extension opens the vault itself | Works without the app | The master password and every key would be inside the browser | Rejected |

For the bar on the page, a frame that belongs to the extension would be better separated from the website. The first design blurred the page behind the bar, which a frame can't do. The bar no longer does that, so a frame is possible again, but the checks are built and tested for a bar in the page. It is drawn in the page, in a closed shadow root, with the checks under [Clicks that a page tries to steal](#clicks-that-a-page-tries-to-steal).

## What the user sees

### The bar (V)

At the top middle of the page, 52 pixels high. The guardian's eyes are a slanted piece of their own, with a line of light in the gap. Beside them is the account, with a lit **Fill** key set into the same piece. Yaksha fills nothing before the user presses it, also when there is only one account.

| When | The bar shows |
| --- | --- |
| A login form, one account | The account and **Fill** |
| Several accounts | The likeliest one, how many there are, and a list that unfolds inside the bar. One click on an account fills it |
| A field for a one-time code | The code, the seconds left, an edge that burns down, and **Fill** |
| After filling | "Filled as Mara" and **Undo**, and **Copy code** if the login has one. It leaves after 4 seconds |
| A login was typed that Yaksha doesn't have | **Save**, or **Update** if only the password is new |
| The vault is locked | Closed eyes and **Unlock**. Only after a click into a login field, because Yaksha can't know before unlocking whether it has a login |
| The app is closed | Nothing. The toolbar icon and popup say so |

- **Size:** with a login or a code, the bar is small and shows only the name or the code, and Fill. When the user points at it or moves to it with the keyboard, it opens to the left and shows the username. Fill and the other buttons stay where they are. Messages, questions and a page that isn't encrypted always show everything, and so does a device without a pointer.
- **Keyboard:** Alt+Shift+Y moves to the bar. Down opens the list, arrows move, Enter fills, Esc closes. Closing it keeps it away from that page until a login field is clicked.
- **Order of accounts:** the one just used in this tab, then those used since unlocking, favourites, and the newest change. The early mockups said "Used last week". Yaksha doesn't record that, because it would tell what somebody does with the vault.
- **Two-page logins:** the page with the password offers the account chosen on the page before.
- Solid panels, calm motion and less transparency in the app's or system's settings apply here too.

### The popup (V)

One row, called Halo. Browsers draw popups as rectangles without see-through corners.

- **Lock control:** the guardian's eyes, the state, the vault's name and the time left. A ring around the eyes runs down until the vault locks. It locks at once. Unlocking opens the app's unlock box, because the master password is typed only there.
- **Heartbeat:** beats three times and then stays lit while the vault is open, a small flat pulse while locked, grey while the app is closed.
- **Find fields** looks at the page again, lights up what it found, and asks "Right?" or lets the user point at the fields.
- **Generator** opens the desktop app's generator, in a small window of its own. If the vault is locked, that window asks for the master password first.
- While the app is closed, the control starts it.

The popup never shows a password or a list of logins.

### The toolbar icon (V)

No background. Open: the desktop logo in the accent, with eyes in the opposite colour. Locked: grey body, with eyes and crown closed in the accent. App closed: all grey. A number shows how many logins fit the page.

### The look

Theme, accent, logo style and motion come from the app and change with it. The extension remembers the last look so that it starts in the right colours.

## In the desktop app

- **Lock control (V):** the eyes, state and time left replace both the "Vault unlocked" label and the Lock button. The padlock and the word stay, so the state never depends on colour or eyes alone.
- **Tray (V):** closing the window keeps Yaksha running. The vault then stays open until the usual timer, sleep or screen lock, because the browser needs it. The first time, a message says so. The tray menu has Open, Lock now and Quit (since the Obsidian Nexus tray icon also search, generator and settings). Settings has "Keep running when the window closes", on at first, and "Lock when the window closes", off at first. Some Linux desktops show no tray icons. Starting Yaksha again brings the window back there.
- **One-time codes:** a login can hold one code key. It is typed, pasted as an `otpauth://` link, or read from a QR code on a page. The item shows the code with its time left and a copy button. Keeping passwords and codes together means that one opened vault gives both, and the editor says so.
- **Browsers page:** the browsers found on this computer, a switch for each, the connected ones with a way to remove them, and the sites filled since unlocking. That list is never saved.

## How it connects

```text
 website ◄─ content script ◄─► background ◄─ native messaging ─► yaksha-bridge ◄─ local socket ─► app
   page        bar, fields      one port                          passes messages on              vault, rules
```

| Part | Does |
| --- | --- |
| `apps/browser-extension` | TypeScript and plain CSS, Manifest V3, one code base with a build for Chromium and one for Firefox |
| `crates/yaksha-bridge` | A small program that the browser starts. It passes messages between the browser and the app and starts the app when asked. It decides nothing |
| `crates/yaksha-browser` | Message types, size limits, matching of addresses, and the browsers' settings files |
| `crates/yaksha-app` | The rules: which connection may do what, logins for a page, codes, saving |
| `apps/desktop/src-tauri` | The socket, tray and windows |

**Turning on a browser** writes a small file that tells it where the bridge is and that only Yaksha's extension may start it. On Windows it is also named in the user's registry, and Brave and Vivaldi share Chrome's entry. Turning the browser off removes it, unless another one that is on still needs it. An AppImage has no fixed place, so there the app copies the bridge to its own data folder.

**First connection:** the popup and the app show the same four-digit code, and the user allows it in the app. The extension gets a random 256-bit key and sends it with each new connection. The app keeps only its hash. The name of the browser comes from the extension, so the app words it as a claim.

**The socket** is in a folder that only the user's account can open. On Windows it is a pipe with the same limit. There is no network port.

**Messages** are JSON with a fixed list of types. Unknown types and fields are refused. The limit is 64 KB, and 2 MB for the picture of a QR code. TypeScript types are generated from the Rust ones, as in the desktop app.

| The extension may ask | The app answers |
| --- | --- |
| State and look | Locked or open, vault name, time left, colours |
| Logins for this address | Title, username and an ID for each. No passwords |
| One login or code for this address | Its username and password, or the code. The app compares the address again |
| Is this typed login known? Save it | Known, changed or new. Saving needs a click in the bar |
| Lock, start or unlock the app, open the generator | |
| Remember these fields for this site. Add this address or this code key to a login | Done, or why not. A new address is allowed in the app first |

It can't list or search the vault, and there is no message that returns more than one password.

**Lock timer:** filling, saving and codes count as use. Looking for logins does not, or an open tab could keep the vault open for ever.

## Which page gets a login

1. The address comes from the browser, never from the page.
2. Scheme, host and port must match an address saved in the login. `www.` makes no difference. An address saved without a scheme means `https`. Folders and parameters are ignored.
3. Unencrypted pages get a login only if its address was saved with `http://`, for example for a router. The bar then says "Not encrypted".
4. Only the page itself and frames of the same origin are filled. Login forms inside another site's frame are a known limit.
5. Fields must be visible, large enough and inside the window. Hidden fields are never filled.
6. The page must still have the same address when the answer arrives.
7. Yaksha never presses Sign in.

**A related address**, such as `accounts.example.com` for a login saved at `example.com`: the bar says so without filling, and "Use here too" asks in the app before adding the address. The public list of domain endings is built in, so that two customers of the same host don't count as related.

**A look-alike address**, with letters that look the same or one letter different from a saved one: the bar warns, names the real address, and offers no Fill.

## Clicks that a page tries to steal

In 2025 researchers showed that a website can make an extension's controls invisible and trick people into clicking them ([CERT VU#516608](https://kb.cert.org/vuls/id/516608)). Yaksha limits this in two ways.

- **Little to win:** only logins for that exact address can be filled there, so the trick helps only someone who already controls part of that site.
- **Checks before each click counts:** it came from a real mouse or key, the bar has been visible for half a second, it is in the browser's top layer, nothing covers it, and neither it nor the page around it is faded, filtered or moved. Chromium's own visibility check is used as well. If a check fails, nothing is filled and the bar moves back to the front.

These checks make the trick hard, not impossible.

## Filling and saving

- Values go in as if typed, so that the site's own scripts notice. **Undo** puts back what was there.
- **Changed password:** the item gets a new version, so the old password stays in its history.
- **Typed logins** wait in the extension's memory for at most two minutes, until the user saves or closes the bar. They are never written to disk. JavaScript can't reliably wipe memory, so traces can remain until the browser reuses it.
- **Generator:** the app opens it in a window of its own, with a **Save and fill** button and the name of the site. It saves the login first and then fills, so that a new password can't get lost. On Wayland an app can't always bring itself to the front, and then the system only marks it.
- **Chosen fields** are kept in the vault, for up to 200 sites, as the fields' names and places. Older versions of Yaksha keep this data without using it.

## One-time codes

TOTP (RFC 6238) with SHA-1, SHA-256 or SHA-512, 6 to 8 digits and periods of 15 to 120 seconds. The key is a concealed field named `one-time code` that holds the `otpauth://` link, so the vault format stays the same. Counter-based codes and Steam's own format are refused with a message.

With less than 3 seconds left, Fill waits for the next code. A wrong clock on the computer gives wrong codes, and the message for a refused key and the item's help text say so.

**QR codes:** if a page asks to set up an authenticator and shows something square, the extension takes a picture of only that part and the app reads it on the computer. **Add** in the bar saves it to the login, after the user has chosen which one.

If there is no field for the code, **Copy code** lets the app copy it. It is cleared like every copied secret.

## What can still go wrong

- The extension needs access to all websites, because login forms can be anywhere. Browsers show a broad warning for this.
- A taken-over browser or extension can claim any address and ask for its login while the vault is open. More than 20 different addresses in a minute close the connection, and the user must allow it again. The Browsers page shows what was filled.
- A program running as the same user can take the extension's key from the browser's profile. This is the same limit as in [SECURITY.md](../../../SECURITY.md).
- Once filled, a password belongs to the page and everything that runs in it.

## Installing and testing

Until the last phase there is no store version. Chromium browsers load the built folder once, under "Load unpacked". **Firefox forgets such an extension at every restart**, unless Mozilla signs it. Signing needs V's Mozilla account, so it waits. Flatpak and Snap browsers are separated from other programs. The Browsers page says when it finds one, and they are not supported yet.

V builds and tests offline. Each pull request gives the commands, and no installers are built for it.

- **Without a browser:** addresses against a long list of good and hostile examples, published TOTP examples, every message with wrong types, sizes and order, wrong keys, and fuzzing of messages, `otpauth://` links and addresses.
- **With a browser, in CI on Linux:** the real extension, bridge and app in Chromium, on test pages with plain, two-page, changing, framed and hostile forms. Among them are an invisible bar, a covered bar, faked clicks, a hidden password field, and a page that changes its address halfway. A shorter run in Firefox.
- **By a person:** Edge, Brave and Vivaldi, Windows and macOS, real websites with test accounts, and a screen reader. These join `docs/VERIFICATION.md`.

## Order of work

1. **The app gets ready:** one-time codes, tray and lock control.
2. **The connection:** bridge, messages, matching, allowing a browser, Browsers page.
3. **The extension:** icon, popup, bar, filling, codes and saving.
4. **The rest:** choosing fields, generator, QR codes, related and look-alike addresses.

Each is a pull request that works by itself and can be tested before the next.
