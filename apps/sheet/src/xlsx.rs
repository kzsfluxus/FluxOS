//! .xlsx (Office Open XML spreadsheet) reading and writing, for the subset
//! the workbook keeps: values, formulas (with their last results), bold,
//! italic, alignment, fill colour, number formats and column widths.
//! Anything else found in a file is listed in `Loaded::unsupported`.

use fluxos_egui::t;
use crate::book::{Cell, Formula, HAlign, Sheet, Style, Workbook};
use crate::eval::Value;
use crate::format::NumFmt;
use crate::formula::{self, parse_a1, ErrKind, FILE};
use fluxos_office::xml::{self, attr, escape, Ev};
use fluxos_office::zip::{Archive, Writer};
use std::collections::{BTreeSet, HashMap};
use std::rc::Rc;

pub struct Loaded {
    pub book: Workbook,
    /// Hungarian names of what the file had but the workbook does not keep.
    pub unsupported: Vec<String>,
}

/// Excel column width (characters) ↔ our points.
fn width_from_chars(w: f32) -> f32 {
    (w * 7.0 + 5.0) * 1.2
}
fn width_to_chars(p: f32) -> f32 {
    ((p / 1.2 - 5.0) / 7.0 * 100.0).round() / 100.0
}

fn builtin_numfmt(id: u32) -> Option<NumFmt> {
    Some(match id {
        0 => NumFmt::General,
        1 => NumFmt::Fixed { decimals: 0, grouping: false },
        2 => NumFmt::Fixed { decimals: 2, grouping: false },
        3 => NumFmt::Fixed { decimals: 0, grouping: true },
        4 => NumFmt::Fixed { decimals: 2, grouping: true },
        9 => NumFmt::Percent { decimals: 0 },
        10 => NumFmt::Percent { decimals: 2 },
        14..=17 => NumFmt::Date,
        22 => NumFmt::DateTime,
        _ => return None,
    })
}

fn rgb(s: &str) -> Option<u32> {
    let h = s.trim_start_matches('#');
    let h = if h.len() == 8 { &h[2..] } else { h }; // ARGB → RGB
    u32::from_str_radix(h, 16).ok().filter(|_| h.len() == 6)
}

/// Resolves a relationship target against the folder of the part that refers to it.
fn resolve(base_dir: &str, target: &str) -> String {
    if let Some(abs) = target.strip_prefix('/') {
        return abs.to_string();
    }
    let mut parts: Vec<&str> = base_dir.split('/').filter(|p| !p.is_empty()).collect();
    for seg in target.split('/') {
        match seg {
            ".." => {
                parts.pop();
            }
            "." | "" => {}
            s => parts.push(s),
        }
    }
    parts.join("/")
}

pub fn read(bytes: Vec<u8>) -> Result<Loaded, String> {
    let zip = Archive::open(bytes).map_err(|e| e.to_string())?;
    let get = |name: &str| -> Result<Vec<Ev>, String> { xml::events(&zip.read_string(name).map_err(|e| e.to_string())?) };
    let mut unsupported = BTreeSet::new();
    for name in zip.names() {
        let n = name.to_lowercase();
        if n.starts_with("xl/charts/") {
            unsupported.insert("diagramok");
        } else if n.starts_with("xl/media/") || n.starts_with("xl/drawings/") {
            unsupported.insert(t("képek és rajzok"));
        } else if n.ends_with("vbaproject.bin") {
            unsupported.insert(t("makrók"));
        } else if n.starts_with("xl/pivottables/") {
            unsupported.insert(t("kimutatások"));
        } else if n.starts_with("xl/comments") || n.contains("threadedcomments") {
            unsupported.insert(t("megjegyzések"));
        }
    }

    // Workbook: sheet names and their parts.
    let rels: HashMap<String, String> = get("xl/_rels/workbook.xml.rels")?
        .into_iter()
        .filter_map(|e| match e {
            Ev::Start(n, a) if n == "Relationship" => Some((attr(&a, "Id")?.to_string(), resolve("xl", attr(&a, "Target")?))),
            _ => None,
        })
        .collect();
    let mut sheet_parts = Vec::new();
    for e in get("xl/workbook.xml")? {
        if let Ev::Start(n, a) = e {
            if n == "sheet" {
                let name = attr(&a, "name").unwrap_or("Munka").to_string();
                let part = attr(&a, "id").and_then(|id| rels.get(id)).cloned().ok_or(t("hiányzó munkalap-hivatkozás"))?;
                sheet_parts.push((name, part));
            }
        }
    }
    if sheet_parts.is_empty() {
        return Err(t("a fájlban nincs munkalap").into());
    }

    // Shared strings (rich text runs are joined).
    let mut strings = Vec::new();
    if zip.contains("xl/sharedStrings.xml") {
        let (mut cur, mut in_si, mut in_t, mut in_rph) = (String::new(), false, false, false);
        for e in get("xl/sharedStrings.xml")? {
            match e {
                Ev::Start(n, _) if n == "si" => {
                    in_si = true;
                    cur.clear();
                }
                Ev::End(n) if n == "si" => {
                    in_si = false;
                    strings.push(std::mem::take(&mut cur));
                }
                Ev::Start(n, _) if n == "rPh" => in_rph = true, // phonetic hints: not part of the text
                Ev::End(n) if n == "rPh" => in_rph = false,
                Ev::Start(n, _) if n == "t" => in_t = true,
                Ev::End(n) if n == "t" => in_t = false,
                Ev::Text(t) if in_si && in_t && !in_rph => cur.push_str(&t),
                _ => {}
            }
        }
    }

    // Styles: cellXfs index → our Style.
    let mut book = Workbook::new();
    book.sheets.clear();
    let mut xf_style: Vec<u32> = vec![0];
    if zip.contains("xl/styles.xml") {
        let ev = get("xl/styles.xml")?;
        let mut numfmts: HashMap<u32, NumFmt> = HashMap::new();
        let mut fonts: Vec<(bool, bool)> = Vec::new();
        let mut fills: Vec<Option<u32>> = Vec::new();
        let mut xfs: Vec<Style> = Vec::new();
        let mut section = String::new();
        let mut font = (false, false);
        let mut fill: Option<u32> = None;
        let mut solid = false;
        let mut xf: Option<Style> = None;
        for e in ev {
            match e {
                Ev::Start(n, a) => match n.as_str() {
                    "numFmt" => {
                        if let (Some(id), Some(code)) = (attr(&a, "numFmtId").and_then(|v| v.parse().ok()), attr(&a, "formatCode")) {
                            numfmts.insert(id, NumFmt::from_code(code));
                        }
                    }
                    "fonts" | "fills" | "cellXfs" | "cellStyleXfs" | "borders" | "dxfs" => section = n.clone(),
                    "font" if section == "fonts" => font = (false, false),
                    "b" if section == "fonts" => font.0 = attr(&a, "val") != Some("0"),
                    "i" if section == "fonts" => font.1 = attr(&a, "val") != Some("0"),
                    "fill" if section == "fills" => {
                        fill = None;
                        solid = false;
                    }
                    "patternFill" if section == "fills" => solid = attr(&a, "patternType") == Some("solid"),
                    "fgColor" if section == "fills" && solid => fill = attr(&a, "rgb").and_then(rgb),
                    "xf" if section == "cellXfs" => {
                        let id = |k: &str| attr(&a, k).and_then(|v| v.parse::<usize>().ok()).unwrap_or(0);
                        let (bold, italic) = fonts.get(id("fontId")).copied().unwrap_or_default();
                        let nid = id("numFmtId") as u32;
                        xf = Some(Style {
                            bold,
                            italic,
                            align: HAlign::General,
                            fill: fills.get(id("fillId")).copied().flatten(),
                            num: numfmts.get(&nid).cloned().or_else(|| builtin_numfmt(nid)).unwrap_or(NumFmt::General),
                        });
                    }
                    "alignment" if section == "cellXfs" => {
                        if let Some(s) = xf.as_mut() {
                            s.align = match attr(&a, "horizontal") {
                                Some("left") => HAlign::Left,
                                Some("center") | Some("centerContinuous") => HAlign::Center,
                                Some("right") => HAlign::Right,
                                _ => HAlign::General,
                            };
                        }
                    }
                    _ => {}
                },
                Ev::End(n) => match n.as_str() {
                    "font" if section == "fonts" => fonts.push(font),
                    "fill" if section == "fills" => fills.push(fill),
                    "xf" if section == "cellXfs" => {
                        if let Some(s) = xf.take() {
                            xfs.push(s);
                        }
                    }
                    "fonts" | "fills" | "cellXfs" | "cellStyleXfs" | "borders" | "dxfs" => section.clear(),
                    _ => {}
                },
                _ => {}
            }
        }
        xf_style = xfs.into_iter().map(|s| book.intern_style(s)).collect();
        if xf_style.is_empty() {
            xf_style.push(0);
        }
    }

    for (name, part) in sheet_parts {
        let mut sheet = Sheet::new(name);
        let ev = get(&part)?;
        // Shared formulas: si → (anchor col, anchor row, expression).
        let mut shared: HashMap<String, (u32, u32, Rc<formula::Expr>)> = HashMap::new();
        let mut i = 0;
        while i < ev.len() {
            match &ev[i] {
                Ev::Start(n, a) if n == "col" => {
                    let min: u32 = attr(a, "min").and_then(|v| v.parse().ok()).unwrap_or(1);
                    let max: u32 = attr(a, "max").and_then(|v| v.parse().ok()).unwrap_or(min).min(min + 512);
                    if let Some(w) = attr(a, "width").and_then(|v| v.parse::<f32>().ok()) {
                        for c in min..=max {
                            sheet.col_widths.insert(c - 1, width_from_chars(w));
                        }
                    }
                }
                Ev::Start(n, a) if n == "pane" && attr(a, "state").is_some_and(|v| v.starts_with("frozen")) => {
                    let split = |k: &str| attr(a, k).and_then(|v| v.parse::<f64>().ok()).map_or(0, |v| v as u32);
                    sheet.frozen = (split("xSplit").min(100), split("ySplit").min(1000));
                }
                Ev::Start(n, _) if n == "mergeCells" => {
                    unsupported.insert(t("egyesített cellák"));
                }
                Ev::Start(n, _) if n == "conditionalFormatting" => {
                    unsupported.insert(t("feltételes formázás"));
                }
                Ev::Start(n, _) if n == "dataValidations" => {
                    unsupported.insert(t("adatérvényesítés"));
                }
                Ev::Start(n, a) if n == "c" => {
                    let Some((col, row, _, _)) = attr(a, "r").and_then(parse_a1) else {
                        i += 1;
                        continue;
                    };
                    let t = attr(a, "t").unwrap_or("n").to_string();
                    let style = attr(a, "s").and_then(|v| v.parse::<usize>().ok()).and_then(|s| xf_style.get(s).copied()).unwrap_or(0);
                    let (mut v_text, mut f_text, mut f_attrs, mut is_text) = (None::<String>, None::<String>, Vec::new(), String::new());
                    let mut j = i + 1;
                    let mut cur = String::new();
                    while j < ev.len() && ev[j] != Ev::End("c".into()) {
                        match &ev[j] {
                            Ev::Start(n, at) if n == "f" => {
                                f_attrs = at.clone();
                                f_text = Some(String::new());
                                cur = "f".into();
                            }
                            Ev::Start(n, _) if n == "v" => {
                                v_text = Some(String::new());
                                cur = "v".into();
                            }
                            Ev::Start(n, _) if n == "t" => cur = "t".into(),
                            Ev::Text(tx) => match cur.as_str() {
                                "f" => f_text.get_or_insert_with(String::new).push_str(tx),
                                "v" => v_text.get_or_insert_with(String::new).push_str(tx),
                                "t" => is_text.push_str(tx),
                                _ => {}
                            },
                            Ev::End(_) => cur.clear(),
                            _ => {}
                        }
                        j += 1;
                    }
                    let value = match (t.as_str(), &v_text) {
                        ("s", Some(v)) => v.trim().parse::<usize>().ok().and_then(|k| strings.get(k)).map_or(Value::Empty, |s| Value::Text(s.clone())),
                        ("inlineStr", _) => Value::Text(is_text.clone()),
                        ("str", Some(v)) => Value::Text(v.clone()),
                        ("b", Some(v)) => Value::Bool(v.trim() == "1"),
                        ("e", Some(v)) => Value::Err(FILE.parse_error(v.trim()).unwrap_or(ErrKind::Value)),
                        (_, Some(v)) => v.trim().parse::<f64>().map(Value::Num).unwrap_or(Value::Empty),
                        _ => Value::Empty,
                    };
                    let formula = match f_text.as_deref().map(str::trim) {
                        Some(src) if !src.is_empty() => {
                            let parsed = formula::parse(src, &FILE).ok().map(Rc::new);
                            if attr(&f_attrs, "t") == Some("shared") {
                                if let (Some(si), Some(e)) = (attr(&f_attrs, "si"), &parsed) {
                                    shared.insert(si.to_string(), (col, row, e.clone()));
                                }
                            }
                            Some(parsed.map_or_else(|| Formula::Raw(src.to_string()), Formula::Parsed))
                        }
                        // A shared formula's follower: the master moved by the offset.
                        _ if attr(&f_attrs, "t") == Some("shared") => attr(&f_attrs, "si")
                            .and_then(|si| shared.get(si))
                            .map(|(c0, r0, e)| Formula::Parsed(Rc::new(formula::shift(e, col as i64 - *c0 as i64, row as i64 - *r0 as i64)))),
                        _ => None,
                    };
                    let cell = Cell { formula, value, style };
                    if !cell.is_blank() {
                        sheet.cells.insert((row, col), cell);
                    }
                    i = j;
                }
                _ => {}
            }
            i += 1;
        }
        book.sheets.push(sheet);
    }
    book.recalc_all();
    book.dirty = false;
    Ok(Loaded { book, unsupported: unsupported.into_iter().map(String::from).collect() })
}

/// Writes the workbook as .xlsx.
pub fn write(book: &Workbook) -> Vec<u8> {
    let mut zip = Writer::new();
    let n = book.sheets.len();
    let mut ct = String::from(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml"/><Override PartName="/xl/sharedStrings.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sharedStrings+xml"/>"#,
    );
    for i in 1..=n {
        ct.push_str(&format!(r#"<Override PartName="/xl/worksheets/sheet{i}.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>"#));
    }
    ct.push_str("</Types>");
    zip.add("[Content_Types].xml", ct.as_bytes(), true);
    zip.add(
        "_rels/.rels",
        br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#,
        true,
    );

    let mut wb = String::from(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><bookViews><workbookView/></bookViews><sheets>"#);
    let mut rels = String::from(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#);
    for (i, s) in book.sheets.iter().enumerate() {
        wb.push_str(&format!(r#"<sheet name="{}" sheetId="{}" r:id="rId{}"/>"#, escape(&s.name), i + 1, i + 1));
        rels.push_str(&format!(r#"<Relationship Id="rId{}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet{}.xml"/>"#, i + 1, i + 1));
    }
    wb.push_str(r#"</sheets><calcPr calcId="191029" fullCalcOnLoad="1"/></workbook>"#);
    rels.push_str(&format!(
        r#"<Relationship Id="rId{}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/><Relationship Id="rId{}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/sharedStrings" Target="sharedStrings.xml"/></Relationships>"#,
        n + 1,
        n + 2
    ));
    zip.add("xl/workbook.xml", wb.as_bytes(), true);
    zip.add("xl/_rels/workbook.xml.rels", rels.as_bytes(), true);
    zip.add("xl/styles.xml", styles_xml(book).as_bytes(), true);

    let mut strings: Vec<String> = Vec::new();
    let mut string_ix: HashMap<String, usize> = HashMap::new();
    for (i, s) in book.sheets.iter().enumerate() {
        let mut x = String::from(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#);
        let (fc, fr) = s.frozen;
        if (fc, fr) != (0, 0) {
            let pane = match (fc > 0, fr > 0) {
                (true, true) => "bottomRight",
                (false, true) => "bottomLeft",
                _ => "topRight",
            };
            let xs = if fc > 0 { format!(r#" xSplit="{fc}""#) } else { String::new() };
            let ys = if fr > 0 { format!(r#" ySplit="{fr}""#) } else { String::new() };
            let top_left = format!("{}{}", formula::col_name(fc), fr + 1);
            x.push_str(&format!(r#"<sheetViews><sheetView workbookViewId="0"><pane{xs}{ys} topLeftCell="{top_left}" activePane="{pane}" state="frozen"/></sheetView></sheetViews>"#));
        }
        x.push_str(r#"<sheetFormatPr defaultRowHeight="15"/>"#);
        if !s.col_widths.is_empty() {
            x.push_str("<cols>");
            for (c, w) in &s.col_widths {
                x.push_str(&format!(r#"<col min="{0}" max="{0}" width="{1}" customWidth="1"/>"#, c + 1, width_to_chars(*w)));
            }
            x.push_str("</cols>");
        }
        x.push_str("<sheetData>");
        let mut row_open: Option<u32> = None;
        for ((r, c), cell) in &s.cells {
            if row_open != Some(*r) {
                if row_open.is_some() {
                    x.push_str("</row>");
                }
                x.push_str(&format!(r#"<row r="{}">"#, r + 1));
                row_open = Some(*r);
            }
            let addr = format!("{}{}", formula::col_name(*c), r + 1);
            let s_attr = if cell.style != 0 { format!(r#" s="{}""#, cell.style) } else { String::new() };
            let f = cell.formula.as_ref().map(|f| format!("<f>{}</f>", escape(&crate::book::formula_file_text(f)))).unwrap_or_default();
            match (&cell.value, cell.formula.is_some()) {
                (Value::Empty, false) => x.push_str(&format!(r#"<c r="{addr}"{s_attr}/>"#)),
                (Value::Empty, true) => x.push_str(&format!(r#"<c r="{addr}"{s_attr}>{f}</c>"#)),
                (Value::Num(v), _) => x.push_str(&format!(r#"<c r="{addr}"{s_attr}>{f}<v>{}</v></c>"#, formula::fmt_general(*v))),
                (Value::Bool(b), _) => x.push_str(&format!(r#"<c r="{addr}"{s_attr} t="b">{f}<v>{}</v></c>"#, *b as u8)),
                (Value::Err(e), _) => x.push_str(&format!(r#"<c r="{addr}"{s_attr} t="e">{f}<v>{}</v></c>"#, escape(FILE.error_text(*e)))),
                (Value::Text(t), true) => x.push_str(&format!(r#"<c r="{addr}"{s_attr} t="str">{f}<v>{}</v></c>"#, escape(t))),
                (Value::Text(t), false) => {
                    let k = *string_ix.entry(t.clone()).or_insert_with(|| {
                        strings.push(t.clone());
                        strings.len() - 1
                    });
                    x.push_str(&format!(r#"<c r="{addr}"{s_attr} t="s"><v>{k}</v></c>"#));
                }
            }
        }
        if row_open.is_some() {
            x.push_str("</row>");
        }
        x.push_str("</sheetData></worksheet>");
        zip.add(&format!("xl/worksheets/sheet{}.xml", i + 1), x.as_bytes(), true);
    }

    let mut ss = format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" count="{0}" uniqueCount="{0}">"#, strings.len());
    for s in &strings {
        let space = if s.starts_with(char::is_whitespace) || s.ends_with(char::is_whitespace) { r#" xml:space="preserve""# } else { "" };
        ss.push_str(&format!("<si><t{space}>{}</t></si>", escape(s)));
    }
    ss.push_str("</sst>");
    zip.add("xl/sharedStrings.xml", ss.as_bytes(), true);
    zip.finish()
}

/// styles.xml with one cellXfs entry per workbook style (same index).
fn styles_xml(book: &Workbook) -> String {
    let mut numfmts: Vec<(u32, String)> = Vec::new();
    let mut fonts: Vec<(bool, bool)> = vec![(false, false)];
    let mut fills: Vec<u32> = Vec::new();
    let mut xfs = String::new();
    for st in &book.styles {
        let num_id = match &st.num {
            NumFmt::General => 0,
            f => {
                let code = f.code();
                match numfmts.iter().find(|(_, c)| *c == code) {
                    Some((id, _)) => *id,
                    None => {
                        let id = 164 + numfmts.len() as u32;
                        numfmts.push((id, code));
                        id
                    }
                }
            }
        };
        let font_id = match fonts.iter().position(|f| *f == (st.bold, st.italic)) {
            Some(i) => i,
            None => {
                fonts.push((st.bold, st.italic));
                fonts.len() - 1
            }
        };
        let fill_id = match st.fill {
            None => 0,
            Some(c) => {
                2 + match fills.iter().position(|f| *f == c) {
                    Some(i) => i,
                    None => {
                        fills.push(c);
                        fills.len() - 1
                    }
                }
            }
        };
        let align = match st.align {
            HAlign::General => String::new(),
            HAlign::Left => r#"<alignment horizontal="left"/>"#.into(),
            HAlign::Center => r#"<alignment horizontal="center"/>"#.into(),
            HAlign::Right => r#"<alignment horizontal="right"/>"#.into(),
        };
        let apply = format!(
            r#"{}{}{}{}"#,
            if num_id != 0 { r#" applyNumberFormat="1""# } else { "" },
            if font_id != 0 { r#" applyFont="1""# } else { "" },
            if fill_id != 0 { r#" applyFill="1""# } else { "" },
            if align.is_empty() { "" } else { r#" applyAlignment="1""# }
        );
        if align.is_empty() {
            xfs.push_str(&format!(r#"<xf numFmtId="{num_id}" fontId="{font_id}" fillId="{fill_id}" borderId="0" xfId="0"{apply}/>"#));
        } else {
            xfs.push_str(&format!(r#"<xf numFmtId="{num_id}" fontId="{font_id}" fillId="{fill_id}" borderId="0" xfId="0"{apply}>{align}</xf>"#));
        }
    }
    let mut x = String::from(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#);
    if !numfmts.is_empty() {
        x.push_str(&format!(r#"<numFmts count="{}">"#, numfmts.len()));
        for (id, code) in &numfmts {
            x.push_str(&format!(r#"<numFmt numFmtId="{id}" formatCode="{}"/>"#, escape(code)));
        }
        x.push_str("</numFmts>");
    }
    x.push_str(&format!(r#"<fonts count="{}">"#, fonts.len()));
    for (b, i) in &fonts {
        x.push_str(&format!(r#"<font>{}{}<sz val="11"/><name val="Calibri"/><family val="2"/></font>"#, if *b { "<b/>" } else { "" }, if *i { "<i/>" } else { "" }));
    }
    x.push_str(&format!(r#"</fonts><fills count="{}"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill>"#, fills.len() + 2));
    for c in &fills {
        x.push_str(&format!(r#"<fill><patternFill patternType="solid"><fgColor rgb="FF{c:06X}"/><bgColor indexed="64"/></patternFill></fill>"#));
    }
    x.push_str(r#"</fills><borders count="1"><border><left/><right/><top/><bottom/><diagonal/></border></borders><cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs>"#);
    x.push_str(&format!(r#"<cellXfs count="{}">{xfs}</cellXfs><cellStyles count="1"><cellStyle name="Normal" xfId="0" builtinId="0"/></cellStyles></styleSheet>"#, book.styles.len()));
    x
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formula::HU;

    fn fixture() -> Vec<u8> {
        std::fs::read(format!("{}/../../office/tests/fixtures/sample.xlsx", env!("CARGO_MANIFEST_DIR"))).unwrap()
    }

    #[test]
    fn reads_openpyxl_file() {
        let l = read(fixture()).unwrap();
        let b = &l.book;
        assert_eq!(b.sheets.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), vec!["Kiadások", "Munka2"]);
        assert_eq!(b.display(0, 0, 1, &HU), "Könyvek");
        assert_eq!(b.display(0, 1, 1, &HU), "12\u{a0}500,50", "#,##0.00");
        assert_eq!(b.display(0, 2, 1, &HU), "2026. 12. 01.", "date format");
        assert_eq!(b.input_text(0, 1, 4, &HU), "=SZUM(B2:B4)");
        assert_eq!(b.display(0, 1, 4, &HU), "34690,5", "computed (openpyxl stores no results)");
        assert_eq!(b.display(0, 1, 5, &HU), "sok");
        assert_eq!(b.display(0, 1, 6, &HU), "#ZÉRÓOSZTÓ!");
        assert_eq!(b.display(1, 0, 0, &HU), "69381", "cross-sheet");
        assert_eq!(b.display(1, 0, 1, &HU), "IGAZ");
        let a1 = b.style_of(b.cell(0, 0, 0).unwrap());
        assert!(a1.bold && a1.fill == Some(0xDDEEFF));
        assert!(b.style_of(b.cell(0, 0, 4).unwrap()).italic);
        assert_eq!(b.style_of(b.cell(0, 1, 4).unwrap()).align, HAlign::Right);
        assert!((b.sheets[0].col_width(0) - width_from_chars(18.0)).abs() < 0.01);
        assert!(l.unsupported.is_empty());
    }

    #[test]
    fn roundtrip_and_python_reads_it() {
        let mut b = read(fixture()).unwrap().book;
        b.set_input(0, 3, 0, "Megjegyzés  ", &HU).unwrap();
        b.set_input(0, 3, 1, "=HA(B2>10000;\"drága\";\"olcsó\")", &HU).unwrap();
        b.set_input(0, 3, 2, "12,5%", &HU).unwrap();
        let bytes = write(&b);
        let back = read(bytes.clone()).unwrap().book;
        for s in 0..2 {
            assert_eq!(back.sheets[s].cells.len(), b.sheets[s].cells.len());
            for &(r, c) in b.sheets[s].cells.keys() {
                assert_eq!(back.display(s, c, r, &HU), b.display(s, c, r, &HU), "{s}:{}{}", formula::col_name(c), r + 1);
                assert_eq!(back.input_text(s, c, r, &HU), b.input_text(s, c, r, &HU));
            }
        }
        assert_eq!(back.display(0, 3, 0, &HU), "Megjegyzés  ", "spaces kept");

        let path = std::env::temp_dir().join("fluxos-sheet-roundtrip.xlsx");
        std::fs::write(&path, &bytes).unwrap();
        let py = r#"
import sys, openpyxl
wb = openpyxl.load_workbook(sys.argv[1])
ws = wb["Kiadások"]
print(ws["B5"].value, ws["D2"].value, ws["D3"].number_format, ws["A1"].font.b, wb["Munka2"]["A1"].value)
wb2 = openpyxl.load_workbook(sys.argv[1], data_only=True)
print(wb2["Kiadások"]["B5"].value, wb2["Kiadások"]["D2"].value)
"#;
        let out = std::process::Command::new("python3").args(["-c", py]).arg(&path).output().expect("python3");
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        let text = String::from_utf8_lossy(&out.stdout);
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines[0], "=SUM(B2:B4) =IF(B2>10000,\"drága\",\"olcsó\") 0.0% True =Kiadások!B5*2");
        assert_eq!(lines[1], "34690.5 drága", "cached results are in the file");
    }

    #[test]
    fn frozen_panes_roundtrip_and_openpyxl_sees_them() {
        let mut b = Workbook::new();
        b.set_input(0, 0, 0, "Fejléc", &HU).unwrap();
        b.set_frozen(0, 1, 2);
        let bytes = write(&b);
        assert_eq!(read(bytes.clone()).unwrap().book.sheets[0].frozen, (1, 2));
        let path = std::env::temp_dir().join("fluxos-sheet-frozen.xlsx");
        std::fs::write(&path, &bytes).unwrap();
        let out = std::process::Command::new("python3")
            .args(["-c", "import sys,openpyxl; print(openpyxl.load_workbook(sys.argv[1]).active.freeze_panes)"])
            .arg(&path)
            .output()
            .expect("python3");
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "B3");
    }

    #[test]
    fn shared_formulas_and_unsupported_parts() {
        // A minimal Excel-style package with a shared formula and a merged range.
        let mut w = Writer::new();
        w.add("xl/workbook.xml", br#"<workbook xmlns:r="r"><sheets><sheet name="S" sheetId="1" r:id="rId1"/></sheets></workbook>"#, true);
        w.add("xl/_rels/workbook.xml.rels", br#"<Relationships><Relationship Id="rId1" Target="worksheets/sheet1.xml"/></Relationships>"#, true);
        w.add(
            "xl/worksheets/sheet1.xml",
            br#"<worksheet><sheetData><row r="1"><c r="A1"><v>1</v></c><c r="B1"><f t="shared" ref="B1:B3" si="0">A1*10</f><v>10</v></c></row>
<row r="2"><c r="A2"><v>2</v></c><c r="B2"><f t="shared" si="0"/><v>20</v></c></row>
<row r="3"><c r="A3"><v>3</v></c><c r="B3"><f t="shared" si="0"/></c></row></sheetData><mergeCells count="1"><mergeCell ref="C1:D1"/></mergeCells></worksheet>"#,
            true,
        );
        w.add("xl/charts/chart1.xml", b"<c/>", true);
        let l = read(w.finish()).unwrap();
        assert_eq!(l.book.input_text(0, 1, 2, &HU), "=A3*10");
        assert_eq!(l.book.display(0, 1, 2, &HU), "30");
        assert_eq!(l.unsupported, vec!["diagramok", "egyesített cellák"]);
        assert!(read(b"nem xlsx".to_vec()).is_err());
    }
}
