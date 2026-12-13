//! A chapter's XHTML turned into simple blocks: paragraphs, headings, list
//! items, quotes, preformatted text, pictures, tables and rules, with bold,
//! italic, monospace, superscript and links inside. Styles (CSS) and scripts
//! are ignored: the reader decides how a book looks.

use crate::epub::resolve;
use fluxos_office::xml::{self, attr, Ev};
use std::collections::HashMap;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Run {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub mono: bool,
    pub sup: bool,
    /// Zip path and fragment of an internal link.
    pub link: Option<(String, Option<String>)>,
    /// The link points to a note (`epub:type="noteref"`).
    pub noteref: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    Para,
    Heading(u8),
    /// A list item with its marker ("•", "3.").
    Item(String),
    Pre,
    Image { path: String, alt: String },
    /// Rows of cells, each cell a list of runs.
    Table(Vec<Vec<Vec<Run>>>),
    Rule,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Block {
    pub kind: Kind,
    pub runs: Vec<Run>,
    /// Quote and list nesting.
    pub indent: u8,
    pub center: bool,
    /// Inside a footnote or endnote (`aside`, `epub:type="footnote"`…).
    pub note: bool,
}

impl Block {
    /// The block's plain text (for notes, bookmarks, search).
    pub fn text(&self) -> String {
        match &self.kind {
            Kind::Image { alt, .. } => alt.clone(),
            Kind::Table(rows) => rows
                .iter()
                .map(|r| r.iter().map(|c| c.iter().map(|x| x.text.as_str()).collect::<String>()).collect::<Vec<_>>().join(" · "))
                .collect::<Vec<_>>()
                .join("\n"),
            _ => self.runs.iter().map(|r| r.text.as_str()).collect(),
        }
    }

    /// Characters in the block (positions are counted in these).
    pub fn chars(&self) -> usize {
        match &self.kind {
            Kind::Image { .. } | Kind::Rule | Kind::Table(_) => 1,
            _ => self.runs.iter().map(|r| r.text.chars().count()).sum(),
        }
    }
}

#[derive(Debug, Default)]
pub struct Chapter {
    pub blocks: Vec<Block>,
    /// Element id → the block it is in (or the next one).
    pub anchors: HashMap<String, usize>,
}

#[derive(Clone, Copy, Default)]
struct Style {
    bold: bool,
    italic: bool,
    mono: bool,
    sup: bool,
    pre: bool,
    note: bool,
    center: bool,
}

const BLOCKS: [&str; 26] = [
    "p", "div", "h1", "h2", "h3", "h4", "h5", "h6", "li", "blockquote", "pre", "section", "article", "aside", "figure", "figcaption", "dt",
    "dd", "header", "footer", "table", "tr", "hr", "ul", "ol", "body",
];
const SKIP: [&str; 6] = ["head", "script", "style", "title", "nav-hidden", "template"];

fn is_note(a: &[(String, String)]) -> bool {
    attr(a, "type").is_some_and(|t| t.split_whitespace().any(|x| matches!(x, "footnote" | "endnote" | "rearnote" | "note" | "footnotes" | "endnotes")))
}

fn centered(a: &[(String, String)]) -> bool {
    attr(a, "class").is_some_and(|c| c.split_whitespace().any(|x| x.contains("center") || x.contains("centre")))
        || attr(a, "style").is_some_and(|s| s.replace(' ', "").contains("text-align:center"))
        || attr(a, "align") == Some("center")
}

/// A table being read: finished rows, the row being built, the cell being built.
type TableState = (Vec<Vec<Vec<Run>>>, Vec<Vec<Run>>, Vec<Run>);

struct Builder<'a> {
    base: &'a str,
    out: Chapter,
    cur: Option<Block>,
    styles: Vec<(String, Style)>,
    lists: Vec<(bool, u32)>,
    quote: u8,
    link: Option<((String, Option<String>), bool)>,
    /// Inside a table: rows, the row being built, the cell being built.
    table: Option<TableState>,
    pending_ids: Vec<String>,
    skip: usize,
}

impl Builder<'_> {
    fn style(&self) -> Style {
        self.styles.last().map(|s| s.1).unwrap_or_default()
    }

    fn indent(&self) -> u8 {
        self.quote + self.lists.len().saturating_sub(1) as u8
    }

    fn flush(&mut self) {
        if let Some(mut b) = self.cur.take() {
            // Trim the edges (preformatted text keeps its indentation) and drop what is left empty.
            let pre = b.kind == Kind::Pre;
            if let Some(r) = b.runs.first_mut().filter(|_| !pre) {
                r.text = r.text.trim_start().to_string();
            }
            if let Some(r) = b.runs.last_mut() {
                r.text = r.text.trim_end().to_string();
            }
            b.runs.retain(|r| !r.text.is_empty());
            if !b.runs.is_empty() {
                self.out.blocks.push(b);
            }
        }
        let next = self.out.blocks.len();
        for id in self.pending_ids.drain(..) {
            self.out.anchors.entry(id).or_insert(next);
        }
    }

    fn open(&mut self, kind: Kind) {
        self.flush();
        let s = self.style();
        self.cur = Some(Block { kind, runs: vec![], indent: self.indent(), center: s.center, note: s.note });
    }

    fn text(&mut self, t: &str) {
        let s = self.style();
        let text = if s.pre {
            t.to_string()
        } else {
            let mut out = String::with_capacity(t.len());
            let mut space = false;
            for c in t.chars() {
                if c.is_whitespace() && c != '\u{a0}' {
                    space = true;
                } else {
                    if space {
                        out.push(' ');
                    }
                    space = false;
                    out.push(c);
                }
            }
            if space {
                out.push(' ');
            }
            out
        };
        if text.is_empty() {
            return;
        }
        let run = Run {
            text,
            bold: s.bold,
            italic: s.italic,
            mono: s.mono,
            sup: s.sup,
            link: self.link.as_ref().map(|l| l.0.clone()),
            noteref: self.link.as_ref().is_some_and(|l| l.1),
        };
        if let Some((_, _, cell)) = &mut self.table {
            push_run(cell, run);
            return;
        }
        if self.cur.is_none() {
            if run.text.trim().is_empty() {
                return;
            }
            self.open(if s.pre { Kind::Pre } else { Kind::Para });
        }
        let b = self.cur.as_mut().unwrap();
        // No space at a line's start, and never two in a row.
        let mut run = run;
        if !s.pre && (b.runs.last().is_none_or(|r| r.text.ends_with(' ') || r.text.ends_with('\n'))) {
            run.text = run.text.trim_start().to_string();
            if run.text.is_empty() {
                return;
            }
        }
        push_run(&mut b.runs, run);
    }
}

fn push_run(runs: &mut Vec<Run>, run: Run) {
    if let Some(last) = runs.last_mut() {
        if (Run { text: String::new(), ..last.clone() }) == (Run { text: String::new(), ..run.clone() }) {
            last.text.push_str(&run.text);
            return;
        }
    }
    runs.push(run);
}

/// Parses one content document; `base` is its zip path (for links and pictures).
pub fn parse(xhtml: &str, base: &str) -> Chapter {
    let evs = match xml::events(xhtml) {
        Ok(e) => e,
        // Broken XHTML: its text, paragraph by paragraph, is still better than nothing.
        Err(_) => return fallback(xhtml),
    };
    let mut b = Builder { base, out: Chapter::default(), cur: None, styles: vec![], lists: vec![], quote: 0, link: None, table: None, pending_ids: vec![], skip: 0 };
    for e in &evs {
        match e {
            Ev::Start(n, a) => {
                let n = n.to_ascii_lowercase();
                if b.skip > 0 || SKIP.contains(&n.as_str()) || attr(a, "hidden").is_some() {
                    b.skip += 1;
                    continue;
                }
                if let Some(id) = attr(a, "id") {
                    if b.cur.is_some() {
                        let at = b.out.blocks.len();
                        b.out.anchors.entry(id.to_string()).or_insert(at);
                    } else {
                        b.pending_ids.push(id.to_string());
                    }
                }
                let mut s = b.style();
                if is_note(a) {
                    s.note = true;
                }
                if centered(a) {
                    s.center = true;
                }
                match n.as_str() {
                    "b" | "strong" => s.bold = true,
                    "i" | "em" | "cite" | "dfn" | "var" => s.italic = true,
                    "code" | "tt" | "kbd" | "samp" => s.mono = true,
                    "sup" => s.sup = true,
                    "th" => s.bold = true,
                    "pre" => {
                        s.pre = true;
                        s.mono = true;
                    }
                    _ => {}
                }
                b.styles.push((n.clone(), s));
                match n.as_str() {
                    "a" => {
                        if let Some(href) = attr(a, "href") {
                            let noteref = attr(a, "type").is_some_and(|t| t.contains("noteref"));
                            b.link = resolve(b.base, href).map(|l| (l, noteref));
                        }
                    }
                    "br" => {
                        if let Some((_, _, cell)) = &mut b.table {
                            push_run(cell, Run { text: " ".into(), ..Run::default() });
                        } else if let Some(cur) = &mut b.cur {
                            let mut r = cur.runs.last().cloned().unwrap_or_default();
                            r.text = "\n".into();
                            push_run(&mut cur.runs, r);
                        }
                    }
                    "img" | "image" => {
                        let src = attr(a, "src").or_else(|| attr(a, "href"));
                        if let Some((path, _)) = src.and_then(|s| resolve(b.base, s)) {
                            let alt = attr(a, "alt").unwrap_or("").to_string();
                            if b.table.is_some() {
                                b.text(&alt);
                            } else {
                                b.flush();
                                let s = b.style();
                                b.out.blocks.push(Block { kind: Kind::Image { path, alt }, runs: vec![], indent: b.indent(), center: true, note: s.note });
                            }
                        }
                    }
                    "hr" if b.table.is_none() => {
                        b.flush();
                        b.out.blocks.push(Block { kind: Kind::Rule, runs: vec![], indent: 0, center: false, note: false });
                    }
                    "table" if b.table.is_none() => {
                        b.flush();
                        b.table = Some((vec![], vec![], vec![]));
                    }
                    "td" | "th" => {
                        if let Some((_, _, cell)) = &mut b.table {
                            cell.clear();
                        }
                    }
                    "ul" | "ol" => {
                        b.flush();
                        b.lists.push((n == "ol", attr(a, "start").and_then(|s| s.parse().ok()).unwrap_or(1)));
                    }
                    "li" if b.table.is_none() => {
                        let marker = match b.lists.last_mut() {
                            Some((true, n)) => {
                                let m = format!("{n}.");
                                *n += 1;
                                m
                            }
                            _ => "•".to_string(),
                        };
                        b.open(Kind::Item(marker));
                    }
                    "blockquote" => {
                        b.flush();
                        b.quote += 1;
                    }
                    h if h.len() == 2 && h.starts_with('h') && h.as_bytes()[1].is_ascii_digit() && b.table.is_none() => {
                        b.open(Kind::Heading(h.as_bytes()[1] - b'0'));
                    }
                    "pre" if b.table.is_none() => b.open(Kind::Pre),
                    // `<li><p>…</p></li>`: the paragraph is the item (it keeps its marker).
                    other if BLOCKS.contains(&other) && b.table.is_none() => {
                        let empty_item = b.cur.as_ref().is_some_and(|c| c.runs.is_empty() && matches!(c.kind, Kind::Item(_)));
                        if !empty_item {
                            b.flush();
                        }
                    }
                    _ => {}
                }
            }
            Ev::End(n) => {
                let n = n.to_ascii_lowercase();
                if b.skip > 0 {
                    b.skip -= 1;
                    continue;
                }
                // Pop up to the matching element (tolerates sloppy nesting).
                if let Some(i) = b.styles.iter().rposition(|(m, _)| *m == n) {
                    b.styles.truncate(i);
                }
                match n.as_str() {
                    "a" => b.link = None,
                    "td" | "th" => {
                        if let Some((_, row, cell)) = &mut b.table {
                            if let Some(r) = cell.first_mut() {
                                r.text = r.text.trim_start().to_string();
                            }
                            if let Some(r) = cell.last_mut() {
                                r.text = r.text.trim_end().to_string();
                            }
                            row.push(std::mem::take(cell));
                        }
                    }
                    "tr" => {
                        if let Some((rows, row, _)) = &mut b.table {
                            if !row.is_empty() {
                                rows.push(std::mem::take(row));
                            }
                        }
                    }
                    "table" => {
                        if let Some((rows, _, _)) = b.table.take() {
                            if !rows.is_empty() {
                                let s = b.style();
                                b.out.blocks.push(Block { kind: Kind::Table(rows), runs: vec![], indent: b.indent(), center: false, note: s.note });
                            }
                        }
                    }
                    "ul" | "ol" => {
                        b.flush();
                        b.lists.pop();
                    }
                    "blockquote" => {
                        b.flush();
                        b.quote = b.quote.saturating_sub(1);
                    }
                    other if BLOCKS.contains(&other) && b.table.is_none() => b.flush(),
                    _ => {}
                }
            }
            Ev::Text(t) => {
                if b.skip == 0 {
                    b.text(t);
                }
            }
        }
    }
    b.flush();
    b.out
}

/// Text without the tags, split at blank lines and block tags.
fn fallback(src: &str) -> Chapter {
    let mut text = String::new();
    let mut in_tag = false;
    let mut tag = String::new();
    for c in src.chars() {
        match (in_tag, c) {
            (false, '<') => {
                in_tag = true;
                tag.clear();
            }
            (true, '>') => {
                in_tag = false;
                let name = tag.trim_start_matches('/').split(|c: char| c.is_whitespace() || c == '/').next().unwrap_or("").to_lowercase();
                if BLOCKS.contains(&name.as_str()) || name == "br" {
                    text.push_str("\n\n");
                }
            }
            (true, c) => tag.push(c),
            (false, c) => text.push(c),
        }
    }
    let blocks = text
        .split("\n\n")
        .map(|p| p.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|p| !p.is_empty())
        .map(|p| Block { kind: Kind::Para, runs: vec![Run { text: p, ..Run::default() }], indent: 0, center: false, note: false })
        .collect();
    Chapter { blocks, anchors: HashMap::new() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ch(body: &str) -> Chapter {
        parse(&format!(r#"<html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops"><head><title>T</title><style>p{{color:red}}</style></head><body>{body}</body></html>"#), "OEBPS/Text/1.xhtml")
    }

    #[test]
    fn paragraphs_headings_and_inline_styles() {
        let c = ch("<h1 id=\"cim\">Első  fejezet</h1>\n<p>Egy <em>dőlt</em> és   <b>félkövér</b>\n szó.</p><p>  </p><div>Második<br/>sor</div>");
        assert_eq!(c.blocks.len(), 3, "{:#?}", c.blocks);
        assert_eq!((c.blocks[0].kind.clone(), c.blocks[0].text()), (Kind::Heading(1), "Első fejezet".to_string()));
        let r = &c.blocks[1].runs;
        assert_eq!(c.blocks[1].text(), "Egy dőlt és félkövér szó.");
        assert!(r[1].italic && r[1].text == "dőlt" && r[3].bold && !r[0].bold);
        assert_eq!(c.blocks[2].text(), "Második\nsor");
        assert_eq!(c.anchors["cim"], 0);
    }

    #[test]
    fn lists_quotes_pre_pictures_rules() {
        let c = ch("<ol start=\"3\"><li><p>három</p></li><li>négy<ul><li>al</li></ul></li></ol><blockquote><p>idézet</p></blockquote><pre>  a\n    b</pre><p><img src=\"../Images/k.png\" alt=\"kép\"/></p><hr/>");
        let kinds: Vec<_> = c.blocks.iter().map(|b| (b.kind.clone(), b.indent)).collect();
        assert_eq!(kinds[0], (Kind::Item("3.".into()), 0));
        assert_eq!(kinds[1], (Kind::Item("4.".into()), 0));
        assert_eq!(kinds[2], (Kind::Item("•".into()), 1));
        assert_eq!((kinds[3].1, c.blocks[3].text().as_str()), (1, "idézet"));
        assert_eq!((kinds[4].0.clone(), c.blocks[4].text()), (Kind::Pre, "  a\n    b".to_string()));
        assert_eq!(kinds[5].0, Kind::Image { path: "OEBPS/Images/k.png".into(), alt: "kép".into() });
        assert_eq!(kinds[6].0, Kind::Rule);
    }

    #[test]
    fn tables_links_and_notes() {
        let c = ch(r##"<p>Szöveg<a epub:type="noteref" href="#n1"><sup>1</sup></a> és <a href="2.xhtml#x">ugrás</a>, <a href="https://x.hu">külső</a>.</p>
            <table><tr><th>Név</th><th>Év</th></tr><tr><td>Arany</td><td>1817</td></tr></table>
            <aside epub:type="footnote" id="n1"><p>A jegyzet szövege.</p></aside>"##);
        let r = &c.blocks[0].runs;
        let note = r.iter().find(|r| r.sup).unwrap();
        assert_eq!((note.link.clone(), note.noteref), (Some(("OEBPS/Text/1.xhtml".into(), Some("n1".into()))), true));
        assert!(r.iter().any(|r| r.link == Some(("OEBPS/Text/2.xhtml".into(), Some("x".into())))));
        assert!(r.iter().all(|r| r.text != "külső" || r.link.is_none()), "external links are plain text");
        let Kind::Table(rows) = &c.blocks[1].kind else { panic!("{:?}", c.blocks[1]) };
        assert_eq!(rows.len(), 2);
        assert!(rows[0][0][0].bold && rows[1][1][0].text == "1817");
        assert!(c.blocks[2].note && c.blocks[2].text() == "A jegyzet szövege.");
        assert_eq!(c.anchors["n1"], 2);
    }

    #[test]
    fn broken_xhtml_still_reads() {
        let c = parse("<html><body><p>Egy<p>Kettő &amp; <br> három</body>", "a.html");
        assert_eq!(c.blocks.iter().map(|b| b.text()).collect::<Vec<_>>(), vec!["Egy", "Kettő &amp;", "három"]);
    }
}
