//! Hungarian alphabetical order: ö/ő and ü/ű are letters of their own, the
//! digraphs and trigraph (cs, dz, dzs, gy, ly, ny, sz, ty, zs) count as one
//! letter, and accents (á, é, í, ó, ő, ú, ű) only break ties.

use fluxos_egui::i18n::Lang;
use std::cmp::Ordering;

const LETTERS: [&str; 37] = [
    "a", "b", "c", "cs", "d", "dz", "dzs", "e", "f", "g", "gy", "h", "i", "j", "k", "l", "ly", "m", "n", "ny", "o", "ö", "p", "q", "r", "s", "sz", "t",
    "ty", "u", "ü", "v", "w", "x", "y", "z", "zs",
];
const MULTI: [&str; 9] = ["dzs", "cs", "dz", "gy", "ly", "ny", "sz", "ty", "zs"];

/// (primary, secondary) weights of a string.
fn weights(s: &str) -> (Vec<u32>, Vec<u32>) {
    let lower = s.to_lowercase();
    let mut prim = Vec::new();
    let mut sec = Vec::new();
    let mut rest = lower.as_str();
    while let Some(c) = rest.chars().next() {
        if let Some(m) = MULTI.iter().find(|m| rest.starts_with(**m)) {
            prim.push(1000 + LETTERS.iter().position(|l| l == m).unwrap_or(0) as u32);
            sec.push(0);
            rest = &rest[m.len()..];
            continue;
        }
        let (base, accent) = match c {
            'á' => ('a', 1),
            'é' => ('e', 1),
            'í' => ('i', 1),
            'ó' => ('o', 1),
            'ő' => ('ö', 1),
            'ú' => ('u', 1),
            'ű' => ('ü', 1),
            c => (c, 0),
        };
        let mut buf = [0u8; 4];
        let key = base.encode_utf8(&mut buf);
        let p = match LETTERS.iter().position(|l| *l == key) {
            Some(i) => 1000 + i as u32,
            None if c.is_whitespace() => 0,
            None if c.is_ascii_digit() => 100 + c as u32, // digits before letters
            None if c.is_alphabetic() => 2000 + c as u32, // other alphabets after ours
            None => 1 + (c as u32).min(98), // punctuation first
        };
        prim.push(p);
        sec.push(accent);
        rest = &rest[c.len_utf8()..];
    }
    (prim, sec)
}

/// Compares two strings in Hungarian alphabetical order.
pub fn compare(a: &str, b: &str) -> Ordering {
    let (pa, sa) = weights(a);
    let (pb, sb) = weights(b);
    pa.cmp(&pb).then_with(|| sa.cmp(&sb)).then_with(|| a.cmp(b))
}

/// Compares in the alphabetical order of an interface language: Hungarian as
/// above; English, German and French by the base letters, with accents only
/// breaking ties (é sorts with e, ä with a, ß as ss, æ/œ as ae/oe).
pub fn compare_in(lang: Lang, a: &str, b: &str) -> Ordering {
    if lang == Lang::Hu {
        return compare(a, b);
    }
    let (pa, sa) = latin_weights(a);
    let (pb, sb) = latin_weights(b);
    pa.cmp(&pb).then_with(|| sa.cmp(&sb)).then_with(|| a.cmp(b))
}

/// The base letters of an accented Latin letter, and whether it had an accent.
fn fold(c: char) -> (&'static str, u32) {
    let base = match c {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą' => "a",
        'ç' | 'ć' | 'č' => "c",
        'ď' => "d",
        'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ė' | 'ę' | 'ě' => "e",
        'ì' | 'í' | 'î' | 'ï' | 'ī' => "i",
        'ł' | 'ľ' | 'ĺ' => "l",
        'ñ' | 'ń' | 'ň' => "n",
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' | 'ő' => "o",
        'ŕ' | 'ř' => "r",
        'ś' | 'š' | 'ş' => "s",
        'ť' | 'ţ' => "t",
        'ù' | 'ú' | 'û' | 'ü' | 'ū' | 'ů' | 'ű' => "u",
        'ý' | 'ÿ' => "y",
        'ź' | 'ż' | 'ž' => "z",
        'ß' => return ("ss", 1),
        'æ' => return ("ae", 1),
        'œ' => return ("oe", 1),
        _ => return ("", 0),
    };
    (base, 1)
}

fn latin_weights(s: &str) -> (Vec<u32>, Vec<u32>) {
    let lower = s.to_lowercase();
    let mut prim = Vec::new();
    let mut sec = Vec::new();
    let mut push = |c: char, accent: u32| {
        let p = if c.is_ascii_lowercase() {
            1000 + c as u32
        } else if c.is_whitespace() {
            0
        } else if c.is_ascii_digit() {
            100 + c as u32
        } else if c.is_alphabetic() {
            2000 + c as u32
        } else {
            1 + (c as u32).min(98)
        };
        prim.push(p);
        sec.push(accent);
    };
    for c in lower.chars() {
        match fold(c) {
            ("", _) => push(c, 0),
            (base, accent) => base.chars().for_each(|b| push(b, accent)),
        }
    }
    (prim, sec)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn other_languages_fold_accents() {
        let mut v = vec!["Zoë", "Ärger", "Bär", "Abend", "élan", "Eva", "Straße", "Strasse", "zebra"];
        v.sort_by(|a, b| compare_in(Lang::De, a, b));
        assert_eq!(v, ["Abend", "Ärger", "Bär", "élan", "Eva", "Strasse", "Straße", "zebra", "Zoë"]);
        let mut h = vec!["Ödön", "Oszkár", "Zoltán"];
        h.sort_by(|a, b| compare_in(Lang::En, a, b));
        assert_eq!(h, ["Ödön", "Oszkár", "Zoltán"], "ö sorts with o outside Hungarian");
        h.sort_by(|a, b| compare_in(Lang::Hu, a, b));
        assert_eq!(h, ["Oszkár", "Ödön", "Zoltán"]);
    }

    fn sorted(words: &[&str]) -> Vec<String> {
        let mut v: Vec<String> = words.iter().map(|s| s.to_string()).collect();
        v.sort_by(|a, b| compare(a, b));
        v
    }

    #[test]
    fn hungarian_order() {
        assert_eq!(sorted(&["csak", "cukor", "cérna"]), vec!["cérna", "cukor", "csak"], "cs is a letter after c");
        assert_eq!(sorted(&["öröm", "ok", "óra", "olló", "őr"]), vec!["ok", "olló", "óra", "őr", "öröm"], "ö/ő after o; accents only break ties");
        assert_eq!(sorted(&["Szabó", "Sárközi", "Sas"]), vec!["Sárközi", "Sas", "Szabó"]);
        assert_eq!(sorted(&["zsák", "zúzmara"]), vec!["zúzmara", "zsák"]);
        assert_eq!(sorted(&["Kis Anna", "Kisbalázs"]), vec!["Kis Anna", "Kisbalázs"], "a space comes first");
        assert_eq!(sorted(&["2. kötet", "10. kötet", "alma"])[2], "alma", "digits before letters");
        assert_eq!(compare("Alma", "alma"), Ordering::Less, "only case differs: stable, deterministic");
        assert_eq!(compare("ló", "lo"), Ordering::Greater, "accent breaks the tie");
    }
}
