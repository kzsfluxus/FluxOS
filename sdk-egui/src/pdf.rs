//! egui text into a PDF (`fluxos-pdf`): the glyphs of a laid-out galley, at the
//! positions egui gave them, in the drive's fonts (the same files egui uses),
//! with underlines and strikethroughs drawn as egui draws them.
//!
//! Apps lay out as on screen (pixels at 96 dpi) and say where each row goes:
//! which PDF page, and what to subtract from y. `pt` scales pixels to points
//! (0.75 for 96 → 72 dpi; smaller to shrink a page to fit).

pub use fluxos_pdf::*;

use egui::epaint::text::FontDefinitions;
use egui::{Color32, Stroke, Vec2};
use std::collections::HashMap;

/// Slant of italic text (egui draws italics as slanted regular glyphs too).
pub const ITALIC_SKEW: f32 = 0.2;

pub fn rgb(c: Color32) -> Rgb {
    [c.r() as f32 / 255.0, c.g() as f32 / 255.0, c.b() as f32 / 255.0]
}

/// A horizontal line along glyphs (page y in pixels; x from, to).
struct HLine {
    y: f32,
    x0: f32,
    x1: f32,
    stroke: Stroke,
}

/// Puts galleys into a PDF, adding the fonts of each egui family as they are first needed.
pub struct PdfText {
    defs: FontDefinitions,
    files: HashMap<String, Option<FontRef>>,
}

impl PdfText {
    /// With the document families too (`doc-sans`…) when `documents`.
    pub fn new(documents: bool) -> Self {
        PdfText { defs: crate::fonts::definitions(documents).unwrap_or_else(|_| FontDefinitions::empty()), files: HashMap::new() }
    }

    /// The font for `ch` in `family`: the first file of the family that has it
    /// (as egui falls back), else the family's first file.
    pub fn pick(&mut self, pdf: &mut Writer, family: &egui::FontFamily, ch: char) -> Option<FontRef> {
        let names = self.defs.families.get(family).or_else(|| self.defs.families.get(&egui::FontFamily::Proportional))?.clone();
        let mut first = None;
        for name in names {
            let font = match self.files.get(&name) {
                Some(f) => *f,
                None => {
                    let f = self.defs.font_data.get(&name).and_then(|d| pdf.add_font((*d.font).as_ref().to_vec(), d.index));
                    self.files.insert(name, f);
                    f
                }
            };
            let Some(font) = font else { continue };
            first.get_or_insert(font);
            if pdf.has_glyph(font, ch) {
                return Some(font);
            }
        }
        first
    }

    /// The glyphs of `galley` with its origin at `origin` (pixels). `place` gets
    /// each row's top y and says which page it goes on and the y of that page's top.
    pub fn galley(&mut self, pdf: &mut Writer, galley: &egui::Galley, origin: Vec2, place: &dyn Fn(f32) -> (usize, f32), pt: f32) {
        let job = &galley.job;
        // Byte offset of each character, to find its section (format).
        let bytes: Vec<usize> = job.text.char_indices().map(|(b, _)| b).collect();
        let mut index = 0;
        for row in &galley.rows {
            let (page, top) = place(origin.y + row.min_y());
            let base = Vec2::new(origin.x + row.pos.x, origin.y + row.pos.y - top);
            // The underline and strikethrough being drawn in this row.
            let mut lines: [Option<HLine>; 2] = [None, None];
            for (j, g) in row.glyphs.iter().enumerate() {
                let Some(&b) = bytes.get(index + j) else { continue };
                let Some(section) = job.sections.iter().find(|s| (s.byte_range.start.0..s.byte_range.end.0).contains(&b)) else { continue };
                let f = &section.format;
                if f.color == Color32::TRANSPARENT || g.chr == '\u{200B}' || g.chr == '\u{FFFC}' {
                    continue;
                }
                let at = base + g.pos.to_vec2();
                if !g.chr.is_whitespace() {
                    if let Some(font) = self.pick(pdf, &f.font_id.family, g.chr) {
                        let skew = if f.italics { ITALIC_SKEW } else { 0.0 };
                        let pen = Pen { font, size: f.font_id.size * pt, rgb: rgb(f.color), skew };
                        pdf.glyph(page, pen, g.chr, (at.x * pt, at.y * pt));
                    }
                }
                // Lines as egui draws them: underline at the font's bottom, strikethrough at its
                // middle; joined along the row, so they have no seams between glyphs.
                for (k, (stroke, y)) in [(f.underline, at.y - g.font_ascent + g.font_height), (f.strikethrough, at.y - g.font_ascent + g.font_height / 2.0)].into_iter().enumerate() {
                    if stroke.width <= 0.0 {
                        continue;
                    }
                    let y = y - stroke.width / 2.0;
                    match &mut lines[k] {
                        // egui puts glyphs on whole pixels, so the next one may start up to a pixel off.
                        Some(l) if l.y == y && l.stroke == stroke && (l.x1 - at.x).abs() < 1.5 => l.x1 = at.x + g.advance_width,
                        run => {
                            if let Some(l) = run.take() {
                                hline(pdf, page, l, pt);
                            }
                            *run = Some(HLine { y, x0: at.x, x1: at.x + g.advance_width, stroke });
                        }
                    }
                }
            }
            for l in lines.iter_mut().filter_map(Option::take) {
                hline(pdf, page, l, pt);
            }
            index += row.char_count_including_newline().0;
        }
    }
}

fn hline(pdf: &mut Writer, page: usize, l: HLine, pt: f32) {
    pdf.line(page, (l.x0 * pt, l.y * pt), (l.x1 * pt, l.y * pt), l.stroke.width * pt, rgb(l.stroke.color));
}
