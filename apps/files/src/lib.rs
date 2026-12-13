//! Fájlkezelő — browses the drive's shared documents (files/).
//!
//! Needs `files:manage`. Copy/cut/paste, rename, new folder, trash with
//! restore, emptying the trash (the host confirms), "open with", and a
//! preview pane for text and images.

pub mod image;
pub mod model;

use fluxos_egui::i18n::{self, Catalog, Lang};
use fluxos_egui::{t, tf};
use egui::{Align, Color32, Event, Key, Layout, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Vec2};
use egui_extras::{Column, TableBuilder};
use fluxos_egui::files::Entry;
use fluxos_egui::theme::{self, palette};
use fluxos_egui::{sys, time, EguiApp};
use model::{base_name, extension, join, trash_display_name, Model, Place, PreviewData, SortKey, TRASH};

/// Translations of this app's texts (the Hungarian text is the key).
pub const CATALOGS: [Catalog; 3] = [
    Catalog { lang: Lang::En, text: include_str!("../lang/en.txt") },
    Catalog { lang: Lang::De, text: include_str!("../lang/de.txt") },
    Catalog { lang: Lang::Fr, text: include_str!("../lang/fr.txt") },
];

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum View {
    List,
    Icons,
}

/// A small modal asking for a name (new folder / rename).
struct NameDialog {
    title: &'static str,
    /// The entry being renamed; None for a new folder.
    renaming: Option<String>,
    text: String,
    error: Option<&'static str>,
    focus: bool,
}

pub struct FileManager {
    pub model: Model,
    pub view: View,
    dialog: Option<NameDialog>,
    texture: Option<(u64, egui::TextureHandle)>,
    last_title: String,
    /// The words typed into the search field (handed to the Search app).
    pub search: String,
}

pub fn format_size(n: u64) -> String {
    let f = |v: f64| fluxos_egui::locale::fixed(i18n::lang(), v, 1);
    match n {
        0..=1023 => format!("{n} B"),
        1024..=1_048_575 => format!("{} KB", f(n as f64 / 1024.0)),
        _ => format!("{} MB", f(n as f64 / 1_048_576.0)),
    }
}

pub fn format_time(ms: f64) -> String {
    if ms <= 0.0 {
        return String::new();
    }
    let t = time::from_unix_ms(ms + sys::tz_offset_min() as f64 * 60_000.0);
    format!("{} {:02}:{:02}", fluxos_egui::locale::date_compact(i18n::lang(), t.date), t.hour, t.minute)
}

/// Draws a folder or file glyph into `r`.
fn draw_icon(p: &egui::Painter, r: Rect, is_dir: bool, ext: &str) {
    let s = r.width().min(r.height());
    let c = r.center();
    if is_dir {
        let body = Rect::from_center_size(c + Vec2::new(0.0, s * 0.06), Vec2::new(s * 0.86, s * 0.6));
        let tab = Rect::from_min_size(body.min - Vec2::new(0.0, s * 0.12), Vec2::new(s * 0.38, s * 0.16));
        p.rect_filled(tab, s * 0.06, palette::ACCENT_DIM);
        p.rect_filled(body, s * 0.08, palette::ACCENT);
    } else {
        let page = Rect::from_center_size(c, Vec2::new(s * 0.66, s * 0.86));
        let accent = match ext {
            "png" | "jpg" | "jpeg" | "gif" | "svg" => Color32::from_rgb(0x7c, 0xc4, 0x8f),
            "odt" | "docx" | "doc" | "txt" | "md" => palette::ACCENT_LIGHT,
            "ods" | "xlsx" | "csv" => Color32::from_rgb(0xe0, 0xc0, 0x6a),
            _ => palette::MUTED,
        };
        p.rect_filled(page, s * 0.07, palette::PANEL_2);
        p.rect_stroke(page, s * 0.07, Stroke::new(1.0, palette::BORDER), StrokeKind::Inside);
        let band = Rect::from_min_size(Pos2::new(page.min.x, page.max.y - s * 0.22), Vec2::new(page.width(), s * 0.22));
        p.rect_filled(band, s * 0.05, accent);
    }
}

impl FileManager {
    fn display_name<'a>(&self, e: &'a Entry) -> &'a str {
        if self.model.place == Place::Trash {
            trash_display_name(&e.name)
        } else {
            &e.name
        }
    }

    fn update_title(&mut self) {
        let where_ = match self.model.place {
            Place::Trash => t("Lomtár").to_string(),
            Place::Documents if self.model.dir.is_empty() => t("Dokumentumok").to_string(),
            Place::Documents => base_name(&self.model.dir).to_string(),
            Place::Downloads if self.model.dir == fluxos_egui::files::DOWNLOADS => t("Letöltések").to_string(),
            Place::Downloads => base_name(&self.model.dir).to_string(),
        };
        let t = tf("Fájlkezelő — {0}", &[&where_]);
        if t != self.last_title {
            sys::set_title(&t);
            self.last_title = t;
        }
    }

    fn start_rename(&mut self) {
        if let Some(name) = self.model.selected.iter().next().cloned().filter(|_| self.model.selected.len() == 1) {
            self.dialog = Some(NameDialog { title: t("Átnevezés"), text: name.clone(), renaming: Some(name), error: None, focus: true });
        }
    }

    fn start_mkdir(&mut self) {
        let taken = self.model.entries.iter().map(|e| e.name.clone()).collect();
        let text = model::unique_name(t("Új mappa"), &taken);
        self.dialog = Some(NameDialog { title: t("Új mappa"), text, renaming: None, error: None, focus: true });
    }

    /// Keyboard shortcuts that work when no text field has focus.
    fn shortcuts(&mut self, ctx: &egui::Context) {
        if self.dialog.is_some() || ctx.memory(|m| m.focused().is_some()) {
            return;
        }
        let events = ctx.input(|i| i.events.clone());
        for e in events {
            match e {
                // Ctrl+C / Ctrl+X arrive as Copy/Cut; Ctrl+V as Paste(text from the system clipboard).
                Event::Copy => self.copy(ctx, false),
                Event::Cut => self.copy(ctx, true),
                Event::Paste(_) => self.model.paste(),
                Event::Key { key, pressed: true, modifiers, .. } => match key {
                    Key::Delete => self.model.trash_selection(),
                    Key::Enter => {
                        if let Some(n) = self.model.selected.iter().next().cloned().filter(|_| self.model.selected.len() == 1) {
                            self.model.activate(&n);
                        }
                    }
                    Key::Backspace => self.model.up(),
                    Key::A if modifiers.command => self.model.select_all(),
                    Key::Escape => {
                        self.model.selected.clear();
                        self.model.preview = None;
                    }
                    _ => {}
                },
                _ => {}
            }
        }
    }

    /// Internal clipboard; the paths also go to the system clipboard, which
    /// makes the browser deliver Ctrl+V back to us as a paste event.
    fn copy(&mut self, ctx: &egui::Context, cut: bool) {
        self.model.copy_selection(cut);
        if let Some(c) = &self.model.clipboard {
            ctx.copy_text(c.paths.join("\n"));
        }
    }

    /// Hands the search words to the Search app (which starts, or comes forward).
    pub fn open_search(&mut self) {
        let q = self.search.trim().to_string();
        if !q.is_empty() && fluxos_egui::sys::app_launch("search", &q) == 0 {
            self.search.clear();
        }
    }

    fn toolbar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if ui.add_enabled(self.model.can_go_back(), egui::Button::new("◀")).on_hover_text(t("Vissza")).clicked() {
                self.model.go_back();
            }
            let can_up = !self.model.dir.is_empty() && self.model.dir != TRASH && self.model.dir != fluxos_egui::files::DOWNLOADS;
            if ui.add_enabled(can_up, egui::Button::new("↑")).on_hover_text(t("Fel (Backspace)")).clicked() {
                self.model.up();
            }
            ui.add_space(6.0);
            let crumbs = self.model.crumbs();
            let n = crumbs.len();
            for (i, (label, path)) in crumbs.into_iter().enumerate() {
                if i > 0 {
                    ui.label(RichText::new("›").color(palette::MUTED));
                }
                let current = i + 1 == n;
                let text = if current { RichText::new(label).strong() } else { RichText::new(label).color(palette::ACCENT_LIGHT) };
                if ui.add(egui::Button::new(text).frame(false)).clicked() && !current {
                    self.model.navigate(&path);
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.selectable_value(&mut self.view, View::Icons, t("Ikonok"));
                ui.selectable_value(&mut self.view, View::List, t("Lista"));
                ui.add_space(8.0);
                // Opens the Search app with the words (Enter).
                let edit = ui.add(egui::TextEdit::singleline(&mut self.search).hint_text(t("Keresés…")).desired_width(150.0))
                    .on_hover_text(t("Keresés az összes dokumentumban, a szövegükben is (Enter)"));
                if edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    self.open_search();
                }
            });
        });
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            let sel = self.model.selected.len();
            if self.model.place == Place::Downloads {
                if self.model.downloads_missing {
                    if ui.button(t("Csatolás…")).clicked() {
                        self.model.attach_downloads();
                    }
                    return;
                }
                if ui.add_enabled(sel > 0, egui::Button::new(t("Másolás"))).on_hover_text(t("Ctrl+C, aztán a Dokumentumok egy mappájában Ctrl+V")).clicked() {
                    self.copy(ui.ctx(), false);
                }
                ui.separator();
                ui.label(RichText::new(t("csak olvasható")).color(palette::MUTED));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button(t("Leválasztás")).on_hover_text(t("A FluxOS elfelejti a mappát; a mappában semmi sem változik")).clicked() {
                        self.model.detach_downloads();
                    }
                });
                return;
            }
            if self.model.place == Place::Trash {
                if ui.add_enabled(sel > 0, egui::Button::new(t("Visszaállítás"))).clicked() {
                    self.model.restore_selection();
                }
                if ui.add_enabled(!self.model.entries.is_empty(), egui::Button::new(t("Lomtár ürítése…"))).clicked() {
                    self.model.empty_trash();
                }
                return;
            }
            if ui.button(t("Új mappa")).clicked() {
                self.start_mkdir();
            }
            if ui.add_enabled(sel == 1, egui::Button::new(t("Átnevezés"))).clicked() {
                self.start_rename();
            }
            ui.separator();
            if ui.add_enabled(sel > 0, egui::Button::new(t("Másolás"))).on_hover_text("Ctrl+C").clicked() {
                self.copy(ui.ctx(), false);
            }
            if ui.add_enabled(sel > 0, egui::Button::new(t("Kivágás"))).on_hover_text("Ctrl+X").clicked() {
                self.copy(ui.ctx(), true);
            }
            if ui.add_enabled(self.model.clipboard.is_some(), egui::Button::new(t("Beillesztés"))).on_hover_text("Ctrl+V").clicked() {
                self.model.paste();
            }
            ui.separator();
            if ui.add_enabled(sel > 0, egui::Button::new(t("Letöltés a gépre"))).on_hover_text(t("A böngésző letöltéseként; mappák és több elem zip-ben")).clicked() {
                self.model.export_selection();
            }
            ui.separator();
            if ui.add_enabled(sel > 0, egui::Button::new(t("Lomtárba"))).on_hover_text("Delete").clicked() {
                self.model.trash_selection();
            }
        });
    }

    fn places(&mut self, ui: &mut egui::Ui) {
        ui.add_space(6.0);
        ui.label(RichText::new(t("Helyek")).color(palette::MUTED).small());
        let docs = self.model.place == Place::Documents;
        ui.with_layout(Layout::top_down_justified(Align::LEFT), |ui| {
            if ui.add(egui::Button::selectable(docs, t("Dokumentumok"))).clicked() {
                self.model.open_place(Place::Documents);
            }
            if ui.add(egui::Button::selectable(self.model.place == Place::Trash, t("Lomtár"))).clicked() {
                self.model.open_place(Place::Trash);
            }
            ui.add_space(6.0);
            ui.label(RichText::new(t("A gépen")).color(palette::MUTED).small());
            if ui.add(egui::Button::selectable(self.model.place == Place::Downloads, t("Letöltések"))).on_hover_text(t("A gép Letöltések mappája, csak olvasható")).clicked() {
                self.model.open_place(Place::Downloads);
            }
        });
    }

    /// Click selects (Ctrl adds), right click selects for the menu, double click opens.
    fn entry_clicked(&mut self, additive: bool, resp: &egui::Response, name: &str) {
        if resp.clicked() {
            self.model.click(name, additive);
        }
        if resp.secondary_clicked() && !self.model.selected.contains(name) {
            self.model.click(name, false);
        }
        if resp.double_clicked() {
            self.model.activate(name);
        }
    }

    fn context_menu(&mut self, resp: &egui::Response) {
        resp.context_menu(|ui| {
            if self.model.place == Place::Trash {
                if ui.button(t("Visszaállítás")).clicked() {
                    self.model.restore_selection();
                    ui.close();
                }
                return;
            }
            if self.model.place == Place::Downloads {
                if ui.button(t("Megnyitás")).clicked() {
                    if let Some(n) = self.model.selected.iter().next().cloned() {
                        self.model.activate(&n);
                    }
                    ui.close();
                }
                if ui.button(t("Másolás")).clicked() {
                    self.copy(ui.ctx(), false);
                    ui.close();
                }
                return;
            }
            if ui.button(t("Megnyitás")).clicked() {
                if let Some(n) = self.model.selected.iter().next().cloned() {
                    self.model.activate(&n);
                }
                ui.close();
            }
            if ui.add_enabled(self.model.selected.len() == 1, egui::Button::new(t("Átnevezés"))).clicked() {
                self.start_rename();
                ui.close();
            }
            if ui.button(t("Másolás")).clicked() {
                self.copy(ui.ctx(), false);
                ui.close();
            }
            if ui.button(t("Kivágás")).clicked() {
                self.copy(ui.ctx(), true);
                ui.close();
            }
            if ui.button(t("Letöltés a gépre")).clicked() {
                self.model.export_selection();
                ui.close();
            }
            ui.separator();
            if ui.button(t("Lomtárba")).clicked() {
                self.model.trash_selection();
                ui.close();
            }
        });
    }

    fn list_view(&mut self, ui: &mut egui::Ui) {
        let row_h = 30.0;
        let arrow = |k: SortKey, s: (SortKey, bool)| if s.0 == k { if s.1 { " ▲" } else { " ▼" } } else { "" };
        let sort = self.model.sort;
        let entries = self.model.entries.clone();
        let additive = ui.input(|i| i.modifiers.command);
        let mut clicked_sort = None;
        TableBuilder::new(ui)
            .striped(true)
            .sense(Sense::click())
            .cell_layout(Layout::left_to_right(Align::Center))
            .column(Column::remainder().at_least(160.0).clip(true))
            .column(Column::initial(90.0))
            .column(Column::initial(150.0))
            .header(26.0, |mut h| {
                for (label, key) in [(t("Név"), SortKey::Name), (t("Méret"), SortKey::Size), (t("Módosítva"), SortKey::Modified)] {
                    h.col(|ui| {
                        if ui.add(egui::Button::new(RichText::new(format!("{label}{}", arrow(key, sort))).strong()).frame(false)).clicked() {
                            clicked_sort = Some(key);
                        }
                    });
                }
            })
            .body(|body| {
                body.rows(row_h, entries.len(), |mut row| {
                    let e = &entries[row.index()];
                    row.set_selected(self.model.selected.contains(&e.name));
                    row.col(|ui| {
                        let (r, _) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::hover());
                        draw_icon(ui.painter(), r, e.is_dir, &extension(&e.name));
                        ui.label(self.display_name(e));
                    });
                    row.col(|ui| {
                        if !e.is_dir {
                            ui.label(RichText::new(format_size(e.size)).color(palette::MUTED));
                        }
                    });
                    row.col(|ui| {
                        ui.label(RichText::new(format_time(e.modified_ms)).color(palette::MUTED));
                    });
                    let resp = row.response();
                    self.entry_clicked(additive, &resp, &e.name);
                    self.context_menu(&resp);
                });
            });
        if let Some(k) = clicked_sort {
            self.model.set_sort(k);
        }
    }

    fn icon_view(&mut self, ui: &mut egui::Ui) {
        let tile = Vec2::new(104.0, 96.0);
        let entries = self.model.entries.clone();
        let additive = ui.input(|i| i.modifiers.command);
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::splat(6.0);
                for e in &entries {
                    let (r, resp) = ui.allocate_exact_size(tile, Sense::click());
                    let selected = self.model.selected.contains(&e.name);
                    let p = ui.painter();
                    if selected {
                        p.rect_filled(r, 8.0, palette::ACCENT_DIM);
                    } else if resp.hovered() {
                        p.rect_filled(r, 8.0, palette::PANEL);
                    }
                    let icon = Rect::from_center_size(Pos2::new(r.center().x, r.min.y + 30.0), Vec2::splat(44.0));
                    draw_icon(p, icon, e.is_dir, &extension(&e.name));
                    let name = self.display_name(e);
                    let font = egui::FontId::proportional(theme::SMALL);
                    let galley = ui.painter().layout(name.to_string(), font, palette::FG, tile.x - 10.0);
                    let text_pos = Pos2::new(r.center().x - galley.size().x / 2.0, r.min.y + 58.0);
                    ui.painter().with_clip_rect(r.shrink(2.0)).galley(text_pos, galley, palette::FG);
                    let resp = resp.on_hover_text(name);
                    self.entry_clicked(additive, &resp, &e.name);
                    self.context_menu(&resp);
                }
            });
        });
    }

    fn preview_pane(&mut self, ui: &mut egui::Ui) {
        let Some(e) = self.model.single_selected_file().cloned() else { return };
        let path = join(&self.model.dir, &e.name);
        ui.add_space(6.0);
        ui.label(RichText::new(self.display_name(&e).to_string()).heading());
        let when = format_time(e.modified_ms);
        let info = if when.is_empty() { format_size(e.size) } else { format!("{} · {when}", format_size(e.size)) };
        ui.label(RichText::new(info).color(palette::MUTED));
        if self.model.place != Place::Trash {
            ui.horizontal(|ui| {
                if ui.button(t("Megnyitás")).clicked() {
                    self.model.activate(&e.name);
                }
                if Model::browser_kind(&e.name).is_some() && ui.button(t("Megnyitás a böngészőben")).on_hover_text(t("Új böngészőlapon; onnan nyomtatható is")).clicked() {
                    self.model.open_in_browser(&e.name);
                }
            });
        }
        ui.separator();
        let Some(prev) = self.model.preview.as_ref().filter(|p| p.path == path) else { return };
        match &prev.data {
            PreviewData::Loading => {
                ui.spinner();
            }
            PreviewData::Text(t) => {
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    ui.add(egui::Label::new(RichText::new(t).monospace()).wrap());
                });
            }
            PreviewData::Image { width, height, rgba } => {
                let stale = self.texture.as_ref().is_none_or(|(g, _)| *g != prev.generation);
                if stale {
                    let img = egui::ColorImage::from_rgba_unmultiplied([*width, *height], rgba);
                    let tex = ui.ctx().load_texture("preview", img, egui::TextureOptions::LINEAR);
                    self.texture = Some((prev.generation, tex));
                }
                if let Some((_, tex)) = &self.texture {
                    let max = ui.available_size();
                    let size = tex.resolution_vec2();
                    let scale = (max.x / size.x).min(max.y / size.y).min(1.0);
                    ui.add(egui::Image::new(tex).fit_to_exact_size(size * scale));
                    ui.label(RichText::new(format!("{width} × {height} px")).color(palette::MUTED).small());
                }
            }
            PreviewData::TooLarge => {
                ui.label(RichText::new(t("Túl nagy az előnézethez.")).color(palette::MUTED));
            }
            PreviewData::Unsupported => {
                ui.label(RichText::new(t("Ehhez a fájltípushoz nincs előnézet.")).color(palette::MUTED));
            }
            PreviewData::Failed(err) => {
                ui.label(RichText::new(tf("Nem olvasható: {0}", &[&err])).color(palette::DANGER));
            }
        }
    }

    fn name_dialog(&mut self, ctx: &egui::Context) {
        let Some(d) = self.dialog.as_mut() else { return };
        let mut close = false;
        let mut submit = false;
        egui::Window::new(d.title)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                let r = ui.add(egui::TextEdit::singleline(&mut d.text).desired_width(280.0));
                if std::mem::take(&mut d.focus) {
                    r.request_focus();
                }
                if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                    submit = true;
                }
                if let Some(err) = d.error {
                    ui.label(RichText::new(err).color(palette::DANGER));
                }
                ui.horizontal(|ui| {
                    if ui.add(theme::primary_button("OK")).clicked() {
                        submit = true;
                    }
                    if ui.button(t("Mégse")).clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
                        close = true;
                    }
                });
            });
        if submit {
            let result = match &d.renaming {
                Some(old) => self.model.rename(&old.clone(), &d.text.clone()),
                None => self.model.mkdir(&d.text.clone()),
            };
            match result {
                Ok(()) => close = true,
                Err(e) => {
                    if let Some(d) = self.dialog.as_mut() {
                        d.error = Some(e);
                        d.focus = true;
                    }
                }
            }
        }
        if close {
            self.dialog = None;
        }
    }
}

impl EguiApp for FileManager {
    fn new(_ctx: &egui::Context) -> Self {
        i18n::register(&CATALOGS);
        FileManager { model: Model::new(), view: View::List, dialog: None, texture: None, last_title: String::new(), search: String::new() }
    }

    fn ui(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        if self.model.update() || self.model.busy {
            ctx.request_repaint();
        }
        self.shortcuts(&ctx);
        self.update_title();

        egui::Panel::top("fm-toolbar").show(ui, |ui| {
            ui.add_space(4.0);
            self.toolbar(ui);
            ui.add_space(4.0);
        });
        egui::Panel::bottom("fm-status").show(ui, |ui| {
            ui.horizontal(|ui| {
                let n = self.model.entries.len();
                let sel = self.model.selected.len();
                let count = if sel > 0 { tf("{0} elem, {1} kijelölve", &[&n, &sel]) } else { tf("{0} elem", &[&n]) };
                ui.label(RichText::new(count).color(palette::MUTED));
                if self.model.busy {
                    ui.spinner();
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(RichText::new(&self.model.status).color(palette::MUTED));
                });
            });
        });
        egui::Panel::left("fm-places").resizable(false).exact_size(150.0).show(ui, |ui| self.places(ui));
        if self.model.single_selected_file().is_some() {
            egui::Panel::right("fm-preview").resizable(true).default_size(280.0).show(ui, |ui| self.preview_pane(ui));
        }
        egui::CentralPanel::default_margins().show(ui, |ui| {
            if self.model.place == Place::Downloads && self.model.downloads_missing {
                ui.vertical_centered(|ui| {
                    ui.add_space(ui.available_height() / 3.0);
                    ui.label(RichText::new(t("A gép Letöltések mappája nincs csatolva.")).strong());
                    ui.add_space(4.0);
                    ui.label(RichText::new(t("Csatold, és az internetről letöltött fájlokat itt is látod. A FluxOS csak olvassa a mappát: innen megnyithatod a fájlokat, vagy átmásolhatod őket a Dokumentumok közé.")).color(palette::MUTED));
                    ui.add_space(10.0);
                    if ui.add(theme::primary_button(t("Csatolás…"))).clicked() {
                        self.model.attach_downloads();
                    }
                });
            } else if self.model.entries.is_empty() && !self.model.busy {
                ui.centered_and_justified(|ui| {
                    let msg = match self.model.place {
                        Place::Trash => t("A lomtár üres."),
                        Place::Downloads => t("Ez a mappa üres."),
                        Place::Documents => t("Ez a mappa üres. Húzz ide fájlokat a gépről."),
                    };
                    ui.label(RichText::new(msg).color(palette::MUTED));
                });
            } else {
                match self.view {
                    View::List => self.list_view(ui),
                    View::Icons => self.icon_view(ui),
                }
            }
        });
        self.name_dialog(&ctx);
    }
}

fluxos_egui::egui_app!(FileManager);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_follow_the_language() {
        assert_eq!(format_size(1536), "1,5 KB");
        i18n::set_lang(Lang::En);
        assert_eq!(format_size(1536), "1.5 KB");
        i18n::set_lang(Lang::Hu);
    }

    #[test]
    fn download_and_open_in_browser_go_to_the_host() {
        fluxos_egui::sys::test_put_shared("Dokumentumok/levél.pdf", b"%PDF-1.7");
        let mut m = Model::new();
        m.navigate("Dokumentumok");
        for _ in 0..5 {
            m.update();
        }
        m.click("levél.pdf", false);
        m.export_selection();
        assert_eq!(fluxos_egui::sys::test_exported(), ["Dokumentumok/levél.pdf"]);
        m.open_in_browser("levél.pdf");
        for _ in 0..5 {
            m.update();
        }
        assert_eq!(fluxos_egui::sys::test_shown(), [("application/pdf".to_string(), false, 8)]);
        assert_eq!(Model::browser_kind("kép.JPG"), Some(fluxos_egui::files::Shown::Jpeg));
        assert_eq!(Model::browser_kind("táblázat.xlsx"), None);
    }

    #[test]
    fn downloads_place_attaches_and_copies_out() {
        use fluxos_egui::sys;
        let run = |m: &mut Model| {
            for _ in 0..6 {
                m.update();
            }
        };
        sys::test_put_shared("@downloads/tanterv.pdf", b"%PDF-1.7");
        sys::test_downloads_attached(false);
        let mut m = Model::new();
        m.open_place(Place::Downloads);
        run(&mut m);
        assert!(m.downloads_missing, "nothing attached: the place offers to attach");
        assert_eq!(m.crumbs()[0].1, "@downloads");
        sys::test_downloads_answer(0);
        m.attach_downloads();
        run(&mut m);
        assert!(!m.downloads_missing);
        assert_eq!(m.entries.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), ["tanterv.pdf"]);
        assert!(m.mkdir("új").is_err(), "read-only");
        m.click("tanterv.pdf", false);
        m.copy_selection(true);
        assert!(m.clipboard.is_none(), "nothing can be cut out of it");
        m.copy_selection(false);
        m.open_place(Place::Documents);
        run(&mut m);
        m.paste();
        run(&mut m);
        assert_eq!(sys::test_get_shared("tanterv.pdf").as_deref(), Some(&b"%PDF-1.7"[..]), "copied into Documents");
        assert!(sys::test_get_shared("@downloads/tanterv.pdf").is_some(), "the original stays");
        m.open_place(Place::Downloads);
        run(&mut m);
        m.detach_downloads();
        run(&mut m);
        assert!(m.downloads_missing);
    }

    #[test]
    fn the_search_field_opens_the_search_app() {
        let ctx = egui::Context::default();
        let mut f = FileManager::new(&ctx);
        fluxos_egui::sys::test_take_launched();
        f.search = "  könyv  ".into();
        f.open_search();
        assert_eq!(fluxos_egui::sys::test_take_launched(), vec![("search".to_string(), "könyv".to_string())]);
        assert!(f.search.is_empty());
        f.open_search();
        assert!(fluxos_egui::sys::test_take_launched().is_empty(), "nothing to search for");
    }

    #[test]
    fn every_text_is_translated() {
        let problems = i18n::check(std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/src")), &CATALOGS);
        assert!(problems.is_empty(), "{problems:#?}");
    }
}
