//! Lays a chapter out into pages for the current settings and window size
//! (or on one long page, for scrolling).
//! Text is laid out with egui (wrapping, fonts); paragraphs are split between
//! pages at line boundaries. A reading position is (block, character), so it
//! survives a change of font size or window size.

use crate::content::{Block, Chapter, Kind, Run};
use egui::text::{LayoutJob, TextFormat, TextWrapping};
use egui::{Align, Color32, FontFamily, FontId, Galley, Rect, Stroke, Vec2};
use std::ops::Range;
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Theme {
    #[default]
    Light,
    Sepia,
    Dark,
}

pub struct Colors {
    pub paper: Color32,
    pub ink: Color32,
    pub muted: Color32,
    pub link: Color32,
}

impl Theme {
    pub fn colors(self) -> Colors {
        match self {
            Theme::Light => Colors { paper: Color32::from_rgb(0xfb, 0xfb, 0xf8), ink: Color32::from_rgb(0x22, 0x22, 0x22), muted: Color32::from_rgb(0x88, 0x88, 0x88), link: Color32::from_rgb(0x1f, 0x5f, 0x9e) },
            Theme::Sepia => Colors { paper: Color32::from_rgb(0xf4, 0xec, 0xd8), ink: Color32::from_rgb(0x3b, 0x2f, 0x22), muted: Color32::from_rgb(0x8a, 0x7a, 0x62), link: Color32::from_rgb(0x8a, 0x4b, 0x14) },
            Theme::Dark => Colors { paper: Color32::from_rgb(0x1c, 0x1d, 0x20), ink: Color32::from_rgb(0xd8, 0xd6, 0xd0), muted: Color32::from_rgb(0x80, 0x80, 0x80), link: Color32::from_rgb(0x8c, 0xb8, 0xe8) },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settings {
    /// Body text size in points.
    pub size: f32,
    pub serif: bool,
    /// Line height as a multiple of the size.
    pub spacing: f32,
    pub theme: Theme,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { size: 18.0, serif: true, spacing: 1.45, theme: Theme::Light }
    }
}

pub const SIZES: [f32; 8] = [14.0, 16.0, 18.0, 20.0, 22.0, 25.0, 28.0, 32.0];
pub const SPACINGS: [f32; 4] = [1.2, 1.45, 1.7, 2.0];

/// A place in a chapter: block index and character within it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct Pos {
    pub block: usize,
    pub char: usize,
}

pub type Link = ((String, Option<String>), bool);

pub enum Item {
    /// Some lines of a paragraph: galley rows whose galley y is in `g0..g1`, drawn at page y `y`.
    Text { block: usize, galley: Arc<Galley>, x: f32, y: f32, g0: f32, g1: f32, links: Arc<Vec<(Range<usize>, Link)>> },
    Image { block: usize, path: String, rect: Rect },
    Rule { y: f32, x0: f32, x1: f32 },
    /// One table row: cells laid out in their boxes.
    Row { cells: Vec<(Arc<Galley>, Rect)>, rect: Rect, header: bool },
}

pub struct Page {
    pub items: Vec<Item>,
    pub start: Pos,
}

fn family(s: &Settings, bold: bool, mono: bool) -> FontFamily {
    let kind = if mono { "mono" } else if s.serif { "serif" } else { "sans" };
    FontFamily::Name(format!("doc-{kind}{}", if bold { "-bold" } else { "" }).into())
}

fn scale(kind: &Kind) -> f32 {
    match kind {
        Kind::Heading(1) => 1.6,
        Kind::Heading(2) => 1.4,
        Kind::Heading(3) => 1.2,
        Kind::Heading(_) => 1.1,
        Kind::Pre => 0.85,
        _ => 1.0,
    }
}

/// A job for runs; also returns the links' character ranges.
fn job(runs: &[Run], prefix: &str, base: f32, bold_all: bool, s: &Settings, width: f32, center: bool) -> (LayoutJob, Vec<(Range<usize>, Link)>) {
    let c = s.theme.colors();
    let mut job = LayoutJob { wrap: TextWrapping::wrap_at_width(width.max(40.0)), halign: if center { Align::Center } else { Align::LEFT }, ..Default::default() };
    let fmt = |r: &Run| {
        let size = if r.sup { base * 0.7 } else { base };
        TextFormat {
            font_id: FontId::new(size, family(s, r.bold || bold_all, r.mono)),
            color: if r.link.is_some() { c.link } else { c.ink },
            italics: r.italic,
            line_height: Some(base * s.spacing),
            valign: if r.sup { Align::TOP } else { Align::BOTTOM },
            underline: if r.link.is_some() && !r.noteref { Stroke::new(1.0, c.link) } else { Stroke::NONE },
            ..Default::default()
        }
    };
    let mut links = Vec::new();
    let mut at = 0;
    if !prefix.is_empty() {
        let p = format!("{prefix}\u{a0}\u{a0}");
        job.append(&p, 0.0, fmt(&Run::default()));
        at += p.chars().count();
    }
    for r in runs {
        let n = r.text.chars().count();
        job.append(&r.text, 0.0, fmt(r));
        if let Some(l) = &r.link {
            links.push((at..at + n, (l.clone(), r.noteref)));
        }
        at += n;
    }
    (job, links)
}

struct Pager {
    pages: Vec<Page>,
    y: f32,
    h: f32,
}

impl Pager {
    fn page(&mut self) -> &mut Page {
        self.pages.last_mut().unwrap()
    }
    fn new_page(&mut self, start: Pos) {
        self.pages.push(Page { items: vec![], start });
        self.y = 0.0;
    }
    /// Room for `height` (a new page if not, unless this one is empty).
    fn fit(&mut self, height: f32, start: Pos) {
        if self.y + height > self.h && !self.page().items.is_empty() {
            self.new_page(start);
        }
    }
}

/// Lays out a chapter on pages of `size` (points). `image_size` gives a picture's pixel size.
pub fn paginate(ctx: &egui::Context, ch: &Chapter, s: &Settings, size: Vec2, image_size: &mut dyn FnMut(&str) -> Option<(f32, f32)>) -> Vec<Page> {
    let w = size.x.max(100.0);
    let mut p = Pager { pages: vec![Page { items: vec![], start: Pos::default() }], y: 0.0, h: size.y.max(100.0) };
    let indent_w = s.size * 1.6;
    for (bi, b) in ch.blocks.iter().enumerate() {
        let start = Pos { block: bi, char: 0 };
        let x = b.indent as f32 * indent_w;
        let width = w - x;
        let base = s.size * scale(&b.kind);
        let gap_before = match b.kind {
            Kind::Heading(_) if p.y > 0.0 => s.size * 1.0,
            _ => 0.0,
        };
        let gap_after = match b.kind {
            Kind::Heading(_) => s.size * 0.6,
            Kind::Item(_) => s.size * 0.25,
            _ => s.size * 0.55,
        };
        match &b.kind {
            Kind::Rule => {
                p.fit(s.size * 1.5, start);
                let y = p.y + s.size * 0.75;
                p.page().items.push(Item::Rule { y, x0: w * 0.3, x1: w * 0.7 });
                p.y += s.size * 1.5;
            }
            Kind::Image { path, .. } => {
                let (iw, ih) = image_size(path).unwrap_or((0.0, 0.0));
                if iw <= 0.0 || ih <= 0.0 {
                    // Not a picture we can show: its alt text as a paragraph.
                    let alt = Block { kind: Kind::Para, runs: vec![Run { text: format!("[{}]", b.text()), italic: true, ..Run::default() }], ..b.clone() };
                    let one = Chapter { blocks: vec![alt], ..Chapter::default() };
                    lay_text(ctx, &one.blocks[0], bi, s, x, width, base, gap_before, gap_after, &mut p);
                    continue;
                }
                let k = (width / iw).min(p.h * 0.92 / ih).min(1.0);
                let (dw, dh) = (iw * k, ih * k);
                p.fit(dh, start);
                let rect = Rect::from_min_size(egui::pos2(x + (width - dw) / 2.0, p.y), Vec2::new(dw, dh));
                p.page().items.push(Item::Image { block: bi, path: path.clone(), rect });
                p.y += dh + gap_after;
            }
            Kind::Table(rows) => {
                let n = rows.iter().map(Vec::len).max().unwrap_or(1).max(1);
                let cw = width / n as f32;
                let pad = 4.0;
                for (ri, row) in rows.iter().enumerate() {
                    let header = ri == 0 && row.iter().all(|c| c.iter().all(|r| r.bold));
                    let galleys: Vec<Arc<Galley>> = (0..n)
                        .map(|ci| {
                            let runs = row.get(ci).cloned().unwrap_or_default();
                            let (j, _) = job(&runs, "", s.size * 0.9, false, s, cw - 2.0 * pad, false);
                            ctx.fonts_mut(|f| f.layout_job(j))
                        })
                        .collect();
                    let rh = galleys.iter().map(|g| g.size().y).fold(0.0, f32::max) + 2.0 * pad;
                    p.fit(rh, start);
                    let rect = Rect::from_min_size(egui::pos2(x, p.y), Vec2::new(width, rh));
                    let cells = galleys
                        .into_iter()
                        .enumerate()
                        .map(|(ci, g)| (g, Rect::from_min_size(egui::pos2(x + ci as f32 * cw, p.y), Vec2::new(cw, rh))))
                        .collect();
                    p.page().items.push(Item::Row { cells, rect, header });
                    p.y += rh;
                }
                p.y += gap_after;
            }
            _ => lay_text(ctx, b, bi, s, x, width, base, gap_before, gap_after, &mut p),
        }
    }
    p.pages
}

#[allow(clippy::too_many_arguments)]
fn lay_text(ctx: &egui::Context, b: &Block, bi: usize, s: &Settings, x: f32, width: f32, base: f32, gap_before: f32, gap_after: f32, p: &mut Pager) {
    let prefix = match &b.kind {
        Kind::Item(m) => m.as_str(),
        _ => "",
    };
    let bold = matches!(b.kind, Kind::Heading(_));
    let (j, links) = job(&b.runs, prefix, base, bold, s, width, b.center);
    let prefix_chars = if prefix.is_empty() { 0 } else { prefix.chars().count() + 2 };
    let galley = ctx.fonts_mut(|f| f.layout_job(j));
    let links = Arc::new(links);
    // Centred rows are placed around x = 0 in the galley.
    let gx = if b.center { x + width / 2.0 } else { x };
    if p.y > 0.0 {
        p.y += gap_before;
    }
    let rows: Vec<(f32, f32, usize)> = galley.rows.iter().map(|r| (r.rect().min.y, r.rect().max.y, r.char_count_including_newline().0)).collect();
    let mut i = 0;
    let mut chars = 0usize;
    while i < rows.len() {
        // A heading is not left alone at the foot of a page.
        let first_h = if matches!(b.kind, Kind::Heading(_)) { rows[i].1 - rows[i].0 + s.size * s.spacing * 2.0 } else { rows[i].1 - rows[i].0 };
        let pos = Pos { block: bi, char: chars.saturating_sub(prefix_chars) };
        p.fit(first_h, pos);
        let g0 = rows[i].0;
        let top = p.y;
        let mut j = i;
        while j < rows.len() && (top + rows[j].1 - g0 <= p.h || j == i) {
            chars += rows[j].2;
            j += 1;
        }
        let g1 = rows[j - 1].1;
        p.page().items.push(Item::Text { block: bi, galley: galley.clone(), x: gx, y: top, g0, g1, links: links.clone() });
        p.y = top + (g1 - g0);
        i = j;
        if i < rows.len() {
            p.new_page(Pos { block: bi, char: chars.saturating_sub(prefix_chars) });
        }
    }
    p.y += gap_after;
}

/// The page that shows `pos`.
pub fn page_of(pages: &[Page], pos: Pos) -> usize {
    pages.iter().rposition(|pg| pg.start <= pos).unwrap_or(0)
}

/// Lays a chapter out on one long page `width` wide, for scrolling (an article);
/// returns the page and its height.
pub fn lay_out_long(ctx: &egui::Context, ch: &Chapter, s: &Settings, width: f32, image_size: &mut dyn FnMut(&str) -> Option<(f32, f32)>) -> (Page, f32) {
    let page = paginate(ctx, ch, s, Vec2::new(width, 1.0e7), image_size).into_iter().next().unwrap_or(Page { items: vec![], start: Pos::default() });
    let height = page
        .items
        .iter()
        .map(|it| match it {
            Item::Text { y, g0, g1, .. } => y + (g1 - g0),
            Item::Image { rect, .. } | Item::Row { rect, .. } => rect.max.y,
            Item::Rule { y, .. } => *y,
        })
        .fold(0.0, f32::max);
    (page, height)
}

#[cfg(test)]
mod tests {
    use super::*;
    
    fn parse(xhtml: &str, _base: &str) -> Chapter {
        crate::content::parse_xhtml(xhtml, &|h| Some((h.to_string(), None)))
    }

    fn chapter(n: usize) -> Chapter {
        let body: String = (0..n).map(|i| format!("<p>{i}. bekezdés: {}</p>", "Hosszú mondat a könyvtárról, olvasásról és a csendről. ".repeat(6))).collect();
        parse(&format!("<html><body><h1>Cím</h1>{body}</body></html>"), "c.xhtml")
    }

    fn with_ctx<T>(f: impl FnOnce(&egui::Context) -> T) -> T {
        let ctx = fluxos_egui::new_context();
        fluxos_egui::fonts::with_document_fonts(&ctx);
        let mut out = None;
        let mut f = Some(f);
        let mut o = ctx.run_ui(egui::RawInput::default(), |ui| out = Some((f.take().unwrap())(ui.ctx())));
        o.textures_delta.clear();
        out.unwrap()
    }

    #[test]
    fn pages_fill_up_and_positions_survive_a_new_size() {
        let ch = chapter(30);
        let (small, big, at_small, at_big) = with_ctx(|ctx| {
            let s = Settings::default();
            let small = paginate(ctx, &ch, &s, Vec2::new(500.0, 600.0), &mut |_| None);
            let big = paginate(ctx, &ch, &Settings { size: 28.0, ..s }, Vec2::new(500.0, 600.0), &mut |_| None);
            let pos = small[3].start;
            (small.len(), big.len(), page_of(&ch_pages(&small), pos), {
                let p = page_of(&ch_pages(&big), pos);
                big[p].start <= pos && big.get(p + 1).is_none_or(|n| n.start > pos)
            })
        });
        assert!(small > 5 && big > small, "{small} {big}");
        assert_eq!(at_small, 3);
        assert!(at_big, "the same place is on the page found");
    }

    fn ch_pages(p: &[Page]) -> Vec<Page> {
        p.iter().map(|pg| Page { items: vec![], start: pg.start }).collect()
    }

    #[test]
    fn nothing_spills_over_the_page_and_every_line_is_kept() {
        let ch = chapter(12);
        with_ctx(|ctx| {
            let pages = paginate(ctx, &ch, &Settings::default(), Vec2::new(420.0, 500.0), &mut |_| None);
            let mut rows = 0usize;
            for pg in &pages {
                for it in &pg.items {
                    if let Item::Text { y, g0, g1, galley, .. } = it {
                        assert!(y + (g1 - g0) <= 500.5, "spills: {y} {g0} {g1}");
                        rows += galley.rows.iter().filter(|r| r.rect().min.y >= *g0 - 0.1 && r.rect().max.y <= *g1 + 0.1).count();
                    }
                }
            }
            let all: usize = ch
                .blocks
                .iter()
                .map(|b| {
                    let (j, _) = job(&b.runs, "", 18.0 * scale(&b.kind), matches!(b.kind, Kind::Heading(_)), &Settings::default(), 420.0, false);
                    ctx.fonts_mut(|f| f.layout_job(j)).rows.len()
                })
                .sum();
            assert_eq!(rows, all);
        });
    }

    #[test]
    fn pictures_fit_and_unknown_ones_become_text() {
        let ch = parse(r#"<html><body><p>a</p><img src="nagy.png" alt="Térkép"/><img src="x.svg" alt="Ábra"/></body></html>"#, "c.xhtml");
        with_ctx(|ctx| {
            let pages = paginate(ctx, &ch, &Settings::default(), Vec2::new(400.0, 300.0), &mut |p| (p == "nagy.png").then_some((2000.0, 1000.0)));
            let img = pages.iter().flat_map(|p| &p.items).find_map(|i| if let Item::Image { rect, .. } = i { Some(*rect) } else { None }).unwrap();
            assert!(img.width() <= 400.5 && img.height() <= 300.0);
            assert!(pages.iter().flat_map(|p| &p.items).any(|i| matches!(i, Item::Text { galley, .. } if galley.text().contains("[Ábra]"))));
        });
    }

    #[test]
    fn one_long_page_keeps_everything() {
        let ch = chapter(20);
        with_ctx(|ctx| {
            let pages = paginate(ctx, &ch, &Settings::default(), Vec2::new(420.0, 500.0), &mut |_| None);
            let (long, h) = lay_out_long(ctx, &ch, &Settings::default(), 420.0, &mut |_| None);
            let lines = |items: &[Item]| items.iter().filter(|i| matches!(i, Item::Text { .. })).count();
            assert!(lines(&long.items) >= ch.blocks.len() && pages.len() > 3);
            assert!(h > 500.0 * (pages.len() - 1) as f32 * 0.8, "{h}");
        });
    }
}
