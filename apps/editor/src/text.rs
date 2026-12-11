//! Text helpers: decoding (UTF-8 or Windows-1250), search/replace, line/column.

/// Windows-1250 (Central European) bytes 0x80..=0xFF. `\u{fffd}` = unassigned.
const CP1250_HIGH: [char; 128] = [
    '€', '\u{fffd}', '‚', '\u{fffd}', '„', '…', '†', '‡', '\u{fffd}', '‰', 'Š', '‹', 'Ś', 'Ť', 'Ž', 'Ź',
    '\u{fffd}', '‘', '’', '“', '”', '•', '–', '—', '\u{fffd}', '™', 'š', '›', 'ś', 'ť', 'ž', 'ź',
    '\u{a0}', 'ˇ', '˘', 'Ł', '¤', 'Ą', '¦', '§', '¨', '©', 'Ş', '«', '¬', '\u{ad}', '®', 'Ż',
    '°', '±', '˛', 'ł', '´', 'µ', '¶', '·', '¸', 'ą', 'ş', '»', 'Ľ', '˝', 'ľ', 'ż',
    'Ŕ', 'Á', 'Â', 'Ă', 'Ä', 'Ĺ', 'Ć', 'Ç', 'Č', 'É', 'Ę', 'Ë', 'Ě', 'Í', 'Î', 'Ď',
    'Đ', 'Ń', 'Ň', 'Ó', 'Ô', 'Ő', 'Ö', '×', 'Ř', 'Ů', 'Ú', 'Ű', 'Ü', 'Ý', 'Ţ', 'ß',
    'ŕ', 'á', 'â', 'ă', 'ä', 'ĺ', 'ć', 'ç', 'č', 'é', 'ę', 'ë', 'ě', 'í', 'î', 'ď',
    'đ', 'ń', 'ň', 'ó', 'ô', 'ő', 'ö', '÷', 'ř', 'ů', 'ú', 'ű', 'ü', 'ý', 'ţ', '˙',
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Encoding {
    Utf8,
    /// Decoded from Windows-1250; it will be saved as UTF-8.
    Windows1250,
}

/// UTF-8 (BOM stripped) if valid, otherwise Windows-1250 — the usual encoding
/// of older Hungarian .txt files. CRLF becomes LF.
pub fn decode(bytes: &[u8]) -> (String, Encoding) {
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    let (s, enc) = match std::str::from_utf8(bytes) {
        Ok(s) => (s.to_string(), Encoding::Utf8),
        Err(_) => (bytes.iter().map(|&b| if b < 0x80 { b as char } else { CP1250_HIGH[(b - 0x80) as usize] }).collect(), Encoding::Windows1250),
    };
    (s.replace("\r\n", "\n"), enc)
}

fn lower(c: char) -> char {
    c.to_lowercase().next().unwrap_or(c)
}

fn eq(a: char, b: char, case_sensitive: bool) -> bool {
    if case_sensitive {
        a == b
    } else {
        lower(a) == lower(b)
    }
}

/// Next match of `query` starting at char index `from`, wrapping around.
/// Returns the match as a char range.
pub fn find_next(text: &str, query: &str, from: usize, case_sensitive: bool) -> Option<(usize, usize)> {
    let t: Vec<char> = text.chars().collect();
    let q: Vec<char> = query.chars().collect();
    if q.is_empty() || q.len() > t.len() {
        return None;
    }
    let last = t.len() - q.len();
    let matches_at = |i: usize| (0..q.len()).all(|k| eq(t[i + k], q[k], case_sensitive));
    let start = from.min(t.len());
    (start..=last).chain(0..start.min(last + 1)).find(|&i| matches_at(i)).map(|i| (i, i + q.len()))
}

/// Replaces every match; returns the new text and the number of replacements.
pub fn replace_all(text: &str, query: &str, with: &str, case_sensitive: bool) -> (String, usize) {
    let t: Vec<char> = text.chars().collect();
    let q: Vec<char> = query.chars().collect();
    if q.is_empty() {
        return (text.to_string(), 0);
    }
    let mut out = String::with_capacity(text.len());
    let (mut i, mut n) = (0, 0);
    while i < t.len() {
        if i + q.len() <= t.len() && (0..q.len()).all(|k| eq(t[i + k], q[k], case_sensitive)) {
            out.push_str(with);
            i += q.len();
            n += 1;
        } else {
            out.push(t[i]);
            i += 1;
        }
    }
    (out, n)
}

/// Replaces the char range `start..end` of `text`.
pub fn replace_range(text: &str, start: usize, end: usize, with: &str) -> String {
    let mut out: String = text.chars().take(start).collect();
    out.push_str(with);
    out.extend(text.chars().skip(end));
    out
}

/// 1-based line and column of a char index.
pub fn line_col(text: &str, index: usize) -> (usize, usize) {
    let mut line = 1;
    let mut col = 1;
    for c in text.chars().take(index) {
        if c == '\n' {
            line += 1;
            col = 1;
        } else {
            col += 1;
        }
    }
    (line, col)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_utf8_and_cp1250() {
        assert_eq!(decode("árvíztűrő".as_bytes()), ("árvíztűrő".to_string(), Encoding::Utf8));
        assert_eq!(decode(b"\xEF\xBB\xBFszia\r\nhell\xC3\xB3").0, "szia\nhelló");
        // "Árvíztűrő tükörfúrógép" in Windows-1250
        let cp = b"\xC1rv\xEDzt\xFBr\xF5 t\xFCk\xF6rf\xFAr\xF3g\xE9p \xD5\xDB";
        assert_eq!(decode(cp), ("Árvíztűrő tükörfúrógép ŐŰ".to_string(), Encoding::Windows1250));
    }

    #[test]
    fn find_wraps_and_ignores_case() {
        let t = "Alma, körte, ALMA, szilva";
        assert_eq!(find_next(t, "alma", 0, false), Some((0, 4)));
        assert_eq!(find_next(t, "alma", 1, false), Some((13, 17)));
        assert_eq!(find_next(t, "alma", 14, false), Some((0, 4)), "wraps around");
        assert_eq!(find_next(t, "alma", 0, true), None, "case-sensitive: no lower-case match");
        assert_eq!(find_next(t, "ALMA", 0, true), Some((13, 17)));
        assert_eq!(find_next(t, "körte", 0, false), Some((6, 11)), "char (not byte) indices");
        assert_eq!(find_next(t, "", 0, false), None);
    }

    #[test]
    fn replace() {
        assert_eq!(replace_all("őz, Őz, öz", "őz", "nyúl", false), ("nyúl, nyúl, öz".into(), 2));
        assert_eq!(replace_all("aaa", "aa", "b", true), ("ba".into(), 1));
        assert_eq!(replace_range("árvíz", 1, 3, "XX"), "áXXíz");
    }

    #[test]
    fn line_and_column() {
        assert_eq!(line_col("ab\ncő\nx", 0), (1, 1));
        assert_eq!(line_col("ab\ncő\nx", 5), (2, 3));
        assert_eq!(line_col("ab\ncő\nx", 6), (3, 1));
    }
}
