//! Interrupted saves. The `child_*` tests only do something when this file starts them again as
//! a separate process.

mod common;

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use common::*;
use yaksha_vault::store::StoreError;
use yaksha_vault::{HistoryLimit, ItemId, Vault, VaultError};

fn child(test: &str, path: &Path, recovery: &str) -> Command {
    let mut command = Command::new(std::env::current_exe().unwrap());
    command
        .args(["--exact", test, "--nocapture", "--test-threads=1"])
        .env("YAKSHA_CHILD_VAULT", path)
        .env("YAKSHA_CHILD_RECOVERY", recovery)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    command
}

fn child_input() -> Option<(PathBuf, String)> {
    let path = std::env::var_os("YAKSHA_CHILD_VAULT")?;
    Some((path.into(), std::env::var("YAKSHA_CHILD_RECOVERY").unwrap()))
}

#[test]
fn child_saves_in_a_loop() {
    let Some((path, recovery)) = child_input() else { return };
    let mut vault = Vault::open_with_recovery_key_for_test(&path, &recovery).unwrap();
    let mut out = std::io::stdout();
    loop {
        let (id, revision, _) = vault.list()[0];
        let title = format!("generation {}", vault.generation() + 1);
        vault.update(id, revision, summary(&title), secret(&"x".repeat(5000))).unwrap();
        writeln!(out, "saved {}", vault.generation()).unwrap();
        out.flush().unwrap();
    }
}

/// The last generation the child confirmed, once it has been killed.
fn last_confirmed(mut child: Child, first_line: &str) -> u64 {
    let mut rest = String::new();
    child.stdout.as_mut().unwrap().read_to_string(&mut rest).unwrap();
    child.wait().unwrap();
    // A line cut off by the kill was not confirmed.
    let complete = rest.rsplit_once('\n').map_or("", |(lines, _)| lines);
    first_line
        .lines()
        .chain(complete.lines())
        .filter_map(|l| l.split_once("saved ")?.1.trim().parse().ok())
        .max()
        .unwrap()
}

#[test]
fn killed_saves_keep_the_last_confirmed_state() {
    const KILLS: u32 = 1000;
    const WORKERS: u32 = 4;
    let interrupted: u32 = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..WORKERS)
            .map(|w| scope.spawn(move || kill_repeatedly(w, KILLS / WORKERS)))
            .collect();
        workers.into_iter().map(|w| w.join().unwrap()).sum()
    });
    println!("{interrupted} of {KILLS} kills landed inside a save");
    assert!(interrupted > 0, "no kill interrupted a save, so this tested nothing");
}

/// A period that covers a few saves on this disk, in microseconds. Kills are spread over it.
fn kill_period(f: &Fixture) -> u64 {
    let mut vault = Vault::open_with_recovery_key_for_test(&f.path, &f.recovery).unwrap();
    let started = std::time::Instant::now();
    for _ in 0..10 {
        let (id, revision, _) = vault.list()[0];
        let title = format!("generation {}", vault.generation() + 1);
        vault.update(id, revision, summary(&title), secret(&"x".repeat(5000))).unwrap();
    }
    (started.elapsed().as_micros() as u64 * 3 / 10).clamp(2_000, 400_000)
}

fn kill_repeatedly(worker: u32, kills: u32) -> u32 {
    let f = fixture();
    let mut vault = open(&f.path);
    vault.set_history_limit(HistoryLimit::R10).unwrap();
    add(&mut vault, "start");
    vault.lock();
    let journal = f.folder.path().join("test.yaksha-journal");
    let period = kill_period(&f);

    let mut interrupted = 0;
    for kill in 0..kills {
        let mut process = child("child_saves_in_a_loop", &f.path, &f.recovery).spawn().unwrap();
        let mut first = String::new();
        {
            let mut out = BufReader::with_capacity(1, process.stdout.as_mut().unwrap());
            while !first.contains("saved ") {
                assert!(out.read_line(&mut first).unwrap() > 0, "the child stopped early");
            }
        }
        // Steps that do not follow the rhythm of the saves.
        let wait = u64::from(kill * 7919 + worker * 2503) % period;
        std::thread::sleep(Duration::from_micros(wait));
        process.kill().unwrap();
        let confirmed = last_confirmed(process, &first);

        // A journal that still has its header means a transaction was under way.
        let header = fs::read(&journal).unwrap_or_default();
        interrupted += u32::from(header.iter().take(8).any(|b| *b != 0));

        let vault = Vault::open_with_recovery_key_for_test(&f.path, &f.recovery)
            .unwrap_or_else(|e| panic!("kill {kill}: {e}"));
        let found = vault.generation();
        assert!(
            found == confirmed || found == confirmed + 1,
            "kill {kill}: confirmed {confirmed}, found {found}"
        );
        let (id, _, current) = vault.list()[0];
        assert_eq!(current.title, format!("generation {found}"));
        assert!(vault.reveal(id, None).unwrap() == secret(&"x".repeat(5000)));
    }
    interrupted
}

const MARKERS: [&str; 9] = [
    "MARKER-title-7f3a",
    "MARKER-username-7f3a",
    "MARKER-url-7f3a",
    "MARKER-fieldname-7f3a",
    "MARKER-fieldvalue-7f3a",
    "MARKER-notes-7f3a",
    "MARKER-tag-7f3a",
    "MARKER-folder-7f3a",
    "MARKER-password-7f3a",
];

/// Uses every feature with marked content, then waits so the parent can look at the open files.
#[test]
fn child_uses_markers() {
    let Some((path, _)) = child_input() else { return };
    let new = yaksha_vault::NewVault::prepare(MARKERS[8], KDF).unwrap();
    let recovery = new.recovery_display();
    let mut vault = new.confirm(&recovery, &path).unwrap();
    let mut s = summary(MARKERS[0]);
    s.username = MARKERS[1].into();
    s.urls = vec![MARKERS[2].into()];
    let mut x = secret(MARKERS[4]);
    x.fields[0].name = MARKERS[3].into();
    x.notes = MARKERS[5].into();
    let id = vault.add(s.clone(), x.clone()).unwrap();
    vault.update(id, 1, s.clone(), x.clone()).unwrap();

    let folder = yaksha_vault::FolderId::generate().unwrap();
    let mut organiser = vault.organiser().clone();
    organiser.folders.push(yaksha_vault::Folder {
        id: folder,
        name: MARKERS[7].into(),
        parent: None,
        extra: Default::default(),
    });
    organiser.placement.insert(id, folder);
    organiser.tags.insert(id, vec![MARKERS[6].into()]);
    vault.set_organiser(organiser).unwrap();
    vault.copy_to(&path.with_file_name("copy.yaksha")).unwrap();
    assert_eq!(vault.search(MARKERS[6]), [id]);

    // Everything a log could show.
    eprintln!("{id} {id:?} {:?}", vault.id());
    let mut clash = s.clone();
    clash.extra.insert("title".into(), MARKERS[0].into());
    let missing = path.with_file_name("no-such-folder").join("x.yaksha");
    for error in [
        vault.update(id, 1, s, x.clone()).unwrap_err(),
        vault.add(clash, x).unwrap_err(),
        vault.delete_permanently(id, MARKERS[8]).unwrap_err(),
        try_open(&path, MARKERS[8]).err().unwrap(),
        vault.copy_to(&missing).unwrap_err(),
    ] {
        eprintln!("{error} {error:?}");
    }
    vault.trash(id).unwrap();

    println!("waiting");
    std::io::stdout().flush().unwrap();
    std::io::stdin().read_exact(&mut [0]).unwrap();
    vault.lock();
}

fn leaks(bytes: &[u8]) -> Vec<&'static str> {
    let contains = |needle: &[u8]| bytes.windows(needle.len()).any(|w| w == needle);
    MARKERS
        .into_iter()
        .filter(|marker| {
            let utf16: Vec<u8> = marker.encode_utf16().flat_map(u16::to_le_bytes).collect();
            contains(marker.as_bytes()) || contains(&utf16)
        })
        .collect()
}

fn scan(folder: &Path) -> usize {
    let mut files = 0;
    for entry in fs::read_dir(folder).unwrap().map(Result::unwrap) {
        if entry.file_type().unwrap().is_dir() {
            files += scan(&entry.path());
            continue;
        }
        files += 1;
        let found = leaks(&fs::read(entry.path()).unwrap());
        assert!(found.is_empty(), "{:?} contains {found:?}", entry.file_name());
    }
    files
}

#[test]
fn nothing_leaks_to_disk_or_logs() {
    // The scanner itself must work.
    let utf16: Vec<u8> =
        "..MARKER-notes-7f3a..".encode_utf16().flat_map(u16::to_le_bytes).collect();
    assert_eq!(leaks(&utf16), ["MARKER-notes-7f3a"]);
    assert_eq!(leaks(b"..MARKER-tag-7f3a.."), ["MARKER-tag-7f3a"]);

    let root = tempfile::tempdir().unwrap();
    let folder = |name: &str| {
        let path = root.path().join(name);
        fs::create_dir(&path).unwrap();
        path
    };
    let (vaults, temporary, working) = (folder("vaults"), folder("tmp"), folder("cwd"));
    let mut command = child("child_uses_markers", &vaults.join("v.yaksha"), "");
    for name in ["TMPDIR", "TEMP", "TMP", "SQLITE_TMPDIR"] {
        command.env(name, &temporary);
    }
    let mut process = command.current_dir(&working).spawn().unwrap();

    let mut log = String::new();
    {
        let mut out = BufReader::with_capacity(1, process.stdout.as_mut().unwrap());
        while !log.contains("waiting") {
            if out.read_line(&mut log).unwrap() == 0 {
                let output = process.wait_with_output().unwrap();
                panic!("{log}{}", String::from_utf8_lossy(&output.stderr));
            }
        }
    }
    // While open: the vault, its copy and its journal.
    assert!(scan(root.path()) >= 2);
    process.stdin.as_mut().unwrap().write_all(b"x").unwrap();
    let output = process.wait_with_output().unwrap();
    assert!(output.status.success());
    assert_eq!(scan(root.path()), 2, "only the vault and its copy remain");

    let log = [log.as_bytes(), &output.stdout, &output.stderr].concat();
    assert!(String::from_utf8_lossy(&log).contains("DamagedOrModified") || log.len() > 200);
    assert!(leaks(&log).is_empty(), "the log contains {:?}", leaks(&log));
    assert!(!String::from_utf8_lossy(&log).contains("no-such-folder"), "the log contains a path");
}

/// Letter `i` of a text that is never written out whole, so that searching for it finds only
/// copies made by the vault.
#[cfg(target_os = "linux")]
fn hidden_letter(i: usize) -> u8 {
    b'G' + ((i * i + 5 * i + 3) % 17) as u8
}

#[cfg(target_os = "linux")]
#[test]
fn child_stores_hidden_text() {
    let Some((path, recovery)) = child_input() else { return };
    let mut vault = Vault::open_with_recovery_key_for_test(&path, &recovery).unwrap();
    let text: String = (0..32).map(|i| char::from(hidden_letter(i))).collect();
    // Line breaks, quotes and accents are escaped or stored differently in JSON.
    let text = format!("one\ntwo \"three\" \\ é\t{text}").repeat(40);
    let mut secret = secret(&text);
    secret.notes = text.clone();
    let mut summary = summary(&text);
    summary.urls = vec![text];
    vault.add(summary, secret).unwrap();
}

#[cfg(target_os = "linux")]
fn hidden_text_in_memory() -> usize {
    use std::io::{Seek, SeekFrom};
    let maps = fs::read_to_string("/proc/self/maps").unwrap();
    let mut memory = fs::File::open("/proc/self/mem").unwrap();
    let mut hits = 0;
    let mut block = vec![0; 1 << 20];
    for line in maps.lines().filter(|l| l.contains(" rw")) {
        let (start, end) = line.split_once(' ').unwrap().0.split_once('-').unwrap();
        let (mut at, end) =
            (u64::from_str_radix(start, 16).unwrap(), u64::from_str_radix(end, 16).unwrap());
        while at < end {
            let length = (end - at).min(block.len() as u64) as usize;
            let own = block.as_ptr() as u64;
            if memory.seek(SeekFrom::Start(at)).is_err()
                || memory.read_exact(&mut block[..length]).is_err()
            {
                break;
            }
            // Skip this function's own buffer.
            if at + (length as u64) <= own || at >= own + block.len() as u64 {
                hits += block[..length]
                    .windows(32)
                    .filter(|w| w.iter().enumerate().all(|(i, b)| *b == hidden_letter(i)))
                    .count();
            }
            at += length as u64;
        }
    }
    hits
}

/// Prints how often the text is in memory while it is open, and after closing it.
#[cfg(target_os = "linux")]
#[test]
fn child_reads_hidden_text() {
    let Some((path, recovery)) = child_input() else { return };
    let vault = Vault::open_with_recovery_key_for_test(&path, &recovery).unwrap();
    let id = vault.list()[0].0;
    for _ in 0..5 {
        drop(vault.reveal(id, None).unwrap());
        drop(vault.history(id).unwrap());
    }
    let open = vault.reveal(id, None).unwrap();
    let while_open = hidden_text_in_memory();
    drop(open);
    vault.lock();
    println!("result {while_open} {}", hidden_text_in_memory());
}

#[cfg(target_os = "linux")]
#[test]
fn closed_secrets_are_not_left_in_memory() {
    let f = fixture();
    assert!(child("child_stores_hidden_text", &f.path, &f.recovery).status().unwrap().success());
    let output = child("child_reads_hidden_text", &f.path, &f.recovery).output().unwrap();
    let text = String::from_utf8(output.stdout).unwrap();
    let counts = text.split_once("result ").expect("the child reports").1;
    let counts: Vec<usize> =
        counts.lines().next().unwrap().split(' ').map(|n| n.parse().unwrap()).collect();
    assert!(counts[0] >= 160, "the search works: {counts:?}");
    assert_eq!(counts[1], 0, "copies left after locking");
}

/// Tries to open the vault and prints the result.
#[test]
fn child_tries_to_open() {
    let Some((path, recovery)) = child_input() else { return };
    let result = Vault::open_with_recovery_key_for_test(&path, &recovery).map(drop);
    println!("result {result:?}");
}

/// On Linux and macOS, closing any handle to a file drops all of a process's locks on it. So a
/// refused second open, or a restore from the open vault, must not touch the file.
#[test]
fn lock_survives_a_second_open_in_the_same_process() {
    let f = fixture();
    let other_process = || {
        let output = child("child_tries_to_open", &f.path, &f.recovery)
            .stdin(Stdio::null())
            .output()
            .unwrap();
        let text = String::from_utf8(output.stdout).unwrap();
        text.split_once("result ").expect("the child reports").1.lines().next().unwrap().to_owned()
    };
    let mut vault = open(&f.path);
    assert_eq!(other_process(), "Err(InUse)");

    assert!(matches!(try_open(&f.path, PASSWORD), Err(VaultError::InUse)));
    assert_eq!(other_process(), "Err(InUse)", "after a second open");
    assert!(matches!(yaksha_vault::salvage(&f.path, PASSWORD), Err(VaultError::InUse)));
    assert_eq!(other_process(), "Err(InUse)", "after salvage");
    let target = f.path.with_file_name("restored.yaksha");
    assert!(matches!(
        yaksha_vault::restore_copy(&f.path, PASSWORD, &target),
        Err(VaultError::InUse)
    ));
    assert_eq!(other_process(), "Err(InUse)", "after a restore");
    assert!(matches!(yaksha_vault::upgrade(&f.path, PASSWORD), Err(VaultError::InUse)));
    assert_eq!(other_process(), "Err(InUse)", "after an upgrade check");
    #[cfg(unix)]
    {
        let link = f.path.with_file_name("link.yaksha");
        std::os::unix::fs::symlink(&f.path, &link).unwrap();
        assert!(matches!(try_open(&link, PASSWORD), Err(VaultError::InUse)));
        assert_eq!(other_process(), "Err(InUse)", "after opening a link");
    }

    add(&mut vault, "saved");
    vault.lock();
    assert_eq!(other_process(), "Ok(())");
    assert_eq!(open(&f.path).list().len(), 1);
}

/// Dies after writing only some pages of a change. A cache of one page makes SQLite write them
/// before the commit, so this does not depend on when a kill lands.
#[test]
fn child_dies_halfway_through_a_change() {
    let Some((path, _)) = child_input() else { return };
    let conn = rusqlite::Connection::open(path).unwrap();
    conn.execute_batch(
        "PRAGMA synchronous = EXTRA; PRAGMA cache_size = 1; BEGIN EXCLUSIVE; \
         UPDATE records SET key_nonce = randomblob(length(key_nonce));",
    )
    .unwrap();
    std::process::abort();
}

/// A vault interrupted in the middle of a change: its journal is needed to repair it.
fn interrupted_vault() -> (Fixture, PathBuf) {
    let f = fixture();
    let mut vault = open(&f.path);
    let id = add(&mut vault, "start");
    for revision in 1..9 {
        vault.update(id, revision, summary("start"), secret(&"x".repeat(5000))).unwrap();
    }
    vault.lock();
    let status =
        child("child_dies_halfway_through_a_change", &f.path, &f.recovery).status().unwrap();
    assert!(!status.success());

    let journal = f.folder.path().join("test.yaksha-journal");
    assert!(fs::read(&journal).unwrap().iter().take(8).any(|b| *b != 0), "the journal is unused");
    let alone = f.folder.path().join("alone.yaksha");
    fs::copy(&f.path, &alone).unwrap();
    assert!(
        Vault::open_with_recovery_key_for_test(&alone, &f.recovery).is_err(),
        "the file is whole without its journal"
    );
    fs::remove_file(&alone).unwrap();
    (f, journal)
}

#[test]
fn interrupted_vault_can_be_restored_from() {
    let (f, journal) = interrupted_vault();
    let before = (fs::read(&f.path).unwrap(), fs::read(&journal).unwrap());
    assert!(matches!(
        yaksha_vault::salvage(&f.path, PASSWORD),
        Err(VaultError::Store(StoreError::Interrupted))
    ));
    let target = f.path.with_file_name("restored.yaksha");
    let report = yaksha_vault::restore_copy(&f.path, PASSWORD, &target).unwrap();
    assert_eq!(report.items, 1);
    assert_eq!(open(&target).list().len(), 1);
    assert_eq!((fs::read(&f.path).unwrap(), fs::read(&journal).unwrap()), before);
    assert_eq!(open(&f.path).list().len(), 1);
}

/// The next open would play a leftover journal into the new file and ruin it.
#[test]
fn leftover_journal_is_never_joined_to_a_new_vault() {
    let (f, journal) = interrupted_vault();
    let good = fixture();
    let good_vault = open(&good.path);
    let copy = good.path.with_file_name("copy.yaksha");
    good_vault.copy_to(&copy).unwrap();
    fs::remove_file(&f.path).unwrap();
    let before = fs::read(&journal).unwrap();

    let refused = |result: Result<(), VaultError>| {
        assert!(
            matches!(result, Err(VaultError::Store(StoreError::LeftoverJournal))),
            "{result:?}"
        );
        assert!(!f.path.exists());
        assert_eq!(fs::read(&journal).unwrap(), before);
    };
    refused(yaksha_vault::restore_copy(&copy, PASSWORD, &f.path).map(drop));
    refused(good_vault.copy_to(&f.path).map(drop));
    let new = yaksha_vault::NewVault::prepare(PASSWORD, KDF).unwrap();
    let recovery = new.recovery_display();
    refused(new.confirm(&recovery, &f.path).map(drop));

    fs::remove_file(&journal).unwrap();
    yaksha_vault::restore_copy(&copy, PASSWORD, &f.path).unwrap();
    open(&f.path);
}

/// Needs a small filesystem, such as a 2 MB tmpfs, whose path is in `YAKSHA_SMALL_FS`.
#[test]
#[ignore = "needs a small filesystem in YAKSHA_SMALL_FS"]
fn full_disk_keeps_the_old_state() {
    let small = PathBuf::from(std::env::var_os("YAKSHA_SMALL_FS").unwrap());
    let folder = tempfile::tempdir_in(small).unwrap();
    let path = folder.path().join("test.yaksha");
    let new = yaksha_vault::NewVault::prepare(PASSWORD, KDF).unwrap();
    let recovery = new.recovery_display();
    let mut vault = new.confirm(&recovery, &path).unwrap();
    let id = add(&mut vault, "before");
    vault.lock();
    let before = fs::read(&path).unwrap();
    let filler = folder.path().join("filler");
    let copy = folder.path().join("copy.yaksha");

    let new_password = "test only: copper lantern 77";
    type Attempt = fn(&mut Vault, ItemId, &str, &Path) -> Result<(), VaultError>;
    let attempts: [Attempt; 4] = [
        |v, id, _, _| v.update(id, 1, summary("after"), secret(&"x".repeat(500_000))).map(drop),
        |v, _, new, _| v.change_password(PASSWORD, new, KDF),
        |v, _, new, _| {
            let replacement = v.prepare_full_replacement(PASSWORD, new, KDF)?;
            let shown = replacement.recovery_display();
            v.commit_replacement(replacement, &shown)
        },
        |v, _, _, copy| v.copy_to(copy).map(drop),
    ];
    for (i, attempt) in attempts.iter().enumerate() {
        // Fill the disk after opening, so that even the journal has no room.
        let mut vault = open(&path);
        let mut file = fs::File::create(&filler).unwrap();
        for size in [64 * 1024, 4096, 1] {
            while file.write_all(&vec![1; size]).is_ok() {}
        }
        let generation = vault.generation();
        let error = attempt(&mut vault, id, new_password, &copy).unwrap_err();
        assert!(matches!(error, VaultError::Store(StoreError::DiskFull)), "{i}: {error:?}");
        assert_eq!(vault.generation(), generation);
        assert!(vault.reveal(id, None).unwrap() == secret("pw-before"));
        vault.lock();
        assert!(!copy.exists());

        // Still full: the old state opens with the old credentials.
        let vault = open(&path);
        assert_eq!(vault.list()[0].2.title, "before");
        assert!(vault.reveal(id, None).unwrap() == secret("pw-before"));
        vault.lock();
        assert_eq!(fs::read(&path).unwrap(), before, "{i}");
        fs::remove_file(&filler).unwrap();
    }

    // With space again, saving works.
    open(&path).update(id, 1, summary("after"), secret("x")).unwrap();
}
