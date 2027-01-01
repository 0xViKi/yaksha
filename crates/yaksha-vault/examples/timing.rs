//! Times a 10,000-item vault: `cargo run --release -p yaksha-vault --example timing`.

use std::time::Instant;

use yaksha_crypto::KdfParams;
use yaksha_vault::{Field, ItemId, NewVault, Secret, SeenGenerations, Summary, Vault};
use zeroize::Zeroizing;

const ITEMS: usize = 10_000;
const PASSWORD: &str = "test only: violet heron 42";

struct NotSeen;
impl SeenGenerations for NotSeen {
    fn highest(&self, _: &[u8; 16]) -> Option<u64> {
        None
    }
    fn record(&self, _: &[u8; 16], _: u64) {}
}

fn item(number: usize) -> (Summary, Secret) {
    let summary = Summary {
        title: format!("Example item {number}"),
        username: "robin@example.test".into(),
        urls: vec![format!("https://site-{number}.example.test/login")],
        item_type: "login".into(),
        created: 0,
        modified: 0,
        trashed: None,
        extra: Default::default(),
    };
    let password = Field {
        name: "password".into(),
        value: Zeroizing::new(format!("not-a-real-password-{number}")),
        concealed: true,
        extra: Default::default(),
    };
    (summary, Secret { fields: vec![password], notes: String::new(), extra: Default::default() })
}

fn time<T>(what: &str, times: u32, work: impl FnOnce() -> T) -> T {
    let started = Instant::now();
    let result = work();
    println!("{what:32} {:9.2} ms", started.elapsed().as_secs_f64() * 1000.0 / f64::from(times));
    result
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("timing.yaksha");
    let kdf = KdfParams { memory_kib: 65_536, passes: 3, lanes: 4 };
    let new = NewVault::prepare(PASSWORD, kdf)?;
    let recovery = new.recovery_display();
    let mut vault = new.confirm(&recovery, &path)?;

    let mut first = None;
    time("add, average while filling", ITEMS as u32, || {
        (0..ITEMS).try_for_each(|n| {
            let (summary, secret) = item(n);
            vault.add(summary, secret).map(|id: ItemId| _ = first.get_or_insert(id))
        })
    })?;
    let id = first.ok_or("no items")?;
    time("save one change", 1, || {
        let (summary, secret) = item(0);
        vault.update(id, 1, summary, secret)
    })?;
    time("open one password", 1, || vault.reveal(id, None).map(drop))?;
    time("search", 1, || vault.search("item 9999").len());
    time("verified copy", 1, || vault.copy_to(&folder.path().join("copy.yaksha")))?;
    let replacement = vault.prepare_full_replacement(PASSWORD, "test only: copper 77", kdf)?;
    let shown = replacement.recovery_display();
    time("replace all keys", 1, || vault.commit_replacement(replacement, &shown))?;
    time("lock", 1, || vault.lock());
    let password = "test only: copper 77";
    time("open, with 64 MiB hashing", 1, || Vault::open(&path, password, &NotSeen).map(drop))?;
    println!("{:32} {:9.2} MB", "file size", std::fs::metadata(&path)?.len() as f64 / 1e6);
    Ok(())
}
