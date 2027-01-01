# Searching memory and disk for secrets

These steps show what an unlocked and a locked vault leave in memory. Everything is done on a
throwaway vault with random secrets. Never dump the memory of a program that holds real passwords.

`cargo test -p yaksha-vault --all-features --test crash` already searches the vault, its journal,
temporary folders and logs. The steps below are for memory, which that test cannot see.

## 1. Make the vault

```text
cargo build --release -p yaksha-vault --features test-hooks --example memory-lab
```

The program is `memory-lab` (`memory-lab.exe` on Windows) in `target/release/examples/`. In an
empty folder, run `memory-lab create`. It writes `lab/vault.yaksha`, and `lab/markers.txt` with the
secrets and keys to search for.

## 2. Hold it open

Run `memory-lab` again without `create`, and type the master password from `lab/markers.txt`. This
is a new process, so it has never seen the other secrets. It stops three times and shows its
process number:

| It says | What should be in memory |
| --- | --- |
| `UNLOCKED` | The title and the three keys. Neither item password, and no note. |
| `OPENED ONE PASSWORD` | The title, the keys, `opened-password` and `note`. Not `unopened-password`. |
| `LOCKED` | Nothing. |

The master password can also show up once at `UNLOCKED`, in the buffer that this small program reads
the keyboard with.

## 3. Search at each stop

| System | Command |
| --- | --- |
| Linux | `sudo python3 scripts/forensics/scan.py lab/markers.txt --pid NUMBER` |
| Windows | `procdump -ma NUMBER dump.dmp` ([Sysinternals](https://learn.microsoft.com/sysinternals/downloads/procdump)), then `python scan.py lab\markers.txt dump.dmp` |
| macOS | `sudo lldb -p NUMBER -o "process save-core --style full dump.core" -o detach -o quit`, then `python3 scan.py lab/markers.txt dump.core` |

On macOS, `lldb` may be refused. If so, sign the program for debugging or use a test machine.

Repeat the `LOCKED` search 20 times with new processes. Investigate and write down any hit. Delete
the dumps and `lab/` afterwards.

## 4. Swap, hibernation and crash dumps

Yaksha cannot stop the operating system from writing memory to these. Record what you find.

- Linux: `swapon --show`, and `coredumpctl list` if it exists. Search the swap device with `scan.py`.
- Windows: `pagefile.sys`, `swapfile.sys` and `hiberfil.sys` need an offline disk image. Crash dumps
  are in `%LOCALAPPDATA%\CrashDumps`.
- macOS: swap is in `/private/var/vm` and is encrypted. Crash reports are in
  `~/Library/Logs/DiagnosticReports`.

Record results in [docs/VERIFICATION.md](../../docs/VERIFICATION.md).
