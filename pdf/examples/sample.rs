//! Writes a sample PDF with the drive's Liberation fonts: `cargo run -p fluxos-pdf --example sample -- out.pdf`.

fn main() {
    let out = std::env::args().nth(1).unwrap_or_else(|| "sample.pdf".into());
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../assets/system/fonts/");
    let mut pdf = fluxos_pdf::Writer::new("Próba");
    let serif = pdf.add_font(std::fs::read(format!("{dir}LiberationSerif-Regular.ttf")).unwrap(), 0).unwrap();
    let bold = pdf.add_font(std::fs::read(format!("{dir}LiberationSans-Bold.ttf")).unwrap(), 0).unwrap();
    let p = pdf.new_page(595.28, 841.89);
    let mut x = 72.0;
    for ch in "Árvíztűrő tükörfúrógép".chars() {
        pdf.glyph(p, fluxos_pdf::Pen { font: bold, size: 18.0, rgb: [0.1, 0.1, 0.1], skew: 0.0 }, ch, (x, 100.0));
        x += 10.5;
    }
    let mut x = 72.0;
    for ch in "Dőlt betű: őű ŐŰ".chars() {
        pdf.glyph(p, fluxos_pdf::Pen { font: serif, size: 12.0, rgb: [0.75, 0.0, 0.0], skew: 0.21 }, ch, (x, 130.0));
        x += 7.0;
    }
    pdf.line(p, (72.0, 140.0), (300.0, 140.0), 0.75, [0.0, 0.0, 0.0]);
    pdf.rect(p, 72.0, 160.0, 100.0, 30.0, [0.37, 0.66, 0.83]);
    std::fs::write(&out, pdf.finish()).unwrap();
}
