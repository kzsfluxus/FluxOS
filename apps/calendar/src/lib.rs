//! Naptár — calendar with month, week and day views (egui, ABI v2).
//!
//! Events are private app data (`data/calendar/events.tsv`, see [`events`]),
//! so the app needs no files/ permission: .ics import and export go through
//! the host's file dialogs, where the user's choice is the permission.
//! Reminders of the next 60 days are handed to the host as alarms (`alarms`), so
//! they show as notifications even when the Calendar is closed.

pub mod events;
pub mod holidays;
pub mod ics;

use fluxos_egui::i18n::{self, Catalog, Lang};
use fluxos_egui::{t, tf, FileErrorText};
use egui::{Align, Align2, Color32, FontId, Key, Layout, Modifiers, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Vec2};
use events::{fmt_time, local_minutes, minutes_text, parse_time, Event, Freq, Repeat, Store};
use fluxos_egui::files::{self, Error, Pending};
use fluxos_egui::theme::{self, palette};
use fluxos_egui::locale;
use fluxos_egui::time::{self, Date};
use fluxos_egui::{alarms, sys, EguiApp};

/// Translations of this app's texts (the Hungarian text is the key).
pub const CATALOGS: [Catalog; 3] = [
    Catalog { lang: Lang::En, text: include_str!("../lang/en.txt") },
    Catalog { lang: Lang::De, text: include_str!("../lang/de.txt") },
    Catalog { lang: Lang::Fr, text: include_str!("../lang/fr.txt") },
];

const WEEKEND_BG: Color32 = Color32::from_rgb(0x23, 0x27, 0x2e);
const ENTRY_ID: &str = "naptar-entry";
const HOUR_H: f32 = 44.0;
const REMIND_CHOICES: [Option<u32>; 7] = [None, Some(0), Some(5), Some(15), Some(30), Some(60), Some(1440)];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    Month,
    Week,
    Day,
}

pub fn month_title(d: Date) -> String {
    locale::month_year(i18n::lang(), d.year, d.month)
}

pub fn day_title(d: Date) -> String {
    locale::date_long(i18n::lang(), d)
}

/// "2026. dec. 7–13." / "2026. dec. 28. – 2027. jan. 3." (and the other languages' forms).
pub fn week_title(monday: Date) -> String {
    locale::date_range(i18n::lang(), monday, monday.add_days(6))
}

pub fn remind_text(r: Option<u32>) -> String {
    match r {
        None => t("Nincs").into(),
        Some(0) => t("Kezdéskor").into(),
        Some(m) => tf("{0} előtte", &[&minutes_text(m)]),
    }
}

fn freq_text(f: Option<Freq>) -> &'static str {
    match f {
        None => t("Nem ismétlődik"),
        Some(Freq::Daily) => t("Naponta"),
        Some(Freq::Weekly) => t("Hetente"),
        Some(Freq::Monthly) => t("Havonta"),
        Some(Freq::Yearly) => t("Évente"),
    }
}

/// The event editor's fields, as typed (validated on save).
#[derive(Clone, Debug)]
pub struct EditForm {
    /// The event being changed (None: a new one).
    pub uid: Option<String>,
    /// The day the editor was opened from (for "only this occurrence").
    pub occurrence: Date,
    pub text: String,
    pub date: String,
    pub all_day: bool,
    pub start: String,
    pub end: String,
    pub freq: Option<Freq>,
    pub interval: u32,
    pub until_on: bool,
    pub until: String,
    pub except: Vec<Date>,
    pub remind: Option<u32>,
    pub error: Option<&'static str>,
    focus: bool,
}

impl EditForm {
    pub fn new_on(day: Date, time: Option<(u32, u32)>) -> Self {
        EditForm {
            uid: None,
            occurrence: day,
            text: String::new(),
            date: day.iso(),
            all_day: time.is_none(),
            start: time.map(fmt_time).unwrap_or_else(|| "09:00".into()),
            end: time.map(|(h, m)| fmt_time(((h + 1).min(23), m))).unwrap_or_else(|| "10:00".into()),
            freq: None,
            interval: 1,
            until_on: false,
            until: day.add_months(1).iso(),
            except: Vec::new(),
            remind: None,
            error: None,
            focus: true,
        }
    }

    pub fn from_event(e: &Event, occurrence: Date) -> Self {
        let r = e.repeat.as_ref();
        EditForm {
            uid: Some(e.uid.clone()),
            occurrence,
            text: e.text.clone(),
            date: e.date.iso(),
            all_day: e.time.is_none(),
            start: e.time.map(fmt_time).unwrap_or_else(|| "09:00".into()),
            end: e.end.map(fmt_time).unwrap_or_default(),
            freq: r.map(|r| r.freq),
            interval: r.map_or(1, |r| r.interval),
            until_on: r.is_some_and(|r| r.until.is_some()),
            until: r.and_then(|r| r.until).unwrap_or_else(|| e.date.add_months(1)).iso(),
            except: r.map(|r| r.except.clone()).unwrap_or_default(),
            remind: e.remind,
            error: None,
            focus: false,
        }
    }

    pub fn to_event(&self) -> Result<Event, &'static str> {
        let text = self.text.trim();
        if text.is_empty() {
            return Err(t("Adj nevet az eseménynek."));
        }
        let date = Date::parse_iso(self.date.trim()).ok_or(t("A dátum formája: ÉÉÉÉ-HH-NN."))?;
        let (time, end) = if self.all_day {
            (None, None)
        } else {
            let start = parse_time(&self.start).ok_or(t("A kezdés formája: ÓÓ:PP."))?;
            let end = match self.end.trim() {
                "" => None,
                s => Some(parse_time(s).ok_or(t("A befejezés formája: ÓÓ:PP."))?),
            };
            if end.is_some_and(|e| e <= start) {
                return Err(t("A befejezés legyen a kezdés után."));
            }
            (Some(start), end)
        };
        let repeat = match self.freq {
            None => None,
            Some(freq) => {
                let until = if self.until_on {
                    let u = Date::parse_iso(self.until.trim()).ok_or(t("A sorozat vége: ÉÉÉÉ-HH-NN."))?;
                    if u < date {
                        return Err(t("A sorozat vége nem lehet a kezdő nap előtt."));
                    }
                    Some(u)
                } else {
                    None
                };
                Some(Repeat { freq, interval: self.interval.max(1), until, except: self.except.clone() })
            }
        };
        Ok(Event { uid: self.uid.clone().unwrap_or_default(), date, time, end, text: text.to_string(), repeat, remind: self.remind })
    }
}

/// How far ahead reminders are handed to the host, and at most how many.
const ALARM_DAYS: i64 = 60;
const ALARM_MAX: usize = 400;

pub struct Calendar {
    pub store: Store,
    pub view: View,
    pub selected: Date,
    today: Date,
    entry: String,
    focus_entry: bool,
    pub editing: Option<EditForm>,
    pub status: String,
    /// Reminders are checked up to here (local minutes since 1970).
    /// The alarms last handed to the host.
    sent_alarms: Vec<(String, Date, u32, String, String)>,
    scroll_to_morning: bool,
    /// Width left for the title beside the header buttons in the last frame.
    title_room: f32,
    picking: Option<Pending<Vec<String>>>,
    reading: Option<Pending<Vec<u8>>>,
    exporting: Option<Pending<String>>,
    writing: Option<(String, Pending<()>)>,
}

impl Calendar {
    pub fn select(&mut self, d: Date) {
        self.selected = d;
    }

    /// First day of the shown month.
    pub fn month(&self) -> Date {
        Date::new(self.selected.year, self.selected.month, 1)
    }

    pub fn week_start(&self) -> Date {
        self.selected.add_days(-(self.selected.weekday() as i64))
    }

    /// Moves by one month, week or day (as the view shows).
    pub fn step(&mut self, n: i32) {
        self.selected = match self.view {
            View::Month => self.selected.add_months(n),
            View::Week => self.selected.add_days(7 * n as i64),
            View::Day => self.selected.add_days(n as i64),
        };
    }

    /// Adds the typed entry to the selected day; clears the field on success.
    pub fn add_entry(&mut self) {
        if self.store.add(self.selected, &self.entry) {
            self.entry.clear();
        }
    }

    pub fn edit_event(&mut self, index: usize, day: Date) {
        if let Some(e) = self.store.events.get(index) {
            self.editing = Some(EditForm::from_event(e, day));
        }
    }

    /// Saves the editor; false (and an error in the form) if a field is wrong.
    pub fn save_form(&mut self) -> bool {
        let Some(f) = self.editing.as_mut() else { return false };
        match f.to_event() {
            Ok(e) => {
                self.selected = if f.uid.is_none() { e.date } else { self.selected };
                self.store.put(e);
                self.editing = None;
                true
            }
            Err(msg) => {
                f.error = Some(msg);
                false
            }
        }
    }

    fn index_of(&self, uid: &str) -> Option<usize> {
        self.store.events.iter().position(|e| e.uid == uid)
    }

    /// The reminders of the coming days as alarms (id, day, minute of day, title, body), soonest first.
    pub fn upcoming_alarms(&self, now: i64) -> Vec<(String, Date, u32, String, String)> {
        let mut due = self.store.due(now, now + ALARM_DAYS * 1440);
        due.sort_by_key(|d| d.fire);
        due.truncate(ALARM_MAX);
        due.into_iter()
            .map(|d| {
                let fire_day = Date::from_days(d.fire.div_euclid(1440));
                (format!("{}@{}", d.uid, d.day.iso()), fire_day, d.fire.rem_euclid(1440) as u32, d.title, d.body)
            })
            .collect()
    }

    /// Hands the coming reminders to the host as alarms (it shows them even when the
    /// Calendar is closed); sends them again only when they changed.
    pub fn sync_alarms(&mut self, now: i64) {
        let list = self.upcoming_alarms(now);
        if list == self.sent_alarms {
            return;
        }
        alarms::clear_all();
        for (id, day, minute, title, body) in &list {
            let _ = alarms::set(id, *day, *minute, title, body);
        }
        self.sent_alarms = list;
    }

    pub fn import_dialog(&mut self) {
        self.picking = Some(files::open_dialog(&["ics"], false));
    }

    pub fn export_dialog(&mut self) {
        self.exporting = Some(files::save_dialog("naptar.ics", &["ics"]));
    }

    /// Imports .ics text (separate from the file dialog, for testing).
    pub fn import_text(&mut self, text: &str) {
        let (events, rep) = ics::parse(text, sys::tz_offset_min());
        let added = self.store.import(events);
        let mut msg = tf("{0} esemény importálva", &[&added]);
        if rep.events > added {
            msg.push_str(&tf(", {0} már megvolt", &[&(rep.events - added)]));
        }
        if rep.simplified > 0 {
            msg.push_str(&tf(", {0} ismétlődése egyszerűsítve", &[&rep.simplified]));
        }
        if rep.skipped > 0 {
            msg.push_str(&tf(", {0} kihagyva", &[&rep.skipped]));
        }
        self.status = msg;
    }

    fn poll_files(&mut self) -> bool {
        let mut changed = false;
        if let Some(r) = self.picking.as_mut().and_then(Pending::poll) {
            self.picking = None;
            changed = true;
            match r {
                Ok(paths) => {
                    if let Some(p) = paths.first() {
                        self.reading = Some(files::read(p));
                    }
                }
                Err(Error::Cancelled) => {}
                Err(e) => self.status = tf("Import: {0}", &[&e.text()]),
            }
        }
        if let Some(r) = self.reading.as_mut().and_then(Pending::poll) {
            self.reading = None;
            changed = true;
            match r {
                Ok(bytes) => self.import_text(&String::from_utf8_lossy(&bytes)),
                Err(e) => self.status = tf("Import: {0}", &[&e.text()]),
            }
        }
        if let Some(r) = self.exporting.as_mut().and_then(Pending::poll) {
            self.exporting = None;
            changed = true;
            match r {
                Ok(path) => {
                    let now = time::from_unix_ms(sys::now_ms());
                    let d = now.date;
                    let stamp = format!("{:04}{:02}{:02}T{:02}{:02}{:02}Z", d.year, d.month, d.day, now.hour, now.minute, now.second);
                    let text = ics::serialize(&self.store.events, &stamp);
                    self.writing = Some((path.clone(), files::write(&path, text.as_bytes())));
                }
                Err(Error::Cancelled) => {}
                Err(e) => self.status = tf("Export: {0}", &[&e.text()]),
            }
        }
        if let Some((path, p)) = self.writing.as_mut() {
            if let Some(r) = p.poll() {
                let path = path.clone();
                self.writing = None;
                changed = true;
                self.status = match r {
                    Ok(()) => tf("{0} esemény exportálva: {1}", &[&self.store.events.len(), &path]),
                    Err(e) => tf("Export: {0}", &[&e.text()]),
                };
            }
        }
        changed
    }

    fn shortcuts(&mut self, ctx: &egui::Context) {
        type Move = (Modifiers, Key, fn(Date) -> Date);
        let moves: [Move; 4] = [
            (Modifiers::ALT, Key::ArrowUp, |d| d.add_days(-7)),
            (Modifiers::ALT, Key::ArrowDown, |d| d.add_days(7)),
            (Modifiers::ALT, Key::ArrowLeft, |d| d.add_days(-1)),
            (Modifiers::ALT, Key::ArrowRight, |d| d.add_days(1)),
        ];
        for (mods, key, f) in moves {
            if ctx.input_mut(|i| i.consume_key(mods, key)) {
                self.select(f(self.selected));
            }
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::PageUp)) {
            self.step(-1);
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::PageDown)) {
            self.step(1);
        }
    }

    fn header(&mut self, ui: &mut egui::Ui) {
        let title = match self.view {
            View::Month => month_title(self.month()),
            View::Week => week_title(self.week_start()),
            View::Day => locale::date_long_weekday(i18n::lang(), self.selected),
        };
        // The title shares the row with the buttons when it fits there, at the small text
        // size at least (the room is measured each frame); otherwise it gets a row of its own.
        let wide = ui.fonts_mut(|f| f.layout_no_wrap(title.clone(), FontId::proportional(theme::HEADING), palette::FG).size().x);
        let own_row = wide * theme::SMALL / theme::HEADING > self.title_room;
        if own_row {
            ui.add(egui::Label::new(RichText::new(title.clone()).size(theme::HEADING).color(palette::FG)).truncate());
        }
        ui.horizontal(|ui| {
            // Buttons first, from the right; the title gets what is left.
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button("Export…").on_hover_text(t("Az összes esemény .ics fájlba")).clicked() {
                    self.export_dialog();
                }
                if ui.button("Import…").on_hover_text(t(".ics fájl beolvasása")).clicked() {
                    self.import_dialog();
                }
                ui.separator();
                if ui.button("▶").on_hover_text(t("Előre (PageDown)")).clicked() {
                    self.step(1);
                }
                if ui.button(t("Ma")).clicked() {
                    self.select(self.today);
                    self.scroll_to_morning = true;
                }
                if ui.button("◀").on_hover_text(t("Vissza (PageUp)")).clicked() {
                    self.step(-1);
                }
                ui.separator();
                for (v, label) in [(View::Day, t("Nap")), (View::Week, t("Hét")), (View::Month, t("Hónap"))] {
                    if ui.add(egui::Button::new(label).selected(self.view == v)).clicked() && self.view != v {
                        self.view = v;
                        self.scroll_to_morning = true;
                    }
                }
                self.title_room = ui.available_width();
                if own_row {
                    return;
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    // A smaller size if needed, down to the small text size.
                    let size = if wide > ui.available_width() { (theme::HEADING * ui.available_width() / wide).max(theme::SMALL) } else { theme::HEADING };
                    ui.add(egui::Label::new(RichText::new(title).size(size).color(palette::FG)).truncate());
                });
            });
        });
    }

    fn month_grid(&mut self, ui: &mut egui::Ui) {
        let area = ui.available_rect_before_wrap();
        let resp = ui.allocate_rect(area, Sense::click());
        let p = ui.painter_at(area);
        let head_h = 24.0;
        let cw = area.width() / 7.0;
        let ch = ((area.height() - head_h) / 6.0).max(1.0);
        for i in 0..7 {
            let col = if i >= 5 { palette::ACCENT } else { palette::MUTED };
            let c = egui::pos2(area.left() + (i as f32 + 0.5) * cw, area.top() + head_h / 2.0);
            p.text(c, Align2::CENTER_CENTER, locale::weekday_short(i18n::lang(), i), FontId::proportional(theme::SMALL), col);
        }

        let first = self.month();
        let start = first.add_days(-(first.weekday() as i64));
        let hover = resp.hover_pos();
        let click = if resp.clicked() || resp.double_clicked() { resp.interact_pointer_pos() } else { None };
        let small = FontId::proportional(theme::SMALL);
        let line_h = ui.fonts_mut(|f| f.row_height(&small)) + 2.0;
        for i in 0..42 {
            let d = start.add_days(i);
            let (col, row) = ((i % 7) as f32, (i / 7) as f32);
            let cell = Rect::from_min_size(egui::pos2(area.left() + col * cw, area.top() + head_h + row * ch), Vec2::new(cw, ch));
            let in_month = d.month == first.month && d.year == first.year;
            let holiday = holidays::holiday(d);
            let rest_day = d.weekday() >= 5 || holiday.is_some_and(|h| h.day_off);
            let bg = if d == self.selected {
                palette::ACCENT_DIM
            } else if hover.is_some_and(|h| cell.contains(h)) {
                palette::PANEL_2
            } else if rest_day {
                WEEKEND_BG
            } else {
                palette::BG
            };
            p.rect_filled(cell, 0.0, bg);
            p.rect_stroke(cell, 0.0, Stroke::new(1.0, palette::PANEL_2), StrokeKind::Inside);
            if d == self.today {
                p.rect_stroke(cell.shrink(1.0), 2.0, Stroke::new(2.0, palette::ACCENT), StrokeKind::Inside);
            }
            let num_col = if !in_month {
                palette::BORDER
            } else if holiday.is_some_and(|h| h.day_off) {
                palette::ACCENT_LIGHT
            } else {
                palette::FG
            };
            p.text(cell.min + Vec2::new(7.0, 4.0), Align2::LEFT_TOP, d.day.to_string(), FontId::proportional(theme::BODY), num_col);
            let clip = p.with_clip_rect(cell.shrink(2.0));
            if let Some(h) = holiday {
                let g = ui.fonts_mut(|f| f.layout_job(one_line(h.name.to_string(), small.clone(), cell.width() - 36.0, palette::MUTED)));
                clip.galley(cell.min + Vec2::new(30.0, 6.0), g, palette::MUTED);
            }

            // As many event labels as fit, the last one becomes "+k további".
            let labels: Vec<String> = self.store.day(d).into_iter().map(|(_, e)| e.label()).collect();
            let top = cell.top() + 26.0;
            let max_lines = ((cell.bottom() - 3.0 - top) / line_h).floor().max(0.0) as usize;
            for (k, label) in labels.iter().enumerate().take(max_lines) {
                let text = if k + 1 == max_lines && labels.len() > max_lines {
                    tf("+{0} további", &[&(labels.len() - k)])
                } else {
                    label.clone()
                };
                let y = top + k as f32 * line_h;
                clip.rect_filled(Rect::from_min_size(egui::pos2(cell.left() + 5.0, y + 2.0), Vec2::new(3.0, line_h - 5.0)), 1.0, palette::ACCENT);
                let galley = ui.fonts_mut(|f| f.layout_job(one_line(text, small.clone(), cell.width() - 16.0, palette::FG)));
                clip.galley(egui::pos2(cell.left() + 12.0, y), galley, palette::FG);
            }
            if max_lines == 0 && !labels.is_empty() {
                p.circle_filled(egui::pos2(cell.right() - 9.0, cell.top() + 11.0), 3.0, palette::ACCENT);
            }
            if click.is_some_and(|c| cell.contains(c)) {
                self.select(d);
                if resp.double_clicked() {
                    self.view = View::Day;
                    self.scroll_to_morning = true;
                } else {
                    self.focus_entry = true;
                }
            }
        }
    }

    /// Week (7 columns) or day (1 column) view: all-day row, then an hour grid.
    fn time_grid(&mut self, ui: &mut egui::Ui, days: Vec<Date>) {
        let label_w = 48.0;
        let n = days.len() as f32;
        let full = ui.available_rect_before_wrap();
        let col_w = ((full.width() - label_w) / n).max(10.0);
        let small = FontId::proportional(theme::SMALL);

        // Column heads.
        let (head, _) = ui.allocate_exact_size(Vec2::new(full.width(), 24.0), Sense::click());
        let hp = ui.painter_at(head);
        for (i, d) in days.iter().enumerate() {
            let x = head.left() + label_w + i as f32 * col_w;
            let txt = locale::weekday_day(i18n::lang(), *d);
            let col = if *d == self.today { palette::ACCENT_LIGHT } else if d.weekday() >= 5 { palette::ACCENT } else { palette::MUTED };
            hp.text(egui::pos2(x + col_w / 2.0, head.center().y), Align2::CENTER_CENTER, txt, small.clone(), col);
        }

        // All-day row: holidays and all-day events, as clickable chips.
        let all_day: Vec<Vec<(Option<usize>, String, bool)>> = days
            .iter()
            .map(|d| {
                let mut v: Vec<(Option<usize>, String, bool)> = Vec::new();
                if let Some(h) = holidays::holiday(*d) {
                    v.push((None, h.name.to_string(), h.day_off));
                }
                for (i, e) in self.store.day(*d) {
                    if e.time.is_none() {
                        v.push((Some(i), e.text.clone(), false));
                    }
                }
                v
            })
            .collect();
        let rows = all_day.iter().map(Vec::len).max().unwrap_or(0).max(1);
        let chip_h = 20.0;
        let (strip, strip_resp) = ui.allocate_exact_size(Vec2::new(full.width(), rows as f32 * (chip_h + 2.0) + 6.0), Sense::click());
        let sp = ui.painter_at(strip);
        sp.rect_filled(strip, 0.0, palette::PANEL);
        sp.text(egui::pos2(strip.left() + label_w - 6.0, strip.top() + 4.0), Align2::RIGHT_TOP, t("egész\nnap"), FontId::proportional(10.0), palette::MUTED);
        let strip_click = strip_resp.clicked().then(|| strip_resp.interact_pointer_pos()).flatten();
        for (c, chips) in all_day.iter().enumerate() {
            let x = strip.left() + label_w + c as f32 * col_w;
            for (k, (idx, text, off)) in chips.iter().enumerate() {
                let r = Rect::from_min_size(egui::pos2(x + 2.0, strip.top() + 3.0 + k as f32 * (chip_h + 2.0)), Vec2::new(col_w - 4.0, chip_h));
                let fill = match idx {
                    Some(_) => palette::ACCENT_DIM,
                    None if *off => palette::PANEL_2,
                    None => palette::PANEL,
                };
                sp.rect_filled(r, 3.0, fill);
                let fg = if idx.is_none() { palette::ACCENT_LIGHT } else { palette::FG };
                let g = ui.fonts_mut(|f| f.layout_job(one_line(text.clone(), small.clone(), r.width() - 8.0, fg)));
                sp.with_clip_rect(r).galley(r.min + Vec2::new(4.0, 2.0), g, fg);
                if let (Some(i), Some(pos)) = (idx, strip_click) {
                    if r.contains(pos) {
                        self.edit_event(*i, days[c]);
                    }
                }
            }
        }

        // Hour grid.
        let mut scroll = egui::ScrollArea::vertical().id_salt("cal-hours").auto_shrink([false, false]);
        if std::mem::take(&mut self.scroll_to_morning) {
            scroll = scroll.vertical_scroll_offset(7.0 * HOUR_H);
        }
        scroll.show(ui, |ui| {
            let (grid, resp) = ui.allocate_exact_size(Vec2::new(full.width(), 24.0 * HOUR_H), Sense::click());
            let p = ui.painter_at(grid);
            for (i, d) in days.iter().enumerate() {
                let x = grid.left() + label_w + i as f32 * col_w;
                let rest = d.weekday() >= 5 || holidays::holiday(*d).is_some_and(|h| h.day_off);
                let bg = if *d == self.selected && days.len() > 1 { palette::PANEL } else if rest { WEEKEND_BG } else { palette::BG };
                p.rect_filled(Rect::from_min_size(egui::pos2(x, grid.top()), Vec2::new(col_w, grid.height())), 0.0, bg);
                p.line_segment([egui::pos2(x, grid.top()), egui::pos2(x, grid.bottom())], Stroke::new(1.0, palette::PANEL_2));
            }
            for h in 0..24 {
                let y = grid.top() + h as f32 * HOUR_H;
                p.line_segment([egui::pos2(grid.left() + label_w, y), egui::pos2(grid.right(), y)], Stroke::new(1.0, palette::PANEL_2));
                p.text(egui::pos2(grid.left() + label_w - 6.0, y + 2.0), Align2::RIGHT_TOP, format!("{h:02}:00"), FontId::proportional(11.0), palette::MUTED);
            }

            // Timed events: overlapping ones share the column side by side.
            let mut blocks: Vec<(Rect, usize, Date)> = Vec::new();
            for (c, d) in days.iter().enumerate() {
                let timed: Vec<(usize, &Event)> = self.store.day(*d).into_iter().filter(|(_, e)| e.time.is_some()).collect();
                let mut lane_end: Vec<u32> = Vec::new();
                let lanes: Vec<usize> = timed
                    .iter()
                    .map(|(_, e)| match lane_end.iter().position(|&end| end <= e.start_min()) {
                        Some(l) => {
                            lane_end[l] = e.end_min();
                            l
                        }
                        None => {
                            lane_end.push(e.end_min());
                            lane_end.len() - 1
                        }
                    })
                    .collect();
                let lane_w = (col_w - 6.0) / lane_end.len().max(1) as f32;
                let x0 = grid.left() + label_w + c as f32 * col_w + 3.0;
                for ((i, e), lane) in timed.iter().zip(lanes) {
                    let top = grid.top() + e.start_min() as f32 / 60.0 * HOUR_H;
                    let bottom = grid.top() + e.end_min() as f32 / 60.0 * HOUR_H;
                    let r = Rect::from_min_max(egui::pos2(x0 + lane as f32 * lane_w, top + 1.0), egui::pos2(x0 + (lane + 1) as f32 * lane_w - 2.0, bottom - 1.0));
                    p.rect_filled(r, 4.0, palette::ACCENT_DIM);
                    p.rect_filled(Rect::from_min_size(r.min, Vec2::new(3.0, r.height())), 2.0, palette::ACCENT);
                    let clip = p.with_clip_rect(r.shrink(2.0));
                    if r.height() >= 34.0 {
                        let t = e.time_label().unwrap_or_default();
                        clip.text(r.min + Vec2::new(7.0, 3.0), Align2::LEFT_TOP, t, FontId::proportional(11.0), palette::ACCENT_LIGHT);
                        let g = ui.fonts_mut(|f| f.layout_job(one_line(e.text.clone(), small.clone(), r.width() - 10.0, palette::FG)));
                        clip.galley(r.min + Vec2::new(7.0, 17.0), g, palette::FG);
                    } else {
                        // Short: start time and name on one line.
                        let t = format!("{} {}", e.time.map(fmt_time).unwrap_or_default(), e.text);
                        let g = ui.fonts_mut(|f| f.layout_job(one_line(t, small.clone(), r.width() - 10.0, palette::FG)));
                        clip.galley(r.min + Vec2::new(7.0, ((r.height() - 16.0) / 2.0).max(0.0)), g, palette::FG);
                    }
                    blocks.push((r, *i, *d));
                }
            }

            // Now line.
            if let Some(c) = days.iter().position(|d| *d == self.today) {
                let now = time::now_local();
                let y = grid.top() + (now.hour * 60 + now.minute) as f32 / 60.0 * HOUR_H;
                let x = grid.left() + label_w + c as f32 * col_w;
                p.line_segment([egui::pos2(x, y), egui::pos2(x + col_w, y)], Stroke::new(2.0, palette::DANGER));
                p.circle_filled(egui::pos2(x, y), 4.0, palette::DANGER);
            }

            let pos = resp.interact_pointer_pos();
            let at = |pos: Pos2| -> Option<(Date, (u32, u32))> {
                let c = ((pos.x - grid.left() - label_w) / col_w).floor();
                if c < 0.0 || c as usize >= days.len() {
                    return None;
                }
                let min = (((pos.y - grid.top()) / HOUR_H * 60.0) as u32 / 30 * 30).min(23 * 60 + 30);
                Some((days[c as usize], (min / 60, min % 60)))
            };
            if let Some(pos) = pos.filter(|_| resp.clicked() || resp.double_clicked()) {
                if let Some((r, i, d)) = blocks.iter().rev().find(|(r, _, _)| r.contains(pos)) {
                    let _ = r;
                    self.edit_event(*i, *d);
                } else if let Some((d, t)) = at(pos) {
                    self.select(d);
                    if resp.double_clicked() {
                        self.editing = Some(EditForm::new_on(d, Some(t)));
                    }
                }
            }
            if let Some(h) = resp.hover_pos() {
                if blocks.iter().any(|(r, _, _)| r.contains(h)) {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
            }
        });
    }

    fn day_panel(&mut self, ui: &mut egui::Ui) {
        let d = self.selected;
        ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
            ui.add_space(8.0);
            let w = ui.available_width();
            let field = ui.add(egui::TextEdit::singleline(&mut self.entry).id_salt(ENTRY_ID).hint_text(t("8:30 Fogorvos")).desired_width(w));
            if field.lost_focus() {
                if ui.input(|i| i.key_pressed(Key::Enter)) {
                    self.add_entry();
                    field.request_focus();
                } else if ui.input(|i| i.key_pressed(Key::Escape)) {
                    self.entry.clear();
                }
            }
            if std::mem::take(&mut self.focus_entry) {
                field.request_focus();
            }
            ui.horizontal(|ui| {
                ui.label(RichText::new(t("Gyors bevitel (Enter)")).size(theme::SMALL).color(palette::MUTED));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.small_button(t("Részletes…")).on_hover_text(t("Ismétlődés, emlékeztető, befejezés")).clicked() {
                        let mut f = EditForm::new_on(d, parse_time(self.entry.split(' ').next().unwrap_or("")));
                        if let Some((_, text)) = events::parse_entry(&self.entry) {
                            f.text = text;
                        }
                        self.entry.clear();
                        self.editing = Some(f);
                    }
                });
            });
            if let Some(e) = &self.store.error {
                ui.label(RichText::new(e).size(theme::SMALL).color(palette::DANGER));
            }
            ui.add_space(6.0);

            ui.with_layout(Layout::top_down(Align::Min), |ui| {
                ui.add_space(8.0);
                ui.label(RichText::new(day_title(d)).size(theme::HEADING).color(palette::FG));
                ui.label(RichText::new(locale::weekday(i18n::lang(), d.weekday())).color(palette::MUTED));
                if let Some(h) = holidays::holiday(d) {
                    let t = if h.day_off { tf("{0} · munkaszüneti nap", &[&h.name]) } else { h.name.to_string() };
                    ui.label(RichText::new(t).color(palette::ACCENT_LIGHT));
                }
                ui.add_space(10.0);
                let (mut edit, mut delete) = (None, None);
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    let items = self.store.day(d);
                    if items.is_empty() {
                        ui.label(RichText::new(t("Nincs esemény.")).color(palette::MUTED));
                    }
                    for (idx, e) in items {
                        let resp = egui::Frame::new()
                            .fill(palette::PANEL_2)
                            .corner_radius(4.0)
                            .inner_margin(egui::Margin { left: 10, right: 4, top: 4, bottom: 4 })
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    if let Some(t) = e.time_label() {
                                        ui.label(RichText::new(t).color(palette::ACCENT_LIGHT));
                                    }
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        let tip = if e.repeat.is_some() { t("Csak ez az alkalom törlése") } else { t("Törlés") };
                                        if ui.small_button("×").on_hover_text(tip).clicked() {
                                            delete = Some(idx);
                                        }
                                        if e.remind.is_some() {
                                            ui.label(RichText::new("⏰").color(palette::MUTED)).on_hover_text(remind_text(e.remind));
                                        }
                                        if e.repeat.is_some() {
                                            ui.label(RichText::new("↻").color(palette::MUTED)).on_hover_text(freq_text(e.repeat.as_ref().map(|r| r.freq)));
                                        }
                                        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                                            ui.add(egui::Label::new(RichText::new(&e.text).color(palette::FG)).truncate());
                                        });
                                    });
                                });
                            })
                            .response;
                        if resp.interact(Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && delete.is_none() {
                            edit = Some(idx);
                        }
                        ui.add_space(4.0);
                    }
                });
                if let Some(i) = delete {
                    self.store.remove_occurrence(i, d);
                } else if let Some(i) = edit {
                    self.edit_event(i, d);
                }
            });
        });
    }

    fn edit_dialog(&mut self, ctx: &egui::Context) {
        let Some(f) = self.editing.as_mut() else { return };
        let (mut save, mut cancel, mut delete_all, mut delete_one) = (false, false, false, false);
        let title = if f.uid.is_some() { t("Esemény szerkesztése") } else { t("Új esemény") };
        egui::Window::new(title)
            .frame(egui::Frame::window(&ctx.global_style()).fill(palette::PANEL))
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                egui::Grid::new("cal-edit").num_columns(2).spacing([10.0, 8.0]).show(ui, |ui| {
                    ui.label(t("Megnevezés"));
                    let r = ui.add(egui::TextEdit::singleline(&mut f.text).desired_width(260.0));
                    if std::mem::take(&mut f.focus) {
                        r.request_focus();
                    }
                    ui.end_row();
                    ui.label(t("Dátum"));
                    ui.add(egui::TextEdit::singleline(&mut f.date).hint_text(t("ÉÉÉÉ-HH-NN")).desired_width(110.0));
                    ui.end_row();
                    ui.label(t("Idő"));
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut f.all_day, t("Egész napos"));
                        if !f.all_day {
                            ui.add(egui::TextEdit::singleline(&mut f.start).hint_text("09:00").desired_width(64.0));
                            ui.label("–");
                            ui.add(egui::TextEdit::singleline(&mut f.end).hint_text("10:00").desired_width(64.0));
                        }
                    });
                    ui.end_row();
                    ui.label(t("Ismétlődés"));
                    ui.horizontal(|ui| {
                        egui::ComboBox::from_id_salt("cal-freq").selected_text(freq_text(f.freq)).show_ui(ui, |ui| {
                            for v in [None, Some(Freq::Daily), Some(Freq::Weekly), Some(Freq::Monthly), Some(Freq::Yearly)] {
                                ui.selectable_value(&mut f.freq, v, freq_text(v));
                            }
                        });
                        if let Some(freq) = f.freq {
                            ui.label(t("minden"));
                            ui.add(egui::DragValue::new(&mut f.interval).range(1..=99));
                            ui.label(match freq {
                                Freq::Daily => t(". napon"),
                                Freq::Weekly => t(". héten"),
                                Freq::Monthly => t(". hónapban"),
                                Freq::Yearly => t(". évben"),
                            });
                        }
                    });
                    ui.end_row();
                    if f.freq.is_some() {
                        ui.label(t("Vége"));
                        ui.horizontal(|ui| {
                            ui.checkbox(&mut f.until_on, t("eddig:"));
                            ui.add_enabled(f.until_on, egui::TextEdit::singleline(&mut f.until).hint_text(t("ÉÉÉÉ-HH-NN")).desired_width(110.0));
                        });
                        ui.end_row();
                    }
                    ui.label(t("Emlékeztető"));
                    egui::ComboBox::from_id_salt("cal-remind").selected_text(remind_text(f.remind)).show_ui(ui, |ui| {
                        for v in REMIND_CHOICES {
                            ui.selectable_value(&mut f.remind, v, remind_text(v));
                        }
                    });
                    ui.end_row();
                });
                if let Some(e) = f.error {
                    ui.label(RichText::new(e).color(palette::DANGER));
                }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.add(theme::primary_button(t("Mentés"))).clicked() {
                        save = true;
                    }
                    if ui.button(t("Mégse")).clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
                        cancel = true;
                    }
                    if f.uid.is_some() {
                        ui.separator();
                        let label = if f.freq.is_some() { t("Sorozat törlése") } else { t("Törlés") };
                        if ui.button(RichText::new(label).color(palette::DANGER)).clicked() {
                            delete_all = true;
                        }
                        if f.freq.is_some() && ui.button(t("Csak ez az alkalom")).on_hover_text(tf("Csak {0} törlése", &[&f.occurrence.iso()])).clicked() {
                            delete_one = true;
                        }
                    }
                });
            });
        if save {
            self.save_form();
        } else if cancel {
            self.editing = None;
        } else if delete_all || delete_one {
            if let Some(f) = self.editing.take() {
                if let Some(i) = f.uid.as_deref().and_then(|u| self.index_of(u)) {
                    if delete_one {
                        self.store.remove_occurrence(i, f.occurrence);
                    } else {
                        self.store.remove(i);
                    }
                }
            }
        }
    }
}

/// A single line cut with "…" at `width`.
fn one_line(text: String, font: FontId, width: f32, color: Color32) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::simple_singleline(text, font, color);
    job.wrap = egui::text::TextWrapping { max_width: width.max(1.0), max_rows: 1, break_anywhere: true, overflow_character: Some('…') };
    job
}

impl EguiApp for Calendar {
    fn settings_changed(&mut self) {
        sys::set_title(t("Naptár"));
    }

    fn new(_ctx: &egui::Context) -> Self {
        i18n::register(&CATALOGS);
        let now = time::now_local();
        sys::set_title(t("Naptár"));
        Calendar {
            store: Store::load(),
            view: View::Month,
            selected: now.date,
            today: now.date,
            entry: String::new(),
            focus_entry: true,
            editing: None,
            status: String::new(),
            sent_alarms: Vec::new(),
            scroll_to_morning: true,
            title_room: f32::INFINITY,
            picking: None,
            reading: None,
            exporting: None,
            writing: None,
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let now = time::now_local();
        self.today = now.date;
        self.sync_alarms(local_minutes(now.date, now.hour * 60 + now.minute));
        // Wake up for the next minute (reminders, the now line), even if idle or minimized.
        ctx.request_repaint_after(std::time::Duration::from_secs((60 - now.second as u64).max(1)));
        if self.poll_files() || self.picking.is_some() || self.reading.is_some() || self.exporting.is_some() || self.writing.is_some() {
            ctx.request_repaint();
        }
        if self.editing.is_none() {
            self.shortcuts(&ctx);
        }
        egui::Panel::right("cal-day").resizable(true).default_size(280.0).show(ui, |ui| self.day_panel(ui));
        egui::Panel::top("cal-head").show(ui, |ui| {
            ui.add_space(6.0);
            self.header(ui);
            ui.add_space(6.0);
        });
        if !self.status.is_empty() {
            egui::Panel::bottom("cal-status").show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(&self.status).size(theme::SMALL).color(palette::MUTED));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.small_button("×").clicked() {
                            self.status.clear();
                        }
                    });
                });
            });
        }
        egui::CentralPanel::default().frame(egui::Frame::new().fill(palette::BG)).show(ui, |ui| match self.view {
            View::Month => self.month_grid(ui),
            View::Week => {
                let mon = self.week_start();
                self.time_grid(ui, (0..7).map(|i| mon.add_days(i)).collect());
            }
            View::Day => self.time_grid(ui, vec![self.selected]),
        });
        self.edit_dialog(&ctx);
    }
}

fluxos_egui::egui_app!(Calendar);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles_follow_the_language() {
        i18n::register(&CATALOGS);
        i18n::set_lang(Lang::En);
        assert_eq!(month_title(Date::new(2026, 12, 1)), "December 2026");
        assert_eq!(week_title(Date::new(2026, 12, 7)), "7–13 Dec 2026");
        i18n::set_lang(Lang::De);
        assert_eq!(day_title(Date::new(2026, 12, 24)), "24. Dezember 2026");
        assert_eq!(holidays::holiday(Date::new(2026, 12, 24)).unwrap().name, "Heiligabend");
        i18n::set_lang(Lang::Hu);
    }

    #[test]
    fn every_text_is_translated() {
        let problems = i18n::check(std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/src")), &CATALOGS);
        assert!(problems.is_empty(), "{problems:#?}");
    }

    #[test]
    fn titles() {
        assert_eq!(month_title(Date::new(2026, 12, 1)), "2026. december");
        assert_eq!(day_title(Date::new(2026, 12, 24)), "2026. december 24.");
        assert_eq!(week_title(Date::new(2026, 12, 7)), "2026. dec. 7–13.");
        assert_eq!(week_title(Date::new(2026, 11, 30)), "2026. nov. 30. – dec. 6.");
        assert_eq!(week_title(Date::new(2026, 12, 28)), "2026. dec. 28. – 2027. jan. 3.");
        assert_eq!(remind_text(Some(15)), "15 perc előtte");
        assert_eq!(remind_text(Some(1440)), "1 nap előtte");
    }

    #[test]
    fn steps_follow_the_view() {
        let ctx = egui::Context::default();
        let mut c = Calendar::new(&ctx);
        c.select(Date::new(2027, 1, 31));
        assert_eq!(c.month(), Date::new(2027, 1, 1));
        c.step(1);
        assert_eq!(c.selected, Date::new(2027, 2, 28), "month view: next month, clamped");
        c.view = View::Week;
        c.step(-1);
        assert_eq!(c.selected, Date::new(2027, 2, 21));
        assert_eq!(c.week_start(), Date::new(2027, 2, 15), "weeks start on Monday");
        c.view = View::Day;
        c.step(1);
        assert_eq!(c.selected, Date::new(2027, 2, 22));
    }

    #[test]
    fn quick_entry_adds() {
        let ctx = egui::Context::default();
        let mut c = Calendar::new(&ctx);
        c.select(Date::new(2027, 1, 31));
        c.entry = "9:00 Leltár".into();
        c.add_entry();
        assert!(c.entry.is_empty());
        assert_eq!(c.store.day(Date::new(2027, 1, 31))[0].1.label(), "09:00 Leltár");
        c.entry = "   ".into();
        c.add_entry();
        assert_eq!(c.entry, "   ", "an empty entry is kept for editing, nothing is added");
    }

    #[test]
    fn edit_form_validates_and_saves() {
        let ctx = egui::Context::default();
        let mut c = Calendar::new(&ctx);
        let day = Date::new(2026, 12, 14);
        let mut f = EditForm::new_on(day, Some((9, 0)));
        f.text = "Fogorvos".into();
        f.end = "08:00".into();
        c.editing = Some(f.clone());
        assert!(!c.save_form());
        assert_eq!(c.editing.as_ref().unwrap().error, Some("A befejezés legyen a kezdés után."));

        f.end = "10:30".into();
        f.freq = Some(Freq::Weekly);
        f.until_on = true;
        f.until = "2026-12-01".into();
        c.editing = Some(f.clone());
        assert!(!c.save_form(), "series ending before it starts");

        f.until = "2027-01-31".into();
        f.remind = Some(30);
        c.editing = Some(f);
        assert!(c.save_form());
        assert!(c.editing.is_none());
        let (i, e) = c.store.day(Date::new(2026, 12, 21))[0];
        assert_eq!((e.time, e.end, e.remind), (Some((9, 0)), Some((10, 30)), Some(30)));

        // Editing keeps the uid (replaces) and the exceptions.
        c.store.remove_occurrence(i, Date::new(2026, 12, 28));
        c.edit_event(i, Date::new(2026, 12, 21));
        c.editing.as_mut().unwrap().text = "Fogorvos (Dr. Kiss)".into();
        assert!(c.save_form());
        assert_eq!(c.store.events.len(), 1);
        assert!(c.store.day(Date::new(2026, 12, 28)).is_empty(), "exception kept");
        assert_eq!(c.store.day(Date::new(2027, 1, 4))[0].1.text, "Fogorvos (Dr. Kiss)");

        let mut bad = EditForm::new_on(day, None);
        bad.text = "x".into();
        bad.date = "2026-13-01".into();
        assert_eq!(bad.to_event().unwrap_err(), "A dátum formája: ÉÉÉÉ-HH-NN.");
    }

    #[test]
    fn reminders_become_host_alarms() {
        let ctx = egui::Context::default();
        let mut c = Calendar::new(&ctx);
        let day = Date::new(2026, 12, 14);
        let mut e = Event::new(day, Some((9, 0)), "Fogorvos");
        e.remind = Some(15);
        c.store.put(e);
        let uid = c.store.events.iter().find(|x| x.text == "Fogorvos").unwrap().uid.clone();
        let mut weekly = Event::new(day, None, "Torna");
        weekly.remind = Some(1440);
        weekly.repeat = Some(Repeat { freq: Freq::Weekly, interval: 1, until: None, except: Default::default() });
        c.store.put(weekly);
        c.sync_alarms(local_minutes(day, 8 * 60));
        let a = sys::test_alarms();
        let dentist = a.iter().find(|x| x.2 == "Fogorvos").expect("dentist alarm");
        assert_eq!((dentist.0.as_str(), dentist.1.as_str()), (format!("{uid}@2026-12-14").as_str(), "2026-12-14T08:45"));
        // A weekly all-day event a day before: the next weeks within the window, not today's (already past).
        let gym: Vec<_> = a.iter().filter(|x| x.2 == "Torna").map(|x| x.1.clone()).collect();
        assert_eq!(gym.first().map(String::as_str), Some("2026-12-20T08:00"), "{gym:?}");
        assert_eq!(gym.len(), 8, "{gym:?}");
        // Nothing changed: nothing is sent again; a deleted event's alarm goes.
        c.sync_alarms(local_minutes(day, 8 * 60 + 1));
        assert_eq!(sys::test_alarms(), a);
        c.store.remove(c.index_of(&uid).unwrap());
        c.sync_alarms(local_minutes(day, 8 * 60 + 2));
        assert!(!sys::test_alarms().iter().any(|x| x.2 == "Fogorvos"));
        assert!(sys::test_take_notifications().is_empty(), "the Calendar no longer notifies by itself");
    }

    #[test]
    fn import_reports() {
        let ctx = egui::Context::default();
        let mut c = Calendar::new(&ctx);
        let ics = "BEGIN:VEVENT\nUID:u1\nDTSTART;VALUE=DATE:20261224\nSUMMARY:Szenteste\nEND:VEVENT\n\
BEGIN:VEVENT\nUID:u2\nDTSTART:20261201T080000\nRRULE:FREQ=WEEKLY;BYDAY=MO,WE\nSUMMARY:Torna\nEND:VEVENT\n";
        c.import_text(ics);
        assert_eq!(c.status, "2 esemény importálva, 1 ismétlődése egyszerűsítve");
        c.import_text(ics);
        assert_eq!(c.status, "0 esemény importálva, 2 már megvolt, 1 ismétlődése egyszerűsítve");
        assert_eq!(c.store.events.len(), 2);
    }
}
