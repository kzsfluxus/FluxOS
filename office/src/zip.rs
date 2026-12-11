//! Minimal ZIP reader and writer for office documents: stored and deflated
//! entries, no encryption, no ZIP64 (parts over 4 GB are not a concern here).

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

struct Entry {
    name: String,
    method: u16,
    crc: u32,
    compressed: usize,
    size: usize,
    local_offset: usize,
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
            let method = u16_at(&data, o + 10)?;
            let crc = u32_at(&data, o + 16)?;
            let compressed = u32_at(&data, o + 20)?;
            let size = u32_at(&data, o + 24)?;
            let name_len = u16_at(&data, o + 28)? as usize;
            let extra_len = u16_at(&data, o + 30)? as usize;
            let comment_len = u16_at(&data, o + 32)? as usize;
            let local_offset = u32_at(&data, o + 42)?;
            if compressed == u32::MAX || size == u32::MAX || local_offset == u32::MAX {
                return Err(Error::Unsupported("ZIP64"));
            }
            let name_bytes = data.get(o + 46..o + 46 + name_len).ok_or(Error::Corrupt("név"))?;
            // Office files use UTF-8 names (flag bit 11) or plain ASCII.
            let name = String::from_utf8_lossy(name_bytes).replace('\\', "/");
            entries.push(Entry { name, method, crc, compressed: compressed as usize, size: size as usize, local_offset: local_offset as usize });
            o += 46 + name_len + extra_len + comment_len;
        }
        Ok(Archive { data, entries })
    }

    /// Entry names, in the order they are stored.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.entries.iter().map(|e| e.name.as_str())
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

/// DOS date/time of the entries: 2026-01-01 00:00 (office readers ignore it).
const DOS_TIME: u16 = 0;
const DOS_DATE: u16 = ((2026 - 1980) << 9) | (1 << 5) | 1;

impl Writer {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds an entry; `compress` false stores it as is (ODF's `mimetype` must be stored and first).
    pub fn add(&mut self, name: &str, data: &[u8], compress: bool) {
        let crc = crc32fast::hash(data);
        let packed;
        let (method, body): (u16, &[u8]) = if compress {
            packed = miniz_oxide::deflate::compress_to_vec(data, 6);
            (8, &packed)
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
            buf.extend(DOS_TIME.to_le_bytes());
            buf.extend(DOS_DATE.to_le_bytes());
            buf.extend(crc.to_le_bytes());
            buf.extend((body.len() as u32).to_le_bytes());
            buf.extend((data.len() as u32).to_le_bytes());
            buf.extend((name_b.len() as u16).to_le_bytes());
            buf.extend(0u16.to_le_bytes()); // extra
            if central {
                buf.extend(0u16.to_le_bytes()); // comment
                buf.extend(0u16.to_le_bytes()); // disk
                buf.extend(0u16.to_le_bytes()); // internal attributes
                buf.extend(0u32.to_le_bytes()); // external attributes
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
