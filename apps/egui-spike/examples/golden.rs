//! Golden-image source: renders the same egui passes through both outputs.
//! Writes, per scale: every pass's mesh frame buffer (`.bin`, to be replayed in
//! order by the browser), the software rasterizer's final image (`.png`) and
//! `golden.json` describing them. `tests/golden_test.py` compares the two.
//!
//! Usage: cargo run -p fluxos-egui-spike --example golden -- <out-dir>

use egui::{pos2, Event, PointerButton};
use fluxos_egui::{mesh::Encoder, raster::Raster, run_pass, EguiApp};
use fluxos_egui_spike::Spike;
use std::path::PathBuf;

const CSS: (f32, f32) = (960.0, 600.0);

fn main() {
    let out = PathBuf::from(std::env::args().nth(1).unwrap_or_else(|| "build/golden".into()));
    std::fs::create_dir_all(&out).unwrap();
    let mut meta = Vec::new();

    for ppp in [1.0f32, 2.0] {
        let ctx = fluxos_egui::new_context();
        let mut app = Spike::new(&ctx);
        let mut raster = Raster::default();
        let mut enc = Encoder::default();
        let size = ((CSS.0 * ppp) as usize, (CSS.1 * ppp) as usize);
        let row = pos2(600.0, 160.0);
        let script: Vec<Vec<Event>> = vec![
            vec![],
            vec![
                Event::PointerMoved(row),
                Event::PointerButton { pos: row, button: PointerButton::Primary, pressed: true, modifiers: Default::default() },
                Event::PointerButton { pos: row, button: PointerButton::Primary, pressed: false, modifiers: Default::default() },
            ],
            vec![Event::PointerMoved(pos2(150.0, 200.0))],
            vec![],
        ];
        let mut files = Vec::new();
        for (i, events) in script.into_iter().enumerate() {
            let mut pass = run_pass(&ctx, &mut app, CSS, ppp, i as f64 * 0.1, events, true);
            enc.encode(&pass.textures, &pass.prims, egui::Color32::from_gray(27));
            raster.resize(size.0, size.1);
            raster.set_textures(&pass.textures);
            raster.clear(egui::Color32::from_gray(27));
            raster.draw(&pass.prims, pass.ppp);
            raster.free_textures(&pass.textures);
            pass.textures.clear();
            let name = format!("golden-{ppp}x-{i}.bin");
            std::fs::write(out.join(&name), &enc.buf).unwrap();
            files.push(format!("\"{name}\""));
        }
        let png_name = format!("golden-{ppp}x.png");
        let bytes: Vec<u8> = raster.pixels.iter().flat_map(|p| p.to_le_bytes()).collect();
        let f = std::fs::File::create(out.join(&png_name)).unwrap();
        let mut e = png::Encoder::new(std::io::BufWriter::new(f), size.0 as u32, size.1 as u32);
        e.set_color(png::ColorType::Rgba);
        e.set_depth(png::BitDepth::Eight);
        e.write_header().unwrap().write_image_data(&bytes).unwrap();
        meta.push(format!(
            "{{\"ppp\": {ppp}, \"css\": [{}, {}], \"frames\": [{}], \"png\": \"{png_name}\"}}",
            CSS.0, CSS.1, files.join(", ")
        ));
        println!("{ppp}×: {} frames, {}", files.len(), png_name);
    }
    std::fs::write(out.join("golden.json"), format!("[{}]\n", meta.join(",\n"))).unwrap();
}
