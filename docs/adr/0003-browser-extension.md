# 0003: Browser extension decisions

Date: 2 January 2027. Status: accepted where V is named. The rest are Claude's calls, which V can change. The [design](../superpowers/specs/2027-01-02-browser-extension-design.md) has the full list. It covers all four parts.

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
| The extension is plain TypeScript, CSS and DOM, without a framework | The same script runs in every website, so it has to be small and easy to check | One file for the page, one for the background, one for the popup |
| The bar is in the browser's top layer, in a closed shadow root, and its rules for itself are marked important | A website's own rules can't win against those | Something else in the top layer can still cover it, so each click is checked too |
| A website that keeps pushing the bar away gets no bar | The user could not trust what they see | After 20 times in ten seconds, until the page loads again |
| In Firefox, nothing is filled while another pop-up of the page overlaps the bar | Only Chromium can tell which of them is on top | Close the pop-up first. This is rare |
| The app hears only scheme, host and port of a page | It needs no more, and addresses can hold secrets | Logins can't depend on a folder |
| The script in a page never gets the browser's key, and a page without a password field gets only the username | That script is the part that a website could take over | Browsers that can, keep the key away from it. In older versions of Firefox that line is weaker |
| A typed login is offered for saving only after the form is gone, or the next page has no login form | A wrong password should not be saved | If a website shows its login form on every page, nothing is offered |
| The offer to save comes before filling another login | Somebody just made an account, and would lose its password | Closing the offer brings the other one back |
| Logins that were used since unlocking come first | It is what people expect | The app forgets the order when it locks, and never saves it |
| Related means the same registered name, by the public suffix list | `a.github.io` and `b.github.io` have different owners | The list is built in and gets old between versions. Endings that are not on it, and numbers, are never related |
| Only the app's window can add an address to a login | A taken-over browser could otherwise widen every login by itself | One more click, once for each address |
| An unencrypted page is never related | Anybody on the network could have made it | The address has to be added by hand |
| A look-alike is a name that looks the same, or is one letter away with five letters or more | Shorter names are often close by chance | A warning can be wrong, so it only informs. A name such as `example-login.com` gets no warning, and also no login |
| A new login is saved by the app before the page gets it | A password that only the page has is easily lost | If joining fails, the login stays in the vault |
| A new password is filled without another click in the page | The click was "Save and fill" in the app, which names the website | Only the tab that asked gets it, and only while it shows the same website |
| Chosen fields are kept in the vault, for one address, the newest 200 | They tell which websites somebody uses | Older versions of Yaksha keep them without using them. A hidden field is never filled, also if it was chosen |
| QR codes are read from a picture of the visible tab, cut to the code | Scripts can't read pictures from another server | The extension asks for host access, which covers no more than its script already does |
| The picture is read by the app, not the extension | The key never exists as text in the browser | The website itself has shown it there, of course |
| A picture is taken only beside words about codes, with a login for this website, and at most three times for each picture | Less is seen that way | In other languages than English it can miss a code. The key can then be pasted into the app |
