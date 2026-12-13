//! An EPUB 2/3 book: the zip, its package (OPF) with metadata, the reading
//! order (spine) and the table of contents (EPUB 3 nav document or EPUB 2 NCX).
//! Books with DRM (encrypted content) are refused; only font obfuscation is fine.

use fluxos_office::xml::{self, attr, Ev};
use fluxos_office::zip::Archive;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// Not a zip, or no usable package document.
    NotEpub,
    /// Encrypted content (DRM).
    Drm,
    /// Something the book needs is missing or broken.
    Damaged(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct TocEntry {
    pub title: String,
    /// Path in the zip and optional fragment ("#id").
    pub path: String,
    pub fragment: Option<String>,
    pub depth: usize,
}

pub struct Book {
    zip: Archive,
    pub title: String,
    pub author: String,
    pub language: String,
    /// Zip paths of the content documents, in reading order.
    pub spine: Vec<String>,
    pub toc: Vec<TocEntry>,
    /// Zip path of the cover picture, if the book names one.
    pub cover: Option<String>,
}

/// Decodes %XX in an href.
pub fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The folder of a zip path ("" at the root).
pub fn dir_of(path: &str) -> &str {
    path.rfind('/').map(|i| &path[..i]).unwrap_or("")
}

/// Resolves an href relative to the document at `base` into a zip path and fragment.
/// External links (with a scheme) give `None`.
pub fn resolve(base: &str, href: &str) -> Option<(String, Option<String>)> {
    if href.contains("://") || href.starts_with("mailto:") || href.starts_with("data:") || href.starts_with("javascript:") {
        return None;
    }
    let (p, frag) = match href.split_once('#') {
        Some((p, f)) => (p, Some(f.to_string()).filter(|f| !f.is_empty())),
        None => (href, None),
    };
    if p.is_empty() {
        return Some((base.to_string(), frag));
    }
    let p = percent_decode(p);
    let mut parts: Vec<&str> = if p.starts_with('/') { vec![] } else { dir_of(base).split('/').filter(|s| !s.is_empty()).collect() };
    for seg in p.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            s => parts.push(s),
        }
    }
    Some((parts.join("/"), frag))
}

/// Common HTML entities that XHTML in EPUBs uses without declaring them.
pub fn fix_entities(s: &str) -> String {
    const NAMED: [(&str, &str); 24] = [
        ("&nbsp;", "&#160;"),
        ("&shy;", "&#173;"),
        ("&mdash;", "&#8212;"),
        ("&ndash;", "&#8211;"),
        ("&hellip;", "&#8230;"),
        ("&lsquo;", "&#8216;"),
        ("&rsquo;", "&#8217;"),
        ("&ldquo;", "&#8220;"),
        ("&rdquo;", "&#8221;"),
        ("&bdquo;", "&#8222;"),
        ("&laquo;", "&#171;"),
        ("&raquo;", "&#187;"),
        ("&copy;", "&#169;"),
        ("&reg;", "&#174;"),
        ("&trade;", "&#8482;"),
        ("&deg;", "&#176;"),
        ("&middot;", "&#183;"),
        ("&bull;", "&#8226;"),
        ("&times;", "&#215;"),
        ("&euro;", "&#8364;"),
        ("&sect;", "&#167;"),
        ("&para;", "&#182;"),
        ("&thinsp;", "&#8201;"),
        ("&zwj;", "&#8205;"),
    ];
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = s.to_string();
    for (a, b) in NAMED {
        if out.contains(a) {
            out = out.replace(a, b);
        }
    }
    out
}

/// Text of a document: UTF-8, or UTF-16 with a byte order mark.
pub fn decode_text(b: &[u8]) -> String {
    match b {
        [0xFF, 0xFE, rest @ ..] => String::from_utf16_lossy(&rest.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>()),
        [0xFE, 0xFF, rest @ ..] => String::from_utf16_lossy(&rest.chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect::<Vec<_>>()),
        [0xEF, 0xBB, 0xBF, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        _ => String::from_utf8_lossy(b).into_owned(),
    }
}

fn text_of(evs: &[Ev], from: usize, tag: &str) -> String {
    let mut s = String::new();
    let mut depth = 0;
    for e in &evs[from..] {
        match e {
            Ev::Start(..) => depth += 1,
            Ev::End(n) => {
                depth -= 1;
                if depth == 0 && n == tag {
                    break;
                }
            }
            Ev::Text(t) => s.push_str(t),
        }
    }
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

impl Book {
    pub fn open(bytes: Vec<u8>) -> Result<Book, Error> {
        let zip = Archive::open(bytes).map_err(|_| Error::NotEpub)?;
        let container = zip.read_string("META-INF/container.xml").map_err(|_| Error::NotEpub)?;
        let evs = xml::events(&container).map_err(|_| Error::NotEpub)?;
        let opf_path = evs
            .iter()
            .find_map(|e| match e {
                Ev::Start(n, a) if n == "rootfile" => attr(a, "full-path").map(str::to_string),
                _ => None,
            })
            .ok_or(Error::NotEpub)?;
        let opf = zip.read_string(&opf_path).map_err(|_| Error::NotEpub)?;
        let evs = xml::events(&opf).map_err(Error::Damaged)?;

        let mut manifest: Vec<(String, String, String, String)> = Vec::new(); // id, path, media type, properties
        let mut spine_ids = Vec::new();
        let mut toc_id = None;
        let mut cover_id = None;
        let (mut title, mut author, mut language) = (String::new(), String::new(), String::new());
        for (i, e) in evs.iter().enumerate() {
            let Ev::Start(n, a) = e else { continue };
            match n.as_str() {
                "title" if title.is_empty() => title = text_of(&evs, i, "title"),
                "creator" if author.is_empty() => author = text_of(&evs, i, "creator"),
                "language" if language.is_empty() => language = text_of(&evs, i, "language"),
                "meta" if attr(a, "name") == Some("cover") => cover_id = attr(a, "content").map(str::to_string),
                "item" => {
                    let (Some(id), Some(href)) = (attr(a, "id"), attr(a, "href")) else { continue };
                    let Some((path, _)) = resolve(&opf_path, href) else { continue };
                    manifest.push((id.to_string(), path, attr(a, "media-type").unwrap_or("").to_string(), attr(a, "properties").unwrap_or("").to_string()));
                }
                "spine" => toc_id = attr(a, "toc").map(str::to_string),
                "itemref" if attr(a, "linear") != Some("no") => {
                    if let Some(id) = attr(a, "idref") {
                        spine_ids.push(id.to_string());
                    }
                }
                _ => {}
            }
        }
        let by_id = |id: &str| manifest.iter().find(|m| m.0 == id);
        let spine: Vec<String> = spine_ids.iter().filter_map(|id| by_id(id)).map(|m| m.1.clone()).collect();
        if spine.is_empty() {
            return Err(Error::Damaged(fluxos_egui::t("üres olvasási sorrend").into()));
        }
        let cover = manifest
            .iter()
            .find(|m| m.3.split_whitespace().any(|p| p == "cover-image"))
            .or_else(|| cover_id.as_deref().and_then(by_id))
            .filter(|m| m.2.starts_with("image/"))
            .map(|m| m.1.clone());

        // DRM: encrypted content other than obfuscated fonts.
        if let Ok(enc) = zip.read_string("META-INF/encryption.xml") {
            if let Ok(evs) = xml::events(&enc) {
                let mut method = String::new();
                for e in &evs {
                    if let Ev::Start(n, a) = e {
                        if n == "EncryptionMethod" {
                            method = attr(a, "Algorithm").unwrap_or("").to_string();
                        }
                        if n == "CipherReference" {
                            let font_obfuscation = method == "http://www.idpf.org/2008/embedding" || method == "http://ns.adobe.com/pdf/enc#RC";
                            let uri = attr(a, "URI").map(percent_decode).unwrap_or_default();
                            let is_font = manifest.iter().any(|m| m.1 == uri && (m.2.contains("font") || m.2.contains("opentype")));
                            if !(font_obfuscation && is_font) {
                                return Err(Error::Drm);
                            }
                        }
                    }
                }
            }
        }

        let mut book = Book { zip, title, author, language, spine, toc: Vec::new(), cover };
        // EPUB 3 nav document first, then the NCX.
        let nav = manifest.iter().find(|m| m.3.split_whitespace().any(|p| p == "nav")).map(|m| m.1.clone());
        let ncx = toc_id.as_deref().and_then(by_id).or_else(|| manifest.iter().find(|m| m.2 == "application/x-dtbncx+xml")).map(|m| m.1.clone());
        if let Some(p) = nav {
            book.toc = book.nav_toc(&p);
        }
        if book.toc.is_empty() {
            if let Some(p) = ncx {
                book.toc = book.ncx_toc(&p);
            }
        }
        if book.title.is_empty() {
            book.title = "?".into();
        }
        Ok(book)
    }

    /// A resource of the book (content document, picture).
    pub fn read(&self, path: &str) -> Option<Vec<u8>> {
        self.zip.read(path).ok()
    }

    pub fn read_text(&self, path: &str) -> Option<String> {
        self.read(path).map(|b| fix_entities(&decode_text(&b)))
    }

    fn nav_toc(&self, path: &str) -> Vec<TocEntry> {
        let Some(text) = self.read_text(path) else { return vec![] };
        let Ok(evs) = xml::events(&text) else { return vec![] };
        let mut out = Vec::new();
        let mut in_toc = false;
        let mut nav_depth = 0;
        let mut ol_depth = 0usize;
        let mut link: Option<(String, String)> = None;
        for e in &evs {
            match e {
                Ev::Start(n, a) if n == "nav" => {
                    nav_depth += 1;
                    if attr(a, "type").is_some_and(|t| t.split_whitespace().any(|x| x == "toc")) || (!in_toc && out.is_empty() && attr(a, "type").is_none()) {
                        in_toc = true;
                    }
                }
                Ev::End(n) if n == "nav" => {
                    nav_depth -= 1;
                    if nav_depth == 0 && in_toc && !out.is_empty() {
                        break;
                    }
                    in_toc = false;
                }
                Ev::Start(n, _) if in_toc && n == "ol" => ol_depth += 1,
                Ev::End(n) if in_toc && n == "ol" => ol_depth = ol_depth.saturating_sub(1),
                Ev::Start(n, a) if in_toc && n == "a" => link = Some((attr(a, "href").unwrap_or("").to_string(), String::new())),
                Ev::Text(t) if link.is_some() => link.as_mut().unwrap().1.push_str(t),
                Ev::End(n) if n == "a" => {
                    if let Some((href, title)) = link.take() {
                        if let Some((p, frag)) = resolve(path, &href) {
                            let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
                            out.push(TocEntry { title, path: p, fragment: frag, depth: ol_depth.saturating_sub(1) });
                        }
                    }
                }
                _ => {}
            }
        }
        out
    }

    fn ncx_toc(&self, path: &str) -> Vec<TocEntry> {
        let Some(text) = self.read_text(path) else { return vec![] };
        let Ok(evs) = xml::events(&text) else { return vec![] };
        let mut out = Vec::new();
        let mut depth = 0usize;
        let mut label: Option<String> = None;
        let mut in_label = false;
        for e in &evs {
            match e {
                Ev::Start(n, _) if n == "navPoint" => {
                    depth += 1;
                    label = None;
                }
                Ev::End(n) if n == "navPoint" => depth = depth.saturating_sub(1),
                Ev::Start(n, _) if n == "navLabel" => {
                    in_label = true;
                    label = Some(String::new());
                }
                Ev::End(n) if n == "navLabel" => in_label = false,
                Ev::Text(t) if in_label => label.get_or_insert_with(String::new).push_str(t),
                Ev::Start(n, a) if n == "content" && depth > 0 => {
                    if let Some((p, frag)) = attr(a, "src").and_then(|s| resolve(path, s)) {
                        let title = label.take().unwrap_or_default().split_whitespace().collect::<Vec<_>>().join(" ");
                        out.push(TocEntry { title, path: p, fragment: frag, depth: depth - 1 });
                    }
                }
                _ => {}
            }
        }
        out
    }
}

#[doc(hidden)]
pub mod build {
    //! Builds small EPUBs for tests and screenshots.
    use fluxos_office::zip::Writer;

    /// (file name in OEBPS/, XHTML body) chapters; a nav document is made from their titles.
    pub fn epub(title: &str, author: &str, chapters: &[(&str, &str, &str)], cover_png: Option<&[u8]>) -> Vec<u8> {
        let mut w = Writer::new();
        w.add("mimetype", b"application/epub+zip", false);
        w.add(
            "META-INF/container.xml",
            br#"<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#,
            true,
        );
        let mut items = String::from(r#"<item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/>"#);
        let mut spine = String::new();
        let mut nav = String::new();
        for (i, (file, head, body)) in chapters.iter().enumerate() {
            items += &format!(r#"<item id="c{i}" href="{file}" media-type="application/xhtml+xml"/>"#);
            spine += &format!(r#"<itemref idref="c{i}"/>"#);
            nav += &format!(r#"<li><a href="{file}">{head}</a></li>"#);
            w.add(
                &format!("OEBPS/{file}"),
                format!(r#"<?xml version="1.0" encoding="utf-8"?><html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops"><head><title>{head}</title></head><body>{body}</body></html>"#).as_bytes(),
                true,
            );
        }
        if let Some(png) = cover_png {
            items += r#"<item id="cover" href="kepek/borito.png" media-type="image/png" properties="cover-image"/>"#;
            w.add("OEBPS/kepek/borito.png", png, false);
        }
        w.add(
            "OEBPS/nav.xhtml",
            format!(r#"<?xml version="1.0"?><html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops"><body><nav epub:type="toc"><ol>{nav}</ol></nav></body></html>"#).as_bytes(),
            true,
        );
        w.add(
            "OEBPS/content.opf",
            format!(r#"<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="3.0"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>{title}</dc:title><dc:creator>{author}</dc:creator><dc:language>hu</dc:language></metadata><manifest>{items}</manifest><spine>{spine}</spine></package>"#).as_bytes(),
            true,
        );
        w.finish()
    }
}

#[cfg(test)]
mod tests {
    use super::build::epub;
    use super::*;
    use fluxos_office::zip::Writer;

    #[test]
    fn epub3_metadata_spine_nav_and_cover() {
        let b = Book::open(epub(
            "Egri csillagok",
            "Gárdonyi Géza",
            &[("szoveg/1.xhtml", "Első rész", "<p>a</p>"), ("szoveg/2.xhtml", "Második rész", "<p>b</p>")],
            Some(b"\x89PNG"),
        ))
        .ok()
        .unwrap();
        assert_eq!((b.title.as_str(), b.author.as_str(), b.language.as_str()), ("Egri csillagok", "Gárdonyi Géza", "hu"));
        assert_eq!(b.spine, vec!["OEBPS/szoveg/1.xhtml", "OEBPS/szoveg/2.xhtml"]);
        assert_eq!(b.toc.iter().map(|t| t.title.as_str()).collect::<Vec<_>>(), vec!["Első rész", "Második rész"]);
        assert_eq!(b.toc[1].path, "OEBPS/szoveg/2.xhtml");
        assert_eq!(b.cover.as_deref(), Some("OEBPS/kepek/borito.png"));
        assert_eq!(b.read("OEBPS/kepek/borito.png").unwrap(), b"\x89PNG");
    }

    #[test]
    fn epub2_with_ncx_and_nested_points() {
        let mut w = Writer::new();
        w.add("mimetype", b"application/epub+zip", false);
        w.add("META-INF/container.xml", br#"<container><rootfiles><rootfile full-path="content.opf"/></rootfiles></container>"#, true);
        w.add(
            "content.opf",
            br#"<package version="2.0"><metadata><dc:title xmlns:dc="x">R&#233;gi k&#246;nyv</dc:title><meta name="cover" content="img"/></metadata>
            <manifest><item id="ncx" href="toc.ncx" media-type="application/x-dtbncx+xml"/><item id="a" href="Text/a%20b.html" media-type="application/xhtml+xml"/>
            <item id="img" href="Images/c.jpg" media-type="image/jpeg"/><item id="x" href="x.html" media-type="application/xhtml+xml"/></manifest>
            <spine toc="ncx"><itemref idref="a"/><itemref idref="x" linear="no"/></spine></package>"#,
            true,
        );
        w.add(
            "toc.ncx",
            br#"<ncx><navMap><navPoint><navLabel><text>Egy</text></navLabel><content src="Text/a%20b.html"/>
            <navPoint><navLabel><text>Egy/a</text></navLabel><content src="Text/a%20b.html#r2"/></navPoint></navPoint></navMap></ncx>"#,
            true,
        );
        let b = Book::open(w.finish()).ok().unwrap();
        assert_eq!(b.title, "Régi könyv");
        assert_eq!(b.spine, vec!["Text/a b.html"], "linear=no left out, %20 decoded");
        assert_eq!(b.cover.as_deref(), Some("Images/c.jpg"));
        assert_eq!(b.toc[1], TocEntry { title: "Egy/a".into(), path: "Text/a b.html".into(), fragment: Some("r2".into()), depth: 1 });
    }

    #[test]
    fn drm_and_garbage_are_refused() {
        let mut bytes = epub("x", "y", &[("1.xhtml", "1", "<p/>")], None);
        assert!(Book::open(b"PK nem".to_vec()).is_err());
        let a = Archive::open(bytes.clone()).unwrap();
        let mut w = Writer::new();
        for n in a.names() {
            w.add(n, &a.read(n).unwrap(), true);
        }
        w.add("META-INF/encryption.xml", br#"<encryption><EncryptedData><EncryptionMethod Algorithm="http://www.w3.org/2001/04/xmlenc#aes128-cbc"/><CipherData><CipherReference URI="OEBPS/1.xhtml"/></CipherData></EncryptedData></encryption>"#, true);
        bytes = w.finish();
        assert_eq!(Book::open(bytes).err(), Some(Error::Drm));
    }

    #[test]
    fn hrefs() {
        assert_eq!(resolve("OEBPS/Text/a.xhtml", "../Images/k%C3%A9p.png"), Some(("OEBPS/Images/kép.png".into(), None)));
        assert_eq!(resolve("OEBPS/Text/a.xhtml", "#jegyzet1"), Some(("OEBPS/Text/a.xhtml".into(), Some("jegyzet1".into()))));
        assert_eq!(resolve("a.xhtml", "https://example.com"), None);
        assert_eq!(fix_entities("a&nbsp;b&mdash;c&amp;"), "a&#160;b&#8212;c&amp;");
        assert_eq!(decode_text(&[0xFF, 0xFE, b'h', 0, b'i', 0]), "hi");
    }
}
