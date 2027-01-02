//! What the icon near the clock says, and where its menu leads.

use serde::Serialize;

use crate::wishes::WishKind;
use crate::{App, AppError, Screen, page_types};

page_types! {
    /// A page that somebody chose outside of the window.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
    #[serde(rename_all = "snake_case")]
    pub enum Destination {
        Search,
        Generator,
        Settings,
        Backups,
    }
}

/// Something that waits for the user.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Attention {
    /// A browser asked something.
    Browser,
    Backups,
    /// Someone or something replaced the vault file with an older one.
    OlderFile,
}

impl Attention {
    /// Whether the vault itself may be in danger.
    pub fn is_critical(self) -> bool {
        self == Self::OlderFile
    }

    /// Names no website, login or folder, because anyone at the screen can read it.
    pub fn text(self) -> &'static str {
        match self {
            Self::Browser => "A browser is waiting for you",
            Self::Backups => "Look at your backups",
            Self::OlderFile => "The vault file is older than expected",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrayView {
    pub unlocked: bool,
    /// Only the most urgent one.
    pub attention: Option<Attention>,
}

impl App {
    pub fn tray(&self) -> TrayView {
        // A browser's question waits while the vault is locked. For a new login, a window is already open.
        let wish = self.browsers.wish.as_ref().is_some_and(|w| w.view.kind != WishKind::NewLogin);
        let attention = if self.open().is_ok_and(|open| open.older_file) {
            Some(Attention::OlderFile)
        } else if wish || self.browsers.pairing.is_some() {
            Some(Attention::Browser)
        } else if self.backup_status().problem.is_some() {
            Some(Attention::Backups)
        } else {
            None
        };
        TrayView { unlocked: matches!(self.screen(), Screen::Open | Screen::ConfirmKey), attention }
    }

    /// Remembers where to go. If the vault is locked, the page goes there once it is open.
    pub fn go_to(&mut self, destination: Option<Destination>) {
        self.destination = destination;
    }

    /// The page asks where to go, once.
    pub fn destination(&mut self) -> Result<Option<Destination>, AppError> {
        self.open()?;
        Ok(self.destination.take())
    }
}
