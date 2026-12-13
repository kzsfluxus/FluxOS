//! Renders the To-do app natively to PNGs (FLUXOS_LANG=de for another language).
//! Usage: cargo run -p fluxos-todo --example shot -- <out-dir>
use fluxos_egui::time::Date;
use fluxos_egui::{sys, EguiApp, Renderer};
use fluxos_todo::model::View;
use fluxos_todo::Todo;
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
    let ctx = fluxos_egui::new_context();
    let mut app = Todo::new(&ctx);
    let today = Todo::today();
    let work = app.store.lists[0].id;
    app.rename_list(work, "Könyvtár");
    let home = app.add_list("Otthon").unwrap();
    let add = |app: &mut Todo, list: u32, title: &str, due: Option<Date>, time: Option<u32>, important: bool, remind: Option<u32>| {
        let id = app.store.add_item(list, title, due, 0.0);
        let i = app.store.item_mut(id).unwrap();
        i.time = time;
        i.important = important;
        i.remind = remind;
        id
    };
    add(&mut app, work, "Leltári jegyzék lezárása", Some(today.add_days(-1)), None, true, None);
    let meeting = add(&mut app, work, "Olvasókör: januári könyv kiválasztása", Some(today), Some(15 * 60), false, Some(60));
    app.store.item_mut(meeting).unwrap().note = "Javaslatok: Szabó Magda, Az ajtó; Kertész Imre, Sorstalanság.".into();
    add(&mut app, work, "Könyvtárközi kérések visszaküldése", Some(today), None, false, None);
    add(&mut app, work, "Gyerekfoglalkozás előkészítése", Some(today.add_days(2)), Some(10 * 60), false, Some(1440));
    add(&mut app, home, "Ajándékok becsomagolása", Some(today.add_days(4)), None, true, None);
    add(&mut app, home, "Porszívózás", None, None, false, None);
    let done = add(&mut app, work, "Heti statisztika", Some(today.add_days(-2)), None, false, None);
    app.store.set_done(done, true, 1.0);
    app.view = View::Today;
    app.select(Some(meeting));
    let mut r = Renderer::new(ctx, 1.0);
    for i in 0..4 {
        r.render(&mut app, (920, 600), i as f64 * 0.1, vec![], true);
    }
    save(&r, out.join("todo.png"));
}
