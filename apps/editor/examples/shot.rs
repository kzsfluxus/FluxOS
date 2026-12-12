//! Renders Jegyzet natively (stub files/) to PNGs for a visual check.
//! Usage: cargo run -p fluxos-editor --example shot -- <out-dir>
use fluxos_editor::Editor;
use fluxos_egui::{data, sys, EguiApp, Renderer};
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
    sys::test_put_shared("Jegyzetek/Bevásárlás.txt", "tej\nkenyér\nalma\nvaj".as_bytes());
    sys::test_put_shared(
        "Jegyzetek/FluxOS ötletek.md",
        "# FluxOS ötletek\n\n- Fájlkezelő: behúzás a gépről a files/ mappába\n- Naptár: .ics import/export, magyar ünnepnapok\n- Fotó: EXIF-tájolás, vágás, átméretezés\n- Office: odt/docx részhalmaz\n\nÁrvíztűrő tükörfúrógép — ŐŰ őű\n".as_bytes(),
    );
    data::write("régi jegyzet.txt", "Ez még a v1-es Jegyzetben készült.".as_bytes()).unwrap();

    let ctx = fluxos_egui::new_context();
    let mut app = Editor::new(&ctx);
    let mut r = Renderer::new(ctx, 1.0);
    let frames = |r: &mut Renderer, app: &mut Editor, n: usize| {
        for i in 0..n {
            r.render(app, (900, 560), i as f64 * 0.05, vec![], true);
        }
    };
    frames(&mut r, &mut app, 8);
    app.notes.open("Jegyzetek/FluxOS ötletek.md");
    frames(&mut r, &mut app, 6);
    app.notes.open("Jegyzetek/Bevásárlás.txt");
    frames(&mut r, &mut app, 4);
    app.notes.activate(app.notes.docs.iter().position(|d| d.name() == "FluxOS ötletek.md").unwrap());
    frames(&mut r, &mut app, 4);
    save(&r, out.join("editor.png"));
    app.open_find();
    app.notes.doc_mut().unwrap().text.push_str("\nÚj sor gépelve.");
    frames(&mut r, &mut app, 4);
    save(&r, out.join("editor-find.png"));
}
