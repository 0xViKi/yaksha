# Security

Yaksha is unaudited and has no release. Use test data only.

- Until the verification checklist passes: invented data only.
- After it passes: V and informed family members may use it, with a second copy of their passwords elsewhere.
- Before it is promoted to the public: an independent cryptographic review and penetration test.

No password manager can protect an unlocked vault on a computer controlled by an attacker.

## Limits of the desktop app

- While the vault is open, a program running as the same user can read the screen, the clipboard and the app's memory.
- Some clipboard managers keep copied text even after Yaksha clears it.
- On Linux, unlocking and locking each give the page a new process, so what was typed or shown in the old one is gone. On Windows and macOS it can stay in the memory of the web view until that memory is used again. On every system that is also true for a password typed while the vault is open, for example to change it, until the vault locks.
- An open vault keeps its keys in memory, never the master password. Whoever can read the app's memory while the vault is open can read the vault.
- "Until the screen sleeps or locks" needs the system to say that the screen is off. On Linux with Nvidia's own driver and Wayland it may not say so. Then only sleep and the screen lock count.
- A login can also hold the key for its one-time codes. Anyone who opens that vault then has both. Keep those keys in another app if you want them apart.
- Closing the window keeps Yaksha running with the vault open, until the usual timer, sleep or screen lock. Settings can lock it or end Yaksha instead.
- Browsers can reach Yaksha only after you turn them on in Settings. A browser that you allowed gets the login for any address it names while the vault is open, so a taken-over browser can ask for many, one at a time. More than 20 different addresses in a minute end its permission.
- The browser keeps the key of its permission in its own profile. A program running as the same user can read it there, or talk to Yaksha in the same way as the browser.
- The extension can read and change every website, because a login form can be anywhere. Once it has filled a password, the password belongs to that page and everything that runs in it.
- A website can try to trick you into pressing Fill without seeing it. Yaksha checks that its bar is in view and uncovered before a click counts. That makes the trick hard, not impossible, and it could only ever get logins saved for that website.
- A login that you type is kept in the browser's memory for up to two minutes, so that Yaksha can offer to save it. It is never written to disk by Yaksha.
- While a page shows a QR code for one-time codes, the extension takes a picture of the visible tab, cuts out the code and sends it to the app. Nothing of it is saved unless you press Add.
- Warnings about look-alike addresses are a help, not a guarantee. What protects you is that Yaksha offers a login only for its own address.
- Login forms inside another website's frame are not filled.
- Linux has no way to keep a window out of screenshots.
- Backups open with the vault's own master password or recovery key at the time of the backup. Changing the password does not change older ones, unless you say that somebody may know it, or you used the recovery key. Then Yaksha locks the history again, and drives that are away when they return.
- Forgetting an item and locking backups again can't reach copies that were made outside Yaksha. A drive can keep traces of files that were replaced.
- Without a password, a history file shows how many records there are, their sizes and the times of the snapshots.
- The installers are not signed. Build them yourself, or take them only from this repository's own CI runs.

## Reporting a problem

The code is public, but there is no private reporting address yet. Until there is one, open an issue that only asks for a private contact, without describing the problem. Do not include real passwords, keys or vault files in a report.
