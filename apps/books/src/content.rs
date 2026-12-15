//! A chapter's XHTML turned into simple blocks (shared with the news reader,
//! see `fluxos-richtext`): links and pictures resolve to zip paths here, and
//! links out of the book stay plain text.

use crate::epub::resolve;
pub use fluxos_richtext::content::*;

/// Parses one content document; `base` is its zip path (for links and pictures).
pub fn parse(xhtml: &str, base: &str) -> Chapter {
    parse_xhtml(xhtml, &|href| resolve(base, href))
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
