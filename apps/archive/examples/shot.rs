//! Renders the archive manager natively to PNGs (FLUXOS_LANG=de for another language).
//! Usage: cargo run -p fluxos-archive --example shot -- <out-dir>
use fluxos_archive::ArchiveApp;
use fluxos_egui::{sys, EguiApp, Renderer};
use fluxos_office::zip::{to_dos, Writer};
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

/// Pseudo-random bytes that do not compress (stand-ins for photos).
fn noise(n: usize, seed: u32) -> Vec<u8> {
    let mut x = seed;
    (0..n).map(|_| { x ^= x << 13; x ^= x >> 17; x ^= x << 5; x as u8 }).collect()
}

fn main() {
    let out = PathBuf::from(std::env::args().nth(1).unwrap_or_else(|| "build".into()));
    if let Ok(lang) = std::env::var("FLUXOS_LANG") {
        sys::test_put_system("settings.json", Some(format!("{{\"lang\": \"{lang}\"}}").as_bytes()));
    }
    let mut w = Writer::new();
    let day = |d: u32, h: u32, m: u32| to_dos(2026, 11, d, h, m, 0);
    let text = |s: &str, n: usize| s.repeat(n).into_bytes();
    w.add_dir("Kiállítás", day(28, 9, 12));
    w.add_dir("Kiállítás/Fotók", day(28, 9, 12));
    for (i, name) in ["megnyitó-01.jpg", "megnyitó-02.jpg", "tárlatvezetés.jpg"].iter().enumerate() {
        w.add_at(&format!("Kiállítás/Fotók/{name}"), &noise(380_000 + i * 51_000, 7 + i as u32), true, day(27, 18, 40 + i as u32));
    }
    w.add_at("Kiállítás/meghívó.docx", &noise(41_000, 3), true, day(20, 14, 5));
    w.add_at("Kiállítás/sajtóközlemény.txt", &text("A városi könyvtár kiállítása a helyi kiadók száz évét mutatja be. ", 40), true, day(21, 10, 30));
    w.add_at("Kiállítás/tárgylista.xlsx", &noise(23_500, 5), true, day(26, 16, 2));
    w.add_at("olvass el.txt", &text("Képek és szövegek a novemberi kiállításhoz. ", 6), true, day(28, 9, 15));
    sys::test_put_shared("Letöltött/kiallitas-anyagok.zip", &w.finish());

    let ctx = fluxos_egui::new_context();
    let mut app = ArchiveApp::new(&ctx);
    app.open_file("Letöltött/kiallitas-anyagok.zip".into());
    let mut r = Renderer::new(ctx, 1.0);
    for i in 0..3 {
        r.render(&mut app, (860, 560), i as f64 * 0.1, vec![], true);
    }
    app.dir = "Kiállítás".into();
    app.selected = vec!["Kiállítás/Fotók".into(), "Kiállítás/meghívó.docx".into()];
    for i in 3..6 {
        r.render(&mut app, (860, 560), i as f64 * 0.1, vec![], true);
    }
    save(&r, out.join("archive.png"));
}
