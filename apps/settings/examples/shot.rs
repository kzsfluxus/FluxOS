//! Renders the settings app natively to PNGs (each language, each page).
//! Usage: cargo run -p fluxos-settings --example shot -- <out-dir>
use fluxos_egui::i18n::{self, Lang};
use fluxos_egui::{EguiApp, Renderer};
use fluxos_settings::{Page, SettingsApp};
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
    // FLUXOS_LANG=en renders the language page and the backup page in that language (for the handbook).
    if let Some(lang) = std::env::var("FLUXOS_LANG").ok().and_then(|l| Lang::from_code(&l)) {
        let restored = match lang {
            Lang::Hu => "Visszaállítás",
            Lang::En => "Restored",
            Lang::De => "Wiederhergestellt",
            Lang::Fr => "Restauré",
        };
        for (page, name) in [(Page::Language, "settings.png"), (Page::Notifications, "settings-notify.png"), (Page::Vault, "settings-vault.png"), (Page::Backup, "settings-backup.png"), (Page::Network, "settings-internet.png")] {
            if page == Page::Network {
                // The sites the news reader was allowed to read (as after its first refresh).
                fluxos_sdk::sys::test_put_system("settings.json", Some(format!("{{\"lang\": \"{}\", \"net_sites\": \"news=24.hu,hang.hu,telex.hu,www.valaszonline.hu\"}}", lang.code()).as_bytes()));
            }
            let ctx = fluxos_egui::new_context();
            let mut app = SettingsApp::new(&ctx);
            i18n::set_lang(lang);
            app.page = page;
            if page == Page::Backup {
                fluxos_sdk::sys::test_restore_answer(Some(&format!("{restored} 2026-12-13\n24\ncalendar,editor\nwriter")));
                app.start_restore();
                while app.poll_backup() {}
            }
            let mut r = Renderer::new(ctx, 1.0);
            for i in 0..4 {
                r.render(&mut app, (640, 460), i as f64 * 0.1, vec![], true);
            }
            save(&r, out.join(name));
        }
        return;
    }
    for (lang, page) in [(Lang::Hu, Page::Language), (Lang::En, Page::Size), (Lang::De, Page::About), (Lang::Fr, Page::Language)] {
        let ctx = fluxos_egui::new_context();
        let mut app = SettingsApp::new(&ctx);
        i18n::set_lang(lang);
        app.page = page;
        if page == Page::About {
            app.open_licence = Some("fonts/Liberation-LICENSE.txt".into());
        }
        let mut r = Renderer::new(ctx, 1.0);
        for i in 0..4 {
            r.render(&mut app, (640, 460), i as f64 * 0.1, vec![], true);
        }
        save(&r, out.join(format!("settings-{}.png", lang.code())));
    }
    // The backup page after a restore, in Hungarian and German.
    for lang in [Lang::Hu, Lang::De] {
        let ctx = fluxos_egui::new_context();
        let mut app = SettingsApp::new(&ctx);
        i18n::set_lang(lang);
        app.page = Page::Backup;
        fluxos_sdk::sys::test_restore_answer(Some(&format!("{} 2026-12-13\n24\ncalendar,editor\nwriter", if lang == Lang::Hu { "Visszaállítás" } else { "Wiederhergestellt" })));
        app.start_restore();
        while app.poll_backup() {}
        let mut r = Renderer::new(ctx, 1.0);
        for i in 0..4 {
            r.render(&mut app, (640, 460), i as f64 * 0.1, vec![], true);
        }
        save(&r, out.join(format!("settings-backup-{}.png", lang.code())));
    }
}
