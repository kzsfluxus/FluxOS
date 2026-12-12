//! Renders Dokumentum natively to PNGs for a visual check.
//! Usage: cargo run -p fluxos-writer --example shot -- <out-dir>
use fluxos_egui::{EguiApp, Renderer};
use fluxos_writer::doc::{Align, PStyle, Pos};
use fluxos_writer::WriterApp;
use egui::{Key, Modifiers};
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
    let mut app = WriterApp::new(&ctx);
    let mut r = Renderer::new(ctx, 1.0);
    let frames = |r: &mut Renderer, app: &mut WriterApp, n: usize| {
        for i in 0..n {
            r.render(app, (1060, 720), i as f64 * 0.05, vec![], true);
        }
    };

    // A document typed in the app.
    app.insert("Olvasótábor 2027");
    app.set_style(PStyle::Title);
    app.enter();
    // A generated picture: a sunset-like gradient with a sun.
    let mut img = fluxos_media::Image::new(360, 120);
    for y in 0..120u32 {
        for x in 0..360u32 {
            let d = (((x as f32 - 250.0).powi(2) + (y as f32 - 80.0).powi(2)).sqrt() < 28.0) as u8;
            let i = ((y * 360 + x) * 4) as usize;
            let t = y as f32 / 120.0;
            img.px[i..i + 4].copy_from_slice(&[(250.0 - 60.0 * t) as u8 | (d * 255), (170.0 - 90.0 * t) as u8 | (d * 230), (90.0 + 80.0 * t) as u8 * (1 - d), 255]);
        }
    }
    app.insert_image_bytes("napfelkelte.png", fluxos_media::encode_png(&img).unwrap());
    app.set_align(Align::Center);
    app.enter();
    app.set_align(Align::Left);
    app.insert("A tábor célja");
    app.set_style(PStyle::Heading(1));
    app.enter();
    app.insert("A nyári olvasótábor a Diósdi Fiókkönyvtár és az Érdi Városi Könyvtár közös programja. ");
    app.toggle(|f| f.bold, |f, v| f.bold = v);
    app.insert("Öt napon át");
    app.toggle(|f| f.bold, |f, v| f.bold = v);
    app.insert(" a gyerekek felolvasnak, illusztrálnak és ");
    app.toggle(|f| f.italic, |f, v| f.italic = v);
    app.insert("saját mesekönyvet");
    app.toggle(|f| f.italic, |f, v| f.italic = v);
    app.insert(" készítenek, amelyet a záróünnepségen be is mutatnak a szülőknek.");
    app.set_align(Align::Justify);
    app.enter();
    app.set_align(Align::Left);
    app.insert("Program");
    app.set_style(PStyle::Heading(2));
    app.enter();
    app.set_style(PStyle::Number);
    app.insert("Hétfő: ismerkedés, könyvtárbejárás\nKedd: felolvasónap");
    app.enter();
    app.key(Key::Tab, Modifiers::NONE);
    app.insert("délelőtt: népmesék\ndélután: verses mesék");
    app.enter();
    app.key(Key::Tab, Modifiers::SHIFT);
    app.insert("Szerda: illusztráció");
    app.enter();
    app.enter();
    app.insert("Hozzávalók");
    app.set_style(PStyle::Heading(2));
    app.enter();
    app.set_style(PStyle::Bullet);
    app.insert("kedvenc könyv\nszínes ceruzák\n");
    app.set_style(PStyle::Normal);
    app.apply(|f| f.color = Some(0xC00000));
    app.insert("Jelentkezési határidő: május 15.");
    app.set_align(Align::Center);
    // Select a word to show the selection.
    app.anchor = Pos::new(2, 4);
    app.cur = Pos::new(2, 18);
    frames(&mut r, &mut app, 6);
    save(&r, out.join("writer.png"));
    std::fs::write(out.join("writer.pdf"), app.pdf_bytes(&r.ctx.clone())).unwrap();

    // The LibreOffice .odt sample (table, picture) with its banner.
    let bytes = std::fs::read(format!("{}/../../office/tests/fixtures/sample.odt", env!("CARGO_MANIFEST_DIR"))).unwrap();
    app.doc.dirty = false;
    app.load("Dokumentumok/beszámoló.odt", bytes);
    app.move_to(Pos::new(2, 6), false);
    frames(&mut r, &mut app, 6);
    save(&r, out.join("writer-odt.png"));

    // A table, with the find bar looking for "mese".
    app.doc.dirty = false;
    app.go_new();
    app.insert("Nyári programok a fiókkönyvtárakban");
    app.set_style(PStyle::Heading(1));
    app.enter();
    app.insert("Az alábbi táblázat a júliusi foglalkozásokat mutatja. A mesés délelőttökre előzetes jelentkezés szükséges.");
    app.enter();
    app.insert_table(4, 3);
    let rows = [
        ["Fiók", "Program", "Időpont"],
        ["Diósd", "Mesés délelőtt óvodásoknak", "július 7., 10:00"],
        ["Érd-Parkváros", "Kézműves foglalkozás", "július 9., 14:00"],
        ["Tárnok", "Felolvasóverseny és mesemondás", "július 14., 16:00"],
    ];
    for (i, row) in rows.iter().enumerate() {
        for cell in row {
            app.insert(cell);
            if i == 0 {
                let p = app.cur;
                app.anchor = Pos { off: 0, ..p };
                app.toggle(|f| f.bold, |f, v| f.bold = v);
                app.move_to(p, false);
            }
            if !(i == rows.len() - 1 && *cell == row[2]) {
                app.key(Key::Tab, Modifiers::NONE);
            }
        }
    }
    let end = app.doc.end();
    app.move_to(end, false);
    app.insert("Minden program ingyenes. ");
    app.apply(|f| f.font = Some("Times New Roman".into()));
    app.insert("Ez a mondat Times New Roman (Liberation Serif), ");
    app.toggle(|f| f.bold, |f, v| f.bold = v);
    app.insert("ez félkövér, ");
    app.toggle(|f| f.bold, |f, v| f.bold = v);
    app.apply(|f| f.font = Some("Courier New".into()));
    app.insert("ez Courier New.");
    app.open_find(false);
    app.find.as_mut().unwrap().query = "mese".into();
    app.move_to(Pos::default(), false);
    app.find_next(false);
    frames(&mut r, &mut app, 6);
    save(&r, out.join("writer-table.png"));
    std::fs::write(out.join("writer-table.pdf"), app.pdf_bytes(&r.ctx.clone())).unwrap();

    // Pages: a longer text, scrolled to the end of page 1, with a manual page break later.
    app.doc.dirty = false;
    app.find = None;
    app.go_new();
    app.insert("Éves beszámoló");
    app.set_style(PStyle::Title);
    app.enter();
    for i in 1..=20 {
        app.insert(&format!("{i}. A könyvtár az év során folyamatosan bővítette állományát, rendezvényeket szervezett, és új szolgáltatásokat vezetett be az olvasók kérésére. A fiókkönyvtárakban a nyitvatartás igazodott a helyi igényekhez."));
        app.enter();
        if i == 6 {
            app.insert("Rendezvények");
            app.set_style(PStyle::Heading(1));
            app.enter();
        }
    }
    app.key(Key::Enter, Modifiers::COMMAND);
    app.insert("Melléklet (kézi oldaltörés után)");
    app.set_style(PStyle::Heading(1));
    app.move_to(Pos::new(17, 40), false);
    frames(&mut r, &mut app, 8);
    save(&r, out.join("writer-pages.png"));
    std::fs::write(out.join("writer-pages.pdf"), app.pdf_bytes(&r.ctx.clone())).unwrap();
}
