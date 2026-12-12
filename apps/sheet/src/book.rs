//! The workbook: sheets of sparse cells, styles, recalculation along
//! dependencies, and undo.

use fluxos_egui::{t, tf};
use crate::eval::{date_serial, Context, Evaluator, Value};
use crate::format::{display, parse_input, NumFmt};
use crate::formula::{self, CellRef, ErrKind, Expr, Locale, FILE};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::rc::Rc;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum HAlign {
    #[default]
    General,
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct Style {
    pub bold: bool,
    pub italic: bool,
    pub align: HAlign,
    /// Background colour, 0xRRGGBB.
    pub fill: Option<u32>,
    pub num: NumFmt,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Formula {
    Parsed(Rc<Expr>),
    /// A formula we could not read (from a file): kept as written (file form).
    Raw(String),
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Cell {
    pub formula: Option<Formula>,
    pub value: Value,
    /// Index into `Workbook::styles` (0 = default).
    pub style: u32,
}

impl Cell {
    pub fn is_blank(&self) -> bool {
        self.formula.is_none() && self.value.is_empty() && self.style == 0
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Sheet {
    pub name: String,
    /// (row, col) → cell; row-major order.
    pub cells: BTreeMap<(u32, u32), Cell>,
    /// Column widths in points (missing: default).
    pub col_widths: BTreeMap<u32, f32>,
    /// Frozen columns and rows (left and top), 0 = none.
    pub frozen: (u32, u32),
}

pub const DEFAULT_COL_W: f32 = 88.0;
pub const ROW_H: f32 = 24.0;

impl Sheet {
    pub fn new(name: impl Into<String>) -> Self {
        Sheet { name: name.into(), cells: BTreeMap::new(), col_widths: BTreeMap::new(), frozen: (0, 0) }
    }
    pub fn col_width(&self, c: u32) -> f32 {
        self.col_widths.get(&c).copied().unwrap_or(DEFAULT_COL_W)
    }
    /// One past the last used row and column.
    pub fn extent(&self) -> (u32, u32) {
        let rows = self.cells.keys().next_back().map_or(0, |(r, _)| r + 1);
        let cols = self.cells.keys().map(|(_, c)| c + 1).max().unwrap_or(0);
        (rows, cols)
    }
}

/// Cells copied inside the app (formulas are shifted when pasted).
#[derive(Debug, Clone, PartialEq)]
pub struct Clip {
    pub cells: Vec<Vec<Option<Cell>>>,
    pub col: u32,
    pub row: u32,
}

/// One undo step: cells as they were before (None = absent), and sheet-level changes.
#[derive(Debug, Clone)]
enum Undo {
    Cells(Vec<(usize, (u32, u32), Option<Cell>)>),
    Width(usize, u32, Option<f32>),
    Sheets(Vec<Sheet>),
}

pub struct Workbook {
    pub sheets: Vec<Sheet>,
    pub styles: Vec<Style>,
    undo: Vec<Undo>,
    redo: Vec<Undo>,
    /// Date serial with time fraction, for TODAY()/NOW().
    pub now: f64,
    /// Changed since the last save.
    pub dirty: bool,
    /// Which formulas read which cells; rebuilt after formulas change.
    deps: Option<Deps>,
}

/// A cell address: (sheet, column, row).
type CellAt = (usize, u32, u32);

/// Reverse dependency index: cell → formulas that read it.
#[derive(Default)]
struct Deps {
    point: HashMap<CellAt, Vec<CellAt>>,
    /// Big ranges are checked one by one: (sheet, c0, r0, c1, r1, formula cell).
    ranges: Vec<(usize, u32, u32, u32, u32, CellAt)>,
}

/// Ranges up to this many cells go into the point index.
const SMALL_RANGE: u64 = 64;

/// Fill direction (dragging the fill handle).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dir {
    Down,
    Up,
    Right,
    Left,
}

impl Default for Workbook {
    fn default() -> Self {
        Self::new()
    }
}

/// The name of a new sheet: "Munka1", "Sheet1", "Tabelle1", "Feuil1".
fn sheet_name(n: u32) -> String {
    tf("Munka{0}", &[&n])
}

const UNDO_DEPTH: usize = 200;

impl Workbook {
    pub fn new() -> Self {
        Workbook { sheets: vec![Sheet::new(sheet_name(1))], styles: vec![Style::default()], undo: Vec::new(), redo: Vec::new(), now: date_serial(2026, 1, 1), dirty: false, deps: None }
    }

    pub fn style_of(&self, c: &Cell) -> &Style {
        self.styles.get(c.style as usize).unwrap_or(&self.styles[0])
    }

    /// Index of a style, added if new.
    pub fn intern_style(&mut self, s: Style) -> u32 {
        match self.styles.iter().position(|x| *x == s) {
            Some(i) => i as u32,
            None => {
                self.styles.push(s);
                (self.styles.len() - 1) as u32
            }
        }
    }

    pub fn cell(&self, sheet: usize, col: u32, row: u32) -> Option<&Cell> {
        self.sheets.get(sheet)?.cells.get(&(row, col))
    }

    pub fn sheet_index(&self, name: &str) -> Option<usize> {
        self.sheets.iter().position(|s| s.name.eq_ignore_ascii_case(name) || s.name.to_lowercase() == name.to_lowercase())
    }

    // --- reading for the UI -------------------------------------------------

    /// What the cell shows.
    pub fn display(&self, sheet: usize, col: u32, row: u32, loc: &Locale) -> String {
        match self.cell(sheet, col, row) {
            Some(c) => display(&c.value, &self.style_of(c).num, loc),
            None => String::new(),
        }
    }

    /// What the editor shows for a cell: the formula ("=SZUM(…)") or the value as typed.
    pub fn input_text(&self, sheet: usize, col: u32, row: u32, loc: &Locale) -> String {
        let Some(c) = self.cell(sheet, col, row) else { return String::new() };
        match &c.formula {
            Some(Formula::Parsed(e)) => format!("={}", formula::print(e, loc)),
            Some(Formula::Raw(s)) => format!("={s}"),
            None => match &c.value {
                Value::Num(n) => match &self.style_of(c).num {
                    NumFmt::Percent { .. } => format!("{}%", loc.fmt_number(n * 100.0)),
                    NumFmt::Date | NumFmt::DateTime => display(&c.value, &self.style_of(c).num, loc),
                    _ => loc.fmt_number(*n),
                },
                Value::Text(t) => {
                    // Text that would read back as something else gets an apostrophe.
                    let (v, _) = parse_input(t, loc);
                    if matches!(v, Value::Text(_)) && !t.starts_with('\'') && !t.starts_with('=') { t.clone() } else { format!("'{t}") }
                }
                other => display(other, &NumFmt::General, loc),
            },
        }
    }

    // --- editing ------------------------------------------------------------

    fn record(&mut self, step: Undo) {
        self.undo.push(step);
        if self.undo.len() > UNDO_DEPTH {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.dirty = true;
    }

    /// Sets what the user typed. Returns an error message for a formula that does not parse
    /// (the cell is left unchanged then).
    pub fn set_input(&mut self, sheet: usize, col: u32, row: u32, text: &str, loc: &Locale) -> Result<(), String> {
        let old = self.cell(sheet, col, row).cloned();
        let mut cell = old.clone().unwrap_or_default();
        if let Some(src) = text.strip_prefix('=').filter(|s| !s.trim().is_empty()) {
            let e = formula::parse(src, loc)?;
            cell.formula = Some(Formula::Parsed(Rc::new(e)));
        } else {
            let (v, fmt) = parse_input(text, loc);
            cell.formula = None;
            cell.value = v;
            if let Some(f) = fmt {
                let mut st = self.style_of(&cell).clone();
                st.num = f;
                cell.style = self.intern_style(st);
            }
        }
        self.record(Undo::Cells(vec![(sheet, (row, col), old)]));
        self.put(sheet, col, row, cell);
        self.recalc_from(&[(sheet, col, row)]);
        Ok(())
    }

    fn put(&mut self, sheet: usize, col: u32, row: u32, cell: Cell) {
        let had_formula = self.sheets[sheet].cells.get(&(row, col)).is_some_and(|x| x.formula.is_some());
        if had_formula || cell.formula.is_some() {
            self.deps = None;
        }
        let cells = &mut self.sheets[sheet].cells;
        if cell.is_blank() {
            cells.remove(&(row, col));
        } else {
            cells.insert((row, col), cell);
        }
    }

    /// Clears contents (keeps styles) in a rectangle.
    pub fn clear(&mut self, sheet: usize, c0: u32, r0: u32, c1: u32, r1: u32) {
        let keys: Vec<(u32, u32)> = self.sheets[sheet].cells.range((r0, 0)..=(r1, u32::MAX)).filter(|((_, c), _)| *c >= c0 && *c <= c1).map(|(k, _)| *k).collect();
        if keys.is_empty() {
            return;
        }
        let olds: Vec<_> = keys.iter().map(|k| (sheet, *k, self.sheets[sheet].cells.get(k).cloned())).collect();
        self.record(Undo::Cells(olds));
        let mut changed = Vec::new();
        for (r, c) in keys {
            let mut cell = self.sheets[sheet].cells[&(r, c)].clone();
            cell.formula = None;
            cell.value = Value::Empty;
            self.put(sheet, c, r, cell);
            changed.push((sheet, c, r));
        }
        self.recalc_from(&changed);
    }

    /// Changes the style of every cell in a rectangle.
    pub fn restyle(&mut self, sheet: usize, c0: u32, r0: u32, c1: u32, r1: u32, f: impl Fn(&mut Style)) {
        let cells = (r1 - r0 + 1) as u64 * (c1 - c0 + 1) as u64;
        if cells > 200_000 {
            return; // whole-sheet styling is not supported (keeps memory bounded)
        }
        let mut olds = Vec::new();
        for r in r0..=r1 {
            for c in c0..=c1 {
                let old = self.cell(sheet, c, r).cloned();
                let mut cell = old.clone().unwrap_or_default();
                let mut st = self.style_of(&cell).clone();
                f(&mut st);
                cell.style = self.intern_style(st);
                if Some(&cell) != old.as_ref() {
                    olds.push((sheet, (r, c), old));
                    self.put(sheet, c, r, cell);
                }
            }
        }
        if !olds.is_empty() {
            self.record(Undo::Cells(olds));
        }
    }

    /// Pastes a block of typed entries (from the clipboard) at (col, row).
    pub fn paste(&mut self, sheet: usize, col: u32, row: u32, rows: &[Vec<String>], loc: &Locale) {
        let mut olds = Vec::new();
        let mut changed = Vec::new();
        for (dr, line) in rows.iter().enumerate() {
            for (dc, text) in line.iter().enumerate() {
                let (c, r) = (col + dc as u32, row + dr as u32);
                if c > formula::MAX_COL || r > formula::MAX_ROW {
                    continue;
                }
                let old = self.cell(sheet, c, r).cloned();
                let mut cell = old.clone().unwrap_or_default();
                match text.strip_prefix('=').map(|s| formula::parse(s, loc)) {
                    Some(Ok(e)) => cell.formula = Some(Formula::Parsed(Rc::new(e))),
                    _ => {
                        let (v, fmt) = parse_input(text, loc);
                        cell.formula = None;
                        cell.value = v;
                        if let Some(f) = fmt {
                            let mut st = self.style_of(&cell).clone();
                            st.num = f;
                            cell.style = self.intern_style(st);
                        }
                    }
                }
                olds.push((sheet, (r, c), old));
                self.put(sheet, c, r, cell);
                changed.push((sheet, c, r));
            }
        }
        if !olds.is_empty() {
            self.record(Undo::Cells(olds));
            self.recalc_from(&changed);
        }
    }

    /// A copied block: cells relative to its top-left corner, and where it came from.
    pub fn copy_block(&self, sheet: usize, c0: u32, r0: u32, c1: u32, r1: u32) -> Clip {
        let cells = (r0..=r1).map(|r| (c0..=c1).map(|c| self.cell(sheet, c, r).cloned()).collect()).collect();
        Clip { cells, col: c0, row: r0 }
    }

    /// Pastes a copied block; formulas move with it (relative references shift).
    pub fn paste_block(&mut self, sheet: usize, col: u32, row: u32, clip: &Clip) {
        let (dc, dr) = (col as i64 - clip.col as i64, row as i64 - clip.row as i64);
        let mut olds = Vec::new();
        let mut changed = Vec::new();
        for (i, line) in clip.cells.iter().enumerate() {
            for (j, cell) in line.iter().enumerate() {
                let (c, r) = (col + j as u32, row + i as u32);
                if c > formula::MAX_COL || r > formula::MAX_ROW {
                    continue;
                }
                olds.push((sheet, (r, c), self.cell(sheet, c, r).cloned()));
                let moved = cell.clone().map(|mut x| {
                    if let Some(Formula::Parsed(e)) = &x.formula {
                        x.formula = Some(Formula::Parsed(Rc::new(formula::shift(e, dc, dr))));
                    }
                    x
                });
                match moved {
                    Some(x) => self.put(sheet, c, r, x),
                    None => {
                        self.sheets[sheet].cells.remove(&(r, c));
                    }
                }
                changed.push((sheet, c, r));
            }
        }
        if !olds.is_empty() {
            self.record(Undo::Cells(olds));
            self.recalc_from(&changed);
        }
    }

    /// Sum, average and count of the numbers in a rectangle, and how many cells are filled.
    pub fn stats(&self, sheet: usize, c0: u32, r0: u32, c1: u32, r1: u32) -> (f64, usize, usize) {
        let (mut sum, mut nums, mut filled) = (0.0, 0, 0);
        for ((_, c), cell) in self.sheets[sheet].cells.range((r0, 0)..=(r1, u32::MAX)) {
            if *c < c0 || *c > c1 {
                continue;
            }
            if !cell.value.is_empty() {
                filled += 1;
            }
            if let Value::Num(n) = cell.value {
                sum += n;
                nums += 1;
            }
        }
        (sum, nums, filled)
    }

    /// Extends a block by dragging its fill handle `n` cells in a direction:
    /// formulas move along, number and date series continue, "Tétel 1" counts on,
    /// anything else repeats.
    pub fn fill(&mut self, sheet: usize, (c0, r0, c1, r1): (u32, u32, u32, u32), dir: Dir, n: u32) {
        if n == 0 {
            return;
        }
        let vertical = matches!(dir, Dir::Down | Dir::Up);
        let (lanes, len) = if vertical { (c0..=c1, r1 - r0 + 1) } else { (r0..=r1, c1 - c0 + 1) };
        let mut olds = Vec::new();
        let mut changed = Vec::new();
        let mut writes = Vec::new();
        for lane in lanes {
            // Source positions in outward order (the one next to the new cells last).
            let mut src: Vec<(u32, u32)> = (0..len).map(|k| if vertical { (lane, r0 + k) } else { (c0 + k, lane) }).collect();
            if matches!(dir, Dir::Up | Dir::Left) {
                src.reverse();
            }
            let cells: Vec<Option<Cell>> = src.iter().map(|&(c, r)| self.cell(sheet, c, r).cloned()).collect();
            let nums: Option<Vec<f64>> = cells
                .iter()
                .map(|x| match x {
                    Some(Cell { formula: None, value: Value::Num(v), .. }) => Some(*v),
                    _ => None,
                })
                .collect();
            let step = nums.as_ref().filter(|v| v.len() >= 2).and_then(|v| {
                let st = v[1] - v[0];
                v.windows(2).all(|w| ((w[1] - w[0]) - st).abs() <= 1e-9 * st.abs().max(1.0)).then_some(st)
            });
            let (last_c, last_r) = *src.last().expect("a block has cells");
            for k in 0..n {
                let (tc, tr) = match dir {
                    Dir::Down => (last_c, last_r + 1 + k),
                    Dir::Up => match last_r.checked_sub(1 + k) {
                        Some(r) => (last_c, r),
                        None => break,
                    },
                    Dir::Right => (last_c + 1 + k, last_r),
                    Dir::Left => match last_c.checked_sub(1 + k) {
                        Some(c) => (c, last_r),
                        None => break,
                    },
                };
                if tc > formula::MAX_COL || tr > formula::MAX_ROW {
                    break;
                }
                let t = (k % len) as usize;
                let template = cells[t].clone();
                let (sc, sr) = src[t];
                let i = len as f64 + k as f64; // position in the extended sequence
                let new = match (&template, step, &nums) {
                    (Some(cell), Some(st), Some(v)) => Some(Cell { value: Value::Num(v[0] + st * i), ..cell.clone() }),
                    (Some(cell), None, Some(v)) if len == 1 && matches!(self.style_of(cell).num, NumFmt::Date | NumFmt::DateTime) => {
                        let sign = if matches!(dir, Dir::Up | Dir::Left) { -1.0 } else { 1.0 };
                        Some(Cell { value: Value::Num(v[0] + sign * (k + 1) as f64), ..cell.clone() })
                    }
                    (Some(cell @ Cell { formula: None, value: Value::Text(txt), .. }), _, _) if len == 1 => {
                        let sign = if matches!(dir, Dir::Up | Dir::Left) { -1 } else { 1 };
                        Some(Cell { value: Value::Text(count_on(txt, sign * (k as i64 + 1))), ..cell.clone() })
                    }
                    (Some(cell), _, _) => {
                        let mut x = cell.clone();
                        if let Some(Formula::Parsed(e)) = &x.formula {
                            x.formula = Some(Formula::Parsed(Rc::new(formula::shift(e, tc as i64 - sc as i64, tr as i64 - sr as i64))));
                        }
                        Some(x)
                    }
                    (None, _, _) => None,
                };
                writes.push((tc, tr, new));
            }
        }
        for (c, r, new) in writes {
            olds.push((sheet, (r, c), self.cell(sheet, c, r).cloned()));
            match new {
                Some(x) => self.put(sheet, c, r, x),
                None => {
                    if self.sheets[sheet].cells.remove(&(r, c)).is_some_and(|x| x.formula.is_some()) {
                        self.deps = None;
                    }
                }
            }
            changed.push((sheet, c, r));
        }
        if !olds.is_empty() {
            self.record(Undo::Cells(olds));
            self.recalc_from(&changed);
        }
    }

    /// The filled block around a cell (as Excel's "current region"): grows while
    /// any cell just outside its edges is filled.
    pub fn region(&self, sheet: usize, col: u32, row: u32) -> (u32, u32, u32, u32) {
        let filled = |c: u32, r: u32| self.cell(sheet, c, r).is_some_and(|x| !x.value.is_empty() || x.formula.is_some());
        let (mut c0, mut r0, mut c1, mut r1) = (col, row, col, row);
        loop {
            let mut grew = false;
            if r0 > 0 && (c0.saturating_sub(1)..=c1 + 1).any(|c| filled(c, r0 - 1)) {
                r0 -= 1;
                grew = true;
            }
            if r1 < formula::MAX_ROW && (c0.saturating_sub(1)..=c1 + 1).any(|c| filled(c, r1 + 1)) {
                r1 += 1;
                grew = true;
            }
            if c0 > 0 && (r0..=r1).any(|r| filled(c0 - 1, r)) {
                c0 -= 1;
                grew = true;
            }
            if c1 < formula::MAX_COL && (r0..=r1).any(|r| filled(c1 + 1, r)) {
                c1 += 1;
                grew = true;
            }
            if !grew || (r1 - r0) > 1_000_000 {
                return (c0, r0, c1, r1);
            }
        }
    }

    /// Whether the first row of a block looks like a header: bold, or all text
    /// while some column below it holds something else (numbers, dates…).
    pub fn looks_like_header(&self, sheet: usize, (c0, r0, c1, r1): (u32, u32, u32, u32)) -> bool {
        if r1 <= r0 {
            return false;
        }
        let first: Vec<Option<&Cell>> = (c0..=c1).map(|c| self.cell(sheet, c, r0)).collect();
        if first.iter().all(|x| x.is_none()) {
            return false;
        }
        let bold = first.iter().flatten().all(|x| self.style_of(x).bold);
        let all_text = first.iter().flatten().all(|x| matches!(x.value, Value::Text(_)));
        let other_below = (c0..=c1).any(|c| (r0 + 1..=r1.min(r0 + 20)).filter_map(|r| self.cell(sheet, c, r)).any(|x| !matches!(x.value, Value::Text(_) | Value::Empty)));
        bold || (all_text && other_below)
    }

    /// Sorts the rows of a block by one column (empty cells last); formulas in
    /// moved rows move along.
    pub fn sort_rows(&mut self, sheet: usize, (c0, r0, c1, r1): (u32, u32, u32, u32), key_col: u32, descending: bool) {
        if r1 <= r0 || (r1 - r0) as u64 * (c1 - c0 + 1) as u64 > 2_000_000 {
            return;
        }
        let key = |r: u32| self.cell(sheet, key_col, r).map(|x| x.value.clone()).unwrap_or(Value::Empty);
        let mut order: Vec<(u32, Value)> = (r0..=r1).map(|r| (r, key(r))).collect();
        order.sort_by(|(_, a), (_, b)| {
            use std::cmp::Ordering::*;
            match (a.is_empty(), b.is_empty()) {
                (true, true) => Equal,
                (true, false) => Greater,
                (false, true) => Less,
                _ => {
                    let o = sort_compare(a, b);
                    if descending { o.reverse() } else { o }
                }
            }
        });
        if order.iter().enumerate().all(|(i, (r, _))| *r == r0 + i as u32) {
            return; // already in order
        }
        let rows: HashMap<u32, Vec<Option<Cell>>> = (r0..=r1).map(|r| (r, (c0..=c1).map(|c| self.cell(sheet, c, r).cloned()).collect())).collect();
        let mut olds = Vec::new();
        let mut changed = Vec::new();
        for (i, (from, _)) in order.iter().enumerate() {
            let to = r0 + i as u32;
            for (j, cell) in rows[from].iter().enumerate() {
                let c = c0 + j as u32;
                olds.push((sheet, (to, c), self.cell(sheet, c, to).cloned()));
                let moved = cell.clone().map(|mut x| {
                    if let Some(Formula::Parsed(e)) = &x.formula {
                        x.formula = Some(Formula::Parsed(Rc::new(formula::shift(e, 0, to as i64 - *from as i64))));
                    }
                    x
                });
                match moved {
                    Some(x) => self.put(sheet, c, to, x),
                    None => {
                        if self.sheets[sheet].cells.remove(&(to, c)).is_some_and(|x| x.formula.is_some()) {
                            self.deps = None;
                        }
                    }
                }
                changed.push((sheet, c, to));
            }
        }
        self.record(Undo::Cells(olds));
        self.recalc_from(&changed);
    }

    /// Freezes the columns left of and the rows above a cell (0, 0 = none).
    pub fn set_frozen(&mut self, sheet: usize, cols: u32, rows: u32) {
        self.sheets[sheet].frozen = (cols.min(100), rows.min(1000));
        self.dirty = true;
    }

    pub fn set_col_width(&mut self, sheet: usize, col: u32, w: f32) {
        let old = self.sheets[sheet].col_widths.get(&col).copied();
        self.record(Undo::Width(sheet, col, old));
        self.sheets[sheet].col_widths.insert(col, w.clamp(16.0, 1200.0));
    }

    fn sheets_step(&mut self) {
        self.deps = None;
        let snapshot = self.sheets.clone();
        self.record(Undo::Sheets(snapshot));
    }

    pub fn add_sheet(&mut self) -> usize {
        self.sheets_step();
        let name = (1..).map(sheet_name).find(|n| self.sheet_index(n).is_none()).expect("a free name");
        self.sheets.push(Sheet::new(name));
        self.sheets.len() - 1
    }

    /// Renames a sheet and the references to it in every formula.
    pub fn rename_sheet(&mut self, i: usize, name: &str) -> Result<(), &'static str> {
        let name = name.trim();
        if name.is_empty() || name.len() > 31 || name.contains(['[', ']', ':', '*', '?', '/', '\\']) {
            return Err(t("A munkalap neve 1–31 karakter, [ ] : * ? / \\ nélkül."));
        }
        if self.sheet_index(name).is_some_and(|j| j != i) {
            return Err(t("Már van ilyen nevű munkalap."));
        }
        let old = self.sheets[i].name.clone();
        self.sheets_step();
        for s in &mut self.sheets {
            for c in s.cells.values_mut() {
                if let Some(Formula::Parsed(e)) = &c.formula {
                    let mut e2 = (**e).clone();
                    if rename_refs(&mut e2, &old, name) {
                        c.formula = Some(Formula::Parsed(Rc::new(e2)));
                    }
                }
            }
        }
        self.sheets[i].name = name.to_string();
        self.deps = None;
        Ok(())
    }

    pub fn delete_sheet(&mut self, i: usize) {
        if self.sheets.len() > 1 && i < self.sheets.len() {
            self.sheets_step();
            self.sheets.remove(i);
            self.recalc_all();
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    fn apply(&mut self, step: Undo) -> Undo {
        self.deps = None;
        match step {
            Undo::Cells(cells) => {
                let mut back = Vec::new();
                let mut changed = Vec::new();
                for (s, (r, c), cell) in cells.into_iter().rev() {
                    back.push((s, (r, c), self.cell(s, c, r).cloned()));
                    match cell {
                        Some(cell) => {
                            self.sheets[s].cells.insert((r, c), cell);
                        }
                        None => {
                            self.sheets[s].cells.remove(&(r, c));
                        }
                    }
                    changed.push((s, c, r));
                }
                self.recalc_from(&changed);
                Undo::Cells(back)
            }
            Undo::Width(s, c, w) => {
                let cur = self.sheets[s].col_widths.get(&c).copied();
                match w {
                    Some(w) => self.sheets[s].col_widths.insert(c, w),
                    None => self.sheets[s].col_widths.remove(&c),
                };
                Undo::Width(s, c, cur)
            }
            Undo::Sheets(sheets) => {
                let cur = std::mem::replace(&mut self.sheets, sheets);
                self.recalc_all();
                Undo::Sheets(cur)
            }
        }
    }

    pub fn undo(&mut self) {
        if let Some(step) = self.undo.pop() {
            let back = self.apply(step);
            self.redo.push(back);
            self.dirty = true;
        }
    }

    pub fn redo(&mut self) {
        if let Some(step) = self.redo.pop() {
            let back = self.apply(step);
            self.undo.push(back);
            self.dirty = true;
        }
    }

    // --- recalculation --------------------------------------------------------

    /// Recalculates every formula (after loading).
    pub fn recalc_all(&mut self) {
        let all: Vec<(usize, u32, u32)> = self
            .sheets
            .iter()
            .enumerate()
            .flat_map(|(s, sh)| sh.cells.iter().filter(|(_, c)| matches!(c.formula, Some(Formula::Parsed(_)))).map(move |((r, c), _)| (s, *c, *r)))
            .collect();
        self.recalc(all.into_iter().collect());
    }

    fn build_deps(&self) -> Deps {
        let mut d = Deps::default();
        for (s, sh) in self.sheets.iter().enumerate() {
            for ((r, c), cell) in &sh.cells {
                let Some(Formula::Parsed(e)) = &cell.formula else { continue };
                let mut refs = Vec::new();
                collect_refs(e, &mut refs);
                let me = (s, *c, *r);
                for (sheet, c0, r0, c1, r1) in refs {
                    let Some(rs) = sheet.map_or(Some(s), |n| self.sheet_index(&n)) else { continue };
                    let size = (c1 - c0 + 1) as u64 * (r1 - r0 + 1) as u64;
                    if size <= SMALL_RANGE {
                        for rr in r0..=r1 {
                            for cc in c0..=c1 {
                                d.point.entry((rs, cc, rr)).or_default().push(me);
                            }
                        }
                    } else {
                        d.ranges.push((rs, c0, r0, c1, r1, me));
                    }
                }
            }
        }
        d
    }

    /// Recalculates the formulas that depend (directly or not) on the changed cells.
    pub fn recalc_from(&mut self, changed: &[(usize, u32, u32)]) {
        let deps = match self.deps.take() {
            Some(d) => d,
            None => self.build_deps(),
        };
        let mut dirty: HashSet<(usize, u32, u32)> = changed.iter().copied().filter(|&(s, c, r)| matches!(self.cell(s, c, r).and_then(|x| x.formula.as_ref()), Some(Formula::Parsed(_)))).collect();
        let mut queue: Vec<(usize, u32, u32)> = changed.to_vec();
        while let Some((s, c, r)) = queue.pop() {
            if let Some(readers) = deps.point.get(&(s, c, r)) {
                for f in readers {
                    if dirty.insert(*f) {
                        queue.push(*f);
                    }
                }
            }
            for &(rs, c0, r0, c1, r1, f) in &deps.ranges {
                if rs == s && c >= c0 && c <= c1 && r >= r0 && r <= r1 && dirty.insert(f) {
                    queue.push(f);
                }
            }
        }
        self.deps = Some(deps);
        self.recalc(dirty);
    }

    fn recalc(&mut self, dirty: HashSet<(usize, u32, u32)>) {
        if dirty.is_empty() {
            return;
        }
        let names: Vec<String> = self.sheets.iter().map(|s| s.name.to_lowercase()).collect();
        let mut order: Vec<(usize, u32, u32)> = dirty.iter().copied().collect();
        // Top to bottom, so chains that read upwards stay shallow.
        order.sort_by_key(|&(s, c, r)| (s, r, c));
        let mut rc = Recalc { sheets: &mut self.sheets, names, state: dirty.into_iter().map(|k| (k, State::Pending)).collect(), current: Vec::new(), now: self.now };
        for (s, c, r) in order {
            rc.compute(s, c, r);
        }
    }
}

/// Sort order of values: numbers, then text (in the interface language's alphabetical order), then booleans, then errors.
fn sort_compare(a: &Value, b: &Value) -> std::cmp::Ordering {
    let rank = |v: &Value| match v {
        Value::Num(_) => 0,
        Value::Text(_) => 1,
        Value::Bool(_) => 2,
        Value::Err(_) => 3,
        Value::Empty => 4,
    };
    match (a, b) {
        (Value::Num(x), Value::Num(y)) => x.partial_cmp(y).unwrap_or(std::cmp::Ordering::Equal),
        (Value::Text(x), Value::Text(y)) => crate::collate::compare_in(fluxos_egui::i18n::lang(), x, y),
        (Value::Bool(x), Value::Bool(y)) => x.cmp(y),
        _ => rank(a).cmp(&rank(b)),
    }
}

/// "Tétel 9" + 1 → "Tétel 10"; "Q007" + 2 → "Q009"; text without a trailing number repeats.
fn count_on(text: &str, by: i64) -> String {
    let digits = text.chars().rev().take_while(|c| c.is_ascii_digit()).count();
    if digits == 0 || digits > 15 {
        return text.to_string();
    }
    let (head, num) = text.split_at(text.len() - digits);
    let n: i64 = num.parse().unwrap_or(0);
    let next = (n + by).max(0);
    format!("{head}{next:0width$}", width = digits)
}

/// Every reference in a formula: (sheet name or None, c0, r0, c1, r1).
fn collect_refs(e: &Expr, out: &mut Vec<(Option<String>, u32, u32, u32, u32)>) {
    match e {
        Expr::Ref(r) => out.push((r.sheet.clone(), r.col, r.row, r.col, r.row)),
        Expr::Range(a, b) => out.push((a.sheet.clone(), a.col.min(b.col), a.row.min(b.row), a.col.max(b.col), a.row.max(b.row))),
        Expr::Neg(x) | Expr::Percent(x) | Expr::Paren(x) => collect_refs(x, out),
        Expr::Bin(_, a, b) => {
            collect_refs(a, out);
            collect_refs(b, out);
        }
        Expr::Func(_, args) => args.iter().for_each(|a| collect_refs(a, out)),
        _ => {}
    }
}

fn rename_refs(e: &mut Expr, old: &str, new: &str) -> bool {
    let fix = |r: &mut CellRef| match &r.sheet {
        Some(s) if s.to_lowercase() == old.to_lowercase() => {
            r.sheet = Some(new.to_string());
            true
        }
        _ => false,
    };
    match e {
        Expr::Ref(r) => fix(r),
        Expr::Range(a, b) => fix(a) | fix(b),
        Expr::Neg(x) | Expr::Percent(x) | Expr::Paren(x) => rename_refs(x, old, new),
        Expr::Bin(_, a, b) => rename_refs(a, old, new) | rename_refs(b, old, new),
        Expr::Func(_, args) => args.iter_mut().fold(false, |acc, a| rename_refs(a, old, new) | acc),
        _ => false,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    Pending,
    InProgress,
}

struct Recalc<'a> {
    sheets: &'a mut Vec<Sheet>,
    names: Vec<String>,
    state: HashMap<(usize, u32, u32), State>,
    current: Vec<usize>,
    now: f64,
}

impl Recalc<'_> {
    fn compute(&mut self, s: usize, c: u32, r: u32) -> Value {
        match self.state.get(&(s, c, r)) {
            None => return self.sheets[s].cells.get(&(r, c)).map(|x| x.value.clone()).unwrap_or(Value::Empty),
            Some(State::InProgress) => return Value::Err(ErrKind::Circ),
            Some(State::Pending) => {}
        }
        let expr = match self.sheets[s].cells.get(&(r, c)).and_then(|x| x.formula.clone()) {
            Some(Formula::Parsed(e)) => e,
            _ => {
                self.state.remove(&(s, c, r));
                return self.sheets[s].cells.get(&(r, c)).map(|x| x.value.clone()).unwrap_or(Value::Empty);
            }
        };
        self.state.insert((s, c, r), State::InProgress);
        self.current.push(s);
        let v = Evaluator { ctx: self }.eval(&expr);
        self.current.pop();
        // A cell inside a cycle is an error itself.
        let v = if matches!(v, Value::Err(ErrKind::Circ)) { Value::Err(ErrKind::Circ) } else { v };
        if let Some(cell) = self.sheets[s].cells.get_mut(&(r, c)) {
            cell.value = v.clone();
        }
        self.state.remove(&(s, c, r));
        v
    }
}

impl Context for Recalc<'_> {
    fn cell(&mut self, sheet: Option<&str>, col: u32, row: u32) -> Value {
        let s = match sheet {
            None => *self.current.last().unwrap_or(&0),
            Some(n) => match self.names.iter().position(|x| *x == n.to_lowercase()) {
                Some(i) => i,
                None => return Value::Err(ErrKind::Ref),
            },
        };
        self.compute(s, col, row)
    }
    fn now(&self) -> f64 {
        self.now
    }
}

/// The formula of a cell in the file form (for saving).
pub fn formula_file_text(f: &Formula) -> String {
    match f {
        Formula::Parsed(e) => formula::print(e, &FILE),
        Formula::Raw(s) => s.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formula::HU;

    fn book() -> Workbook {
        let mut b = Workbook::new();
        for (r, v) in ["10", "20", "30"].iter().enumerate() {
            b.set_input(0, 0, r as u32, v, &HU).unwrap();
        }
        b.set_input(0, 0, 3, "=SZUM(A1:A3)", &HU).unwrap();
        b.set_input(0, 1, 3, "=A4*2", &HU).unwrap();
        b
    }

    #[test]
    fn new_sheets_and_sorting_follow_the_language() {
        fluxos_egui::i18n::register(&crate::CATALOGS);
        fluxos_egui::i18n::set_lang(fluxos_egui::i18n::Lang::De);
        let mut b = Workbook::new();
        b.add_sheet();
        assert_eq!(b.sheets.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["Tabelle1", "Tabelle2"]);
        fluxos_egui::i18n::set_lang(fluxos_egui::i18n::Lang::Hu);
        assert_eq!(Workbook::new().sheets[0].name, "Munka1");
    }

    #[test]
    fn formulas_follow_their_inputs() {
        let mut b = book();
        assert_eq!(b.display(0, 0, 3, &HU), "60");
        assert_eq!(b.display(0, 1, 3, &HU), "120");
        b.set_input(0, 0, 0, "15,5", &HU).unwrap();
        assert_eq!(b.display(0, 0, 3, &HU), "65,5");
        assert_eq!(b.display(0, 1, 3, &HU), "131", "transitive dependents too");
        assert_eq!(b.input_text(0, 0, 3, &HU), "=SZUM(A1:A3)");
        assert!(b.set_input(0, 2, 0, "=SZUM(", &HU).is_err());
        assert!(b.cell(0, 2, 0).is_none(), "a bad formula changes nothing");
    }

    #[test]
    fn cycles_and_cross_sheet() {
        let mut b = book();
        b.set_input(0, 2, 0, "=C2+1", &HU).unwrap();
        b.set_input(0, 2, 1, "=C1+1", &HU).unwrap();
        assert_eq!(b.display(0, 2, 0, &HU), "#KÖR!");
        assert_eq!(b.display(0, 2, 1, &HU), "#KÖR!");
        let s2 = b.add_sheet();
        b.set_input(s2, 0, 0, "=Munka1!A4+1", &HU).unwrap();
        assert_eq!(b.display(s2, 0, 0, &HU), "61");
        b.set_input(0, 0, 1, "21", &HU).unwrap();
        assert_eq!(b.display(s2, 0, 0, &HU), "62", "other sheets update too");
        b.rename_sheet(0, "Bevétel").unwrap();
        assert_eq!(b.input_text(s2, 0, 0, &HU), "=Bevétel!A4+1", "references follow the rename");
        assert_eq!(b.display(s2, 0, 0, &HU), "62");
        assert!(b.rename_sheet(s2, "bevétel").is_err());
        b.delete_sheet(0);
        assert_eq!(b.display(0, 0, 0, &HU), "#HIV!");
        b.undo();
        assert_eq!(b.sheets.len(), 2);
        assert_eq!(b.display(1, 0, 0, &HU), "62");
    }

    #[test]
    fn undo_redo_and_styles() {
        let mut b = book();
        b.set_input(0, 0, 0, "100", &HU).unwrap();
        b.undo();
        assert_eq!(b.display(0, 0, 3, &HU), "60");
        b.redo();
        assert_eq!(b.display(0, 0, 3, &HU), "150");
        b.restyle(0, 0, 0, 1, 3, |s| s.bold = true);
        assert!(b.style_of(b.cell(0, 1, 3).unwrap()).bold);
        assert_eq!(b.styles.len(), 2, "styles are shared");
        b.undo();
        assert!(!b.style_of(b.cell(0, 1, 3).unwrap()).bold);
        b.set_input(0, 3, 0, "12,5%", &HU).unwrap();
        assert_eq!(b.display(0, 3, 0, &HU), "12,5%");
        assert_eq!(b.input_text(0, 3, 0, &HU), "12,5%");
        b.set_input(0, 3, 1, "'123", &HU).unwrap();
        assert_eq!(b.input_text(0, 3, 1, &HU), "'123", "text that looks like a number keeps its apostrophe");
        b.set_input(0, 3, 1, "'0123", &HU).unwrap();
        assert_eq!(b.input_text(0, 3, 1, &HU), "0123", "a code with a leading zero is text anyway: no apostrophe needed");
        b.clear(0, 0, 0, 0, 2);
        assert_eq!(b.display(0, 0, 3, &HU), "0");
    }

    #[test]
    fn paste_block() {
        let mut b = Workbook::new();
        let rows = vec![vec!["Név".to_string(), "Összeg".into()], vec!["A".into(), "1 000".into()], vec!["B".into(), "=C3*2".into()]];
        b.paste(0, 1, 1, &rows, &HU);
        assert_eq!(b.display(0, 2, 3, &HU), "2000");
        b.undo();
        assert!(b.sheets[0].cells.is_empty());
    }

    #[test]
    fn copy_paste_moves_formulas() {
        let mut b = book();
        let clip = b.copy_block(0, 0, 3, 1, 3); // A4:B4 = SZUM(A1:A3), A4*2
        b.set_input(0, 2, 0, "1", &HU).unwrap();
        b.set_input(0, 2, 1, "2", &HU).unwrap();
        b.paste_block(0, 2, 3, &clip); // to C4:D4
        assert_eq!(b.input_text(0, 2, 3, &HU), "=SZUM(C1:C3)");
        assert_eq!(b.input_text(0, 3, 3, &HU), "=C4*2");
        assert_eq!(b.display(0, 3, 3, &HU), "6");
        assert_eq!(b.stats(0, 0, 0, 3, 3), (10.0 + 20.0 + 30.0 + 60.0 + 120.0 + 1.0 + 2.0 + 3.0 + 6.0, 9, 9));
        b.undo();
        assert!(b.cell(0, 2, 3).is_none());
    }

    #[test]
    fn fill_series_formulas_and_text() {
        let mut b = Workbook::new();
        b.paste(0, 0, 0, &[vec!["1".into(), "Tétel 9".into(), "=A1*2".into(), "2026.12.30.".into(), "x".into()], vec!["3".into(), "".into(), "".into(), "".into(), "".into()]], &HU);
        b.fill(0, (0, 0, 0, 1), Dir::Down, 3); // 1, 3 → 5, 7, 9
        assert_eq!((b.display(0, 0, 2, &HU), b.display(0, 0, 4, &HU)), ("5".into(), "9".into()));
        b.fill(0, (1, 0, 4, 0), Dir::Down, 1); // single cells of each kind
        assert_eq!(b.display(0, 1, 1, &HU), "Tétel 10", "trailing number counts on");
        assert_eq!(b.input_text(0, 2, 1, &HU), "=A2*2", "formulas move along");
        assert_eq!(b.display(0, 2, 1, &HU), "6");
        assert_eq!(b.display(0, 3, 1, &HU), "2026. 12. 31.", "dates step by a day");
        assert_eq!(b.display(0, 4, 1, &HU), "x", "plain text repeats");
        b.fill(0, (0, 0, 0, 0), Dir::Right, 2);
        assert_eq!(b.display(0, 1, 0, &HU), "1", "a single number is copied");
        b.undo();
        assert_eq!(b.display(0, 1, 0, &HU), "Tétel 9");
        b.fill(0, (0, 0, 0, 1), Dir::Up, 1); // nothing above row 1
        assert_eq!(count_on("Q007", 2), "Q009");
    }

    #[test]
    fn sort_hungarian_with_header_and_formulas() {
        let mut b = Workbook::new();
        let rows: Vec<Vec<String>> = [["Név", "Pont", "Dupla"], ["Szabó", "3", "=B2*2"], ["Csonka", "1", "=B3*2"], ["Cukor", "2", "=B4*2"], ["", "", ""], ["Ábel", "5", "=B6*2"]]
            .iter()
            .map(|r| r.iter().map(|s| s.to_string()).collect())
            .collect();
        b.paste(0, 0, 0, &rows, &HU);
        assert_eq!(b.region(0, 1, 2), (0, 0, 2, 3), "the block stops at the empty row");
        assert!(b.looks_like_header(0, (0, 0, 2, 3)));
        b.sort_rows(0, (0, 1, 2, 3), 0, false);
        let col = |b: &Workbook, c| (1..4).map(|r| b.display(0, c, r, &HU)).collect::<Vec<_>>();
        assert_eq!(col(&b, 0), vec!["Cukor", "Csonka", "Szabó"], "cs after c");
        assert_eq!(col(&b, 2), vec!["4", "2", "6"], "formulas move with their rows");
        assert_eq!(b.input_text(0, 2, 1, &HU), "=B2*2");
        b.sort_rows(0, (0, 1, 2, 3), 1, true);
        assert_eq!(col(&b, 1), vec!["3", "2", "1"]);
        b.undo();
        assert_eq!(col(&b, 0), vec!["Cukor", "Csonka", "Szabó"]);
        assert_eq!(b.display(0, 0, 5, &HU), "Ábel", "outside the block: untouched");
    }

    #[test]
    fn dependency_index_follows_changes() {
        let mut b = book();
        b.set_input(0, 0, 0, "11", &HU).unwrap(); // builds the index
        b.set_input(0, 2, 0, "=A1+B4", &HU).unwrap(); // a new formula: index rebuilt
        b.set_input(0, 0, 1, "21", &HU).unwrap();
        assert_eq!(b.display(0, 2, 0, &HU), "135", "A1 + B4 = 11 + (11+21+30)*2");
        // Big ranges go through the range list.
        b.set_input(0, 4, 0, "=SZUM(A1:A5000)", &HU).unwrap();
        b.set_input(0, 0, 4000, "1000", &HU).unwrap();
        assert_eq!(b.display(0, 4, 0, &HU), "1124", "A1:A4 (11+21+30+62) + A4001");
    }

    #[test]
    fn long_chain_stays_shallow() {
        let mut b = Workbook::new();
        b.set_input(0, 0, 0, "1", &HU).unwrap();
        for r in 1..1000 {
            b.set_input(0, 0, r, &format!("=A{}+1", r), &HU).unwrap();
        }
        b.set_input(0, 0, 0, "2", &HU).unwrap();
        assert_eq!(b.display(0, 0, 999, &HU), "1001");
    }
}
