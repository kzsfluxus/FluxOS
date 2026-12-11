//! Native run of the spike: screenshots + the same benchmark the wasm app runs.
//! Native numbers are a lower bound; wasm in Chrome is typically 1.3–2× slower.
//!
//! Usage: cargo run --release -p fluxos-egui-spike --example bench -- <out-dir>

use std::path::PathBuf;
use fluxos_egui::{standard_benchmark, EguiApp, Renderer};
use fluxos_egui_spike::Spike;

fn save(r: &Renderer, path: PathBuf) {
    let bytes: Vec<u8> = r.raster.pixels.iter().flat_map(|p| p.to_le_bytes()).collect();
    let f = std::fs::File::create(&path).unwrap();
    let mut enc = png::Encoder::new(std::io::BufWriter::new(f), r.raster.width as u32, r.raster.height as u32);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().unwrap().write_image_data(&bytes).unwrap();
    println!("wrote {}", path.display());
}

fn main() {
    let out = PathBuf::from(std::env::args().nth(1).unwrap_or_else(|| "build".into()));
    std::fs::create_dir_all(&out).unwrap();

    for (ppp, name) in [(1.0, "spike-1x.png"), (2.0, "spike-2x.png")] {
        let ctx = fluxos_egui::new_context();
        let mut app = Spike::new(&ctx);
        let mut r = Renderer::new(ctx, ppp);
        let size = ((960.0 * ppp) as usize, (600.0 * ppp) as usize);
        // Click a row, then render a few frames so layout settles.
        let row = egui::pos2(600.0, 160.0);
        let evs = vec![
            egui::Event::PointerMoved(row),
            egui::Event::PointerButton { pos: row, button: egui::PointerButton::Primary, pressed: true, modifiers: Default::default() },
            egui::Event::PointerButton { pos: row, button: egui::PointerButton::Primary, pressed: false, modifiers: Default::default() },
        ];
        for i in 0..4 {
            let e = if i == 1 { evs.clone() } else { vec![] };
            r.render(&mut app, size, i as f64 * 0.016, e, true);
        }
        save(&r, out.join(name));
    }

    if std::env::var("BENCH_ONE").is_ok() {
        let ctx = fluxos_egui::new_context();
        let mut app = Spike::new(&ctx);
        let r = fluxos_egui::benchmark(&mut app, "x", (1920.0, 1080.0), 1.0, 10);
        println!("{:.1}", r.avg.total());
        return;
    }
    let ctx = fluxos_egui::new_context();
    let mut app = Spike::new(&ctx);
    println!("{:<16} {:>11} {:>8} {:>8} {:>6} {:>6} {:>7}", "méret", "pixel", "átlag", "legrossz", "ui", "tess", "raszter");
    for r in standard_benchmark(&mut app) {
        println!(
            "{:<16} {:>11} {:>6.1}ms {:>6.1}ms {:>6.1} {:>6.1} {:>7.1}  ({} háromszög)",
            r.label,
            format!("{}×{}", r.avg.width, r.avg.height),
            r.avg.total(),
            r.worst_ms,
            r.avg.ui_ms,
            r.avg.tessellate_ms,
            r.avg.output_ms,
            r.avg.triangles
        );
    }
}
