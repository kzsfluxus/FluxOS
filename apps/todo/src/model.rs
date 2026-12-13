//! The to-do lists: lists, items, the views over them, reminders as alarms, and
//! the text format they are kept in (`data/todo/todo.tsv`).

use fluxos_egui::time::Date;

/// One list ("Munka", "Otthon"…).
#[derive(Debug, Clone, PartialEq)]
pub struct List {
    pub id: u32,
    pub name: String,
}

/// One to-do item.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub id: u32,
    pub list: u32,
    pub title: String,
    pub note: String,
    pub due: Option<Date>,
    /// Minute of the day, if the deadline has a time.
    pub time: Option<u32>,
    pub important: bool,
    /// Remind this many minutes before the deadline (needs a due date).
    pub remind: Option<u32>,
    pub done: bool,
    pub created_ms: f64,
    pub done_ms: Option<f64>,
}

/// A reminder of an all-day deadline comes at this time of the day.
pub const ALL_DAY_AT: u32 = 9 * 60;
/// Reminders are handed to the host this far ahead (as the Calendar does), at most this many.
pub const ALARM_DAYS: i64 = 60;
pub const ALARM_MAX: usize = 400;
/// "Hamarosan" (upcoming): the next this many days after today.
pub const UPCOMING_DAYS: i64 = 7;

/// What the main list shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    /// Due today or earlier, not done.
    Today,
    /// Due in the next days, not done.
    Upcoming,
    /// Done, newest first.
    Done,
    /// One list: open items first, then the done ones.
    List(u32),
}

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Store {
    pub lists: Vec<List>,
    pub items: Vec<Item>,
    pub next_id: u32,
}

fn esc(s: &str) -> String {
    s.replace('\\', "\\\\").replace('\t', "\\t").replace('\n', "\\n").replace('\r', "")
}

fn unesc(s: &str) -> String {
    let mut out = String::new();
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c == '\\' {
            match it.next() {
                Some('t') => out.push('\t'),
                Some('n') => out.push('\n'),
                Some(o) => out.push(o),
                None => {}
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn opt<T: ToString>(v: Option<T>) -> String {
    v.map(|x| x.to_string()).unwrap_or_else(|| "-".into())
}

pub fn time_text(minute: u32) -> String {
    format!("{}:{:02}", minute / 60, minute % 60)
}

/// "8:30", "08:30" → minute of the day.
pub fn parse_time(s: &str) -> Option<u32> {
    let (h, m) = s.trim().split_once(':')?;
    let (h, m): (u32, u32) = (h.trim().parse().ok()?, m.trim().parse().ok()?);
    (h < 24 && m < 60 && !s.trim().ends_with(':')).then_some(h * 60 + m)
}

impl Store {
    /// Reads the saved lists; anything it cannot read is skipped.
    pub fn parse(text: &str) -> Store {
        let mut s = Store::default();
        let mut lines = text.lines();
        if lines.next() != Some("FLUXOS-TODO 1") {
            return s;
        }
        for line in lines {
            let f: Vec<&str> = line.split('\t').collect();
            match f.as_slice() {
                ["L", id, name] => {
                    if let Ok(id) = id.parse() {
                        s.lists.push(List { id, name: unesc(name) });
                    }
                }
                ["T", id, list, done, imp, due, time, remind, created, done_ms, title, note] => {
                    let (Ok(id), Ok(list)) = (id.parse(), list.parse()) else { continue };
                    s.items.push(Item {
                        id,
                        list,
                        title: unesc(title),
                        note: unesc(note),
                        due: Date::parse_iso(due),
                        time: time.parse().ok(),
                        important: *imp == "1",
                        remind: remind.parse().ok(),
                        done: *done == "1",
                        created_ms: created.parse().unwrap_or(0.0),
                        done_ms: done_ms.parse().ok(),
                    });
                }
                _ => {}
            }
        }
        // Items of a list that is gone go to the first one.
        if let Some(first) = s.lists.first().map(|l| l.id) {
            let ids: Vec<u32> = s.lists.iter().map(|l| l.id).collect();
            s.items.iter_mut().filter(|i| !ids.contains(&i.list)).for_each(|i| i.list = first);
        }
        s.next_id = s.lists.iter().map(|l| l.id).chain(s.items.iter().map(|i| i.id)).max().unwrap_or(0) + 1;
        s
    }

    pub fn serialize(&self) -> String {
        let mut out = String::from("FLUXOS-TODO 1\n");
        for l in &self.lists {
            out += &format!("L\t{}\t{}\n", l.id, esc(&l.name));
        }
        for i in &self.items {
            out += &format!(
                "T\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
                i.id,
                i.list,
                i.done as u8,
                i.important as u8,
                i.due.map(|d| d.iso()).unwrap_or_else(|| "-".into()),
                opt(i.time),
                opt(i.remind),
                i.created_ms,
                opt(i.done_ms),
                esc(&i.title),
                esc(&i.note)
            );
        }
        out
    }

    fn new_id(&mut self) -> u32 {
        self.next_id = self.next_id.max(1);
        self.next_id += 1;
        self.next_id - 1
    }

    pub fn add_list(&mut self, name: &str) -> u32 {
        let id = self.new_id();
        self.lists.push(List { id, name: name.trim().to_string() });
        id
    }

    pub fn list_name(&self, id: u32) -> &str {
        self.lists.iter().find(|l| l.id == id).map(|l| l.name.as_str()).unwrap_or("")
    }

    /// Removes a list with its items.
    pub fn remove_list(&mut self, id: u32) {
        self.lists.retain(|l| l.id != id);
        self.items.retain(|i| i.list != id);
    }

    pub fn add_item(&mut self, list: u32, title: &str, due: Option<Date>, now_ms: f64) -> u32 {
        let id = self.new_id();
        self.items.push(Item {
            id,
            list,
            title: title.trim().to_string(),
            note: String::new(),
            due,
            time: None,
            important: false,
            remind: None,
            done: false,
            created_ms: now_ms,
            done_ms: None,
        });
        id
    }

    pub fn item(&self, id: u32) -> Option<&Item> {
        self.items.iter().find(|i| i.id == id)
    }

    pub fn item_mut(&mut self, id: u32) -> Option<&mut Item> {
        self.items.iter_mut().find(|i| i.id == id)
    }

    pub fn set_done(&mut self, id: u32, done: bool, now_ms: f64) {
        if let Some(i) = self.item_mut(id) {
            i.done = done;
            i.done_ms = done.then_some(now_ms);
        }
    }

    pub fn remove_item(&mut self, id: u32) {
        self.items.retain(|i| i.id != id);
    }

    /// The items a view shows, in order.
    pub fn view(&self, view: View, today: Date) -> Vec<&Item> {
        let t = today.to_days();
        let mut v: Vec<&Item> = self
            .items
            .iter()
            .filter(|i| match view {
                View::Today => !i.done && i.due.is_some_and(|d| d.to_days() <= t),
                View::Upcoming => !i.done && i.due.is_some_and(|d| d.to_days() > t && d.to_days() <= t + UPCOMING_DAYS),
                View::Done => i.done,
                View::List(l) => i.list == l,
            })
            .collect();
        if view == View::Done {
            v.sort_by(|a, b| b.done_ms.unwrap_or(0.0).total_cmp(&a.done_ms.unwrap_or(0.0)));
        } else {
            // Open first; by deadline (none last), its time, important first, then oldest first.
            v.sort_by(|a, b| {
                a.done
                    .cmp(&b.done)
                    .then(a.due.map(|d| d.to_days()).unwrap_or(i64::MAX).cmp(&b.due.map(|d| d.to_days()).unwrap_or(i64::MAX)))
                    .then(a.time.unwrap_or(u32::MAX).cmp(&b.time.unwrap_or(u32::MAX)))
                    .then(b.important.cmp(&a.important))
                    .then(a.created_ms.total_cmp(&b.created_ms))
            });
        }
        v
    }

    /// How many open items a view (or list) has.
    pub fn count(&self, view: View, today: Date) -> usize {
        self.view(view, today).iter().filter(|i| !i.done).count()
    }

    /// The reminders of the coming days as alarms (id, day, minute of day, title, body),
    /// soonest first. `now` is local minutes since 1970; `body` makes the text under the title.
    pub fn alarms(&self, now: i64, body: impl Fn(&Item) -> String) -> Vec<(String, Date, u32, String, String)> {
        let mut out: Vec<(i64, String, String, String)> = self
            .items
            .iter()
            .filter(|i| !i.done)
            .filter_map(|i| {
                let (due, before) = (i.due?, i.remind?);
                let fire = due.to_days() * 1440 + i.time.unwrap_or(ALL_DAY_AT) as i64 - before as i64;
                (fire > now && fire <= now + ALARM_DAYS * 1440).then(|| (fire, format!("todo-{}", i.id), i.title.clone(), body(i)))
            })
            .collect();
        out.sort_by_key(|x| x.0);
        out.truncate(ALARM_MAX);
        out.into_iter()
            .map(|(fire, id, title, body)| (id, Date::from_days(fire.div_euclid(1440)), fire.rem_euclid(1440) as u32, title, body))
            .collect()
    }

    /// A list as Markdown: "- [ ] title" lines, the deadline and the note under them.
    pub fn markdown(&self, list: u32, due_text: impl Fn(&Item) -> String) -> String {
        let mut out = format!("# {}\n\n", self.list_name(list));
        for i in self.view(View::List(list), Date::new(1970, 1, 1)) {
            out += &format!("- [{}] {}{}", if i.done { "x" } else { " " }, if i.important { "❗ " } else { "" }, i.title);
            let due = due_text(i);
            if !due.is_empty() {
                out += &format!(" — {due}");
            }
            out.push('\n');
            for line in i.note.lines().filter(|l| !l.trim().is_empty()) {
                out += &format!("  {line}\n");
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> (Store, u32, u32) {
        let mut s = Store::default();
        let work = s.add_list("Munka");
        let home = s.add_list("Otthon");
        let a = s.add_item(work, "Leltár\tjelentés", Some(Date::new(2026, 12, 14)), 1.0);
        s.item_mut(a).unwrap().note = "első sor\nmásodik \\ sor".into();
        s.item_mut(a).unwrap().time = Some(9 * 60 + 30);
        s.item_mut(a).unwrap().remind = Some(15);
        let b = s.add_item(home, "Ajándékok", Some(Date::new(2026, 12, 20)), 2.0);
        s.item_mut(b).unwrap().important = true;
        s.item_mut(b).unwrap().remind = Some(1440);
        s.add_item(home, "Könyvtárba vinni a könyveket", None, 3.0);
        let late = s.add_item(work, "Késésben", Some(Date::new(2026, 12, 10)), 4.0);
        s.item_mut(late).unwrap().remind = Some(0);
        (s, work, home)
    }

    #[test]
    fn saves_and_reads_back() {
        let (s, _, _) = sample();
        let back = Store::parse(&s.serialize());
        assert_eq!(back.lists, s.lists);
        assert_eq!(back.items, s.items);
        assert_eq!(back.next_id, s.next_id);
        assert!(Store::parse("valami más").lists.is_empty());
    }

    #[test]
    fn views() {
        let (mut s, work, home) = sample();
        let today = Date::new(2026, 12, 14);
        let titles = |v: Vec<&Item>| v.iter().map(|i| i.title.clone()).collect::<Vec<_>>();
        assert_eq!(titles(s.view(View::Today, today)), ["Késésben", "Leltár\tjelentés"], "overdue first");
        assert_eq!(titles(s.view(View::Upcoming, today)), ["Ajándékok"]);
        assert_eq!(s.count(View::List(home), today), 2);
        let first = s.view(View::List(work), today)[0].id;
        s.set_done(first, true, 99.0);
        assert_eq!(titles(s.view(View::Done, today)), ["Késésben"]);
        assert_eq!(s.view(View::List(work), today).last().unwrap().title, "Késésben", "done ones at the end of a list");
        s.remove_list(home);
        assert!(s.items.iter().all(|i| i.list == work));
    }

    #[test]
    fn reminders_become_alarms() {
        let (s, _, _) = sample();
        let now = Date::new(2026, 12, 14).to_days() * 1440 + 8 * 60;
        let a = s.alarms(now, |i| format!("határidő: {}", i.due.map(|d| d.iso()).unwrap_or_default()));
        let got: Vec<(String, u32, String)> = a.iter().map(|x| (x.1.iso(), x.2, x.3.clone())).collect();
        assert_eq!(got, [("2026-12-14".to_string(), 9 * 60 + 15, "Leltár\tjelentés".to_string()), ("2026-12-19".to_string(), ALL_DAY_AT, "Ajándékok".to_string())],
                   "15 minutes before 9:30; a day before an all-day deadline at 9:00; the past one not at all");
        assert!(a[0].0.starts_with("todo-") && a[1].4 == "határidő: 2026-12-20");
    }

    #[test]
    fn markdown_and_times() {
        let (s, work, _) = sample();
        let md = s.markdown(work, |i| i.due.map(|d| d.iso()).unwrap_or_default());
        assert!(md.starts_with("# Munka\n\n- [ ] Késésben — 2026-12-10\n- [ ] Leltár\tjelentés — 2026-12-14\n  első sor\n"), "{md}");
        assert_eq!((parse_time("8:30"), parse_time(" 08:05 "), parse_time("24:00"), parse_time("8"), parse_time("8:")), (Some(510), Some(485), None, None, None));
        assert_eq!(time_text(485), "8:05");
    }
}
