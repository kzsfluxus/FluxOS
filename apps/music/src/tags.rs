//! Reads what a music file says about itself: title, artist, album, track and
//! disc number, and the cover picture. ID3v2.2/2.3/2.4 and ID3v1 (MP3), Vorbis
//! comments (Ogg Vorbis, Opus, FLAC) and FLAC pictures. Anything else (M4A,
//! WAV) keeps the file name as its title.
//!
//! Only the start of a file is needed (the ID3v1 tag is the last 128 bytes):
//! [`needed`] says how much, so the app reads with RANGE_READ, not the whole file.

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Tags {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub track: Option<u32>,
    pub disc: Option<u32>,
    /// The picture's bytes (JPEG or PNG), front cover preferred.
    pub cover: Option<Vec<u8>>,
}

impl Tags {
    fn fill_from(&mut self, other: Tags) {
        let keep = |a: &mut String, b: String| {
            if a.is_empty() {
                *a = b;
            }
        };
        keep(&mut self.title, other.title);
        keep(&mut self.artist, other.artist);
        keep(&mut self.album, other.album);
        self.track = self.track.or(other.track);
        self.disc = self.disc.or(other.disc);
        if self.cover.is_none() {
            self.cover = other.cover;
        }
    }

    pub fn is_empty(&self) -> bool {
        self.title.is_empty() && self.artist.is_empty() && self.album.is_empty()
    }
}

/// The first read: enough for nearly every tag without a large cover.
pub const HEAD: u32 = 256 * 1024;
/// The most we ever read for tags.
pub const MAX: u32 = 16 * 1024 * 1024;

/// Text in the old 8-bit tags. Latin-1 by the book, but Hungarian taggers wrote
/// Windows-1250, whose Hungarian letters differ from Latin-1 only in ő and ű.
fn latin(bytes: &[u8], hungarian: bool) -> String {
    bytes
        .iter()
        .map(|&b| match (hungarian, b) {
            (true, 0xF5) => 'ő',
            (true, 0xFB) => 'ű',
            (true, 0xD5) => 'Ő',
            (true, 0xDB) => 'Ű',
            _ => b as char,
        })
        .collect()
}

fn utf16(bytes: &[u8], big_endian: bool) -> String {
    let units: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|c| if big_endian { u16::from_be_bytes([c[0], c[1]]) } else { u16::from_le_bytes([c[0], c[1]]) })
        .collect();
    String::from_utf16_lossy(&units)
}

/// An ID3v2 text in its encoding (0 Latin-1, 1 UTF-16 with BOM, 2 UTF-16BE, 3 UTF-8).
fn id3_text(enc: u8, bytes: &[u8], hungarian: bool) -> String {
    let s = match enc {
        0 => latin(bytes, hungarian),
        1 => match bytes {
            [0xFF, 0xFE, rest @ ..] => utf16(rest, false),
            [0xFE, 0xFF, rest @ ..] => utf16(rest, true),
            _ => utf16(bytes, false),
        },
        2 => utf16(bytes, true),
        _ => String::from_utf8_lossy(bytes).into_owned(),
    };
    // Several values are separated by NUL (v2.4): keep them, readable.
    let parts: Vec<&str> = s.split('\0').map(str::trim).filter(|p| !p.is_empty()).collect();
    parts.join(", ")
}

/// Splits "text NUL rest" for the encoding (NUL is two bytes in UTF-16).
fn split_terminated(enc: u8, bytes: &[u8]) -> (&[u8], &[u8]) {
    if enc == 1 || enc == 2 {
        let mut i = 0;
        while i + 1 < bytes.len() {
            if bytes[i] == 0 && bytes[i + 1] == 0 {
                return (&bytes[..i], &bytes[i + 2..]);
            }
            i += 2;
        }
        (bytes, &[])
    } else {
        match bytes.iter().position(|&b| b == 0) {
            Some(i) => (&bytes[..i], &bytes[i + 1..]),
            None => (bytes, &[]),
        }
    }
}

fn number(s: &str) -> Option<u32> {
    s.split('/').next()?.trim().parse().ok().filter(|&n| n > 0)
}

fn synchsafe(b: &[u8]) -> usize {
    b.iter().take(4).fold(0, |acc, &x| (acc << 7) | (x & 0x7F) as usize)
}

fn be32(b: &[u8]) -> usize {
    b.iter().take(4).fold(0, |acc, &x| (acc << 8) | x as usize)
}

fn le32(b: &[u8]) -> usize {
    b.iter().take(4).rev().fold(0, |acc, &x| (acc << 8) | x as usize)
}

/// Removes ID3 unsynchronisation (0xFF 0x00 → 0xFF).
fn resync(b: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        out.push(b[i]);
        if b[i] == 0xFF && b.get(i + 1) == Some(&0) {
            i += 1;
        }
        i += 1;
    }
    out
}

/// The length of an ID3v2 tag at the start (header included), if there is one.
fn id3v2_len(d: &[u8]) -> Option<usize> {
    (d.len() >= 10 && &d[..3] == b"ID3" && d[3] <= 4).then(|| {
        let footer = if d[5] & 0x10 != 0 { 10 } else { 0 };
        10 + synchsafe(&d[6..10]) + footer
    })
}

/// How many bytes from the start the tags need, if more than `head` holds
/// (`head` is what was read so far; a guess for Ogg, exact otherwise).
pub fn needed(head: &[u8]) -> Option<u32> {
    let n = if let Some(n) = id3v2_len(head) {
        // FLAC (rarely) behind an ID3 tag: what follows decides.
        match head.get(n..) {
            Some(rest) if rest.starts_with(b"fLaC") => n + flac_len(rest).unwrap_or(0),
            _ => n,
        }
    } else if head.starts_with(b"fLaC") {
        flac_len(head)?
    } else if head.starts_with(b"OggS") {
        if ogg_packets(head, 2).len() >= 2 {
            return None;
        }
        head.len() * 4
    } else {
        return None;
    };
    (n > head.len()).then_some(n.min(MAX as usize) as u32)
}

fn parse_id3v2(d: &[u8], hungarian: bool, want_cover: bool) -> Tags {
    let mut tags = Tags::default();
    let Some(total) = id3v2_len(d) else { return tags };
    let ver = d[3];
    let flags = d[5];
    let end = (10 + synchsafe(&d[6..10])).min(d.len());
    let mut body = d[10..end].to_vec();
    if flags & 0x80 != 0 && ver < 4 {
        body = resync(&body);
    }
    let _ = total;
    let mut o = 0;
    if flags & 0x40 != 0 {
        o = if ver == 4 { synchsafe(&body) } else { be32(&body) + 4 };
    }
    let mut cover: Option<(u8, Vec<u8>)> = None;
    let (id_len, head_len) = if ver == 2 { (3, 6) } else { (4, 10) };
    while o + head_len <= body.len() {
        let id = &body[o..o + id_len];
        if id[0] == 0 {
            break;
        }
        let size = match ver {
            2 => body[o + 3..o + 6].iter().fold(0, |a, &x| (a << 8) | x as usize),
            3 => be32(&body[o + 4..o + 8]),
            _ => synchsafe(&body[o + 4..o + 8]),
        };
        let fflags = if ver == 2 { 0 } else { body[o + 9] };
        let start = o + head_len;
        let stop = start.saturating_add(size).min(body.len());
        o = start.saturating_add(size);
        let mut data = body[start..stop].to_vec();
        if ver == 4 {
            if fflags & 0x0C != 0 {
                continue; // compressed or encrypted
            }
            if fflags & 0x01 != 0 {
                data = data.get(4..).map(<[u8]>::to_vec).unwrap_or_default();
            }
            if fflags & 0x02 != 0 {
                data = resync(&data);
            }
        } else if ver == 3 && fflags & 0xC0 != 0 {
            continue;
        }
        let Some((&enc, rest)) = data.split_first() else { continue };
        let text = || id3_text(enc, rest, hungarian);
        match id {
            b"TIT2" | b"TT2" => tags.title = text(),
            b"TPE1" | b"TP1" => tags.artist = text(),
            b"TPE2" | b"TP2" if tags.artist.is_empty() => tags.artist = text(),
            b"TALB" | b"TAL" => tags.album = text(),
            b"TRCK" | b"TRK" => tags.track = number(&text()),
            b"TPOS" | b"TPA" => tags.disc = number(&text()),
            b"APIC" if want_cover => {
                let (_mime, rest) = split_terminated(0, rest);
                let Some((&kind, rest)) = rest.split_first() else { continue };
                let (_desc, pic) = split_terminated(enc, rest);
                if cover.as_ref().is_none_or(|(k, _)| *k != 3 && kind == 3) && !pic.is_empty() {
                    cover = Some((kind, pic.to_vec()));
                }
            }
            b"PIC" if want_cover => {
                let Some(&kind) = rest.get(3) else { continue };
                let (_desc, pic) = split_terminated(enc, &rest[4..]);
                if cover.as_ref().is_none_or(|(k, _)| *k != 3 && kind == 3) && !pic.is_empty() {
                    cover = Some((kind, pic.to_vec()));
                }
            }
            _ => {}
        }
    }
    tags.cover = cover.map(|(_, p)| p);
    tags
}

/// The 128-byte tag at the end of an MP3.
pub fn parse_id3v1(d: &[u8], hungarian: bool) -> Tags {
    if d.len() != 128 || &d[..3] != b"TAG" {
        return Tags::default();
    }
    let field = |a: usize, b: usize| {
        let raw = &d[a..b];
        let raw = &raw[..raw.iter().position(|&x| x == 0).unwrap_or(raw.len())];
        latin(raw, hungarian).trim().to_string()
    };
    Tags {
        title: field(3, 33),
        artist: field(33, 63),
        album: field(63, 93),
        track: (d[125] == 0 && d[126] != 0).then_some(d[126] as u32),
        ..Tags::default()
    }
}

fn base64(s: &str) -> Vec<u8> {
    let val = |c: u8| match c {
        b'A'..=b'Z' => Some(c - b'A'),
        b'a'..=b'z' => Some(c - b'a' + 26),
        b'0'..=b'9' => Some(c - b'0' + 52),
        b'+' | b'-' => Some(62),
        b'/' | b'_' => Some(63),
        _ => None,
    };
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    let (mut acc, mut bits) = (0u32, 0);
    for v in s.bytes().filter_map(val) {
        acc = (acc << 6) | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    out
}

/// A FLAC PICTURE block (also base64 in METADATA_BLOCK_PICTURE): (type, data).
fn flac_picture(b: &[u8]) -> Option<(u32, Vec<u8>)> {
    let kind = be32(b.get(0..4)?) as u32;
    let mime_len = be32(b.get(4..8)?);
    let mut o = 8 + mime_len;
    let desc_len = be32(b.get(o..o + 4)?);
    o += 4 + desc_len + 16;
    let len = be32(b.get(o..o + 4)?);
    Some((kind, b.get(o + 4..o + 4 + len)?.to_vec()))
}

fn parse_vorbis_comment(b: &[u8], want_cover: bool) -> Tags {
    let mut tags = Tags::default();
    let mut cover: Option<(u32, Vec<u8>)> = None;
    let Some(vendor) = b.get(0..4).map(le32) else { return tags };
    let mut o = 4 + vendor;
    let Some(count) = b.get(o..o + 4).map(le32) else { return tags };
    o += 4;
    for _ in 0..count.min(10_000) {
        let Some(len) = b.get(o..o + 4).map(le32) else { break };
        let Some(entry) = b.get(o + 4..o + 4 + len) else { break };
        o += 4 + len;
        let entry = String::from_utf8_lossy(entry);
        let Some((key, value)) = entry.split_once('=') else { continue };
        let value = value.trim();
        let add = |field: &mut String| {
            if field.is_empty() {
                *field = value.to_string();
            } else if !value.is_empty() {
                *field = format!("{field}, {value}");
            }
        };
        match key.to_ascii_uppercase().as_str() {
            "TITLE" => add(&mut tags.title),
            "ARTIST" => add(&mut tags.artist),
            "ALBUMARTIST" if tags.artist.is_empty() => add(&mut tags.artist),
            "ALBUM" => add(&mut tags.album),
            "TRACKNUMBER" => tags.track = tags.track.or(number(value)),
            "DISCNUMBER" => tags.disc = tags.disc.or(number(value)),
            "METADATA_BLOCK_PICTURE" if want_cover => {
                if let Some((kind, pic)) = flac_picture(&base64(value)) {
                    if cover.as_ref().is_none_or(|(k, _)| *k != 3 && kind == 3) {
                        cover = Some((kind, pic));
                    }
                }
            }
            _ => {}
        }
    }
    tags.cover = cover.map(|(_, p)| p);
    tags
}

/// The length of the FLAC metadata (from "fLaC" to the last block's end).
fn flac_len(d: &[u8]) -> Option<usize> {
    let mut o = 4;
    loop {
        // The next block's header is not read yet: at least that much more is needed.
        let Some(h) = d.get(o..o + 4) else { return Some(o + 4) };
        let len = (h[1] as usize) << 16 | (h[2] as usize) << 8 | h[3] as usize;
        o += 4 + len;
        if h[0] & 0x80 != 0 || o > MAX as usize {
            return Some(o);
        }
    }
}

fn parse_flac(d: &[u8], want_cover: bool) -> Tags {
    let mut tags = Tags::default();
    let mut cover: Option<(u32, Vec<u8>)> = None;
    let mut o = 4;
    while let Some(h) = d.get(o..o + 4) {
        let len = (h[1] as usize) << 16 | (h[2] as usize) << 8 | h[3] as usize;
        let Some(block) = d.get(o + 4..o + 4 + len) else { break };
        match h[0] & 0x7F {
            4 => {
                let c = parse_vorbis_comment(block, want_cover);
                tags.fill_from(c);
            }
            6 if want_cover => {
                if let Some((kind, pic)) = flac_picture(block) {
                    if cover.as_ref().is_none_or(|(k, _)| *k != 3 && kind == 3) {
                        cover = Some((kind, pic));
                    }
                }
            }
            _ => {}
        }
        o += 4 + len;
        if h[0] & 0x80 != 0 {
            break;
        }
    }
    if tags.cover.is_none() {
        tags.cover = cover.map(|(_, p)| p);
    }
    tags
}

/// The first `want` complete packets of the first logical Ogg stream.
fn ogg_packets(d: &[u8], want: usize) -> Vec<Vec<u8>> {
    let mut packets = Vec::new();
    let mut cur = Vec::new();
    let mut o = 0;
    while packets.len() < want {
        let Some(h) = d.get(o..o + 27) else { break };
        if &h[..4] != b"OggS" {
            break;
        }
        let segs = h[26] as usize;
        let Some(table) = d.get(o + 27..o + 27 + segs) else { break };
        let mut p = o + 27 + segs;
        for &len in table {
            let Some(seg) = d.get(p..p + len as usize) else { return packets };
            cur.extend_from_slice(seg);
            p += len as usize;
            if len < 255 {
                packets.push(std::mem::take(&mut cur));
                if packets.len() == want {
                    return packets;
                }
            }
        }
        o = p;
    }
    packets
}

fn parse_ogg(d: &[u8], want_cover: bool) -> Tags {
    let packets = ogg_packets(d, 2);
    let Some(c) = packets.get(1) else { return Tags::default() };
    if let Some(rest) = c.strip_prefix(b"\x03vorbis") {
        parse_vorbis_comment(rest, want_cover)
    } else if let Some(rest) = c.strip_prefix(b"OpusTags") {
        parse_vorbis_comment(rest, want_cover)
    } else {
        Tags::default()
    }
}

/// Everything the start of the file tells (see [`needed`] for how much to read).
pub fn parse(head: &[u8], hungarian: bool, want_cover: bool) -> Tags {
    if let Some(n) = id3v2_len(head) {
        let mut t = parse_id3v2(head, hungarian, want_cover);
        if let Some(rest) = head.get(n..).filter(|r| r.starts_with(b"fLaC")) {
            t.fill_from(parse_flac(rest, want_cover));
        }
        t
    } else if head.starts_with(b"fLaC") {
        parse_flac(head, want_cover)
    } else if head.starts_with(b"OggS") {
        parse_ogg(head, want_cover)
    } else {
        Tags::default()
    }
}

/// Whether an ID3v1 tag at the end is worth reading (MP3 without what it needs).
pub fn wants_id3v1(name: &str, t: &Tags) -> bool {
    name.to_lowercase().ends_with(".mp3") && (t.title.is_empty() || t.artist.is_empty())
}

pub fn add_id3v1(t: &mut Tags, tail: &[u8], hungarian: bool) {
    t.fill_from(parse_id3v1(tail, hungarian));
}

#[doc(hidden)]
pub mod build {
    //! Tag builders for tests and screenshots.
    pub fn id3v23(frames: &[(&str, &[u8])]) -> Vec<u8> {
        let mut body = Vec::new();
        for (id, data) in frames {
            body.extend(id.as_bytes());
            body.extend((data.len() as u32).to_be_bytes());
            body.extend([0, 0]);
            body.extend(*data);
        }
        let n = body.len();
        let mut out = b"ID3\x03\x00\x00".to_vec();
        out.extend([(n >> 21) as u8 & 0x7F, (n >> 14) as u8 & 0x7F, (n >> 7) as u8 & 0x7F, n as u8 & 0x7F]);
        out.extend(body);
        out
    }
    pub fn utf16_text(s: &str) -> Vec<u8> {
        let mut v = vec![1, 0xFF, 0xFE];
        for u in s.encode_utf16() {
            v.extend(u.to_le_bytes());
        }
        v
    }
}

#[cfg(test)]
mod tests {
    use super::build::*;
    use super::*;

    #[test]
    fn id3v23_with_utf16_and_a_front_cover() {
        let mut apic = vec![0u8];
        apic.extend(b"image/jpeg\0");
        apic.push(4); // back cover first
        apic.extend(b"\0");
        apic.extend(b"BACK");
        let mut front = vec![1u8];
        front.extend(b"image/png\0");
        front.push(3);
        front.extend([0xFF, 0xFE, b'x', 0, 0, 0]); // UTF-16 description "x"
        front.extend(b"\x89PNGfront");
        let tag = id3v23(&[
            ("TIT2", &utf16_text("Őszi dal")),
            ("TPE1", &[&[3u8][..], "Kaláka".as_bytes()].concat()),
            ("TALB", b"\x00Album"),
            ("TRCK", b"\x003/12"),
            ("APIC", &apic),
            ("APIC", &front),
        ]);
        let mut file = tag.clone();
        file.extend([0xFF, 0xFB, 0x90, 0x00]);
        assert_eq!(needed(&file[..20]), Some(tag.len() as u32));
        assert_eq!(needed(&file), None);
        let t = parse(&file, false, true);
        assert_eq!((t.title.as_str(), t.artist.as_str(), t.album.as_str(), t.track), ("Őszi dal", "Kaláka", "Album", Some(3)));
        assert_eq!(t.cover.as_deref(), Some(&b"\x89PNGfront"[..]), "front cover preferred");
        assert!(parse(&file, false, false).cover.is_none());
    }

    #[test]
    fn id3v24_synchsafe_sizes_and_several_values() {
        let text = [&[3u8][..], "Egy\0Kettő".as_bytes()].concat();
        let mut body = b"TPE1".to_vec();
        let n = text.len();
        body.extend([0, 0, 0, n as u8, 0, 0]);
        body.extend(&text);
        let mut tag = b"ID3\x04\x00\x00\x00\x00\x00".to_vec();
        tag.push(body.len() as u8);
        tag.extend(body);
        assert_eq!(parse(&tag, false, false).artist, "Egy, Kettő");
    }

    #[test]
    fn hungarian_8bit_text_and_id3v1() {
        assert_eq!(parse(&id3v23(&[("TIT2", b"\x00T\xfbz\xf5")]), true, false).title, "Tűző");
        assert_eq!(parse(&id3v23(&[("TIT2", b"\x00T\xfbz\xf5")]), false, false).title, "Tûzõ");
        let mut v1 = vec![0u8; 128];
        v1[..3].copy_from_slice(b"TAG");
        v1[3..9].copy_from_slice(b"Rek\xf5zi");
        v1[33..38].copy_from_slice(b"Liszt");
        v1[126] = 7;
        let mut t = Tags { title: "fájlból".into(), ..Tags::default() };
        assert!(wants_id3v1("a.MP3", &t) && !wants_id3v1("a.ogg", &t));
        add_id3v1(&mut t, &v1, true);
        assert_eq!((t.title.as_str(), t.artist.as_str(), t.track), ("fájlból", "Liszt", Some(7)), "what is there stays");
    }

    fn vorbis_comment(entries: &[&str]) -> Vec<u8> {
        let mut c = vec![];
        c.extend(4u32.to_le_bytes());
        c.extend(b"test");
        c.extend((entries.len() as u32).to_le_bytes());
        for e in entries {
            c.extend((e.len() as u32).to_le_bytes());
            c.extend(e.as_bytes());
        }
        c
    }

    fn picture_block(kind: u32, data: &[u8]) -> Vec<u8> {
        let mut p = kind.to_be_bytes().to_vec();
        p.extend(10u32.to_be_bytes());
        p.extend(b"image/jpeg");
        p.extend(0u32.to_be_bytes());
        p.extend([0u8; 16]);
        p.extend((data.len() as u32).to_be_bytes());
        p.extend(data);
        p
    }

    #[test]
    fn flac_comments_and_picture() {
        let comment = vorbis_comment(&["TITLE=Ária", "artist=Bartók", "ALBUM=Zongoradarabok", "TRACKNUMBER=2", "DISCNUMBER=1/2"]);
        let pic = picture_block(3, b"\xff\xd8JPEG");
        let mut f = b"fLaC".to_vec();
        f.extend([0, 0, 0, 34]);
        f.extend([0u8; 34]); // STREAMINFO
        f.extend([4, 0, (comment.len() >> 8) as u8, comment.len() as u8]);
        f.extend(&comment);
        f.extend([0x86, 0, (pic.len() >> 8) as u8, pic.len() as u8]);
        f.extend(&pic);
        // As the reader does: read again while more is needed.
        let mut n = 50;
        while let Some(more) = needed(&f[..n.min(f.len())]) {
            assert!(more as usize > n);
            n = more as usize;
        }
        assert_eq!(n, f.len());
        let t = parse(&f, false, true);
        assert_eq!((t.title.as_str(), t.artist.as_str(), t.track, t.disc), ("Ária", "Bartók", Some(2), Some(1)));
        assert_eq!(t.cover.as_deref(), Some(&b"\xff\xd8JPEG"[..]));
    }

    fn ogg(packets: &[Vec<u8>]) -> Vec<u8> {
        // One page per packet (enough for tests).
        let mut out = vec![];
        for p in packets {
            let mut table = vec![255u8; p.len() / 255];
            table.push((p.len() % 255) as u8);
            out.extend(b"OggS");
            out.extend([0u8; 22]);
            out.push(table.len() as u8);
            out.extend(&table);
            out.extend(p);
        }
        out
    }

    #[test]
    fn ogg_vorbis_and_opus() {
        let pic = picture_block(3, b"\x89PNGogg");
        let b64 = {
            const A: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
            let mut s = String::new();
            for c in pic.chunks(3) {
                let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
                for i in 0..4 {
                    s.push(if i <= c.len() { A[(n >> (18 - 6 * i)) as usize & 63] as char } else { '=' });
                }
            }
            s
        };
        let long = "x".repeat(600); // spans several segments
        let comment = [b"\x03vorbis".to_vec(), vorbis_comment(&["TITLE=Dal", "ARTIST=Zenekar", &format!("COMMENT={long}"), &format!("METADATA_BLOCK_PICTURE={b64}")])].concat();
        let file = ogg(&[b"\x01vorbis-ident".to_vec(), comment, b"audio".to_vec()]);
        assert_eq!(needed(&file[..40]), Some(160));
        assert_eq!(needed(&file), None);
        let t = parse(&file, false, true);
        assert_eq!((t.title.as_str(), t.artist.as_str()), ("Dal", "Zenekar"));
        assert_eq!(t.cover.as_deref(), Some(&b"\x89PNGogg"[..]));
        let opus = ogg(&[b"OpusHead".to_vec(), [b"OpusTags".to_vec(), vorbis_comment(&["title=Opus dal"])].concat()]);
        assert_eq!(parse(&opus, false, false).title, "Opus dal");
    }

    #[test]
    fn nothing_to_read() {
        assert!(parse(b"RIFF....WAVE", false, true).is_empty());
        assert_eq!(needed(b"RIFF....WAVE"), None);
        assert!(parse(b"ID3\x03", false, true).is_empty(), "a cut tag is not a panic");
        let mut bad = id3v23(&[("TIT2", b"\x00x")]);
        bad[6..10].copy_from_slice(&[0x7F; 4]); // claims ~256 MB
        assert_eq!(needed(&bad), Some(MAX));
        let _ = parse(&bad, false, true);
    }
}
