//! Interface languages: `t("Mentés")` gives a text in the current language.
//!
//! The Hungarian text is the key (the interface is written in Hungarian), so
//! the code stays readable and a missing translation shows the Hungarian text,
//! never an empty label. Each app keeps its translations in `lang/en.txt`,
//! `lang/de.txt` and `lang/fr.txt`, one `magyar szöveg = translation` per
//! line, built in with `include_str!` and handed to [`register`]. Words every
//! app uses (Mentés, Mégse…) come from the SDK's own files. [`missing`] lets
//! an app's tests check that every `t("…")` has a translation in each language.
//!
//! The language comes from `system/settings.json` (`"lang"`), and changes
//! while the app runs (the `SETTINGS_CHANGED` event): as egui redraws every
//! frame, the next frame is in the new language.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::fmt::Display;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Lang {
    #[default]
    Hu,
    En,
    De,
    Fr,
}

impl Lang {
    pub const ALL: [Lang; 4] = [Lang::Hu, Lang::En, Lang::De, Lang::Fr];

    pub fn code(self) -> &'static str {
        match self {
            Lang::Hu => "hu",
            Lang::En => "en",
            Lang::De => "de",
            Lang::Fr => "fr",
        }
    }

    pub fn from_code(code: &str) -> Option<Lang> {
        Lang::ALL.into_iter().find(|l| l.code() == code)
    }

    /// The language's name in itself (for a language list).
    pub fn native_name(self) -> &'static str {
        match self {
            Lang::Hu => "Magyar",
            Lang::En => "English",
            Lang::De => "Deutsch",
            Lang::Fr => "Français",
        }
    }

    fn slot(self) -> Option<usize> {
        match self {
            Lang::Hu => None,
            Lang::En => Some(0),
            Lang::De => Some(1),
            Lang::Fr => Some(2),
        }
    }
}

/// One language file of an app (or of the SDK).
#[derive(Clone, Copy, Debug)]
pub struct Catalog {
    pub lang: Lang,
    pub text: &'static str,
}

/// The SDK's common words.
pub const COMMON: [Catalog; 3] = [
    Catalog { lang: Lang::En, text: include_str!("../lang/en.txt") },
    Catalog { lang: Lang::De, text: include_str!("../lang/de.txt") },
    Catalog { lang: Lang::Fr, text: include_str!("../lang/fr.txt") },
];

type Table = HashMap<&'static str, &'static str>;

thread_local! {
    static LANG: Cell<Lang> = const { Cell::new(Lang::Hu) };
    static TABLES: RefCell<Option<[Table; 3]>> = const { RefCell::new(None) };
}

/// "\n", "\t", "\\" in a language file.
fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match it.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some(o) => out.push(o),
            None => out.push('\\'),
        }
    }
    out
}

/// The pairs of a language file: `key = value`, `#` comments, blank lines.
pub fn parse(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter(|l| !l.trim_start().starts_with('#') && !l.trim().is_empty())
        .filter_map(|l| l.split_once(" = "))
        .map(|(k, v)| (unescape(k.trim()), unescape(v.trim())))
        .collect()
}

fn with_tables<R>(f: impl FnOnce(&mut [Table; 3]) -> R) -> R {
    TABLES.with(|t| {
        let mut t = t.borrow_mut();
        let tables = t.get_or_insert_with(|| {
            let mut tables = [Table::new(), Table::new(), Table::new()];
            load(&mut tables, &COMMON);
            tables
        });
        f(tables)
    })
}

fn load(tables: &mut [Table; 3], catalogs: &[Catalog]) {
    for c in catalogs {
        let Some(slot) = c.lang.slot() else { continue };
        for (k, v) in parse(c.text) {
            // Loaded once per app: leaking gives the 'static texts egui labels like.
            let k: &'static str = Box::leak(k.into_boxed_str());
            let v: &'static str = Box::leak(v.into_boxed_str());
            tables[slot].insert(k, v);
        }
    }
}

/// Adds an app's translations (call once, in the app's `new`).
pub fn register(catalogs: &[Catalog]) {
    with_tables(|t| load(t, catalogs));
}

/// The current interface language.
pub fn lang() -> Lang {
    LANG.with(Cell::get)
}

/// Sets the language (normally from the settings; tests and screenshots call it directly).
pub fn set_lang(l: Lang) {
    LANG.with(|c| c.set(l));
}

/// Reads the language from `system/settings.json` (Hungarian if unset).
pub fn reload() {
    let l = fluxos_sdk::settings::read()
        .into_iter()
        .find_map(|(k, v)| match (k.as_str(), v) {
            ("lang", fluxos_sdk::settings::Value::Text(c)) => Lang::from_code(&c),
            _ => None,
        })
        .unwrap_or_default();
    set_lang(l);
}

/// The text in the current language (the Hungarian `hu` if there is no translation).
pub fn t(hu: &'static str) -> &'static str {
    let Some(slot) = lang().slot() else { return hu };
    with_tables(|tables| tables[slot].get(hu).copied().unwrap_or(hu))
}

/// [`t`] with arguments: `{0}`, `{1}`… are replaced, in any order the translation needs.
pub fn tf(hu: &'static str, args: &[&dyn Display]) -> String {
    let s = t(hu);
    let mut out = String::with_capacity(s.len() + 16);
    let mut rest = s;
    while let Some(i) = rest.find('{') {
        out.push_str(&rest[..i]);
        let after = &rest[i + 1..];
        match after.find('}').and_then(|j| after[..j].parse::<usize>().ok().map(|n| (j, n))) {
            Some((j, n)) if n < args.len() => {
                out.push_str(&args[n].to_string());
                rest = &after[j + 1..];
            }
            _ => {
                out.push('{');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

// --- checking an app's translations (tests) -------------------------------------

/// The string literal at the start of `s` (after `"`), unescaped, and its length in `s`.
fn literal(s: &str) -> Option<(String, usize)> {
    let mut out = String::new();
    let mut it = s.char_indices();
    while let Some((i, c)) = it.next() {
        match c {
            '"' => return Some((out, i + 1)),
            '\\' => match it.next()?.1 {
                'n' => out.push('\n'),
                't' => out.push('\t'),
                'u' => {
                    // \u{…}
                    let rest: String = it.by_ref().map(|(_, c)| c).take_while(|c| *c != '}').collect();
                    out.push(u32::from_str_radix(rest.trim_start_matches('{'), 16).ok().and_then(char::from_u32)?);
                }
                o => out.push(o),
            },
            c => out.push(c),
        }
    }
    None
}

/// Every text an app's sources pass to `t(…)` or `tf(…)` as a literal.
pub fn keys_in_sources(dir: &std::path::Path) -> Vec<String> {
    let mut keys = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().is_some_and(|x| x == "rs") {
                let src = std::fs::read_to_string(&p).unwrap_or_default();
                for (i, _) in src.match_indices('(') {
                    // The identifier right before the parenthesis must be exactly `t` or `tf`.
                    let before = &src[..i];
                    let start = before.char_indices().rev().find(|(_, c)| !(c.is_alphanumeric() || *c == '_')).map_or(0, |(j, c)| j + c.len_utf8());
                    if !matches!(&before[start..], "t" | "tf") {
                        continue;
                    }
                    if let Some((k, _)) = src[i + 1..].trim_start().strip_prefix('"').and_then(literal) {
                        keys.push(k);
                    }
                }
            }
        }
    }
    keys.sort();
    keys.dedup();
    keys
}

/// File errors in the current language. The SDK's `Error::message` stays Hungarian (the SDK
/// knows nothing of catalogs); apps call `e.text()` instead.
pub trait FileErrorText {
    fn text(&self) -> &'static str;
}

impl FileErrorText for fluxos_sdk::files::Error {
    fn text(&self) -> &'static str {
        use fluxos_sdk::files::Error;
        match self {
            Error::NotFound => t("nem található"),
            Error::InvalidPath => t("érvénytelen útvonal"),
            Error::Denied => t("nincs hozzá engedély"),
            Error::Exists => t("már létezik"),
            Error::Io => t("írási/olvasási hiba"),
            Error::Cancelled => t("megszakítva"),
            Error::ReadOnly => t("a meghajtó csak olvasható"),
            Error::Locked => t("a széf zárva van"),
            Error::Network => t("nem érhető el (nincs internet, vagy a webhely nem engedi)"),
            Error::Other(_) => t("ismeretlen hiba"),
        }
    }
}

/// What is missing: "<lang>: <text>" for each `t`/`tf` text with no translation
/// (neither in the app's catalogs nor in the SDK's), and "unused <lang>: <text>"
/// for lines no code asks for.
pub fn check(src: &std::path::Path, catalogs: &[Catalog]) -> Vec<String> {
    let keys = keys_in_sources(src);
    let mut problems = Vec::new();
    for lang in [Lang::En, Lang::De, Lang::Fr] {
        let own: HashMap<String, String> = catalogs.iter().filter(|c| c.lang == lang).flat_map(|c| parse(c.text)).collect();
        let common: HashMap<String, String> = COMMON.iter().filter(|c| c.lang == lang).flat_map(|c| parse(c.text)).collect();
        for k in &keys {
            if !own.contains_key(k) && !common.contains_key(k) {
                problems.push(format!("{}: {k}", lang.code()));
            }
        }
        for k in own.keys() {
            if !keys.contains(k) {
                problems.push(format!("unused {}: {k}", lang.code()));
            }
        }
    }
    problems
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_errors_are_translated() {
        use fluxos_sdk::files::Error;
        let all = [Error::NotFound, Error::InvalidPath, Error::Denied, Error::Exists, Error::Io, Error::Cancelled, Error::ReadOnly, Error::Other(-99)];
        for lang in [Lang::En, Lang::De, Lang::Fr] {
            set_lang(Lang::Hu);
            let hu: Vec<_> = all.iter().map(|e| e.text()).collect();
            assert_eq!(hu, all.iter().map(|e| e.message()).collect::<Vec<_>>());
            set_lang(lang);
            for (e, h) in all.iter().zip(&hu) {
                assert_ne!(e.text(), *h, "{lang:?}: {h}");
            }
        }
        set_lang(Lang::Hu);
    }

    #[test]
    fn lookup_arguments_and_fallback() {
        register(&[Catalog { lang: Lang::En, text: "# próba\nMentve: {0} = Saved: {0}\nKét {0} és {1} = {1} and {0}\nSor\\nTörés = Line\\nbreak\n" }]);
        set_lang(Lang::Hu);
        assert_eq!(t("Mégse"), "Mégse");
        set_lang(Lang::En);
        assert_eq!(t("Mégse"), "Cancel", "from the SDK's common words");
        assert_eq!(tf("Mentve: {0}", &[&"a.txt"]), "Saved: a.txt");
        assert_eq!(tf("Két {0} és {1}", &[&1, &2]), "2 and 1", "the translation may reorder");
        assert_eq!(t("Sor\nTörés"), "Line\nbreak");
        assert_eq!(t("Nincs ilyen"), "Nincs ilyen", "no translation: the Hungarian");
        assert_eq!(tf("{x} {0} {", &[&5]), "{x} 5 {");
        set_lang(Lang::Fr);
        assert_eq!(t("Mégse"), "Annuler");
        set_lang(Lang::Hu);
    }

    #[test]
    fn reads_the_language_from_settings() {
        fluxos_sdk::sys::test_put_system("settings.json", Some(b"{\"lang\": \"de\"}"));
        reload();
        assert_eq!(lang(), Lang::De);
        fluxos_sdk::sys::test_put_system("settings.json", None);
        reload();
        assert_eq!(lang(), Lang::Hu);
    }

    #[test]
    fn finds_keys_and_missing_translations() {
        let dir = std::env::temp_dir().join("fluxos-i18n-test");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.rs"), "fn x() { √(2); ui.label(t(\"Alma\")); let s = tf(\"Körte: {0}\", &[&n]); set(\"nem\"); font(\"nem\"); i18n::t(\"Szilva\\n\"); t(var); }").unwrap();
        assert_eq!(keys_in_sources(&dir), vec!["Alma", "Körte: {0}", "Szilva\n"]);
        let en = Catalog { lang: Lang::En, text: "Alma = Apple\nKörte: {0} = Pear: {0}\nSzilva\\n = Plum\\n\nRégi = Old\n" };
        let p = check(&dir, &[en]);
        assert!(p.contains(&"unused en: Régi".to_string()), "{p:?}");
        assert!(p.iter().any(|x| x == "de: Alma") && p.iter().any(|x| x == "fr: Körte: {0}"), "{p:?}");
        assert!(!p.iter().any(|x| x.starts_with("en: ")), "{p:?}");
    }
}
