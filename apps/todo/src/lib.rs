//! Teendők — to-do lists (egui, ABI v2, Z3a).
//!
//! Lists with items (title, note, deadline with an optional time, importance,
//! reminder). Views across the lists: due today or earlier, the coming days, done.
//! Everything is kept in the app's data folder (so it is in backups, and Search
//! does not see it). Reminders are handed to the host as alarms, so they come
//! even when the app is closed. A list can be saved among the documents as .md or .txt.

pub mod model;

use egui::{Align, Key, Layout, RichText, ScrollArea, Sense, TextEdit};
use fluxos_egui::files::{self, Pending};
use fluxos_egui::i18n::{self, Catalog, Lang};
use fluxos_egui::theme::{self, palette};
use fluxos_egui::time::{self, Date};
use fluxos_egui::{alarms, data, locale, sys, t, tf, EguiApp};
use model::{parse_time, time_text, Item, Store, View};

pub const CATALOGS: [Catalog; 3] = [
    Catalog { lang: Lang::En, text: include_str!("../lang/en.txt") },
    Catalog { lang: Lang::De, text: include_str!("../lang/de.txt") },
    Catalog { lang: Lang::Fr, text: include_str!("../lang/fr.txt") },
];

const STORE_FILE: &str = "todo.tsv";
/// The reminder choices: minutes before the deadline.
pub const REMIND_CHOICES: [Option<u32>; 5] = [None, Some(0), Some(15), Some(60), Some(1440)];

fn remind_text(r: Option<u32>) -> String {
    match r {
        None => t("Nincs").into(),
        Some(0) => t("A határidő időpontjában").into(),
        Some(1440) => t("1 nappal előtte").into(),
        Some(60) => t("1 órával előtte").into(),
        Some(m) => tf("{0} perccel előtte", &[&m]),
    }
}

/// The edit fields of the selected item that need their own text (date and time as typed).
struct Edit {
    id: u32,
    due: String,
    time: String,
    error: Option<&'static str>,
}

pub struct Todo {
    pub store: Store,
    pub view: View,
    pub selected: Option<u32>,
    pub new_title: String,
    edit: Option<Edit>,
    /// A list being renamed (or made: id 0) and its name.
    pub list_dialog: Option<(u32, String)>,
    pub confirm_remove_list: Option<u32>,
    exporting: Option<(u32, Pending<String>)>,
    writing: Option<Pending<()>>,
    sent_alarms: Vec<(String, Date, u32, String, String)>,
    pub status: String,
    focus_new: bool,
    title: String,
}

impl Todo {
    pub fn today() -> Date {
        time::now_local().date
    }

    fn lang() -> Lang {
        i18n::lang()
    }

    /// "Ma", "Holnap", "Tegnap" or the date; with the time if there is one.
    pub fn due_text(item: &Item, today: Date) -> String {
        let Some(d) = item.due else { return String::new() };
        let day = match d.to_days() - today.to_days() {
            0 => t("ma").to_string(),
            1 => t("holnap").to_string(),
            -1 => t("tegnap").to_string(),
            n if (2..7).contains(&n) => locale::weekday(Self::lang(), d.weekday()).to_string(),
            _ => locale::date_compact(Self::lang(), d),
        };
        match item.time {
            Some(m) => format!("{day} {}", time_text(m)),
            None => day,
        }
    }

    fn save(&mut self) {
        if data::write(STORE_FILE, self.store.serialize().as_bytes()).is_err() {
            self.status = t("A mentés nem sikerült.").into();
        }
    }

    /// The list new items go to in this view.
    fn target_list(&self) -> u32 {
        match self.view {
            View::List(l) => l,
            _ => self.store.lists.first().map(|l| l.id).unwrap_or(0),
        }
    }

    /// Adds the typed item: to the list shown, or (in Today / Upcoming) to the first list, due today / tomorrow.
    pub fn add_new(&mut self) {
        let title = self.new_title.trim().to_string();
        if title.is_empty() || self.view == View::Done {
            return;
        }
        if self.store.lists.is_empty() {
            self.store.add_list(t("Teendők"));
        }
        let due = match self.view {
            View::Today => Some(Self::today()),
            View::Upcoming => Some(Self::today().add_days(1)),
            _ => None,
        };
        let list = self.target_list();
        let id = self.store.add_item(list, &title, due, sys::now_ms());
        self.new_title.clear();
        self.select(Some(id));
        self.save();
    }

    pub fn select(&mut self, id: Option<u32>) {
        self.selected = id;
        self.edit = id.and_then(|id| self.store.item(id)).map(|i| Edit {
            id: i.id,
            due: i.due.map(|d| locale::date_compact(Self::lang(), d)).unwrap_or_default(),
            time: i.time.map(time_text).unwrap_or_default(),
            error: None,
        });
    }

    pub fn toggle(&mut self, id: u32) {
        let done = self.store.item(id).is_some_and(|i| !i.done);
        self.store.set_done(id, done, sys::now_ms());
        self.save();
    }

    pub fn delete_selected(&mut self) {
        if let Some(id) = self.selected.take() {
            self.store.remove_item(id);
            self.edit = None;
            self.save();
        }
    }

    /// Sets the deadline from the typed date and time (empty: none).
    pub fn apply_due(&mut self, due: &str, at: &str) -> Result<(), &'static str> {
        let Some(id) = self.selected else { return Ok(()) };
        let d = if due.trim().is_empty() { None } else { Some(locale::parse_date(Self::lang(), due).ok_or(t("Ismeretlen dátum."))?) };
        let tm = if at.trim().is_empty() { None } else { Some(parse_time(at).ok_or(t("Az időpont formája: 8:30."))?) };
        if let Some(i) = self.store.item_mut(id) {
            i.due = d;
            i.time = d.and(tm);
            if d.is_none() {
                i.remind = None;
            }
        }
        self.save();
        Ok(())
    }

    pub fn add_list(&mut self, name: &str) -> Option<u32> {
        let name = name.trim();
        if name.is_empty() {
            return None;
        }
        let id = self.store.add_list(name);
        self.view = View::List(id);
        self.save();
        Some(id)
    }

    pub fn rename_list(&mut self, id: u32, name: &str) {
        if let Some(l) = self.store.lists.iter_mut().find(|l| l.id == id) {
            if !name.trim().is_empty() {
                l.name = name.trim().to_string();
                self.save();
            }
        }
    }

    pub fn remove_list(&mut self, id: u32) {
        self.store.remove_list(id);
        if self.view == View::List(id) {
            self.view = View::Today;
        }
        if self.selected.is_some_and(|s| self.store.item(s).is_none()) {
            self.select(None);
        }
        self.save();
    }

    /// Asks where to save the list (.md or .txt), then writes it.
    pub fn export_list(&mut self, list: u32) {
        if self.exporting.is_none() {
            let name = format!("{}.md", self.store.list_name(list));
            self.exporting = Some((list, files::save_dialog(&name, &["md", "txt"])));
        }
    }

    /// Hands the reminders of the coming days to the host (only when they changed).
    pub fn sync_alarms(&mut self, now: i64) {
        let today = Date::from_days(now.div_euclid(1440));
        let store = &self.store;
        let list = store.alarms(now, |i| {
            let due = Self::due_text(i, today);
            format!("{} · {}", store.list_name(i.list), tf("határidő: {0}", &[&due]))
        });
        if list == self.sent_alarms {
            return;
        }
        alarms::clear_all();
        for (id, day, minute, title, body) in &list {
            let _ = alarms::set(id, *day, *minute, title, body);
        }
        self.sent_alarms = list;
    }

    fn poll(&mut self) -> bool {
        let mut busy = false;
        if let Some((list, r)) = self.exporting.as_mut().and_then(|(l, p)| p.poll().map(|r| (*l, r))) {
            self.exporting = None;
            if let Ok(path) = r {
                let today = Self::today();
                let text = self.store.markdown(list, |i| Self::due_text(i, today));
                self.status = tf("Mentés: {0}", &[&path]);
                self.writing = Some(files::write(&path, text.as_bytes()));
            }
        }
        if let Some(r) = self.writing.as_mut().and_then(Pending::poll) {
            self.writing = None;
            self.status = match r {
                Ok(()) => t("A lista elmentve a dokumentumok közé.").into(),
                Err(e) => tf("A lista mentése nem sikerült: {0}", &[&fluxos_egui::FileErrorText::text(&e)]),
            };
        }
        busy |= self.exporting.is_some() || self.writing.is_some();
        busy
    }

    fn view_title(&self) -> String {
        match self.view {
            View::Today => t("Ma").into(),
            View::Upcoming => t("Hamarosan").into(),
            View::Done => t("Kész").into(),
            View::List(l) => self.store.list_name(l).into(),
        }
    }

    fn sidebar(&mut self, ui: &mut egui::Ui, today: Date) {
        ui.add_space(8.0);
        ui.with_layout(Layout::top_down_justified(Align::LEFT), |ui| {
            for (v, label) in [(View::Today, t("Ma")), (View::Upcoming, t("Hamarosan")), (View::Done, t("Kész"))] {
                let n = if v == View::Done { 0 } else { self.store.count(v, today) };
                let text = if n > 0 { format!("{label}  ({n})") } else { label.to_string() };
                if ui.add(egui::Button::selectable(self.view == v, text)).clicked() {
                    self.view = v;
                }
            }
            ui.add_space(8.0);
            ui.label(RichText::new(t("Listák")).color(palette::MUTED).small());
            for l in self.store.lists.clone() {
                let n = self.store.count(View::List(l.id), today);
                let text = if n > 0 { format!("{}  ({n})", l.name) } else { l.name.clone() };
                let r = ui.add(egui::Button::selectable(self.view == View::List(l.id), text));
                if r.clicked() {
                    self.view = View::List(l.id);
                }
                r.context_menu(|ui| {
                    if ui.button(t("Átnevezés…")).clicked() {
                        self.list_dialog = Some((l.id, l.name.clone()));
                        ui.close();
                    }
                    if ui.button(t("Mentés a dokumentumok közé…")).clicked() {
                        self.export_list(l.id);
                        ui.close();
                    }
                    ui.separator();
                    if ui.button(t("Törlés…")).clicked() {
                        self.confirm_remove_list = Some(l.id);
                        ui.close();
                    }
                });
            }
            ui.add_space(4.0);
            if ui.button(t("+ Új lista…")).clicked() {
                self.list_dialog = Some((0, String::new()));
            }
        });
    }

    fn item_row(&mut self, ui: &mut egui::Ui, item: &Item, today: Date, show_list: bool) {
        let selected = self.selected == Some(item.id);
        let frame = egui::Frame::new()
            .inner_margin(egui::Margin::symmetric(8, 5))
            .corner_radius(6.0)
            .fill(if selected { palette::ACCENT_DIM } else { egui::Color32::TRANSPARENT });
        let resp = frame.show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                // The right side first (deadline, list), so a long title is cut, not overlapped.
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let due = Self::due_text(item, today);
                    if !due.is_empty() {
                        let late = !item.done && item.due.is_some_and(|d| d.to_days() < today.to_days());
                        let mut r = RichText::new(due).small();
                        r = if late { r.color(palette::DANGER) } else { r.color(palette::MUTED) };
                        if item.remind.is_some() && !item.done {
                            r = r.underline();
                        }
                        let resp = ui.label(r);
                        if item.remind.is_some() && !item.done {
                            resp.on_hover_text(tf("Emlékeztető: {0}", &[&remind_text(item.remind)]));
                        }
                    }
                    if show_list {
                        ui.label(RichText::new(self.store.list_name(item.list)).small().color(palette::MUTED));
                    }
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        let mut done = item.done;
                        if ui.checkbox(&mut done, "").on_hover_text(t("Kész / nincs kész")).changed() {
                            self.toggle(item.id);
                        }
                        if item.important && !item.done {
                            ui.label(RichText::new("!").strong().color(palette::DANGER)).on_hover_text(t("Fontos"));
                        }
                        let mut title = RichText::new(&item.title);
                        if item.done {
                            title = title.strikethrough().color(palette::MUTED);
                        }
                        ui.add(egui::Label::new(title).truncate());
                    });
                });
            });
        });
        let r = resp.response.interact(Sense::click());
        if r.clicked() {
            self.select(Some(item.id));
        }
    }

    fn details(&mut self, ui: &mut egui::Ui) {
        let Some(id) = self.selected else { return };
        let Some(mut item) = self.store.item(id).cloned() else { return };
        let mut changed = false;
        ui.add_space(8.0);
        ui.label(RichText::new(t("Teendő")).color(palette::MUTED).small());
        changed |= ui.add(TextEdit::singleline(&mut item.title).desired_width(f32::INFINITY)).changed();
        ui.add_space(6.0);
        ui.label(RichText::new(t("Megjegyzés")).color(palette::MUTED).small());
        changed |= ui.add(TextEdit::multiline(&mut item.note).desired_rows(4).desired_width(f32::INFINITY)).changed();
        ui.add_space(6.0);
        ui.label(RichText::new(t("Lista")).color(palette::MUTED).small());
        egui::ComboBox::from_id_salt("todo-list").selected_text(self.store.list_name(item.list).to_string()).show_ui(ui, |ui| {
            for l in &self.store.lists {
                changed |= ui.selectable_value(&mut item.list, l.id, &l.name).changed();
            }
        });
        changed |= ui.checkbox(&mut item.important, t("Fontos")).changed();
        if changed {
            if let Some(i) = self.store.item_mut(id) {
                *i = item.clone();
            }
            self.save();
        }

        ui.add_space(8.0);
        ui.label(RichText::new(t("Határidő")).color(palette::MUTED).small());
        let mut apply = false;
        if let Some(e) = self.edit.as_mut().filter(|e| e.id == id) {
            ui.horizontal(|ui| {
                let r1 = ui.add(TextEdit::singleline(&mut e.due).hint_text(locale::date_compact(Self::lang(), Self::today())).desired_width(110.0));
                let r2 = ui.add(TextEdit::singleline(&mut e.time).hint_text("8:30").desired_width(64.0)).on_hover_text(t("Időpont (nem kötelező)"));
                // Typed values apply when the field is left (or Enter).
                apply = r1.lost_focus() || r2.lost_focus();
            });
            ui.horizontal_wrapped(|ui| {
                let today = Self::today();
                for (label, d) in [(t("Ma"), Some(today)), (t("Holnap"), Some(today.add_days(1))), (t("Jövő héten"), Some(today.add_days(7))), (t("Nincs"), None)] {
                    if ui.small_button(label).clicked() {
                        e.due = d.map(|d| locale::date_compact(Self::lang(), d)).unwrap_or_default();
                        if d.is_none() {
                            e.time.clear();
                        }
                        apply = true;
                    }
                }
            });
            if let Some(err) = e.error {
                ui.label(RichText::new(err).color(palette::DANGER).small());
            }
        }
        if apply {
            let (due, at) = self.edit.as_ref().map(|e| (e.due.clone(), e.time.clone())).unwrap_or_default();
            let r = self.apply_due(&due, &at);
            if let Some(e) = self.edit.as_mut() {
                e.error = r.err();
            }
        }

        ui.add_space(8.0);
        ui.label(RichText::new(t("Emlékeztető")).color(palette::MUTED).small());
        let has_due = self.store.item(id).is_some_and(|i| i.due.is_some());
        let mut remind = self.store.item(id).and_then(|i| i.remind);
        ui.add_enabled_ui(has_due, |ui| {
            egui::ComboBox::from_id_salt("todo-remind").selected_text(remind_text(remind)).show_ui(ui, |ui| {
                for c in REMIND_CHOICES {
                    if ui.selectable_value(&mut remind, c, remind_text(c)).changed() {
                        if let Some(i) = self.store.item_mut(id) {
                            i.remind = c;
                        }
                        self.save();
                    }
                }
            });
        });
        if !has_due {
            ui.label(RichText::new(t("Emlékeztetőhöz határidő kell.")).color(palette::MUTED).small());
        }
        ui.add_space(14.0);
        if ui.button(t("Törlés")).on_hover_text("Delete").clicked() {
            self.delete_selected();
        }
    }

    fn dialogs(&mut self, ctx: &egui::Context) {
        if let Some((id, mut name)) = self.list_dialog.clone() {
            let mut close = false;
            let mut ok = false;
            egui::Window::new(if id == 0 { t("Új lista") } else { t("A lista átnevezése") })
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .show(ctx, |ui| {
                    let r = ui.add(TextEdit::singleline(&mut name).desired_width(260.0).hint_text(t("A lista neve")));
                    r.request_focus();
                    if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                        ok = true;
                    }
                    ui.horizontal(|ui| {
                        if ui.add(theme::primary_button("OK")).clicked() {
                            ok = true;
                        }
                        if ui.button(t("Mégse")).clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
                            close = true;
                        }
                    });
                });
            self.list_dialog = Some((id, name.clone()));
            if ok && !name.trim().is_empty() {
                if id == 0 {
                    self.add_list(&name);
                } else {
                    self.rename_list(id, &name);
                }
                close = true;
            }
            if close {
                self.list_dialog = None;
            }
        }
        if let Some(id) = self.confirm_remove_list {
            let n = self.store.items.iter().filter(|i| i.list == id).count();
            let mut answer = None;
            egui::Window::new(t("A lista törlése"))
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label(tf("Törlöd a(z) „{0}” listát és a benne lévő {1} teendőt?", &[&self.store.list_name(id), &n]));
                    ui.horizontal(|ui| {
                        if ui.add(egui::Button::new(RichText::new(t("Törlés")).color(egui::Color32::WHITE)).fill(palette::DANGER)).clicked() {
                            answer = Some(true);
                        }
                        if ui.button(t("Mégse")).clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
                            answer = Some(false);
                        }
                    });
                });
            if let Some(yes) = answer {
                self.confirm_remove_list = None;
                if yes {
                    self.remove_list(id);
                }
            }
        }
    }
}

impl EguiApp for Todo {
    fn new(_ctx: &egui::Context) -> Self {
        i18n::register(&CATALOGS);
        let mut store = Store::parse(&data::read_string(STORE_FILE).unwrap_or_default());
        if store.lists.is_empty() {
            store.add_list(t("Teendők"));
        }
        Todo {
            store,
            view: View::Today,
            selected: None,
            new_title: String::new(),
            edit: None,
            list_dialog: None,
            confirm_remove_list: None,
            exporting: None,
            writing: None,
            sent_alarms: Vec::new(),
            status: String::new(),
            focus_new: true,
            title: String::new(),
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        if self.title != t("Teendők") {
            self.title = t("Teendők").to_string();
            sys::set_title(&self.title);
        }
        let now = time::now_local();
        let today = now.date;
        self.sync_alarms(today.to_days() * 1440 + (now.hour * 60 + now.minute) as i64);
        if self.poll() {
            ctx.request_repaint();
        }
        // The views change at midnight; the reminders move on each minute.
        ctx.request_repaint_after(std::time::Duration::from_secs(30));
        let no_text_focus = ctx.memory(|m| m.focused().is_none()) && self.list_dialog.is_none() && self.confirm_remove_list.is_none();
        if no_text_focus && ui.input(|i| i.key_pressed(Key::Delete)) {
            self.delete_selected();
        }
        if ui.input(|i| i.modifiers.command && i.key_pressed(Key::N)) {
            self.focus_new = true;
        }

        egui::Panel::left("todo-lists").resizable(false).exact_size(190.0).show(ui, |ui| self.sidebar(ui, today));
        egui::Panel::bottom("todo-status").show(ui, |ui| {
            ui.horizontal(|ui| {
                let open = self.store.items.iter().filter(|i| !i.done).count();
                ui.label(RichText::new(tf("{0} nyitott teendő", &[&open])).color(palette::MUTED));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(RichText::new(&self.status).color(palette::MUTED));
                });
            });
        });
        if self.selected.is_some() {
            egui::Panel::right("todo-details").resizable(false).exact_size(300.0).show(ui, |ui| {
                ScrollArea::vertical().show(ui, |ui| self.details(ui));
            });
        }
        egui::CentralPanel::default().show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.heading(self.view_title());
                if let View::List(l) = self.view {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button(t("Mentés a dokumentumok közé…")).on_hover_text(t("A lista .md vagy .txt fájlként")).clicked() {
                            self.export_list(l);
                        }
                    });
                }
            });
            ui.add_space(6.0);
            if self.view != View::Done {
                let hint = match self.view {
                    View::Today => t("Új teendő mára… (Enter)"),
                    View::Upcoming => t("Új teendő holnapra… (Enter)"),
                    _ => t("Új teendő… (Enter)"),
                };
                let r = ui.add(TextEdit::singleline(&mut self.new_title).hint_text(hint).desired_width(f32::INFINITY));
                if std::mem::take(&mut self.focus_new) {
                    r.request_focus();
                }
                if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                    self.add_new();
                    r.request_focus();
                }
                ui.add_space(6.0);
            }
            let show_list = !matches!(self.view, View::List(_));
            let items: Vec<Item> = self.store.view(self.view, today).into_iter().cloned().collect();
            if items.is_empty() {
                ui.add_space(30.0);
                ui.vertical_centered(|ui| {
                    let msg = match self.view {
                        View::Today => t("Mára nincs több teendő."),
                        View::Upcoming => t("A következő napokra nincs határidős teendő."),
                        View::Done => t("Még nincs kész teendő."),
                        View::List(_) => t("Ez a lista üres. Írj be fent egy teendőt."),
                    };
                    ui.label(RichText::new(msg).color(palette::MUTED));
                });
            }
            ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                for item in &items {
                    self.item_row(ui, item, today, show_list);
                }
            });
        });
        self.dialogs(&ctx);
    }

    fn settings_changed(&mut self) {
        self.title.clear();
        self.sent_alarms.clear(); // the reminder texts follow the language
        let id = self.selected;
        self.select(id);
    }
}

fluxos_egui::egui_app!(Todo);

#[cfg(test)]
mod tests {
    use super::*;
    use fluxos_egui::sys as raw;

    #[test]
    fn every_text_is_translated() {
        let problems = i18n::check(std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/src")), &CATALOGS);
        assert!(problems.is_empty(), "{problems:#?}");
    }

    fn app() -> Todo {
        let _ = data::write(STORE_FILE, b"");
        Todo::new(&egui::Context::default())
    }

    #[test]
    fn quick_add_follows_the_view_and_is_saved() {
        let mut a = app();
        assert_eq!(a.store.lists.len(), 1, "a first list is made");
        a.new_title = "Leltár lezárása".into();
        a.add_new();
        let i = a.store.item(a.selected.unwrap()).unwrap();
        assert_eq!(i.due, Some(Todo::today()), "added in Today: due today");
        a.view = View::Upcoming;
        a.new_title = "Ajándék".into();
        a.add_new();
        assert_eq!(a.store.item(a.selected.unwrap()).unwrap().due, Some(Todo::today().add_days(1)));
        let l = a.add_list("Otthon").unwrap();
        assert_eq!(a.view, View::List(l));
        a.new_title = "  Porszívózás ".into();
        a.add_new();
        let i = a.store.item(a.selected.unwrap()).unwrap();
        assert_eq!((i.list, i.due, i.title.as_str()), (l, None, "Porszívózás"));
        // Saved: a new start sees it all.
        let b = Todo::new(&egui::Context::default());
        assert_eq!(b.store.items.len(), 3);
        assert_eq!(b.store.lists.len(), 2);
    }

    #[test]
    fn deadlines_reminders_and_done() {
        let mut a = app();
        a.new_title = "Fogorvos".into();
        a.add_new();
        let id = a.selected.unwrap();
        assert_eq!(a.apply_due("valami", ""), Err(t("Ismeretlen dátum.")));
        assert_eq!(a.apply_due("2099-12-31", "25:00"), Err(t("Az időpont formája: 8:30.")));
        a.apply_due("2099. 12. 31.", "8:30").unwrap();
        a.store.item_mut(id).unwrap().remind = Some(15);
        let now = Todo::today().to_days() * 1440;
        raw::test_take_notifications();
        a.sent_alarms.clear();
        // Far in the future: no alarm yet; a deadline in two days gets one.
        a.sync_alarms(now);
        assert!(raw::test_alarms().iter().all(|x| x.2 != "Fogorvos"));
        let soon = Todo::today().add_days(2);
        a.apply_due(&soon.iso(), "8:30").unwrap();
        a.sync_alarms(now);
        let al = raw::test_alarms();
        let mine = al.iter().find(|x| x.2 == "Fogorvos").expect("alarm set");
        assert_eq!((mine.0.as_str(), mine.1.clone()), (format!("todo-{id}").as_str(), format!("{}T08:15", soon.iso())));
        // Done: the alarm goes; no deadline: no reminder either.
        a.toggle(id);
        a.sync_alarms(now);
        assert!(raw::test_alarms().iter().all(|x| x.2 != "Fogorvos"));
        a.toggle(id);
        a.apply_due("", "").unwrap();
        assert_eq!(a.store.item(id).unwrap().remind, None);
        a.delete_selected();
        assert!(a.store.item(id).is_none());
    }

    #[test]
    fn lists_can_be_renamed_removed_and_exported() {
        let mut a = app();
        let l = a.add_list("Könyvtár").unwrap();
        a.new_title = "Állományellenőrzés".into();
        a.add_new();
        a.rename_list(l, "Könyvtári munka");
        assert_eq!(a.store.list_name(l), "Könyvtári munka");
        raw::test_dialog_answer(Some("Jegyzetek/munka.md"));
        a.export_list(l);
        for _ in 0..5 {
            a.poll();
        }
        let md = String::from_utf8(raw::test_get_shared("Jegyzetek/munka.md").expect("written")).unwrap();
        assert!(md.starts_with("# Könyvtári munka\n\n- [ ] Állományellenőrzés"), "{md}");
        a.remove_list(l);
        assert!(a.store.lists.iter().all(|x| x.id != l) && a.view == View::Today && a.store.items.is_empty());
    }
}
