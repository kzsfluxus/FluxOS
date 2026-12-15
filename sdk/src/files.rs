//! Shared documents (`files/` on the drive), dialogs and "open with" — ABI v2.
//!
//! Every operation is asynchronous: it returns a [`Pending`] that the app
//! polls once per frame, which fits the immediate-mode style:
//!
//! ```ignore
//! if ui.button("Megnyitás…").clicked() {
//!     self.opening = Some(files::open_dialog(&["txt", "md"], false));
//! }
//! if let Some(done) = self.opening.as_mut().and_then(|p| p.poll()) {
//!     self.opening = None;
//!     if let Ok(paths) = done { self.reading = Some(files::read(&paths[0])); }
//! }
//! ```
//!
//! The runtime feeds host events into [`on_done`] / [`on_changed`]; apps never
//! call those themselves.

use crate::sys;
use std::cell::RefCell;
use std::collections::HashMap;

/// Why an operation failed (ABI v2 status codes).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    NotFound,
    InvalidPath,
    /// The app has no permission for this (see `permissions` in the manifest).
    Denied,
    Exists,
    Io,
    /// The user closed a dialog.
    Cancelled,
    /// The drive was opened read-only.
    ReadOnly,
    /// The vault is closed (and the user did not open it when asked).
    Locked,
    /// A network read reached no answer: offline, refused, or the site does not let FluxOS read it (H1).
    Network,
    Other(i32),
}

impl Error {
    pub(crate) fn from_status(s: i32) -> Self {
        match s {
            -1 => Error::NotFound,
            -2 => Error::InvalidPath,
            -3 => Error::Denied,
            -4 => Error::Exists,
            -5 => Error::Io,
            -6 => Error::Cancelled,
            -7 => Error::ReadOnly,
            -8 => Error::Locked,
            -9 => Error::Network,
            n => Error::Other(n),
        }
    }

    /// Short Hungarian message for status lines.
    pub fn message(&self) -> &'static str {
        match self {
            Error::NotFound => "nem található",
            Error::InvalidPath => "érvénytelen útvonal",
            Error::Denied => "nincs hozzá engedély",
            Error::Exists => "már létezik",
            Error::Io => "írási/olvasási hiba",
            Error::Cancelled => "megszakítva",
            Error::ReadOnly => "a meghajtó csak olvasható",
            Error::Locked => "a széf zárva van",
            Error::Network => "hálózati hiba",
            Error::Other(_) => "ismeretlen hiba",
        }
    }
}

/// One entry of a folder listing.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
    /// Unix time in ms (0 for folders).
    pub modified_ms: f64,
}

thread_local! {
    static DONE: RefCell<HashMap<u32, (i32, Vec<u8>)>> = RefCell::new(HashMap::new());
    static CHANGED: RefCell<bool> = const { RefCell::new(false) };
    static DROPS: RefCell<Vec<Drop>> = const { RefCell::new(Vec::new()) };
}

/// Files and folders dropped onto the window, waiting in the host (see [`import_drop`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Drop {
    pub id: u32,
    /// Number of files and folders inside (all levels).
    pub count: u32,
}

/// Host event DROP (11). Called by the runtime.
#[doc(hidden)]
pub fn on_drop(id: u32, count: u32) {
    DROPS.with(|d| d.borrow_mut().push(Drop { id, count }));
}

/// Drops since the last call. The host keeps each one for two minutes.
pub fn take_drops() -> Vec<Drop> {
    DROPS.with(|d| std::mem::take(&mut *d.borrow_mut()))
}

/// Host event FILES_DONE (9): collect the result. Called by the runtime.
#[doc(hidden)]
pub fn on_done(id: u32, status: i32, len: u32) {
    let data = if len > 0 { sys::files_take(id) } else { Vec::new() };
    DONE.with(|d| d.borrow_mut().insert(id, (status, data)));
}

/// Host event FILES_CHANGED (10). Called by the runtime.
#[doc(hidden)]
pub fn on_changed() {
    CHANGED.with(|c| *c.borrow_mut() = true);
}

/// True once after files/ changed (from any app); use it to refresh listings.
pub fn take_changed() -> bool {
    CHANGED.with(|c| std::mem::take(&mut *c.borrow_mut()))
}

#[cfg(not(any(target_arch = "wasm32", fluxos_wasm_check)))]
fn pump_native() {
    for (id, status, data) in sys::take_completed() {
        DONE.with(|d| d.borrow_mut().insert(id, (status, data)));
    }
}

/// An operation in flight. Poll it every frame until it yields a result.
#[must_use = "poll the Pending to get the result"]
pub struct Pending<T> {
    id: u32,
    parse: fn(Vec<u8>) -> T,
    finished: bool,
    /// Refused before it reached the host.
    early: Option<Error>,
}

impl<T> Pending<T> {
    pub(crate) fn new(id: u32, parse: fn(Vec<u8>) -> T) -> Self {
        Pending { id, parse, finished: false, early: None }
    }

    /// A request refused at once: its first poll gives this error.
    pub(crate) fn failed(e: Error) -> Self {
        Pending { id: 0, parse: |_| unreachable!("a failed request has no result"), finished: false, early: Some(e) }
    }

    /// `Some` exactly once, when the host has answered.
    pub fn poll(&mut self) -> Option<Result<T, Error>> {
        if self.finished {
            return None;
        }
        if let Some(e) = self.early.take() {
            self.finished = true;
            return Some(Err(e));
        }
        #[cfg(not(any(target_arch = "wasm32", fluxos_wasm_check)))]
        pump_native();
        let (status, data) = DONE.with(|d| d.borrow_mut().remove(&self.id))?;
        self.finished = true;
        Some(if status == 0 { Ok((self.parse)(data)) } else { Err(Error::from_status(status)) })
    }

    pub fn is_finished(&self) -> bool {
        self.finished
    }
}

fn unit(_: Vec<u8>) {}
fn bytes(d: Vec<u8>) -> Vec<u8> {
    d
}
fn text(d: Vec<u8>) -> String {
    String::from_utf8_lossy(&d).into_owned()
}
fn lines(d: Vec<u8>) -> Vec<String> {
    text(d).lines().filter(|l| !l.is_empty()).map(str::to_string).collect()
}

/// Parses the ABI listing format: `<d|f>\t<size>\t<mtime ms>\t<name>\n`.
pub fn parse_listing(d: Vec<u8>) -> Vec<Entry> {
    text(d)
        .lines()
        .filter_map(|l| {
            let mut it = l.splitn(4, '\t');
            let kind = it.next()?;
            let size = it.next()?.parse().ok()?;
            let modified_ms = it.next()?.parse().ok()?;
            let name = it.next()?.to_string();
            Some(Entry { name, is_dir: kind == "d", size, modified_ms })
        })
        .collect()
}

fn first_entry(d: Vec<u8>) -> Entry {
    parse_listing(d).into_iter().next().unwrap_or(Entry { name: String::new(), is_dir: false, size: 0, modified_ms: 0.0 })
}

fn request<T>(op: u32, a: &str, b: &[u8], parse: fn(Vec<u8>) -> T) -> Pending<T> {
    Pending::new(sys::files_request(op, a, b), parse)
}

/// Reads a whole file.
pub fn read(path: &str) -> Pending<Vec<u8>> {
    request(1, path, &[], bytes)
}

/// Reads part of a file: `len` bytes (at most 16 MiB) from `offset`; a negative
/// offset counts from the end (`-128` for an ID3v1 tag). Near the end it returns
/// fewer bytes. For large files whose head or tail is enough (tags, headers).
pub fn read_range(path: &str, offset: i64, len: u32) -> Pending<Vec<u8>> {
    request(20, path, format!("{offset}:{len}").as_bytes(), bytes)
}

/// Reads a whole file as (lossy) UTF-8.
pub fn read_string(path: &str) -> Pending<String> {
    request(1, path, &[], text)
}

/// Creates or replaces a file (parent folders are created as needed).
pub fn write(path: &str, data: &[u8]) -> Pending<()> {
    request(2, path, data, unit)
}

/// Lists a folder; `""` is the root of files/.
pub fn list(dir: &str) -> Pending<Vec<Entry>> {
    request(3, dir, &[], parse_listing)
}

pub fn stat(path: &str) -> Pending<Entry> {
    request(4, path, &[], first_entry)
}

pub fn mkdir(path: &str) -> Pending<()> {
    request(5, path, &[], unit)
}

/// Moves or renames a file or folder.
pub fn rename(from: &str, to: &str) -> Pending<()> {
    request(6, from, to.as_bytes(), unit)
}

pub fn copy(from: &str, to: &str) -> Pending<()> {
    request(7, from, to.as_bytes(), unit)
}

/// Moves to the trash; yields the new path inside `.lomtar/`. Needs `files:manage`.
pub fn trash(path: &str) -> Pending<String> {
    request(8, path, &[], text)
}

/// Permanently deletes everything in the trash, after the host asks the user.
/// Needs `files:manage`; yields `Cancelled` if the user declines.
pub fn empty_trash() -> Pending<()> {
    request(9, "", &[], unit)
}

/// The computer's Downloads folder, when attached: its paths start with this
/// (`"@downloads/report.pdf"`). Read-only: files can be read, listed and copied out.
pub const DOWNLOADS: &str = "@downloads";

/// Whether a path is in the attached Downloads folder.
pub fn in_downloads(path: &str) -> bool {
    path == DOWNLOADS || path.starts_with("@downloads/")
}

/// Asks the user (in a host dialog, then the browser's folder picker) to attach the
/// computer's Downloads folder, read-only. Yields the folder's name; `Cancelled` if
/// the user said no. Listing `DOWNLOADS` answers `NotFound` while nothing is attached.
pub fn attach_downloads() -> Pending<String> {
    request(11, "", &[], text)
}

/// Forgets the attached Downloads folder (nothing in it changes).
pub fn detach_downloads() -> Pending<()> {
    request(12, "", &[], unit)
}

/// The encrypted vault (Z2c): "@vault/…" paths while it is open. Apps that manage
/// files (`files:manage`) see all of it; others only the vault files the user picked
/// for them in a dialog or opened from the Files app.
pub const VAULT: &str = "@vault";

/// Whether a path is in the vault.
pub fn in_vault(path: &str) -> bool {
    path == VAULT || path.starts_with("@vault/")
}

/// The app's own data inside the vault (J1): "@secret/…" paths, with the
/// `vault:data` permission. Only this app reaches them, and only while the vault is
/// open (the host offers to open it on access, else `Locked`; no vault: `NotFound`).
/// READ, RANGE_READ, WRITE, LIST, STAT, MKDIR, MOVE and COPY (within it) and TRASH
/// (deletes for good) work; the folder is in backups with the vault, encrypted.
pub const SECRET: &str = "@secret";

/// A path in the app's own vault data.
pub fn secret(rel: &str) -> String {
    format!("{SECRET}/{rel}")
}

/// Whether there is a vault on the drive, and whether it is open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VaultStatus {
    None,
    Locked,
    Unlocked,
}

/// The vault's state (`files:manage`).
pub fn vault_status() -> Pending<VaultStatus> {
    request(15, "", &[], |d| match d.as_slice() {
        b"unlocked" => VaultStatus::Unlocked,
        b"locked" => VaultStatus::Locked,
        _ => VaultStatus::None,
    })
}

/// Makes a vault: the host asks for the password and shows the recovery code (`files:manage`).
pub fn vault_create() -> Pending<()> {
    request(16, "", &[], unit)
}

/// Opens the vault: the host asks for the password (or the recovery code).
pub fn vault_unlock() -> Pending<()> {
    request(17, "", &[], unit)
}

/// Closes the vault (it also closes by itself after a while without use).
pub fn vault_lock() -> Pending<()> {
    request(18, "", &[], unit)
}

/// Changes the vault's password (the host asks for the old and the new one).
pub fn vault_change_password() -> Pending<()> {
    request(19, "", &[], unit)
}

/// A finished backup: the zip file's name, and how many files (and bytes) went in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Backup {
    pub file: String,
    pub files: u64,
    pub bytes: u64,
}

/// A finished restore: the new folder the documents went into, how many files, and which
/// apps got their data back (and which were left alone, having data already or running).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Restore {
    pub folder: String,
    pub files: u64,
    pub apps: Vec<String>,
    pub skipped_apps: Vec<String>,
    /// The backup's vault: restored (the drive had none), skipped (it has one), or none in the backup.
    pub vault: RestoredVault,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RestoredVault {
    None,
    Restored,
    Skipped,
}

fn backup_result(d: Vec<u8>) -> Backup {
    let t = String::from_utf8_lossy(&d);
    let mut l = t.split('\n');
    Backup { file: l.next().unwrap_or("").into(), files: l.next().and_then(|x| x.parse().ok()).unwrap_or(0), bytes: l.next().and_then(|x| x.parse().ok()).unwrap_or(0) }
}

fn restore_result(d: Vec<u8>) -> Restore {
    let t = String::from_utf8_lossy(&d);
    let mut l = t.split('\n');
    let list = |x: Option<&str>| x.unwrap_or("").split(',').filter(|a| !a.is_empty()).map(String::from).collect();
    Restore {
        folder: l.next().unwrap_or("").into(),
        files: l.next().and_then(|x| x.parse().ok()).unwrap_or(0),
        apps: list(l.next()),
        skipped_apps: list(l.next()),
        vault: match l.next() {
            Some("restored") => RestoredVault::Restored,
            Some("skipped") => RestoredVault::Skipped,
            _ => RestoredVault::None,
        },
    }
}

/// Backs up the whole FluxOS folder (documents without the bin, and every app's data)
/// into a zip on the computer (`system:backup`). The host asks the user first, then
/// where to save; `Cancelled` if they say no.
pub fn backup() -> Pending<Backup> {
    request(13, "", &[], backup_result)
}

/// Restores a backup zip the user picks (`system:backup`), overwriting nothing: the
/// documents go into a new folder, app data only where an app has none yet.
pub fn restore_backup() -> Pending<Restore> {
    request(14, "", &[], restore_result)
}

/// Copies a drop into `folder` ("" = the root of files/), keeping the folder
/// structure; names already taken get " (2)", " (3)"… Yields the paths of the
/// top-level items written. Needs `files:write`.
pub fn import_drop(folder: &str, drop_id: u32) -> Pending<Vec<String>> {
    request(10, folder, drop_id.to_string().as_bytes(), lines)
}

/// The host's open dialog. `filter` holds extensions without dots (empty = all).
/// The chosen files become readable and writable for this app.
pub fn open_dialog(filter: &[&str], multi: bool) -> Pending<Vec<String>> {
    Pending::new(sys::dialog_open(&filter.join(","), multi), lines)
}

/// The host's save dialog; yields the chosen path (which becomes writable).
pub fn save_dialog(suggested_name: &str, filter: &[&str]) -> Pending<String> {
    Pending::new(sys::dialog_save(suggested_name, &filter.join(",")), text)
}

/// Opens a file in the app associated with its extension.
pub fn open_with(path: &str) -> Result<(), Error> {
    match sys::open_with(path) {
        0 => Ok(()),
        s => Err(Error::from_status(s)),
    }
}

/// Hands files (or folders) of files/ to the computer as a browser download
/// (`files:export`). One file goes as it is; a folder or several items as a zip.
pub fn export(paths: &[&str]) -> Result<(), Error> {
    match sys::file_export(&paths.join("\n")) {
        0 => Ok(()),
        s => Err(Error::from_status(s)),
    }
}

/// What [`show_in_browser`] can open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shown {
    Pdf,
    Png,
    Jpeg,
    Text,
}

impl Shown {
    fn mime(self) -> &'static str {
        match self {
            Shown::Pdf => "application/pdf",
            Shown::Png => "image/png",
            Shown::Jpeg => "image/jpeg",
            Shown::Text => "text/plain",
        }
    }
}

/// Opens bytes in a new browser tab (`files:export`): a PDF in the browser's viewer, say.
pub fn show_in_browser(bytes: &[u8], kind: Shown) -> Result<(), Error> {
    match sys::browser_show(bytes, kind.mime(), false) {
        0 => Ok(()),
        s => Err(Error::from_status(s)),
    }
}

/// Opens the browser's print dialog for bytes (`files:export`), typically a PDF.
pub fn print(bytes: &[u8], kind: Shown) -> Result<(), Error> {
    match sys::browser_show(bytes, kind.mime(), true) {
        0 => Ok(()),
        s => Err(Error::from_status(s)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn own_vault_data_needs_the_open_vault() {
        sys::test_vault(0);
        assert_eq!(wait(read(&secret("x.tsv"))).err(), Some(Error::NotFound), "no vault");
        sys::test_vault(1);
        assert_eq!(wait(write(&secret("x.tsv"), b"a")).err(), Some(Error::Locked), "closed");
        sys::test_vault(2);
        wait(write(&secret("x.tsv"), b"titok")).unwrap();
        assert_eq!(wait(read(&secret("x.tsv"))).unwrap(), b"titok");
        sys::clipboard_secret("jelszó");
        assert!(sys::test_clipboard_secret() && sys::test_clipboard() == "jelszó");
        sys::clipboard_set("más");
        assert!(!sys::test_clipboard_secret());
    }

    #[test]
    fn vault_requests() {
        sys::test_vault(0);
        assert_eq!(wait(vault_status()).unwrap(), VaultStatus::None);
        assert_eq!(wait(read("@vault/titok.txt")).err(), Some(Error::NotFound));
        sys::test_vault_answer(-6);
        assert_eq!(wait(vault_create()).err(), Some(Error::Cancelled));
        sys::test_vault_answer(0);
        wait(vault_create()).unwrap();
        assert_eq!(wait(vault_status()).unwrap(), VaultStatus::Unlocked);
        wait(write("@vault/titok.txt", b"psszt")).unwrap();
        wait(vault_lock()).unwrap();
        assert_eq!(wait(vault_status()).unwrap(), VaultStatus::Locked);
        assert_eq!(wait(read("@vault/titok.txt")).err(), Some(Error::Locked));
        wait(vault_unlock()).unwrap();
        assert_eq!(wait(read("@vault/titok.txt")).unwrap(), b"psszt");
        assert!(in_vault("@vault/a") && in_vault(VAULT) && !in_vault("@vaultx"));
        sys::test_vault(0);
    }

    #[test]
    fn backup_and_restore_answers() {
        sys::test_backup_denied(false);
        sys::test_put_shared("jegyzet.txt", b"abc");
        let b = wait(backup()).unwrap();
        assert!(b.file.ends_with(".zip") && b.files >= 1 && b.bytes >= 3, "{b:?}");
        sys::test_restore_answer(None);
        assert_eq!(wait(restore_backup()).err(), Some(Error::Cancelled));
        sys::test_restore_answer(Some("Visszaállítás 2026-12-13\n12\ncalendar,editor\nphoto"));
        let r = wait(restore_backup()).unwrap();
        assert_eq!((r.folder.as_str(), r.files), ("Visszaállítás 2026-12-13", 12));
        assert_eq!((r.apps, r.skipped_apps), (vec!["calendar".to_string(), "editor".to_string()], vec!["photo".to_string()]));
        sys::test_backup_denied(true);
        assert_eq!(wait(backup()).err(), Some(Error::Denied));
        sys::test_backup_denied(false);
    }

    #[test]
    fn downloads_folder_is_attached_and_read_only() {
        sys::test_put_shared("@downloads/jegyzék.pdf", b"%PDF");
        sys::test_downloads_attached(false);
        assert_eq!(wait(list(DOWNLOADS)).err(), Some(Error::NotFound), "not attached yet");
        sys::test_downloads_answer(-6);
        assert_eq!(wait(attach_downloads()).err(), Some(Error::Cancelled));
        sys::test_downloads_answer(0);
        assert_eq!(wait(attach_downloads()).ok().as_deref(), Some("Downloads"));
        assert_eq!(wait(list(DOWNLOADS)).unwrap().len(), 1);
        assert_eq!(wait(read("@downloads/jegyzék.pdf")).unwrap(), b"%PDF");
        assert_eq!(wait(write("@downloads/új.txt", b"x")).err(), Some(Error::ReadOnly));
        assert_eq!(wait(rename("@downloads/jegyzék.pdf", "Dokumentumok/jegyzék.pdf")).err(), Some(Error::ReadOnly), "nothing moves out");
        assert_eq!(wait(copy("@downloads/jegyzék.pdf", "Dokumentumok/jegyzék.pdf")), Ok(()), "copies are fine");
        assert!(in_downloads("@downloads/a") && in_downloads(DOWNLOADS) && !in_downloads("@downloadsx"));
        assert_eq!(wait(detach_downloads()), Ok(()));
        assert_eq!(wait(list(DOWNLOADS)).err(), Some(Error::NotFound));
    }

    #[test]
    fn export_and_show_go_to_the_host() {
        sys::test_put_shared("Dokumentumok/a.txt", b"x");
        sys::test_put_shared("Képek/b.png", b"p");
        assert_eq!(export(&["Dokumentumok/a.txt", "Képek"]), Ok(()));
        assert_eq!(sys::test_exported(), ["Dokumentumok/a.txt", "Képek"]);
        assert_eq!(export(&["nincs.txt"]), Err(Error::NotFound));
        assert_eq!(print(b"%PDF-", Shown::Pdf), Ok(()));
        assert_eq!(show_in_browser(b"hello", Shown::Text), Ok(()));
        assert_eq!(sys::test_shown(), [("application/pdf".to_string(), true, 5), ("text/plain".to_string(), false, 5)]);
        sys::test_export_denied(true);
        assert_eq!(export(&["Dokumentumok/a.txt"]), Err(Error::Denied));
        assert_eq!(print(b"x", Shown::Pdf), Err(Error::Denied));
        sys::test_export_denied(false);
    }

    fn wait<T>(mut p: Pending<T>) -> Result<T, Error> {
        let r = p.poll().expect("native stub answers at once");
        assert!(p.poll().is_none(), "a result is delivered once");
        r
    }

    #[test]
    fn listing_format() {
        let l = parse_listing(b"d\t0\t0\tdocs\nf\t12\t1765000000000\t\xc3\xa1rv\xc3\xadz.txt\n".to_vec());
        assert_eq!(l.len(), 2);
        assert!(l[0].is_dir && l[0].name == "docs");
        assert_eq!((l[1].name.as_str(), l[1].size), ("árvíz.txt", 12));
        assert_eq!(l[1].modified_ms, 1_765_000_000_000.0);
    }

    #[test]
    fn roundtrip_through_stub() {
        sys::test_put_shared("docs/a.txt", b"alma");
        assert_eq!(wait(read_string("docs/a.txt")).unwrap(), "alma");
        assert_eq!(wait(read("nincs")).unwrap_err(), Error::NotFound);
        wait(write("docs/új.txt", "szia".as_bytes())).unwrap();
        let root = wait(list("")).unwrap();
        assert!(root.iter().any(|e| e.is_dir && e.name == "docs"));
        let docs = wait(list("docs")).unwrap();
        assert_eq!(docs.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), vec!["a.txt", "új.txt"]);
        assert_eq!(wait(stat("docs/a.txt")).unwrap().size, 4);
        wait(rename("docs/új.txt", "docs/b.txt")).unwrap();
        assert_eq!(wait(copy("docs/a.txt", "docs/b.txt")).unwrap_err(), Error::Exists);
        assert!(wait(trash("docs/a.txt")).unwrap().starts_with(".lomtar/"));
        assert_eq!(wait(open_dialog(&["txt"], false)).unwrap_err(), Error::Cancelled);
    }

    #[test]
    fn changed_flag_is_taken_once() {
        on_changed();
        assert!(take_changed());
        assert!(!take_changed());
    }
}
