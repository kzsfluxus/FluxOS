//! Number formats (display) and reading what the user types into a cell,
//! in the style of the interface language (`Locale`): decimal mark, thousands
//! separator and dates ("2026. 12. 11.", "11/12/2026", "11.12.2026"); the
//! currency format is "Ft" in all of them.

use crate::eval::{civil_from_serial, date_serial, parse_number_text, Value};
use crate::formula::{fmt_general, Locale};
use fluxos_egui::locale;
use fluxos_egui::time::Date;

#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub enum NumFmt {
    #[default]
    General,
    /// Fixed decimals, optional thousands grouping.
    Fixed { decimals: u8, grouping: bool },
    Percent { decimals: u8 },
    Currency { decimals: u8 },
    Date,
    DateTime,
    /// A format code from a file we do not interpret; kept for saving, shown as General.
    Custom(String),
}

impl NumFmt {
    /// The Excel format code (for saving .xlsx).
    pub fn code(&self) -> String {
        let dec = |d: u8| if d == 0 { String::new() } else { format!(".{}", "0".repeat(d as usize)) };
        match self {
            NumFmt::General => "General".into(),
            NumFmt::Fixed { decimals, grouping } => format!("{}0{}", if *grouping { "#,##" } else { "" }, dec(*decimals)),
            NumFmt::Percent { decimals } => format!("0{}%", dec(*decimals)),
            NumFmt::Currency { decimals } => format!("#,##0{}\\ \"Ft\"", dec(*decimals)),
            NumFmt::Date => "yyyy\\.mm\\.dd\\.".into(),
            NumFmt::DateTime => "yyyy\\.mm\\.dd\\.\\ hh:mm".into(),
            NumFmt::Custom(c) => c.clone(),
        }
    }

    /// Our format for an Excel format code (built-in ids are resolved by the caller).
    pub fn from_code(code: &str) -> NumFmt {
        let c = code.trim();
        let plain: String = c.chars().filter(|ch| !"\\\"".contains(*ch)).collect::<String>().to_lowercase();
        if c.is_empty() || plain == "general" {
            return NumFmt::General;
        }
        let decimals = |s: &str| s.split('.').nth(1).map_or(0, |d| d.chars().take_while(|ch| *ch == '0').count() as u8);
        let is_date = plain.contains('y') || (plain.contains('d') && plain.contains('m'));
        if is_date {
            return if plain.contains('h') { NumFmt::DateTime } else { NumFmt::Date };
        }
        if plain.contains("ft") || plain.contains('€') || plain.contains("huf") {
            return NumFmt::Currency { decimals: decimals(&plain) };
        }
        if plain.ends_with('%') && plain.chars().all(|ch| "0.%#,".contains(ch)) {
            return NumFmt::Percent { decimals: decimals(&plain) };
        }
        if plain.chars().all(|ch| "0.#, ".contains(ch)) && plain.contains('0') {
            return NumFmt::Fixed { decimals: decimals(&plain), grouping: plain.contains(',') && plain.contains('#') };
        }
        NumFmt::Custom(c.to_string())
    }
}

/// "1234567" → "1 234 567" / "1,234,567" / "1.234.567" (the locale's grouping).
fn group(int_part: &str, loc: &Locale) -> String {
    let (sign, digits) = int_part.strip_prefix('-').map_or(("", int_part), |d| ("-", d));
    format!("{sign}{}", locale::group_digits(loc.lang, digits))
}

fn fixed(n: f64, decimals: u8, grouping: bool, loc: &Locale) -> String {
    // Halves round away from zero, as in spreadsheets (Rust's formatting rounds to even).
    let f = 10f64.powi(decimals as i32);
    let scaled = n * f;
    let rounded = (scaled.abs() * (1.0 + 1e-12)).round() * scaled.signum() / f;
    let s = format!("{:.*}", decimals as usize, rounded);
    let (int, frac) = s.split_once('.').map_or((s.as_str(), ""), |(i, f)| (i, f));
    let int = if int == "-0" { "0" } else { int };
    let int = if grouping { group(int, loc) } else { int.to_string() };
    if frac.is_empty() {
        int
    } else {
        format!("{int}{}{frac}", loc.decimal)
    }
}

pub fn fmt_date(serial: f64, loc: &Locale) -> String {
    let (y, m, d) = civil_from_serial(serial);
    locale::date_numeric(loc.lang, Date::new(y, m, d))
}

/// How a value shows in a cell.
pub fn display(v: &Value, f: &NumFmt, loc: &Locale) -> String {
    match v {
        Value::Empty => String::new(),
        Value::Text(t) => t.clone(),
        Value::Bool(b) => (if *b { loc.true_word } else { loc.false_word }).to_string(),
        Value::Err(e) => loc.error_text(*e).to_string(),
        Value::Num(n) => match f {
            NumFmt::General | NumFmt::Custom(_) => {
                let s = fmt_general(*n);
                if loc.decimal == '.' {
                    s
                } else {
                    s.replace('.', &loc.decimal.to_string())
                }
            }
            NumFmt::Fixed { decimals, grouping } => fixed(*n, *decimals, *grouping, loc),
            NumFmt::Percent { decimals } => format!("{}%", fixed(n * 100.0, *decimals, false, loc)),
            NumFmt::Currency { decimals } => format!("{}\u{a0}Ft", fixed(*n, *decimals, true, loc)),
            NumFmt::Date => fmt_date(*n, loc),
            NumFmt::DateTime => {
                let mins = ((n - n.floor()) * 1440.0).round() as u32;
                format!("{} {:02}:{:02}", fmt_date(*n, loc), mins / 60 % 24, mins % 60)
            }
        },
    }
}

/// What a typed entry means: a value and, if the entry implies one, a format.
/// (Formulas, starting with "=", are handled by the caller.)
pub fn parse_input(s: &str, loc: &Locale) -> (Value, Option<NumFmt>) {
    let t = s.trim();
    if let Some(rest) = s.strip_prefix('\'') {
        return (Value::Text(rest.to_string()), None);
    }
    if t.is_empty() {
        return (Value::Empty, None);
    }
    let up = t.to_uppercase();
    if up == loc.true_word || up == "TRUE" {
        return (Value::Bool(true), None);
    }
    if up == loc.false_word || up == "FALSE" {
        return (Value::Bool(false), None);
    }
    let decimals = |num: &str| num.rsplit_once(loc.decimal).map_or(0, |(_, f)| f.len().min(10) as u8);
    if let Some(p) = t.strip_suffix('%') {
        if let Some(n) = parse_local_number(p.trim(), loc) {
            return (Value::Num(n / 100.0), Some(NumFmt::Percent { decimals: decimals(p.trim()) }));
        }
    }
    let lower = t.to_lowercase();
    if let Some(p) = lower.strip_suffix("ft") {
        if let Some(n) = parse_local_number(p.trim(), loc) {
            return (Value::Num(n), Some(NumFmt::Currency { decimals: decimals(p.trim()) }));
        }
    }
    if let Some(n) = parse_local_number(t, loc) {
        return (Value::Num(n), None);
    }
    if let Some(serial) = parse_local_date(t, loc) {
        return (Value::Num(serial), Some(NumFmt::Date));
    }
    (Value::Text(s.to_string()), None)
}

/// "1 234,5", "-3", "0,25" (in Hungarian; "." is not a decimal point there;
/// in English "1,234.5", in German "1.234,5").
/// A space, or the locale's own separator, only groups thousands ("1 234 567"); anything else with spaces, such
/// as a phone number ("+36 30 123 4567"), is text. So is a whole number with a
/// leading zero ("0042", "06301234567"): it is a code, and the zero would be lost.
fn parse_local_number(t: &str, loc: &Locale) -> Option<f64> {
    let unsigned = t.strip_prefix(['-', '+']).unwrap_or(t);
    let int_part = unsigned.split(loc.decimal).next().unwrap_or("");
    let is_group = |c: char| c == ' ' || c == '\u{a0}' || c == '\u{202f}' || c == locale::group(loc.lang);
    let groups: Vec<&str> = int_part.split(is_group).collect();
    if groups.len() > 1 && !(matches!(groups[0].len(), 1..=3) && groups[1..].iter().all(|g| g.len() == 3)) {
        return None;
    }
    let digits: String = groups.concat();
    if digits.len() > 1 && digits.starts_with('0') {
        return None;
    }
    let cleaned: String = t.chars().filter(|c| !is_group(*c)).collect();
    let ok = !cleaned.is_empty()
        && cleaned.chars().enumerate().all(|(i, c)| c.is_ascii_digit() || c == loc.decimal || (i == 0 && (c == '-' || c == '+')))
        && cleaned.chars().filter(|c| *c == loc.decimal).count() <= 1
        && cleaned.chars().any(|c| c.is_ascii_digit());
    if !ok {
        return None;
    }
    parse_number_text(&cleaned.replace(loc.decimal, "."))
}

/// A date in the locale's numeric form ("11/12/2026", "11.12.2026"), or as
/// [`parse_date`] reads it, → date serial.
pub fn parse_local_date(t: &str, loc: &Locale) -> Option<f64> {
    match locale::parse_date(loc.lang, t) {
        Some(d) if d.year >= 1900 => Some(date_serial(d.year, d.month, d.day)),
        _ => parse_date(t),
    }
}

/// "2026.12.11.", "2026. 12. 11.", "2026-12-11" → date serial.
pub fn parse_date(t: &str) -> Option<f64> {
    let parts: Vec<&str> = t.trim_end_matches('.').split(['.', '-']).map(str::trim).collect();
    if parts.len() != 3 || parts[0].len() != 4 {
        return None;
    }
    let (y, m, d): (i32, u32, u32) = (parts[0].parse().ok()?, parts[1].parse().ok()?, parts[2].parse().ok()?);
    let dim = match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 => 29,
        2 => 28,
        _ => return None,
    };
    (d >= 1 && d <= dim && y >= 1900).then(|| date_serial(y, m, d))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formula::{DE, EN, FR, HU};

    #[test]
    fn other_languages_read_and_show_their_own_forms() {
        assert_eq!(parse_input("1,234.5", &EN), (Value::Num(1234.5), None));
        assert_eq!(parse_input("1,5", &EN).0, Value::Text("1,5".into()), "a comma is not an English decimal mark");
        assert_eq!(parse_input("12.5%", &EN), (Value::Num(0.125), Some(NumFmt::Percent { decimals: 1 })));
        assert_eq!(parse_input("11/12/2026", &EN), (Value::Num(46367.0), Some(NumFmt::Date)));
        assert_eq!(parse_input("1.234,5", &DE).0, Value::Num(1234.5));
        assert_eq!(parse_input("11.12.2026", &DE), (Value::Num(46367.0), Some(NumFmt::Date)));
        assert_eq!(parse_input("2026-12-11", &DE).0, Value::Num(46367.0), "ISO works everywhere");
        assert_eq!(parse_input("wahr", &DE).0, Value::Bool(true));
        assert_eq!(parse_input("1 234,5", &FR).0, Value::Num(1234.5));
        assert_eq!(parse_input("+36 30 123 4567", &DE).0, Value::Text("+36 30 123 4567".into()));
        let n = Value::Num(1234567.891);
        let grouped = NumFmt::Fixed { decimals: 2, grouping: true };
        assert_eq!(display(&n, &grouped, &EN), "1,234,567.89");
        assert_eq!(display(&n, &grouped, &DE), "1.234.567,89");
        assert_eq!(display(&n, &grouped, &FR), "1\u{202f}234\u{202f}567,89");
        assert_eq!(display(&n, &NumFmt::General, &EN), "1234567.891");
        assert_eq!(display(&Value::Num(46367.75), &NumFmt::DateTime, &EN), "11/12/2026 18:00");
        assert_eq!(display(&Value::Num(46367.0), &NumFmt::Date, &DE), "11.12.2026");
        assert_eq!(display(&Value::Bool(true), &NumFmt::General, &FR), "VRAI");
        assert_eq!(display(&Value::Err(crate::formula::ErrKind::Value), &NumFmt::General, &DE), "#WERT!");
    }

    #[test]
    fn typed_entries() {
        assert_eq!(parse_input("12,5", &HU), (Value::Num(12.5), None));
        assert_eq!(parse_input("1 234 567", &HU), (Value::Num(1_234_567.0), None));
        assert_eq!(parse_input("-0,5", &HU), (Value::Num(-0.5), None));
        assert_eq!(parse_input("12,5%", &HU), (Value::Num(0.125), Some(NumFmt::Percent { decimals: 1 })));
        assert_eq!(parse_input("12 500 Ft", &HU), (Value::Num(12500.0), Some(NumFmt::Currency { decimals: 0 })));
        assert_eq!(parse_input("2026.12.11.", &HU), (Value::Num(46367.0), Some(NumFmt::Date)));
        assert_eq!(parse_input("2026. 12. 11.", &HU).0, Value::Num(46367.0));
        assert_eq!(parse_input("2026-02-30", &HU).0, Value::Text("2026-02-30".into()), "no such day");
        assert_eq!(parse_input("igaz", &HU), (Value::Bool(true), None));
        assert_eq!(parse_input("'0123", &HU), (Value::Text("0123".into()), None));
        assert_eq!(parse_input("12.5", &HU).0, Value::Text("12.5".into()), "a point is not a Hungarian decimal mark");
        assert_eq!(parse_input("Árvíz", &HU).0, Value::Text("Árvíz".into()));
        // Phone numbers and codes stay text; real thousands grouping still works.
        for t in ["+36 30 123 4567", "06 30 123 4567", "06301234567", "0042", "12 34", "1 2345", "-007"] {
            assert_eq!(parse_input(t, &HU).0, Value::Text(t.into()), "{t}");
        }
        assert_eq!(parse_input("+36301234567", &HU).0, Value::Num(36_301_234_567.0), "no spaces, no leading zero: a number");
        assert_eq!(parse_input("-1 234,5", &HU).0, Value::Num(-1234.5));
        assert_eq!(parse_input("0", &HU).0, Value::Num(0.0));
        assert_eq!(parse_input("0,25", &HU).0, Value::Num(0.25));
        assert_eq!(parse_input("1\u{a0}000", &HU).0, Value::Num(1000.0));
    }

    #[test]
    fn display_formats() {
        let n = Value::Num(1234567.891);
        assert_eq!(display(&n, &NumFmt::General, &HU), "1234567,891");
        assert_eq!(display(&n, &NumFmt::Fixed { decimals: 2, grouping: true }, &HU), "1\u{a0}234\u{a0}567,89");
        assert_eq!(display(&Value::Num(-1234.5), &NumFmt::Fixed { decimals: 0, grouping: true }, &HU), "-1\u{a0}235");
        assert_eq!(display(&Value::Num(0.125), &NumFmt::Percent { decimals: 1 }, &HU), "12,5%");
        assert_eq!(display(&Value::Num(12500.0), &NumFmt::Currency { decimals: 0 }, &HU), "12\u{a0}500\u{a0}Ft");
        assert_eq!(display(&Value::Num(46367.75), &NumFmt::DateTime, &HU), "2026. 12. 11. 18:00");
        assert_eq!(display(&Value::Bool(false), &NumFmt::General, &HU), "HAMIS");
        assert_eq!(display(&Value::Err(crate::formula::ErrKind::Div0), &NumFmt::General, &HU), "#ZÉRÓOSZTÓ!");
    }

    #[test]
    fn excel_codes() {
        for f in [
            NumFmt::General,
            NumFmt::Fixed { decimals: 2, grouping: true },
            NumFmt::Fixed { decimals: 0, grouping: false },
            NumFmt::Percent { decimals: 1 },
            NumFmt::Currency { decimals: 0 },
            NumFmt::Date,
            NumFmt::DateTime,
        ] {
            assert_eq!(NumFmt::from_code(&f.code()), f, "{}", f.code());
        }
        assert_eq!(NumFmt::from_code("yyyy-mm-dd"), NumFmt::Date);
        assert_eq!(NumFmt::from_code("#,##0.00"), NumFmt::Fixed { decimals: 2, grouping: true });
        assert_eq!(NumFmt::from_code("[Red]0"), NumFmt::Custom("[Red]0".into()));
    }
}
