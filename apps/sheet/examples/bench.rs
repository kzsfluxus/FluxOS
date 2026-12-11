//! Times the Táblázat on a 100 000-cell workbook (20 000 rows × 5 columns,
//! 40 000 formulas, one of them a running total down the whole sheet).
//! Usage: cargo run --release -p fluxos-sheet --example bench
use fluxos_sheet::book::{Cell, Formula, Workbook};
use fluxos_sheet::eval::Value;
use fluxos_sheet::formula::{parse, FILE, HU};
use fluxos_sheet::xlsx;
use std::rc::Rc;
use std::time::Instant;

fn main() {
    const ROWS: u32 = 20_000;
    let t = |name: &str, f: &mut dyn FnMut()| {
        let s = Instant::now();
        f();
        println!("{name:<44} {:>8.1} ms", s.elapsed().as_secs_f64() * 1e3);
    };
    let mut b = Workbook::new();
    t("felépítés (100 000 cella)", &mut || {
        let cells = &mut b.sheets[0].cells;
        for r in 0..ROWS {
            let f = |src: String| Some(Formula::Parsed(Rc::new(parse(&src, &FILE).unwrap())));
            cells.insert((r, 0), Cell { value: Value::Text(format!("Tétel {r}")), ..Default::default() });
            cells.insert((r, 1), Cell { value: Value::Num((r % 97) as f64), ..Default::default() });
            cells.insert((r, 2), Cell { value: Value::Num(1.5), ..Default::default() });
            cells.insert((r, 3), Cell { formula: f(format!("B{0}*C{0}", r + 1)), ..Default::default() });
            let run = if r == 0 { "D1".to_string() } else { format!("E{}+D{}", r, r + 1) };
            cells.insert((r, 4), Cell { formula: f(run), ..Default::default() });
        }
    });
    t("teljes újraszámolás", &mut || b.recalc_all());
    println!("  E{ROWS} = {}", b.display(0, 4, ROWS - 1, &HU));
    let mut bytes = Vec::new();
    t(".xlsx írás", &mut || bytes = xlsx::write(&b));
    println!("  {} KB", bytes.len() / 1024);
    let mut back = None;
    t(".xlsx olvasás (újraszámolással)", &mut || back = Some(xlsx::read(bytes.clone()).unwrap().book));
    let mut back = back.unwrap();
    t("szerkesztés a lap alján (első, indexépítéssel)", &mut || back.set_input(0, 1, ROWS - 1, "5", &HU).unwrap());
    t("szerkesztés a lap alján (index kész)", &mut || back.set_input(0, 1, ROWS - 2, "5", &HU).unwrap());
    t("szerkesztés az elején (20 000 képlet újra)", &mut || back.set_input(0, 1, 0, "50", &HU).unwrap());
    t("rendezés 20 000 sor, szöveg szerint", &mut || back.sort_rows(0, (0, 0, 2, ROWS - 1), 0, true));
    println!("  E{ROWS} = {}", back.display(0, 4, ROWS - 1, &HU));
}
