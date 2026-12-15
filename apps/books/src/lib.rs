//! E-könyv-olvasó — EPUB reader (egui, ABI v2, Z3d).
//!
//! EPUB 2/3 without DRM, shown by its own simplified renderer (no browser, so
//! no scripts and nothing loaded from the internet): paragraphs, headings,
//! emphasis, lists, tables, pictures and notes, laid out into pages. Table of
//! contents, font size, typeface and line spacing, light/sepia/dark paper,
//! bookmarks, and the place where reading stopped. The shelf is Dokumentumok/Könyvek.

pub mod content;
pub mod epub;
pub mod image;
pub use fluxos_richtext::layout;
pub mod shelf;

use content::{Chapter, Kind};
use egui::{Align, Color32, Key, Layout, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Vec2};
use epub::Book;
use fluxos_egui::files::{self, Pending};
use fluxos_egui::i18n::{self, Catalog, Lang};
use fluxos_egui::theme::palette;
use fluxos_egui::{data, sys, t, tf, EguiApp, FileErrorText};
use layout::{page_of, Item, Page, Pos, Settings, Theme, SIZES, SPACINGS};
use shelf::{Bookmark, Scan, Shelf};
use std::collections::HashMap;

pub const CATALOGS: [Catalog; 3] = [
    Catalog { lang: Lang::En, text: include_str!("../lang/en.txt") },
    Catalog { lang: Lang::De, text: include_str!("../lang/de.txt") },
    Catalog { lang: Lang::Fr, text: include_str!("../lang/fr.txt") },
];

const SETTINGS_FILE: &str = "settings.tsv";
/// Most a picture is kept at (pixels, longer side).
const PICTURE_MAX: usize = 1600;

fn open_error(e: &epub::Error) -> String {
    match e {
        epub::Error::NotEpub => t("Ez nem EPUB-fájl, vagy sérült.").into(),
        epub::Error::Drm => t("Ez a könyv másolásvédett (DRM): a FluxOS nem tudja megnyitni.").into(),
        epub::Error::Damaged(why) => tf("A könyv sérült: {0}", &[why]),
    }
}

/// An open book.
pub struct Reader {
    pub path: String,
    pub book: Book,
    pub chapter: usize,
    pub ch: Chapter,
    pub pages: Vec<Page>,
    pub page: usize,
    /// Settings and page size the pages were laid out for.
    laid: Option<(Settings, Vec2)>,
    /// Where to be once laid out (kept across new layouts).
    pub pos: Pos,
    pictures: HashMap<String, Option<(usize, usize, Vec<u8>)>>,
    textures: HashMap<String, egui::TextureHandle>,
    /// Sizes of the chapters (for the overall percentage).
    sizes: Vec<usize>,
}

impl Reader {
    fn new(path: &str, book: Book, chapter: usize, pos: Pos) -> Reader {
        let sizes = book.spine.iter().map(|p| book.read(p).map(|b| b.len()).unwrap_or(1).max(1)).collect();
        let mut r = Reader { path: path.into(), book, chapter: 0, ch: Chapter::default(), pages: vec![], page: 0, laid: None, pos, pictures: HashMap::new(), textures: HashMap::new(), sizes };
        r.load_chapter(chapter.min(r.book.spine.len() - 1), pos);
        r
    }

    fn load_chapter(&mut self, i: usize, pos: Pos) {
        self.chapter = i;
        let path = &self.book.spine[i];
        self.ch = content::parse(&self.book.read_text(path).unwrap_or_default(), path);
        self.pos = pos;
        self.laid = None;
        self.pages.clear();
        self.page = 0;
        self.textures.clear();
    }

    /// Lays the chapter out again if the settings or the page size changed.
    fn layout(&mut self, ctx: &egui::Context, s: &Settings, size: Vec2) {
        let size = Vec2::new(size.x.round(), size.y.round());
        if self.laid == Some((*s, size)) {
            return;
        }
        let (book, pictures) = (&self.book, &mut self.pictures);
        let mut picture_size = |p: &str| -> Option<(f32, f32)> {
            let pic = pictures.entry(p.to_string()).or_insert_with(|| {
                let bytes = book.read(p)?;
                let (w, h, rgba) = image::decode(&bytes).ok()?;
                Some(image::shrink(w, h, rgba, PICTURE_MAX))
            });
            pic.as_ref().map(|(w, h, _)| (*w as f32, *h as f32))
        };
        self.pages = layout::paginate(ctx, &self.ch, s, size, &mut picture_size);
        self.page = page_of(&self.pages, self.pos);
        // "The end of the chapter" (coming back from the next one) becomes a real place.
        if self.pos.block >= self.ch.blocks.len() {
            self.pos = self.pages[self.page].start;
        }
        self.laid = Some((*s, size));
    }

    /// Overall progress, 0–100.
    pub fn percent(&self) -> f32 {
        let total: usize = self.sizes.iter().sum();
        let before: usize = self.sizes[..self.chapter].iter().sum();
        let within = if self.pages.len() > 1 { self.page as f32 / (self.pages.len() - 1) as f32 } else { 0.0 };
        (100.0 * (before as f32 + within * self.sizes[self.chapter] as f32) / total.max(1) as f32).clamp(0.0, 100.0)
    }

    fn set_page(&mut self, p: usize) {
        self.page = p.min(self.pages.len().saturating_sub(1));
        if let Some(pg) = self.pages.get(self.page) {
            self.pos = pg.start;
        }
    }

    /// Next page, or the next chapter's first. False at the very end.
    pub fn next_page(&mut self) -> bool {
        if self.page + 1 < self.pages.len() {
            self.set_page(self.page + 1);
            true
        } else if self.chapter + 1 < self.book.spine.len() {
            self.load_chapter(self.chapter + 1, Pos::default());
            true
        } else {
            false
        }
    }

    pub fn previous_page(&mut self) -> bool {
        if self.page > 0 {
            self.set_page(self.page - 1);
            true
        } else if self.chapter > 0 {
            // The previous chapter's last page: a position past its end.
            self.load_chapter(self.chapter - 1, Pos { block: usize::MAX, char: 0 });
            true
        } else {
            false
        }
    }

    /// Goes to a place in the book (zip path and optional element id). False if it is not in the reading order.
    pub fn go(&mut self, path: &str, fragment: Option<&str>) -> bool {
        let Some(i) = self.book.spine.iter().position(|p| p == path) else { return false };
        if i != self.chapter {
            self.load_chapter(i, Pos::default());
        }
        let block = fragment.and_then(|f| self.ch.anchors.get(f).copied()).unwrap_or(0);
        self.pos = Pos { block, char: 0 };
        if self.laid.is_some() {
            self.page = page_of(&self.pages, self.pos);
        }
        true
    }

    /// The text of a note a link points to (its block, in this chapter or another).
    pub fn note_text(&self, path: &str, fragment: &str) -> Option<String> {
        let other;
        let ch = if path == self.book.spine[self.chapter] {
            &self.ch
        } else {
            other = content::parse(&self.book.read_text(path)?, path);
            &other
        };
        let b = *ch.anchors.get(fragment)?;
        let first = ch.blocks.get(b)?;
        // The note's block, and the following note blocks until the next note starts.
        let starts: std::collections::HashSet<usize> = ch.anchors.values().copied().collect();
        let mut text = first.text();
        if first.note {
            for (i, nb) in ch.blocks.iter().enumerate().skip(b + 1).take(4) {
                if !nb.note || starts.contains(&i) {
                    break;
                }
                text += "\n";
                text += &nb.text();
            }
        }
        Some(text)
    }

    /// The table of contents entry this chapter belongs to.
    pub fn chapter_title(&self) -> String {
        let path = &self.book.spine[self.chapter];
        self.book
            .toc
            .iter()
            .filter(|e| &e.path == path)
            .map(|e| e.title.clone())
            .next()
            .or_else(|| self.ch.blocks.iter().find(|b| matches!(b.kind, Kind::Heading(_))).map(|b| b.text()))
            .unwrap_or_else(|| tf("{0}. rész", &[&(self.chapter + 1)]))
    }

    /// A short text from where the page starts (for bookmarks).
    pub fn snippet(&self) -> String {
        let Some(b) = self.ch.blocks.get(self.pos.block) else { return String::new() };
        let text: String = b.text().chars().skip(self.pos.char).take(70).collect();
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        if text.chars().count() >= 69 {
            format!("{text}…")
        } else {
            text
        }
    }
}

#[derive(PartialEq, Eq, Clone, Copy)]
pub enum Panel {
    None,
    Contents,
    Bookmarks,
}

pub struct Books {
    pub shelf: Shelf,
    scan: Option<Scan>,
    pub reader: Option<Reader>,
    pub settings: Settings,
    pub panel: Panel,
    pub note: Option<String>,
    opening: Option<(String, Pending<Vec<u8>>)>,
    dialog: Option<Pending<Vec<String>>>,
    covers: HashMap<String, Option<egui::TextureHandle>>,
    pub status: String,
    title: String,
    wheel: f32,
}

impl Books {
    fn load_settings(&mut self) {
        let text = data::read_string(SETTINGS_FILE).unwrap_or_default();
        let f: Vec<&str> = text.trim().split('\t').collect();
        if f.len() == 4 {
            self.settings.size = f[0].parse().ok().filter(|v| SIZES.contains(v)).unwrap_or(self.settings.size);
            self.settings.serif = f[1] != "0";
            self.settings.spacing = f[2].parse().ok().filter(|v| SPACINGS.contains(v)).unwrap_or(self.settings.spacing);
            self.settings.theme = match f[3] {
                "1" => Theme::Sepia,
                "2" => Theme::Dark,
                _ => Theme::Light,
            };
        }
    }

    fn save_settings(&self) {
        let s = &self.settings;
        let theme = match s.theme {
            Theme::Light => 0,
            Theme::Sepia => 1,
            Theme::Dark => 2,
        };
        let _ = data::write(SETTINGS_FILE, format!("{}\t{}\t{}\t{theme}\n", s.size, s.serif as u8, s.spacing).as_bytes());
    }

    pub fn open(&mut self, path: &str) {
        self.opening = Some((path.to_string(), files::read(path)));
        self.status = tf("Megnyitás: {0}", &[&path.rsplit('/').next().unwrap_or(path)]);
    }

    pub fn open_bytes(&mut self, path: &str, bytes: Vec<u8>) {
        let size = bytes.len() as u64;
        match Book::open(bytes) {
            Ok(book) => {
                self.save_place();
                self.shelf.note_book(path, size, &book);
                let it = self.shelf.find_mut(path).expect("just noted");
                it.opened_ms = sys::now_ms();
                let (chapter, pos) = (it.chapter, it.pos);
                self.covers.remove(path);
                self.reader = Some(Reader::new(path, book, chapter, pos));
                self.status.clear();
                self.note = None;
                self.shelf.save();
            }
            Err(e) => self.status = open_error(&e),
        }
    }

    /// Writes where reading is now into the shelf.
    fn save_place(&mut self) {
        let Some(r) = &self.reader else { return };
        let (chapter, pos, percent) = (r.chapter, r.pos, r.percent());
        if let Some(it) = self.shelf.find_mut(&r.path) {
            if it.chapter != chapter || it.pos != pos {
                it.chapter = chapter;
                it.pos = pos;
                it.percent = percent;
                if !self.shelf.save() {
                    self.status = t("Az olvasási hely mentése nem sikerült.").into();
                }
            }
        }
    }

    pub fn close_book(&mut self) {
        self.save_place();
        self.reader = None;
        self.note = None;
        self.panel = Panel::None;
    }

    pub fn add_bookmark(&mut self) {
        let Some(r) = &self.reader else { return };
        let label = format!("{} — {}", r.chapter_title(), r.snippet());
        let m = Bookmark { chapter: r.chapter, pos: r.pos, label };
        if let Some(it) = self.shelf.find_mut(&r.path) {
            if !it.bookmarks.iter().any(|b| b.chapter == m.chapter && b.pos == m.pos) {
                it.bookmarks.push(m);
                it.bookmarks.sort_by_key(|b| (b.chapter, b.pos));
                self.shelf.save();
            }
        }
        self.panel = Panel::Bookmarks;
    }

    fn turn(&mut self, forward: bool) {
        if let Some(r) = &mut self.reader {
            let moved = if forward { r.next_page() } else { r.previous_page() };
            if moved {
                self.note = None;
            }
        }
        self.save_place();
    }

    /// A click on a link: a note opens in a box, anything else in the book is followed.
    fn follow(&mut self, (target, noteref): layout::Link) {
        let Some(r) = &mut self.reader else { return };
        let (path, frag) = target;
        if let Some(f) = frag.as_deref() {
            let is_note = noteref || {
                let ch = if path == r.book.spine[r.chapter] { Some(&r.ch) } else { None };
                ch.and_then(|c| c.anchors.get(f).and_then(|&b| c.blocks.get(b))).is_some_and(|b| b.note)
            };
            if is_note {
                if let Some(text) = r.note_text(&path, f) {
                    self.note = Some(text);
                    return;
                }
            }
        }
        if r.go(&path, frag.as_deref()) {
            self.save_place();
        }
    }

    fn poll(&mut self) -> bool {
        if let Some(s) = &mut self.scan {
            if s.update(&mut self.shelf) {
                self.scan = None;
                self.covers.clear();
                if !self.shelf.save() {
                    self.status = t("A könyvespolc mentése nem sikerült.").into();
                }
            }
        }
        if let Some((path, p)) = &mut self.opening {
            if let Some(r) = p.poll() {
                let path = path.clone();
                self.opening = None;
                match r {
                    Ok(bytes) => self.open_bytes(&path, bytes),
                    Err(e) => self.status = tf("Nem sikerült megnyitni: {0}", &[&e.text()]),
                }
            }
        }
        if let Some(p) = &mut self.dialog {
            if let Some(r) = p.poll() {
                self.dialog = None;
                if let Some(path) = r.ok().and_then(|v| v.into_iter().next()) {
                    self.open(&path);
                }
            }
        }
        if files::take_changed() && self.scan.is_none() {
            self.scan = Some(Scan::new());
        }
        self.scan.is_some() || self.opening.is_some() || self.dialog.is_some()
    }

    fn update_title(&mut self) {
        let title = match &self.reader {
            Some(r) => r.book.title.clone(),
            None => t("E-könyv-olvasó").to_string(),
        };
        if title != self.title {
            sys::set_title(&title);
            self.title = title;
        }
    }

    // --- the shelf ----------------------------------------------------------------

    fn cover_texture(&mut self, ctx: &egui::Context, path: &str, file: Option<&str>) -> Option<egui::TextureHandle> {
        self.covers
            .entry(path.to_string())
            .or_insert_with(|| {
                let bytes = data::read(file?)?;
                let (w, h, rgba) = image::decode(&bytes).ok()?;
                Some(ctx.load_texture(format!("cover:{path}"), egui::ColorImage::from_rgba_unmultiplied([w, h], &rgba), egui::TextureOptions::LINEAR))
            })
            .clone()
    }

    fn shelf_view(&mut self, ui: &mut egui::Ui) {
        egui::Panel::top("books-shelf-top").show(ui, |ui| {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if ui.button(t("Megnyitás…")).clicked() {
                    self.dialog = Some(files::open_dialog(&["epub"], false));
                }
                if ui.add_enabled(self.scan.is_none(), egui::Button::new(t("Frissítés"))).on_hover_text(t("A Dokumentumok/Könyvek mappa újraolvasása")).clicked() {
                    self.scan = Some(Scan::new());
                }
                if let Some(s) = &self.scan {
                    ui.spinner();
                    let (left, all) = s.progress();
                    ui.label(RichText::new(if s.listed { tf("Könyvek beolvasása: {0} / {1}", &[&(all - left), &all]) } else { t("A Könyvek mappa olvasása…").to_string() }).color(palette::MUTED));
                } else if !self.status.is_empty() {
                    ui.label(RichText::new(&self.status).color(palette::MUTED));
                }
            });
            ui.add_space(4.0);
        });
        egui::CentralPanel::default().show(ui, |ui| {
            let items: Vec<shelf::Item> = self.shelf.sorted().into_iter().cloned().collect();
            if items.is_empty() {
                ui.centered_and_justified(|ui| {
                    ui.label(RichText::new(t("A könyvespolc üres. Másold az EPUB-könyveidet a Dokumentumok/Könyvek mappába, vagy nyiss meg egyet a Megnyitás… gombbal.")).color(palette::MUTED));
                });
                return;
            }
            let ctx = ui.ctx().clone();
            let mut open = None;
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(18.0, 18.0);
                    for it in &items {
                        let tex = self.cover_texture(&ctx, &it.path, it.cover.as_deref());
                        let (rect, resp) = ui.allocate_exact_size(Vec2::new(140.0, 258.0), Sense::click());
                        let cover = Rect::from_min_size(rect.min, Vec2::new(140.0, 196.0));
                        let p = ui.painter();
                        match &tex {
                            Some(tx) => {
                                let [w, h] = tx.resolution();
                                let k = (140.0 / w as f32).min(196.0 / h as f32);
                                let r = Rect::from_center_size(cover.center(), Vec2::new(w as f32 * k, h as f32 * k));
                                p.image(tx.id(), r, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
                            }
                            None => {
                                p.rect_filled(cover, 4.0, palette::PANEL_2);
                                let g = ui.painter().layout(it.title.clone(), egui::FontId::proportional(15.0), palette::FG, 120.0);
                                p.galley(cover.center() - g.size() / 2.0, g, palette::FG);
                            }
                        }
                        if resp.hovered() {
                            p.rect_stroke(cover.expand(2.0), 4.0, Stroke::new(2.0, palette::ACCENT), StrokeKind::Outside);
                        }
                        let title = ui.painter().layout(it.title.clone(), egui::FontId::proportional(14.0), palette::FG, 140.0);
                        let tr = Rect::from_min_size(Pos2::new(rect.min.x, cover.max.y + 6.0), Vec2::new(140.0, 34.0));
                        ui.painter().with_clip_rect(tr).galley(tr.min, title, palette::FG);
                        let sub = if it.percent > 0.0 { format!("{} · {:.0}%", it.author, it.percent) } else { it.author.clone() };
                        let g = ui.painter().layout_no_wrap(sub, egui::FontId::proportional(12.5), palette::MUTED);
                        let sr = Rect::from_min_size(Pos2::new(rect.min.x, tr.max.y + 2.0), Vec2::new(140.0, 18.0));
                        ui.painter().with_clip_rect(sr).galley(sr.min, g, palette::MUTED);
                        if resp.clicked() {
                            open = Some(it.path.clone());
                        }
                        resp.on_hover_text(format!("{}\n{}", it.title, it.author));
                    }
                });
            });
            if let Some(p) = open {
                self.open(&p);
            }
        });
    }

    // --- reading ----------------------------------------------------------------

    fn reader_bar(&mut self, ui: &mut egui::Ui) {
        let mut back = false;
        let mut mark = false;
        let mut changed = false;
        ui.horizontal(|ui| {
            if ui.button(t("‹ Könyvespolc")).clicked() {
                back = true;
            }
            ui.separator();
            for (p, name) in [(Panel::Contents, t("Tartalom")), (Panel::Bookmarks, t("Könyvjelzők"))] {
                if ui.selectable_label(self.panel == p, name).clicked() {
                    self.panel = if self.panel == p { Panel::None } else { p };
                }
            }
            if ui.button(t("+ Könyvjelző")).on_hover_text(t("Könyvjelző erre az oldalra")).clicked() {
                mark = true;
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.menu_button(t("Megjelenés"), |ui| {
                    let s = &mut self.settings;
                    ui.horizontal(|ui| {
                        let i = SIZES.iter().position(|&v| v == s.size).unwrap_or(2);
                        if ui.add_enabled(i > 0, egui::Button::new("A−")).on_hover_text(t("Kisebb betű")).clicked() {
                            s.size = SIZES[i - 1];
                            changed = true;
                        }
                        ui.label(format!("{}", s.size as u32));
                        if ui.add_enabled(i + 1 < SIZES.len(), egui::Button::new("A+")).on_hover_text(t("Nagyobb betű")).clicked() {
                            s.size = SIZES[i + 1];
                            changed = true;
                        }
                    });
                    ui.separator();
                    ui.horizontal(|ui| {
                        changed |= ui.selectable_value(&mut s.serif, true, t("Talpas")).changed();
                        changed |= ui.selectable_value(&mut s.serif, false, t("Talpatlan")).changed();
                    });
                    ui.separator();
                    ui.label(t("Sorköz"));
                    ui.horizontal(|ui| {
                        for v in SPACINGS {
                            let label = format!("{v:.2}").trim_end_matches('0').trim_end_matches('.').replace('.', &fluxos_egui::locale::decimal(i18n::lang()).to_string());
                            changed |= ui.selectable_value(&mut s.spacing, v, label).changed();
                        }
                    });
                    ui.separator();
                    ui.horizontal(|ui| {
                        for (th, name) in [(Theme::Light, t("Világos")), (Theme::Sepia, t("Szépia")), (Theme::Dark, t("Sötét"))] {
                            changed |= ui.selectable_value(&mut s.theme, th, name).changed();
                        }
                    });
                });
            });
        });
        if changed {
            self.save_settings();
        }
        if mark {
            self.add_bookmark();
        }
        if back {
            self.close_book();
        }
    }

    fn side_panel(&mut self, ui: &mut egui::Ui) {
        let Some(r) = &self.reader else { return };
        let mut go: Option<(String, Option<String>)> = None;
        let mut jump: Option<(usize, Pos)> = None;
        let mut remove = None;
        match self.panel {
            Panel::Contents => {
                ui.label(RichText::new(t("Tartalom")).strong());
                ui.separator();
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    if r.book.toc.is_empty() {
                        for (i, _) in r.book.spine.iter().enumerate() {
                            if ui.selectable_label(i == r.chapter, tf("{0}. rész", &[&(i + 1)])).clicked() {
                                go = Some((r.book.spine[i].clone(), None));
                            }
                        }
                    }
                    let current = &r.book.spine[r.chapter];
                    for e in &r.book.toc {
                        ui.horizontal(|ui| {
                            ui.add_space(e.depth as f32 * 14.0);
                            let label = egui::Label::new(if &e.path == current { RichText::new(&e.title).color(palette::ACCENT_LIGHT) } else { RichText::new(&e.title) }).truncate().sense(Sense::click());
                            if ui.add(label).clicked() {
                                go = Some((e.path.clone(), e.fragment.clone()));
                            }
                        });
                    }
                });
            }
            Panel::Bookmarks => {
                ui.label(RichText::new(t("Könyvjelzők")).strong());
                ui.separator();
                let marks = self.shelf.find(&r.path).map(|i| i.bookmarks.clone()).unwrap_or_default();
                if marks.is_empty() {
                    ui.label(RichText::new(t("Még nincs könyvjelző. A „+ Könyvjelző” gomb az éppen olvasott oldalt jelöli meg.")).color(palette::MUTED));
                }
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    for (i, m) in marks.iter().enumerate() {
                        ui.horizontal(|ui| {
                            if ui.small_button("×").on_hover_text(t("Könyvjelző törlése")).clicked() {
                                remove = Some(i);
                            }
                            if ui.add(egui::Label::new(&m.label).wrap().sense(Sense::click())).clicked() {
                                jump = Some((m.chapter, m.pos));
                            }
                        });
                        ui.add_space(4.0);
                    }
                });
            }
            Panel::None => {}
        }
        if let Some((p, f)) = go {
            if let Some(r) = &mut self.reader {
                r.go(&p, f.as_deref());
            }
            self.note = None;
            self.save_place();
        }
        if let Some((c, pos)) = jump {
            if let Some(r) = &mut self.reader {
                if c < r.book.spine.len() {
                    r.load_chapter(c, pos);
                }
            }
            self.note = None;
            self.save_place();
        }
        if let Some(i) = remove {
            let path = self.reader.as_ref().map(|r| r.path.clone()).unwrap_or_default();
            if let Some(it) = self.shelf.find_mut(&path) {
                it.bookmarks.remove(i);
                self.shelf.save();
            }
        }
    }

    fn page_view(&mut self, ui: &mut egui::Ui) {
        let colors = self.settings.theme.colors();
        let area = ui.available_rect_before_wrap();
        let resp = ui.allocate_rect(area, Sense::click());
        ui.painter().rect_filled(area, 0.0, colors.paper);
        // A readable line length: at most ~38 em wide, centred.
        let margin = (self.settings.size * 2.2).min(48.0);
        let text_w = (area.width() - 2.0 * margin).min(self.settings.size * 38.0).max(120.0);
        let page = Rect::from_min_size(Pos2::new(area.center().x - text_w / 2.0, area.min.y + margin * 0.8), Vec2::new(text_w, (area.height() - margin * 1.6 - 26.0).max(120.0)));
        let ctx = ui.ctx().clone();
        let settings = self.settings;
        let Some(r) = &mut self.reader else { return };
        r.layout(&ctx, &settings, page.size());
        let mut clicked_link = None;
        let click = resp.clicked().then(|| resp.interact_pointer_pos()).flatten();
        let hover = resp.hover_pos();
        let mut over_link = false;
        if let Some(pg) = r.pages.get(r.page) {
            let painter = ui.painter().with_clip_rect(area);
            for it in &pg.items {
                match it {
                    Item::Text { galley, x, y, g0, g1, links, .. } => {
                        let origin = page.min + Vec2::new(*x, *y - *g0);
                        let clip = Rect::from_min_max(Pos2::new(area.min.x, page.min.y + y - 1.0), Pos2::new(area.max.x, page.min.y + y + (g1 - g0) + 1.0));
                        painter.with_clip_rect(clip).galley(origin, galley.clone(), colors.ink);
                        if !links.is_empty() {
                            for (pt, is_click) in [(hover, false), (click, true)] {
                                let Some(pt) = pt.filter(|p| clip.contains(*p)) else { continue };
                                let c = galley.cursor_from_pos(pt - origin);
                                let rect = galley.pos_from_cursor(c);
                                if (rect.center().x - (pt - origin).x).abs() > 30.0 {
                                    continue;
                                }
                                let ci = c.index.0;
                                if let Some((_, l)) = links.iter().find(|(range, _)| range.contains(&ci) || (ci > 0 && range.contains(&(ci - 1)))) {
                                    if is_click {
                                        clicked_link = Some(l.clone());
                                    } else {
                                        over_link = true;
                                    }
                                }
                            }
                        }
                    }
                    Item::Image { path, rect, .. } => {
                        let tex = r.textures.entry(path.clone()).or_insert_with(|| {
                            let (w, h, rgba) = r.pictures.get(path).cloned().flatten().unwrap_or((1, 1, vec![0, 0, 0, 0]));
                            ctx.load_texture(format!("pic:{path}"), egui::ColorImage::from_rgba_unmultiplied([w, h], &rgba), egui::TextureOptions::LINEAR)
                        });
                        painter.image(tex.id(), rect.translate(page.min.to_vec2()), Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
                    }
                    Item::Rule { y, x0, x1 } => {
                        painter.line_segment([page.min + Vec2::new(*x0, *y), page.min + Vec2::new(*x1, *y)], Stroke::new(1.0, colors.muted));
                    }
                    Item::Row { cells, rect, header } => {
                        let rr = rect.translate(page.min.to_vec2());
                        if *header {
                            painter.rect_filled(rr, 0.0, colors.muted.gamma_multiply(0.18));
                        }
                        for (g, cr) in cells {
                            let cr = cr.translate(page.min.to_vec2());
                            painter.rect_stroke(cr, 0.0, Stroke::new(0.6, colors.muted), StrokeKind::Inside);
                            painter.galley(cr.min + Vec2::splat(4.0), g.clone(), colors.ink);
                        }
                    }
                }
            }
            // Where we are: chapter, page, whole book.
            let info = format!("{}  ·  {}  ·  {:.0}%", r.chapter_title(), tf("{0} / {1}. oldal", &[&(r.page + 1), &r.pages.len()]), r.percent());
            let g = ui.painter().layout_no_wrap(info, egui::FontId::proportional(12.5), colors.muted);
            ui.painter().galley(Pos2::new(area.center().x - g.size().x / 2.0, area.max.y - 22.0), g, colors.muted);
        }
        if over_link {
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if let Some(l) = clicked_link {
            self.follow(l);
        } else if let Some(pt) = click {
            // The left third goes back, the rest forward.
            self.note = None;
            self.turn(pt.x >= area.min.x + area.width() / 3.0);
        }
        if resp.hovered() {
            let dy = ui.input(|i| i.smooth_scroll_delta.y);
            self.wheel += dy;
            if self.wheel.abs() > 60.0 {
                self.turn(self.wheel < 0.0);
                self.wheel = 0.0;
            }
        }
    }

    fn note_window(&mut self, ctx: &egui::Context) {
        let Some(text) = self.note.clone() else { return };
        let mut open = true;
        egui::Window::new(t("Jegyzet")).open(&mut open).collapsible(false).resizable(false).default_width(420.0).anchor(egui::Align2::CENTER_BOTTOM, Vec2::new(0.0, -50.0)).show(ctx, |ui| {
            ui.set_max_width(420.0);
            egui::ScrollArea::vertical().max_height(220.0).show(ui, |ui| ui.label(text));
        });
        if !open || ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.note = None;
        }
    }

    fn keys(&mut self, ctx: &egui::Context) {
        if self.reader.is_none() || ctx.egui_wants_keyboard_input() {
            return;
        }
        let (fwd, back) = ctx.input(|i| {
            (
                i.key_pressed(Key::ArrowRight) || i.key_pressed(Key::PageDown) || (i.key_pressed(Key::Space) && !i.modifiers.shift),
                i.key_pressed(Key::ArrowLeft) || i.key_pressed(Key::PageUp) || (i.key_pressed(Key::Space) && i.modifiers.shift),
            )
        });
        if fwd {
            self.turn(true);
        } else if back {
            self.turn(false);
        }
    }
}

impl EguiApp for Books {
    fn new(ctx: &egui::Context) -> Self {
        i18n::register(&CATALOGS);
        fluxos_egui::fonts::with_document_fonts(ctx);
        let mut b = Books {
            shelf: Shelf::load(),
            scan: Some(Scan::new()),
            reader: None,
            settings: Settings::default(),
            panel: Panel::None,
            note: None,
            opening: None,
            dialog: None,
            covers: HashMap::new(),
            status: String::new(),
            title: String::new(),
            wheel: 0.0,
        };
        b.load_settings();
        b
    }

    fn open_file(&mut self, path: String) {
        self.open(&path);
    }

    fn settings_changed(&mut self) {
        self.title.clear();
    }

    fn ui(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        if self.poll() {
            ctx.request_repaint();
        }
        self.update_title();
        if self.reader.is_none() {
            self.shelf_view(ui);
            return;
        }
        self.keys(&ctx);
        egui::Panel::top("books-reader-top").show(ui, |ui| {
            ui.add_space(4.0);
            self.reader_bar(ui);
            ui.add_space(4.0);
        });
        if self.reader.is_none() {
            return;
        }
        if self.panel != Panel::None {
            egui::Panel::left("books-side").resizable(true).default_size(260.0).show(ui, |ui| {
                ui.add_space(6.0);
                self.side_panel(ui);
            });
        }
        egui::CentralPanel::default().frame(egui::Frame::NONE).show(ui, |ui| self.page_view(ui));
        self.note_window(&ctx);
    }
}

fluxos_egui::egui_app!(Books);

#[cfg(test)]
mod tests {
    use super::*;
    use epub::build::epub;

    fn app(ctx: &egui::Context) -> Books {
        let _ = data::write("shelf.tsv", b"");
        let _ = data::write(SETTINGS_FILE, b"");
        Books::new(ctx)
    }

    fn frame(b: &mut Books, ctx: &egui::Context) {
        let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(900.0, 640.0))), ..Default::default() };
        let mut o = ctx.run_ui(raw, |ui| b.ui(ui));
        o.textures_delta.clear();
    }

    fn sample() -> Vec<u8> {
        let long: String = (0..40).map(|i| format!("<p>{i}. Hosszú bekezdés a régi könyvtárról, ahol a polcok között csend volt és por.</p>")).collect();
        epub(
            "Próbakönyv",
            "Teszt Elek",
            &[
                ("1.xhtml", "Első fejezet", &format!("<h1>Első fejezet</h1><p>Lásd a jegyzetet<a epub:type=\"noteref\" href=\"#j1\"><sup>1</sup></a>.</p>{long}<aside epub:type=\"footnote\" id=\"j1\"><p>Ez a jegyzet.</p></aside>")),
                ("2.xhtml", "Második fejezet", "<h1>Második fejezet</h1><p>Vége.</p>"),
            ],
            None,
        )
    }

    #[test]
    fn every_text_is_translated() {
        let problems = i18n::check(std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/src")), &CATALOGS);
        assert!(problems.is_empty(), "{problems:#?}");
    }

    #[test]
    fn reads_turns_pages_across_chapters_and_remembers_the_place() {
        sys::test_put_shared("Könyvek/proba.epub", &sample());
        let ctx = fluxos_egui::new_context();
        let mut b = app(&ctx);
        for _ in 0..5 {
            frame(&mut b, &ctx);
        }
        assert_eq!(b.shelf.items.len(), 1);
        b.open("Könyvek/proba.epub");
        for _ in 0..3 {
            frame(&mut b, &ctx);
        }
        let pages = b.reader.as_ref().unwrap().pages.len();
        assert!(pages > 2, "{pages}");
        for _ in 0..pages {
            b.turn(true);
            frame(&mut b, &ctx);
        }
        let r = b.reader.as_ref().unwrap();
        assert_eq!((r.chapter, r.page), (1, 0), "on into the next chapter");
        b.turn(false);
        frame(&mut b, &ctx);
        let r = b.reader.as_ref().unwrap();
        assert_eq!((r.chapter, r.page), (0, pages - 1), "back to the previous chapter's last page");
        let pos = r.pos;
        b.close_book();
        let item = Shelf::load().find("Könyvek/proba.epub").cloned().unwrap();
        assert_eq!((item.chapter, item.pos), (0, pos));
        assert!(item.percent > 40.0);
        // A bigger font: the same place, on another page number.
        b.open("Könyvek/proba.epub");
        b.settings.size = 28.0;
        for _ in 0..3 {
            frame(&mut b, &ctx);
        }
        let r = b.reader.as_ref().unwrap();
        assert_eq!(r.chapter, 0);
        assert!(r.pages[r.page].start <= pos && r.pages.get(r.page + 1).is_none_or(|n| n.start > pos));
    }

    #[test]
    fn notes_bookmarks_and_contents() {
        let ctx = fluxos_egui::new_context();
        let mut b = app(&ctx);
        b.open_bytes("x.epub", sample());
        frame(&mut b, &ctx);
        b.follow((("OEBPS/1.xhtml".into(), Some("j1".into())), true));
        assert_eq!(b.note.as_deref(), Some("Ez a jegyzet."));
        b.note = None;
        b.add_bookmark();
        let marks = &b.shelf.find("x.epub").unwrap().bookmarks;
        assert_eq!(marks.len(), 1);
        assert!(marks[0].label.starts_with("Első fejezet — Első fejezet"), "{}", marks[0].label);
        let toc = b.reader.as_ref().unwrap().book.toc[1].clone();
        b.reader.as_mut().unwrap().go(&toc.path, None);
        frame(&mut b, &ctx);
        assert_eq!(b.reader.as_ref().unwrap().chapter, 1);
    }

    #[test]
    fn refuses_drm_and_garbage_with_a_reason() {
        let mut b = app(&fluxos_egui::new_context());
        b.open_bytes("rossz.epub", b"nem zip".to_vec());
        assert_eq!(b.status, t("Ez nem EPUB-fájl, vagy sérült."));
        assert!(b.reader.is_none());
    }
}
