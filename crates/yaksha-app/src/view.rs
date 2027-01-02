//! What the page sees of a vault. Concealed values appear only in `Draft`, for editing.
//!
//! IDs are 32 hexadecimal digits.

use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use crate::{Strength, page_types};

page_types! {
    #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(tag = "kind", content = "value", rename_all = "snake_case")]
    pub enum View {
        All,
        Favourites,
        /// `login`, `note`, `api_key` or `custom`, which also covers types made by newer versions.
        Type(String),
        /// Includes the folders inside it.
        Folder(String),
        Tag(String),
        Trash,
        /// Passwords that are easy to guess, used twice, or unchanged for a year. These lists
        /// fill up while `App::health` counts.
        Weak,
        Reused,
        Old,
    }

    /// The parts of an item that have a copy button everywhere.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(rename_all = "snake_case")]
    pub enum What {
        Username,
        /// The main secret, whatever its field is called.
        Password,
        /// The one-time code of this moment.
        Code,
        Website,
    }

    /// The state of the passwords of all items outside Trash. An item can count more than once,
    /// for example as weak and reused.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
    pub struct Health {
        /// Items looked at so far, of `total_items`.
        pub checked: u32,
        pub total_items: u32,
        /// Items with a password.
        pub total: u32,
        /// None of the three below.
        pub good: u32,
        pub weak: u32,
        pub reused: u32,
        pub old: u32,
    }

    #[derive(Debug, Clone, Deserialize)]
    #[cfg_attr(test, derive(Serialize))]
    pub struct Query {
        pub view: View,
        pub text: String,
    }

    /// The items to list, and the counts beside each view.
    #[derive(Serialize)]
    pub struct Browse {
        pub rows: Vec<Row>,
        pub counts: Counts,
        /// Every folder after the one it is in, sorted by name within it.
        pub folders: Vec<FolderView>,
        pub tags: Vec<TagView>,
    }

    #[derive(Serialize)]
    pub struct Row {
        pub id: String,
        pub title: String,
        pub subtitle: String,
        pub item_type: String,
        pub favourite: bool,
        /// The first one, or empty.
        pub website: String,
        #[cfg_attr(test, ts(type = "number"))]
        pub modified: i64,
        pub has_username: bool,
        /// A guess by type until `App::health` has looked at the item.
        pub has_password: bool,
        /// False until `App::health` has looked at the item.
        pub has_code: bool,
        /// Known once `App::health` has looked at the item.
        pub strength: Option<Strength>,
    }

    #[derive(Debug, Default, PartialEq, Eq, Serialize)]
    pub struct Counts {
        pub all: u32,
        pub favourites: u32,
        pub login: u32,
        pub note: u32,
        pub api_key: u32,
        pub custom: u32,
        pub trash: u32,
        /// Items that have been in Trash for 30 days.
        pub old_trash: u32,
    }

    #[derive(Serialize)]
    pub struct FolderView {
        pub id: String,
        pub name: String,
        pub parent: Option<String>,
        pub depth: u32,
        pub count: u32,
    }

    #[derive(Serialize)]
    pub struct TagView {
        pub name: String,
        pub count: u32,
    }

    /// One version of an item.
    #[derive(Serialize)]
    pub struct ItemView {
        pub id: String,
        pub revision: u32,
        /// Whether this is the newest version.
        pub current: bool,
        pub versions: u32,
        pub title: String,
        pub username: String,
        pub urls: Vec<String>,
        pub item_type: String,
        /// Unix seconds, like the other times.
        #[cfg_attr(test, ts(type = "number"))]
        pub created: i64,
        #[cfg_attr(test, ts(type = "number"))]
        pub modified: i64,
        #[cfg_attr(test, ts(type = "number | null"))]
        pub trashed: Option<i64>,
        pub favourite: bool,
        pub folder: Option<String>,
        pub tags: Vec<String>,
        pub fields: Vec<FieldView>,
        #[cfg_attr(test, ts(type = "string"))]
        pub notes: Zeroizing<String>,
        /// Of the field named `password`.
        pub strength: Option<Strength>,
    }

    #[derive(Serialize)]
    pub struct FieldView {
        pub name: String,
        /// `None` for a concealed field. `App::reveal` returns its value.
        #[cfg_attr(test, ts(type = "string | null"))]
        pub value: Option<Zeroizing<String>>,
        /// Whether `App::one_time_code` makes codes from it.
        pub one_time: bool,
    }

    /// An item as the user edits it, with its secrets.
    #[derive(Clone, Serialize, Deserialize)]
    pub struct Draft {
        /// `None` for a new item.
        pub id: Option<String>,
        /// The version that the user started from.
        pub revision: u32,
        pub item_type: String,
        pub title: String,
        pub username: String,
        pub urls: Vec<String>,
        pub fields: Vec<DraftField>,
        #[cfg_attr(test, ts(type = "string"))]
        pub notes: Zeroizing<String>,
        pub favourite: bool,
        pub folder: Option<String>,
        pub tags: Vec<String>,
    }

    #[derive(Clone, Serialize, Deserialize)]
    pub struct DraftField {
        pub name: String,
        #[cfg_attr(test, ts(type = "string"))]
        pub value: Zeroizing<String>,
        pub concealed: bool,
    }

    #[derive(Debug, Serialize)]
    pub struct Saved {
        pub id: String,
        /// False if the item was saved, but its folder, tags or favourite mark was not.
        pub filed: bool,
    }

    #[derive(Debug, Serialize)]
    pub struct VersionView {
        pub revision: u32,
        pub current: bool,
        #[cfg_attr(test, ts(type = "number"))]
        pub modified: i64,
        /// The parts that differ from the version before, such as `password`. Never the values.
        pub changed: Vec<String>,
    }
}
