//! Hírolvasó — news reader (egui, ABI v2, Z4/H2).
//!
//! RSS and Atom feeds, read through the host (`net:fetch`): the host asks the
//! user once per site, and a proxy can be set in Settings for the sites that
//! do not let other pages read them. A site's home page is enough: the reader
//! finds its feed. Folders, unread counts, stars, OPML import and export.
//! Articles are kept for 30 days. Pictures are off by default and can be
//! turned on per feed (they are downloaded too). The original article opens in
//! a new browser tab. Refreshes when opened and every 30 minutes.

pub mod feed;
pub mod image;
pub mod store;
mod view;

use fluxos_egui::files::{self, Error, Pending};
use fluxos_egui::i18n::{self, Catalog, Lang};
use fluxos_egui::net::{self, Response};
use fluxos_egui::{sys, t, tf, EguiApp, FileErrorText};
use fluxos_richtext::content::{parse_html, Chapter, Kind};
use std::collections::{HashMap, VecDeque};
use store::{Article, Store};

pub const CATALOGS: [Catalog; 3] = [
    Catalog { lang: Lang::En, text: include_str!("../lang/en.txt") },
    Catalog { lang: Lang::De, text: include_str!("../lang/de.txt") },
    Catalog { lang: Lang::Fr, text: include_str!("../lang/fr.txt") },
];

pub const REFRESH_EVERY_MS: f64 = 30.0 * 60_000.0;
/// Feeds read at the same time.
const PARALLEL: usize = 3;
/// Pictures downloaded for one article, and at the same time.
const MAX_IMAGES: usize = 12;
const PARALLEL_IMAGES: usize = 2;

#[derive(Debug, Clone, PartialEq)]
pub enum View {
    All,
    Starred,
    Folder(String),
    Feed(u32),
}

/// One feed being read: the address asked, and what to try if it is not a feed.
struct Fetch {
    feed: u32,
    url: String,
    pending: Pending<Response>,
    next: VecDeque<String>,
    /// The home page was read and its feeds listed (done once).
    discovered: bool,
}

pub enum Img {
    Loading(Pending<Response>),
    Decoded(image::Picture),
    Shown(egui::TextureHandle, [usize; 2]),
    Failed,
}

enum FileJob {
    ImportPick(Pending<Vec<String>>),
    ImportRead(Pending<Vec<u8>>),
    ExportPick(Pending<String>),
    ExportWrite(Pending<()>),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Dialog {
    Add { url: String, folder: String, error: String },
    Rename { id: u32, text: String },
    Folder { id: u32, text: String },
    Delete { id: u32 },
}

/// The open article, ready to lay out.
pub struct Open {
    pub feed: u32,
    pub key: String,
    pub chapter: Chapter,
    pub images: bool,
}

pub struct News {
    pub store: Store,
    pub view: View,
    pub unread_only: bool,
    pub selected: Option<(u32, String)>,
    pub open: Option<Open>,
    queue: VecDeque<u32>,
    fetches: Vec<Fetch>,
    /// Feeds in this refresh, and how many are done.
    pub progress: (usize, usize),
    new_in_refresh: usize,
    /// Why a feed could not be read last time.
    pub errors: HashMap<u32, String>,
    /// A site did not answer at all (no connection, or it does not let other pages read it).
    pub network_problem: bool,
    pub last_refresh: f64,
    started: bool,
    pub images: HashMap<String, Img>,
    file_jobs: Vec<FileJob>,
    pub dialog: Option<Dialog>,
    pub status: String,
    title: String,
    pub(crate) layout: Option<view::Laid>,
}

/// A feed's text: UTF-8, or Windows-1250 for older Hungarian sites.
fn text_of(body: &[u8]) -> String {
    fluxos_office::text::decode(body).0
}

impl News {
    /// Loaded from the app's data; the preset sites on the first start.
    pub fn load() -> News {
        let store = Store::load().unwrap_or_else(|| {
            let mut s = Store::with_presets();
            s.mark_all_dirty();
            s.save();
            s
        });
        News {
            store,
            view: View::All,
            unread_only: false,
            selected: None,
            open: None,
            queue: VecDeque::new(),
            fetches: vec![],
            progress: (0, 0),
            new_in_refresh: 0,
            errors: HashMap::new(),
            network_problem: false,
            last_refresh: 0.0,
            started: false,
            images: HashMap::new(),
            file_jobs: vec![],
            dialog: None,
            status: String::new(),
            title: String::new(),
            layout: None,
        }
    }

    pub fn refreshing(&self) -> bool {
        !self.queue.is_empty() || !self.fetches.is_empty()
    }

    pub fn is_refreshing(&self, feed: u32) -> bool {
        self.queue.contains(&feed) || self.fetches.iter().any(|f| f.feed == feed)
    }

    /// Reads every feed (those already being read are left alone).
    pub fn refresh_all(&mut self) {
        let ids: Vec<u32> = self.store.feeds.iter().map(|f| f.id).collect();
        for id in ids {
            self.refresh(id);
        }
        self.last_refresh = sys::now_ms();
    }

    pub fn refresh(&mut self, id: u32) {
        if self.is_refreshing(id) || self.store.feed(id).is_none() {
            return;
        }
        if !self.refreshing() {
            self.progress = (0, 0);
            self.new_in_refresh = 0;
            self.network_problem = false;
        }
        self.progress.1 += 1;
        self.queue.push_back(id);
        self.pump();
    }

    fn pump(&mut self) {
        while self.fetches.len() < PARALLEL {
            let Some(id) = self.queue.pop_front() else { break };
            let Some(f) = self.store.feed(id) else { continue };
            let (url, discovered) = if f.feed_url.is_empty() { (f.url.clone(), false) } else { (f.feed_url.clone(), true) };
            self.fetches.push(Fetch { feed: id, pending: net::fetch(&url), url, next: VecDeque::new(), discovered });
        }
    }

    fn finish(&mut self, id: u32, error: Option<String>) {
        match error {
            Some(e) => {
                self.errors.insert(id, e);
            }
            None => {
                self.errors.remove(&id);
            }
        }
        self.progress.0 += 1;
        if !self.refreshing() {
            self.status = if self.new_in_refresh > 0 { tf("{0} új cikk.", &[&self.new_in_refresh]) } else { t("Nincs új cikk.").into() };
        }
    }

    /// Handles a feed's answer; returns the next address to try, if any.
    fn answer(&mut self, f: &mut Fetch, r: Result<Response, Error>) -> Option<String> {
        let r = match r {
            Ok(r) if r.ok() => r,
            Ok(r) => {
                let e = tf("a webhely hibát adott (HTTP {0})", &[&r.status]);
                return f.next.pop_front().or_else(|| {
                    self.finish(f.feed, Some(e));
                    None
                });
            }
            Err(e) => {
                if e == Error::Network {
                    self.network_problem = true;
                }
                // A refused site: the other addresses are on the same site, do not ask again.
                if e != Error::Denied {
                    if let Some(n) = f.next.pop_front() {
                        return Some(n);
                    }
                }
                let text = if e == Error::Denied { t("nincs engedélyezve").to_string() } else { e.text().to_string() };
                self.finish(f.feed, Some(text));
                return None;
            }
        };
        let text = text_of(&r.body);
        let base = if r.url.is_empty() { f.url.clone() } else { r.url.clone() };
        if let Some(parsed) = feed::parse(&text, &base) {
            let new = self.store.merge(f.feed, &parsed, sys::now_ms());
            self.new_in_refresh += new;
            if let Some(feed) = self.store.feed_mut(f.feed) {
                if feed.feed_url != base {
                    feed.feed_url = base;
                }
            }
            self.finish(f.feed, None);
            return None;
        }
        if !f.discovered {
            // A web page: the feeds it announces, then the usual places.
            f.discovered = true;
            f.next = feed::discover(&text, &base).into();
        }
        f.next.pop_front().or_else(|| {
            self.finish(f.feed, Some(t("nem található hírcsatorna ezen a címen").into()));
            None
        })
    }

    fn poll_fetches(&mut self) -> bool {
        let mut any = false;
        let fetches = std::mem::take(&mut self.fetches);
        for mut f in fetches {
            match f.pending.poll() {
                None => self.fetches.push(f),
                Some(r) => {
                    any = true;
                    if self.store.feed(f.feed).is_none() {
                        self.progress.0 += 1;
                        continue;
                    }
                    if let Some(next) = self.answer(&mut f, r) {
                        f.pending = net::fetch(&next);
                        f.url = next;
                        self.fetches.push(f);
                    }
                }
            }
        }
        self.pump();
        any
    }

    /// Downloads the open article's pictures (when its feed shows them) and decodes them.
    fn poll_images(&mut self) -> bool {
        let mut any = false;
        for img in self.images.values_mut() {
            if let Img::Loading(p) = img {
                if let Some(r) = p.poll() {
                    any = true;
                    *img = match r {
                        Ok(r) if r.ok() => image::decode(&r.body).map(Img::Decoded).unwrap_or(Img::Failed),
                        _ => Img::Failed,
                    };
                }
            }
        }
        let wanted = self.wanted_images();
        let mut loading = self.images.values().filter(|i| matches!(i, Img::Loading(_))).count();
        for url in wanted {
            if loading >= PARALLEL_IMAGES {
                break;
            }
            if !self.images.contains_key(&url) {
                self.images.insert(url.clone(), Img::Loading(net::fetch(&url)));
                loading += 1;
                any = true;
            }
        }
        // Forget the pictures of earlier articles once there are many.
        if self.images.len() > 60 {
            let keep = self.wanted_images();
            self.images.retain(|u, i| keep.contains(u) || matches!(i, Img::Loading(_)));
        }
        any
    }

    pub fn wanted_images(&self) -> Vec<String> {
        let Some(o) = &self.open else { return vec![] };
        if !o.images {
            return vec![];
        }
        let mut v: Vec<String> = vec![];
        for b in &o.chapter.blocks {
            if let Kind::Image { path, .. } = &b.kind {
                if !v.contains(path) {
                    v.push(path.clone());
                }
            }
        }
        v.truncate(MAX_IMAGES);
        v
    }

    fn poll_files(&mut self) -> bool {
        let jobs = std::mem::take(&mut self.file_jobs);
        let busy = !jobs.is_empty();
        for mut job in jobs {
            let done = match &mut job {
                FileJob::ImportPick(p) => p.poll().map(|r| {
                    if let Some(path) = r.ok().and_then(|v| v.into_iter().next()) {
                        self.file_jobs.push(FileJob::ImportRead(files::read(&path)));
                    }
                }),
                FileJob::ImportRead(p) => p.poll().map(|r| match r {
                    Ok(bytes) => self.import_opml(&text_of(&bytes)),
                    Err(e) => self.status = tf("Nem sikerült beolvasni: {0}", &[&e.text()]),
                }),
                FileJob::ExportPick(p) => p.poll().map(|r| {
                    if let Ok(path) = r {
                        let text = feed::write_opml(t("FluxOS hírforrások"), &self.store.outlines());
                        self.file_jobs.push(FileJob::ExportWrite(files::write(&path, text.as_bytes())));
                    }
                }),
                FileJob::ExportWrite(p) => p.poll().map(|r| {
                    self.status = match r {
                        Ok(()) => t("A hírforrások listája elmentve (OPML).").into(),
                        Err(e) => tf("A mentés nem sikerült: {0}", &[&e.text()]),
                    }
                }),
            };
            if done.is_none() {
                self.file_jobs.push(job);
            }
        }
        busy
    }

    /// Everything waiting on the host; true if something changed or is still on its way.
    pub fn poll(&mut self) -> bool {
        let a = self.poll_fetches();
        let b = self.poll_images();
        let c = self.poll_files();
        if self.store.dirty() && !self.store.save() {
            self.status = t("Az adatok mentése nem sikerült.").into();
        }
        a || b || c || self.refreshing()
    }

    // --- actions ---

    /// Adds a feed (or a site) by what the user typed, and reads it.
    pub fn add(&mut self, typed: &str, folder: &str) -> Result<u32, &'static str> {
        let url = feed::normalize_input(typed).ok_or(t("Ez nem webcím (például telex.hu vagy https://pelda.hu/rss)."))?;
        if self.store.has_url(&url) {
            return Err(t("Ez a hírforrás már szerepel a listában."));
        }
        let id = self.store.add_feed(&url, folder);
        self.refresh(id);
        Ok(id)
    }

    pub fn import_opml(&mut self, text: &str) {
        let list = feed::parse_opml(text);
        if list.is_empty() {
            self.status = t("Ebben a fájlban nincs hírforrás (OPML).").into();
            return;
        }
        let mut added = 0;
        for o in list {
            if self.store.has_url(&o.url) {
                continue;
            }
            let id = self.store.add_feed(&o.url, &o.folder);
            if !o.title.is_empty() {
                if let Some(f) = self.store.feed_mut(id) {
                    f.title = o.title.clone();
                }
            }
            self.refresh(id);
            added += 1;
        }
        self.status = tf("{0} hírforrás hozzáadva.", &[&added]);
    }

    pub fn start_import(&mut self) {
        self.file_jobs.push(FileJob::ImportPick(files::open_dialog(&["opml", "xml"], false)));
    }

    pub fn start_export(&mut self) {
        self.file_jobs.push(FileJob::ExportPick(files::save_dialog("hirforrasok.opml", &["opml"])));
    }

    pub fn remove(&mut self, id: u32) {
        self.store.remove_feed(id);
        self.errors.remove(&id);
        self.queue.retain(|f| *f != id);
        if self.view == View::Feed(id) {
            self.view = View::All;
        }
        if self.selected.as_ref().is_some_and(|s| s.0 == id) {
            self.select(None);
        }
    }

    pub fn set_images(&mut self, id: u32, on: bool) {
        if let Some(f) = self.store.feed_mut(id) {
            f.images = on;
        }
        if self.open.as_ref().is_some_and(|o| o.feed == id) {
            let sel = self.selected.clone();
            self.select(sel);
        }
    }

    /// The articles of the current view, newest first. The open one stays in
    /// the list even when "unread only" would hide it.
    pub fn visible(&self) -> Vec<usize> {
        let folder_of = |id: u32| self.store.feed(id).map(|f| f.folder.as_str()).unwrap_or("");
        let mut v: Vec<usize> = self
            .store
            .articles
            .iter()
            .enumerate()
            .filter(|(_, a)| match &self.view {
                View::All => true,
                View::Starred => a.starred,
                View::Folder(f) => folder_of(a.feed) == f,
                View::Feed(id) => a.feed == *id,
            })
            .filter(|(_, a)| !self.unread_only || !a.read || self.selected.as_ref().is_some_and(|(f, k)| *f == a.feed && *k == a.key))
            .map(|(i, _)| i)
            .collect();
        v.sort_by(|&x, &y| self.store.articles[y].time().total_cmp(&self.store.articles[x].time()));
        v
    }

    pub fn article(&self, feed: u32, key: &str) -> Option<&Article> {
        self.store.articles.iter().find(|a| a.feed == feed && a.key == key)
    }

    /// Opens an article (marks it read) and prepares its text.
    pub fn select(&mut self, sel: Option<(u32, String)>) {
        self.layout = None;
        self.open = None;
        self.selected = sel.clone();
        let Some((feed, key)) = sel else { return };
        self.store.set_read(feed, &key, true);
        let Some(a) = self.article(feed, &key) else { return };
        let images = self.store.feed(feed).is_some_and(|f| f.images);
        let base = if a.link.is_empty() { self.store.feed(feed).map(|f| if f.feed_url.is_empty() { f.url.clone() } else { f.feed_url.clone() }).unwrap_or_default() } else { a.link.clone() };
        let resolve = |href: &str| feed::resolve_url(&base, href).map(|u| (u, None));
        let mut chapter = parse_html(&a.html, &resolve);
        if images {
            let lead = a.image.clone();
            if !lead.is_empty() && !chapter.blocks.iter().any(|b| matches!(&b.kind, Kind::Image { path, .. } if *path == lead)) {
                chapter.blocks.insert(0, fluxos_richtext::content::Block { kind: Kind::Image { path: lead, alt: String::new() }, runs: vec![], indent: 0, center: true, note: false });
            }
        } else {
            chapter.blocks.retain(|b| !matches!(b.kind, Kind::Image { .. }));
        }
        self.open = Some(Open { feed, key, chapter, images });
    }

    pub fn open_original(&mut self) {
        let Some((f, k)) = &self.selected else { return };
        let Some(link) = self.article(*f, k).map(|a| a.link.clone()) else { return };
        if net::open_in_browser(&link).is_err() {
            self.status = t("A cikk címe nem nyitható meg.").into();
        }
    }

    /// Marks the current view's articles read.
    pub fn mark_view_read(&mut self) {
        let which: Vec<(u32, String)> = self.visible().into_iter().map(|i| (self.store.articles[i].feed, self.store.articles[i].key.clone())).collect();
        self.store.mark_all_read(&which);
    }

    pub fn total_unread(&self) -> usize {
        self.store.articles.iter().filter(|a| !a.read).count()
    }

    fn update_title(&mut self) {
        let n = self.total_unread();
        let title = if n > 0 { tf("Hírolvasó — {0} olvasatlan", &[&n]) } else { t("Hírolvasó").to_string() };
        if title != self.title {
            sys::set_title(&title);
            self.title = title;
        }
    }

    /// Refreshes on the first frame and every 30 minutes.
    fn schedule(&mut self, ctx: &egui::Context) {
        let now = sys::now_ms();
        if !self.started {
            self.started = true;
            self.refresh_all();
        } else if !self.refreshing() && now - self.last_refresh >= REFRESH_EVERY_MS {
            self.refresh_all();
        }
        ctx.request_repaint_after(std::time::Duration::from_secs(60));
    }
}

impl EguiApp for News {
    fn new(ctx: &egui::Context) -> Self {
        i18n::register(&CATALOGS);
        fluxos_egui::fonts::with_document_fonts(ctx);
        News::load()
    }

    fn settings_changed(&mut self) {
        self.title.clear();
        self.layout = None;
    }

    /// An .opml file opened with the reader ("Megnyitás ezzel"): its feeds are added.
    fn open_file(&mut self, path: String) {
        self.file_jobs.push(FileJob::ImportRead(files::read(&path)));
    }

    fn ui(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        self.schedule(&ctx);
        if self.poll() {
            ctx.request_repaint();
        }
        self.update_title();
        self.draw(ui);
    }
}

fluxos_egui::egui_app!(News);

#[cfg(test)]
mod tests {
    use super::*;

    const FEED: &[u8] = r#"<?xml version="1.0"?><rss version="2.0"><channel><title>Telex</title><link>https://telex.hu/</link>
<item><title>Egy</title><link>https://telex.hu/a/1</link><pubDate>Tue, 15 Dec 2026 10:00:00 +0100</pubDate><description>&lt;p&gt;Els&#337; &lt;a href="/b/2"&gt;cikk&lt;/a&gt;&lt;img src="https://kep.telex.hu/1.png"&gt;&lt;/p&gt;</description></item>
<item><title>Kettő</title><link>https://telex.hu/a/2</link><pubDate>Tue, 15 Dec 2026 11:00:00 +0100</pubDate><description>Második.</description></item>
</channel></rss>"#.as_bytes();

    fn app() -> News {
        let mut n = News::new(&egui::Context::default());
        n.started = true;
        n
    }

    fn settle(n: &mut News) {
        for _ in 0..40 {
            if !n.poll() {
                return;
            }
        }
    }

    fn feed_id(n: &News, url: &str) -> u32 {
        n.store.feeds.iter().find(|f| f.url == url).unwrap().id
    }

    #[test]
    fn every_text_is_translated() {
        let problems = i18n::check(std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/src")), &CATALOGS);
        assert!(problems.is_empty(), "{problems:#?}");
    }

    #[test]
    fn presets_and_finding_the_feed_on_the_home_page() {
        sys::test_net_put("https://telex.hu/rss", 200, "application/rss+xml", FEED);
        sys::test_net_put("https://telex.hu/", 200, "text/html", br#"<html><head><link rel="alternate" type="application/rss+xml" href="/rss"></head><body>x</body></html>"#);
        sys::test_net_put("https://24.hu/feed/", 200, "application/rss+xml; charset=UTF-8", FEED);
        sys::test_net_fail("https://hang.hu/", -9);
        sys::test_net_fail("https://www.valaszonline.hu/", -3);
        let mut n = app();
        assert_eq!(n.store.feeds.iter().map(|f| f.title.as_str()).collect::<Vec<_>>(), vec!["Telex", "Válasz Online", "24.hu", "Hang.hu"]);
        n.refresh_all();
        settle(&mut n);
        let telex = feed_id(&n, "https://telex.hu/");
        assert_eq!(n.store.feed(telex).unwrap().feed_url, "https://telex.hu/rss", "found on the home page and kept");
        assert_eq!(n.store.unread(telex), 2);
        assert_eq!(n.errors.len(), 2, "{:?}", n.errors);
        assert!(n.network_problem && n.errors[&feed_id(&n, "https://www.valaszonline.hu/")].contains("engedély"));
        assert_eq!(n.progress, (4, 4));
        assert!(n.status.contains('4'), "{}", n.status);
        // Written to the app's data and read back the same.
        let back = Store::load().unwrap();
        assert_eq!(back.articles.len(), 4);
        // A second refresh goes straight to the feed and brings nothing new.
        n.refresh(telex);
        settle(&mut n);
        assert_eq!(n.store.articles.len(), 4);
    }

    #[test]
    fn reading_starring_and_the_views() {
        sys::test_net_put("https://p.hu/rss", 200, "application/rss+xml", FEED);
        let mut n = app();
        for id in n.store.feeds.iter().map(|f| f.id).collect::<Vec<_>>() {
            n.remove(id);
        }
        assert!(n.add("valami", "").is_err());
        let id = n.add("p.hu/rss", "Napi").unwrap();
        assert!(n.add("https://p.hu/rss", "").is_err(), "no duplicates");
        settle(&mut n);
        let v = n.visible();
        assert_eq!(v.iter().map(|&i| n.store.articles[i].title.as_str()).collect::<Vec<_>>(), vec!["Kettő", "Egy"], "newest first");
        let first = (id, n.store.articles[v[1]].key.clone());
        n.select(Some(first.clone()));
        assert!(n.article(id, &first.1).unwrap().read);
        let o = n.open.as_ref().unwrap();
        assert!(!o.images && !o.chapter.blocks.iter().any(|b| matches!(b.kind, Kind::Image { .. })), "pictures are off by default");
        let link = o.chapter.blocks[0].runs.iter().find_map(|r| r.link.clone()).unwrap();
        assert_eq!(link.0, "https://telex.hu/b/2", "links are made absolute");
        n.unread_only = true;
        assert_eq!(n.visible().len(), 2, "the open article stays in the list");
        n.select(None);
        assert_eq!(n.visible().len(), 1);
        n.store.toggle_star(id, &first.1);
        n.view = View::Starred;
        n.unread_only = false;
        assert_eq!(n.visible().len(), 1);
        n.view = View::Folder("Napi".into());
        assert_eq!(n.visible().len(), 2);
        n.mark_view_read();
        assert_eq!(n.total_unread(), 0);
        n.open_original();
        n.select(Some(first));
        n.open_original();
        assert_eq!(sys::test_take_opened_urls(), vec!["https://telex.hu/a/1"]);
    }

    #[test]
    fn pictures_when_turned_on() {
        sys::test_net_put("https://p.hu/rss", 200, "application/rss+xml", FEED);
        let mut png = Vec::new();
        {
            let mut e = ::png::Encoder::new(&mut png, 4, 3);
            e.set_color(::png::ColorType::Rgb);
            e.write_header().unwrap().write_image_data(&[90u8; 36]).unwrap();
        }
        sys::test_net_put("https://kep.telex.hu/1.png", 200, "image/png", &png);
        let mut n = app();
        let id = n.add("https://p.hu/rss", "").unwrap();
        settle(&mut n);
        let key = n.store.articles.iter().find(|a| a.title == "Egy").unwrap().key.clone();
        n.select(Some((id, key)));
        assert!(n.images.is_empty());
        n.set_images(id, true);
        settle(&mut n);
        assert!(matches!(n.images.get("https://kep.telex.hu/1.png"), Some(Img::Decoded(p)) if p.w == 4 && p.h == 3));
        assert!(Store::load().unwrap().feed(id).unwrap().images, "the choice is kept");
    }

    #[test]
    fn opml_import() {
        let mut n = app();
        sys::test_put_shared("Letöltések/lista.opml", br#"<opml><body><outline text="X" xmlUrl="https://x.hu/rss"/></body></opml>"#);
        n.open_file("Letöltések/lista.opml".into());
        settle(&mut n);
        assert!(n.store.has_url("https://x.hu/rss"));
        n.import_opml(r#"<opml><body><outline text="Kultúra"><outline text="Új" xmlUrl="https://uj.hu/rss"/><outline text="Telex" xmlUrl="https://24.hu/feed/"/></outline></body></opml>"#);
        assert!(n.status.contains('1'), "{}", n.status);
        let f = n.store.feeds.iter().find(|f| f.url == "https://uj.hu/rss").unwrap();
        assert_eq!((f.title.as_str(), f.folder.as_str()), ("Új", "Kultúra"));
    }
}
