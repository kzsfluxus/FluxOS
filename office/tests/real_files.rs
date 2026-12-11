//! Reads ZIP/XML produced by other programs (openpyxl, LibreOffice), and
//! checks that what we write is readable by Python's zipfile.
use fluxos_office::{xml, zip};

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap()
}

#[test]
fn reads_openpyxl_xlsx() {
    let a = zip::Archive::open(fixture("sample.xlsx")).unwrap();
    assert!(a.contains("xl/workbook.xml") && a.contains("xl/worksheets/sheet1.xml"));
    let ev = xml::events(&a.read_string("xl/workbook.xml").unwrap()).unwrap();
    let sheets: Vec<&str> = ev
        .iter()
        .filter_map(|e| match e {
            xml::Ev::Start(n, at) if n == "sheet" => xml::attr(at, "name"),
            _ => None,
        })
        .collect();
    assert_eq!(sheets, vec!["Kiadások", "Munka2"]);
}

#[test]
fn reads_libreoffice_ods() {
    let a = zip::Archive::open(fixture("sample.ods")).unwrap();
    assert_eq!(a.read_string("mimetype").unwrap(), "application/vnd.oasis.opendocument.spreadsheet");
    let ev = xml::events(&a.read_string("content.xml").unwrap()).unwrap();
    assert!(ev.iter().any(|e| matches!(e, xml::Ev::Text(t) if t == "Könyvek")));
}

#[test]
fn python_reads_what_we_write() {
    let mut w = zip::Writer::new();
    w.add("mimetype", b"x", false);
    w.add("dir/ékezet.xml", "<a>árvíztűrő</a>".repeat(100).as_bytes(), true);
    let path = std::env::temp_dir().join("fluxos-office-test.zip");
    std::fs::write(&path, w.finish()).unwrap();
    let out = std::process::Command::new("python3")
        .args(["-c", "import sys,zipfile; z=zipfile.ZipFile(sys.argv[1]); assert z.testzip() is None; print(z.read('dir/ékezet.xml').decode()[:15])"])
        .arg(&path)
        .output()
        .expect("python3");
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "<a>árvíztűrő</a");
}
