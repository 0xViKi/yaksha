//! Finds weak, reused and old passwords. Nothing here leaves memory, and locking drops it.

use std::collections::{BTreeMap, BTreeSet};
use std::hash::{BuildHasher, RandomState};
use std::time::{Duration, Instant};

use yaksha_vault::{ItemId, Vault, VaultError};
use zeroize::Zeroizing;

use crate::app::{App, now};
use crate::items::main_secret;
use crate::one_time::key_of;
use crate::view::Health;
use crate::{AppError, Strength, strength};

/// A password unchanged for this many seconds is old.
const OLD: i64 = 365 * 86_400;
/// One call works this long at most, so that locking never waits for the rest.
const PIECE: Duration = Duration::from_millis(40);

/// What is known about each item, by the version it was found in.
#[derive(Default)]
pub(crate) struct HealthCache {
    /// Hashes with a key that is new for each unlock, so that equal passwords can be found
    /// without keeping them.
    key: RandomState,
    items: BTreeMap<ItemId, Known>,
}

struct Known {
    revision: u64,
    password: Option<Password>,
    has_code: bool,
}

#[derive(Clone, Copy)]
struct Password {
    hash: u64,
    strength: Strength,
    /// Unix seconds of its last change.
    since: i64,
}

impl App {
    /// Looks at some more items, and says how things stand. Call it until all are checked.
    pub fn health(&mut self) -> Result<Health, AppError> {
        let now = now();
        let open = self.open_quietly()?;
        open.health.look(&open.vault, now)?;
        Ok(open.health.count(open.vault.list().len() as u32, now))
    }
}

impl HealthCache {
    fn look(&mut self, vault: &Vault, now: i64) -> Result<(), VaultError> {
        let started = Instant::now();
        let live = vault.list();
        let present: BTreeSet<ItemId> = live.iter().map(|(id, _, _)| *id).collect();
        self.items.retain(|id, _| present.contains(id));
        for (id, revision, summary) in live {
            if self.items.get(&id).is_some_and(|known| known.revision == revision) {
                continue;
            }
            let secret = vault.reveal(id, Some(revision))?;
            let password = match main_secret(&secret.fields).map(|field| &field.value) {
                Some(text) => Some(Password {
                    hash: self.key.hash_one(text.as_str()),
                    strength: strength(text),
                    since: unchanged_since(vault, id, text, summary.modified, now)?,
                }),
                None => None,
            };
            let has_code = key_of(&secret.fields).is_some();
            self.items.insert(id, Known { revision, password, has_code });
            if started.elapsed() > PIECE {
                break;
            }
        }
        Ok(())
    }

    fn count(&self, total_items: u32, now: i64) -> Health {
        let (weak, reused, old) = (self.weak(), self.reused(), self.old(now));
        let troubled = weak.iter().chain(&reused).chain(&old).collect::<BTreeSet<_>>();
        let total = self.passwords().count();
        Health {
            checked: self.items.len() as u32,
            total_items,
            total: total as u32,
            good: (total - troubled.len()) as u32,
            weak: weak.len() as u32,
            reused: reused.len() as u32,
            old: old.len() as u32,
        }
    }

    fn passwords(&self) -> impl Iterator<Item = (ItemId, Password)> {
        self.items.iter().filter_map(|(id, known)| Some((*id, known.password?)))
    }

    fn with(&self, wanted: impl Fn(Password) -> bool) -> BTreeSet<ItemId> {
        self.passwords().filter(|(_, password)| wanted(*password)).map(|(id, _)| id).collect()
    }

    pub(crate) fn weak(&self) -> BTreeSet<ItemId> {
        self.with(|password| password.strength <= Strength::Weak)
    }

    pub(crate) fn reused(&self) -> BTreeSet<ItemId> {
        let mut uses: BTreeMap<u64, u32> = BTreeMap::new();
        for (_, password) in self.passwords() {
            *uses.entry(password.hash).or_default() += 1;
        }
        self.with(|password| uses.get(&password.hash).is_some_and(|uses| *uses > 1))
    }

    pub(crate) fn old(&self, now: i64) -> BTreeSet<ItemId> {
        self.with(|password| is_old(password.since, now))
    }

    pub(crate) fn strength(&self, id: ItemId) -> Option<Strength> {
        self.items.get(&id)?.password.map(|password| password.strength)
    }

    /// `None` if the item was not looked at yet.
    pub(crate) fn has_password(&self, id: ItemId) -> Option<bool> {
        self.items.get(&id).map(|known| known.password.is_some())
    }

    pub(crate) fn has_code(&self, id: ItemId) -> bool {
        self.items.get(&id).is_some_and(|known| known.has_code)
    }
}

fn is_old(since: i64, now: i64) -> bool {
    now.saturating_sub(since) >= OLD
}

fn password(
    vault: &Vault,
    id: ItemId,
    revision: u64,
) -> Result<Option<Zeroizing<String>>, VaultError> {
    let secret = vault.reveal(id, Some(revision))?;
    Ok(main_secret(&secret.fields).map(|field| field.value.clone()))
}

/// When the item got this password. A change of its name or notes does not make it younger.
fn unchanged_since(
    vault: &Vault,
    id: ItemId,
    text: &str,
    modified: i64,
    now: i64,
) -> Result<i64, VaultError> {
    if is_old(modified, now) {
        return Ok(modified);
    }
    let mut since = modified;
    for (revision, summary) in vault.history(id)?.into_iter().rev().skip(1) {
        if is_old(since, now) || password(vault, id, revision)?.is_none_or(|old| *old != text) {
            break;
        }
        since = since.min(summary.modified);
    }
    Ok(since)
}
