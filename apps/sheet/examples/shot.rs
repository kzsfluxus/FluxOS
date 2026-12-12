//! Renders Táblázat natively to PNGs for a visual check.
//! Usage: cargo run -p fluxos-sheet --example shot -- <out-dir>
use fluxos_egui::{EguiApp, Renderer};
use fluxos_sheet::SheetApp;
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
    // FLUXOS_LANG=de renders the shots in that language: it goes into the system settings, as on a drive.
    if let Ok(lang) = std::env::var("FLUXOS_LANG") {
        fluxos_egui::sys::test_put_system("settings.json", Some(format!("{{\"lang\": \"{lang}\"}}").as_bytes()));
    }
    let ctx = fluxos_egui::new_context();
    let mut app = SheetApp::new(&ctx);
    let bytes = std::fs::read(format!("{}/../../office/tests/fixtures/sample.xlsx", env!("CARGO_MANIFEST_DIR"))).unwrap();
    app.load("Dokumentumok/kiadások.xlsx", bytes);
    app.paste_text("Megjegyzés\nkönyvtári beszerzés\n\n\nátlag felett");
    app.move_to(1, 1, false);
    app.move_to(1, 3, true);
    let mut r = Renderer::new(ctx, 1.0);
    let frames = |r: &mut Renderer, app: &mut SheetApp, n: usize| {
        for i in 0..n {
            r.render(app, (1060, 640), i as f64 * 0.05, vec![], true);
        }
    };
    frames(&mut r, &mut app, 6);
    save(&r, out.join("sheet.png"));
    std::fs::write(out.join("sheet.pdf"), app.pdf_bytes(&r.ctx.clone()).unwrap()).unwrap();
    let ods = std::fs::read(format!("{}/../../office/tests/fixtures/rich.ods", env!("CARGO_MANIFEST_DIR"))).unwrap();
    app.load("Dokumentumok/összetett.ods", ods);
    app.move_to(1, 3, false);
    frames(&mut r, &mut app, 6);
    save(&r, out.join("sheet-ods.png"));

    // A long list with the first row and column frozen, scrolled far down and right.
    app.go_new();
    let names = ["Szabó Anna", "Csonka Béla", "Cukor Dóra", "Őri Gábor", "Kovács Éva", "Zsámboki Lili", "Ács Péter", "Nagy Ödön"];
    let mut text = String::from("Olvasó\tKölcsönzés\tKésés (nap)\tDíj\tMegjegyzés\tÁg\tTelefon\tE-mail\n");
    for i in 0..120 {
        text.push_str(&format!("{}\t{}\t{}\t\t-\tDiósd\t+36 30 {:03} {:04}\tolvaso{i}@example.hu\n", names[i % names.len()], 20_261_201 + i % 10, i % 9, i, i * 7));
    }
    app.paste_text(&text);
    app.move_to(3, 1, false);
    app.paste_text("=C2*50");
    app.cur = (3, 1);
    app.anchor = (3, 1);
    app.fill_to((3, 120));
    app.move_to(1, 1, false);
    app.toggle_freeze();
    app.move_to(9, 95, false);
    frames(&mut r, &mut app, 8);
    save(&r, out.join("sheet-frozen.png"));
    std::fs::write(out.join("sheet-frozen.pdf"), app.pdf_bytes(&r.ctx.clone()).unwrap()).unwrap();
}
