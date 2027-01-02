# 0003: Browser extension decisions

Date: 2 January 2027. Status: accepted where V is named. The rest are Claude's calls, which V can change. The [design](../superpowers/specs/2027-01-02-browser-extension-design.md) has the full list. This page grows with each of the four parts.

| Decision | Reason | Consequence |
| --- | --- | --- |
| Closing the window keeps Yaksha in the tray (**V**) | The browser needs the app | The vault stays open until its timer, sleep or screen lock. Yaksha says so the first time. Settings can lock the vault or end Yaksha instead |
| During setup, closing the window still ends Yaksha | A new recovery key must not wait unseen | Nothing is saved, as before |
| Without a tray, starting Yaksha again brings the window back | Some Linux desktops show no tray icons | A missing tray library does not stop Yaksha. Ctrl+Q ends it |
| One control shows the state and locks (**V**) | V's choice, after seven rounds of pictures | The guardian closes its eyes when you point at it. The word and the padlock stay, so nothing depends on colour |
| One-time codes are kept with the login (**V**) | Signing in should take one click | Whoever opens the vault has both, and the editor says so |
| The key is an `otpauth://` link in a concealed field | The vault format stays the same | A version of Yaksha without codes shows it as a hidden field |
| Codes that count uses, and Steam's, are refused | They would need a counter in the vault, or another alphabet | A message says so |
| Watching a code does not put off the automatic lock | A code on the screen is not somebody using the vault | The vault locks with the code still showing |
| Browsers reach the app through native messaging and a small program, the bridge | There is no network port that a website or another computer could try | Flatpak and Snap browsers can't use it yet. The Browsers page says so |
| The bridge decides and keeps nothing | There is less to get wrong in a program that the browser controls | Every rule is in `yaksha-app`, and is tested without a browser |
| On Linux and macOS the socket is in Yaksha's own folder. On Windows it is a pipe with a new random name at each start | Other users of the computer can't open it, or set up their own before Yaksha does | A very long path to the home folder does not fit in a socket's name |
| No browser is on until the user turns it on, and the socket opens only then | Who doesn't want the extension has nothing extra running | Brave and Vivaldi on Windows share Chrome's entry, so all three work while one of them is on |
| An allowed browser shows a random key. Yaksha keeps only its hash | Its settings are not encrypted | Removing the browser works at once, also while it is connected |
| After "Don't allow", no browser may ask for 30 seconds | A program could otherwise keep the question on the screen | A mistake costs half a minute |
| Only items of the type Login are offered | Notes and API keys don't say where their secrets may go | An address in another type of item has no effect |
| 20 different addresses a minute count only when a secret is asked for | Open tabs look for logins all the time | A taken-over browser can still learn for which addresses there are logins, with their titles and usernames |
| The extension's ID comes from a key whose private half was thrown away | The ID must be known before there is a store version, and only packages outside a store need the private half | A store may give another ID, which is then added |
