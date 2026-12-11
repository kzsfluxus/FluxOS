//! Times the Dokumentum on a long document (100+ pages), natively.
//! Usage: cargo run --release -p fluxos-writer --example bench
use egui::{Event, Key, Modifiers};
use fluxos_egui::{EguiApp, Renderer};
use fluxos_writer::doc::{Doc, Edit, Fmt, PStyle, Pos};
use fluxos_writer::{docx, WriterApp};
use std::time::Instant;

const WORDS: [&str; 16] = [
    "könyvtár", "olvasó", "kölcsönzés", "állomány", "katalógus", "fiók", "rendezvény", "gyűjtemény", "szolgáltatás", "beiratkozás", "időszaki", "folyóirat", "helyismereti", "digitalizálás", "állományvédelem", "tájékoztatás",
];

fn sentence(seed: usize, n: usize) -> String {
    let mut s: String = (0..n).map(|k| WORDS[(seed * 7 + k * 3) % WORDS.len()]).collect::<Vec<_>>().join(" ");
    s.push('.');
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or(s)
}

fn build() -> Doc {
    let mut d = Doc::new();
    let f = Fmt::default();
    let mut p = Pos::default();
    for i in 0..1500 {
        if i % 25 == 0 {
            let q = d.replace(p, p, &format!("{}. fejezet", i / 25 + 1), &f, Edit::Other);
            d.set_paras(q, q, |p| p.style = PStyle::Heading(1));
            p = d.replace(q, q, "\n", &f, Edit::Other);
            d.set_paras(p, p, |p| p.style = PStyle::Normal);
        }
        let text = (0..3).map(|k| sentence(i + k, 12)).collect::<Vec<_>>().join(" ");
        let q = d.replace(p, p, &text, &f, Edit::Other);
        d.format(Pos { off: 0, ..q }, Pos { off: 8, ..q }, |f| f.bold = true);
        if i % 10 == 3 {
            d.set_paras(q, q, |p| p.style = PStyle::Bullet);
        }
        p = d.replace(q, q, "\n", &f, Edit::Other);
        d.set_paras(p, p, |p| p.style = PStyle::Normal);
        if i % 60 == 30 {
            let c = d.insert_table(p, 4, 3).unwrap();
            let mut at = c;
            for k in 0..12 {
                let q = d.replace(at, at, &sentence(k, 3), &f, Edit::Other);
                at = d.next_cell(q, false).map(|(_, b)| b).unwrap_or(q);
                if k == 11 {
                    break;
                }
            }
            p = d.end();
        }
    }
    d
}

fn time<T>(label: &str, f: impl FnOnce() -> T) -> T {
    let t = Instant::now();
    let r = f();
    println!("{label:<44} {:>8.1} ms", t.elapsed().as_secs_f64() * 1000.0);
    r
}

fn main() {
    let doc = time("build (1500 paragraphs, 25 tables)", build);
    let bytes = time(".docx write", || docx::write(&doc));
    println!("{:<44} {:>8} KB", ".docx size", bytes.len() / 1024);
    let ctx = fluxos_egui::new_context();
    let mut app = WriterApp::new(&ctx);
    time(".docx read", || app.load("hosszú.docx", bytes.clone()));
    let mut r = Renderer::new(ctx, 1.0);
    let size = (1060, 720);
    let mut t = 0.0;
    let mut frame = |r: &mut Renderer, app: &mut WriterApp, ev: Vec<Event>| {
        t += 0.016;
        r.render(app, size, t, ev, true);
    };
    time("first frame (layout, fonts)", || frame(&mut r, &mut app, vec![]));
    time("second frame", || frame(&mut r, &mut app, vec![]));
    let n = 20;
    let s = Instant::now();
    for _ in 0..n {
        frame(&mut r, &mut app, vec![]);
    }
    println!("{:<44} {:>8.1} ms", "steady frame (avg of 20)", s.elapsed().as_secs_f64() * 1000.0 / n as f64);
    let s = Instant::now();
    for _ in 0..n {
        frame(&mut r, &mut app, vec![Event::Text("x".into())]);
    }
    println!("{:<44} {:>8.1} ms", "typing at the start: frame (avg of 20)", s.elapsed().as_secs_f64() * 1000.0 / n as f64);
    frame(&mut r, &mut app, vec![Event::Key { key: Key::End, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::COMMAND }]);
    let s = Instant::now();
    for _ in 0..n {
        frame(&mut r, &mut app, vec![Event::Text("y".into())]);
    }
    println!("{:<44} {:>8.1} ms", "typing at the end: frame (avg of 20)", s.elapsed().as_secs_f64() * 1000.0 / n as f64);
    println!("{:<44} {:>8}", "pages", app.status_pages());
    // The harness itself (software rasterizing the window): an empty document.
    let mut empty = WriterApp::new(&egui::Context::default());
    let ctx2 = fluxos_egui::new_context();
    let mut r2 = Renderer::new(ctx2, 1.0);
    for k in 0..3 {
        r2.render(&mut empty, size, k as f64 * 0.016, vec![], true);
    }
    let s = Instant::now();
    for k in 0..n {
        r2.render(&mut empty, size, 1.0 + k as f64 * 0.016, vec![], true);
    }
    println!("{:<44} {:>8.1} ms", "empty document frame (harness baseline)", s.elapsed().as_secs_f64() * 1000.0 / n as f64);
    // The same screen of text, but a one-page document: does length matter?
    let mut short = WriterApp::new(&egui::Context::default());
    let first: Vec<_> = app.doc.blocks.iter().take(14).cloned().collect();
    short.doc = Doc::from_blocks(first);
    for k in 0..3 {
        r2.render(&mut short, size, 2.0 + k as f64 * 0.016, vec![], true);
    }
    let s = Instant::now();
    for k in 0..n {
        r2.render(&mut short, size, 3.0 + k as f64 * 0.016, vec![], true);
    }
    println!("{:<44} {:>8.1} ms", "one-page document frame (same screen)", s.elapsed().as_secs_f64() * 1000.0 / n as f64);
    // The app's own share of a typing frame: insert + layout, without painting.
    let s = Instant::now();
    for _ in 0..n {
        app.insert("z");
        app.layout_for_bench(&r.ctx);
    }
    println!("{:<44} {:>8.1} ms", "typing: edit + layout only (avg of 20)", s.elapsed().as_secs_f64() * 1000.0 / n as f64);
    let s = Instant::now();
    for _ in 0..n {
        app.layout_for_bench(&r.ctx);
    }
    println!("{:<44} {:>8.3} ms", "unchanged: layout only (avg of 20)", s.elapsed().as_secs_f64() * 1000.0 / n as f64);
    time("find all \"könyvtár\"", || app.doc.find_all("könyvtár").len());
    time("word count (full; at most every 0.4 s while typing)", || app.counts());
}
