//! Jegyzet state over the asynchronous files API: the notes folder, the open
//! documents (one per tab), saving, and the one-time copy of v1 notes from
//! data/editor/.

use fluxos_egui::{t, tf, FileErrorText};
use crate::text::{decode, Encoding};
use fluxos_egui::data;
use fluxos_egui::files::{self, Entry, Error, Pending};
use std::collections::BTreeSet;

/// Notes live here inside files/.
pub const FOLDER: &str = "Jegyzetek";
const MIGRATED_FLAG: &str = ".v2-migrated";
pub const EXTENSIONS: [&str; 2] = ["txt", "md"];

pub struct Doc {
    /// Stable per tab (the path can change with "Mentés másként").
    pub uid: u64,
    pub path: String,
    pub text: String,
    /// What is on disk (or being written).
    pub saved: String,
    pub encoding: Encoding,
    /// Cursor position (chars), for the status bar and searching.
    pub cursor: usize,
}

impl Doc {
    pub fn dirty(&self) -> bool {
        self.text != self.saved
    }
    pub fn name(&self) -> &str {
        self.path.rsplit('/').next().unwrap_or(&self.path)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    /// Creating the notes folder.
    Folder,
    /// First listing, then (once) copying v1 notes.
    Migrate,
    Ready,
}

pub struct Notes {
    pub notes: Vec<Entry>,
    /// Open documents, one per tab, in tab order.
    pub docs: Vec<Doc>,
    /// Index of the shown tab (meaningless while `docs` is empty).
    pub active: usize,
    pub status: String,
    stage: Stage,
    next_uid: u64,
    mkdir: Option<Pending<()>>,
    listing: Option<Pending<Vec<Entry>>>,
    opening: Vec<(String, Pending<Vec<u8>>)>,
    /// Writes in flight: (path, text written, pending); at most one per path.
    saving: Vec<(String, String, Pending<()>)>,
    /// Newer text for a file whose write is still in flight: written next.
    queued: Vec<(String, String)>,
    picking: Option<Pending<Vec<String>>>,
    /// "Mentés másként" for the tab with this uid.
    saving_as: Option<(u64, Pending<String>)>,
    creating: Option<(String, Pending<()>)>,
    migrating: Vec<Pending<()>>,
}

pub fn is_note(name: &str) -> bool {
    let ext = name.rsplit_once('.').map(|(_, e)| e.to_lowercase()).unwrap_or_default();
    EXTENSIONS.contains(&ext.as_str())
}

/// Turns a typed name into a note file name (adds `.txt`, rejects separators).
pub fn note_name(raw: &str) -> Result<String, &'static str> {
    let n = raw.trim();
    if n.is_empty() {
        return Err(t("A név nem lehet üres."));
    }
    if n.contains('/') || n.contains('\\') || n.starts_with('.') {
        return Err(t("A név nem tartalmazhat / vagy \\ jelet, és nem kezdődhet ponttal."));
    }
    Ok(if is_note(n) { n.to_string() } else { format!("{n}.txt") })
}

fn unique(name: &str, taken: &BTreeSet<String>) -> String {
    if !taken.contains(name) {
        return name.to_string();
    }
    let (stem, ext) = name.rsplit_once('.').map(|(s, e)| (s, format!(".{e}"))).unwrap_or((name, String::new()));
    (2..).map(|n| format!("{stem} ({n}){ext}")).find(|c| !taken.contains(c)).expect("a free name")
}

impl Notes {
    pub fn new() -> Self {
        Notes {
            notes: Vec::new(),
            docs: Vec::new(),
            active: 0,
            status: String::new(),
            stage: Stage::Folder,
            next_uid: 1,
            mkdir: Some(files::mkdir(FOLDER)),
            listing: None,
            opening: Vec::new(),
            saving: Vec::new(),
            queued: Vec::new(),
            picking: None,
            saving_as: None,
            creating: None,
            migrating: Vec::new(),
        }
    }

    pub fn busy(&self) -> bool {
        self.stage != Stage::Ready
            || self.listing.is_some()
            || !self.opening.is_empty()
            || !self.saving.is_empty()
            || !self.queued.is_empty()
            || self.creating.is_some()
            || !self.migrating.is_empty()
    }

    pub fn refresh(&mut self) {
        self.listing = Some(files::list(FOLDER));
    }

    /// The shown document.
    pub fn doc(&self) -> Option<&Doc> {
        self.docs.get(self.active)
    }

    pub fn doc_mut(&mut self) -> Option<&mut Doc> {
        self.docs.get_mut(self.active)
    }

    /// Opens a file (relative to files/) in a new tab, or shows its tab if it is open.
    pub fn open(&mut self, path: &str) {
        if let Some(i) = self.docs.iter().position(|d| d.path == path) {
            self.activate(i);
            return;
        }
        if self.opening.iter().any(|(p, _)| p == path) {
            return;
        }
        self.status = tf("Megnyitás: {0}", &[&path]);
        self.opening.push((path.to_string(), files::read(path)));
    }

    /// Shows a tab; the one being left is saved if it changed.
    pub fn activate(&mut self, i: usize) {
        if i >= self.docs.len() || i == self.active {
            return;
        }
        self.save_if_dirty();
        self.active = i;
    }

    /// Next (+1) or previous (−1) tab, wrapping around.
    pub fn cycle(&mut self, step: isize) {
        let n = self.docs.len() as isize;
        if n > 1 {
            self.activate((self.active as isize + step).rem_euclid(n) as usize);
        }
    }

    /// Closes a tab; its changes are saved first.
    pub fn close(&mut self, i: usize) {
        if i >= self.docs.len() {
            return;
        }
        self.save_doc(i);
        self.docs.remove(i);
        if self.active > i || self.active >= self.docs.len() {
            self.active = self.active.saturating_sub(1);
        }
    }

    fn add_doc(&mut self, path: String, text: String, encoding: Encoding) {
        let uid = self.next_uid;
        self.next_uid += 1;
        self.save_if_dirty();
        let at = if self.docs.is_empty() { 0 } else { self.active + 1 };
        self.docs.insert(at, Doc { uid, path, saved: text.clone(), text, encoding, cursor: 0 });
        self.active = at;
    }

    /// Writes a tab's text if it changed. One write per file at a time: newer
    /// text waits in `queued` and is written when the running write is done,
    /// so it survives even if the tab is closed meanwhile.
    fn save_doc(&mut self, i: usize) {
        let Some(doc) = self.docs.get(i) else { return };
        if !doc.dirty() {
            return;
        }
        let (path, text) = (doc.path.clone(), doc.text.clone());
        self.write(path, text);
    }

    fn write(&mut self, path: String, text: String) {
        if self.saving.iter().any(|(p, t, _)| *p == path && *t == text) {
            return; // exactly this is being written
        }
        if self.saving.iter().any(|(p, _, _)| *p == path) {
            self.queued.retain(|(p, _)| *p != path);
            self.queued.push((path, text));
            return;
        }
        let pending = files::write(&path, text.as_bytes());
        self.saving.push((path, text, pending));
    }

    pub fn save(&mut self) {
        self.save_doc(self.active);
    }

    pub fn save_if_dirty(&mut self) {
        self.save_doc(self.active);
    }

    pub fn open_dialog(&mut self) {
        self.picking = Some(files::open_dialog(&EXTENSIONS, false));
    }

    pub fn save_as_dialog(&mut self) {
        let Some(doc) = self.doc() else { return };
        let (uid, name) = (doc.uid, doc.name().to_string());
        self.saving_as = Some((uid, files::save_dialog(&name, &EXTENSIONS)));
    }

    /// Creates an empty note in the notes folder and opens it.
    pub fn new_note(&mut self, raw: &str) -> Result<(), &'static str> {
        let name = note_name(raw)?;
        if self.notes.iter().any(|e| e.name == name) {
            return Err(t("Már van ilyen nevű jegyzet."));
        }
        let path = format!("{FOLDER}/{name}");
        self.creating = Some((path.clone(), files::write(&path, b"")));
        Ok(())
    }

    /// Copies v1 notes (data/editor/*) into the notes folder, once. Originals stay.
    fn migrate(&mut self) {
        if data::exists(MIGRATED_FLAG) {
            return;
        }
        let mut taken: BTreeSet<String> = self.notes.iter().map(|e| e.name.clone()).collect();
        let mut n = 0;
        for p in data::list() {
            let name = p.rsplit('/').next().unwrap_or(&p);
            if name.starts_with('.') || !is_note(name) {
                continue;
            }
            let Some(bytes) = data::read(&p) else { continue };
            let target = unique(name, &taken);
            taken.insert(target.clone());
            self.migrating.push(files::write(&format!("{FOLDER}/{target}"), &bytes));
            n += 1;
        }
        let _ = data::write(MIGRATED_FLAG, b"");
        if n > 0 {
            self.status = tf("{0} korábbi jegyzet átmásolva a Jegyzetek mappába", &[&n]);
        }
    }

    /// The tab `uid` now belongs to `path` and is written there. Another tab
    /// that showed that file goes away (this one takes its place).
    fn finish_save_as(&mut self, uid: u64, path: String) {
        if let Some(j) = self.docs.iter().position(|d| d.path == path && d.uid != uid) {
            self.docs.remove(j);
            if self.active > j {
                self.active -= 1;
            }
        }
        if let Some(i) = self.docs.iter().position(|d| d.uid == uid) {
            let d = &mut self.docs[i];
            d.path = path;
            d.saved = String::new(); // force the write
            self.save_doc(i);
        }
    }

    /// Polls everything in flight; returns true if something changed.
    pub fn update(&mut self) -> bool {
        let mut changed = false;
        if files::take_changed() && self.stage == Stage::Ready && self.listing.is_none() {
            self.refresh();
        }
        if let Some(r) = self.mkdir.as_mut().and_then(Pending::poll) {
            self.mkdir = None;
            if let Err(e) = r {
                if e != Error::Exists {
                    self.status = tf("A Jegyzetek mappa nem hozható létre: {0}", &[&e.text()]);
                }
            }
            self.stage = Stage::Migrate;
            self.refresh();
            changed = true;
        }
        if let Some(r) = self.listing.as_mut().and_then(Pending::poll) {
            self.listing = None;
            changed = true;
            match r {
                Ok(mut entries) => {
                    entries.retain(|e| !e.is_dir && is_note(&e.name));
                    entries.sort_by_key(|e| e.name.to_lowercase());
                    self.notes = entries;
                }
                Err(e) => self.status = tf("A jegyzetek nem olvashatók: {0}", &[&e.text()]),
            }
            if self.stage == Stage::Migrate {
                self.migrate();
                self.stage = Stage::Ready;
                if !self.migrating.is_empty() {
                    // listing again happens when the copies finish
                } else if self.docs.is_empty() && self.opening.is_empty() {
                    if let Some(first) = self.notes.first() {
                        let p = format!("{FOLDER}/{}", first.name);
                        self.open(&p);
                    }
                }
            }
        }
        let before = self.migrating.len();
        self.migrating.retain_mut(|p| p.poll().is_none());
        if before > 0 && self.migrating.is_empty() {
            self.refresh();
            changed = true;
        }
        let mut opened = Vec::new();
        self.opening.retain_mut(|(path, p)| match p.poll() {
            Some(r) => {
                opened.push((path.clone(), r));
                false
            }
            None => true,
        });
        for (path, r) in opened {
            changed = true;
            match r {
                Ok(bytes) => {
                    let (text, encoding) = decode(&bytes);
                    self.status = match encoding {
                        Encoding::Utf8 => String::new(),
                        Encoding::Windows1250 => t("Windows-1250 kódolású fájl; mentéskor UTF-8 lesz").into(),
                    };
                    self.add_doc(path, text, encoding);
                }
                Err(e) => self.status = format!("{path}: {}", e.text()),
            }
        }
        let mut written = Vec::new();
        self.saving.retain_mut(|(path, text, p)| match p.poll() {
            Some(r) => {
                written.push((path.clone(), text.clone(), r));
                false
            }
            None => true,
        });
        for (path, text, r) in written {
            changed = true;
            match r {
                Ok(()) => {
                    if let Some(d) = self.docs.iter_mut().find(|d| d.path == path) {
                        d.saved = text;
                        d.encoding = Encoding::Utf8;
                    }
                    self.status = t("Mentve").into();
                    if path.starts_with(&format!("{FOLDER}/")) && !self.notes.iter().any(|e| path.ends_with(&e.name)) {
                        self.refresh();
                    }
                }
                Err(e) => self.status = tf("Mentési hiba ({0}): {1}", &[&path, &e.text()]),
            }
            if let Some(k) = self.queued.iter().position(|(p, _)| *p == path) {
                let (p, t) = self.queued.remove(k);
                self.write(p, t);
            }
        }
        if let Some((path, p)) = self.creating.as_mut() {
            if let Some(r) = p.poll() {
                let path = path.clone();
                self.creating = None;
                changed = true;
                match r {
                    Ok(()) => {
                        self.add_doc(path, String::new(), Encoding::Utf8);
                        self.status = t("Új jegyzet").into();
                        self.refresh();
                    }
                    Err(e) => self.status = tf("Nem hozható létre: {0}", &[&e.text()]),
                }
            }
        }
        if let Some(r) = self.picking.as_mut().and_then(Pending::poll) {
            self.picking = None;
            changed = true;
            match r {
                Ok(paths) => {
                    if let Some(p) = paths.first() {
                        self.open(p);
                    }
                }
                Err(Error::Cancelled) => {}
                Err(e) => self.status = tf("Megnyitás: {0}", &[&e.text()]),
            }
        }
        if let Some(r) = self.saving_as.as_mut().and_then(|(_, p)| p.poll()) {
            let (uid, _) = self.saving_as.take().expect("polled above");
            changed = true;
            match r {
                Ok(path) => self.finish_save_as(uid, path),
                Err(Error::Cancelled) => {}
                Err(e) => self.status = tf("Mentés másként: {0}", &[&e.text()]),
            }
        }
        changed
    }
}

impl Default for Notes {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fluxos_egui::sys;

    fn settle(n: &mut Notes) {
        for _ in 0..12 {
            n.update();
        }
    }

    #[test]
    fn names() {
        assert_eq!(note_name(" bevásárlás ").unwrap(), "bevásárlás.txt");
        assert_eq!(note_name("terv.md").unwrap(), "terv.md");
        assert!(note_name("a/b").is_err() && note_name(".rejtett").is_err() && note_name("  ").is_err());
        let taken: BTreeSet<String> = ["a.txt".into()].into();
        assert_eq!(unique("a.txt", &taken), "a (2).txt");
    }

    #[test]
    fn migrates_v1_notes_once_and_opens_the_first() {
        data::write("régi.txt", "régi jegyzet".as_bytes()).unwrap();
        data::write("history.bin", b"x").unwrap(); // not a note
        sys::test_put_shared("Jegyzetek/régi.txt", b"ugyanaz a nev");
        let mut n = Notes::new();
        settle(&mut n);
        let names: Vec<&str> = n.notes.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, vec!["régi (2).txt", "régi.txt"], "copied with a unique name");
        assert_eq!(sys::test_get_shared("Jegyzetek/régi (2).txt").as_deref(), Some("régi jegyzet".as_bytes()));
        assert!(data::exists("régi.txt"), "the original stays");
        assert!(n.status.contains("1 korábbi jegyzet"));
        // Second start: no second copy.
        let mut n2 = Notes::new();
        settle(&mut n2);
        assert_eq!(n2.notes.len(), 2);
        assert!(n2.doc().is_some(), "first note opened");
    }

    #[test]
    fn edit_save_switch() {
        sys::test_put_shared("Jegyzetek/a.txt", b"A");
        sys::test_put_shared("Jegyzetek/b.md", b"B");
        let mut n = Notes::new();
        settle(&mut n);
        assert_eq!(n.doc().unwrap().path, "Jegyzetek/a.txt");
        n.doc_mut().unwrap().text.push_str(" + szerkesztve");
        assert!(n.doc().unwrap().dirty());
        n.open("Jegyzetek/b.md"); // a new tab; leaving a.txt saves it
        settle(&mut n);
        assert_eq!(sys::test_get_shared("Jegyzetek/a.txt").as_deref(), Some("A + szerkesztve".as_bytes()));
        assert_eq!(n.doc().unwrap().text, "B");
        assert!(!n.doc().unwrap().dirty());
        assert_eq!(n.docs.len(), 2, "both stay open as tabs");
        assert!(!n.docs[0].dirty(), "the left tab knows it was saved");
    }

    #[test]
    fn tabs_open_switch_close() {
        for (p, t) in [("Jegyzetek/a.txt", "A"), ("Jegyzetek/b.txt", "B"), ("c.md", "C")] {
            sys::test_put_shared(p, t.as_bytes());
        }
        let mut n = Notes::new();
        settle(&mut n);
        n.open("Jegyzetek/b.txt");
        n.open("c.md");
        settle(&mut n);
        let paths = |n: &Notes| n.docs.iter().map(|d| d.path.clone()).collect::<Vec<_>>();
        assert_eq!(paths(&n).len(), 3);
        n.open("Jegyzetek/a.txt");
        settle(&mut n);
        assert_eq!(n.docs.len(), 3, "an open file is not opened twice");
        assert_eq!(n.doc().unwrap().path, "Jegyzetek/a.txt", "its tab is shown");

        let before = n.active;
        n.cycle(-1);
        assert_eq!(n.active, (before + 2) % 3, "previous tab wraps around");
        n.cycle(1);
        assert_eq!(n.active, before);

        // New tabs open right of the shown one.
        n.activate(0);
        let first = n.doc().unwrap().path.clone();
        sys::test_put_shared("d.txt", b"D");
        n.open("d.txt");
        settle(&mut n);
        assert_eq!((n.active, paths(&n)[0].clone()), (1, first), "inserted after the shown tab");

        // Closing saves the tab's changes and shows a neighbour.
        n.doc_mut().unwrap().text.push_str(" + vége");
        n.close(n.active);
        settle(&mut n);
        assert_eq!(sys::test_get_shared("d.txt").as_deref(), Some("D + vége".as_bytes()));
        assert_eq!(n.docs.len(), 3);
        assert!(n.active < 3);
        while !n.docs.is_empty() {
            n.close(0);
        }
        assert!(n.doc().is_none());
    }

    #[test]
    fn newer_text_waits_for_a_running_write() {
        sys::test_put_shared("a.txt", b"0");
        let mut n = Notes::new();
        settle(&mut n);
        n.open("a.txt");
        settle(&mut n);
        n.doc_mut().unwrap().text = "1".into();
        n.save(); // in flight, not polled yet
        n.doc_mut().unwrap().text = "2".into();
        n.close(n.active); // its write must not be lost
        settle(&mut n);
        assert_eq!(sys::test_get_shared("a.txt").as_deref(), Some("2".as_bytes()));
        assert!(!n.busy());
    }

    #[test]
    fn save_as_moves_the_tab() {
        sys::test_put_shared("a.txt", b"A");
        sys::test_put_shared("b.txt", b"B");
        let mut n = Notes::new();
        settle(&mut n);
        n.open("a.txt");
        n.open("b.txt");
        settle(&mut n);
        // b's tab is "saved as" a.txt: a's old tab goes away, b's tab now shows a.txt.
        let uid = n.doc().unwrap().uid;
        n.finish_save_as(uid, "a.txt".into());
        settle(&mut n);
        assert_eq!(n.docs.iter().filter(|d| d.path == "a.txt").count(), 1);
        assert_eq!(n.doc().unwrap().uid, uid);
        assert_eq!(sys::test_get_shared("a.txt").as_deref(), Some("B".as_bytes()));
    }

    #[test]
    fn new_note_and_cp1250() {
        let mut n = Notes::new();
        settle(&mut n);
        n.new_note("Teendők").unwrap();
        settle(&mut n);
        assert_eq!(n.doc().unwrap().path, "Jegyzetek/Teendők.txt");
        assert!(n.notes.iter().any(|e| e.name == "Teendők.txt"));
        assert!(n.new_note("Teendők").is_err());

        sys::test_put_shared("régi/levél.txt", b"\xC1rv\xEDzt\xFBr\xF5");
        n.open("régi/levél.txt");
        settle(&mut n);
        let d = n.doc().unwrap();
        assert_eq!((d.text.as_str(), d.encoding), ("Árvíztűrő", Encoding::Windows1250));
        assert!(n.status.contains("Windows-1250"));
        n.doc_mut().unwrap().text.push('!');
        n.save();
        settle(&mut n);
        assert_eq!(sys::test_get_shared("régi/levél.txt").as_deref(), Some("Árvíztűrő!".as_bytes()), "saved as UTF-8");
    }
}
