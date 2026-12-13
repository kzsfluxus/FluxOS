//! The search index: the text of every document in files/, kept in the app's data
//! folder (`data/search/index.dat`) so that only changed files are read again.
//!
//! Matching ignores case and accents unless asked to be exact ("almafa" finds
//! "Álmafa"). [`normalize`] maps every character to exactly one character, so a
//! position in the normalized text is the same character position in the original.

/// One indexed file.
#[derive(Debug, Clone, PartialEq)]
pub struct Doc {
    /// Path under files/ (or "@downloads/…").
    pub path: String,
    pub size: u64,
    pub modified_ms: f64,
    /// Its text ("" for kinds without text, e.g. pictures and PDFs).
    pub text: String,
    /// `normalize(text)` and `normalize(name)`, kept in memory only.
    norm_text: String,
    norm_name: String,
}

impl Doc {
    pub fn new(path: &str, size: u64, modified_ms: f64, text: String) -> Self {
        let norm_text = normalize(&text);
        let norm_name = normalize(name_of(path));
        Doc { path: path.to_string(), size, modified_ms, text, norm_text, norm_name }
    }

    pub fn name(&self) -> &str {
        name_of(&self.path)
    }

    pub fn folder(&self) -> &str {
        self.path.rsplit_once('/').map(|(f, _)| f).unwrap_or("")
    }
}

pub fn name_of(path: &str) -> &str {
    path.rsplit_once('/').map(|(_, n)| n).unwrap_or(path)
}

/// Lower case without accents, one character for one character.
pub fn normalize(s: &str) -> String {
    s.chars().map(fold).collect()
}

fn fold(c: char) -> char {
    let c = c.to_lowercase().next().unwrap_or(c);
    match c {
        'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' | 'ā' | 'ă' | 'ą' | 'æ' => 'a',
        'é' | 'è' | 'ê' | 'ë' | 'ē' | 'ę' | 'ě' => 'e',
        'í' | 'ì' | 'î' | 'ï' | 'ī' => 'i',
        'ó' | 'ò' | 'ô' | 'ö' | 'ő' | 'õ' | 'ø' | 'ō' | 'œ' => 'o',
        'ú' | 'ù' | 'û' | 'ü' | 'ű' | 'ū' | 'ů' => 'u',
        'ý' | 'ÿ' => 'y',
        'ç' | 'č' | 'ć' => 'c',
        'ñ' | 'ň' | 'ń' => 'n',
        'ß' | 'š' | 'ś' | 'ș' | 'ş' => 's',
        'ž' | 'ź' | 'ż' => 'z',
        'ř' => 'r',
        'ľ' | 'ĺ' | 'ł' => 'l',
        'ť' | 'ț' | 'ţ' => 't',
        'ď' => 'd',
        '\u{2019}' | '\u{2018}' => '\'',
        c => c,
    }
}

/// One search result.
#[derive(Debug, Clone, PartialEq)]
pub struct Hit {
    pub path: String,
    /// A search word is in the file's name.
    pub in_name: bool,
    /// How many times the words occur in the text.
    pub count: usize,
    /// A piece of the text around the first match ("" if only the name matched).
    pub snippet: String,
    /// Byte ranges of the matches in `snippet`.
    pub marks: Vec<(usize, usize)>,
    pub modified_ms: f64,
}

/// At most this many results are listed.
pub const MAX_HITS: usize = 200;
const BEFORE: usize = 50;
const AFTER: usize = 110;

#[derive(Default)]
pub struct Index {
    pub docs: Vec<Doc>,
}

impl Index {
    /// Reads the saved index; anything unreadable starts it over.
    pub fn load(bytes: &[u8]) -> Index {
        let mut docs = Vec::new();
        let mut rest = bytes;
        let Some(head) = rest.strip_prefix(b"FLUXOS-SEARCH 1\n") else { return Index::default() };
        rest = head;
        while !rest.is_empty() {
            let Some(nl) = rest.iter().position(|&b| b == b'\n') else { break };
            let line = String::from_utf8_lossy(&rest[..nl]).into_owned();
            let f: Vec<&str> = line.split('\t').collect();
            let (Some(len), Some(size), Some(modified)) = (f.get(3).and_then(|x| x.parse::<usize>().ok()), f.get(1).and_then(|x| x.parse().ok()), f.get(2).and_then(|x| x.parse().ok())) else { break };
            let start = nl + 1;
            if rest.len() < start + len + 1 {
                break;
            }
            let text = String::from_utf8_lossy(&rest[start..start + len]).into_owned();
            docs.push(Doc::new(f[0], size, modified, text));
            rest = &rest[start + len + 1..];
        }
        Index { docs }
    }

    pub fn save(&self) -> Vec<u8> {
        let mut out = b"FLUXOS-SEARCH 1\n".to_vec();
        for d in &self.docs {
            out.extend_from_slice(format!("{}\t{}\t{}\t{}\n", d.path, d.size, d.modified_ms, d.text.len()).as_bytes());
            out.extend_from_slice(d.text.as_bytes());
            out.push(b'\n');
        }
        out
    }

    pub fn get(&self, path: &str) -> Option<&Doc> {
        self.docs.iter().find(|d| d.path == path)
    }

    pub fn put(&mut self, doc: Doc) {
        match self.docs.iter_mut().find(|d| d.path == doc.path) {
            Some(d) => *d = doc,
            None => self.docs.push(doc),
        }
    }

    /// Keeps only the documents whose path passes `keep`.
    pub fn retain(&mut self, keep: impl Fn(&str) -> bool) {
        self.docs.retain(|d| keep(&d.path));
    }

    /// Documents where every word occurs in the name or the text, best first:
    /// name matches, then more matches, then newer files.
    pub fn search(&self, query: &str, exact: bool) -> Vec<Hit> {
        let words: Vec<String> = query.split_whitespace().map(|w| if exact { w.to_string() } else { normalize(w) }).collect();
        if words.is_empty() {
            return Vec::new();
        }
        let mut hits = Vec::new();
        for d in &self.docs {
            let (name, text): (&str, &str) = if exact { (d.name(), &d.text) } else { (&d.norm_name, &d.norm_text) };
            if !words.iter().all(|w| name.contains(w.as_str()) || text.contains(w.as_str())) {
                continue;
            }
            let count = words.iter().map(|w| text.matches(w.as_str()).count()).sum::<usize>();
            let first = words.iter().filter_map(|w| text.find(w.as_str())).min();
            let (snippet, marks) = match first {
                Some(at) => snippet_at(&d.text, text, at, &words),
                None => (String::new(), Vec::new()),
            };
            hits.push(Hit { path: d.path.clone(), in_name: words.iter().any(|w| name.contains(w.as_str())), count, snippet, marks, modified_ms: d.modified_ms });
        }
        hits.sort_by(|a, b| b.in_name.cmp(&a.in_name).then(b.count.cmp(&a.count)).then(b.modified_ms.total_cmp(&a.modified_ms)));
        hits.truncate(MAX_HITS);
        hits
    }
}

/// A piece of `original` around byte `at` of `searched` (the same text, maybe
/// normalized: same characters, maybe other byte lengths), with the matches marked.
fn snippet_at(original: &str, searched: &str, at: usize, words: &[String]) -> (String, Vec<(usize, usize)>) {
    let at_char = searched[..at].chars().count();
    let total = searched.chars().count();
    let from = at_char.saturating_sub(BEFORE);
    let to = (at_char + AFTER).min(total);
    let piece: String = original.chars().skip(from).take(to - from).map(|c| if c == '\n' || c == '\t' || c == '\r' { ' ' } else { c }).collect();
    let piece_searched: String = searched.chars().skip(from).take(to - from).map(|c| if c == '\n' || c == '\t' || c == '\r' { ' ' } else { c }).collect();
    // Character positions of the matches in the searched piece, as byte ranges of the original piece.
    let byte_of: Vec<usize> = piece.char_indices().map(|(i, _)| i).chain(std::iter::once(piece.len())).collect();
    let mut marks = Vec::new();
    for w in words {
        let wl = w.chars().count();
        let mut start = 0;
        while let Some(i) = piece_searched[start..].find(w.as_str()) {
            let b = start + i;
            let c = piece_searched[..b].chars().count();
            marks.push((byte_of[c], byte_of[(c + wl).min(byte_of.len() - 1)]));
            start = b + w.len().max(1);
        }
    }
    marks.sort_unstable();
    let mut out = piece.trim_end().to_string();
    let mut marks: Vec<(usize, usize)> = marks.into_iter().filter(|&(a, _)| a < out.len()).map(|(a, b)| (a, b.min(out.len()))).collect();
    if from > 0 {
        out.insert(0, '…');
        let shift = '…'.len_utf8();
        marks.iter_mut().for_each(|m| *m = (m.0 + shift, m.1 + shift));
    }
    if to < total {
        out.push('…');
    }
    (out, marks)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn idx() -> Index {
        let mut i = Index::default();
        i.put(Doc::new("Munka/levél Annának.txt", 87, 2.0, "Kedves Anna!\n\nKöszönöm a könyveket, jövő héten viszem vissza őket.".into()));
        i.put(Doc::new("Munka/költségvetés.ods", 17_000, 3.0, "Megjegyzés\nkönyvtári beszerzés\n12500,5\n".into()));
        i.put(Doc::new("Képek/Naplemente.png", 500_000, 1.0, String::new()));
        i
    }

    #[test]
    fn normalizing_keeps_character_positions() {
        assert_eq!(normalize("ÁRVÍZTŰRŐ Tükörfúrógép straße Œuvre"), "arvizturo tukorfurogep strase ouvre");
        let s = "Ő kettő ÉS";
        assert_eq!(normalize(s).chars().count(), s.chars().count());
    }

    #[test]
    fn finds_words_in_names_and_text_without_accents() {
        let i = idx();
        let h = i.search("konyv", false);
        // Same count in both: the newer file first.
        assert_eq!(h.iter().map(|x| x.path.as_str()).collect::<Vec<_>>(), vec!["Munka/költségvetés.ods", "Munka/levél Annának.txt"]);
        let first = &h[1];
        let marked = &first.snippet[first.marks[0].0..first.marks[0].1];
        assert_eq!(marked, "könyv", "{first:?}");
        // Name matches first; all words must match; exact mode cares for accents.
        assert_eq!(i.search("naplemente", false)[0].path, "Képek/Naplemente.png");
        assert!(i.search("naplemente", false)[0].snippet.is_empty());
        assert_eq!(i.search("anna köszönöm", false).len(), 1);
        assert!(i.search("anna kalap", false).is_empty());
        assert!(i.search("konyv", true).is_empty());
        assert_eq!(i.search("könyv", true).len(), 2);
        assert!(i.search("   ", false).is_empty());
    }

    #[test]
    fn long_text_gets_a_snippet_with_ellipses() {
        let mut i = Index::default();
        let text = format!("{}A keresett szó itt van.{}", "előtte ".repeat(40), " utána".repeat(40));
        i.put(Doc::new("x.txt", 1, 1.0, text));
        let h = &i.search("keresett", false)[0];
        assert!(h.snippet.starts_with('…') && h.snippet.ends_with('…'), "{}", h.snippet);
        assert_eq!(&h.snippet[h.marks[0].0..h.marks[0].1], "keresett");
    }

    #[test]
    fn saves_and_loads() {
        let i = idx();
        let back = Index::load(&i.save());
        assert_eq!(back.docs, i.docs);
        assert!(Index::load(b"valami mas").docs.is_empty());
        let mut cut = i.save();
        cut.truncate(cut.len() - 10);
        assert_eq!(Index::load(&cut).docs.len(), 2, "a cut file keeps what is whole");
    }
}
