//! Hungarian alphabetical order: ö/ő and ü/ű are letters of their own, the
//! digraphs and trigraph (cs, dz, dzs, gy, ly, ny, sz, ty, zs) count as one
//! letter, and accents (á, é, í, ó, ő, ú, ű) only break ties.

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

#[cfg(test)]
mod tests {
    use super::*;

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
