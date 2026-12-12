//! Formula language: locale tables, cell references, tokenizer, parser and
//! printer. A formula is parsed into an [`Expr`] tree; it can be printed back
//! in any locale (the UI's, or the file format's canonical English form).

use fluxos_egui::i18n::Lang;
use fluxos_egui::{t, tf};
use std::fmt::Write;

/// Errors a formula can produce.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ErrKind {
    Div0,
    Name,
    Value,
    Ref,
    NA,
    Num,
    /// Circular reference (not an Excel error code; written as #VALUE!).
    Circ,
}

/// Locale-dependent parts of the formula language.
pub struct Locale {
    /// The interface language this locale belongs to (number grouping, dates).
    pub lang: Lang,
    pub decimal: char,
    pub arg_sep: char,
    pub true_word: &'static str,
    pub false_word: &'static str,
    /// (canonical English name, local name)
    pub funcs: &'static [(&'static str, &'static str)],
    pub errors: &'static [(ErrKind, &'static str)],
}

/// Canonical function names (Excel's English names, as stored in files).
pub const FUNCTIONS: &[&str] = &[
    "SUM", "AVERAGE", "MIN", "MAX", "PRODUCT", "ROUND", "ROUNDUP", "ROUNDDOWN", "ABS", "SQRT", "POWER", "MOD", "INT", "PI",
    "SUMIF", "COUNT", "COUNTA", "COUNTIF", "IF", "AND", "OR", "NOT", "IFERROR", "CONCATENATE", "LEN", "LEFT", "RIGHT",
    "MID", "UPPER", "LOWER", "TRIM", "TODAY", "NOW", "DATE", "YEAR", "MONTH", "DAY", "VLOOKUP", "TRUE", "FALSE",
];

/// The file formats' form: English names, `.` decimal, `,` separator.
pub static FILE: Locale = Locale {
    lang: Lang::En,
    decimal: '.',
    arg_sep: ',',
    true_word: "TRUE",
    false_word: "FALSE",
    funcs: &[],
    errors: &[
        (ErrKind::Div0, "#DIV/0!"),
        (ErrKind::Name, "#NAME?"),
        (ErrKind::Value, "#VALUE!"),
        (ErrKind::Ref, "#REF!"),
        (ErrKind::NA, "#N/A"),
        (ErrKind::Num, "#NUM!"),
        (ErrKind::Circ, "#VALUE!"),
    ],
};

/// Hungarian, as in the Hungarian Excel.
pub static HU: Locale = Locale {
    lang: Lang::Hu,
    decimal: ',',
    arg_sep: ';',
    true_word: "IGAZ",
    false_word: "HAMIS",
    funcs: &[
        ("SUM", "SZUM"),
        ("AVERAGE", "ÁTLAG"),
        ("PRODUCT", "SZORZAT"),
        ("ROUND", "KEREKÍTÉS"),
        ("ROUNDUP", "KEREK.FEL"),
        ("ROUNDDOWN", "KEREK.LE"),
        ("SQRT", "GYÖK"),
        ("POWER", "HATVÁNY"),
        ("MOD", "MARADÉK"),
        ("SUMIF", "SZUMHA"),
        ("COUNT", "DARAB"),
        ("COUNTA", "DARAB2"),
        ("COUNTIF", "DARABTELI"),
        ("IF", "HA"),
        ("AND", "ÉS"),
        ("OR", "VAGY"),
        ("NOT", "NEM"),
        ("IFERROR", "HAHIBA"),
        ("CONCATENATE", "ÖSSZEFŰZ"),
        ("LEN", "HOSSZ"),
        ("LEFT", "BAL"),
        ("RIGHT", "JOBB"),
        ("MID", "KÖZÉP"),
        ("UPPER", "NAGYBETŰS"),
        ("LOWER", "KISBETŰ"),
        ("TRIM", "KIMETSZ"),
        ("TODAY", "MA"),
        ("NOW", "MOST"),
        ("DATE", "DÁTUM"),
        ("YEAR", "ÉV"),
        ("MONTH", "HÓNAP"),
        ("DAY", "NAP"),
        ("VLOOKUP", "FKERES"),
        ("TRUE", "IGAZ"),
        ("FALSE", "HAMIS"),
    ],
    errors: &[
        (ErrKind::Div0, "#ZÉRÓOSZTÓ!"),
        (ErrKind::Name, "#NÉV?"),
        (ErrKind::Value, "#ÉRTÉK!"),
        (ErrKind::Ref, "#HIV!"),
        (ErrKind::NA, "#HIÁNYZIK"),
        (ErrKind::Num, "#SZÁM!"),
        (ErrKind::Circ, "#KÖR!"),
    ],
};

/// British English: Excel's English names, `.` decimal, `,` separator.
pub static EN: Locale = Locale {
    lang: Lang::En,
    decimal: '.',
    arg_sep: ',',
    true_word: "TRUE",
    false_word: "FALSE",
    funcs: &[],
    errors: &[
        (ErrKind::Div0, "#DIV/0!"),
        (ErrKind::Name, "#NAME?"),
        (ErrKind::Value, "#VALUE!"),
        (ErrKind::Ref, "#REF!"),
        (ErrKind::NA, "#N/A"),
        (ErrKind::Num, "#NUM!"),
        (ErrKind::Circ, "#CIRC!"),
    ],
};

/// German, as in the German Excel.
pub static DE: Locale = Locale {
    lang: Lang::De,
    decimal: ',',
    arg_sep: ';',
    true_word: "WAHR",
    false_word: "FALSCH",
    funcs: &[
        ("SUM", "SUMME"),
        ("AVERAGE", "MITTELWERT"),
        ("PRODUCT", "PRODUKT"),
        ("ROUND", "RUNDEN"),
        ("ROUNDUP", "AUFRUNDEN"),
        ("ROUNDDOWN", "ABRUNDEN"),
        ("SQRT", "WURZEL"),
        ("POWER", "POTENZ"),
        ("MOD", "REST"),
        ("INT", "GANZZAHL"),
        ("SUMIF", "SUMMEWENN"),
        ("COUNT", "ANZAHL"),
        ("COUNTA", "ANZAHL2"),
        ("COUNTIF", "ZÄHLENWENN"),
        ("IF", "WENN"),
        ("AND", "UND"),
        ("OR", "ODER"),
        ("NOT", "NICHT"),
        ("IFERROR", "WENNFEHLER"),
        ("CONCATENATE", "VERKETTEN"),
        ("LEN", "LÄNGE"),
        ("LEFT", "LINKS"),
        ("RIGHT", "RECHTS"),
        ("MID", "TEIL"),
        ("UPPER", "GROSS"),
        ("LOWER", "KLEIN"),
        ("TRIM", "GLÄTTEN"),
        ("TODAY", "HEUTE"),
        ("NOW", "JETZT"),
        ("DATE", "DATUM"),
        ("YEAR", "JAHR"),
        ("MONTH", "MONAT"),
        ("DAY", "TAG"),
        ("VLOOKUP", "SVERWEIS"),
        ("TRUE", "WAHR"),
        ("FALSE", "FALSCH"),
    ],
    errors: &[
        (ErrKind::Div0, "#DIV/0!"),
        (ErrKind::Name, "#NAME?"),
        (ErrKind::Value, "#WERT!"),
        (ErrKind::Ref, "#BEZUG!"),
        (ErrKind::NA, "#NV"),
        (ErrKind::Num, "#ZAHL!"),
        (ErrKind::Circ, "#ZIRKEL!"),
    ],
};

/// French, as in the French Excel.
pub static FR: Locale = Locale {
    lang: Lang::Fr,
    decimal: ',',
    arg_sep: ';',
    true_word: "VRAI",
    false_word: "FAUX",
    funcs: &[
        ("SUM", "SOMME"),
        ("AVERAGE", "MOYENNE"),
        ("PRODUCT", "PRODUIT"),
        ("ROUND", "ARRONDI"),
        ("ROUNDUP", "ARRONDI.SUP"),
        ("ROUNDDOWN", "ARRONDI.INF"),
        ("SQRT", "RACINE"),
        ("POWER", "PUISSANCE"),
        ("INT", "ENT"),
        ("SUMIF", "SOMME.SI"),
        ("COUNT", "NB"),
        ("COUNTA", "NBVAL"),
        ("COUNTIF", "NB.SI"),
        ("IF", "SI"),
        ("AND", "ET"),
        ("OR", "OU"),
        ("NOT", "NON"),
        ("IFERROR", "SIERREUR"),
        ("CONCATENATE", "CONCATENER"),
        ("LEN", "NBCAR"),
        ("LEFT", "GAUCHE"),
        ("RIGHT", "DROITE"),
        ("MID", "STXT"),
        ("UPPER", "MAJUSCULE"),
        ("LOWER", "MINUSCULE"),
        ("TRIM", "SUPPRESPACE"),
        ("TODAY", "AUJOURDHUI"),
        ("NOW", "MAINTENANT"),
        ("YEAR", "ANNEE"),
        ("MONTH", "MOIS"),
        ("DAY", "JOUR"),
        ("VLOOKUP", "RECHERCHEV"),
        ("TRUE", "VRAI"),
        ("FALSE", "FAUX"),
    ],
    errors: &[
        (ErrKind::Div0, "#DIV/0!"),
        (ErrKind::Name, "#NOM?"),
        (ErrKind::Value, "#VALEUR!"),
        (ErrKind::Ref, "#REF!"),
        (ErrKind::NA, "#N/A"),
        (ErrKind::Num, "#NOMBRE!"),
        (ErrKind::Circ, "#CIRC!"),
    ],
};

/// The formula language of an interface language.
pub fn for_lang(lang: Lang) -> &'static Locale {
    match lang {
        Lang::Hu => &HU,
        Lang::En => &EN,
        Lang::De => &DE,
        Lang::Fr => &FR,
    }
}

impl Locale {
    /// Local name of a canonical function (canonical if the table has none).
    pub fn func_name<'a>(&self, canonical: &'a str) -> &'a str
    where
        'static: 'a,
    {
        self.funcs.iter().find(|(c, _)| *c == canonical).map_or(canonical, |(_, l)| l)
    }

    /// Canonical name for a typed name: local or English, any case.
    pub fn canonical(&self, typed: &str) -> Option<&'static str> {
        let up = typed.to_uppercase();
        if let Some((c, _)) = self.funcs.iter().find(|(_, l)| l.to_uppercase() == up) {
            return Some(c);
        }
        FUNCTIONS.iter().find(|c| **c == up).copied()
    }

    pub fn error_text(&self, e: ErrKind) -> &'static str {
        self.errors.iter().find(|(k, _)| *k == e).map(|(_, t)| *t).or_else(|| FILE.errors.iter().find(|(k, _)| *k == e).map(|(_, t)| *t)).unwrap_or("#ÉRTÉK!")
    }

    /// An error by its text in this locale or in the file form.
    pub fn parse_error(&self, s: &str) -> Option<ErrKind> {
        let up = s.to_uppercase();
        self.errors.iter().chain(FILE.errors.iter()).find(|(_, t)| t.to_uppercase() == up).map(|(k, _)| *k)
    }

    /// A number in this locale's style (no thousands grouping), as short as exact.
    pub fn fmt_number(&self, n: f64) -> String {
        let s = fmt_general(n);
        if self.decimal == '.' {
            s
        } else {
            s.replace('.', &self.decimal.to_string())
        }
    }
}

/// Shortest exact-looking form, up to 15 significant digits (as spreadsheets show).
pub fn fmt_general(n: f64) -> String {
    if !n.is_finite() {
        return "#SZÁM!".into();
    }
    if n == n.trunc() && n.abs() < 1e15 {
        return format!("{}", n as i64);
    }
    let s = format!("{:.*e}", 14, n);
    let v: f64 = s.parse().unwrap_or(n);
    let mut out = format!("{v}");
    if out.contains('e') || out.len() > 17 {
        out = format!("{v:e}");
    }
    out
}

/// A cell address. Columns and rows are 0-based.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CellRef {
    pub sheet: Option<String>,
    pub col: u32,
    pub row: u32,
    pub abs_col: bool,
    pub abs_row: bool,
}

pub const MAX_COL: u32 = 16_383; // XFD
pub const MAX_ROW: u32 = 1_048_575;

/// 0 → "A", 25 → "Z", 26 → "AA".
pub fn col_name(mut c: u32) -> String {
    let mut s = Vec::new();
    loop {
        s.push(b'A' + (c % 26) as u8);
        if c < 26 {
            break;
        }
        c = c / 26 - 1;
    }
    s.reverse();
    String::from_utf8(s).unwrap_or_default()
}

/// "A1" → (0, 0); "$B$3" → (1, 2) with absolute flags.
pub fn parse_a1(s: &str) -> Option<(u32, u32, bool, bool)> {
    let b = s.as_bytes();
    let mut i = 0;
    let abs_col = b.first() == Some(&b'$');
    if abs_col {
        i += 1;
    }
    let cs = i;
    while i < b.len() && b[i].is_ascii_alphabetic() {
        i += 1;
    }
    if i == cs || i - cs > 3 {
        return None;
    }
    let mut col: u32 = 0;
    for &ch in &b[cs..i] {
        col = col * 26 + (ch.to_ascii_uppercase() - b'A') as u32 + 1;
    }
    let abs_row = b.get(i) == Some(&b'$');
    if abs_row {
        i += 1;
    }
    let rs = i;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
    }
    if i == rs || i != b.len() || b[rs] == b'0' {
        return None;
    }
    let row: u32 = s[rs..].parse().ok()?;
    let (col, row) = (col - 1, row - 1);
    (col <= MAX_COL && row <= MAX_ROW).then_some((col, row, abs_col, abs_row))
}

impl CellRef {
    pub fn new(col: u32, row: u32) -> Self {
        CellRef { sheet: None, col, row, abs_col: false, abs_row: false }
    }

    /// "B3" (without sheet).
    pub fn a1(&self) -> String {
        format!("{}{}{}{}", if self.abs_col { "$" } else { "" }, col_name(self.col), if self.abs_row { "$" } else { "" }, self.row + 1)
    }
}

fn quote_sheet(name: &str) -> String {
    let plain = !name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '.') && !name.starts_with(|c: char| c.is_ascii_digit());
    if plain {
        name.to_string()
    } else {
        format!("'{}'", name.replace('\'', "''"))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Pow,
    Concat,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

impl BinOp {
    fn sym(self) -> &'static str {
        match self {
            BinOp::Add => "+",
            BinOp::Sub => "-",
            BinOp::Mul => "*",
            BinOp::Div => "/",
            BinOp::Pow => "^",
            BinOp::Concat => "&",
            BinOp::Eq => "=",
            BinOp::Ne => "<>",
            BinOp::Lt => "<",
            BinOp::Le => "<=",
            BinOp::Gt => ">",
            BinOp::Ge => ">=",
        }
    }
    fn prec(self) -> u8 {
        match self {
            BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => 1,
            BinOp::Concat => 2,
            BinOp::Add | BinOp::Sub => 3,
            BinOp::Mul | BinOp::Div => 4,
            BinOp::Pow => 6,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Expr {
    Num(f64),
    Text(String),
    Bool(bool),
    Err(ErrKind),
    Ref(CellRef),
    Range(CellRef, CellRef),
    Neg(Box<Expr>),
    Percent(Box<Expr>),
    Bin(BinOp, Box<Expr>, Box<Expr>),
    /// Canonical name when known; otherwise the name as typed (evaluates to #NAME?).
    Func(String, Vec<Expr>),
    /// Parenthesized (kept so printing preserves what the user wrote).
    Paren(Box<Expr>),
}

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Num(f64),
    Str(String),
    Ident(String),
    /// `Sheet!` or `'My sheet'!`
    Sheet(String),
    Err(ErrKind),
    Op(&'static str),
    LParen,
    RParen,
    Sep,
    Colon,
}

fn tokenize(s: &str, loc: &Locale) -> Result<Vec<Tok>, String> {
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0;
    let mut out = Vec::new();
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        if c == '"' {
            let mut s = String::new();
            i += 1;
            loop {
                match chars.get(i) {
                    None => return Err(t("lezáratlan idézőjel").into()),
                    Some('"') if chars.get(i + 1) == Some(&'"') => {
                        s.push('"');
                        i += 2;
                    }
                    Some('"') => {
                        i += 1;
                        break;
                    }
                    Some(&ch) => {
                        s.push(ch);
                        i += 1;
                    }
                }
            }
            out.push(Tok::Str(s));
            continue;
        }
        if c == '\'' {
            let mut s = String::new();
            i += 1;
            loop {
                match chars.get(i) {
                    None => return Err(t("lezáratlan munkalapnév").into()),
                    Some('\'') if chars.get(i + 1) == Some(&'\'') => {
                        s.push('\'');
                        i += 2;
                    }
                    Some('\'') => {
                        i += 1;
                        break;
                    }
                    Some(&ch) => {
                        s.push(ch);
                        i += 1;
                    }
                }
            }
            if chars.get(i) != Some(&'!') {
                return Err(t("a munkalapnév után ! kell").into());
            }
            i += 1;
            out.push(Tok::Sheet(s));
            continue;
        }
        if c == '#' {
            let start = i;
            i += 1;
            while i < chars.len() && (chars[i].is_alphanumeric() || "/!?.".contains(chars[i])) {
                let ch = chars[i];
                i += 1;
                if ch == '!' || ch == '?' {
                    break;
                }
            }
            let t: String = chars[start..i].iter().collect();
            out.push(Tok::Err(loc.parse_error(&t).ok_or_else(|| tf("ismeretlen hibakód: {0}", &[&t]))?));
            continue;
        }
        let starts_number = c.is_ascii_digit() || (c == loc.decimal && chars.get(i + 1).is_some_and(|d| d.is_ascii_digit()));
        if starts_number {
            let start = i;
            while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == loc.decimal) {
                i += 1;
            }
            if i < chars.len() && (chars[i] == 'e' || chars[i] == 'E') && chars.get(i + 1).is_some_and(|d| d.is_ascii_digit() || *d == '-' || *d == '+') {
                i += 2;
                while i < chars.len() && chars[i].is_ascii_digit() {
                    i += 1;
                }
            }
            // "1:3" style row ranges are not supported; a letter right after digits is an error below.
            let t: String = chars[start..i].iter().collect::<String>().replace(loc.decimal, ".");
            out.push(Tok::Num(t.parse().map_err(|_| tf("hibás szám: {0}", &[&t]))?));
            continue;
        }
        if c.is_alphabetic() || c == '_' || c == '$' {
            let start = i;
            while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_' || chars[i] == '.' || chars[i] == '$') {
                i += 1;
            }
            let t: String = chars[start..i].iter().collect();
            if chars.get(i) == Some(&'!') {
                i += 1;
                out.push(Tok::Sheet(t));
            } else {
                out.push(Tok::Ident(t));
            }
            continue;
        }
        let two: String = chars[i..(i + 2).min(chars.len())].iter().collect();
        let op = match two.as_str() {
            "<>" => Some("<>"),
            "<=" => Some("<="),
            ">=" => Some(">="),
            _ => None,
        };
        if let Some(op) = op {
            out.push(Tok::Op(op));
            i += 2;
            continue;
        }
        i += 1;
        out.push(match c {
            '(' => Tok::LParen,
            ')' => Tok::RParen,
            ':' => Tok::Colon,
            c if c == loc.arg_sep => Tok::Sep,
            '+' => Tok::Op("+"),
            '-' => Tok::Op("-"),
            '*' => Tok::Op("*"),
            '/' => Tok::Op("/"),
            '^' => Tok::Op("^"),
            '&' => Tok::Op("&"),
            '=' => Tok::Op("="),
            '<' => Tok::Op("<"),
            '>' => Tok::Op(">"),
            '%' => Tok::Op("%"),
            _ => return Err(tf("váratlan karakter: {0}", &[&c])),
        });
    }
    Ok(out)
}

struct Parser<'a> {
    toks: Vec<Tok>,
    i: usize,
    loc: &'a Locale,
}

impl Parser<'_> {
    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.i)
    }
    fn next(&mut self) -> Option<Tok> {
        let t = self.toks.get(self.i).cloned();
        self.i += 1;
        t
    }

    fn binop(t: &Tok) -> Option<BinOp> {
        Some(match t {
            Tok::Op("+") => BinOp::Add,
            Tok::Op("-") => BinOp::Sub,
            Tok::Op("*") => BinOp::Mul,
            Tok::Op("/") => BinOp::Div,
            Tok::Op("^") => BinOp::Pow,
            Tok::Op("&") => BinOp::Concat,
            Tok::Op("=") => BinOp::Eq,
            Tok::Op("<>") => BinOp::Ne,
            Tok::Op("<") => BinOp::Lt,
            Tok::Op("<=") => BinOp::Le,
            Tok::Op(">") => BinOp::Gt,
            Tok::Op(">=") => BinOp::Ge,
            _ => return None,
        })
    }

    fn expr(&mut self, min_prec: u8) -> Result<Expr, String> {
        let mut lhs = self.unary()?;
        while let Some(op) = self.peek().and_then(Self::binop) {
            let p = op.prec();
            if p < min_prec {
                break;
            }
            self.next();
            // ^ is left-associative in spreadsheets (2^3^2 = 64).
            let rhs = self.expr(p + 1)?;
            lhs = Expr::Bin(op, Box::new(lhs), Box::new(rhs));
        }
        Ok(lhs)
    }

    fn unary(&mut self) -> Result<Expr, String> {
        match self.peek() {
            Some(Tok::Op("-")) => {
                self.next();
                // Unary minus binds tighter than ^ in spreadsheets: -2^2 = 4.
                Ok(Expr::Neg(Box::new(self.unary()?)))
            }
            Some(Tok::Op("+")) => {
                self.next();
                self.unary()
            }
            _ => self.postfix(),
        }
    }

    fn postfix(&mut self) -> Result<Expr, String> {
        let mut e = self.primary()?;
        while self.peek() == Some(&Tok::Op("%")) {
            self.next();
            e = Expr::Percent(Box::new(e));
        }
        Ok(e)
    }

    fn reference(&mut self, sheet: Option<String>, name: &str) -> Result<Expr, String> {
        let (col, row, abs_col, abs_row) = parse_a1(name).ok_or_else(|| tf("ismeretlen név: {0}", &[&name]))?;
        let a = CellRef { sheet: sheet.clone(), col, row, abs_col, abs_row };
        if self.peek() == Some(&Tok::Colon) {
            self.next();
            let Some(Tok::Ident(n2)) = self.next() else { return Err(t("a tartomány vége hiányzik").into()) };
            let (c2, r2, ac2, ar2) = parse_a1(&n2).ok_or_else(|| tf("hibás hivatkozás: {0}", &[&n2]))?;
            let b = CellRef { sheet, col: c2, row: r2, abs_col: ac2, abs_row: ar2 };
            return Ok(Expr::Range(a, b));
        }
        Ok(Expr::Ref(a))
    }

    fn primary(&mut self) -> Result<Expr, String> {
        match self.next() {
            Some(Tok::Num(n)) => Ok(Expr::Num(n)),
            Some(Tok::Str(s)) => Ok(Expr::Text(s)),
            Some(Tok::Err(e)) => Ok(Expr::Err(e)),
            Some(Tok::LParen) => {
                let e = self.expr(0)?;
                if self.next() != Some(Tok::RParen) {
                    return Err(t("hiányzó )").into());
                }
                Ok(Expr::Paren(Box::new(e)))
            }
            Some(Tok::Sheet(s)) => match self.next() {
                Some(Tok::Ident(n)) => self.reference(Some(s), &n),
                _ => Err(t("a munkalapnév után cella kell").into()),
            },
            Some(Tok::Ident(name)) => {
                if self.peek() == Some(&Tok::LParen) {
                    self.next();
                    let mut args = Vec::new();
                    if self.peek() == Some(&Tok::RParen) {
                        self.next();
                    } else {
                        loop {
                            // An empty argument (IF(A1;;1)) counts as an empty value.
                            if matches!(self.peek(), Some(Tok::Sep) | Some(Tok::RParen)) {
                                args.push(Expr::Text(String::new()));
                            } else {
                                args.push(self.expr(0)?);
                            }
                            match self.next() {
                                Some(Tok::Sep) => continue,
                                Some(Tok::RParen) => break,
                                _ => return Err(tf("hiányzó ) a(z) {0} után", &[&name])),
                            }
                        }
                    }
                    let canonical = self.loc.canonical(&name).map(str::to_string).unwrap_or(name);
                    return Ok(Expr::Func(canonical, args));
                }
                let up = name.to_uppercase();
                if up == self.loc.true_word || up == "TRUE" {
                    return Ok(Expr::Bool(true));
                }
                if up == self.loc.false_word || up == "FALSE" {
                    return Ok(Expr::Bool(false));
                }
                self.reference(None, &name)
            }
            Some(t) => Err(tf("váratlan elem: {0}", &[&tok_text(&t)])),
            None => Err(t("a képlet hiányos").into()),
        }
    }
}

fn tok_text(tok: &Tok) -> String {
    match tok {
        Tok::Op(o) => o.to_string(),
        Tok::RParen => ")".into(),
        Tok::Sep => t("elválasztó").into(),
        Tok::Colon => ":".into(),
        other => format!("{other:?}"),
    }
}

/// Moves the relative parts of every reference by (dc, dr), as when a formula
/// is copied (Excel's shared formulas, fill). References pushed off the sheet
/// become #REF!.
pub fn shift(e: &Expr, dc: i64, dr: i64) -> Expr {
    let mv = |r: &CellRef| -> Option<CellRef> {
        let col = if r.abs_col { r.col as i64 } else { r.col as i64 + dc };
        let row = if r.abs_row { r.row as i64 } else { r.row as i64 + dr };
        (col >= 0 && row >= 0 && col <= MAX_COL as i64 && row <= MAX_ROW as i64).then(|| CellRef { col: col as u32, row: row as u32, ..r.clone() })
    };
    match e {
        Expr::Ref(r) => mv(r).map_or(Expr::Err(ErrKind::Ref), Expr::Ref),
        Expr::Range(a, b) => match (mv(a), mv(b)) {
            (Some(a), Some(b)) => Expr::Range(a, b),
            _ => Expr::Err(ErrKind::Ref),
        },
        Expr::Neg(x) => Expr::Neg(Box::new(shift(x, dc, dr))),
        Expr::Percent(x) => Expr::Percent(Box::new(shift(x, dc, dr))),
        Expr::Paren(x) => Expr::Paren(Box::new(shift(x, dc, dr))),
        Expr::Bin(op, a, b) => Expr::Bin(*op, Box::new(shift(a, dc, dr)), Box::new(shift(b, dc, dr))),
        Expr::Func(n, args) => Expr::Func(n.clone(), args.iter().map(|a| shift(a, dc, dr)).collect()),
        other => other.clone(),
    }
}

/// Parses the part after `=`.
pub fn parse(src: &str, loc: &Locale) -> Result<Expr, String> {
    let toks = tokenize(src, loc)?;
    if toks.is_empty() {
        return Err(t("üres képlet").into());
    }
    let mut p = Parser { toks, i: 0, loc };
    let e = p.expr(0)?;
    if p.i < p.toks.len() {
        return Err(tf("fölösleges elem: {0}", &[&tok_text(&p.toks[p.i])]));
    }
    Ok(e)
}

/// Prints a formula (without `=`) in a locale.
pub fn print(e: &Expr, loc: &Locale) -> String {
    let mut s = String::new();
    write_expr(&mut s, e, loc);
    s
}

fn write_ref(s: &mut String, r: &CellRef, with_sheet: bool) {
    if with_sheet {
        if let Some(sh) = &r.sheet {
            s.push_str(&quote_sheet(sh));
            s.push('!');
        }
    }
    s.push_str(&r.a1());
}

fn write_expr(s: &mut String, e: &Expr, loc: &Locale) {
    match e {
        Expr::Num(n) => s.push_str(&loc.fmt_number(*n)),
        Expr::Text(t) => {
            let _ = write!(s, "\"{}\"", t.replace('"', "\"\""));
        }
        Expr::Bool(b) => s.push_str(if *b { loc.true_word } else { loc.false_word }),
        Expr::Err(k) => s.push_str(loc.error_text(*k)),
        Expr::Ref(r) => write_ref(s, r, true),
        Expr::Range(a, b) => {
            write_ref(s, a, true);
            s.push(':');
            write_ref(s, b, false);
        }
        Expr::Neg(x) => {
            s.push('-');
            write_expr(s, x, loc);
        }
        Expr::Percent(x) => {
            write_expr(s, x, loc);
            s.push('%');
        }
        Expr::Bin(op, a, b) => {
            write_expr(s, a, loc);
            s.push_str(op.sym());
            write_expr(s, b, loc);
        }
        Expr::Func(name, args) => {
            s.push_str(loc.func_name(name));
            s.push('(');
            for (i, a) in args.iter().enumerate() {
                if i > 0 {
                    s.push(loc.arg_sep);
                }
                // An empty argument stays empty.
                if !matches!(a, Expr::Text(t) if t.is_empty()) {
                    write_expr(s, a, loc);
                }
            }
            s.push(')');
        }
        Expr::Paren(x) => {
            s.push('(');
            write_expr(s, x, loc);
            s.push(')');
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formulas_in_every_language() {
        let e = parse("SZUM(A1:B2;3,5)*2", &HU).unwrap();
        assert_eq!(print(&e, &EN), "SUM(A1:B2,3.5)*2");
        assert_eq!(print(&e, &DE), "SUMME(A1:B2;3,5)*2");
        assert_eq!(print(&e, &FR), "SOMME(A1:B2;3,5)*2");
        let de = parse("WENN(A1>1,5;WAHR;SVERWEIS(B1;C1:D9;2;FALSCH))", &DE).unwrap();
        assert_eq!(print(&de, &FILE), "IF(A1>1.5,TRUE,VLOOKUP(B1,C1:D9,2,FALSE))");
        assert_eq!(print(&de, &FR), "SI(A1>1,5;VRAI;RECHERCHEV(B1;C1:D9;2;FAUX))");
        assert_eq!(print(&parse("sum(a1;2)", &FR).unwrap(), &FR), "SOMME(A1;2)", "English names accepted when typing");
        assert_eq!(print(&parse("#WERT!+1", &DE).unwrap(), &EN), "#VALUE!+1");
        for loc in [&HU, &EN, &DE, &FR] {
            for f in FUNCTIONS {
                let local = loc.func_name(f);
                assert_eq!(loc.canonical(local), Some(*f), "{local} in {:?}", loc.lang);
            }
        }
    }

    #[test]
    fn addresses() {
        assert_eq!(col_name(0), "A");
        assert_eq!(col_name(25), "Z");
        assert_eq!(col_name(26), "AA");
        assert_eq!(col_name(16_383), "XFD");
        assert_eq!(parse_a1("A1"), Some((0, 0, false, false)));
        assert_eq!(parse_a1("$AB$12"), Some((27, 11, true, true)));
        assert_eq!(parse_a1("xfd1048576"), Some((16_383, 1_048_575, false, false)));
        for bad in ["A0", "1A", "A", "ABCD1", "XFE1", "A1048577", "A1B"] {
            assert_eq!(parse_a1(bad), None, "{bad}");
        }
    }

    #[test]
    fn hungarian_and_file_forms() {
        let e = parse("SZUM(A1:B2;3,5)*2", &HU).unwrap();
        assert_eq!(print(&e, &FILE), "SUM(A1:B2,3.5)*2");
        assert_eq!(print(&e, &HU), "SZUM(A1:B2;3,5)*2");
        let en_typed = parse("sum(a1;2) & ha(IGAZ;\"x\";\"y\")", &HU).unwrap();
        assert_eq!(print(&en_typed, &HU), "SZUM(A1;2)&HA(IGAZ;\"x\";\"y\")", "English names accepted when typing");
        let f = parse("IF(Kiadások!B5>30000,\"sok\",\"kevés\")", &FILE).unwrap();
        assert_eq!(print(&f, &HU), "HA(Kiadások!B5>30000;\"sok\";\"kevés\")");
        let q = parse("'Első lap'!$A$1+#DIV/0!", &FILE).unwrap();
        assert_eq!(print(&q, &HU), "'Első lap'!$A$1+#ZÉRÓOSZTÓ!");
        assert_eq!(print(&parse("FOO(1)", &HU).unwrap(), &FILE), "FOO(1)", "unknown names are kept");
        assert_eq!(print(&parse("HA(A1;;1)", &HU).unwrap(), &FILE), "IF(A1,,1)", "empty arguments kept");
    }

    #[test]
    fn precedence() {
        let p = |s: &str| print(&parse(s, &FILE).unwrap(), &FILE);
        assert_eq!(p("1+2*3"), "1+2*3");
        let e = parse("1+2*3^2", &FILE).unwrap();
        let Expr::Bin(BinOp::Add, _, rhs) = e else { panic!() };
        assert!(matches!(*rhs, Expr::Bin(BinOp::Mul, _, _)));
        let e = parse("-2^2", &FILE).unwrap();
        assert!(matches!(e, Expr::Bin(BinOp::Pow, ref a, _) if matches!(**a, Expr::Neg(_))), "-2^2 is (-2)^2");
        let e = parse("A1&\"x\"=\"ax\"", &FILE).unwrap();
        assert!(matches!(e, Expr::Bin(BinOp::Eq, _, _)), "comparison is the loosest");
        assert_eq!(p("50%"), "50%");
    }

    #[test]
    fn shifting_references() {
        let e = parse("SUM(A1:B2)+$C$3+C$4+$D5", &FILE).unwrap();
        assert_eq!(print(&shift(&e, 1, 2), &FILE), "SUM(B3:C4)+$C$3+D$4+$D7");
        assert_eq!(print(&shift(&parse("A1+1", &FILE).unwrap(), -1, 0), &FILE), "#REF!+1");
    }

    #[test]
    fn errors_are_reported() {
        for bad in ["SZUM(1", "1+", "\"nyitott", "A1:", "1 2", "Q", ")"] {
            assert!(parse(bad, &HU).is_err(), "{bad}");
        }
    }

    #[test]
    fn numbers_print_shortest() {
        assert_eq!(fmt_general(0.1 + 0.2), "0.3");
        assert_eq!(fmt_general(1.0 / 3.0), "0.333333333333333");
        assert_eq!(fmt_general(12500.5), "12500.5");
        assert_eq!(fmt_general(-7.0), "-7");
        assert_eq!(HU.fmt_number(3.25), "3,25");
        assert_eq!(fmt_general(1e20), "1e20");
    }
}
