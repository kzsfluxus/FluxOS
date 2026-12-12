//! FluxOS PDF writer: pages with positioned glyphs, rectangles, lines and pictures.
//!
//! The caller does the layout (an app already has it on screen) and places each
//! glyph itself; this crate only writes it down. Coordinates are in points
//! (1/72 inch), from the page's top-left corner, y downwards.
//!
//! Fonts are TrueType/OpenType files (the drive's `system/fonts/`). Only the
//! glyphs used are embedded (subset with `subsetter`), as CID fonts with a
//! `ToUnicode` map, so text can be searched and copied from the PDF. JPEG
//! pictures are embedded as they are; other pictures as compressed RGB, with
//! their transparency as a soft mask.
//!
//! ```no_run
//! # let font_bytes: Vec<u8> = Vec::new();
//! let mut pdf = fluxos_pdf::Writer::new("Levél");
//! let font = pdf.add_font(font_bytes, 0).expect("a font");
//! let page = pdf.new_page(595.0, 842.0);
//! let pen = fluxos_pdf::Pen { font, size: 12.0, rgb: [0.0, 0.0, 0.0], skew: 0.0 };
//! pdf.glyph(page, pen, 'A', (72.0, 72.0));
//! let bytes: Vec<u8> = pdf.finish();
//! ```

use pdf_writer::types::{CidFontType, FontFlags, SystemInfo, UnicodeCmap};
use pdf_writer::{Content, Filter, Finish, Name, Pdf, Rect, Ref, Str, TextStr};
use std::collections::BTreeMap;

/// A font added with [`Writer::add_font`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FontRef(usize);

/// A picture added with [`Writer::add_jpeg`] or [`Writer::add_rgba`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ImageRef(usize);

/// An RGB colour, each part 0.0–1.0.
pub type Rgb = [f32; 3];

/// How a glyph is drawn: font, size in points, colour, and slant (`skew`: 0.2 ≈
/// the usual oblique; 0 upright).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pen {
    pub font: FontRef,
    pub size: f32,
    pub rgb: Rgb,
    pub skew: f32,
}

struct FontEntry {
    data: Vec<u8>,
    index: u32,
    /// Used glyphs and the character each one stands for (for copying text).
    used: BTreeMap<u16, char>,
}

enum ImageData {
    Jpeg { bytes: Vec<u8>, w: u32, h: u32, components: u8 },
    Rgba { w: u32, h: u32, rgba: Vec<u8> },
}

#[derive(Clone, Copy, PartialEq)]
struct TextState {
    font: usize,
    size: f32,
    rgb: Rgb,
}

enum Op {
    Glyph { state: TextState, gid: u16, x: f32, y: f32, skew: f32 },
    Rect { x: f32, y: f32, w: f32, h: f32, rgb: Rgb },
    Line { a: (f32, f32), b: (f32, f32), width: f32, rgb: Rgb },
    Image { image: usize, x: f32, y: f32, w: f32, h: f32 },
}

struct Page {
    w: f32,
    h: f32,
    ops: Vec<Op>,
}

/// Collects pages, then writes the PDF with [`Writer::finish`].
pub struct Writer {
    title: String,
    fonts: Vec<FontEntry>,
    images: Vec<ImageData>,
    pages: Vec<Page>,
}

impl Writer {
    /// A new document; `title` goes into the document information.
    pub fn new(title: &str) -> Self {
        Writer { title: title.to_string(), fonts: Vec::new(), images: Vec::new(), pages: Vec::new() }
    }

    /// Adds a TrueType/OpenType font (`index`: the face in a collection). None if
    /// the file cannot be read as a font.
    pub fn add_font(&mut self, data: Vec<u8>, index: u32) -> Option<FontRef> {
        ttf_parser::Face::parse(&data, index).ok()?;
        self.fonts.push(FontEntry { data, index, used: BTreeMap::new() });
        Some(FontRef(self.fonts.len() - 1))
    }

    fn face(&self, font: FontRef) -> ttf_parser::Face<'_> {
        let f = &self.fonts[font.0];
        ttf_parser::Face::parse(&f.data, f.index).expect("checked in add_font")
    }

    /// Whether the font has a glyph for `ch`.
    pub fn has_glyph(&self, font: FontRef, ch: char) -> bool {
        self.face(font).glyph_index(ch).is_some_and(|g| g.0 != 0)
    }

    /// A new page, `w` × `h` points (A4: 595.28 × 841.89). Returns its number.
    pub fn new_page(&mut self, w: f32, h: f32) -> usize {
        self.pages.push(Page { w, h, ops: Vec::new() });
        self.pages.len() - 1
    }

    pub fn page_count(&self) -> usize {
        self.pages.len()
    }

    /// Places `ch` with its baseline origin at `at`, as `pen` says. A character
    /// the font lacks is drawn as the font's missing-glyph box, as a viewer would.
    pub fn glyph(&mut self, page: usize, pen: Pen, ch: char, at: (f32, f32)) {
        let gid = self.face(pen.font).glyph_index(ch).map_or(0, |g| g.0);
        let f = &mut self.fonts[pen.font.0];
        f.used.entry(gid).or_insert(ch);
        self.pages[page].ops.push(Op::Glyph { state: TextState { font: pen.font.0, size: pen.size, rgb: pen.rgb }, gid, x: at.0, y: at.1, skew: pen.skew });
    }

    pub fn rect(&mut self, page: usize, x: f32, y: f32, w: f32, h: f32, rgb: Rgb) {
        self.pages[page].ops.push(Op::Rect { x, y, w, h, rgb });
    }

    pub fn line(&mut self, page: usize, a: (f32, f32), b: (f32, f32), width: f32, rgb: Rgb) {
        self.pages[page].ops.push(Op::Line { a, b, width, rgb });
    }

    /// A JPEG file, embedded as it is. None if its header cannot be read.
    pub fn add_jpeg(&mut self, bytes: Vec<u8>) -> Option<ImageRef> {
        let (w, h, components) = jpeg_info(&bytes)?;
        self.images.push(ImageData::Jpeg { bytes, w, h, components });
        Some(ImageRef(self.images.len() - 1))
    }

    /// A picture as RGBA8 pixels (`w × h × 4` bytes).
    pub fn add_rgba(&mut self, w: u32, h: u32, rgba: Vec<u8>) -> ImageRef {
        assert_eq!(rgba.len(), (w * h * 4) as usize, "RGBA size");
        self.images.push(ImageData::Rgba { w, h, rgba });
        ImageRef(self.images.len() - 1)
    }

    /// Draws a picture into the rectangle (top-left corner `x`, `y`).
    pub fn image(&mut self, page: usize, image: ImageRef, x: f32, y: f32, w: f32, h: f32) {
        self.pages[page].ops.push(Op::Image { image: image.0, x, y, w, h });
    }

    /// The finished PDF file.
    pub fn finish(self) -> Vec<u8> {
        let mut pdf = Pdf::new();
        let mut next = 1;
        let mut alloc = || {
            let r = Ref::new(next);
            next += 1;
            r
        };
        let catalog = alloc();
        let tree = alloc();
        let info = alloc();

        // Fonts: subset, then the Type0 / CID font / descriptor / file / ToUnicode objects.
        let mut font_refs = Vec::new();
        let mut font_maps: Vec<subsetter::GlyphRemapper> = Vec::new();
        for (i, f) in self.fonts.iter().enumerate() {
            let face = ttf_parser::Face::parse(&f.data, f.index).expect("checked");
            let mut map = subsetter::GlyphRemapper::new();
            for gid in f.used.keys() {
                map.remap(*gid);
            }
            let (type0, cid, desc, file, cmap) = (alloc(), alloc(), alloc(), alloc(), alloc());
            font_refs.push(type0);
            if f.used.is_empty() {
                font_maps.push(map);
                continue;
            }
            let base = format!("{}+{}", subset_tag(i), postscript_name(&face));
            let base = Name(base.as_bytes());
            pdf.type0_font(type0).base_font(base).encoding_predefined(Name(b"Identity-H")).descendant_font(cid).to_unicode(cmap);

            let upem = face.units_per_em() as f32;
            let scale = |v: f32| v * 1000.0 / upem;
            let widths: Vec<f32> = map.remapped_gids().map(|g| scale(face.glyph_hor_advance(ttf_parser::GlyphId(g)).unwrap_or(0) as f32)).collect();
            let mut c = pdf.cid_font(cid);
            c.subtype(CidFontType::Type2)
                .base_font(base)
                .system_info(SystemInfo { registry: Str(b"Adobe"), ordering: Str(b"Identity"), supplement: 0 })
                .font_descriptor(desc)
                .default_width(0.0)
                .cid_to_gid_map_predefined(Name(b"Identity"));
            c.widths().consecutive(0, widths);
            c.finish();

            let bb = face.global_bounding_box();
            let mut flags = FontFlags::SYMBOLIC;
            if face.is_italic() {
                flags |= FontFlags::ITALIC;
            }
            if face.is_monospaced() {
                flags |= FontFlags::FIXED_PITCH;
            }
            pdf.font_descriptor(desc)
                .name(base)
                .flags(flags)
                .bbox(Rect::new(scale(bb.x_min as f32), scale(bb.y_min as f32), scale(bb.x_max as f32), scale(bb.y_max as f32)))
                .italic_angle(face.italic_angle())
                .ascent(scale(face.ascender() as f32))
                .descent(scale(face.descender() as f32))
                .cap_height(scale(face.capital_height().unwrap_or(face.ascender()) as f32))
                .stem_v(80.0)
                .font_file2(file);

            let sub = subsetter::subset(&f.data, f.index, &map).unwrap_or_else(|_| f.data.clone());
            pdf.stream(file, &deflate(&sub)).filter(Filter::FlateDecode);

            let mut uni = UnicodeCmap::new(Name(b"FluxOS-UCS"), SystemInfo { registry: Str(b"Adobe"), ordering: Str(b"UCS"), supplement: 0 });
            for (gid, ch) in &f.used {
                if let Some(new) = map.get(*gid) {
                    uni.pair(new, *ch);
                }
            }
            pdf.cmap(cmap, &uni.finish());
            font_maps.push(map);
        }

        // Pictures.
        let mut image_refs = Vec::new();
        for img in &self.images {
            let id = alloc();
            image_refs.push(id);
            match img {
                ImageData::Jpeg { bytes, w, h, components } => {
                    let mut x = pdf.image_xobject(id, bytes);
                    x.filter(Filter::DctDecode);
                    x.width(*w as i32).height(*h as i32).bits_per_component(8);
                    match components {
                        1 => x.color_space().device_gray(),
                        4 => x.color_space().device_cmyk(),
                        _ => x.color_space().device_rgb(),
                    };
                }
                ImageData::Rgba { w, h, rgba } => {
                    let rgb: Vec<u8> = rgba.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
                    let alpha: Vec<u8> = rgba.chunks_exact(4).map(|p| p[3]).collect();
                    let mask = alpha.iter().any(|a| *a != 255).then(&mut alloc);
                    let packed = deflate(&rgb);
                    let mut x = pdf.image_xobject(id, &packed);
                    x.filter(Filter::FlateDecode);
                    x.width(*w as i32).height(*h as i32).bits_per_component(8);
                    x.color_space().device_rgb();
                    if let Some(m) = mask {
                        x.s_mask(m);
                    }
                    x.finish();
                    if let Some(m) = mask {
                        let packed = deflate(&alpha);
                        let mut s = pdf.image_xobject(m, &packed);
                        s.filter(Filter::FlateDecode);
                        s.width(*w as i32).height(*h as i32).bits_per_component(8);
                        s.color_space().device_gray();
                    }
                }
            }
        }

        // Pages.
        let mut page_refs = Vec::new();
        for page in &self.pages {
            let (pid, cid) = (alloc(), alloc());
            page_refs.push(pid);
            let content = page_content(page, &font_maps);
            pdf.stream(cid, &deflate(&content)).filter(Filter::FlateDecode);
            let mut p = pdf.page(pid);
            p.media_box(Rect::new(0.0, 0.0, page.w, page.h)).parent(tree).contents(cid);
            let mut res = p.resources();
            let mut fonts = res.fonts();
            for (i, r) in font_refs.iter().enumerate() {
                if !self.fonts[i].used.is_empty() {
                    fonts.pair(Name(format!("F{i}").as_bytes()), *r);
                }
            }
            fonts.finish();
            let mut xs = res.x_objects();
            for (i, r) in image_refs.iter().enumerate() {
                xs.pair(Name(format!("I{i}").as_bytes()), *r);
            }
        }
        pdf.pages(tree).kids(page_refs.iter().copied()).count(page_refs.len() as i32);
        pdf.catalog(catalog).pages(tree);
        pdf.document_info(info).title(TextStr(&self.title)).producer(TextStr("FluxOS"));
        pdf.finish()
    }
}

fn page_content(page: &Page, maps: &[subsetter::GlyphRemapper]) -> Vec<u8> {
    let mut c = Content::new();
    let flip = |y: f32| page.h - y;
    let mut text: Option<TextState> = None;
    for op in &page.ops {
        if !matches!(op, Op::Glyph { .. }) && text.take().is_some() {
            c.end_text();
        }
        match op {
            Op::Glyph { state, gid, x, y, skew } => {
                if text != Some(*state) {
                    if text.is_none() {
                        c.begin_text();
                    }
                    c.set_font(Name(format!("F{}", state.font).as_bytes()), state.size);
                    c.set_fill_rgb(state.rgb[0], state.rgb[1], state.rgb[2]);
                    text = Some(*state);
                }
                let cid = maps[state.font].get(*gid).unwrap_or(0);
                c.set_text_matrix([1.0, 0.0, *skew, 1.0, *x, flip(*y)]);
                c.show(Str(&cid.to_be_bytes()));
            }
            Op::Rect { x, y, w, h, rgb } => {
                c.set_fill_rgb(rgb[0], rgb[1], rgb[2]);
                c.rect(*x, flip(y + h), *w, *h);
                c.fill_nonzero();
            }
            Op::Line { a, b, width, rgb } => {
                c.set_stroke_rgb(rgb[0], rgb[1], rgb[2]);
                c.set_line_width(*width);
                c.move_to(a.0, flip(a.1));
                c.line_to(b.0, flip(b.1));
                c.stroke();
            }
            Op::Image { image, x, y, w, h } => {
                c.save_state();
                c.transform([*w, 0.0, 0.0, *h, *x, flip(y + h)]);
                c.x_object(Name(format!("I{image}").as_bytes()));
                c.restore_state();
            }
        }
    }
    if text.is_some() {
        c.end_text();
    }
    c.finish().to_vec()
}

fn deflate(data: &[u8]) -> Vec<u8> {
    miniz_oxide::deflate::compress_to_vec_zlib(data, 6)
}

/// Six capital letters, different for each font of the document (PDF subset tags).
fn subset_tag(i: usize) -> String {
    let mut n = i as u64 * 2_654_435_761 + 12_345;
    (0..6)
        .map(|_| {
            let c = (b'A' + (n % 26) as u8) as char;
            n /= 26;
            c
        })
        .collect()
}

fn postscript_name(face: &ttf_parser::Face) -> String {
    let name = face
        .names()
        .into_iter()
        .filter(|n| n.name_id == ttf_parser::name_id::POST_SCRIPT_NAME)
        .find_map(|n| n.to_string())
        .unwrap_or_else(|| "Font".into());
    name.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').collect()
}

/// Width, height and colour components from a JPEG's frame header.
fn jpeg_info(b: &[u8]) -> Option<(u32, u32, u8)> {
    if b.get(..2)? != [0xFF, 0xD8] {
        return None;
    }
    let mut i = 2;
    while i + 4 <= b.len() {
        if b[i] != 0xFF {
            i += 1;
            continue;
        }
        let marker = b[i + 1];
        if marker == 0xFF {
            i += 1;
            continue;
        }
        if marker == 0xD8 || (0xD0..=0xD7).contains(&marker) || marker == 0x01 {
            i += 2;
            continue;
        }
        let len = u16::from_be_bytes([b[i + 2], b[i + 3]]) as usize;
        let is_sof = matches!(marker, 0xC0..=0xCF) && !matches!(marker, 0xC4 | 0xC8 | 0xCC);
        if is_sof {
            let s = b.get(i + 4..i + 4 + 6)?;
            let h = u16::from_be_bytes([s[1], s[2]]) as u32;
            let w = u16::from_be_bytes([s[3], s[4]]) as u32;
            return Some((w, h, s[5]));
        }
        i += 2 + len;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jpeg_header() {
        // SOI, APP0 (len 4), SOF0: precision 8, 2×3, 3 components.
        let b = [0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x04, 0x00, 0x00, 0xFF, 0xC0, 0x00, 0x11, 8, 0, 2, 0, 3, 3];
        assert_eq!(jpeg_info(&b), Some((3, 2, 3)));
        assert_eq!(jpeg_info(b"nope"), None);
    }

    #[test]
    fn tags_differ() {
        assert_ne!(subset_tag(0), subset_tag(1));
        assert!(subset_tag(7).chars().all(|c| c.is_ascii_uppercase()));
    }

    #[test]
    fn pages_without_fonts() {
        let mut w = Writer::new("Üres");
        let p = w.new_page(100.0, 50.0);
        w.rect(p, 10.0, 10.0, 20.0, 5.0, [1.0, 0.0, 0.0]);
        w.line(p, (0.0, 0.0), (100.0, 50.0), 1.0, [0.0; 3]);
        let img = w.add_rgba(1, 1, vec![255, 0, 0, 128]);
        w.image(p, img, 0.0, 0.0, 10.0, 10.0);
        let bytes = w.finish();
        assert!(bytes.starts_with(b"%PDF-"));
        assert!(bytes.windows(6).any(|x| x == b"/SMask"), "half transparent: a soft mask");
    }
}
