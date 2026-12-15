//! Beállítások — the FluxOS settings app: interface language, interface size,
//! backup and restore of the whole drive, and an about page with the licences
//! of what is on the drive.
//!
//! Settings are changed through the host (`settings_set`, needs the
//! `system:settings` permission); the host checks the value, writes
//! `system/settings.json` and tells every app, this one included. Backup and
//! restore are done by the host too (`system:backup`): this app only asks.

use egui::{RichText, ScrollArea};
use fluxos_egui::i18n::{self, Catalog, Lang};
use fluxos_egui::theme::{self, palette};
use fluxos_egui::{sys, t, tf, EguiApp};
use fluxos_sdk::files::{self, Backup, Error, Pending, Restore};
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
    Notifications,
    Vault,
    Network,
    Backup,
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
    backing_up: Option<Pending<Backup>>,
    restoring: Option<Pending<Restore>>,
    /// What the last backup or restore did (shown on the Backup page).
    pub backup_result: String,
    /// The proxy address being typed (Network page).
    pub proxy_edit: Option<String>,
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

    pub fn busy(&self) -> bool {
        self.backing_up.is_some() || self.restoring.is_some()
    }

    pub fn start_backup(&mut self) {
        if !self.busy() {
            self.backup_result.clear();
            self.backing_up = Some(files::backup());
        }
    }

    pub fn start_restore(&mut self) {
        if !self.busy() {
            self.backup_result.clear();
            self.restoring = Some(files::restore_backup());
        }
    }

    /// The message for a failed backup or restore (nothing for a cancelled one).
    fn backup_error(&mut self, e: Error) {
        self.status = match e {
            Error::Cancelled => String::new(),
            Error::Denied => t("Ez az app nem kapott engedélyt a biztonsági mentésre. Indítsd újra, és engedélyezd.").into(),
            Error::ReadOnly => t("A FluxOS most csak olvasható módban fut, ezért nem lehet visszaállítani.").into(),
            Error::InvalidPath => t("A kiválasztott fájl nem FluxOS-mentés.").into(),
            Error::Io => t("A művelet nem sikerült: írási vagy olvasási hiba (vagy a mentés nagyobb lenne 4 GB-nál).").into(),
            _ => t("A művelet nem sikerült.").into(),
        };
        self.status_error = !self.status.is_empty();
    }

    /// Checks the running backup or restore; true while one runs.
    pub fn poll_backup(&mut self) -> bool {
        if let Some(r) = self.backing_up.as_mut().and_then(Pending::poll) {
            self.backing_up = None;
            match r {
                Ok(b) => {
                    self.status.clear();
                    self.backup_result = tf("Kész: {0} fájl ({1}) a „{2}” mentésben.", &[&b.files, &size_text(b.bytes), &b.file]);
                }
                Err(e) => self.backup_error(e),
            }
        }
        if let Some(r) = self.restoring.as_mut().and_then(Pending::poll) {
            self.restoring = None;
            match r {
                Ok(r) => {
                    self.status.clear();
                    let mut text = tf("Kész: {0} dokumentum a „{1}” mappában.", &[&r.files, &r.folder]);
                    if !r.apps.is_empty() {
                        text += "\n";
                        text += &tf("Visszatöltött appadatok: {0}.", &[&r.apps.join(", ")]);
                    }
                    if !r.skipped_apps.is_empty() {
                        text += "\n";
                        text += &tf("Nem töltöttem vissza, mert már vannak adataik vagy futnak: {0}.", &[&r.skipped_apps.join(", ")]);
                    }
                    match r.vault {
                        files::RestoredVault::Restored => {
                            text += "\n";
                            text += t("A széf is visszakerült (ugyanazzal a jelszóval nyitható).");
                        }
                        files::RestoredVault::Skipped => {
                            text += "\n";
                            text += t("A mentésben lévő széfet nem töltöttem vissza, mert ezen a meghajtón már van széf.");
                        }
                        files::RestoredVault::None => {}
                    }
                    self.backup_result = text;
                }
                Err(e) => self.backup_error(e),
            }
        }
        self.busy()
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

    /// Whether alarms also go to the computer's notification area.
    pub fn notify_system() -> bool {
        settings::read().into_iter().any(|(k, v)| k == "notify_system" && v == Value::Bool(true))
    }

    pub fn set_notify_system(&mut self, on: bool) {
        let code = settings::set("notify_system", Value::Bool(on));
        self.report(code);
    }

    fn notifications_page(&mut self, ui: &mut egui::Ui) {
        ui.heading(t("Értesítések"));
        ui.add_space(6.0);
        ui.label(t("Az emlékeztetők (például a Naptár eseményeié) a FluxOS asztalának jobb alsó sarkában jelennek meg, akkor is, ha az app nincs megnyitva. Ha rákattintasz, megnyílik az app."));
        ui.add_space(10.0);
        let mut on = Self::notify_system();
        if ui.checkbox(&mut on, t("Értesítés a gép értesítési sávjában is")).changed() {
            self.set_notify_system(on);
        }
        ui.label(RichText::new(t("Így akkor is látod az emlékeztetőt, ha a böngészőben másik lapon vagy. Az első bekapcsoláskor a böngésző engedélyt kér.")).color(palette::MUTED));
        ui.add_space(10.0);
        ui.label(RichText::new(t("Ha a FluxOS lapja be van zárva, nem érkezik értesítés. Az ilyenkor elmulasztott emlékeztetőket a következő indításkor összesítve látod (legfeljebb egy napra visszamenőleg).")).color(palette::MUTED));
    }

    /// After how many minutes without use the vault locks itself (5, 10 or 30; 10 by default).
    pub fn vault_lock_minutes() -> u32 {
        settings::read()
            .into_iter()
            .find_map(|(k, v)| match (k.as_str(), v) {
                ("vault_lock_minutes", Value::Num(n)) if [5.0, 10.0, 30.0].contains(&n) => Some(n as u32),
                _ => None,
            })
            .unwrap_or(10)
    }

    pub fn set_vault_lock_minutes(&mut self, minutes: u32) {
        let code = settings::set("vault_lock_minutes", Value::Num(minutes as f64));
        self.report(code);
    }

    fn vault_page(&mut self, ui: &mut egui::Ui) {
        ui.heading(t("Titkosított széf"));
        ui.add_space(6.0);
        ui.label(t("A széfet a Fájlkezelőben hozhatod létre, nyithatod ki és zárhatod be. Itt azt állíthatod be, mikor záródjon be magától."));
        ui.add_space(10.0);
        ui.label(RichText::new(t("Automatikus zárás ennyi idő után, ha nem használod:")).strong());
        let now = Self::vault_lock_minutes();
        for m in [5u32, 10, 30] {
            if ui.radio(now == m, tf("{0} perc", &[&m])).clicked() && now != m {
                self.set_vault_lock_minutes(m);
            }
        }
        ui.add_space(10.0);
        ui.label(RichText::new(t("A széf akkor is bezáródik, ha bezárod a FluxOS lapját, vagy a tálca lakatjára kattintasz.")).color(palette::MUTED));
    }

    fn text_setting(key: &str) -> String {
        settings::read()
            .into_iter()
            .find_map(|(k, v)| match (k.as_str(), v) {
                (k2, Value::Text(t)) if k2 == key => Some(t),
                _ => None,
            })
            .unwrap_or_default()
    }

    /// The sites each app may read from (granted by the user when the app asked).
    pub fn net_sites() -> Vec<(String, Vec<String>)> {
        settings::parse_sites(&Self::text_setting("net_sites"))
    }

    pub fn revoke_site(&mut self, app: &str, host: &str) {
        let list: Vec<(String, Vec<String>)> =
            Self::net_sites().into_iter().map(|(a, h)| { let h = if a == app { h.into_iter().filter(|x| x != host).collect() } else { h }; (a, h) }).collect();
        let code = settings::set("net_sites", Value::Text(settings::sites_text(&list)));
        self.report(code);
    }

    pub fn net_proxy() -> String {
        Self::text_setting("net_proxy")
    }

    pub fn set_net_proxy(&mut self, proxy: &str) {
        let code = settings::set("net_proxy", Value::Text(proxy.trim().to_string()));
        if code == -2 {
            self.status = t("A közvetítő címe https://-sel kezdődjön, szóköz és idézőjel nélkül.").into();
            self.status_error = true;
            return;
        }
        self.report(code);
        self.proxy_edit = None;
    }

    fn network_page(&mut self, ui: &mut egui::Ui) {
        ui.heading(t("Internet"));
        ui.add_space(6.0);
        ui.label(t("Az appok csak a FluxOS-en keresztül, és csak azokról a webhelyekről tölthetnek le, amelyeket engedélyeztél. Amikor egy app először kér egy webhelyet, a FluxOS megkérdez."));
        ui.add_space(10.0);
        ui.label(RichText::new(t("Engedélyezett webhelyek")).strong());
        let sites = Self::net_sites();
        if sites.is_empty() {
            ui.label(RichText::new(t("Még egyetlen app sem kapott engedélyt.")).color(palette::MUTED));
        }
        let mut revoke = None;
        for (app, hosts) in &sites {
            ui.add_space(4.0);
            // The built-in reader by its name; other apps by their id.
            let name = if app == "news" { t("Hírolvasó") } else { app.as_str() };
            ui.label(RichText::new(name).color(palette::MUTED));
            for h in hosts {
                ui.horizontal(|ui| {
                    ui.add_space(12.0);
                    ui.label(h);
                    if ui.small_button(t("Visszavonás")).clicked() {
                        revoke = Some((app.clone(), h.clone()));
                    }
                });
            }
        }
        if let Some((a, h)) = revoke {
            self.revoke_site(&a, &h);
        }
        ui.add_space(14.0);
        ui.label(RichText::new(t("Közvetítő szerver (nem kötelező)")).strong());
        ui.label(RichText::new(t("Sok webhely nem engedi, hogy egy mappából futó oldal olvassa. Ha van saját szervered, amely letölti és továbbadja a kért címet, itt megadhatod: a FluxOS a cím végéhez fűzi a kért oldal kódolt címét, például https://sajat.szerver.hu/tovabbit?url=")).color(palette::MUTED));
        ui.add_space(4.0);
        let current = Self::net_proxy();
        let mut edit = self.proxy_edit.clone().unwrap_or_else(|| current.clone());
        let mut save = false;
        ui.horizontal(|ui| {
            let w = (ui.available_width() - 120.0).clamp(160.0, 360.0);
            if ui.add(egui::TextEdit::singleline(&mut edit).hint_text("https://").desired_width(w)).changed() {
                self.proxy_edit = Some(edit.clone());
            }
            save = ui.add_enabled(edit.trim() != current, egui::Button::new(t("Alkalmazás"))).clicked();
        });
        if save {
            self.set_net_proxy(&edit);
        }
        ui.add_space(6.0);
        ui.label(RichText::new(t("Közvetítő nélkül minden kérés közvetlenül a webhelyhez megy. A közvetítő minden letöltött címet lát: csak olyat adj meg, amelyben megbízol.")).color(palette::MUTED));
    }

    fn backup_page(&mut self, ui: &mut egui::Ui) {
        ui.heading(t("Biztonsági mentés"));
        ui.add_space(6.0);
        ui.label(t("A mentés egyetlen zip-fájl a gépen: benne van minden dokumentumod (a lomtár nélkül) és az appok adatai, például a naptár eseményei."));
        ui.add_space(6.0);
        let busy = self.busy();
        ui.horizontal(|ui| {
            if ui.add_enabled(!busy, egui::Button::new(t("Mentés…"))).clicked() {
                self.start_backup();
            }
            if self.backing_up.is_some() {
                ui.spinner();
                ui.label(RichText::new(t("Mentés folyamatban…")).color(palette::MUTED));
            }
        });
        ui.add_space(14.0);
        ui.heading(t("Visszaállítás"));
        ui.add_space(6.0);
        ui.label(t("A visszaállítás semmit sem ír felül: a mentett dokumentumok egy új „Visszaállítás <dátum>” mappába kerülnek, az appok adatai pedig csak ott töltődnek vissza, ahol az appnak még nincsenek adatai."));
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if ui.add_enabled(!busy, egui::Button::new(t("Visszaállítás…"))).clicked() {
                self.start_restore();
            }
            if self.restoring.is_some() {
                ui.spinner();
                ui.label(RichText::new(t("Visszaállítás folyamatban…")).color(palette::MUTED));
            }
        });
        if !self.backup_result.is_empty() {
            ui.add_space(12.0);
            ui.label(RichText::new(&self.backup_result).color(palette::ACCENT_LIGHT));
        }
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
        SettingsApp { page: Page::Language, status: String::new(), status_error: false,
            licences,
            open_licence: None,
            last_title: String::new(),
            backing_up: None,
            restoring: None,
            backup_result: String::new(),
            proxy_edit: None,
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui) {
        if self.poll_backup() {
            ui.ctx().request_repaint();
        }
        if self.last_title != t("Beállítások") {
            self.last_title = t("Beállítások").to_string();
            sys::set_title(&self.last_title);
        }
        egui::Panel::left("settings-pages").resizable(false).exact_size(196.0).show(ui, |ui| {
            ui.add_space(8.0);
            for (p, label) in [(Page::Language, t("Nyelv")), (Page::Size, t("Felület mérete")), (Page::Notifications, t("Értesítések")), (Page::Vault, t("Széf")), (Page::Network, t("Internet")), (Page::Backup, t("Mentés")), (Page::About, t("Névjegy"))] {
                if ui.add_sized([176.0, 30.0], egui::Button::selectable(self.page == p, label)).clicked() {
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
            Page::Notifications => self.notifications_page(ui),
            Page::Vault => self.vault_page(ui),
            Page::Network => self.network_page(ui),
            Page::Backup => self.backup_page(ui),
            Page::About => self.about_page(ui),
        });
    }

    fn settings_changed(&mut self) {
        self.status.clear();
    }
}

/// A size for people: "820 KB", "3,4 MB".
pub fn size_text(bytes: u64) -> String {
    let b = bytes as f64;
    if b < 1024.0 * 1024.0 {
        format!("{} KB", (b / 1024.0).ceil() as u64)
    } else if b < 1024.0 * 1024.0 * 1024.0 {
        format!("{:.1} MB", b / 1024.0 / 1024.0)
    } else {
        format!("{:.1} GB", b / 1024.0 / 1024.0 / 1024.0)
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

    fn finish(a: &mut SettingsApp) {
        for _ in 0..10 {
            if !a.poll_backup() {
                return;
            }
        }
        panic!("still busy");
    }

    #[test]
    fn notification_setting_goes_through_the_host() {
        raw::test_put_system("settings.json", None);
        let ctx = egui::Context::default();
        let mut a = SettingsApp::new(&ctx);
        assert!(!SettingsApp::notify_system());
        a.set_notify_system(true);
        assert!(SettingsApp::notify_system() && a.status.is_empty());
        a.set_notify_system(false);
        assert!(!SettingsApp::notify_system());
        raw::test_put_system("settings.json", None);
    }

    #[test]
    fn network_sites_can_be_revoked_and_the_proxy_set() {
        let mut a = SettingsApp::new(&egui::Context::default());
        sys::test_put_system("settings.json", Some(br#"{"net_sites": "news=24.hu,telex.hu;other=x.hu"}"#));
        assert_eq!(SettingsApp::net_sites(), vec![("news".to_string(), vec!["24.hu".to_string(), "telex.hu".to_string()]), ("other".to_string(), vec!["x.hu".to_string()])]);
        a.revoke_site("news", "24.hu");
        assert_eq!(SettingsApp::net_sites()[0].1, vec!["telex.hu".to_string()]);
        a.revoke_site("other", "x.hu");
        assert_eq!(SettingsApp::net_sites().len(), 1, "an app with no site left drops out");
        a.set_net_proxy("http://nem-titkos.hu/?url=");
        assert!(a.status_error, "http is refused");
        a.set_net_proxy("https://sajat.szerver.hu/tovabbit?url=");
        assert!(!a.status_error);
        assert_eq!(SettingsApp::net_proxy(), "https://sajat.szerver.hu/tovabbit?url=");
        sys::test_put_system("settings.json", None);
    }

    #[test]
    fn vault_lock_time_goes_through_the_host() {
        raw::test_put_system("settings.json", None);
        let ctx = egui::Context::default();
        let mut a = SettingsApp::new(&ctx);
        assert_eq!(SettingsApp::vault_lock_minutes(), 10);
        a.set_vault_lock_minutes(30);
        assert_eq!(SettingsApp::vault_lock_minutes(), 30);
        a.set_vault_lock_minutes(7);
        assert_eq!(SettingsApp::vault_lock_minutes(), 30, "only 5, 10 or 30");
        raw::test_put_system("settings.json", None);
    }

    #[test]
    fn backup_and_restore() {
        let ctx = egui::Context::default();
        let mut a = SettingsApp::new(&ctx);
        raw::test_put_shared("levél.txt", b"Kedves...");
        a.start_backup();
        assert!(a.busy());
        finish(&mut a);
        assert!(a.backup_result.starts_with("Kész:") && a.backup_result.contains(".zip"), "{}", a.backup_result);
        raw::test_restore_answer(Some("Visszaállítás 2026-12-13\n3\ncalendar\nwriter"));
        a.start_restore();
        finish(&mut a);
        assert!(a.backup_result.contains("„Visszaállítás 2026-12-13”") && a.backup_result.contains("calendar") && a.backup_result.contains("writer"), "{}", a.backup_result);
        // Cancelled: no message at all.
        raw::test_restore_answer(None);
        a.start_restore();
        finish(&mut a);
        assert!(a.status.is_empty() && a.backup_result.is_empty());
        raw::test_backup_denied(true);
        a.start_backup();
        finish(&mut a);
        assert!(a.status_error && a.status.contains("biztonsági mentésre"), "{}", a.status);
        raw::test_backup_denied(false);
        assert_eq!((size_text(2048), size_text(3 * 1024 * 1024 + 400_000)), ("2 KB".to_string(), "3.4 MB".to_string()));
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
