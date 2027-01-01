# 0002: Desktop app decisions

Date: 1 January 2027. Status: accepted where V is named. The rest are Claude's calls, which V can change.

| Decision | Reason | Consequence |
| --- | --- | --- |
| Backups have no password of their own (**V**) | One password fewer to lose | A backup opens with the master password or recovery key that the vault had at that time |
| Aurora neon glass look (**V**) | V's choice | Solid panels are a setting, and the lock screen is always dark |
| Every rule lives in `yaksha-app`, without a window | Locking and backups can be tested in milliseconds | The Tauri side only passes calls on |
| `apps/desktop/src-tauri` is its own Cargo workspace | The vault builds and is checked without a browser engine | Two lock files |
| The page never gets a key or a file path | A fault in the page should reach as little as possible | File pickers and copying are in Rust |
| Lock after 5 minutes and clear the clipboard after 10 seconds | From the approved pictures | Both are settings |
| No 10 minute delay before recovery | Without a server, anyone with the file and key could skip it | Differs from the product specification |
| Keep automatic backups for 24 hours, then daily for 30 days, weekly for 12 weeks and monthly for 12 months | Covers a mistake that is noticed late, with little space | Backups the user makes are never removed |
| Plain CSS and few packages | Less code from others next to secrets | The controls are our own |
