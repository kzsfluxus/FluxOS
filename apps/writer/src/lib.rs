//! Dokumentum — word processor (egui, ABI v2).
//!
//! Opens .docx and .odt, saves .docx (see [`docx`], [`odt`]); the document
//! model is in [`doc`]. Pictures are runs of one character ([`doc::Img`]).
//! The page is drawn by hand: each paragraph is one egui galley (which does
//! the wrapping), while the cursor, the selection and typing are our own code.

pub mod doc;
pub mod docx;
pub mod odt;
mod pdf;

use fluxos_egui::i18n::{self, Catalog, Lang};
use fluxos_egui::{t, tf, FileErrorText};
use doc::{order_key, Align, Block, CellRef, Doc, Edit, Fmt, Img, PStyle, Para, Pos, TableOp, LINE_BREAK};
use std::collections::HashMap;
use egui::text::{CCursor, LayoutJob, TextWrapping};
use egui::{Align2, Color32, FontFamily, FontId, Key, Layout, Modifiers, Painter, Pos2, Rect, RichText, Sense, Stroke, TextFormat, Vec2};
use fluxos_egui::files::{self, Error, Pending};
use fluxos_egui::theme::{self, palette};
use fluxos_egui::{sys, EguiApp};
use std::sync::Arc;

/// Translations of this app's texts (the Hungarian text is the key).
pub const CATALOGS: [Catalog; 3] = [
    Catalog { lang: Lang::En, text: include_str!("../lang/en.txt") },
    Catalog { lang: Lang::De, text: include_str!("../lang/de.txt") },
    Catalog { lang: Lang::Fr, text: include_str!("../lang/fr.txt") },
];

/// What the open dialog offers.
pub const EXTENSIONS: [&str; 2] = ["docx", "odt"];
/// Pictures that can be inserted.
pub const IMAGE_EXTENSIONS: [&str; 3] = ["png", "jpg", "jpeg"];
pub const SAVE_EXTENSIONS: [&str; 1] = ["docx"];

/// Points to screen pixels at 100% (96 dpi).
const PX: f32 = 96.0 / 72.0;
/// Twips (1/1440 inch) to pixels.
const TWIP: f32 = 96.0 / 1440.0;
/// A4 width and margins (2.5 cm), in pixels.
const PAGE_W: f32 = 794.0;
const PAGE_H: f32 = 1123.0;
/// Grey gap between pages.
const PAGE_GAP: f32 = 24.0;
const MARGIN: f32 = 94.0;
const TEXT_W: f32 = PAGE_W - 2.0 * MARGIN;
/// List indent per level (0.5 inch, as Word).
const INDENT: f32 = 48.0;
/// Cell padding (Word's default 0.19 cm) and the gap around a table.
const CELL_PAD: Vec2 = Vec2::new(7.0, 3.0);
const TABLE_GAP: f32 = 8.0;
const INK: Color32 = Color32::from_rgb(0x1e, 0x1e, 0x1e);
const GRID: Color32 = Color32::from_rgb(0x70, 0x70, 0x70);
const PAGE_BG: Color32 = Color32::from_rgb(0xff, 0xff, 0xff);
const SELECTION: Color32 = Color32::from_rgba_unmultiplied_const(0x5f, 0xa8, 0xd3, 0x70);
const FOUND: Color32 = Color32::from_rgba_unmultiplied_const(0xff, 0xd8, 0x4a, 0x90);

const SIZES: [f32; 12] = [8.0, 9.0, 10.0, 11.0, 12.0, 14.0, 16.0, 18.0, 20.0, 24.0, 28.0, 36.0];
fn colors() -> [(&'static str, Option<u32>); 6] {
    [(t("Automatikus"), None), (t("Piros"), Some(0xC00000)), (t("Kék"), Some(0x1F4E79)), (t("Zöld"), Some(0x2E7D32)), (t("Narancs"), Some(0xC55A11)), (t("Szürke"), Some(0x7F7F7F))]
}
const FIND_ID: &str = "writer-find";

/// The family a run is shown with, and whether its bold has to be faked (no bold face).
/// With the document fonts: Liberation Sans, Serif or Mono by the font name in the file
/// (their sizes match Arial, Times New Roman and Courier New); otherwise the system fonts.
fn family_for(font: Option<&str>, bold: bool, doc_fonts: bool) -> (FontFamily, bool) {
    let f = font.unwrap_or("").to_lowercase();
    let mono = is_mono(&f);
    if !doc_fonts {
        return (if mono { FontFamily::Monospace } else { FontFamily::Proportional }, bold);
    }
    let serif = !mono && !f.contains("sans") && ["times", "georgia", "cambria", "garamond", "serif", "book antiqua", "palatino", "constantia", "century", "bookman"].iter().any(|s| f.contains(s));
    let kind = if mono {
        "mono"
    } else if serif {
        "serif"
    } else {
        "sans"
    };
    (FontFamily::Name(format!("doc-{kind}{}", if bold { "-bold" } else { "" }).into()), false)
}

/// Font names shown with the monospace system font; everything else uses the proportional one.
fn is_mono(font: &str) -> bool {
    let f = font.to_lowercase();
    ["courier", "consolas", "mono", "menlo", "lucida console", "hack"].iter().any(|m| f.contains(m))
}

fn page_top(k: usize) -> f32 {
    k as f32 * (PAGE_H + PAGE_GAP)
}
fn content_top(k: usize) -> f32 {
    page_top(k) + MARGIN
}
fn content_bottom(k: usize) -> f32 {
    page_top(k) + PAGE_H - MARGIN
}
/// The page a y coordinate (page coordinates) falls on.
fn page_of(y: f32) -> usize {
    (y.max(0.0) / (PAGE_H + PAGE_GAP)) as usize
}

/// 12345 → "12 345" / "12,345" / "12.345" (the interface language's digit grouping).
fn group(n: usize) -> String {
    fluxos_egui::locale::int(i18n::lang(), n as i64)
}

/// A toolbar toggle: label, tooltip, getter, setter.
type Toggle = (&'static str, &'static str, fn(&Fmt) -> bool, fn(&mut Fmt, bool));

/// One paragraph laid out on the page.
#[derive(Clone)]
struct Laid {
    galley: Arc<egui::Galley>,
    /// The bold parts only (drawn again, shifted, as there is no bold font).
    bold: Option<Arc<egui::Galley>>,
    /// Galley origin relative to the page's top-left corner.
    origin: Vec2,
    /// List marker and where it goes (page coordinates).
    marker: Option<(String, FontId, Pos2)>,
    /// Pictures: character offset, shown size, the picture.
    images: Vec<(usize, Vec2, Img)>,
    /// Galley index of the zero-width mark placed before each picture (see [`WriterApp::lay_para`]).
    marks: Vec<usize>,
}

impl Laid {
    /// Character offset in the paragraph → galley character index.
    fn g(&self, off: usize) -> usize {
        off + self.images.iter().filter(|(o, _, _)| *o < off).count()
    }
    /// Galley character index → character offset (between a mark and its picture: the picture's offset).
    fn m(&self, g: usize) -> usize {
        if let Some(j) = self.marks.iter().position(|&z| z + 1 == g) {
            return self.images[j].0;
        }
        g - self.marks.iter().filter(|&&z| z < g).count()
    }
    fn top(&self) -> f32 {
        self.origin.y + self.galley.rows.first().map_or(0.0, |r| r.min_y())
    }
    fn bottom(&self) -> f32 {
        self.origin.y + self.galley.rows.last().map_or(self.galley.size().y, |r| r.max_y())
    }
    fn shift(&mut self, dy: f32) {
        self.origin.y += dy;
        if let Some((_, _, at)) = &mut self.marker {
            at.y += dy;
        }
    }

    /// Moves the rows that would cross the bottom of a page to the next page.
    /// Returns the page the paragraph ends on.
    fn paginate(&mut self, mut page: usize) -> usize {
        let rows = &self.galley.rows;
        let n = rows.len();
        let oy = self.origin.y;
        let mut shifts = vec![0.0; n];
        let mut acc = 0.0;
        let mut first_break = true;
        let mut i = 0;
        while i < n {
            let top = oy + rows[i].min_y() + acc;
            let bottom = oy + rows[i].max_y() + acc;
            if bottom > content_bottom(page) + 0.5 && top > content_top(page) + 0.5 {
                // Widow and orphan control (as Word's default): no single line of a
                // paragraph alone at the bottom or the top of a page.
                let mut b = i;
                if first_break {
                    first_break = false;
                    let starts_at_top = oy + rows[0].min_y() <= content_top(page) + 0.5;
                    if n - b == 1 && b >= 1 {
                        b -= 1;
                    }
                    if b == 1 && !starts_at_top {
                        b = 0;
                    }
                    if b == 0 && starts_at_top {
                        // Taller than a page from its top: break where it overflows.
                        b = i;
                    }
                }
                page += 1;
                acc += content_top(page) - (oy + rows[b].min_y() + acc);
                for d in &mut shifts[b..i] {
                    *d = acc;
                }
            }
            shifts[i] = acc;
            i += 1;
        }
        let first = shifts.first().copied().unwrap_or(0.0);
        if first != 0.0 {
            // The whole paragraph starts on the next page.
            self.shift(first);
        }
        if shifts.iter().any(|&d| d != first) {
            fn move_rows(g: &Arc<egui::Galley>, shifts: &[f32], first: f32) -> Arc<egui::Galley> {
                let mut g2 = (**g).clone();
                for (row, d) in g2.rows.iter_mut().zip(shifts) {
                    row.pos.y += d - first;
                }
                let extra = shifts.last().copied().unwrap_or(0.0) - first;
                g2.rect.max.y += extra;
                g2.mesh_bounds.max.y += extra;
                Arc::new(g2)
            }
            self.galley = move_rows(&self.galley, &shifts, first);
            self.bold = self.bold.as_ref().map(|b| move_rows(b, &shifts, first));
        }
        page
    }
    /// Cursor rectangle in page coordinates.
    fn caret(&self, off: usize) -> Rect {
        // At a wrap point the cursor shows at the start of the next row.
        let cc = CCursor { prefer_next_row: true, ..CCursor::new(self.g(off)) };
        self.galley.pos_from_cursor(cc).translate(self.origin)
    }
    fn hit(&self, p: Vec2) -> usize {
        self.m(self.galley.cursor_from_pos(p - self.origin).index.0)
    }
}

struct LaidTable {
    /// Column boundaries and each row's top and bottom (page coordinates; rows
    /// may continue on the next page).
    xs: Vec<f32>,
    rows: Vec<(f32, f32)>,
    cells: Vec<Vec<Vec<Laid>>>,
}

impl LaidTable {
    fn row_rect(&self, r: usize) -> Rect {
        Rect::from_min_max(Pos2::new(self.xs[0], self.rows[r].0), Pos2::new(*self.xs.last().unwrap_or(&0.0), self.rows[r].1))
    }
    fn cell_rect(&self, r: usize, c: usize) -> Rect {
        Rect::from_min_max(Pos2::new(self.xs[c], self.rows[r].0), Pos2::new(self.xs[c + 1], self.rows[r].1))
    }
}

enum LaidBlock {
    Para(Laid),
    Table(LaidTable),
}

impl LaidBlock {
    fn top(&self) -> f32 {
        match self {
            LaidBlock::Para(l) => l.top(),
            LaidBlock::Table(t) => t.rows.first().map_or(0.0, |r| r.0),
        }
    }
    fn bottom(&self) -> f32 {
        match self {
            LaidBlock::Para(l) => l.bottom(),
            LaidBlock::Table(t) => t.rows.last().map_or(0.0, |r| r.1),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Toward {
    Nearest,
    Up,
    Down,
}

/// The item `y` falls on, given each item's (top, bottom); in a gap, by `toward`.
fn pick(n: usize, bounds: impl Fn(usize) -> (f32, f32), y: f32, toward: Toward) -> usize {
    let Some(i) = (0..n).find(|&i| y < bounds(i).1) else { return n.saturating_sub(1) };
    let (top, _) = bounds(i);
    if y >= top || i == 0 {
        return i;
    }
    match toward {
        Toward::Up => i - 1,
        Toward::Down => i,
        Toward::Nearest => {
            if top - y < y - bounds(i - 1).1 {
                i
            } else {
                i - 1
            }
        }
    }
}

/// Position in a list of laid paragraphs.
fn hit_paras(list: &[Laid], p: Vec2, toward: Toward) -> (usize, usize) {
    let i = pick(list.len(), |i| (list[i].top(), list[i].bottom()), p.y, toward);
    let l = &list[i];
    let y = p.y.clamp(l.top() + 1.0, (l.bottom() - 1.0).max(l.top() + 1.0));
    (i, l.hit(Vec2::new(p.x, y)))
}

struct File {
    path: String,
    /// Opened from .odt: saving writes .docx.
    odt: bool,
    /// The file had parts we do not keep: saving goes to a new name.
    unsupported: Vec<String>,
}

enum Ask {
    /// Unsaved changes, then: open this path / pick a file / start a new document.
    Discard(Next),
}

#[derive(Clone)]
enum Next {
    Open(String),
    Pick,
    New,
}

/// Laid-out paragraphs kept between layouts, by a hash of everything that
/// shapes them (text, formats, style, list label, position and width), with
/// their top at y = 0.
#[derive(Default)]
struct LayoutCache {
    /// (document revision, load count) of the current layout.
    key: Option<(u64, u64)>,
    paras: HashMap<u64, Laid>,
}

/// One layout pass over the cache: paragraphs found in `old` are reused (only
/// moved to their `y`), the rest are laid out; everything used goes to `used`.
struct Relayout<'a> {
    ctx: &'a egui::Context,
    doc_fonts: bool,
    old: HashMap<u64, Laid>,
    used: HashMap<u64, Laid>,
}

impl Relayout<'_> {
    fn lay(&mut self, p: &Para, label: Option<String>, x0: f32, width: f32, y: f32) -> Laid {
        let key = para_key(p, &label, x0, width);
        let base = match self.used.get(&key).or_else(|| self.old.get(&key)) {
            Some(l) => l.clone(),
            None => WriterApp::lay_para(self.ctx, self.doc_fonts, p, label, x0, width, 0.0),
        };
        self.used.entry(key).or_insert_with(|| base.clone());
        let mut l = base;
        l.shift(y);
        l
    }
}

/// Hash of a paragraph's look, for [`LayoutCache`].
fn para_key(p: &Para, label: &Option<String>, x0: f32, width: f32) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (p.style, p.level, p.align as u8, label, x0.to_bits(), width.to_bits()).hash(&mut h);
    for r in &p.runs {
        r.text.hash(&mut h);
        let f = &r.fmt;
        (f.bold, f.italic, f.underline, f.strike, f.size.map(f32::to_bits), f.color, &f.font).hash(&mut h);
        if let Some(i) = &r.image {
            (Arc::as_ptr(&i.data) as usize, i.w.to_bits(), i.h.to_bits()).hash(&mut h);
        }
    }
    h.finish()
}

/// Word counts: (document revision, load count, anchor, cursor) →
/// (document words, document characters, selection words and characters).
type CountCache = ((u64, u64, Pos, Pos), (usize, usize, Option<(usize, usize)>));

/// Search results for (query, document revision, load count).
type FindCache = (String, u64, u64, Vec<(Pos, Pos)>);

/// The find (and replace) bar.
pub struct Find {
    pub query: String,
    pub with: String,
    pub replace: bool,
    focus: bool,
    /// Matches for (query, document revision, load count).
    cache: Option<FindCache>,
}

pub struct WriterApp {
    pub doc: Doc,
    pub cur: Pos,
    pub anchor: Pos,
    /// Format for the next typed text, set by Ctrl+B etc. with nothing selected.
    pub typing: Option<Fmt>,
    /// Remembered x for up/down movement (page coordinates).
    h_pos: Option<f32>,
    laid: Vec<LaidBlock>,
    cache: LayoutCache,
    /// The Liberation document fonts are loaded (real bold, serif).
    doc_fonts: bool,
    /// Number of pages.
    pages: usize,
    view_h: f32,
    scroll_to_cursor: bool,
    file: Option<File>,
    /// Counts loads, so cached search results of an earlier document are not reused.
    loads: u64,
    pub status: String,
    status_error: bool,
    ask: Option<Ask>,
    show_unsupported: bool,
    pub find: Option<Find>,
    /// What we copied last: its text and its blocks (pasted with formatting when the text matches).
    clip: Option<(String, Vec<Block>)>,
    new_table: (usize, usize),
    /// Decoded pictures, by the address of their bytes (the Arc keeps it valid).
    textures: HashMap<usize, (std::sync::Arc<Vec<u8>>, Option<egui::TextureHandle>)>,
    picking_image: Option<Pending<Vec<String>>>,
    /// Word and character counts, for (revision, loads, selection).
    counts: Option<CountCache>,
    counted_at: f64,
    reading_image: Option<(String, Pending<Vec<u8>>)>,
    last_title: String,
    blink_reset: f64,
    reading: Option<(String, Pending<Vec<u8>>)>,
    picking: Option<Pending<Vec<String>>>,
    saving: Option<(String, Pending<()>)>,
    saving_as: Option<Pending<String>>,
    after_save: Option<Next>,
    /// PDF export: the file dialog, then the chosen path (the PDF is made in the
    /// next frame, which has the egui context), then the write.
    pdf_dialog: Option<Pending<String>>,
    pdf_path: Option<String>,
    pdf_writing: Option<(String, Pending<()>)>,
}

impl WriterApp {
    fn file_name(&self) -> String {
        self.file.as_ref().map(|d| d.path.rsplit('/').next().unwrap_or(&d.path).to_string()).unwrap_or_else(|| t("Új dokumentum").into())
    }

    fn set_status(&mut self, s: impl Into<String>, error: bool) {
        self.status = s.into();
        self.status_error = error;
    }

    fn update_title(&mut self) {
        let t = tf("Dokumentum — {0}{1}", &[&self.file_name(), &(if self.doc.dirty { " •" } else { "" })]);
        if t != self.last_title {
            sys::set_title(&t);
            self.last_title = t;
        }
    }

    /// Words and characters of the document, and of the selection if there is one.
    /// While typing, the document's numbers are refreshed at most every 0.4 s
    /// (`now` in seconds); `None` for `now` counts at once.
    pub fn counts_at(&mut self, now: Option<f64>) -> (usize, usize, Option<(usize, usize)>) {
        let key = (self.doc.revision(), self.loads, self.anchor, self.cur);
        if let Some((k, v)) = &self.counts {
            if *k == key {
                return *v;
            }
        }
        let recent = now.is_some_and(|t| t - self.counted_at < 0.4);
        let (w, c) = match &self.counts {
            // Same document, only the selection moved: keep the document's numbers.
            Some(((r, l, _, _), (w, c, _))) if (*r, *l) == (key.0, key.1) => (*w, *c),
            Some(((_, l, _, _), (w, c, _))) if recent && *l == key.1 => {
                // Typing: show the last numbers for now, count again shortly.
                let v = (*w, *c, self.has_sel().then(|| doc::count(&self.doc.text_range(self.anchor, self.cur))));
                return v;
            }
            _ => {
                self.counted_at = now.unwrap_or(0.0);
                self.doc.count_all()
            }
        };
        let sel = self.has_sel().then(|| doc::count(&self.doc.text_range(self.anchor, self.cur)));
        let v = (w, c, sel);
        self.counts = Some((key, v));
        v
    }

    pub fn counts(&mut self) -> (usize, usize, Option<(usize, usize)>) {
        self.counts_at(None)
    }

    /// Lays out the document (for the benchmark).
    pub fn layout_for_bench(&mut self, ctx: &egui::Context) {
        self.layout(ctx);
    }

    /// Number of pages (after the last layout).
    pub fn status_pages(&self) -> usize {
        self.pages
    }

    fn has_sel(&self) -> bool {
        !self.doc.span(self.anchor, self.cur).is_empty()
    }

    // --- editing ----------------------------------------------------------------

    /// Moves the cursor (and the anchor unless extending the selection).
    pub fn move_to(&mut self, p: Pos, extend: bool) {
        self.cur = self.doc.clamp(p);
        if !extend {
            self.anchor = self.cur;
        }
        self.typing = None;
        self.doc.break_merge();
        self.scroll_to_cursor = true;
    }

    fn select(&mut self, a: Pos, b: Pos) {
        self.anchor = self.doc.clamp(a);
        self.cur = self.doc.clamp(b);
        self.typing = None;
        self.doc.break_merge();
        self.scroll_to_cursor = true;
    }

    fn collapse(&mut self, p: Pos) {
        self.cur = p;
        self.anchor = p;
        self.h_pos = None;
        self.scroll_to_cursor = true;
    }

    /// The format typed text gets: the pending one, the selection's first character's, or the one before the cursor.
    fn input_fmt(&self) -> Fmt {
        if let Some(f) = &self.typing {
            return f.clone();
        }
        let s = self.doc.span(self.anchor, self.cur);
        let a = s.start();
        if s.is_empty() {
            self.doc.fmt_at(a)
        } else {
            self.doc.fmt_at(Pos { off: a.off + 1, ..a })
        }
    }

    /// Types or pastes `text` over the selection ('\n' = new paragraph).
    pub fn insert(&mut self, text: &str) {
        let f = self.input_fmt();
        let kind = if text.chars().count() == 1 && !self.has_sel() { Edit::Typing } else { Edit::Other };
        let p = self.doc.replace(self.anchor, self.cur, text, &f, kind);
        self.collapse(p);
        self.typing = None;
    }

    pub fn enter(&mut self) {
        let p = self.doc.para(self.cur);
        if !self.has_sel() && p.style.is_list() && p.is_empty() {
            // Enter on an empty list item ends the list (as in Word).
            self.doc.set_paras(self.cur, self.cur, |p| {
                p.style = PStyle::Normal;
                p.level = 0;
            });
            return;
        }
        let f = self.input_fmt();
        let p = self.doc.replace(self.anchor, self.cur, "\n", &f, Edit::Typing);
        self.collapse(p);
        self.typing = None;
    }

    pub fn backspace(&mut self, word: bool) {
        if self.has_sel() {
            return self.delete_sel();
        }
        let a = self.doc.clamp(self.cur);
        if a.off == 0 && self.doc.para(a).page_break {
            // Backspace right after a page break removes the break.
            self.doc.set_paras(a, a, |p| p.page_break = false);
            return;
        }
        if a.off == 0 {
            let p = self.doc.para(a);
            if p.style.is_list() {
                // At the start of a list item: first step out a level, then out of the list.
                self.doc.set_paras(a, a, |p| {
                    if p.level > 0 {
                        p.level -= 1;
                    } else {
                        p.style = PStyle::Normal;
                    }
                });
                return;
            }
        }
        let from = if word { self.doc.prev_word(a) } else { self.doc.step(a, false) };
        if from.cell != a.cell {
            // Not across a cell border: after a table, go into it instead.
            if a.cell.is_none() && from.cell.is_some() {
                self.move_to(from, false);
            }
            return;
        }
        let p = self.doc.delete(from, a, Edit::Deleting);
        self.collapse(p);
    }

    /// Ctrl+Enter: the rest starts on a new page.
    pub fn page_break(&mut self) {
        if self.cur.cell.is_some() || self.anchor.cell != self.cur.cell {
            return self.set_status(t("Táblázatban nem lehet oldaltörés."), true);
        }
        let p = self.doc.page_break(self.anchor, self.cur);
        self.collapse(p);
    }

    pub fn delete_forward(&mut self, word: bool) {
        if self.has_sel() {
            return self.delete_sel();
        }
        let a = self.doc.clamp(self.cur);
        let to = if word { self.doc.next_word(a) } else { self.doc.step(a, true) };
        if to.cell != a.cell || to == a {
            return;
        }
        let p = self.doc.delete(a, to, Edit::Deleting);
        self.collapse(p);
    }

    fn delete_sel(&mut self) {
        let p = self.doc.delete(self.anchor, self.cur, Edit::Other);
        self.collapse(p);
    }

    /// Tab: in a table the next cell; in a list (at the start of an item, or
    /// with a selection) the level; otherwise a tab character.
    pub fn tab(&mut self, back: bool) {
        if self.cur.cell.is_some() && self.anchor.cell == self.cur.cell {
            if let Some((a, b)) = self.doc.next_cell(self.cur, back) {
                self.select(a, b);
            }
            return;
        }
        let s = self.doc.span(self.anchor, self.cur);
        let in_list = s.flow == self.cur.cell && (s.a.0..=s.b.0).all(|i| self.doc.flow(s.flow)[i].para().is_some_and(|p| p.style.is_list()));
        if in_list && (!s.is_empty() || s.a.1 == 0 || back) {
            self.doc.set_paras(self.anchor, self.cur, |p| p.level = if back { p.level.saturating_sub(1) } else { (p.level + 1).min(8) });
        } else if !back {
            self.insert("\t");
        }
    }

    /// Whether the selection (or the typing format) has a property.
    pub fn has(&self, f: impl Fn(&Fmt) -> bool) -> bool {
        if let Some(t) = &self.typing {
            return f(t);
        }
        self.doc.all_fmt(self.anchor, self.cur, f)
    }

    /// Applies a character format to the selection, or to what is typed next.
    pub fn apply(&mut self, f: impl Fn(&mut Fmt)) {
        if self.has_sel() {
            self.doc.format(self.anchor, self.cur, f);
        } else {
            let mut t = self.input_fmt();
            f(&mut t);
            self.typing = Some(t);
        }
    }

    pub fn toggle(&mut self, get: fn(&Fmt) -> bool, set: fn(&mut Fmt, bool)) {
        let v = !self.has(get);
        self.apply(|f| set(f, v));
    }

    pub fn set_style(&mut self, s: PStyle) {
        self.doc.set_paras(self.anchor, self.cur, |p| {
            p.style = s;
            if !s.is_list() {
                p.level = 0;
            }
        });
    }

    pub fn set_align(&mut self, a: Align) {
        self.doc.set_paras(self.anchor, self.cur, |p| p.align = a);
    }

    pub fn copy(&mut self, ctx: &egui::Context) {
        if !self.has_sel() {
            return;
        }
        let text = self.doc.text_range(self.anchor, self.cur);
        self.clip = Some((text.clone(), self.doc.slice(self.anchor, self.cur)));
        ctx.copy_text(text);
    }

    /// Pastes text: our own copy comes back with its formatting and tables.
    pub fn paste(&mut self, text: &str) {
        let norm = text.replace("\r\n", "\n");
        if let Some((t, blocks)) = &self.clip {
            if *t == norm {
                let blocks = blocks.clone();
                let p = self.doc.insert_blocks(self.anchor, self.cur, &blocks);
                return self.collapse(p);
            }
        }
        self.insert(&norm);
    }

    pub fn undo(&mut self) {
        if let Some((a, b)) = self.doc.undo() {
            self.select(a, b);
            self.anchor = self.cur;
        }
    }

    pub fn redo(&mut self) {
        if let Some((a, b)) = self.doc.redo() {
            self.select(a, b);
            self.anchor = self.cur;
        }
    }

    pub fn insert_table(&mut self, rows: usize, cols: usize) {
        if self.has_sel() {
            self.delete_sel();
        }
        match self.doc.insert_table(self.cur, rows, cols) {
            Some(p) => self.collapse(p),
            None => self.set_status(t("Táblázatba nem lehet táblázatot szúrni."), true),
        }
    }

    pub fn table_op(&mut self, op: TableOp) {
        let p = self.doc.table_op(self.cur, op);
        self.collapse(p);
    }

    // --- find and replace -------------------------------------------------------

    pub fn open_find(&mut self, replace: bool) {
        let s = self.doc.span(self.anchor, self.cur);
        let picked = (!s.is_empty()).then(|| self.doc.text_range(self.anchor, self.cur)).filter(|t| !t.contains(['\n', '\t']) && t.chars().count() <= 80);
        let f = self.find.get_or_insert(Find { query: String::new(), with: String::new(), replace, focus: true, cache: None });
        f.replace = replace;
        f.focus = true;
        if let Some(t) = picked {
            f.query = t;
        }
    }

    /// Current matches (recomputed when the query or the document changes).
    pub fn matches(&mut self) -> Vec<(Pos, Pos)> {
        let Some(f) = self.find.as_mut() else { return Vec::new() };
        let key = (f.query.clone(), self.doc.revision(), self.loads);
        match &f.cache {
            Some((q, r, l, m)) if (q, *r, *l) == (&key.0, key.1, key.2) => m.clone(),
            _ => {
                let m = self.doc.find_all(&f.query);
                f.cache = Some((key.0, key.1, key.2, m.clone()));
                m
            }
        }
    }

    /// Selects the next (or previous) match after the cursor.
    pub fn find_next(&mut self, back: bool) {
        let m = self.matches();
        if m.is_empty() {
            let q = self.find.as_ref().map(|f| f.query.clone()).unwrap_or_default();
            if !q.is_empty() {
                self.set_status(tf("Nincs találat: „{0}”", &[&q]), true);
            }
            return;
        }
        let s = self.doc.span(self.anchor, self.cur);
        let (from_a, from_b) = (order_key(s.start()), order_key(s.end()));
        let i = if back {
            m.iter().rposition(|(a, _)| order_key(*a) < from_a).unwrap_or(m.len() - 1)
        } else {
            m.iter().position(|(a, _)| order_key(*a) >= from_b).unwrap_or(0)
        };
        self.select(m[i].0, m[i].1);
        self.set_status(tf("{0}. találat / {1}", &[&(i + 1), &m.len()]), false);
    }

    /// Replaces the selected match and goes to the next one.
    pub fn replace_one(&mut self) {
        let Some(with) = self.find.as_ref().map(|f| f.with.clone()) else { return };
        let m = self.matches();
        let sel = (self.anchor.min_key(self.cur), self.anchor.max_key(self.cur));
        if let Some(hit) = m.iter().find(|(a, b)| (*a, *b) == sel) {
            self.doc.replace_matches(&[*hit], &with);
            let after = Pos { off: hit.0.off + with.chars().count(), ..hit.0 };
            self.collapse(after);
        }
        self.find_next(false);
    }

    pub fn replace_all(&mut self) {
        let Some(with) = self.find.as_ref().map(|f| f.with.clone()) else { return };
        let m = self.matches();
        let n = self.doc.replace_matches(&m, &with);
        let p = self.doc.clamp(self.cur);
        self.collapse(p);
        self.set_status(if n == 0 { t("Nincs mit cserélni.").to_string() } else { tf("{0} csere", &[&n]) }, false);
    }

    // --- files ------------------------------------------------------------------

    fn request(&mut self, next: Next) {
        if self.doc.dirty {
            self.ask = Some(Ask::Discard(next));
        } else {
            self.go(next);
        }
    }

    fn go(&mut self, next: Next) {
        match next {
            Next::Open(p) => self.open(&p),
            Next::Pick => self.picking = Some(files::open_dialog(&EXTENSIONS, false)),
            Next::New => {
                self.doc = Doc::new();
                self.loads += 1;
                self.file = None;
                self.show_unsupported = false;
                self.move_to(Pos::default(), false);
                self.set_status(t("Új dokumentum"), false);
            }
        }
    }

    /// A new, empty document (no questions asked).
    pub fn go_new(&mut self) {
        self.go(Next::New);
    }

    pub fn open(&mut self, path: &str) {
        self.set_status(tf("Megnyitás: {0}", &[&path]), false);
        self.reading = Some((path.to_string(), files::read(path)));
    }

    /// Loads file contents (separate from the read, for tests).
    pub fn load(&mut self, path: &str, bytes: Vec<u8>) {
        let odt = path.to_lowercase().ends_with(".odt");
        let read = if odt { odt::read(bytes) } else { docx::read(bytes) };
        match read {
            Ok(l) => {
                self.doc = l.doc;
                self.loads += 1;
                self.show_unsupported = !l.unsupported.is_empty() || odt;
                self.file = Some(File { path: path.to_string(), odt, unsupported: l.unsupported });
                let p = self.doc.start();
                self.move_to(p, false);
                self.set_status("", false);
            }
            Err(e) => self.set_status(tf("Nem nyitható meg: {0}", &[&e]), true),
        }
    }

    pub fn save(&mut self) {
        match &self.file {
            Some(f) if f.unsupported.is_empty() && !f.odt => {
                let p = f.path.clone();
                self.write_to(p);
            }
            _ => self.save_as(),
        }
    }

    pub fn save_as(&mut self) {
        let n = self.file_name();
        let stem = n.rsplit_once('.').map_or(n.as_str(), |(s, _)| s).to_string();
        let name = match &self.file {
            Some(f) if !f.unsupported.is_empty() => format!("{stem}-szerk.docx"),
            Some(f) if f.odt => format!("{stem}.docx"),
            Some(_) => n,
            None => t("dokumentum.docx").into(),
        };
        self.saving_as = Some(files::save_dialog(&name, &SAVE_EXTENSIONS));
    }

    /// Asks where to save the PDF ("<name>.pdf").
    pub fn export_pdf(&mut self) {
        let n = self.file_name();
        let stem = n.rsplit_once('.').map_or(n.as_str(), |(s, _)| s).to_string();
        self.pdf_dialog = Some(files::save_dialog(&format!("{stem}.pdf"), &["pdf"]));
    }

    /// The document as a PDF in the browser's print dialog (`files:export`).
    pub fn print_pdf(&mut self, ctx: &egui::Context) {
        let bytes = self.pdf_bytes(ctx);
        match files::print(&bytes, files::Shown::Pdf) {
            Ok(()) => self.set_status(t("Nyomtatás: a böngésző nyomtatási ablaka nyílik meg"), false),
            Err(e) => self.set_status(tf("A nyomtatás nem indítható: {0}", &[&e.text()]), true),
        }
    }

    /// Makes the PDF for a chosen path and starts writing it.
    fn write_pdf(&mut self, ctx: &egui::Context) {
        let Some(path) = self.pdf_path.take() else { return };
        let path = if path.to_lowercase().ends_with(".pdf") { path } else { format!("{path}.pdf") };
        let bytes = self.pdf_bytes(ctx);
        self.set_status(tf("PDF készül: {0}", &[&path]), false);
        self.pdf_writing = Some((path.clone(), files::write(&path, &bytes)));
    }

    fn write_to(&mut self, path: String) {
        let lower = path.to_lowercase();
        if lower.ends_with(".odt") {
            self.after_save = None;
            return self.set_status(t("Az .odt-be mentés még nem támogatott: válassz .docx-et."), true);
        }
        let path = if lower.ends_with(".docx") { path } else { format!("{path}.docx") };
        let bytes = docx::write(&self.doc);
        self.set_status(tf("Mentés: {0}", &[&path]), false);
        self.saving = Some((path.clone(), files::write(&path, &bytes)));
    }

    fn poll_files(&mut self) -> bool {
        let mut changed = false;
        if let Some((path, p)) = self.reading.as_mut() {
            if let Some(r) = p.poll() {
                let path = path.clone();
                self.reading = None;
                changed = true;
                match r {
                    Ok(bytes) => self.load(&path, bytes),
                    Err(e) => self.set_status(format!("{path}: {}", e.text()), true),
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
                Err(e) => self.set_status(e.text(), true),
            }
        }
        if let Some(r) = self.saving_as.as_mut().and_then(Pending::poll) {
            self.saving_as = None;
            changed = true;
            match r {
                Ok(path) => self.write_to(path),
                Err(Error::Cancelled) => self.after_save = None,
                Err(e) => self.set_status(e.text(), true),
            }
        }
        if let Some(r) = self.pdf_dialog.as_mut().and_then(Pending::poll) {
            self.pdf_dialog = None;
            changed = true;
            match r {
                Ok(path) => self.pdf_path = Some(path),
                Err(Error::Cancelled) => {}
                Err(e) => self.set_status(e.text(), true),
            }
        }
        if let Some((path, p)) = self.pdf_writing.as_mut() {
            if let Some(r) = p.poll() {
                let path = path.clone();
                self.pdf_writing = None;
                changed = true;
                match r {
                    Ok(()) => self.set_status(tf("PDF elkészült: {0}", &[&path]), false),
                    Err(e) => self.set_status(tf("A PDF nem menthető: {0}", &[&e.text()]), true),
                }
            }
        }
        if let Some((path, p)) = self.saving.as_mut() {
            if let Some(r) = p.poll() {
                let path = path.clone();
                self.saving = None;
                changed = true;
                match r {
                    Ok(()) => {
                        self.doc.dirty = false;
                        self.file = Some(File { path: path.clone(), odt: false, unsupported: Vec::new() });
                        self.show_unsupported = false;
                        self.set_status(tf("Mentve: {0}", &[&path]), false);
                        if let Some(n) = self.after_save.take() {
                            self.go(n);
                        }
                    }
                    Err(e) => {
                        self.after_save = None;
                        self.set_status(tf("Mentési hiba: {0}", &[&e.text()]), true);
                    }
                }
            }
        }
        changed
    }

    fn busy(&self) -> bool {
        self.reading.is_some() || self.picking.is_some() || self.saving.is_some() || self.saving_as.is_some() || self.picking_image.is_some() || self.reading_image.is_some() || self.pdf_dialog.is_some() || self.pdf_path.is_some() || self.pdf_writing.is_some()
    }

    fn poll_images(&mut self) -> bool {
        let mut changed = false;
        if let Some(r) = self.picking_image.as_mut().and_then(Pending::poll) {
            self.picking_image = None;
            changed = true;
            match r {
                Ok(paths) => {
                    if let Some(p) = paths.first() {
                        self.reading_image = Some((p.clone(), files::read(p)));
                    }
                }
                Err(Error::Cancelled) => {}
                Err(e) => self.set_status(e.text(), true),
            }
        }
        if let Some((path, p)) = self.reading_image.as_mut() {
            if let Some(r) = p.poll() {
                let path = path.clone();
                self.reading_image = None;
                changed = true;
                match r {
                    Ok(bytes) => self.insert_image_bytes(&path, bytes),
                    Err(e) => self.set_status(format!("{path}: {}", e.text()), true),
                }
            }
        }
        changed
    }

    /// Inserts a PNG or JPEG at the cursor (a sideways phone photo is turned upright first).
    pub fn insert_image_bytes(&mut self, name: &str, mut bytes: Vec<u8>) {
        let o = fluxos_media::exif_orientation(&bytes);
        if o != 1 {
            if let Some(up) = fluxos_media::decode(&bytes).ok().map(|i| fluxos_media::apply_orientation(i, o)).and_then(|i| fluxos_media::encode_jpeg(&i, 90).ok()) {
                bytes = up;
            }
        }
        match Img::from_bytes(bytes, TEXT_W) {
            Some(img) => {
                let p = self.doc.insert_image(self.anchor, self.cur, img);
                self.collapse(p);
                self.set_status("", false);
            }
            None => self.set_status(tf("{0}: nem PNG vagy JPEG kép", &[&name]), true),
        }
    }

    /// The texture of a picture (decoded once, scaled down for the screen).
    fn texture(&mut self, ctx: &egui::Context, img: &Img) -> Option<egui::TextureHandle> {
        let key = std::sync::Arc::as_ptr(&img.data) as usize;
        if let Some((_, t)) = self.textures.get(&key) {
            return t.clone();
        }
        let tex = fluxos_media::decode(&img.data).ok().map(|i| {
            let i = fluxos_media::apply_orientation(i, fluxos_media::exif_orientation(&img.data));
            let i = fluxos_media::downscale(&i, 1200);
            let c = egui::ColorImage::from_rgba_unmultiplied([i.w as usize, i.h as usize], &i.px);
            ctx.load_texture(format!("writer-img-{key}"), c, egui::TextureOptions::LINEAR)
        });
        self.textures.insert(key, (img.data.clone(), tex.clone()));
        tex
    }

    // --- layout -------------------------------------------------------------------

    /// Lays out one paragraph with its top at `y`.
    fn lay_para(ctx: &egui::Context, doc_fonts: bool, p: &Para, label: Option<String>, x0: f32, width: f32, y: f32) -> Laid {
        let indent = if p.style.is_list() { INDENT * (p.level as f32 + 1.0) } else { 0.0 };
        let width = (width - indent).max(20.0);
        let mut job = LayoutJob { wrap: TextWrapping::wrap_at_width(width), justify: p.align == Align::Justify, ..Default::default() };
        job.halign = match p.align {
            Align::Center => egui::Align::Center,
            Align::Right => egui::Align::RIGHT,
            _ => egui::Align::LEFT,
        };
        let mut bold_job = job.clone();
        let mut any_bold = false;
        let mut first_font = None;
        let mut images = Vec::new();
        let mut marks = Vec::new();
        let mut off = 0;
        for r in &p.runs {
            let n = r.text.chars().count();
            if let Some(img) = &r.image {
                // A picture is laid out as a tiny invisible character with its width as
                // letter spacing — which egui puts *before* a glyph, and drops at the start
                // of a row. So a zero-width mark goes first: the picture's glyph is never
                // first in a row, and the picture fills the space just before it.
                let k = (width / img.w).min(1.0);
                let size = Vec2::new(img.w * k, img.h * k);
                let mark = TextFormat { font_id: FontId::proportional(1.0), color: Color32::TRANSPARENT, line_height: Some(size.y + 2.0), valign: egui::Align::BOTTOM, ..Default::default() };
                let pic = TextFormat { extra_letter_spacing: size.x, ..mark.clone() };
                marks.push(job.text.chars().count());
                for j in [&mut job, &mut bold_job] {
                    j.append("\u{200B}", 0.0, mark.clone());
                    j.append(&r.text, 0.0, pic.clone());
                }
                images.push((off, size, img.clone()));
                off += n;
                continue;
            }
            off += n;
            let size = r.fmt.size.unwrap_or(p.style.size()) * PX;
            let bold = r.fmt.bold || p.style.bold();
            let (family, fake_bold) = family_for(r.fmt.font.as_deref(), bold, doc_fonts);
            let font_id = FontId::new(size, family);
            first_font.get_or_insert(font_id.clone());
            let color = r.fmt.color.map_or(INK, |c| Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8));
            let line = Stroke::new((size / 14.0).max(1.0), color);
            let f = TextFormat {
                font_id,
                color,
                italics: r.fmt.italic,
                underline: if r.fmt.underline { line } else { Stroke::NONE },
                strikethrough: if r.fmt.strike { line } else { Stroke::NONE },
                ..Default::default()
            };
            any_bold |= fake_bold && !r.text.is_empty();
            job.append(&r.text, 0.0, f.clone());
            bold_job.append(&r.text, 0.0, TextFormat { color: if fake_bold { color } else { Color32::TRANSPARENT }, underline: Stroke::NONE, strikethrough: Stroke::NONE, ..f });
        }
        let galley = ctx.fonts_mut(|f| f.layout_job(job));
        let bold = any_bold.then(|| ctx.fonts_mut(|f| f.layout_job(bold_job)));
        let ox = x0
            + indent
            + match p.align {
                Align::Center => width / 2.0,
                Align::Right => width,
                _ => 0.0,
            };
        let marker = label.map(|l| {
            let font = first_font.clone().unwrap_or_else(|| FontId::proportional(11.0 * PX));
            let row_h = galley.rows.first().map_or(galley.size().y, |r| r.height());
            (l, font, Pos2::new(x0 + indent - 6.0, y + row_h / 2.0))
        });
        Laid { galley, bold, origin: Vec2::new(ox, y), marker, images, marks }
    }

    fn layout(&mut self, ctx: &egui::Context) {
        let key = (self.doc.revision(), self.loads);
        if self.cache.key == Some(key) && !self.laid.is_empty() {
            return;
        }
        let old = std::mem::take(&mut self.cache.paras);
        let mut rl = Relayout { ctx, doc_fonts: self.doc_fonts, used: HashMap::with_capacity(old.len()), old };
        let labels = self.doc.list_labels(None);
        let mut laid = Vec::with_capacity(self.doc.blocks.len());
        let mut page = 0;
        let mut y = content_top(0);
        let mut prev_after = 0.0f32;
        let at_top = |y: f32, page: usize| y <= content_top(page) + 0.5;
        let n = self.doc.blocks.len();
        for (i, (b, label)) in self.doc.blocks.iter().zip(labels).enumerate() {
            match b {
                Block::Para(p) => {
                    if p.page_break && !at_top(y, page) {
                        page += 1;
                        y = content_top(page);
                    }
                    let (before, after) = p.style.spacing();
                    // No space before at the top of a page.
                    if !at_top(y, page) {
                        y += (before * PX).max(prev_after);
                    }
                    prev_after = after * PX;
                    let mut l = rl.lay(p, label, MARGIN, TEXT_W, y);
                    let start = page;
                    page = l.paginate(page);
                    // A heading stays with what follows: if fewer than two lines would fit after it, it goes to the next page.
                    let heading = matches!(p.style, PStyle::Heading(_) | PStyle::Title);
                    if heading && i + 1 < n && page == start && !at_top(l.top(), page) && l.bottom() + prev_after + 2.0 * 16.0 * PX > content_bottom(page) {
                        page += 1;
                        l.shift(content_top(page) - l.top());
                    }
                    y = l.bottom();
                    laid.push(LaidBlock::Para(l));
                }
                Block::Table(t) => {
                    if !at_top(y, page) {
                        y += TABLE_GAP.max(prev_after);
                    }
                    prev_after = TABLE_GAP;
                    let total: f32 = t.widths.iter().sum::<f32>() * TWIP;
                    let scale = if total > TEXT_W { TEXT_W / total } else { 1.0 };
                    let mut xs = vec![MARGIN];
                    for w in &t.widths {
                        let last = *xs.last().unwrap_or(&MARGIN);
                        xs.push(last + (w * TWIP * scale).max(24.0));
                    }
                    let mut rows = Vec::with_capacity(t.rows.len());
                    let mut cells = Vec::with_capacity(t.rows.len());
                    for (r, row) in t.rows.iter().enumerate() {
                        let mut row_laid = Vec::with_capacity(row.len());
                        let mut h = 0.0f32;
                        for (c, cell) in row.iter().enumerate() {
                            let cl = self.doc.list_labels(Some(CellRef { table: i, row: r, col: c }));
                            let mut cy = y + CELL_PAD.y;
                            let mut list = Vec::with_capacity(cell.blocks.len());
                            for (cb, lab) in cell.blocks.iter().zip(cl) {
                                let Block::Para(p) = cb else { continue };
                                let l = rl.lay(p, lab, xs[c] + CELL_PAD.x, xs[c + 1] - xs[c] - 2.0 * CELL_PAD.x, cy);
                                cy = l.bottom() + 2.0;
                                list.push(l);
                            }
                            h = h.max(cy - 2.0 - y + CELL_PAD.y);
                            row_laid.push(list);
                        }
                        // A row that does not fit goes to the next page whole.
                        if y + h > content_bottom(page) + 0.5 && !at_top(y, page) {
                            page += 1;
                            let dy = content_top(page) - y;
                            row_laid.iter_mut().flatten().for_each(|l| l.shift(dy));
                            y += dy;
                        }
                        rows.push((y, y + h));
                        y += h;
                        page = page.max(page_of(y - 0.5));
                        cells.push(row_laid);
                    }
                    laid.push(LaidBlock::Table(LaidTable { xs, rows, cells }));
                }
            }
        }
        self.pages = page + 1;
        self.laid = laid;
        // Only what this layout used stays (old paragraphs drop out).
        self.cache = LayoutCache { key: Some(key), paras: rl.used };
    }

    fn laid_para(&self, p: Pos) -> Option<&Laid> {
        match (p.cell, self.laid.get(p.cell.map_or(p.para, |c| c.table))?) {
            (None, LaidBlock::Para(l)) => Some(l),
            (Some(c), LaidBlock::Table(t)) => t.cells.get(c.row)?.get(c.col)?.get(p.para),
            _ => None,
        }
    }

    fn cell_rect(&self, c: CellRef) -> Option<Rect> {
        match self.laid.get(c.table)? {
            LaidBlock::Table(t) => Some(t.cell_rect(c.row, c.col)),
            LaidBlock::Para(_) => None,
        }
    }

    /// The document position at a page point.
    fn hit(&self, p: Vec2, toward: Toward) -> Pos {
        if self.laid.is_empty() {
            return Pos::default();
        }
        let i = pick(self.laid.len(), |i| (self.laid[i].top(), self.laid[i].bottom()), p.y, toward);
        match &self.laid[i] {
            LaidBlock::Para(l) => {
                let y = p.y.clamp(l.top() + 1.0, (l.bottom() - 1.0).max(l.top() + 1.0));
                Pos::new(i, l.hit(Vec2::new(p.x, y)))
            }
            LaidBlock::Table(t) => {
                let r = pick(t.rows.len(), |r| t.rows[r], p.y, Toward::Nearest);
                let c = (0..t.xs.len() - 1).find(|&c| p.x < t.xs[c + 1]).unwrap_or(t.xs.len() - 2);
                let (para, off) = hit_paras(&t.cells[r][c], p, toward);
                Pos::in_cell(CellRef { table: i, row: r, col: c }, para, off)
            }
        }
    }

    fn caret(&self, p: Pos) -> Option<Rect> {
        self.laid_para(p).map(|l| l.caret(p.off))
    }

    /// Up/down by one line, or by a page.
    fn vertical(&mut self, down: bool, page: bool, extend: bool) {
        let Some(c) = self.caret(self.cur) else { return };
        let x = *self.h_pos.get_or_insert(c.center().x);
        let dy = if page { self.view_h.max(100.0) - 40.0 } else { 2.0 };
        let mut target = if down { Pos2::new(x, c.max.y + dy) } else { Pos2::new(x, c.min.y - dy) };
        let first_top = self.laid.first().map_or(0.0, LaidBlock::top);
        let last_bottom = self.laid.last().map_or(0.0, LaidBlock::bottom);
        let mut to = self.hit(target.to_vec2(), if down { Toward::Down } else { Toward::Up });
        // Still in the same cell (no more lines in it): continue past the cell's edge.
        if let (Some(cell), true) = (self.cur.cell, to.cell == self.cur.cell && to.para == self.cur.para && self.caret(to).map(|r| r.min.y) == Some(c.min.y)) {
            if let Some(r) = self.cell_rect(cell) {
                target.y = if down { r.max.y + 2.0 } else { r.min.y - 2.0 };
                to = self.hit(target.to_vec2(), if down { Toward::Down } else { Toward::Up });
            }
        }
        if !down && target.y < first_top {
            to = self.doc.start();
        } else if down && target.y > last_bottom {
            to = self.doc.end();
        }
        let keep = self.h_pos;
        self.move_to(to, extend);
        self.h_pos = keep;
    }

    fn row_edge(&mut self, end: bool, extend: bool) {
        let Some(l) = self.laid_para(self.cur) else { return };
        let cc = CCursor { prefer_next_row: true, ..CCursor::new(l.g(self.cur.off)) };
        let to = if end { l.galley.cursor_end_of_row(&cc) } else { l.galley.cursor_begin_of_row(&cc) };
        let p = Pos { off: l.m(to.index.0), ..self.cur };
        self.move_to(p, extend);
    }

    // --- keyboard -------------------------------------------------------------------

    fn keys(&mut self, ctx: &egui::Context) {
        // Find shortcuts work while typing in the find bar too.
        let pressed = |k: Key, m: Modifiers| ctx.input_mut(|i| i.consume_key(m, k));
        if pressed(Key::F, Modifiers::COMMAND) {
            self.open_find(false);
        }
        if pressed(Key::H, Modifiers::COMMAND) {
            self.open_find(true);
        }
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        let events = ctx.input(|i| i.events.clone());
        for ev in events {
            match ev {
                egui::Event::Text(t) if !t.chars().any(char::is_control) => self.insert(&t),
                egui::Event::Paste(t) => self.paste(&t),
                egui::Event::Copy => self.copy(ctx),
                egui::Event::Cut => {
                    self.copy(ctx);
                    self.delete_sel();
                }
                egui::Event::Key { key, pressed: true, modifiers: m, .. } => self.key(key, m),
                _ => {}
            }
        }
    }

    pub fn key(&mut self, key: Key, m: Modifiers) {
        self.blink_reset = 0.0;
        let ext = m.shift;
        if m.command && m.alt {
            match key {
                Key::Num1 => self.set_style(PStyle::Heading(1)),
                Key::Num2 => self.set_style(PStyle::Heading(2)),
                Key::Num3 => self.set_style(PStyle::Heading(3)),
                Key::Num0 => self.set_style(PStyle::Normal),
                _ => {}
            }
            return;
        }
        if m.command {
            match key {
                Key::S => self.save(),
                Key::O => self.request(Next::Pick),
                Key::F => self.open_find(false),
                Key::H => self.open_find(true),
                Key::Z if m.shift => self.redo(),
                Key::Z => self.undo(),
                Key::Y => self.redo(),
                Key::A => {
                    let (s, e) = (self.doc.start(), self.doc.end());
                    self.select(s, e);
                    self.scroll_to_cursor = false;
                }
                Key::B => self.toggle(|f| f.bold, |f, v| f.bold = v),
                Key::I => self.toggle(|f| f.italic, |f, v| f.italic = v),
                Key::U => self.toggle(|f| f.underline, |f, v| f.underline = v),
                Key::L if m.shift => self.set_style(PStyle::Bullet),
                Key::L => self.set_align(Align::Left),
                Key::E => self.set_align(Align::Center),
                Key::R => self.set_align(Align::Right),
                Key::J => self.set_align(Align::Justify),
                Key::ArrowLeft => self.move_to(self.doc.prev_word(self.cur), ext),
                Key::ArrowRight => self.move_to(self.doc.next_word(self.cur), ext),
                Key::Home => self.move_to(self.doc.start(), ext),
                Key::End => self.move_to(self.doc.end(), ext),
                Key::Backspace => self.backspace(true),
                Key::Delete => self.delete_forward(true),
                Key::Enter => self.page_break(),
                _ => {}
            }
            return;
        }
        let vertical = matches!(key, Key::ArrowUp | Key::ArrowDown | Key::PageUp | Key::PageDown);
        if !vertical {
            self.h_pos = None;
        }
        match key {
            Key::ArrowLeft | Key::ArrowRight => {
                let forward = key == Key::ArrowRight;
                let s = self.doc.span(self.anchor, self.cur);
                let to = if !s.is_empty() && !ext && self.anchor.cell == self.cur.cell {
                    if forward {
                        s.end()
                    } else {
                        s.start()
                    }
                } else {
                    self.doc.step(self.cur, forward)
                };
                self.move_to(to, ext);
            }
            Key::ArrowUp => self.vertical(false, false, ext),
            Key::ArrowDown => self.vertical(true, false, ext),
            Key::PageUp => self.vertical(false, true, ext),
            Key::PageDown => self.vertical(true, true, ext),
            Key::Home => self.row_edge(false, ext),
            Key::End => self.row_edge(true, ext),
            Key::Enter if m.shift => self.insert(&LINE_BREAK.to_string()),
            Key::Enter => self.enter(),
            Key::Backspace => self.backspace(false),
            Key::Delete => self.delete_forward(false),
            Key::Tab => self.tab(m.shift),
            Key::Escape => {
                if self.find.is_some() {
                    self.find = None;
                } else {
                    self.anchor = self.cur;
                }
            }
            _ => {}
        }
    }

    // --- drawing --------------------------------------------------------------------

    fn toolbar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            if ui.button(t("Új")).clicked() {
                self.request(Next::New);
            }
            if ui.button(t("Megnyitás…")).on_hover_text("Ctrl+O").clicked() {
                self.request(Next::Pick);
            }
            let save = if self.doc.dirty { theme::primary_button(t("Mentés")) } else { egui::Button::new(t("Mentés")) };
            if ui.add(save).on_hover_text("Ctrl+S").clicked() {
                self.save();
            }
            if ui.button(t("Mentés másként…")).clicked() {
                self.save_as();
            }
            ui.separator();
            if ui.add_enabled(self.doc.can_undo(), egui::Button::new(t("Vissza"))).on_hover_text("Ctrl+Z").clicked() {
                self.undo();
            }
            if ui.add_enabled(self.doc.can_redo(), egui::Button::new(t("Újra"))).on_hover_text("Ctrl+Y").clicked() {
                self.redo();
            }
            ui.separator();
            let para = self.doc.para(self.cur);
            let (style, align) = (para.style, para.align);
            egui::ComboBox::from_id_salt("writer-style").selected_text(style.label()).width(130.0).show_ui(ui, |ui| {
                for s in PStyle::ALL {
                    if ui.selectable_label(style == s, s.label()).clicked() {
                        self.set_style(s);
                    }
                }
            });
            let size = self.input_fmt().size.unwrap_or(style.size());
            egui::ComboBox::from_id_salt("writer-size").selected_text(format!("{size}")).width(48.0).show_ui(ui, |ui| {
                for s in SIZES {
                    if ui.selectable_label(size == s, format!("{s}")).clicked() {
                        self.apply(|f| f.size = Some(s));
                    }
                }
            });
            let toggles: [Toggle; 4] = [
                (t("F"), t("Félkövér (Ctrl+B)"), |f| f.bold, |f, v| f.bold = v),
                (t("D"), t("Dőlt (Ctrl+I)"), |f| f.italic, |f, v| f.italic = v),
                (t("A"), t("Aláhúzott (Ctrl+U)"), |f| f.underline, |f, v| f.underline = v),
                (t("Á"), t("Áthúzott"), |f| f.strike, |f, v| f.strike = v),
            ];
            for (i, (label, tip, get, set)) in toggles.into_iter().enumerate() {
                let mut t = RichText::new(label);
                t = match i {
                    0 => t.strong(),
                    1 => t.italics(),
                    2 => t.underline(),
                    _ => t.strikethrough(),
                };
                if ui.add(egui::Button::new(t).selected(self.has(get))).on_hover_text(tip).clicked() {
                    self.toggle(get, set);
                }
            }
            let color = self.input_fmt().color;
            let cname = colors().iter().find(|(_, c)| *c == color).map_or(t("Egyéni"), |(n, _)| n);
            egui::ComboBox::from_id_salt("writer-color").selected_text(cname).width(96.0).show_ui(ui, |ui| {
                for (name, c) in colors() {
                    if ui.selectable_label(color == c, name).clicked() {
                        self.apply(|f| f.color = c);
                    }
                }
            });
            ui.separator();
            for (a, label, tip) in [(Align::Left, "◧", t("Balra (Ctrl+L)")), (Align::Center, "▣", t("Középre (Ctrl+E)")), (Align::Right, "◨", t("Jobbra (Ctrl+R)")), (Align::Justify, "▤", t("Sorkizárt (Ctrl+J)"))] {
                if ui.add(egui::Button::new(label).selected(align == a)).on_hover_text(tip).clicked() {
                    self.set_align(a);
                }
            }
            ui.separator();
            self.table_menu(ui);
            if ui.button(t("Kép…")).on_hover_text(t("PNG vagy JPEG beszúrása a kurzorhoz")).clicked() {
                self.picking_image = Some(files::open_dialog(&IMAGE_EXTENSIONS, false));
            }
            if ui.add(egui::Button::new(t("Keresés")).selected(self.find.is_some())).on_hover_text(t("Ctrl+F, csere: Ctrl+H")).clicked() {
                if self.find.is_some() {
                    self.find = None;
                } else {
                    self.open_find(false);
                }
            }
            ui.separator();
            ui.menu_button(t("PDF ▾"), |ui| {
                if ui.button(t("Exportálás PDF-be…")).on_hover_text(t("A dokumentum úgy, ahogy a lapokon látszik")).clicked() {
                    self.export_pdf();
                    ui.close();
                }
                if ui.button(t("Nyomtatás…")).on_hover_text(t("PDF-ként a böngésző nyomtatási ablakában")).clicked() {
                    let ctx = ui.ctx().clone();
                    self.print_pdf(&ctx);
                    ui.close();
                }
            });
        });
    }

    fn table_menu(&mut self, ui: &mut egui::Ui) {
        let in_table = self.cur.cell.is_some();
        ui.menu_button(t("Táblázat"), |ui| {
            ui.add_enabled_ui(!in_table, |ui| {
                ui.horizontal(|ui| {
                    ui.add(egui::DragValue::new(&mut self.new_table.0).range(1..=50).suffix(t(" sor")));
                    ui.label("×");
                    ui.add(egui::DragValue::new(&mut self.new_table.1).range(1..=20).suffix(t(" oszlop")));
                });
                if ui.button(t("Táblázat beszúrása")).clicked() {
                    let (r, c) = self.new_table;
                    self.insert_table(r, c);
                    ui.close();
                }
            });
            ui.separator();
            let ops = [
                (TableOp::RowAbove, t("Sor beszúrása fölé")),
                (TableOp::RowBelow, t("Sor beszúrása alá")),
                (TableOp::ColLeft, t("Oszlop beszúrása balra")),
                (TableOp::ColRight, t("Oszlop beszúrása jobbra")),
                (TableOp::DelRow, t("Sor törlése")),
                (TableOp::DelCol, t("Oszlop törlése")),
                (TableOp::DelTable, t("Táblázat törlése")),
            ];
            for (i, (op, label)) in ops.into_iter().enumerate() {
                if i == 4 {
                    ui.separator();
                }
                if ui.add_enabled(in_table, egui::Button::new(label)).clicked() {
                    self.table_op(op);
                    ui.close();
                }
            }
        });
    }

    fn find_bar(&mut self, ui: &mut egui::Ui) {
        let n = self.matches().len();
        let Some(f) = self.find.as_mut() else { return };
        let (mut next, mut prev, mut one, mut all, mut close) = (false, false, false, false, false);
        ui.horizontal(|ui| {
            ui.label(RichText::new(t("Keresés")).color(palette::MUTED));
            let r = ui.add(egui::TextEdit::singleline(&mut f.query).id_salt(FIND_ID).desired_width(220.0).hint_text("szöveg…"));
            if std::mem::take(&mut f.focus) {
                r.request_focus();
            }
            if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                if ui.input(|i| i.modifiers.shift) {
                    prev = true;
                } else {
                    next = true;
                }
                r.request_focus();
            }
            if r.has_focus() && ui.input(|i| i.key_pressed(Key::Escape)) {
                close = true;
            }
            let count = if f.query.is_empty() { String::new() } else if n == 0 { t("nincs találat").into() } else { tf("{0} találat", &[&n]) };
            ui.label(RichText::new(count).size(theme::SMALL).color(if n == 0 && !f.query.is_empty() { palette::DANGER } else { palette::MUTED }));
            prev |= ui.button("↑").on_hover_text(t("Előző (Shift+Enter)")).clicked();
            next |= ui.button("↓").on_hover_text(t("Következő (Enter)")).clicked();
            ui.checkbox(&mut f.replace, t("Csere"));
            if f.replace {
                ui.add(egui::TextEdit::singleline(&mut f.with).desired_width(180.0).hint_text(t("erre…")));
                one = ui.button(t("Csere")).clicked();
                all = ui.button(t("Mindet")).clicked();
            }
            ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                close |= ui.small_button("×").clicked();
            });
        });
        if next || prev {
            self.find_next(prev);
        }
        if one {
            self.replace_one();
        }
        if all {
            self.replace_all();
        }
        if close {
            self.find = None;
        }
    }

    /// Paints a highlight over characters `s..e` of a laid paragraph (row by row).
    /// `through_end` extends the last row to show the paragraph break is included.
    fn paint_range(p: &Painter, l: &Laid, s: usize, e: usize, through_end: bool, o: Vec2, color: Color32) {
        let (s, e) = (l.g(s), l.g(e));
        let mut idx = 0;
        let count = l.galley.rows.len();
        for (k, row) in l.galley.rows.iter().enumerate() {
            let n = row.char_count_including_newline().0;
            let (r0, r1) = (idx, idx + n);
            idx = r1;
            let last_row = k + 1 == count;
            let (s1, e1) = (s.max(r0), e.min(r1));
            let to_row_end = e > r1 || (last_row && through_end && e >= r1);
            if s1 > e1 || (s1 == e1 && !to_row_end) {
                continue;
            }
            // x of a character boundary within this row (page coordinates).
            let x_at = |k: usize| l.origin.x + row.pos.x + row.x_offset(egui::epaint::text::CharIndex(k - r0));
            let x0 = x_at(s1);
            let x1 = if to_row_end { (row.rect().max.x + l.origin.x).max(x_at(e1.min(r0 + row.char_count_excluding_newline().0))) + if last_row { 5.0 } else { 0.0 } } else { x_at(e1) };
            let r = Rect::from_min_max(Pos2::new(x0, row.min_y() + l.origin.y), Pos2::new(x1, row.max_y() + l.origin.y)).translate(o);
            p.rect_filled(r, 0.0, color);
        }
    }

    fn paint_laid(p: &Painter, l: &Laid, o: Vec2) {
        let pos = (l.origin + o).to_pos2();
        p.galley(pos, l.galley.clone(), INK);
        if let Some(bg) = &l.bold {
            p.galley(pos + Vec2::new(0.6, 0.0), bg.clone(), INK);
        }
        if let Some((m, f, at)) = &l.marker {
            p.text(*at + o, Align2::RIGHT_CENTER, m, f.clone(), INK);
        }
    }

    fn page(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        self.layout(&ctx);
        let found = self.matches();
        let avail = ui.available_size();
        self.view_h = avail.y;
        let total = Vec2::new(avail.x.max(PAGE_W + 48.0), page_top(self.pages) - PAGE_GAP + 48.0);
        egui::ScrollArea::both().id_salt("writer-page").auto_shrink([false, false]).show(ui, |ui| {
            let (area, _) = ui.allocate_exact_size(total, Sense::hover());
            let first = Rect::from_min_size(Pos2::new(area.center().x - PAGE_W / 2.0, area.top() + 24.0), Vec2::new(PAGE_W, PAGE_H));
            let all = Rect::from_min_max(first.min, Pos2::new(first.max.x, first.min.y + page_top(self.pages) - PAGE_GAP));
            let resp = ui.interact(all, ui.scope_id().with("writer-page-area"), Sense::click_and_drag());
            if resp.hovered() {
                ctx.set_cursor_icon(egui::CursorIcon::Text);
            }
            let p = ui.painter();
            let o = first.min.to_vec2();
            let clip = p.clip_rect();
            for k in 0..self.pages {
                let page = first.translate(Vec2::new(0.0, page_top(k)));
                if page.intersects(clip) {
                    p.rect_filled(page.translate(Vec2::new(0.0, 3.0)), 2.0, Color32::from_black_alpha(90));
                    p.rect_filled(page, 2.0, PAGE_BG);
                }
            }
            let visible = |top: f32, bottom: f32| bottom + o.y >= clip.top() && top + o.y <= clip.bottom();

            // Search matches.
            for (a, b) in &found {
                if let Some(l) = self.laid_para(*a) {
                    if visible(l.top(), l.bottom()) {
                        Self::paint_range(p, l, a.off, b.off, false, o, FOUND);
                    }
                }
            }
            // Selection.
            let s = self.doc.span(self.anchor, self.cur);
            if !s.is_empty() {
                let flow = self.doc.flow(s.flow);
                for (i, block) in flow.iter().enumerate().take(s.b.0 + 1).skip(s.a.0) {
                    match block {
                        Block::Para(q) => {
                            let Some(l) = self.laid_para(Pos { cell: s.flow, para: i, off: 0 }) else { continue };
                            if !visible(l.top(), l.bottom()) {
                                continue;
                            }
                            let st = if i == s.a.0 { s.a.1 } else { 0 };
                            let en = if i == s.b.0 { s.b.1 } else { q.len() };
                            Self::paint_range(p, l, st, en, i < s.b.0, o, SELECTION);
                        }
                        Block::Table(_) => {
                            let outside = (i == s.a.0 && s.a.1 == 1) || (i == s.b.0 && s.b.1 == 0);
                            if let (false, Some(LaidBlock::Table(t))) = (outside, self.laid.get(i)) {
                                for r in 0..t.rows.len() {
                                    p.rect_filled(t.row_rect(r).translate(o), 0.0, SELECTION);
                                }
                            }
                        }
                    }
                }
            }
            // Text and tables.
            for lb in &self.laid {
                if !visible(lb.top(), lb.bottom()) {
                    continue;
                }
                match lb {
                    LaidBlock::Para(l) => Self::paint_laid(p, l, o),
                    LaidBlock::Table(t) => {
                        let stroke = Stroke::new(1.0, GRID);
                        for &(top, bottom) in &t.rows {
                            if bottom + o.y < clip.top() || top + o.y > clip.bottom() {
                                continue;
                            }
                            for &x in &t.xs {
                                p.line_segment([Pos2::new(x, top) + o, Pos2::new(x, bottom) + o], stroke);
                            }
                            for y in [top, bottom] {
                                p.line_segment([Pos2::new(t.xs[0], y) + o, Pos2::new(t.xs[t.xs.len() - 1], y) + o], stroke);
                            }
                        }
                        for l in t.cells.iter().flatten().flatten() {
                            Self::paint_laid(p, l, o);
                        }
                    }
                }
            }

            // Pictures (tinted when selected).
            let mut pics: Vec<(Rect, Img, bool)> = Vec::new();
            let selected = |at: Pos| {
                if s.is_empty() {
                    return false;
                }
                match (s.flow, at.cell) {
                    (f, c) if f == c => (at.para, at.off) >= s.a && (at.para, at.off + 1) <= s.b,
                    // The selection lifted to the top level covers this cell's table.
                    (None, Some(c)) => (c.table, 0) >= s.a && (c.table, 1) <= s.b,
                    _ => false,
                }
            };
            let mut collect = |l: &Laid, at: Pos| {
                for (off, size, img) in &l.images {
                    let c = l.caret(*off);
                    let r = Rect::from_min_size(Pos2::new(c.min.x, c.max.y - size.y - 1.0), *size).translate(o);
                    if r.intersects(clip) {
                        pics.push((r, img.clone(), selected(Pos { off: *off, ..at })));
                    }
                }
            };
            for (i, lb) in self.laid.iter().enumerate() {
                match lb {
                    LaidBlock::Para(l) => collect(l, Pos::new(i, 0)),
                    LaidBlock::Table(t) => {
                        for (r, row) in t.cells.iter().enumerate() {
                            for (c, cell) in row.iter().enumerate() {
                                for (j, l) in cell.iter().enumerate() {
                                    collect(l, Pos::in_cell(CellRef { table: i, row: r, col: c }, j, 0));
                                }
                            }
                        }
                    }
                }
            }
            for (r, img, sel) in pics {
                match self.texture(&ctx, &img) {
                    Some(t) => {
                        ui.painter().image(t.id(), r, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
                    }
                    None => {
                        ui.painter().rect_filled(r, 0.0, Color32::from_gray(225));
                        ui.painter().text(r.center(), Align2::CENTER_CENTER, t("kép"), FontId::proportional(12.0), GRID);
                    }
                }
                if sel {
                    ui.painter().rect_filled(r, 0.0, SELECTION);
                }
            }
            let p = ui.painter();

            // Caret (blinking).
            let t = ui.input(|i| i.time);
            if self.blink_reset == 0.0 {
                self.blink_reset = t;
            }
            if let Some(c) = self.caret(self.cur) {
                let on = ((t - self.blink_reset) * 1.6) as i64 % 2 == 0;
                if on && self.ask.is_none() {
                    let c = c.translate(o);
                    p.line_segment([c.left_top(), c.left_bottom()], Stroke::new(1.5, INK));
                }
                ctx.request_repaint_after(std::time::Duration::from_millis(320));
                if std::mem::take(&mut self.scroll_to_cursor) {
                    ui.scroll_to_rect(c.translate(o).expand2(Vec2::new(40.0, 30.0)), None);
                }
            }

            // Mouse: press places the cursor, drag selects, double-click a word, triple-click a paragraph.
            let shift = ui.input(|i| i.modifiers.shift);
            if let Some(m) = resp.interact_pointer_pos() {
                let at = self.hit(m.to_vec2() - o, Toward::Nearest);
                if resp.triple_clicked() {
                    let len = self.doc.para(at).len();
                    self.select(Pos { off: 0, ..at }, Pos { off: len, ..at });
                } else if resp.double_clicked() {
                    let (s, e) = self.doc.word_at(at);
                    self.select(s, e);
                } else if ui.input(|i| i.pointer.primary_pressed()) {
                    if self.find.is_some() {
                        // Back to the page from the find bar.
                        ctx.memory_mut(|mem| {
                            if let Some(id) = mem.focused() {
                                mem.surrender_focus(id);
                            }
                        });
                    }
                    self.move_to(at, shift);
                    self.blink_reset = t;
                } else if resp.dragged() {
                    self.cur = at;
                }
                self.scroll_to_cursor = false;
            }
        });
    }

    fn dialogs(&mut self, ctx: &egui::Context) {
        let Some(Ask::Discard(next)) = self.ask.take() else { return };
        let frame = egui::Frame::window(&ctx.global_style()).fill(palette::PANEL);
        let mut keep = true;
        egui::Window::new(t("Mentetlen változások")).frame(frame).collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, Vec2::ZERO).show(ctx, |ui| {
            ui.label(tf("A(z) „{0}” módosításai nincsenek mentve.", &[&self.file_name()]));
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.add(theme::primary_button(t("Mentés"))).clicked() {
                    self.after_save = Some(next.clone());
                    self.save();
                    keep = false;
                }
                if ui.button(t("Elvetés")).clicked() {
                    self.doc.dirty = false;
                    self.go(next.clone());
                    keep = false;
                }
                if ui.button(t("Mégse")).clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
                    keep = false;
                }
            });
        });
        if keep {
            self.ask = Some(Ask::Discard(next));
        }
    }
}

/// Selection comparison helpers for positions in the same flow.
trait PosOrder {
    fn min_key(self, other: Pos) -> Pos;
    fn max_key(self, other: Pos) -> Pos;
}

impl PosOrder for Pos {
    fn min_key(self, other: Pos) -> Pos {
        if order_key(self) <= order_key(other) {
            self
        } else {
            other
        }
    }
    fn max_key(self, other: Pos) -> Pos {
        if order_key(self) <= order_key(other) {
            other
        } else {
            self
        }
    }
}

impl EguiApp for WriterApp {
    fn new(ctx: &egui::Context) -> Self {
        i18n::register(&CATALOGS);
        let doc_fonts = fluxos_egui::fonts::with_document_fonts(ctx);
        WriterApp {
            doc_fonts,
            doc: Doc::new(),
            cur: Pos::default(),
            anchor: Pos::default(),
            typing: None,
            h_pos: None,
            laid: Vec::new(),
            cache: LayoutCache::default(),
            pages: 1,
            view_h: 600.0,
            scroll_to_cursor: false,
            file: None,
            loads: 0,
            status: String::new(),
            status_error: false,
            ask: None,
            show_unsupported: false,
            find: None,
            clip: None,
            new_table: (3, 3),
            textures: HashMap::new(),
            picking_image: None,
            counts: None,
            counted_at: f64::NEG_INFINITY,
            reading_image: None,
            last_title: String::new(),
            blink_reset: 0.0,
            reading: None,
            picking: None,
            saving: None,
            saving_as: None,
            pdf_dialog: None,
            pdf_path: None,
            pdf_writing: None,
            after_save: None,
        }
    }

    fn open_file(&mut self, path: String) {
        self.request(Next::Open(path));
    }

    fn ui(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        if self.poll_files() | self.poll_images() || self.busy() {
            ctx.request_repaint();
        }
        self.write_pdf(&ctx);
        if self.ask.is_none() {
            self.keys(&ctx);
        }
        self.update_title();
        egui::Panel::top("writer-toolbar").show(ui, |ui| {
            ui.add_space(4.0);
            self.toolbar(ui);
            ui.add_space(4.0);
        });
        if self.find.is_some() {
            egui::Panel::top("writer-find-bar").show(ui, |ui| {
                ui.add_space(3.0);
                self.find_bar(ui);
                ui.add_space(3.0);
            });
        }
        if self.show_unsupported {
            if let Some(f) = &self.file {
                let mut msg = String::new();
                if !f.unsupported.is_empty() {
                    msg = tf("A fájlban olyan elemek vannak, amiket a Dokumentum még nem kezel: {0}. Mentéskor ezek elvesznének, ezért a mentés új néven történik.", &[&(f.unsupported.join(", "))]);
                }
                if f.odt {
                    if !msg.is_empty() {
                        msg.push(' ');
                    }
                    msg.push_str(t("Az .odt fájlt a Dokumentum be tudja olvasni, menteni .docx-be tud."));
                }
                egui::Panel::top("writer-warn").frame(egui::Frame::new().fill(Color32::from_rgb(0x4a, 0x3b, 0x1c)).inner_margin(6.0)).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let w = ui.available_width() - 32.0;
                        ui.allocate_ui(Vec2::new(w, 0.0), |ui| {
                            ui.add(egui::Label::new(RichText::new(msg).color(palette::WARN)).wrap());
                        });
                        ui.with_layout(Layout::right_to_left(egui::Align::Min), |ui| {
                            if ui.small_button("×").clicked() {
                                self.show_unsupported = false;
                            }
                        });
                    });
                });
            }
        }
        egui::Panel::bottom("writer-status").show(ui, |ui| {
            ui.horizontal(|ui| {
                let color = if self.status_error { palette::DANGER } else { palette::MUTED };
                ui.label(RichText::new(&self.status).size(theme::SMALL).color(color));
                let now = ui.input(|i| i.time);
                let (words, chars, sel) = self.counts_at(Some(now));
                if self.counts.as_ref().is_some_and(|(k, _)| k.0 != self.doc.revision()) {
                    ui.ctx().request_repaint_after(std::time::Duration::from_millis(400));
                }
                let page = self.caret(self.cur).map_or(0, |c| page_of(c.center().y));
                ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                    let mut text = tf("{0}. oldal / {1}", &[&(page + 1), &self.pages]) + "  ·  ";
                    match sel {
                        Some((w, c)) => text.push_str(&tf("{0} / {1} szó, {2} karakter kijelölve", &[&group(w), &group(words), &group(c)])),
                        None => text.push_str(&tf("{0} szó, {1} karakter", &[&group(words), &group(chars)])),
                    }
                    if let Some(c) = self.cur.cell {
                        text = tf("Táblázat: {0}. sor, {1}. oszlop  ·  {2}", &[&(c.row + 1), &(c.col + 1), &text]);
                    }
                    ui.label(RichText::new(text).size(theme::SMALL).color(palette::MUTED));
                });
            });
        });
        egui::CentralPanel::default().frame(egui::Frame::new().fill(palette::PANEL_2)).show(ui, |ui| self.page(ui));
        self.dialogs(&ctx);
    }
}

fluxos_egui::egui_app!(WriterApp);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_text_is_translated() {
        let problems = i18n::check(std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/src")), &CATALOGS);
        assert!(problems.is_empty(), "{problems:#?}");
    }

    #[test]
    fn pdf_export_has_every_page() {
        let ctx = fluxos_egui::new_context();
        let mut a = WriterApp::new(&ctx);
        a.toggle(|f| f.underline, |f, v| f.underline = v);
        a.insert("Aláhúzott őű");
        a.toggle(|f| f.underline, |f, v| f.underline = v);
        a.toggle(|f| f.strike, |f, v| f.strike = v);
        a.insert(" áthúzott");
        a.enter();
        for i in 0..70 {
            a.insert(&format!("{i}. sor"));
            a.enter();
        }
        let bytes = a.pdf_bytes(&ctx);
        assert!(bytes.starts_with(b"%PDF-"));
        let pages = bytes.windows(12).filter(|w| w.starts_with(b"/Type /Page") && w[11] != b's').count();
        assert!(a.pages >= 2);
        assert_eq!(pages, a.pages, "one PDF page per page on screen");
        std::fs::write(std::env::temp_dir().join("fluxos-writer-test.pdf"), &bytes).ok();
    }

    #[test]
    fn print_opens_the_pdf_in_the_browser() {
        let ctx = fluxos_egui::new_context();
        let mut a = WriterApp::new(&ctx);
        a.insert("Nyomtatandó");
        a.print_pdf(&ctx);
        let shown = fluxos_egui::sys::test_shown();
        assert_eq!(shown.len(), 1);
        assert_eq!((shown[0].0.as_str(), shown[0].1), ("application/pdf", true));
        fluxos_egui::sys::test_export_denied(true);
        a.print_pdf(&ctx);
        assert!(a.status_error, "without files:export the status says so");
        fluxos_egui::sys::test_export_denied(false);
    }

    fn app() -> WriterApp {
        WriterApp::new(&egui::Context::default())
    }

    fn typ(a: &mut WriterApp, s: &str) {
        for c in s.chars() {
            a.insert(&c.to_string());
        }
    }

    fn para(a: &WriterApp, i: usize) -> &Para {
        a.doc.blocks[i].para().unwrap()
    }

    #[test]
    fn typing_enter_backspace_and_lists() {
        let mut a = app();
        typ(&mut a, "Bevásárlás");
        a.set_style(PStyle::Heading(1));
        a.enter();
        assert_eq!(para(&a, 1).style, PStyle::Normal, "Enter after a heading");
        a.set_style(PStyle::Bullet);
        typ(&mut a, "kenyér");
        a.enter();
        typ(&mut a, "tej");
        a.enter();
        assert_eq!(para(&a, 3).style, PStyle::Bullet);
        a.enter();
        assert_eq!(a.doc.blocks.len(), 4, "Enter on an empty item ends the list instead of adding one");
        assert_eq!(para(&a, 3).style, PStyle::Normal);
        // Tab at the start of an item indents it; Backspace there steps back out.
        a.move_to(Pos::new(2, 0), false);
        a.tab(false);
        assert_eq!(para(&a, 2).level, 1);
        a.backspace(false);
        assert_eq!((para(&a, 2).level, para(&a, 2).style), (0, PStyle::Bullet));
        a.backspace(false);
        assert_eq!(para(&a, 2).style, PStyle::Normal);
        a.backspace(false);
        assert_eq!(a.doc.plain_text(), "Bevásárlás\nkenyértej\n");
        a.undo();
        assert_eq!(para(&a, 1).text(), "kenyér");
    }

    #[test]
    fn bold_toggle_types_bold_and_formats_selection() {
        let mut a = app();
        typ(&mut a, "egy ");
        a.toggle(|f| f.bold, |f, v| f.bold = v);
        assert!(a.has(|f| f.bold), "pending format shows on the button");
        typ(&mut a, "kettő");
        a.toggle(|f| f.bold, |f, v| f.bold = v);
        typ(&mut a, " három");
        let runs: Vec<_> = para(&a, 0).runs.iter().map(|r| (r.text.as_str(), r.fmt.bold)).collect();
        assert_eq!(runs, vec![("egy ", false), ("kettő", true), (" három", false)]);
        // Select "három" and make it italic and red.
        a.anchor = Pos::new(0, 10);
        a.cur = Pos::new(0, 15);
        a.toggle(|f| f.italic, |f, v| f.italic = v);
        a.apply(|f| f.color = Some(0xC00000));
        assert!(a.has(|f| f.italic && f.color == Some(0xC00000)));
        // Typing over a selection replaces it with its first character's format.
        a.insert("3");
        assert_eq!(a.doc.plain_text(), "egy kettő 3");
        assert!(a.doc.fmt_at(Pos::new(0, 11)).italic);
    }

    #[test]
    fn keys_move_select_and_delete_words() {
        let mut a = app();
        a.insert("első bekezdés\nmásodik");
        a.key(Key::Home, Modifiers::COMMAND);
        assert_eq!(a.cur, Pos::default());
        a.key(Key::ArrowRight, Modifiers::COMMAND | Modifiers::SHIFT);
        assert_eq!((a.anchor, a.cur), (Pos::new(0, 0), Pos::new(0, 4)));
        a.key(Key::ArrowRight, Modifiers::NONE);
        assert_eq!(a.cur, Pos::new(0, 4), "right with a selection goes to its end");
        a.key(Key::End, Modifiers::COMMAND);
        a.key(Key::ArrowRight, Modifiers::NONE);
        assert_eq!(a.cur, Pos::new(1, 7));
        a.key(Key::Backspace, Modifiers::COMMAND);
        assert_eq!(a.doc.plain_text(), "első bekezdés\n");
        a.key(Key::Backspace, Modifiers::NONE);
        assert_eq!(a.doc.blocks.len(), 1, "backspace at a paragraph start joins");
        a.key(Key::A, Modifiers::COMMAND);
        a.key(Key::E, Modifiers::COMMAND);
        assert_eq!(para(&a, 0).align, Align::Center);
        a.key(Key::Enter, Modifiers::SHIFT);
        assert_eq!(a.doc.blocks.len(), 1, "Shift+Enter is a line break");
        assert_eq!(para(&a, 0).text(), "\n");
    }

    #[test]
    fn table_typing_tab_and_cell_borders() {
        let mut a = app();
        typ(&mut a, "Fiókok");
        a.insert_table(2, 2);
        assert_eq!(a.cur.cell, Some(CellRef { table: 1, row: 0, col: 0 }));
        typ(&mut a, "Név");
        a.key(Key::Tab, Modifiers::NONE);
        typ(&mut a, "Látogató");
        a.key(Key::Tab, Modifiers::NONE);
        typ(&mut a, "Diósd");
        a.key(Key::Tab, Modifiers::NONE);
        typ(&mut a, "1204");
        a.key(Key::Tab, Modifiers::NONE);
        assert_eq!(a.doc.table(1).unwrap().rows.len(), 3, "Tab in the last cell adds a row");
        a.key(Key::Tab, Modifiers::SHIFT);
        assert_eq!(a.doc.text_range(a.anchor, a.cur), "1204", "Shift+Tab selects the previous cell");
        // Backspace and Delete stop at cell borders.
        a.move_to(Pos::in_cell(CellRef { table: 1, row: 0, col: 1 }, 0, 0), false);
        a.key(Key::Backspace, Modifiers::NONE);
        a.move_to(Pos::in_cell(CellRef { table: 1, row: 0, col: 0 }, 0, 3), false);
        a.key(Key::Delete, Modifiers::NONE);
        assert_eq!(a.doc.plain_text(), "Fiókok\nNév\tLátogató\nDiósd\t1204\n\t\n");
        // Backspace after the table goes into it.
        a.move_to(Pos::new(2, 0), false);
        a.key(Key::Backspace, Modifiers::NONE);
        assert_eq!(a.cur.cell.map(|c| (c.row, c.col)), Some((2, 1)));
        a.table_op(TableOp::DelRow);
        assert_eq!(a.doc.table(1).unwrap().rows.len(), 2);
        // Arrow right at the end of the text before the table enters the first cell.
        a.move_to(Pos::new(0, 6), false);
        a.key(Key::ArrowRight, Modifiers::NONE);
        assert_eq!(a.cur, Pos::in_cell(CellRef { table: 1, row: 0, col: 0 }, 0, 0));
        // No table inside a table.
        a.insert_table(1, 1);
        assert!(a.status_error);
    }

    #[test]
    fn find_next_replace_one_and_all() {
        let mut a = app();
        a.insert("alma körte alma\nALMA");
        a.move_to(Pos::default(), false);
        a.open_find(true);
        a.find.as_mut().unwrap().query = "alma".into();
        a.find.as_mut().unwrap().with = "szilva".into();
        assert_eq!(a.matches().len(), 3);
        a.find_next(false);
        assert_eq!((a.anchor, a.cur), (Pos::new(0, 0), Pos::new(0, 4)));
        a.find_next(false);
        assert_eq!(a.anchor, Pos::new(0, 11));
        a.find_next(true);
        assert_eq!(a.anchor, Pos::new(0, 0));
        a.replace_one();
        assert_eq!(a.doc.plain_text(), "szilva körte alma\nALMA");
        assert_eq!(a.anchor, Pos::new(0, 13), "goes on to the next match");
        a.replace_all();
        assert_eq!(a.doc.plain_text(), "szilva körte szilva\nszilva");
        assert_eq!(a.status, "2 csere");
        a.undo();
        assert_eq!(a.doc.plain_text(), "szilva körte alma\nALMA");
        // Ctrl+F with a selection searches for it.
        a.select(Pos::new(0, 7), Pos::new(0, 12));
        a.open_find(false);
        assert_eq!(a.find.as_ref().unwrap().query, "körte");
    }

    #[test]
    fn own_copy_pastes_with_formatting_and_tables() {
        let ctx = egui::Context::default();
        let mut a = app();
        a.insert("félkövér");
        a.select(Pos::new(0, 0), Pos::new(0, 8));
        a.toggle(|f| f.bold, |f, v| f.bold = v);
        a.move_to(Pos::new(0, 8), false);
        a.insert_table(1, 2);
        a.insert("cella");
        a.select(Pos::new(0, 0), Pos::new(2, 0));
        a.copy(&ctx);
        let (text, _) = a.clip.clone().unwrap();
        assert_eq!(text, "félkövér\ncella\t\n");
        let end = a.doc.end();
        a.move_to(end, false);
        a.paste(&text);
        assert_eq!(a.doc.blocks.iter().filter(|b| matches!(b, Block::Table(_))).count(), 2, "the table came along");
        assert!(a.doc.paras().iter().filter(|p| p.text() == "félkövér").all(|p| p.runs[0].fmt.bold));
        // Text from elsewhere is plain.
        a.paste("kívülről\r\njött");
        assert_eq!(a.doc.para(a.cur).text(), "jött");
    }

    #[test]
    fn pictures_insert_upright_and_odt_saves_as_docx() {
        let mut a = app();
        a.insert("előtte  utána");
        a.move_to(Pos::new(0, 7), false);
        // A 20 × 10 JPEG marked "turn 90° right" goes in upright: 10 × 20.
        let jpg = fluxos_media::encode_jpeg(&fluxos_media::Image::new(20, 10), 90).unwrap();
        let mut tagged = vec![0xFF, 0xD8, 0xFF, 0xE1, 0x00, 0x22];
        tagged.extend_from_slice(b"Exif\0\0II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x06\0\0\0\0\0\0\0");
        tagged.extend_from_slice(&jpg[2..]);
        assert_eq!(fluxos_media::exif_orientation(&tagged), 6);
        a.insert_image_bytes("fotó.jpg", tagged);
        let img = a.doc.paras()[0].runs.iter().find_map(|r| r.image.clone()).unwrap();
        assert_eq!((img.w, img.h), (10.0, 20.0));
        assert_eq!(a.cur, Pos::new(0, 8), "the cursor is after the picture");
        // It is one character: Backspace removes it, undo brings it back.
        a.backspace(false);
        assert!(a.doc.paras()[0].runs.iter().all(|r| r.image.is_none()));
        a.undo();
        assert!(a.doc.paras()[0].runs.iter().any(|r| r.image.is_some()));
        a.insert_image_bytes("szöveg.txt", b"nem kep".to_vec());
        assert!(a.status_error);
        // .odt opens with a note, and saving asks for a .docx name.
        let odt = std::fs::read(format!("{}/../../office/tests/fixtures/sample.odt", env!("CARGO_MANIFEST_DIR"))).unwrap();
        a.doc.dirty = false;
        a.load("Dokumentumok/beszámoló.odt", odt);
        assert!(a.show_unsupported && a.file.as_ref().unwrap().odt);
        a.save();
        assert!(a.saving_as.is_some() && a.saving.is_none());
        a.saving_as = None;
        a.write_to("Dokumentumok/beszámoló.odt".into());
        assert!(a.status.contains("nem támogatott") && a.saving.is_none());
    }

    #[test]
    fn pages_keep_rows_inside_margins_without_single_lines() {
        let ctx = fluxos_egui::new_context();
        let mut a = WriterApp::new(&ctx);
        for i in 0..60 {
            let words = 10 + (i * 7) % 45;
            a.insert(&"szó ".repeat(words));
            a.enter();
            if i % 9 == 4 {
                a.insert("Címsor");
                a.set_style(PStyle::Heading(1));
                a.enter();
            }
            if i == 30 {
                a.key(Key::Enter, Modifiers::COMMAND);
            }
        }
        // Lay out (one frame needs the fonts).
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| a.layout(ui.ctx()));
        out.textures_delta.clear();
        assert!(a.pages >= 4, "{} pages", a.pages);
        for (i, lb) in a.laid.iter().enumerate() {
            let LaidBlock::Para(l) = lb else { continue };
            let mut per_page: HashMap<usize, usize> = HashMap::new();
            for row in &l.galley.rows {
                let (top, bottom) = (l.origin.y + row.min_y(), l.origin.y + row.max_y());
                let k = page_of(top);
                assert!(top >= content_top(k) - 0.5 && bottom <= content_bottom(k) + 0.5, "block {i}: a row in the margin ({top}..{bottom}, page {k})");
                *per_page.entry(k).or_default() += 1;
            }
            if l.galley.rows.len() >= 2 && per_page.len() > 1 {
                assert!(per_page.values().all(|&c| c >= 2), "block {i}: a single line alone on a page: {per_page:?}");
            }
            // Headings are not the last thing on a page.
            if a.doc.blocks[i].para().is_some_and(|p| matches!(p.style, PStyle::Heading(_))) {
                let next = &a.laid[i + 1];
                assert_eq!(page_of(next.top()), page_of(l.top()), "block {i}: heading left alone");
            }
        }
        // The manual break starts a page.
        let k = a.doc.blocks.iter().position(|b| b.para().is_some_and(|p| p.page_break)).unwrap();
        assert!((a.laid[k].top() - content_top(page_of(a.laid[k].top()))).abs() < 0.5);
    }

    #[test]
    fn font_names_pick_document_families() {
        let name = |f: Option<&str>, b| match family_for(f, b, true) {
            (FontFamily::Name(n), false) => n.to_string(),
            other => panic!("{other:?}"),
        };
        assert_eq!(name(None, false), "doc-sans");
        assert_eq!(name(Some("Calibri"), true), "doc-sans-bold");
        assert_eq!(name(Some("Times New Roman"), false), "doc-serif");
        assert_eq!(name(Some("Liberation Serif"), true), "doc-serif-bold");
        assert_eq!(name(Some("Microsoft Sans Serif"), false), "doc-sans");
        assert_eq!(name(Some("Courier New"), true), "doc-mono-bold");
        // Without the document fonts: system fonts, bold drawn twice.
        assert_eq!(family_for(Some("Times New Roman"), true, false), (FontFamily::Proportional, true));
        assert!(app().doc_fonts, "the repo's assets/system has them");
    }

    #[test]
    fn page_breaks_and_counts() {
        let mut a = app();
        a.insert("Első oldal szövege.");
        a.key(Key::Enter, Modifiers::COMMAND);
        a.insert("Második oldal");
        assert!(para(&a, 1).page_break && !para(&a, 0).page_break);
        assert_eq!(a.counts(), (5, 32, None));
        a.select(Pos::new(0, 0), Pos::new(0, 5));
        assert_eq!(a.counts(), (5, 32, Some((1, 5))));
        // Backspace at the start of the new page removes the break, then joins.
        a.move_to(Pos::new(1, 0), false);
        a.backspace(false);
        assert!(!para(&a, 1).page_break);
        a.backspace(false);
        assert_eq!(a.doc.blocks.len(), 1);
        // The break survives .docx.
        a.undo();
        a.undo();
        let back = docx::read(docx::write(&a.doc)).unwrap();
        assert!(back.doc.paras()[1].page_break);
        assert_eq!(group(1234567), "1\u{a0}234\u{a0}567");
    }

    #[test]
    fn loading_a_file_with_unsupported_parts_saves_under_a_new_name() {
        let mut a = app();
        let bytes = std::fs::read(format!("{}/../../office/tests/fixtures/sample.docx", env!("CARGO_MANIFEST_DIR"))).unwrap();
        a.load("Dokumentumok/beszámoló.docx", bytes);
        assert!(a.show_unsupported);
        assert_eq!(para(&a, 0).style, PStyle::Title);
        a.save();
        assert!(a.saving.is_none() && a.saving_as.is_some(), "asks for a new name instead of overwriting");
        a.saving_as = None;
        a.write_to("Dokumentumok/beszámoló-szerk".into());
        assert!(a.saving.as_ref().is_some_and(|(p, _)| p == "Dokumentumok/beszámoló-szerk.docx"));
        a.load("x.docx", b"nem docx".to_vec());
        assert!(a.status_error && a.status.starts_with("Nem nyitható meg"));
        assert_eq!(para(&a, 0).style, PStyle::Title, "the open document stays");
    }
}
