//! .odt (OpenDocument text) reading — the same subset as [`docx`](crate::docx):
//! title and headings, lists, alignment, character formatting from automatic
//! styles, tables and pictures. Saving goes to .docx.

use fluxos_egui::t;
use crate::doc::{Align, Block, Doc, Fmt, Img, PStyle, Para, Run, TCell, Table};
use crate::docx::Loaded;
use fluxos_office::xml::{self, attr, Ev};
use fluxos_office::zip::Archive;
use std::collections::{BTreeSet, HashMap};

/// Character properties of a style (only the ones it sets).
#[derive(Clone, Default, Debug)]
struct TextProps {
    bold: Option<bool>,
    italic: Option<bool>,
    underline: Option<bool>,
    strike: Option<bool>,
    size: Option<f32>,
    color: Option<u32>,
    font: Option<String>,
}

impl TextProps {
    fn apply(&self, f: &mut Fmt) {
        if let Some(v) = self.bold {
            f.bold = v;
        }
        if let Some(v) = self.italic {
            f.italic = v;
        }
        if let Some(v) = self.underline {
            f.underline = v;
        }
        if let Some(v) = self.strike {
            f.strike = v;
        }
        if self.size.is_some() {
            f.size = self.size;
        }
        if self.color.is_some() {
            f.color = self.color;
        }
        if self.font.is_some() {
            f.font = self.font.clone();
        }
    }
}

#[derive(Clone, Default, Debug)]
struct Style {
    parent: Option<String>,
    display: Option<String>,
    outline: Option<u8>,
    align: Option<Align>,
    list_style: Option<String>,
    text: TextProps,
    /// Column width (table-column styles), in twips.
    col_width: Option<f32>,
    /// `fo:break-before="page"`.
    page_break: bool,
    /// From content.xml's automatic styles (their text properties apply).
    automatic: bool,
}

#[derive(Default)]
struct Styles {
    by_name: HashMap<String, Style>,
    /// List style → bullet (true) or number per level.
    lists: HashMap<String, Vec<bool>>,
}

/// A length such as "2.5cm" or "1.1811in" in twips.
fn twips(v: &str) -> Option<f32> {
    let v = v.trim();
    let (num, unit) = v.split_at(v.find(|c: char| c.is_ascii_alphabetic()).unwrap_or(v.len()));
    let n: f32 = num.trim().parse().ok()?;
    let per_inch = match unit {
        "in" => 1.0,
        "cm" => 2.54,
        "mm" => 25.4,
        "pt" => 72.0,
        "pc" => 6.0,
        "px" => 96.0,
        _ => return None,
    };
    Some(n / per_inch * 1440.0)
}

fn read_styles(x: &str, automatic: bool, st: &mut Styles) {
    let Ok(ev) = xml::events(x) else { return };
    let mut cur: Option<String> = None;
    let mut list: Option<String> = None;
    for e in ev {
        match e {
            Ev::Start(n, a) if n == "style" => {
                let Some(name) = attr(&a, "name") else { continue };
                let s = Style {
                    parent: attr(&a, "parent-style-name").map(str::to_string),
                    display: attr(&a, "display-name").map(str::to_string),
                    outline: attr(&a, "default-outline-level").and_then(|v| v.parse().ok()),
                    list_style: attr(&a, "list-style-name").filter(|v| !v.is_empty()).map(str::to_string),
                    automatic,
                    ..Style::default()
                };
                st.by_name.insert(name.to_string(), s);
                cur = Some(name.to_string());
            }
            Ev::End(n) if n == "style" => cur = None,
            Ev::Start(n, a) if n == "text-properties" => {
                let Some(s) = cur.as_ref().and_then(|c| st.by_name.get_mut(c)) else { continue };
                let t = &mut s.text;
                if let Some(v) = attr(&a, "font-weight") {
                    t.bold = Some(v == "bold" || v.parse::<u32>().is_ok_and(|w| w >= 600));
                }
                if let Some(v) = attr(&a, "font-style") {
                    t.italic = Some(v == "italic" || v == "oblique");
                }
                if let Some(v) = attr(&a, "text-underline-style") {
                    t.underline = Some(v != "none");
                }
                if let Some(v) = attr(&a, "text-line-through-style") {
                    t.strike = Some(v != "none");
                }
                if let Some(v) = attr(&a, "font-size").and_then(|v| v.strip_suffix("pt")).and_then(|v| v.parse().ok()) {
                    t.size = Some(v);
                }
                if let Some(v) = attr(&a, "color").and_then(|v| v.strip_prefix('#')).and_then(|v| u32::from_str_radix(v, 16).ok()) {
                    t.color = Some(v);
                }
                if let Some(v) = attr(&a, "font-name") {
                    t.font = Some(v.to_string());
                }
            }
            Ev::Start(n, a) if n == "paragraph-properties" => {
                let Some(s) = cur.as_ref().and_then(|c| st.by_name.get_mut(c)) else { continue };
                if attr(&a, "break-before") == Some("page") {
                    s.page_break = true;
                }
                s.align = match attr(&a, "text-align") {
                    Some("center") => Some(Align::Center),
                    Some("end" | "right") => Some(Align::Right),
                    Some("justify") => Some(Align::Justify),
                    Some("start" | "left") => Some(Align::Left),
                    _ => s.align,
                };
            }
            Ev::Start(n, a) if n == "table-column-properties" => {
                let Some(s) = cur.as_ref().and_then(|c| st.by_name.get_mut(c)) else { continue };
                s.col_width = attr(&a, "column-width").and_then(twips);
            }
            Ev::Start(n, a) if n == "list-style" => {
                list = attr(&a, "name").map(str::to_string);
                if let Some(l) = &list {
                    st.lists.insert(l.clone(), vec![true; 10]);
                }
            }
            Ev::End(n) if n == "list-style" => list = None,
            Ev::Start(n, a) if n == "list-level-style-number" || n == "list-level-style-bullet" || n == "list-level-style-image" => {
                let Some(levels) = list.as_ref().and_then(|l| st.lists.get_mut(l)) else { continue };
                let lvl = attr(&a, "level").and_then(|v| v.parse::<usize>().ok()).unwrap_or(1).clamp(1, 10) - 1;
                levels[lvl] = n != "list-level-style-number";
            }
            _ => {}
        }
    }
}

impl Styles {
    /// Walks a style and its parents, first to last.
    fn chain(&self, name: &str) -> Vec<&Style> {
        let mut out = Vec::new();
        let mut cur = Some(name.to_string());
        while let Some(n) = cur {
            let Some(s) = self.by_name.get(&n) else { break };
            out.push(s);
            if out.len() > 16 {
                break;
            }
            cur = s.parent.clone();
        }
        out
    }

    fn para_style(&self, name: Option<&str>) -> PStyle {
        let Some(name) = name else { return PStyle::Normal };
        let mut names = vec![name.to_string()];
        let mut cur = self.by_name.get(name);
        let mut guard = 0;
        while let Some(s) = cur {
            if let Some(o) = s.outline {
                return PStyle::Heading(o.clamp(1, 3));
            }
            if let Some(d) = &s.display {
                names.push(d.clone());
            }
            guard += 1;
            cur = s.parent.as_ref().filter(|_| guard < 16).and_then(|p| {
                names.push(p.clone());
                self.by_name.get(p)
            });
        }
        for n in names {
            let n = n.replace("_20_", " ").to_lowercase();
            if n == "title" {
                return PStyle::Title;
            }
            if let Some(k) = n.strip_prefix("heading ").and_then(|k| k.trim().parse::<u8>().ok()) {
                return PStyle::Heading(k.clamp(1, 3));
            }
        }
        PStyle::Normal
    }

    fn align(&self, name: Option<&str>) -> Align {
        name.map(|n| self.chain(n)).and_then(|c| c.iter().find_map(|s| s.align)).unwrap_or_default()
    }

    /// Text properties of the automatic styles in the chain (named styles give the look of PStyle instead).
    fn auto_text(&self, name: Option<&str>) -> Fmt {
        let mut f = Fmt::default();
        if let Some(n) = name {
            for s in self.chain(n).iter().rev().filter(|s| s.automatic) {
                s.text.apply(&mut f);
            }
        }
        f
    }

    fn list_style_of(&self, para_style: Option<&str>) -> Option<String> {
        para_style.and_then(|n| self.chain(n).iter().find_map(|s| s.list_style.clone()))
    }

    fn is_bullet(&self, list: Option<&str>, level: usize) -> bool {
        list.and_then(|l| self.lists.get(l)).is_none_or(|v| v[level.min(9)])
    }
}

struct PBuild {
    style: PStyle,
    style_name: Option<String>,
    base: Fmt,
    runs: Vec<Run>,
}

fn push_text(stack: &mut [PBuild], fmt: &Fmt, t: &str) {
    let Some(p) = stack.last_mut() else { return };
    match p.runs.last_mut() {
        Some(r) if r.fmt == *fmt && r.image.is_none() => r.text.push_str(t),
        _ => p.runs.push(Run::new(t, fmt.clone())),
    }
}

pub fn read(bytes: Vec<u8>) -> Result<Loaded, String> {
    let zip = Archive::open(bytes).map_err(|_| t("nem .odt fájl (hibás ZIP)").to_string())?;
    if let Ok(m) = zip.read_string("mimetype") {
        if m.trim() != "application/vnd.oasis.opendocument.text" {
            return Err(t("nem szöveges OpenDocument (.odt) fájl").into());
        }
    }
    let content = zip.read_string("content.xml").map_err(|_| t("nem .odt fájl (hiányzik a content.xml)").to_string())?;
    let mut styles = Styles::default();
    let mut unsupported = BTreeSet::new();
    if let Ok(x) = zip.read_string("styles.xml") {
        read_styles(&x, false, &mut styles);
        if let Ok(ev) = xml::events(&x) {
            if ev.iter().any(|e| matches!(e, Ev::Start(n, _) if matches!(n.as_str(), "header" | "footer" | "header-left" | "footer-left" | "header-first" | "footer-first"))) {
                unsupported.insert(t("élőfej és élőláb"));
            }
        }
    }
    read_styles(&content, true, &mut styles);
    let ev = xml::events(&content)?;

    let mut top: Vec<Block> = Vec::new();
    let mut stack: Vec<PBuild> = Vec::new();
    let mut spans: Vec<Fmt> = Vec::new();
    // Lists: the style of each open list.
    let mut lists: Vec<Option<String>> = Vec::new();
    let mut in_body = false;
    let mut skip = 0usize;
    // Tables (only the outermost has structure).
    let mut depth = 0usize;
    let mut table = Table { widths: Vec::new(), rows: Vec::new() };
    let mut row: Vec<TCell> = Vec::new();
    let mut cell: Option<Vec<Block>> = None;
    // A picture frame being read: size (twips) and whether it sits in the text.
    let mut frame: Option<(f32, f32)> = None;

    for e in ev {
        match e {
            Ev::Start(n, a) => {
                if skip > 0 {
                    skip += 1;
                    continue;
                }
                match n.as_str() {
                    "text" if !in_body => in_body = true,
                    _ if !in_body => {}
                    "p" | "h" => {
                        if !stack.is_empty() {
                            unsupported.insert(t("szövegdobozok"));
                        }
                        let name = attr(&a, "style-name").map(str::to_string);
                        let mut style = styles.para_style(name.as_deref());
                        if n == "h" && style != PStyle::Title {
                            let lvl = attr(&a, "outline-level").and_then(|v| v.parse::<u8>().ok()).unwrap_or(1);
                            style = PStyle::Heading(lvl.clamp(1, 3));
                        }
                        let base = styles.auto_text(name.as_deref());
                        spans.clear();
                        stack.push(PBuild { style, style_name: name, base, runs: Vec::new() });
                    }
                    "span" => {
                        let mut f = spans.last().cloned().or_else(|| stack.last().map(|p| p.base.clone())).unwrap_or_default();
                        if let Some(s) = attr(&a, "style-name").and_then(|s| styles.by_name.get(s)) {
                            s.text.apply(&mut f);
                        }
                        spans.push(f);
                    }
                    "s" => {
                        let c = attr(&a, "c").and_then(|v| v.parse::<usize>().ok()).unwrap_or(1).min(1000);
                        let f = cur_fmt(&spans, &stack);
                        push_text(&mut stack, &f, &" ".repeat(c));
                    }
                    "tab" => {
                        let f = cur_fmt(&spans, &stack);
                        push_text(&mut stack, &f, "\t");
                    }
                    "line-break" => {
                        let f = cur_fmt(&spans, &stack);
                        push_text(&mut stack, &f, "\n");
                    }
                    "list" => {
                        let style = attr(&a, "style-name").map(str::to_string).or_else(|| lists.last().cloned().flatten());
                        lists.push(style);
                    }
                    "note" => {
                        unsupported.insert(t("lábjegyzetek"));
                        skip = 1;
                    }
                    "annotation" => {
                        unsupported.insert(t("megjegyzések"));
                        skip = 1;
                    }
                    "tracked-changes" => {
                        unsupported.insert(t("követett változások"));
                        skip = 1;
                    }
                    "sequence-decls" | "variable-decls" | "user-field-decls" => skip = 1,
                    "a" => {
                        unsupported.insert(t("hivatkozások (a szöveg megmarad)"));
                    }
                    "page-number" | "page-count" | "date" | "time" | "chapter" | "sequence" | "author-name" | "file-name" => {
                        unsupported.insert(t("mezők (a szöveg megmarad)"));
                    }
                    "table-of-content" | "alphabetical-index" | "bibliography" => {
                        unsupported.insert(t("tartalomjegyzék és mutatók (szövegként)"));
                    }
                    "table" => {
                        depth += 1;
                        if depth == 1 {
                            table = Table { widths: Vec::new(), rows: Vec::new() };
                        } else {
                            unsupported.insert(t("táblázatba ágyazott táblázat"));
                        }
                    }
                    "table-column" if depth == 1 => {
                        let w = attr(&a, "style-name").and_then(|s| styles.by_name.get(s)).and_then(|s| s.col_width).unwrap_or(0.0);
                        let k = attr(&a, "number-columns-repeated").and_then(|v| v.parse::<usize>().ok()).unwrap_or(1).min(64);
                        table.widths.extend(std::iter::repeat_n(w, k));
                    }
                    "table-row" if depth == 1 => row = Vec::new(),
                    "table-cell" | "covered-table-cell" if depth == 1 => {
                        cell = Some(Vec::new());
                        if attr(&a, "number-columns-spanned").or(attr(&a, "number-rows-spanned")).and_then(|v| v.parse::<u32>().ok()).unwrap_or(1) > 1 {
                            unsupported.insert(t("egyesített cellák"));
                        }
                    }
                    "frame" => {
                        let w = attr(&a, "width").and_then(twips).unwrap_or(0.0);
                        let h = attr(&a, "height").and_then(twips).unwrap_or(0.0);
                        if attr(&a, "anchor-type") != Some("as-char") {
                            unsupported.insert(t("szöveg körüli (lebegő) képek — a szövegben jelennek meg"));
                        }
                        frame = Some((w, h));
                    }
                    "image" if frame.is_some() => {
                        let (w, h) = frame.take().unwrap_or_default();
                        let data = attr(&a, "href").and_then(|p| zip.read(p).ok());
                        match data.and_then(|d| Img::from_bytes(d, f32::MAX)) {
                            Some(mut img) => {
                                if w > 0.0 && h > 0.0 {
                                    (img.w, img.h) = (w / 15.0, h / 15.0);
                                }
                                let f = cur_fmt(&spans, &stack);
                                match stack.last_mut() {
                                    Some(p) => p.runs.push(Run::image(img, f)),
                                    // A picture anchored to the page: in a paragraph of its own.
                                    None => top.push(Block::Para(Para { runs: vec![Run::image(img, f)], ..Para::default() })),
                                }
                            }
                            None => {
                                unsupported.insert(t("rajzok, diagramok és nem PNG/JPEG képek"));
                            }
                        }
                    }
                    "text-box" => {
                        unsupported.insert(t("szövegdobozok"));
                    }
                    "custom-shape" | "rect" | "line" | "ellipse" | "polygon" | "path" | "connector" | "object" | "g" => {
                        unsupported.insert(t("rajzok, diagramok és nem PNG/JPEG képek"));
                        skip = 1;
                    }
                    _ => {}
                }
            }
            Ev::End(n) => {
                if skip > 0 {
                    skip -= 1;
                    continue;
                }
                if !in_body {
                    continue;
                }
                match n.as_str() {
                    "span" => {
                        spans.pop();
                    }
                    "list" => {
                        lists.pop();
                    }
                    "frame" => frame = None,
                    "p" | "h" => {
                        let Some(b) = stack.pop() else { continue };
                        let page_break = b.style_name.as_deref().is_some_and(|n| styles.chain(n).iter().any(|s| s.page_break));
                        let mut p = Para { style: b.style, level: 0, align: styles.align(b.style_name.as_deref()), page_break, runs: b.runs };
                        if !lists.is_empty() && !p.style.is_list() && !matches!(p.style, PStyle::Heading(_) | PStyle::Title) {
                            let level = lists.len() - 1;
                            let list = lists.last().cloned().flatten().or_else(|| styles.list_style_of(b.style_name.as_deref()));
                            p.style = if styles.is_bullet(list.as_deref(), level) { PStyle::Bullet } else { PStyle::Number };
                            p.level = level.min(8) as u8;
                        }
                        p.normalize();
                        let block = Block::Para(p);
                        match cell.as_mut() {
                            Some(c) if depth > 0 => c.push(block),
                            _ => top.push(block),
                        }
                    }
                    "table-cell" | "covered-table-cell" if depth == 1 => row.push(TCell { blocks: cell.take().unwrap_or_default() }),
                    "table-row" if depth == 1 => table.rows.push(std::mem::take(&mut row)),
                    "table" => {
                        depth = depth.saturating_sub(1);
                        if depth == 0 {
                            top.push(Block::Table(std::mem::replace(&mut table, Table { widths: Vec::new(), rows: Vec::new() })));
                        }
                    }
                    "text" => in_body = false,
                    _ => {}
                }
            }
            Ev::Text(t) if skip == 0 && !stack.is_empty() => {
                // Whitespace between tags is not text in ODF (spaces come as text:s).
                let f = cur_fmt(&spans, &stack);
                let t = collapse(&t);
                if !t.is_empty() {
                    push_text(&mut stack, &f, &t);
                }
            }
            Ev::Text(_) => {}
        }
    }
    Ok(Loaded { doc: Doc::from_blocks(top), unsupported: unsupported.into_iter().map(str::to_string).collect() })
}

fn cur_fmt(spans: &[Fmt], stack: &[PBuild]) -> Fmt {
    spans.last().cloned().or_else(|| stack.last().map(|p| p.base.clone())).unwrap_or_default()
}

/// ODF white-space rule: runs of spaces, tabs and newlines in the XML count as one space.
fn collapse(t: &str) -> String {
    let mut out = String::with_capacity(t.len());
    let mut space = false;
    for c in t.chars() {
        if matches!(c, ' ' | '\t' | '\n' | '\r') {
            if !space {
                out.push(' ');
            }
            space = true;
        } else {
            out.push(c);
            space = false;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(name: &str) -> Vec<u8> {
        std::fs::read(format!("{}/../../office/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap()
    }

    #[test]
    fn libreoffice_odt_fixture() {
        let l = read(fixture("sample.odt")).unwrap();
        let p = l.doc.paras();
        let texts: Vec<String> = p.iter().map(|p| p.text()).collect();
        assert_eq!(p[0].style, PStyle::Title);
        assert_eq!(texts[0], "Könyvtári beszámoló");
        assert_eq!(p[1].style, PStyle::Heading(1));
        let r = &p[2].runs;
        assert!(r.iter().any(|r| r.text == "félkövér" && r.fmt.bold), "{r:?}");
        assert!(r.iter().any(|r| r.text == "dőlt" && r.fmt.italic));
        assert!(r.iter().any(|r| r.text == "piros" && r.fmt.color == Some(0xC00000) && r.fmt.size == Some(14.0)));
        assert_eq!(texts[2], "Szöveg félkövér és dőlt, valamint piros részekkel.");
        let bullets: Vec<_> = p.iter().filter(|p| p.style == PStyle::Bullet).map(|p| p.text()).collect();
        assert_eq!(bullets, vec!["Kölcsönzés", "Beiratkozás"]);
        let numbers: Vec<_> = p.iter().filter(|p| p.style == PStyle::Number).map(|p| p.text()).collect();
        assert_eq!(numbers, vec!["Első lépés", "Második lépés"]);
        assert!(p.iter().any(|p| p.style == PStyle::Heading(2) && p.align == Align::Center));
        let t = l.doc.blocks.iter().find_map(|b| if let Block::Table(t) = b { Some(t) } else { None }).expect("table");
        assert_eq!((t.rows.len(), t.cols()), (2, 2));
        assert_eq!(crate::doc::blocks_text(&t.rows[1][1].blocks), "1204");
        assert!((t.widths[0] - 4320.0).abs() < 2.0, "3 inch = 4320 twips: {:?}", t.widths);
        let img = p.iter().flat_map(|p| p.runs.iter()).find_map(|r| r.image.as_ref()).expect("picture");
        assert_eq!(img.ext, "png");
        assert!((img.w - 113.4).abs() < 1.0 && (img.h - 75.6).abs() < 1.0, "3 × 2 cm: {} × {}", img.w, img.h);
        assert_eq!(l.unsupported, vec!["élőfej és élőláb"]);
        assert_eq!(texts.last().map(String::as_str), Some("Vége."));
    }

    #[test]
    fn units_spaces_and_wrong_files() {
        assert_eq!(twips("1in"), Some(1440.0));
        assert!((twips("2.54cm").unwrap() - 1440.0).abs() < 0.01);
        assert_eq!(twips("12pt"), Some(240.0));
        assert_eq!(twips("x"), None);
        assert_eq!(collapse("a \n  b"), "a b");
        assert!(read(b"nem zip".to_vec()).is_err());
    }
}
