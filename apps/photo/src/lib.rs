//! Fotó — simple photo editor (egui, ABI v2).
//!
//! Opens PNG/JPEG files from files/ (Képek by default, or via the open dialog
//! and "open with"), turned upright by their EXIF orientation. Filters,
//! brightness/contrast sliders with live preview, crop and resize. "Mentés"
//! writes `<name>-szerk.png` next to the original (never overwriting it),
//! "Mentés másként…" writes PNG or JPEG by the chosen extension.

pub mod image;
pub mod model;

use fluxos_egui::i18n::{self, Catalog, Lang};
use fluxos_egui::{t, tf};
use egui::{Align, Color32, Key, Layout, Pos2, Rect, RichText, Sense, Stroke, StrokeKind};
use fluxos_egui::theme::{self, palette};
use fluxos_egui::{sys, EguiApp};
use model::{join, CropRect, Library, tools};

/// Translations of this app's texts (the Hungarian text is the key).
pub const CATALOGS: [Catalog; 3] = [
    Catalog { lang: Lang::En, text: include_str!("../lang/en.txt") },
    Catalog { lang: Lang::De, text: include_str!("../lang/de.txt") },
    Catalog { lang: Lang::Fr, text: include_str!("../lang/fr.txt") },
];

pub struct PhotoApp {
    pub lib: Library,
    texture: Option<(u64, egui::TextureHandle)>,
    last_title: String,
    /// Crop mode: the rectangle selected so far (None until dragged).
    pub cropping: Option<Option<CropRect>>,
    crop_start: Option<(f32, f32)>,
    /// Size fields of the resize section, and which photo they belong to.
    size: (u32, u32),
    size_for: u64,
    keep_aspect: bool,
}

impl PhotoApp {
    fn update_title(&mut self) {
        let t = match &self.lib.photo {
            Some(p) => {
                let name = p.path.rsplit('/').next().unwrap_or(&p.path);
                tf("Fotó — {0}{1}", &[&name, &(if p.dirty { " •" } else { "" })])
            }
            None => t("Fotó").into(),
        };
        let t = if self.lib.adjust != (0, 0) && !t.ends_with('•') { format!("{t} •") } else { t };
        if t != self.last_title {
            sys::set_title(&t);
            self.last_title = t;
        }
    }

    fn shortcuts(&mut self, ctx: &egui::Context) {
        let (undo, save, open) = ctx.input_mut(|i| {
            (
                i.consume_key(egui::Modifiers::COMMAND, Key::Z),
                i.consume_key(egui::Modifiers::COMMAND, Key::S),
                i.consume_key(egui::Modifiers::COMMAND, Key::O),
            )
        });
        if undo {
            // Pending slider values go first, then the applied edits.
            if self.lib.adjust != (0, 0) {
                self.lib.cancel_adjust();
            } else {
                self.lib.undo();
            }
        }
        if save {
            self.lib.save();
        }
        if open {
            self.lib.open_dialog();
        }
    }

    fn toolbar(&mut self, ui: &mut egui::Ui) {
        let has = self.lib.photo.is_some();
        ui.horizontal_wrapped(|ui| {
            if ui.button(t("Megnyitás…")).on_hover_text("Ctrl+O").clicked() {
                self.lib.open_dialog();
            }
            ui.separator();
            for (label, tool) in tools() {
                if ui.add_enabled(has, egui::Button::new(label)).clicked() {
                    self.lib.apply(tool);
                }
            }
            let cropping = self.cropping.is_some();
            if ui.add_enabled(has, egui::Button::new(t("Vágás")).selected(cropping)).on_hover_text(t("Jelölj ki egy téglalapot a képen")).clicked() {
                self.cropping = if cropping { None } else { Some(None) };
            }
            ui.separator();
            if ui.add_enabled(self.lib.can_undo(), egui::Button::new(t("Vissza"))).on_hover_text("Ctrl+Z").clicked() {
                self.lib.undo();
            }
            let dirty = self.lib.dirty();
            let save = if dirty { theme::primary_button(t("Mentés")) } else { egui::Button::new(t("Mentés")) };
            if ui.add_enabled(dirty, save).on_hover_text(t("Ctrl+S — a szerkesztett kép -szerk.png néven az eredeti mellé kerül")).clicked() {
                self.lib.save();
            }
            if ui.add_enabled(has, egui::Button::new(t("Mentés másként…"))).on_hover_text(t("PNG vagy JPEG, a kiterjesztés szerint")).clicked() {
                self.lib.save_as_dialog();
            }
        });
    }

    /// Right panel: sliders, size, crop.
    fn adjust_panel(&mut self, ui: &mut egui::Ui) {
        let Some(photo) = self.lib.photo.as_ref() else { return };
        let (iw, ih) = (photo.img.w, photo.img.h);
        if self.size_for != photo.generation_of_image() {
            self.size = (iw, ih);
            self.size_for = photo.generation_of_image();
        }
        ui.add_space(8.0);
        ui.label(RichText::new(t("Korrekció")).size(theme::SMALL).color(palette::MUTED));
        let (mut b, mut c) = self.lib.adjust;
        ui.add(egui::Slider::new(&mut b, -100..=100).text(t("Fényerő")));
        ui.add(egui::Slider::new(&mut c, -100..=100).text(t("Kontraszt")));
        self.lib.set_adjust(b, c);
        let pending = self.lib.adjust != (0, 0);
        ui.horizontal(|ui| {
            let apply = if pending { theme::primary_button(t("Alkalmaz")) } else { egui::Button::new(t("Alkalmaz")) };
            if ui.add_enabled(pending, apply).clicked() {
                self.lib.apply_adjust();
            }
            if ui.add_enabled(pending, egui::Button::new(t("Mégse"))).clicked() {
                self.lib.cancel_adjust();
            }
        });

        ui.add_space(14.0);
        ui.label(RichText::new(t("Méret")).size(theme::SMALL).color(palette::MUTED));
        let (mut w, mut h) = self.size;
        egui::Grid::new("ph-size").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
            ui.label(t("Szélesség"));
            let rw = ui.add(egui::DragValue::new(&mut w).range(1..=20000).suffix(" px"));
            ui.end_row();
            ui.label(t("Magasság"));
            let rh = ui.add(egui::DragValue::new(&mut h).range(1..=20000).suffix(" px"));
            ui.end_row();
            if self.keep_aspect {
                if rw.changed() {
                    h = ((w as f64 * ih as f64 / iw as f64).round() as u32).max(1);
                } else if rh.changed() {
                    w = ((h as f64 * iw as f64 / ih as f64).round() as u32).max(1);
                }
            }
        });
        self.size = (w, h);
        ui.checkbox(&mut self.keep_aspect, t("Arány megtartása"));
        if ui.add_enabled((w, h) != (iw, ih), egui::Button::new(t("Átméretezés"))).clicked() {
            self.lib.resize(w, h);
        }

        if let Some(sel) = self.cropping {
            ui.add_space(14.0);
            ui.label(RichText::new(t("Vágás")).size(theme::SMALL).color(palette::MUTED));
            match sel {
                None => {
                    ui.label(RichText::new(t("Húzz egy téglalapot a képen.")).color(palette::MUTED));
                }
                Some(r) => {
                    let (_, _, cw, ch) = r.pixels(iw, ih);
                    ui.label(format!("{cw} × {ch} px"));
                }
            }
            ui.horizontal(|ui| {
                if ui.add_enabled(sel.is_some(), theme::primary_button(t("Vágás alkalmazása"))).clicked() {
                    if let Some(r) = sel {
                        self.lib.crop(r);
                    }
                    self.cropping = None;
                }
                if ui.button(t("Mégse")).clicked() {
                    self.cropping = None;
                }
            });
        }
    }

    /// The question when switching away from unsaved edits.
    fn confirm_dialog(&mut self, ctx: &egui::Context) {
        let Some(next) = self.lib.confirm.clone() else { return };
        let name = self.lib.photo.as_ref().map(|p| p.path.rsplit('/').next().unwrap_or(&p.path).to_string()).unwrap_or_default();
        let next_name = next.rsplit('/').next().unwrap_or(&next).to_string();
        egui::Window::new(t("Mentetlen változások"))
            .frame(egui::Frame::window(&ctx.global_style()).fill(palette::PANEL))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show(ctx, |ui| {
                ui.label(tf("A(z) „{0}” módosításai nincsenek mentve.", &[&name]));
                ui.label(RichText::new(tf("Mentés -szerk.png néven, mielőtt megnyílik: „{0}”?", &[&next_name])).color(palette::MUTED));
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.add(theme::primary_button(t("Mentés"))).clicked() {
                        self.lib.save_and_open();
                    }
                    if ui.button(t("Elvetés")).clicked() {
                        self.cropping = None;
                        self.lib.discard_and_open();
                    }
                    if ui.button(t("Mégse")).clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
                        self.lib.confirm = None;
                    }
                });
            });
    }

    fn sidebar(&mut self, ui: &mut egui::Ui) {
        ui.add_space(6.0);
        let folder = if self.lib.folder.is_empty() { t("Dokumentumok") } else { self.lib.folder.as_str() };
        ui.label(RichText::new(folder).size(theme::SMALL).color(palette::MUTED));
        ui.add_space(2.0);
        let current = self.lib.photo.as_ref().map(|p| p.path.clone());
        let mut open = None;
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.with_layout(Layout::top_down_justified(Align::LEFT), |ui| {
                for name in &self.lib.images {
                    let path = join(&self.lib.folder, name);
                    let selected = current.as_deref() == Some(path.as_str());
                    if ui.add(egui::Button::selectable(selected, name.as_str()).truncate()).clicked() && !selected {
                        open = Some(path);
                    }
                }
                if self.lib.images.is_empty() && !self.lib.busy() {
                    ui.label(RichText::new(t("Nincs kép ebben a mappában.")).size(theme::SMALL).color(palette::MUTED));
                }
            });
        });
        if let Some(p) = open {
            self.lib.request_open(&p);
        }
    }

    fn view(&mut self, ui: &mut egui::Ui) {
        let area = ui.available_rect_before_wrap();
        // Checkerboard shows transparency.
        let p = ui.painter_at(area);
        let s = 12.0;
        let (cols, rows) = ((area.width() / s).ceil() as i32, (area.height() / s).ceil() as i32);
        p.rect_filled(area, 0.0, egui::Color32::from_gray(0x24));
        for y in 0..rows {
            for x in (y % 2..cols).step_by(2) {
                let r = egui::Rect::from_min_size(area.min + egui::vec2(x as f32 * s, y as f32 * s), egui::vec2(s, s));
                p.rect_filled(r.intersect(area), 0.0, egui::Color32::from_gray(0x2c));
            }
        }
        let Some(photo) = &self.lib.photo else {
            let msg = if self.lib.busy() {
                t("Betöltés…")
            } else {
                t("Nyiss meg egy képet a Megnyitás… gombbal, vagy a Fájlkezelőből dupla kattintással.")
            };
            p.text(area.center(), egui::Align2::CENTER_CENTER, msg, egui::FontId::proportional(theme::BODY), palette::MUTED);
            return;
        };
        let stale = self.texture.as_ref().is_none_or(|(g, _)| *g != photo.generation);
        if stale {
            let pv = &photo.preview;
            let img = egui::ColorImage::from_rgba_unmultiplied([pv.w as usize, pv.h as usize], &pv.px);
            let tex = ui.ctx().load_texture("photo", img, egui::TextureOptions::LINEAR);
            self.texture = Some((photo.generation, tex));
        }
        let Some((_, tex)) = &self.texture else { return };
        // Fit into the view, never beyond 1:1 of the original (in screen points).
        let inner = area.shrink(12.0);
        let (pw, ph) = (photo.preview.w as f32, photo.preview.h as f32);
        let scale = (inner.width() / pw).min(inner.height() / ph).min(photo.img.w as f32 / pw);
        let rect = egui::Rect::from_center_size(inner.center(), egui::vec2(pw * scale, ph * scale));
        p.image(tex.id(), rect, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), egui::Color32::WHITE);

        let Some(sel) = self.cropping else { return };
        // Crop: drag a rectangle; positions are kept as fractions of the image.
        let resp = ui.interact(area, ui.scope_id().with("crop"), Sense::drag());
        let frac = |pos: Pos2| ((pos.x - rect.left()) / rect.width(), (pos.y - rect.top()) / rect.height());
        if resp.drag_started() {
            self.crop_start = resp.interact_pointer_pos().map(frac);
        }
        if let (Some(a), Some(pos)) = (self.crop_start, resp.interact_pointer_pos()) {
            if resp.dragged() {
                self.cropping = Some(Some(CropRect::from_corners(a, frac(pos))));
            }
        }
        if resp.drag_stopped() {
            self.crop_start = None;
        }
        ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
        if let Some(r) = self.cropping.flatten().or(sel) {
            let sel_rect = Rect::from_min_max(
                rect.lerp_inside(egui::vec2(r.x0, r.y0)),
                rect.lerp_inside(egui::vec2(r.x1, r.y1)),
            );
            let shade = Color32::from_black_alpha(140);
            for part in [
                Rect::from_min_max(rect.min, egui::pos2(rect.right(), sel_rect.top())),
                Rect::from_min_max(egui::pos2(rect.left(), sel_rect.bottom()), rect.max),
                Rect::from_min_max(egui::pos2(rect.left(), sel_rect.top()), egui::pos2(sel_rect.left(), sel_rect.bottom())),
                Rect::from_min_max(egui::pos2(sel_rect.right(), sel_rect.top()), egui::pos2(rect.right(), sel_rect.bottom())),
            ] {
                p.rect_filled(part, 0.0, shade);
            }
            p.rect_stroke(sel_rect, 0.0, Stroke::new(1.5, palette::ACCENT_LIGHT), StrokeKind::Middle);
        }
    }

    fn status_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if let Some(p) = &self.lib.photo {
                ui.label(RichText::new(&p.path).size(theme::SMALL).color(palette::MUTED));
                if self.lib.dirty() {
                    ui.label(RichText::new(t("módosítva — Ctrl+S")).size(theme::SMALL).color(palette::WARN));
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(RichText::new(&self.lib.status).size(theme::SMALL).color(palette::MUTED));
            });
        });
    }
}

impl EguiApp for PhotoApp {
    fn new(_ctx: &egui::Context) -> Self {
        i18n::register(&CATALOGS);
        PhotoApp {
            lib: Library::new(),
            texture: None,
            last_title: String::new(),
            cropping: None,
            crop_start: None,
            size: (0, 0),
            size_for: u64::MAX,
            keep_aspect: true,
        }
    }

    fn open_file(&mut self, path: String) {
        self.lib.request_open(&path);
    }

    fn ui(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        if self.lib.update() || self.lib.busy() {
            ctx.request_repaint();
        }
        self.shortcuts(&ctx);
        self.update_title();
        egui::Panel::top("ph-toolbar").show(ui, |ui| {
            ui.add_space(4.0);
            self.toolbar(ui);
            ui.add_space(4.0);
        });
        egui::Panel::bottom("ph-status").show(ui, |ui| self.status_bar(ui));
        egui::Panel::left("ph-list").resizable(true).default_size(200.0).show(ui, |ui| self.sidebar(ui));
        if self.lib.photo.is_some() {
            egui::Panel::right("ph-adjust").resizable(false).default_size(230.0).show(ui, |ui| self.adjust_panel(ui));
        } else {
            self.cropping = None;
        }
        egui::CentralPanel::default().frame(egui::Frame::new()).show(ui, |ui| self.view(ui));
        self.confirm_dialog(&ctx);
    }
}

fluxos_egui::egui_app!(PhotoApp);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_text_is_translated() {
        let problems = i18n::check(std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/src")), &CATALOGS);
        assert!(problems.is_empty(), "{problems:#?}");
    }
}
