//! Listing, reading and changing items.

use std::collections::{BTreeMap, BTreeSet};

use serde::de::DeserializeOwned;
use serde_json::{Map, Value};
use yaksha_history::Kind as SnapshotKind;
use yaksha_vault::{Field, Folder, FolderId, ItemId, Organiser, Secret, Summary, Vault};
use zeroize::Zeroizing;

use crate::app::{App, CopyText, now};
use crate::health::HealthCache;
use crate::one_time::{CODE_FIELD, CodeKey, holds_key, key_of, link_for};
use crate::view::{
    Browse, Counts, Draft, DraftField, FieldView, FolderView, ItemView, Query, Row, Saved, TagView,
    VersionView, View, What,
};
use crate::{AppError, CodeView, strength};

/// The vault suggests removing items after this many days in Trash.
const TRASH_DAYS: u32 = 30;
const NO_CODE: &str = "This item has no one-time codes.";
const TYPES: [&str; 4] = ["login", "note", "api_key", "custom"];

impl App {
    pub fn browse(&self, query: &Query) -> Result<Browse, AppError> {
        let open = self.open()?;
        let (vault, health) = (&open.vault, &open.health);
        let organiser = vault.organiser();
        let text = query.text.trim();
        let found: BTreeSet<ItemId> = vault.search(text).into_iter().collect();
        let in_folders = match &query.view {
            View::Folder(id) => inside(organiser, parse_id(id)?),
            _ => BTreeSet::new(),
        };
        let now = now();
        let troubled = match &query.view {
            View::Weak => health.weak(),
            View::Reused => health.reused(),
            View::Old => health.old(now),
            _ => BTreeSet::new(),
        };
        let shown = |id: &ItemId, summary: &Summary| match &query.view {
            View::All | View::Trash => true,
            View::Favourites => organiser.favourites.contains(id),
            View::Type(wanted) => known_type(&summary.item_type) == wanted,
            View::Folder(_) => organiser.placement.get(id).is_some_and(|f| in_folders.contains(f)),
            View::Weak | View::Reused | View::Old => troubled.contains(id),
            View::Tag(tag) => organiser.tags.get(id).is_some_and(|tags| tags.contains(tag)),
        };

        let (live, trash) = (vault.list(), vault.list_trash());
        let in_trash = query.view == View::Trash;
        let lower = Zeroizing::new(text.to_lowercase());
        let matches = |text: &str| Zeroizing::new(text.to_lowercase()).contains(lower.as_str());
        let mut rows: Vec<Row> = if in_trash { &trash } else { &live }
            .iter()
            .filter(|(id, _, summary)| {
                let found = if in_trash {
                    // The vault searches live items only.
                    matches(&summary.title)
                        || matches(&summary.username)
                        || summary.urls.iter().any(|url| matches(url))
                } else {
                    text.is_empty() || found.contains(id)
                };
                found && shown(id, summary)
            })
            .map(|(id, _, summary)| row(*id, summary, organiser, health))
            .collect();
        rows.sort_by_cached_key(|row| (row.title.to_lowercase(), row.id.clone()));

        let mut counts = Counts {
            all: live.len() as u32,
            trash: trash.len() as u32,
            old_trash: vault.suggested_for_removal(now, TRASH_DAYS).len() as u32,
            ..Counts::default()
        };
        let mut by_folder: BTreeMap<FolderId, u32> = BTreeMap::new();
        let mut by_tag: BTreeMap<&str, u32> = BTreeMap::new();
        for (id, _, summary) in &live {
            *match known_type(&summary.item_type) {
                "login" => &mut counts.login,
                "note" => &mut counts.note,
                "api_key" => &mut counts.api_key,
                _ => &mut counts.custom,
            } += 1;
            counts.favourites += u32::from(organiser.favourites.contains(id));
            if let Some(folder) = organiser.placement.get(id) {
                *by_folder.entry(*folder).or_default() += 1;
            }
            for tag in organiser.tags.get(id).into_iter().flatten() {
                *by_tag.entry(tag).or_default() += 1;
            }
        }
        let tags = by_tag.into_iter().map(|(name, count)| TagView { name: name.into(), count });
        let mut tags: Vec<TagView> = tags.collect();
        tags.sort_by_cached_key(|tag| tag.name.to_lowercase());
        Ok(Browse { rows, counts, folders: folder_tree(organiser, &by_folder), tags })
    }

    /// One version of an item, or the newest. Concealed values are left out.
    pub fn item(&mut self, id: &str, revision: Option<u32>) -> Result<ItemView, AppError> {
        let item = parse_id(id)?;
        let vault = &self.open_mut()?.vault;
        let (current, newest) = find(vault, item)?;
        let history = vault.history(item)?;
        let wanted = revision.map_or(current, u64::from);
        let summary = match history.iter().find(|(revision, _)| *revision == wanted) {
            Some((_, summary)) => summary,
            None => return Err(AppError::invalid("That version is no longer kept.")),
        };
        let secret = vault.reveal(item, Some(wanted))?;
        let organiser = vault.organiser();
        let password = secret.fields.iter().find(|f| f.name == "password" && !f.value.is_empty());
        Ok(ItemView {
            id: id.into(),
            revision: wanted as u32,
            current: wanted == current,
            versions: history.len() as u32,
            title: summary.title.clone(),
            username: summary.username.clone(),
            urls: summary.urls.clone(),
            item_type: known_type(&summary.item_type).into(),
            created: summary.created,
            modified: summary.modified,
            trashed: newest.trashed,
            favourite: organiser.favourites.contains(&item),
            folder: organiser.placement.get(&item).map(ToString::to_string),
            tags: organiser.tags.get(&item).cloned().unwrap_or_default(),
            fields: secret
                .fields
                .iter()
                .map(|field| FieldView {
                    name: field.name.clone(),
                    value: (!field.concealed).then(|| field.value.clone()),
                    one_time: holds_key(field) && CodeKey::parse(&field.value).is_ok(),
                })
                .collect(),
            notes: Zeroizing::new(secret.notes.clone()),
            strength: password.map(|field| strength(&field.value)),
        })
    }

    /// The value of one field, for showing or copying.
    pub fn reveal(
        &mut self,
        id: &str,
        revision: Option<u32>,
        field: usize,
    ) -> Result<CopyText, AppError> {
        let secret = self.open_mut()?.vault.reveal(parse_id(id)?, revision.map(u64::from))?;
        let field = secret.fields.get(field);
        field.map(|f| f.value.clone()).ok_or_else(|| AppError::invalid("That field is gone."))
    }

    /// The one-time code of this moment. Watching it is not using the vault, so it does not put
    /// off the automatic lock.
    pub fn one_time_code(&mut self, id: &str, revision: Option<u32>) -> Result<CodeView, AppError> {
        let vault = &self.open_quietly()?.vault;
        let secret = vault.reveal(parse_id(id)?, revision.map(u64::from))?;
        let key = key_of(&secret.fields);
        key.map(|key| key.code_at(now())).ok_or_else(|| AppError::invalid(NO_CODE))
    }

    /// An item with its secrets, for editing.
    pub fn edit(&mut self, id: &str) -> Result<Draft, AppError> {
        let item = parse_id(id)?;
        let vault = &self.open_mut()?.vault;
        let (revision, summary) = find(vault, item)?;
        let secret = vault.reveal(item, None)?;
        let organiser = vault.organiser();
        Ok(Draft {
            id: Some(id.into()),
            revision: revision as u32,
            item_type: known_type(&summary.item_type).into(),
            title: summary.title.clone(),
            username: summary.username.clone(),
            urls: summary.urls.clone(),
            fields: secret
                .fields
                .iter()
                .map(|f| DraftField {
                    name: f.name.clone(),
                    value: f.value.clone(),
                    concealed: f.concealed,
                })
                .collect(),
            notes: Zeroizing::new(secret.notes.clone()),
            favourite: organiser.favourites.contains(&item),
            folder: organiser.placement.get(&item).map(ToString::to_string),
            tags: organiser.tags.get(&item).cloned().unwrap_or_default(),
        })
    }

    /// The username, main secret, one-time code or first website of an item, for the clipboard.
    pub fn copy_text_of(&mut self, id: &str, what: What) -> Result<CopyText, AppError> {
        let id = parse_id(id)?;
        let vault = &self.open_mut()?.vault;
        let (_, summary) = find(vault, id)?;
        let (text, missing): (CopyText, _) = match what {
            What::Username => (summary.username.clone().into(), "This item has no username."),
            What::Website => {
                let first = summary.urls.first().cloned().unwrap_or_default();
                (first.into(), "This item has no website.")
            }
            What::Code => {
                let secret = vault.reveal(id, None)?;
                let code = key_of(&secret.fields).map(|key| key.code_at(now()).code);
                (code.unwrap_or_default(), NO_CODE)
            }
            What::Password => {
                let secret = vault.reveal(id, None)?;
                let value = main_secret(&secret.fields).map(|field| field.value.clone());
                (value.unwrap_or_default(), "This item has no password.")
            }
        };
        if text.is_empty() { Err(AppError::invalid(missing)) } else { Ok(text) }
    }

    /// Saves a new item, or a new version of one if its content changed.
    pub fn save(&mut self, draft: &Draft) -> Result<Saved, AppError> {
        if draft.title.trim().is_empty() {
            return Err(AppError::invalid("Give the item a name."));
        }
        if !TYPES.contains(&draft.item_type.as_str()) {
            return Err(AppError::invalid("Choose a type."));
        }
        let fields = || draft.fields.iter().filter(|f| !f.name.is_empty() || !f.value.is_empty());
        if fields().any(|field| field.name.trim().is_empty()) {
            return Err(AppError::invalid("Give every extra field a name."));
        }
        let keys = || fields().filter(|f| f.name.trim() == CODE_FIELD && !f.value.is_empty());
        if keys().count() > 1 {
            return Err(AppError::invalid("An item can hold one code key."));
        }
        let folder = draft.folder.as_deref().map(parse_id).transpose()?;
        let id = draft.id.as_deref().map(parse_id).transpose()?;
        let vault = &self.open_mut()?.vault;
        let old = match id {
            Some(id) => Some((find(vault, id)?.1.clone(), vault.reveal(id, None)?)),
            None => None,
        };

        let mut summary = Summary {
            title: draft.title.trim().into(),
            username: draft.username.trim().into(),
            urls: clean(&draft.urls),
            item_type: draft.item_type.clone(),
            created: old.as_ref().map_or_else(now, |(summary, _)| summary.created),
            modified: old.as_ref().map_or(0, |(summary, _)| summary.modified),
            trashed: None,
            extra: old.as_ref().map_or_else(Map::new, |(summary, _)| summary.extra.clone()),
        };
        // A type from a newer version is shown as custom, and stays unless the user changes it.
        if let Some((old, _)) = &old
            && draft.item_type == known_type(&old.item_type)
        {
            summary.item_type = old.item_type.clone();
        }
        let unknown = |name: &str| -> Map<String, Value> {
            let fields = old.iter().flat_map(|(_, secret)| &secret.fields);
            fields.filter(|f| f.name == name).map(|f| f.extra.clone()).next().unwrap_or_default()
        };
        let known = |value: &str| {
            let mut fields = old.iter().flat_map(|(_, secret)| &secret.fields);
            fields.any(|field| field.name == CODE_FIELD && *field.value == value)
        };
        let mut kept = Vec::new();
        for field in fields() {
            let name = field.name.trim();
            // One that was there before stays, even if only another program understands it.
            let is_key = name == CODE_FIELD && !field.value.is_empty() && !known(&field.value);
            kept.push(Field {
                name: name.into(),
                value: if is_key {
                    link_for(&field.value, &draft.title, &draft.username)?
                } else {
                    field.value.clone()
                },
                concealed: field.concealed || is_key,
                extra: unknown(name),
            });
        }
        let secret = Secret {
            fields: kept,
            notes: draft.notes.to_string(),
            extra: old.as_ref().map_or_else(Map::new, |(_, secret)| secret.extra.clone()),
        };

        let unchanged = old.is_some_and(|old| old == (summary.clone(), secret.clone()));
        summary.modified = now();
        let id = match id {
            Some(id) if unchanged => id,
            Some(id) => {
                let revision = u64::from(draft.revision);
                self.change(|vault| vault.update(id, revision, summary, secret))?;
                id
            }
            None => self.change(|vault| vault.add(summary, secret))?,
        };
        let filed = self.organise(|organiser| {
            organiser.remove_marks(id);
            if draft.favourite {
                organiser.favourites.insert(id);
            }
            if let Some(folder) = folder {
                organiser.placement.insert(id, folder);
            }
            let tags = clean(&draft.tags);
            if !tags.is_empty() {
                organiser.tags.insert(id, tags);
            }
        });
        Ok(Saved { id: id.to_string(), filed: filed.is_ok() })
    }

    pub fn set_favourite(&mut self, id: &str, favourite: bool) -> Result<(), AppError> {
        let id = parse_id(id)?;
        self.organise(|organiser| {
            if favourite {
                organiser.favourites.insert(id);
            } else {
                organiser.favourites.remove(&id);
            }
        })
    }

    pub fn trash(&mut self, id: &str) -> Result<(), AppError> {
        let id = parse_id(id)?;
        self.change(|vault| vault.trash(id))
    }

    pub fn untrash(&mut self, id: &str) -> Result<(), AppError> {
        let id = parse_id(id)?;
        self.change(|vault| vault.restore_from_trash(id))
    }

    /// Removes an item in Trash and its history for good. `forget` also takes it out of every
    /// backup in the places, at once or as soon as they are connected.
    pub fn delete_forever(
        &mut self,
        id: &str,
        password: &str,
        forget: bool,
    ) -> Result<(), AppError> {
        let item = parse_id(id)?;
        self.guarded(|app| app.change(|vault| vault.delete_permanently(item, password)))?;
        if forget {
            self.history_state().forget.push(id.into());
            let now = now();
            self.replace_all_copies(now);
            // If this fails, the next tick tries again and the status says why.
            let _ = self.take(SnapshotKind::Automatic, None, now);
        }
        Ok(())
    }

    /// Every kept version, newest first.
    pub fn history(&mut self, id: &str) -> Result<Vec<VersionView>, AppError> {
        let id = parse_id(id)?;
        let vault = &self.open_mut()?.vault;
        let mut versions = Vec::new();
        let mut before: Option<(Summary, Secret)> = None;
        for (revision, summary) in vault.history(id)? {
            let secret = vault.reveal(id, Some(revision))?;
            versions.push(VersionView {
                revision: revision as u32,
                current: false,
                modified: summary.trashed.unwrap_or(summary.modified),
                changed: match &before {
                    Some((old, old_secret)) => differences(old, old_secret, &summary, &secret),
                    None => vec![],
                },
            });
            before = Some((summary, secret));
        }
        versions.reverse();
        if let Some(newest) = versions.first_mut() {
            newest.current = true;
        }
        Ok(versions)
    }

    /// Saves an old version's content as the newest version.
    pub fn restore_version(&mut self, id: &str, revision: u32) -> Result<(), AppError> {
        let id = parse_id(id)?;
        self.change(|vault| vault.restore_revision(id, revision.into())).map(drop)
    }

    pub fn create_folder(&mut self, name: &str, parent: Option<&str>) -> Result<String, AppError> {
        let id = FolderId::generate()?;
        let folder = Folder {
            id,
            name: folder_name(name)?,
            parent: parent.map(parse_id).transpose()?,
            extra: Map::new(),
        };
        self.organise(|organiser| organiser.folders.push(folder))?;
        Ok(id.to_string())
    }

    pub fn rename_folder(&mut self, id: &str, name: &str) -> Result<(), AppError> {
        let (id, name): (FolderId, _) = (parse_id(id)?, folder_name(name)?);
        self.organise(|organiser| {
            for folder in organiser.folders.iter_mut().filter(|folder| folder.id == id) {
                folder.name = name.clone();
            }
        })
    }

    /// Removes a folder. What it holds moves to the folder above.
    pub fn delete_folder(&mut self, id: &str) -> Result<(), AppError> {
        let id: FolderId = parse_id(id)?;
        self.organise(|organiser| {
            let parent = organiser.folders.iter().find(|f| f.id == id).and_then(|f| f.parent);
            organiser.folders.retain(|folder| folder.id != id);
            for folder in organiser.folders.iter_mut().filter(|f| f.parent == Some(id)) {
                folder.parent = parent;
            }
            organiser.placement.retain(|_, place| *place != id || parent.is_some());
            for place in organiser.placement.values_mut().filter(|place| **place == id) {
                *place = parent.unwrap_or(id);
            }
        })
    }

    /// Changes folders, tags or favourites, and saves only if something is different.
    pub(crate) fn organise(&mut self, edit: impl FnOnce(&mut Organiser)) -> Result<(), AppError> {
        let old = self.open()?.vault.organiser();
        let mut new = old.clone();
        edit(&mut new);
        if new == *old {
            return Ok(());
        }
        self.change(|vault| vault.set_organiser(new))
    }
}

trait RemoveMarks {
    fn remove_marks(&mut self, id: ItemId);
}

impl RemoveMarks for Organiser {
    fn remove_marks(&mut self, id: ItemId) {
        self.placement.remove(&id);
        self.tags.remove(&id);
        self.favourites.remove(&id);
    }
}

/// The newest version number and summary, in Trash or not.
fn find(vault: &Vault, id: ItemId) -> Result<(u64, &Summary), AppError> {
    let mut all = vault.list().into_iter().chain(vault.list_trash());
    let found = all.find(|(other, _, _)| *other == id);
    found
        .map(|(_, revision, summary)| (revision, summary))
        .ok_or_else(|| yaksha_vault::VaultError::NotFound.into())
}

pub(crate) fn parse_id<T: DeserializeOwned>(text: &str) -> Result<T, AppError> {
    serde_json::from_value(Value::String(text.into()))
        .map_err(|_| AppError::invalid("That item is no longer there."))
}

fn known_type(item_type: &str) -> &str {
    TYPES.into_iter().find(|known| *known == item_type).unwrap_or("custom")
}

/// Where an item keeps its main secret: the named field for it, or else the first hidden one.
/// Never the key of its one-time codes, which nobody means by "password".
pub(crate) fn main_secret(fields: &[Field]) -> Option<&Field> {
    let named = |name: &str| fields.iter().find(|f| f.name == name && !f.value.is_empty());
    let hidden =
        || fields.iter().find(|f| f.concealed && !f.value.is_empty() && f.name != CODE_FIELD);
    named("password").or_else(|| named("key")).or_else(hidden)
}

fn row(id: ItemId, summary: &Summary, organiser: &Organiser, health: &HealthCache) -> Row {
    let url = summary.urls.first().map(String::as_str).unwrap_or_default();
    Row {
        id: id.to_string(),
        title: summary.title.clone(),
        subtitle: if summary.username.is_empty() { url } else { &summary.username }.into(),
        item_type: known_type(&summary.item_type).into(),
        favourite: organiser.favourites.contains(&id),
        website: url.into(),
        modified: summary.modified,
        has_username: !summary.username.is_empty(),
        has_password: health
            .has_password(id)
            .unwrap_or_else(|| ["login", "api_key"].contains(&summary.item_type.as_str())),
        has_code: health.has_code(id),
        strength: health.strength(id),
    }
}

/// Trims each text, and drops empty and repeated ones.
fn clean(texts: &[String]) -> Vec<String> {
    let mut seen = Vec::new();
    for text in texts.iter().map(|text| text.trim()).filter(|text| !text.is_empty()) {
        if !seen.iter().any(|other| other == text) {
            seen.push(text.to_owned());
        }
    }
    seen
}

fn folder_name(name: &str) -> Result<String, AppError> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 60 {
        return Err(AppError::invalid("Give the folder a name of up to 60 characters."));
    }
    Ok(name.into())
}

/// The folder and every folder inside it. The vault refuses folders that contain themselves.
fn inside(organiser: &Organiser, id: FolderId) -> BTreeSet<FolderId> {
    let mut found = BTreeSet::from([id]);
    loop {
        let before = found.len();
        for folder in &organiser.folders {
            if folder.parent.is_some_and(|parent| found.contains(&parent)) {
                found.insert(folder.id);
            }
        }
        if found.len() == before {
            return found;
        }
    }
}

fn folder_tree(organiser: &Organiser, counts: &BTreeMap<FolderId, u32>) -> Vec<FolderView> {
    let mut children: BTreeMap<Option<FolderId>, Vec<&Folder>> = BTreeMap::new();
    for folder in &organiser.folders {
        children.entry(folder.parent).or_default().push(folder);
    }
    for siblings in children.values_mut() {
        // Reversed, because the last one on the stack is shown first.
        siblings.sort_by_cached_key(|f| std::cmp::Reverse((f.name.to_lowercase(), f.id)));
    }
    let mut tree = Vec::new();
    let mut waiting: Vec<(&Folder, u32)> =
        children.get(&None).into_iter().flatten().map(|folder| (*folder, 0)).collect();
    while let Some((folder, depth)) = waiting.pop() {
        let inside = inside(organiser, folder.id);
        tree.push(FolderView {
            id: folder.id.to_string(),
            name: folder.name.clone(),
            parent: folder.parent.map(|parent| parent.to_string()),
            depth,
            count: inside.iter().filter_map(|id| counts.get(id)).sum(),
        });
        let inner = children.get(&Some(folder.id)).into_iter().flatten();
        waiting.extend(inner.map(|folder| (*folder, depth + 1)));
    }
    tree
}

fn differences(old: &Summary, old_secret: &Secret, new: &Summary, secret: &Secret) -> Vec<String> {
    let mut changed: Vec<String> = [
        ("name", old.title != new.title),
        ("type", old.item_type != new.item_type),
        ("username", old.username != new.username),
        ("websites", old.urls != new.urls),
        ("notes", old_secret.notes != secret.notes),
        ("moved to Trash", old.trashed.is_none() && new.trashed.is_some()),
        ("taken out of Trash", old.trashed.is_some() && new.trashed.is_none()),
    ]
    .into_iter()
    .filter(|(_, changed)| *changed)
    .map(|(name, _)| name.into())
    .collect();
    let value = |secret: &Secret, name: &str| -> Vec<(Zeroizing<String>, bool)> {
        let named = secret.fields.iter().filter(|field| field.name == name);
        named.map(|field| (field.value.clone(), field.concealed)).collect()
    };
    for field in old_secret.fields.iter().chain(&secret.fields) {
        let name = &field.name;
        if !changed.contains(name) && value(old_secret, name) != value(secret, name) {
            changed.push(name.clone());
        }
    }
    changed
}
