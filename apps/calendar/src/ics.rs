//! iCalendar (.ics, RFC 5545) import and export for the subset Naptár keeps:
//! single-day events, all-day or with start/end times, DAILY/WEEKLY/MONTHLY/
//! YEARLY repeats with INTERVAL, UNTIL or COUNT and EXDATE, and one reminder.
//! Anything richer is simplified, and the report says how many.

use crate::events::{Event, Freq, Repeat};
use fluxos_egui::time::Date;

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct ImportReport {
    pub events: usize,
    /// Repeat rules beyond the subset: imported as their first occurrence.
    pub simplified: usize,
    /// Changed single occurrences (RECURRENCE-ID) and events without a start.
    pub skipped: usize,
}

/// Unfolds lines (a line starting with space or tab continues the previous one).
fn unfold(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for raw in text.split('\n') {
        let line = raw.strip_suffix('\r').unwrap_or(raw);
        if let Some(rest) = line.strip_prefix(' ').or_else(|| line.strip_prefix('\t')) {
            if let Some(last) = out.last_mut() {
                last.push_str(rest);
                continue;
            }
        }
        out.push(line.to_string());
    }
    out
}

/// One content line: (NAME, parameters, VALUE).
type Prop = (String, Vec<(String, String)>, String);

/// `NAME;PARAM=x:VALUE` → (NAME, params, VALUE). Colons inside quoted params are skipped.
fn split_prop(line: &str) -> Option<Prop> {
    let mut quoted = false;
    let colon = line.char_indices().find(|&(_, c)| {
        if c == '"' {
            quoted = !quoted;
        }
        c == ':' && !quoted
    })?;
    let (head, value) = (&line[..colon.0], &line[colon.0 + 1..]);
    let mut parts = head.split(';');
    let name = parts.next()?.to_ascii_uppercase();
    let params = parts
        .filter_map(|p| p.split_once('=').map(|(k, v)| (k.to_ascii_uppercase(), v.trim_matches('"').to_string())))
        .collect();
    Some((name, params, value.to_string()))
}

fn unescape(s: &str) -> String {
    let mut out = String::new();
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c == '\\' {
            match it.next() {
                Some('n' | 'N') => out.push(' '),
                Some(o) => out.push(o),
                None => {}
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace(';', "\\;").replace(',', "\\,").replace('\n', "\\n")
}

/// A DATE or DATE-TIME value: (date, time of day). UTC times ("…Z") are moved
/// by `utc_offset_min` to local time.
fn parse_dt(v: &str, utc_offset_min: i32) -> Option<(Date, Option<(u32, u32)>)> {
    let v = v.trim();
    let num = |s: &str| s.parse::<u32>().ok();
    let date = Date::new(v.get(0..4)?.parse().ok()?, num(v.get(4..6)?)?, num(v.get(6..8)?)?);
    Date::parse_iso(&date.iso())?; // validates month/day
    let Some(t) = v.get(8..).filter(|t| t.starts_with('T')) else { return Some((date, None)) };
    let (h, m) = (num(t.get(1..3)?)?, num(t.get(3..5)?)?);
    if h > 23 || m > 59 {
        return None;
    }
    if t.ends_with('Z') {
        let local = date.to_days() * 1440 + (h * 60 + m) as i64 + utc_offset_min as i64;
        let (days, mins) = (local.div_euclid(1440), local.rem_euclid(1440) as u32);
        return Some((Date::from_days(days), Some((mins / 60, mins % 60))));
    }
    Some((date, Some((h, m))))
}

/// `-PT15M`, `-PT1H`, `-P1D`, `-P1DT2H` → minutes (only "before the start").
fn parse_trigger(v: &str) -> Option<u32> {
    let v = v.trim();
    let rest = v.strip_prefix("-P").or_else(|| (v == "PT0S" || v == "P0D").then_some(""))?;
    let (mut total, mut num, mut in_time) = (0u32, 0u32, false);
    for c in rest.chars() {
        match c {
            '0'..='9' => num = num * 10 + c.to_digit(10)?,
            'T' => in_time = true,
            'W' => (total, num) = (total + num * 7 * 1440, 0),
            'D' => (total, num) = (total + num * 1440, 0),
            'H' if in_time => (total, num) = (total + num * 60, 0),
            'M' if in_time => (total, num) = (total + num, 0),
            'S' if in_time => num = 0,
            _ => return None,
        }
    }
    Some(total)
}

/// `PT1H30M` → minutes.
fn parse_duration(v: &str) -> Option<u32> {
    parse_trigger(&format!("-{}", v.trim().trim_start_matches('+')))
}

const WEEKDAYS: [&str; 7] = ["MO", "TU", "WE", "TH", "FR", "SA", "SU"];

/// RRULE → Repeat, or None if it needs more than the subset (simplified).
fn parse_rrule(v: &str, start: Date, utc: i32) -> Result<Repeat, ()> {
    let mut r = Repeat::new(Freq::Daily);
    let (mut freq, mut count) = (None, None);
    for part in v.split(';') {
        let (k, val) = part.split_once('=').ok_or(())?;
        match k.to_ascii_uppercase().as_str() {
            "FREQ" => {
                freq = Some(match val.to_ascii_uppercase().as_str() {
                    "DAILY" => Freq::Daily,
                    "WEEKLY" => Freq::Weekly,
                    "MONTHLY" => Freq::Monthly,
                    "YEARLY" => Freq::Yearly,
                    _ => return Err(()),
                })
            }
            "INTERVAL" => r.interval = val.parse().map_err(|_| ())?,
            "UNTIL" => r.until = Some(parse_dt(val, utc).ok_or(())?.0),
            "COUNT" => count = Some(val.parse::<u32>().map_err(|_| ())?),
            "WKST" => {}
            // Parts that only repeat what the start already says are fine.
            "BYDAY" if val.eq_ignore_ascii_case(WEEKDAYS[start.weekday() as usize]) => {}
            "BYMONTHDAY" if val.parse() == Ok(start.day) => {}
            "BYMONTH" if val.parse() == Ok(start.month) => {}
            _ => return Err(()),
        }
    }
    r.freq = freq.ok_or(())?;
    r.interval = r.interval.max(1);
    if let Some(n) = count {
        let probe = Event { repeat: Some(r.clone()), ..Event::new(start, None, "") };
        r.until = probe.nth_occurrence(n.max(1));
    }
    Ok(r)
}

pub fn parse(text: &str, utc_offset_min: i32) -> (Vec<Event>, ImportReport) {
    let mut events = Vec::new();
    let mut report = ImportReport::default();
    let mut cur: Option<Vec<Prop>> = None;
    let mut alarm: Option<Option<u32>> = None;
    let mut remind: Option<u32> = None;
    for line in unfold(text) {
        let Some((name, params, value)) = split_prop(&line) else { continue };
        match (name.as_str(), value.to_ascii_uppercase().as_str()) {
            ("BEGIN", "VEVENT") => {
                cur = Some(Vec::new());
                remind = None;
            }
            ("BEGIN", "VALARM") if cur.is_some() => alarm = Some(None),
            ("END", "VALARM") => {
                if let Some(Some(m)) = alarm.take() {
                    remind = Some(remind.map_or(m, |r: u32| r.max(m)));
                }
            }
            ("END", "VEVENT") => {
                if let Some(props) = cur.take() {
                    match build(&props, remind, utc_offset_min) {
                        Some((e, simplified)) => {
                            report.events += 1;
                            report.simplified += simplified as usize;
                            events.push(e);
                        }
                        None => report.skipped += 1,
                    }
                }
            }
            _ => {
                if let Some(a) = alarm.as_mut() {
                    let related_end = params.iter().any(|(k, v)| k == "RELATED" && v.eq_ignore_ascii_case("END"));
                    if name == "TRIGGER" && !related_end {
                        *a = parse_trigger(&value);
                    }
                } else if let Some(props) = cur.as_mut() {
                    props.push((name, params, value));
                }
            }
        }
    }
    (events, report)
}

fn build(props: &[Prop], remind: Option<u32>, utc: i32) -> Option<(Event, bool)> {
    let get = |n: &str| props.iter().find(|(k, _, _)| k == n);
    if get("RECURRENCE-ID").is_some() {
        return None; // a changed single occurrence: the series is imported as it is
    }
    let (date, time) = parse_dt(&get("DTSTART")?.2, utc)?;
    let mut e = Event::new(date, time, unescape(get("SUMMARY").map_or("", |p| p.2.as_str())).trim().to_string());
    if e.text.is_empty() {
        e.text = "(névtelen)".into();
    }
    e.uid = get("UID").map(|p| p.2.trim().to_string()).unwrap_or_default();
    if let Some(start) = time {
        let end_min = match (get("DTEND"), get("DURATION")) {
            (Some(p), _) => parse_dt(&p.2, utc).filter(|(d, _)| *d == date).and_then(|(_, t)| t).map(|(h, m)| h * 60 + m),
            (None, Some(p)) => parse_duration(&p.2).map(|m| start.0 * 60 + start.1 + m).filter(|&m| m < 1440),
            _ => None,
        };
        e.end = end_min.filter(|&m| m > start.0 * 60 + start.1).map(|m| (m / 60, m % 60));
    }
    e.remind = remind;
    let mut simplified = false;
    if let Some(p) = get("RRULE") {
        match parse_rrule(&p.2, date, utc) {
            Ok(mut r) => {
                for (_, _, v) in props.iter().filter(|(k, _, _)| k == "EXDATE") {
                    r.except.extend(v.split(',').filter_map(|x| parse_dt(x, utc)).map(|(d, _)| d));
                }
                r.except.sort();
                r.except.dedup();
                e.repeat = Some(r);
            }
            Err(()) => simplified = true,
        }
    }
    Some((e, simplified))
}

/// Writes CRLF lines folded at 75 octets (not inside a UTF-8 character).
fn push_line(out: &mut String, line: &str) {
    let mut start = 0;
    let mut first = true;
    while start < line.len() {
        let limit = if first { 75 } else { 74 };
        let mut end = (start + limit).min(line.len());
        while !line.is_char_boundary(end) {
            end -= 1;
        }
        if !first {
            out.push(' ');
        }
        out.push_str(&line[start..end]);
        out.push_str("\r\n");
        start = end;
        first = false;
    }
    if line.is_empty() {
        out.push_str("\r\n");
    }
}

fn ics_date(d: Date) -> String {
    format!("{:04}{:02}{:02}", d.year, d.month, d.day)
}

fn ics_dt(d: Date, (h, m): (u32, u32)) -> String {
    format!("{}T{h:02}{m:02}00", ics_date(d))
}

/// The events as an .ics file. Times are written as local ("floating") times;
/// `stamp` is the DTSTAMP in UTC (`YYYYMMDDTHHMMSSZ`).
pub fn serialize(events: &[Event], stamp: &str) -> String {
    let mut out = String::new();
    for l in ["BEGIN:VCALENDAR", "VERSION:2.0", "PRODID:-//FluxOS//Naptár//HU", "CALSCALE:GREGORIAN"] {
        push_line(&mut out, l);
    }
    for e in events {
        push_line(&mut out, "BEGIN:VEVENT");
        push_line(&mut out, &format!("UID:{}", e.uid));
        push_line(&mut out, &format!("DTSTAMP:{stamp}"));
        match e.time {
            Some(t) => {
                push_line(&mut out, &format!("DTSTART:{}", ics_dt(e.date, t)));
                if let Some(end) = e.end {
                    push_line(&mut out, &format!("DTEND:{}", ics_dt(e.date, end)));
                }
            }
            None => {
                push_line(&mut out, &format!("DTSTART;VALUE=DATE:{}", ics_date(e.date)));
                push_line(&mut out, &format!("DTEND;VALUE=DATE:{}", ics_date(e.date.add_days(1))));
            }
        }
        push_line(&mut out, &format!("SUMMARY:{}", escape(&e.text)));
        if let Some(r) = &e.repeat {
            let freq = match r.freq {
                Freq::Daily => "DAILY",
                Freq::Weekly => "WEEKLY",
                Freq::Monthly => "MONTHLY",
                Freq::Yearly => "YEARLY",
            };
            let mut rule = format!("RRULE:FREQ={freq}");
            if r.interval > 1 {
                rule.push_str(&format!(";INTERVAL={}", r.interval));
            }
            if let Some(u) = r.until {
                // UNTIL must match DTSTART's kind: a date, or the end of that day.
                match e.time {
                    Some(_) => rule.push_str(&format!(";UNTIL={}", ics_dt(u, (23, 59)))),
                    None => rule.push_str(&format!(";UNTIL={}", ics_date(u))),
                }
            }
            push_line(&mut out, &rule);
            for x in &r.except {
                match e.time {
                    Some(t) => push_line(&mut out, &format!("EXDATE:{}", ics_dt(*x, t))),
                    None => push_line(&mut out, &format!("EXDATE;VALUE=DATE:{}", ics_date(*x))),
                }
            }
        }
        if let Some(m) = e.remind {
            push_line(&mut out, "BEGIN:VALARM");
            push_line(&mut out, "ACTION:DISPLAY");
            push_line(&mut out, &format!("DESCRIPTION:{}", escape(&e.text)));
            push_line(&mut out, &format!("TRIGGER:-PT{m}M"));
            push_line(&mut out, "END:VALARM");
        }
        push_line(&mut out, "END:VEVENT");
    }
    push_line(&mut out, "END:VCALENDAR");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(y: i32, m: u32, day: u32) -> Date {
        Date::new(y, m, day)
    }

    #[test]
    fn imports_the_subset() {
        let ics = "BEGIN:VCALENDAR\r\nVERSION:2.0\r\n\
BEGIN:VEVENT\r\nUID:a1\r\nDTSTART:20261214T090000\r\nDTEND:20261214T103000\r\n\
SUMMARY:Fogorvos\\, Dr. Kiss\r\nRRULE:FREQ=WEEKLY;BYDAY=MO;COUNT=3\r\nEXDATE:20261221T090000\r\n\
BEGIN:VALARM\r\nTRIGGER:-PT15M\r\nACTION:DISPLAY\r\nEND:VALARM\r\nEND:VEVENT\r\n\
BEGIN:VEVENT\r\nUID:b2\r\nDTSTART;VALUE=DATE:20261224\r\nDTEND;VALUE=DATE:20261225\r\nSUMMARY:Szent\r\n  este\r\nEND:VEVENT\r\n\
BEGIN:VEVENT\r\nUID:c3\r\nDTSTART:20261210T130000Z\r\nDURATION:PT45M\r\nSUMMARY:UTC-ből\r\nEND:VEVENT\r\n\
BEGIN:VEVENT\r\nUID:d4\r\nDTSTART:20261201T080000\r\nRRULE:FREQ=WEEKLY;BYDAY=MO,WE\r\nSUMMARY:Bonyolult\r\nEND:VEVENT\r\n\
BEGIN:VEVENT\r\nUID:a1\r\nRECURRENCE-ID:20261228T090000\r\nDTSTART:20261228T100000\r\nSUMMARY:Áthelyezve\r\nEND:VEVENT\r\n\
END:VCALENDAR\r\n";
        let (ev, rep) = parse(ics, 60);
        assert_eq!(rep, ImportReport { events: 4, simplified: 1, skipped: 1 });

        let a = &ev[0];
        assert_eq!((a.uid.as_str(), a.text.as_str()), ("a1", "Fogorvos, Dr. Kiss"));
        assert_eq!((a.date, a.time, a.end, a.remind), (d(2026, 12, 14), Some((9, 0)), Some((10, 30)), Some(15)));
        let r = a.repeat.as_ref().unwrap();
        assert_eq!((r.freq, r.except.clone()), (Freq::Weekly, vec![d(2026, 12, 21)]));
        assert_eq!(r.until, Some(d(2026, 12, 28)), "COUNT=3 counts the excluded 21st too (RFC 5545)");

        assert_eq!((ev[1].text.as_str(), ev[1].time), ("Szent este", None), "folded line, all-day");
        assert_eq!((ev[2].time, ev[2].end), (Some((14, 0)), Some((14, 45))), "UTC → local (+60), duration");
        assert!(ev[3].repeat.is_none(), "two weekdays: simplified to the first occurrence");
    }

    #[test]
    fn export_then_import_roundtrips() {
        let mut e = Event::new(d(2026, 1, 31), Some((9, 5)), "Zárás; havi, fontos");
        e.uid = "x@fluxos".into();
        e.end = Some((10, 0));
        e.remind = Some(60);
        e.repeat = Some(Repeat { freq: Freq::Monthly, interval: 2, until: Some(d(2026, 12, 31)), except: vec![d(2026, 5, 31)] });
        let mut all = Event::new(d(2026, 12, 24), None, "Hosszú név ".repeat(12));
        all.uid = "y@fluxos".into();
        all.repeat = Some(Repeat::new(Freq::Yearly));
        let text = serialize(&[e.clone(), all.clone()], "20261211T050000Z");
        assert!(text.lines().all(|l| l.len() <= 76), "folded to 75 octets + CR");
        assert!(text.contains("SUMMARY:Zárás\\; havi\\, fontos"));
        let (back, rep) = parse(&text, 0);
        assert_eq!(rep, ImportReport { events: 2, simplified: 0, skipped: 0 });
        assert_eq!(back[0], e);
        assert_eq!(back[1].text, all.text.trim());
        assert_eq!(back[1].repeat, all.repeat);
    }

    #[test]
    fn triggers_and_bad_input() {
        assert_eq!(parse_trigger("-PT15M"), Some(15));
        assert_eq!(parse_trigger("-P1D"), Some(1440));
        assert_eq!(parse_trigger("-P1DT2H"), Some(1560));
        assert_eq!(parse_trigger("PT0S"), Some(0));
        assert_eq!(parse_trigger("PT15M"), None, "after the start: not supported");
        let (ev, rep) = parse("BEGIN:VEVENT\nSUMMARY:nincs kezdés\nEND:VEVENT\nszemét", 0);
        assert!(ev.is_empty());
        assert_eq!(rep.skipped, 1);
        assert!(parse_dt("20261332", 0).is_none());
    }
}
