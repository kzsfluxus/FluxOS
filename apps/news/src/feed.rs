//! Feeds: RSS 2.0, RSS 1.0 (RDF) and Atom into entries; dates (RFC 822 and
//! ISO 8601); finding a site's feed from its home page; web addresses; OPML.

use fluxos_office::xml::{self, attr, escape, Ev};
use fluxos_richtext::html::{self, decode_entities, plain_text};

/// One article as the feed gives it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Entry {
    /// What identifies it across refreshes (guid, id, link, or title and date).
    pub key: String,
    pub title: String,
    pub link: String,
    pub author: String,
    /// Unix milliseconds; 0 when the feed gives none (or one we cannot read).
    pub published: f64,
    /// The article as HTML: the full content when the feed has it, otherwise the summary.
    pub html: String,
    /// A picture given beside the text (enclosure, media:content, media:thumbnail).
    pub image: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Parsed {
    pub title: String,
    /// The site's home page.
    pub site: String,
    pub entries: Vec<Entry>,
}

/// The document's events: the XML reader, or the lenient one when it refuses.
fn read_events(text: &str) -> Vec<Ev> {
    xml::events(text).unwrap_or_else(|_| html::xml_events(text))
}

/// Whether the text is a feed (its first element is rss, feed or RDF).
pub fn is_feed(text: &str) -> bool {
    let head: String = text.chars().take(4096).collect();
    // Only the start matters; cut at a tag boundary so the lenient reader sees whole tags.
    let cut = head.rfind('>').map(|i| &head[..=i]).unwrap_or(&head);
    html::xml_events(cut).iter().find_map(|e| if let Ev::Start(n, _) = e { Some(n.clone()) } else { None }).is_some_and(|n| matches!(n.as_str(), "rss" | "feed" | "RDF"))
}

/// The element starting at `i` (a Start): its content as HTML (text escaped
/// back, child elements rebuilt), and the index after its End.
/// Broken feeds (read leniently) may leave tags open: an end tag closes the open
/// element of its name, and the element's own end tag always ends it.
fn inner(evs: &[Ev], i: usize) -> (String, usize) {
    let own = match &evs[i] {
        Ev::Start(n, _) => n.as_str(),
        _ => "",
    };
    let mut out = String::new();
    let mut open: Vec<&str> = vec![];
    let mut j = i + 1;
    while j < evs.len() {
        match &evs[j] {
            Ev::Start(n, a) => {
                open.push(n);
                out.push('<');
                out.push_str(n);
                for (k, v) in a {
                    out.push_str(&format!(" {k}=\"{}\"", escape(v)));
                }
                out.push('>');
            }
            Ev::End(n) => match open.iter().rposition(|o| o == n) {
                Some(k) => {
                    open.truncate(k);
                    out.push_str(&format!("</{n}>"));
                }
                // Our own end, or a stray one of an enclosing element: we are done.
                None => return (out, if n == own { j + 1 } else { j }),
            },
            Ev::Text(t) => {
                if open.is_empty() {
                    out.push_str(t);
                } else {
                    out.push_str(&escape(t));
                }
            }
        }
        j += 1;
    }
    (out, j)
}

/// A title or name: entities decoded (feeds often escape them twice) and tags removed.
fn clean(s: &str) -> String {
    let s = decode_entities(s.trim());
    if s.contains('<') {
        plain_text(&s)
    } else {
        s.split_whitespace().collect::<Vec<_>>().join(" ")
    }
}

/// The text of a plain element (no markup inside).
fn plain(s: &str) -> String {
    clean(s)
}

fn atom_link(a: &[(String, String)]) -> Option<String> {
    let rel = attr(a, "rel").unwrap_or("alternate");
    (rel == "alternate").then(|| attr(a, "href").map(str::to_string)).flatten()
}

/// Reads an item/entry starting at Start index `i`; returns it and the index after it.
fn entry(evs: &[Ev], i: usize, base: &str) -> (Entry, usize) {
    let mut e = Entry::default();
    let (mut summary, mut content, mut guid, mut updated) = (String::new(), String::new(), String::new(), String::new());
    let mut j = i + 1;
    let mut depth = 0usize;
    while j < evs.len() {
        match &evs[j] {
            Ev::Start(n, a) if depth == 0 => {
                let name = n.as_str();
                // Attributes-only children.
                match name {
                    "link" if attr(a, "href").is_some() => {
                        if let Some(h) = atom_link(a) {
                            if e.link.is_empty() {
                                e.link = h;
                            }
                        }
                    }
                    "enclosure" | "content" | "thumbnail" if e.image.is_empty() => {
                        let url = attr(a, "url").unwrap_or("");
                        let ty = attr(a, "type").unwrap_or("");
                        let medium = attr(a, "medium").unwrap_or("");
                        if !url.is_empty() && (ty.starts_with("image/") || medium == "image" || name == "thumbnail") {
                            e.image = url.to_string();
                        }
                    }
                    _ => {}
                }
                let (body, next) = inner(evs, j);
                match name {
                    "title" => e.title = clean(&body),
                    "link" if e.link.is_empty() => e.link = plain(&body),
                    "guid" | "id" => guid = plain(&body),
                    "pubDate" | "published" | "issued" => e.published = parse_date(&plain(&body)).unwrap_or(0.0),
                    "date" | "updated" | "modified" => updated = plain(&body),
                    "creator" | "author" => {
                        // Atom: <author><name>…</name></author>; RSS: an address or a name.
                        let t = plain(&body);
                        if e.author.is_empty() && !t.is_empty() {
                            e.author = t;
                        }
                    }
                    "description" | "summary" | "abstract" => {
                        if summary.is_empty() {
                            summary = body;
                        }
                    }
                    "encoded" => content = body,
                    "content" if attr(a, "url").is_none() => content = body,
                    _ => {}
                }
                j = next;
                continue;
            }
            Ev::Start(..) => depth += 1,
            Ev::End(_) => {
                if depth == 0 {
                    j += 1;
                    break;
                }
                depth -= 1;
            }
            Ev::Text(_) => {}
        }
        j += 1;
    }
    if e.published == 0.0 {
        e.published = parse_date(&updated).unwrap_or(0.0);
    }
    e.html = if content.trim().is_empty() { summary } else { content };
    if !e.html.contains('<') {
        // Plain text: keep its paragraphs.
        e.html = e.html.split("\n\n").map(|p| format!("<p>{}</p>", escape(p.trim()))).collect();
    }
    e.link = resolve_url(base, e.link.trim()).unwrap_or_default();
    if !e.image.is_empty() {
        e.image = resolve_url(base, &e.image).unwrap_or_default();
    }
    if e.title.is_empty() {
        e.title = plain_text(&e.html).chars().take(80).collect();
    }
    e.key = if !guid.is_empty() {
        guid
    } else if !e.link.is_empty() {
        e.link.clone()
    } else {
        format!("{}|{}", e.title, e.published)
    };
    (e, j)
}

/// Reads a feed. `base` is where it came from (for relative links). `None` if it is not a feed.
pub fn parse(text: &str, base: &str) -> Option<Parsed> {
    let evs = read_events(text);
    let root = evs.iter().find_map(|e| if let Ev::Start(n, _) = e { Some(n.as_str()) } else { None })?;
    if !matches!(root, "rss" | "feed" | "RDF") {
        return None;
    }
    let mut p = Parsed::default();
    let item = if root == "feed" { "entry" } else { "item" };
    // Depth of the feed-level elements: <rss><channel><title> = 3, <feed><title> = 2, <RDF><channel><title> = 3.
    let top = if root == "feed" { 2 } else { 3 };
    let mut depth = 0usize;
    let mut i = 0;
    while i < evs.len() {
        match &evs[i] {
            Ev::Start(n, a) => {
                depth += 1;
                if n == item {
                    let (e, next) = entry(&evs, i, base);
                    p.entries.push(e);
                    depth -= 1;
                    i = next;
                    continue;
                }
                if depth == top {
                    match n.as_str() {
                        "title" if p.title.is_empty() => {
                            let (b, next) = inner(&evs, i);
                            p.title = clean(&b);
                            depth -= 1;
                            i = next;
                            continue;
                        }
                        "link" if p.site.is_empty() => {
                            if attr(a, "href").is_some() {
                                p.site = atom_link(a).unwrap_or_default();
                            } else {
                                let (b, next) = inner(&evs, i);
                                p.site = plain(&b);
                                depth -= 1;
                                i = next;
                                continue;
                            }
                        }
                        _ => {}
                    }
                }
            }
            Ev::End(_) => depth = depth.saturating_sub(1),
            Ev::Text(_) => {}
        }
        i += 1;
    }
    p.site = resolve_url(base, p.site.trim()).unwrap_or_default();
    Some(p)
}

// --- addresses ---

/// `https://a.hu/x/y?z` → ("https", "a.hu", "/x/y?z").
fn split_url(u: &str) -> Option<(&str, &str, &str)> {
    let (scheme, rest) = u.split_once("://")?;
    if !scheme.eq_ignore_ascii_case("http") && !scheme.eq_ignore_ascii_case("https") {
        return None;
    }
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let host = &rest[..end];
    if host.is_empty() || host.contains(char::is_whitespace) {
        return None;
    }
    Some((scheme, host, &rest[end..]))
}

/// The host name of an address ("telex.hu"), lower-cased, without a port.
pub fn host_of(u: &str) -> String {
    split_url(u).map(|(_, h, _)| h.rsplit('@').next().unwrap_or(h).split(':').next().unwrap_or("").to_ascii_lowercase()).unwrap_or_default()
}

fn normalize_path(path: &str) -> String {
    let (p, tail) = match path.find(['?', '#']) {
        Some(i) => (&path[..i], &path[i..]),
        None => (path, ""),
    };
    let mut parts: Vec<&str> = vec![];
    let segs: Vec<&str> = p.split('/').collect();
    for (k, seg) in segs.iter().enumerate() {
        match *seg {
            "." => {}
            ".." => {
                parts.pop();
            }
            "" if k > 0 && k + 1 < segs.len() => {}
            s => parts.push(s),
        }
    }
    let mut out = parts.join("/");
    if !out.starts_with('/') {
        out.insert(0, '/');
    }
    if (p.ends_with("/..") || p.ends_with("/.")) && !out.ends_with('/') {
        out.push('/');
    }
    out + tail
}

/// An address in a page (`href`, `src`) made absolute against the page's address.
/// Only http(s) addresses come back; a lone fragment, `mailto:`, `data:`… give `None`.
pub fn resolve_url(base: &str, href: &str) -> Option<String> {
    let href = href.trim();
    if href.is_empty() || href.starts_with('#') {
        return None;
    }
    if let Some(i) = href.find(':') {
        let scheme = &href[..i];
        if !scheme.is_empty() && scheme.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.')) {
            return split_url(href).map(|(s, h, p)| format!("{}://{h}{}", s.to_ascii_lowercase(), if p.is_empty() { "/".to_string() } else { normalize_path(p) }));
        }
    }
    let (scheme, host, path) = split_url(base)?;
    if let Some(rest) = href.strip_prefix("//") {
        return resolve_url(base, &format!("{scheme}://{rest}"));
    }
    if href.starts_with('/') {
        return Some(format!("{scheme}://{host}{}", normalize_path(href)));
    }
    let path = path.split(['?', '#']).next().unwrap_or("");
    if href.starts_with('?') {
        return Some(format!("{scheme}://{host}{}{href}", if path.is_empty() { "/" } else { path }));
    }
    let dir = match path.rfind('/') {
        Some(i) => &path[..=i],
        None => "/",
    };
    Some(format!("{scheme}://{host}{}", normalize_path(&format!("{dir}{href}"))))
}

/// What the user typed, as an address: `telex.hu` → `https://telex.hu/`.
pub fn normalize_input(s: &str) -> Option<String> {
    let s = s.trim();
    if s.is_empty() || s.contains(char::is_whitespace) {
        return None;
    }
    let full = if s.contains("://") { s.to_string() } else { format!("https://{s}") };
    let (_, host, _) = split_url(&full)?;
    if !host.contains('.') && !host.starts_with("localhost") && !host.starts_with("127.") {
        return None;
    }
    resolve_url(&full, &full)
}

/// Feeds a page announces (`<link rel="alternate" type="application/rss+xml">`),
/// then the usual places, all absolute and without repeats.
pub fn discover(page: &str, base: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for e in html::events(page) {
        if let Ev::Start(n, a) = e {
            if n.eq_ignore_ascii_case("link") {
                let rel = attr(&a, "rel").unwrap_or("").to_ascii_lowercase();
                let ty = attr(&a, "type").unwrap_or("").to_ascii_lowercase();
                if rel.split_whitespace().any(|r| r == "alternate") && (ty.contains("rss") || ty.contains("atom")) {
                    if let Some(u) = attr(&a, "href").and_then(|h| resolve_url(base, h)) {
                        if !out.contains(&u) {
                            out.push(u);
                        }
                    }
                }
            }
            if n.eq_ignore_ascii_case("body") {
                break;
            }
        }
    }
    // Comment feeds are announced too; the site's own feed first.
    out.sort_by_key(|u| u.to_ascii_lowercase().contains("comment"));
    for guess in ["/feed/", "/rss", "/rss.xml", "/feed.xml", "/atom.xml"] {
        if let Some(u) = resolve_url(base, guess) {
            if !out.contains(&u) {
                out.push(u);
            }
        }
    }
    out
}

// --- dates ---

fn month_of(s: &str) -> Option<u32> {
    let m = s.get(..3)?.to_ascii_lowercase();
    ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"].iter().position(|x| *x == m).map(|i| i as u32 + 1)
}

fn days(y: i32, m: u32, d: u32) -> Option<i64> {
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let y = y as i64 - if m <= 2 { 1 } else { 0 };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let m = m as i64;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d as i64 - 1;
    Some(era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468)
}

fn hms(s: &str) -> Option<(u32, u32, f64)> {
    let mut it = s.split(':');
    let h = it.next()?.parse().ok()?;
    let m = it.next()?.parse().ok()?;
    let sec = it.next().map(|x| x.parse::<f64>().ok()).unwrap_or(Some(0.0))?;
    (h < 25 && m < 60 && sec < 61.0).then_some((h, m, sec))
}

/// "+0100", "+01:00", "GMT", "CET"… → minutes east of UTC.
fn zone(z: &str) -> Option<i32> {
    let z = z.trim();
    if z.is_empty() {
        return Some(0);
    }
    if let Some(sign) = z.strip_prefix(['+', '-']) {
        let d: String = sign.chars().filter(char::is_ascii_digit).collect();
        if d.len() != 4 && d.len() != 2 {
            return None;
        }
        let h: i32 = d[..2].parse().ok()?;
        let m: i32 = if d.len() == 4 { d[2..].parse().ok()? } else { 0 };
        let v = h * 60 + m;
        return Some(if z.starts_with('-') { -v } else { v });
    }
    Some(match z.to_ascii_uppercase().as_str() {
        "Z" | "GMT" | "UT" | "UTC" => 0,
        "EST" => -300,
        "EDT" => -240,
        "CST" => -360,
        "CDT" => -300,
        "MST" => -420,
        "MDT" => -360,
        "PST" => -480,
        "PDT" => -420,
        "CET" | "MEZ" => 60,
        "CEST" | "MESZ" => 120,
        "EET" => 120,
        "EEST" => 180,
        "BST" => 60,
        _ => return None,
    })
}

fn to_ms(days: i64, (h, m, s): (u32, u32, f64), offset_min: i32) -> f64 {
    ((days * 86_400 + h as i64 * 3600 + m as i64 * 60 - offset_min as i64 * 60) as f64 + s) * 1000.0
}

/// RFC 822 ("Tue, 15 Dec 2026 16:00:00 +0100") or ISO 8601 ("2026-12-15T16:00:00+01:00")
/// into Unix milliseconds.
pub fn parse_date(s: &str) -> Option<f64> {
    let s = s.trim();
    if s.len() >= 10 && s.as_bytes()[4] == b'-' {
        let y: i32 = s[..4].parse().ok()?;
        let m: u32 = s.get(5..7)?.parse().ok()?;
        let d: u32 = s.get(8..10)?.parse().ok()?;
        let rest = s[10..].trim_start_matches(['T', 't', ' ']);
        if rest.is_empty() {
            return Some(to_ms(days(y, m, d)?, (0, 0, 0.0), 0));
        }
        let zi = rest.find(['Z', 'z', '+', '-']).unwrap_or(rest.len());
        return Some(to_ms(days(y, m, d)?, hms(&rest[..zi])?, zone(&rest[zi..])?));
    }
    let s = match s.find(',') {
        Some(i) => &s[i + 1..],
        None => s,
    };
    let p: Vec<&str> = s.split_whitespace().collect();
    if p.len() < 4 {
        return None;
    }
    let d: u32 = p[0].parse().ok()?;
    let m = month_of(p[1])?;
    let mut y: i32 = p[2].parse().ok()?;
    if y < 100 {
        y += 2000;
    }
    Some(to_ms(days(y, m, d)?, hms(p[3])?, zone(p.get(4).copied().unwrap_or(""))?))
}

// --- OPML ---

#[derive(Debug, Clone, PartialEq)]
pub struct Outline {
    pub title: String,
    pub url: String,
    pub folder: String,
}

/// Feeds in an OPML file, with the folder (the nearest outline that is not a feed).
pub fn parse_opml(text: &str) -> Vec<Outline> {
    let mut out = vec![];
    let mut folders: Vec<Option<String>> = vec![];
    for e in read_events(text) {
        match e {
            Ev::Start(n, a) if n == "outline" => {
                let title = attr(&a, "title").or_else(|| attr(&a, "text")).map(clean).unwrap_or_default();
                match attr(&a, "xmlUrl").or_else(|| attr(&a, "xmlurl")).and_then(normalize_input) {
                    Some(url) => {
                        let folder = folders.iter().rev().flatten().next().cloned().unwrap_or_default();
                        out.push(Outline { title, url, folder });
                        folders.push(None);
                    }
                    None => folders.push((!title.is_empty()).then_some(title)),
                }
            }
            Ev::End(n) if n == "outline" => {
                folders.pop();
            }
            _ => {}
        }
    }
    out
}

/// An OPML 2.0 file of the feeds, folders as outlines.
pub fn write_opml(title: &str, feeds: &[Outline]) -> String {
    let mut s = format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<opml version=\"2.0\">\n  <head><title>{}</title></head>\n  <body>\n", escape(title));
    let line = |o: &Outline, pad: &str| format!("{pad}<outline type=\"rss\" text=\"{0}\" title=\"{0}\" xmlUrl=\"{1}\"/>\n", escape(&o.title), escape(&o.url));
    for o in feeds.iter().filter(|o| o.folder.is_empty()) {
        s.push_str(&line(o, "    "));
    }
    let mut folders: Vec<&str> = feeds.iter().filter(|o| !o.folder.is_empty()).map(|o| o.folder.as_str()).collect();
    folders.dedup();
    folders.sort();
    folders.dedup();
    for f in folders {
        s.push_str(&format!("    <outline text=\"{0}\" title=\"{0}\">\n", escape(f)));
        for o in feeds.iter().filter(|o| o.folder == f) {
            s.push_str(&line(o, "      "));
        }
        s.push_str("    </outline>\n");
    }
    s.push_str("  </body>\n</opml>\n");
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    const RSS: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<rss version="2.0" xmlns:content="http://purl.org/rss/1.0/modules/content/" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:media="http://search.yahoo.com/mrss/">
<channel><title>Próba Hírek</title><link>https://pelda.hu/</link><description>x</description>
<image><title>logó</title><url>https://pelda.hu/logo.png</url></image>
<item><title>Első &amp;#8211; cikk</title><link>https://pelda.hu/cikk/1</link><guid isPermaLink="false">p-1</guid>
<pubDate>Tue, 15 Dec 2026 16:00:00 +0100</pubDate><dc:creator><![CDATA[Kovács Anna]]></dc:creator>
<description><![CDATA[<p>Rövid</p>]]></description><content:encoded><![CDATA[<p>Hosszú <b>szöveg</b></p><img src="/k.jpg">]]></content:encoded>
<media:content url="https://pelda.hu/nagy.jpg" medium="image"/></item>
<item><title>Második</title><link>/cikk/2</link><description>Csak szöveg.

Második bekezdés.</description><enclosure url="https://pelda.hu/2.jpg" type="image/jpeg" length="1"/></item>
</channel></rss>"#;

    #[test]
    fn rss_items() {
        let p = parse(RSS, "https://pelda.hu/rss").unwrap();
        assert_eq!((p.title.as_str(), p.site.as_str(), p.entries.len()), ("Próba Hírek", "https://pelda.hu/", 2));
        let a = &p.entries[0];
        assert_eq!((a.key.as_str(), a.title.as_str(), a.author.as_str()), ("p-1", "Első – cikk", "Kovács Anna"));
        assert_eq!(a.published, parse_date("2026-12-15T15:00:00Z").unwrap());
        assert!(a.html.contains("<b>szöveg</b>"), "the full content wins: {}", a.html);
        assert_eq!(a.image, "https://pelda.hu/nagy.jpg");
        let b = &p.entries[1];
        assert_eq!((b.key.as_str(), b.link.as_str(), b.image.as_str()), ("https://pelda.hu/cikk/2", "https://pelda.hu/cikk/2", "https://pelda.hu/2.jpg"));
        assert_eq!(b.html, "<p>Csak szöveg.</p><p>Második bekezdés.</p>");
        assert!(is_feed(RSS) && !is_feed("<!DOCTYPE html><html><head>"));
    }

    #[test]
    fn atom_and_rdf() {
        let atom = r#"<feed xmlns="http://www.w3.org/2005/Atom"><title type="text">Atom napló</title><link rel="self" href="https://a.hu/atom.xml"/><link href="https://a.hu/"/>
<entry><title type="html">A &amp;amp; B</title><link rel="alternate" type="text/html" href="https://a.hu/1"/><id>tag:a.hu,1</id><updated>2026-12-14T10:00:00Z</updated>
<author><name>Béla</name></author><content type="xhtml"><div xmlns="http://www.w3.org/1999/xhtml"><p>Szia <em>világ</em></p></div></content></entry></feed>"#;
        let p = parse(atom, "https://a.hu/atom.xml").unwrap();
        assert_eq!((p.title.as_str(), p.site.as_str()), ("Atom napló", "https://a.hu/"));
        let e = &p.entries[0];
        assert_eq!((e.title.as_str(), e.link.as_str(), e.key.as_str(), e.author.as_str()), ("A & B", "https://a.hu/1", "tag:a.hu,1", "Béla"));
        assert!(e.html.contains("<em>világ</em>") && e.published > 0.0);
        let rdf = r#"<rdf:RDF xmlns:rdf="x" xmlns="http://purl.org/rss/1.0/"><channel><title>RDF</title><link>https://r.hu/</link></channel>
<item><title>Egy</title><link>https://r.hu/1</link><dc:date>2026-12-01</dc:date></item></rdf:RDF>"#;
        let p = parse(rdf, "https://r.hu/").unwrap();
        assert_eq!((p.title.as_str(), p.entries[0].link.as_str()), ("RDF", "https://r.hu/1"));
        assert_eq!(p.entries[0].published, parse_date("2026-12-01T00:00:00Z").unwrap());
    }

    #[test]
    fn broken_feeds_still_read() {
        let bad = "<rss><channel><title>Hibás &nbsp; hírek</title><item><title>Egy &eacute;s kett&odblac;</title><link>https://h.hu/1</link><description>a <br> b</description></item></channel>";
        let p = parse(bad, "https://h.hu/").unwrap();
        assert_eq!(p.title, "Hibás \u{a0} hírek".split_whitespace().collect::<Vec<_>>().join(" "));
        assert_eq!((p.entries[0].title.as_str(), p.entries[0].link.as_str()), ("Egy és kettő", "https://h.hu/1"));
        assert!(parse("<html><body>nem</body></html>", "https://h.hu/").is_none());
        let unclosed = "<rss><channel><item><title>A</title><description>x <br> y</description><link>https://h.hu/a</link></item><item><title>B</title></item></channel></rss>";
        let p = parse(unclosed, "https://h.hu/").unwrap();
        assert_eq!(p.entries.iter().map(|e| (e.title.as_str(), e.link.as_str())).collect::<Vec<_>>(), vec![("A", "https://h.hu/a"), ("B", "")]);
        assert!(p.entries[0].html.contains("<br>x") || p.entries[0].html.contains("x <br> y"), "{}", p.entries[0].html);
    }

    #[test]
    fn dates() {
        let utc = parse_date("2026-12-15T15:00:00Z").unwrap();
        for s in ["Tue, 15 Dec 2026 16:00:00 +0100", "15 Dec 2026 15:00:00 GMT", "Tue, 15 Dec 26 16:00 CET", "2026-12-15T16:00:00+01:00", "2026-12-15 15:00:00", "2026-12-15T16:00:00.000+0100"] {
            assert_eq!(parse_date(s), Some(utc), "{s}");
        }
        assert_eq!(utc, 1_797_346_800_000.0);
        assert!(parse_date("tegnap").is_none() && parse_date("Tue, 45 Dec 2026 16:00:00 +0100").is_none());
    }

    #[test]
    fn addresses() {
        let b = "https://pelda.hu/rovat/cikk.html?x=1";
        assert_eq!(resolve_url(b, "/kep.jpg").unwrap(), "https://pelda.hu/kep.jpg");
        assert_eq!(resolve_url(b, "../a/./b.jpg").unwrap(), "https://pelda.hu/a/b.jpg");
        assert_eq!(resolve_url(b, "kep.jpg").unwrap(), "https://pelda.hu/rovat/kep.jpg");
        assert_eq!(resolve_url(b, "//cdn.pelda.hu/k.jpg").unwrap(), "https://cdn.pelda.hu/k.jpg");
        assert_eq!(resolve_url(b, "HTTPS://Masik.hu").unwrap(), "https://Masik.hu/");
        assert!(resolve_url(b, "#jegyzet").is_none() && resolve_url(b, "mailto:a@b.hu").is_none() && resolve_url(b, "data:image/png,x").is_none());
        assert_eq!(normalize_input(" telex.hu ").unwrap(), "https://telex.hu/");
        assert!(normalize_input("valami").is_none() && normalize_input("ftp://x.hu").is_none());
        assert_eq!(host_of("https://User@Telex.HU:443/rss"), "telex.hu");
    }

    #[test]
    fn feeds_found_on_a_page() {
        let page = r#"<html><head><link rel="alternate" type="application/rss+xml" title="Kommentek" href="/comments/feed/">
<link rel="alternate" type="application/rss+xml" href="https://v.hu/feed/"><link rel="stylesheet" href="s.css"></head><body><link rel="alternate" type="application/rss+xml" href="/no"></body></html>"#;
        let d = discover(page, "https://v.hu/");
        assert_eq!(d[..2], ["https://v.hu/feed/".to_string(), "https://v.hu/comments/feed/".to_string()]);
        assert!(d.contains(&"https://v.hu/rss".to_string()) && !d.iter().any(|u| u.ends_with("/no")));
    }

    #[test]
    fn opml_round_trip() {
        let feeds = vec![
            Outline { title: "Telex".into(), url: "https://telex.hu/rss".into(), folder: String::new() },
            Outline { title: "A & B".into(), url: "https://ab.hu/feed/".into(), folder: "Kultúra".into() },
        ];
        let text = write_opml("FluxOS", &feeds);
        assert_eq!(parse_opml(&text), feeds);
        let other = r#"<opml><body><outline text="Tech"><outline text="Sub"><outline text="X" xmlUrl="x.hu/rss"/></outline><outline title="Y" xmlUrl="https://y.hu/f"/></outline><outline text="nincs cím"/></body></opml>"#;
        let o = parse_opml(other);
        assert_eq!(o.iter().map(|o| (o.title.as_str(), o.url.as_str(), o.folder.as_str())).collect::<Vec<_>>(), vec![("X", "https://x.hu/rss", "Sub"), ("Y", "https://y.hu/f", "Tech")]);
    }
}
