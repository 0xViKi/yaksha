//! What the page may ask for. Each command runs away from the window's thread, because checking
//! a password takes about a second.
//!
//! The page never sends a file path: it names list entries, or asks for a file picker.

use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};

use tauri::{AppHandle, State, WebviewWindow};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;
use yaksha_app::{
    AppError, BackupSource, BackupView, Browse, BrowsersView, Changes, CheckView, Code, CodeView,
    Destination, Draft, Generated, GeneratorOptions, Health, ItemView, KeyCheck, LockReason,
    PastItem, PendingKey, Preferences, Query, Report, Saved, SetupPlaces, SheetRisk, SnapshotView,
    Status, Strength, VersionView, What,
};
use zeroize::Zeroizing;

use crate::window::Shape;
use crate::{Yaksha, browsers, unix_time};

type Result<T> = std::result::Result<T, AppError>;
type Text = Zeroizing<String>;

/// Commands that only pass their arguments to the method of the same name.
macro_rules! forward {
    ($($name:ident($($arg:ident: $type:ty),*) -> $out:ty;)*) => {
        $(
            #[tauri::command(async)]
            pub fn $name(yaksha: State<'_, Yaksha>, $($arg: $type),*) -> Result<$out> {
                yaksha.app().$name($($arg.as_argument()),*)
            }
        )*
    };
}

/// Lends text as text, and passes everything else as it is.
trait AsArgument {
    type Out<'a>
    where
        Self: 'a;
    fn as_argument(&self) -> Self::Out<'_>;
}

macro_rules! lent {
    ($($type:ty => $out:ty),* $(,)?) => {
        $(impl AsArgument for $type {
            type Out<'a> = &'a $out;
            fn as_argument(&self) -> &$out {
                self
            }
        })*
    };
}
macro_rules! copied {
    ($($type:ty),*) => {
        $(impl AsArgument for $type {
            type Out<'a> = $type;
            fn as_argument(&self) -> $type {
                *self
            }
        })*
    };
}
lent!(String => str, Text => str, Query => Query, Draft => Draft, BackupSource => BackupSource);
copied!(bool, usize, u32, Option<u32>);

impl AsArgument for Option<String> {
    type Out<'a> = Option<&'a str>;
    fn as_argument(&self) -> Option<&str> {
        self.as_deref()
    }
}

forward! {
    select_vault(index: usize) -> ();
    forget_vault() -> ();
    setup_places(name: String) -> SetupPlaces;
    create(name: String, password: Text) -> ();
    unlock(password: Text) -> ();
    recover(recovery_key: Text, new_password: Text) -> ();
    pending_key() -> PendingKey;
    check_key(typed: Text) -> KeyCheck;
    confirm_key(typed: Text) -> ();
    remove_moved_file() -> ();
    accept_older_file() -> ();
    destination() -> Option<Destination>;
    change_password(current: Text, new: Text, may_be_known: bool) -> bool;
    set_history_limit(limit: Option<u32>) -> ();
    browse(query: Query) -> Browse;
    health() -> Health;
    item(id: String, revision: Option<u32>) -> ItemView;
    reveal(id: String, revision: Option<u32>, field: usize) -> Text;
    one_time_code(id: String, revision: Option<u32>) -> CodeView;
    edit(id: String) -> Draft;
    save(draft: Draft) -> Saved;
    set_favourite(id: String, favourite: bool) -> ();
    trash(id: String) -> ();
    untrash(id: String) -> ();
    delete_forever(id: String, password: Text, forget: bool) -> ();
    history(id: String) -> Vec<VersionView>;
    restore_version(id: String, revision: u32) -> ();
    create_folder(name: String, parent: Option<String>) -> String;
    rename_folder(id: String, name: String) -> ();
    delete_folder(id: String) -> ();
    remove_place(index: usize) -> ();
    reset_place(index: usize) -> ();
    dismiss_warning(index: usize) -> ();
    snapshots() -> Vec<SnapshotView>;
    snapshot_changes(sequence: u32) -> Changes;
    snapshot_items(sequence: u32) -> Vec<PastItem>;
    bring_back(sequence: u32, id: String) -> String;
    backups() -> Vec<BackupView>;
    picked_snapshots() -> Vec<SnapshotView>;
    test_backup(source: BackupSource, secret: Text, recovery_key: bool) -> Report;
    restore_backup(source: BackupSource, secret: Text, recovery_key: bool) -> Report;
}

#[tauri::command(async)]
pub fn status(yaksha: State<'_, Yaksha>) -> Status {
    yaksha.app().status()
}

#[tauri::command(async)]
pub fn cancel_key(yaksha: State<'_, Yaksha>) {
    yaksha.app().cancel_key();
}

#[tauri::command(async)]
pub fn start_setup(yaksha: State<'_, Yaksha>) {
    yaksha.app().start_setup();
}

/// The user moved the mouse or pressed a key.
#[tauri::command(async)]
pub fn touch(yaksha: State<'_, Yaksha>) {
    yaksha.app().touch();
}

#[tauri::command(async)]
pub fn lock(handle: AppHandle) {
    crate::lock(&handle, LockReason::User);
}

/// The page asks for this once the vault is open, to forget the password that was typed in it.
#[tauri::command(async)]
pub fn start_page_again(handle: AppHandle) {
    crate::start_pages_again(&handle);
}

#[tauri::command(async)]
pub fn quit(handle: AppHandle) {
    crate::quit(&handle);
}

#[tauri::command(async)]
pub fn update_preferences(
    yaksha: State<'_, Yaksha>,
    window: WebviewWindow,
    preferences: Preferences,
) -> Result<()> {
    let hide = preferences.block_screenshots;
    yaksha.app().update_preferences(preferences)?;
    let _ = window.set_content_protected(hide);
    Ok(())
}

/// Fits the window around the locked box, or opens it up for the vault. Returns whether what is
/// behind the window can show through.
#[tauri::command(async)]
pub fn fit_window(
    yaksha: State<'_, Yaksha>,
    shape: State<'_, Shape>,
    window: WebviewWindow,
    size: Option<(f64, f64)>,
    solid: bool,
) -> Result<bool> {
    shape
        .fit(&window, &yaksha.app, size, solid)
        .map_err(|_| AppError::new(Code::Other, "Yaksha couldn't change its window."))?;
    Ok(shape.see_through)
}

#[tauri::command(async)]
pub fn generate(options: GeneratorOptions) -> Result<Generated> {
    yaksha_app::generate(&options)
}

#[tauri::command(async)]
pub fn strength(password: Text) -> Strength {
    yaksha_app::strength(&password)
}

// Browsers

#[tauri::command(async)]
pub fn browsers(handle: AppHandle) -> Result<BrowsersView> {
    browsers::view(&handle)
}

/// Lets a browser start the bridge, or no longer.
#[tauri::command(async)]
pub fn set_browser(
    handle: AppHandle,
    yaksha: State<'_, Yaksha>,
    id: String,
    on: bool,
) -> Result<()> {
    yaksha.app().set_browser(&id, on)?;
    let done = browsers::refresh(&handle);
    if on && done.is_err() {
        // Otherwise the page would show a connection that does not work.
        yaksha.app().set_browser(&id, false)?;
    }
    done
}

#[tauri::command(async)]
pub fn allow_browser(handle: AppHandle, yaksha: State<'_, Yaksha>, code: String) -> Result<()> {
    let done = yaksha.app().allow_browser(&code, unix_time());
    browsers::tell(&handle);
    done
}

#[tauri::command(async)]
pub fn refuse_browser(handle: AppHandle, yaksha: State<'_, Yaksha>) {
    yaksha.app().refuse_browser(unix_time());
    browsers::tell(&handle);
}

/// Saves a login from the generator for a website, which the browser then fills.
#[tauri::command(async)]
pub fn make_login(
    handle: AppHandle,
    yaksha: State<'_, Yaksha>,
    number: u32,
    title: String,
    username: String,
    password: Text,
) -> Result<()> {
    let done = yaksha.app().make_login(number, &title, username, password);
    browsers::saved(&handle);
    done
}

/// Adds the address of a page to a login that belongs to a related one.
#[tauri::command(async)]
pub fn use_here(handle: AppHandle, yaksha: State<'_, Yaksha>, number: u32) -> Result<()> {
    let done = yaksha.app().use_here(number);
    browsers::saved(&handle);
    done
}

#[tauri::command(async)]
pub fn dismiss_wish(handle: AppHandle, yaksha: State<'_, Yaksha>, number: u32) {
    yaksha.app().dismiss_wish(number);
    browsers::tell(&handle);
}

#[tauri::command(async)]
pub fn remove_browser(handle: AppHandle, yaksha: State<'_, Yaksha>, id: String) -> Result<()> {
    let done = yaksha.app().remove_browser(&id);
    browsers::tell(&handle);
    done
}

// Copying. Each returns the seconds until the clipboard is cleared.

#[tauri::command(async)]
pub fn copy_field(
    yaksha: State<'_, Yaksha>,
    id: String,
    revision: Option<u32>,
    field: usize,
) -> Result<Option<u32>> {
    let text = yaksha.app().reveal(&id, revision, field)?;
    yaksha.copy(text)
}

/// For the copy buttons beside each item, which know only its ID.
#[tauri::command(async)]
pub fn copy_item(yaksha: State<'_, Yaksha>, id: String, what: What) -> Result<Option<u32>> {
    let text = yaksha.app().copy_text_of(&id, what)?;
    yaksha.copy(text)
}

/// For text that the page already shows, such as a username or a generated password.
#[tauri::command(async)]
pub fn copy_text(yaksha: State<'_, Yaksha>, text: Text) -> Result<Option<u32>> {
    yaksha.copy(text)
}

// Files, which only the user picks

fn pick_file(handle: &AppHandle, title: &str, kind: &str, ends: &[&str]) -> Option<PathBuf> {
    let dialog = handle.dialog().file().set_title(title).add_filter(kind, ends);
    dialog.blocking_pick_file()?.into_path().ok()
}

#[tauri::command(async)]
pub fn pick_vault(handle: AppHandle, yaksha: State<'_, Yaksha>) -> Result<bool> {
    let Some(path) = pick_file(&handle, "Open a Yaksha vault", "Yaksha vault", &["yaksha"]) else {
        return Ok(false);
    };
    yaksha.app().add_vault(path)?;
    Ok(true)
}

#[tauri::command(async)]
pub fn pick_backup(handle: AppHandle, yaksha: State<'_, Yaksha>) -> bool {
    let ends = ["yaksha", "yaksha-history"];
    let Some(path) = pick_file(&handle, "Choose a backup", "Yaksha backup", &ends) else {
        return false;
    };
    yaksha.app().pick_backup(path);
    true
}

fn pick_folder(handle: &AppHandle, title: &str) -> Option<PathBuf> {
    handle.dialog().file().set_title(title).blocking_pick_folder()?.into_path().ok()
}

#[tauri::command(async)]
pub fn add_place(handle: AppHandle, yaksha: State<'_, Yaksha>) -> Result<bool> {
    let folder = pick_folder(&handle, "Choose a folder for backups");
    let Some(folder) = folder else { return Ok(false) };
    yaksha.app().add_place(folder)?;
    Ok(true)
}

#[tauri::command(async)]
pub fn take_snapshot(yaksha: State<'_, Yaksha>, note: Text) -> Result<()> {
    yaksha.app().take_snapshot(&note, unix_time())
}

/// Checks the app's own history and then the places, which may take a while.
#[tauri::command(async)]
pub fn check_history(yaksha: State<'_, Yaksha>) -> Result<CheckView> {
    let job = yaksha.app().check_history()?;
    Ok(job.run())
}

/// Asks where a new vault or its backups go. Returns whether the user chose something.
#[tauri::command(async)]
pub fn pick_setup_folder(
    handle: AppHandle,
    yaksha: State<'_, Yaksha>,
    backups: bool,
) -> Result<bool> {
    let title =
        if backups { "Choose a folder for backups" } else { "Choose a folder for the vault" };
    let Some(folder) = pick_folder(&handle, title) else { return Ok(false) };
    set_setup_folder(&yaksha, backups, Some(folder))?;
    Ok(true)
}

/// Goes back to Yaksha's own folder.
#[tauri::command(async)]
pub fn reset_setup_folder(yaksha: State<'_, Yaksha>, backups: bool) -> Result<()> {
    set_setup_folder(&yaksha, backups, None)
}

fn set_setup_folder(yaksha: &Yaksha, backups: bool, folder: Option<PathBuf>) -> Result<()> {
    let mut app = yaksha.app();
    if backups { app.set_setup_backups(folder) } else { app.set_setup_vault(folder) }
}

/// Copies the open vault to a folder that the user picks, and works with that file from then on.
#[tauri::command(async)]
pub fn move_vault(handle: AppHandle, yaksha: State<'_, Yaksha>) -> Result<bool> {
    let folder = pick_folder(&handle, "Choose the new folder for the vault");
    let Some(folder) = folder else { return Ok(false) };
    yaksha.app().move_vault(&folder)?;
    Ok(true)
}

/// Saves the recovery key where the user chooses. The file is not encrypted, so a place that
/// gives it away comes back as a risk, and nothing is saved until the page asks again with
/// `anyway`. Returns whether the file is saved.
#[tauri::command(async)]
pub fn save_recovery_sheet(
    handle: AppHandle,
    yaksha: State<'_, Yaksha>,
    anyway: bool,
) -> Result<(bool, Option<SheetRisk>)> {
    let PendingKey { vault_name, key, .. } = yaksha.app().pending_key()?;
    if !anyway {
        let dialog = handle.dialog().file().set_title("Save the recovery key");
        let dialog = dialog.set_file_name("Yaksha recovery key.txt");
        let file = dialog.blocking_save_file().and_then(|file| file.into_path().ok());
        let Some(file) = file else { return Ok((false, None)) };
        if let Some(risk) = yaksha.app().hold_sheet(file)? {
            return Ok((false, Some(risk)));
        }
    }
    let Some(file) = yaksha.app().held_sheet() else { return Ok((false, None)) };
    let sheet = Zeroizing::new(format!(
        "Yaksha recovery key\n\nVault: {vault_name}\n\n{}\n\n\
         Anyone with this key and the vault file can open the vault.\n\
         Keep it away from the computer, such as on a USB stick in a safe place.\n\
         To use it, choose “Forgot your password?” on the lock screen.\n\
         A newer recovery key for this vault replaces this one.\n",
        key.as_str()
    ));
    write_private(&file, sheet.as_bytes())
        .map_err(|_| AppError::new(Code::Other, "Yaksha couldn't save the file there."))?;
    Ok((true, None))
}

/// The user agreed to replace an existing file in the system's window. Other users of the
/// computer can't read the new one.
fn write_private(file: &Path, content: &[u8]) -> std::io::Result<()> {
    let mut options = OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(file)?;
    // A file that was there already keeps its own mode otherwise.
    #[cfg(unix)]
    file.set_permissions(std::os::unix::fs::PermissionsExt::from_mode(0o600))?;
    file.write_all(content)?;
    file.sync_all()
}

/// Opens the system's print window. The page prints only the recovery sheet.
#[tauri::command]
pub fn print_recovery_sheet(window: WebviewWindow) -> Result<()> {
    window.print().map_err(|_| AppError::new(Code::Other, "Yaksha couldn't print this."))
}

// Leaving the app

/// Opens an item's website in the browser. Only web addresses are allowed, because other kinds
/// can start programs.
#[tauri::command(async)]
pub fn open_website(
    handle: AppHandle,
    yaksha: State<'_, Yaksha>,
    id: String,
    index: usize,
) -> Result<()> {
    let item = yaksha.app().item(&id, None)?;
    let url = item.urls.get(index).and_then(|url| web_address(url));
    let refused = || AppError::new(Code::Invalid, "This isn't a web address.");
    open(&handle, &url.ok_or_else(refused)?)
        .map_err(|()| AppError::new(Code::Other, "Yaksha couldn't open your browser."))
}

fn open(handle: &AppHandle, what: &str) -> std::result::Result<(), ()> {
    #[cfg(target_os = "linux")]
    {
        let _ = handle;
        crate::engine::open(what).map_err(|_| ())
    }
    #[cfg(not(target_os = "linux"))]
    handle.opener().open_path(what, None::<&str>).map_err(|_| ())
}

fn web_address(text: &str) -> Option<String> {
    let text = text.trim();
    let whole = if text.contains("://") { text.to_owned() } else { format!("https://{text}") };
    let url = tauri::Url::parse(&whole).ok()?;
    (matches!(url.scheme(), "http" | "https") && url.has_host()).then(|| url.into())
}

/// Shows the vault file in the system's file manager.
#[tauri::command(async)]
pub fn show_vault(handle: AppHandle, yaksha: State<'_, Yaksha>) -> Result<()> {
    let status = yaksha.app().status();
    let vault = status.vaults.get(status.current as usize);
    let file = vault.map_or("", |vault| vault.location.as_str());
    handle.opener().reveal_item_in_dir(file).map_err(|_| no_file_manager())
}

/// Shows a place for backups in the system's file manager.
#[tauri::command(async)]
pub fn show_place(handle: AppHandle, yaksha: State<'_, Yaksha>, index: usize) -> Result<()> {
    let folder = yaksha.app().place_folder(index)?;
    if !folder.is_dir() {
        return Err(no_file_manager());
    }
    open(&handle, &folder.to_string_lossy()).map_err(|()| no_file_manager())
}

fn no_file_manager() -> AppError {
    AppError::new(Code::Other, "Yaksha couldn't open that folder.")
}

#[cfg(test)]
mod tests {
    use super::web_address;

    #[test]
    fn only_web_addresses_open() {
        assert_eq!(web_address("example.test").as_deref(), Some("https://example.test/"));
        assert_eq!(web_address(" http://a.test/x ").as_deref(), Some("http://a.test/x"));
        for bad in ["", "file:///etc/passwd", "javascript:alert(1)", "smb://host/x", "://", "a b"] {
            assert_eq!(web_address(bad), None, "{bad}");
        }
    }
}
