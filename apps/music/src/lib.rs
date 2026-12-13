//! Zenelejátszó — music player (egui, ABI v2, Z3c2).
//!
//! The library is every sound file under Dokumentumok/Zene (tags read with
//! RANGE_READ and kept in the app's data). One play queue with shuffle and
//! repeat. The sound itself plays in the host (`audio`): the browser decodes,
//! it goes on while the window is minimized, stops when it closes, and the
//! media keys work. The queue, the track, the position and the volume are kept,
//! so it continues (paused) after a restart.

pub mod image;
pub mod library;
pub mod queue;
pub mod tags;

use egui::{Align, Color32, Layout, Pos2, Rect, RichText, Sense, Stroke, TextEdit, Vec2};
use egui_extras::{Column, TableBuilder};
use fluxos_egui::audio::{self, Event, MediaKey};
use fluxos_egui::files::{self, Error};
use fluxos_egui::i18n::{self, Catalog, Lang};
use fluxos_egui::theme::palette;
use fluxos_egui::{data, sys, t, tf, EguiApp, FileErrorText};
use library::{file_stem, search_words, Library, Scan, TagReader, Track};
use queue::{Queue, Repeat};
use std::collections::HashMap;

pub const CATALOGS: [Catalog; 3] = [
    Catalog { lang: Lang::En, text: include_str!("../lang/en.txt") },
    Catalog { lang: Lang::De, text: include_str!("../lang/de.txt") },
    Catalog { lang: Lang::Fr, text: include_str!("../lang/fr.txt") },
];

const LIBRARY_FILE: &str = "library.tsv";
const STATE_FILE: &str = "player.tsv";
const STATE_HEADER: &str = "FLUXOS-PLAYER 1";
/// "Previous" within this many seconds goes to the previous track, after it restarts this one.
const RESTART_AFTER_MS: u32 = 3000;

fn hungarian() -> bool {
    i18n::lang() == Lang::Hu
}

pub fn clock(ms: u32) -> String {
    let s = ms / 1000;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

/// What is known about the track that plays now.
#[derive(Default)]
pub struct Now {
    pub path: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    cover: Option<(usize, usize, Vec<u8>)>,
    texture: Option<egui::TextureHandle>,
}

#[derive(Default)]
pub struct Player {
    pub loaded: bool,
    pub playing: bool,
    /// Play as soon as it is loaded.
    pub autoplay: bool,
    pub position_ms: u32,
    pub duration_ms: u32,
    /// Seek to this (seconds) once loaded.
    pub seek_on_load: Option<f64>,
    /// While the position slider is dragged.
    scrub: Option<f64>,
    /// Tracks that failed one after another (stops skipping when all did).
    failures: usize,
}

pub struct Music {
    pub library: Library,
    scan: Option<Scan>,
    pub queue: Queue,
    pub player: Player,
    pub volume: f32,
    pub now: Now,
    reader: Option<TagReader>,
    /// Tags of files outside the library (opened from Files), by path.
    extra: HashMap<String, Track>,
    pub search: String,
    pub selected: Option<String>,
    pub status: String,
    title: String,
    last_saved_ms: u32,
    /// The queue item last scrolled into view.
    scrolled_to: Option<usize>,
}

impl Music {
    // --- tracks ---------------------------------------------------------------

    /// What to show for a path: the library's tags, or what was read, or the file name.
    pub fn track_info(&self, path: &str) -> (String, String) {
        match self.library.find(path).or_else(|| self.extra.get(path)) {
            Some(t) => (t.title.clone(), t.artist.clone()),
            None => (file_stem(path), String::new()),
        }
    }

    /// The library rows the search lets through.
    pub fn visible(&self) -> Vec<&Track> {
        let words = search_words(&self.search);
        self.library.tracks.iter().filter(|t| t.matches(&words)).collect()
    }

    // --- playing ----------------------------------------------------------------

    /// Loads the queue's current track; plays it if `play`.
    fn start_current(&mut self, play: bool) {
        let Some(path) = self.queue.current_path().map(str::to_string) else {
            self.stop();
            return;
        };
        self.player = Player { autoplay: play, failures: self.player.failures, ..Player::default() };
        if let Err(e) = audio::load(&path) {
            self.failed(&path, e);
            return;
        }
        let (title, artist) = self.track_info(&path);
        let album = self.library.find(&path).or_else(|| self.extra.get(&path)).map(|t| t.album.clone()).unwrap_or_default();
        self.now = Now { path: path.clone(), title, artist, album, cover: None, texture: None };
        audio::set_metadata(&self.now.title, &self.now.artist, &self.now.album);
        // The cover (and tags of a file from outside the library) are read now.
        self.reader = Some(TagReader::new(&path, true, hungarian()));
        self.save_state();
    }

    /// Plays the visible library from `path` on (a new queue).
    pub fn play_from(&mut self, path: &str) {
        let items: Vec<String> = self.visible().iter().map(|t| t.path.clone()).collect();
        let start = items.iter().position(|p| p == path).unwrap_or(0);
        self.queue.set(items, start);
        self.player.failures = 0;
        self.start_current(true);
    }

    pub fn enqueue(&mut self, path: &str) {
        let i = self.queue.add(path);
        if self.queue.current().is_none() {
            self.queue.jump(i);
            self.start_current(false);
        }
        self.status = tf("A sorba került: {0}", &[&self.track_info(path).0]);
        self.save_state();
    }

    pub fn play_pause(&mut self) {
        if self.queue.current().is_none() {
            if let Some(first) = self.visible().first().map(|t| t.path.clone()) {
                self.play_from(&first);
            }
        } else if self.player.playing {
            audio::pause();
        } else if self.player.loaded {
            audio::play();
        } else {
            self.player.autoplay = true;
            if self.now.path.is_empty() {
                self.start_current(true);
            }
        }
    }

    pub fn next(&mut self, auto: bool) {
        match self.queue.next(auto) {
            Some(_) => self.start_current(true),
            None => {
                // The end of the queue: back to its start, stopped.
                audio::pause();
                self.player.playing = false;
                if !auto {
                    return;
                }
                self.queue.jump(0);
                self.start_current(false);
            }
        }
    }

    pub fn previous(&mut self) {
        if self.player.position_ms > RESTART_AFTER_MS {
            audio::seek(0.0);
            return;
        }
        if self.queue.previous().is_some() {
            self.start_current(self.player.playing || self.player.autoplay);
        }
    }

    pub fn stop(&mut self) {
        audio::stop();
        self.player = Player::default();
        self.now = Now::default();
        self.reader = None;
    }

    fn failed(&mut self, path: &str, e: Error) {
        let name = self.track_info(path).0;
        self.status = match e {
            Error::InvalidPath => tf("Ezt a fájlt a böngésző nem tudja lejátszani: {0}", &[&name]),
            Error::Locked => t("A széf bezárult, ezért a belőle szóló zene leállt.").to_string(),
            Error::Denied if self.player.loaded => t("A böngésző csak kattintás után enged hangot: kattints a lejátszás gombra.").to_string(),
            e => format!("{name}: {}", e.text()),
        };
        self.player.playing = false;
        // A broken file is skipped while playing, until every track failed once.
        let skip = matches!(e, Error::InvalidPath | Error::NotFound) && self.player.autoplay;
        self.player.failures += 1;
        if skip && self.player.failures < self.queue.items.len() {
            self.next(false);
        }
    }

    fn on_audio(&mut self, ev: Event) {
        match ev {
            Event::Loaded { duration_ms } => {
                self.player.loaded = true;
                self.player.duration_ms = duration_ms;
                if let Some(s) = self.player.seek_on_load.take() {
                    audio::seek(s);
                    self.player.position_ms = (s * 1000.0) as u32;
                }
                if self.player.autoplay {
                    audio::play();
                }
            }
            Event::Playing => {
                self.player.playing = true;
                self.player.failures = 0;
                if self.status == t("A böngésző csak kattintás után enged hangot: kattints a lejátszás gombra.") {
                    self.status.clear();
                }
            }
            Event::Paused => {
                self.player.playing = false;
                self.save_state();
            }
            Event::Time { position_ms, duration_ms } => {
                self.player.position_ms = position_ms;
                if duration_ms > 0 {
                    self.player.duration_ms = duration_ms;
                }
                if position_ms.abs_diff(self.last_saved_ms) > 10_000 {
                    self.save_state();
                }
            }
            Event::Ended => self.next(true),
            Event::Error(e) => {
                let path = self.now.path.clone();
                self.failed(&path, e);
            }
            Event::Key(k) => match k {
                MediaKey::Play => {
                    if !self.player.playing {
                        self.play_pause();
                    }
                }
                MediaKey::Pause => audio::pause(),
                MediaKey::Next => self.next(false),
                MediaKey::Previous => self.previous(),
                MediaKey::Seek(ms) => audio::seek(ms as f64 / 1000.0),
            },
        }
    }

    // --- keeping state ----------------------------------------------------------

    fn save_state(&mut self) {
        self.last_saved_ms = self.player.position_ms;
        let repeat = match self.queue.repeat {
            Repeat::Off => 0,
            Repeat::All => 1,
            Repeat::One => 2,
        };
        let cur = self.queue.current().map(|c| c.to_string()).unwrap_or_default();
        let mut s = format!(
            "{STATE_HEADER}\n{}\t{}\t{repeat}\t{cur}\t{}\n",
            self.volume,
            self.queue.shuffle as u8,
            self.player.position_ms
        );
        for p in &self.queue.items {
            s += &p.replace('\n', " ");
            s.push('\n');
        }
        if data::write(STATE_FILE, s.as_bytes()).is_err() {
            self.status = t("A lejátszási sor mentése nem sikerült.").into();
        }
    }

    fn load_state(&mut self) {
        let text = data::read_string(STATE_FILE).unwrap_or_default();
        let mut lines = text.lines();
        if lines.next() != Some(STATE_HEADER) {
            return;
        }
        let head: Vec<&str> = lines.next().unwrap_or("").split('\t').collect();
        let items: Vec<String> = lines.filter(|l| !l.is_empty()).map(str::to_string).collect();
        if head.len() != 5 {
            return;
        }
        self.volume = head[0].parse::<f32>().unwrap_or(0.8).clamp(0.0, 1.0);
        self.queue.repeat = match head[2] {
            "1" => Repeat::All,
            "2" => Repeat::One,
            _ => Repeat::Off,
        };
        let cur: Option<usize> = head[3].parse().ok().filter(|&c| c < items.len());
        self.queue.set(items, cur.unwrap_or(usize::MAX));
        self.queue.set_shuffle(head[1] == "1");
        audio::set_volume(self.volume);
        if cur.is_some() {
            let pos = head[4].parse::<u32>().unwrap_or(0);
            self.start_current(false);
            self.player.seek_on_load = Some(pos as f64 / 1000.0);
            self.player.position_ms = pos;
            self.save_state();
        }
    }

    // --- background work -----------------------------------------------------------

    fn rescan(&mut self) {
        if self.scan.is_none() {
            self.scan = Some(Scan::new(Library::parse(&self.library.serialize()), hungarian()));
        }
    }

    /// Polls everything; true while something is in flight.
    fn poll(&mut self) -> bool {
        for ev in audio::take_events() {
            self.on_audio(ev);
        }
        if files::take_changed() {
            self.rescan();
        }
        if let Some(s) = &mut self.scan {
            if let Some(lib) = s.update() {
                self.library = lib;
                self.scan = None;
                if data::write(LIBRARY_FILE, self.library.serialize().as_bytes()).is_err() {
                    self.status = t("A zenetár mentése nem sikerült.").into();
                }
                // Titles of what is queued may have become known.
                if let Some(t) = self.library.find(&self.now.path) {
                    if self.now.title != t.title || self.now.artist != t.artist {
                        self.now.title = t.title.clone();
                        self.now.artist = t.artist.clone();
                        self.now.album = t.album.clone();
                        audio::set_metadata(&self.now.title, &self.now.artist, &self.now.album);
                    }
                }
            }
        }
        if let Some(r) = &mut self.reader {
            if let Some(res) = r.update() {
                let path = r.path.clone();
                self.reader = None;
                if let (Ok(tags), true) = (res, path == self.now.path) {
                    if self.library.find(&path).is_none() && !tags.is_empty() {
                        let track = Track::new(&path, 0, 0.0, &tags);
                        self.now.title = track.title.clone();
                        self.now.artist = track.artist.clone();
                        self.now.album = track.album.clone();
                        audio::set_metadata(&self.now.title, &self.now.artist, &self.now.album);
                        self.extra.insert(path, track);
                    }
                    self.now.cover = tags
                        .cover
                        .and_then(|c| image::decode(&c).ok())
                        .map(|(w, h, rgba)| image::shrink(w, h, rgba, 512));
                    self.now.texture = None;
                }
            }
        }
        self.scan.is_some() || self.reader.is_some()
    }

    fn update_title(&mut self) {
        let title = if self.now.path.is_empty() {
            t("Zenelejátszó").to_string()
        } else if self.now.artist.is_empty() {
            self.now.title.clone()
        } else {
            format!("{} – {}", self.now.title, self.now.artist)
        };
        if title != self.title {
            sys::set_title(&title);
            self.title = title;
        }
    }

    // --- UI ---------------------------------------------------------------------

    fn top_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.add(TextEdit::singleline(&mut self.search).hint_text(t("Keresés a zenetárban")).desired_width(280.0));
            if ui.add_enabled(self.scan.is_none(), egui::Button::new(t("Frissítés"))).on_hover_text(t("A Dokumentumok/Zene mappa újraolvasása")).clicked() {
                self.rescan();
            }
            if let Some(s) = &self.scan {
                let (done, all) = s.progress();
                ui.spinner();
                ui.label(RichText::new(if s.listed { tf("Címkék olvasása: {0} / {1}", &[&done, &all]) } else { t("A Zene mappa olvasása…").to_string() }).color(palette::MUTED));
            } else if !self.status.is_empty() {
                ui.label(RichText::new(&self.status).color(palette::MUTED));
            }
        });
    }

    fn library_table(&mut self, ui: &mut egui::Ui) {
        let rows: Vec<Track> = self.visible().into_iter().cloned().collect();
        if rows.is_empty() {
            ui.centered_and_justified(|ui| {
                let text = if self.library.tracks.is_empty() {
                    t("A zenetár üres. Másold a zenéidet a Dokumentumok/Zene mappába (mp3, m4a, ogg, opus, flac, wav), vagy nyiss meg egy hangfájlt a Fájlkezelőben.")
                } else {
                    t("Nincs ilyen szám a zenetárban.")
                };
                ui.label(RichText::new(text).color(palette::MUTED));
            });
            return;
        }
        let playing = self.now.path.clone();
        let mut action: Option<(bool, String)> = None;
        TableBuilder::new(ui)
            .striped(true)
            .sense(Sense::click())
            .cell_layout(Layout::left_to_right(Align::Center))
            .column(Column::initial(34.0))
            .column(Column::remainder().at_least(140.0).clip(true))
            .column(Column::initial(150.0).clip(true))
            .column(Column::initial(150.0).clip(true))
            .header(26.0, |mut h| {
                for label in ["#", t("Cím"), t("Előadó"), t("Album")] {
                    h.col(|ui| {
                        ui.label(RichText::new(label).strong());
                    });
                }
            })
            .body(|body| {
                body.rows(26.0, rows.len(), |mut row| {
                    let r = &rows[row.index()];
                    let is_now = r.path == playing;
                    row.set_selected(self.selected.as_deref() == Some(r.path.as_str()));
                    let strong = |s: &str| if is_now { RichText::new(s).color(palette::ACCENT_LIGHT).strong() } else { RichText::new(s) };
                    row.col(|ui| {
                        ui.label(RichText::new(r.track.map(|n| n.to_string()).unwrap_or_default()).color(palette::MUTED));
                    });
                    row.col(|ui| {
                        ui.label(strong(&r.title));
                    });
                    row.col(|ui| {
                        ui.label(RichText::new(&r.artist).color(palette::MUTED));
                    });
                    row.col(|ui| {
                        ui.label(RichText::new(&r.album).color(palette::MUTED));
                    });
                    let resp = row.response();
                    if resp.double_clicked() {
                        action = Some((true, r.path.clone()));
                    } else if resp.clicked() {
                        self.selected = Some(r.path.clone());
                    }
                    resp.context_menu(|ui| {
                        if ui.button(t("Lejátszás")).clicked() {
                            action = Some((true, r.path.clone()));
                            ui.close();
                        }
                        if ui.button(t("Hozzáadás a sorhoz")).clicked() {
                            action = Some((false, r.path.clone()));
                            ui.close();
                        }
                    });
                });
            });
        match action {
            Some((true, p)) => self.play_from(&p),
            Some((false, p)) => self.enqueue(&p),
            None => {}
        }
    }

    fn now_playing(&mut self, ui: &mut egui::Ui) {
        let side = ui.available_width().min(240.0);
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(side), Sense::hover());
        if self.now.texture.is_none() {
            if let Some((w, h, rgba)) = &self.now.cover {
                let img = egui::ColorImage::from_rgba_unmultiplied([*w, *h], rgba);
                self.now.texture = Some(ui.ctx().load_texture("cover", img, egui::TextureOptions::LINEAR));
            }
        }
        match &self.now.texture {
            Some(tex) => {
                let [w, h] = tex.resolution();
                let s = side / w.max(h) as f32;
                let r = Rect::from_center_size(rect.center(), Vec2::new(w as f32 * s, h as f32 * s));
                ui.painter().image(tex.id(), r, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
            }
            None => draw_placeholder(ui.painter(), rect),
        }
        ui.add_space(6.0);
        if self.now.path.is_empty() {
            ui.label(RichText::new(t("Nem szól semmi.")).color(palette::MUTED));
        } else {
            ui.add(egui::Label::new(RichText::new(&self.now.title).heading()).truncate());
            let artist = if self.now.artist.is_empty() { t("Ismeretlen előadó") } else { self.now.artist.as_str() };
            ui.add(egui::Label::new(RichText::new(artist)).truncate());
            if !self.now.album.is_empty() {
                ui.add(egui::Label::new(RichText::new(&self.now.album).color(palette::MUTED)).truncate());
            }
        }
    }

    fn queue_list(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(RichText::new(tf("Lejátszási sor ({0})", &[&self.queue.items.len()])).strong());
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.add_enabled(!self.queue.items.is_empty(), egui::Button::new(t("Ürítés"))).clicked() {
                    self.stop();
                    self.queue.clear();
                    self.save_state();
                }
            });
        });
        let current = self.queue.current();
        let mut jump = None;
        let mut remove = None;
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            for (i, path) in self.queue.items.iter().enumerate() {
                let (title, artist) = self.track_info(path);
                let text = if artist.is_empty() { title } else { format!("{title} – {artist}") };
                let rich = if Some(i) == current { RichText::new(text).color(palette::ACCENT_LIGHT).strong() } else { RichText::new(text) };
                let resp = ui.add(egui::Label::new(rich).truncate().sense(Sense::click()));
                if Some(i) == current && self.scrolled_to != current {
                    resp.scroll_to_me(Some(Align::Center));
                    self.scrolled_to = current;
                }
                if resp.double_clicked() {
                    jump = Some(i);
                }
                resp.context_menu(|ui| {
                    if ui.button(t("Lejátszás")).clicked() {
                        jump = Some(i);
                        ui.close();
                    }
                    if ui.button(t("Eltávolítás a sorból")).clicked() {
                        remove = Some(i);
                        ui.close();
                    }
                });
            }
        });
        if let Some(i) = jump {
            self.queue.jump(i);
            self.player.failures = 0;
            self.start_current(true);
        }
        if let Some(i) = remove {
            let was_current = Some(i) == current;
            self.queue.remove(i);
            if was_current {
                if self.queue.current().is_some() {
                    self.start_current(self.player.playing);
                } else {
                    self.stop();
                }
            }
            self.save_state();
        }
    }

    fn controls(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let has = !self.queue.items.is_empty() || !self.library.tracks.is_empty();
            if control(ui, Glyph::Previous, 34.0, has).on_hover_text(t("Előző")).clicked() {
                self.previous();
            }
            let glyph = if self.player.playing { Glyph::Pause } else { Glyph::Play };
            let tip = if self.player.playing { t("Szünet") } else { t("Lejátszás") };
            if control(ui, glyph, 44.0, has).on_hover_text(tip).clicked() {
                self.play_pause();
            }
            if control(ui, Glyph::Next, 34.0, has).on_hover_text(t("Következő")).clicked() {
                self.next(false);
            }
            ui.add_space(8.0);
            let dur = self.player.duration_ms as f64 / 1000.0;
            let mut pos = self.player.scrub.unwrap_or(self.player.position_ms as f64 / 1000.0);
            ui.label(RichText::new(clock((pos * 1000.0) as u32)).monospace().color(palette::MUTED));
            // The right side first (right to left), so the position slider takes what is left.
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().slider_width = 80.0;
                let mut v = self.volume;
                let r = ui.add(egui::Slider::new(&mut v, 0.0..=1.0).show_value(false)).on_hover_text(t("Hangerő"));
                if r.changed() {
                    self.volume = v;
                    audio::set_volume(v);
                }
                if r.drag_stopped() || (r.changed() && !r.dragged()) {
                    self.save_state();
                }
                let rep = match self.queue.repeat {
                    Repeat::Off => t("Ismétlés: ki"),
                    Repeat::All => t("Ismétlés: mind"),
                    Repeat::One => t("Ismétlés: egy szám"),
                };
                if ui.selectable_label(self.queue.repeat != Repeat::Off, rep).clicked() {
                    self.queue.repeat = self.queue.repeat.next();
                    self.save_state();
                }
                if ui.selectable_label(self.queue.shuffle, t("Keverés")).clicked() {
                    self.queue.set_shuffle(!self.queue.shuffle);
                    self.save_state();
                }
                ui.add_space(6.0);
                ui.label(RichText::new(clock(self.player.duration_ms)).monospace().color(palette::MUTED));
                ui.spacing_mut().slider_width = (ui.available_width() - 8.0).max(60.0);
                let resp = ui.add_enabled(self.player.loaded && dur > 0.0, egui::Slider::new(&mut pos, 0.0..=dur.max(0.001)).show_value(false));
                if resp.dragged() {
                    self.player.scrub = Some(pos);
                }
                if resp.drag_stopped() || (resp.changed() && !resp.dragged()) {
                    self.player.scrub = None;
                    self.player.position_ms = (pos * 1000.0) as u32;
                    audio::seek(pos);
                }
            });
        });
    }
}

#[derive(Clone, Copy)]
enum Glyph {
    Previous,
    Play,
    Pause,
    Next,
}

/// A round control button with a painted glyph (no font glyphs needed).
fn control(ui: &mut egui::Ui, g: Glyph, size: f32, enabled: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), if enabled { Sense::click() } else { Sense::hover() });
    let p = ui.painter();
    let main = matches!(g, Glyph::Play | Glyph::Pause);
    let fill = match (main, resp.hovered() && enabled) {
        (true, true) => palette::ACCENT_LIGHT,
        (true, false) => palette::ACCENT,
        (false, true) => palette::PANEL_2,
        (false, false) => Color32::TRANSPARENT,
    };
    p.circle_filled(rect.center(), size / 2.0, fill);
    let fg = if !enabled { palette::MUTED } else if main { Color32::WHITE } else { palette::FG };
    let c = rect.center();
    let s = size * 0.22;
    let tri = |dir: f32, at: Pos2| {
        vec![Pos2::new(at.x - dir * s * 0.6, at.y - s), Pos2::new(at.x - dir * s * 0.6, at.y + s), Pos2::new(at.x + dir * s * 0.8, at.y)]
    };
    match g {
        Glyph::Play => {
            p.add(egui::Shape::convex_polygon(tri(1.0, c + Vec2::new(s * 0.15, 0.0)), fg, Stroke::NONE));
        }
        Glyph::Pause => {
            for dx in [-0.45, 0.45] {
                p.rect_filled(Rect::from_center_size(c + Vec2::new(dx * s, 0.0), Vec2::new(s * 0.5, s * 2.0)), 1.5, fg);
            }
        }
        Glyph::Previous | Glyph::Next => {
            let dir = if matches!(g, Glyph::Next) { 1.0 } else { -1.0 };
            p.add(egui::Shape::convex_polygon(tri(dir, c - Vec2::new(dir * s * 0.25, 0.0)), fg, Stroke::NONE));
            p.rect_filled(Rect::from_center_size(c + Vec2::new(dir * s * 0.85, 0.0), Vec2::new(s * 0.3, s * 2.0)), 1.0, fg);
        }
    }
    resp
}

/// A note on a dark square where there is no cover.
fn draw_placeholder(p: &egui::Painter, r: Rect) {
    p.rect_filled(r, 8.0, palette::PANEL_2);
    let c = r.center();
    let s = r.width() * 0.12;
    p.circle_filled(c + Vec2::new(-s * 0.6, s * 1.3), s * 0.9, palette::MUTED);
    p.rect_filled(Rect::from_min_size(c + Vec2::new(s * 0.1, -s * 2.2), Vec2::new(s * 0.32, s * 3.6)), 1.0, palette::MUTED);
    p.add(egui::Shape::convex_polygon(
        vec![c + Vec2::new(s * 0.1, -s * 2.2), c + Vec2::new(s * 1.6, -s * 1.4), c + Vec2::new(s * 1.6, -s * 0.8), c + Vec2::new(s * 0.1, -s * 1.5)],
        palette::MUTED,
        Stroke::NONE,
    ));
}

impl EguiApp for Music {
    fn new(_ctx: &egui::Context) -> Self {
        i18n::register(&CATALOGS);
        let library = Library::parse(&data::read_string(LIBRARY_FILE).unwrap_or_default());
        let mut m = Music {
            scan: Some(Scan::new(Library::parse(&library.serialize()), hungarian())),
            library,
            queue: Queue::default(),
            player: Player::default(),
            volume: 0.8,
            now: Now::default(),
            reader: None,
            extra: HashMap::new(),
            search: String::new(),
            selected: None,
            status: String::new(),
            title: String::new(),
            last_saved_ms: 0,
            scrolled_to: None,
        };
        m.queue.seed(sys::now_ms() as u64);
        m.load_state();
        audio::set_volume(m.volume);
        m
    }

    /// A sound file opened from Files: to the end of the queue, and it plays now.
    fn open_file(&mut self, path: String) {
        let i = self.queue.items.iter().position(|p| *p == path).unwrap_or_else(|| self.queue.add(&path));
        self.queue.jump(i);
        self.player.failures = 0;
        self.start_current(true);
    }

    fn settings_changed(&mut self) {
        self.title.clear();
    }

    fn ui(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        if self.poll() {
            ctx.request_repaint();
        }
        self.update_title();
        // Space plays or pauses (unless typing in the search field).
        if ui.input(|i| i.key_pressed(egui::Key::Space)) && !ctx.egui_wants_keyboard_input() {
            self.play_pause();
        }
        egui::Panel::top("music-top").show(ui, |ui| {
            ui.add_space(4.0);
            self.top_bar(ui);
            ui.add_space(4.0);
        });
        egui::Panel::bottom("music-controls").show(ui, |ui| {
            ui.add_space(6.0);
            self.controls(ui);
            ui.add_space(6.0);
        });
        egui::Panel::right("music-now").resizable(false).exact_size(280.0).show(ui, |ui| {
            ui.add_space(8.0);
            self.now_playing(ui);
            ui.add_space(10.0);
            ui.separator();
            self.queue_list(ui);
        });
        egui::CentralPanel::default().show(ui, |ui| self.library_table(ui));
    }
}

fluxos_egui::egui_app!(Music);

#[cfg(test)]
mod tests {
    use super::*;
    use tags::build::*;

    fn app() -> Music {
        let _ = data::write(STATE_FILE, b"");
        let _ = data::write(LIBRARY_FILE, b"");
        Music::new(&egui::Context::default())
    }

    fn settle(m: &mut Music) {
        for _ in 0..200 {
            if !m.poll() {
                return;
            }
        }
    }

    fn seed() {
        for (i, (t, a)) in [("Első", "A"), ("Második", "A"), ("Harmadik", "B")].iter().enumerate() {
            let tag = id3v23(&[("TIT2", &[&[3u8][..], t.as_bytes()].concat()), ("TPE1", &[&[3u8][..], a.as_bytes()].concat()), ("TRCK", format!("\x00{}", i + 1).as_bytes())]);
            sys::test_put_shared(&format!("Zene/{i}.mp3"), &tag);
        }
    }

    fn ops() -> Vec<u32> {
        sys::test_take_audio().into_iter().map(|c| c.0).collect()
    }

    #[test]
    fn every_text_is_translated() {
        let problems = i18n::check(std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/src")), &CATALOGS);
        assert!(problems.is_empty(), "{problems:#?}");
    }

    #[test]
    fn plays_through_the_queue_and_wakes_on_events() {
        seed();
        let mut m = app();
        settle(&mut m);
        assert_eq!(m.library.tracks.len(), 3);
        sys::test_take_audio();
        m.play_from("Zene/1.mp3");
        let cmds = sys::test_take_audio();
        assert_eq!(cmds[0], (1, 0.0, "Zene/1.mp3".to_string()), "LOAD");
        assert!(cmds.iter().any(|c| c.0 == 7 && c.2.starts_with("Második\nA")), "META for the media panel");
        audio::on_event(1, 200_000, 0);
        settle(&mut m);
        assert_eq!(ops(), vec![2], "PLAY once loaded");
        audio::on_event(2, 0, 0);
        audio::on_event(4, 5_000, 200_000);
        settle(&mut m);
        assert!(m.player.playing && m.player.position_ms == 5_000);
        audio::on_event(5, 0, 0); // ended
        settle(&mut m);
        assert_eq!(m.now.path, "Zene/2.mp3");
        // The media keys.
        audio::on_event(7, 4, 0); // previous (at 0 s: the previous track)
        settle(&mut m);
        assert_eq!(m.now.path, "Zene/1.mp3");
        sys::test_take_audio();
        audio::on_event(7, 5, 42_000); // seek
        settle(&mut m);
        assert_eq!(sys::test_take_audio(), vec![(5, 42.0, String::new())]);
    }

    #[test]
    fn a_broken_file_is_skipped_and_errors_are_told() {
        seed();
        let mut m = app();
        settle(&mut m);
        m.play_from("Zene/0.mp3");
        audio::on_event(6, -2, 0); // cannot decode
        settle(&mut m);
        assert_eq!(m.now.path, "Zene/1.mp3", "skipped to the next");
        assert!(m.status.contains("Első"), "{}", m.status);
        audio::on_event(6, -8, 0);
        settle(&mut m);
        assert_eq!(m.status, t("A széf bezárult, ezért a belőle szóló zene leállt."));
    }

    #[test]
    fn state_survives_a_restart_paused_at_the_same_place() {
        seed();
        let mut m = app();
        settle(&mut m);
        m.play_from("Zene/2.mp3");
        m.queue.repeat = Repeat::All;
        m.volume = 0.5;
        audio::on_event(1, 200_000, 0);
        audio::on_event(4, 61_000, 200_000);
        audio::on_event(3, 0, 0); // paused: saved
        settle(&mut m);
        sys::test_take_audio();
        let mut again = Music::new(&egui::Context::default());
        settle(&mut again);
        assert_eq!((again.queue.items.len(), again.queue.current_path()), (3, Some("Zene/2.mp3")));
        assert_eq!((again.queue.repeat, again.volume), (Repeat::All, 0.5));
        let cmds = sys::test_take_audio();
        assert!(cmds.iter().any(|c| c.0 == 1) && !cmds.iter().any(|c| c.0 == 2), "loaded, not playing: {cmds:?}");
        audio::on_event(1, 200_000, 0);
        settle(&mut again);
        assert_eq!(sys::test_take_audio(), vec![(5, 61.0, String::new())], "back to where it was");
    }

    #[test]
    fn a_file_from_files_plays_with_its_cover() {
        let png = {
            let mut out = Vec::new();
            let mut e = png::Encoder::new(&mut out, 2, 2);
            e.set_color(png::ColorType::Rgba);
            e.write_header().unwrap().write_image_data(&[255u8; 16]).unwrap();
            out
        };
        let mut apic = vec![0u8];
        apic.extend(b"image/png\0\x03\0");
        apic.extend(&png);
        sys::test_put_shared("Letöltött/dal.mp3", &id3v23(&[("TIT2", b"\x00Vend\xe9g"), ("APIC", &apic)]));
        let mut m = app();
        settle(&mut m);
        m.open_file("Letöltött/dal.mp3".into());
        settle(&mut m);
        assert_eq!((m.now.title.as_str(), m.queue.items.len()), ("Vendég", 1));
        assert!(m.now.cover.is_some(), "cover decoded");
        assert_eq!(m.track_info("Letöltött/dal.mp3").0, "Vendég", "shown by its tag in the queue");
    }

    #[test]
    fn clock_format() {
        assert_eq!((clock(0), clock(61_000), clock(3_725_000)), ("0:00".into(), "1:01".into(), "1:02:05".into()));
    }
}
