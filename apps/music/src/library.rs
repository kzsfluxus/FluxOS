//! The music library: every sound file under Dokumentumok/Zene, with its tags.
//! Tags are read once and kept in the app's data (path + size + modification
//! time tell whether a file changed), so a restart reads nothing again.

use crate::tags::{self, Tags};
use fluxos_egui::files::{self, Entry, Error, Pending};

/// The library's folder (under Dokumentumok, the root of the shared space).
pub const FOLDER: &str = "Zene";
pub const EXTENSIONS: [&str; 8] = ["mp3", "m4a", "aac", "ogg", "oga", "opus", "flac", "wav"];
const CACHE_HEADER: &str = "FLUXOS-MUSIC 1";

pub fn is_audio(name: &str) -> bool {
    match name.rfind('.') {
        Some(i) if i > 0 => EXTENSIONS.contains(&name[i + 1..].to_lowercase().as_str()),
        _ => false,
    }
}

pub fn file_stem(path: &str) -> String {
    let base = path.rsplit('/').next().unwrap_or(path);
    match base.rfind('.') {
        Some(i) if i > 0 => base[..i].to_string(),
        _ => base.to_string(),
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Track {
    pub path: String,
    pub size: u64,
    pub modified_ms: f64,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub track: Option<u32>,
    pub disc: Option<u32>,
}

impl Track {
    pub fn new(path: &str, size: u64, modified_ms: f64, t: &Tags) -> Self {
        Track {
            path: path.to_string(),
            size,
            modified_ms,
            title: if t.title.is_empty() { file_stem(path) } else { t.title.clone() },
            artist: t.artist.clone(),
            album: t.album.clone(),
            track: t.track,
            disc: t.disc,
        }
    }

    /// Matches every word of the search (any order, case- and accent-insensitive).
    pub fn matches(&self, words: &[String]) -> bool {
        let hay = fold(&format!("{} {} {} {}", self.title, self.artist, self.album, file_stem(&self.path)));
        words.iter().all(|w| hay.contains(w.as_str()))
    }
}

/// Lower case without accents (for searching and sorting).
pub fn fold(s: &str) -> String {
    s.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'ö' | 'õ' | 'ő' => 'o',
            'ú' | 'ù' | 'û' | 'ü' | 'ű' => 'u',
            'ç' => 'c',
            'ñ' => 'n',
            c => c,
        })
        .collect()
}

pub fn search_words(q: &str) -> Vec<String> {
    fold(q).split_whitespace().map(str::to_string).collect()
}

#[derive(Default)]
pub struct Library {
    /// Sorted: artist, album, disc, track number, title.
    pub tracks: Vec<Track>,
}

fn esc(s: &str) -> String {
    s.replace('\\', "\\\\").replace('\t', "\\t").replace('\n', "\\n")
}

fn unesc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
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

impl Library {
    pub fn sort(&mut self) {
        self.tracks.sort_by(|a, b| {
            let key = |t: &Track| (fold(&t.artist), fold(&t.album), t.disc.unwrap_or(0), t.track.unwrap_or(0), fold(&t.title), t.path.clone());
            key(a).cmp(&key(b))
        });
    }

    pub fn find(&self, path: &str) -> Option<&Track> {
        self.tracks.iter().find(|t| t.path == path)
    }

    pub fn serialize(&self) -> String {
        let mut s = format!("{CACHE_HEADER}\n");
        for t in &self.tracks {
            let n = |v: Option<u32>| v.map(|x| x.to_string()).unwrap_or_default();
            s += &format!(
                "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
                esc(&t.path),
                t.size,
                t.modified_ms,
                esc(&t.title),
                esc(&t.artist),
                esc(&t.album),
                n(t.track),
                n(t.disc)
            );
        }
        s
    }

    pub fn parse(s: &str) -> Library {
        let mut lines = s.lines();
        if lines.next() != Some(CACHE_HEADER) {
            return Library::default();
        }
        let tracks = lines
            .filter_map(|l| {
                let f: Vec<&str> = l.split('\t').collect();
                if f.len() != 8 {
                    return None;
                }
                Some(Track {
                    path: unesc(f[0]),
                    size: f[1].parse().ok()?,
                    modified_ms: f[2].parse().ok()?,
                    title: unesc(f[3]),
                    artist: unesc(f[4]),
                    album: unesc(f[5]),
                    track: f[6].parse().ok(),
                    disc: f[7].parse().ok(),
                })
            })
            .collect();
        let mut lib = Library { tracks };
        lib.sort();
        lib
    }
}

/// Reads the tags of one file in a few RANGE_READs: the head, more of it if a
/// tag is longer, and the last 128 bytes for an old MP3 tag.
pub struct TagReader {
    pub path: String,
    want_cover: bool,
    hungarian: bool,
    stage: Stage,
    head: Vec<u8>,
    tags: Tags,
}

enum Stage {
    Head(u32, Pending<Vec<u8>>),
    Tail(Pending<Vec<u8>>),
    Done,
}

impl TagReader {
    pub fn new(path: &str, want_cover: bool, hungarian: bool) -> Self {
        TagReader {
            path: path.to_string(),
            want_cover,
            hungarian,
            stage: Stage::Head(tags::HEAD, files::read_range(path, 0, tags::HEAD)),
            head: Vec::new(),
            tags: Tags::default(),
        }
    }

    /// `Some` once, when done. A file that cannot be read has no tags (its name is its title).
    pub fn update(&mut self) -> Option<Result<Tags, Error>> {
        loop {
            match &mut self.stage {
                Stage::Head(asked, p) => {
                    let asked = *asked;
                    let r = p.poll()?;
                    match r {
                        Err(e) => {
                            self.stage = Stage::Done;
                            return Some(Err(e));
                        }
                        Ok(bytes) => {
                            let full = (bytes.len() as u32) < asked;
                            self.head = bytes;
                            match tags::needed(&self.head) {
                                Some(n) if !full && n > asked => {
                                    self.stage = Stage::Head(n, files::read_range(&self.path, 0, n));
                                }
                                _ => {
                                    self.tags = tags::parse(&self.head, self.hungarian, self.want_cover);
                                    self.head = Vec::new();
                                    if tags::wants_id3v1(&self.path, &self.tags) {
                                        self.stage = Stage::Tail(files::read_range(&self.path, -128, 128));
                                    } else {
                                        self.stage = Stage::Done;
                                        return Some(Ok(std::mem::take(&mut self.tags)));
                                    }
                                }
                            }
                        }
                    }
                }
                Stage::Tail(p) => {
                    let r = p.poll()?;
                    if let Ok(tail) = r {
                        tags::add_id3v1(&mut self.tags, &tail, self.hungarian);
                    }
                    self.stage = Stage::Done;
                    return Some(Ok(std::mem::take(&mut self.tags)));
                }
                Stage::Done => return None,
            }
        }
    }
}

/// Walks the folder, then reads the tags of new or changed files, one at a time.
pub struct Scan {
    dirs: Vec<String>,
    listing: Option<(String, Pending<Vec<Entry>>)>,
    found: Vec<(String, u64, f64)>,
    /// Files whose tags are still to be read (index into `found`).
    todo: Vec<usize>,
    reading: Option<(usize, TagReader)>,
    old: Library,
    new: Vec<Track>,
    hungarian: bool,
    pub listed: bool,
    pub made_folder: Option<Pending<()>>,
}

impl Scan {
    pub fn new(old: Library, hungarian: bool) -> Self {
        Scan {
            dirs: vec![],
            listing: Some((FOLDER.to_string(), files::list(FOLDER))),
            found: vec![],
            todo: vec![],
            reading: None,
            old,
            new: vec![],
            hungarian,
            listed: false,
            made_folder: None,
        }
    }

    /// (done, all) files whose tags are known.
    pub fn progress(&self) -> (usize, usize) {
        (self.found.len() - self.todo.len() - self.reading.is_some() as usize, self.found.len())
    }

    /// Advances; `Some(library)` when finished.
    pub fn update(&mut self) -> Option<Library> {
        for _ in 0..64 {
            if let Some(p) = &mut self.made_folder {
                let _ = p.poll()?; // if it could not be made, the library is simply empty
                self.made_folder = None;
            }
            if let Some((dir, p)) = &mut self.listing {
                let r = p.poll()?;
                let dir = dir.clone();
                self.listing = None;
                match r {
                    Ok(entries) => {
                        for e in entries {
                            let path = format!("{dir}/{}", e.name);
                            if e.is_dir {
                                self.dirs.push(path);
                            } else if is_audio(&e.name) {
                                self.found.push((path, e.size, e.modified_ms));
                            }
                        }
                    }
                    // No music folder yet: make it, so it is there to copy music into.
                    Err(Error::NotFound) if dir == FOLDER => self.made_folder = Some(files::mkdir(FOLDER)),
                    Err(_) => {}
                }
                if let Some(d) = self.dirs.pop() {
                    self.listing = Some((d.clone(), files::list(&d)));
                    continue;
                }
                self.listed = true;
                for (i, (path, size, mtime)) in self.found.iter().enumerate() {
                    match self.old.find(path).filter(|t| t.size == *size && t.modified_ms == *mtime) {
                        Some(t) => self.new.push(t.clone()),
                        None => self.todo.push(i),
                    }
                }
                self.todo.reverse();
                continue;
            }
            if let Some((i, r)) = &mut self.reading {
                let tags = r.update()?.unwrap_or_default();
                let (path, size, mtime) = &self.found[*i];
                self.new.push(Track::new(path, *size, *mtime, &tags));
                self.reading = None;
                continue;
            }
            match self.todo.pop() {
                Some(i) => self.reading = Some((i, TagReader::new(&self.found[i].0, false, self.hungarian))),
                None => {
                    let mut lib = Library { tracks: std::mem::take(&mut self.new) };
                    lib.sort();
                    return Some(lib);
                }
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tags::build::*;
    use fluxos_egui::sys;

    fn run(mut s: Scan) -> Library {
        for _ in 0..10_000 {
            if let Some(l) = s.update() {
                return l;
            }
        }
        panic!("scan never finished")
    }

    #[test]
    fn scans_reads_tags_once_and_keeps_them() {
        sys::test_put_shared("Zene/Kaláka/01 Őszi dal.mp3", &id3v23(&[("TIT2", &utf16_text("Őszi dal")), ("TPE1", b"\x00Kal\xe1ka"), ("TRCK", b"\x001")]));
        sys::test_put_shared("Zene/Kaláka/02.mp3", &id3v23(&[("TIT2", b"\x00Esti dal"), ("TPE1", b"\x00Kal\xe1ka"), ("TRCK", b"\x002")]));
        sys::test_put_shared("Zene/névtelen felvétel.wav", b"RIFF....WAVE");
        sys::test_put_shared("Zene/borító.jpg", b"\xff\xd8");
        let lib = run(Scan::new(Library::default(), true));
        let titles: Vec<_> = lib.tracks.iter().map(|t| t.title.as_str()).collect();
        assert_eq!(titles, vec!["névtelen felvétel", "Őszi dal", "Esti dal"], "no artist first, then by track number");
        assert_eq!(lib.tracks[1].artist, "Kaláka");
        // Cached: the same tracks come back without reading (a changed file is read again).
        let again = Library::parse(&lib.serialize());
        assert_eq!(again.tracks, lib.tracks);
        sys::test_put_shared("Zene/Kaláka/02.mp3", &id3v23(&[("TIT2", b"\x00\xdaj c\xedm")]));
        let lib2 = run(Scan::new(again, true));
        assert!(lib2.tracks.iter().any(|t| t.title == "Új cím"), "changed size → read again");
    }

    #[test]
    fn makes_the_folder_when_missing_and_searches() {
        let lib = run(Scan::new(Library::default(), false));
        let _ = lib;
        let t = Track::new("Zene/x.mp3", 1, 0.0, &Tags { title: "Kőszívű ember".into(), artist: "Jókai".into(), ..Tags::default() });
        assert!(t.matches(&search_words("koszivu JOKAI")) && !t.matches(&search_words("petőfi")));
        assert!(is_audio("a.FLAC") && is_audio("b.opus") && !is_audio("c.txt") && !is_audio(".mp3"));
    }
}
