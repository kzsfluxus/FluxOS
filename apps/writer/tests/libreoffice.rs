//! LibreOffice opens what the Dokumentum saves (run with `-- --ignored`; needs `soffice`).

use fluxos_writer::doc::{Doc, Edit, Fmt, Img, PStyle, Para, Pos};
use fluxos_writer::docx;

#[test]
#[ignore]
fn libreoffice_converts_our_docx_to_text() {
    let mut paras = vec![
        Para::plain(PStyle::Title, "Éves jelentés"),
        Para::plain(PStyle::Heading(1), "Bevezetés"),
        Para::plain(PStyle::Normal, "Árvíztűrő tükörfúrógép"),
        Para::plain(PStyle::Bullet, "pont"),
        Para::plain(PStyle::Number, "egy"),
        Para::plain(PStyle::Number, "kettő"),
    ];
    paras[3].level = 0;
    let dir = std::env::temp_dir().join("fluxos-writer-lo");
    std::fs::create_dir_all(&dir).unwrap();
    let src = dir.join("jelentes.docx");
    let mut d = Doc::from_paras(paras);
    let c = d.insert_table(Pos::new(5, 5), 1, 2).unwrap();
    let q = d.replace(c, c, "Fiók", &Fmt::default(), Edit::Typing);
    let (s, e) = d.next_cell(q, false).unwrap();
    d.replace(s, e, "1204", &Fmt::default(), Edit::Typing);
    std::fs::write(&src, docx::write(&d)).unwrap();
    // The same with a picture: LibreOffice's .odt has it as an embedded image.
    let png = fluxos_media::encode_png(&fluxos_media::Image::new(40, 20)).unwrap();
    let end = d.end();
    d.insert_image(end, end, Img::from_bytes(png, 600.0).unwrap());
    // And a manual page break before "Bevezetés".
    d.set_paras(Pos::new(1, 0), Pos::new(1, 0), |p| p.page_break = true);
    let pic = dir.join("kepes.docx");
    std::fs::write(&pic, docx::write(&d)).unwrap();
    let st = std::process::Command::new("soffice").args(["--headless", "--convert-to", "odt", "--outdir"]).arg(&dir).arg(&pic).output().expect("soffice");
    assert!(st.status.success());
    let odt = fluxos_writer::odt::read(std::fs::read(dir.join("kepes.odt")).unwrap()).unwrap();
    let img = odt.doc.paras().iter().flat_map(|p| p.runs.iter()).find_map(|r| r.image.clone()).expect("picture survives LibreOffice");
    assert_eq!((img.w.round(), img.h.round()), (40.0, 20.0));
    let paras = odt.doc.paras();
    let intro = paras.iter().find(|p| p.text() == "Bevezetés").unwrap();
    assert!(intro.page_break, "the page break survives LibreOffice");
    assert!(!paras[0].page_break);
    let st = std::process::Command::new("soffice")
        .args(["--headless", "--convert-to", "txt:Text (encoded):UTF8", "--outdir"])
        .arg(&dir)
        .arg(&src)
        .output()
        .expect("soffice");
    assert!(st.status.success(), "{}", String::from_utf8_lossy(&st.stderr));
    let txt = std::fs::read_to_string(dir.join("jelentes.txt")).unwrap();
    let lines: Vec<&str> = txt.trim_start_matches('\u{feff}').lines().map(str::trim).collect();
    assert_eq!(lines, vec!["Éves jelentés", "Bevezetés", "Árvíztűrő tükörfúrógép", "• pont", "1. egy", "2. kettő", "Fiók", "1204", ""]);
}
