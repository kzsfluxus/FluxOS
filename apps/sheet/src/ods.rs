//! .ods (OpenDocument spreadsheet) reading, for the same subset as .xlsx:
//! values, formulas (OpenFormula, converted to the file form), bold, italic,
//! alignment, background, number formats and column widths. Writing .ods is
//! not supported yet (the app saves .xlsx instead).

use fluxos_egui::t;
use crate::book::{Cell, Formula, HAlign, Sheet, Style, Workbook};
use crate::eval::{date_serial, Value};
use crate::format::NumFmt;
use crate::formula::{self, ErrKind, FILE};
use crate::xlsx::Loaded;
use fluxos_office::xml::{self, attr, Ev};
use fluxos_office::zip::Archive;
use std::collections::{BTreeSet, HashMap};
use std::rc::Rc;

/// Repeated non-empty cells/rows are expanded at most this many times.
const MAX_REPEAT: u32 = 1000;

/// "1.3874in", "2.5cm", "25mm", "72pt" → our column width (points, as for .xlsx).
fn length_to_width(s: &str) -> Option<f32> {
    let s = s.trim();
    let split = s.find(|c: char| c.is_ascii_alphabetic())?;
    let (num, unit) = s.split_at(split);
    let v: f32 = num.parse().ok()?;
    let px = match unit {
        "in" => v * 96.0,
        "cm" => v * 37.795,
        "mm" => v * 3.7795,
        "pt" => v * 96.0 / 72.0,
        "pc" => v * 16.0,
        "px" => v,
        _ => return None,
    };
    Some(px * 1.2)
}

/// "#ddeeff" → 0xDDEEFF ("transparent" → None).
fn color(s: &str) -> Option<u32> {
    let h = s.strip_prefix('#')?;
    u32::from_str_radix(h, 16).ok().filter(|_| h.len() == 6)
}

/// "2026-12-01" or "2026-12-01T10:30:00" → date serial.
fn date_value(s: &str) -> Option<f64> {
    let (d, t) = s.split_once('T').unwrap_or((s, ""));
    let mut it = d.split('-');
    let (y, m, dd): (i32, u32, u32) = (it.next()?.parse().ok()?, it.next()?.parse().ok()?, it.next()?.parse().ok()?);
    let mut serial = date_serial(y, m, dd);
    if !t.is_empty() {
        let mut p = t.split(':');
        let h: f64 = p.next()?.parse().ok()?;
        let mi: f64 = p.next().unwrap_or("0").parse().ok()?;
        let sec: f64 = p.next().unwrap_or("0").trim_end_matches('Z').parse().unwrap_or(0.0);
        serial += (h * 3600.0 + mi * 60.0 + sec) / 86400.0;
    }
    Some(serial)
}

/// "PT10H30M00S" → fraction of a day.
fn time_value(s: &str) -> Option<f64> {
    let rest = s.strip_prefix("PT")?;
    let (mut total, mut num) = (0.0, String::new());
    for c in rest.chars() {
        match c {
            '0'..='9' | '.' => num.push(c),
            'H' => total += std::mem::take(&mut num).parse::<f64>().ok()? * 3600.0,
            'M' => total += std::mem::take(&mut num).parse::<f64>().ok()? * 60.0,
            'S' => total += std::mem::take(&mut num).parse::<f64>().ok()?,
            _ => return None,
        }
    }
    Some(total / 86400.0)
}

/// OpenFormula ("of:=SUM([.B2:.B4];[Munka2.A1])") → the file form ("SUM(B2:B4,Munka2!A1)").
pub fn convert_formula(src: &str) -> String {
    let s = src.strip_prefix("of:").or_else(|| src.strip_prefix("oooc:")).unwrap_or(src);
    let s = s.strip_prefix('=').unwrap_or(s);
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        match chars[i] {
            '"' => {
                out.push('"');
                i += 1;
                while i < chars.len() {
                    out.push(chars[i]);
                    if chars[i] == '"' {
                        if chars.get(i + 1) == Some(&'"') {
                            out.push('"');
                            i += 2;
                            continue;
                        }
                        break;
                    }
                    i += 1;
                }
                i += 1;
            }
            '[' => {
                let start = i + 1;
                let mut j = start;
                let mut quoted = false;
                while j < chars.len() && (quoted || chars[j] != ']') {
                    if chars[j] == '\'' {
                        quoted = !quoted;
                    }
                    j += 1;
                }
                let inner: String = chars[start..j.min(chars.len())].iter().collect();
                out.push_str(&convert_ref(&inner));
                i = j + 1;
            }
            ';' => {
                out.push(',');
                i += 1;
            }
            c => {
                out.push(c);
                i += 1;
            }
        }
    }
    out
}

/// ".B2:.B4" → "B2:B4"; "$'Első lap'.$A$1" → "'Első lap'!$A$1".
fn convert_ref(inner: &str) -> String {
    // Split at ':' outside quotes.
    let mut parts = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    for c in inner.chars() {
        match c {
            '\'' => {
                quoted = !quoted;
                cur.push(c);
            }
            ':' if !quoted => parts.push(std::mem::take(&mut cur)),
            c => cur.push(c),
        }
    }
    parts.push(cur);
    let one = |p: &str, with_sheet: bool| -> String {
        let p = p.strip_prefix('$').unwrap_or(p);
        // Sheet part ends at the last '.' outside quotes.
        let mut quoted = false;
        let mut dot = None;
        for (i, c) in p.char_indices() {
            match c {
                '\'' => quoted = !quoted,
                '.' if !quoted => dot = Some(i),
                _ => {}
            }
        }
        let (sheet, cell) = match dot {
            Some(d) => (&p[..d], &p[d + 1..]),
            None => ("", p),
        };
        let sheet = sheet.strip_prefix('$').unwrap_or(sheet);
        if cell.contains("#REF") || sheet.contains("#REF") {
            return "#REF!".into();
        }
        if with_sheet && !sheet.is_empty() {
            let name = sheet.trim_matches('\'').replace("''", "'");
            format!("'{}'!{cell}", name.replace('\'', "''"))
        } else {
            cell.to_string()
        }
    };
    let first = one(&parts[0], true);
    match parts.get(1) {
        Some(second) => format!("{first}:{}", one(second, false)),
        None => first,
    }
}

#[derive(Default, Clone)]
struct CellStyleDef {
    parent: Option<String>,
    data_style: Option<String>,
    bold: Option<bool>,
    italic: Option<bool>,
    fill: Option<Option<u32>>,
    align: Option<HAlign>,
}

#[derive(Default)]
struct Styles {
    data: HashMap<String, NumFmt>,
    cells: HashMap<String, CellStyleDef>,
    columns: HashMap<String, f32>,
}

impl Styles {
    /// Reads number formats and cell/column styles from styles.xml or content.xml.
    fn read(&mut self, ev: &[Ev]) {
        let mut data: Option<(String, NumFmt)> = None;
        // Literal text inside a number style (" Ft" makes a plain number style a currency).
        let mut in_text = false;
        let mut forint = false;
        let mut cell: Option<(String, CellStyleDef)> = None;
        let mut column: Option<String> = None;
        for e in ev {
            if let (Ev::Text(t), true) = (e, in_text) {
                let t = t.to_lowercase();
                forint |= t.contains("ft") || t.contains("huf");
            }
            match e {
                Ev::Start(n, a) => match n.as_str() {
                    "number-style" | "percentage-style" | "currency-style" | "date-style" | "time-style" | "boolean-style" | "text-style" => {
                        let name = attr(a, "name").unwrap_or("").to_string();
                        let f = match n.as_str() {
                            "percentage-style" => NumFmt::Percent { decimals: 0 },
                            "currency-style" => NumFmt::Currency { decimals: 0 },
                            "date-style" => NumFmt::Date,
                            "time-style" => NumFmt::DateTime,
                            "number-style" => NumFmt::Fixed { decimals: 0, grouping: false },
                            _ => NumFmt::General,
                        };
                        data = Some((name, f));
                        forint = false;
                    }
                    "text" if data.is_some() => in_text = true,
                    "number" => {
                        if let Some((_, f)) = data.as_mut() {
                            let d = attr(a, "decimal-places").and_then(|v| v.parse::<u8>().ok());
                            let g = attr(a, "grouping") == Some("true");
                            match f {
                                // A number style without fixed decimals is the plain (General) look.
                                NumFmt::Fixed { .. } => {
                                    *f = match d {
                                        Some(decimals) => NumFmt::Fixed { decimals, grouping: g },
                                        None => NumFmt::General,
                                    };
                                }
                                NumFmt::Percent { decimals } | NumFmt::Currency { decimals } => *decimals = d.unwrap_or(0),
                                _ => {}
                            }
                        }
                    }
                    "hours" => {
                        if let Some((_, f)) = data.as_mut() {
                            if *f == NumFmt::Date {
                                *f = NumFmt::DateTime;
                            }
                        }
                    }
                    "style" => {
                        let name = attr(a, "name").unwrap_or("").to_string();
                        match attr(a, "family") {
                            Some("table-cell") => {
                                let def = CellStyleDef {
                                    parent: attr(a, "parent-style-name").map(str::to_string),
                                    data_style: attr(a, "data-style-name").map(str::to_string),
                                    ..Default::default()
                                };
                                cell = Some((name, def));
                            }
                            Some("table-column") => column = Some(name),
                            _ => {}
                        }
                    }
                    "text-properties" => {
                        if let Some((_, d)) = cell.as_mut() {
                            if let Some(w) = attr(a, "font-weight") {
                                d.bold = Some(w == "bold" || w.parse::<u32>().is_ok_and(|v| v >= 600));
                            }
                            if let Some(s) = attr(a, "font-style") {
                                d.italic = Some(s == "italic" || s == "oblique");
                            }
                        }
                    }
                    "table-cell-properties" => {
                        if let Some((_, d)) = cell.as_mut() {
                            if let Some(bg) = attr(a, "background-color") {
                                d.fill = Some(color(bg));
                            }
                        }
                    }
                    "paragraph-properties" => {
                        if let Some((_, d)) = cell.as_mut() {
                            if let Some(al) = attr(a, "text-align") {
                                d.align = Some(match al {
                                    "start" | "left" => HAlign::Left,
                                    "center" => HAlign::Center,
                                    "end" | "right" => HAlign::Right,
                                    _ => HAlign::General,
                                });
                            }
                        }
                    }
                    "table-column-properties" => {
                        if let (Some(name), Some(w)) = (&column, attr(a, "column-width").and_then(length_to_width)) {
                            self.columns.insert(name.clone(), w);
                        }
                    }
                    _ => {}
                },
                Ev::End(n) if n == "text" => in_text = false,
                Ev::End(n) => match n.as_str() {
                    "number-style" | "percentage-style" | "currency-style" | "date-style" | "time-style" | "boolean-style" | "text-style" => {
                        if let Some((name, f)) = data.take() {
                            let f = match f {
                                NumFmt::Fixed { decimals, .. } if forint => NumFmt::Currency { decimals },
                                NumFmt::General if forint => NumFmt::Currency { decimals: 0 },
                                f => f,
                            };
                            self.data.insert(name, f);
                        }
                    }
                    "style" => {
                        if let Some((name, d)) = cell.take() {
                            self.cells.insert(name, d);
                        }
                        column = None;
                    }
                    _ => {}
                },
                _ => {}
            }
        }
    }

    /// A named cell style with its parents' properties filled in.
    fn resolve(&self, name: &str) -> Style {
        let mut chain = Vec::new();
        let mut cur = Some(name.to_string());
        while let Some(n) = cur {
            if chain.len() > 8 {
                break;
            }
            match self.cells.get(&n) {
                Some(d) => {
                    cur = d.parent.clone();
                    chain.push(d.clone());
                }
                None => break,
            }
        }
        let mut st = Style::default();
        for d in chain.iter().rev() {
            if let Some(b) = d.bold {
                st.bold = b;
            }
            if let Some(i) = d.italic {
                st.italic = i;
            }
            if let Some(f) = d.fill {
                st.fill = f;
            }
            if let Some(a) = d.align {
                st.align = a;
            }
            if let Some(ds) = d.data_style.as_ref().and_then(|n| self.data.get(n)) {
                st.num = ds.clone();
            }
        }
        st
    }
}

pub fn read(bytes: Vec<u8>) -> Result<Loaded, String> {
    let zip = Archive::open(bytes).map_err(|e| e.to_string())?;
    match zip.read_string("mimetype") {
        Ok(m) if m.trim() == "application/vnd.oasis.opendocument.spreadsheet" => {}
        Ok(_) => return Err(t("ez nem OpenDocument-táblázat").into()),
        Err(_) => {} // some writers omit it; content.xml decides
    }
    let mut unsupported = BTreeSet::new();
    for name in zip.names() {
        if name.starts_with("Pictures/") {
            unsupported.insert(t("képek és rajzok"));
        } else if name.starts_with("Object ") || name.starts_with("ObjectReplacements/") {
            unsupported.insert(t("diagramok és beágyazott objektumok"));
        } else if name.starts_with("Basic/") || name.starts_with("Scripts/") {
            unsupported.insert(t("makrók"));
        }
    }
    let mut styles = Styles::default();
    if zip.contains("styles.xml") {
        styles.read(&xml::events(&zip.read_string("styles.xml").map_err(|e| e.to_string())?)?);
    }
    let ev = xml::events(&zip.read_string("content.xml").map_err(|e| e.to_string())?)?;
    styles.read(&ev);

    let mut book = Workbook::new();
    book.sheets.clear();
    let mut style_ix: HashMap<String, u32> = HashMap::new();
    let mut intern = |book: &mut Workbook, name: &str| -> u32 {
        if let Some(i) = style_ix.get(name) {
            return *i;
        }
        let i = book.intern_style(styles.resolve(name));
        style_ix.insert(name.to_string(), i);
        i
    };

    let mut sheet: Option<Sheet> = None;
    // Column default cell styles as (first column, count, style).
    let mut col_defaults: Vec<(u32, u32, String)> = Vec::new();
    let mut next_col_def = 0u32;
    let mut row = 0u32;
    let mut row_repeat = 1u32;
    let mut row_cells: Vec<(u32, Cell, u32)> = Vec::new(); // (col, cell, columns repeated)
    let mut col = 0u32;
    // The cell being read.
    /// The cell being read: its attributes, its text, and whether a paragraph started.
    type CellRead = (Vec<(String, String)>, String, bool);
    let mut in_cell: Option<CellRead> = None;
    let mut depth_annotation = 0;
    for e in &ev {
        match e {
            Ev::Start(n, a) => match n.as_str() {
                "table" => {
                    sheet = Some(Sheet::new(attr(a, "name").unwrap_or("Munka")));
                    col_defaults.clear();
                    next_col_def = 0;
                    row = 0;
                }
                "table-column" if sheet.is_some() => {
                    let rep: u32 = attr(a, "number-columns-repeated").and_then(|v| v.parse().ok()).unwrap_or(1);
                    if let Some(sh) = sheet.as_mut() {
                        if let Some(w) = attr(a, "style-name").and_then(|s| styles.columns.get(s)) {
                            for c in next_col_def..(next_col_def + rep).min(next_col_def + 256).min(formula::MAX_COL + 1) {
                                sh.col_widths.insert(c, *w);
                            }
                        }
                    }
                    if let Some(ds) = attr(a, "default-cell-style-name").filter(|s| *s != "Default") {
                        col_defaults.push((next_col_def, rep, ds.to_string()));
                    }
                    next_col_def = next_col_def.saturating_add(rep);
                }
                "table-row" if sheet.is_some() => {
                    row_repeat = attr(a, "number-rows-repeated").and_then(|v| v.parse().ok()).unwrap_or(1);
                    row_cells.clear();
                    col = 0;
                }
                "table-cell" | "covered-table-cell" if sheet.is_some() => {
                    if a.iter().any(|(k, v)| (k == "number-columns-spanned" || k == "number-rows-spanned") && v != "1") {
                        unsupported.insert(t("egyesített cellák"));
                    }
                    in_cell = Some((a.clone(), String::new(), false));
                }
                "annotation" => {
                    depth_annotation += 1;
                    unsupported.insert(t("megjegyzések"));
                }
                "p" if in_cell.is_some() && depth_annotation == 0 => {
                    if let Some((_, text, any)) = in_cell.as_mut() {
                        if *any {
                            text.push('\n');
                        }
                        *any = true;
                    }
                }
                "s" if in_cell.is_some() && depth_annotation == 0 => {
                    if let Some((_, text, _)) = in_cell.as_mut() {
                        let n: usize = attr(a, "c").and_then(|v| v.parse().ok()).unwrap_or(1);
                        text.push_str(&" ".repeat(n.min(100)));
                    }
                }
                "tab" if in_cell.is_some() && depth_annotation == 0 => {
                    if let Some((_, text, _)) = in_cell.as_mut() {
                        text.push('\t');
                    }
                }
                "line-break" if in_cell.is_some() && depth_annotation == 0 => {
                    if let Some((_, text, _)) = in_cell.as_mut() {
                        text.push('\n');
                    }
                }
                "frame" if sheet.is_some() => {
                    unsupported.insert(t("képek és rajzok"));
                }
                "conditional-formats" | "conditional-format" => {
                    unsupported.insert(t("feltételes formázás"));
                }
                "content-validations" => {
                    unsupported.insert(t("adatérvényesítés"));
                }
                "data-pilot-tables" => {
                    unsupported.insert(t("kimutatások"));
                }
                _ => {}
            },
            Ev::Text(t) => {
                if depth_annotation == 0 {
                    if let Some((_, text, _)) = in_cell.as_mut() {
                        text.push_str(t);
                    }
                }
            }
            Ev::End(n) => match n.as_str() {
                "annotation" => depth_annotation -= 1,
                "table-cell" | "covered-table-cell" if in_cell.is_some() => {
                    let (a, text, _) = in_cell.take().expect("in a cell");
                    let rep: u32 = attr(&a, "number-columns-repeated").and_then(|v| v.parse().ok()).unwrap_or(1);
                    let value_type = attr(&a, "value-type").unwrap_or("");
                    let calc_type = a.iter().filter(|(k, _)| k == "value-type").map(|(_, v)| v.as_str()).next_back().unwrap_or(value_type);
                    let num = |k: &str| attr(&a, k).and_then(|v| v.parse::<f64>().ok());
                    let value = match (value_type, calc_type) {
                        (_, "error") => Value::Err(FILE.parse_error(text.trim()).unwrap_or(ErrKind::Value)),
                        ("float" | "percentage" | "currency", _) => num("value").map_or(Value::Empty, Value::Num),
                        ("date", _) => attr(&a, "date-value").and_then(date_value).map_or(Value::Empty, Value::Num),
                        ("time", _) => attr(&a, "time-value").and_then(time_value).map_or(Value::Empty, Value::Num),
                        ("boolean", _) => Value::Bool(attr(&a, "boolean-value") == Some("true")),
                        ("string", _) => Value::Text(attr(&a, "string-value").map_or(text.clone(), str::to_string)),
                        _ if !text.is_empty() => Value::Text(text.clone()),
                        _ => Value::Empty,
                    };
                    let formula = attr(&a, "formula").map(|f| {
                        let conv = convert_formula(f);
                        match formula::parse(&conv, &FILE) {
                            Ok(e) => Formula::Parsed(Rc::new(e)),
                            Err(_) => Formula::Raw(conv),
                        }
                    });
                    let style_name = attr(&a, "style-name").map(str::to_string).or_else(|| {
                        col_defaults.iter().find(|(c0, n, _)| col >= *c0 && col < c0.saturating_add(*n)).map(|(_, _, s)| s.clone())
                    });
                    let mut style = match style_name.as_deref() {
                        Some(s) if s != "Default" => intern(&mut book, s),
                        _ => 0,
                    };
                    // A date/percent value whose style has no fitting format still shows as one.
                    let fmt_missing = matches!(book.styles[style as usize].num, NumFmt::General);
                    if fmt_missing && matches!(value, Value::Num(_)) {
                        let implied = match value_type {
                            "date" => Some(if attr(&a, "date-value").is_some_and(|d| d.contains('T')) { NumFmt::DateTime } else { NumFmt::Date }),
                            "percentage" => Some(NumFmt::Percent { decimals: 0 }),
                            "currency" => Some(NumFmt::Currency { decimals: 0 }),
                            _ => None,
                        };
                        if let Some(f) = implied {
                            let mut st = book.styles[style as usize].clone();
                            st.num = f;
                            style = book.intern_style(st);
                        }
                    }
                    let cell = Cell { formula, value, style };
                    if cell.formula.is_some() || !cell.value.is_empty() {
                        row_cells.push((col, cell, rep.min(MAX_REPEAT)));
                    }
                    col = col.saturating_add(rep);
                }
                "table-row" if sheet.is_some() => {
                    let reps = if row_cells.is_empty() { 0 } else { row_repeat.min(MAX_REPEAT) };
                    if let Some(sh) = sheet.as_mut() {
                        for k in 0..reps {
                            for (c, cell, n) in &row_cells {
                                for j in 0..*n {
                                    let (cc, rr) = (c + j, row + k);
                                    if cc <= formula::MAX_COL && rr <= formula::MAX_ROW {
                                        sh.cells.insert((rr, cc), cell.clone());
                                    }
                                }
                            }
                        }
                    }
                    row = row.saturating_add(row_repeat);
                }
                "table" => {
                    if let Some(sh) = sheet.take() {
                        book.sheets.push(sh);
                    }
                }
                _ => {}
            },
        }
    }
    if book.sheets.is_empty() {
        return Err(t("a fájlban nincs munkalap").into());
    }
    book.recalc_all();
    book.dirty = false;
    Ok(Loaded { book, unsupported: unsupported.into_iter().map(String::from).collect() })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formula::HU;

    #[test]
    fn openformula_conversion() {
        assert_eq!(convert_formula("of:=SUM([.B2:.B4])"), "SUM(B2:B4)");
        assert_eq!(convert_formula("of:=IF([.B5]>30000;\"sok;nem\";\"kevés\")"), "IF(B5>30000,\"sok;nem\",\"kevés\")");
        assert_eq!(convert_formula("of:=[$Munka2.$A$1]*2"), "'Munka2'!$A$1*2");
        assert_eq!(convert_formula("of:=SUM(['Első lap'.A1:.A3])"), "SUM('Első lap'!A1:A3)");
        assert_eq!(convert_formula("of:=[.#REF!]+1"), "#REF!+1");
        assert_eq!(length_to_width("1in"), Some(96.0 * 1.2));
        assert_eq!(time_value("PT10H30M00S"), Some(0.4375));
        assert_eq!(date_value("2026-12-11T18:00:00"), Some(46367.75));
    }

    #[test]
    fn reads_libreoffice_file() {
        let bytes = std::fs::read(format!("{}/../../office/tests/fixtures/sample.ods", env!("CARGO_MANIFEST_DIR"))).unwrap();
        let l = read(bytes).unwrap();
        let b = &l.book;
        assert_eq!(b.sheets.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), vec!["Kiadások", "Munka2"]);
        assert_eq!(b.display(0, 0, 1, &HU), "Könyvek");
        assert_eq!(b.display(0, 1, 1, &HU), "12\u{a0}500,50");
        assert_eq!(b.display(0, 2, 1, &HU), "2026. 12. 01.", "date format from the column's default style");
        assert_eq!(b.input_text(0, 1, 4, &HU), "=SZUM(B2:B4)");
        assert_eq!(b.display(0, 1, 4, &HU), "34690,5");
        assert_eq!(b.display(0, 1, 5, &HU), "sok");
        assert_eq!(b.display(0, 1, 6, &HU), "#ZÉRÓOSZTÓ!");
        assert_eq!(b.display(1, 0, 0, &HU), "69381");
        assert_eq!(b.display(1, 0, 1, &HU), "IGAZ");
        let a1 = b.style_of(b.cell(0, 0, 0).unwrap());
        assert!(a1.bold && a1.fill == Some(0xDDEEFF));
        assert!(b.style_of(b.cell(0, 0, 4).unwrap()).italic);
        assert!(b.sheets[0].col_width(0) > b.sheets[0].col_width(1), "column widths");
        assert!(l.unsupported.is_empty(), "{:?}", l.unsupported);
        assert_eq!(b.sheets[0].cells.len(), 16, "huge empty repeats are not expanded");
    }

    #[test]
    fn reads_rich_file_and_lists_what_it_drops() {
        let bytes = std::fs::read(format!("{}/../../office/tests/fixtures/rich.ods", env!("CARGO_MANIFEST_DIR"))).unwrap();
        let l = read(bytes).unwrap();
        let b = &l.book;
        assert_eq!(b.display(0, 0, 1, &HU), "12,5%");
        assert_eq!(b.display(0, 1, 1, &HU), "12\u{a0}500\u{a0}Ft");
        assert_eq!(b.display(0, 2, 1, &HU), "első sor\nmásodik sor", "paragraphs become lines");
        assert_eq!(b.display(0, 3, 2, &HU), "7", "repeated identical cells are expanded");
        assert_eq!(b.display(0, 1, 3, &HU), "28");
        assert_eq!(b.display(0, 0, 3, &HU), "megjegyzéssel", "the comment's text is not mixed into the cell");
        assert_eq!(l.unsupported, vec!["egyesített cellák", "megjegyzések"]);
    }
}
