//! Renders the calculator natively to PNGs for a visual check.
//! Usage: cargo run -p fluxos-calculator --example shot -- <out-dir>
use fluxos_calculator::{expr::Angle, Calculator, Entry};
use fluxos_egui::i18n::{self, Lang};
use fluxos_egui::{EguiApp, Renderer};
use std::path::PathBuf;

fn save(r: &Renderer, path: PathBuf) {
    let bytes: Vec<u8> = r.raster.pixels.iter().flat_map(|p| p.to_le_bytes()).collect();
    let f = std::fs::File::create(&path).unwrap();
    let mut e = png::Encoder::new(std::io::BufWriter::new(f), r.raster.width as u32, r.raster.height as u32);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    e.write_header().unwrap().write_image_data(&bytes).unwrap();
    println!("wrote {}", path.display());
}

fn main() {
    let out = PathBuf::from(std::env::args().nth(1).unwrap_or_else(|| "build".into()));
    for (sci, name, lang) in [(false, "calc-basic.png", Lang::Hu), (true, "calc-sci.png", Lang::Hu), (true, "calc-sci-en.png", Lang::En), (false, "calc-basic-de.png", Lang::De)] {
        let ctx = fluxos_egui::new_context();
        i18n::set_lang(lang);
        let mut app = Calculator::new(&ctx);
        app.history = vec![
            Entry { expr: "12×3".into(), result: "36".into() },
            Entry { expr: "1234567×8".into(), result: "9876536".into() },
            Entry { expr: "sin(30)+√16".into(), result: "4,5".into() },
        ];
        app.input = if sci { "2π×cos(60".into() } else { "1250×1,27".into() };
        if lang == Lang::De {
            app.input = "1÷0".into();
            app.error = Some(fluxos_calculator::expr::Error::DivByZero);
        }
        app.scientific = sci;
        app.angle = Angle::Deg;
        let mut r = Renderer::new(ctx, 1.0);
        let h = if sci { 760 } else { 600 };
        for i in 0..4 {
            r.render(&mut app, (360, h), i as f64 * 0.1, vec![], true);
        }
        save(&r, out.join(name));
    }
}
