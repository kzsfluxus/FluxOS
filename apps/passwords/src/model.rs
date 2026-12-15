//! The password entries: storage format, search, folders, CSV import and
//! export, the generator and the strength estimate. No I/O here.

/// Entries are kept in the app's own vault data under this name.
pub const STORE: &str = "jelszavak.tsv";
const HEADER: &str = "FLUXOS-PASSWORDS 1";

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Entry {
    pub id: u32,
    pub title: String,
    pub username: String,
    pub password: String,
    pub url: String,
    pub notes: String,
    pub folder: String,
    pub created_ms: f64,
    pub modified_ms: f64,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Store {
    pub entries: Vec<Entry>,
    next_id: u32,
}

fn esc(s: &str) -> String {
    s.replace('\\', "\\\\").replace('\t', "\\t").replace('\n', "\\n").replace('\r', "")
}

fn unesc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c == '\\' {
            match it.next() {
                Some('t') => out.push('\t'),
                Some('n') => out.push('\n'),
                Some(o) => out.push(o),
                None => {}
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// Lower case without accents (for searching and sorting).
pub fn fold(s: &str) -> String {
    s.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'á' => 'a',
            'é' => 'e',
            'í' => 'i',
            'ó' | 'ö' | 'ő' => 'o',
            'ú' | 'ü' | 'ű' => 'u',
            'ä' => 'a',
            'à' | 'â' => 'a',
            'è' | 'ê' | 'ë' => 'e',
            'ç' => 'c',
            c => c,
        })
        .collect()
}

/// The host part of a web address ("https://www.pelda.hu/belepes" → "pelda.hu").
pub fn host_of(url: &str) -> String {
    let rest = url.split_once("://").map(|(_, r)| r).unwrap_or(url);
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = host.rsplit('@').next().unwrap_or(host);
    let host = host.split(':').next().unwrap_or(host);
    host.trim_start_matches("www.").to_lowercase()
}

impl Store {
    pub fn parse(s: &str) -> Store {
        let mut lines = s.lines();
        if lines.next() != Some(HEADER) {
            return Store::default();
        }
        let entries: Vec<Entry> = lines
            .filter_map(|l| {
                let f: Vec<&str> = l.split('\t').collect();
                (f.len() == 9).then(|| Entry {
                    id: f[0].parse().unwrap_or(0),
                    title: unesc(f[1]),
                    username: unesc(f[2]),
                    password: unesc(f[3]),
                    url: unesc(f[4]),
                    notes: unesc(f[5]),
                    folder: unesc(f[6]),
                    created_ms: f[7].parse().unwrap_or(0.0),
                    modified_ms: f[8].parse().unwrap_or(0.0),
                })
            })
            .collect();
        let next_id = entries.iter().map(|e| e.id).max().unwrap_or(0) + 1;
        Store { entries, next_id }
    }

    pub fn serialize(&self) -> String {
        let mut s = format!("{HEADER}\n");
        for e in &self.entries {
            s += &format!(
                "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
                e.id,
                esc(&e.title),
                esc(&e.username),
                esc(&e.password),
                esc(&e.url),
                esc(&e.notes),
                esc(&e.folder),
                e.created_ms,
                e.modified_ms
            );
        }
        s
    }

    pub fn add(&mut self, mut e: Entry, now_ms: f64) -> u32 {
        self.next_id = self.next_id.max(1);
        e.id = self.next_id;
        self.next_id += 1;
        e.created_ms = now_ms;
        e.modified_ms = now_ms;
        self.entries.push(e);
        self.next_id - 1
    }

    pub fn get(&self, id: u32) -> Option<&Entry> {
        self.entries.iter().find(|e| e.id == id)
    }

    pub fn get_mut(&mut self, id: u32) -> Option<&mut Entry> {
        self.entries.iter_mut().find(|e| e.id == id)
    }

    pub fn remove(&mut self, id: u32) {
        self.entries.retain(|e| e.id != id);
    }

    /// Folder names in use, sorted.
    pub fn folders(&self) -> Vec<String> {
        let mut f: Vec<String> = self.entries.iter().map(|e| e.folder.clone()).filter(|f| !f.is_empty()).collect();
        f.sort_by_key(|x| fold(x));
        f.dedup();
        f
    }

    /// Entries in a folder (`None`: all) matching every word of the search, by title.
    pub fn view(&self, folder: Option<&str>, search: &str) -> Vec<&Entry> {
        let words: Vec<String> = fold(search).split_whitespace().map(str::to_string).collect();
        let mut v: Vec<&Entry> = self
            .entries
            .iter()
            .filter(|e| folder.is_none_or(|f| e.folder == f))
            .filter(|e| {
                let hay = fold(&format!("{} {} {} {}", e.title, e.username, host_of(&e.url), e.folder));
                words.iter().all(|w| hay.contains(w.as_str()))
            })
            .collect();
        v.sort_by(|a, b| fold(&a.title).cmp(&fold(&b.title)).then(a.id.cmp(&b.id)));
        v
    }

    /// Adds entries from a CSV export (Chrome, Edge, Firefox, Bitwarden, KeePass,
    /// KeePassXC, 1Password…). Returns (added, already there), or `None` if the
    /// columns are not recognised.
    pub fn import_csv(&mut self, text: &str, now_ms: f64) -> Option<(usize, usize)> {
        let rows = parse_csv(text.trim_start_matches('\u{feff}'));
        let (head, body) = rows.split_first()?;
        let col = |names: &[&str]| head.iter().position(|h| names.contains(&h.trim().to_lowercase().as_str()));
        let password = col(&["password", "login_password", "jelszó"])?;
        let title = col(&["name", "title", "cím", "megnevezés"]);
        let user = col(&["username", "login_username", "user name", "login", "felhasználónév", "email"]);
        let url = col(&["url", "login_uri", "website", "web site", "uri", "webcím"]);
        let notes = col(&["note", "notes", "extra", "comments", "megjegyzés"]);
        let folder = col(&["folder", "group", "grouping", "mappa"]);
        let (mut added, mut dup) = (0, 0);
        for r in body {
            let get = |i: Option<usize>| i.and_then(|i| r.get(i)).map(|s| s.trim().to_string()).unwrap_or_default();
            let mut e = Entry { title: get(title), username: get(user), password: r.get(password).cloned().unwrap_or_default(), url: get(url), notes: get(notes), folder: get(folder), ..Entry::default() };
            if e.password.is_empty() && e.username.is_empty() && e.title.is_empty() {
                continue;
            }
            if e.title.is_empty() {
                e.title = host_of(&e.url);
            }
            // KeePass group paths ("Root/Web") keep their last part.
            if let Some(last) = e.folder.rsplit('/').next() {
                e.folder = if last.eq_ignore_ascii_case("root") { String::new() } else { last.to_string() };
            }
            if self.entries.iter().any(|x| x.title == e.title && x.username == e.username && x.password == e.password) {
                dup += 1;
                continue;
            }
            self.add(e, now_ms);
            added += 1;
        }
        Some((added, dup))
    }

    /// Everything as CSV (Chrome's columns plus the folder), for moving elsewhere.
    pub fn export_csv(&self) -> String {
        let q = |s: &str| {
            if s.contains([',', '"', '\n', '\r']) {
                format!("\"{}\"", s.replace('"', "\"\""))
            } else {
                s.to_string()
            }
        };
        let mut out = String::from("name,url,username,password,note,folder\r\n");
        for e in &self.entries {
            out += &format!("{},{},{},{},{},{}\r\n", q(&e.title), q(&e.url), q(&e.username), q(&e.password), q(&e.notes), q(&e.folder));
        }
        out
    }
}

/// RFC 4180 CSV (quotes, doubled quotes, line breaks inside quotes); `;` is
/// accepted as the separator when the first line has more of them than commas.
pub fn parse_csv(text: &str) -> Vec<Vec<String>> {
    let first = text.lines().next().unwrap_or("");
    let sep = if first.matches(';').count() > first.matches(',').count() { ';' } else { ',' };
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if quoted {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    field.push('"');
                    chars.next();
                } else {
                    quoted = false;
                }
            } else {
                field.push(c);
            }
        } else {
            match c {
                '"' if field.is_empty() => quoted = true,
                c if c == sep => row.push(std::mem::take(&mut field)),
                '\r' => {}
                '\n' => {
                    row.push(std::mem::take(&mut field));
                    if row.iter().any(|f| !f.is_empty()) {
                        rows.push(std::mem::take(&mut row));
                    } else {
                        row.clear();
                    }
                }
                c => field.push(c),
            }
        }
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    rows
}

// --- the generator ----------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GenOptions {
    pub length: usize,
    pub lower: bool,
    pub upper: bool,
    pub digits: bool,
    pub symbols: bool,
    /// Leaves out characters that are easy to mix up (O 0, l 1 I, …).
    pub no_lookalikes: bool,
}

impl Default for GenOptions {
    fn default() -> Self {
        GenOptions { length: 20, lower: true, upper: true, digits: true, symbols: true, no_lookalikes: true }
    }
}

const LOOKALIKES: &str = "O0oIl1|`'\"";

fn classes(o: &GenOptions) -> Vec<Vec<char>> {
    let mut v: Vec<Vec<char>> = Vec::new();
    let mut add = |on: bool, set: &str| {
        if on {
            v.push(set.chars().filter(|c| !o.no_lookalikes || !LOOKALIKES.contains(*c)).collect());
        }
    };
    add(o.lower, "abcdefghijklmnopqrstuvwxyz");
    add(o.upper, "ABCDEFGHIJKLMNOPQRSTUVWXYZ");
    add(o.digits, "0123456789");
    add(o.symbols, "!#$%&()*+,-./:;<=>?@[]^_{}~");
    v
}

/// A password with at least one character of every chosen kind, from `random`
/// (cryptographically secure bytes). Unbiased: values outside a whole multiple are rejected.
pub fn generate(o: &GenOptions, random: &mut dyn FnMut(&mut [u8])) -> String {
    let sets = classes(o);
    if sets.is_empty() {
        return String::new();
    }
    let all: Vec<char> = sets.concat();
    let length = o.length.clamp(sets.len(), 128);
    let mut pick = |n: usize| -> usize {
        let limit = (65536 / n) * n;
        loop {
            let mut b = [0u8; 2];
            random(&mut b);
            let v = u16::from_le_bytes(b) as usize;
            if v < limit {
                return v % n;
            }
        }
    };
    loop {
        let pw: Vec<char> = (0..length).map(|_| all[pick(all.len())]).collect();
        if sets.iter().all(|s| pw.iter().any(|c| s.contains(c))) {
            return pw.into_iter().collect();
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Strength {
    VeryWeak,
    Weak,
    Fair,
    Strong,
    VeryStrong,
}

/// A rough estimate in bits: the character pool used, times the length, with
/// penalties for repeats, runs and common words (the usual mistakes).
pub fn entropy_bits(pw: &str) -> f64 {
    let chars: Vec<char> = pw.chars().collect();
    if chars.is_empty() {
        return 0.0;
    }
    let mut pool = 0.0;
    if chars.iter().any(|c| c.is_ascii_lowercase()) {
        pool += 26.0;
    }
    if chars.iter().any(|c| c.is_ascii_uppercase()) {
        pool += 26.0;
    }
    if chars.iter().any(|c| c.is_ascii_digit()) {
        pool += 10.0;
    }
    if chars.iter().any(|c| c.is_ascii_punctuation() || *c == ' ') {
        pool += 32.0;
    }
    if chars.iter().any(|c| !c.is_ascii()) {
        pool += 40.0;
    }
    // Repeats and runs ("aaaa", "1234", "abcd") add little.
    let mut effective = 1.0;
    for w in chars.windows(2) {
        let d = w[1] as i64 - w[0] as i64;
        effective += if d == 0 || d.abs() == 1 { 0.25 } else { 1.0 };
    }
    let lower = pw.to_lowercase();
    const COMMON: [&str; 16] = ["password", "jelszo", "jelszó", "qwert", "asdf", "12345", "admin", "welcome", "letmein", "iloveyou", "monkey", "dragon", "szia", "alma", "titok", "abc"];
    if COMMON.iter().any(|w| lower.contains(w)) {
        effective *= 0.5;
    }
    effective * f64::log2(pool)
}

pub fn strength(pw: &str) -> Strength {
    match entropy_bits(pw) {
        b if b < 28.0 => Strength::VeryWeak,
        b if b < 40.0 => Strength::Weak,
        b if b < 60.0 => Strength::Fair,
        b if b < 90.0 => Strength::Strong,
        _ => Strength::VeryStrong,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(t: &str, u: &str, p: &str, url: &str, f: &str) -> Entry {
        Entry { title: t.into(), username: u.into(), password: p.into(), url: url.into(), folder: f.into(), ..Entry::default() }
    }

    #[test]
    fn storage_round_trip_with_awkward_text() {
        let mut s = Store::default();
        let id = s.add(entry("Bank\tnet", "zsolt", "pa\\ss\nword", "https://bank.hu", "Pénz"), 5.0);
        s.get_mut(id).unwrap().notes = "több\nsoros".into();
        let back = Store::parse(&s.serialize());
        assert_eq!(back.entries, s.entries);
        let mut back = back;
        assert_eq!(back.add(Entry::default(), 6.0), id + 1, "ids go on after the largest");
        assert_eq!(Store::parse("valami más").entries.len(), 0);
    }

    #[test]
    fn search_folders_and_hosts() {
        let mut s = Store::default();
        s.add(entry("Könyvtár (Koha)", "zsolt", "x", "https://koha.pelda.hu/cgi-bin", "Munka"), 0.0);
        s.add(entry("Posta", "zsolt@pelda.hu", "y", "https://www.mail.pelda.hu", ""), 0.0);
        s.add(entry("Ügyfélkapu", "z", "y", "", "Hivatal"), 0.0);
        assert_eq!(s.folders(), vec!["Hivatal", "Munka"]);
        assert_eq!(s.view(None, "konyvtar").len(), 1);
        assert_eq!(s.view(None, "mail.pelda").len(), 1, "the web address counts");
        assert_eq!(s.view(Some("Hivatal"), "").iter().map(|e| e.title.as_str()).collect::<Vec<_>>(), vec!["Ügyfélkapu"]);
        assert_eq!(host_of("https://user@www.Pelda.hu:8080/a?b"), "pelda.hu");
    }

    #[test]
    fn imports_the_common_exports() {
        let mut s = Store::default();
        let chrome = "name,url,username,password,note\r\npelda.hu,https://pelda.hu/,anna,\"jel,szó\"\"1\",\r\n,https://x.hu,béla,pw2,\"két\nsor\"\r\n";
        assert_eq!(s.import_csv(chrome, 1.0), Some((2, 0)));
        assert_eq!(s.entries[0].password, "jel,szó\"1");
        assert_eq!((s.entries[1].title.as_str(), s.entries[1].notes.as_str()), ("x.hu", "két\nsor"), "title from the address");
        assert_eq!(s.import_csv(chrome, 2.0), Some((0, 2)), "nothing twice");
        let bitwarden = "folder,favorite,type,name,notes,fields,reprompt,login_uri,login_username,login_password,login_totp\nMunka,,login,Koha,,,0,https://koha.hu,zsolt,k0ha!,\n";
        assert_eq!(s.import_csv(bitwarden, 3.0), Some((1, 0)));
        assert_eq!(s.entries[2].folder, "Munka");
        let keepass = "\"Group\",\"Title\",\"Username\",\"Password\",\"URL\",\"Notes\"\n\"Root/Bank\",\"OTP\",\"z\",\"p\",\"\",\"\"\n";
        assert_eq!(s.import_csv(keepass, 4.0), Some((1, 0)));
        assert_eq!(s.entries[3].folder, "Bank");
        let firefox = "\"url\",\"username\",\"password\",\"httpRealm\",\"formActionOrigin\",\"guid\",\"timeCreated\",\"timeLastUsed\",\"timePasswordChanged\"\n\"https://ff.hu\",\"u\",\"p\",,\"\",\"{x}\",\"1\",\"1\",\"1\"\n";
        assert_eq!(s.import_csv(firefox, 5.0), Some((1, 0)));
        assert_eq!(s.import_csv("a;b\n1;2\n", 6.0), None, "no password column");
        // Export and back in: the same entries.
        let mut t = Store::default();
        assert_eq!(t.import_csv(&s.export_csv(), 7.0), Some((5, 0)));
        let key = |e: &Entry| (e.title.clone(), e.username.clone(), e.password.clone(), e.url.clone(), e.notes.clone(), e.folder.clone());
        assert_eq!(t.entries.iter().map(key).collect::<Vec<_>>(), s.entries.iter().map(key).collect::<Vec<_>>());
    }

    #[test]
    fn generator_uses_every_kind_and_respects_options() {
        let mut seed = 0x1234_5678u32;
        let mut rng = |b: &mut [u8]| {
            for x in b.iter_mut() {
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                *x = seed as u8;
            }
        };
        for _ in 0..50 {
            let pw = generate(&GenOptions::default(), &mut rng);
            assert_eq!(pw.chars().count(), 20);
            assert!(pw.chars().any(|c| c.is_ascii_lowercase()) && pw.chars().any(|c| c.is_ascii_uppercase()));
            assert!(pw.chars().any(|c| c.is_ascii_digit()) && pw.chars().any(|c| c.is_ascii_punctuation()));
            assert!(!pw.chars().any(|c| LOOKALIKES.contains(c)));
        }
        let digits = generate(&GenOptions { length: 6, lower: false, upper: false, symbols: false, ..GenOptions::default() }, &mut rng);
        assert!(digits.len() == 6 && digits.chars().all(|c| c.is_ascii_digit()));
        assert_eq!(generate(&GenOptions { lower: false, upper: false, digits: false, symbols: false, ..GenOptions::default() }, &mut rng), "");
    }

    #[test]
    fn strength_estimates() {
        assert_eq!(strength("123456"), Strength::VeryWeak);
        assert_eq!(strength("jelszo2024"), Strength::VeryWeak);
        assert!(strength("Tavaszi7Eső") >= Strength::Fair);
        assert_eq!(strength("q8#Vr2!kLp9$Zm4@Xw7&"), Strength::VeryStrong);
        assert!(strength("aaaaaaaaaaaaaaaa") <= Strength::Weak);
    }
}
