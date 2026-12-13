//! Archívumkezelő — browse and extract zip files (egui, ABI v2, Z3b).
//!
//! Only zip (stored and deflated entries): no encryption, ZIP64, RAR or 7z.
//! Extraction never overwrites: everything goes into a new folder named after
//! the archive ("name", "name (2)"…). Entries whose path would leave that
//! folder, symbolic links and unknown compression methods are left out and
//! reported. Each entry is inflated with its declared size as the limit, and a
//! whole extraction is capped (`model::MAX_TOTAL`) against zip bombs.

pub mod model;

use egui::{Align, Color32, Layout, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Vec2};
use egui_extras::{Column, TableBuilder};
use fluxos_egui::files::{self, Error, Pending};
use fluxos_egui::i18n::{self, Catalog, Lang};
use fluxos_egui::theme::palette;
use fluxos_egui::time::Date;
use fluxos_egui::{locale, sys, t, tf, EguiApp, FileErrorText};
use fluxos_office::zip::{self, Archive, CodePage};
use model::{join, numbered, parent_of, stem, Row, Skip, Task, Tree, MAX_TOTAL};

pub const CATALOGS: [Catalog; 3] = [
    Catalog { lang: Lang::En, text: include_str!("../lang/en.txt") },
    Catalog { lang: Lang::De, text: include_str!("../lang/de.txt") },
    Catalog { lang: Lang::Fr, text: include_str!("../lang/fr.txt") },
];

/// How long one frame may spend extracting before it lets the window redraw.
const SLICE_MS: f64 = 40.0;

pub fn format_size(n: u64) -> String {
    let f = |v: f64| locale::fixed(i18n::lang(), v, 1);
    match n {
        0..=1023 => format!("{n} B"),
        1024..=1_048_575 => format!("{} KB", f(n as f64 / 1024.0)),
        1_048_576..=1_073_741_823 => format!("{} MB", f(n as f64 / 1_048_576.0)),
        _ => format!("{} GB", f(n as f64 / 1_073_741_824.0)),
    }
}

fn format_modified(m: Option<(i32, u32, u32, u32, u32)>) -> String {
    match m {
        Some((y, mo, d, h, mi)) => format!("{} {h:02}:{mi:02}", locale::date_compact(i18n::lang(), Date::new(y, mo, d))),
        None => String::new(),
    }
}

/// Old Windows tools store names in the OEM code page of the system language.
fn code_page() -> CodePage {
    match i18n::lang() {
        Lang::Hu => CodePage::Cp852,
        _ => CodePage::Cp850,
    }
}

/// Why an archive cannot be opened, for the user.
pub fn open_error(bytes: &[u8], e: &zip::Error) -> &'static str {
    if bytes.starts_with(b"Rar!") || bytes.starts_with(&[b'7', b'z', 0xBC, 0xAF]) {
        return t("Ez RAR- vagy 7z-archívum: a FluxOS csak zip-fájlokat kezel.");
    }
    match e {
        zip::Error::Unsupported("titkosítás") => t("Ez a zip-fájl jelszóval védett: ilyet a FluxOS nem tud kibontani."),
        zip::Error::Unsupported(_) => t("Ez a zip-fájl túl nagy (ZIP64): ilyet a FluxOS nem tud kibontani."),
        zip::Error::TooLarge => t("Túl sok fájl van benne (legfeljebb 20 000)."),
        _ => t("Ez nem zip-fájl, vagy sérült."),
    }
}

fn entry_error(e: &zip::Error) -> &'static str {
    match e {
        zip::Error::TooLarge => t("túl nagy"),
        zip::Error::Unsupported(_) => t("nem támogatott tömörítés"),
        _ => t("sérült"),
    }
}

fn skip_text(s: Skip) -> &'static str {
    match s {
        Skip::UnsafePath => t("a mappán kívülre mutat"),
        Skip::SymbolicLink => t("szimbolikus hivatkozás"),
        Skip::Unsupported => t("nem támogatott tömörítés"),
    }
}

/// The folder an extraction goes into, while it runs.
pub struct Extract {
    /// The folder the new one is made in ("" is the documents' root).
    pub parent: String,
    pub name: String,
    tries: u32,
    making: Option<Pending<()>>,
    /// The new folder, once made.
    pub target: Option<String>,
    tasks: Vec<Task>,
    next: usize,
    op: Option<(Task, Pending<()>)>,
    pub files_done: usize,
    pub files_total: usize,
    pub bytes_done: u64,
    pub bytes_total: u64,
    /// Entry name and what went wrong.
    pub failed: Vec<(String, String)>,
    pub error: Option<String>,
}

impl Extract {
    fn new(parent: String, name: String, tasks: Vec<Task>, tree: &Tree) -> Self {
        let files_total = tasks.iter().filter(|t| matches!(t, Task::File(..))).count();
        let bytes_total = tree.plan_size(&tasks);
        let mut x = Extract {
            parent,
            name,
            tries: 1,
            making: None,
            target: None,
            tasks,
            next: 0,
            op: None,
            files_done: 0,
            files_total,
            bytes_done: 0,
            bytes_total,
            failed: Vec::new(),
            error: None,
        };
        x.make_folder();
        x
    }

    fn folder_path(&self) -> String {
        join(&self.parent, &numbered(&self.name, self.tries))
    }

    fn make_folder(&mut self) {
        self.making = Some(files::mkdir(&self.folder_path()));
    }

    pub fn finished(&self) -> bool {
        self.error.is_some() || (self.target.is_some() && self.op.is_none() && self.next >= self.tasks.len())
    }

    /// Runs steps until something has to wait for the host or the time slice is over.
    fn step(&mut self, archive: &Archive, tree: &Tree) {
        let start = sys::now_ms();
        while !self.finished() && sys::now_ms() - start < SLICE_MS {
            if let Some(p) = &mut self.making {
                match p.poll() {
                    None => return,
                    Some(Ok(())) => {
                        self.making = None;
                        self.target = Some(self.folder_path());
                    }
                    Some(Err(Error::Exists)) if self.tries < 100 => {
                        self.tries += 1;
                        self.make_folder();
                    }
                    Some(Err(e)) => {
                        self.making = None;
                        self.error = Some(tf("A mappa nem hozható létre: {0}", &[&e.text()]));
                    }
                }
                continue;
            }
            if let Some((task, p)) = &mut self.op {
                match p.poll() {
                    None => return,
                    Some(r) => {
                        let task = task.clone();
                        self.op = None;
                        match (task, r) {
                            (Task::File(i, _), Ok(())) => {
                                self.files_done += 1;
                                self.bytes_done += tree.entries[i].size as u64;
                            }
                            (Task::File(i, _), Err(e)) => {
                                self.failed.push((tree.entries[i].name.clone(), e.text().to_string()));
                                if matches!(e, Error::Denied | Error::ReadOnly | Error::Locked) {
                                    self.error = Some(tf("A kibontás nem folytatható: {0}", &[&e.text()]));
                                }
                            }
                            (Task::Dir(_), Ok(()) | Err(Error::Exists)) => {}
                            (Task::Dir(rel), Err(e)) => self.failed.push((rel, e.text().to_string())),
                        }
                    }
                }
                continue;
            }
            let Some(target) = self.target.clone() else { return };
            let task = self.tasks[self.next].clone();
            self.next += 1;
            let p = match &task {
                Task::Dir(rel) => files::mkdir(&join(&target, rel)),
                Task::File(i, rel) => {
                    let e = &tree.entries[*i];
                    match archive.read(&e.name) {
                        Ok(bytes) => files::write(&join(&target, rel), &bytes),
                        Err(err) => {
                            self.failed.push((e.name.clone(), entry_error(&err).to_string()));
                            continue;
                        }
                    }
                }
            };
            self.op = Some((task, p));
        }
    }

    fn cancel(&mut self) {
        self.next = self.tasks.len();
        self.making = None;
        if self.target.is_none() {
            self.error = Some(t("megszakítva").into());
        }
    }
}

enum Loading {
    Read(String, Pending<Vec<u8>>),
    Dialog(Pending<Vec<String>>),
}

pub struct ArchiveApp {
    /// The open archive's path, its contents and tree.
    pub path: Option<String>,
    archive: Option<Archive>,
    pub tree: Tree,
    /// The folder shown, inside the archive.
    pub dir: String,
    pub selected: Vec<String>,
    loading: Option<Loading>,
    pub extract: Option<Extract>,
    /// Extracting a vault archive outside the vault waits for a yes.
    pub confirm_outside: Option<Vec<String>>,
    /// Details of the last extraction (left out, failed).
    pub report: Vec<String>,
    pub show_report: bool,
    pub status: String,
    title: String,
}

impl ArchiveApp {
    pub fn open(&mut self, path: &str) {
        self.loading = Some(Loading::Read(path.to_string(), files::read(path)));
        self.status = tf("Megnyitás: {0}", &[&model_base(path)]);
    }

    pub fn open_bytes(&mut self, path: &str, bytes: Vec<u8>) {
        match Archive::open_with(bytes.clone(), code_page()) {
            Ok(a) => {
                self.tree = Tree::new(a.entries());
                self.archive = Some(a);
                self.path = Some(path.to_string());
                self.dir.clear();
                self.selected.clear();
                self.report.clear();
                self.status = match self.tree.skipped.len() {
                    0 => String::new(),
                    n => tf("{0} elem nem bontható ki biztonságosan, ezek kimaradnak.", &[&n]),
                };
                self.report = self.skipped_lines();
            }
            Err(e) => self.status = open_error(&bytes, &e).to_string(),
        }
    }

    fn skipped_lines(&self) -> Vec<String> {
        self.tree.skipped.iter().map(|(n, why)| format!("{n} — {}", skip_text(*why))).collect()
    }

    /// Where a new folder is made: next to the archive, or among the documents
    /// when the archive is somewhere this app cannot write (Downloads, vault).
    pub fn parent_folder(&self) -> String {
        let p = self.path.as_deref().unwrap_or("");
        if files::in_downloads(p) || files::in_vault(p) {
            String::new()
        } else {
            parent_of(p).to_string()
        }
    }

    /// Extracts these paths (all of them for `[""]`), unless a question comes first.
    pub fn request_extract(&mut self, paths: Vec<String>) {
        if self.path.as_deref().is_some_and(files::in_vault) {
            self.confirm_outside = Some(paths);
        } else {
            self.start_extract(paths);
        }
    }

    pub fn start_extract(&mut self, paths: Vec<String>) {
        let tasks = self.tree.plan(&paths, &self.dir);
        if tasks.is_empty() {
            return;
        }
        if self.tree.plan_size(&tasks) > MAX_TOTAL {
            self.status = tf("Ez egyszerre túl sok ({0}): legfeljebb 2 GB bontható ki egy lépésben. Jelölj ki kevesebbet.", &[&format_size(self.tree.plan_size(&tasks))]);
            return;
        }
        // A single folder picked: the new folder takes its name, without repeating it inside.
        let (name, tasks) = match paths.as_slice() {
            [one] if !one.is_empty() && self.tree.is_dir(one) => {
                let inside: Vec<String> = self.tree.children(one).into_iter().map(|r| r.path).collect();
                (one.rsplit('/').next().unwrap_or(one).to_string(), self.tree.plan(&inside, one))
            }
            _ => (stem(self.path.as_deref().unwrap_or("zip")), tasks),
        };
        self.extract = Some(Extract::new(self.parent_folder(), name, tasks, &self.tree));
        self.after_start();
    }

    fn after_start(&mut self) {
        self.report.clear();
        self.show_report = false;
        self.status.clear();
    }

    fn finish_extract(&mut self) {
        let Some(x) = self.extract.take() else { return };
        let mut report = self.skipped_lines();
        report.extend(x.failed.iter().map(|(n, why)| format!("{n} — {why}")));
        let left_out = self.tree.skipped.len() + x.failed.len();
        self.status = match (&x.error, &x.target) {
            (Some(e), _) => e.clone(),
            (None, Some(target)) => {
                let shown = if target.contains('/') { target.clone() } else { format!("{}/{target}", t("Dokumentumok")) };
                let mut s = if x.files_done < x.files_total && x.failed.is_empty() {
                    tf("Megszakítva: {0} fájl került ide: {1}", &[&x.files_done, &shown])
                } else {
                    tf("Kibontva ide: {0} ({1} fájl, {2})", &[&shown, &x.files_done, &format_size(x.bytes_done)])
                };
                if left_out > 0 {
                    s += &format!(" · {}", tf("{0} elem kimaradt", &[&left_out]));
                }
                s
            }
            (None, None) => String::new(),
        };
        self.report = report;
    }

    fn enter(&mut self, dir: &str) {
        self.dir = dir.to_string();
        self.selected.clear();
    }

    fn row_clicked(&mut self, additive: bool, resp: &egui::Response, row: &Row) {
        if resp.double_clicked() && row.is_dir {
            self.enter(&row.path);
        } else if resp.clicked() {
            if additive {
                if let Some(i) = self.selected.iter().position(|p| p == &row.path) {
                    self.selected.remove(i);
                } else {
                    self.selected.push(row.path.clone());
                }
            } else {
                self.selected = vec![row.path.clone()];
            }
        }
    }

    fn update_title(&mut self) {
        let title = match &self.path {
            Some(p) => format!("{} — {}", model_base(p), t("Archívumkezelő")),
            None => t("Archívumkezelő").to_string(),
        };
        if title != self.title {
            sys::set_title(&title);
            self.title = title;
        }
    }

    fn poll(&mut self) -> bool {
        let mut busy = false;
        match &mut self.loading {
            Some(Loading::Read(path, p)) => match p.poll() {
                None => busy = true,
                Some(r) => {
                    let path = path.clone();
                    self.loading = None;
                    match r {
                        Ok(bytes) => self.open_bytes(&path, bytes),
                        Err(e) => self.status = tf("Nem sikerült megnyitni: {0}", &[&e.text()]),
                    }
                }
            },
            Some(Loading::Dialog(p)) => match p.poll() {
                None => busy = true,
                Some(r) => {
                    self.loading = None;
                    if let Ok(paths) = r {
                        if let Some(p) = paths.first() {
                            self.open(&p.clone());
                        }
                    }
                }
            },
            None => {}
        }
        if let (Some(x), Some(a)) = (&mut self.extract, &self.archive) {
            x.step(a, &self.tree);
            if x.finished() {
                self.finish_extract();
            } else {
                busy = true;
            }
        }
        busy
    }

    fn toolbar(&mut self, ui: &mut egui::Ui) {
        let running = self.extract.is_some();
        ui.horizontal(|ui| {
            if ui.add_enabled(!running, egui::Button::new(t("Megnyitás…"))).clicked() {
                self.loading = Some(Loading::Dialog(files::open_dialog(&["zip"], false)));
            }
            let open = self.archive.is_some() && !running;
            if ui.add_enabled(open, egui::Button::new(t("Az összes kibontása"))).on_hover_text(t("Új mappába, a zip-fájl mellé")).clicked() {
                self.request_extract(vec![String::new()]);
            }
            let some = open && !self.selected.is_empty();
            if ui.add_enabled(some, egui::Button::new(t("A kijelöltek kibontása"))).clicked() {
                self.request_extract(self.selected.clone());
            }
            if !self.report.is_empty() {
                ui.toggle_value(&mut self.show_report, tf("Kimaradt ({0})", &[&self.report.len()]));
            }
        });
        if let Some(p) = self.path.clone() {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                if ui.add(egui::Button::new(model_base(&p)).frame(false)).clicked() {
                    self.enter("");
                }
                let mut acc = String::new();
                for part in self.dir.clone().split('/').filter(|s| !s.is_empty()) {
                    acc = join(&acc, part);
                    ui.label(RichText::new("›").color(palette::MUTED));
                    if ui.add(egui::Button::new(part).frame(false)).clicked() {
                        self.enter(&acc.clone());
                    }
                }
            });
        }
    }

    fn table(&mut self, ui: &mut egui::Ui) {
        let rows = self.tree.children(&self.dir);
        let additive = ui.input(|i| i.modifiers.command);
        TableBuilder::new(ui)
            .striped(true)
            .sense(Sense::click())
            .cell_layout(Layout::left_to_right(Align::Center))
            .column(Column::remainder().at_least(180.0).clip(true))
            .column(Column::initial(90.0))
            .column(Column::initial(90.0))
            .column(Column::initial(140.0))
            .header(26.0, |mut h| {
                for label in [t("Név"), t("Méret"), t("Tömörítve"), t("Módosítva")] {
                    h.col(|ui| {
                        ui.label(RichText::new(label).strong());
                    });
                }
            })
            .body(|body| {
                body.rows(28.0, rows.len(), |mut row| {
                    let r = &rows[row.index()];
                    row.set_selected(self.selected.contains(&r.path));
                    row.col(|ui| {
                        let (rect, _) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::hover());
                        draw_icon(ui.painter(), rect, r.is_dir);
                        ui.label(&r.name);
                    });
                    row.col(|ui| {
                        ui.label(RichText::new(format_size(r.size)).color(palette::MUTED));
                    });
                    row.col(|ui| {
                        ui.label(RichText::new(format_size(r.compressed)).color(palette::MUTED));
                    });
                    row.col(|ui| {
                        ui.label(RichText::new(format_modified(r.modified)).color(palette::MUTED));
                    });
                    let resp = row.response();
                    self.row_clicked(additive, &resp, r);
                });
            });
    }

    fn status_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if let Some(x) = &mut self.extract {
                let part = if x.bytes_total > 0 { x.bytes_done as f32 / x.bytes_total as f32 } else { 0.0 };
                ui.add(egui::ProgressBar::new(part).desired_width(220.0).text(format!("{} / {}", x.files_done, x.files_total)));
                ui.label(t("Kibontás…"));
                if ui.button(t("Mégse")).clicked() {
                    x.cancel();
                }
            } else if !self.status.is_empty() {
                ui.label(&self.status);
            } else if self.archive.is_some() {
                let (dirs, files_n, size, compressed) = self.tree.summary();
                ui.label(RichText::new(tf("{0} mappa, {1} fájl · {2} (tömörítve {3})", &[&dirs, &files_n, &format_size(size), &format_size(compressed)])).color(palette::MUTED));
            }
        });
    }

    fn dialogs(&mut self, ctx: &egui::Context) {
        if let Some(paths) = self.confirm_outside.clone() {
            let mut answer = None;
            egui::Window::new(t("Kibontás a széfen kívülre"))
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                ui.set_max_width(420.0);
                ui.label(t("Ez a zip-fájl a széfben van, de a kibontott fájlok a Dokumentumok közé kerülnek, titkosítatlanul: aki megtalálja a pendrive-ot, elolvashatja őket."));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button(t("Kibontás a Dokumentumok közé")).clicked() {
                        answer = Some(true);
                    }
                    if ui.button(t("Mégse")).clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                        answer = Some(false);
                    }
                });
            });
            if let Some(yes) = answer {
                self.confirm_outside = None;
                if yes {
                    self.start_extract(paths);
                }
            }
        }
    }
}

fn model_base(path: &str) -> String {
    path.rsplit('/').next().unwrap_or(path).to_string()
}

/// Draws a folder or file glyph into `r` (as in Files).
fn draw_icon(p: &egui::Painter, r: Rect, is_dir: bool) {
    let s = r.width().min(r.height());
    let c = r.center();
    if is_dir {
        let body = Rect::from_center_size(c + Vec2::new(0.0, s * 0.06), Vec2::new(s * 0.86, s * 0.6));
        let tab = Rect::from_min_size(body.min - Vec2::new(0.0, s * 0.12), Vec2::new(s * 0.38, s * 0.16));
        p.rect_filled(tab, s * 0.06, palette::ACCENT_DIM);
        p.rect_filled(body, s * 0.08, palette::ACCENT);
    } else {
        let page = Rect::from_center_size(c, Vec2::new(s * 0.66, s * 0.86));
        p.rect_filled(page, s * 0.07, palette::PANEL_2);
        p.rect_stroke(page, s * 0.07, Stroke::new(1.0, palette::BORDER), StrokeKind::Inside);
        let band = Rect::from_min_size(Pos2::new(page.min.x, page.max.y - s * 0.22), Vec2::new(page.width(), s * 0.22));
        p.rect_filled(band, s * 0.05, Color32::from_rgb(0xc9, 0xa2, 0x5e));
    }
}

impl EguiApp for ArchiveApp {
    fn new(_ctx: &egui::Context) -> Self {
        i18n::register(&CATALOGS);
        ArchiveApp {
            path: None,
            archive: None,
            tree: Tree::default(),
            dir: String::new(),
            selected: Vec::new(),
            loading: None,
            extract: None,
            confirm_outside: None,
            report: Vec::new(),
            show_report: false,
            status: String::new(),
            title: String::new(),
        }
    }

    fn open_file(&mut self, path: String) {
        if self.extract.is_none() {
            self.open(&path);
        }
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
        egui::Panel::top("archive-toolbar").show(ui, |ui| {
            ui.add_space(4.0);
            self.toolbar(ui);
            ui.add_space(4.0);
        });
        egui::Panel::bottom("archive-status").show(ui, |ui| {
            ui.add_space(3.0);
            self.status_bar(ui);
            ui.add_space(3.0);
        });
        if self.show_report && !self.report.is_empty() {
            egui::Panel::bottom("archive-report").resizable(true).default_size(120.0).show(ui, |ui| {
                ui.add_space(4.0);
                ui.label(RichText::new(t("Kimaradt elemek")).strong());
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    for line in &self.report {
                        ui.label(RichText::new(line).color(palette::MUTED));
                    }
                });
            });
        }
        egui::CentralPanel::default().show(ui, |ui| {
            if self.archive.is_some() {
                self.table(ui);
            } else {
                ui.centered_and_justified(|ui| {
                    ui.label(RichText::new(t("Nyiss meg egy zip-fájlt a Megnyitás… gombbal, vagy kattints rá duplán a Fájlkezelőben.")).color(palette::MUTED));
                });
            }
        });
        self.dialogs(&ctx);
    }
}

fluxos_egui::egui_app!(ArchiveApp);

#[cfg(test)]
mod tests {
    use super::*;
    use fluxos_office::zip::Writer;

    fn app() -> ArchiveApp {
        ArchiveApp::new(&egui::Context::default())
    }

    fn sample() -> Vec<u8> {
        let mut w = Writer::new();
        w.add("Könyvtár/éves jelentés.txt", "jelentés ".repeat(100).as_bytes(), true);
        w.add("Könyvtár/Képek/borító.png", b"png", false);
        w.add("olvass el.txt", b"hello", false);
        w.add("../kifelé.txt", b"x", false);
        w.finish()
    }

    fn run(a: &mut ArchiveApp) {
        for _ in 0..1000 {
            if !a.poll() {
                return;
            }
        }
        panic!("never finished");
    }

    #[test]
    fn every_text_is_translated() {
        let problems = i18n::check(std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/src")), &CATALOGS);
        assert!(problems.is_empty(), "{problems:#?}");
    }

    #[test]
    fn opens_and_extracts_all_without_overwriting() {
        sys::test_put_shared("Letöltött/csomag.zip", &sample());
        let mut a = app();
        a.open_file("Letöltött/csomag.zip".into());
        run(&mut a);
        assert_eq!(a.tree.children("").len(), 2);
        assert_eq!(a.tree.skipped.len(), 1);
        a.request_extract(vec![String::new()]);
        run(&mut a);
        assert_eq!(sys::test_get_shared("Letöltött/csomag/olvass el.txt").as_deref(), Some(&b"hello"[..]));
        assert_eq!(sys::test_get_shared("Letöltött/csomag/Könyvtár/Képek/borító.png").as_deref(), Some(&b"png"[..]));
        assert!(sys::test_get_shared("Letöltött/kifelé.txt").is_none() && sys::test_get_shared("kifelé.txt").is_none());
        assert!(a.status.contains("Letöltött/csomag") && a.status.contains("1"), "{}", a.status);
        assert_eq!(a.report.len(), 1);
        // Again: a new folder, nothing overwritten.
        sys::test_put_shared("Letöltött/csomag/olvass el.txt", b"changed");
        a.request_extract(vec![String::new()]);
        run(&mut a);
        assert_eq!(sys::test_get_shared("Letöltött/csomag (2)/olvass el.txt").as_deref(), Some(&b"hello"[..]));
        assert_eq!(sys::test_get_shared("Letöltött/csomag/olvass el.txt").as_deref(), Some(&b"changed"[..]));
    }

    #[test]
    fn selected_items_and_a_single_folder() {
        sys::test_put_shared("sel.zip", &sample());
        let mut a = app();
        a.open_file("sel.zip".into());
        run(&mut a);
        a.enter("Könyvtár");
        a.selected = vec!["Könyvtár/Képek".into()];
        a.request_extract(a.selected.clone());
        run(&mut a);
        assert_eq!(sys::test_get_shared("Képek/borító.png").as_deref(), Some(&b"png"[..]), "the folder's own name, at the documents' root");
        a.selected = vec!["Könyvtár/éves jelentés.txt".into()];
        a.request_extract(a.selected.clone());
        run(&mut a);
        assert!(sys::test_get_shared("sel/éves jelentés.txt").unwrap().starts_with("jelentés".as_bytes()));
    }

    #[test]
    fn downloads_and_vault_archives_go_to_the_documents() {
        let mut a = app();
        a.open_bytes("@downloads/x.zip", sample());
        assert_eq!(a.parent_folder(), "");
        a.open_bytes("@vault/titok.zip", sample());
        a.request_extract(vec![String::new()]);
        assert!(a.confirm_outside.is_some() && a.extract.is_none(), "asks first");
    }

    #[test]
    fn refuses_what_it_cannot_open() {
        let mut a = app();
        a.open_bytes("a.rar", b"Rar!\x1a\x07\x00 rest".to_vec());
        assert!(a.archive.is_none() && a.status.contains("RAR"));
        a.open_bytes("b.zip", b"nonsense".to_vec());
        assert_eq!(a.status, t("Ez nem zip-fájl, vagy sérült."));
        let mut bytes = sample();
        // Mark the first entry as encrypted in the central directory.
        let cd = bytes.windows(4).position(|x| x == [0x50, 0x4b, 0x01, 0x02]).unwrap();
        bytes[cd + 8] |= 1;
        a.open_bytes("c.zip", bytes);
        assert_eq!(a.status, t("Ez a zip-fájl jelszóval védett: ilyet a FluxOS nem tud kibontani."));
    }

    #[test]
    fn a_lying_entry_is_not_unpacked_beyond_its_declared_size() {
        // A 10 MB run of zeros that claims to be 100 bytes long.
        let mut w = Writer::new();
        w.add("bomba.bin", &vec![0u8; 10_000_000], true);
        let mut bytes = w.finish();
        let cd = bytes.windows(4).position(|x| x == [0x50, 0x4b, 0x01, 0x02]).unwrap();
        bytes[cd + 24..cd + 28].copy_from_slice(&100u32.to_le_bytes());
        sys::test_put_shared("bomba.zip", &bytes);
        let mut a = app();
        a.open_file("bomba.zip".into());
        run(&mut a);
        a.request_extract(vec![String::new()]);
        run(&mut a);
        assert!(sys::test_get_shared("bomba/bomba.bin").is_none());
        assert_eq!(a.report.len(), 1, "{:?}", a.report);
    }
}
