//! Jelszókezelő — password manager (egui, ABI v2, J2).
//!
//! The entries live in the app's own data inside the encrypted vault
//! (`vault:data`, "@secret/…"): only this app sees them, and only while the
//! vault is open. When the vault locks (also by itself), the app forgets them.
//! A copied password is wiped from the clipboard after 30 s (`clipboard_secret`).
//! The generator uses the browser's secure random numbers. CSV import from the
//! common password managers and browsers; CSV export with a warning.

pub mod model;

use egui::{Align, Color32, Key, Layout, RichText, Sense, TextEdit, Vec2};
use fluxos_egui::files::{self, Entry as FileEntry, Error, Pending, VaultStatus};
use fluxos_egui::i18n::{self, Catalog, Lang};
use fluxos_egui::theme::palette;
use fluxos_egui::{locale, sys, t, tf, time, EguiApp, FileErrorText};
use model::{generate, host_of, strength, Entry, GenOptions, Store, Strength, STORE};

pub const CATALOGS: [Catalog; 3] = [
    Catalog { lang: Lang::En, text: include_str!("../lang/en.txt") },
    Catalog { lang: Lang::De, text: include_str!("../lang/de.txt") },
    Catalog { lang: Lang::Fr, text: include_str!("../lang/fr.txt") },
];

fn store_path() -> String {
    files::secret(STORE)
}

#[derive(Debug, Clone, PartialEq)]
pub enum Phase {
    Loading,
    Ready,
    /// There is no vault on the drive yet.
    NoVault,
    /// The vault is closed (or was not opened when asked).
    Locked,
    Failed(String),
}

enum Job {
    List(Pending<Vec<FileEntry>>),
    Read(Pending<Vec<u8>>),
    Status(Pending<VaultStatus>),
    ImportPick(Pending<Vec<String>>),
    ImportRead(Pending<Vec<u8>>),
    ExportPick(Pending<String>),
    ExportWrite(Pending<()>),
    Lock(Pending<()>),
}

pub struct Passwords {
    pub phase: Phase,
    pub store: Store,
    jobs: Vec<Job>,
    saving: Option<Pending<()>>,
    /// A save was asked for while one was in flight.
    save_again: bool,
    pub folder: Option<String>,
    pub search: String,
    pub selected: Option<u32>,
    /// The entry being edited (a copy), and whether it is new.
    pub editing: Option<(Entry, bool)>,
    pub show_password: bool,
    pub generator: Option<GenOptions>,
    pub generated: String,
    pub confirm_delete: Option<u32>,
    pub confirm_export: bool,
    pub status: String,
    title: String,
}

fn strength_text(s: Strength) -> (&'static str, Color32) {
    match s {
        Strength::VeryWeak => (t("nagyon gyenge"), palette::DANGER),
        Strength::Weak => (t("gyenge"), palette::DANGER),
        Strength::Fair => (t("közepes"), palette::WARN),
        Strength::Strong => (t("erős"), Color32::from_rgb(0x7c, 0xc4, 0x8f)),
        Strength::VeryStrong => (t("nagyon erős"), Color32::from_rgb(0x4c, 0xaf, 0x7a)),
    }
}

fn secure_random(buf: &mut [u8]) {
    sys::random_bytes(buf);
}

impl Passwords {
    /// Reads the entries from the vault (the host asks for the password if it is closed).
    pub fn load(&mut self) {
        self.phase = Phase::Loading;
        self.jobs.retain(|j| !matches!(j, Job::List(_) | Job::Read(_)));
        self.jobs.push(Job::List(files::list(files::SECRET)));
    }

    /// Forgets everything (the vault closed).
    fn forget(&mut self, phase: Phase) {
        self.store = Store::default();
        self.selected = None;
        self.editing = None;
        self.generator = None;
        self.generated.clear();
        self.confirm_delete = None;
        self.confirm_export = false;
        self.show_password = false;
        self.phase = phase;
    }

    pub fn save(&mut self) {
        if self.saving.is_some() {
            self.save_again = true;
            return;
        }
        self.saving = Some(files::write(&store_path(), self.store.serialize().as_bytes()));
    }

    pub fn new_entry(&mut self) {
        let folder = self.folder.clone().unwrap_or_default();
        self.editing = Some((Entry { folder, ..Entry::default() }, true));
        self.show_password = false;
        self.generator = None;
    }

    pub fn commit(&mut self) {
        let Some((mut e, new)) = self.editing.take() else { return };
        e.title = e.title.trim().to_string();
        if e.title.is_empty() {
            e.title = if e.url.trim().is_empty() { t("Névtelen").to_string() } else { host_of(&e.url) };
        }
        let now = sys::now_ms();
        if new {
            let id = self.store.add(e, now);
            self.selected = Some(id);
        } else if let Some(x) = self.store.get_mut(e.id) {
            e.modified_ms = now;
            *x = e;
        }
        self.generator = None;
        self.save();
    }

    pub fn delete(&mut self, id: u32) {
        self.store.remove(id);
        if self.selected == Some(id) {
            self.selected = None;
        }
        self.editing = None;
        self.save();
    }

    pub fn copy_password(&mut self, id: u32) {
        if let Some(e) = self.store.get(id) {
            sys::clipboard_secret(&e.password);
            self.status = t("A jelszó a vágólapon: 30 másodperc múlva törlődik onnan.").into();
        }
    }

    pub fn copy_username(&mut self, id: u32) {
        if let Some(e) = self.store.get(id) {
            sys::clipboard_set(&e.username);
            self.status = t("A felhasználónév a vágólapon.").into();
        }
    }

    pub fn start_import(&mut self) {
        self.jobs.push(Job::ImportPick(files::open_dialog(&["csv"], false)));
    }

    pub fn start_export(&mut self) {
        self.confirm_export = false;
        self.jobs.push(Job::ExportPick(files::save_dialog("jelszavak.csv", &["csv"])));
    }

    pub fn lock(&mut self) {
        self.forget(Phase::Locked);
        self.jobs.push(Job::Lock(files::vault_lock()));
    }

    fn poll(&mut self) -> bool {
        if files::take_changed() && matches!(self.phase, Phase::Ready | Phase::Locked | Phase::NoVault) {
            // The vault may have been closed (also by itself), opened or made elsewhere.
            self.jobs.push(Job::Status(files::vault_status()));
        }
        if let Some(p) = &mut self.saving {
            if let Some(r) = p.poll() {
                self.saving = None;
                match r {
                    Ok(()) => {}
                    Err(Error::Locked) => self.forget(Phase::Locked),
                    Err(e) => self.status = tf("A mentés nem sikerült: {0}", &[&e.text()]),
                }
                if std::mem::take(&mut self.save_again) && self.phase == Phase::Ready {
                    self.save();
                }
            }
        }
        let jobs = std::mem::take(&mut self.jobs);
        for mut job in jobs {
            let done = match &mut job {
                Job::List(p) => p.poll().map(|r| {
                    match r {
                        Ok(list) if list.iter().any(|e| e.name == STORE) => self.jobs.push(Job::Read(files::read(&store_path()))),
                        Ok(_) => {
                            self.store = Store::default();
                            self.phase = Phase::Ready;
                        }
                        Err(Error::NotFound) => self.forget(Phase::NoVault),
                        Err(Error::Locked | Error::Cancelled) => self.forget(Phase::Locked),
                        Err(e) => self.forget(Phase::Failed(e.text().into())),
                    }
                }),
                Job::Read(p) => p.poll().map(|r| match r {
                    Ok(bytes) => {
                        self.store = Store::parse(&String::from_utf8_lossy(&bytes));
                        self.phase = Phase::Ready;
                    }
                    Err(Error::Locked) => self.forget(Phase::Locked),
                    Err(e) => self.forget(Phase::Failed(e.text().into())),
                }),
                Job::Status(p) => p.poll().map(|r| match (r, &self.phase) {
                    (Ok(VaultStatus::Unlocked), Phase::Locked | Phase::NoVault) => self.load(),
                    (Ok(VaultStatus::Locked), Phase::Ready) => self.forget(Phase::Locked),
                    (Ok(VaultStatus::None), _) => self.forget(Phase::NoVault),
                    _ => {}
                }),
                Job::ImportPick(p) => p.poll().map(|r| {
                    if let Some(path) = r.ok().and_then(|v| v.into_iter().next()) {
                        self.jobs.push(Job::ImportRead(files::read(&path)));
                    }
                }),
                Job::ImportRead(p) => p.poll().map(|r| match r {
                    Ok(bytes) => match self.store.import_csv(&String::from_utf8_lossy(&bytes), sys::now_ms()) {
                        Some((added, dup)) => {
                            self.status = tf("{0} bejegyzés importálva, {1} már megvolt. Az importált CSV-fájl titkosítatlan: töröld, ha már nincs rá szükség.", &[&added, &dup]);
                            self.save();
                        }
                        None => self.status = t("Ismeretlen CSV-formátum: nincs jelszóoszlop.").into(),
                    },
                    Err(e) => self.status = tf("Nem sikerült beolvasni: {0}", &[&e.text()]),
                }),
                Job::ExportPick(p) => p.poll().map(|r| {
                    if let Ok(path) = r {
                        self.jobs.push(Job::ExportWrite(files::write(&path, self.store.export_csv().as_bytes())));
                    }
                }),
                Job::ExportWrite(p) => p.poll().map(|r| {
                    self.status = match r {
                        Ok(()) => t("Exportálva. A fájl titkosítatlan: töröld, amint már nincs rá szükség.").into(),
                        Err(e) => tf("Az exportálás nem sikerült: {0}", &[&e.text()]),
                    }
                }),
                Job::Lock(p) => p.poll().map(|_| ()),
            };
            if done.is_none() {
                self.jobs.push(job);
            }
        }
        !self.jobs.is_empty() || self.saving.is_some()
    }

    fn update_title(&mut self) {
        let title = t("Jelszókezelő").to_string();
        if title != self.title {
            sys::set_title(&title);
            self.title = title;
        }
    }

    // --- UI ----------------------------------------------------------------------

    fn top_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.add(TextEdit::singleline(&mut self.search).hint_text(t("Keresés")).desired_width(220.0));
            if ui.button(t("+ Új bejegyzés")).clicked() {
                self.new_entry();
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button(t("Zárolás")).on_hover_text(t("A széf bezárása: a jelszavak eltűnnek a képernyőről és a memóriából")).clicked() {
                    self.lock();
                }
                if ui.add_enabled(!self.store.entries.is_empty(), egui::Button::new(t("Exportálás…"))).clicked() {
                    self.confirm_export = true;
                }
                if ui.button(t("Importálás…")).on_hover_text(t("CSV-fájl a böngészőből vagy egy másik jelszókezelőből")).clicked() {
                    self.start_import();
                }
            });
        });
    }

    fn folders(&mut self, ui: &mut egui::Ui) {
        let all = self.store.entries.len();
        if ui.selectable_label(self.folder.is_none(), tf("Minden ({0})", &[&all])).clicked() {
            self.folder = None;
        }
        ui.add_space(4.0);
        for f in self.store.folders() {
            let n = self.store.entries.iter().filter(|e| e.folder == f).count();
            if ui.selectable_label(self.folder.as_deref() == Some(f.as_str()), format!("{f} ({n})")).clicked() {
                self.folder = Some(f);
            }
        }
    }

    fn list(&mut self, ui: &mut egui::Ui) {
        let rows: Vec<(u32, String, String)> =
            self.store.view(self.folder.as_deref(), &self.search).iter().map(|e| (e.id, e.title.clone(), if e.username.is_empty() { host_of(&e.url) } else { e.username.clone() })).collect();
        if rows.is_empty() {
            ui.add_space(20.0);
            ui.label(RichText::new(if self.store.entries.is_empty() { t("Még nincs jelszó. Vegyél fel egyet a „+ Új bejegyzés” gombbal, vagy importáld őket egy CSV-fájlból.") } else { t("Nincs ilyen bejegyzés.") }).color(palette::MUTED));
            return;
        }
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            for (id, title, sub) in rows {
                let selected = self.selected == Some(id);
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 44.0), Sense::click());
                if selected {
                    ui.painter().rect_filled(rect, 4.0, palette::ACCENT_DIM);
                } else if resp.hovered() {
                    ui.painter().rect_filled(rect, 4.0, palette::PANEL_2);
                }
                let p = ui.painter().with_clip_rect(rect.shrink(4.0));
                p.text(rect.min + Vec2::new(10.0, 6.0), egui::Align2::LEFT_TOP, &title, egui::FontId::proportional(15.0), palette::FG);
                p.text(rect.min + Vec2::new(10.0, 25.0), egui::Align2::LEFT_TOP, &sub, egui::FontId::proportional(12.5), palette::MUTED);
                if resp.clicked() {
                    self.selected = Some(id);
                    self.editing = None;
                    self.show_password = false;
                }
                if resp.double_clicked() {
                    self.copy_password(id);
                }
            }
        });
    }

    fn strength_bar(ui: &mut egui::Ui, pw: &str) {
        if pw.is_empty() {
            return;
        }
        let s = strength(pw);
        let (text, color) = strength_text(s);
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(Vec2::new(120.0, 6.0), Sense::hover());
            ui.painter().rect_filled(r, 3.0, palette::PANEL_2);
            let part = (s as u8 + 1) as f32 / 5.0;
            ui.painter().rect_filled(egui::Rect::from_min_size(r.min, Vec2::new(r.width() * part, r.height())), 3.0, color);
            ui.label(RichText::new(text).color(color).small());
        });
    }

    fn details(&mut self, ui: &mut egui::Ui) {
        if self.editing.is_some() {
            self.edit_form(ui);
            return;
        }
        let Some(e) = self.selected.and_then(|id| self.store.get(id)).cloned() else {
            ui.add_space(20.0);
            ui.label(RichText::new(t("Válassz egy bejegyzést a listából. Dupla kattintás: a jelszó a vágólapra kerül.")).color(palette::MUTED));
            return;
        };
        ui.add_space(6.0);
        ui.heading(&e.title);
        ui.add_space(8.0);
        let field = |ui: &mut egui::Ui, label: &str| {
            ui.label(RichText::new(label).color(palette::MUTED).small());
        };
        if !e.username.is_empty() {
            field(ui, t("Felhasználónév"));
            ui.horizontal(|ui| {
                ui.add(egui::Label::new(&e.username).truncate());
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button(t("Másolás")).clicked() {
                        self.copy_username(e.id);
                    }
                });
            });
            ui.add_space(6.0);
        }
        field(ui, t("Jelszó"));
        ui.horizontal(|ui| {
            let shown = if self.show_password { e.password.clone() } else { "•".repeat(e.password.chars().count().clamp(6, 14)) };
            ui.add(egui::Label::new(RichText::new(shown).monospace()).truncate());
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button(t("Másolás")).clicked() {
                    self.copy_password(e.id);
                }
                let label = if self.show_password { t("Elrejtés") } else { t("Megjelenítés") };
                if ui.button(label).clicked() {
                    self.show_password = !self.show_password;
                }
            });
        });
        Self::strength_bar(ui, &e.password);
        ui.add_space(6.0);
        if !e.url.is_empty() {
            field(ui, t("Webcím"));
            ui.horizontal(|ui| {
                ui.add(egui::Label::new(&e.url).truncate());
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button(t("Másolás")).clicked() {
                        sys::clipboard_set(&e.url);
                        self.status = t("A webcím a vágólapon.").into();
                    }
                });
            });
            ui.add_space(6.0);
        }
        if !e.folder.is_empty() {
            field(ui, t("Mappa"));
            ui.label(&e.folder);
            ui.add_space(6.0);
        }
        if !e.notes.is_empty() {
            field(ui, t("Megjegyzés"));
            ui.label(&e.notes);
            ui.add_space(6.0);
        }
        if e.modified_ms > 0.0 {
            let d = time::from_unix_ms(e.modified_ms + sys::tz_offset_min() as f64 * 60_000.0);
            ui.label(RichText::new(tf("Módosítva: {0}", &[&locale::date_compact(i18n::lang(), d.date)])).color(palette::MUTED).small());
        }
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            if ui.button(t("Szerkesztés")).clicked() {
                self.editing = Some((e.clone(), false));
                self.generator = None;
            }
            if ui.add(egui::Button::new(RichText::new(t("Törlés…")).color(palette::DANGER))).clicked() {
                self.confirm_delete = Some(e.id);
            }
        });
    }

    fn edit_form(&mut self, ui: &mut egui::Ui) {
        let folders = self.store.folders();
        let Some((e, new)) = &mut self.editing else { return };
        let new = *new;
        ui.add_space(6.0);
        ui.heading(if new { t("Új bejegyzés") } else { t("Szerkesztés") });
        ui.add_space(8.0);
        let w = ui.available_width();
        ui.label(RichText::new(t("Megnevezés")).color(palette::MUTED).small());
        ui.add(TextEdit::singleline(&mut e.title).desired_width(w));
        ui.label(RichText::new(t("Felhasználónév")).color(palette::MUTED).small());
        ui.add(TextEdit::singleline(&mut e.username).desired_width(w));
        ui.label(RichText::new(t("Jelszó")).color(palette::MUTED).small());
        ui.horizontal(|ui| {
            ui.add(TextEdit::singleline(&mut e.password).password(!self.show_password).font(egui::TextStyle::Monospace).desired_width(w - 120.0));
            if ui.small_button(if self.show_password { t("Elrejtés") } else { t("Megjelenítés") }).clicked() {
                self.show_password = !self.show_password;
            }
        });
        Self::strength_bar(ui, &e.password);
        if ui.button(t("Jelszó generálása…")).clicked() {
            if self.generator.is_none() {
                let o = GenOptions::default();
                self.generated = generate(&o, &mut secure_random);
                self.generator = Some(o);
            } else {
                self.generator = None;
            }
        }
        if let Some(o) = &mut self.generator {
            egui::Frame::group(ui.style()).show(ui, |ui| {
                let mut changed = false;
                ui.horizontal(|ui| {
                    ui.label(t("Hossz"));
                    changed |= ui.add(egui::Slider::new(&mut o.length, 8..=64)).changed();
                });
                ui.horizontal_wrapped(|ui| {
                    changed |= ui.checkbox(&mut o.lower, t("kisbetű")).changed();
                    changed |= ui.checkbox(&mut o.upper, t("nagybetű")).changed();
                    changed |= ui.checkbox(&mut o.digits, t("szám")).changed();
                    changed |= ui.checkbox(&mut o.symbols, t("írásjel")).changed();
                });
                changed |= ui.checkbox(&mut o.no_lookalikes, t("Összetéveszthető karakterek nélkül")).on_hover_text(t("Például O és 0, l és 1")).changed();
                if changed {
                    self.generated = generate(o, &mut secure_random);
                }
                ui.add(egui::Label::new(RichText::new(&self.generated).monospace()).wrap());
                ui.horizontal(|ui| {
                    if ui.button(t("Másik")).clicked() {
                        self.generated = generate(o, &mut secure_random);
                    }
                    if ui.add_enabled(!self.generated.is_empty(), egui::Button::new(t("Ezt használom"))).clicked() {
                        e.password = self.generated.clone();
                        self.show_password = true;
                    }
                });
            });
        }
        ui.label(RichText::new(t("Webcím")).color(palette::MUTED).small());
        ui.add(TextEdit::singleline(&mut e.url).desired_width(w).hint_text("https://"));
        ui.label(RichText::new(t("Mappa")).color(palette::MUTED).small());
        ui.horizontal(|ui| {
            ui.add(TextEdit::singleline(&mut e.folder).desired_width(w - 120.0));
            egui::ComboBox::from_id_salt("pw-folder").selected_text("").width(100.0).show_ui(ui, |ui| {
                for f in &folders {
                    ui.selectable_value(&mut e.folder, f.clone(), f);
                }
            });
        });
        ui.label(RichText::new(t("Megjegyzés")).color(palette::MUTED).small());
        ui.add(TextEdit::multiline(&mut e.notes).desired_width(w).desired_rows(3));
        ui.add_space(8.0);
        let mut save = false;
        let mut cancel = false;
        ui.horizontal(|ui| {
            save = ui.add(egui::Button::new(RichText::new(t("Mentés")).color(palette::ON_ACCENT)).fill(palette::ACCENT)).clicked();
            cancel = ui.button(t("Mégse")).clicked() || ui.input(|i| i.key_pressed(Key::Escape));
        });
        if save {
            self.commit();
        } else if cancel {
            self.editing = None;
            self.generator = None;
        }
    }

    fn dialogs(&mut self, ctx: &egui::Context) {
        if let Some(id) = self.confirm_delete {
            let title = self.store.get(id).map(|e| e.title.clone()).unwrap_or_default();
            let mut answer = None;
            egui::Window::new(t("Bejegyzés törlése")).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO).show(ctx, |ui| {
                ui.label(tf("Véglegesen törlöd: {0}?", &[&title]));
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.add(egui::Button::new(RichText::new(t("Törlés")).color(Color32::WHITE)).fill(palette::DANGER)).clicked() {
                        answer = Some(true);
                    }
                    if ui.button(t("Mégse")).clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
                        answer = Some(false);
                    }
                });
            });
            if let Some(yes) = answer {
                self.confirm_delete = None;
                if yes {
                    self.delete(id);
                }
            }
        }
        if self.confirm_export {
            let mut answer = None;
            egui::Window::new(t("Exportálás CSV-be")).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO).show(ctx, |ui| {
                ui.set_max_width(440.0);
                ui.label(RichText::new(t("Figyelem: a CSV-fájlban minden jelszó titkosítatlanul, olvasható formában lesz. Csak akkor exportálj, ha egy másik jelszókezelőbe költözöl, és utána azonnal töröld a fájlt.")).color(palette::WARN));
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.button(t("Exportálom")).clicked() {
                        answer = Some(true);
                    }
                    if ui.button(t("Mégse")).clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
                        answer = Some(false);
                    }
                });
            });
            match answer {
                Some(true) => self.start_export(),
                Some(false) => self.confirm_export = false,
                None => {}
            }
        }
    }

    fn closed_screen(&mut self, ui: &mut egui::Ui) {
        ui.vertical_centered(|ui| {
            ui.add_space(ui.available_height() * 0.3);
            match &self.phase {
                Phase::Loading => {
                    ui.spinner();
                }
                Phase::NoVault => {
                    ui.label(RichText::new(t("A jelszavak a titkosított széfben vannak, de még nincs széf.")).heading());
                    ui.add_space(6.0);
                    ui.label(RichText::new(t("Hozd létre a Fájlkezelőben: Helyek › Széf › Széf létrehozása…")).color(palette::MUTED));
                }
                Phase::Locked => {
                    ui.label(RichText::new(t("A széf zárva van.")).heading());
                    ui.add_space(8.0);
                    if ui.button(t("Széf megnyitása…")).clicked() {
                        self.load();
                    }
                }
                Phase::Failed(why) => {
                    ui.label(RichText::new(tf("A jelszavak nem olvashatók: {0}", &[why])).color(palette::DANGER));
                    ui.add_space(8.0);
                    if ui.button(t("Újra")).clicked() {
                        self.load();
                    }
                }
                Phase::Ready => {}
            }
        });
    }
}

impl EguiApp for Passwords {
    fn new(_ctx: &egui::Context) -> Self {
        i18n::register(&CATALOGS);
        let mut p = Passwords {
            phase: Phase::Loading,
            store: Store::default(),
            jobs: vec![],
            saving: None,
            save_again: false,
            folder: None,
            search: String::new(),
            selected: None,
            editing: None,
            show_password: false,
            generator: None,
            generated: String::new(),
            confirm_delete: None,
            confirm_export: false,
            status: String::new(),
            title: String::new(),
        };
        p.load();
        p
    }

    fn settings_changed(&mut self) {
        self.title.clear();
    }

    fn ui(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        if self.poll() {
            ctx.request_repaint();
        }
        self.update_title();
        if self.phase != Phase::Ready {
            egui::CentralPanel::default().show(ui, |ui| self.closed_screen(ui));
            return;
        }
        egui::Panel::top("pw-top").show(ui, |ui| {
            ui.add_space(4.0);
            self.top_bar(ui);
            ui.add_space(4.0);
        });
        egui::Panel::bottom("pw-status").show(ui, |ui| {
            ui.add_space(2.0);
            ui.label(RichText::new(&self.status).color(palette::MUTED).small());
            ui.add_space(2.0);
        });
        egui::Panel::left("pw-folders").resizable(false).exact_size(170.0).show(ui, |ui| {
            ui.add_space(6.0);
            self.folders(ui);
        });
        egui::Panel::right("pw-details").resizable(false).exact_size(360.0).show(ui, |ui| {
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| self.details(ui));
        });
        egui::CentralPanel::default().show(ui, |ui| self.list(ui));
        self.dialogs(&ctx);
    }
}

fluxos_egui::egui_app!(Passwords);

#[cfg(test)]
mod tests {
    use super::*;

    fn app(vault: u8) -> Passwords {
        sys::test_vault(vault);
        Passwords::new(&egui::Context::default())
    }

    fn settle(p: &mut Passwords) {
        for _ in 0..50 {
            if !p.poll() {
                return;
            }
        }
    }

    fn add(p: &mut Passwords, title: &str, user: &str, pw: &str) {
        p.new_entry();
        let (e, _) = p.editing.as_mut().unwrap();
        e.title = title.into();
        e.username = user.into();
        e.password = pw.into();
        p.commit();
        settle(p);
    }

    #[test]
    fn every_text_is_translated() {
        let problems = i18n::check(std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/src")), &CATALOGS);
        assert!(problems.is_empty(), "{problems:#?}");
    }

    #[test]
    fn entries_are_kept_in_the_vault_and_read_back() {
        let mut p = app(2);
        settle(&mut p);
        assert_eq!(p.phase, Phase::Ready);
        add(&mut p, "Koha", "zsolt", "k0ha!titok");
        let raw = sys::test_get_shared(&store_path()).expect("written into the app's vault data");
        assert!(String::from_utf8_lossy(&raw).contains("k0ha!titok"));
        let mut again = app(2);
        settle(&mut again);
        assert_eq!(again.store.entries.len(), 1);
        assert_eq!(again.store.entries[0].username, "zsolt");
    }

    #[test]
    fn no_vault_and_a_locking_vault() {
        let mut p = app(0);
        settle(&mut p);
        assert_eq!(p.phase, Phase::NoVault);
        let mut p = app(2);
        settle(&mut p);
        add(&mut p, "Posta", "anna", "pw");
        p.selected = Some(p.store.entries[0].id);
        // The vault locks (by itself): everything is forgotten.
        sys::test_vault(1);
        files::on_changed();
        settle(&mut p);
        assert_eq!(p.phase, Phase::Locked);
        assert!(p.store.entries.is_empty() && p.selected.is_none());
        // Opened again: read back.
        sys::test_vault(2);
        p.load();
        settle(&mut p);
        assert_eq!((p.phase.clone(), p.store.entries.len()), (Phase::Ready, 1));
        p.lock();
        assert!(p.store.entries.is_empty() && p.phase == Phase::Locked);
    }

    #[test]
    fn copying_uses_the_secret_clipboard_for_passwords() {
        let mut p = app(2);
        settle(&mut p);
        add(&mut p, "Bank", "zs", "Titok-123");
        let id = p.store.entries[0].id;
        p.copy_password(id);
        assert!(sys::test_clipboard_secret() && sys::test_clipboard() == "Titok-123");
        p.copy_username(id);
        assert!(!sys::test_clipboard_secret() && sys::test_clipboard() == "zs");
    }

    #[test]
    fn import_and_export_through_the_dialogs() {
        let mut p = app(2);
        settle(&mut p);
        sys::test_put_shared("Letöltött/chrome.csv", b"name,url,username,password,note\npelda.hu,https://pelda.hu,anna,a1,\nx.hu,https://x.hu,bela,b2,\n");
        sys::test_dialog_answer(Some("Letöltött/chrome.csv"));
        p.start_import();
        settle(&mut p);
        assert_eq!(p.store.entries.len(), 2);
        assert!(p.status.contains('2'), "{}", p.status);
        sys::test_dialog_answer(Some("Letöltött/ki.csv"));
        p.start_export();
        settle(&mut p);
        let out = String::from_utf8(sys::test_get_shared("Letöltött/ki.csv").unwrap()).unwrap();
        assert!(out.starts_with("name,url,username,password") && out.contains("bela,b2"));
    }

    #[test]
    fn generator_draws_from_secure_random() {
        let a = generate(&GenOptions::default(), &mut secure_random);
        let b = generate(&GenOptions::default(), &mut secure_random);
        assert_eq!(a.chars().count(), 20);
        assert_ne!(a, b);
    }
}
