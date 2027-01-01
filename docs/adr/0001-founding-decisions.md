# 0001: Founding decisions

Date: 1 January 2027. Status: accepted by V unless marked.

| Decision | Reason | Consequence |
| --- | --- | --- |
| Build a purpose-made vault format | Item-level keys and later item-level sync | More design to check, and no existing phone apps can open it |
| V directs the build and checks it through research and testing | V's choice | Independent review is still required before public promotion |
| The extension always works with the desktop app | One place holds the keys | The extension cannot work by itself |
| Build the local vault first | It is useful alone, and everything else depends on it | No sync or sharing at first |
| Name: Yaksha | V's choice | Needs trade mark, domain and package-name checks; treat the figure with respect |
| Encrypt each record inside SQLite, not the whole database (proposed by Claude) | Simpler to check from Python | Record count and rounded sizes are visible |

## Changes from the product specification

- Version 1.0 is split into five pieces.
- The first piece has no separate backup password. It comes with scheduled backups.
- Items in Trash are never removed automatically. Permanent deletion always needs the master password.
