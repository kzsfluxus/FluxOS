//! Minimal ZIP reader and writer: stored and deflated entries, no encryption,
//! no ZIP64. Used for office documents and by the archive manager (Z3b), which
//! also needs the entry details, old DOS code pages and safe extraction paths.

use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// Not a ZIP file, or a damaged one.
    Corrupt(&'static str),
    /// A part the document needs is missing.
    Missing(String),
    /// Compression method, encryption or ZIP64.
    Unsupported(&'static str),
    /// The declared size is beyond what we are willing to unpack.
    TooLarge,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Corrupt(why) => write!(f, "sérült ZIP-fájl ({why})"),
            Error::Missing(name) => write!(f, "hiányzó rész: {name}"),
            Error::Unsupported(what) => write!(f, "nem támogatott ZIP-változat ({what})"),
            Error::TooLarge => write!(f, "túl nagy fájlrész"),
        }
    }
}

/// Largest part we unpack (protects against "zip bombs").
pub const MAX_PART: usize = 512 * 1024 * 1024;

/// Largest number of entries we accept in one archive.
pub const MAX_ENTRIES: usize = 20_000;

/// Code page of names stored without the UTF-8 flag (old Windows and DOS tools
/// use the OEM code page of the system language).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CodePage {
    /// The ZIP specification's default (US).
    #[default]
    Cp437,
    /// Western Europe (German, French, English Windows).
    Cp850,
    /// Central Europe (Hungarian Windows).
    Cp852,
}

const CP437: &str = "ÇüéâäàåçêëèïîìÄÅÉæÆôöòûùÿÖÜ¢£¥₧ƒáíóúñÑªº¿⌐¬½¼¡«»░▒▓│┤╡╢╖╕╣║╗╝╜╛┐└┴┬├─┼╞╟╚╔╩╦╠═╬╧╨╤╥╙╘╒╓╫╪┘┌█▄▌▐▀αßΓπΣσµτΦΘΩδ∞φε∩≡±≥≤⌠⌡÷≈°∙·√ⁿ²■\u{a0}";
const CP850: &str = "ÇüéâäàåçêëèïîìÄÅÉæÆôöòûùÿÖÜø£Ø×ƒáíóúñÑªº¿®¬½¼¡«»░▒▓│┤ÁÂÀ©╣║╗╝¢¥┐└┴┬├─┼ãÃ╚╔╩╦╠═╬¤ðÐÊËÈıÍÎÏ┘┌█▄¦Ì▀ÓßÔÒõÕµþÞÚÛÙýÝ¯´\u{ad}±‗¾¶§÷¸°¨·¹³²■\u{a0}";
const CP852: &str = "ÇüéâäůćçłëŐőîŹÄĆÉĹĺôöĽľŚśÖÜŤťŁ×čáíóúĄąŽžĘę¬źČş«»░▒▓│┤ÁÂĚŞ╣║╗╝Żż┐└┴┬├─┼Ăă╚╔╩╦╠═╬¤đĐĎËďŇÍÎě┘┌█▄ŢŮ▀ÓßÔŃńňŠšŔÚŕŰýÝţ´\u{ad}˝˛ˇ˘§÷¸°¨˙űŘř■\u{a0}";

impl CodePage {
    /// Decodes a name: UTF-8 when flagged or valid, otherwise this code page.
    pub fn decode(self, bytes: &[u8], utf8_flag: bool) -> String {
        if utf8_flag || bytes.is_ascii() {
            return String::from_utf8_lossy(bytes).into_owned();
        }
        if let Ok(s) = std::str::from_utf8(bytes) {
            return s.to_string();
        }
        let table: Vec<char> = match self {
            CodePage::Cp437 => CP437,
            CodePage::Cp850 => CP850,
            CodePage::Cp852 => CP852,
        }
        .chars()
        .collect();
        bytes.iter().map(|&b| if b < 0x80 { b as char } else { table[b as usize - 0x80] }).collect()
    }
}

struct Entry {
    name: String,
    method: u16,
    crc: u32,
    compressed: usize,
    size: usize,
    local_offset: usize,
    dos_time: u16,
    dos_date: u16,
    symlink: bool,
}

/// What the archive says about one entry.
#[derive(Debug, Clone, PartialEq)]
pub struct Info {
    /// The name as stored (folders end in "/").
    pub name: String,
    pub size: usize,
    pub compressed: usize,
    /// A folder entry (name ends in "/").
    pub is_dir: bool,
    /// A Unix symbolic link: never extracted.
    pub symlink: bool,
    /// Stored (0) and deflated (8) can be unpacked.
    pub supported: bool,
    /// Last modified, local time: (year, month, day, hour, minute).
    pub modified: Option<(i32, u32, u32, u32, u32)>,
}

/// A ZIP file read into memory.
pub struct Archive {
    data: Vec<u8>,
    entries: Vec<Entry>,
}

fn u16_at(d: &[u8], o: usize) -> Result<u16, Error> {
    d.get(o..o + 2).map(|b| u16::from_le_bytes([b[0], b[1]])).ok_or(Error::Corrupt("rövid"))
}

fn u32_at(d: &[u8], o: usize) -> Result<u32, Error> {
    d.get(o..o + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])).ok_or(Error::Corrupt("rövid"))
}

impl Archive {
    pub fn open(data: Vec<u8>) -> Result<Self, Error> {
        Self::open_with(data, CodePage::default())
    }

    /// Opens an archive whose names without the UTF-8 flag are in `cp`.
    pub fn open_with(data: Vec<u8>, cp: CodePage) -> Result<Self, Error> {
        // The end-of-central-directory record is in the last 64 KiB + 22 bytes.
        let start = data.len().saturating_sub(65_535 + 22);
        let eocd = (start..data.len().saturating_sub(21))
            .rev()
            .find(|&i| data[i..i + 4] == [0x50, 0x4b, 0x05, 0x06])
            .ok_or(Error::Corrupt("nincs könyvtár"))?;
        let count = u16_at(&data, eocd + 10)? as usize;
        let cd_offset = u32_at(&data, eocd + 16)?;
        if cd_offset == u32::MAX || count == u16::MAX as usize {
            return Err(Error::Unsupported("ZIP64"));
        }
        if count > MAX_ENTRIES {
            return Err(Error::TooLarge);
        }
        let mut entries = Vec::with_capacity(count);
        let mut o = cd_offset as usize;
        for _ in 0..count {
            if u32_at(&data, o)? != 0x0201_4b50 {
                return Err(Error::Corrupt("könyvtárbejegyzés"));
            }
            let flags = u16_at(&data, o + 8)?;
            if flags & 1 != 0 {
                return Err(Error::Unsupported("titkosítás"));
            }
            let made_by = u16_at(&data, o + 4)?;
            let method = u16_at(&data, o + 10)?;
            let dos_time = u16_at(&data, o + 12)?;
            let dos_date = u16_at(&data, o + 14)?;
            let crc = u32_at(&data, o + 16)?;
            let compressed = u32_at(&data, o + 20)?;
            let size = u32_at(&data, o + 24)?;
            let name_len = u16_at(&data, o + 28)? as usize;
            let extra_len = u16_at(&data, o + 30)? as usize;
            let comment_len = u16_at(&data, o + 32)? as usize;
            let external = u32_at(&data, o + 38)?;
            let local_offset = u32_at(&data, o + 42)?;
            if compressed == u32::MAX || size == u32::MAX || local_offset == u32::MAX {
                return Err(Error::Unsupported("ZIP64"));
            }
            let name_bytes = data.get(o + 46..o + 46 + name_len).ok_or(Error::Corrupt("név"))?;
            let name = cp.decode(name_bytes, flags & (1 << 11) != 0).replace('\\', "/");
            // Made on Unix (host 3) with the file type "symbolic link" in the mode bits.
            let symlink = made_by >> 8 == 3 && (external >> 16) & 0o170000 == 0o120000;
            entries.push(Entry {
                name,
                method,
                crc,
                compressed: compressed as usize,
                size: size as usize,
                local_offset: local_offset as usize,
                dos_time,
                dos_date,
                symlink,
            });
            o += 46 + name_len + extra_len + comment_len;
        }
        Ok(Archive { data, entries })
    }

    /// Entry names, in the order they are stored.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.entries.iter().map(|e| e.name.as_str())
    }

    /// Details of every entry, in the order they are stored.
    pub fn entries(&self) -> Vec<Info> {
        self.entries
            .iter()
            .map(|e| Info {
                name: e.name.clone(),
                size: e.size,
                compressed: e.compressed,
                is_dir: e.name.ends_with('/'),
                symlink: e.symlink,
                supported: e.method == 0 || e.method == 8,
                modified: from_dos(e.dos_date, e.dos_time),
            })
            .collect()
    }

    pub fn contains(&self, name: &str) -> bool {
        self.entries.iter().any(|e| e.name == name)
    }

    pub fn read(&self, name: &str) -> Result<Vec<u8>, Error> {
        let e = self.entries.iter().find(|e| e.name == name).ok_or_else(|| Error::Missing(name.to_string()))?;
        if e.size > MAX_PART {
            return Err(Error::TooLarge);
        }
        let o = e.local_offset;
        if u32_at(&self.data, o)? != 0x0403_4b50 {
            return Err(Error::Corrupt("helyi fejléc"));
        }
        let start = o + 30 + u16_at(&self.data, o + 26)? as usize + u16_at(&self.data, o + 28)? as usize;
        let raw = self.data.get(start..start + e.compressed).ok_or(Error::Corrupt("adat"))?;
        let out = match e.method {
            0 => raw.to_vec(),
            8 => miniz_oxide::inflate::decompress_to_vec_with_limit(raw, e.size.max(1)).map_err(|_| Error::Corrupt("tömörítés"))?,
            _ => return Err(Error::Unsupported("tömörítési mód")),
        };
        if out.len() != e.size || crc32fast::hash(&out) != e.crc {
            return Err(Error::Corrupt("ellenőrzőösszeg"));
        }
        Ok(out)
    }

    pub fn read_string(&self, name: &str) -> Result<String, Error> {
        let bytes = self.read(name)?;
        Ok(String::from_utf8(bytes).unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned()))
    }
}

/// Builds a ZIP file in memory.
#[derive(Default)]
pub struct Writer {
    out: Vec<u8>,
    central: Vec<u8>,
    count: u16,
}

/// DOS date/time of office parts: 2026-01-01 00:00 (office readers ignore it).
const DOS_TIME: u16 = 0;
const DOS_DATE: u16 = ((2026 - 1980) << 9) | (1 << 5) | 1;

/// (date, time) in DOS format from local time; years outside 1980–2107 are clamped.
pub fn to_dos(year: i32, month: u32, day: u32, hour: u32, minute: u32, second: u32) -> (u16, u16) {
    let (year, month, day) = if year < 1980 { (1980, 1, 1) } else if year > 2107 { (2107, 12, 31) } else { (year, month, day) };
    let date = (((year - 1980) as u16) << 9) | ((month as u16) << 5) | day as u16;
    let time = ((hour as u16) << 11) | ((minute as u16) << 5) | (second as u16 / 2);
    (date, time)
}

fn from_dos(date: u16, time: u16) -> Option<(i32, u32, u32, u32, u32)> {
    let (month, day) = ((date >> 5 & 15) as u32, (date & 31) as u32);
    let (hour, minute) = ((time >> 11) as u32, (time >> 5 & 63) as u32);
    ((1..=12).contains(&month) && (1..=31).contains(&day) && hour < 24 && minute < 60).then_some(((date >> 9) as i32 + 1980, month, day, hour, minute))
}

/// Largest archive the writer makes (the format without ZIP64 ends at 4 GiB).
pub const MAX_WRITE: usize = 2 * 1024 * 1024 * 1024 - 1;

/// Turns a stored name into a relative path that is safe to create inside the
/// target folder: no absolute paths, drive letters or "..", no characters that
/// Windows cannot store. `None` when nothing usable is left or it tries to
/// climb out of the folder.
pub fn safe_path(name: &str) -> Option<String> {
    let name = name.replace('\\', "/");
    let name = match name.as_bytes() {
        [d, b':', ..] if d.is_ascii_alphabetic() => &name[2..],
        _ => &name[..],
    };
    let mut parts = Vec::new();
    for part in name.split('/') {
        match part {
            "" | "." => continue,
            ".." => return None,
            _ => {}
        }
        let clean: String = part
            .chars()
            .map(|c| if c.is_control() || "<>:\"|?*".contains(c) { '_' } else { c })
            .collect();
        let clean = clean.trim_end_matches(['.', ' ']).trim_start();
        if clean.is_empty() {
            return None;
        }
        parts.push(clean.to_string());
    }
    (!parts.is_empty()).then(|| parts.join("/"))
}

impl Writer {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds an entry; `compress` false stores it as is (ODF's `mimetype` must be stored and first).
    pub fn add(&mut self, name: &str, data: &[u8], compress: bool) {
        self.add_at(name, data, compress, (DOS_DATE, DOS_TIME));
    }

    /// Adds a folder entry ("name/").
    pub fn add_dir(&mut self, name: &str, dos: (u16, u16)) {
        let name = format!("{}/", name.trim_end_matches('/'));
        self.add_at(&name, b"", false, dos);
    }

    /// Bytes written so far (the archive will be a little larger).
    pub fn len(&self) -> usize {
        self.out.len() + self.central.len()
    }

    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// Entries added so far.
    pub fn count(&self) -> usize {
        self.count as usize
    }

    /// Adds an entry with its (date, time) in DOS format (see `to_dos`).
    /// Deflated data that would not be smaller is stored instead.
    pub fn add_at(&mut self, name: &str, data: &[u8], compress: bool, (dos_date, dos_time): (u16, u16)) {
        let crc = crc32fast::hash(data);
        let packed;
        let (method, body): (u16, &[u8]) = if compress {
            packed = miniz_oxide::deflate::compress_to_vec(data, 6);
            if packed.len() < data.len() { (8, &packed) } else { (0, data) }
        } else {
            (0, data)
        };
        let offset = self.out.len() as u32;
        let name_b = name.as_bytes();
        let flags: u16 = 1 << 11; // UTF-8 names
        let header = |buf: &mut Vec<u8>, central: bool| {
            buf.extend(if central { 0x0201_4b50u32 } else { 0x0403_4b50u32 }.to_le_bytes());
            if central {
                buf.extend(20u16.to_le_bytes()); // made by
            }
            buf.extend(20u16.to_le_bytes()); // needed to extract
            buf.extend(flags.to_le_bytes());
            buf.extend(method.to_le_bytes());
            buf.extend(dos_time.to_le_bytes());
            buf.extend(dos_date.to_le_bytes());
            buf.extend(crc.to_le_bytes());
            buf.extend((body.len() as u32).to_le_bytes());
            buf.extend((data.len() as u32).to_le_bytes());
            buf.extend((name_b.len() as u16).to_le_bytes());
            buf.extend(0u16.to_le_bytes()); // extra
            if central {
                buf.extend(0u16.to_le_bytes()); // comment
                buf.extend(0u16.to_le_bytes()); // disk
                buf.extend(0u16.to_le_bytes()); // internal attributes
                buf.extend(if name.ends_with('/') { 0x10u32 } else { 0 }.to_le_bytes()); // external attributes (DOS folder)
                buf.extend(offset.to_le_bytes());
            }
            buf.extend(name_b);
        };
        header(&mut self.out, false);
        self.out.extend(body);
        header(&mut self.central, true);
        self.count += 1;
    }

    pub fn finish(mut self) -> Vec<u8> {
        let cd_offset = self.out.len() as u32;
        let cd_size = self.central.len() as u32;
        self.out.extend(&self.central);
        self.out.extend(0x0605_4b50u32.to_le_bytes());
        self.out.extend([0u8; 4]); // disk numbers
        self.out.extend(self.count.to_le_bytes());
        self.out.extend(self.count.to_le_bytes());
        self.out.extend(cd_size.to_le_bytes());
        self.out.extend(cd_offset.to_le_bytes());
        self.out.extend(0u16.to_le_bytes());
        self.out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_stored_and_deflated() {
        let mut w = Writer::new();
        w.add("mimetype", b"application/vnd.oasis.opendocument.spreadsheet", false);
        let big = "árvíztűrő tükörfúrógép ".repeat(500);
        w.add("content/ékezetes név.xml", big.as_bytes(), true);
        w.add("üres", b"", true);
        let bytes = w.finish();
        assert!(bytes.len() < big.len() / 4, "deflate works: {} bytes", bytes.len());
        assert_eq!(&bytes[30..38], b"mimetype", "first entry's name right after its header");
        let a = Archive::open(bytes).unwrap();
        assert_eq!(a.names().collect::<Vec<_>>(), vec!["mimetype", "content/ékezetes név.xml", "üres"]);
        assert_eq!(a.read_string("content/ékezetes név.xml").unwrap(), big);
        assert_eq!(a.read("üres").unwrap(), Vec::<u8>::new());
        assert_eq!(a.read("nincs").unwrap_err(), Error::Missing("nincs".into()));
    }

    #[test]
    fn entry_details_times_and_folders() {
        let mut w = Writer::new();
        let dos = to_dos(2026, 12, 13, 10, 41, 7);
        w.add_dir("Képek", dos);
        w.add_at("Képek/a.txt", &b"x".repeat(1000), true, dos);
        w.add_at("tömör.png", b"\x89PNG", true, to_dos(1970, 1, 1, 0, 0, 0));
        assert_eq!(w.count(), 3);
        let a = Archive::open(w.finish()).unwrap();
        let e = a.entries();
        assert_eq!(e[0].name, "Képek/");
        assert!(e[0].is_dir && !e[1].is_dir && e.iter().all(|i| i.supported && !i.symlink));
        assert_eq!(e[1].modified, Some((2026, 12, 13, 10, 41)));
        assert!(e[1].compressed < 100 && e[1].size == 1000);
        assert_eq!((e[2].compressed, e[2].modified), (4, Some((1980, 1, 1, 0, 0))), "not smaller: stored; old dates clamped");
        assert_eq!(a.read("tömör.png").unwrap(), b"\x89PNG");
    }

    #[test]
    fn old_code_pages() {
        // "őzűtő.txt" as Hungarian Windows writes it (CP852, no UTF-8 flag).
        let cp852 = [0x8B, b'z', 0xFB, b't', 0x8B, b'.', b't', b'x', b't'];
        assert_eq!(CodePage::Cp852.decode(&cp852, false), "őzűtő.txt");
        assert_eq!(CodePage::Cp437.decode(&[0x82, 0x81], false), "éü");
        assert_eq!(CodePage::Cp850.decode(&[0x8A, 0x85], false), "èà");
        assert_eq!(CodePage::Cp852.decode("ő".as_bytes(), false), "ő", "valid UTF-8 without the flag stays UTF-8");
        for t in [CP437, CP850, CP852] {
            assert_eq!(t.chars().count(), 128);
        }
    }

    #[test]
    fn safe_paths() {
        assert_eq!(safe_path("a/b/c.txt").as_deref(), Some("a/b/c.txt"));
        assert_eq!(safe_path("/etc/passwd").as_deref(), Some("etc/passwd"));
        assert_eq!(safe_path("C:\\Windows\\x.dll").as_deref(), Some("Windows/x.dll"));
        assert_eq!(safe_path("./a//b/").as_deref(), Some("a/b"));
        assert_eq!(safe_path("../../x"), None);
        assert_eq!(safe_path("a/../../x"), None);
        assert_eq!(safe_path("a/b/.."), None);
        assert_eq!(safe_path("mi?:*.txt").as_deref(), Some("mi___.txt"));
        assert_eq!(safe_path("pont. ").as_deref(), Some("pont"));
        assert_eq!(safe_path("..."), None);
        assert_eq!(safe_path(""), None);
    }

    #[test]
    fn symlinks_and_too_many_entries() {
        let mut w = Writer::new();
        w.add("link", b"/etc/passwd", false);
        let mut bytes = w.finish();
        let cd = bytes.windows(4).position(|x| x == [0x50, 0x4b, 0x01, 0x02]).unwrap();
        bytes[cd + 5] = 3; // made by Unix
        bytes[cd + 38..cd + 42].copy_from_slice(&((0o120777u32) << 16).to_le_bytes());
        assert!(Archive::open(bytes).unwrap().entries()[0].symlink);

        let mut w = Writer::new();
        for i in 0..=MAX_ENTRIES {
            w.add(&format!("{i}"), b"", false);
        }
        assert_eq!(Archive::open(w.finish()).err(), Some(Error::TooLarge));
    }

    #[test]
    fn rejects_garbage_and_detects_damage() {
        assert!(matches!(Archive::open(b"nem zip".to_vec()), Err(Error::Corrupt(_))));
        let mut w = Writer::new();
        w.add("a.txt", b"hello hello hello hello", true);
        let mut bytes = w.finish();
        bytes[40] ^= 0xFF; // inside the compressed data
        let a = Archive::open(bytes).unwrap();
        assert!(a.read("a.txt").is_err());
    }
}
