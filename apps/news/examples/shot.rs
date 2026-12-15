//! Renders the news reader natively to PNGs (FLUXOS_LANG=de for another language).
//! Usage: cargo run -p fluxos-news --example shot -- <out-dir>
//! The feeds and articles are invented (no real outlet's name on made-up news).
use fluxos_egui::{sys, EguiApp, Renderer};
use fluxos_news::feed::{Entry, Parsed};
use fluxos_news::News;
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

fn entry(key: &str, title: &str, minutes_ago: f64, html: &str) -> Entry {
    Entry { key: key.into(), title: title.into(), link: format!("https://pelda.hu/{key}"), published: sys::now_ms() - minutes_ago * 60_000.0, html: html.into(), ..Entry::default() }
}

fn main() {
    let out = PathBuf::from(std::env::args().nth(1).unwrap_or_else(|| "build".into()));
    if let Ok(lang) = std::env::var("FLUXOS_LANG") {
        sys::test_put_system("settings.json", Some(format!("{{\"lang\": \"{lang}\"}}").as_bytes()));
    }
    let ctx = fluxos_egui::new_context();
    let mut app = News::new(&ctx);
    // Invented sources instead of the presets (nothing is downloaded here).
    for id in app.store.feeds.iter().map(|f| f.id).collect::<Vec<_>>() {
        app.store.remove_feed(id);
    }
    let now = sys::now_ms();
    let city = app.store.add_feed("https://varosi-hirek.pelda.hu/rss", "");
    let lib = app.store.add_feed("https://konyvtar.pelda.hu/feed/", "Kultúra");
    let mus = app.store.add_feed("https://zene.pelda.hu/atom.xml", "Kultúra");
    let tech = app.store.add_feed("https://tech.pelda.hu/rss", "");
    let body = "<p>A városi könyvtár <b>januártól</b> hosszabb nyitvatartással várja az olvasókat: hétköznap este nyolcig, szombaton délután háromig lehet kölcsönözni.</p>\
        <p>A változás a fiókkönyvtárakat is érinti. A részletes rend a könyvtár honlapján olvasható, a <a href=\"https://pelda.hu/rend\">nyitvatartási oldalon</a>.</p>\
        <h3>Új szolgáltatások</h3><ul><li>önkiszolgáló kölcsönzőpult a központban,</li><li>e-könyv-kölcsönzés a katalógusból,</li><li>csendes tanulószoba vizsgaidőszakban.</li></ul>\
        <blockquote><p>„Szeretnénk, ha munka után is be lehetne térni egy könyvért” — mondta az igazgató.</p></blockquote>";
    for (id, title, items) in [
        (city, "Városi Hírek", vec![entry("v1", "Hosszabb nyitvatartás a városi könyvtárban", 25.0, body), entry("v2", "Új buszjárat indul a lakótelep és a vasútállomás között", 80.0, "<p>Tavasztól óránként jár.</p>"), entry("v3", "Felújítják a főtéri szökőkutat", 60.0 * 20.0, "<p>A munka márciusban kezdődik.</p>")]),
        (lib, "Könyvtári Hírlevél", vec![entry("k1", "Olvasókör: a téli könyvajánló", 140.0, "<p>Csütörtökön este hatkor.</p>"), entry("k2", "Helytörténeti fotópályázat", 60.0 * 30.0, "<p>Beküldés január végéig.</p>")]),
        (mus, "Zenei Napló", vec![entry("z1", "Improvizációs est a művelődési házban", 200.0, "<p>Gitár, bőgő, dob.</p>"), entry("z2", "Lemezbörze szombaton", 60.0 * 50.0, "<p>Bakelit és CD.</p>")]),
        (tech, "Technika Ma", vec![entry("t1", "Mire jó egy hordozható operációs rendszer?", 330.0, "<p>Egy pendrive-on minden.</p>"), entry("t2", "Így készíts biztonsági mentést", 60.0 * 26.0, "<p>Lépésről lépésre.</p>")]),
    ] {
        app.store.merge(id, &Parsed { title: title.into(), site: String::new(), entries: items }, now);
    }
    app.store.toggle_star(mus, "z1");
    app.store.set_read(tech, "t2", true);
    app.store.set_read(lib, "k2", true);
    // Not a real refresh: as if the first one had just finished.
    let mut r = Renderer::new(ctx, 1.0);
    for i in 0..3 {
        r.render(&mut app, (1180, 720), i as f64 * 0.1, vec![], true);
    }
    // The first refresh found nothing here (no network in the shot): show it as if it had worked.
    app.errors.clear();
    app.network_problem = false;
    app.status = fluxos_egui::tf("{0} új cikk.", &[&9]);
    app.select(Some((city, "v1".into())));
    app.store.set_read(city, "v1", true);
    for i in 3..8 {
        r.render(&mut app, (1180, 720), i as f64 * 0.1, vec![], true);
    }
    save(&r, out.join("news.png"));
}
