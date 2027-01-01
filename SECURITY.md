# Security

Yaksha is unaudited and has no release. Use test data only.

- Until the verification checklist passes: invented data only.
- After it passes: V and informed family members may use it, with a second copy of their passwords elsewhere.
- Before it is promoted to the public: an independent cryptographic review and penetration test.

No password manager can protect an unlocked vault on a computer controlled by an attacker.

## Limits of the desktop app

- While the vault is open, a program running as the same user can read the screen, the clipboard and the app's memory.
- Some clipboard managers keep copied text even after Yaksha clears it.
- Typed passwords and shown secrets can stay in the memory of the web view after locking, until it reuses that memory.
- Linux has no way to keep a window out of screenshots.
- Automatic backups open with the vault's own master password or recovery key at the time of the backup. Changing the password does not change older backups.
- The installers are not signed. Build them yourself, or take them only from this repository's own CI runs.

## Reporting a problem

The code is public, but there is no private reporting address yet. Until there is one, open an issue that only asks for a private contact, without describing the problem. Do not include real passwords, keys or vault files in a report.
