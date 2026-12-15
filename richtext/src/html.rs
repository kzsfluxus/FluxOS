//! A lenient HTML reader: the same events as [`fluxos_office::xml::events`]
//! (local names, unescaped text), but it never fails. It takes unclosed and
//! stray tags, unquoted attributes, HTML entities, void elements (`<br>`),
//! comments, CDATA and `<script>`/`<style>` bodies (skipped). Nesting is not
//! repaired here: the block builder tolerates sloppy nesting.

use fluxos_office::xml::Ev;

const VOID: [&str; 14] = ["area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source", "track", "wbr"];
/// Elements whose body is raw text (not markup); their text is dropped.
const RAW: [&str; 4] = ["script", "style", "textarea", "noscript"];

fn local(name: &str) -> String {
    match name.rfind(':') {
        Some(i) => name[i + 1..].to_string(),
        None => name.to_string(),
    }
}

fn name_char(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, ':' | '-' | '_' | '.')
}

/// Reads an HTML document into a flat list of events.
pub fn events(src: &str) -> Vec<Ev> {
    tokenize(src, true)
}

/// Reads broken XML (a feed that the XML reader refuses) the same lenient way,
/// but without HTML's rules: `<link>` has content, and only `/>` closes at once.
pub fn xml_events(src: &str) -> Vec<Ev> {
    tokenize(src, false)
}

fn tokenize(src: &str, html: bool) -> Vec<Ev> {
    let mut out = Vec::new();
    let mut text = String::new();
    let mut i = 0;
    let b = src.as_bytes();
    let flush = |text: &mut String, out: &mut Vec<Ev>| {
        if !text.is_empty() {
            out.push(Ev::Text(decode_entities(text)));
            text.clear();
        }
    };
    while i < src.len() {
        let rest = &src[i..];
        if b[i] != b'<' {
            let n = rest.find('<').unwrap_or(rest.len());
            text.push_str(&rest[..n]);
            i += n;
            continue;
        }
        if let Some(r) = rest.strip_prefix("<!--") {
            flush(&mut text, &mut out);
            i += 4 + r.find("-->").map(|n| n + 3).unwrap_or(r.len());
            continue;
        }
        if let Some(r) = rest.strip_prefix("<![CDATA[") {
            flush(&mut text, &mut out);
            let n = r.find("]]>").unwrap_or(r.len());
            if n > 0 {
                out.push(Ev::Text(r[..n].to_string()));
            }
            i += 9 + (n + 3).min(r.len());
            continue;
        }
        if rest.starts_with("<!") || rest.starts_with("<?") {
            flush(&mut text, &mut out);
            i += rest.find('>').map(|n| n + 1).unwrap_or(rest.len());
            continue;
        }
        if let Some(r) = rest.strip_prefix("</") {
            let n: usize = r.chars().take_while(|&c| name_char(c)).map(char::len_utf8).sum();
            if n == 0 {
                text.push('<');
                i += 1;
                continue;
            }
            flush(&mut text, &mut out);
            out.push(Ev::End(local(&r[..n])));
            i += 2 + r.find('>').map(|k| k + 1).unwrap_or(r.len());
            continue;
        }
        // A start tag, or a lone '<' in the text.
        let r = &rest[1..];
        let n: usize = r.chars().take_while(|&c| name_char(c)).map(char::len_utf8).sum();
        if n == 0 || !r.starts_with(|c: char| c.is_alphabetic()) {
            text.push('<');
            i += 1;
            continue;
        }
        flush(&mut text, &mut out);
        let name = local(&r[..n]);
        let (attrs, len, self_closing) = attributes(&r[n..]);
        i += 1 + n + len;
        let lower = name.to_ascii_lowercase();
        out.push(Ev::Start(name.clone(), attrs));
        if self_closing || (html && VOID.contains(&lower.as_str())) {
            out.push(Ev::End(name));
        } else if html && RAW.contains(&lower.as_str()) {
            // Skip to the closing tag (case-insensitively); the body is dropped.
            let body = &src[i..];
            let close = format!("</{lower}");
            let at = body.to_ascii_lowercase().find(&close).unwrap_or(body.len());
            i += at;
            let rest = &src[i..];
            i += rest.find('>').map(|k| k + 1).unwrap_or(rest.len());
            out.push(Ev::End(name));
        }
    }
    flush(&mut text, &mut out);
    out
}

/// Attributes after the tag name, up to and including `>`: (attributes, bytes read, `/>`).
fn attributes(s: &str) -> (Vec<(String, String)>, usize, bool) {
    let mut attrs = Vec::new();
    let b = s.as_bytes();
    let mut i = 0;
    loop {
        while i < b.len() && (b[i].is_ascii_whitespace() || b[i] == b'/') {
            // A '/' right before '>' closes the element.
            if b[i] == b'/' && b.get(i + 1) == Some(&b'>') {
                return (attrs, i + 2, true);
            }
            i += 1;
        }
        if i >= b.len() {
            return (attrs, i, false);
        }
        if b[i] == b'>' {
            return (attrs, i + 1, false);
        }
        let start = i;
        while i < b.len() && !b[i].is_ascii_whitespace() && !matches!(b[i], b'=' | b'>') && !(b[i] == b'/' && b.get(i + 1) == Some(&b'>')) {
            i += 1;
        }
        let key = local(&s[start..i]).to_ascii_lowercase();
        while i < b.len() && b[i].is_ascii_whitespace() {
            i += 1;
        }
        let mut value = String::new();
        if b.get(i) == Some(&b'=') {
            i += 1;
            while i < b.len() && b[i].is_ascii_whitespace() {
                i += 1;
            }
            match b.get(i) {
                Some(&q) if q == b'"' || q == b'\'' => {
                    let end = s[i + 1..].find(q as char).map(|k| i + 1 + k).unwrap_or(s.len());
                    value = decode_entities(&s[i + 1..end]);
                    i = (end + 1).min(s.len());
                }
                _ => {
                    let v0 = i;
                    while i < b.len() && !b[i].is_ascii_whitespace() && b[i] != b'>' {
                        i += 1;
                    }
                    value = decode_entities(&s[v0..i]);
                }
            }
        }
        if !key.is_empty() && !attrs.iter().any(|(k, _)| *k == key) {
            attrs.push((key, value));
        }
    }
}

/// Named entities common in Hungarian, German and French web text.
const NAMED: [(&str, char); 96] = [
    ("amp", '&'), ("lt", '<'), ("gt", '>'), ("quot", '"'), ("apos", '\''), ("nbsp", '\u{a0}'), ("shy", '\u{ad}'),
    ("ndash", '–'), ("mdash", '—'), ("hellip", '…'), ("lsquo", '‘'), ("rsquo", '’'), ("sbquo", '‚'), ("ldquo", '“'),
    ("rdquo", '”'), ("bdquo", '„'), ("laquo", '«'), ("raquo", '»'), ("lsaquo", '‹'), ("rsaquo", '›'), ("copy", '©'),
    ("reg", '®'), ("trade", '™'), ("deg", '°'), ("middot", '·'), ("bull", '•'), ("times", '×'), ("divide", '÷'),
    ("euro", '€'), ("pound", '£'), ("cent", '¢'), ("yen", '¥'), ("sect", '§'), ("para", '¶'), ("thinsp", '\u{2009}'),
    ("ensp", '\u{2002}'), ("emsp", '\u{2003}'), ("zwj", '\u{200d}'), ("zwnj", '\u{200c}'), ("rarr", '→'), ("larr", '←'),
    ("uarr", '↑'), ("darr", '↓'), ("plusmn", '±'), ("frac12", '½'), ("frac14", '¼'), ("frac34", '¾'), ("sup2", '²'),
    ("sup3", '³'), ("micro", 'µ'), ("iexcl", '¡'), ("iquest", '¿'), ("prime", '′'), ("Prime", '″'), ("dagger", '†'),
    ("aacute", 'á'), ("Aacute", 'Á'), ("eacute", 'é'), ("Eacute", 'É'), ("iacute", 'í'), ("Iacute", 'Í'),
    ("oacute", 'ó'), ("Oacute", 'Ó'), ("ouml", 'ö'), ("Ouml", 'Ö'), ("odblac", 'ő'), ("Odblac", 'Ő'), ("uacute", 'ú'),
    ("Uacute", 'Ú'), ("uuml", 'ü'), ("Uuml", 'Ü'), ("udblac", 'ű'), ("Udblac", 'Ű'), ("auml", 'ä'), ("Auml", 'Ä'),
    ("szlig", 'ß'), ("agrave", 'à'), ("Agrave", 'À'), ("acirc", 'â'), ("egrave", 'è'), ("Egrave", 'È'), ("ecirc", 'ê'),
    ("euml", 'ë'), ("icirc", 'î'), ("iuml", 'ï'), ("ocirc", 'ô'), ("ugrave", 'ù'), ("ucirc", 'û'), ("ccedil", 'ç'),
    ("Ccedil", 'Ç'), ("oelig", 'œ'), ("aelig", 'æ'), ("ntilde", 'ñ'), ("oslash", 'ø'), ("aring", 'å'), ("yuml", 'ÿ'),
];

/// Replaces HTML character references (`&amp;`, `&#8211;`, `&#x151;`, `&odblac;`…).
/// Unknown ones stay as written.
pub fn decode_entities(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        let after = &rest[at + 1..];
        let end = after.find(|c: char| !(c.is_ascii_alphanumeric() || c == '#')).unwrap_or(after.len());
        let name = &after[..end];
        let c = if let Some(num) = name.strip_prefix('#') {
            let v = match num.strip_prefix(['x', 'X']) {
                Some(h) => u32::from_str_radix(h, 16).ok(),
                None => num.parse().ok(),
            };
            v.map(|v| if v == 0 { '\u{fffd}' } else { char::from_u32(v).unwrap_or('\u{fffd}') })
        } else {
            NAMED.iter().find(|(n, _)| *n == name).map(|(_, c)| *c)
        };
        match c {
            Some(c) if !name.is_empty() => {
                out.push(c);
                let semi = after[end..].starts_with(';') as usize;
                rest = &after[end + semi..];
            }
            _ => {
                out.push('&');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// The text of an HTML fragment, tags removed and spaces collapsed (for titles and previews).
pub fn plain_text(html: &str) -> String {
    let mut s = String::new();
    let mut skip = 0usize;
    for e in events(html) {
        match e {
            Ev::Start(n, _) => {
                let n = n.to_ascii_lowercase();
                if RAW.contains(&n.as_str()) {
                    skip += 1;
                } else if matches!(n.as_str(), "br" | "p" | "div" | "li" | "h1" | "h2" | "h3" | "h4" | "tr") {
                    s.push(' ');
                }
            }
            Ev::End(n) => {
                if RAW.contains(&n.to_ascii_lowercase().as_str()) {
                    skip = skip.saturating_sub(1);
                }
            }
            Ev::Text(t) if skip == 0 => s.push_str(&t),
            Ev::Text(_) => {}
        }
    }
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn start(n: &str, a: &[(&str, &str)]) -> Ev {
        Ev::Start(n.into(), a.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect())
    }

    #[test]
    fn tags_attributes_and_void_elements() {
        let e = events(r#"<p class=lead id="a">Hi <img src='k.jpg' alt="x &amp; y" hidden><br/>&#x151;&odblac;</P>"#);
        assert_eq!(
            e,
            vec![
                start("p", &[("class", "lead"), ("id", "a")]),
                Ev::Text("Hi ".into()),
                start("img", &[("src", "k.jpg"), ("alt", "x & y"), ("hidden", "")]),
                Ev::End("img".into()),
                start("br", &[]),
                Ev::End("br".into()),
                Ev::Text("őő".into()),
                Ev::End("P".into()),
            ]
        );
    }

    #[test]
    fn comments_cdata_scripts_and_stray_brackets() {
        let e = events("<!DOCTYPE html><!-- x <p> --><script>if (a<b) { x = '</p>' }</script>a < b <![CDATA[<i>c</i>]]><media:content url=\"u\"/>");
        assert_eq!(
            e,
            vec![
                start("script", &[]),
                Ev::End("script".into()),
                Ev::Text("a < b ".into()),
                Ev::Text("<i>c</i>".into()),
                start("content", &[("url", "u")]),
                Ev::End("content".into()),
            ]
        );
    }

    #[test]
    fn xml_mode_keeps_link_content() {
        let e = xml_events("<item><link>https://a.hu/1</link><script>x</script><br/></item>");
        assert_eq!(e[1], start("link", &[]));
        assert_eq!(e[2], Ev::Text("https://a.hu/1".into()));
        assert_eq!(e[5], Ev::Text("x".into()));
    }

    #[test]
    fn entities() {
        assert_eq!(decode_entities("A &ndash; B&nbsp;&amp;c &unknown; &#8222;x&#8221; & &#0;"), "A – B\u{a0}&c &unknown; „x” & \u{fffd}");
        assert_eq!(plain_text("<p>Egy<br>kettő</p><style>p{}</style>  <b>három</b>"), "Egy kettő három");
    }

    #[test]
    fn never_panics_on_cut_input() {
        let doc = "<p a=\"b\">x<!-- c --><![CDATA[d]]><img src=e/><script>f</script>é&amp;ő</p>";
        for (i, _) in doc.char_indices() {
            let _ = events(&doc[..i]);
            let _ = decode_entities(&doc[..i]);
        }
    }
}
