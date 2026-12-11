//! XML helpers on top of `quick-xml`: a small event reader that hands out
//! local names (namespace prefixes dropped) and unescaped text, and escaping
//! for writers.

pub use quick_xml;
use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader;

/// One XML event with the namespace prefix removed from names.
#[derive(Debug, Clone, PartialEq)]
pub enum Ev {
    /// Start tag: local name and attributes (local names, unescaped values).
    Start(String, Vec<(String, String)>),
    /// `<x/>`: reported as Start followed by End.
    End(String),
    Text(String),
}

fn local(name: &[u8]) -> String {
    let n = match name.iter().position(|&b| b == b':') {
        Some(i) => &name[i + 1..],
        None => name,
    };
    String::from_utf8_lossy(n).into_owned()
}

fn attrs(e: &BytesStart) -> Vec<(String, String)> {
    e.attributes()
        .flatten()
        .map(|a| {
            let v = a.unescape_value().map(|v| v.into_owned()).unwrap_or_else(|_| String::from_utf8_lossy(&a.value).into_owned());
            (local(a.key.as_ref()), v)
        })
        .collect()
}

/// Reads a whole XML document into a flat list of events.
/// Malformed XML yields an error message (in Hungarian, for the UI).
pub fn events(xml: &str) -> Result<Vec<Ev>, String> {
    let mut r = Reader::from_str(xml);
    r.config_mut().trim_text(false);
    let mut out = Vec::new();
    loop {
        match r.read_event() {
            Ok(Event::Start(e)) => out.push(Ev::Start(local(e.name().as_ref()), attrs(&e))),
            Ok(Event::Empty(e)) => {
                let n = local(e.name().as_ref());
                out.push(Ev::Start(n.clone(), attrs(&e)));
                out.push(Ev::End(n));
            }
            Ok(Event::End(e)) => out.push(Ev::End(local(e.name().as_ref()))),
            Ok(Event::Text(t)) => {
                let s = t.unescape().map(|s| s.into_owned()).unwrap_or_else(|_| String::from_utf8_lossy(&t).into_owned());
                if !s.is_empty() {
                    out.push(Ev::Text(s));
                }
            }
            Ok(Event::CData(t)) => out.push(Ev::Text(String::from_utf8_lossy(&t).into_owned())),
            Ok(Event::Eof) => break,
            Ok(_) => {}
            Err(e) => return Err(format!("hibás XML (a {}. bájtnál): {e}", r.buffer_position())),
        }
    }
    Ok(out)
}

/// Value of an attribute by local name.
pub fn attr<'a>(attrs: &'a [(String, String)], name: &str) -> Option<&'a str> {
    attrs.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
}

/// Escapes text for element content and attribute values.
pub fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            // Control characters other than tab/newline are not allowed in XML 1.0.
            c if (c as u32) < 0x20 && c != '\t' && c != '\n' && c != '\r' => {}
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_local_names_attrs_and_text() {
        let x = r#"<?xml version="1.0"?><x:root xmlns:x="u" a="1 &amp; 2"><x:c r="A1"/><t>Árvíz &lt;tűrő&gt;</t></x:root>"#;
        let ev = events(x).unwrap();
        assert_eq!(ev[0], Ev::Start("root".into(), vec![("x".into(), "u".into()), ("a".into(), "1 & 2".into())]));
        assert_eq!(ev[1], Ev::Start("c".into(), vec![("r".into(), "A1".into())]));
        assert_eq!(ev[2], Ev::End("c".into()));
        assert_eq!(ev[4], Ev::Text("Árvíz <tűrő>".into()));
        assert!(events("<a><b></a>").is_err());
        assert_eq!(escape("a<b & \"c\"\u{1}"), "a&lt;b &amp; &quot;c&quot;");
    }
}
