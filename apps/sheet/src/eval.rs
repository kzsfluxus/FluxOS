//! Formula evaluation: values, coercion rules (as in spreadsheets) and the
//! built-in functions.

use crate::formula::{BinOp, CellRef, ErrKind, Expr};

#[derive(Debug, Clone, PartialEq, Default)]
pub enum Value {
    #[default]
    Empty,
    Num(f64),
    Text(String),
    Bool(bool),
    Err(ErrKind),
}

impl Value {
    pub fn is_empty(&self) -> bool {
        matches!(self, Value::Empty)
    }
}

/// What a formula can read: other cells, and the clock.
pub trait Context {
    /// The value of a cell (`sheet` None = the formula's own sheet).
    /// Unknown sheet: `Err(Ref)`.
    fn cell(&mut self, sheet: Option<&str>, col: u32, row: u32) -> Value;
    /// Today as a date serial and the time as a fraction of a day.
    fn now(&self) -> f64;
}

/// Excel's date serial: days since 1899-12-30 (correct from 1900-03-01 on).
pub fn date_serial(y: i32, m: u32, d: u32) -> f64 {
    days_from_civil(y, m, d) as f64 - days_from_civil(1899, 12, 30) as f64
}

pub fn civil_from_serial(serial: f64) -> (i32, u32, u32) {
    civil_from_days(serial.floor() as i64 + days_from_civil(1899, 12, 30))
}

fn days_from_civil(y: i32, m: u32, d: u32) -> i64 {
    let y = y as i64 - if m <= 2 { 1 } else { 0 };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let m = m as i64;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d as i64 - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}

fn civil_from_days(z: i64) -> (i32, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    ((yoe + era * 400 + if m <= 2 { 1 } else { 0 }) as i32, m, d)
}

/// An evaluated argument: a single value or a block of cells.
enum Arg {
    Val(Value),
    Range(Vec<Value>, usize), // values row by row, width
}

impl Arg {
    fn scalar(self) -> Value {
        match self {
            Arg::Val(v) => v,
            // A range used as a single value: its first cell (simplified implicit intersection).
            Arg::Range(v, _) => v.into_iter().next().unwrap_or(Value::Empty),
        }
    }
}

type R<T> = Result<T, ErrKind>;

fn to_num(v: &Value) -> R<f64> {
    match v {
        Value::Empty => Ok(0.0),
        Value::Num(n) => Ok(*n),
        Value::Bool(b) => Ok(*b as i32 as f64),
        Value::Text(t) => parse_number_text(t).ok_or(ErrKind::Value),
        Value::Err(e) => Err(*e),
    }
}

/// A number inside text (both "3.5" and "3,5" are accepted).
pub fn parse_number_text(t: &str) -> Option<f64> {
    let t = t.trim().replace(['\u{a0}', ' '], "");
    if t.is_empty() {
        return None;
    }
    t.parse().ok().or_else(|| t.replace(',', ".").parse().ok())
}

fn to_text(v: &Value) -> R<String> {
    match v {
        Value::Empty => Ok(String::new()),
        Value::Num(n) => Ok(crate::formula::fmt_general(*n)),
        Value::Text(t) => Ok(t.clone()),
        Value::Bool(b) => Ok(if *b { "TRUE" } else { "FALSE" }.into()),
        Value::Err(e) => Err(*e),
    }
}

fn to_bool(v: &Value) -> R<bool> {
    match v {
        Value::Empty => Ok(false),
        Value::Num(n) => Ok(*n != 0.0),
        Value::Bool(b) => Ok(*b),
        Value::Text(t) => match t.to_uppercase().as_str() {
            "TRUE" | "IGAZ" => Ok(true),
            "FALSE" | "HAMIS" => Ok(false),
            _ => Err(ErrKind::Value),
        },
        Value::Err(e) => Err(*e),
    }
}

/// Spreadsheet ordering: numbers < text < booleans; text compares case-insensitively.
fn compare(a: &Value, b: &Value) -> R<std::cmp::Ordering> {
    use std::cmp::Ordering;
    let rank = |v: &Value| match v {
        Value::Num(_) | Value::Empty => 0,
        Value::Text(_) => 1,
        Value::Bool(_) => 2,
        Value::Err(_) => 3,
    };
    if let Value::Err(e) = a {
        return Err(*e);
    }
    if let Value::Err(e) = b {
        return Err(*e);
    }
    // Empty compares as 0 with numbers and as "" with text.
    match (a, b) {
        (Value::Empty, Value::Text(t)) => return Ok(if t.is_empty() { Ordering::Equal } else { Ordering::Less }),
        (Value::Text(t), Value::Empty) => return Ok(if t.is_empty() { Ordering::Equal } else { Ordering::Greater }),
        _ => {}
    }
    let (ra, rb) = (rank(a), rank(b));
    if ra != rb {
        return Ok(ra.cmp(&rb));
    }
    Ok(match (a, b) {
        (Value::Text(x), Value::Text(y)) => x.to_lowercase().cmp(&y.to_lowercase()),
        (Value::Bool(x), Value::Bool(y)) => x.cmp(y),
        _ => to_num(a)?.partial_cmp(&to_num(b)?).unwrap_or(Ordering::Equal),
    })
}

pub struct Evaluator<'a, C: Context> {
    pub ctx: &'a mut C,
}

impl<C: Context> Evaluator<'_, C> {
    pub fn eval(&mut self, e: &Expr) -> Value {
        match self.arg(e) {
            Ok(a) => a.scalar(),
            Err(k) => Value::Err(k),
        }
    }

    fn cell(&mut self, r: &CellRef) -> Value {
        self.ctx.cell(r.sheet.as_deref(), r.col, r.row)
    }

    fn arg(&mut self, e: &Expr) -> R<Arg> {
        Ok(match e {
            Expr::Range(a, b) => {
                let (c0, c1) = (a.col.min(b.col), a.col.max(b.col));
                let (r0, r1) = (a.row.min(b.row), a.row.max(b.row));
                let cells = (r1 - r0 + 1) as u64 * (c1 - c0 + 1) as u64;
                if cells > 5_000_000 {
                    return Err(ErrKind::Num); // whole-column ranges over huge sheets: refuse
                }
                let mut v = Vec::with_capacity(cells as usize);
                for row in r0..=r1 {
                    for col in c0..=c1 {
                        v.push(self.ctx.cell(a.sheet.as_deref(), col, row));
                    }
                }
                Arg::Range(v, (c1 - c0 + 1) as usize)
            }
            _ => Arg::Val(self.value(e)?),
        })
    }

    fn value(&mut self, e: &Expr) -> R<Value> {
        Ok(match e {
            Expr::Num(n) => Value::Num(*n),
            Expr::Text(t) => Value::Text(t.clone()),
            Expr::Bool(b) => Value::Bool(*b),
            Expr::Err(k) => Value::Err(*k),
            Expr::Ref(r) => match self.cell(r) {
                Value::Err(k) => return Err(k),
                v => v,
            },
            Expr::Range(..) => self.arg(e)?.scalar(),
            Expr::Paren(x) => self.value(x)?,
            Expr::Neg(x) => Value::Num(-to_num(&self.value(x)?)?),
            Expr::Percent(x) => Value::Num(to_num(&self.value(x)?)? / 100.0),
            Expr::Bin(op, a, b) => {
                let (a, b) = (self.value(a)?, self.value(b)?);
                self.binary(*op, &a, &b)?
            }
            Expr::Func(name, args) => self.func(name, args)?,
        })
    }

    fn binary(&self, op: BinOp, a: &Value, b: &Value) -> R<Value> {
        use std::cmp::Ordering::*;
        let num = |f: fn(f64, f64) -> f64| -> R<Value> { Ok(Value::Num(f(to_num(a)?, to_num(b)?))) };
        let v = match op {
            BinOp::Add => num(|x, y| x + y)?,
            BinOp::Sub => num(|x, y| x - y)?,
            BinOp::Mul => num(|x, y| x * y)?,
            BinOp::Div => {
                let d = to_num(b)?;
                let n = to_num(a)?;
                if d == 0.0 {
                    return Err(ErrKind::Div0);
                }
                Value::Num(n / d)
            }
            BinOp::Pow => {
                let r = to_num(a)?.powf(to_num(b)?);
                if !r.is_finite() {
                    return Err(ErrKind::Num);
                }
                Value::Num(r)
            }
            BinOp::Concat => Value::Text(to_text(a)? + &to_text(b)?),
            BinOp::Eq => Value::Bool(compare(a, b)? == Equal),
            BinOp::Ne => Value::Bool(compare(a, b)? != Equal),
            BinOp::Lt => Value::Bool(compare(a, b)? == Less),
            BinOp::Le => Value::Bool(compare(a, b)? != Greater),
            BinOp::Gt => Value::Bool(compare(a, b)? == Greater),
            BinOp::Ge => Value::Bool(compare(a, b)? != Less),
        };
        if let Value::Num(n) = v {
            if !n.is_finite() {
                return Err(ErrKind::Num);
            }
        }
        Ok(v)
    }

    /// Numbers of the arguments: ranges skip text, booleans and blanks;
    /// direct arguments are coerced. Errors propagate.
    fn numbers(&mut self, args: &[Expr]) -> R<Vec<f64>> {
        let mut out = Vec::new();
        for a in args {
            match self.arg(a)? {
                Arg::Range(vals, _) => {
                    for v in vals {
                        match v {
                            Value::Num(n) => out.push(n),
                            Value::Err(e) => return Err(e),
                            _ => {}
                        }
                    }
                }
                Arg::Val(v) => out.push(to_num(&v)?),
            }
        }
        Ok(out)
    }

    fn n_args(args: &[Expr], min: usize, max: usize) -> R<()> {
        if args.len() < min || args.len() > max {
            return Err(ErrKind::Value);
        }
        Ok(())
    }

    fn num_arg(&mut self, e: &Expr) -> R<f64> {
        to_num(&self.value(e)?)
    }

    fn text_arg(&mut self, e: &Expr) -> R<String> {
        to_text(&self.value(e)?)
    }

    fn func(&mut self, name: &str, args: &[Expr]) -> R<Value> {
        let a = args;
        Ok(match name {
            "SUM" => Value::Num(self.numbers(a)?.iter().sum()),
            "PRODUCT" => Value::Num(self.numbers(a)?.iter().product()),
            "AVERAGE" => {
                let v = self.numbers(a)?;
                if v.is_empty() {
                    return Err(ErrKind::Div0);
                }
                Value::Num(v.iter().sum::<f64>() / v.len() as f64)
            }
            "MIN" => Value::Num(self.numbers(a)?.into_iter().reduce(f64::min).unwrap_or(0.0)),
            "MAX" => Value::Num(self.numbers(a)?.into_iter().reduce(f64::max).unwrap_or(0.0)),
            "COUNT" => {
                let mut n = 0;
                for x in a {
                    match self.arg(x) {
                        Ok(Arg::Range(vals, _)) => n += vals.iter().filter(|v| matches!(v, Value::Num(_))).count(),
                        Ok(Arg::Val(v)) => n += to_num(&v).is_ok() as usize,
                        Err(_) => {}
                    }
                }
                Value::Num(n as f64)
            }
            "COUNTA" => {
                let mut n = 0;
                for x in a {
                    match self.arg(x) {
                        Ok(Arg::Range(vals, _)) => n += vals.iter().filter(|v| !v.is_empty()).count(),
                        Ok(Arg::Val(v)) => n += !v.is_empty() as usize,
                        Err(_) => n += 1,
                    }
                }
                Value::Num(n as f64)
            }
            "ROUND" | "ROUNDUP" | "ROUNDDOWN" => {
                Self::n_args(a, 1, 2)?;
                let x = self.num_arg(&a[0])?;
                let d = if a.len() > 1 { self.num_arg(&a[1])?.trunc() } else { 0.0 };
                let f = 10f64.powf(d);
                let scaled = x * f;
                // Nudge past binary representation error (2.675 → 2.68).
                let nudged = scaled + scaled.signum() * scaled.abs() * 1e-12;
                let r = match name {
                    "ROUND" => nudged.round(),
                    "ROUNDUP" => if nudged >= 0.0 { (scaled - 1e-9).ceil() } else { (scaled + 1e-9).floor() },
                    _ => scaled.trunc(),
                };
                Value::Num(r / f)
            }
            "ABS" => {
                Self::n_args(a, 1, 1)?;
                Value::Num(self.num_arg(&a[0])?.abs())
            }
            "SQRT" => {
                Self::n_args(a, 1, 1)?;
                let x = self.num_arg(&a[0])?;
                if x < 0.0 {
                    return Err(ErrKind::Num);
                }
                Value::Num(x.sqrt())
            }
            "POWER" => {
                Self::n_args(a, 2, 2)?;
                let (x, y) = (Value::Num(self.num_arg(&a[0])?), Value::Num(self.num_arg(&a[1])?));
                self.binary(BinOp::Pow, &x, &y)?
            }
            "MOD" => {
                Self::n_args(a, 2, 2)?;
                let (x, y) = (self.num_arg(&a[0])?, self.num_arg(&a[1])?);
                if y == 0.0 {
                    return Err(ErrKind::Div0);
                }
                Value::Num(x - y * (x / y).floor()) // sign of the divisor, as in spreadsheets
            }
            "INT" => {
                Self::n_args(a, 1, 1)?;
                Value::Num(self.num_arg(&a[0])?.floor())
            }
            "TRUE" | "FALSE" => {
                Self::n_args(a, 0, 0)?;
                Value::Bool(name == "TRUE")
            }
            "PI" => {
                Self::n_args(a, 0, 0)?;
                Value::Num(std::f64::consts::PI)
            }
            "IF" => {
                Self::n_args(a, 1, 3)?;
                let c = to_bool(&self.value(&a[0])?)?;
                match (c, a.get(1), a.get(2)) {
                    (true, Some(x), _) => self.value(x)?,
                    (true, None, _) => Value::Bool(true),
                    (false, _, Some(y)) => self.value(y)?,
                    (false, _, None) => Value::Bool(false),
                }
            }
            "AND" | "OR" => {
                if a.is_empty() {
                    return Err(ErrKind::Value);
                }
                let mut vals = Vec::new();
                for x in a {
                    match self.arg(x)? {
                        Arg::Range(vs, _) => vals.extend(vs.into_iter().filter(|v| matches!(v, Value::Num(_) | Value::Bool(_) | Value::Err(_)))),
                        Arg::Val(v) => vals.push(v),
                    }
                }
                let bools = vals.iter().map(to_bool).collect::<R<Vec<bool>>>()?;
                Value::Bool(if name == "AND" { bools.iter().all(|b| *b) } else { bools.iter().any(|b| *b) })
            }
            "NOT" => {
                Self::n_args(a, 1, 1)?;
                Value::Bool(!to_bool(&self.value(&a[0])?)?)
            }
            "IFERROR" => {
                Self::n_args(a, 2, 2)?;
                match self.value(&a[0]) {
                    Ok(Value::Err(_)) | Err(_) => self.value(&a[1])?,
                    Ok(v) => v,
                }
            }
            "CONCATENATE" => {
                let mut s = String::new();
                for x in a {
                    s.push_str(&self.text_arg(x)?);
                }
                Value::Text(s)
            }
            "LEN" => {
                Self::n_args(a, 1, 1)?;
                Value::Num(self.text_arg(&a[0])?.chars().count() as f64)
            }
            "LEFT" | "RIGHT" => {
                Self::n_args(a, 1, 2)?;
                let t: Vec<char> = self.text_arg(&a[0])?.chars().collect();
                let n = if a.len() > 1 { self.num_arg(&a[1])? } else { 1.0 };
                if n < 0.0 {
                    return Err(ErrKind::Value);
                }
                let n = (n as usize).min(t.len());
                Value::Text(if name == "LEFT" { t[..n].iter().collect() } else { t[t.len() - n..].iter().collect() })
            }
            "MID" => {
                Self::n_args(a, 3, 3)?;
                let t: Vec<char> = self.text_arg(&a[0])?.chars().collect();
                let (start, n) = (self.num_arg(&a[1])?, self.num_arg(&a[2])?);
                if start < 1.0 || n < 0.0 {
                    return Err(ErrKind::Value);
                }
                let s = (start as usize - 1).min(t.len());
                let e = (s + n as usize).min(t.len());
                Value::Text(t[s..e].iter().collect())
            }
            "UPPER" => {
                Self::n_args(a, 1, 1)?;
                Value::Text(self.text_arg(&a[0])?.to_uppercase())
            }
            "LOWER" => {
                Self::n_args(a, 1, 1)?;
                Value::Text(self.text_arg(&a[0])?.to_lowercase())
            }
            "TRIM" => {
                Self::n_args(a, 1, 1)?;
                Value::Text(self.text_arg(&a[0])?.split_whitespace().collect::<Vec<_>>().join(" "))
            }
            "TODAY" => {
                Self::n_args(a, 0, 0)?;
                Value::Num(self.ctx.now().floor())
            }
            "NOW" => {
                Self::n_args(a, 0, 0)?;
                Value::Num(self.ctx.now())
            }
            "DATE" => {
                Self::n_args(a, 3, 3)?;
                let (y, m, d) = (self.num_arg(&a[0])?.trunc(), self.num_arg(&a[1])?.trunc(), self.num_arg(&a[2])?.trunc());
                // Months and days may overflow, as in spreadsheets: DATE(2026;13;1) = 2027-01-01.
                let months = y as i64 * 12 + m as i64 - 1;
                let (yy, mm) = (months.div_euclid(12) as i32, months.rem_euclid(12) as u32 + 1);
                let s = date_serial(yy, mm, 1) + d - 1.0;
                if s < 0.0 {
                    return Err(ErrKind::Num);
                }
                Value::Num(s)
            }
            "YEAR" | "MONTH" | "DAY" => {
                Self::n_args(a, 1, 1)?;
                let s = self.num_arg(&a[0])?;
                if s < 0.0 {
                    return Err(ErrKind::Num);
                }
                let (y, m, d) = civil_from_serial(s);
                Value::Num(match name {
                    "YEAR" => y as f64,
                    "MONTH" => m as f64,
                    _ => d as f64,
                })
            }
            "SUMIF" | "COUNTIF" => {
                Self::n_args(a, 2, if name == "SUMIF" { 3 } else { 2 })?;
                let Arg::Range(vals, w) = self.arg(&a[0])? else { return Err(ErrKind::Value) };
                let crit = Criterion::new(&self.value(&a[1])?);
                let sums = match a.get(2) {
                    Some(x) => match self.arg(x)? {
                        Arg::Range(v, _) => Some(v),
                        Arg::Val(_) => return Err(ErrKind::Value),
                    },
                    None => None,
                };
                let _ = w;
                let mut total = 0.0;
                let mut count = 0usize;
                for (i, v) in vals.iter().enumerate() {
                    if crit.matches(v) {
                        count += 1;
                        let target = match &sums {
                            Some(s) => s.get(i).cloned().unwrap_or(Value::Empty),
                            None => v.clone(),
                        };
                        if let Value::Num(n) = target {
                            total += n;
                        }
                    }
                }
                Value::Num(if name == "SUMIF" { total } else { count as f64 })
            }
            "VLOOKUP" => {
                Self::n_args(a, 3, 4)?;
                let key = self.value(&a[0])?;
                let Arg::Range(vals, w) = self.arg(&a[1])? else { return Err(ErrKind::Value) };
                let col = self.num_arg(&a[2])?.trunc() as usize;
                if col < 1 {
                    return Err(ErrKind::Value);
                }
                if col > w {
                    return Err(ErrKind::Ref);
                }
                let approx = match a.get(3) {
                    Some(x) => to_bool(&self.value(x)?)?,
                    None => true,
                };
                let rows = vals.len() / w.max(1);
                let first = |r: usize| &vals[r * w];
                let hit = if approx {
                    // Largest first-column value <= key (the column is assumed sorted).
                    let mut best = None;
                    for r in 0..rows {
                        match compare(first(r), &key) {
                            Ok(std::cmp::Ordering::Greater) => break,
                            Ok(_) if !first(r).is_empty() => best = Some(r),
                            _ => {}
                        }
                    }
                    best
                } else {
                    (0..rows).find(|&r| compare(first(r), &key) == Ok(std::cmp::Ordering::Equal))
                };
                match hit {
                    Some(r) => vals[r * w + col - 1].clone(),
                    None => return Err(ErrKind::NA),
                }
            }
            _ => return Err(ErrKind::Name),
        })
    }
}

/// A COUNTIF/SUMIF criterion: ">5", "<>x", "=alma", "al*", 5 …
struct Criterion {
    op: &'static str,
    value: Value,
}

impl Criterion {
    fn new(v: &Value) -> Self {
        let Value::Text(t) = v else { return Criterion { op: "=", value: v.clone() } };
        let (op, rest) = ["<>", "<=", ">=", "=", "<", ">"]
            .iter()
            .find_map(|op| t.strip_prefix(op).map(|r| (*op, r)))
            .unwrap_or(("=", t.as_str()));
        let value = match parse_number_text(rest) {
            Some(n) => Value::Num(n),
            None => Value::Text(rest.to_string()),
        };
        Criterion { op, value }
    }

    fn matches(&self, v: &Value) -> bool {
        use std::cmp::Ordering::*;
        if let (Value::Text(pat), "=" | "<>") = (&self.value, self.op) {
            let m = match v {
                Value::Text(t) => wildcard(&pat.to_lowercase(), &t.to_lowercase()),
                Value::Empty => pat.is_empty(),
                _ => false,
            };
            return if self.op == "=" { m } else { !m };
        }
        // Numeric criteria only match numbers.
        if matches!(self.value, Value::Num(_)) && !matches!(v, Value::Num(_)) {
            return self.op == "<>";
        }
        match compare(v, &self.value) {
            Ok(o) => match self.op {
                "=" => o == Equal,
                "<>" => o != Equal,
                "<" => o == Less,
                "<=" => o != Greater,
                ">" => o == Greater,
                _ => o != Less,
            },
            Err(_) => false,
        }
    }
}

/// `*` any run, `?` one character, `~` escapes.
fn wildcard(pat: &str, text: &str) -> bool {
    let p: Vec<char> = pat.chars().collect();
    let t: Vec<char> = text.chars().collect();
    fn go(p: &[char], t: &[char]) -> bool {
        match p.first() {
            None => t.is_empty(),
            Some('*') => (0..=t.len()).any(|k| go(&p[1..], &t[k..])),
            Some('?') => !t.is_empty() && go(&p[1..], &t[1..]),
            Some('~') if p.len() > 1 => t.first() == Some(&p[1]) && go(&p[2..], &t[1..]),
            Some(c) => t.first() == Some(c) && go(&p[1..], &t[1..]),
        }
    }
    go(&p, &t)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formula::{parse, HU};
    use std::collections::HashMap;

    /// A1..: a small grid for tests; sheet "Másik" has A1 = 100.
    struct Grid(HashMap<(u32, u32), Value>);
    impl Context for Grid {
        fn cell(&mut self, sheet: Option<&str>, col: u32, row: u32) -> Value {
            match sheet {
                None => self.0.get(&(col, row)).cloned().unwrap_or(Value::Empty),
                Some("Másik") if (col, row) == (0, 0) => Value::Num(100.0),
                Some("Másik") => Value::Empty,
                Some(_) => Value::Err(ErrKind::Ref),
            }
        }
        fn now(&self) -> f64 {
            date_serial(2026, 12, 11) + 0.5
        }
    }

    fn grid() -> Grid {
        use Value::*;
        let mut m = HashMap::new();
        // A: 10, 20, 30, "szöveg", IGAZ   B: alma, körte, alma, banán   C: 1, 2, 3, 4
        for (r, v) in [Num(10.0), Num(20.0), Num(30.0), Text("szöveg".into()), Bool(true)].into_iter().enumerate() {
            m.insert((0, r as u32), v);
        }
        for (r, v) in ["alma", "körte", "alma", "banán"].into_iter().enumerate() {
            m.insert((1, r as u32), Text(v.into()));
        }
        for r in 0..4 {
            m.insert((2, r), Num(r as f64 + 1.0));
        }
        Grid(m)
    }

    fn ev(src: &str) -> Value {
        let e = parse(src, &HU).unwrap_or_else(|err| panic!("{src}: {err}"));
        let mut g = grid();
        Evaluator { ctx: &mut g }.eval(&e)
    }

    fn num(src: &str) -> f64 {
        match ev(src) {
            Value::Num(n) => n,
            other => panic!("{src} = {other:?}"),
        }
    }

    #[test]
    fn arithmetic_and_coercion() {
        assert_eq!(num("1+2*3"), 7.0);
        assert_eq!(num("(1+2)*3"), 9.0);
        assert_eq!(num("2^3^2"), 64.0, "left-associative");
        assert_eq!(num("-2^2"), 4.0);
        assert_eq!(num("50%*A2"), 10.0);
        assert_eq!(num("\"3,5\"+1"), 4.5, "number in text");
        assert_eq!(num("IGAZ+1"), 2.0);
        assert_eq!(num("D9+1"), 1.0, "empty is 0");
        assert_eq!(ev("A4+1"), Value::Err(ErrKind::Value));
        assert_eq!(ev("1/0"), Value::Err(ErrKind::Div0));
        assert_eq!(ev("(1/0)+1"), Value::Err(ErrKind::Div0), "errors propagate");
        assert_eq!(ev("\"a\"&1&IGAZ"), Value::Text("a1TRUE".into()));
        assert_eq!(num("Másik!A1*2"), 200.0);
        assert_eq!(ev("Nincs!A1"), Value::Err(ErrKind::Ref));
        assert_eq!(ev("FOO(1)"), Value::Err(ErrKind::Name));
    }

    #[test]
    fn comparisons() {
        assert_eq!(ev("A1<A2"), Value::Bool(true));
        assert_eq!(ev("\"ALMA\"=B1"), Value::Bool(true), "case-insensitive");
        assert_eq!(ev("1<\"a\""), Value::Bool(true), "numbers before text");
        assert_eq!(ev("D9=\"\""), Value::Bool(true));
        assert_eq!(ev("D9=0"), Value::Bool(true));
    }

    #[test]
    fn aggregate_functions() {
        assert_eq!(num("SZUM(A1:A5)"), 60.0, "text and booleans in ranges are skipped");
        assert_eq!(num("SZUM(A1:A2;5;IGAZ)"), 36.0, "direct arguments are coerced");
        assert_eq!(num("ÁTLAG(A1:A3)"), 20.0);
        assert_eq!(ev("ÁTLAG(D1:D3)"), Value::Err(ErrKind::Div0));
        assert_eq!((num("MIN(A1:C4)"), num("MAX(A1:C4)")), (1.0, 30.0));
        assert_eq!(num("DARAB(A1:A5)"), 3.0);
        assert_eq!(num("DARAB2(A1:A9)"), 5.0);
        assert_eq!(num("SZORZAT(C1:C4)"), 24.0);
        assert_eq!(ev("SZUM(A1:A2;1/0)"), Value::Err(ErrKind::Div0), "errors inside SUM propagate");
    }

    #[test]
    fn math_functions() {
        assert_eq!(num("KEREKÍTÉS(2,675;2)"), 2.68);
        assert_eq!(num("KEREKÍTÉS(-2,5;0)"), -3.0, "away from zero");
        assert_eq!(num("KEREKÍTÉS(1234;-2)"), 1200.0);
        assert_eq!(num("KEREK.FEL(1,21;1)"), 1.3);
        assert_eq!(num("KEREK.LE(-1,29;1)"), -1.2);
        assert_eq!(num("MARADÉK(-7;3)"), 2.0, "sign of the divisor");
        assert_eq!(num("INT(-1,5)"), -2.0);
        assert_eq!(num("GYÖK(16)"), 4.0);
        assert_eq!(ev("GYÖK(-1)"), Value::Err(ErrKind::Num));
        assert_eq!(num("HATVÁNY(2;10)"), 1024.0);
        assert_eq!(num("ABS(-3)"), 3.0);
        assert!((num("PI()") - std::f64::consts::PI).abs() < 1e-15);
    }

    #[test]
    fn logic_and_text() {
        assert_eq!(ev("HA(A1>5;\"nagy\";\"kicsi\")"), Value::Text("nagy".into()));
        assert_eq!(ev("HA(HAMIS;1)"), Value::Bool(false));
        assert_eq!(ev("HA(IGAZ;1;1/0)"), Value::Num(1.0), "only the taken branch is evaluated");
        assert_eq!(ev("ÉS(A1>5;A2>5)"), Value::Bool(true));
        assert_eq!(ev("VAGY(A1>50;A5)"), Value::Bool(true));
        assert_eq!(ev("NEM(IGAZ)"), Value::Bool(false));
        assert_eq!(ev("IGAZ()"), Value::Bool(true), "the TRUE() function too");
        assert_eq!(ev("HAHIBA(1/0;\"hiba\")"), Value::Text("hiba".into()));
        assert_eq!(ev("ÖSSZEFŰZ(B1;\" és \";B2)"), Value::Text("alma és körte".into()));
        assert_eq!(num("HOSSZ(\"árvíztűrő\")"), 9.0);
        assert_eq!(ev("BAL(\"Diósd\";3)"), Value::Text("Dió".into()));
        assert_eq!(ev("JOBB(\"Diósd\";2)"), Value::Text("sd".into()));
        assert_eq!(ev("KÖZÉP(\"tükörfúrógép\";6;4)"), Value::Text("fúró".into()));
        assert_eq!(ev("NAGYBETŰS(\"őű\")"), Value::Text("ŐŰ".into()));
        assert_eq!(ev("KISBETŰ(\"ÁÉ\")"), Value::Text("áé".into()));
        assert_eq!(ev("KIMETSZ(\"  sok   szóköz \")"), Value::Text("sok szóköz".into()));
    }

    #[test]
    fn dates() {
        assert_eq!(date_serial(1900, 3, 1), 61.0, "Excel's serial (after its 1900 leap-year bug)");
        assert_eq!(date_serial(2026, 12, 11), 46367.0);
        assert_eq!(civil_from_serial(46367.0), (2026, 12, 11));
        assert_eq!(num("MA()"), 46367.0);
        assert_eq!(num("MOST()"), 46367.5);
        assert_eq!(num("DÁTUM(2026;13;1)"), date_serial(2027, 1, 1), "months overflow");
        assert_eq!(num("DÁTUM(2026;3;0)"), date_serial(2026, 2, 28), "day 0 is the day before");
        assert_eq!((num("ÉV(MA())"), num("HÓNAP(MA())"), num("NAP(MA())")), (2026.0, 12.0, 11.0));
    }

    #[test]
    fn conditional_and_lookup() {
        assert_eq!(num("DARABTELI(B1:B4;\"alma\")"), 2.0);
        assert_eq!(num("DARABTELI(B1:B4;\"*a*\")"), 3.0, "wildcards");
        assert_eq!(num("DARABTELI(A1:A5;\">15\")"), 2.0);
        assert_eq!(num("DARABTELI(A1:A5;\"<>10\")"), 4.0);
        assert_eq!(num("SZUMHA(B1:B4;\"alma\";C1:C4)"), 4.0);
        assert_eq!(num("SZUMHA(A1:A5;\">=20\")"), 50.0);
        assert_eq!(ev("FKERES(\"körte\";B1:C4;2;HAMIS)"), Value::Num(2.0));
        assert_eq!(ev("FKERES(\"szilva\";B1:C4;2;HAMIS)"), Value::Err(ErrKind::NA));
        assert_eq!(ev("FKERES(25;A1:C3;3)"), Value::Num(2.0), "approximate: largest <= key");
        assert_eq!(ev("FKERES(5;A1:C3;3)"), Value::Err(ErrKind::NA));
        assert_eq!(ev("FKERES(10;A1:C3;4;HAMIS)"), Value::Err(ErrKind::Ref));
        assert!(wildcard("~*x", "*x") && !wildcard("a?c", "ac"));
    }
}
