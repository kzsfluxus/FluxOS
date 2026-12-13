//! Keresés — search in the names and the text of all documents (egui, ABI v2, Z2b).
//!
//! The app walks files/ (not the bin) with `files:read`, reads the text of the
//! kinds it knows (.txt, .md, .csv, .tsv, .docx, .odt, .xlsx, .ods; see
//! `fluxos_office::extract`) and keeps it in an index in its data folder, so on
//! the next start only changed files are read. Other files (pictures, PDFs…) are
//! found by name. A click on a result opens the file in its app (`open_with`).
//! The computer's Downloads folder is searched only if the user asks.

pub mod index;

use egui::text::{LayoutJob, TextFormat};
use egui::{FontId, Key, RichText, ScrollArea, Sense, TextEdit};
use fluxos_egui::files::{self, Entry, Error, Pending};
use fluxos_egui::i18n::{self, Catalog, Lang};
use fluxos_egui::theme::{self, palette};
use fluxos_egui::{data, sys, t, tf, EguiApp};
use index::{Doc, Hit, Index};

pub const CATALOGS: [Catalog; 3] = [
    Catalog { lang: Lang::En, text: include_str!("../lang/en.txt") },
    Catalog { lang: Lang::De, text: include_str!("../lang/de.txt") },
    Catalog { lang: Lang::Fr, text: include_str!("../lang/fr.txt") },
];

const INDEX_FILE: &str = "index.dat";
const OPTIONS_FILE: &str = "options.txt";
/// Larger files are found by name only.
pub const MAX_READ: u64 = 20 * 1024 * 1024;
/// The index is saved after this many newly read files (and at the end).
const SAVE_EVERY: usize = 25;

/// A file seen in the walk: path, size, modification time.
type Seen = (String, u64, f64);

/// Where the walk over the files is.
enum Crawl {
    Idle,
    /// Listing folders: the ones still to list, the pending listing, and what was seen.
    Listing { todo: Vec<String>, pending: Option<(String, Pending<Vec<Entry>>)>, seen: Vec<Seen> },
    /// Reading the changed files.
    Reading { todo: Vec<Seen>, pending: Option<(Seen, Pending<Vec<u8>>)>, done: usize, total: usize },
}

pub struct Search {
    pub query: String,
    pub exact: bool,
    pub with_downloads: bool,
    pub index: Index,
    pub hits: Vec<Hit>,
    crawl: Crawl,
    /// Files changed during a walk: walk again afterwards.
    again: bool,
    unsaved: usize,
    /// The query and options the hits belong to.
    searched: Option<(String, bool, usize)>,
    pub status: String,
    focus: bool,
    title: String,
}

impl Search {
    fn options_text(&self) -> String {
        format!("exact={}\ndownloads={}\n", self.exact, self.with_downloads)
    }

    fn save_options(&self) {
        let _ = data::write(OPTIONS_FILE, self.options_text().as_bytes());
    }

    fn save_index(&mut self) {
        let _ = data::write(INDEX_FILE, &self.index.save());
        self.unsaved = 0;
    }

    /// Starts walking files/ (and the Downloads folder if asked); while a walk runs, marks another one.
    pub fn start_crawl(&mut self) {
        if !matches!(self.crawl, Crawl::Idle) {
            self.again = true;
            return;
        }
        let mut todo = vec![String::new()];
        if self.with_downloads {
            todo.push(files::DOWNLOADS.to_string());
        }
        self.crawl = Crawl::Listing { todo, pending: None, seen: Vec::new() };
    }

    pub fn busy(&self) -> bool {
        !matches!(self.crawl, Crawl::Idle)
    }

    /// Moves the walk on; true if the index changed.
    pub fn step(&mut self) -> bool {
        let mut changed = false;
        loop {
            match &mut self.crawl {
                Crawl::Idle => {
                    if self.again {
                        self.again = false;
                        self.start_crawl();
                        continue;
                    }
                    return changed;
                }
                Crawl::Listing { todo, pending, seen } => {
                    if let Some((dir, p)) = pending {
                        let Some(r) = p.poll() else { return changed };
                        let dir = std::mem::take(dir);
                        *pending = None;
                        // A folder that cannot be listed (e.g. Downloads not attached) is skipped.
                        for e in r.unwrap_or_default() {
                            let path = if dir.is_empty() { e.name.clone() } else { format!("{dir}/{}", e.name) };
                            if path == ".lomtar" || path.contains(['\t', '\n']) {
                                continue;
                            }
                            if e.is_dir {
                                todo.push(path);
                            } else {
                                seen.push((path, e.size, e.modified_ms));
                            }
                        }
                    }
                    if let Some(dir) = todo.pop() {
                        let p = files::list(&dir);
                        *pending = Some((dir, p));
                        continue;
                    }
                    // Everything listed: forget what is gone, read what is new or changed.
                    let seen = std::mem::take(seen);
                    let before = self.index.docs.len();
                    self.index.retain(|path| seen.iter().any(|(p, _, _)| p == path));
                    changed |= self.index.docs.len() != before;
                    let todo: Vec<_> = seen
                        .into_iter()
                        .filter(|(p, size, m)| self.index.get(p).is_none_or(|d| d.size != *size || d.modified_ms != *m))
                        .rev()
                        .collect();
                    let total = todo.len();
                    self.crawl = Crawl::Reading { todo, pending: None, done: 0, total };
                }
                Crawl::Reading { todo, pending, done, total } => {
                    if let Some((item, p)) = pending {
                        let Some(r) = p.poll() else { return changed };
                        let (path, size, m) = item.clone();
                        *pending = None;
                        let text = r.ok().and_then(|b| fluxos_office::extract::text_of(&path, &b)).unwrap_or_default();
                        self.index.put(Doc::new(&path, size, m, text));
                        *done += 1;
                        self.unsaved += 1;
                        changed = true;
                    }
                    let readable = |p: &str, size: u64| size <= MAX_READ && p.rsplit_once('.').is_some_and(|(_, e)| fluxos_office::extract::KINDS.contains(&e.to_ascii_lowercase().as_str()));
                    match todo.pop() {
                        Some(item) if readable(&item.0, item.1) => {
                            let p = files::read(&item.0);
                            *pending = Some((item, p));
                            if self.unsaved >= SAVE_EVERY {
                                self.save_index();
                            }
                            // One file per step, so the window stays responsive.
                            return changed;
                        }
                        Some((path, size, m)) => {
                            self.index.put(Doc::new(&path, size, m, String::new()));
                            *done += 1;
                            changed = true;
                        }
                        None => {
                            let total = *total;
                            self.crawl = Crawl::Idle;
                            if changed || self.unsaved > 0 || total > 0 {
                                self.save_index();
                            }
                        }
                    }
                }
            }
        }
    }

    /// Searches again if the query, an option or the index changed.
    pub fn refresh_hits(&mut self, index_changed: bool) {
        let key = (self.query.clone(), self.exact, self.index.docs.len());
        if index_changed || self.searched.as_ref() != Some(&key) {
            self.hits = self.index.search(&self.query, self.exact);
            self.searched = Some(key);
        }
    }

    fn update_status(&mut self) {
        self.status = match &self.crawl {
            Crawl::Listing { seen, .. } => tf("Fájlok összegyűjtése… ({0})", &[&seen.len()]),
            Crawl::Reading { done, total, .. } => tf("Az index frissítése: {0} / {1} fájl", &[done, total]),
            Crawl::Idle if self.query.trim().is_empty() => tf("{0} fájl az indexben", &[&self.index.docs.len()]),
            Crawl::Idle if self.hits.len() >= index::MAX_HITS => tf("Az első {0} találat", &[&index::MAX_HITS]),
            Crawl::Idle => tf("{0} találat", &[&self.hits.len()]),
        };
    }

    pub fn open(&mut self, path: &str) {
        if let Err(e) = files::open_with(path) {
            self.status = match e {
                Error::NotFound => t("A fájl már nincs meg.").into(),
                _ => tf("Nem nyitható meg: {0}", &[&path]),
            };
        }
    }

    fn hit_row(&mut self, ui: &mut egui::Ui, h: &Hit) {
        let name = index::name_of(&h.path).to_string();
        let folder = h.path.rsplit_once('/').map(|(f, _)| f.to_string()).unwrap_or_default();
        let folder = if folder.is_empty() { t("Dokumentumok").to_string() } else { folder.replace(files::DOWNLOADS, t("Letöltések")) };
        let resp = egui::Frame::new().inner_margin(egui::Margin::symmetric(8, 6)).corner_radius(6.0).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new(&name).strong());
                ui.label(RichText::new(folder).color(palette::MUTED).size(theme::SMALL));
            });
            if !h.snippet.is_empty() {
                let mut job = LayoutJob::default();
                let font = FontId::proportional(theme::SMALL + 0.5);
                let plain = TextFormat { font_id: font.clone(), color: palette::MUTED, ..Default::default() };
                let mark = TextFormat { font_id: font, color: palette::FG, background: palette::ACCENT_DIM, ..Default::default() };
                let mut at = 0;
                for &(a, b) in &h.marks {
                    if a < at || b > h.snippet.len() || !h.snippet.is_char_boundary(a) || !h.snippet.is_char_boundary(b) {
                        continue;
                    }
                    job.append(&h.snippet[at..a], 0.0, plain.clone());
                    job.append(&h.snippet[a..b], 0.0, mark.clone());
                    at = b;
                }
                job.append(&h.snippet[at..], 0.0, plain);
                job.wrap.max_width = ui.available_width();
                job.wrap.max_rows = 2;
                ui.label(job);
            }
        });
        let resp = resp.response.interact(Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        if resp.hovered() {
            ui.painter().rect_stroke(resp.rect, 6.0, egui::Stroke::new(1.0, palette::BORDER), egui::StrokeKind::Inside);
        }
        if resp.clicked() {
            self.open(&h.path);
        }
    }
}

impl EguiApp for Search {
    fn new(_ctx: &egui::Context) -> Self {
        i18n::register(&CATALOGS);
        let opts = data::read_string(OPTIONS_FILE).unwrap_or_default();
        let mut s = Search {
            query: String::new(),
            exact: opts.contains("exact=true"),
            with_downloads: opts.contains("downloads=true"),
            index: data::read(INDEX_FILE).map(|b| Index::load(&b)).unwrap_or_default(),
            hits: Vec::new(),
            crawl: Crawl::Idle,
            again: false,
            unsaved: 0,
            searched: None,
            status: String::new(),
            focus: true,
            title: String::new(),
        };
        s.start_crawl();
        s
    }

    fn ui(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        if self.title != t("Keresés") {
            self.title = t("Keresés").to_string();
            sys::set_title(&self.title);
        }
        // Pasted text (also what the Files search field sends) replaces the search words.
        let pasted = ui.input_mut(|i| {
            let mut got = None;
            i.events.retain(|e| match e {
                egui::Event::Paste(text) => {
                    got = Some(text.trim().replace(['\n', '\r', '\t'], " "));
                    false
                }
                _ => true,
            });
            got
        });
        if let Some(q) = pasted {
            self.query = q;
            self.focus = true;
        }
        if files::take_changed() {
            self.start_crawl();
        }
        let changed = self.step();
        self.refresh_hits(changed);
        self.update_status();
        if self.busy() {
            ctx.request_repaint();
        }

        egui::Panel::top("search-bar").show(ui, |ui| {
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let edit = ui.add(TextEdit::singleline(&mut self.query).hint_text(t("Mit keresel?")).desired_width(ui.available_width() - 8.0));
                if self.focus {
                    edit.request_focus();
                    self.focus = false;
                }
                if edit.has_focus() && ui.input(|i| i.key_pressed(Key::Escape)) {
                    self.query.clear();
                }
            });
            ui.horizontal(|ui| {
                if ui.checkbox(&mut self.exact, t("Pontos egyezés")).on_hover_text(t("A kis- és nagybetű és az ékezetek is számítanak")).changed() {
                    self.save_options();
                }
                if ui.checkbox(&mut self.with_downloads, t("A Letöltések mappában is")).on_hover_text(t("A gép csatolt Letöltések mappájában is keres")).changed() {
                    self.save_options();
                    self.start_crawl();
                }
            });
            ui.add_space(4.0);
        });
        egui::Panel::bottom("search-status").show(ui, |ui| {
            ui.horizontal(|ui| {
                if self.busy() {
                    ui.spinner();
                }
                ui.label(RichText::new(&self.status).color(palette::MUTED));
            });
        });
        egui::CentralPanel::default().show(ui, |ui| {
            if self.query.trim().is_empty() {
                ui.add_space(20.0);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new(t("Írj be egy szót: a Keresés a fájlnevekben és a dokumentumok szövegében is keres.")).color(palette::MUTED));
                    ui.label(RichText::new(t("Szöveget a .txt, .md, .csv, .docx, .odt, .xlsx és .ods fájlokban talál; a többi fájlt név szerint.")).color(palette::MUTED).size(theme::SMALL));
                });
                return;
            }
            if self.hits.is_empty() {
                ui.add_space(20.0);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new(if self.busy() { t("Még nincs találat; az index frissül…") } else { t("Nincs találat.") }).color(palette::MUTED));
                });
                return;
            }
            let hits = self.hits.clone();
            ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                for h in &hits {
                    self.hit_row(ui, h);
                }
            });
        });
    }

    fn settings_changed(&mut self) {
        self.title.clear();
    }
}

fluxos_egui::egui_app!(Search);

#[cfg(test)]
mod tests {
    use super::*;
    use fluxos_egui::sys as raw;

    #[test]
    fn every_text_is_translated() {
        let problems = i18n::check(std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/src")), &CATALOGS);
        assert!(problems.is_empty(), "{problems:#?}");
    }

    fn run(s: &mut Search) {
        for _ in 0..500 {
            s.step();
            if !s.busy() {
                return;
            }
        }
        panic!("the walk does not finish");
    }

    #[test]
    fn walks_reads_and_keeps_an_index() {
        raw::test_put_shared("Munka/levél.txt", "Kedves Anna, köszönöm a könyveket!".as_bytes());
        raw::test_put_shared("Munka/kép.png", b"\x89PNG");
        raw::test_put_shared(".lomtar/régi.txt", b"konyv a lomtarban");
        let ctx = egui::Context::default();
        let mut s = Search::new(&ctx);
        run(&mut s);
        assert!(s.index.get("Munka/levél.txt").is_some_and(|d| d.text.contains("könyveket")));
        assert!(s.index.get("Munka/kép.png").is_some_and(|d| d.text.is_empty()), "found by name only");
        assert!(s.index.get(".lomtar/régi.txt").is_none(), "not in the bin");
        s.query = "konyv".into();
        s.refresh_hits(true);
        assert_eq!(s.hits.len(), 1);
        // Saved: a new start reads nothing again, and sees deletions.
        let saved = data::read(INDEX_FILE).expect("index saved");
        assert!(!saved.is_empty());
        raw::test_put_shared("Munka/új.md", b"# Napirend");
        let mut s2 = Search::new(&ctx);
        run(&mut s2);
        assert!(s2.index.get("Munka/új.md").is_some() && s2.index.docs.len() >= 3);
        s2.query = "kep".into();
        s2.refresh_hits(true);
        assert_eq!(s2.hits[0].path, "Munka/kép.png");
        assert!(s2.hits[0].in_name);
    }
}
