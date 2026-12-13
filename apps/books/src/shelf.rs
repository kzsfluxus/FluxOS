//! The bookshelf: every EPUB under Dokumentumok/Könyvek (and books opened from
//! elsewhere), with title, author, a cover thumbnail, where reading stopped and
//! the bookmarks. Kept in the app's data; covers as small PNGs under `covers/`.

use crate::epub::Book;
use crate::image;
use crate::layout::Pos;
use fluxos_egui::data;
use fluxos_egui::files::{self, Entry, Error, Pending};

/// The shelf's folder (under Dokumentumok, the root of the shared space).
pub const FOLDER: &str = "Könyvek";
const HEADER: &str = "FLUXOS-BOOKS 1";
const FILE: &str = "shelf.tsv";

pub fn is_epub(name: &str) -> bool {
    name.to_lowercase().ends_with(".epub") && !name.starts_with('.')
}

#[derive(Debug, Clone, PartialEq)]
pub struct Bookmark {
    pub chapter: usize,
    pub pos: Pos,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Item {
    pub path: String,
    pub size: u64,
    pub title: String,
    pub author: String,
    /// Data path of the cover thumbnail.
    pub cover: Option<String>,
    pub chapter: usize,
    pub pos: Pos,
    /// 0–100.
    pub percent: f32,
    pub opened_ms: f64,
    pub bookmarks: Vec<Bookmark>,
}

#[derive(Default)]
pub struct Shelf {
    pub items: Vec<Item>,
}

fn esc(s: &str) -> String {
    s.replace('\\', "\\\\").replace('\t', "\\t").replace('\n', "\\n")
}

fn unesc(s: &str) -> String {
    let mut out = String::new();
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c == '\\' {
            match it.next() {
                Some('t') => out.push('\t'),
                Some('n') => out.push('\n'),
                Some(o) => out.push(o),
                None => {}
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// The data path for a book's cover thumbnail.
fn cover_file(path: &str) -> String {
    let h = path.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x0100_0000_01b3));
    format!("covers/{h:016x}.png")
}

impl Shelf {
    pub fn load() -> Shelf {
        Shelf::parse(&data::read_string(FILE).unwrap_or_default())
    }

    pub fn save(&self) -> bool {
        data::write(FILE, self.serialize().as_bytes()).is_ok()
    }

    pub fn find(&self, path: &str) -> Option<&Item> {
        self.items.iter().find(|i| i.path == path)
    }

    pub fn find_mut(&mut self, path: &str) -> Option<&mut Item> {
        self.items.iter_mut().find(|i| i.path == path)
    }

    /// Most recently read first, then the never opened ones by title.
    pub fn sorted(&self) -> Vec<&Item> {
        let mut v: Vec<&Item> = self.items.iter().collect();
        v.sort_by(|a, b| b.opened_ms.total_cmp(&a.opened_ms).then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase())));
        v
    }

    pub fn serialize(&self) -> String {
        let mut s = format!("{HEADER}\n");
        for i in &self.items {
            s += &format!(
                "B\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{:.2}\t{}\n",
                esc(&i.path),
                i.size,
                esc(&i.title),
                esc(&i.author),
                i.cover.as_deref().map(esc).unwrap_or_default(),
                i.chapter,
                i.pos.block,
                i.pos.char,
                i.percent,
                i.opened_ms
            );
            for m in &i.bookmarks {
                s += &format!("M\t{}\t{}\t{}\t{}\t{}\n", esc(&i.path), m.chapter, m.pos.block, m.pos.char, esc(&m.label));
            }
        }
        s
    }

    pub fn parse(s: &str) -> Shelf {
        let mut lines = s.lines();
        if lines.next() != Some(HEADER) {
            return Shelf::default();
        }
        let mut shelf = Shelf::default();
        for l in lines {
            let f: Vec<&str> = l.split('\t').collect();
            match (f.first(), f.len()) {
                (Some(&"B"), 11) => shelf.items.push(Item {
                    path: unesc(f[1]),
                    size: f[2].parse().unwrap_or(0),
                    title: unesc(f[3]),
                    author: unesc(f[4]),
                    cover: Some(unesc(f[5])).filter(|c| !c.is_empty()),
                    chapter: f[6].parse().unwrap_or(0),
                    pos: Pos { block: f[7].parse().unwrap_or(0), char: f[8].parse().unwrap_or(0) },
                    percent: f[9].parse().unwrap_or(0.0),
                    opened_ms: f[10].parse().unwrap_or(0.0),
                    bookmarks: vec![],
                }),
                (Some(&"M"), 6) => {
                    let path = unesc(f[1]);
                    if let Some(it) = shelf.items.iter_mut().find(|i| i.path == path) {
                        it.bookmarks.push(Bookmark {
                            chapter: f[2].parse().unwrap_or(0),
                            pos: Pos { block: f[3].parse().unwrap_or(0), char: f[4].parse().unwrap_or(0) },
                            label: unesc(f[5]),
                        });
                    }
                }
                _ => {}
            }
        }
        shelf
    }

    /// Adds (or refreshes) a book that was opened, with its cover thumbnail.
    pub fn note_book(&mut self, path: &str, size: u64, book: &Book) {
        let cover = thumbnail(path, book);
        match self.find_mut(path) {
            Some(it) => {
                if it.size != size {
                    // Another edition under the same name: start from the beginning.
                    it.chapter = 0;
                    it.pos = Pos::default();
                    it.percent = 0.0;
                    it.bookmarks.clear();
                }
                it.size = size;
                it.title = book.title.clone();
                it.author = book.author.clone();
                it.cover = cover;
            }
            None => self.items.push(Item { path: path.to_string(), size, title: book.title.clone(), author: book.author.clone(), cover, ..Item::default() }),
        }
    }
}

/// Makes (and keeps) a small cover picture; `None` if the book has none we can read.
fn thumbnail(path: &str, book: &Book) -> Option<String> {
    let bytes = book.read(book.cover.as_deref()?)?;
    let (w, h, rgba) = image::decode(&bytes).ok()?;
    let (w, h, rgba) = image::shrink(w, h, rgba, 320);
    let file = cover_file(path);
    data::write(&file, &image::encode_png(w, h, &rgba)).ok()?;
    Some(file)
}

/// Walks the folder; reads new or changed books (title, author, cover), one at a time.
pub struct Scan {
    dirs: Vec<String>,
    listing: Option<(String, Pending<Vec<Entry>>)>,
    found: Vec<(String, u64)>,
    todo: Vec<(String, u64)>,
    reading: Option<(String, u64, Pending<Vec<u8>>)>,
    made_folder: Option<Pending<()>>,
    pub listed: bool,
}

impl Scan {
    pub fn new() -> Scan {
        Scan { dirs: vec![], listing: Some((FOLDER.into(), files::list(FOLDER))), found: vec![], todo: vec![], reading: None, made_folder: None, listed: false }
    }

    /// (left, all) books to read.
    pub fn progress(&self) -> (usize, usize) {
        (self.todo.len() + self.reading.is_some() as usize, self.found.len())
    }

    /// Advances; true once finished (the shelf is then up to date).
    pub fn update(&mut self, shelf: &mut Shelf) -> bool {
        for _ in 0..64 {
            if let Some(p) = &mut self.made_folder {
                if p.poll().is_none() {
                    return false;
                }
                self.made_folder = None;
            }
            if let Some((dir, p)) = &mut self.listing {
                let Some(r) = p.poll() else { return false };
                let dir = dir.clone();
                self.listing = None;
                match r {
                    Ok(entries) => {
                        for e in entries {
                            let path = format!("{dir}/{}", e.name);
                            if e.is_dir {
                                self.dirs.push(path);
                            } else if is_epub(&e.name) {
                                self.found.push((path, e.size));
                            }
                        }
                    }
                    Err(Error::NotFound) if dir == FOLDER => self.made_folder = Some(files::mkdir(FOLDER)),
                    Err(_) => {}
                }
                if let Some(d) = self.dirs.pop() {
                    self.listing = Some((d.clone(), files::list(&d)));
                    continue;
                }
                self.listed = true;
                // Books gone from the folder leave the shelf (those from elsewhere stay).
                let prefix = format!("{FOLDER}/");
                shelf.items.retain(|i| !i.path.starts_with(&prefix) || self.found.iter().any(|f| f.0 == i.path));
                self.todo = self.found.iter().filter(|(p, s)| shelf.find(p).is_none_or(|i| i.size != *s)).cloned().collect();
                continue;
            }
            if let Some((path, size, p)) = &mut self.reading {
                let Some(r) = p.poll() else { return false };
                if let Ok(bytes) = r {
                    if let Ok(book) = Book::open(bytes) {
                        shelf.note_book(path, *size, &book);
                    }
                }
                self.reading = None;
                continue;
            }
            match self.todo.pop() {
                Some((path, size)) => {
                    let p = files::read(&path);
                    self.reading = Some((path, size, p));
                }
                None => return true,
            }
        }
        false
    }
}

impl Default for Scan {
    fn default() -> Self {
        Scan::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::epub::build::epub;
    use fluxos_egui::sys;

    fn png() -> Vec<u8> {
        image::encode_png(2, 3, &[200u8; 24])
    }

    #[test]
    fn scans_the_folder_keeps_state_and_drops_removed_books() {
        sys::test_put_shared("Könyvek/Gárdonyi/Egri csillagok.epub", &epub("Egri csillagok", "Gárdonyi Géza", &[("1.xhtml", "1", "<p>a</p>")], Some(&png())));
        sys::test_put_shared("Könyvek/Jókai.epub", &epub("A kőszívű ember fiai", "Jókai Mór", &[("1.xhtml", "1", "<p>a</p>")], None));
        sys::test_put_shared("Könyvek/nem könyv.epub", b"PK?");
        let mut shelf = Shelf::default();
        let mut s = Scan::new();
        while !s.update(&mut shelf) {}
        let mut titles: Vec<_> = shelf.items.iter().map(|i| i.title.as_str()).collect();
        titles.sort();
        assert_eq!(titles, vec!["A kőszívű ember fiai", "Egri csillagok"]);
        let egri = shelf.find("Könyvek/Gárdonyi/Egri csillagok.epub").unwrap();
        let cover = egri.cover.clone().unwrap();
        assert!(data::read(&cover).unwrap().starts_with(b"\x89PNG"), "thumbnail kept");
        assert!(shelf.find("Könyvek/Jókai.epub").unwrap().cover.is_none());
        // Reading state and bookmarks round-trip.
        let it = shelf.find_mut("Könyvek/Jókai.epub").unwrap();
        it.chapter = 3;
        it.pos = Pos { block: 7, char: 120 };
        it.percent = 41.5;
        it.opened_ms = 5.0;
        it.bookmarks.push(Bookmark { chapter: 2, pos: Pos { block: 1, char: 0 }, label: "Második\trész".into() });
        let again = Shelf::parse(&shelf.serialize());
        assert_eq!(again.items, shelf.items);
        assert_eq!(again.sorted()[0].title, "A kőszívű ember fiai", "last read first");
        // A book removed from the folder leaves the shelf; one opened from elsewhere stays.
        let mut shelf = again;
        shelf.items.push(Item { path: "Letöltött/x.epub".into(), title: "Máshonnan".into(), ..Item::default() });
        let _ = files::trash("Könyvek/Jókai.epub").poll();
        let mut s = Scan::new();
        while !s.update(&mut shelf) {}
        assert!(shelf.find("Könyvek/Jókai.epub").is_none() && shelf.find("Letöltött/x.epub").is_some());
        assert_eq!(shelf.find("Könyvek/Gárdonyi/Egri csillagok.epub").unwrap().title, "Egri csillagok", "not read again");
    }
}
