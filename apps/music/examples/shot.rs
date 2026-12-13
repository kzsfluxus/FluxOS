//! Renders the music player natively to PNGs (FLUXOS_LANG=de for another language).
//! Usage: cargo run -p fluxos-music --example shot -- <out-dir>
use fluxos_egui::{audio, sys, EguiApp, Renderer};
use fluxos_music::tags::build::id3v23;
use fluxos_music::Music;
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

/// An invented cover: warm bands and a sun.
fn cover() -> Vec<u8> {
    let n = 300usize;
    let mut px = Vec::with_capacity(n * n * 4);
    for y in 0..n {
        for x in 0..n {
            let (fx, fy) = (x as f32 / n as f32, y as f32 / n as f32);
            let sun = ((fx - 0.62).powi(2) + (fy - 0.38).powi(2)).sqrt() < 0.14;
            let band = (fy * 6.0) as u32;
            let (r, g, b) = if sun {
                (250, 214, 120)
            } else if fy > 0.62 {
                let w = (0.5 + 0.5 * (fx * 18.0 + fy * 40.0).sin()) * 30.0;
                (30 + w as u8, 60 + w as u8, 90 + w as u8)
            } else {
                (200 - band as u8 * 18, 110 - band as u8 * 10, 90 + band as u8 * 12)
            };
            px.extend([r, g, b, 255]);
        }
    }
    let mut out = Vec::new();
    let mut e = png::Encoder::new(&mut out, n as u32, n as u32);
    e.set_color(png::ColorType::Rgba);
    e.write_header().unwrap().write_image_data(&px).unwrap();
    out
}

fn text(s: &str) -> Vec<u8> {
    [&[3u8][..], s.as_bytes()].concat()
}

fn main() {
    let out = PathBuf::from(std::env::args().nth(1).unwrap_or_else(|| "build".into()));
    if let Ok(lang) = std::env::var("FLUXOS_LANG") {
        sys::test_put_system("settings.json", Some(format!("{{\"lang\": \"{lang}\"}}").as_bytes()));
    }
    let pic = cover();
    let mut apic = vec![0u8];
    apic.extend(b"image/png\0\x03\0");
    apic.extend(&pic);
    let songs: [(&str, &str, &str, u32); 9] = [
        ("Nyári este", "Tóparti Zenekar", "Partról nézve", 1),
        ("Hullámok", "Tóparti Zenekar", "Partról nézve", 2),
        ("Napszállta", "Tóparti Zenekar", "Partról nézve", 3),
        ("Csónakdal", "Tóparti Zenekar", "Partról nézve", 4),
        ("Esti busz", "Ködös Reggel", "Városi napló", 1),
        ("Könyvtári csend", "Ködös Reggel", "Városi napló", 2),
        ("Villamos", "Ködös Reggel", "Városi napló", 3),
        ("Altató", "Szél Anna", "Dalok gyerekeknek", 1),
        ("Hóesés", "Szél Anna", "Dalok gyerekeknek", 2),
    ];
    for (i, (t, a, al, n)) in songs.iter().enumerate() {
        let track = format!("{n}");
        let mut frames: Vec<(&str, Vec<u8>)> = vec![("TIT2", text(t)), ("TPE1", text(a)), ("TALB", text(al)), ("TRCK", text(&track))];
        if i < 4 {
            frames.push(("APIC", apic.clone()));
        }
        let refs: Vec<(&str, &[u8])> = frames.iter().map(|(id, d)| (*id, d.as_slice())).collect();
        sys::test_put_shared(&format!("Zene/{a}/{n:02} {t}.mp3"), &id3v23(&refs));
    }
    let ctx = fluxos_egui::new_context();
    let mut app = Music::new(&ctx);
    let mut r = Renderer::new(ctx, 1.0);
    for i in 0..4 {
        r.render(&mut app, (1000, 620), i as f64 * 0.1, vec![], true);
    }
    app.play_from("Zene/Tóparti Zenekar/02 Hullámok.mp3");
    audio::on_event(1, 247_000, 0);
    audio::on_event(2, 0, 0);
    audio::on_event(4, 83_000, 247_000);
    app.queue.repeat = fluxos_music::queue::Repeat::All;
    app.selected = Some("Zene/Ködös Reggel/02 Könyvtári csend.mp3".into());
    for i in 4..10 {
        r.render(&mut app, (1000, 620), i as f64 * 0.1, vec![], true);
    }
    save(&r, out.join("music.png"));
}
