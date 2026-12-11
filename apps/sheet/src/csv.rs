//! CSV import and export. Import guesses the separator (`;`, `,` or tab) and
//! the encoding (UTF-8 or Windows-1250); values are read as typed, except that
//! numbers with leading zeros (codes, ISBNs) stay text. Export writes the
//! active sheet's values the way the Hungarian Excel reads them: `;`, decimal
//! comma, UTF-8 with BOM, CRLF.

use crate::book::{Cell, Sheet, Workbook};
use crate::eval::{parse_number_text, Value};
use crate::format::{display, parse_date, parse_input, NumFmt};
use crate::formula::{Locale, MAX_COL, MAX_ROW};
use fluxos_office::text::{decode, Encoding};

pub struct Imported {
    pub book: Workbook,
    pub separator: char,
    pub encoding: Encoding,
    /// Rows beyond the sheet's limit that were dropped.
    pub truncated: bool,
}

/// Splits CSV text into records (RFC 4180: quotes, doubled quotes, newlines in quotes).
pub fn split(text: &str, sep: char) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    let mut any = false;
    while let Some(c) = chars.next() {
        any = true;
        if quoted {
            match c {
                '"' if chars.peek() == Some(&'"') => {
                    field.push('"');
                    chars.next();
                }
                '"' => quoted = false,
                c => field.push(c),
            }
            continue;
        }
        match c {
            '"' if field.is_empty() => quoted = true,
            c if c == sep => row.push(std::mem::take(&mut field)),
            '\r' => {}
            '\n' => {
                row.push(std::mem::take(&mut field));
                rows.push(std::mem::take(&mut row));
                any = false;
            }
            c => field.push(c),
        }
    }
    if any {
        row.push(field);
        rows.push(row);
    }
    rows
}

/// The separator that splits the first lines most consistently.
pub fn guess_separator(text: &str) -> char {
    let sample: Vec<&str> = text.lines().take(20).collect();
    let mut best = (';', 0usize);
    for sep in [';', '\t', ','] {
        let counts: Vec<usize> = sample.iter().map(|l| l.matches(sep).count()).collect();
        let first = counts.first().copied().unwrap_or(0);
        if first == 0 {
            continue;
        }
        let consistent = counts.iter().filter(|&&c| c == first).count();
        let score = consistent * 100 + first;
        if score > best.1 {
            best = (sep, score);
        }
    }
    best.0
}

/// One field as a value. With `,` as separator the decimal mark is the point.
fn interpret(s: &str, loc: &Locale, dot_decimal: bool) -> (Value, Option<NumFmt>) {
    let t = s.trim();
    if t.len() > 1 && t.starts_with('0') && t.chars().all(|c| c.is_ascii_digit()) {
        return (Value::Text(s.to_string()), None); // leading zeros: a code, not a number
    }
    if dot_decimal {
        let numeric = !t.is_empty() && t.chars().all(|c| c.is_ascii_digit() || "+-.eE".contains(c)) && t.chars().any(|c| c.is_ascii_digit());
        if numeric {
            if let Some(n) = parse_number_text(t) {
                return (Value::Num(n), None);
            }
        }
        if let Some(d) = parse_date(t) {
            return (Value::Num(d), Some(NumFmt::Date));
        }
        if t.eq_ignore_ascii_case("true") || t.eq_ignore_ascii_case("false") {
            return (Value::Bool(t.eq_ignore_ascii_case("true")), None);
        }
        return (if s.is_empty() { Value::Empty } else { Value::Text(s.to_string()) }, None);
    }
    if s.starts_with('=') {
        return (Value::Text(s.to_string()), None); // formulas are not run from CSV
    }
    parse_input(s, loc)
}

fn sheet_name(file_stem: &str) -> String {
    let n: String = file_stem.chars().filter(|c| !"[]:*?/\\".contains(*c)).take(31).collect();
    if n.trim().is_empty() {
        "Munka1".into()
    } else {
        n
    }
}

pub fn import(bytes: &[u8], file_stem: &str, loc: &Locale) -> Imported {
    let (text, encoding) = decode(bytes);
    let separator = guess_separator(&text);
    let dot = separator == ',';
    let mut book = Workbook::new();
    let mut sheet = Sheet::new(sheet_name(file_stem));
    let mut truncated = false;
    let mut styles: std::collections::HashMap<NumFmt, u32> = Default::default();
    for (r, row) in split(&text, separator).into_iter().enumerate() {
        if r as u32 > MAX_ROW {
            truncated = true;
            break;
        }
        for (c, field) in row.into_iter().enumerate() {
            if c as u32 > MAX_COL {
                break;
            }
            let (value, fmt) = interpret(&field, loc, dot);
            if value.is_empty() {
                continue;
            }
            let style = match fmt {
                Some(f) => *styles.entry(f.clone()).or_insert_with(|| book.intern_style(crate::book::Style { num: f, ..Default::default() })),
                None => 0,
            };
            sheet.cells.insert((r as u32, c as u32), Cell { formula: None, value, style });
        }
    }
    book.sheets = vec![sheet];
    book.dirty = false;
    Imported { book, separator, encoding, truncated }
}

fn quote(s: &str, sep: char) -> String {
    if s.contains([sep, '"', '\n', '\r']) || s.starts_with(' ') || s.ends_with(' ') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

/// One field of the export: numbers in full precision (decimal comma), dates
/// and percentages as shown, the rest as shown.
fn field(book: &Workbook, cell: &Cell, loc: &Locale) -> String {
    let st = book.style_of(cell);
    match (&cell.value, &st.num) {
        (Value::Num(_), NumFmt::Date | NumFmt::DateTime | NumFmt::Percent { .. }) => display(&cell.value, &st.num, loc),
        (Value::Num(n), _) => loc.fmt_number(*n),
        (v, _) => display(v, &NumFmt::General, loc),
    }
}

/// The sheet's values as CSV bytes.
pub fn export(book: &Workbook, sheet: usize, loc: &Locale) -> Vec<u8> {
    let sep = if loc.decimal == ',' { ';' } else { ',' };
    let sh = &book.sheets[sheet];
    let (rows, cols) = sh.extent();
    let mut out = String::from("\u{feff}");
    for r in 0..rows {
        let line: Vec<String> = (0..cols).map(|c| sh.cells.get(&(r, c)).map_or(String::new(), |cell| quote(&field(book, cell, loc), sep))).collect();
        out.push_str(line.join(&sep.to_string()).trim_end_matches(sep));
        out.push_str("\r\n");
    }
    out.into_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formula::HU;

    #[test]
    fn splitting_and_guessing() {
        assert_eq!(split("a;\"b;c\";\"d \"\"e\"\"\"\r\nx;\"több\nsor\";\n", ';'), vec![vec!["a", "b;c", "d \"e\""], vec!["x", "több\nsor", ""]]);
        assert_eq!(split("a,b", ','), vec![vec!["a", "b"]]);
        assert_eq!(guess_separator("név;összeg\nA;1,5\nB;2"), ';');
        assert_eq!(guess_separator("name,amount\nA,1.5\nB,2"), ',');
        assert_eq!(guess_separator("név\tösszeg\nA\t1,5"), '\t');
        assert_eq!(guess_separator("egy oszlop\nsemmi"), ';');
    }

    #[test]
    fn hungarian_excel_csv() {
        let bytes = b"N\xE9v;\xD6sszeg;D\xE1tum;K\xF3d\r\nK\xF6nyv;12 500,5;2026.12.01.;0123\r\nTon\xE9r;18990;2026.12.09.;=1+1\r\n";
        let i = import(bytes, "kiadások", &HU);
        assert_eq!((i.separator, i.encoding), (';', Encoding::Windows1250));
        let b = &i.book;
        assert_eq!(b.sheets[0].name, "kiadások");
        assert_eq!(b.display(0, 0, 1, &HU), "Könyv");
        assert_eq!(b.display(0, 1, 1, &HU), "12500,5");
        assert_eq!(b.display(0, 2, 1, &HU), "2026. 12. 01.");
        assert_eq!(b.display(0, 3, 1, &HU), "0123", "leading zeros kept");
        assert_eq!(b.display(0, 3, 2, &HU), "=1+1", "formulas are not run from CSV");
    }

    #[test]
    fn comma_separated_with_decimal_points() {
        let i = import("\u{feff}name,amount,when\nA,1.5,2026-12-01\nB,\"1,000\",true\n".as_bytes(), "x", &HU);
        let b = &i.book;
        assert_eq!(i.encoding, Encoding::Utf8);
        assert_eq!(b.display(0, 1, 1, &HU), "1,5");
        assert_eq!(b.display(0, 2, 1, &HU), "2026. 12. 01.");
        assert_eq!(b.display(0, 1, 2, &HU), "1,000", "a quoted 1,000 stays text");
        assert_eq!(b.display(0, 2, 2, &HU), "IGAZ");
    }

    #[test]
    fn export_roundtrip() {
        let mut b = Workbook::new();
        b.paste(0, 0, 0, &[vec!["Név".into(), "Összeg".into(), "Arány".into()], vec!["Kiss; Anna".into(), "1 234,5".into(), "12,5%".into()], vec!["\"Idézet\"".into(), "=B2*2".into(), "2026.12.11.".into()]], &HU);
        let bytes = export(&b, 0, &HU);
        let text = String::from_utf8(bytes.clone()).unwrap();
        assert!(text.starts_with('\u{feff}'));
        assert_eq!(text.trim_start_matches('\u{feff}'), "Név;Összeg;Arány\r\n\"Kiss; Anna\";1234,5;12,5%\r\n\"\"\"Idézet\"\"\";2469;2026. 12. 11.\r\n");
        let back = import(&bytes, "x", &HU).book;
        for r in 0..3 {
            for c in 0..3 {
                assert_eq!(back.display(0, c, r, &HU), b.display(0, c, r, &HU).replace('\u{a0}', ""), "{c},{r}");
            }
        }
    }
}
