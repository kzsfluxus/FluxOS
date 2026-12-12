//! Fotó state over the asynchronous files API: the shown folder, the open
//! photo with its edits (filters, sliders, crop, resize), saving as PNG or
//! JPEG, the unsaved-changes question, and the one-time copy of v1 images
//! from data/photo/ into files/Képek/.

use fluxos_egui::{t, tf, FileErrorText};
use crate::image::{self, Image};
use fluxos_egui::data;
use fluxos_egui::files::{self, Entry, Error, Pending};
use std::collections::BTreeSet;

/// Default folder inside files/; v1 images are copied here.
pub const FOLDER: &str = "Képek";
const MIGRATED_FLAG: &str = ".v2-migrated";
pub const EXTENSIONS: [&str; 3] = ["png", "jpg", "jpeg"];
const PREVIEW_MAX: u32 = 1400;
const UNDO_DEPTH: usize = 4;
pub const JPEG_QUALITY: u8 = 90;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Gray,
    Invert,
    Rotate,
    Flip,
}

pub fn tools() -> [(&'static str, Tool); 4] {
    [(t("Szürke"), Tool::Gray), (t("Negatív"), Tool::Invert), (t("Forgat"), Tool::Rotate), (t("Tükröz"), Tool::Flip)]
}

/// A crop rectangle in fractions of the image (0..1), min corner first.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CropRect {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

impl CropRect {
    /// From two corners in any order, clamped to the image.
    pub fn from_corners(a: (f32, f32), b: (f32, f32)) -> Self {
        let c = |v: f32| v.clamp(0.0, 1.0);
        CropRect { x0: c(a.0.min(b.0)), y0: c(a.1.min(b.1)), x1: c(a.0.max(b.0)), y1: c(a.1.max(b.1)) }
    }
    /// The rectangle in pixels of a `w` × `h` image: (x, y, width, height), at least 1×1.
    pub fn pixels(&self, w: u32, h: u32) -> (u32, u32, u32, u32) {
        let x = ((self.x0 * w as f32).round() as u32).min(w - 1);
        let y = ((self.y0 * h as f32).round() as u32).min(h - 1);
        let x1 = ((self.x1 * w as f32).round() as u32).clamp(x + 1, w);
        let y1 = ((self.y1 * h as f32).round() as u32).clamp(y + 1, h);
        (x, y, x1 - x, y1 - y)
    }
}

/// Image format by file extension.
pub fn is_jpeg(path: &str) -> bool {
    matches!(path.rsplit_once('.').map(|(_, e)| e.to_lowercase()).as_deref(), Some("jpg" | "jpeg"))
}

pub fn is_image(name: &str) -> bool {
    let ext = name.rsplit_once('.').map(|(_, e)| e.to_lowercase()).unwrap_or_default();
    EXTENSIONS.contains(&ext.as_str())
}

/// `a/kép.jpg` → `a/kép-szerk.png`; already-edited files keep their name.
pub fn edited_name(path: &str) -> String {
    let stem = match path.rfind('.') {
        Some(i) if i > path.rfind('/').map_or(0, |s| s + 1) => &path[..i],
        _ => path,
    };
    if stem.ends_with("-szerk") {
        format!("{stem}.png")
    } else {
        format!("{stem}-szerk.png")
    }
}

/// Folder part of a path relative to files/ ("" for the top level).
pub fn parent(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(d, _)| d)
}

pub fn join(dir: &str, name: &str) -> String {
    if dir.is_empty() {
        name.to_string()
    } else {
        format!("{dir}/{name}")
    }
}

fn unique(name: &str, taken: &BTreeSet<String>) -> String {
    if !taken.contains(name) {
        return name.to_string();
    }
    let (stem, ext) = name.rsplit_once('.').map(|(s, e)| (s, format!(".{e}"))).unwrap_or((name, String::new()));
    (2..).map(|n| format!("{stem} ({n}){ext}")).find(|c| !taken.contains(c)).expect("a free name")
}

pub struct Photo {
    pub path: String,
    pub img: Image,
    /// Downscaled copy of `img` for the screen.
    base: Image,
    /// What is shown: `base` with the slider adjustments.
    pub preview: Image,
    undo: Vec<Image>,
    pub dirty: bool,
    /// Changes whenever `preview` changes (to refresh the texture).
    pub generation: u64,
    /// Changes whenever `img` changes (not for slider previews).
    image_generation: u64,
}

impl Photo {
    pub fn generation_of_image(&self) -> u64 {
        self.image_generation
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    Folder,
    Migrate,
    Ready,
}

pub struct Library {
    /// Folder shown in the list (relative to files/).
    pub folder: String,
    /// Image file names in `folder`, sorted.
    pub images: Vec<String>,
    pub photo: Option<Photo>,
    pub status: String,
    stage: Stage,
    /// The first image of the folder is opened once at start.
    auto_open: bool,
    /// Migration note, kept in front of the first photo's status.
    notice: Option<String>,
    /// Slider values (brightness, contrast), shown live, applied on request.
    pub adjust: (i32, i32),
    /// Asked to open this while the current photo has unsaved edits.
    pub confirm: Option<String>,
    /// Open this once the running save is done ("Mentés" in the question).
    after_save: Option<String>,
    saving_as: Option<Pending<String>>,
    generation: u64,
    mkdir: Option<Pending<()>>,
    listing: Option<(String, Pending<Vec<Entry>>)>,
    opening: Option<(String, Pending<Vec<u8>>)>,
    saving: Option<(String, Pending<()>)>,
    picking: Option<Pending<Vec<String>>>,
    migrating: Vec<Pending<()>>,
}

impl Default for Library {
    fn default() -> Self {
        Self::new()
    }
}

impl Library {
    pub fn new() -> Self {
        Library {
            folder: FOLDER.into(),
            images: Vec::new(),
            photo: None,
            status: String::new(),
            stage: Stage::Folder,
            auto_open: true,
            notice: None,
            adjust: (0, 0),
            confirm: None,
            after_save: None,
            saving_as: None,
            generation: 0,
            mkdir: Some(files::mkdir(FOLDER)),
            listing: None,
            opening: None,
            saving: None,
            picking: None,
            migrating: Vec::new(),
        }
    }

    pub fn dirty(&self) -> bool {
        self.photo.as_ref().is_some_and(|p| p.dirty) || self.adjust != (0, 0)
    }

    pub fn busy(&self) -> bool {
        self.stage != Stage::Ready
            || self.listing.is_some()
            || self.opening.is_some()
            || self.saving.is_some()
            || !self.migrating.is_empty()
    }

    pub fn refresh(&mut self) {
        self.listing = Some((self.folder.clone(), files::list(&self.folder)));
    }

    /// Opens an image, but asks first (see `confirm`) if there are unsaved edits.
    pub fn request_open(&mut self, path: &str) {
        if self.photo.as_ref().is_some_and(|p| p.path == path) {
            return;
        }
        if self.dirty() {
            self.confirm = Some(path.to_string());
        } else {
            self.open(path);
        }
    }

    /// Answer to the question: drop the edits and open.
    pub fn discard_and_open(&mut self) {
        if let Some(p) = self.confirm.take() {
            self.adjust = (0, 0);
            self.open(&p);
        }
    }

    /// Answer to the question: save (as `-szerk.png`), then open.
    pub fn save_and_open(&mut self) {
        if let Some(p) = self.confirm.take() {
            self.after_save = Some(p);
            self.save();
        }
    }

    /// Opens an image (path relative to files/), dropping unsaved edits.
    pub fn open(&mut self, path: &str) {
        if self.photo.as_ref().is_some_and(|p| p.path == path) {
            return;
        }
        self.auto_open = false;
        self.status = tf("Megnyitás: {0}", &[&path]);
        self.opening = Some((path.to_string(), files::read(path)));
    }

    pub fn open_dialog(&mut self) {
        self.picking = Some(files::open_dialog(&EXTENSIONS, false));
    }

    /// The image changed: new screen copy.
    fn set_preview(&mut self) {
        if let Some(p) = self.photo.as_mut() {
            p.base = image::downscale(&p.img, PREVIEW_MAX);
            p.image_generation = self.generation + 1;
        }
        self.show_adjusted();
    }

    /// The sliders changed: recompute only the shown copy (fast, screen size).
    fn show_adjusted(&mut self) {
        self.generation += 1;
        let (b, c) = self.adjust;
        if let Some(p) = self.photo.as_mut() {
            p.preview = if (b, c) == (0, 0) { p.base.clone() } else { image::adjusted(&p.base, b, c) };
            p.generation = self.generation;
        }
    }

    pub fn set_adjust(&mut self, brightness: i32, contrast: i32) {
        let v = (brightness.clamp(-100, 100), contrast.clamp(-100, 100));
        if v != self.adjust {
            self.adjust = v;
            self.show_adjusted();
        }
    }

    /// Applies the slider values to the full image (undoable) and resets them.
    pub fn apply_adjust(&mut self) {
        let (b, c) = std::mem::take(&mut self.adjust);
        if (b, c) == (0, 0) {
            return;
        }
        self.edit(|img| *img = image::adjusted(img, b, c));
    }

    pub fn cancel_adjust(&mut self) {
        self.set_adjust(0, 0);
    }

    /// Runs an undoable edit on the full image.
    fn edit(&mut self, f: impl FnOnce(&mut Image)) {
        let Some(p) = self.photo.as_mut() else { return };
        if p.undo.len() == UNDO_DEPTH {
            p.undo.remove(0);
        }
        p.undo.push(p.img.clone());
        f(&mut p.img);
        p.dirty = true;
        self.set_preview();
    }

    pub fn apply(&mut self, tool: Tool) {
        self.edit(|img| match tool {
            Tool::Gray => image::grayscale(img),
            Tool::Invert => image::invert(img),
            Tool::Rotate => *img = image::rotate_cw(img),
            Tool::Flip => image::flip_h(img),
        });
    }

    pub fn crop(&mut self, r: CropRect) {
        self.edit(|img| {
            let (x, y, w, h) = r.pixels(img.w, img.h);
            *img = image::crop(img, x, y, w, h);
        });
    }

    pub fn resize(&mut self, w: u32, h: u32) {
        if self.photo.as_ref().is_some_and(|p| (p.img.w, p.img.h) == (w, h)) {
            return;
        }
        self.edit(|img| *img = image::resize(img, w, h));
    }

    pub fn save_as_dialog(&mut self) {
        let Some(p) = self.photo.as_ref() else { return };
        let name = edited_name(&p.path);
        let name = name.rsplit('/').next().unwrap_or(&name).to_string();
        self.saving_as = Some(files::save_dialog(&name, &EXTENSIONS));
    }

    /// Writes the full image to `target`, as JPEG or PNG by its extension.
    fn write_to(&mut self, target: String) {
        if self.saving.is_some() {
            return;
        }
        self.apply_adjust();
        let Some(p) = self.photo.as_ref() else { return };
        let encoded = if is_jpeg(&target) { image::encode_jpeg(&p.img, JPEG_QUALITY) } else { image::encode_png(&p.img) };
        match encoded {
            Ok(bytes) => {
                self.status = tf("Mentés: {0}", &[&target]);
                self.saving = Some((target.clone(), files::write(&target, &bytes)));
            }
            Err(e) => {
                self.status = tf("Kódolási hiba: {0}", &[&e]);
                self.after_save = None;
            }
        }
    }

    pub fn can_undo(&self) -> bool {
        self.photo.as_ref().is_some_and(|p| !p.undo.is_empty())
    }

    pub fn undo(&mut self) {
        let Some(p) = self.photo.as_mut() else { return };
        let Some(prev) = p.undo.pop() else { return };
        p.img = prev;
        p.dirty = !p.undo.is_empty();
        self.set_preview();
    }

    /// Writes the edited image as `<name>-szerk.png` next to the original.
    pub fn save(&mut self) {
        if self.saving.is_some() {
            return;
        }
        let Some(p) = self.photo.as_ref() else { return };
        let target = edited_name(&p.path);
        self.write_to(target);
    }

    /// Copies v1 images (data/photo/*) into the Képek folder, once. Originals stay.
    fn migrate(&mut self) {
        if data::exists(MIGRATED_FLAG) {
            return;
        }
        let mut taken: BTreeSet<String> = self.images.iter().cloned().collect();
        let mut n = 0;
        for p in data::list() {
            let name = p.rsplit('/').next().unwrap_or(&p);
            if name.starts_with('.') || !is_image(name) {
                continue;
            }
            let Some(bytes) = data::read(&p) else { continue };
            let target = unique(name, &taken);
            taken.insert(target.clone());
            self.migrating.push(files::write(&join(FOLDER, &target), &bytes));
            n += 1;
        }
        let _ = data::write(MIGRATED_FLAG, b"");
        if n > 0 {
            let note = tf("{0} korábbi kép átmásolva a Képek mappába", &[&n]);
            self.status = note.clone();
            self.notice = Some(note);
        }
    }

    fn open_first(&mut self) {
        if !std::mem::take(&mut self.auto_open) {
            return;
        }
        if self.photo.is_none() && self.opening.is_none() {
            if let Some(first) = self.images.first() {
                let p = join(&self.folder, first);
                self.open(&p);
            }
        }
    }

    /// Polls everything in flight; returns true if something changed.
    pub fn update(&mut self) -> bool {
        let mut changed = false;
        if files::take_changed() && self.stage == Stage::Ready && self.listing.is_none() {
            self.refresh();
        }
        if let Some(r) = self.mkdir.as_mut().and_then(Pending::poll) {
            self.mkdir = None;
            if let Err(e) = r {
                if e != Error::Exists {
                    self.status = tf("A Képek mappa nem hozható létre: {0}", &[&e.text()]);
                }
            }
            self.stage = Stage::Migrate;
            self.refresh();
            changed = true;
        }
        if let Some((dir, p)) = self.listing.as_mut() {
            if let Some(r) = p.poll() {
                let dir = dir.clone();
                self.listing = None;
                changed = true;
                if dir == self.folder {
                    match r {
                        Ok(entries) => {
                            let mut names: Vec<String> =
                                entries.into_iter().filter(|e| !e.is_dir && is_image(&e.name)).map(|e| e.name).collect();
                            names.sort_by_key(|n| n.to_lowercase());
                            self.images = names;
                        }
                        Err(e) => self.status = tf("A mappa nem olvasható: {0}", &[&e.text()]),
                    }
                } else {
                    self.refresh(); // the folder changed meanwhile
                }
                if self.stage == Stage::Migrate {
                    self.migrate();
                    self.stage = Stage::Ready;
                }
            }
        }
        let before = self.migrating.len();
        self.migrating.retain_mut(|p| p.poll().is_none());
        if before > 0 && self.migrating.is_empty() {
            self.refresh();
            changed = true;
        }
        if self.stage == Stage::Ready && self.migrating.is_empty() && self.listing.is_none() {
            self.open_first();
        }
        if let Some((path, p)) = self.opening.as_mut() {
            if let Some(r) = p.poll() {
                let path = path.clone();
                self.opening = None;
                changed = true;
                let decoded = r.map_err(|e| e.text().to_string()).and_then(|b| {
                    let orientation = image::exif_orientation(&b);
                    image::decode(&b).map(|img| (image::apply_orientation(img, orientation), orientation))
                });
                match decoded {
                    Ok((img, orientation)) => {
                        let mut size = format!("{} × {} px", img.w, img.h);
                        if orientation != 1 {
                            size.push_str(t(" · EXIF szerint elforgatva"));
                        }
                        self.status = match self.notice.take() {
                            Some(n) => format!("{n} · {size}"),
                            None => size,
                        };
                        let folder = parent(&path).to_string();
                        self.adjust = (0, 0);
                        self.photo = Some(Photo {
                            path,
                            base: Image::new(0, 0),
                            preview: Image::new(0, 0),
                            img,
                            undo: Vec::new(),
                            dirty: false,
                            generation: 0,
                            image_generation: 0,
                        });
                        self.set_preview();
                        if folder != self.folder {
                            self.folder = folder;
                            self.images.clear();
                            self.refresh();
                        }
                    }
                    Err(e) => self.status = format!("{path}: {e}"),
                }
            }
        }
        if let Some((target, p)) = self.saving.as_mut() {
            if let Some(r) = p.poll() {
                let target = target.clone();
                self.saving = None;
                changed = true;
                match r {
                    Ok(()) => {
                        self.status = tf("Mentve: {0}", &[&target]);
                        let folder = parent(&target).to_string();
                        if let Some(p) = self.photo.as_mut() {
                            p.path = target;
                            p.dirty = false;
                        }
                        if folder != self.folder {
                            self.folder = folder;
                            self.images.clear();
                        }
                        self.refresh();
                        if let Some(next) = self.after_save.take() {
                            self.open(&next);
                        }
                    }
                    Err(e) => {
                        self.status = tf("Mentési hiba: {0}", &[&e.text()]);
                        self.after_save = None;
                    }
                }
            }
        }
        if let Some(r) = self.picking.as_mut().and_then(Pending::poll) {
            self.picking = None;
            changed = true;
            match r {
                Ok(paths) => {
                    if let Some(p) = paths.first() {
                        self.request_open(p);
                    }
                }
                Err(Error::Cancelled) => {}
                Err(e) => self.status = e.text().to_string(),
            }
        }
        if let Some(r) = self.saving_as.as_mut().and_then(Pending::poll) {
            self.saving_as = None;
            changed = true;
            match r {
                Ok(target) => self.write_to(target),
                Err(Error::Cancelled) => {}
                Err(e) => self.status = e.text().to_string(),
            }
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fluxos_egui::sys;

    fn settle(l: &mut Library) {
        for _ in 0..12 {
            l.update();
        }
    }

    fn red_blue() -> Image {
        Image { w: 2, h: 1, px: vec![255, 0, 0, 255, 0, 0, 255, 255] }
    }

    #[test]
    fn names() {
        assert_eq!(edited_name("kép.jpg"), "kép-szerk.png");
        assert_eq!(edited_name("nyár/strand.JPEG"), "nyár/strand-szerk.png");
        assert_eq!(edited_name("kép-szerk.png"), "kép-szerk.png");
        assert_eq!(edited_name("a.b/nincs"), "a.b/nincs-szerk.png");
        assert!(is_image("x.JPG") && !is_image("x.txt"));
        assert_eq!((parent("Képek/a.png"), parent("a.png")), ("Képek", ""));
        assert_eq!((join("", "a.png"), join("Képek", "a.png")), ("a.png".into(), "Képek/a.png".into()));
    }

    #[test]
    fn migrates_v1_images_once_and_opens_the_first() {
        let png = image::encode_png(&red_blue()).unwrap();
        data::write("piros.png", &png).unwrap();
        data::write("jegyzet.txt", b"nem kep").unwrap();
        sys::test_put_shared("Képek/piros.png", &png);
        let mut l = Library::new();
        settle(&mut l);
        assert_eq!(l.images, vec!["piros (2).png", "piros.png"]);
        assert!(data::exists("piros.png"), "the original stays");
        assert!(l.status.starts_with("1 korábbi kép"), "{}", l.status);
        assert_eq!(l.photo.as_ref().unwrap().path, "Képek/piros (2).png");
        let mut l2 = Library::new();
        settle(&mut l2);
        assert_eq!(l2.images.len(), 2, "no second copy");
    }

    #[test]
    fn edit_undo_save_keeps_original() {
        let img = red_blue();
        sys::test_put_shared("Nyár/piros.png", &image::encode_png(&img).unwrap());
        let mut l = Library::new();
        settle(&mut l);
        l.open("Nyár/piros.png");
        settle(&mut l);
        assert_eq!(l.folder, "Nyár", "the list follows the photo's folder");
        assert_eq!(l.images, vec!["piros.png"]);
        let g0 = l.photo.as_ref().unwrap().generation;
        l.apply(Tool::Rotate);
        assert_eq!(l.photo.as_ref().unwrap().img.w, 1);
        assert_ne!(l.photo.as_ref().unwrap().generation, g0);
        l.undo();
        assert_eq!(l.photo.as_ref().unwrap().img, img);
        assert!(!l.photo.as_ref().unwrap().dirty);
        l.apply(Tool::Invert);
        l.save();
        settle(&mut l);
        let saved = image::decode(&sys::test_get_shared("Nyár/piros-szerk.png").unwrap()).unwrap();
        assert_eq!(&saved.px[0..4], &[0, 255, 255, 255]);
        assert_eq!(image::decode(&sys::test_get_shared("Nyár/piros.png").unwrap()).unwrap(), img, "original untouched");
        assert_eq!(l.photo.as_ref().unwrap().path, "Nyár/piros-szerk.png");
        assert_eq!(l.images, vec!["piros-szerk.png", "piros.png"]);
    }

    #[test]
    fn crop_rect_pixels() {
        let r = CropRect::from_corners((0.75, 0.9), (0.25, -0.5));
        assert_eq!(r, CropRect { x0: 0.25, y0: 0.0, x1: 0.75, y1: 0.9 });
        assert_eq!(r.pixels(100, 10), (25, 0, 50, 9));
        let dot = CropRect::from_corners((1.0, 1.0), (1.0, 1.0));
        assert_eq!(dot.pixels(100, 10), (99, 9, 1, 1), "never empty, never outside");
    }

    #[test]
    fn sliders_preview_then_apply_or_cancel() {
        sys::test_put_shared("Képek/a.png", &image::encode_png(&red_blue()).unwrap());
        let mut l = Library::new();
        settle(&mut l);
        l.set_adjust(0, -100);
        assert!(l.dirty(), "pending slider values count as unsaved");
        assert_eq!(&l.photo.as_ref().unwrap().preview.px[0..3], &[128, 128, 128], "preview is live");
        assert_eq!(l.photo.as_ref().unwrap().img, red_blue(), "full image untouched until applied");
        l.cancel_adjust();
        assert!(!l.dirty());
        assert_eq!(l.photo.as_ref().unwrap().preview, red_blue());
        l.set_adjust(0, -100);
        l.apply_adjust();
        assert_eq!(l.adjust, (0, 0));
        assert_eq!(&l.photo.as_ref().unwrap().img.px[0..3], &[128, 128, 128]);
        l.undo();
        assert_eq!(l.photo.as_ref().unwrap().img, red_blue(), "applied sliders are undoable");
    }

    #[test]
    fn crop_and_resize_edit_the_full_image() {
        sys::test_put_shared("Képek/a.png", &image::encode_png(&red_blue()).unwrap());
        let mut l = Library::new();
        settle(&mut l);
        l.crop(CropRect::from_corners((0.5, 0.0), (1.0, 1.0)));
        let p = l.photo.as_ref().unwrap();
        assert_eq!((p.img.w, p.img.h, &p.img.px[0..3]), (1, 1, &[0u8, 0, 255][..]), "right half (blue) kept");
        l.resize(4, 3);
        assert_eq!((l.photo.as_ref().unwrap().img.w, l.photo.as_ref().unwrap().img.h), (4, 3));
        assert_eq!(l.photo.as_ref().unwrap().preview.w, 4, "preview follows");
    }

    #[test]
    fn unsaved_edits_ask_before_switching() {
        let png = image::encode_png(&red_blue()).unwrap();
        sys::test_put_shared("Képek/a.png", &png);
        sys::test_put_shared("Képek/b.png", &png);
        let mut l = Library::new();
        settle(&mut l);
        assert_eq!(l.photo.as_ref().unwrap().path, "Képek/a.png");
        l.request_open("Képek/b.png");
        settle(&mut l);
        assert_eq!(l.photo.as_ref().unwrap().path, "Képek/b.png", "no edits: opens at once");

        l.apply(Tool::Invert);
        l.request_open("Képek/a.png");
        settle(&mut l);
        assert_eq!(l.confirm.as_deref(), Some("Képek/a.png"), "asks");
        assert_eq!(l.photo.as_ref().unwrap().path, "Képek/b.png", "nothing opened yet");

        l.save_and_open();
        settle(&mut l);
        assert!(sys::test_get_shared("Képek/b-szerk.png").is_some(), "saved first");
        assert_eq!(l.photo.as_ref().unwrap().path, "Képek/a.png", "then opened");

        l.apply(Tool::Invert);
        l.request_open("Képek/b.png");
        l.discard_and_open();
        settle(&mut l);
        assert_eq!(l.photo.as_ref().unwrap().path, "Képek/b.png");
        assert!(!l.dirty(), "edits dropped");
    }

    #[test]
    fn save_as_jpeg_by_extension_and_exif_on_open() {
        sys::test_put_shared("Képek/a.png", &image::encode_png(&red_blue()).unwrap());
        let mut l = Library::new();
        settle(&mut l);
        l.write_to("Máshol/a.jpg".into());
        settle(&mut l);
        let bytes = sys::test_get_shared("Máshol/a.jpg").expect("written");
        assert!(bytes.starts_with(&[0xFF, 0xD8]), "JPEG by extension");
        assert_eq!(l.folder, "Máshol", "list follows the saved file");
        assert_eq!(l.photo.as_ref().unwrap().path, "Máshol/a.jpg");

        // A JPEG stored sideways with orientation 6 opens upright (2×1 → 1×2 stored).
        let stored = image::rotate_ccw(&red_blue());
        let mut jpeg = image::encode_jpeg(&stored, 95).unwrap();
        let exif: Vec<u8> = {
            let mut t = b"Exif\0\0II".to_vec();
            t.extend(42u16.to_le_bytes());
            t.extend(8u32.to_le_bytes());
            t.extend(1u16.to_le_bytes());
            t.extend(0x0112u16.to_le_bytes());
            t.extend(3u16.to_le_bytes());
            t.extend(1u32.to_le_bytes());
            t.extend(6u16.to_le_bytes());
            t.extend([0, 0, 0, 0, 0, 0]);
            let mut seg = vec![0xFF, 0xE1];
            seg.extend(((t.len() + 2) as u16).to_be_bytes());
            seg.extend(t);
            seg
        };
        jpeg.splice(2..2, exif);
        sys::test_put_shared("Képek/fekvő.jpg", &jpeg);
        l.open("Képek/fekvő.jpg");
        settle(&mut l);
        let p = l.photo.as_ref().unwrap();
        assert_eq!((p.img.w, p.img.h), (2, 1), "turned upright");
        assert!(p.img.px[0] > 200 && p.img.px[6] > 200, "red left, blue right after turning");
        assert!(l.status.contains("EXIF"), "{}", l.status);
    }

    #[test]
    fn broken_file_reports_error() {
        sys::test_put_shared("Képek/rossz.png", b"nem png");
        let mut l = Library::new();
        settle(&mut l);
        assert!(l.photo.is_none());
        assert!(l.status.contains("rossz.png"), "{}", l.status);
    }
}
