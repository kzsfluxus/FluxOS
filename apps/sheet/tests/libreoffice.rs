//! Cross-check with LibreOffice: it must open what we write and compute the
//! same values. Slow and needs `soffice`, so it runs on request:
//!     cargo test -p fluxos-sheet --test libreoffice -- --ignored
use fluxos_sheet::{formula::HU, xlsx};

#[test]
#[ignore]
fn libreoffice_computes_the_same() {
    let src = format!("{}/../../office/tests/fixtures/sample.xlsx", env!("CARGO_MANIFEST_DIR"));
    let mut b = xlsx::read(std::fs::read(src).unwrap()).unwrap().book;
    b.set_input(0, 3, 1, "=HA(B2>10000;\"drága\";\"olcsó\")", &HU).unwrap();
    b.set_input(0, 3, 2, "=KEREKÍTÉS(ÁTLAG(B2:B4);1)", &HU).unwrap();
    b.set_input(0, 3, 3, "=FKERES(\"Papír\";A2:B4;2;HAMIS)", &HU).unwrap();
    b.set_input(0, 3, 4, "=DARABTELI(B2:B4;\">5000\")&\" drága tétel\"", &HU).unwrap();
    let dir = std::env::temp_dir().join("fluxos-lo-check");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("check.xlsx");
    std::fs::write(&file, xlsx::write(&b)).unwrap();
    let status = std::process::Command::new("soffice")
        .args(["--headless", "--convert-to", "csv:Text - txt - csv (StarCalc):44,34,76,1,,0,false,true,false,false,false,-1", "--outdir"])
        .arg(&dir)
        .arg(&file)
        .output()
        .expect("soffice");
    assert!(status.status.success());
    // LibreOffice mangles accented sheet names in the CSV file names, so pick by elimination.
    let csvs: Vec<std::path::PathBuf> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "csv")).collect();
    let first = csvs.iter().find(|p| !p.to_string_lossy().contains("Munka2")).expect("first sheet's csv");
    let csv = String::from_utf8_lossy(&std::fs::read(first).unwrap()).into_owned();
    let rows: Vec<Vec<&str>> = csv.lines().map(|l| l.split(',').collect()).collect();
    assert_eq!(rows[1][3], "drága");
    assert_eq!(rows[2][3], "11563.5");
    assert_eq!(rows[3][3], "3200");
    assert_eq!(rows[4][1], "34690.5");
    assert_eq!(rows[4][3], "2 drága tétel");
    assert_eq!(rows[6][1], "#DIV/0!");
    let other = std::fs::read_to_string(dir.join("check-Munka2.csv")).unwrap();
    assert_eq!(other.lines().next(), Some("69381"));
}
