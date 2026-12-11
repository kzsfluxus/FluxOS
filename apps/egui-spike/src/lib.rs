//! egui spike: menu, text fields and a 10,000-row table on the ABI v1
//! framebuffer, plus an in-app benchmark (Mérés → Mérés futtatása).

use egui_extras::{Column, TableBuilder};
use fluxos_egui::files::{self, Pending};
use fluxos_egui::{sys, BenchKind, BenchResult, EguiApp, FrameStats, LiveResult, MODE_MESH};

const ROWS: usize = 10_000;

pub struct Book {
    pub title: String,
    pub author: String,
    pub year: u32,
    pub shelf: String,
}

/// Deterministic sample catalogue.
pub fn catalogue(n: usize) -> Vec<Book> {
    const ADJ: [&str; 8] = ["Csendes", "Hosszú", "Elveszett", "Ősi", "Különös", "Fényes", "Árnyas", "Tűzpiros"];
    const NOUN: [&str; 8] = ["kert", "folyó", "város", "tükör", "könyvtár", "ősz", "erdő", "tenger"];
    const FIRST: [&str; 6] = ["Anna", "Gábor", "Zsófia", "Bence", "Őrs", "Júlia"];
    const LAST: [&str; 6] = ["Kovács", "Szabó", "Tóth", "Nagy", "Fűzfa", "Horváth"];
    let mut s: u32 = 12345;
    let mut next = || {
        s = s.wrapping_mul(1_103_515_245).wrapping_add(12345);
        (s >> 16) as usize
    };
    (0..n)
        .map(|i| Book {
            title: format!("{} {} ({}.)", ADJ[next() % 8], NOUN[next() % 8], i % 9 + 1),
            author: format!("{} {}", LAST[next() % 6], FIRST[next() % 6]),
            year: 1900 + (next() % 126) as u32,
            shelf: format!("{}-{:03}", ['A', 'B', 'C', 'D'][next() % 4], next() % 1000),
        })
        .collect()
}

pub struct Spike {
    books: Vec<Book>,
    selected: Option<usize>,
    name: String,
    notes: String,
    zoom: f32,
    category: usize,
    bench_requested: Option<BenchKind>,
    bench: Option<Vec<BenchResult>>,
    live: Option<LiveResult>,
    live_running: bool,
    stats: FrameStats,
    avg_total: f64,
    /// ABI v2 file demo: the notes field is a document in files/.
    doc_path: Option<String>,
    file_status: String,
    picking: Option<Pending<Vec<String>>>,
    reading: Option<(String, Pending<String>)>,
    saving_as: Option<Pending<String>>,
    writing: Option<(String, Pending<()>)>,
}

impl Spike {
    fn open(&mut self, path: String) {
        self.file_status = format!("Betöltés: {path}");
        self.reading = Some((path.clone(), files::read_string(&path)));
    }

    fn save_to(&mut self, path: String) {
        self.file_status = format!("Mentés: {path}");
        self.writing = Some((path.clone(), files::write(&path, self.notes.as_bytes())));
    }

    /// Advances the file operations in flight (called every frame).
    fn poll_files(&mut self) {
        if let Some(r) = self.picking.as_mut().and_then(Pending::poll) {
            self.picking = None;
            match r {
                Ok(paths) => {
                    if let Some(p) = paths.into_iter().next() {
                        self.open(p);
                    }
                }
                Err(e) => self.file_status = format!("Megnyitás: {}", e.message()),
            }
        }
        if let Some((path, p)) = self.reading.as_mut() {
            if let Some(r) = p.poll() {
                let path = path.clone();
                self.reading = None;
                match r {
                    Ok(text) => {
                        self.notes = text;
                        self.file_status = format!("Megnyitva: {path}");
                        sys::set_title(&format!("egui próba — {path}"));
                        self.doc_path = Some(path);
                    }
                    Err(e) => self.file_status = format!("{path}: {}", e.message()),
                }
            }
        }
        if let Some(r) = self.saving_as.as_mut().and_then(Pending::poll) {
            self.saving_as = None;
            match r {
                Ok(path) => self.save_to(path),
                Err(e) => self.file_status = format!("Mentés: {}", e.message()),
            }
        }
        if let Some((path, p)) = self.writing.as_mut() {
            if let Some(r) = p.poll() {
                let path = path.clone();
                self.writing = None;
                match r {
                    Ok(()) => {
                        self.file_status = format!("Mentve: {path}");
                        sys::set_title(&format!("egui próba — {path}"));
                        self.doc_path = Some(path);
                    }
                    Err(e) => self.file_status = format!("{path}: {}", e.message()),
                }
            }
        }
    }
}

impl EguiApp for Spike {
    fn new(_ctx: &egui::Context) -> Self {
        sys::set_title("egui próba");
        Spike {
            books: catalogue(ROWS),
            selected: None,
            name: "Árvíztűrő tükörfúrógép".into(),
            notes: "Írj ide bármit: ő, ű, Ő, Ű, @, {}, [] …\nCtrl+C / Ctrl+V / Ctrl+Z is működjön.".into(),
            zoom: 1.0,
            category: 0,
            bench_requested: None,
            bench: None,
            live: None,
            live_running: false,
            stats: FrameStats::default(),
            avg_total: 0.0,
            doc_path: None,
            file_status: String::new(),
            picking: None,
            reading: None,
            saving_as: None,
            writing: None,
        }
    }

    fn take_benchmark_request(&mut self) -> Option<BenchKind> {
        self.bench_requested.take()
    }

    fn benchmark_done(&mut self, report: Vec<BenchResult>) {
        self.bench = Some(report);
    }

    fn live_benchmark_done(&mut self, result: LiveResult) {
        self.live_running = false;
        self.live = Some(result);
    }

    fn open_file(&mut self, path: String) {
        self.open(path);
    }

    fn frame_stats(&mut self, s: FrameStats) {
        self.stats = s;
        self.avg_total = self.avg_total * 0.9 + s.total() * 0.1;
    }

    fn ui(&mut self, ui: &mut egui::Ui) {
        self.poll_files();
        let ctx = ui.ctx().clone();
        ctx.set_zoom_factor(self.zoom);

        egui::Panel::top("menu").show(ui, |ui| {
            egui::MenuBar::new().ui(ui, |ui| {
                ui.menu_button("Fájl", |ui| {
                    if ui.button("Új").clicked() {
                        self.notes.clear();
                        self.doc_path = None;
                        self.file_status.clear();
                    }
                    if ui.button("Megnyitás…").clicked() {
                        self.picking = Some(files::open_dialog(&["txt", "md"], false));
                        ui.close();
                    }
                    if ui.add_enabled(self.doc_path.is_some(), egui::Button::new("Mentés")).clicked() {
                        if let Some(p) = self.doc_path.clone() {
                            self.save_to(p);
                        }
                        ui.close();
                    }
                    if ui.button("Mentés másként…").clicked() {
                        let name = self.doc_path.as_deref().and_then(|p| p.rsplit('/').next()).unwrap_or("jegyzet.txt").to_string();
                        self.saving_as = Some(files::save_dialog(&name, &["txt", "md"]));
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("Kilépés").clicked() {
                        sys::quit();
                    }
                });
                ui.menu_button("Nézet", |ui| {
                    ui.add(egui::Slider::new(&mut self.zoom, 0.75..=2.0).text("Nagyítás"));
                });
                ui.menu_button("Mérés", |ui| {
                    if ui.button("Élő mérés (ebben az ablakban)").clicked() {
                        self.bench_requested = Some(BenchKind::Live);
                        self.live_running = true;
                        ui.close();
                    }
                    if ui.button("Szoftveres mérés (háttérben, 4 méret)").clicked() {
                        self.bench_requested = Some(BenchKind::Offscreen);
                        ui.close();
                    }
                });
            });
        });

        egui::Panel::bottom("status").show(ui, |ui| {
            let s = self.stats;
            let (mode, out) = if s.mode == MODE_MESH { ("WebGL", "kódolás") } else { ("szoftveres", "raszter") };
            ui.label(format!(
                "{mode} · {}×{} px · ui {:.1} · tess {:.1} · {out} {:.1} ms · átlag {:.1} ms · {} háromszög{}",
                s.width, s.height, s.ui_ms, s.tessellate_ms, s.output_ms, self.avg_total, s.triangles,
                if self.live_running { " · MÉRÉS…" } else { "" }
            ));
            if !self.file_status.is_empty() {
                ui.label(&self.file_status);
            }
        });

        egui::Panel::left("side").resizable(true).default_size(300.0).show(ui, |ui| {
            ui.heading("Szöveg");
            ui.horizontal(|ui| {
                ui.label("Név:");
                ui.text_edit_singleline(&mut self.name);
            });
            egui::ComboBox::from_label("Kategória")
                .selected_text(["Regény", "Vers", "Szakkönyv"][self.category])
                .show_ui(ui, |ui| {
                    for (i, c) in ["Regény", "Vers", "Szakkönyv"].iter().enumerate() {
                        ui.selectable_value(&mut self.category, i, *c);
                    }
                });
            ui.add_space(6.0);
            ui.add(egui::TextEdit::multiline(&mut self.notes).desired_rows(10).desired_width(f32::INFINITY));
            ui.add_space(6.0);
            if let Some(i) = self.selected {
                let b = &self.books[i];
                ui.separator();
                ui.strong(&b.title);
                ui.label(format!("{} · {} · {}", b.author, b.year, b.shelf));
            }
        });

        egui::CentralPanel::default_margins().show(ui, |ui| {
            ui.heading(format!("Katalógus ({ROWS} tétel)"));
            let row_h = ui.text_style_height(&egui::TextStyle::Body) + 6.0;
            TableBuilder::new(ui)
                .striped(true)
                .resizable(true)
                .sense(egui::Sense::click())
                .column(Column::exact(60.0))
                .column(Column::initial(260.0).at_least(80.0))
                .column(Column::initial(160.0).at_least(60.0))
                .column(Column::initial(60.0))
                .column(Column::remainder())
                .header(row_h, |mut h| {
                    for t in ["#", "Cím", "Szerző", "Év", "Jelzet"] {
                        h.col(|ui| {
                            ui.strong(t);
                        });
                    }
                })
                .body(|body| {
                    body.rows(row_h, self.books.len(), |mut row| {
                        let i = row.index();
                        row.set_selected(self.selected == Some(i));
                        let b = &self.books[i];
                        row.col(|ui| {
                            ui.label((i + 1).to_string());
                        });
                        row.col(|ui| {
                            ui.label(&b.title);
                        });
                        row.col(|ui| {
                            ui.label(&b.author);
                        });
                        row.col(|ui| {
                            ui.label(b.year.to_string());
                        });
                        row.col(|ui| {
                            ui.label(&b.shelf);
                        });
                        if row.response().clicked() {
                            self.selected = Some(i);
                        }
                    });
                });
        });

        if let Some(report) = &self.bench {
            let mut open = true;
            egui::Window::new("Mérési eredmény").open(&mut open).show(&ctx, |ui| {
                egui::Grid::new("bench").striped(true).show(ui, |ui| {
                    for h in ["Méret", "Pixel", "Átlag", "Legrosszabb", "ui / tess / raszter"] {
                        ui.strong(h);
                    }
                    ui.end_row();
                    for r in report {
                        ui.label(&r.label);
                        ui.label(format!("{}×{}", r.avg.width, r.avg.height));
                        let ok = r.avg.total() <= 16.0;
                        ui.colored_label(
                            if ok { egui::Color32::from_rgb(90, 190, 110) } else { egui::Color32::from_rgb(230, 110, 90) },
                            format!("{:.1} ms", r.avg.total()),
                        );
                        ui.label(format!("{:.1} ms", r.worst_ms));
                        ui.label(format!("{:.1} / {:.1} / {:.1}", r.avg.ui_ms, r.avg.tessellate_ms, r.avg.output_ms));
                        ui.end_row();
                    }
                });
                ui.label("Cél: ≤ 16 ms/képkocka. Az eredmény a konzolon (F12) is megvan.");
            });
            if !open {
                self.bench = None;
            }
        }

        if let Some(r) = &self.live {
            let mut open = true;
            egui::Window::new("Élő mérés").open(&mut open).show(&ctx, |ui| {
                egui::Grid::new("live").num_columns(2).striped(true).show(ui, |ui| {
                    let mode = if r.mode == MODE_MESH { "WebGL (mesh)" } else { "szoftveres (framebuffer)" };
                    let rows = [
                        ("Mód", mode.to_string()),
                        ("Méret", format!("{}×{} px @{}×", r.width, r.height, r.scale)),
                        ("Képkockák", r.frames.to_string()),
                        ("App / képkocka", format!("{:.1} ms", r.app_ms)),
                        ("Host / képkocka", format!("{:.1} ms", r.host_ms)),
                        ("Képkocka-távolság", format!("{:.1} ms (p95: {:.1})", r.interval_ms, r.p95_interval_ms)),
                        ("Sebesség", format!("{:.0} fps", r.fps())),
                    ];
                    for (k, v) in rows {
                        ui.strong(k);
                        ui.label(v);
                        ui.end_row();
                    }
                });
                let ok = r.app_ms + r.host_ms <= 16.0;
                ui.colored_label(
                    if ok { egui::Color32::from_rgb(90, 190, 110) } else { egui::Color32::from_rgb(230, 110, 90) },
                    format!("App + host: {:.1} ms (cél: ≤ 16 ms)", r.app_ms + r.host_ms),
                );
                ui.label("Teljes képernyős ablakkal, HiDPI kijelzőn futtasd.");
            });
            if !open {
                self.live = None;
            }
        }
    }
}

fluxos_egui::egui_app!(Spike);
