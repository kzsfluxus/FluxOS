//! Software framebuffer with basic drawing and antialiased text.
//!
//! Pixels are `u32` in memory order R,G,B,A (i.e. `0xAABBGGRR` on little-endian),
//! which is exactly what the host's `ImageData` expects.

use fontdue::{Font, FontSettings, Metrics};
use std::collections::HashMap;

static FONT_BYTES: &[u8] = include_bytes!("../assets/DejaVuSansMono.ttf");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Color(pub u32);

impl Color {
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self::rgba(r, g, b, 255)
    }
    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Color((a as u32) << 24 | (b as u32) << 16 | (g as u32) << 8 | r as u32)
    }
    pub const fn r(self) -> u8 { self.0 as u8 }
    pub const fn g(self) -> u8 { (self.0 >> 8) as u8 }
    pub const fn b(self) -> u8 { (self.0 >> 16) as u8 }
    pub const fn a(self) -> u8 { (self.0 >> 24) as u8 }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Rect { x, y, w, h }
    }
    pub fn contains(&self, (px, py): (i32, i32)) -> bool {
        px >= self.x && py >= self.y && px < self.x + self.w && py < self.y + self.h
    }
    pub fn right(&self) -> i32 { self.x + self.w }
    pub fn bottom(&self) -> i32 { self.y + self.h }
    pub fn inset(&self, d: i32) -> Rect {
        Rect::new(self.x + d, self.y + d, (self.w - 2 * d).max(0), (self.h - 2 * d).max(0))
    }
    pub fn intersect(&self, o: &Rect) -> Rect {
        let x = self.x.max(o.x);
        let y = self.y.max(o.y);
        let r = self.right().min(o.right());
        let b = self.bottom().min(o.bottom());
        Rect::new(x, y, (r - x).max(0), (b - y).max(0))
    }
    /// Splits off `w` pixels from the left: (left, rest).
    pub fn split_left(&self, w: i32) -> (Rect, Rect) {
        let w = w.min(self.w);
        (Rect::new(self.x, self.y, w, self.h), Rect::new(self.x + w, self.y, self.w - w, self.h))
    }
    /// Splits off `h` pixels from the top: (top, rest).
    pub fn split_top(&self, h: i32) -> (Rect, Rect) {
        let h = h.min(self.h);
        (Rect::new(self.x, self.y, self.w, h), Rect::new(self.x, self.y + h, self.w, self.h - h))
    }
}

struct Glyph {
    metrics: Metrics,
    bitmap: Vec<u8>,
}

/// Font + glyph cache. One monospace face (DejaVu Sans Mono) covers Hungarian and more.
pub struct Text {
    font: Font,
    cache: HashMap<(char, u32), Glyph>,
}

impl Text {
    fn new() -> Self {
        let font = Font::from_bytes(FONT_BYTES, FontSettings::default()).expect("embedded font");
        Text { font, cache: HashMap::new() }
    }

    fn glyph(&mut self, c: char, size: f32) -> &Glyph {
        let key = (c, (size * 4.0) as u32);
        let font = &self.font;
        self.cache.entry(key).or_insert_with(|| {
            let (metrics, bitmap) = font.rasterize(c, size);
            Glyph { metrics, bitmap }
        })
    }

    /// Horizontal advance of one character (the face is monospace).
    pub fn char_width(&mut self, size: f32) -> f32 {
        self.glyph('M', size).metrics.advance_width
    }

    pub fn ascent(&self, size: f32) -> f32 {
        self.font.horizontal_line_metrics(size).map(|m| m.ascent).unwrap_or(size * 0.8)
    }

    pub fn line_height(&self, size: f32) -> f32 {
        self.font.horizontal_line_metrics(size).map(|m| m.new_line_size).unwrap_or(size * 1.2).ceil()
    }
}

pub struct Canvas {
    pub width: i32,
    pub height: i32,
    pub pixels: Vec<u32>,
    clip: Rect,
    pub text_engine: Text,
}

impl Canvas {
    pub fn new(width: u32, height: u32) -> Self {
        let mut c = Canvas { width: 0, height: 0, pixels: Vec::new(), clip: Rect::default(), text_engine: Text::new() };
        c.resize(width, height);
        c
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        self.width = width.max(1) as i32;
        self.height = height.max(1) as i32;
        self.pixels = vec![0xFF00_0000; (self.width * self.height) as usize];
        self.reset_clip();
    }

    pub fn bounds(&self) -> Rect {
        Rect::new(0, 0, self.width, self.height)
    }

    /// Restricts drawing to `r` (intersected with the canvas).
    pub fn set_clip(&mut self, r: Rect) {
        self.clip = r.intersect(&self.bounds());
    }

    pub fn reset_clip(&mut self) {
        self.clip = self.bounds();
    }

    pub fn clip(&self) -> Rect {
        self.clip
    }

    pub fn clear(&mut self, c: Color) {
        self.pixels.fill(c.0);
    }

    #[inline]
    pub fn put(&mut self, x: i32, y: i32, c: Color) {
        if self.clip.contains((x, y)) {
            self.pixels[(y * self.width + x) as usize] = c.0;
        }
    }

    /// Alpha-blends `c` with additional coverage `cov` (0..=255).
    #[inline]
    pub fn blend(&mut self, x: i32, y: i32, c: Color, cov: u8) {
        blend_into(&mut self.pixels, self.width, self.clip, x, y, c, cov);
    }

    pub fn fill_rect(&mut self, r: Rect, c: Color) {
        let r = r.intersect(&self.clip);
        if r.w == 0 || r.h == 0 {
            return;
        }
        if c.a() == 255 {
            for y in r.y..r.bottom() {
                let row = (y * self.width) as usize;
                self.pixels[row + r.x as usize..row + r.right() as usize].fill(c.0);
            }
        } else {
            for y in r.y..r.bottom() {
                for x in r.x..r.right() {
                    self.blend(x, y, c, 255);
                }
            }
        }
    }

    pub fn stroke_rect(&mut self, r: Rect, c: Color) {
        if r.w <= 0 || r.h <= 0 {
            return;
        }
        self.fill_rect(Rect::new(r.x, r.y, r.w, 1), c);
        self.fill_rect(Rect::new(r.x, r.bottom() - 1, r.w, 1), c);
        self.fill_rect(Rect::new(r.x, r.y, 1, r.h), c);
        self.fill_rect(Rect::new(r.right() - 1, r.y, 1, r.h), c);
    }

    /// Bresenham line.
    pub fn line(&mut self, (mut x0, mut y0): (i32, i32), (x1, y1): (i32, i32), c: Color) {
        let dx = (x1 - x0).abs();
        let dy = -(y1 - y0).abs();
        let sx = if x0 < x1 { 1 } else { -1 };
        let sy = if y0 < y1 { 1 } else { -1 };
        let mut err = dx + dy;
        loop {
            self.put(x0, y0, c);
            if x0 == x1 && y0 == y1 {
                break;
            }
            let e2 = 2 * err;
            if e2 >= dy {
                err += dy;
                x0 += sx;
            }
            if e2 <= dx {
                err += dx;
                y0 += sy;
            }
        }
    }

    // --- Text ---------------------------------------------------------------

    pub fn char_width(&mut self, size: f32) -> f32 {
        self.text_engine.char_width(size)
    }

    pub fn line_height(&self, size: f32) -> i32 {
        self.text_engine.line_height(size) as i32
    }

    pub fn text_width(&mut self, s: &str, size: f32) -> i32 {
        (s.chars().count() as f32 * self.char_width(size)).round() as i32
    }

    /// Draws `s` with its top-left corner at (x, y). Returns the drawn width.
    pub fn text(&mut self, x: i32, y: i32, s: &str, size: f32, c: Color) -> i32 {
        let baseline = y as f32 + self.text_engine.ascent(size);
        let adv = self.char_width(size);
        let mut pen = x as f32;
        for ch in s.chars() {
            if pen > self.clip.right() as f32 {
                break;
            }
            if ch != ' ' && pen + adv >= self.clip.x as f32 {
                self.draw_glyph(ch, size, pen, baseline, c);
            }
            pen += adv;
        }
        (pen - x as f32).round() as i32
    }

    /// Draws `s` centered inside `r`.
    pub fn text_centered(&mut self, r: Rect, s: &str, size: f32, c: Color) {
        let w = self.text_width(s, size);
        let h = self.line_height(size);
        self.text(r.x + (r.w - w) / 2, r.y + (r.h - h) / 2, s, size, c);
    }

    /// Draws `s`, truncated with "…" so it fits into `max_w` pixels.
    pub fn text_fit(&mut self, x: i32, y: i32, s: &str, max_w: i32, size: f32, c: Color) {
        let cw = self.char_width(size);
        let max_chars = (max_w as f32 / cw).floor() as usize;
        let n = s.chars().count();
        if n <= max_chars {
            self.text(x, y, s, size, c);
        } else if max_chars > 0 {
            let t: String = s.chars().take(max_chars - 1).chain(std::iter::once('…')).collect();
            self.text(x, y, &t, size, c);
        }
    }

    fn draw_glyph(&mut self, ch: char, size: f32, pen: f32, baseline: f32, c: Color) {
        // Split borrows: the glyph lives in the cache while we write pixels.
        let Canvas { text_engine, pixels, width, clip, .. } = self;
        let g = text_engine.glyph(ch, size);
        let gx = (pen + g.metrics.xmin as f32).round() as i32;
        let gy = (baseline - g.metrics.height as f32 - g.metrics.ymin as f32).round() as i32;
        let w = g.metrics.width.max(1);
        for (i, &cov) in g.bitmap.iter().enumerate() {
            if cov > 0 {
                blend_into(pixels, *width, *clip, gx + (i % w) as i32, gy + (i / w) as i32, c, cov);
            }
        }
    }

    // --- Images -------------------------------------------------------------

    /// Draws an RGBA8 image scaled into `dst` with bilinear filtering.
    pub fn blit_rgba(&mut self, src: &[u8], sw: u32, sh: u32, dst: Rect) {
        if sw == 0 || sh == 0 || dst.w <= 0 || dst.h <= 0 {
            return;
        }
        let vis = dst.intersect(&self.clip);
        let (sw_f, sh_f) = (sw as f32, sh as f32);
        let sx = sw_f / dst.w as f32;
        let sy = sh_f / dst.h as f32;
        let px = |x: u32, y: u32, k: usize| src[((y * sw + x) * 4) as usize + k] as f32;
        for y in vis.y..vis.bottom() {
            let fy = ((y - dst.y) as f32 + 0.5) * sy - 0.5;
            let y0 = fy.floor().clamp(0.0, sh_f - 1.0) as u32;
            let y1 = (y0 + 1).min(sh - 1);
            let ty = (fy - y0 as f32).clamp(0.0, 1.0);
            for x in vis.x..vis.right() {
                let fx = ((x - dst.x) as f32 + 0.5) * sx - 0.5;
                let x0 = fx.floor().clamp(0.0, sw_f - 1.0) as u32;
                let x1 = (x0 + 1).min(sw - 1);
                let tx = (fx - x0 as f32).clamp(0.0, 1.0);
                let mut out = [0u8; 4];
                for (k, o) in out.iter_mut().enumerate() {
                    let top = px(x0, y0, k) * (1.0 - tx) + px(x1, y0, k) * tx;
                    let bot = px(x0, y1, k) * (1.0 - tx) + px(x1, y1, k) * tx;
                    *o = (top * (1.0 - ty) + bot * ty).round() as u8;
                }
                self.blend(x, y, Color::rgba(out[0], out[1], out[2], out[3]), 255);
            }
        }
    }
}

#[inline]
fn blend_into(pixels: &mut [u32], width: i32, clip: Rect, x: i32, y: i32, c: Color, cov: u8) {
    if !clip.contains((x, y)) {
        return;
    }
    let a = c.a() as u32 * cov as u32 / 255;
    if a == 0 {
        return;
    }
    let i = (y * width + x) as usize;
    if a == 255 {
        pixels[i] = c.0 | 0xFF00_0000;
        return;
    }
    let d = Color(pixels[i]);
    let mix = |s: u8, d: u8| ((s as u32 * a + d as u32 * (255 - a)) / 255) as u8;
    pixels[i] = Color::rgb(mix(c.r(), d.r()), mix(c.g(), d.g()), mix(c.b(), d.b())).0;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn color_layout_matches_imagedata() {
        let c = Color::rgb(0x10, 0x20, 0x40);
        assert_eq!(c.0.to_le_bytes(), [0x10, 0x20, 0x40, 0xFF]);
    }

    #[test]
    fn fill_respects_clip() {
        let mut cv = Canvas::new(10, 10);
        cv.set_clip(Rect::new(2, 2, 3, 3));
        cv.fill_rect(Rect::new(0, 0, 10, 10), Color::rgb(255, 0, 0));
        let red = cv.pixels.iter().filter(|&&p| p == Color::rgb(255, 0, 0).0).count();
        assert_eq!(red, 9);
    }

    #[test]
    fn text_renders_hungarian() {
        let mut cv = Canvas::new(200, 40);
        cv.clear(Color::rgb(0, 0, 0));
        let w = cv.text(2, 2, "őű ÁÉ", 16.0, Color::rgb(255, 255, 255));
        assert!(w > 30);
        let lit = cv.pixels.iter().filter(|&&p| Color(p).r() > 128).count();
        assert!(lit > 40, "expected visible glyph pixels, got {lit}");
    }

    #[test]
    fn blit_scales() {
        let src = [255u8, 0, 0, 255, 0, 0, 255, 255]; // red, blue (2x1)
        let mut cv = Canvas::new(4, 1);
        cv.blit_rgba(&src, 2, 1, Rect::new(0, 0, 4, 1));
        assert_eq!(Color(cv.pixels[0]).r(), 255);
        assert_eq!(Color(cv.pixels[3]).b(), 255);
    }
}
