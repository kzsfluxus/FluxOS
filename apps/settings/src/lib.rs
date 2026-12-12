//! Beállítások — the FluxOS settings app: interface language, interface size,
//! and an about page with the licences of what is on the drive.
//!
//! Settings are changed through the host (`settings_set`, needs the
//! `system:settings` permission); the host checks the value, writes
//! `system/settings.json` and tells every app, this one included.

use egui::{RichText, ScrollArea};
use fluxos_egui::i18n::{self, Catalog, Lang};
use fluxos_egui::theme::{self, palette};
use fluxos_egui::{sys, t, tf, EguiApp};
use fluxos_sdk::settings::{self, Value};

pub const CATALOGS: [Catalog; 3] = [
    Catalog { lang: Lang::En, text: include_str!("../lang/en.txt") },
    Catalog { lang: Lang::De, text: include_str!("../lang/de.txt") },
    Catalog { lang: Lang::Fr, text: include_str!("../lang/fr.txt") },
];

/// Interface sizes offered (percent).
pub const ZOOMS: [u32; 5] = [90, 100, 115, 130, 150];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Language,
    Size,
    About,
}

pub struct SettingsApp {
    pub page: Page,
    pub status: String,
    status_error: bool,
    /// Licence files on the drive (system/…-LICENSE.txt) and the one shown.
    licences: Vec<String>,
    pub open_licence: Option<String>,
    last_title: String,
}

impl SettingsApp {
    /// The zoom in the settings file (1.0 if unset).
    pub fn zoom() -> f32 {
        settings::read()
            .into_iter()
            .find_map(|(k, v)| match (k.as_str(), v) {
                ("zoom", Value::Num(z)) => Some(z as f32),
                _ => None,
            })
            .unwrap_or(1.0)
    }

    fn report(&mut self, code: i32) {
        match code {
            0 => {
                self.status.clear();
                self.status_error = false;
            }
            -3 => {
                self.status = t("Ez az app nem kapott engedélyt a beállítások módosítására. Indítsd újra, és engedélyezd.").into();
                self.status_error = true;
            }
            _ => {
                self.status = tf("A beállítás nem sikerült (hibakód: {0}).", &[&code]);
                self.status_error = true;
            }
        }
    }

    pub fn set_lang(&mut self, l: Lang) {
        let code = settings::set("lang", Value::Text(l.code().into()));
        self.report(code);
    }

    pub fn set_zoom(&mut self, percent: u32) {
        let code = settings::set("zoom", Value::Num(percent as f64 / 100.0));
        self.report(code);
    }

    fn language_page(&mut self, ui: &mut egui::Ui) {
        ui.heading(t("Nyelv"));
        ui.label(RichText::new(t("A FluxOS és az appok felületének nyelve. Azonnal érvényes, a nyitott appokban is.")).color(palette::MUTED));
        ui.add_space(10.0);
        let cur = i18n::lang();
        for l in Lang::ALL {
            if ui.add(egui::RadioButton::new(cur == l, RichText::new(l.native_name()).size(16.0))).clicked() && cur != l {
                self.set_lang(l);
            }
            ui.add_space(4.0);
        }
        ui.add_space(10.0);
        ui.label(RichText::new(t("A dokumentumok tartalma és a fájlformátumok nem változnak.")).size(theme::SMALL).color(palette::MUTED));
    }

    fn size_page(&mut self, ui: &mut egui::Ui) {
        ui.heading(t("Felület mérete"));
        ui.label(RichText::new(t("Nagyobb betűk és gombok minden appban, például gyengénlátó olvasóknak.")).color(palette::MUTED));
        ui.add_space(10.0);
        let cur = (Self::zoom() * 100.0).round() as u32;
        ui.horizontal_wrapped(|ui| {
            for z in ZOOMS {
                let label = if z == 100 { tf("{0} % (alap)", &[&z]) } else { tf("{0} %", &[&z]) };
                if ui.add(egui::Button::new(label).selected(cur == z)).clicked() && cur != z {
                    self.set_zoom(z);
                }
            }
        });
        ui.add_space(14.0);
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.label(RichText::new(t("Minta")).strong());
            ui.label(t("Árvíztűrő tükörfúrógép — így néz ki a szöveg ebben a méretben."));
        });
    }

    fn about_page(&mut self, ui: &mut egui::Ui) {
        ui.heading("FluxOS");
        ui.label(tf("Verzió: {0}", &[&env!("CARGO_PKG_VERSION")]));
        ui.label(RichText::new(t("Böngészőben futó, hordozható rendszer saját alkalmazásokkal. Nyílt forráskódú (MIT-licenc).")).color(palette::MUTED));
        ui.add_space(12.0);
        ui.label(RichText::new(t("A meghajtón lévő betűkészletek licencei")).strong());
        for name in self.licences.clone() {
            let shown = self.open_licence.as_deref() == Some(&name);
            let title = name.trim_start_matches("fonts/").trim_end_matches("-LICENSE.txt").to_string();
            if ui.add(egui::Button::new(title).selected(shown)).clicked() {
                self.open_licence = if shown { None } else { Some(name.clone()) };
            }
        }
        if let Some(name) = &self.open_licence {
            let text = sys::system_read(name).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
            ui.add_space(6.0);
            ScrollArea::vertical().id_salt("licence").max_height(ui.available_height() - 8.0).show(ui, |ui| {
                ui.label(RichText::new(text).monospace().size(theme::SMALL));
            });
        }
    }
}

impl EguiApp for SettingsApp {
    fn new(_ctx: &egui::Context) -> Self {
        i18n::register(&CATALOGS);
        let licences = sys::system_list().lines().filter(|p| p.ends_with("-LICENSE.txt")).map(str::to_string).collect();
        SettingsApp { page: Page::Language, status: String::new(), status_error: false, licences, open_licence: None, last_title: String::new() }
    }

    fn ui(&mut self, ui: &mut egui::Ui) {
        if self.last_title != t("Beállítások") {
            self.last_title = t("Beállítások").to_string();
            sys::set_title(&self.last_title);
        }
        egui::Panel::left("settings-pages").resizable(false).exact_size(170.0).show(ui, |ui| {
            ui.add_space(8.0);
            for (p, label) in [(Page::Language, t("Nyelv")), (Page::Size, t("Felület mérete")), (Page::About, t("Névjegy"))] {
                if ui.add_sized([150.0, 30.0], egui::Button::selectable(self.page == p, label)).clicked() {
                    self.page = p;
                }
            }
        });
        if !self.status.is_empty() {
            egui::Panel::bottom("settings-status").show(ui, |ui| {
                let color = if self.status_error { palette::DANGER } else { palette::MUTED };
                ui.label(RichText::new(&self.status).color(color));
            });
        }
        egui::CentralPanel::default().show(ui, |ui| match self.page {
            Page::Language => self.language_page(ui),
            Page::Size => self.size_page(ui),
            Page::About => self.about_page(ui),
        });
    }

    fn settings_changed(&mut self) {
        self.status.clear();
    }
}

fluxos_egui::egui_app!(SettingsApp);

#[cfg(test)]
mod tests {
    use super::*;
    use fluxos_sdk::sys as raw;

    #[test]
    fn every_text_is_translated() {
        let problems = i18n::check(std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/src")), &CATALOGS);
        assert!(problems.is_empty(), "{problems:#?}");
    }

    #[test]
    fn language_and_zoom_go_through_the_host() {
        raw::test_put_system("settings.json", None);
        let ctx = egui::Context::default();
        let mut a = SettingsApp::new(&ctx);
        a.set_lang(Lang::De);
        a.set_zoom(130);
        assert!(a.status.is_empty());
        let s = settings::read();
        assert!(s.contains(&("lang".into(), Value::Text("de".into()))) && s.contains(&("zoom".into(), Value::Num(1.3))), "{s:?}");
        // The host then sends SETTINGS_CHANGED; the SDK switches.
        fluxos_egui::apply_settings(&ctx);
        let mut out = ctx.run_ui(egui::RawInput::default(), |_| {}); // zoom changes apply from the next pass
        out.textures_delta.clear();
        assert_eq!((i18n::lang(), ctx.zoom_factor()), (Lang::De, 1.3));
        assert_eq!(t("Nyelv"), "Sprache");
        assert_eq!(SettingsApp::zoom(), 1.3);
        // Without the permission: a clear message, nothing changes.
        raw::test_settings_denied(true);
        a.set_lang(Lang::Fr);
        assert!(a.status_error && a.status.contains("darf die Einstellungen nicht"), "{}", a.status);
        raw::test_settings_denied(false);
        assert_eq!(settings::read()[0].1, Value::Text("de".into()));
        assert!(a.licences.iter().any(|l| l == "fonts/Liberation-LICENSE.txt"), "{:?}", a.licences);
        raw::test_put_system("settings.json", None);
        i18n::set_lang(Lang::Hu);
    }
}
