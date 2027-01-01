//! What the encrypted parts contain, and how it is written as JSON.
//!
//! These types hold personal data, so they have no `Debug` and are wiped when dropped.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::io::{self, Write};
use std::marker::PhantomData;

use serde::de::{self, Deserialize, DeserializeOwned, Deserializer, MapAccess, Visitor};
use serde::ser::{Serialize, SerializeMap, Serializer};
use serde_json::{Map, Value};
use yaksha_crypto::{CryptoError, random_bytes};
use zeroize::{Zeroize, Zeroizing};

use crate::VaultError;
use crate::format::MAX_JSON;
use crate::text::Wiped;

const SCHEMA: u32 = 1;

/// Title, username and other details that are decrypted on unlock, for listing and search.
///
/// Timestamps are UTC Unix seconds. The caller sets `created` and `modified`.
#[derive(Clone, PartialEq)]
pub struct Summary {
    pub title: String,
    pub username: String,
    pub urls: Vec<String>,
    /// `login`, `note`, `api_key` or `custom`. Other values are kept as they are.
    pub item_type: String,
    pub created: i64,
    pub modified: i64,
    /// When the item was moved to Trash. The vault sets this and ignores the caller's value.
    pub trashed: Option<i64>,
    /// JSON fields that this version does not know.
    pub extra: Map<String, Value>,
}

/// Passwords, keys and notes, decrypted only on request.
#[derive(Clone, PartialEq)]
pub struct Secret {
    pub fields: Vec<Field>,
    pub notes: String,
    pub extra: Map<String, Value>,
}

#[derive(Clone, PartialEq)]
pub struct Field {
    pub name: String,
    pub value: Zeroizing<String>,
    pub concealed: bool,
    pub extra: Map<String, Value>,
}

/// Folders, tags and favourites for the whole vault.
#[derive(Clone, PartialEq, Default)]
pub struct Organiser {
    pub folders: Vec<Folder>,
    pub placement: BTreeMap<ItemId, FolderId>,
    pub tags: BTreeMap<ItemId, Vec<String>>,
    pub favourites: BTreeSet<ItemId>,
    /// Changed only through `Vault::set_history_limit`, because lowering it removes history.
    pub(crate) history_limit: HistoryLimit,
    pub extra: Map<String, Value>,
}

#[derive(Clone, PartialEq)]
pub struct Folder {
    pub id: FolderId,
    pub name: String,
    pub parent: Option<FolderId>,
    pub extra: Map<String, Value>,
}

/// The organiser's secret part: an empty JSON object.
pub(crate) struct Empty {
    extra: Map<String, Value>,
}

impl Empty {
    pub(crate) fn new() -> Self {
        Self { extra: Map::new() }
    }
}

/// How many revisions to keep for each item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HistoryLimit {
    R10,
    R25,
    #[default]
    R50,
    R100,
    Unlimited,
}

impl HistoryLimit {
    const COUNTED: [(Self, u64); 4] =
        [(Self::R10, 10), (Self::R25, 25), (Self::R50, 50), (Self::R100, 100)];

    pub(crate) fn count(self) -> Option<u64> {
        Self::COUNTED.iter().find(|(limit, _)| *limit == self).map(|(_, count)| *count)
    }
}

/// A number, or `null` for unlimited.
impl Serialize for HistoryLimit {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.count().serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for HistoryLimit {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let Some(count) = Option::<u64>::deserialize(deserializer)? else {
            return Ok(Self::Unlimited);
        };
        let known = Self::COUNTED.iter().find(|(_, known)| *known == count);
        known.map(|(limit, _)| *limit).ok_or_else(|| de::Error::custom("unknown history limit"))
    }
}

macro_rules! random_id {
    ($(#[$doc:meta])* $name:ident) => {
        $(#[$doc])*
        #[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(pub(crate) [u8; 16]);

        impl $name {
            pub fn generate() -> Result<Self, CryptoError> {
                let mut bytes = [0; 16];
                random_bytes(&mut bytes)?;
                Ok(Self(bytes))
            }

            pub fn as_bytes(&self) -> &[u8; 16] {
                &self.0
            }
        }

        /// 32 lowercase hexadecimal digits.
        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                self.0.iter().try_for_each(|byte| write!(f, "{byte:02x}"))
            }
        }

        impl fmt::Debug for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                fmt::Display::fmt(self, f)
            }
        }

        impl Serialize for $name {
            fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                serializer.collect_str(self)
            }
        }

        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                let text = String::deserialize(deserializer)?;
                parse_id(&text).map(Self).ok_or_else(|| de::Error::custom("not an ID"))
            }
        }
    };
}

random_id!(
    /// Identifies an item for its whole life. It is random and reveals nothing.
    ItemId
);
random_id!(FolderId);

fn parse_id(text: &str) -> Option<[u8; 16]> {
    if text.len() != 32 || !text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
        return None;
    }
    let mut bytes = [0; 16];
    for (i, byte) in bytes.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&text[2 * i..2 * i + 2], 16).ok()?;
    }
    Some(bytes)
}

/// Reads and writes a struct as a JSON object without leaving copies of its known fields in
/// memory. That cannot be promised for unknown fields that contain escapes. Their names go to `extra`. Missing or repeated names are errors.
macro_rules! json_object {
    ($type:ident { $($schema:ident,)? $($json:literal: $field:ident),* }) => {
        impl Serialize for $type {
            fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                let mut map = serializer.serialize_map(None)?;
                $(map.serialize_entry(stringify!($schema), &SCHEMA)?;)?
                $(map.serialize_entry($json, &self.$field)?;)*
                for (name, value) in &self.extra {
                    map.serialize_entry(name, value)?;
                }
                map.end()
            }
        }

        impl<'de> Deserialize<'de> for $type {
            fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                struct ObjectVisitor(PhantomData<$type>);

                impl<'de> Visitor<'de> for ObjectVisitor {
                    type Value = $type;

                    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                        f.write_str("a JSON object")
                    }

                    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<$type, A::Error> {
                        $(let mut $schema = None;)?
                        $(let mut $field = None;)*
                        let mut extra = Map::new();
                        while let Some(name) = map.next_key::<String>()? {
                            match name.as_str() {
                                $(stringify!($schema) => set_once(&mut $schema, map.next_value()?)?,)?
                                $($json => {
                                    set_once(&mut $field, map.next_value::<Wiped<_>>()?.0)?;
                                })*
                                _ => {
                                    if extra.insert(name, map.next_value()?).is_some() {
                                        return Err(repeated());
                                    }
                                }
                            }
                        }
                        $(if required::<u32, A::Error>($schema)? != SCHEMA {
                            return Err(de::Error::custom("unknown schema"));
                        })?
                        Ok($type { $($field: required($field)?,)* extra })
                    }
                }

                deserializer.deserialize_map(ObjectVisitor(PhantomData))
            }
        }
    };
}

json_object!(Summary {
    schema,
    "title": title,
    "username": username,
    "urls": urls,
    "type": item_type,
    "created": created,
    "modified": modified,
    "trashed": trashed
});
json_object!(Secret { schema, "fields": fields, "notes": notes });
json_object!(Field { "name": name, "value": value, "concealed": concealed });
json_object!(Organiser {
    schema,
    "folders": folders,
    "placement": placement,
    "tags": tags,
    "favourites": favourites,
    "history_limit": history_limit
});
json_object!(Folder { "id": id, "name": name, "parent": parent });
json_object!(Empty {});

/// Values that hold no text of their own, or whose parts wipe it themselves.
macro_rules! nothing_to_wipe {
    ($($type:ty),* $(,)?) => {
        $(impl<'de> Deserialize<'de> for Wiped<$type> {
            fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                <$type>::deserialize(deserializer).map(Self)
            }
        })*
    };
}

nothing_to_wipe!(
    bool,
    i64,
    Option<i64>,
    FolderId,
    Option<FolderId>,
    HistoryLimit,
    Vec<Field>,
    Vec<Folder>,
    BTreeMap<ItemId, FolderId>,
    BTreeSet<ItemId>,
);

fn set_once<T, E: de::Error>(slot: &mut Option<T>, value: T) -> Result<(), E> {
    if slot.replace(value).is_some() { Err(repeated()) } else { Ok(()) }
}

// These messages never name the field, because unknown names are user content.
fn repeated<E: de::Error>() -> E {
    E::custom("repeated name")
}

fn required<T, E: de::Error>(value: Option<T>) -> Result<T, E> {
    value.ok_or_else(|| E::custom("missing name"))
}

/// Writes JSON into a buffer of the exact size, so growing it leaves no stray copies, and
/// checks that it can be read back.
pub(crate) fn encode<T: Serialize + DeserializeOwned>(
    value: &T,
) -> Result<Zeroizing<Vec<u8>>, VaultError> {
    struct Counter(usize);
    impl Write for Counter {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.0 += bytes.len();
            Ok(bytes.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    let mut size = Counter(0);
    serde_json::to_writer(&mut size, value).map_err(|_| VaultError::InvalidContent)?;
    if size.0 > MAX_JSON {
        return Err(VaultError::TooLarge);
    }
    let mut json = Zeroizing::new(Vec::with_capacity(size.0));
    serde_json::to_writer(&mut *json, value).map_err(|_| VaultError::InvalidContent)?;
    serde_json::from_slice::<T>(&json).map_err(|_| VaultError::InvalidContent)?;
    Ok(json)
}

pub(crate) fn decode<T: DeserializeOwned>(json: &[u8]) -> Result<T, VaultError> {
    serde_json::from_slice(json).map_err(|_| VaultError::DamagedOrModified)
}

impl Organiser {
    /// Every reference must point to something, and folders must not contain themselves.
    pub(crate) fn is_valid(&self, item_exists: impl Fn(&ItemId) -> bool) -> bool {
        let parents: BTreeMap<_, _> = self.folders.iter().map(|f| (f.id, f.parent)).collect();
        let items = self.placement.keys().chain(self.tags.keys()).chain(&self.favourites);
        let reaches_top = |folder: &Folder| {
            let mut next = folder.parent;
            for _ in 0..parents.len() {
                match next {
                    None => return true,
                    Some(id) => match parents.get(&id) {
                        Some(parent) => next = *parent,
                        None => return false,
                    },
                }
            }
            next.is_none()
        };
        parents.len() == self.folders.len()
            && self.folders.iter().all(reaches_top)
            && self.placement.values().all(|folder| parents.contains_key(folder))
            && items.into_iter().all(item_exists)
    }

    /// Forgets an item. Returns whether anything changed.
    pub(crate) fn remove_item(&mut self, id: &ItemId) -> bool {
        let placed = self.placement.remove(id).is_some();
        let tagged = self.tags.remove(id).map(|mut tags| tags.zeroize()).is_some();
        let favourite = self.favourites.remove(id);
        placed || tagged || favourite
    }
}

fn wipe_value(value: &mut Value) {
    match value {
        Value::String(text) => text.zeroize(),
        Value::Array(values) => values.iter_mut().for_each(wipe_value),
        Value::Object(map) => wipe_map(map),
        _ => {}
    }
}

fn wipe_map(map: &mut Map<String, Value>) {
    for (mut name, mut value) in std::mem::take(map) {
        name.zeroize();
        wipe_value(&mut value);
    }
}

impl Drop for Summary {
    fn drop(&mut self) {
        self.title.zeroize();
        self.username.zeroize();
        self.urls.zeroize();
        self.item_type.zeroize();
        wipe_map(&mut self.extra);
    }
}

impl Drop for Secret {
    fn drop(&mut self) {
        self.notes.zeroize();
        wipe_map(&mut self.extra);
    }
}

impl Drop for Field {
    fn drop(&mut self) {
        self.name.zeroize();
        wipe_map(&mut self.extra);
    }
}

impl Drop for Organiser {
    fn drop(&mut self) {
        self.tags.values_mut().for_each(Zeroize::zeroize);
        wipe_map(&mut self.extra);
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        self.name.zeroize();
        wipe_map(&mut self.extra);
    }
}
