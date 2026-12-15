//! Renders the password manager natively to PNGs (FLUXOS_LANG=de for another language).
//! Usage: cargo run -p fluxos-passwords --example shot -- <out-dir>
use fluxos_egui::{sys, EguiApp, Renderer};
use fluxos_passwords::model::{Entry, GenOptions};
use fluxos_passwords::Passwords;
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
    if let Ok(lang) = std::env::var("FLUXOS_LANG") {
        sys::test_put_system("settings.json", Some(format!("{{\"lang\": \"{lang}\"}}").as_bytes()));
    }
    sys::test_vault(2);
    let ctx = fluxos_egui::new_context();
    let mut app = Passwords::new(&ctx);
    let mut r = Renderer::new(ctx, 1.0);
    for i in 0..3 {
        r.render(&mut app, (1000, 620), i as f64 * 0.1, vec![], true);
    }
    // Invented sample entries.
    let now = sys::now_ms();
    for (t, u, p, url, f) in [
        ("Könyvtári katalógus", "olvaso.anna", "pelda-Jelszo-1", "https://katalogus.pelda.hu", "Könyvtár"),
        ("Olvasójegy-nyilvántartás", "anna.k", "Q7!rTz9#pLm2", "https://nyilvantartas.pelda.hu", "Könyvtár"),
        ("Levelezés", "anna@pelda.hu", "h3rb4-Zx!q", "https://posta.pelda.hu", "Személyes"),
        ("Bank", "anna.kovacs", "kL9#vR2!mQ8$wZ4@", "https://bank.pelda.hu", "Személyes"),
        ("Wi-Fi otthon", "", "almafa123", "", "Személyes"),
        ("Közösségi oldal", "anna.k", "Tavaszi7Eső", "https://kozosseg.pelda.hu", ""),
    ] {
        app.store.add(Entry { title: t.into(), username: u.into(), password: p.into(), url: url.into(), folder: f.into(), ..Entry::default() }, now);
    }
    let bank = app.store.entries.iter().find(|e| e.title == "Bank").unwrap().id;
    app.selected = Some(bank);
    app.status = fluxos_egui::t("A jelszó a vágólapon: 30 másodperc múlva törlődik onnan.").into();
    for i in 3..7 {
        r.render(&mut app, (1000, 620), i as f64 * 0.1, vec![], true);
    }
    save(&r, out.join("passwords.png"));
    // Editing, with the generator open.
    let e = app.store.get(bank).cloned().unwrap();
    app.editing = Some((e, false));
    app.generator = Some(GenOptions::default());
    app.generated = "bT7#qW2!xR9$kM4@nP6&".into();
    for i in 7..11 {
        r.render(&mut app, (1000, 620), i as f64 * 0.1, vec![], true);
    }
    save(&r, out.join("passwords-edit.png"));
}
