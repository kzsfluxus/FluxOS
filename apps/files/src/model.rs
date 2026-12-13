//! File manager state machine over the asynchronous files API.
//!
//! The UI calls actions (navigate, paste, trash, …) and [`Model::update`] once
//! per frame; operations run in the host and the listing refreshes when they
//! finish or when another app changes files/.

use fluxos_egui::{t, tf, FileErrorText};
use fluxos_egui::data;
use fluxos_egui::files::{self, Entry, Error, Pending, VaultStatus};
use std::collections::{BTreeMap, BTreeSet};

pub const TRASH: &str = ".lomtar";
const TRASH_INDEX: &str = "trash-index.tsv";
pub const PREVIEW_MAX_BYTES: u64 = 8 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    Documents,
    Trash,
    /// The computer's Downloads folder, attached read-only ("@downloads/…").
    Downloads,
    /// The encrypted vault ("@vault/…"), while it is open.
    Vault,
}

/// What a vault request was for (for the status line when it ends).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VaultAction {
    Create,
    Unlock,
    Lock,
    Password,
}

/// Which place a folder path is in.
pub fn place_of(dir: &str) -> Place {
    if dir == TRASH || dir.starts_with(".lomtar/") {
        Place::Trash
    } else if files::in_downloads(dir) {
        Place::Downloads
    } else if files::in_vault(dir) {
        Place::Vault
    } else {
        Place::Documents
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortKey {
    Name,
    Size,
    Modified,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Clip {
    pub paths: Vec<String>,
    pub cut: bool,
}

pub enum PreviewData {
    Loading,
    Text(String),
    Image { width: usize, height: usize, rgba: Vec<u8> },
    TooLarge,
    Unsupported,
    Failed(String),
}

pub struct Preview {
    pub path: String,
    pub data: PreviewData,
    /// Bumped when the content changes, so the UI re-uploads its texture.
    pub generation: u64,
}

enum Job {
    Unit { what: String, op: Pending<()>, after: AfterUnit },
    Trash { original: String, op: Pending<String> },
    Preview { path: String, op: Pending<Vec<u8>> },
    Import { op: Pending<Vec<String>> },
    /// Read to open in a browser tab (a PDF, picture or text file).
    Show { name: String, kind: files::Shown, op: Pending<Vec<u8>> },
}

enum Done {
    Unit(Result<(), Error>),
    Trash(Result<String, Error>),
    Preview(Result<Vec<u8>, Error>),
    Import(Result<Vec<String>, Error>),
    Show(Result<Vec<u8>, Error>),
}

enum AfterUnit {
    Nothing,
    /// A restore finished: forget the trash index entry.
    Restored(String),
}

pub struct Model {
    pub place: Place,
    /// Current folder relative to files/ ("" is the root). In the trash it is ".lomtar".
    pub dir: String,
    pub entries: Vec<Entry>,
    pub selected: BTreeSet<String>,
    pub sort: (SortKey, bool),
    pub clipboard: Option<Clip>,
    pub status: String,
    /// The Downloads place is shown but no folder is attached (or the browser no longer allows it).
    pub downloads_missing: bool,
    /// The attach request in flight.
    attaching: Option<Pending<String>>,
    /// Whether there is a vault and whether it is open (asked at start and on FILES_CHANGED).
    pub vault: VaultStatus,
    vault_status: Option<Pending<VaultStatus>>,
    vault_action: Option<(VaultAction, Pending<()>)>,
    pub busy: bool,
    pub preview: Option<Preview>,
    back: Vec<String>,
    listing: Option<(String, Pending<Vec<Entry>>)>,
    jobs: Vec<Job>,
    refresh_after_jobs: bool,
    /// Trash path → where it came from (only for items trashed by this app).
    pub trash_index: BTreeMap<String, String>,
    generation: u64,
    /// "Tömörítés zip-be" in progress.
    pub compress: Option<crate::compress::Compress>,
}

pub fn join(dir: &str, name: &str) -> String {
    if dir.is_empty() {
        name.to_string()
    } else {
        format!("{dir}/{name}")
    }
}

pub fn base_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

pub fn parent(path: &str) -> &str {
    path.rsplit_once('/').map(|(p, _)| p).unwrap_or("")
}

pub fn extension(name: &str) -> String {
    match name.rfind('.') {
        Some(i) if i > 0 => name[i + 1..].to_lowercase(),
        _ => String::new(),
    }
}

/// `"1765000000000-levél.txt"` → `"levél.txt"`.
pub fn trash_display_name(name: &str) -> &str {
    match name.split_once('-') {
        Some((ts, rest)) if !ts.is_empty() && ts.chars().all(|c| c.is_ascii_digit()) => rest,
        _ => name,
    }
}

/// A name not in `taken`: "a.txt", "a (2).txt", "a (3).txt", …
pub fn unique_name(wanted: &str, taken: &BTreeSet<String>) -> String {
    if !taken.contains(wanted) {
        return wanted.to_string();
    }
    let (stem, ext) = match wanted.rfind('.') {
        Some(i) if i > 0 => (&wanted[..i], &wanted[i..]),
        _ => (wanted, ""),
    };
    (2..).map(|n| format!("{stem} ({n}){ext}")).find(|c| !taken.contains(c)).expect("some name is free")
}

/// Checks a user-typed file or folder name.
pub fn valid_name(name: &str) -> Result<&str, &'static str> {
    let n = name.trim();
    if n.is_empty() {
        Err(t("A név nem lehet üres."))
    } else if n.contains('/') || n.contains('\\') {
        Err(t("A név nem tartalmazhat / vagy \\ jelet."))
    } else if n == "." || n == ".." {
        Err(t("Ez a név nem használható."))
    } else if n == TRASH {
        Err(t("Ez a név a lomtárnak van fenntartva."))
    } else {
        Ok(n)
    }
}

impl Model {
    pub fn new() -> Self {
        let mut m = Model {
            place: Place::Documents,
            dir: String::new(),
            entries: Vec::new(),
            selected: BTreeSet::new(),
            sort: (SortKey::Name, true),
            clipboard: None,
            status: String::new(),
            downloads_missing: false,
            attaching: None,
            vault: VaultStatus::None,
            vault_status: Some(files::vault_status()),
            vault_action: None,
            busy: false,
            preview: None,
            back: Vec::new(),
            listing: None,
            jobs: Vec::new(),
            refresh_after_jobs: false,
            trash_index: BTreeMap::new(),
            generation: 0,
            compress: None,
        };
        m.load_trash_index();
        m.refresh();
        m
    }

    fn load_trash_index(&mut self) {
        if let Some(t) = data::read_string(TRASH_INDEX) {
            self.trash_index = t.lines().filter_map(|l| l.split_once('\t')).map(|(a, b)| (a.to_string(), b.to_string())).collect();
        }
    }

    fn save_trash_index(&self) {
        let t: String = self.trash_index.iter().map(|(a, b)| format!("{a}\t{b}\n")).collect();
        let _ = data::write(TRASH_INDEX, t.as_bytes());
    }

    // --- navigation ---------------------------------------------------------

    pub fn refresh(&mut self) {
        // A closed (or missing) vault is not listed: the place offers to open (or make) it.
        if self.place == Place::Vault && self.vault != VaultStatus::Unlocked {
            self.listing = None;
            self.entries.clear();
            return;
        }
        self.listing = Some((self.dir.clone(), files::list(&self.dir)));
    }

    pub fn open_place(&mut self, place: Place) {
        if self.place == place && (place != Place::Documents || self.dir.is_empty()) && place != Place::Downloads && place != Place::Vault {
            return;
        }
        self.back.push(self.dir.clone());
        self.place = place;
        self.dir = match place {
            Place::Trash => TRASH.into(),
            Place::Downloads => files::DOWNLOADS.into(),
            Place::Vault => files::VAULT.into(),
            Place::Documents => String::new(),
        };
        self.after_navigate();
    }

    pub fn navigate(&mut self, dir: &str) {
        if dir == self.dir {
            return;
        }
        self.back.push(self.dir.clone());
        self.dir = dir.to_string();
        self.place = place_of(dir);
        self.after_navigate();
    }

    pub fn up(&mut self) {
        if !self.dir.is_empty() && self.dir != TRASH && self.dir != files::DOWNLOADS && self.dir != files::VAULT {
            let p = parent(&self.dir).to_string();
            self.navigate(&p);
        }
    }

    pub fn go_back(&mut self) {
        if let Some(d) = self.back.pop() {
            self.dir = d;
            self.place = place_of(&self.dir);
            self.after_navigate();
        }
    }

    pub fn can_go_back(&self) -> bool {
        !self.back.is_empty()
    }

    fn after_navigate(&mut self) {
        self.selected.clear();
        self.entries.clear();
        self.preview = None;
        self.refresh();
    }

    /// Breadcrumb: (label, path) from the root to the current folder.
    pub fn crumbs(&self) -> Vec<(String, String)> {
        if self.place == Place::Trash {
            return vec![(t("Lomtár").into(), TRASH.into())];
        }
        let (root, rest) = if self.place == Place::Downloads {
            ((t("Letöltések").to_string(), files::DOWNLOADS.to_string()), self.dir.strip_prefix(files::DOWNLOADS).unwrap_or("").to_string())
        } else if self.place == Place::Vault {
            ((t("Széf").to_string(), files::VAULT.to_string()), self.dir.strip_prefix(files::VAULT).unwrap_or("").to_string())
        } else {
            ((t("Dokumentumok").to_string(), String::new()), self.dir.clone())
        };
        let mut v = vec![root.clone()];
        let mut acc = root.1;
        for part in rest.split('/').filter(|p| !p.is_empty()) {
            acc = join(&acc, part);
            v.push((part.to_string(), acc.clone()));
        }
        v
    }

    // --- selection ----------------------------------------------------------

    pub fn click(&mut self, name: &str, additive: bool) {
        if additive {
            if !self.selected.remove(name) {
                self.selected.insert(name.to_string());
            }
        } else {
            self.selected.clear();
            self.selected.insert(name.to_string());
        }
        self.update_preview_target();
    }

    pub fn select_all(&mut self) {
        self.selected = self.entries.iter().map(|e| e.name.clone()).collect();
        self.update_preview_target();
    }

    pub fn selected_paths(&self) -> Vec<String> {
        self.selected.iter().map(|n| join(&self.dir, n)).collect()
    }

    pub fn single_selected_file(&self) -> Option<&Entry> {
        if self.selected.len() != 1 {
            return None;
        }
        let name = self.selected.iter().next()?;
        self.entries.iter().find(|e| &e.name == name && !e.is_dir)
    }

    fn names(&self) -> BTreeSet<String> {
        self.entries.iter().map(|e| e.name.clone()).collect()
    }

    // --- actions ------------------------------------------------------------

    fn job(&mut self, what: String, op: Pending<()>) {
        self.jobs.push(Job::Unit { what, op, after: AfterUnit::Nothing });
        self.refresh_after_jobs = true;
    }

    pub fn mkdir(&mut self, name: &str) -> Result<(), &'static str> {
        if self.place == Place::Downloads {
            return Err(t("A Letöltések mappa csak olvasható."));
        }
        let name = valid_name(name)?;
        if self.names().contains(name) {
            return Err(t("Már van ilyen nevű elem."));
        }
        let path = join(&self.dir, name);
        self.job(tf("Mappa létrehozása: {0}", &[&name]), files::mkdir(&path));
        Ok(())
    }

    pub fn rename(&mut self, old: &str, new: &str) -> Result<(), &'static str> {
        if self.place == Place::Downloads {
            return Err(t("A Letöltések mappa csak olvasható."));
        }
        let new = valid_name(new)?;
        if new == old {
            return Ok(());
        }
        if self.names().contains(new) {
            return Err(t("Már van ilyen nevű elem."));
        }
        let (from, to) = (join(&self.dir, old), join(&self.dir, new));
        self.job(tf("Átnevezés: {0} → {1}", &[&old, &new]), files::rename(&from, &to));
        self.selected = [new.to_string()].into();
        Ok(())
    }

    pub fn copy_selection(&mut self, cut: bool) {
        if self.place == Place::Trash || self.selected.is_empty() {
            return;
        }
        if cut && self.place == Place::Downloads {
            self.status = t("A Letöltések mappa csak olvasható: innen csak másolni lehet.").into();
            return;
        }
        let n = self.selected.len();
        self.clipboard = Some(Clip { paths: self.selected_paths(), cut });
        self.status = tf("{0} elem a vágólapon ({1})", &[&n, &(if cut { t("kivágás") } else { t("másolás") })]);
        if self.place == Place::Vault {
            self.status += " — ";
            self.status += t("a széfen kívül titkosítatlan lesz");
        }
    }

    pub fn paste(&mut self) {
        let Some(clip) = self.clipboard.clone() else { return };
        if self.place == Place::Trash {
            return;
        }
        if self.place == Place::Downloads {
            self.status = t("A Letöltések mappa csak olvasható: a Dokumentumok közé illeszd be.").into();
            return;
        }
        let mut taken = self.names();
        for src in &clip.paths {
            let name = base_name(src).to_string();
            if clip.cut && parent(src) == self.dir {
                continue; // cut + paste into the same folder: nothing to do
            }
            if join(&self.dir, &name).starts_with(&format!("{src}/")) || self.dir == *src {
                self.status = t("Egy mappát nem lehet önmagába másolni.").into();
                continue;
            }
            let target_name = unique_name(&name, &taken);
            taken.insert(target_name.clone());
            let dst = join(&self.dir, &target_name);
            if clip.cut {
                self.job(tf("Áthelyezés: {0}", &[&name]), files::rename(src, &dst));
            } else {
                self.job(tf("Másolás: {0}", &[&name]), files::copy(src, &dst));
            }
        }
        if clip.cut {
            self.clipboard = None;
        }
    }

    pub fn trash_selection(&mut self) {
        if self.place != Place::Documents {
            return;
        }
        for path in self.selected_paths() {
            self.jobs.push(Job::Trash { original: path.clone(), op: files::trash(&path) });
        }
        self.refresh_after_jobs = true;
        self.selected.clear();
        self.preview = None;
    }

    /// Deletes the selected vault items for good (the UI asks first: the vault has no bin).
    pub fn delete_selection_for_good(&mut self) {
        if self.place != Place::Vault {
            return;
        }
        for path in self.selected_paths() {
            self.jobs.push(Job::Trash { original: path.clone(), op: files::trash(&path) });
        }
        self.refresh_after_jobs = true;
        self.selected.clear();
        self.preview = None;
    }

    // --- the vault ----------------------------------------------------------

    /// Starts a vault request (the host shows its own dialogs).
    pub fn vault_request(&mut self, action: VaultAction) {
        if self.vault_action.is_some() {
            return;
        }
        let p = match action {
            VaultAction::Create => files::vault_create(),
            VaultAction::Unlock => files::vault_unlock(),
            VaultAction::Lock => files::vault_lock(),
            VaultAction::Password => files::vault_change_password(),
        };
        self.vault_action = Some((action, p));
    }

    /// Moves selected trash items back where they came from (or to the root).
    pub fn restore_selection(&mut self) {
        if self.place != Place::Trash {
            return;
        }
        for name in self.selected.clone() {
            let trash_path = join(TRASH, &name);
            let original = self
                .trash_index
                .get(&trash_path)
                .cloned()
                .unwrap_or_else(|| trash_display_name(&name).to_string());
            self.jobs.push(Job::Unit {
                what: tf("Visszaállítás: {0}", &[&base_name(&original)]),
                op: files::rename(&trash_path, &original),
                after: AfterUnit::Restored(trash_path),
            });
        }
        self.refresh_after_jobs = true;
        self.selected.clear();
    }

    pub fn empty_trash(&mut self) {
        self.jobs.push(Job::Unit { what: t("Lomtár ürítése").into(), op: files::empty_trash(), after: AfterUnit::Nothing });
        self.refresh_after_jobs = true;
    }

    /// Double click / Enter on an entry.
    pub fn activate(&mut self, name: &str) {
        let Some(e) = self.entries.iter().find(|e| e.name == name).cloned() else { return };
        let path = join(&self.dir, &e.name);
        if e.is_dir {
            self.navigate(&path);
            return;
        }
        if self.place == Place::Trash {
            self.status = t("A lomtárban lévő fájlt előbb állítsd vissza.").into();
            return;
        }
        match files::open_with(&path) {
            Ok(()) => self.status = tf("Megnyitás: {0}", &[&e.name]),
            Err(Error::NotFound) => {
                self.status = tf("Nincs hozzá társított app: {0} — előnézet", &[&e.name]);
                self.selected = [e.name.clone()].into();
                self.update_preview_target();
            }
            Err(err) => self.status = format!("{}: {}", e.name, err.text()),
        }
    }

    // --- the computer's Downloads folder (read-only) --------------------------

    /// Asks the host to attach the Downloads folder (a dialog, then the browser's folder picker).
    pub fn attach_downloads(&mut self) {
        if self.attaching.is_none() {
            self.attaching = Some(files::attach_downloads());
        }
    }

    /// Forgets the attached folder; nothing in it changes.
    pub fn detach_downloads(&mut self) {
        self.job(t("Letöltések mappa leválasztása").into(), files::detach_downloads());
        if self.place == Place::Downloads {
            self.dir = files::DOWNLOADS.into();
            self.after_navigate();
        }
    }

    // --- out to the computer (files:export) ---------------------------------

    /// Packs the selection into a new zip in the folder shown (not in the trash or Downloads).
    pub fn compress_selection(&mut self) {
        if self.compress.is_some() || matches!(self.place, Place::Trash | Place::Downloads) {
            return;
        }
        let chosen: Vec<Entry> = self.entries.iter().filter(|e| self.selected.contains(&e.name)).cloned().collect();
        if chosen.is_empty() {
            return;
        }
        let name = unique_name(&crate::compress::zip_name(&self.dir, &chosen), &self.names());
        self.status = tf("Tömörítés: {0}…", &[&name]);
        self.compress = Some(crate::compress::Compress::new(&self.dir, &chosen, &name));
    }

    /// The selected files and folders as a browser download (folders and several items in a zip).
    pub fn export_selection(&mut self) {
        let paths = self.selected_paths();
        if paths.is_empty() || self.place == Place::Trash {
            return;
        }
        let refs: Vec<&str> = paths.iter().map(String::as_str).collect();
        self.status = match files::export(&refs) {
            Ok(()) if paths.len() == 1 => tf("Letöltés a gépre: {0}", &[&base_name(&paths[0])]),
            Ok(()) => tf("Letöltés a gépre: {0} elem (zip)", &[&paths.len()]),
            Err(e) => tf("A letöltés nem sikerült: {0}", &[&e.text()]),
        };
    }

    /// The browser can show this file in a tab (PDF, PNG, JPEG, text).
    pub fn browser_kind(name: &str) -> Option<files::Shown> {
        match extension(name).as_str() {
            "pdf" => Some(files::Shown::Pdf),
            "png" => Some(files::Shown::Png),
            "jpg" | "jpeg" => Some(files::Shown::Jpeg),
            "txt" | "md" | "csv" | "log" => Some(files::Shown::Text),
            _ => None,
        }
    }

    /// Reads a file and opens it in a new browser tab.
    pub fn open_in_browser(&mut self, name: &str) {
        let Some(kind) = Self::browser_kind(name) else { return };
        let path = join(&self.dir, name);
        self.jobs.push(Job::Show { name: name.to_string(), kind, op: files::read(&path) });
    }

    // --- preview ------------------------------------------------------------

    fn update_preview_target(&mut self) {
        let Some(e) = self.single_selected_file().cloned() else {
            self.preview = None;
            return;
        };
        let path = join(&self.dir, &e.name);
        if self.preview.as_ref().is_some_and(|p| p.path == path) {
            return;
        }
        self.generation += 1;
        let kind = preview_kind(&e.name);
        let data = if kind == Kind::None {
            PreviewData::Unsupported
        } else if e.size > PREVIEW_MAX_BYTES {
            PreviewData::TooLarge
        } else {
            self.jobs.push(Job::Preview { path: path.clone(), op: files::read(&path) });
            PreviewData::Loading
        };
        self.preview = Some(Preview { path, data, generation: self.generation });
    }

    // --- per frame ----------------------------------------------------------

    /// Polls everything in flight. Returns true if something changed.
    pub fn update(&mut self) -> bool {
        let mut changed = false;
        if files::take_changed() {
            // The vault may have been opened, closed (also by itself) or made elsewhere.
            if self.vault_status.is_none() {
                self.vault_status = Some(files::vault_status());
            }
            if self.jobs.is_empty() {
                self.refresh();
            }
        }
        if let Some(r) = self.vault_status.as_mut().and_then(Pending::poll) {
            self.vault_status = None;
            let was = self.vault;
            self.vault = r.unwrap_or(VaultStatus::None);
            if self.vault != was {
                changed = true;
                if self.place == Place::Vault {
                    if self.vault != VaultStatus::Unlocked {
                        // Closed: back to its root, nothing of it stays on screen.
                        self.dir = files::VAULT.into();
                        self.selected.clear();
                        self.preview = None;
                        if self.clipboard.as_ref().is_some_and(|c| c.paths.iter().any(|p| files::in_vault(p))) {
                            self.clipboard = None;
                        }
                    }
                    self.refresh();
                }
            }
        }
        if let Some((action, r)) = self.vault_action.as_mut().and_then(|(a, p)| p.poll().map(|r| (*a, r))) {
            self.vault_action = None;
            changed = true;
            self.status = match (action, r) {
                (_, Err(Error::Cancelled)) => String::new(),
                (VaultAction::Create, Ok(())) => t("A széf elkészült, és nyitva van.").into(),
                (VaultAction::Unlock, Ok(())) => t("A széf nyitva van.").into(),
                (VaultAction::Lock, Ok(())) => t("A széf bezárva.").into(),
                (VaultAction::Password, Ok(())) => t("A széf jelszava megváltozott.").into(),
                (_, Err(e)) => tf("Széf: {0}", &[&e.text()]),
            };
            self.vault_status = Some(files::vault_status());
            if action != VaultAction::Password {
                self.open_place(Place::Vault);
            }
        }
        if let Some(r) = self.attaching.as_mut().and_then(Pending::poll) {
            self.attaching = None;
            changed = true;
            match r {
                Ok(name) => {
                    self.status = tf("Csatolva: {0} (csak olvasható)", &[&name]);
                    self.downloads_missing = false;
                    self.open_place(Place::Downloads);
                    self.refresh();
                }
                Err(Error::Cancelled) => {}
                Err(e) => self.status = tf("A mappa nem csatolható: {0}", &[&e.text()]),
            }
        }
        // Files dropped from the computer go into the folder shown.
        for d in files::take_drops() {
            if self.place == Place::Trash {
                self.status = t("A lomtárba nem lehet fájlt behúzni.").into();
                continue;
            }
            if self.place == Place::Downloads {
                self.status = t("A Letöltések mappa csak olvasható: a Dokumentumok közé húzd a fájlokat.").into();
                continue;
            }
            if self.place == Place::Vault && self.vault != VaultStatus::Unlocked {
                self.status = t("A széf zárva van: előbb nyisd ki.").into();
                continue;
            }
            self.status = tf("Bemásolás: {0} elem…", &[&d.count]);
            self.jobs.push(Job::Import { op: files::import_drop(&self.dir, d.id) });
            self.refresh_after_jobs = true;
            changed = true;
        }
        if let Some((dir, p)) = self.listing.as_mut() {
            if let Some(r) = p.poll() {
                let for_dir = dir.clone();
                self.listing = None;
                changed = true;
                if for_dir == self.dir {
                    match r {
                        Ok(mut entries) => {
                            if for_dir == files::DOWNLOADS {
                                self.downloads_missing = false;
                            }
                            if for_dir.is_empty() {
                                entries.retain(|e| e.name != TRASH);
                            }
                            self.entries = entries;
                            self.sort_entries();
                            let names = self.names();
                            self.selected.retain(|n| names.contains(n));
                        }
                        Err(Error::NotFound) if self.place == Place::Trash => self.entries.clear(),
                        // Not attached (or no longer allowed): the place offers to attach it.
                        Err(Error::NotFound) if for_dir == files::DOWNLOADS => {
                            self.entries.clear();
                            self.downloads_missing = true;
                        }
                        // Closed meanwhile (or never there): the place shows what can be done.
                        Err(Error::Locked | Error::NotFound) if files::in_vault(&for_dir) => {
                            self.entries.clear();
                            self.vault_status = Some(files::vault_status());
                        }
                        Err(e) => {
                            self.entries.clear();
                            self.status = tf("A mappa nem olvasható: {0}", &[&e.text()]);
                        }
                    }
                }
            }
        }

        // First collect what finished, then apply it (no borrow of self.jobs while mutating self).
        let mut finished = Vec::new();
        let mut i = 0;
        while i < self.jobs.len() {
            let result = match &mut self.jobs[i] {
                Job::Unit { op, .. } => op.poll().map(Done::Unit),
                Job::Trash { op, .. } => op.poll().map(Done::Trash),
                Job::Preview { op, .. } => op.poll().map(Done::Preview),
                Job::Import { op } => op.poll().map(Done::Import),
                Job::Show { op, .. } => op.poll().map(Done::Show),
            };
            match result {
                Some(d) => finished.push((self.jobs.remove(i), d)),
                None => i += 1,
            }
        }
        changed |= !finished.is_empty();
        for (job, done) in finished {
            match (job, done) {
                (Job::Unit { what, after, .. }, Done::Unit(r)) => match r {
                    Ok(()) => {
                        self.status = tf("Kész: {0}", &[&what]);
                        if let AfterUnit::Restored(p) = after {
                            self.trash_index.remove(&p);
                            self.save_trash_index();
                        }
                    }
                    Err(Error::Cancelled) => self.status = tf("Megszakítva: {0}", &[&what]),
                    Err(e) => self.status = format!("{what}: {}", e.text()),
                },
                (Job::Trash { original, .. }, Done::Trash(r)) => match r {
                    // In the vault: deleted for good, nothing to remember.
                    Ok(_) if files::in_vault(&original) => self.status = tf("Véglegesen törölve: {0}", &[&base_name(&original)]),
                    Ok(dest) => {
                        self.status = tf("Lomtárba: {0}", &[&base_name(&original)]);
                        self.trash_index.insert(dest, original);
                        self.save_trash_index();
                    }
                    Err(e) => self.status = format!("{}: {}", base_name(&original), e.text()),
                },
                (Job::Preview { path, .. }, Done::Preview(r)) => {
                    if let Some(p) = self.preview.as_mut().filter(|p| p.path == path) {
                        p.data = match r {
                            Ok(bytes) => decode_preview(&path, bytes),
                            Err(e) => PreviewData::Failed(e.text().into()),
                        };
                        p.generation += 1;
                    }
                }
                (Job::Import { .. }, Done::Import(r)) => match r {
                    Ok(paths) => {
                        self.status = match paths.as_slice() {
                            [one] => tf("Bemásolva: {0}", &[&base_name(one)]),
                            many => tf("{0} elem bemásolva", &[&many.len()]),
                        };
                        self.selected = paths.iter().map(|p| base_name(p).to_string()).collect();
                    }
                    Err(e) => self.status = tf("Bemásolás: {0}", &[&e.text()]),
                },
                (Job::Show { name, kind, .. }, Done::Show(r)) => {
                    let r = r.and_then(|bytes| files::show_in_browser(&bytes, kind));
                    self.status = match r {
                        Ok(()) => tf("Megnyitva a böngészőben: {0}", &[&name]),
                        Err(e) => tf("{0}: {1}", &[&name, &e.text()]),
                    };
                }
                _ => unreachable!("job and result kinds match"),
            }
        }
        if let Some(c) = &mut self.compress {
            if !c.update() {
                let c = self.compress.take().expect("just checked");
                changed = true;
                match c.result {
                    Some(Ok(msg)) => {
                        self.status = msg;
                        if parent(&c.target) == self.dir {
                            self.selected = [base_name(&c.target).to_string()].into();
                        }
                        self.refresh_after_jobs = true;
                    }
                    Some(Err(msg)) => self.status = tf("A tömörítés nem sikerült: {0}", &[&msg]),
                    None => {}
                }
            }
        }
        let has_file_jobs = self.jobs.iter().any(|j| !matches!(j, Job::Preview { .. })) || self.compress.is_some();
        if !has_file_jobs && self.refresh_after_jobs {
            self.refresh_after_jobs = false;
            self.refresh();
        }
        self.busy = has_file_jobs || self.listing.is_some() || self.attaching.is_some() || self.vault_action.is_some();
        changed
    }

    // --- sorting ------------------------------------------------------------

    pub fn set_sort(&mut self, key: SortKey) {
        self.sort = if self.sort.0 == key { (key, !self.sort.1) } else { (key, true) };
        self.sort_entries();
    }

    fn sort_entries(&mut self) {
        let (key, asc) = self.sort;
        self.entries.sort_by(|a, b| {
            let dirs_first = b.is_dir.cmp(&a.is_dir);
            let by = match key {
                SortKey::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
                SortKey::Size => a.size.cmp(&b.size),
                SortKey::Modified => a.modified_ms.total_cmp(&b.modified_ms),
            };
            dirs_first.then(if asc { by } else { by.reverse() })
        });
    }
}

impl Default for Model {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Text,
    Image,
    None,
}

fn preview_kind(name: &str) -> Kind {
    match extension(name).as_str() {
        "txt" | "md" | "csv" | "tsv" | "json" | "xml" | "html" | "css" | "js" | "rs" | "toml" | "ini" | "log" | "conf" | "py"
        | "sh" | "svg" => Kind::Text,
        "png" | "jpg" | "jpeg" => Kind::Image,
        _ => Kind::None,
    }
}

fn decode_preview(path: &str, bytes: Vec<u8>) -> PreviewData {
    match preview_kind(base_name(path)) {
        Kind::Text => {
            let mut s = String::from_utf8_lossy(&bytes).into_owned();
            if s.chars().count() > 20_000 {
                s = s.chars().take(20_000).collect::<String>() + "\n…";
            }
            PreviewData::Text(s)
        }
        Kind::Image => match crate::image::decode(&bytes) {
            Ok((width, height, rgba)) => PreviewData::Image { width, height, rgba },
            Err(e) => PreviewData::Failed(e),
        },
        Kind::None => PreviewData::Unsupported,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fluxos_egui::sys;

    fn settle(m: &mut Model) {
        for _ in 0..10 {
            m.update();
        }
    }

    fn names(m: &Model) -> Vec<&str> {
        m.entries.iter().map(|e| e.name.as_str()).collect()
    }

    fn seed() -> Model {
        sys::test_put_shared("docs/levél.txt", "Kedves Anna!".as_bytes());
        sys::test_put_shared("docs/b.md", b"# B");
        sys::test_put_shared("kép.png", &[1, 2, 3]);
        let mut m = Model::new();
        settle(&mut m);
        m
    }

    #[test]
    fn helpers() {
        let taken: BTreeSet<String> = ["a.txt".into(), "a (2).txt".into(), "mappa".into()].into();
        assert_eq!(unique_name("a.txt", &taken), "a (3).txt");
        assert_eq!(unique_name("mappa", &taken), "mappa (2)");
        assert_eq!(unique_name("új.txt", &taken), "új.txt");
        assert_eq!(trash_display_name("1765000000000-levél.txt"), "levél.txt");
        assert_eq!(trash_display_name("nincs-szám.txt"), "nincs-szám.txt");
        assert!(valid_name(" ok ").is_ok() && valid_name("a/b").is_err() && valid_name(".lomtar").is_err());
        assert_eq!((parent("a/b/c"), base_name("a/b/c")), ("a/b", "c"));
    }

    #[test]
    fn dropped_files_and_folders_land_in_the_shown_folder() {
        let mut m = seed();
        m.navigate("docs");
        settle(&mut m);
        sys::test_drop(&[
            ("levél.txt", Some("másik levél".as_bytes())),
            ("Fotók", None),
            ("Fotók/nyár.jpg", Some(&[9, 9])),
            ("Fotók/régi", None),
        ]);
        settle(&mut m);
        assert_eq!(names(&m), vec!["Fotók", "b.md", "levél (2).txt", "levél.txt"], "taken name gets (2)");
        assert_eq!(sys::test_get_shared("docs/levél (2).txt").as_deref(), Some("másik levél".as_bytes()));
        assert_eq!(sys::test_get_shared("docs/levél.txt").as_deref(), Some("Kedves Anna!".as_bytes()), "original kept");
        assert_eq!(sys::test_get_shared("docs/Fotók/nyár.jpg").as_deref(), Some(&[9u8, 9][..]), "folder structure kept");
        assert_eq!(m.status, "2 elem bemásolva");
        assert!(m.selected.contains("Fotók") && m.selected.contains("levél (2).txt"), "the new items are selected");

        m.open_place(Place::Trash);
        settle(&mut m);
        sys::test_drop(&[("x.txt", Some(b"x"))]);
        settle(&mut m);
        assert!(m.status.contains("lomtárba nem"), "{}", m.status);
    }

    #[test]
    fn compressing_the_selection_into_a_new_zip() {
        let mut m = seed();
        sys::test_put_shared("docs/al/mély.txt", "mélyen ".repeat(200).as_bytes());
        m.selected = ["docs".to_string(), "kép.png".to_string()].into();
        m.compress_selection();
        settle(&mut m);
        assert_eq!(m.status, "Tömörítve: Archívum.zip (4 fájl)");
        assert!(m.selected.contains("Archívum.zip") && names(&m).contains(&"Archívum.zip"));
        let a = fluxos_office::zip::Archive::open(sys::test_get_shared("Archívum.zip").unwrap()).unwrap();
        let mut got: Vec<String> = a.names().map(str::to_string).collect();
        got.sort();
        assert_eq!(got, vec!["docs/", "docs/al/", "docs/al/mély.txt", "docs/b.md", "docs/levél.txt", "kép.png"]);
        assert_eq!(a.read_string("docs/al/mély.txt").unwrap(), "mélyen ".repeat(200));
        // Again, one folder: named after it, and never over the first one.
        m.navigate("docs");
        settle(&mut m);
        m.selected = ["al".to_string()].into();
        m.compress_selection();
        settle(&mut m);
        sys::test_put_shared("docs/al.zip", b"nem zip");
        m.selected = ["al".to_string()].into();
        m.compress_selection();
        settle(&mut m);
        assert!(sys::test_get_shared("docs/al (2).zip").is_some(), "{}", m.status);
        // Not offered where nothing can be written.
        m.open_place(Place::Trash);
        m.selected = ["x".to_string()].into();
        m.compress_selection();
        assert!(m.compress.is_none());
    }

    #[test]
    fn listing_sorts_folders_first() {
        let m = seed();
        assert_eq!(names(&m), vec!["docs", "kép.png"]);
        assert_eq!(m.crumbs(), vec![("Dokumentumok".to_string(), String::new())]);
    }

    #[test]
    fn navigate_back_and_up() {
        let mut m = seed();
        m.activate("docs");
        settle(&mut m);
        assert_eq!(m.dir, "docs");
        assert_eq!(names(&m), vec!["b.md", "levél.txt"]);
        assert_eq!(m.crumbs().last().unwrap().0, "docs");
        m.up();
        settle(&mut m);
        assert_eq!(m.dir, "");
        m.go_back();
        settle(&mut m);
        assert_eq!(m.dir, "docs");
    }

    #[test]
    fn copy_paste_makes_unique_names_and_cut_moves() {
        let mut m = seed();
        m.navigate("docs");
        settle(&mut m);
        m.click("levél.txt", false);
        m.copy_selection(false);
        m.paste();
        settle(&mut m);
        assert_eq!(names(&m), vec!["b.md", "levél (2).txt", "levél.txt"]);
        m.click("b.md", false);
        m.copy_selection(true);
        m.navigate("");
        settle(&mut m);
        m.paste();
        settle(&mut m);
        assert!(names(&m).contains(&"b.md"));
        assert!(sys::test_get_shared("docs/b.md").is_none(), "cut removes the source");
        assert!(m.clipboard.is_none(), "a cut is pasted once");
    }

    #[test]
    fn rename_and_mkdir_validate() {
        let mut m = seed();
        assert!(m.mkdir("docs").is_err());
        assert!(m.mkdir("a/b").is_err());
        m.mkdir("Új mappa").unwrap();
        settle(&mut m);
        assert!(names(&m).contains(&"Új mappa"));
        m.rename("kép.png", "fotó.png").unwrap();
        settle(&mut m);
        assert!(names(&m).contains(&"fotó.png") && !names(&m).contains(&"kép.png"));
        assert!(m.rename("fotó.png", "docs").is_err());
    }

    #[test]
    fn trash_and_restore_to_original_place() {
        let mut m = seed();
        m.navigate("docs");
        settle(&mut m);
        m.click("levél.txt", false);
        m.trash_selection();
        settle(&mut m);
        assert_eq!(names(&m), vec!["b.md"]);
        assert_eq!(m.trash_index.values().next().map(String::as_str), Some("docs/levél.txt"));
        m.open_place(Place::Trash);
        settle(&mut m);
        assert_eq!(names(&m).len(), 1);
        let trashed = names(&m)[0].to_string();
        assert_eq!(trash_display_name(&trashed), "levél.txt");
        m.click(&trashed, false);
        m.restore_selection();
        settle(&mut m);
        assert!(m.entries.is_empty());
        assert_eq!(sys::test_get_shared("docs/levél.txt").as_deref(), Some("Kedves Anna!".as_bytes()));
        assert!(m.trash_index.is_empty(), "index entry dropped after restore");
    }

    #[test]
    fn preview_text_and_unsupported() {
        let mut m = seed();
        m.navigate("docs");
        settle(&mut m);
        m.click("levél.txt", false);
        settle(&mut m);
        assert!(matches!(&m.preview.as_ref().unwrap().data, PreviewData::Text(t) if t == "Kedves Anna!"));
        sys::test_put_shared("docs/x.bin", b"?");
        m.refresh();
        settle(&mut m);
        m.click("x.bin", false);
        assert!(matches!(m.preview.as_ref().unwrap().data, PreviewData::Unsupported));
        m.click("b.md", true); // two selected: no preview
        assert!(m.preview.is_none());
    }

    #[test]
    fn sorting_toggles() {
        let mut m = seed();
        m.navigate("docs");
        settle(&mut m);
        m.set_sort(SortKey::Name);
        assert_eq!(names(&m), vec!["levél.txt", "b.md"]);
        m.set_sort(SortKey::Size);
        assert_eq!(names(&m), vec!["b.md", "levél.txt"]);
    }
}
