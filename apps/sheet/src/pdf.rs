//! PDF export of the active sheet: its used area on A4 pages.
//!
//! - Portrait when the columns fit across, else landscape.
//! - Too wide even so: shrunk to fit, but not below [`MIN_SCALE`]; whatever is
//!   still too wide goes on further pages (down first, then across, as in
//!   Excel and LibreOffice).
//! - Frozen rows and columns are repeated on every page, as print titles.
//! - Cells look as on screen (fonts, bold, italic, alignment, fill, number
//!   formats), on white paper with light grid lines; a page number below.

use super::*;
use fluxos_egui::pdf::{rgb, PdfText, Writer};

const A4: (f32, f32) = (595.28, 841.89);
/// Page margins, in points (1.5 cm).
const MARGIN: f32 = 42.5;
/// Room for the page number, at the bottom inside the margin (points).
const FOOTER_PT: f32 = 8.0;
/// Shrinking stops here (60 %); wider sheets continue on more pages.
pub const MIN_SCALE: f32 = 0.6;
/// Pixels (96 dpi) → points.
const PT: f32 = 0.75;
const INK: Color32 = Color32::from_rgb(0x1e, 0x1e, 0x1e);
const ERR_INK: Color32 = Color32::from_rgb(0xb0, 0x20, 0x20);
const GRID: Color32 = Color32::from_rgb(0xbf, 0xbf, 0xbf);

/// How a sheet goes onto pages.
#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    pub landscape: bool,
    /// Pixels → points, with the shrinking (0.75 × scale).
    pub k: f32,
    /// Repeated on every page: columns `0..fc`, rows `0..fr`.
    pub fc: u32,
    pub fr: u32,
    /// Pages across (columns) and down (rows): inclusive ranges outside the frozen part.
    pub col_groups: Vec<(u32, u32)>,
    pub row_groups: Vec<(u32, u32)>,
}

impl Plan {
    pub fn pages(&self) -> usize {
        self.col_groups.len() * self.row_groups.len()
    }
}

/// Splits `n` items after `first`, each `size(i)` wide, into groups that fit in `room` after `fixed`.
fn groups(first: u32, n: u32, room: f32, fixed: f32, size: impl Fn(u32) -> f32) -> Vec<(u32, u32)> {
    let mut out = Vec::new();
    let mut start = first;
    while start < n {
        let mut used = fixed + size(start);
        let mut end = start;
        while end + 1 < n && used + size(end + 1) <= room + 0.01 {
            end += 1;
            used += size(end);
        }
        out.push((start, end));
        start = end + 1;
    }
    out
}

/// The page plan for a sheet; None when it is empty.
pub fn plan(sheet: &Sheet) -> Option<Plan> {
    let (rows, cols) = sheet.extent();
    if rows == 0 || cols == 0 {
        return None;
    }
    let (fc, fr) = (sheet.frozen.0.min(cols), sheet.frozen.1.min(rows));
    let total_w: f32 = (0..cols).map(|c| sheet.col_width(c)).sum::<f32>() * PT;
    let portrait_w = A4.0 - 2.0 * MARGIN;
    let landscape = total_w > portrait_w;
    let (page_w, page_h) = if landscape { (A4.1, A4.0) } else { A4 };
    let (room_w, room_h) = (page_w - 2.0 * MARGIN, page_h - 2.0 * MARGIN);
    let scale = (room_w / total_w).clamp(MIN_SCALE, 1.0);
    let k = PT * scale;
    let fixed_w: f32 = (0..fc).map(|c| sheet.col_width(c) * k).sum();
    let mut col_groups = groups(fc, cols, room_w, fixed_w, |c| sheet.col_width(c) * k);
    if col_groups.is_empty() {
        col_groups.push((0, fc.saturating_sub(1))); // everything is frozen
    }
    let mut row_groups = groups(fr, rows, room_h, fr as f32 * ROW_H * k, |_| ROW_H * k);
    if row_groups.is_empty() {
        row_groups.push((0, fr.saturating_sub(1)));
    }
    Some(Plan { landscape, k, fc, fr, col_groups, row_groups })
}

impl SheetApp {
    /// The active sheet as a PDF file (None when the sheet is empty).
    pub fn pdf_bytes(&self, ctx: &egui::Context) -> Option<Vec<u8>> {
        let sh = &self.book.sheets[self.sheet];
        let plan = plan(sh)?;
        let k = plan.k;
        let (page_w, page_h) = if plan.landscape { (A4.1, A4.0) } else { A4 };
        let mut pdf = Writer::new(&sh.name);
        let mut text = PdfText::new(self.doc_fonts);
        let total = plan.pages();
        let mut n = 0;
        for &(c0, c1) in &plan.col_groups {
            for &(r0, r1) in &plan.row_groups {
                n += 1;
                let page = pdf.new_page(page_w, page_h);
                let cols: Vec<u32> = (0..plan.fc).chain(if c1 >= c0 && c0 >= plan.fc { c0..c1 + 1 } else { 0..0 }).collect();
                let rows: Vec<u32> = (0..plan.fr).chain(if r1 >= r0 && r0 >= plan.fr { r0..r1 + 1 } else { 0..0 }).collect();
                // Column edges and row tops, in pixels from the page's top-left corner.
                let mut xs = vec![MARGIN / k];
                for &c in &cols {
                    xs.push(xs[xs.len() - 1] + sh.col_width(c));
                }
                let top = MARGIN / k;
                let place = move |_: f32| (page, 0.0);
                for (j, &r) in rows.iter().enumerate() {
                    let y = top + j as f32 * ROW_H;
                    for (i, &c) in cols.iter().enumerate() {
                        let Some(cell) = self.book.cell(self.sheet, c, r) else { continue };
                        let cr = Rect::from_min_max(Pos2::new(xs[i], y), Pos2::new(xs[i + 1], y + ROW_H));
                        let st = self.book.style_of(cell);
                        if let Some(f) = st.fill {
                            pdf.rect(page, cr.min.x * k, cr.min.y * k, cr.width() * k, cr.height() * k, rgb(Color32::from_rgb((f >> 16) as u8, (f >> 8) as u8, f as u8)));
                        }
                        let shown = format::display(&cell.value, &st.num, self.loc);
                        if shown.is_empty() {
                            continue;
                        }
                        let color = if matches!(cell.value, Value::Err(_)) { ERR_INK } else { INK };
                        let mut job = egui::text::LayoutJob::single_section(shown, egui::TextFormat { font_id: self.cell_font(st.bold), color, italics: st.italic, ..Default::default() });
                        job.wrap = egui::text::TextWrapping { max_width: cr.width() - 8.0, max_rows: 1, break_anywhere: true, overflow_character: Some('…') };
                        let g = ctx.fonts_mut(|f| f.layout_job(job));
                        let gx = match cell_align(st.align, &cell.value) {
                            Align::Min => cr.left() + 4.0,
                            Align::Center => cr.center().x - g.size().x / 2.0,
                            Align::Max => cr.right() - 4.0 - g.size().x,
                        };
                        let origin = Vec2::new(gx, cr.center().y - g.size().y / 2.0);
                        text.galley(&mut pdf, &g, origin, &place, k);
                        if st.bold && !self.doc_fonts {
                            text.galley(&mut pdf, &g, origin + Vec2::new(0.7, 0.0), &place, k);
                        }
                    }
                }
                // Grid lines over the whole printed block.
                let bottom = top + rows.len() as f32 * ROW_H;
                let line = 0.5;
                for x in &xs {
                    pdf.line(page, (x * k, top * k), (x * k, bottom * k), line, rgb(GRID));
                }
                for j in 0..=rows.len() {
                    let y = (top + j as f32 * ROW_H) * k;
                    pdf.line(page, (xs[0] * k, y), (xs[xs.len() - 1] * k, y), line, rgb(GRID));
                }
                // Page number, at its own size whatever the shrinking.
                if total > 1 {
                    let size = FOOTER_PT / k;
                    let label = format!("{} — {n} / {total}", sh.name);
                    let g = ctx.fonts_mut(|f| f.layout_no_wrap(label, FontId::new(size, self.cell_font(false).family), Color32::from_gray(0x60)));
                    let origin = Vec2::new(page_w / k / 2.0 - g.size().x / 2.0, (page_h - MARGIN / 2.0) / k - g.size().y / 2.0);
                    text.galley(&mut pdf, &g, origin, &place, k);
                }
            }
        }
        Some(pdf.finish())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sheet(cols: u32, rows: u32, width: f32) -> Sheet {
        let mut s = Sheet::new("Munka1");
        for c in 0..cols {
            s.col_widths.insert(c, width);
        }
        s.cells.insert((rows - 1, cols - 1), crate::book::Cell::default());
        s
    }

    #[test]
    fn narrow_sheets_stay_portrait_and_full_size() {
        let p = plan(&sheet(5, 30, 88.0)).unwrap();
        assert!(!p.landscape);
        assert_eq!(p.k, PT);
        assert_eq!(p.pages(), 1);
        assert!(plan(&Sheet::new("Üres")).is_none());
    }

    #[test]
    fn wide_sheets_turn_then_shrink_then_split() {
        // 9 × 88 px = 594 pt: landscape at full size.
        let p = plan(&sheet(9, 10, 88.0)).unwrap();
        assert!(p.landscape && p.k == PT && p.col_groups.len() == 1);
        // 14 × 88 px = 924 pt: shrunk to fit 757 pt (82 %).
        let p = plan(&sheet(14, 10, 88.0)).unwrap();
        assert!(p.landscape && p.k < PT && p.k > PT * MIN_SCALE && p.col_groups.len() == 1, "{p:?}");
        // 30 columns: 60 % is not enough, so they continue on a second page across.
        let p = plan(&sheet(30, 10, 88.0)).unwrap();
        assert_eq!(p.k, PT * MIN_SCALE);
        assert_eq!(p.col_groups, vec![(0, 18), (19, 29)], "19 × 39.6 pt fit in 757 pt");
    }

    #[test]
    fn long_sheets_go_down_with_frozen_rows_repeated() {
        let mut s = sheet(3, 100, 88.0);
        s.frozen = (0, 1);
        let p = plan(&s).unwrap();
        assert_eq!(p.fr, 1);
        // A4 portrait: 757 pt high, 18 pt rows: 42 rows, one of them the repeated title row.
        assert_eq!(p.row_groups[0], (1, 41));
        assert_eq!(p.row_groups.last().unwrap().1, 99);
        assert_eq!(p.pages(), p.row_groups.len());
    }
}
