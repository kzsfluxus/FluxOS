//! Táblázat — spreadsheet (egui, ABI v2).
//!
//! Opens .xlsx, .ods and .csv, saves .xlsx and .csv (see [`xlsx`], [`ods`],
//! [`csv`]); formulas, numbers and dates are shown and typed in the interface
//! language (see [`formula::for_lang`]; English names are always accepted). The grid is drawn by hand and only the
//! visible part is painted, so large sheets stay smooth.

pub mod book;
pub mod collate;
pub mod csv;
pub mod eval;
pub mod format;
pub mod formula;
pub mod ods;
pub mod pdf;
pub mod xlsx;

use fluxos_egui::i18n::{self, Catalog, Lang};
use fluxos_egui::{t, tf, FileErrorText};
use book::{Clip, Dir, HAlign, Sheet, Style, Workbook, ROW_H};
use egui::{Align, Align2, Color32, FontId, Key, Layout, Modifiers, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Vec2};
use eval::Value;
use fluxos_egui::files::{self, Error, Pending};
use fluxos_egui::theme::{self, palette};
use fluxos_egui::{sys, time, EguiApp};
use format::NumFmt;
use formula::{col_name, Locale};

/// Translations of this app's texts (the Hungarian text is the key).
pub const CATALOGS: [Catalog; 3] = [
    Catalog { lang: Lang::En, text: include_str!("../lang/en.txt") },
    Catalog { lang: Lang::De, text: include_str!("../lang/de.txt") },
    Catalog { lang: Lang::Fr, text: include_str!("../lang/fr.txt") },
];

/// What the open dialog offers.
pub const EXTENSIONS: [&str; 3] = ["xlsx", "ods", "csv"];
/// What can be saved.
pub const SAVE_EXTENSIONS: [&str; 2] = ["xlsx", "csv"];
const HEAD_W: f32 = 52.0;
const HEAD_H: f32 = 24.0;
const FONT: f32 = 14.0;
/// Liberation Sans 10 pt, LibreOffice Calc's default cell font (wider than the system font at 14 px).
const DOC_FONT: f32 = 10.0 * 96.0 / 72.0;
const EDITOR_ID: &str = "sheet-cell-editor";
const BAR_ID: &str = "sheet-formula-bar";

fn fills() -> [(&'static str, Option<u32>); 7] {
    [
        (t("Nincs"), None),
        (t("Sárga"), Some(0xFFF2B3)),
        (t("Zöld"), Some(0xD5ECD4)),
        (t("Kék"), Some(0xD6E6F5)),
        (t("Piros"), Some(0xF6D2D0)),
        (t("Narancs"), Some(0xFBE0C3)),
        (t("Szürke"), Some(0xE4E4E4)),
    ]
}

fn numfmt_label(f: &NumFmt) -> &'static str {
    match f {
        NumFmt::General | NumFmt::Custom(_) => t("Általános"),
        NumFmt::Fixed { grouping: false, .. } => t("Szám"),
        NumFmt::Fixed { grouping: true, .. } => t("Ezres tagolás"),
        NumFmt::Percent { .. } => t("Százalék"),
        NumFmt::Currency { .. } => t("Pénznem (Ft)"),
        NumFmt::Date => t("Dátum"),
        NumFmt::DateTime => t("Dátum és idő"),
    }
}

const NUMFMTS: [NumFmt; 7] = [
    NumFmt::General,
    NumFmt::Fixed { decimals: 2, grouping: false },
    NumFmt::Fixed { decimals: 0, grouping: true },
    NumFmt::Percent { decimals: 0 },
    NumFmt::Currency { decimals: 0 },
    NumFmt::Date,
    NumFmt::DateTime,
];

/// The cell being edited and where the typing happens.
struct Edit {
    col: u32,
    row: u32,
    text: String,
    /// Typing started in the cell (true) or in the formula bar (false).
    in_cell: bool,
    focus: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Xlsx,
    /// Read only: saving writes .xlsx.
    Ods,
    /// Values of one sheet.
    Csv,
}

pub fn kind_of(path: &str) -> Option<Kind> {
    match path.rsplit_once('.').map(|(_, e)| e.to_lowercase()).as_deref() {
        Some("xlsx") => Some(Kind::Xlsx),
        Some("ods") => Some(Kind::Ods),
        Some("csv") => Some(Kind::Csv),
        _ => None,
    }
}

struct Doc {
    path: String,
    kind: Kind,
    /// The file had parts we do not keep: saving goes to a new name.
    unsupported: Vec<String>,
}

enum Ask {
    /// Unsaved changes, then: open this path / pick a file / start a new workbook.
    Discard(Next),
    Rename(usize, String, Option<&'static str>),
}

#[derive(Clone)]
enum Next {
    Open(String),
    Pick,
    New,
}

pub struct SheetApp {
    pub book: Workbook,
    loc: &'static Locale,
    /// The Liberation document fonts are loaded: cells use Liberation Sans (the
    /// size of Arial) with a real bold; without them, the system font, bold drawn twice.
    doc_fonts: bool,
    pub sheet: usize,
    /// Cursor cell.
    pub cur: (u32, u32),
    /// Other corner of the selection.
    pub anchor: (u32, u32),
    edit: Option<Edit>,
    doc: Option<Doc>,
    pub status: String,
    status_error: bool,
    ask: Option<Ask>,
    show_unsupported: bool,
    clip: Option<(String, Clip)>,
    scroll_to_cursor: bool,
    drag_select: bool,
    resizing: Option<(u32, f32, f32)>,
    /// Dragging the fill handle: the cell under the pointer.
    filling: Option<(u32, u32)>,
    last_title: String,
    reading: Option<(String, Pending<Vec<u8>>)>,
    picking: Option<Pending<Vec<String>>>,
    saving: Option<(String, Pending<()>)>,
    saving_as: Option<Pending<String>>,
    /// PDF export: the file dialog, then the chosen path (the PDF is made in the
    /// next frame, which has the egui context), then the write.
    pdf_dialog: Option<Pending<String>>,
    pdf_path: Option<String>,
    pdf_writing: Option<(String, Pending<()>)>,
    after_save: Option<Next>,
}

/// Where text sits in a cell: as set, or by the value (numbers right, booleans and errors centred).
fn cell_align(a: HAlign, v: &Value) -> Align {
    match (a, v) {
        (HAlign::Left, _) => Align::Min,
        (HAlign::Center, _) => Align::Center,
        (HAlign::Right, _) => Align::Max,
        (HAlign::General, Value::Num(_)) => Align::Max,
        (HAlign::General, Value::Bool(_) | Value::Err(_)) => Align::Center,
        _ => Align::Min,
    }
}

impl SheetApp {
    /// The font of cell text.
    fn cell_font(&self, bold: bool) -> FontId {
        match (self.doc_fonts, bold) {
            (true, false) => FontId::new(DOC_FONT, egui::FontFamily::Name("doc-sans".into())),
            (true, true) => FontId::new(DOC_FONT, egui::FontFamily::Name("doc-sans-bold".into())),
            (false, _) => FontId::proportional(FONT),
        }
    }

    fn sel(&self) -> (u32, u32, u32, u32) {
        let (a, b) = (self.cur, self.anchor);
        (a.0.min(b.0), a.1.min(b.1), a.0.max(b.0), a.1.max(b.1))
    }

    fn sh(&self) -> &Sheet {
        &self.book.sheets[self.sheet]
    }

    fn file_name(&self) -> String {
        self.doc.as_ref().map(|d| d.path.rsplit('/').next().unwrap_or(&d.path).to_string()).unwrap_or_else(|| t("Új munkafüzet").into())
    }

    fn set_status(&mut self, s: impl Into<String>, error: bool) {
        self.status = s.into();
        self.status_error = error;
    }

    fn update_title(&mut self) {
        let t = tf("Táblázat — {0}{1}", &[&self.file_name(), &(if self.book.dirty { " •" } else { "" })]);
        if t != self.last_title {
            sys::set_title(&t);
            self.last_title = t;
        }
    }

    // --- navigation and editing ---------------------------------------------

    pub fn move_to(&mut self, col: i64, row: i64, extend: bool) {
        let c = col.clamp(0, formula::MAX_COL as i64) as u32;
        let r = row.clamp(0, formula::MAX_ROW as i64) as u32;
        self.cur = (c, r);
        if !extend {
            self.anchor = self.cur;
        }
        self.scroll_to_cursor = true;
    }

    fn start_edit(&mut self, initial: Option<String>, in_cell: bool) {
        let (c, r) = self.cur;
        let text = initial.unwrap_or_else(|| self.book.input_text(self.sheet, c, r, self.loc));
        self.edit = Some(Edit { col: c, row: r, text, in_cell, focus: true });
    }

    /// Writes the edited text into its cell; false if the formula is wrong.
    pub fn commit(&mut self) -> bool {
        let Some(e) = self.edit.take() else { return true };
        self.book.now = now_serial();
        match self.book.set_input(self.sheet, e.col, e.row, &e.text, self.loc) {
            Ok(()) => {
                if self.status_error {
                    self.set_status("", false);
                }
                true
            }
            Err(msg) => {
                self.set_status(tf("Hibás képlet: {0}", &[&msg]), true);
                self.edit = Some(Edit { focus: true, ..e });
                false
            }
        }
    }

    fn selection_tsv(&self) -> String {
        let (c0, r0, c1, r1) = self.sel();
        (r0..=r1)
            .map(|r| (c0..=c1).map(|c| self.book.display(self.sheet, c, r, self.loc).replace('\u{a0}', " ")).collect::<Vec<_>>().join("\t"))
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn copy(&mut self, ctx: &egui::Context) {
        let (c0, r0, c1, r1) = self.sel();
        if (r1 - r0) as u64 * (c1 - c0) as u64 > 1_000_000 {
            self.set_status(t("Túl nagy kijelölés a másoláshoz."), true);
            return;
        }
        let tsv = self.selection_tsv();
        self.clip = Some((tsv.clone(), self.book.copy_block(self.sheet, c0, r0, c1, r1)));
        ctx.copy_text(tsv);
    }

    pub fn paste_text(&mut self, text: &str) {
        let (c, r) = self.cur;
        self.book.now = now_serial();
        // Our own copy: paste the cells themselves (formulas move along).
        if let Some((tsv, clip)) = &self.clip {
            if text.trim_end_matches(['\n', '\r']) == tsv {
                let clip = clip.clone();
                self.book.paste_block(self.sheet, c, r, &clip);
                return;
            }
        }
        let rows: Vec<Vec<String>> = text.trim_end_matches(['\n', '\r']).split('\n').map(|l| l.trim_end_matches('\r').split('\t').map(str::to_string).collect()).collect();
        let h = rows.len() as u32;
        let w = rows.iter().map(Vec::len).max().unwrap_or(1) as u32;
        self.book.paste(self.sheet, c, r, &rows, self.loc);
        self.anchor = (c + w.saturating_sub(1), r + h.saturating_sub(1));
    }

    fn style_sel(&mut self, f: impl Fn(&mut Style)) {
        let (c0, r0, c1, r1) = self.sel();
        self.book.restyle(self.sheet, c0, r0, c1, r1, f);
    }

    fn cur_style(&self) -> Style {
        self.book.cell(self.sheet, self.cur.0, self.cur.1).map(|c| self.book.style_of(c).clone()).unwrap_or_default()
    }

    /// Fills from the selection towards `t` (the fill handle was dropped there).
    pub fn fill_to(&mut self, t: (u32, u32)) {
        let sel = self.sel();
        let Some((dir, n)) = fill_dir(sel, t) else { return };
        let (c0, r0, c1, r1) = sel;
        self.book.fill(self.sheet, sel, dir, n);
        let (a, b) = match dir {
            Dir::Down => ((c0, r0), (c1, r1 + n)),
            Dir::Up => ((c0, r0 - n), (c1, r1)),
            Dir::Right => ((c0, r0), (c1 + n, r1)),
            Dir::Left => ((c0 - n, r0), (c1, r1)),
        };
        self.anchor = a;
        self.cur = b;
    }

    /// Ctrl+D / Ctrl+R: the first row (column) of the selection fills the rest.
    fn fill_selection(&mut self, down: bool) {
        let (c0, r0, c1, r1) = self.sel();
        if down && r1 > r0 {
            self.book.fill(self.sheet, (c0, r0, c1, r0), Dir::Down, r1 - r0);
        } else if !down && c1 > c0 {
            self.book.fill(self.sheet, (c0, r0, c0, r1), Dir::Right, c1 - c0);
        }
    }

    /// Sorts the selection, or the block around the cursor, by the cursor's column.
    pub fn sort(&mut self, descending: bool) {
        if !self.commit() {
            return;
        }
        let (c0, r0, c1, r1) = self.sel();
        let block = if (c0, r0) == (c1, r1) { self.book.region(self.sheet, c0, r0) } else { (c0, r0, c1, r1) };
        let key = self.cur.0.clamp(block.0, block.2);
        let header = self.book.looks_like_header(self.sheet, block);
        let first = if header { block.1 + 1 } else { block.1 };
        if first >= block.3 {
            return self.set_status(t("Nincs mit rendezni: jelölj ki legalább két sort."), true);
        }
        self.book.sort_rows(self.sheet, (block.0, first, block.2, block.3), key, descending);
        self.anchor = (block.0, first);
        self.cur = (key, block.3);
        let range = format!("{}{}:{}{}", col_name(block.0), first + 1, col_name(block.2), block.3 + 1);
        let way = if descending { t("csökkenő") } else { t("növekvő") };
        let head = if header { tf(", a(z) {0}. sor fejléc", &[&(block.1 + 1)]) } else { String::new() };
        self.set_status(tf("Rendezve: {0}, {1} oszlop szerint, {2}{3}", &[&range, &col_name(key), &way, &head]), false);
    }

    /// Freezes the rows above and columns left of the cursor (at A1: the first row); again: unfreezes.
    pub fn toggle_freeze(&mut self) {
        let (fc, fr) = if self.sh().frozen != (0, 0) {
            (0, 0)
        } else if self.cur == (0, 0) {
            (0, 1)
        } else {
            self.cur
        };
        self.book.set_frozen(self.sheet, fc, fr);
    }

    // --- files ----------------------------------------------------------------

    fn request(&mut self, next: Next) {
        if self.book.dirty {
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
                self.book = Workbook::new();
                self.doc = None;
                self.sheet = 0;
                self.move_to(0, 0, false);
                self.set_status(t("Új munkafüzet"), false);
            }
        }
    }

    /// A new, empty workbook (no questions asked).
    pub fn go_new(&mut self) {
        self.go(Next::New);
    }

    pub fn open(&mut self, path: &str) {
        self.set_status(tf("Megnyitás: {0}", &[&path]), false);
        self.reading = Some((path.to_string(), files::read(path)));
    }

    /// Loads file contents (separate from the read, for tests).
    pub fn load(&mut self, path: &str, bytes: Vec<u8>) {
        let name = path.rsplit('/').next().unwrap_or(path);
        let stem = name.rsplit_once('.').map_or(name, |(s, _)| s);
        let kind = kind_of(path).unwrap_or(Kind::Xlsx);
        let (book, unsupported, note) = match kind {
            Kind::Xlsx => match xlsx::read(bytes) {
                Ok(l) => (l.book, l.unsupported, String::new()),
                Err(e) => return self.set_status(tf("Nem nyitható meg: {0}", &[&e]), true),
            },
            Kind::Ods => match ods::read(bytes) {
                Ok(l) => (l.book, l.unsupported, String::new()),
                Err(e) => return self.set_status(tf("Nem nyitható meg: {0}", &[&e]), true),
            },
            Kind::Csv => {
                let i = csv::import(&bytes, stem, self.loc);
                let sep = match i.separator {
                    ';' => t("pontosvessző"),
                    ',' => t("vessző"),
                    _ => t("tabulátor"),
                };
                let enc = match i.encoding {
                    fluxos_office::text::Encoding::Utf8 => "UTF-8",
                    fluxos_office::text::Encoding::Windows1250 => "Windows-1250",
                };
                let more = if i.truncated { t(", a sorok egy része nem fért el") } else { "" };
                (i.book, Vec::new(), tf("CSV beolvasva ({0}, {1}{2})", &[&sep, &enc, &more]))
            }
        };
        self.book = book;
        self.book.now = now_serial();
        self.sheet = 0;
        self.edit = None;
        self.move_to(0, 0, false);
        self.show_unsupported = !unsupported.is_empty() || kind == Kind::Ods;
        self.doc = Some(Doc { path: path.to_string(), kind, unsupported });
        self.set_status(note, false);
    }

    pub fn save(&mut self) {
        if !self.commit() {
            return;
        }
        match &self.doc {
            Some(d) if d.unsupported.is_empty() && d.kind != Kind::Ods => {
                let p = d.path.clone();
                self.write_to(p);
            }
            _ => self.save_as(),
        }
    }

    pub fn save_as(&mut self) {
        if !self.commit() {
            return;
        }
        let n = self.file_name();
        let stem = n.rsplit_once('.').map_or(n.as_str(), |(s, _)| s).to_string();
        let name = match &self.doc {
            Some(d) if !d.unsupported.is_empty() => format!("{stem}-szerk.xlsx"),
            Some(d) if d.kind == Kind::Ods => format!("{stem}.xlsx"),
            Some(_) => n,
            None => t("munkafüzet.xlsx").into(),
        };
        self.saving_as = Some(files::save_dialog(&name, &SAVE_EXTENSIONS));
    }

    fn write_to(&mut self, path: String) {
        let (path, kind) = match kind_of(&path) {
            Some(Kind::Ods) => {
                self.after_save = None;
                return self.set_status(t("Az .ods-be mentés még nem támogatott: válassz .xlsx-et vagy .csv-t."), true);
            }
            Some(k) => (path, k),
            None => (format!("{path}.xlsx"), Kind::Xlsx),
        };
        let bytes = match kind {
            Kind::Csv => csv::export(&self.book, self.sheet, self.loc),
            _ => xlsx::write(&self.book),
        };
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
                        self.book.dirty = false;
                        let kind = kind_of(&path).unwrap_or(Kind::Xlsx);
                        self.doc = Some(Doc { path: path.clone(), kind, unsupported: Vec::new() });
                        self.show_unsupported = false;
                        let note = if kind == Kind::Csv && (self.book.sheets.len() > 1 || self.book.styles.len() > 1) {
                            t(" (CSV: csak az aktív munkalap értékei, formázás nélkül)")
                        } else {
                            ""
                        };
                        self.set_status(tf("Mentve: {0}{1}", &[&path, &note]), false);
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
        self.reading.is_some() || self.picking.is_some() || self.saving.is_some() || self.saving_as.is_some() || self.pdf_dialog.is_some() || self.pdf_path.is_some() || self.pdf_writing.is_some()
    }

    /// Asks where to save the active sheet as PDF ("<name>.pdf", or "<name> - <sheet>.pdf"
    /// when the workbook has more sheets).
    pub fn export_pdf(&mut self) {
        if self.book.sheets[self.sheet].extent() == (0, 0) {
            return self.set_status(t("A munkalap üres, nincs mit exportálni."), true);
        }
        let n = self.file_name();
        let stem = n.rsplit_once('.').map_or(n.as_str(), |(s, _)| s).to_string();
        let name = if self.book.sheets.len() > 1 { format!("{stem} - {}.pdf", self.book.sheets[self.sheet].name) } else { format!("{stem}.pdf") };
        self.pdf_dialog = Some(files::save_dialog(&name, &["pdf"]));
    }

    /// The active sheet as a PDF in the browser's print dialog (`files:export`).
    pub fn print_pdf(&mut self, ctx: &egui::Context) {
        let Some(bytes) = self.pdf_bytes(ctx) else {
            return self.set_status(t("A munkalap üres, nincs mit exportálni."), true);
        };
        match files::print(&bytes, files::Shown::Pdf) {
            Ok(()) => self.set_status(t("Nyomtatás: a böngésző nyomtatási ablaka nyílik meg"), false),
            Err(e) => self.set_status(tf("A nyomtatás nem indítható: {0}", &[&e.text()]), true),
        }
    }

    /// Makes the PDF for a chosen path and starts writing it.
    fn write_pdf(&mut self, ctx: &egui::Context) {
        let Some(path) = self.pdf_path.take() else { return };
        let path = if path.to_lowercase().ends_with(".pdf") { path } else { format!("{path}.pdf") };
        let Some(bytes) = self.pdf_bytes(ctx) else { return };
        self.set_status(tf("PDF készül: {0}", &[&path]), false);
        self.pdf_writing = Some((path.clone(), files::write(&path, &bytes)));
    }

    // --- keyboard -------------------------------------------------------------

    fn grid_keys(&mut self, ctx: &egui::Context) {
        let typing = ctx.memory(|m| m.focused().is_some());
        let (c, r) = (self.cur.0 as i64, self.cur.1 as i64);
        let events = ctx.input(|i| i.events.clone());
        let pressed = |k: Key, m: Modifiers| ctx.input_mut(|i| i.consume_key(m, k));
        // Shortcuts that work while typing too.
        if pressed(Key::S, Modifiers::COMMAND) {
            self.save();
        }
        if pressed(Key::O, Modifiers::COMMAND) {
            self.request(Next::Pick);
        }
        if typing {
            return;
        }
        if pressed(Key::Z, Modifiers::COMMAND) {
            self.book.undo();
        }
        if pressed(Key::Y, Modifiers::COMMAND) || pressed(Key::Z, Modifiers::COMMAND | Modifiers::SHIFT) {
            self.book.redo();
        }
        if pressed(Key::D, Modifiers::COMMAND) {
            self.fill_selection(true);
        }
        if pressed(Key::R, Modifiers::COMMAND) {
            self.fill_selection(false);
        }
        if pressed(Key::B, Modifiers::COMMAND) {
            let b = !self.cur_style().bold;
            self.style_sel(|s| s.bold = b);
        }
        if pressed(Key::I, Modifiers::COMMAND) {
            let i = !self.cur_style().italic;
            self.style_sel(|s| s.italic = i);
        }
        let moves: [(Key, i64, i64); 4] = [(Key::ArrowUp, 0, -1), (Key::ArrowDown, 0, 1), (Key::ArrowLeft, -1, 0), (Key::ArrowRight, 1, 0)];
        for (k, dc, dr) in moves {
            if pressed(k, Modifiers::NONE) {
                self.move_to(c + dc, r + dr, false);
            }
            if pressed(k, Modifiers::SHIFT) {
                self.move_to(c + dc, r + dr, true);
            }
        }
        if pressed(Key::Tab, Modifiers::NONE) {
            self.move_to(c + 1, r, false);
        }
        if pressed(Key::Tab, Modifiers::SHIFT) {
            self.move_to(c - 1, r, false);
        }
        if pressed(Key::Enter, Modifiers::NONE) {
            self.move_to(c, r + 1, false);
        }
        if pressed(Key::Enter, Modifiers::SHIFT) {
            self.move_to(c, r - 1, false);
        }
        if pressed(Key::PageDown, Modifiers::NONE) {
            self.move_to(c, r + 20, false);
        }
        if pressed(Key::PageUp, Modifiers::NONE) {
            self.move_to(c, r - 20, false);
        }
        if pressed(Key::Home, Modifiers::COMMAND) {
            self.move_to(0, 0, false);
        } else if pressed(Key::Home, Modifiers::NONE) {
            self.move_to(0, r, false);
        }
        if pressed(Key::F2, Modifiers::NONE) {
            self.start_edit(None, true);
        }
        if pressed(Key::Delete, Modifiers::NONE) || pressed(Key::Backspace, Modifiers::NONE) {
            let (c0, r0, c1, r1) = self.sel();
            self.book.clear(self.sheet, c0, r0, c1, r1);
        }
        for ev in events {
            match ev {
                egui::Event::Copy => self.copy(ctx),
                egui::Event::Cut => {
                    self.copy(ctx);
                    let (c0, r0, c1, r1) = self.sel();
                    self.book.clear(self.sheet, c0, r0, c1, r1);
                }
                egui::Event::Paste(t) => self.paste_text(&t),
                egui::Event::Text(t) if self.edit.is_none() && !t.chars().any(char::is_control) => {
                    self.start_edit(Some(t), true);
                }
                _ => {}
            }
        }
    }

    // --- drawing ----------------------------------------------------------------

    fn toolbar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            if ui.button(t("Új")).clicked() {
                self.request(Next::New);
            }
            if ui.button(t("Megnyitás…")).on_hover_text("Ctrl+O").clicked() {
                self.request(Next::Pick);
            }
            let save = if self.book.dirty { theme::primary_button(t("Mentés")) } else { egui::Button::new(t("Mentés")) };
            if ui.add(save).on_hover_text("Ctrl+S").clicked() {
                self.save();
            }
            if ui.button(t("Mentés másként…")).clicked() {
                self.save_as();
            }
            ui.menu_button(t("PDF ▾"), |ui| {
                if ui.button(t("Exportálás PDF-be…")).on_hover_text(t("Az aktív munkalap kitöltött része A4-es lapokon")).clicked() {
                    self.export_pdf();
                    ui.close();
                }
                if ui.button(t("Nyomtatás…")).on_hover_text(t("PDF-ként a böngésző nyomtatási ablakában")).clicked() {
                    let ctx = ui.ctx().clone();
                    self.print_pdf(&ctx);
                    ui.close();
                }
            });
            ui.separator();
            if ui.add_enabled(self.book.can_undo(), egui::Button::new(t("Vissza"))).on_hover_text("Ctrl+Z").clicked() {
                self.book.undo();
            }
            if ui.add_enabled(self.book.can_redo(), egui::Button::new(t("Újra"))).on_hover_text("Ctrl+Y").clicked() {
                self.book.redo();
            }
            ui.separator();
            ui.menu_button(t("Rendezés"), |ui| {
                if ui.button(t("Növekvő (A → Z)")).clicked() {
                    self.sort(false);
                    ui.close();
                }
                if ui.button(t("Csökkenő (Z → A)")).clicked() {
                    self.sort(true);
                    ui.close();
                }
            })
            .response
            .on_hover_text(t("A kijelölés, vagy a kurzor körüli táblázat sorai a kurzor oszlopa szerint"));
            let frozen = self.sh().frozen != (0, 0);
            if ui.add(egui::Button::new(t("Rögzítés")).selected(frozen)).on_hover_text(t("A kurzor fölötti sorok és a tőle balra lévő oszlopok helyben maradnak")).clicked() {
                self.toggle_freeze();
            }
            ui.separator();
            let st = self.cur_style();
            if ui.add(egui::Button::new(RichText::new(t("F")).strong()).selected(st.bold)).on_hover_text(t("Félkövér (Ctrl+B)")).clicked() {
                self.style_sel(|s| s.bold = !st.bold);
            }
            if ui.add(egui::Button::new(RichText::new(t("D")).italics()).selected(st.italic)).on_hover_text(t("Dőlt (Ctrl+I)")).clicked() {
                self.style_sel(|s| s.italic = !st.italic);
            }
            for (a, label, tip) in [(HAlign::Left, "◧", t("Balra")), (HAlign::Center, "▣", t("Középre")), (HAlign::Right, "◨", t("Jobbra"))] {
                if ui.add(egui::Button::new(label).selected(st.align == a)).on_hover_text(tip).clicked() {
                    let to = if st.align == a { HAlign::General } else { a };
                    self.style_sel(|s| s.align = to);
                }
            }
            let fill_name = fills().iter().find(|(_, f)| *f == st.fill).map_or(t("Egyéni"), |(n, _)| n);
            ui.label(RichText::new(t("Kitöltés")).size(theme::SMALL).color(palette::MUTED));
            egui::ComboBox::from_id_salt("sheet-fill").selected_text(fill_name).width(84.0).show_ui(ui, |ui| {
                for (name, f) in fills() {
                    if ui.selectable_label(st.fill == f, name).clicked() {
                        self.style_sel(|s| s.fill = f);
                    }
                }
            });
            egui::ComboBox::from_id_salt("sheet-num").selected_text(numfmt_label(&st.num)).width(120.0).show_ui(ui, |ui| {
                for f in NUMFMTS {
                    if ui.selectable_label(numfmt_label(&st.num) == numfmt_label(&f), numfmt_label(&f)).clicked() {
                        self.style_sel(|s| s.num = f.clone());
                    }
                }
            });
        });
    }

    fn formula_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let (c0, r0, c1, r1) = self.sel();
            let name = if (c0, r0) == (c1, r1) { format!("{}{}", col_name(c0), r0 + 1) } else { format!("{}{}:{}{}", col_name(c0), r0 + 1, col_name(c1), r1 + 1) };
            ui.add_sized([96.0, 24.0], egui::Label::new(RichText::new(name).monospace().color(palette::FG)));
            ui.label(RichText::new("fx").italics().color(palette::MUTED));
            let w = ui.available_width();
            if self.edit.is_none() {
                let mut shown = self.book.input_text(self.sheet, self.cur.0, self.cur.1, self.loc);
                let r = ui.add(egui::TextEdit::singleline(&mut shown).id_salt(BAR_ID).desired_width(w).font(FontId::proportional(FONT)));
                if r.gained_focus() {
                    self.start_edit(None, false);
                    if let Some(e) = self.edit.as_mut() {
                        e.focus = false; // it has the focus already
                    }
                }
                return;
            }
            let in_cell = self.edit.as_ref().is_some_and(|e| e.in_cell);
            let e = self.edit.as_mut().expect("editing");
            let r = ui.add(egui::TextEdit::singleline(&mut e.text).id_salt(BAR_ID).desired_width(w).font(FontId::proportional(FONT)));
            if !in_cell && std::mem::take(&mut e.focus) {
                r.request_focus();
            }
            if !in_cell {
                self.finish_typing(ui, &r);
            }
        });
    }

    /// Enter/Tab/Esc or a click elsewhere while typing.
    fn finish_typing(&mut self, ui: &egui::Ui, r: &egui::Response) {
        if !r.lost_focus() {
            return;
        }
        let (esc, tab, shift) = ui.input(|i| (i.key_pressed(Key::Escape), i.key_pressed(Key::Tab), i.modifiers.shift));
        if esc {
            self.edit = None;
            return;
        }
        if self.commit() {
            let (c, r0) = (self.cur.0 as i64, self.cur.1 as i64);
            if tab {
                self.move_to(if shift { c - 1 } else { c + 1 }, r0, false);
            } else if ui.input(|i| i.key_pressed(Key::Enter)) {
                self.move_to(c, if shift { r0 - 1 } else { r0 + 1 }, false);
            }
        }
    }

    fn grid(&mut self, ui: &mut egui::Ui) {
        let (rows_used, cols_used) = self.sh().extent();
        let (fc, fr) = self.sh().frozen;
        let n_cols = (cols_used.max(self.cur.0 + 1).max(fc) + 20).clamp(40, formula::MAX_COL + 1);
        let n_rows = (rows_used.max(self.cur.1 + 1).max(fr) + 60).clamp(120, formula::MAX_ROW + 1);
        // Column x offsets (prefix sums), header excluded.
        let mut xs = Vec::with_capacity(n_cols as usize + 1);
        let mut x = 0.0;
        for c in 0..n_cols {
            xs.push(x);
            x += self.sh().col_width(c);
        }
        xs.push(x);
        let fw = xs[fc as usize]; // frozen width
        let fh = fr as f32 * ROW_H; // frozen height
        let total = Vec2::new(HEAD_W + x, HEAD_H + n_rows as f32 * ROW_H);
        egui::ScrollArea::both().id_salt("sheet-grid").auto_shrink([false, false]).show_viewport(ui, |ui, view| {
            let (rect, resp) = ui.allocate_exact_size(total, Sense::click_and_drag());
            let origin = rect.min;
            // Top-left of the visible area on screen: frozen parts and headers are pinned to it.
            let pin = origin + view.min.to_vec2();
            let p = ui.painter().clone();
            let first_row = ((((view.min.y + fh) / ROW_H) as u32).saturating_sub(0)).max(fr).min(n_rows - 1);
            let last_row = (((view.max.y - HEAD_H) / ROW_H) as u32 + 1).min(n_rows - 1);
            let first_col = (xs.partition_point(|&v| v <= view.min.x + fw).saturating_sub(1) as u32).max(fc).min(n_cols - 1);
            let last_col = (xs.partition_point(|&v| v + HEAD_W < view.max.x) as u32).min(n_cols - 1);
            let col_x = |c: u32| if c < fc { pin.x + HEAD_W + xs[c as usize] } else { origin.x + HEAD_W + xs[c as usize] };
            let row_y = |r: u32| if r < fr { pin.y + HEAD_H + r as f32 * ROW_H } else { origin.y + HEAD_H + r as f32 * ROW_H };
            let cell_rect = |c: u32, r: u32| Rect::from_min_size(Pos2::new(col_x(c), row_y(r)), Vec2::new(xs[c as usize + 1] - xs[c as usize], ROW_H));
            let (s0c, s0r, s1c, s1r) = self.sel();
            let right = pin.x + view.width();
            let bottom = pin.y + view.height();
            let x_split = pin.x + HEAD_W + fw;
            let y_split = pin.y + HEAD_H + fh;

            // The four zones: scrolled, frozen rows, frozen columns, the corner.
            let zones = [
                (first_col..=last_col, first_row..=last_row, Rect::from_min_max(Pos2::new(x_split, y_split), Pos2::new(right, bottom)), false),
                (first_col..=last_col, 0..=fr.wrapping_sub(1), Rect::from_min_max(Pos2::new(x_split, pin.y + HEAD_H), Pos2::new(right, y_split)), true),
                (0..=fc.wrapping_sub(1), first_row..=last_row, Rect::from_min_max(Pos2::new(pin.x + HEAD_W, y_split), Pos2::new(x_split, bottom)), true),
                (0..=fc.wrapping_sub(1), 0..=fr.wrapping_sub(1), Rect::from_min_max(Pos2::new(pin.x + HEAD_W, pin.y + HEAD_H), Pos2::new(x_split, y_split)), true),
            ];
            for (cols, rows, zone, frozen) in zones {
                if zone.width() <= 0.0 || zone.height() <= 0.0 || cols.is_empty() || rows.is_empty() || *cols.end() == u32::MAX || *rows.end() == u32::MAX {
                    continue;
                }
                let zp = p.with_clip_rect(zone.intersect(p.clip_rect()));
                if frozen {
                    zp.rect_filled(zone, 0.0, palette::BG);
                }
                for r in rows.clone() {
                    for c in cols.clone() {
                        let cr = cell_rect(c, r);
                        let cell = self.book.cell(self.sheet, c, r);
                        if let Some(f) = cell.and_then(|x| self.book.style_of(x).fill) {
                            zp.rect_filled(cr, 0.0, Color32::from_rgb((f >> 16) as u8, (f >> 8) as u8, f as u8));
                        }
                        zp.rect_stroke(cr, 0.0, Stroke::new(1.0, palette::PANEL_2), StrokeKind::Inside);
                        let Some(cell) = cell else { continue };
                        let st = self.book.style_of(cell);
                        let text = format::display(&cell.value, &st.num, self.loc);
                        if text.is_empty() {
                            continue;
                        }
                        let align = cell_align(st.align, &cell.value);
                        let color = match (&cell.value, st.fill.is_some()) {
                            (Value::Err(_), _) => palette::DANGER,
                            (_, true) => Color32::from_rgb(0x1e, 0x21, 0x27),
                            _ => palette::FG,
                        };
                        let mut job = egui::text::LayoutJob::single_section(text, egui::TextFormat { font_id: self.cell_font(st.bold), color, italics: st.italic, ..Default::default() });
                        job.wrap = egui::text::TextWrapping { max_width: cr.width() - 8.0, max_rows: 1, break_anywhere: true, overflow_character: Some('…') };
                        let g = ui.fonts_mut(|f| f.layout_job(job));
                        let y = cr.center().y - g.size().y / 2.0;
                        let x = match align {
                            Align::Min => cr.left() + 4.0,
                            Align::Center => cr.center().x - g.size().x / 2.0,
                            Align::Max => cr.right() - 4.0 - g.size().x,
                        };
                        let clip = zp.with_clip_rect(cr.shrink(1.0).intersect(zp.clip_rect()));
                        clip.galley(Pos2::new(x, y), g.clone(), color);
                        if st.bold && !self.doc_fonts {
                            clip.galley(Pos2::new(x + 0.7, y), g, color); // no bold font: draw twice, offset
                        }
                    }
                }
                // The part of the selection in this zone.
                let (zc0, zc1) = ((*cols.start()).max(s0c), (*cols.end()).min(s1c));
                let (zr0, zr1) = ((*rows.start()).max(s0r), (*rows.end()).min(s1r));
                if zc0 <= zc1 && zr0 <= zr1 {
                    let sr = Rect::from_min_max(cell_rect(zc0, zr0).min, cell_rect(zc1, zr1).max);
                    if (s0c, s0r) != (s1c, s1r) {
                        zp.rect_filled(sr, 0.0, palette::ACCENT.gamma_multiply(0.18));
                    }
                    zp.rect_stroke(sr, 0.0, Stroke::new(1.5, palette::ACCENT), StrokeKind::Inside);
                }
                if cols.contains(&self.cur.0) && rows.contains(&self.cur.1) && (s0c, s0r) != (s1c, s1r) {
                    zp.rect_stroke(cell_rect(self.cur.0, self.cur.1), 0.0, Stroke::new(2.0, palette::ACCENT_LIGHT), StrokeKind::Inside);
                }
            }
            if fc > 0 {
                p.line_segment([Pos2::new(x_split, pin.y + HEAD_H), Pos2::new(x_split, bottom)], Stroke::new(2.0, palette::BORDER));
            }
            if fr > 0 {
                p.line_segment([Pos2::new(pin.x + HEAD_W, y_split), Pos2::new(right, y_split)], Stroke::new(2.0, palette::BORDER));
            }

            // Fill handle at the selection's bottom-right corner (when it is on screen).
            let handle = {
                let corner = cell_rect(s1c, s1r).max;
                let visible = corner.x > pin.x + HEAD_W && corner.y > pin.y + HEAD_H && corner.x <= right && corner.y <= bottom;
                (visible && self.edit.is_none()).then(|| Rect::from_center_size(corner - Vec2::splat(1.0), Vec2::splat(7.0)))
            };
            if let Some(h) = handle {
                p.rect_filled(h, 1.0, palette::ACCENT_LIGHT);
                p.rect_stroke(h, 1.0, Stroke::new(1.0, palette::BG), StrokeKind::Outside);
            }

            // Headers, pinned to the visible area; frozen columns/rows drawn over the scrolled ones.
            let top = Rect::from_min_size(pin, Vec2::new(view.width(), HEAD_H));
            p.rect_filled(top, 0.0, palette::PANEL);
            let small = FontId::proportional(12.5);
            let head_cols: Vec<u32> = (first_col..=last_col).chain(0..fc).collect();
            for (k, &c) in head_cols.iter().enumerate() {
                let cr = cell_rect(c, fr); // any row: only x matters
                let hr = Rect::from_min_max(Pos2::new(cr.left(), top.top()), Pos2::new(cr.right(), top.bottom()));
                let clip_l = if c < fc || k >= (last_col - first_col + 1) as usize { pin.x + HEAD_W } else { x_split };
                let hp = p.with_clip_rect(Rect::from_min_max(Pos2::new(clip_l, top.top()), top.max).intersect(p.clip_rect()));
                hp.rect_filled(hr, 0.0, if c >= s0c && c <= s1c { palette::ACCENT_DIM } else { palette::PANEL });
                hp.rect_stroke(hr, 0.0, Stroke::new(1.0, palette::BORDER), StrokeKind::Inside);
                hp.text(hr.center(), Align2::CENTER_CENTER, col_name(c), small.clone(), palette::MUTED);
            }
            let left = Rect::from_min_size(pin, Vec2::new(HEAD_W, view.height()));
            p.rect_filled(left, 0.0, palette::PANEL);
            let head_rows: Vec<u32> = (first_row..=last_row).chain(0..fr).collect();
            for &r in &head_rows {
                let cr = cell_rect(fc, r);
                let hr = Rect::from_min_max(Pos2::new(left.left(), cr.top()), Pos2::new(left.right(), cr.bottom()));
                let clip_t = if r < fr { top.bottom() } else { y_split };
                let hp = p.with_clip_rect(Rect::from_min_max(Pos2::new(left.left(), clip_t), left.max).intersect(p.clip_rect()));
                hp.rect_filled(hr, 0.0, if r >= s0r && r <= s1r { palette::ACCENT_DIM } else { palette::PANEL });
                hp.rect_stroke(hr, 0.0, Stroke::new(1.0, palette::BORDER), StrokeKind::Inside);
                hp.text(hr.center(), Align2::CENTER_CENTER, (r + 1).to_string(), small.clone(), palette::MUTED);
            }
            p.rect_filled(Rect::from_min_size(top.min, Vec2::new(HEAD_W, HEAD_H)), 0.0, palette::PANEL_2);

            // Pointer: column resize on header borders, fill handle, select, double-click edits.
            let hit = |pos: Pos2| -> Option<(u32, u32)> {
                let px = pos.x - pin.x - HEAD_W;
                let py = pos.y - pin.y - HEAD_H;
                if px < 0.0 || py < 0.0 {
                    return None;
                }
                let cx = if px < fw { px } else { pos.x - origin.x - HEAD_W };
                let cy = if py < fh { py } else { pos.y - origin.y - HEAD_H };
                let c = xs.partition_point(|&v| v <= cx).saturating_sub(1) as u32;
                Some((c.min(n_cols - 1), ((cy.max(0.0) / ROW_H) as u32).min(n_rows - 1)))
            };
            let border_at = |pos: Pos2| -> Option<u32> {
                if pos.y > top.bottom() || pos.y < top.top() {
                    return None;
                }
                head_cols.iter().copied().find(|&c| (cell_rect(c, fr).right() - pos.x).abs() < 4.0)
            };
            let on_handle = |pos: Pos2| handle.is_some_and(|h| h.expand(3.0).contains(pos));
            if let Some(h) = resp.hover_pos() {
                if border_at(h).is_some() || self.resizing.is_some() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                } else if on_handle(h) || self.filling.is_some() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
                }
            }
            if resp.drag_started() {
                if let Some(pos) = resp.interact_pointer_pos() {
                    if let Some(c) = border_at(pos) {
                        self.resizing = Some((c, pos.x, self.sh().col_width(c)));
                    } else if on_handle(pos) {
                        self.filling = Some((s1c, s1r));
                    } else if pos.y > top.bottom() && pos.x > left.right() {
                        if let Some((c, r)) = hit(pos) {
                            if self.edit.is_some() && !self.commit() {
                                return;
                            }
                            let shift = ui.input(|i| i.modifiers.shift);
                            self.move_to(c as i64, r as i64, shift);
                            self.drag_select = true;
                        }
                    }
                }
            }
            if resp.dragged() {
                if let Some(pos) = resp.interact_pointer_pos() {
                    if let Some((c, x0, w0)) = self.resizing {
                        let w = (w0 + pos.x - x0).max(16.0);
                        self.book.sheets[self.sheet].col_widths.insert(c, w);
                    } else if self.filling.is_some() {
                        if let Some(t) = hit(pos) {
                            self.filling = Some(t);
                        }
                    } else if self.drag_select {
                        if let Some((c, r)) = hit(pos) {
                            self.cur = (c, r);
                        }
                    }
                }
            }
            // While filling: outline of the block it will make.
            if let Some(t) = self.filling {
                if let Some((dir, n)) = fill_dir((s0c, s0r, s1c, s1r), t) {
                    let (a, b) = match dir {
                        Dir::Down => ((s0c, s0r), (s1c, s1r + n)),
                        Dir::Up => ((s0c, s0r - n), (s1c, s1r)),
                        Dir::Right => ((s0c, s0r), (s1c + n, s1r)),
                        Dir::Left => ((s0c - n, s0r), (s1c, s1r)),
                    };
                    let r = Rect::from_min_max(cell_rect(a.0, a.1).min, cell_rect(b.0, b.1).max);
                    p.rect_stroke(r, 0.0, Stroke::new(1.5, palette::ACCENT_LIGHT), StrokeKind::Inside);
                }
            }
            if resp.drag_stopped() {
                if let Some((c, _, w0)) = self.resizing.take() {
                    let w = self.sh().col_width(c);
                    self.book.sheets[self.sheet].col_widths.insert(c, w0);
                    self.book.set_col_width(self.sheet, c, w); // one undo step
                }
                if let Some(t) = self.filling.take() {
                    self.fill_to(t);
                }
                self.drag_select = false;
            }
            if resp.clicked() {
                if let Some(pos) = resp.interact_pointer_pos() {
                    if pos.y <= top.bottom() && pos.x > left.right() {
                        // Column header: the column's used part.
                        if let Some((c, _)) = hit(Pos2::new(pos.x, top.bottom() + 1.0)) {
                            self.cur = (c, 0);
                            self.anchor = (c, rows_used.max(1) - 1);
                        }
                    } else if pos.x <= left.right() && pos.y > top.bottom() {
                        if let Some((_, r)) = hit(Pos2::new(left.right() + 1.0, pos.y)) {
                            self.cur = (0, r);
                            self.anchor = (cols_used.max(1) - 1, r);
                        }
                    } else if let Some((c, r)) = hit(pos) {
                        if self.edit.is_none() || self.commit() {
                            let shift = ui.input(|i| i.modifiers.shift);
                            self.move_to(c as i64, r as i64, shift);
                        }
                    }
                }
                if self.edit.is_none() {
                    ui.ctx().memory_mut(|m| m.stop_text_input());
                }
            }
            if resp.double_clicked() && self.edit.is_none() {
                self.start_edit(None, true);
            }

            // In-cell editor.
            let cell_font = self.cell_font(self.cur_style().bold);
            let editing_here = self.edit.as_ref().is_some_and(|e| e.in_cell);
            if editing_here {
                let e = self.edit.as_mut().expect("editing");
                let cr = cell_rect(e.col, e.row);
                let w = cr.width().max(160.0);
                let er = Rect::from_min_size(cr.min, Vec2::new(w, cr.height()));
                p.rect_filled(er, 0.0, palette::BG);
                p.rect_stroke(er, 0.0, Stroke::new(2.0, palette::ACCENT), StrokeKind::Inside);
                let r = ui.put(er.shrink2(Vec2::new(3.0, 2.0)), egui::TextEdit::singleline(&mut e.text).id_salt(EDITOR_ID).frame(egui::Frame::NONE).font(cell_font));
                if std::mem::take(&mut e.focus) {
                    r.request_focus();
                    // Cursor to the end of what was typed.
                    let len = e.text.chars().count();
                    if let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), r.id) {
                        state.cursor.set_char_range(Some(egui::text::CCursorRange::one(egui::text::CCursor::new(len))));
                        state.store(ui.ctx(), r.id);
                    }
                }
                self.finish_typing(ui, &r);
            }

            if std::mem::take(&mut self.scroll_to_cursor) {
                let (c, r) = self.cur;
                // Content position of the cursor cell; frozen parts never need scrolling.
                let cx = origin.x + HEAD_W + xs[c as usize];
                let cy = origin.y + HEAD_H + r as f32 * ROW_H;
                let mx = if c < fc { pin.x + 1.0 } else { cx - HEAD_W - fw };
                let my = if r < fr { pin.y + 1.0 } else { cy - HEAD_H - fh };
                let w = xs[c as usize + 1] - xs[c as usize];
                let target = Rect::from_min_max(Pos2::new(mx, my), Pos2::new(if c < fc { mx } else { cx + w }, if r < fr { my } else { cy + ROW_H }));
                ui.scroll_to_rect(target, None);
            }
        });
    }

    fn sheet_tabs(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let mut select = None;
            let mut rename = None;
            let mut delete = None;
            for (i, s) in self.book.sheets.iter().enumerate() {
                let r = ui.add(egui::Button::new(&s.name).selected(i == self.sheet));
                if r.clicked() {
                    select = Some(i);
                }
                if r.double_clicked() {
                    rename = Some(i);
                }
                r.context_menu(|ui| {
                    if ui.button(t("Átnevezés…")).clicked() {
                        rename = Some(i);
                        ui.close();
                    }
                    if ui.add_enabled(self.book.sheets.len() > 1, egui::Button::new(t("Törlés"))).clicked() {
                        delete = Some(i);
                        ui.close();
                    }
                });
            }
            if ui.button("+").on_hover_text(t("Új munkalap")).clicked() {
                self.sheet = self.book.add_sheet();
                self.move_to(0, 0, false);
            }
            if let Some(i) = select {
                if self.commit() {
                    self.sheet = i;
                    self.move_to(0, 0, false);
                }
            }
            if let Some(i) = rename {
                self.ask = Some(Ask::Rename(i, self.book.sheets[i].name.clone(), None));
            }
            if let Some(i) = delete {
                self.book.delete_sheet(i);
                self.sheet = self.sheet.min(self.book.sheets.len() - 1);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let (c0, r0, c1, r1) = self.sel();
                if (c0, r0) != (c1, r1) {
                    let (sum, n, filled) = self.book.stats(self.sheet, c0, r0, c1, r1);
                    let f = |v: f64| format::display(&Value::Num(v), &NumFmt::General, self.loc);
                    let mut t = tf("Darab: {0}", &[&filled]);
                    if n > 0 {
                        t = tf("Összeg: {0}   Átlag: {1}   {2}", &[&f(sum), &(f(sum / n as f64)), &t]);
                    }
                    ui.label(RichText::new(t).size(theme::SMALL).color(palette::MUTED));
                }
                if !self.status.is_empty() {
                    let col = if self.status_error { palette::DANGER } else { palette::MUTED };
                    ui.label(RichText::new(&self.status).size(theme::SMALL).color(col));
                }
                if self.busy() {
                    ui.spinner();
                }
            });
        });
    }

    fn dialogs(&mut self, ctx: &egui::Context) {
        let Some(ask) = self.ask.take() else { return };
        let frame = egui::Frame::window(&ctx.global_style()).fill(palette::PANEL);
        match ask {
            Ask::Discard(next) => {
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
                            self.book.dirty = false;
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
            Ask::Rename(i, mut name, mut err) => {
                let (mut ok, mut cancel) = (false, false);
                egui::Window::new(t("Munkalap átnevezése")).frame(frame).collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, Vec2::ZERO).show(ctx, |ui| {
                    let r = ui.add(egui::TextEdit::singleline(&mut name).desired_width(240.0));
                    if !r.has_focus() && err.is_none() {
                        r.request_focus();
                    }
                    if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                        ok = true;
                    }
                    if let Some(e) = err {
                        ui.label(RichText::new(e).color(palette::DANGER));
                    }
                    ui.horizontal(|ui| {
                        ok |= ui.add(theme::primary_button("OK")).clicked();
                        cancel = ui.button(t("Mégse")).clicked() || ui.input(|i| i.key_pressed(Key::Escape));
                    });
                });
                if ok {
                    match self.book.rename_sheet(i, &name) {
                        Ok(()) => return,
                        Err(e) => err = Some(e),
                    }
                }
                if !cancel {
                    self.ask = Some(Ask::Rename(i, name, err));
                }
            }
        }
    }
}

/// Which way (and how far) a fill reaches, for a drag from the selection to `t`.
pub fn fill_dir((c0, r0, c1, r1): (u32, u32, u32, u32), t: (u32, u32)) -> Option<(Dir, u32)> {
    let down = t.1.saturating_sub(r1);
    let up = r0.saturating_sub(t.1);
    let right = t.0.saturating_sub(c1);
    let left = c0.saturating_sub(t.0);
    let vertical = down.max(up);
    let horizontal = right.max(left);
    if vertical == 0 && horizontal == 0 {
        None
    } else if vertical >= horizontal {
        Some(if down > 0 { (Dir::Down, down) } else { (Dir::Up, up) })
    } else {
        Some(if right > 0 { (Dir::Right, right) } else { (Dir::Left, left) })
    }
}

/// Now as a spreadsheet date serial (for TODAY/NOW).
fn now_serial() -> f64 {
    let n = time::now_local();
    eval::date_serial(n.date.year, n.date.month, n.date.day) + (n.hour * 3600 + n.minute * 60 + n.second) as f64 / 86400.0
}

impl EguiApp for SheetApp {
    fn settings_changed(&mut self) {
        // Formulas, numbers and dates follow the interface language from the next frame on.
        self.loc = formula::for_lang(i18n::lang());
    }

    fn new(ctx: &egui::Context) -> Self {
        i18n::register(&CATALOGS);
        let mut book = Workbook::new();
        book.now = now_serial();
        SheetApp {
            book,
            loc: formula::for_lang(i18n::lang()),
            doc_fonts: fluxos_egui::fonts::with_document_fonts(ctx),
            sheet: 0,
            cur: (0, 0),
            anchor: (0, 0),
            edit: None,
            doc: None,
            status: String::new(),
            status_error: false,
            ask: None,
            show_unsupported: false,
            clip: None,
            scroll_to_cursor: false,
            drag_select: false,
            resizing: None,
            filling: None,
            last_title: String::new(),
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
        if self.poll_files() || self.busy() {
            ctx.request_repaint();
        }
        self.write_pdf(&ctx);
        if self.ask.is_none() {
            self.grid_keys(&ctx);
        }
        self.update_title();
        egui::Panel::top("sheet-toolbar").show(ui, |ui| {
            ui.add_space(4.0);
            self.toolbar(ui);
            ui.add_space(4.0);
        });
        if self.show_unsupported {
            if let Some(d) = &self.doc {
                let mut msg = String::new();
                if !d.unsupported.is_empty() {
                    msg = tf("A fájlban olyan elemek vannak, amiket a Táblázat nem kezel ({0}). Mentéskor ezek elvesznének, ezért a mentés új néven történik.", &[&(d.unsupported.join(", "))]);
                }
                if d.kind == Kind::Ods {
                    if !msg.is_empty() {
                        msg.push(' ');
                    }
                    msg.push_str(t("Az .ods fájlt a Táblázat be tudja olvasni, menteni .xlsx-be vagy .csv-be tud."));
                }
                egui::Panel::top("sheet-warn").frame(egui::Frame::new().fill(Color32::from_rgb(0x4a, 0x3b, 0x1c)).inner_margin(6.0)).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let w = ui.available_width() - 32.0;
                        ui.allocate_ui(Vec2::new(w, 0.0), |ui| {
                            ui.add(egui::Label::new(RichText::new(msg).color(palette::WARN)).wrap());
                        });
                        ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                            if ui.small_button("×").clicked() {
                                self.show_unsupported = false;
                            }
                        });
                    });
                });
            }
        }
        egui::Panel::top("sheet-bar").show(ui, |ui| {
            ui.add_space(3.0);
            self.formula_bar(ui);
            ui.add_space(3.0);
        });
        egui::Panel::bottom("sheet-tabs").show(ui, |ui| {
            ui.add_space(2.0);
            self.sheet_tabs(ui);
            ui.add_space(2.0);
        });
        egui::CentralPanel::default().frame(egui::Frame::new().fill(palette::BG)).show(ui, |ui| self.grid(ui));
        self.dialogs(&ctx);
    }
}

fluxos_egui::egui_app!(SheetApp);

#[cfg(test)]
mod tests {
    use crate::formula::HU;
    use super::*;

    #[test]
    fn every_text_is_translated() {
        let problems = i18n::check(std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/src")), &CATALOGS);
        assert!(problems.is_empty(), "{problems:#?}");
    }

    fn app() -> SheetApp {
        SheetApp::new(&egui::Context::default())
    }

    #[test]
    fn typing_moves_and_commits() {
        let mut a = app();
        a.start_edit(Some("12,5".into()), true);
        assert!(a.commit());
        a.move_to(0, 1, false);
        a.start_edit(Some("=A1*2".into()), true);
        assert!(a.commit());
        assert_eq!(a.book.display(0, 0, 1, &HU), "25");
        a.move_to(0, 2, false);
        a.start_edit(Some("=SZUM(".into()), true);
        assert!(!a.commit(), "a wrong formula keeps the editor open");
        assert!(a.status.starts_with("Hibás képlet"));
        assert!(a.edit.is_some());
    }

    #[test]
    fn fill_handle_sort_and_freeze() {
        let mut a = app();
        a.paste_text("Név\tPont\nSzabó\t3\nCsonka\t1\nCukor\t2\n");
        assert_eq!(fill_dir((1, 1, 1, 2), (1, 6)), Some((Dir::Down, 4)));
        assert_eq!(fill_dir((1, 1, 1, 2), (3, 2)), Some((Dir::Right, 2)));
        assert_eq!(fill_dir((1, 1, 1, 2), (1, 1)), None);
        // Sort by the name column from inside the table (header detected).
        a.move_to(0, 2, false);
        a.sort(false);
        assert_eq!((1..4).map(|r| a.book.display(0, 0, r, &HU)).collect::<Vec<_>>(), vec!["Cukor", "Csonka", "Szabó"]);
        assert!(a.status.contains("1. sor fejléc"), "{}", a.status);
        // Fill the scores down by dragging: 2, 1 → 0, -1.
        a.cur = (1, 1);
        a.anchor = (1, 2);
        a.fill_to((1, 4));
        assert_eq!(a.book.display(0, 1, 4, &HU), "-1");
        assert_eq!(a.sel(), (1, 1, 1, 4), "the filled block is selected");
        a.move_to(1, 1, false);
        a.toggle_freeze();
        assert_eq!(a.book.sheets[0].frozen, (1, 1));
        a.toggle_freeze();
        assert_eq!(a.book.sheets[0].frozen, (0, 0));
        a.move_to(0, 0, false);
        a.toggle_freeze();
        assert_eq!(a.book.sheets[0].frozen, (0, 1), "at A1: the first row");
    }

    #[test]
    fn clipboard_inside_and_from_outside() {
        let mut a = app();
        a.paste_text("Név\tÖsszeg\nA\t1 000\nB\t2 500,5\n");
        assert_eq!(a.book.display(0, 1, 2, &HU), "2500,5");
        assert_eq!(a.anchor, (1, 2), "the pasted block is selected");
        a.move_to(1, 3, false);
        a.start_edit(Some("=SZUM(B2:B3)".into()), true);
        a.commit();
        // Copy B4 inside the app, paste to C4: the formula moves along.
        a.cur = (1, 3);
        a.anchor = (1, 3);
        let tsv = a.selection_tsv();
        a.clip = Some((tsv.clone(), a.book.copy_block(0, 1, 3, 1, 3)));
        a.move_to(2, 3, false);
        a.paste_text(&tsv);
        assert_eq!(a.book.input_text(0, 2, 3, &HU), "=SZUM(C2:C3)");
        // The same text from elsewhere is just a value.
        a.clip = None;
        a.move_to(3, 3, false);
        a.paste_text(&tsv);
        assert_eq!(a.book.input_text(0, 3, 3, &HU), "3500,5");
    }

    #[test]
    fn loading_a_file_with_unsupported_parts_saves_under_a_new_name() {
        let mut a = app();
        let bytes = std::fs::read(format!("{}/../../office/tests/fixtures/sample.xlsx", env!("CARGO_MANIFEST_DIR"))).unwrap();
        a.load("Dokumentumok/kiadások.xlsx", bytes);
        assert_eq!(a.book.sheets.len(), 2);
        assert!(!a.show_unsupported);
        a.doc.as_mut().unwrap().unsupported = vec!["diagramok".into()];
        a.save();
        assert!(a.saving.is_none() && a.saving_as.is_some(), "asks for a new name instead of overwriting");
        // .ods opens, but saving asks for an .xlsx/.csv name.
        let ods = std::fs::read(format!("{}/../../office/tests/fixtures/sample.ods", env!("CARGO_MANIFEST_DIR"))).unwrap();
        a.saving_as = None;
        a.load("Dokumentumok/kiadások.ods", ods);
        assert!(a.show_unsupported, "the banner says .ods is read only");
        a.save();
        assert!(a.saving_as.is_some());
        a.write_to("Dokumentumok/kiadások.ods".into());
        assert!(a.status.contains("nem támogatott") && a.saving.is_none());
        // .csv opens and saves back as .csv.
        a.load("Dokumentumok/lista.csv", "Név;Kód\r\nAnna;0042\r\n".as_bytes().to_vec());
        assert!(a.status.starts_with("CSV beolvasva (pontosvessző, UTF-8"));
        assert_eq!(a.book.sheets[0].name, "lista");
        a.saving_as = None;
        a.save();
        assert!(a.saving.as_ref().is_some_and(|(p, _)| p == "Dokumentumok/lista.csv"));
        a.load("x.xlsx", b"nem xlsx".to_vec());
        assert!(a.status_error && a.status.starts_with("Nem nyitható meg"));
        assert_eq!(a.book.sheets[0].name, "lista", "the open workbook (the CSV) stays");
    }
}
