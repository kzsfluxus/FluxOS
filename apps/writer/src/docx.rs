//! .docx (Office Open XML) reading and writing — the subset the
//! [`Doc`](crate::doc::Doc) model holds: paragraph styles (title, headings,
//! lists), alignment, and character formatting.
//!
//! Anything else that would be lost (tables, pictures, headers, footnotes,
//! comments, tracked changes…) is listed in [`Loaded::unsupported`]; the app
//! then saves under a new name. Tables are read with their cells; merged
//! cells show as separate ones, nested tables as paragraphs of the outer cell.

use fluxos_egui::t;
use crate::doc::{Align, Block, Doc, Fmt, Img, PStyle, Para, Run, TCell, Table};
use std::sync::Arc;
use fluxos_office::xml::{self, attr, escape, Ev};
use fluxos_office::zip::{Archive, Writer};
use std::collections::{BTreeSet, HashMap};

pub struct Loaded {
    pub doc: Doc,
    /// Hungarian names of the parts we cannot keep, e.g. "táblázatok".
    pub unsupported: Vec<String>,
}

/// What a paragraph style id means for us.
#[derive(Default)]
struct Styles {
    para: HashMap<String, PStyle>,
    /// Character styles: bold / italic ("Strong", "Emphasis").
    chars: HashMap<String, (bool, bool)>,
}

fn read_styles(x: &str) -> Styles {
    let mut st = Styles::default();
    let Ok(ev) = xml::events(x) else { return st };
    let mut cur: Option<(String, String)> = None; // (type, id)
    for e in ev {
        match e {
            Ev::Start(n, a) if n == "style" => {
                cur = Some((attr(&a, "type").unwrap_or("").to_string(), attr(&a, "styleId").unwrap_or("").to_string()));
            }
            Ev::Start(n, a) if n == "name" => {
                let Some((ty, id)) = &cur else { continue };
                let name = attr(&a, "val").unwrap_or("").to_lowercase();
                if ty == "paragraph" {
                    let s = if name == "title" {
                        Some(PStyle::Title)
                    } else if let Some(n) = name.strip_prefix("heading ") {
                        n.trim().parse::<u8>().ok().map(|n| PStyle::Heading(n.clamp(1, 3)))
                    } else if name == "list bullet" {
                        Some(PStyle::Bullet)
                    } else if name == "list number" {
                        Some(PStyle::Number)
                    } else {
                        None
                    };
                    if let Some(s) = s {
                        st.para.insert(id.clone(), s);
                    }
                } else if ty == "character" {
                    match name.as_str() {
                        "strong" => {
                            st.chars.insert(id.clone(), (true, false));
                        }
                        "emphasis" => {
                            st.chars.insert(id.clone(), (false, true));
                        }
                        _ => {}
                    }
                }
            }
            Ev::End(n) if n == "style" => cur = None,
            _ => {}
        }
    }
    st
}

/// numId → for each level: bullet (true) or number (false).
fn read_numbering(x: &str) -> HashMap<String, Vec<bool>> {
    let mut abs: HashMap<String, Vec<bool>> = HashMap::new();
    let mut nums: HashMap<String, String> = HashMap::new();
    let Ok(ev) = xml::events(x) else { return HashMap::new() };
    let (mut cur_abs, mut cur_lvl, mut cur_num) = (None::<String>, 0usize, None::<String>);
    for e in ev {
        match e {
            Ev::Start(n, a) if n == "abstractNum" => cur_abs = attr(&a, "abstractNumId").map(str::to_string),
            Ev::Start(n, a) if n == "lvl" => cur_lvl = attr(&a, "ilvl").and_then(|v| v.parse().ok()).unwrap_or(0).min(8),
            Ev::Start(n, a) if n == "numFmt" => {
                if let Some(id) = &cur_abs {
                    let v = abs.entry(id.clone()).or_insert_with(|| vec![false; 9]);
                    v[cur_lvl] = attr(&a, "val") == Some("bullet");
                }
            }
            Ev::End(n) if n == "abstractNum" => cur_abs = None,
            Ev::Start(n, a) if n == "num" => cur_num = attr(&a, "numId").map(str::to_string),
            Ev::Start(n, a) if n == "abstractNumId" => {
                if let (Some(num), Some(v)) = (&cur_num, attr(&a, "val")) {
                    nums.insert(num.clone(), v.to_string());
                }
            }
            Ev::End(n) if n == "num" => cur_num = None,
            _ => {}
        }
    }
    nums.into_iter().filter_map(|(n, a)| abs.get(&a).map(|v| (n, v.clone()))).collect()
}

/// Relationship id → part path in the package (e.g. "word/media/image1.png").
fn read_rels(x: &str) -> HashMap<String, String> {
    let Ok(ev) = xml::events(x) else { return HashMap::new() };
    ev.into_iter()
        .filter_map(|e| match e {
            Ev::Start(n, a) if n == "Relationship" && attr(&a, "TargetMode") != Some("External") => {
                let t = attr(&a, "Target")?;
                let path = match t.strip_prefix('/') {
                    Some(abs) => abs.to_string(),
                    None => format!("word/{t}"),
                };
                Some((attr(&a, "Id")?.to_string(), path))
            }
            _ => None,
        })
        .collect()
}

fn on(a: &[(String, String)]) -> bool {
    !matches!(attr(a, "val"), Some("0" | "false" | "off" | "none"))
}

/// A paragraph being read.
#[derive(Default)]
struct PBuild {
    style_id: Option<String>,
    num: Option<(String, u8)>,
    ilvl: u8,
    align: Align,
    page_break: bool,
    /// Run indexes where a page break (`<w:br w:type="page"/>`) starts a new paragraph.
    breaks: Vec<usize>,
    runs: Vec<Run>,
}

pub fn read(bytes: Vec<u8>) -> Result<Loaded, String> {
    let zip = Archive::open(bytes).map_err(|_| t("nem .docx fájl (hibás ZIP)").to_string())?;
    let main = zip.read_string("word/document.xml").map_err(|_| t("nem .docx fájl (hiányzik a word/document.xml)").to_string())?;
    let styles = zip.read_string("word/styles.xml").map(|x| read_styles(&x)).unwrap_or_default();
    let numbering = zip.read_string("word/numbering.xml").map(|x| read_numbering(&x)).unwrap_or_default();
    let rels = zip.read_string("word/_rels/document.xml.rels").map(|x| read_rels(&x)).unwrap_or_default();
    let ev = xml::events(&main)?;

    let mut unsupported = BTreeSet::new();
    let mut top: Vec<Block> = Vec::new();
    let mut stack: Vec<PBuild> = Vec::new();
    // Table being read (only the outermost one has structure).
    let mut depth = 0usize;
    let mut table = Table { widths: Vec::new(), rows: Vec::new() };
    let mut row: Vec<TCell> = Vec::new();
    let mut cell: Option<Vec<Block>> = None;
    let mut span = 1usize;
    // A picture being read: its size (EMU) and relationship id.
    let mut drawing: Option<(f32, f32, Option<String>)> = None;
    let mut fmt = Fmt::default();
    let (mut in_ppr, mut in_rpr, mut in_t, mut in_num) = (false, false, false, false);
    let mut in_run = false;
    let mut skip = 0usize; // inside deleted text or a field instruction
    for e in ev {
        match e {
            Ev::Start(n, a) => {
                if skip > 0 {
                    skip += 1;
                    continue;
                }
                match n.as_str() {
                    "p" => {
                        if !stack.is_empty() {
                            unsupported.insert(t("szövegdobozok"));
                        }
                        stack.push(PBuild::default());
                    }
                    "pPr" => in_ppr = true,
                    "pStyle" if in_ppr => {
                        if let Some(p) = stack.last_mut() {
                            p.style_id = attr(&a, "val").map(str::to_string);
                        }
                    }
                    "numPr" if in_ppr => in_num = true,
                    "ilvl" if in_num => {
                        if let Some(p) = stack.last_mut() {
                            p.ilvl = attr(&a, "val").and_then(|v| v.parse().ok()).unwrap_or(0u8).min(8);
                        }
                    }
                    "numId" if in_num => {
                        if let (Some(p), Some(v)) = (stack.last_mut(), attr(&a, "val")) {
                            p.num = Some((v.to_string(), 0));
                        }
                    }
                    "jc" if in_ppr && !in_rpr => {
                        if let Some(p) = stack.last_mut() {
                            p.align = match attr(&a, "val") {
                                Some("center") => Align::Center,
                                Some("right" | "end") => Align::Right,
                                Some("both" | "distribute") => Align::Justify,
                                _ => Align::Left,
                            };
                        }
                    }
                    "r" => {
                        in_run = true;
                        fmt = Fmt::default();
                    }
                    "rPr" if in_run => in_rpr = true,
                    "rPr" => in_rpr = false, // paragraph mark format: not kept
                    "rStyle" if in_rpr => {
                        if let Some(&(b, i)) = attr(&a, "val").and_then(|v| styles.chars.get(v)) {
                            fmt.bold |= b;
                            fmt.italic |= i;
                        }
                    }
                    "b" if in_rpr => fmt.bold = on(&a),
                    "i" if in_rpr => fmt.italic = on(&a),
                    "u" if in_rpr => fmt.underline = on(&a),
                    "strike" | "dstrike" if in_rpr => fmt.strike = on(&a),
                    "sz" if in_rpr => fmt.size = attr(&a, "val").and_then(|v| v.parse::<f32>().ok()).map(|h| h / 2.0),
                    "color" if in_rpr => fmt.color = attr(&a, "val").filter(|v| *v != "auto").and_then(|v| u32::from_str_radix(v, 16).ok()),
                    "rFonts" if in_rpr => fmt.font = attr(&a, "ascii").or_else(|| attr(&a, "hAnsi")).map(str::to_string),
                    "t" if in_run => in_t = true,
                    "tab" if in_run && !in_ppr => push_text(&mut stack, &fmt, "\t"),
                    "br" if in_run && attr(&a, "type") == Some("page") => {
                        if let Some(p) = stack.last_mut() {
                            if p.runs.iter().all(|r| r.text.is_empty()) {
                                p.page_break = true;
                            } else {
                                // A fresh run, so the text after the break does not join the one before.
                                p.breaks.push(p.runs.len());
                                p.runs.push(Run::new("", fmt.clone()));
                            }
                        }
                    }
                    "pageBreakBefore" if in_ppr && on(&a) => {
                        if let Some(p) = stack.last_mut() {
                            p.page_break = true;
                        }
                    }
                    "br" | "cr" if in_run => push_text(&mut stack, &fmt, "\n"),
                    "noBreakHyphen" if in_run => push_text(&mut stack, &fmt, "-"),
                    "del" | "instrText" | "delText" => {
                        if n == "del" {
                            unsupported.insert(t("követett változások"));
                        }
                        skip = 1;
                    }
                    "ins" | "moveFrom" | "moveTo" => {
                        unsupported.insert(t("követett változások"));
                    }
                    "tbl" => {
                        depth += 1;
                        if depth == 1 {
                            table = Table { widths: Vec::new(), rows: Vec::new() };
                        } else {
                            unsupported.insert(t("táblázatba ágyazott táblázat"));
                        }
                    }
                    "gridCol" if depth == 1 => table.widths.push(attr(&a, "w").and_then(|v| v.parse().ok()).unwrap_or(0.0)),
                    "tr" if depth == 1 => row = Vec::new(),
                    "tc" if depth == 1 => {
                        cell = Some(Vec::new());
                        span = 1;
                    }
                    "gridSpan" if depth == 1 => {
                        span = attr(&a, "val").and_then(|v| v.parse().ok()).unwrap_or(1usize).clamp(1, 63);
                        if span > 1 {
                            unsupported.insert(t("egyesített cellák"));
                        }
                    }
                    "vMerge" => {
                        unsupported.insert(t("egyesített cellák"));
                    }
                    "drawing" if in_run => drawing = Some((0.0, 0.0, None)),
                    "anchor" if drawing.is_some() => {
                        unsupported.insert(t("szöveg körüli (lebegő) képek — a szövegben jelennek meg"));
                    }
                    "extent" => {
                        if let Some(d) = drawing.as_mut() {
                            d.0 = attr(&a, "cx").and_then(|v| v.parse().ok()).unwrap_or(0.0);
                            d.1 = attr(&a, "cy").and_then(|v| v.parse().ok()).unwrap_or(0.0);
                        }
                    }
                    "blip" => {
                        if let Some(d) = drawing.as_mut() {
                            d.2 = attr(&a, "embed").map(str::to_string);
                        }
                    }
                    "pict" | "object" => {
                        unsupported.insert(t("rajzok és régi formátumú képek"));
                    }
                    "headerReference" | "footerReference" => {
                        unsupported.insert(t("élőfej és élőláb"));
                    }
                    "footnoteReference" | "endnoteReference" => {
                        unsupported.insert(t("lábjegyzetek"));
                    }
                    "commentRangeStart" | "commentReference" => {
                        unsupported.insert(t("megjegyzések"));
                    }
                    "hyperlink" => {
                        unsupported.insert(t("hivatkozások (a szöveg megmarad)"));
                    }
                    "fldSimple" | "fldChar" => {
                        unsupported.insert(t("mezők (a szöveg megmarad)"));
                    }
                    "cols" if attr(&a, "num").and_then(|v| v.parse::<u32>().ok()).unwrap_or(1) > 1 => {
                        unsupported.insert(t("hasábok"));
                    }
                    _ => {}
                }
            }
            Ev::End(n) => {
                if skip > 0 {
                    skip -= 1;
                    continue;
                }
                match n.as_str() {
                    "pPr" => in_ppr = false,
                    "numPr" => in_num = false,
                    "rPr" => in_rpr = false,
                    "t" => in_t = false,
                    "r" => in_run = false,
                    "drawing" => {
                        let Some((cx, cy, rid)) = drawing.take() else { continue };
                        let data = rid.and_then(|r| rels.get(&r).cloned()).and_then(|t| zip.read(&t).ok());
                        match data.and_then(|d| Img::from_bytes(d, f32::MAX)) {
                            Some(mut img) => {
                                if cx > 0.0 && cy > 0.0 {
                                    (img.w, img.h) = (cx / EMU, cy / EMU);
                                }
                                if let Some(p) = stack.last_mut() {
                                    p.runs.push(Run::image(img, fmt.clone()));
                                }
                            }
                            None => {
                                unsupported.insert(t("rajzok, diagramok és nem PNG/JPEG képek"));
                            }
                        }
                    }
                    "p" => {
                        if let Some(b) = stack.pop() {
                            for p in finish(b, &styles, &numbering) {
                                let p = Block::Para(p);
                                match cell.as_mut() {
                                    Some(c) if depth > 0 => c.push(p),
                                    _ => top.push(p),
                                }
                            }
                        }
                    }
                    "tc" if depth == 1 => {
                        row.push(TCell { blocks: cell.take().unwrap_or_default() });
                        for _ in 1..span {
                            row.push(TCell::default());
                        }
                    }
                    "tr" if depth == 1 => table.rows.push(std::mem::take(&mut row)),
                    "tbl" => {
                        depth = depth.saturating_sub(1);
                        if depth == 0 {
                            top.push(Block::Table(std::mem::replace(&mut table, Table { widths: Vec::new(), rows: Vec::new() })));
                        }
                    }
                    _ => {}
                }
            }
            Ev::Text(t) if in_t && skip == 0 => push_text(&mut stack, &fmt, &t),
            Ev::Text(_) => {}
        }
    }
    Ok(Loaded { doc: Doc::from_blocks(top), unsupported: unsupported.into_iter().map(str::to_string).collect() })
}

fn push_text(stack: &mut [PBuild], fmt: &Fmt, t: &str) {
    let Some(p) = stack.last_mut() else { return };
    match p.runs.last_mut() {
        Some(r) if r.fmt == *fmt && r.image.is_none() => r.text.push_str(t),
        _ => p.runs.push(Run::new(t, fmt.clone())),
    }
}

/// The paragraph(s) read: a page break inside a paragraph splits it.
fn finish(mut b: PBuild, styles: &Styles, numbering: &HashMap<String, Vec<bool>>) -> Vec<Para> {
    let mut parts = Vec::new();
    for at in std::mem::take(&mut b.breaks).into_iter().rev() {
        let tail = b.runs.split_off(at.min(b.runs.len()));
        parts.push(tail);
    }
    let first_break = b.page_break;
    let runs = std::mem::take(&mut b.runs);
    let first = finish_one(&b, runs, first_break, styles, numbering);
    let mut out = vec![first];
    for runs in parts.into_iter().rev() {
        out.push(finish_one(&b, runs, true, styles, numbering));
    }
    out
}

fn finish_one(b: &PBuild, runs: Vec<Run>, page_break: bool, styles: &Styles, numbering: &HashMap<String, Vec<bool>>) -> Para {
    let named = b.style_id.as_deref().and_then(|id| styles.para.get(id)).copied();
    let style = match &b.num {
        Some((id, _)) if id != "0" => match numbering.get(id) {
            Some(levels) if levels[b.ilvl as usize] => PStyle::Bullet,
            Some(_) => PStyle::Number,
            None => named.unwrap_or(PStyle::Normal),
        },
        Some(_) => PStyle::Normal, // numId 0: list switched off
        None => named.unwrap_or(PStyle::Normal),
    };
    let level = if style.is_list() { b.ilvl } else { 0 };
    let mut p = Para { style, level, align: b.align, page_break, runs };
    p.normalize();
    p
}

// --- writing --------------------------------------------------------------

const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";

fn style_id(s: PStyle) -> Option<&'static str> {
    match s {
        PStyle::Normal => None,
        PStyle::Title => Some("Title"),
        PStyle::Heading(1) => Some("Heading1"),
        PStyle::Heading(2) => Some("Heading2"),
        PStyle::Heading(_) => Some("Heading3"),
        PStyle::Bullet | PStyle::Number => Some("ListParagraph"),
    }
}

/// Pictures to store as word/media files: (file name, bytes).
type Media = Vec<(String, Arc<Vec<u8>>)>;

fn write_run(out: &mut String, r: &Run, media: &mut Media) {
    if r.text.is_empty() {
        return;
    }
    out.push_str("<w:r>");
    let f = &r.fmt;
    let mut pr = String::new();
    if let Some(font) = &f.font {
        let e = escape(font);
        pr.push_str(&format!(r#"<w:rFonts w:ascii="{e}" w:hAnsi="{e}" w:cs="{e}"/>"#));
    }
    if f.bold {
        pr.push_str("<w:b/>");
    }
    if f.italic {
        pr.push_str("<w:i/>");
    }
    if f.strike {
        pr.push_str("<w:strike/>");
    }
    if let Some(c) = f.color {
        pr.push_str(&format!(r#"<w:color w:val="{c:06X}"/>"#));
    }
    if let Some(s) = f.size {
        let h = (s * 2.0).round() as u32;
        pr.push_str(&format!(r#"<w:sz w:val="{h}"/><w:szCs w:val="{h}"/>"#));
    }
    if f.underline {
        pr.push_str(r#"<w:u w:val="single"/>"#);
    }
    if !pr.is_empty() {
        out.push_str("<w:rPr>");
        out.push_str(&pr);
        out.push_str("</w:rPr>");
    }
    if let Some(img) = &r.image {
        write_drawing(out, img, media);
        out.push_str("</w:r>");
        return;
    }
    let mut seg = String::new();
    let flush = |out: &mut String, seg: &mut String| {
        if !seg.is_empty() {
            out.push_str(&format!(r#"<w:t xml:space="preserve">{}</w:t>"#, escape(seg)));
            seg.clear();
        }
    };
    for c in r.text.chars() {
        match c {
            '\n' => {
                flush(out, &mut seg);
                out.push_str("<w:br/>");
            }
            '\t' => {
                flush(out, &mut seg);
                out.push_str("<w:tab/>");
            }
            c => seg.push(c),
        }
    }
    flush(out, &mut seg);
    out.push_str("</w:r>");
}

/// Pixels (96 dpi) to EMU.
const EMU: f32 = 9525.0;

fn write_drawing(out: &mut String, img: &Img, media: &mut Media) {
    // The same picture (an undo copy, a paste) is stored once.
    let n = match media.iter().position(|(_, d)| Arc::ptr_eq(d, &img.data)) {
        Some(i) => i + 1,
        None => {
            media.push((format!("image{}.{}", media.len() + 1, img.ext), img.data.clone()));
            media.len()
        }
    };
    let (cx, cy) = ((img.w * EMU).round() as u64, (img.h * EMU).round() as u64);
    let rid = format!("rIdImg{n}");
    out.push_str(&format!(
        r#"<w:drawing><wp:inline distT="0" distB="0" distL="0" distR="0"><wp:extent cx="{cx}" cy="{cy}"/><wp:docPr id="{id}" name="Kép {n}"/><wp:cNvGraphicFramePr><a:graphicFrameLocks xmlns:a="{A}" noChangeAspect="1"/></wp:cNvGraphicFramePr><a:graphic xmlns:a="{A}"><a:graphicData uri="{PIC}"><pic:pic xmlns:pic="{PIC}"><pic:nvPicPr><pic:cNvPr id="{id}" name="{name}"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed="{rid}"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{cx}" cy="{cy}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing>"#,
        id = n + 1000,
        name = media[n - 1].0,
        A = "http://schemas.openxmlformats.org/drawingml/2006/main",
        PIC = "http://schemas.openxmlformats.org/drawingml/2006/picture",
    ));
}

/// numId for each paragraph of a flow: 1 for bullets, a new one for each
/// numbered list (so numbering restarts as it does on screen).
fn list_ids(blocks: &[Block], next: &mut u32) -> Vec<u32> {
    let mut ids = Vec::with_capacity(blocks.len());
    let mut in_list = false;
    let mut cur = 0;
    for b in blocks {
        let style = b.para().map_or(PStyle::Normal, |p| p.style);
        match style {
            PStyle::Bullet => {
                ids.push(1);
                in_list = true;
            }
            PStyle::Number => {
                if !in_list || cur == 0 {
                    *next += 1;
                    cur = *next;
                }
                in_list = true;
                ids.push(cur);
            }
            _ => {
                in_list = false;
                cur = 0;
                ids.push(0);
            }
        }
    }
    ids
}

fn write_para(out: &mut String, p: &Para, num: u32, media: &mut Media) {
    out.push_str("<w:p>");
    let mut pr = String::new();
    if let Some(id) = style_id(p.style) {
        pr.push_str(&format!(r#"<w:pStyle w:val="{id}"/>"#));
    }
    if p.page_break {
        pr.push_str("<w:pageBreakBefore/>");
    }
    if num > 0 {
        pr.push_str(&format!(r#"<w:numPr><w:ilvl w:val="{}"/><w:numId w:val="{num}"/></w:numPr>"#, p.level.min(8)));
    }
    let jc = match p.align {
        Align::Left => None,
        Align::Center => Some("center"),
        Align::Right => Some("right"),
        Align::Justify => Some("both"),
    };
    if let Some(jc) = jc {
        pr.push_str(&format!(r#"<w:jc w:val="{jc}"/>"#));
    }
    if !pr.is_empty() {
        out.push_str("<w:pPr>");
        out.push_str(&pr);
        out.push_str("</w:pPr>");
    }
    for r in &p.runs {
        write_run(out, r, media);
    }
    out.push_str("</w:p>");
}

fn write_flow(out: &mut String, blocks: &[Block], next: &mut u32, media: &mut Media) {
    let ids = list_ids(blocks, next);
    for (b, &num) in blocks.iter().zip(&ids) {
        match b {
            Block::Para(p) => write_para(out, p, num, media),
            Block::Table(t) => {
                out.push_str(r#"<w:tbl><w:tblPr><w:tblStyle w:val="TableGrid"/><w:tblW w:w="0" w:type="auto"/><w:tblLook w:val="04A0" w:firstRow="1" w:lastRow="0" w:firstColumn="1" w:lastColumn="0" w:noHBand="0" w:noVBand="1"/></w:tblPr><w:tblGrid>"#);
                for w in &t.widths {
                    out.push_str(&format!(r#"<w:gridCol w:w="{}"/>"#, w.round() as u32));
                }
                out.push_str("</w:tblGrid>");
                for row in &t.rows {
                    out.push_str("<w:tr>");
                    for (c, cell) in row.iter().enumerate() {
                        out.push_str(&format!(r#"<w:tc><w:tcPr><w:tcW w:w="{}" w:type="dxa"/></w:tcPr>"#, t.widths[c].round() as u32));
                        write_flow(out, &cell.blocks, next, media);
                        out.push_str("</w:tc>");
                    }
                    out.push_str("</w:tr>");
                }
                out.push_str("</w:tbl>");
            }
        }
    }
}

fn document_xml(doc: &Doc, next: &mut u32, media: &mut Media) -> String {
    let mut out = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="{W}" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing"><w:body>"#
    );
    write_flow(&mut out, &doc.blocks, next, media);
    out.push_str(r#"<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1417" w:right="1417" w:bottom="1417" w:left="1417" w:header="708" w:footer="708" w:gutter="0"/></w:sectPr></w:body></w:document>"#);
    out
}

fn styles_xml() -> String {
    let heading = |id: &str, name: &str, sz: u32, before: u32, after: u32, bold: bool| {
        format!(
            r#"<w:style w:type="paragraph" w:styleId="{id}"><w:name w:val="{name}"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:uiPriority w:val="9"/><w:qFormat/><w:pPr><w:keepNext/><w:spacing w:before="{before}" w:after="{after}"/><w:outlineLvl w:val="0"/></w:pPr><w:rPr>{}<w:sz w:val="{sz}"/><w:szCs w:val="{sz}"/></w:rPr></w:style>"#,
            if bold { "<w:b/>" } else { "" }
        )
    };
    let mut s = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:styles xmlns:w="{W}"><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="Calibri" w:hAnsi="Calibri" w:eastAsia="Calibri" w:cs="Calibri"/><w:sz w:val="22"/><w:szCs w:val="22"/><w:lang w:val="hu-HU"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:after="160" w:line="259" w:lineRule="auto"/></w:pPr></w:pPrDefault></w:docDefaults><w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/><w:qFormat/></w:style>"#
    );
    s.push_str(&heading("Title", "Title", 52, 0, 240, false).replace(r#"<w:outlineLvl w:val="0"/>"#, ""));
    s.push_str(&heading("Heading1", "heading 1", 32, 320, 120, true));
    s.push_str(&heading("Heading2", "heading 2", 26, 240, 80, true).replace(r#"w:val="0"/></w:pPr>"#, r#"w:val="1"/></w:pPr>"#));
    s.push_str(&heading("Heading3", "heading 3", 24, 240, 80, true).replace(r#"w:val="0"/></w:pPr>"#, r#"w:val="2"/></w:pPr>"#));
    s.push_str(r#"<w:style w:type="paragraph" w:styleId="ListParagraph"><w:name w:val="List Paragraph"/><w:basedOn w:val="Normal"/><w:uiPriority w:val="34"/><w:qFormat/><w:pPr><w:spacing w:after="60"/><w:contextualSpacing/></w:pPr></w:style>"#);
    let b = |side: &str| format!(r#"<w:{side} w:val="single" w:sz="4" w:space="0" w:color="auto"/>"#);
    s.push_str(&format!(
        r#"<w:style w:type="table" w:default="1" w:styleId="TableNormal"><w:name w:val="Normal Table"/><w:tblPr><w:tblInd w:w="0" w:type="dxa"/><w:tblCellMar><w:top w:w="0" w:type="dxa"/><w:left w:w="108" w:type="dxa"/><w:bottom w:w="0" w:type="dxa"/><w:right w:w="108" w:type="dxa"/></w:tblCellMar></w:tblPr></w:style><w:style w:type="table" w:styleId="TableGrid"><w:name w:val="Table Grid"/><w:basedOn w:val="TableNormal"/><w:pPr><w:spacing w:after="0" w:line="240" w:lineRule="auto"/></w:pPr><w:tblPr><w:tblBorders>{}{}{}{}{}{}</w:tblBorders></w:tblPr></w:style></w:styles>"#,
        b("top"), b("left"), b("bottom"), b("right"), b("insideH"), b("insideV")
    ));
    s
}

fn numbering_xml(last_id: u32) -> String {
    let mut s = format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:numbering xmlns:w="{W}">"#);
    for (abs, bullet) in [(1, true), (2, false)] {
        s.push_str(&format!(r#"<w:abstractNum w:abstractNumId="{abs}"><w:multiLevelType w:val="hybridMultilevel"/>"#));
        for l in 0..9u32 {
            let (fmt, text) = if bullet {
                ("bullet", ["•", "◦", "▪"][l as usize % 3].to_string())
            } else {
                (["decimal", "lowerLetter", "lowerRoman"][l as usize % 3], format!("%{}{}", l + 1, if l % 3 == 1 { ")" } else { "." }))
            };
            let left = 720 * (l + 1);
            s.push_str(&format!(
                r#"<w:lvl w:ilvl="{l}"><w:start w:val="1"/><w:numFmt w:val="{fmt}"/><w:lvlText w:val="{text}"/><w:lvlJc w:val="left"/><w:pPr><w:ind w:left="{left}" w:hanging="360"/></w:pPr></w:lvl>"#
            ));
        }
        s.push_str("</w:abstractNum>");
    }
    s.push_str(r#"<w:num w:numId="1"><w:abstractNumId w:val="1"/></w:num>"#);
    for id in 2..=last_id {
        s.push_str(&format!(r#"<w:num w:numId="{id}"><w:abstractNumId w:val="2"/><w:lvlOverride w:ilvl="0"><w:startOverride w:val="1"/></w:lvlOverride></w:num>"#));
    }
    s.push_str("</w:numbering>");
    s
}

pub fn write(doc: &Doc) -> Vec<u8> {
    let mut last = 1u32;
    let mut media = Media::new();
    let body = document_xml(doc, &mut last, &mut media);
    let image_types = r#"<Default Extension="png" ContentType="image/png"/><Default Extension="jpeg" ContentType="image/jpeg"/>"#;
    let image_rels: String = media
        .iter()
        .enumerate()
        .map(|(i, (name, _))| format!(r#"<Relationship Id="rIdImg{}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="media/{name}"/>"#, i + 1))
        .collect();
    let mut z = Writer::new();
    z.add(
        "[Content_Types].xml",
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/>{IMG}<Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/><Override PartName="/word/numbering.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.numbering+xml"/></Types>"#.replace("{IMG}", image_types).as_bytes(),
        true,
    );
    z.add(
        "_rels/.rels",
        br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#,
        true,
    );
    z.add(
        "word/_rels/document.xml.rels",
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/numbering" Target="numbering.xml"/>{IMG}</Relationships>"#.replace("{IMG}", &image_rels).as_bytes(),
        true,
    );
    z.add("word/document.xml", body.as_bytes(), true);
    z.add("word/styles.xml", styles_xml().as_bytes(), true);
    z.add("word/numbering.xml", numbering_xml(last).as_bytes(), true);
    for (name, data) in &media {
        // Already compressed formats: stored as they are.
        z.add(&format!("word/media/{name}"), data, false);
    }
    z.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::{Edit, Pos};

    fn fixture(name: &str) -> Vec<u8> {
        std::fs::read(format!("{}/../../office/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap()
    }

    fn sample_doc() -> Doc {
        let mut paras = vec![
            Para::plain(PStyle::Title, "Éves jelentés"),
            Para::plain(PStyle::Heading(1), "Bevezetés"),
            Para::plain(PStyle::Normal, "Árvíztűrő tükörfúrógép <&> \"idézet\"\tés\nsortörés"),
            Para::plain(PStyle::Bullet, "első pont"),
            Para::plain(PStyle::Bullet, "alpont"),
            Para::plain(PStyle::Normal, "köztes"),
            Para::plain(PStyle::Number, "egy"),
            Para::plain(PStyle::Number, "kettő"),
        ];
        paras[4].level = 1;
        paras[1].align = Align::Center;
        let mut d = Doc::from_paras(paras);
        d.format(Pos::new(2, 0), Pos::new(2, 9), |f| f.bold = true);
        d.format(Pos::new(2, 10), Pos::new(2, 13), |f| {
            f.italic = true;
            f.underline = true;
            f.color = Some(0xC00000);
            f.size = Some(14.0);
            f.font = Some("Times New Roman".into());
        });
        d.format(Pos::new(6, 0), Pos::new(6, 3), |f| f.strike = true);
        // A table after the list, with a list and bold text in a cell.
        let c = d.insert_table(Pos::new(7, 5), 2, 3).unwrap();
        let f = Fmt::default();
        let q = d.replace(c, c, "Fiók", &f, Edit::Typing);
        d.format(c, q, |f| f.bold = true);
        let (s, e) = d.next_cell(q, false).unwrap();
        let q = d.replace(s, e, "egy\nkettő", &f, Edit::Typing);
        d.set_paras(Pos { para: 0, ..q }, q, |p| p.style = PStyle::Number);
        if let Block::Table(t) = &mut d.blocks[8] {
            t.widths = vec![2000.0, 4072.0, 3000.0];
        }
        // A picture in the text, and the same one again in a cell.
        let png = fluxos_media::encode_png(&fluxos_media::Image::new(40, 20)).unwrap();
        let img = Img::from_bytes(png, 600.0).unwrap();
        d.insert_image(Pos::new(2, 5), Pos::new(2, 5), img.clone());
        let c = Pos::in_cell(crate::doc::CellRef { table: 8, row: 1, col: 2 }, 0, 0);
        d.insert_image(c, c, Img { w: 80.0, h: 40.0, ..img });
        d.dirty = false;
        d
    }

    #[test]
    fn roundtrip_keeps_the_model() {
        let d = sample_doc();
        let back = read(write(&d)).unwrap();
        assert!(back.unsupported.is_empty(), "{:?}", back.unsupported);
        assert_eq!(back.doc.blocks, d.blocks);
        assert!(matches!(back.doc.blocks[8], Block::Table(_)));
        // The picture is stored once though it appears twice.
        let zip = Archive::open(write(&d)).unwrap();
        let media: Vec<&str> = zip.names().filter(|n| n.starts_with("word/media/")).collect();
        assert_eq!(media, vec!["word/media/image1.png"]);
    }

    #[test]
    fn page_breaks_split_and_mark_paragraphs() {
        let body = r#"<w:p><w:r><w:t>első</w:t><w:br w:type="page"/><w:t>második</w:t></w:r></w:p><w:p><w:r><w:br w:type="page"/></w:r></w:p><w:p><w:r><w:t>harmadik</w:t></w:r></w:p><w:p><w:pPr><w:pageBreakBefore/></w:pPr><w:r><w:t>negyedik</w:t></w:r></w:p>"#;
        let mut z = Writer::new();
        z.add("word/document.xml", format!(r#"<w:document xmlns:w="{W}"><w:body>{body}</w:body></w:document>"#).as_bytes(), true);
        let d = read(z.finish()).unwrap().doc;
        let got: Vec<(String, bool)> = d.paras().iter().map(|p| (p.text(), p.page_break)).collect();
        let want = [("első", false), ("második", true), ("", true), ("harmadik", false), ("negyedik", true)];
        assert_eq!(got, want.map(|(t, b)| (t.to_string(), b)));
    }

    #[test]
    fn python_docx_fixture() {
        let l = read(fixture("sample.docx")).unwrap();
        let p = l.doc.paras();
        let texts: Vec<String> = p.iter().map(|p| p.text()).collect();
        assert_eq!(p[0].style, PStyle::Title);
        assert_eq!(texts[0], "Könyvtári beszámoló");
        assert_eq!(p[1].style, PStyle::Heading(1));
        assert_eq!(p[2].style, PStyle::Normal);
        let r = &p[2].runs;
        assert!(r.iter().any(|r| r.text == "félkövér" && r.fmt.bold));
        assert!(r.iter().any(|r| r.text == "dőlt" && r.fmt.italic));
        assert!(r.iter().any(|r| r.text == "piros" && r.fmt.color == Some(0xC00000) && r.fmt.size == Some(14.0)));
        let bullets: Vec<_> = p.iter().filter(|p| p.style == PStyle::Bullet).map(|p| p.text()).collect();
        assert_eq!(bullets, vec!["Kölcsönzés", "Beiratkozás"]);
        let numbers: Vec<_> = p.iter().filter(|p| p.style == PStyle::Number).map(|p| p.text()).collect();
        assert_eq!(numbers, vec!["Első lépés", "Második lépés"]);
        assert!(p.iter().any(|p| p.style == PStyle::Heading(2) && p.align == Align::Center));
        // The table with its cells; only the header is unsupported now.
        let t = l.doc.blocks.iter().find_map(|b| if let Block::Table(t) = b { Some(t) } else { None }).expect("table");
        assert_eq!((t.rows.len(), t.cols()), (2, 2));
        let cell = |r: usize, c: usize| crate::doc::blocks_text(&t.rows[r][c].blocks);
        assert_eq!([cell(0, 0), cell(0, 1), cell(1, 0), cell(1, 1)], ["Fiók", "Látogatók", "Diósd", "1204"]);
        assert!(t.widths.iter().all(|w| *w > 1000.0), "{:?}", t.widths);
        assert_eq!(l.unsupported, vec!["élőfej és élőláb"]);
        assert_eq!(texts.last().map(String::as_str), Some("Vége."));
        let img = p.iter().flat_map(|p| p.runs.iter()).find_map(|r| r.image.as_ref()).expect("picture");
        assert_eq!((img.ext, img.w.round(), img.h.round()), ("png", 113.0, 76.0), "3 × 2 cm at 96 dpi");
        assert_eq!(p[p.len() - 2].text(), "Kép: \u{FFFC}");
    }

    #[test]
    fn python_docx_reads_what_we_write() {
        let dir = std::env::temp_dir().join("fluxos-writer-test");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("ki.docx");
        std::fs::write(&path, write(&sample_doc())).unwrap();
        let script = r#"
import sys, docx
d = docx.Document(sys.argv[1])
for p in d.paragraphs:
    bold = ''.join(r.text for r in p.runs if r.bold)
    print(p.style.name, '|', p.text.replace('\n', '/').replace('\t', '>'), '|', bold, '|', p.alignment)
"#;
        let out = std::process::Command::new("python3").args(["-c", script, path.to_str().unwrap()]).output();
        let Ok(out) = out else { return };
        if !out.status.success() {
            panic!("python-docx: {}", String::from_utf8_lossy(&out.stderr));
        }
        let s = String::from_utf8_lossy(&out.stdout);
        let lines: Vec<&str> = s.lines().collect();
        assert_eq!(lines[0], "Title | Éves jelentés |  | None");
        assert!(lines[1].starts_with("Heading 1 | Bevezetés |  | CENTER"), "{}", lines[1]);
        assert_eq!(lines[2], "Normal | Árvíztűrő tükörfúrógép <&> \"idézet\">és/sortörés | Árvíztűrő | None");
        assert!(lines[3].starts_with("List Paragraph | első pont"));
        let script = r#"
import sys, docx
t = docx.Document(sys.argv[1]).tables[0]
print(len(t.rows), len(t.columns), t.cell(0, 0).text, t.cell(0, 1).text.replace('\n', '/'), t.style.name)
"#;
        let out = std::process::Command::new("python3").args(["-c", script, path.to_str().unwrap()]).output().unwrap();
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "2 3 Fiók egy/kettő Table Grid");
        let script = r#"
import sys, docx
d = docx.Document(sys.argv[1])
print(len(d.inline_shapes), round(d.inline_shapes[0].width.cm, 2), d.inline_shapes[0].type)
"#;
        let out = std::process::Command::new("python3").args(["-c", script, path.to_str().unwrap()]).output().unwrap();
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "2 1.06 WD_INLINE_SHAPE_TYPE.PICTURE", "{}", String::from_utf8_lossy(&out.stderr));
    }
}
