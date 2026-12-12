//! Renders Fotó natively (stub files/) to PNGs for a visual check.
//! Usage: cargo run -p fluxos-photo --example shot -- <out-dir>
use fluxos_egui::{sys, EguiApp, Renderer};
use fluxos_photo::image::{encode_png, Image};
use fluxos_photo::model::{CropRect, Tool};
use fluxos_photo::PhotoApp;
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

/// A sunset-like test picture: sky gradient, sun, hills.
fn picture(w: u32, h: u32) -> Image {
    let mut img = Image::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let (fx, fy) = (x as f32 / w as f32, y as f32 / h as f32);
            let hill = 0.70 + 0.08 * (fx * 7.0).sin() + 0.05 * (fx * 13.0 + 1.0).cos();
            let (dx, dy) = (fx - 0.68, fy - 0.42);
            let sun = (dx * dx * 2.4 + dy * dy) < 0.006;
            let c = if fy > hill {
                [30 + (40.0 * fx) as u8, 70, 50, 255]
            } else if sun {
                [255, 225, 140, 255]
            } else {
                [(250.0 - 120.0 * (1.0 - fy)) as u8, (90.0 + 80.0 * fy) as u8, (170.0 - 60.0 * fy) as u8, 255]
            };
            let i = ((y * w + x) * 4) as usize;
            img.px[i..i + 4].copy_from_slice(&c);
        }
    }
    img
}

fn main() {
    let out = PathBuf::from(std::env::args().nth(1).unwrap_or_else(|| "build".into()));
    // FLUXOS_LANG=de renders the shots in that language: it goes into the system settings, as on a drive.
    if let Ok(lang) = std::env::var("FLUXOS_LANG") {
        fluxos_egui::sys::test_put_system("settings.json", Some(format!("{{\"lang\": \"{lang}\"}}").as_bytes()));
    }
    let png_bytes = encode_png(&picture(1200, 800)).unwrap();
    sys::test_put_shared("Képek/Naplemente Diósdon.png", &png_bytes);
    sys::test_put_shared("Képek/Könyvtár bejárat.png", &encode_png(&picture(300, 400)).unwrap());

    let ctx = fluxos_egui::new_context();
    let mut app = PhotoApp::new(&ctx);
    let mut r = Renderer::new(ctx, 1.0);
    let frames = |r: &mut Renderer, app: &mut PhotoApp, n: usize| {
        for i in 0..n {
            r.render(app, (960, 600), i as f64 * 0.05, vec![], true);
        }
    };
    frames(&mut r, &mut app, 8);
    app.open_file("Képek/Naplemente Diósdon.png".into());
    frames(&mut r, &mut app, 6);
    save(&r, out.join("photo.png"));
    app.lib.set_adjust(25, 30);
    app.cropping = Some(Some(CropRect::from_corners((0.45, 0.15), (0.92, 0.75))));
    frames(&mut r, &mut app, 3);
    save(&r, out.join("photo-edited.png"));
    app.cropping = None;
    app.lib.apply(Tool::Invert);
    app.lib.request_open("Képek/Könyvtár bejárat.png");
    frames(&mut r, &mut app, 12);
    save(&r, out.join("photo-confirm.png"));
}
