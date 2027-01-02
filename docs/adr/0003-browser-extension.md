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
