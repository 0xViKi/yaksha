//! Everything the desktop app does, apart from drawing it.
//!
//! One [`App`] owns the open vault, the timers and the settings. The window only calls its
//! methods. This crate is unaudited: use test data only.
#![forbid(unsafe_code)]

mod app;
mod backup;
mod browser;
mod error;
mod generator;
mod health;
mod history;
mod items;
mod keys;
mod one_time;
mod places;
mod seen;
mod send;
mod settings;
mod throttle;
mod tray;
mod view;
mod wishes;

pub use app::{App, Closing, CopyText, Dirs, LockReason, Notice, Screen, Status, VaultView};
pub use backup::{
    BackupKind, BackupSource, BackupStatus, BackupView, PickedView, PlaceView, Report,
};
pub use browser::{
    AllowedView, BrowserView, BrowsersView, Connection, FilledView, Outcome, PairingView,
};
pub use error::{AppError, Code};
pub use generator::{Generated, GeneratorOptions, Group, LetterCase, Strength, generate, strength};
pub use history::{Change, ChangeView, Changes, Now, PastItem, SnapshotView};
pub use keys::{GroupCheck, KeyCheck, KeyPurpose, PendingKey};
pub use one_time::CodeView;
pub use places::{LookJob, Looked, Place, SetupPlaces, SheetRisk};
pub use send::{CheckJob, CheckView, Found, PlaceCheck, PlaceProblem, SendJob, Sent};
pub use settings::{
    Accent, Density, ExplorerPart, HistoryNotice, ItemsMode, PlaceKind, PlaceWarning, Preferences,
    SidebarWidth, Theme, Widget, WidgetKind, WindowSize,
};
pub use tray::{Attention, Destination, TrayView};
pub use view::{
    Browse, Counts, Draft, DraftField, FieldView, FolderView, Health, ItemView, Query, Row, Saved,
    TagView, VersionView, View, What,
};
pub use wishes::{WishKind, WishView};

/// Derives the TypeScript type when tests run.
macro_rules! page_types {
    ($($(#[$meta:meta])* $vis:vis $kind:ident $name:ident $body:tt)*) => {
        $(
            $(#[$meta])*
            #[cfg_attr(test, derive(ts_rs::TS))]
            #[cfg_attr(test, ts(export, export_to = "../../../apps/desktop/src/bindings/"))]
            $vis $kind $name $body
        )*
    };
}
pub(crate) use page_types;
