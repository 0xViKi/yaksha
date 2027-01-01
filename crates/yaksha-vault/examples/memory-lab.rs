//! Holds a throwaway vault open in known states, so its memory can be searched.
//! See `scripts/forensics/README.md`. Every secret is random and made for the run.

use std::error::Error;
use std::io::{self, Write};
use std::{env, fs, process};

use yaksha_crypto::{KdfParams, random_bytes};
use yaksha_vault::{Field, NewVault, Secret, SeenGenerations, Summary, Vault};
use zeroize::Zeroizing;

struct NotSeen;
impl SeenGenerations for NotSeen {
    fn highest(&self, _: &[u8; 16]) -> Option<u64> {
        None
    }
    fn record(&self, _: &[u8; 16], _: u64) {}
}

/// Random text, so that the program file itself never contains a marker.
fn marker() -> Zeroizing<String> {
    let mut bytes = Zeroizing::new([0; 16]);
    random_bytes(&mut *bytes).expect("random generator");
    let mut text = Zeroizing::new(String::with_capacity(32));
    for byte in bytes.iter() {
        for digit in [byte >> 4, byte & 15] {
            text.push(char::from(b"GHJKMNPQRSTVWXYZ"[usize::from(digit)]));
        }
    }
    text
}

fn pause(state: &str) -> io::Result<()> {
    println!("{state} (process {}). Press Enter to go on.", process::id());
    io::stdout().flush()?;
    io::stdin().read_line(&mut String::new()).map(drop)
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = env::args_os().skip(1);
    if args.next().is_some_and(|a| a == "create") {
        return create();
    }
    hold()
}

/// Writes `lab/vault.yaksha`, and the secrets to look for in `lab/markers.txt`.
fn create() -> Result<(), Box<dyn Error>> {
    fs::create_dir("lab")?;
    let password = marker();
    let kdf = KdfParams { memory_kib: 65_536, passes: 3, lanes: 4 };
    let new = NewVault::prepare(&password, kdf)?;
    let recovery = new.recovery_display();
    let mut vault = new.confirm(&recovery, "lab/vault.yaksha".as_ref())?;
    let (title, opened, unopened, note) = (marker(), marker(), marker(), marker());
    for (title, value) in [(title.as_str(), &opened), ("unopened", &unopened)] {
        let field = Field {
            name: "password".into(),
            // JSON must escape these first characters, which takes another path when reading.
            value: Zeroizing::new(format!("\"\\\n{}", value.as_str())),
            concealed: true,
            extra: Default::default(),
        };
        let summary = Summary {
            title: title.into(),
            username: String::new(),
            urls: vec![],
            item_type: "login".into(),
            created: 0,
            modified: 0,
            trashed: None,
            extra: Default::default(),
        };
        let secret = Secret {
            fields: vec![field],
            notes: format!("Line\n{}", *note),
            extra: Default::default(),
        };
        vault.add(summary, secret)?;
    }
    let mut markers = format!(
        "master-password {}\ntitle {}\nopened-password {}\nunopened-password {}\nnote {}\n",
        *password, *title, *opened, *unopened, *note
    );
    for (name, key) in vault.keys_for_test().expose() {
        let hex: String = key.iter().map(|b| format!("{b:02x}")).collect();
        markers += &format!("hex:{name}-key {hex}\n");
    }
    fs::write("lab/markers.txt", markers)?;
    Ok(())
}

/// Runs in a new process that never saw the markers file.
fn hold() -> Result<(), Box<dyn Error>> {
    println!("Type the master password from lab/markers.txt:");
    let mut password = Zeroizing::new(String::with_capacity(256));
    io::stdin().read_line(&mut password)?;
    let vault = Vault::open("lab/vault.yaksha".as_ref(), password.trim_end(), &NotSeen)?.vault;
    drop(password);
    pause("UNLOCKED")?;
    let id = vault.list().into_iter().find(|(_, _, s)| s.title != "unopened").unwrap().0;
    let secret = vault.reveal(id, None)?;
    pause("OPENED ONE PASSWORD")?;
    drop(secret);
    vault.lock();
    pause("LOCKED")?;
    Ok(())
}
