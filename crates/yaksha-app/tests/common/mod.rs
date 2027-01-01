//! Shared helpers. Every secret here is invented.
#![allow(dead_code)]

use std::path::{Path, PathBuf};

use tempfile::TempDir;
use yaksha_app::{App, AppError, Code, Dirs, Draft, DraftField, Query, Row, View};
use yaksha_crypto::KdfParams;

pub const PASSWORD: &str = "test only: violet heron 42";
pub const NEW_PASSWORD: &str = "test only: copper otter 77";

pub fn fast() -> KdfParams {
    KdfParams { memory_kib: 65_536, passes: 3, lanes: 4 }
}

pub struct Home {
    pub folder: TempDir,
}

impl Home {
    pub fn new() -> Self {
        Self { folder: tempfile::tempdir().unwrap() }
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.folder.path().join(name)
    }

    /// Starts the app, as if the computer had been restarted.
    pub fn start(&self) -> App {
        App::new(Dirs { data: self.path("data"), config: self.path("config") }, fast).unwrap()
    }

    /// The app with a new open vault, and its recovery key.
    pub fn with_vault(&self) -> (App, String) {
        let mut app = self.start();
        app.create("Home", PASSWORD).unwrap();
        let key = app.pending_key().unwrap().key.to_string();
        app.confirm_key(&key).unwrap();
        (app, key)
    }

    pub fn files(&self, folder: &str) -> Vec<String> {
        names(&self.path(folder))
    }
}

pub fn names(folder: &Path) -> Vec<String> {
    let files = std::fs::read_dir(folder).unwrap();
    let mut names: Vec<_> = files.map(|f| f.unwrap().file_name().into_string().unwrap()).collect();
    names.sort();
    names
}

pub fn login(title: &str) -> Draft {
    Draft {
        id: None,
        revision: 0,
        item_type: "login".into(),
        title: title.into(),
        username: "robin@example.test".into(),
        urls: vec!["https://example.test".into()],
        fields: vec![field("password", "river-Anvil-60", true)],
        notes: String::new().into(),
        favourite: false,
        folder: None,
        tags: vec![],
    }
}

pub fn field(name: &str, value: &str, concealed: bool) -> DraftField {
    DraftField { name: name.into(), value: value.to_owned().into(), concealed }
}

pub fn rows(app: &App, view: View, text: &str) -> Vec<Row> {
    app.browse(&Query { view, text: text.into() }).unwrap().rows
}

pub fn titles(app: &App, view: View, text: &str) -> Vec<String> {
    rows(app, view, text).into_iter().map(|row| row.title).collect()
}

pub fn code<T>(result: Result<T, AppError>) -> Code {
    result.err().unwrap().code
}
