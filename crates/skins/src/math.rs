//! The formulas of skins: `(#Size# * 2 + 4)`, `Value > 5 ? 1 : 0`.
//!
//! The documentation does not say what binds how strongly, so it is as in C, with two differences that people expect:
//! `&`, `^` and `|` bind more strongly than comparisons, and `**` more strongly than a sign.

/// More brackets and conditions within each other than anybody writes.
const DEEP: usize = 64;

/// What a formula comes to. `name` says what a word stands for that is not known here, such as a measure.
/// `None` if it is no formula, or has no finite result.
pub fn eval(s: &str, name: &dyn Fn(&str) -> Option<f64>) -> Option<f64> {
    let mut p = Parser { c: s.chars().collect(), i: 0, deep: 0, name };
    let v = p.whole()?;
    p.space();
    (p.i == p.c.len() && v.is_finite()).then_some(v)
}
/// The value of an option: a formula in brackets, or a number with whatever follows it.
pub fn number(s: &str, name: &dyn Fn(&str) -> Option<f64>) -> Option<f64> {
    let s = s.trim();
    if s.starts_with('(') {
        return eval(s, name);
    }
    lead(s).and_then(|n| s[..n].parse().ok())
}
/// How much of the beginning is a number.
fn lead(s: &str) -> Option<usize> {
    let b = s.as_bytes();
    let mut i = matches!(b.first(), Some(b'-' | b'+')) as usize;
    let start = i;
    let (mut dot, mut digits) = (false, 0);
    while let Some(c) = b.get(i) {
        match c {
            b'0'..=b'9' => digits += 1,
            b'.' if !dot => dot = true,
            _ => break,
        }
        i += 1;
    }
    (digits > 0 && i > start).then_some(i)
}

struct Parser<'a> {
    c: Vec<char>,
    i: usize,
    deep: usize,
    name: &'a dyn Fn(&str) -> Option<f64>,
}
/// From the weakest to the strongest; of those that begin alike the longer one first.
const LEVELS: [&[&str]; 8] = [&["||"], &["&&"], &["<=", ">=", "<>", "=", "<", ">"], &["|"], &["^"], &["&"], &["+", "-"], &["*", "/", "%"]];

impl Parser<'_> {
    fn space(&mut self) {
        while self.c.get(self.i).is_some_and(|c| c.is_whitespace()) {
            self.i += 1;
        }
    }
    fn eat(&mut self, what: &str) -> bool {
        self.space();
        let n = what.chars().count();
        let is = self.c.get(self.i..self.i + n).is_some_and(|c| c.iter().copied().eq(what.chars()));
        if is {
            self.i += n;
        }
        is
    }
    fn whole(&mut self) -> Option<f64> {
        self.deep += 1;
        if self.deep > DEEP {
            return None;
        }
        let v = self.level(0)?;
        let v = if self.eat("?") {
            let a = self.whole()?;
            if !self.eat(":") {
                return None;
            }
            let b = self.whole()?;
            if v != 0.0 {
                a
            } else {
                b
            }
        } else {
            v
        };
        self.deep -= 1;
        Some(v)
    }
    fn operator(&mut self, n: usize) -> Option<&'static str> {
        self.space();
        let at = |i: usize| self.c.get(self.i + i).copied();
        // One sign of a pair is not the single one.
        if matches!((n, at(0), at(1)), (3, Some('|'), Some('|')) | (5, Some('&'), Some('&')) | (7, Some('*'), Some('*'))) {
            return None;
        }
        LEVELS[n].iter().find(|o| self.eat(o)).copied()
    }
    fn level(&mut self, n: usize) -> Option<f64> {
        if n == LEVELS.len() {
            return self.sign();
        }
        let mut a = self.level(n + 1)?;
        while let Some(o) = self.operator(n) {
            let b = self.level(n + 1)?;
            let yes = |b: bool| b as u8 as f64;
            a = match o {
                "||" => yes(a != 0.0 || b != 0.0),
                "&&" => yes(a != 0.0 && b != 0.0),
                "<=" => yes(a <= b),
                ">=" => yes(a >= b),
                "<>" => yes(a != b),
                "=" => yes(a == b),
                "<" => yes(a < b),
                ">" => yes(a > b),
                "|" => (a as i64 | b as i64) as f64,
                "^" => (a as i64 ^ b as i64) as f64,
                "&" => (a as i64 & b as i64) as f64,
                "+" => a + b,
                "-" => a - b,
                "*" => a * b,
                "/" if b != 0.0 => a / b,
                "%" if b != 0.0 => a % b,
                _ => return None,
            };
        }
        Some(a)
    }
    fn sign(&mut self) -> Option<f64> {
        self.deep += 1;
        if self.deep > DEEP {
            return None;
        }
        let v = if self.eat("-") {
            -self.sign()?
        } else if self.eat("+") {
            self.sign()?
        } else if self.eat("~") {
            !(self.sign()? as i64) as f64
        } else {
            let a = self.one()?;
            if self.eat("**") {
                a.powf(self.sign()?)
            } else {
                a
            }
        };
        self.deep -= 1;
        Some(v)
    }
    fn one(&mut self) -> Option<f64> {
        if self.eat("(") {
            let v = self.whole()?;
            return self.eat(")").then_some(v);
        }
        let from = self.i;
        if self.c.get(self.i)?.is_ascii_digit() || self.c[self.i] == '.' {
            let radix = match (self.c[self.i], self.c.get(self.i + 1).map(|c| c.to_ascii_lowercase())) {
                ('0', Some('x')) => 16,
                ('0', Some('o')) => 8,
                ('0', Some('b')) => 2,
                _ => 10,
            };
            if radix != 10 {
                self.i += 2;
                let s = self.run(|c| c.is_digit(radix));
                return i64::from_str_radix(&s, radix).ok().map(|v| v as f64);
            }
            return self.run(|c| c.is_ascii_digit() || c == '.').parse().ok();
        }
        let word = self.run(|c| c.is_alphanumeric() || matches!(c, '_' | '$' | '@' | '.'));
        if self.i == from {
            return None;
        }
        if !self.eat("(") {
            return match word.to_lowercase().as_str() {
                "pi" => Some(std::f64::consts::PI),
                "e" => Some(std::f64::consts::E),
                _ => (self.name)(&word),
            };
        }
        let mut a = vec![self.whole()?];
        while self.eat(",") {
            a.push(self.whole()?);
        }
        if !self.eat(")") {
            return None;
        }
        call(&word.to_lowercase(), &a)
    }
    fn run(&mut self, is: impl Fn(char) -> bool) -> String {
        let from = self.i;
        while self.c.get(self.i).is_some_and(|c| is(*c)) {
            self.i += 1;
        }
        self.c[from..self.i].iter().collect()
    }
}
fn call(name: &str, a: &[f64]) -> Option<f64> {
    Some(match (name, a) {
        ("cos", [x]) => x.cos(),
        ("sin", [x]) => x.sin(),
        ("tan", [x]) => x.tan(),
        ("acos", [x]) => x.acos(),
        ("asin", [x]) => x.asin(),
        ("atan", [x]) => x.atan(),
        ("atan2", [y, x]) => y.atan2(*x),
        ("rad", [x]) => x.to_radians(),
        ("deg", [x]) => x.to_degrees(),
        ("abs", [x]) => x.abs(),
        ("neg", [x]) => -x,
        ("exp", [x]) => x.exp(),
        ("log", [x]) => x.log10(),
        ("ln", [x]) => x.ln(),
        ("sqrt", [x]) => x.sqrt(),
        ("sgn", [x]) => (*x > 0.0) as i8 as f64 - (*x < 0.0) as i8 as f64,
        ("frac", [x]) => x.fract(),
        ("trunc", [x]) => x.trunc(),
        ("floor", [x]) => x.floor(),
        ("ceil", [x]) => x.ceil(),
        ("round", [x]) => x.round(),
        ("round", [x, n]) => {
            let k = 10f64.powi(n.clamp(0.0, 12.0) as i32);
            (x * k).round() / k
        }
        ("min", [a, b]) => a.min(*b),
        ("max", [a, b]) => a.max(*b),
        // Not `clamp`, which ends the program when the two are the wrong way round.
        ("clamp", [x, low, high]) => x.min(*high).max(*low),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn e(s: &str) -> Option<f64> {
        eval(s, &|n| (n == "MeasureCPU").then_some(40.0))
    }
    #[test]
    fn as_the_documentation_says() {
        for (s, v) in [
            ("(2+3*4)", 14.0),
            ("2 ** 3 ** 2", 512.0),
            ("-2 ** 2", -4.0),
            ("10 % 4 / 2", 1.0),
            ("(MeasureCPU = 5) || (MeasureCPU = 40)", 1.0),
            ("(1 <> 1) && (2 > 1)", 0.0),
            ("MeasureCPU >= 50 ? 3 : MeasureCPU >= 30 ? 2 : 1", 2.0),
            ("6 & 3 | 8 ^ 1", 11.0),
            ("~0", -1.0),
            ("0xFF + 0b11 + 0o10", 266.0),
            ("Round(PI, 2) + Floor(-0.5) + Clamp(9, 0, 5)", 7.14),
            ("Round(Deg(Rad(90)))", 90.0),
            ("Atan2(0, 1) + Sgn(-3) + Neg(-2)", 1.0),
            ("Min(3, Max(1, 2))", 2.0),
        ] {
            assert!(e(s).is_some_and(|r| (r - v).abs() < 1e-9), "{s}: {:?}", e(s));
        }
    }
    #[test]
    fn what_is_no_formula() {
        for s in ["", "(", ")", "1 +", "1 2", "1/0", "5 % 0", "Nobody", "Sin()", "Clamp(1)", "Sqrt(0-1)", "1 ? 2", "..", "0x", "1,2", "ä"] {
            assert_eq!(e(s), None, "{s}");
        }
        // Neither ends the program.
        for s in ["(".repeat(100_000), "-".repeat(100_000), "1?".repeat(100_000), "Clamp(1, 5, 2)".into()] {
            e(&s);
        }
    }
    #[test]
    fn numbers_of_options() {
        let n = |s| number(s, &|_| None);
        assert_eq!([n("12"), n(" -3.5R"), n("10r"), n("(2*4)"), n("+.5")], [Some(12.0), Some(-3.5), Some(10.0), Some(8.0), Some(0.5)]);
        assert_eq!([n(""), n("R"), n("-"), n("(2*)")], [None; 4]);
    }
}
