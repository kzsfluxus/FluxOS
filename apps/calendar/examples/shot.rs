//! Renders Naptár natively to PNGs for a visual check.
//! Usage: cargo run -p fluxos-calendar --example shot -- <out-dir>
use fluxos_calendar::events::{Event, Freq, Repeat};
use fluxos_calendar::{Calendar, EditForm, View};
use fluxos_egui::time::Date;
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
    // FLUXOS_LANG=de renders the shots in that language: it goes into the system settings, as on a drive.
    if let Ok(lang) = std::env::var("FLUXOS_LANG") {
        fluxos_egui::sys::test_put_system("settings.json", Some(format!("{{\"lang\": \"{lang}\"}}").as_bytes()));
    }
    let ctx = fluxos_egui::new_context();
    let mut app = Calendar::new(&ctx);
    let d = |day| Date::new(2026, 12, day);
    let timed = |day, h, m, end: (u32, u32), text: &str| {
        let mut e = Event::new(d(day), Some((h, m)), text);
        e.end = Some(end);
        e
    };
    let mut coffee = timed(7, 9, 15, (9, 45), "Kávé Norbival");
    coffee.repeat = Some(Repeat::new(Freq::Weekly));
    coffee.remind = Some(15);
    for e in [
        coffee,
        timed(10, 14, 0, (15, 30), "Koha meeting"),
        timed(10, 14, 30, (16, 0), "Fiókkönyvtár leltár"),
        timed(11, 11, 0, (12, 0), "Beszerzés"),
        timed(12, 18, 0, (20, 0), "Gitárpróba"),
        Event::new(d(9), None, "Hírlevél"),
        Event::new(d(31), Some((20, 0)), "Szilveszter"),
    ] {
        app.store.put(e);
    }
    app.select(d(10));
    let mut r = Renderer::new(ctx, 1.0);
    let frames = |r: &mut Renderer, app: &mut Calendar, n: usize| {
        for i in 0..n {
            r.render(app, (980, 620), i as f64 * 0.05, vec![], true);
        }
    };
    frames(&mut r, &mut app, 6);
    save(&r, out.join("calendar.png"));
    app.view = View::Week;
    frames(&mut r, &mut app, 6);
    save(&r, out.join("calendar-week.png"));
    let i = app.store.events.iter().position(|e| e.text == "Kávé Norbival").unwrap();
    app.edit_event(i, d(10));
    let _ = EditForm::new_on;
    frames(&mut r, &mut app, 12);
    save(&r, out.join("calendar-edit.png"));
}
