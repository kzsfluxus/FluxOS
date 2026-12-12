//! PDF export: the pages exactly as laid out on screen (same rows, breaks and
//! positions), with the document fonts embedded (see `fluxos-pdf`).
//!
//! Screen coordinates are pixels at 96 dpi, pages stacked one below the other
//! with a gap; the PDF gets each page on its own, in points (× 0.75).

use super::*;
use fluxos_egui::pdf::{rgb, ImageRef, PdfText, Writer};

/// Pixels (96 dpi) → points (72 dpi).
const PT: f32 = 0.75;

/// The page a y (stacked page coordinates) falls on, and that page's top.
fn place(y: f32) -> (usize, f32) {
    let k = page_of(y);
    (k, page_top(k))
}

/// The page a y falls on, and the y on that page.
fn on_page(y: f32) -> (usize, f32) {
    let k = page_of(y);
    (k, y - page_top(k))
}

struct Export<'a> {
    pdf: Writer,
    text: PdfText,
    images: HashMap<usize, Option<ImageRef>>,
    ctx: &'a egui::Context,
}

impl Export<'_> {
    fn galley(&mut self, galley: &egui::Galley, origin: Vec2) {
        self.text.galley(&mut self.pdf, galley, origin, &place, PT);
    }
    fn picture(&mut self, img: &Img, r: Rect) {
        let key = std::sync::Arc::as_ptr(&img.data) as usize;
        let id = match self.images.get(&key) {
            Some(id) => *id,
            None => {
                // A JPEG goes in as it is, unless EXIF says to turn it (the screen shows it turned).
                let id = if img.ext == "jpeg" && fluxos_media::exif_orientation(&img.data) <= 1 {
                    self.pdf.add_jpeg(img.data.to_vec())
                } else {
                    None
                };
                let id = id.or_else(|| {
                    let i = fluxos_media::decode(&img.data).ok()?;
                    let i = fluxos_media::apply_orientation(i, fluxos_media::exif_orientation(&img.data));
                    Some(self.pdf.add_rgba(i.w, i.h, i.px))
                });
                self.images.insert(key, id);
                id
            }
        };
        let (page, y) = on_page(r.min.y + 1.0);
        match id {
            Some(id) => self.pdf.image(page, id, r.min.x * PT, y * PT, r.width() * PT, r.height() * PT),
            None => self.pdf.rect(page, r.min.x * PT, y * PT, r.width() * PT, r.height() * PT, rgb(Color32::from_gray(225))),
        }
    }

    fn laid(&mut self, l: &Laid) {
        self.galley(&l.galley, l.origin);
        if let Some(bold) = &l.bold {
            self.galley(bold, l.origin + Vec2::new(0.6, 0.0));
        }
        if let Some((m, font, at)) = &l.marker {
            let g = self.ctx.fonts_mut(|f| f.layout_no_wrap(m.clone(), font.clone(), INK));
            let size = g.size();
            self.galley(&g, Vec2::new(at.x - size.x, at.y - size.y / 2.0));
        }
        for (off, size, img) in &l.images {
            let c = l.caret(*off);
            self.picture(img, Rect::from_min_size(Pos2::new(c.min.x, c.max.y - size.y - 1.0), *size));
        }
    }

    /// A vertical grid line from `top` to `bottom`, cut at the page breaks (only
    /// inside each page's text area).
    fn vline(&mut self, x: f32, top: f32, bottom: f32) {
        let mut k = page_of(top);
        while page_top(k) < bottom {
            let (a, b) = (top.max(content_top(k)), bottom.min(content_bottom(k)));
            if b > a {
                let o = page_top(k);
                self.pdf.line(k, (x * PT, (a - o) * PT), (x * PT, (b - o) * PT), PT, rgb(GRID));
            }
            k += 1;
        }
    }

    fn table(&mut self, t: &LaidTable) {
        let (x0, x1) = (t.xs[0], t.xs[t.xs.len() - 1]);
        for &(top, bottom) in &t.rows {
            for &x in &t.xs {
                self.vline(x, top, bottom);
            }
            for y in [top, bottom] {
                let (page, py) = on_page(y);
                self.pdf.line(page, (x0 * PT, py * PT), (x1 * PT, py * PT), PT, rgb(GRID));
            }
        }
        for l in t.cells.iter().flatten().flatten() {
            self.laid(l);
        }
    }
}

impl WriterApp {
    /// The document as a PDF file, laid out as on screen.
    pub fn pdf_bytes(&mut self, ctx: &egui::Context) -> Vec<u8> {
        self.layout(ctx);
        let name = self.file_name();
        let title = name.rsplit_once('.').map_or(name.as_str(), |(s, _)| s);
        let mut e = Export { pdf: Writer::new(title), text: PdfText::new(self.doc_fonts), images: HashMap::new(), ctx };
        for _ in 0..self.pages.max(1) {
            e.pdf.new_page(PAGE_W * PT, PAGE_H * PT);
        }
        for lb in &self.laid {
            match lb {
                LaidBlock::Para(l) => e.laid(l),
                LaidBlock::Table(t) => e.table(t),
            }
        }
        e.pdf.finish()
    }
}
