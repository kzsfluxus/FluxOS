//! Renders the e-book reader natively to PNGs (FLUXOS_LANG=de for another language).
//! Usage: cargo run -p fluxos-books --example shot -- <out-dir>
use fluxos_books::epub::build::epub;
use fluxos_books::layout::Theme;
use fluxos_books::{image, Books, Panel};
use fluxos_egui::{sys, EguiApp, Renderer};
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

/// An invented cover: a colour field with a band.
fn cover(top: [u8; 3], band: [u8; 3]) -> Vec<u8> {
    let (w, h) = (200usize, 300usize);
    let mut px = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        for x in 0..w {
            let c = if (120..170).contains(&y) { band } else if (x / 10 + y / 10) % 7 == 0 { [top[0] / 2 + 60, top[1] / 2 + 60, top[2] / 2 + 60] } else { top };
            px.extend([c[0], c[1], c[2], 255]);
        }
    }
    image::encode_png(w, h, &px)
}

const TEXT: [&str; 6] = [
    "A városi könyvtár olvasóterme reggel kilenckor nyílt, de Vilma már fél kilenckor ott állt a kapu előtt. Ilyenkor a tér még csendes volt, csak a pékség felől szállt az illat, és a galambok sétáltak komótosan a padok között.",
    "Odabent a polcok hosszú sorokban álltak, mint egy régi erdő fái. Vilma szerette végigsimítani a gerinceket: az egyiken arany betűk, a másikon kopott vászon, a harmadikon csak egy kézzel írt szám.",
    "– Megint a kilences polc? – kérdezte a könyvtáros, és mosolyogva nyújtotta át a kulcsot. A kilences polc a raktár végében állt, oda csak az járt, aki tudta, mit keres.",
    "Vilma tudta. Három hete talált egy füzetet egy régi útikönyv lapjai között: valaki kézzel jegyezte fel benne a város elfeledett kertjeit, utcanévvel, házszámmal, és egy-egy rövid megjegyzéssel.",
    "Azóta minden reggel egy újabb kertet keresett meg. Volt, ahol már csak egy kerítés maradt, másutt viszont ugyanaz a diófa állt, amelyről a füzet írója negyven éve azt írta: „árnyéka nyáron a legjobb olvasóhely.”",
    "Aznap reggel a füzet utolsó oldalára lapozott. A bejegyzés rövidebb volt a többinél, és nem kertről szólt, hanem egy címről, amelyet Vilma nagyon is jól ismert: a könyvtár saját udvaráról.",
];

fn main() {
    let out = PathBuf::from(std::env::args().nth(1).unwrap_or_else(|| "build".into()));
    if let Ok(lang) = std::env::var("FLUXOS_LANG") {
        sys::test_put_system("settings.json", Some(format!("{{\"lang\": \"{lang}\"}}").as_bytes()));
    }
    let ch1: String = format!("<h1>Első fejezet<br/>A kilences polc</h1>{}", TEXT.iter().map(|p| format!("<p>{p}</p>")).collect::<String>())
        .replacen("könyvtár olvasóterme", "könyvtár<a epub:type=\"noteref\" href=\"#j1\"><sup>1</sup></a> olvasóterme", 1);
    let ch1 = ch1 + "<aside epub:type=\"footnote\" id=\"j1\"><p>A történet kitalált.</p></aside>";
    let ch2 = format!("<h1>Második fejezet<br/>Az udvar</h1><p>{}</p>", TEXT[4]);
    sys::test_put_shared("Könyvek/A kilences polc.epub", &epub("A kilences polc", "Mező Vilma", &[("1.xhtml", "Első fejezet", &ch1), ("2.xhtml", "Második fejezet", &ch2)], Some(&cover([46, 74, 98], [224, 190, 120]))));
    sys::test_put_shared("Könyvek/Kertek.epub", &epub("Elfeledett kertek", "Fodor Ágnes", &[("1.xhtml", "1", "<p>Kertek.</p>")], Some(&cover([86, 110, 64], [240, 230, 200]))));
    sys::test_put_shared("Könyvek/Esti mesék.epub", &epub("Esti mesék", "Szél Anna", &[("1.xhtml", "1", "<p>Mese.</p>")], Some(&cover([120, 60, 80], [250, 214, 120]))));
    sys::test_put_shared("Könyvek/Jegyzetek.epub", &epub("Jegyzetek a városról", "Kis Pál", &[("1.xhtml", "1", "<p>Jegyzet.</p>")], None));

    let ctx = fluxos_egui::new_context();
    let mut app = Books::new(&ctx);
    let mut r = Renderer::new(ctx, 1.0);
    for i in 0..6 {
        r.render(&mut app, (980, 700), i as f64 * 0.1, vec![], true);
    }
    // Some reading already done in one of them.
    if let Some(it) = app.shelf.find_mut("Könyvek/Kertek.epub") {
        it.percent = 37.0;
        it.opened_ms = 2.0;
    }
    for i in 6..9 {
        r.render(&mut app, (980, 700), i as f64 * 0.1, vec![], true);
    }
    save(&r, out.join("books-shelf.png"));

    app.open("Könyvek/A kilences polc.epub");
    app.settings.theme = Theme::Sepia;
    app.panel = Panel::Contents;
    for i in 9..14 {
        r.render(&mut app, (980, 700), i as f64 * 0.1, vec![], true);
    }
    save(&r, out.join("books.png"));
}
