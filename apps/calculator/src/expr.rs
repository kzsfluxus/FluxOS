//! Expression parser and evaluator for the calculator.
//!
//! Grammar (highest precedence last):
//! ```text
//! expr    := term (('+' | '-') term)*
//! term    := unary (('*' | '/') unary | <implicit ×> unary)*
//! unary   := ('-' | '+') unary | power
//! power   := postfix ('^' unary)?          right-associative: 2^3^2 = 2^9
//! postfix := primary ('%' | '!')*
//! primary := number | name | name '(' expr ')' | '(' expr ')'
//! ```
//! Both `,` and `.` are decimal separators; `×`, `÷`, `−` and `√` are accepted
//! too. Implicit multiplication covers `2π`, `3(4+1)` and `(1+2)(3+4)`.

use fluxos_egui::{t, tf};

use std::f64::consts::{E, PI};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Angle {
    Deg,
    Rad,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Error {
    Empty,
    Syntax(String),
    UnknownName(String),
    MissingParen,
    DivByZero,
    Domain(&'static str),
    Overflow,
}

impl Error {
    /// The message for the display, in the interface language.
    pub fn message(&self) -> String {
        match self {
            Error::Empty => t("Írj be egy kifejezést").into(),
            Error::Syntax(s) => tf("Hibás kifejezés: {0}", &[&words(s)]),
            Error::UnknownName(n) => tf("Ismeretlen név: {0}", &[n]),
            Error::MissingParen => t("Hiányzó zárójel").into(),
            Error::DivByZero => t("Nullával nem lehet osztani").into(),
            Error::Domain(what) => tf("Értelmezési tartományon kívül: {0}", &[&words(what)]),
            Error::Overflow => t("Túl nagy szám").into(),
        }
    }
}

/// The Hungarian words an error can name (function names such as `ln` stay as they are).
fn words(s: &str) -> String {
    match s {
        "hatványozás" => t("hatványozás").into(),
        "négyzetgyök" => t("négyzetgyök").into(),
        "faktoriális (csak nemnegatív egészre)" => t("faktoriális (csak nemnegatív egészre)").into(),
        "hiányzó szám" => t("hiányzó szám").into(),
        other => other.into(),
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Num(f64),
    Name(String),
    Op(char),
    LParen,
    RParen,
}

fn tokenize(s: &str) -> Result<Vec<Tok>, Error> {
    let chars: Vec<char> = s.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() && c != '\u{202f}' {
            i += 1;
        } else if c.is_ascii_digit() || ((c == '.' || c == ',') && chars.get(i + 1).is_some_and(|d| d.is_ascii_digit())) {
            let mut num = String::new();
            let mut seen_sep = false;
            while i < chars.len() {
                let d = chars[i];
                if d.is_ascii_digit() {
                    num.push(d);
                } else if (d == '.' || d == ',') && !seen_sep {
                    seen_sep = true;
                    num.push('.');
                } else if d == '\u{202f}' {
                    // narrow no-break space: thousands grouping from our own output
                } else {
                    break;
                }
                i += 1;
            }
            let v: f64 = num.parse().map_err(|_| Error::Syntax(num.clone()))?;
            out.push(Tok::Num(v));
        } else if c.is_alphabetic() && c != '√' || c == 'π' {
            let mut name = String::new();
            while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == 'π') && chars[i] != '√' {
                name.push(chars[i]);
                i += 1;
                if name == "π" {
                    break;
                }
            }
            out.push(Tok::Name(name.to_lowercase()));
        } else {
            out.push(match c {
                '(' => Tok::LParen,
                ')' => Tok::RParen,
                '+' => Tok::Op('+'),
                '-' | '−' => Tok::Op('-'),
                '*' | '×' | '·' => Tok::Op('*'),
                '/' | '÷' | ':' => Tok::Op('/'),
                '^' => Tok::Op('^'),
                '%' => Tok::Op('%'),
                '!' => Tok::Op('!'),
                '√' => Tok::Name("sqrt".into()),
                other => return Err(Error::Syntax(other.to_string())),
            });
            i += 1;
        }
    }
    Ok(out)
}

struct Parser<'a> {
    toks: &'a [Tok],
    pos: usize,
    angle: Angle,
    ans: f64,
}

impl Parser<'_> {
    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.pos)
    }

    fn next(&mut self) -> Option<Tok> {
        let t = self.toks.get(self.pos).cloned();
        self.pos += 1;
        t
    }

    fn expr(&mut self) -> Result<f64, Error> {
        let mut v = self.term()?;
        while let Some(Tok::Op(op @ ('+' | '-'))) = self.peek().cloned() {
            self.pos += 1;
            let r = self.term()?;
            v = if op == '+' { v + r } else { v - r };
        }
        Ok(v)
    }

    fn term(&mut self) -> Result<f64, Error> {
        let mut v = self.unary()?;
        loop {
            match self.peek() {
                Some(Tok::Op(op @ ('*' | '/'))) => {
                    let op = *op;
                    self.pos += 1;
                    let r = self.unary()?;
                    if op == '*' {
                        v *= r;
                    } else {
                        if r == 0.0 {
                            return Err(Error::DivByZero);
                        }
                        v /= r;
                    }
                }
                // Implicit multiplication: 2π, 3(4+1), (1+2)(3+4), 2 sin(30)
                Some(Tok::Num(_) | Tok::Name(_) | Tok::LParen) => v *= self.unary()?,
                _ => return Ok(v),
            }
        }
    }

    fn unary(&mut self) -> Result<f64, Error> {
        match self.peek() {
            Some(Tok::Op('-')) => {
                self.pos += 1;
                Ok(-self.unary()?)
            }
            Some(Tok::Op('+')) => {
                self.pos += 1;
                self.unary()
            }
            _ => self.power(),
        }
    }

    fn power(&mut self) -> Result<f64, Error> {
        let base = self.postfix()?;
        if let Some(Tok::Op('^')) = self.peek() {
            self.pos += 1;
            let exp = self.unary()?;
            let v = base.powf(exp);
            if v.is_nan() {
                return Err(Error::Domain("hatványozás"));
            }
            return Ok(v);
        }
        Ok(base)
    }

    fn postfix(&mut self) -> Result<f64, Error> {
        let mut v = self.primary()?;
        loop {
            match self.peek() {
                Some(Tok::Op('%')) => {
                    self.pos += 1;
                    v /= 100.0;
                }
                Some(Tok::Op('!')) => {
                    self.pos += 1;
                    v = factorial(v)?;
                }
                _ => return Ok(v),
            }
        }
    }

    fn primary(&mut self) -> Result<f64, Error> {
        match self.next() {
            Some(Tok::Num(v)) => Ok(v),
            Some(Tok::LParen) => {
                let v = self.expr()?;
                match self.next() {
                    Some(Tok::RParen) => Ok(v),
                    None => Err(Error::MissingParen),
                    Some(t) => Err(Error::Syntax(show(&t))),
                }
            }
            Some(Tok::Name(n)) => {
                if let Some(Tok::LParen) = self.peek() {
                    self.pos += 1;
                    let arg = self.expr()?;
                    match self.next() {
                        Some(Tok::RParen) => {}
                        None => return Err(Error::MissingParen),
                        Some(t) => return Err(Error::Syntax(show(&t))),
                    }
                    return self.call(&n, arg);
                }
                match n.as_str() {
                    "pi" | "π" => Ok(PI),
                    "e" => Ok(E),
                    "ans" => Ok(self.ans),
                    _ if is_function(&n) => {
                        // `√9`, `sin 30`: a function name directly followed by an operand.
                        let arg = self.postfix()?;
                        self.call(&n, arg)
                    }
                    _ => Err(Error::UnknownName(n)),
                }
            }
            Some(t) => Err(Error::Syntax(show(&t))),
            None => Err(Error::Syntax("hiányzó szám".into())),
        }
    }

    fn call(&self, name: &str, x: f64) -> Result<f64, Error> {
        let to_rad = |v: f64| if self.angle == Angle::Deg { v.to_radians() } else { v };
        let from_rad = |v: f64| if self.angle == Angle::Deg { v.to_degrees() } else { v };
        let v = match name {
            "sin" => clean_trig(to_rad(x).sin()),
            "cos" => clean_trig(to_rad(x).cos()),
            "tan" => {
                let c = clean_trig(to_rad(x).cos());
                if c == 0.0 {
                    return Err(Error::Domain("tan"));
                }
                clean_trig(to_rad(x).sin()) / c
            }
            "asin" | "arcsin" => {
                if !(-1.0..=1.0).contains(&x) {
                    return Err(Error::Domain("asin"));
                }
                from_rad(x.asin())
            }
            "acos" | "arccos" => {
                if !(-1.0..=1.0).contains(&x) {
                    return Err(Error::Domain("acos"));
                }
                from_rad(x.acos())
            }
            "atan" | "arctan" => from_rad(x.atan()),
            "sqrt" | "gyök" => {
                if x < 0.0 {
                    return Err(Error::Domain("négyzetgyök"));
                }
                x.sqrt()
            }
            "ln" => {
                if x <= 0.0 {
                    return Err(Error::Domain("ln"));
                }
                x.ln()
            }
            "log" | "lg" => {
                if x <= 0.0 {
                    return Err(Error::Domain("log"));
                }
                x.log10()
            }
            "abs" => x.abs(),
            "exp" => x.exp(),
            "round" | "kerekít" => x.round(),
            "floor" => x.floor(),
            "ceil" => x.ceil(),
            _ => return Err(Error::UnknownName(name.to_string())),
        };
        Ok(v)
    }
}

const FUNCTIONS: [&str; 20] = [
    "sin", "cos", "tan", "asin", "acos", "atan", "arcsin", "arccos", "arctan", "sqrt", "gyök", "ln", "log",
    "lg", "abs", "exp", "round", "kerekít", "floor", "ceil",
];

fn is_function(n: &str) -> bool {
    FUNCTIONS.contains(&n)
}

/// sin(180°) is 1.2e-16 in floating point; show it as 0.
fn clean_trig(v: f64) -> f64 {
    if v.abs() < 1e-12 {
        0.0
    } else {
        v
    }
}

fn factorial(v: f64) -> Result<f64, Error> {
    if v < 0.0 || v.fract() != 0.0 {
        return Err(Error::Domain("faktoriális (csak nemnegatív egészre)"));
    }
    if v > 170.0 {
        return Err(Error::Overflow);
    }
    Ok((1..=v as u64).fold(1.0, |acc, k| acc * k as f64))
}

fn show(t: &Tok) -> String {
    match t {
        Tok::Num(v) => format(*v),
        Tok::Name(n) => n.clone(),
        Tok::Op(c) => c.to_string(),
        Tok::LParen => "(".into(),
        Tok::RParen => ")".into(),
    }
}

/// Evaluates `input`. `ans` is the previous result, available as `ans`.
pub fn eval(input: &str, angle: Angle, ans: f64) -> Result<f64, Error> {
    let toks = tokenize(input)?;
    if toks.is_empty() {
        return Err(Error::Empty);
    }
    let mut p = Parser { toks: &toks, pos: 0, angle, ans };
    let v = p.expr()?;
    match p.peek() {
        None => {}
        Some(Tok::RParen) => return Err(Error::Syntax("fölösleges „)”".into())),
        Some(t) => return Err(Error::Syntax(show(t))),
    }
    if v.is_infinite() {
        return Err(Error::Overflow);
    }
    if v.is_nan() {
        return Err(Error::Domain("az eredmény nem szám"));
    }
    Ok(v)
}

/// Formats for re-entry: the interface language's decimal mark (both are read back),
/// up to 12 significant digits, no grouping.
pub fn format(v: f64) -> String {
    if v == 0.0 {
        return "0".into();
    }
    let a = v.abs();
    let s = if !(1e-9..1e15).contains(&a) {
        let s = format!("{v:.10e}");
        let (mant, exp) = s.split_once('e').unwrap_or((&s, "0"));
        let mant = trim_zeros(mant);
        format!("{mant}e{exp}")
    } else {
        let digits = 12 - (a.log10().floor() as i32 + 1);
        let s = format!("{:.*}", digits.clamp(0, 15) as usize, v);
        trim_zeros(&s).to_string()
    };
    let s = if s == "-0" { "0".to_string() } else { s };
    let dec = decimal();
    if dec == '.' { s } else { s.replace('.', &dec.to_string()) }
}

fn decimal() -> char {
    fluxos_egui::locale::decimal(fluxos_egui::i18n::lang())
}

fn trim_zeros(s: &str) -> &str {
    if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.')
    } else {
        s
    }
}

/// Formats for display: like [`format`], with thousands grouped by narrow
/// no-break spaces (which [`eval`] skips, so the text can be reused).
pub fn format_grouped(v: f64) -> String {
    let s = format(v);
    if s.contains('e') {
        return s;
    }
    let (sign, rest) = s.strip_prefix('-').map(|r| ("-", r)).unwrap_or(("", &s));
    let dec = decimal();
    let (int, frac) = rest.split_once(dec).map(|(i, f)| (i, Some(f))).unwrap_or((rest, None));
    if int.len() <= 4 {
        return s;
    }
    let mut g = String::new();
    for (i, c) in int.chars().enumerate() {
        if i > 0 && (int.len() - i) % 3 == 0 {
            g.push('\u{202f}');
        }
        g.push(c);
    }
    match frac {
        Some(f) => format!("{sign}{g}{dec}{f}"),
        None => format!("{sign}{g}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ev(s: &str) -> f64 {
        eval(s, Angle::Deg, 0.0).unwrap_or_else(|e| panic!("{s}: {e:?}"))
    }
    fn err(s: &str) -> Error {
        eval(s, Angle::Deg, 0.0).expect_err(s)
    }

    #[test]
    fn decimal_mark_follows_the_language() {
        fluxos_egui::i18n::set_lang(fluxos_egui::i18n::Lang::En);
        assert_eq!(format(4.5), "4.5");
        assert_eq!(format_grouped(12345.25), "12\u{202f}345.25");
        assert_eq!(ev("4,5+0.5"), 5.0, "both marks are read in every language");
        fluxos_egui::i18n::set_lang(fluxos_egui::i18n::Lang::Hu);
        assert_eq!(format(4.5), "4,5");
    }

    #[test]
    fn precedence_and_associativity() {
        assert_eq!(ev("1 + 2 * 3"), 7.0);
        assert_eq!(ev("(1 + 2) * 3"), 9.0);
        assert_eq!(ev("10 - 4 - 3"), 3.0);
        assert_eq!(ev("2^3^2"), 512.0);
        assert_eq!(ev("-2^2"), -4.0);
        assert_eq!(ev("2^-1"), 0.5);
        assert_eq!(ev("8 / 2 / 2"), 2.0);
    }

    #[test]
    fn hungarian_input() {
        assert_eq!(ev("1,5 + 2.5"), 4.0);
        assert_eq!(ev("6 × 7"), 42.0);
        assert_eq!(ev("9 ÷ 3 − 1"), 2.0);
        assert_eq!(ev("√16 + gyök(9)"), 7.0);
        assert_eq!(ev("12\u{202f}345 + 1"), 12346.0, "grouped output can be re-entered");
    }

    #[test]
    fn implicit_multiplication_and_constants() {
        assert!((ev("2π") - 2.0 * PI).abs() < 1e-12);
        assert_eq!(ev("3(4+1)"), 15.0);
        assert_eq!(ev("(1+2)(3+4)"), 21.0);
        assert!((ev("e") - E).abs() < 1e-12);
        assert_eq!(eval("ans * 2", Angle::Deg, 21.0).unwrap(), 42.0);
    }

    #[test]
    fn postfix_percent_factorial() {
        assert_eq!(ev("50%"), 0.5);
        assert_eq!(ev("200 * 15%"), 30.0);
        assert_eq!(ev("5!"), 120.0);
        assert_eq!(ev("3!^2"), 36.0);
        assert_eq!(err("2,5!"), Error::Domain("faktoriális (csak nemnegatív egészre)"));
        assert_eq!(err("171!"), Error::Overflow);
    }

    #[test]
    fn functions_and_angles() {
        assert!((ev("sin(30)") - 0.5).abs() < 1e-12);
        assert_eq!(ev("sin(180)"), 0.0);
        assert_eq!(ev("cos(90)"), 0.0);
        assert!((ev("tan(45)") - 1.0).abs() < 1e-12);
        assert!((ev("asin(1)") - 90.0).abs() < 1e-9);
        assert!((eval("sin(pi/2)", Angle::Rad, 0.0).unwrap() - 1.0).abs() < 1e-12);
        assert_eq!(ev("log(1000)"), 3.0);
        assert!((ev("ln(e^2)") - 2.0).abs() < 1e-12);
        assert_eq!(ev("abs(-3)"), 3.0);
        assert_eq!(ev("2 sin 30 + 1"), 2.0);
        assert_eq!(err("tan(90)"), Error::Domain("tan"));
    }

    #[test]
    fn errors() {
        assert_eq!(err(""), Error::Empty);
        assert_eq!(err("1/0"), Error::DivByZero);
        assert_eq!(err("(1+2"), Error::MissingParen);
        assert_eq!(err("1+2)"), Error::Syntax("fölösleges „)”".into()));
        assert_eq!(err("sqrt(-1)"), Error::Domain("négyzetgyök"));
        assert_eq!(err("foo(2)"), Error::UnknownName("foo".into()));
        assert_eq!(err("2 +"), Error::Syntax("hiányzó szám".into()));
        assert_eq!(err("10^400"), Error::Overflow);
        assert_eq!(err("2 $ 3"), Error::Syntax("$".into()));
        assert!(err("1/0").message().contains("Nullával"));
    }

    #[test]
    fn formatting() {
        assert_eq!(format(ev("0.1 + 0.2")), "0,3");
        assert_eq!(format(1.0 / 3.0), "0,333333333333");
        assert_eq!(format(-2.5), "-2,5");
        assert_eq!(format(42.0), "42");
        assert_eq!(format(1e20), "1e20");
        assert_eq!(format(1.5e-12), "1,5e-12");
        assert_eq!(format(-0.0), "0");
        assert_eq!(format_grouped(1234567.891), "1\u{202f}234\u{202f}567,891");
        assert_eq!(format_grouped(-12345.0), "-12\u{202f}345");
        assert_eq!(format_grouped(1234.0), "1234");
        assert_eq!(ev(&format_grouped(9876543.21)), 9876543.21, "display text re-enters");
    }
}
