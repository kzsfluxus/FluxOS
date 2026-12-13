//! Renders the file manager natively (stub files/) to PNGs for a visual check.
//! Usage: cargo run -p fluxos-files --example shot -- <out-dir>
use fluxos_egui::{sys, EguiApp, Renderer};
use fluxos_files::{FileManager, View};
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

fn sample_png() -> Vec<u8> {
    let (w, h) = (160u32, 100u32);
    let mut px = Vec::new();
    for y in 0..h {
        for x in 0..w {
            let sun = ((x as i32 - 110).pow(2) + (y as i32 - 35).pow(2)) < 300;
            let c = if sun { [255, 214, 90] } else if y > 70 { [50, 120, 60] } else { [90, 150 + (y / 2) as u8, 230] };
            px.extend_from_slice(&[c[0], c[1], c[2], 255]);
        }
    }
    let mut out = Vec::new();
    {
        let mut e = png::Encoder::new(&mut out, w, h);
        e.set_color(png::ColorType::Rgba);
        e.set_depth(png::BitDepth::Eight);
        e.write_header().unwrap().write_image_data(&px).unwrap();
    }
    out
}

fn main() {
    let out = PathBuf::from(std::env::args().nth(1).unwrap_or_else(|| "build".into()));
    // FLUXOS_LANG=de renders the shots in that language: it goes into the system settings, as on a drive.
    if let Ok(lang) = std::env::var("FLUXOS_LANG") {
        fluxos_egui::sys::test_put_system("settings.json", Some(format!("{{\"lang\": \"{lang}\"}}").as_bytes()));
    }
    sys::test_put_shared("Munka/levél Annának.txt", "Kedves Anna!\n\nKöszönöm a könyveket, jövő héten viszem vissza őket.\n\nÜdv,\nZsolt".as_bytes());
    sys::test_put_shared("Munka/költségvetés.ods", &[0; 18_000]);
    sys::test_put_shared("Munka/jelentés.docx", &[0; 245_000]);
    sys::test_put_shared("Képek/nyár.png", &sample_png());
    sys::test_put_shared("Képek/tél.jpg", &[0; 1_400_000]);
    sys::test_put_shared("jegyzet.md", b"# Teendok");
    sys::test_put_shared("bevásárlás.txt", "tej\nkenyér".as_bytes());

    let ctx = fluxos_egui::new_context();
    let mut app = FileManager::new(&ctx);
    let mut r = Renderer::new(ctx, 1.0);
    let frame = |r: &mut Renderer, app: &mut FileManager, n: usize| {
        for i in 0..n {
            r.render(app, (960, 560), i as f64 * 0.05, vec![], true);
        }
    };
    frame(&mut r, &mut app, 4);
    save(&r, out.join("files-root.png"));

    app.model.navigate("Munka");
    frame(&mut r, &mut app, 4);
    app.model.click("levél Annának.txt", false);
    frame(&mut r, &mut app, 4);
    save(&r, out.join("files-preview.png"));

    app.model.navigate("Képek");
    frame(&mut r, &mut app, 4);
    app.model.click("nyár.png", false);
    frame(&mut r, &mut app, 6);
    save(&r, out.join("files-image.png"));

    app.model.navigate("");
    app.view = View::Icons;
    frame(&mut r, &mut app, 4);
    app.model.click("jegyzet.md", false);
    app.model.trash_selection();
    frame(&mut r, &mut app, 4);
    save(&r, out.join("files-icons.png"));

    app.model.open_place(fluxos_files::model::Place::Trash);
    app.view = View::List;
    frame(&mut r, &mut app, 4);
    save(&r, out.join("files-trash.png"));

    // The computer's Downloads folder: first not attached, then attached (read-only).
    app.model.open_place(fluxos_files::model::Place::Downloads);
    frame(&mut r, &mut app, 4);
    save(&r, out.join("files-downloads-attach.png"));
    sys::test_put_shared("@downloads/olvasónapló-sablon.pdf", &[0; 84_000]);
    sys::test_put_shared("@downloads/nyári program.docx", &[0; 31_000]);
    sys::test_put_shared("@downloads/könyvtári kártya.jpg", &[0; 412_000]);
    sys::test_downloads_answer(0);
    app.model.attach_downloads();
    frame(&mut r, &mut app, 6);
    app.model.click("olvasónapló-sablon.pdf", false);
    frame(&mut r, &mut app, 4);
    save(&r, out.join("files-downloads.png"));

    // The vault: not made yet, then open with a few files.
    sys::test_vault(0);
    app.model.open_place(fluxos_files::model::Place::Vault);
    frame(&mut r, &mut app, 6);
    save(&r, out.join("files-vault-new.png"));
    sys::test_put_shared("@vault/Személyes/útlevél-másolat.pdf", &[0; 640_000]);
    sys::test_put_shared("@vault/jelszavak.txt", &[0; 2_100]);
    sys::test_put_shared("@vault/olvasói adatok 2026.xlsx", &[0; 48_000]);
    sys::test_vault(1);
    sys::test_vault_answer(0);
    app.model.vault_request(fluxos_files::model::VaultAction::Unlock);
    frame(&mut r, &mut app, 8);
    app.model.click("olvasói adatok 2026.xlsx", false);
    frame(&mut r, &mut app, 4);
    save(&r, out.join("files-vault.png"));
}
