//! The reader's data in its own folder (`data/news/`):
//! - `feeds.tsv`: the subscriptions;
//! - `articles/<feed id>.tsv`: a feed's articles (written after a refresh);
//! - `marks/<feed id>.tsv`: which of them are read or starred (small, written often).
//!
//! Articles are kept for 30 days after they first arrived (starred ones for
//! good), and while the feed still lists them; at most 500 per feed.

use crate::feed::{Entry, Outline, Parsed};
use fluxos_egui::data;
use std::collections::{BTreeSet, HashSet};

pub const KEEP_DAYS: f64 = 30.0;
pub const MAX_PER_FEED: usize = 500;
/// The HTML of one article is cut here (the original is a click away).
pub const MAX_HTML: usize = 200_000;
const DAY_MS: f64 = 86_400_000.0;
const FEEDS: &str = "feeds.tsv";
const HEADER: &str = "FLUXOS-NEWS 1";

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Feed {
    pub id: u32,
    pub title: String,
    /// What the user added (a feed, or a site's home page).
    pub url: String,
    /// The feed itself, once found ("" until then).
    pub feed_url: String,
    /// The site's home page, from the feed.
    pub site: String,
    pub folder: String,
    /// Show the articles' pictures (they are downloaded too).
    pub images: bool,
    /// The user named it: the feed's own title does not replace it.
    pub named: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Article {
    pub feed: u32,
    pub key: String,
    pub title: String,
    pub link: String,
    pub author: String,
    pub published: f64,
    /// When it first arrived here.
    pub seen: f64,
    pub image: String,
    pub html: String,
    pub read: bool,
    pub starred: bool,
}

impl Article {
    /// The time shown and sorted by: publication, or arrival when the feed gives none.
    pub fn time(&self) -> f64 {
        if self.published > 0.0 {
            self.published
        } else {
            self.seen
        }
    }
}

/// The four news sites FluxOS starts with (the user can remove them).
pub const PRESETS: [(&str, &str); 4] = [
    ("Telex", "https://telex.hu/"),
    ("Válasz Online", "https://www.valaszonline.hu/"),
    ("24.hu", "https://24.hu/feed/"),
    ("Hang.hu", "https://hang.hu/rss/"),
];

#[derive(Debug, Default)]
pub struct Store {
    pub feeds: Vec<Feed>,
    pub articles: Vec<Article>,
    next_id: u32,
    /// What changed since the last save.
    feeds_dirty: bool,
    articles_dirty: BTreeSet<u32>,
    marks_dirty: BTreeSet<u32>,
}

fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\\' => o.push_str("\\\\"),
            '\t' => o.push_str("\\t"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            c => o.push(c),
        }
    }
    o
}

fn unesc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c == '\\' {
            match it.next() {
                Some('t') => o.push('\t'),
                Some('n') => o.push('\n'),
                Some('r') => o.push('\r'),
                Some(x) => o.push(x),
                None => {}
            }
        } else {
            o.push(c);
        }
    }
    o
}

fn fields(line: &str) -> Vec<String> {
    line.split('\t').map(unesc).collect()
}

fn cut(s: &str, max: usize) -> String {
    if s.len() <= max {
        return s.to_string();
    }
    let mut i = max;
    while !s.is_char_boundary(i) {
        i -= 1;
    }
    s[..i].to_string()
}

impl Store {
    /// The first start: the preset sites.
    pub fn with_presets() -> Store {
        let mut s = Store::default();
        for (title, url) in PRESETS {
            let id = s.add_feed(url, "");
            let f = s.feed_mut(id).unwrap();
            f.title = title.to_string();
            f.named = true;
        }
        s
    }

    pub fn feed(&self, id: u32) -> Option<&Feed> {
        self.feeds.iter().find(|f| f.id == id)
    }

    pub fn feed_mut(&mut self, id: u32) -> Option<&mut Feed> {
        self.feeds_dirty = true;
        self.feeds.iter_mut().find(|f| f.id == id)
    }

    /// A new subscription; its title is the host until the feed tells its own.
    pub fn add_feed(&mut self, url: &str, folder: &str) -> u32 {
        self.next_id = self.next_id.max(self.feeds.iter().map(|f| f.id).max().unwrap_or(0)) + 1;
        let id = self.next_id;
        let title = crate::feed::host_of(url);
        self.feeds.push(Feed { id, title, url: url.to_string(), folder: folder.trim().to_string(), ..Feed::default() });
        self.feeds_dirty = true;
        id
    }

    /// Whether a feed with this address is already here (as added, or as found).
    pub fn has_url(&self, url: &str) -> bool {
        let same = |a: &str| a.trim_end_matches('/').eq_ignore_ascii_case(url.trim_end_matches('/'));
        self.feeds.iter().any(|f| same(&f.url) || same(&f.feed_url))
    }

    pub fn remove_feed(&mut self, id: u32) {
        self.feeds.retain(|f| f.id != id);
        self.articles.retain(|a| a.feed != id);
        self.feeds_dirty = true;
        data::delete(&format!("articles/{id}.tsv"));
        data::delete(&format!("marks/{id}.tsv"));
    }

    /// Folder names in order.
    pub fn folders(&self) -> Vec<String> {
        let set: BTreeSet<String> = self.feeds.iter().filter(|f| !f.folder.is_empty()).map(|f| f.folder.clone()).collect();
        let mut v: Vec<String> = set.into_iter().collect();
        v.sort_by_key(|f| f.to_lowercase());
        v
    }

    pub fn unread(&self, feed: u32) -> usize {
        self.articles.iter().filter(|a| a.feed == feed && !a.read).count()
    }

    /// Takes a refresh's articles: new ones arrive unread, known ones keep their
    /// marks (their text may have been corrected). Then the old ones go.
    /// Returns how many are new.
    pub fn merge(&mut self, feed: u32, parsed: &Parsed, now: f64) -> usize {
        if let Some(f) = self.feeds.iter_mut().find(|f| f.id == feed) {
            if !f.named && !parsed.title.is_empty() {
                f.title = parsed.title.clone();
            }
            if !parsed.site.is_empty() {
                f.site = parsed.site.clone();
            }
            self.feeds_dirty = true;
        }
        let mut new = 0;
        let mut keys = HashSet::new();
        for e in &parsed.entries {
            keys.insert(e.key.clone());
            let Entry { key, title, link, author, published, html, image } = e;
            let html = cut(html, MAX_HTML);
            match self.articles.iter_mut().find(|a| a.feed == feed && a.key == *key) {
                Some(a) => {
                    a.title = title.clone();
                    a.link = link.clone();
                    a.author = author.clone();
                    a.published = *published;
                    a.image = image.clone();
                    a.html = html;
                }
                None => {
                    new += 1;
                    self.articles.push(Article { feed, key: key.clone(), title: title.clone(), link: link.clone(), author: author.clone(), published: *published, seen: now, image: image.clone(), html, read: false, starred: false });
                }
            }
        }
        self.prune(feed, &keys, now);
        self.articles_dirty.insert(feed);
        self.marks_dirty.insert(feed);
        new
    }

    /// Drops a feed's articles older than 30 days (from their arrival) unless
    /// starred or still in the feed; then the oldest above 500.
    fn prune(&mut self, feed: u32, in_feed: &HashSet<String>, now: f64) {
        let limit = now - KEEP_DAYS * DAY_MS;
        self.articles.retain(|a| a.feed != feed || a.starred || a.seen >= limit || in_feed.contains(&a.key));
        let mut mine: Vec<(f64, usize)> = self.articles.iter().enumerate().filter(|(_, a)| a.feed == feed && !a.starred).map(|(i, a)| (a.time(), i)).collect();
        if mine.len() > MAX_PER_FEED {
            mine.sort_by(|a, b| b.0.total_cmp(&a.0));
            let drop: HashSet<usize> = mine[MAX_PER_FEED..].iter().map(|x| x.1).collect();
            let mut i = 0;
            self.articles.retain(|_| {
                i += 1;
                !drop.contains(&(i - 1))
            });
        }
    }

    pub fn set_read(&mut self, feed: u32, key: &str, read: bool) {
        if let Some(a) = self.articles.iter_mut().find(|a| a.feed == feed && a.key == key) {
            if a.read != read {
                a.read = read;
                self.marks_dirty.insert(feed);
            }
        }
    }

    pub fn toggle_star(&mut self, feed: u32, key: &str) {
        if let Some(a) = self.articles.iter_mut().find(|a| a.feed == feed && a.key == key) {
            a.starred = !a.starred;
            self.marks_dirty.insert(feed);
        }
    }

    /// Marks these articles read.
    pub fn mark_all_read(&mut self, which: &[(u32, String)]) {
        let set: HashSet<(u32, &str)> = which.iter().map(|(f, k)| (*f, k.as_str())).collect();
        for a in self.articles.iter_mut().filter(|a| !a.read && set.contains(&(a.feed, a.key.as_str()))) {
            a.read = true;
            self.marks_dirty.insert(a.feed);
        }
    }

    pub fn outlines(&self) -> Vec<Outline> {
        self.feeds.iter().map(|f| Outline { title: f.title.clone(), url: if f.feed_url.is_empty() { f.url.clone() } else { f.feed_url.clone() }, folder: f.folder.clone() }).collect()
    }

    // --- files ---

    pub fn serialize_feeds(&self) -> String {
        let mut s = format!("{HEADER}\n");
        for f in &self.feeds {
            s.push_str(&[f.id.to_string(), esc(&f.title), esc(&f.url), esc(&f.feed_url), esc(&f.site), esc(&f.folder), (f.images as u8).to_string(), (f.named as u8).to_string()].join("\t"));
            s.push('\n');
        }
        s
    }

    pub fn serialize_articles(&self, feed: u32) -> String {
        let mut s = String::new();
        for a in self.articles.iter().filter(|a| a.feed == feed) {
            s.push_str(&[esc(&a.key), esc(&a.title), esc(&a.link), esc(&a.author), a.published.to_string(), a.seen.to_string(), esc(&a.image), esc(&a.html)].join("\t"));
            s.push('\n');
        }
        s
    }

    pub fn serialize_marks(&self, feed: u32) -> String {
        let mut s = String::new();
        for a in self.articles.iter().filter(|a| a.feed == feed && (a.read || a.starred)) {
            s.push_str(&format!("{}{}\t{}\n", if a.read { "r" } else { "" }, if a.starred { "s" } else { "" }, esc(&a.key)));
        }
        s
    }

    /// Reads the files back; `None` on the very first start (no feeds file).
    pub fn load() -> Option<Store> {
        let text = data::read_string(FEEDS)?;
        let mut st = Store::default();
        let mut lines = text.lines();
        if lines.next() != Some(HEADER) {
            return None;
        }
        for l in lines {
            let f = fields(l);
            if f.len() < 8 {
                continue;
            }
            let Ok(id) = f[0].parse() else { continue };
            st.feeds.push(Feed { id, title: f[1].clone(), url: f[2].clone(), feed_url: f[3].clone(), site: f[4].clone(), folder: f[5].clone(), images: f[6] == "1", named: f[7] == "1" });
        }
        for id in st.feeds.iter().map(|f| f.id).collect::<Vec<_>>() {
            st.load_articles(id);
        }
        st.next_id = st.feeds.iter().map(|f| f.id).max().unwrap_or(0);
        Some(st)
    }

    fn load_articles(&mut self, feed: u32) {
        let marks: Vec<(String, String)> = data::read_string(&format!("marks/{feed}.tsv"))
            .unwrap_or_default()
            .lines()
            .filter_map(|l| l.split_once('\t').map(|(m, k)| (m.to_string(), unesc(k))))
            .collect();
        for l in data::read_string(&format!("articles/{feed}.tsv")).unwrap_or_default().lines() {
            let f = fields(l);
            if f.len() < 8 {
                continue;
            }
            let mark = marks.iter().find(|(_, k)| *k == f[0]).map(|(m, _)| m.as_str()).unwrap_or("");
            self.articles.push(Article {
                feed,
                key: f[0].clone(),
                title: f[1].clone(),
                link: f[2].clone(),
                author: f[3].clone(),
                published: f[4].parse().unwrap_or(0.0),
                seen: f[5].parse().unwrap_or(0.0),
                image: f[6].clone(),
                html: f[7].clone(),
                read: mark.contains('r'),
                starred: mark.contains('s'),
            });
        }
    }

    /// Everything first written, e.g. the presets on the first start.
    pub fn mark_all_dirty(&mut self) {
        self.feeds_dirty = true;
    }

    /// Writes what changed. Returns false if a write failed.
    pub fn save(&mut self) -> bool {
        let mut ok = true;
        if self.feeds_dirty {
            ok &= data::write(FEEDS, self.serialize_feeds().as_bytes()).is_ok();
            self.feeds_dirty = false;
        }
        for id in std::mem::take(&mut self.articles_dirty) {
            if self.feed(id).is_some() {
                ok &= data::write(&format!("articles/{id}.tsv"), self.serialize_articles(id).as_bytes()).is_ok();
            }
        }
        for id in std::mem::take(&mut self.marks_dirty) {
            if self.feed(id).is_some() {
                ok &= data::write(&format!("marks/{id}.tsv"), self.serialize_marks(id).as_bytes()).is_ok();
            }
        }
        ok
    }

    pub fn dirty(&self) -> bool {
        self.feeds_dirty || !self.articles_dirty.is_empty() || !self.marks_dirty.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(keys: &[&str]) -> Parsed {
        Parsed {
            title: "Próba".into(),
            site: "https://p.hu/".into(),
            entries: keys.iter().map(|k| Entry { key: k.to_string(), title: format!("Cím {k}"), html: "<p>a\tb\nc</p>".into(), ..Entry::default() }).collect(),
        }
    }

    #[test]
    fn merge_keeps_marks_and_prunes_old_ones() {
        let mut s = Store::default();
        let id = s.add_feed("https://p.hu/rss", "");
        assert_eq!(s.feed(id).unwrap().title, "p.hu");
        let day = DAY_MS;
        assert_eq!(s.merge(id, &parsed(&["a", "b"]), 0.0), 2);
        assert_eq!(s.feed(id).unwrap().title, "Próba");
        s.set_read(id, "a", true);
        s.toggle_star(id, "b");
        assert_eq!(s.merge(id, &parsed(&["a", "b", "c"]), day), 1);
        assert!(s.articles.iter().find(|a| a.key == "a").unwrap().read && s.unread(id) == 2);
        // 40 days later "a" and "b" left the feed: "a" goes, starred "b" stays; "c" is still listed.
        s.merge(id, &parsed(&["c", "d"]), 40.0 * day);
        let keys: Vec<&str> = s.articles.iter().map(|a| a.key.as_str()).collect();
        assert_eq!(keys, vec!["b", "c", "d"]);
    }

    #[test]
    fn at_most_500_per_feed() {
        let mut s = Store::default();
        let id = s.add_feed("https://p.hu/rss", "");
        let keys: Vec<String> = (0..520).map(|i| format!("k{i}")).collect();
        let mut p = parsed(&[]);
        p.entries = keys.iter().enumerate().map(|(i, k)| Entry { key: k.clone(), published: 1000.0 + i as f64, ..Entry::default() }).collect();
        s.merge(id, &p, 0.0);
        assert_eq!(s.articles.len(), MAX_PER_FEED);
        assert!(!s.articles.iter().any(|a| a.key == "k0"), "the oldest went");
    }

    #[test]
    fn files_round_trip() {
        assert!(Store::load().is_none());
        let mut s = Store::with_presets();
        assert_eq!(s.feeds.len(), 4);
        let id = s.feeds[0].id;
        s.feed_mut(id).unwrap().folder = "Napi".into();
        s.merge(id, &parsed(&["x", "y"]), 5.0);
        assert_eq!(s.feeds[0].title, "Telex", "a preset keeps its name");
        s.set_read(id, "y", true);
        s.toggle_star(id, "x");
        assert!(s.save() && !s.dirty());
        let back = Store::load().unwrap();
        assert_eq!(back.feeds, s.feeds);
        assert_eq!(back.articles, s.articles);
        assert_eq!(back.folders(), vec!["Napi".to_string()]);
        let mut b = back;
        b.remove_feed(id);
        assert!(b.articles.is_empty() && fluxos_egui::data::read(&format!("articles/{id}.tsv")).is_none());
        assert!(b.has_url("https://24.hu/feed") && !b.has_url("https://telex.hu/rss"));
    }
}
