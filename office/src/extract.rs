//! Plain text of documents, for search (Z2b): only the words, no layout.
//!
//! Text files (.txt, .md, .csv, .tsv) are decoded like the editors do (UTF-8 or
//! Windows-1250); .docx, .odt, .xlsx and .ods are read from their XML parts.
//! Paragraphs and cells end with a line break. The result is cut at
//! [`MAX_CHARS`] characters.

use crate::xml::{attr, events, Ev};
use crate::zip::Archive;

/// At most this many characters of a document are kept.
pub const MAX_CHARS: usize = 200_000;

/// The extensions whose text can be extracted.
pub const KINDS: [&str; 8] = ["txt", "md", "csv", "tsv", "docx", "odt", "xlsx", "ods"];

/// The text of a file by its name's extension; `None` if the kind is not known or
/// the file cannot be read.
pub fn text_of(name: &str, bytes: &[u8]) -> Option<String> {
    let ext = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase())?;
    let text = match ext.as_str() {
        "txt" | "md" | "csv" | "tsv" => crate::text::decode(bytes).0,
        "docx" => docx(&Archive::open(bytes.to_vec()).ok()?)?,
        "odt" | "ods" => odf(&Archive::open(bytes.to_vec()).ok()?)?,
        "xlsx" => xlsx(&Archive::open(bytes.to_vec()).ok()?)?,
        _ => return None,
    };
    Some(cut(text))
}

fn cut(mut s: String) -> String {
    if let Some((i, _)) = s.char_indices().nth(MAX_CHARS) {
        s.truncate(i);
    }
    s
}

/// Word: the w:t runs of the body, headers and footers; a line break after each paragraph.
fn docx(z: &Archive) -> Option<String> {
    let mut parts = vec!["word/document.xml".to_string()];
    let mut extra: Vec<String> = z
        .names()
        .filter(|n| n.starts_with("word/") && (n.contains("/header") || n.contains("/footer") || n.ends_with("footnotes.xml")) && n.ends_with(".xml"))
        .map(str::to_string)
        .collect();
    extra.sort();
    parts.extend(extra);
    let mut out = String::new();
    for p in parts {
        let Ok(xml) = z.read_string(&p) else { continue };
        let Ok(evs) = events(&xml) else { continue };
        let mut in_t = false;
        for e in evs {
            match e {
                Ev::Start(n, _) if n == "t" => in_t = true,
                Ev::Start(n, _) if n == "tab" || n == "br" => out.push(' '),
                Ev::End(n) if n == "t" => in_t = false,
                Ev::End(n) if n == "p" => out.push('\n'),
                Ev::Text(t) if in_t => out.push_str(&t),
                _ => {}
            }
        }
    }
    if out.is_empty() && !z.contains("word/document.xml") {
        return None;
    }
    Some(out)
}

/// OpenDocument (text or spreadsheet): every text node of content.xml's body;
/// a line break after each paragraph or heading.
fn odf(z: &Archive) -> Option<String> {
    let xml = z.read_string("content.xml").ok()?;
    let evs = events(&xml).ok()?;
    let mut out = String::new();
    let mut in_body = false;
    for e in evs {
        match e {
            Ev::Start(n, _) if n == "body" => in_body = true,
            Ev::End(n) if n == "body" => in_body = false,
            Ev::Start(n, a) if in_body && n == "s" => {
                let k = attr(&a, "c").and_then(|c| c.parse::<usize>().ok()).unwrap_or(1).min(100);
                out.extend(std::iter::repeat_n(' ', k));
            }
            Ev::Start(n, _) if in_body && (n == "tab" || n == "line-break") => out.push(' '),
            Ev::End(n) if in_body && (n == "p" || n == "h") => out.push('\n'),
            Ev::Text(t) if in_body => out.push_str(&t),
            _ => {}
        }
    }
    Some(out)
}

/// Excel: the shared strings, then each sheet's own values (numbers, inline and
/// formula strings) — the shared ones are not repeated.
fn xlsx(z: &Archive) -> Option<String> {
    let mut out = String::new();
    if let Ok(xml) = z.read_string("xl/sharedStrings.xml") {
        let evs = events(&xml).ok()?;
        let mut in_t = false;
        for e in evs {
            match e {
                Ev::Start(n, _) if n == "t" => in_t = true,
                Ev::End(n) if n == "t" => in_t = false,
                Ev::End(n) if n == "si" => out.push('\n'),
                Ev::Text(t) if in_t => out.push_str(&t),
                _ => {}
            }
        }
    }
    let mut sheets: Vec<String> = z.names().filter(|n| n.starts_with("xl/worksheets/") && n.ends_with(".xml")).map(str::to_string).collect();
    if sheets.is_empty() && out.is_empty() && !z.contains("xl/workbook.xml") {
        return None;
    }
    sheets.sort();
    for s in sheets {
        let Ok(xml) = z.read_string(&s) else { continue };
        let Ok(evs) = events(&xml) else { continue };
        let mut shared = false;
        let mut in_val = false;
        for e in evs {
            match e {
                Ev::Start(n, a) if n == "c" => shared = attr(&a, "t") == Some("s"),
                Ev::Start(n, _) if n == "v" || n == "t" => in_val = !shared || n == "t",
                Ev::End(n) if n == "v" || n == "t" => in_val = false,
                Ev::End(n) if n == "c" => out.push('\n'),
                Ev::Text(t) if in_val => out.push_str(&t),
                _ => {}
            }
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::zip::Writer;

    fn zip(parts: &[(&str, &str)]) -> Vec<u8> {
        let mut w = Writer::new();
        for (n, d) in parts {
            w.add(n, d.as_bytes(), true);
        }
        w.finish()
    }

    #[test]
    fn plain_text_in_both_encodings() {
        assert_eq!(text_of("a.TXT", "Árvíztűrő".as_bytes()).as_deref(), Some("Árvíztűrő"));
        // "tükörfúrógép" in Windows-1250: ü = 0xFC, ö = 0xF6, ú = 0xFA, ó = 0xF3, é = 0xE9.
        let cp = b"t\xfck\xf6rf\xfar\xf3g\xe9p";
        assert_eq!(text_of("b.csv", cp).as_deref(), Some("tükörfúrógép"));
        assert_eq!(text_of("c.pdf", b"%PDF"), None);
        assert_eq!(text_of("nincs-kiterjesztes", b"x"), None);
        assert_eq!(text_of("x.txt", &"a".repeat(MAX_CHARS + 5).into_bytes()).map(|t| t.len()), Some(MAX_CHARS));
    }

    #[test]
    fn word_and_writer() {
        let d = zip(&[("word/document.xml", "<w:document xmlns:w='x'><w:body><w:p><w:r><w:t>Kedves</w:t></w:r><w:r><w:t xml:space='preserve'> Anna</w:t></w:r></w:p><w:p><w:r><w:tab/><w:t>2. bekezdés &amp; más</w:t></w:r></w:p></w:body></w:document>"),
                      ("word/header1.xml", "<w:hdr xmlns:w='x'><w:p><w:r><w:t>Fejléc</w:t></w:r></w:p></w:hdr>")]);
        assert_eq!(text_of("levél.docx", &d).as_deref(), Some("Kedves Anna\n 2. bekezdés & más\nFejléc\n"));
        let o = zip(&[("content.xml", "<office:document-content xmlns:office='o' xmlns:text='t'><office:automatic-styles><s>stílus</s></office:automatic-styles><office:body><office:text><text:h>Cím</text:h><text:p>egy<text:s text:c='2'/>kettő<text:span> három</text:span></text:p></office:text></office:body></office:document-content>")]);
        assert_eq!(text_of("x.odt", &o).as_deref(), Some("Cím\negy  kettő három\n"));
        assert_eq!(text_of("rossz.docx", b"not a zip"), None);
    }

    #[test]
    fn spreadsheets() {
        let x = zip(&[("xl/workbook.xml", "<workbook/>"),
                      ("xl/sharedStrings.xml", "<sst><si><t>Megjegyzés</t></si><si><r><t>könyvtári</t></r><r><t> beszerzés</t></r></si></sst>"),
                      ("xl/worksheets/sheet1.xml", "<worksheet><sheetData><row><c r='A1' t='s'><v>0</v></c><c r='B1'><v>12500.5</v></c><c r='C1' t='inlineStr'><is><t>helyben</t></is></c><c r='D1' t='str'><f>A1</f><v>képlet</v></c></row></sheetData></worksheet>")]);
        assert_eq!(text_of("k.xlsx", &x).as_deref(), Some("Megjegyzés\nkönyvtári beszerzés\n\n12500.5\nhelyben\nképlet\n"));
        let o = zip(&[("content.xml", "<office:document-content xmlns:office='o' xmlns:table='t' xmlns:text='x'><office:body><office:spreadsheet><table:table><table:table-row><table:table-cell><text:p>Dátum</text:p></table:table-cell><table:table-cell><text:p>3200</text:p></table:table-cell></table:table-row></table:table></office:spreadsheet></office:body></office:document-content>")]);
        assert_eq!(text_of("k.ods", &o).as_deref(), Some("Dátum\n3200\n"));
    }
}
