//! Renders the Search app natively to a PNG (FLUXOS_LANG=de for another language).
//! Usage: cargo run -p fluxos-search --example shot -- <out-dir>
use fluxos_egui::{sys, EguiApp, Renderer};
use fluxos_search::Search;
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
    sys::test_put_shared("Munka/levél Annának.txt", "Kedves Anna!\n\nKöszönöm a könyveket, jövő héten viszem vissza őket.\n\nÜdv,\nZsolt".as_bytes());
    sys::test_put_shared("Jegyzetek/Olvasnivaló.md", "# Olvasnivaló\n\n- Szabó Magda: Az ajtó (könyvtári példány)\n- Kertész Imre: Sorstalanság\n- Könyvklub: január 15.".as_bytes());
    sys::test_put_shared("Munka/Könyvtári beszerzés 2027.csv", "Cím;Szerző;Ár\nA Pál utcai fiúk;Molnár Ferenc;3490\nEgri csillagok;Gárdonyi Géza;4290".as_bytes());
    sys::test_put_shared("Képek/könyvespolc.png", b"\x89PNG");
    sys::test_put_shared("Munka/Napirend.txt", "Hétfő: értekezlet\nKedd: könyvtárlátogatás az iskolával".as_bytes());
    let ctx = fluxos_egui::new_context();
    let mut app = Search::new(&ctx);
    while app.busy() {
        app.step();
    }
    app.query = "könyv".into();
    let mut r = Renderer::new(ctx, 1.0);
    for i in 0..4 {
        r.render(&mut app, (780, 540), i as f64 * 0.1, vec![], true);
    }
    save(&r, out.join("search.png"));
}
