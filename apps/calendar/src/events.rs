//! Events and their storage format. Events live in the app's private
//! `data/calendar/events.tsv`, one per line, tab-separated:
//!
//! `date  time  text  end  repeat  remind  uid`
//!
//! The first three columns are the v1 format (`YYYY-MM-DD`, `HH:MM` or empty,
//! text), so old files load unchanged; the rest may be missing or empty.
//! - `end`: `HH:MM`, the same day (only with a start time)
//! - `repeat`: `<D|W|M|Y><interval>;<until or empty>;<excluded dates, comma-separated>`
//! - `remind`: minutes before the start (all-day events: before 08:00)
//! - `uid`: stable id (for .ics round trips)

use fluxos_egui::{t, tf};
use fluxos_egui::data;
use fluxos_egui::time::{days_in_month, Date};

pub const FILE: &str = "events.tsv";
/// All-day events are reminded relative to this time of day (minutes).
pub const ALL_DAY_REMIND_AT: u32 = 8 * 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Freq {
    Daily,
    Weekly,
    Monthly,
    Yearly,
}

impl Freq {
    fn letter(self) -> char {
        match self {
            Freq::Daily => 'D',
            Freq::Weekly => 'W',
            Freq::Monthly => 'M',
            Freq::Yearly => 'Y',
        }
    }
    fn from_letter(c: char) -> Option<Self> {
        Some(match c {
            'D' => Freq::Daily,
            'W' => Freq::Weekly,
            'M' => Freq::Monthly,
            'Y' => Freq::Yearly,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Repeat {
    pub freq: Freq,
    /// Every `interval`-th day/week/month/year (at least 1).
    pub interval: u32,
    /// Last day an occurrence may fall on.
    pub until: Option<Date>,
    /// Single occurrences removed from the series.
    pub except: Vec<Date>,
}

impl Repeat {
    pub fn new(freq: Freq) -> Self {
        Repeat { freq, interval: 1, until: None, except: Vec::new() }
    }

    fn encode(&self) -> String {
        let until = self.until.map(Date::iso).unwrap_or_default();
        let except: Vec<String> = self.except.iter().map(|d| d.iso()).collect();
        format!("{}{};{};{}", self.freq.letter(), self.interval.max(1), until, except.join(","))
    }

    fn decode(s: &str) -> Option<Self> {
        let mut parts = s.split(';');
        let head = parts.next()?;
        let freq = Freq::from_letter(head.chars().next()?)?;
        let interval = head[1..].parse().unwrap_or(1u32).max(1);
        let until = parts.next().and_then(|u| Date::parse_iso(u.trim()));
        let except = parts.next().unwrap_or("").split(',').filter_map(|d| Date::parse_iso(d.trim())).collect();
        Some(Repeat { freq, interval, until, except })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    pub uid: String,
    /// The (first) day.
    pub date: Date,
    pub time: Option<(u32, u32)>,
    pub end: Option<(u32, u32)>,
    pub text: String,
    pub repeat: Option<Repeat>,
    /// Minutes before the start.
    pub remind: Option<u32>,
}

pub fn fmt_time((h, m): (u32, u32)) -> String {
    format!("{h:02}:{m:02}")
}

impl Event {
    pub fn new(date: Date, time: Option<(u32, u32)>, text: impl Into<String>) -> Self {
        Event { uid: String::new(), date, time, end: None, text: text.into(), repeat: None, remind: None }
    }

    pub fn time_label(&self) -> Option<String> {
        let start = fmt_time(self.time?);
        Some(match self.end {
            Some(e) => format!("{start}–{}", fmt_time(e)),
            None => start,
        })
    }

    /// Short label for month cells: start time and text.
    pub fn label(&self) -> String {
        match self.time {
            Some(t) => format!("{} {}", fmt_time(t), self.text),
            None => self.text.clone(),
        }
    }

    /// Minutes from midnight to the start (all-day: 0).
    pub fn start_min(&self) -> u32 {
        self.time.map_or(0, |(h, m)| h * 60 + m)
    }

    /// Minutes from midnight to the end (timed events without an end: 60 minutes).
    pub fn end_min(&self) -> u32 {
        match (self.time, self.end) {
            (Some(_), Some((h, m))) => (h * 60 + m).max(self.start_min() + 15),
            (Some(_), None) => self.start_min() + 60,
            _ => 24 * 60,
        }
        .min(24 * 60)
    }

    /// Whether an occurrence falls on `d`.
    pub fn occurs_on(&self, d: Date) -> bool {
        let Some(r) = &self.repeat else { return d == self.date };
        if d < self.date || r.until.is_some_and(|u| d > u) || r.except.contains(&d) {
            return false;
        }
        let n = r.interval.max(1) as i64;
        let s = self.date;
        match r.freq {
            Freq::Daily => (d.to_days() - s.to_days()) % n == 0,
            Freq::Weekly => (d.to_days() - s.to_days()) % (7 * n) == 0,
            Freq::Monthly => {
                let months = (d.year - s.year) as i64 * 12 + d.month as i64 - s.month as i64;
                d.day == s.day && months % n == 0
            }
            Freq::Yearly => d.month == s.month && d.day == s.day && (d.year - s.year) as i64 % n == 0,
        }
    }

    /// The `count`-th occurrence of the rule (1 = the first), for turning an
    /// .ics COUNT into an end date. As in RFC 5545, excluded dates still count.
    pub fn nth_occurrence(&self, count: u32) -> Option<Date> {
        let r = self.repeat.as_ref()?;
        let n = r.interval.max(1) as i32;
        let mut found = 0;
        for k in 0..20_000 {
            let d = match r.freq {
                Freq::Daily => self.date.add_days(k as i64 * n as i64),
                Freq::Weekly => self.date.add_days(k as i64 * 7 * n as i64),
                Freq::Monthly => {
                    let m = self.date.add_months(k * n);
                    if self.date.day > days_in_month(m.year, m.month) {
                        continue; // no 31st in this month: no occurrence
                    }
                    Date::new(m.year, m.month, self.date.day)
                }
                Freq::Yearly => {
                    let y = self.date.year + k * n;
                    if self.date.day > days_in_month(y, self.date.month) {
                        continue;
                    }
                    Date::new(y, self.date.month, self.date.day)
                }
            };
            found += 1;
            if found == count {
                return Some(d);
            }
        }
        None
    }

    fn to_line(&self) -> String {
        let clean = |s: &str| -> String { s.chars().map(|c| if c == '\t' || c == '\n' || c == '\r' { ' ' } else { c }).collect() };
        format!(
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
            self.date.iso(),
            self.time.map(fmt_time).unwrap_or_default(),
            clean(&self.text),
            self.end.filter(|_| self.time.is_some()).map(fmt_time).unwrap_or_default(),
            self.repeat.as_ref().map(Repeat::encode).unwrap_or_default(),
            self.remind.map(|m| m.to_string()).unwrap_or_default(),
            clean(&self.uid),
        )
    }

    fn from_line(line: &str) -> Option<Self> {
        let cols: Vec<&str> = line.split('\t').collect();
        let date = Date::parse_iso(cols.first()?.trim())?;
        let time = parse_time(cols.get(1).copied().unwrap_or(""));
        let text = cols.get(2).copied().unwrap_or("").trim().to_string();
        if text.is_empty() {
            return None;
        }
        let col = |i: usize| cols.get(i).map(|s| s.trim()).filter(|s| !s.is_empty());
        Some(Event {
            date,
            time,
            end: col(3).and_then(parse_time).filter(|_| time.is_some()),
            text,
            repeat: col(4).and_then(Repeat::decode),
            remind: col(5).and_then(|m| m.parse().ok()),
            uid: col(6).unwrap_or("").to_string(),
        })
    }
}

pub fn parse_events(s: &str) -> Vec<Event> {
    s.lines().filter_map(Event::from_line).collect()
}

pub fn serialize_events(events: &[Event]) -> String {
    events.iter().map(Event::to_line).collect()
}

pub fn parse_time(s: &str) -> Option<(u32, u32)> {
    let (h, m) = s.trim().split_once(':')?;
    let (h, m): (u32, u32) = (h.parse().ok()?, m.parse().ok()?);
    (h < 24 && m < 60).then_some((h, m))
}

/// "8:30 Fogorvos" → (Some((8,30)), "Fogorvos"); "Szülinap" → (None, "Szülinap").
pub fn parse_entry(s: &str) -> Option<(Option<(u32, u32)>, String)> {
    let s = s.trim();
    if s.is_empty() {
        return None;
    }
    if let Some((first, rest)) = s.split_once(' ') {
        if let Some(t) = parse_time(first) {
            let rest = rest.trim();
            return (!rest.is_empty()).then(|| (Some(t), rest.to_string()));
        }
    }
    Some((None, s.to_string()))
}

/// A reminder that became due.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Due {
    pub uid: String,
    pub day: Date,
    /// When the reminder fires (local minutes since 1970, see [`local_minutes`]).
    pub fire: i64,
    pub title: String,
    pub body: String,
}

/// Local time as minutes since 1970-01-01 00:00.
pub fn local_minutes(d: Date, minute_of_day: u32) -> i64 {
    d.to_days() * 1440 + minute_of_day as i64
}

/// The event list with load/save to the private data folder.
#[derive(Default)]
pub struct Store {
    pub events: Vec<Event>,
    pub error: Option<String>,
    seq: u64,
}

impl Store {
    pub fn load() -> Self {
        let mut s = Store { events: data::read_string(FILE).map(|s| parse_events(&s)).unwrap_or_default(), error: None, seq: 0 };
        // v1 events have no uid yet: give them one, so .ics export stays stable.
        if s.events.iter().any(|e| e.uid.is_empty()) {
            for i in 0..s.events.len() {
                if s.events[i].uid.is_empty() {
                    s.events[i].uid = s.new_uid();
                }
            }
            s.save();
        }
        s
    }

    fn new_uid(&mut self) -> String {
        self.seq += 1;
        format!("{:x}-{:x}@fluxos", fluxos_egui::sys::now_ms() as u64, self.seq)
    }

    fn save(&mut self) {
        self.error = data::write(FILE, serialize_events(&self.events).as_bytes())
            .err()
            .map(|e| tf("Mentési hiba: {0}", &[&format!("{e:?}")]));
    }

    /// Adds an entry ("8:30 Fogorvos") on a day; false if the entry is empty.
    pub fn add(&mut self, date: Date, entry: &str) -> bool {
        let Some((time, text)) = parse_entry(entry) else { return false };
        self.put(Event::new(date, time, text));
        true
    }

    /// Adds a new event or replaces the one with the same uid.
    pub fn put(&mut self, mut e: Event) {
        if e.uid.is_empty() {
            e.uid = self.new_uid();
        }
        if e.time.is_none() {
            e.end = None;
        }
        e.text = e.text.chars().map(|c| if c == '\t' || c == '\n' || c == '\r' { ' ' } else { c }).collect();
        match self.events.iter_mut().find(|x| x.uid == e.uid) {
            Some(x) => *x = e,
            None => self.events.push(e),
        }
        self.save();
    }

    /// Removes an event with all its occurrences.
    pub fn remove(&mut self, index: usize) {
        if index < self.events.len() {
            self.events.remove(index);
            self.save();
        }
    }

    /// Removes one occurrence; a single (non-repeating) event goes entirely.
    pub fn remove_occurrence(&mut self, index: usize, day: Date) {
        let Some(e) = self.events.get_mut(index) else { return };
        match e.repeat.as_mut() {
            Some(r) => {
                if !r.except.contains(&day) {
                    r.except.push(day);
                    r.except.sort();
                }
                self.save();
            }
            None => self.remove(index),
        }
    }

    /// Adds imported events, skipping uids already present. Returns how many were added.
    pub fn import(&mut self, events: Vec<Event>) -> usize {
        let mut n = 0;
        for e in events {
            if !e.uid.is_empty() && self.events.iter().any(|x| x.uid == e.uid) {
                continue;
            }
            let mut e = e;
            if e.uid.is_empty() {
                e.uid = self.new_uid();
            }
            self.events.push(e);
            n += 1;
        }
        if n > 0 {
            self.save();
        }
        n
    }

    /// Occurrences on one day with their indices, all-day first, then by time.
    pub fn day(&self, d: Date) -> Vec<(usize, &Event)> {
        let mut v: Vec<(usize, &Event)> = self.events.iter().enumerate().filter(|(_, e)| e.occurs_on(d)).collect();
        v.sort_by_key(|(_, e)| (e.time.is_some(), e.start_min(), e.end_min()));
        v
    }

    /// Reminders due in the local-time window (after `from`, up to `to`], in minutes
    /// since 1970 (see [`local_minutes`]).
    pub fn due(&self, from: i64, to: i64) -> Vec<Due> {
        let mut out = Vec::new();
        if to <= from {
            return out;
        }
        for e in &self.events {
            let Some(before) = e.remind else { continue };
            let at = if e.time.is_some() { e.start_min() } else { ALL_DAY_REMIND_AT };
            // Occurrence days whose reminder time can fall into the window.
            let first = Date::from_days((from + before as i64 - at as i64).div_euclid(1440));
            let last = Date::from_days((to + before as i64 - at as i64).div_euclid(1440));
            let mut d = first;
            while d <= last {
                let fire = local_minutes(d, at) - before as i64;
                if fire > from && fire <= to && e.occurs_on(d) {
                    let when = match e.time_label() {
                        Some(t) => t,
                        None => t("egész nap").into(),
                    };
                    let rel = if before == 0 { String::new() } else { tf(" ({0} múlva)", &[&minutes_text(before)]) };
                    out.push(Due { uid: e.uid.clone(), day: d, fire, title: e.text.clone(), body: format!("{} {when}{rel}", fluxos_egui::locale::date_numeric(fluxos_egui::i18n::lang(), d)) });
                }
                d = d.add_days(1);
            }
        }
        out
    }
}

/// "15 perc", "1 óra", "1 nap" …
pub fn minutes_text(m: u32) -> String {
    match m {
        m if m % 1440 == 0 => tf("{0} nap", &[&(m / 1440)]),
        m if m % 60 == 0 => tf("{0} óra", &[&(m / 60)]),
        m => tf("{0} perc", &[&m]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(y: i32, m: u32, day: u32) -> Date {
        Date::new(y, m, day)
    }

    #[test]
    fn entry_parsing() {
        assert_eq!(parse_entry("8:30 Fogorvos"), Some((Some((8, 30)), "Fogorvos".into())));
        assert_eq!(parse_entry("Szülinap"), Some((None, "Szülinap".into())));
        assert_eq!(parse_entry("25:00 Rossz idő"), Some((None, "25:00 Rossz idő".into())));
        assert_eq!(parse_entry("10:00"), Some((None, "10:00".into())));
        assert_eq!(parse_entry("   "), None);
    }

    #[test]
    fn v1_lines_still_load_and_new_columns_roundtrip() {
        let v1 = "2026-12-24\t\tSzenteste\n2026-12-10\t14:00\tKoha meeting\nrossz sor\n";
        let ev = parse_events(v1);
        assert_eq!(ev.len(), 2);
        assert_eq!((ev[1].time, ev[1].end, &ev[1].repeat, ev[1].remind), (Some((14, 0)), None, &None, None));

        let mut e = Event::new(d(2026, 1, 31), Some((9, 0)), "Havi zárás");
        e.end = Some((10, 30));
        e.repeat = Some(Repeat { freq: Freq::Monthly, interval: 2, until: Some(d(2027, 1, 1)), except: vec![d(2026, 3, 31)] });
        e.remind = Some(15);
        e.uid = "abc@fluxos".into();
        let line = serialize_events(std::slice::from_ref(&e));
        assert_eq!(line, "2026-01-31\t09:00\tHavi zárás\t10:30\tM2;2027-01-01;2026-03-31\t15\tabc@fluxos\n");
        assert_eq!(parse_events(&line), vec![e]);
    }

    #[test]
    fn recurrence_rules() {
        let mut e = Event::new(d(2026, 12, 10), None, "x");
        assert!(e.occurs_on(d(2026, 12, 10)) && !e.occurs_on(d(2026, 12, 11)));

        e.repeat = Some(Repeat { interval: 2, ..Repeat::new(Freq::Daily) });
        assert!(e.occurs_on(d(2026, 12, 12)) && !e.occurs_on(d(2026, 12, 11)) && !e.occurs_on(d(2026, 12, 8)));

        e.repeat = Some(Repeat { until: Some(d(2026, 12, 31)), except: vec![d(2026, 12, 24)], ..Repeat::new(Freq::Weekly) });
        assert!(e.occurs_on(d(2026, 12, 17)));
        assert!(!e.occurs_on(d(2026, 12, 24)), "excluded occurrence");
        assert!(e.occurs_on(d(2026, 12, 31)));
        assert!(!e.occurs_on(d(2027, 1, 7)), "after until");

        let mut m = Event::new(d(2026, 1, 31), None, "havi");
        m.repeat = Some(Repeat::new(Freq::Monthly));
        assert!(m.occurs_on(d(2026, 3, 31)) && !m.occurs_on(d(2026, 2, 28)) && !m.occurs_on(d(2026, 4, 30)), "no 31st: skipped");

        let mut y = Event::new(d(2024, 2, 29), None, "szökőnap");
        y.repeat = Some(Repeat::new(Freq::Yearly));
        assert!(y.occurs_on(d(2028, 2, 29)) && !y.occurs_on(d(2025, 2, 28)));
        assert_eq!(y.nth_occurrence(2), Some(d(2028, 2, 29)));
        assert_eq!(m.nth_occurrence(3), Some(d(2026, 5, 31)), "Jan, Mar, May");
    }

    #[test]
    fn store_put_remove_occurrence_and_day_order() {
        let mut s = Store::load();
        let day = d(2026, 12, 24);
        assert!(s.add(day, "18:00 Vacsora\tcsaláddal"));
        assert!(s.add(day, "Ajándékok"));
        assert!(!s.add(day, "  "));
        let mut weekly = Event::new(d(2026, 12, 3), Some((9, 0)), "Kávé");
        weekly.repeat = Some(Repeat::new(Freq::Weekly));
        s.put(weekly);
        let labels: Vec<String> = s.day(day).iter().map(|(_, e)| e.label()).collect();
        assert_eq!(labels, vec!["Ajándékok", "09:00 Kávé", "18:00 Vacsora családdal"], "all-day first, then by time");

        let reloaded = Store::load();
        assert_eq!(reloaded.events.len(), 3);
        assert!(reloaded.events.iter().all(|e| !e.uid.is_empty()), "every event has a uid");

        let (i, _) = s.day(day)[1];
        s.remove_occurrence(i, day);
        assert_eq!(s.day(day).len(), 2, "this week's coffee is gone");
        assert_eq!(s.day(d(2026, 12, 31)).len(), 1, "next week's stays");

        let mut changed = s.events[i].clone();
        changed.text = "Tea".into();
        s.put(changed);
        assert_eq!(s.events.len(), 3, "same uid: replaced, not added");
        assert_eq!(Store::load().day(d(2026, 12, 31))[0].1.text, "Tea");
    }

    #[test]
    fn v1_file_gets_uids_once() {
        data::write(FILE, b"2026-12-24\t\tSzenteste\n").unwrap();
        let a = Store::load();
        let b = Store::load();
        assert_eq!(a.events[0].uid, b.events[0].uid, "written back, stable");
    }

    #[test]
    fn reminders_fire_once_in_their_window() {
        let mut s = Store::load();
        let mut e = Event::new(d(2026, 12, 14), Some((9, 0)), "Fogorvos");
        e.remind = Some(30);
        e.repeat = Some(Repeat::new(Freq::Weekly));
        s.put(e);
        let mut allday = Event::new(d(2026, 12, 15), None, "Szülinap");
        allday.remind = Some(1440);
        s.put(allday);

        let at = |day: Date, h: u32, m: u32| local_minutes(day, h * 60 + m);
        let due = s.due(at(d(2026, 12, 14), 8, 29), at(d(2026, 12, 14), 8, 30));
        assert_eq!(due.len(), 1);
        assert_eq!(due[0].title, "Fogorvos");
        assert!(due[0].body.contains("09:00") && due[0].body.contains("30 perc"), "{}", due[0].body);
        assert!(s.due(at(d(2026, 12, 14), 8, 30), at(d(2026, 12, 14), 8, 31)).is_empty(), "not twice");
        assert_eq!(s.due(at(d(2026, 12, 21), 8, 0), at(d(2026, 12, 21), 8, 45)).len(), 1, "next week too");
        // All-day, one day before 08:00 → 2026-12-14 08:00.
        let all = s.due(at(d(2026, 12, 14), 7, 59), at(d(2026, 12, 14), 8, 0));
        assert_eq!(all.iter().map(|x| x.title.as_str()).collect::<Vec<_>>(), vec!["Szülinap"]);
        assert_eq!(minutes_text(90), "90 perc");
        assert_eq!(minutes_text(120), "2 óra");
    }
}
