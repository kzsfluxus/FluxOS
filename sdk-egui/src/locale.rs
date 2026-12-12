//! Language-dependent forms of numbers and dates (N3): decimal mark, digit
//! grouping, month and weekday names, date formats. Every function takes the
//! language explicitly; apps pass [`crate::i18n::lang()`].
//!
//! Hungarian: "2026. december 11.", "2026. 12. 11.", "1 234,5".
//! British English: "11 December 2026", "11/12/2026", "1,234.5".
//! German: "11. Dezember 2026", "11.12.2026", "1.234,5".
//! French: "11 décembre 2026", "11/12/2026", "1 234,5" (narrow no-break space).
//! The week starts on Monday in all four.

use crate::i18n::Lang;
use fluxos_sdk::time::Date;

pub fn decimal(l: Lang) -> char {
    match l {
        Lang::En => '.',
        _ => ',',
    }
}

/// Thousands separator.
pub fn group(l: Lang) -> char {
    match l {
        Lang::Hu => '\u{a0}',
        Lang::En => ',',
        Lang::De => '.',
        Lang::Fr => '\u{202f}',
    }
}

/// Groups the digits of an integer part ("1234567" → "1 234 567").
pub fn group_digits(l: Lang, digits: &str) -> String {
    let mut out = String::with_capacity(digits.len() + digits.len() / 3 * 3);
    let n = digits.chars().count();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (n - i).is_multiple_of(3) {
            out.push(group(l));
        }
        out.push(c);
    }
    out
}

/// An integer with grouped digits.
pub fn int(l: Lang, n: i64) -> String {
    let s = group_digits(l, &n.unsigned_abs().to_string());
    if n < 0 { format!("-{s}") } else { s }
}

/// A number with a fixed count of decimals, not grouped ("1,5" / "1.5").
pub fn fixed(l: Lang, v: f64, decimals: usize) -> String {
    let s = format!("{v:.decimals$}");
    if decimal(l) == '.' { s } else { s.replace('.', &decimal(l).to_string()) }
}

const MONTHS: [[&str; 12]; 4] = [
    ["január", "február", "március", "április", "május", "június", "július", "augusztus", "szeptember", "október", "november", "december"],
    ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"],
    ["Januar", "Februar", "März", "April", "Mai", "Juni", "Juli", "August", "September", "Oktober", "November", "Dezember"],
    ["janvier", "février", "mars", "avril", "mai", "juin", "juillet", "août", "septembre", "octobre", "novembre", "décembre"],
];

/// Abbreviations as each language writes them, with their own full stop.
const MONTHS_SHORT: [[&str; 12]; 4] = [
    ["jan.", "febr.", "márc.", "ápr.", "máj.", "jún.", "júl.", "aug.", "szept.", "okt.", "nov.", "dec."],
    ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sept", "Oct", "Nov", "Dec"],
    ["Jan.", "Feb.", "März", "Apr.", "Mai", "Juni", "Juli", "Aug.", "Sept.", "Okt.", "Nov.", "Dez."],
    ["janv.", "févr.", "mars", "avr.", "mai", "juin", "juil.", "août", "sept.", "oct.", "nov.", "déc."],
];

/// Monday first.
const WEEKDAYS: [[&str; 7]; 4] = [
    ["hétfő", "kedd", "szerda", "csütörtök", "péntek", "szombat", "vasárnap"],
    ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"],
    ["Montag", "Dienstag", "Mittwoch", "Donnerstag", "Freitag", "Samstag", "Sonntag"],
    ["lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi", "dimanche"],
];

const WEEKDAYS_SHORT: [[&str; 7]; 4] = [
    ["H", "K", "Sze", "Cs", "P", "Szo", "V"],
    ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"],
    ["Mo", "Di", "Mi", "Do", "Fr", "Sa", "So"],
    ["lun.", "mar.", "mer.", "jeu.", "ven.", "sam.", "dim."],
];

fn ix(l: Lang) -> usize {
    match l {
        Lang::Hu => 0,
        Lang::En => 1,
        Lang::De => 2,
        Lang::Fr => 3,
    }
}

/// `month`: 1..=12.
pub fn month(l: Lang, month: u32) -> &'static str {
    MONTHS[ix(l)][(month as usize).clamp(1, 12) - 1]
}

pub fn month_short(l: Lang, month: u32) -> &'static str {
    MONTHS_SHORT[ix(l)][(month as usize).clamp(1, 12) - 1]
}

/// `weekday`: 0 = Monday … 6 = Sunday.
pub fn weekday(l: Lang, weekday: u32) -> &'static str {
    WEEKDAYS[ix(l)][weekday as usize % 7]
}

pub fn weekday_short(l: Lang, weekday: u32) -> &'static str {
    WEEKDAYS_SHORT[ix(l)][weekday as usize % 7]
}

/// "2026. december", "December 2026", "Dezember 2026", "décembre 2026".
pub fn month_year(l: Lang, year: i32, m: u32) -> String {
    match l {
        Lang::Hu => format!("{year}. {}", month(l, m)),
        _ => format!("{} {year}", month(l, m)),
    }
}

/// "2026. december 11.", "11 December 2026", "11. Dezember 2026", "11 décembre 2026".
pub fn date_long(l: Lang, d: Date) -> String {
    match l {
        Lang::Hu => format!("{}. {} {}.", d.year, month(l, d.month), d.day),
        Lang::En => format!("{} {} {}", d.day, month(l, d.month), d.year),
        Lang::De => format!("{}. {} {}", d.day, month(l, d.month), d.year),
        Lang::Fr => format!("{} {} {}", if d.day == 1 { "1er".to_string() } else { d.day.to_string() }, month(l, d.month), d.year),
    }
}

/// The long date with the weekday: "2026. december 11., péntek", "Friday 11 December 2026",
/// "Freitag, 11. Dezember 2026", "vendredi 11 décembre 2026".
pub fn date_long_weekday(l: Lang, d: Date) -> String {
    let w = weekday(l, d.weekday());
    match l {
        Lang::Hu => format!("{}, {w}", date_long(l, d)),
        Lang::En | Lang::Fr => format!("{w} {}", date_long(l, d)),
        Lang::De => format!("{w}, {}", date_long(l, d)),
    }
}

/// "2026. 12. 11.", "11/12/2026", "11.12.2026", "11/12/2026".
pub fn date_numeric(l: Lang, d: Date) -> String {
    match l {
        Lang::Hu => format!("{}. {:02}. {:02}.", d.year, d.month, d.day),
        Lang::De => format!("{:02}.{:02}.{}", d.day, d.month, d.year),
        Lang::En | Lang::Fr => format!("{:02}/{:02}/{}", d.day, d.month, d.year),
    }
}

/// Like [`date_numeric`], without the spaces of the Hungarian form ("2026.12.11."), for lists.
pub fn date_compact(l: Lang, d: Date) -> String {
    match l {
        Lang::Hu => format!("{}.{:02}.{:02}.", d.year, d.month, d.day),
        _ => date_numeric(l, d),
    }
}

/// A date typed in the language's numeric form ("2026. 12. 11.", "2026.12.11", "11/12/2026",
/// "11.12.2026", 1- or 2-digit day and month) or as ISO "2026-12-11", which works in all.
pub fn parse_date(l: Lang, s: &str) -> Option<Date> {
    let s = s.trim();
    if let Some(d) = Date::parse_iso(s) {
        return Some(d);
    }
    let sep = match l {
        Lang::Hu | Lang::De => '.',
        Lang::En | Lang::Fr => '/',
    };
    let parts: Vec<&str> = s.trim_end_matches('.').split(sep).map(str::trim).collect();
    if parts.len() != 3 || parts.iter().any(|p| p.is_empty() || !p.chars().all(|c| c.is_ascii_digit())) {
        return None;
    }
    let (y, m, d) = match l {
        Lang::Hu => (parts[0], parts[1], parts[2]),
        _ => (parts[2], parts[1], parts[0]),
    };
    if y.len() != 4 || m.len() > 2 || d.len() > 2 {
        return None;
    }
    Date::parse_iso(&format!("{y}-{:0>2}-{:0>2}", m, d))
}

/// A span of days, shortened where the ends share a month or year:
/// "2026. dec. 7–13." / "7–13 Dec 2026" / "7.–13. Dez. 2026" / "7–13 déc. 2026".
pub fn date_range(l: Lang, a: Date, b: Date) -> String {
    let ms = |d: Date| month_short(l, d.month);
    let same_year = a.year == b.year;
    let same_month = same_year && a.month == b.month;
    match l {
        Lang::Hu if same_month => format!("{}. {} {}–{}.", a.year, ms(a), a.day, b.day),
        Lang::Hu if same_year => format!("{}. {} {}. – {} {}.", a.year, ms(a), a.day, ms(b), b.day),
        Lang::Hu => format!("{}. {} {}. – {}. {} {}.", a.year, ms(a), a.day, b.year, ms(b), b.day),
        Lang::De if same_month => format!("{}.–{}. {} {}", a.day, b.day, ms(b), b.year),
        Lang::De if same_year => format!("{}. {} – {}. {} {}", a.day, ms(a), b.day, ms(b), b.year),
        Lang::De => format!("{}. {} {} – {}. {} {}", a.day, ms(a), a.year, b.day, ms(b), b.year),
        _ if same_month => format!("{}–{} {} {}", a.day, b.day, ms(b), b.year),
        _ if same_year => format!("{} {} – {} {} {}", a.day, ms(a), b.day, ms(b), b.year),
        _ => format!("{} {} {} – {} {} {}", a.day, ms(a), a.year, b.day, ms(b), b.year),
    }
}

/// A day of the month with its weekday, for column heads: "H 7.", "Mon 7", "Mo 7.", "lun. 7".
pub fn weekday_day(l: Lang, d: Date) -> String {
    let w = weekday_short(l, d.weekday());
    match l {
        Lang::Hu | Lang::De => format!("{w} {}.", d.day),
        Lang::En | Lang::Fr => format!("{w} {}", d.day),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers() {
        assert_eq!(int(Lang::Hu, 1_234_567), "1\u{a0}234\u{a0}567");
        assert_eq!(int(Lang::En, -1234), "-1,234");
        assert_eq!(int(Lang::De, 999), "999");
        assert_eq!(int(Lang::De, 1000), "1.000");
        assert_eq!(fixed(Lang::En, 1.25, 1), "1.2");
        assert_eq!(fixed(Lang::Fr, 1.5, 1), "1,5");
    }

    #[test]
    fn dates() {
        let d = Date::new(2026, 12, 11);
        assert_eq!(date_long(Lang::Hu, d), "2026. december 11.");
        assert_eq!(date_long(Lang::En, d), "11 December 2026");
        assert_eq!(date_long(Lang::De, d), "11. Dezember 2026");
        assert_eq!(date_long(Lang::Fr, Date::new(2026, 12, 1)), "1er décembre 2026");
        assert_eq!(date_long_weekday(Lang::De, d), "Freitag, 11. Dezember 2026");
        assert_eq!(date_long_weekday(Lang::Hu, d), "2026. december 11., péntek");
        assert_eq!(date_numeric(Lang::Hu, d), "2026. 12. 11.");
        assert_eq!(date_numeric(Lang::En, Date::new(2026, 3, 5)), "05/03/2026");
        assert_eq!(date_numeric(Lang::De, d), "11.12.2026");
        assert_eq!(date_compact(Lang::Hu, d), "2026.12.11.");
        assert_eq!(month_year(Lang::Fr, 2026, 8), "août 2026");
        assert_eq!(weekday_day(Lang::En, d), "Fri 11");
        assert_eq!(weekday_day(Lang::Hu, d), "P 11.");
    }

    #[test]
    fn typed_dates() {
        let d = Some(Date::new(2026, 12, 11));
        assert_eq!(parse_date(Lang::Hu, "2026. 12. 11."), d);
        assert_eq!(parse_date(Lang::Hu, "2026.12.11"), d);
        assert_eq!(parse_date(Lang::En, "11/12/2026"), d);
        assert_eq!(parse_date(Lang::Fr, "11/12/2026"), d);
        assert_eq!(parse_date(Lang::De, "11.12.2026"), d);
        assert_eq!(parse_date(Lang::De, "2026-12-11"), d, "ISO works everywhere");
        assert_eq!(parse_date(Lang::En, "5/3/2026"), Some(Date::new(2026, 3, 5)));
        assert_eq!(parse_date(Lang::En, "2026. 12. 11."), None);
        assert_eq!(parse_date(Lang::De, "31.02.2026"), None, "no such day");
        assert_eq!(parse_date(Lang::Hu, "12.5"), None);
    }

    #[test]
    fn ranges() {
        let r = |l, a: (i32, u32, u32), b: (i32, u32, u32)| date_range(l, Date::new(a.0, a.1, a.2), Date::new(b.0, b.1, b.2));
        assert_eq!(r(Lang::Hu, (2026, 12, 7), (2026, 12, 13)), "2026. dec. 7–13.");
        assert_eq!(r(Lang::Hu, (2026, 11, 30), (2026, 12, 6)), "2026. nov. 30. – dec. 6.");
        assert_eq!(r(Lang::Hu, (2026, 12, 28), (2027, 1, 3)), "2026. dec. 28. – 2027. jan. 3.");
        assert_eq!(r(Lang::En, (2026, 12, 7), (2026, 12, 13)), "7–13 Dec 2026");
        assert_eq!(r(Lang::En, (2026, 11, 30), (2026, 12, 6)), "30 Nov – 6 Dec 2026");
        assert_eq!(r(Lang::De, (2026, 12, 7), (2026, 12, 13)), "7.–13. Dez. 2026");
        assert_eq!(r(Lang::Fr, (2026, 12, 28), (2027, 1, 3)), "28 déc. 2026 – 3 janv. 2027");
    }
}
