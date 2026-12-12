//! Jegyzet — plain-text editor (egui, ABI v2).
//!
//! Notes live in files/Jegyzetek/; any .txt/.md can be opened from the open
//! dialog or with "open with" from the file manager. Each open file has its
//! own tab (with its own undo history and cursor); leaving or closing a tab
//! saves it. Undo/redo, selection and the clipboard come from egui's text editor.

pub mod model;
pub mod text;

use fluxos_egui::i18n::{self, Catalog, Lang};
use fluxos_egui::{t, tf};
use egui::text::{CCursor, CCursorRange, LayoutJob};
use egui::{Align, Key, Layout, RichText, TextStyle};
use fluxos_egui::theme::{self, palette};
use fluxos_egui::{sys, EguiApp};
use model::{Notes, FOLDER};

/// Translations of this app's texts (the Hungarian text is the key).
pub const CATALOGS: [Catalog; 3] = [
    Catalog { lang: Lang::En, text: include_str!("../lang/en.txt") },
    Catalog { lang: Lang::De, text: include_str!("../lang/de.txt") },
    Catalog { lang: Lang::Fr, text: include_str!("../lang/fr.txt") },
];

struct Find {
    query: String,
    replace: String,
    case_sensitive: bool,
    /// Char range of the current match.
    current: Option<(usize, usize)>,
    message: String,
    focus: bool,
}

pub struct Editor {
    pub notes: Notes,
    pub wrap: bool,
    find: Option<Find>,
    new_name: Option<(String, Option<&'static str>)>,
    /// Select this char range in the editor on the next frame.
    select: Option<(usize, usize)>,
    /// The tab shown last frame (to reset the search when it changes).
    shown_uid: u64,
    was_focused: bool,
    last_title: String,
}

const EDITOR_ID: &str = "jegyzet-editor";

impl Editor {
    /// One text editor id per tab: egui keeps undo history and cursor by id.
    fn editor_id(ui: &egui::Ui, uid: u64) -> egui::Id {
        ui.make_persistent_id((EDITOR_ID, uid))
    }

    fn update_title(&mut self) {
        let title = match self.notes.doc() {
            Some(d) => tf("Jegyzet — {0}{1}", &[&d.name(), &if d.dirty() { " •" } else { "" }]),
            None => t("Jegyzet").into(),
        };
        if title != self.last_title {
            sys::set_title(&title);
            self.last_title = title;
        }
    }

    fn shortcuts(&mut self, ctx: &egui::Context) {
        // Tabs use Alt: the browser keeps Ctrl+Tab, Ctrl+W and Ctrl+PageUp for itself.
        let (save, find, new, open, prev, next, close) = ctx.input_mut(|i| {
            (
                i.consume_key(egui::Modifiers::COMMAND, Key::S),
                i.consume_key(egui::Modifiers::COMMAND, Key::F),
                i.consume_key(egui::Modifiers::COMMAND, Key::N),
                i.consume_key(egui::Modifiers::COMMAND, Key::O),
                i.consume_key(egui::Modifiers::ALT, Key::PageUp),
                i.consume_key(egui::Modifiers::ALT, Key::PageDown),
                i.consume_key(egui::Modifiers::ALT, Key::W),
            )
        });
        if prev {
            self.notes.cycle(-1);
        }
        if next {
            self.notes.cycle(1);
        }
        if close && !self.notes.docs.is_empty() {
            self.notes.close(self.notes.active);
        }
        if save {
            self.notes.save();
        }
        if find {
            self.open_find();
        }
        if new {
            self.new_name = Some((String::new(), None));
        }
        if open {
            self.notes.open_dialog();
        }
        // Auto-save when the window loses focus.
        let focused = ctx.input(|i| i.focused);
        if self.was_focused && !focused {
            self.notes.save_if_dirty();
        }
        self.was_focused = focused;
    }

    pub fn open_find(&mut self) {
        match &mut self.find {
            Some(f) => f.focus = true,
            None => {
                self.find = Some(Find {
                    query: String::new(),
                    replace: String::new(),
                    case_sensitive: false,
                    current: None,
                    message: String::new(),
                    focus: true,
                })
            }
        }
    }

    fn toolbar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if ui.button(t("Új")).on_hover_text(t("Új jegyzet (Ctrl+N)")).clicked() {
                self.new_name = Some((String::new(), None));
            }
            if ui.button(t("Megnyitás…")).on_hover_text("Ctrl+O").clicked() {
                self.notes.open_dialog();
            }
            let has_doc = self.notes.doc().is_some();
            let dirty = self.notes.doc().is_some_and(|d| d.dirty());
            if ui.add_enabled(dirty, egui::Button::new(t("Mentés"))).on_hover_text("Ctrl+S").clicked() {
                self.notes.save();
            }
            if ui.add_enabled(has_doc, egui::Button::new(t("Mentés másként…"))).clicked() {
                self.notes.save_as_dialog();
            }
            ui.separator();
            if ui.add_enabled(has_doc, egui::Button::selectable(self.find.is_some(), t("Keresés"))).on_hover_text("Ctrl+F").clicked() {
                if self.find.is_some() {
                    self.find = None;
                } else {
                    self.open_find();
                }
            }
            ui.toggle_value(&mut self.wrap, t("Sortördelés"));
        });
    }

    fn find_bar(&mut self, ui: &mut egui::Ui) {
        let Some(f) = self.find.as_mut() else { return };
        let Some(doc) = self.notes.doc_mut() else { return };
        let mut close = false;
        ui.horizontal(|ui| {
            let r = ui.add(egui::TextEdit::singleline(&mut f.query).hint_text(t("Keresés")).desired_width(180.0));
            if std::mem::take(&mut f.focus) {
                r.request_focus();
            }
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            ui.add(egui::TextEdit::singleline(&mut f.replace).hint_text(t("Csere erre")).desired_width(160.0));
            ui.checkbox(&mut f.case_sensitive, "Aa").on_hover_text(t("Kis- és nagybetű megkülönböztetése"));
            let next = ui.button(t("Következő")).clicked() || enter;
            let replace_one = ui.button(t("Csere")).clicked();
            let replace_all = ui.button(t("Mind")).on_hover_text(t("Az összes előfordulás cseréje")).clicked();
            if ui.button(t("Bezár")).clicked() {
                close = true;
            }
            if !f.message.is_empty() {
                ui.label(RichText::new(&f.message).color(palette::MUTED));
            }

            if replace_one {
                if let Some((s, e)) = f.current.filter(|&(s, e)| doc.text.chars().skip(s).take(e - s).collect::<String>().to_lowercase() == f.query.to_lowercase()) {
                    doc.text = text::replace_range(&doc.text, s, e, &f.replace);
                    doc.cursor = s + f.replace.chars().count();
                    f.current = None;
                }
            }
            if next || replace_one {
                let from = f.current.map(|(_, e)| e).unwrap_or(doc.cursor);
                f.current = text::find_next(&doc.text, &f.query, from, f.case_sensitive);
                f.message = if !f.query.is_empty() && f.current.is_none() { t("Nincs találat").into() } else { String::new() };
                if let Some(m) = f.current {
                    self.select = Some(m);
                }
            }
            if replace_all {
                let (t, n) = text::replace_all(&doc.text, &f.query, &f.replace, f.case_sensitive);
                if n > 0 {
                    doc.text = t;
                }
                f.current = None;
                f.message = tf("{0} csere", &[&n]);
            }
        });
        if close {
            self.find = None;
        }
    }

    fn sidebar(&mut self, ui: &mut egui::Ui) {
        ui.add_space(6.0);
        ui.label(RichText::new(FOLDER).color(palette::MUTED).small());
        let current = self.notes.doc().map(|d| d.path.clone());
        let mut open = None;
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.with_layout(Layout::top_down_justified(Align::LEFT), |ui| {
                for e in &self.notes.notes {
                    let path = format!("{FOLDER}/{}", e.name);
                    let selected = current.as_deref() == Some(path.as_str());
                    if ui.add(egui::Button::selectable(selected, e.name.as_str()).truncate()).clicked() && !selected {
                        open = Some(path);
                    }
                }
            });
            if self.notes.notes.is_empty() && !self.notes.busy() {
                ui.label(RichText::new(t("Még nincs jegyzet.")).color(palette::MUTED));
            }
        });
        if let Some(p) = open {
            self.notes.open(&p);
        }
    }

    /// One tab per open file: click shows it, × or middle click closes it.
    fn tab_bar(&mut self, ui: &mut egui::Ui) {
        let (mut show, mut close) = (None, None);
        egui::ScrollArea::horizontal().id_salt("ed-tabs").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for (i, d) in self.notes.docs.iter().enumerate() {
                    let active = i == self.notes.active;
                    let label = if d.dirty() { format!("{} •", d.name()) } else { d.name().to_string() };
                    let fill = if active { palette::PANEL_2 } else { palette::BG };
                    egui::Frame::new().fill(fill).corner_radius(egui::CornerRadius { nw: 6, ne: 6, sw: 0, se: 0 }).inner_margin(egui::Margin::symmetric(8, 3)).show(ui, |ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        let color = if active { palette::FG } else { palette::MUTED };
                        let r = ui.add(egui::Label::new(RichText::new(label).color(color)).sense(egui::Sense::click())).on_hover_text(&d.path);
                        if r.clicked() {
                            show = Some(i);
                        }
                        if r.middle_clicked() {
                            close = Some(i);
                        }
                        if ui.add(egui::Button::new(RichText::new("×").color(palette::MUTED)).frame(false).small()).on_hover_text(t("Bezárás (Alt+W)")).clicked() {
                            close = Some(i);
                        }
                    });
                }
            });
        });
        if let Some(i) = show {
            self.notes.activate(i);
        }
        if let Some(i) = close {
            self.notes.close(i);
        }
    }

    fn editor(&mut self, ui: &mut egui::Ui) {
        let wrap = self.wrap;
        if !self.notes.docs.is_empty() {
            self.tab_bar(ui);
            ui.separator();
        }
        let uid = self.notes.doc().map_or(0, |d| d.uid);
        let id = Self::editor_id(ui, uid);
        if uid != self.shown_uid {
            self.shown_uid = uid;
            if let Some(f) = self.find.as_mut() {
                f.current = None;
                f.message.clear();
            }
        }
        let Some(doc) = self.notes.doc_mut() else {
            ui.centered_and_justified(|ui| {
                ui.label(RichText::new(t("Válassz egy jegyzetet, vagy kezdj újat (Ctrl+N).")).color(palette::MUTED));
            });
            return;
        };
        let font = TextStyle::Monospace.resolve(ui.style());
        let mut layouter = |ui: &egui::Ui, buf: &dyn egui::TextBuffer, wrap_width: f32| {
            let mut job = LayoutJob::simple(buf.as_str().to_owned(), font.clone(), palette::FG, if wrap { wrap_width } else { f32::INFINITY });
            job.wrap.max_width = if wrap { wrap_width } else { f32::INFINITY };
            ui.fonts_mut(|f| f.layout_job(job))
        };
        let scroll = if wrap { egui::ScrollArea::vertical() } else { egui::ScrollArea::both() };
        scroll.auto_shrink([false, false]).show(ui, |ui| {
            let out = egui::TextEdit::multiline(&mut doc.text)
                .id(id)
                .code_editor()
                .lock_focus(true)
                .desired_width(f32::INFINITY)
                .desired_rows(30)
                .frame(egui::Frame::NONE)
                .layouter(&mut layouter)
                .show(ui);
            if let Some(r) = out.cursor_range {
                doc.cursor = r.primary.index.into();
            }
            if let Some((s, e)) = self.select.take() {
                let mut state = out.state;
                state.cursor.set_char_range(Some(CCursorRange::two(CCursor::new(s), CCursor::new(e))));
                state.store(ui.ctx(), id);
                out.response.request_focus();
                doc.cursor = e;
            }
        });
    }

    fn status_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            match self.notes.doc() {
                Some(d) => {
                    let (line, col) = text::line_col(&d.text, d.cursor);
                    ui.label(RichText::new(&d.path).color(palette::MUTED));
                    if d.dirty() {
                        ui.label(RichText::new(t("módosítva")).color(palette::WARN));
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(RichText::new(tf("Sor {0}, Oszlop {1}", &[&line, &col])).color(palette::MUTED));
                        if !self.notes.status.is_empty() {
                            ui.label(RichText::new(&self.notes.status).color(palette::MUTED));
                        }
                    });
                }
                None => {
                    ui.label(RichText::new(&self.notes.status).color(palette::MUTED));
                }
            }
            if self.notes.busy() {
                ui.spinner();
            }
        });
    }

    fn new_note_dialog(&mut self, ctx: &egui::Context) {
        let Some((name, err)) = self.new_name.as_mut() else { return };
        let (mut submit, mut close) = (false, false);
        egui::Window::new(t("Új jegyzet"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show(ctx, |ui| {
                let r = ui.add(egui::TextEdit::singleline(name).hint_text(t("Név")).desired_width(260.0));
                if !r.has_focus() && err.is_none() && name.is_empty() {
                    r.request_focus();
                }
                if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                    submit = true;
                }
                if let Some(e) = err {
                    ui.label(RichText::new(*e).color(palette::DANGER));
                }
                ui.horizontal(|ui| {
                    if ui.add(theme::primary_button(t("Létrehozás"))).clicked() {
                        submit = true;
                    }
                    if ui.button(t("Mégse")).clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
                        close = true;
                    }
                });
            });
        if submit {
            let n = name.clone();
            match self.notes.new_note(&n) {
                Ok(()) => close = true,
                Err(e) => *err = Some(e),
            }
        }
        if close {
            self.new_name = None;
        }
    }
}

impl EguiApp for Editor {
    fn new(_ctx: &egui::Context) -> Self {
        i18n::register(&CATALOGS);
        Editor {
            notes: Notes::new(),
            wrap: true,
            find: None,
            new_name: None,
            select: None,
            shown_uid: 0,
            was_focused: true,
            last_title: String::new(),
        }
    }

    fn open_file(&mut self, path: String) {
        self.notes.open(&path);
    }

    fn ui(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        if self.notes.update() || self.notes.busy() {
            ctx.request_repaint();
        }
        self.shortcuts(&ctx);
        self.update_title();

        egui::Panel::top("ed-toolbar").show(ui, |ui| {
            ui.add_space(4.0);
            self.toolbar(ui);
            ui.add_space(4.0);
        });
        if self.find.is_some() && self.notes.doc().is_some() {
            egui::Panel::top("ed-find").show(ui, |ui| {
                ui.add_space(2.0);
                self.find_bar(ui);
                ui.add_space(2.0);
            });
        }
        egui::Panel::bottom("ed-status").show(ui, |ui| self.status_bar(ui));
        egui::Panel::left("ed-notes").resizable(true).default_size(190.0).show(ui, |ui| self.sidebar(ui));
        egui::CentralPanel::default_margins().show(ui, |ui| self.editor(ui));
        self.new_note_dialog(&ctx);
    }
}

fluxos_egui::egui_app!(Editor);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_text_is_translated() {
        let problems = i18n::check(std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/src")), &CATALOGS);
        assert!(problems.is_empty(), "{problems:#?}");
    }
}
