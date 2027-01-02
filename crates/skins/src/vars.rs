//! What stands for something else in a skin: `#Size#`, `[#Size]`, `[&MeasureCPU:1]`, `[Meter:W]`, `[%APPDATA]`, `[\x263A]`.
use std::collections::HashMap;

/// A variable that names another, and so on.
const DEEP: usize = 20;
/// A few that name each other twice would fill the memory otherwise.
const LONG: usize = 1 << 20;
/// How many letters are looked through for the ends of brackets. Then the rest stays as it is written.
const WORK: usize = 1 << 22;

/// Who knows what the names stand for.
pub trait Names {
    /// By its name, whatever its capitals.
    fn variable(&self, name: &str) -> Option<String>;
    /// A measure or a meter, and what follows its colon.
    fn section(&self, _name: &str, _how: Option<&str>) -> Option<String> {
        None
    }
    /// `[$SkinW]`: where the skin is and how the screens are.
    fn place(&self, _name: &str) -> Option<String> {
        None
    }
    fn environment(&self, _name: &str) -> Option<String> {
        None
    }
}
/// Only variables, with their names in small letters.
pub struct Known<'a>(pub &'a HashMap<String, String>);
impl Names for Known<'_> {
    fn variable(&self, name: &str) -> Option<String> {
        self.0.get(&name.to_lowercase()).cloned()
    }
}

/// Put in what the names stand for. What nobody knows stays as it is written.
pub fn expand(s: &str, names: &dyn Names) -> String {
    let mut out = String::with_capacity(s.len());
    let mut e = Expander { names, left: LONG, work: WORK };
    e.go(s, 0, &mut out);
    out
}
struct Expander<'a> {
    names: &'a dyn Names,
    left: usize,
    work: usize,
}
impl Expander<'_> {
    fn put(&mut self, s: &str, out: &mut String) {
        if s.len() <= self.left {
            self.left -= s.len();
            out.push_str(s);
        } else {
            self.left = 0;
        }
    }
    fn go(&mut self, s: &str, deep: usize, out: &mut String) {
        let mut rest = s;
        while let Some(at) = rest.find(['#', '[']).filter(|_| self.left > 0) {
            self.put(&rest[..at], out);
            rest = &rest[at..];
            let n = if rest.starts_with('#') { self.hashes(rest, deep, out) } else { self.brackets(rest, deep, out) };
            if n == 0 {
                self.put(&rest[..1], out);
            }
            rest = &rest[n.max(1)..];
        }
        self.put(rest, out);
    }
    /// `#Name#`. How much was read, or 0 if it is none.
    fn hashes(&mut self, s: &str, deep: usize, out: &mut String) -> usize {
        let Some(end) = s[1..].find('#').map(|e| e + 1) else { return 0 };
        let name = &s[1..end];
        if let Some(n) = quoted(name) {
            self.put(&format!("#{n}#"), out);
            return end + 1;
        }
        let Some(v) = self.names.variable(name).filter(|_| !name.is_empty() && deep < DEEP) else { return 0 };
        self.go(&v, deep + 1, out);
        end + 1
    }
    /// Anything in square brackets.
    fn brackets(&mut self, s: &str, deep: usize, out: &mut String) -> usize {
        if deep >= DEEP || self.work == 0 {
            return 0;
        }
        let end = closing(s);
        self.work = self.work.saturating_sub(end.unwrap_or(s.len()));
        let Some(end) = end else { return 0 };
        let inner = &s[1..end];
        let kind = inner.chars().next().unwrap_or(' ');
        if !matches!(kind, '#' | '&' | '$' | '%' | '\\') {
            if let Some(n) = quoted(inner) {
                self.put(&format!("[{n}]"), out);
                return end + 1;
            }
            let (name, how) = split(inner);
            let Some(v) = self.names.section(name, how).filter(|_| !inner.contains('[')) else { return 0 };
            self.put(&v, out);
            return end + 1;
        }
        let body = &inner[1..];
        if let Some(n) = quoted(body) {
            self.put(&format!("[{kind}{n}]"), out);
            return end + 1;
        }
        // Names can be made of other names.
        let mut name = String::new();
        self.go(body, deep + 1, &mut name);
        let v = match kind {
            '#' => {
                let Some(v) = self.names.variable(&name) else { return 0 };
                self.go(&v, deep + 1, out);
                return end + 1;
            }
            '&' => {
                let (n, how) = split(&name);
                self.names.section(n, how)
            }
            '$' => self.names.place(&name),
            '%' => self.names.environment(&name),
            _ => letter(&name),
        };
        let Some(v) = v else { return 0 };
        self.put(&v, out);
        end + 1
    }
}
/// `*Name*` is the name itself and not what it stands for.
fn quoted(s: &str) -> Option<&str> {
    s.strip_prefix('*')?.strip_suffix('*').filter(|n| !n.is_empty())
}
fn split(s: &str) -> (&str, Option<&str>) {
    s.split_once(':').map_or((s, None), |(n, h)| (n, Some(h)))
}
/// Where the bracket at the beginning ends.
fn closing(s: &str) -> Option<usize> {
    let mut open = 0;
    for (i, c) in s.char_indices() {
        match c {
            '[' => open += 1,
            ']' => {
                open -= 1;
                if open == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
    }
    None
}
/// `x263A` or `9786`.
fn letter(s: &str) -> Option<String> {
    let n = match s.strip_prefix(['x', 'X']) {
        Some(h) => u32::from_str_radix(h, 16).ok()?,
        None => s.parse().ok()?,
    };
    char::from_u32(n).filter(|c| *c != '\0').map(String::from)
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Some_;
    impl Names for Some_ {
        fn variable(&self, name: &str) -> Option<String> {
            let v = match name.to_lowercase().as_str() {
                "size" => "12",
                "twice" => "(#Size# * 2)",
                "colorday" => "255,0,0",
                "loop" => "#Loop#!",
                "more" => "#More##More#",
                _ => return None,
            };
            Some(v.into())
        }
        fn section(&self, name: &str, how: Option<&str>) -> Option<String> {
            match (name, how) {
                ("MeasureDay", None) => Some("Day".into()),
                ("Back", Some("W")) => Some("200".into()),
                _ => None,
            }
        }
        fn environment(&self, name: &str) -> Option<String> {
            (name == "APPDATA").then(|| "C:\\Roaming".into())
        }
    }
    #[test]
    fn names_and_what_they_stand_for() {
        for (s, v) in [
            ("#size#px", "12px"),
            ("#Twice#", "(12 * 2)"),
            ("[#Size] and [#Color[&MeasureDay]]", "12 and 255,0,0"),
            ("([Back:W] - 4)", "(200 - 4)"),
            ("[%APPDATA]\\x", "C:\\Roaming\\x"),
            ("[\\x263A][\\65]", "\u{263a}A"),
            ("#*Size*# [*MeasureDay*] [&*MeasureDay*] [#*Size*]", "#Size# [MeasureDay] [&MeasureDay] [#Size]"),
            // Nobody knows these.
            ("#1 of #Nobody# and #Size#", "#1 of #Nobody# and 12"),
            ("[!SetOption A Text \"[Nobody]\"]", "[!SetOption A Text \"[Nobody]\"]"),
            ("[!Log \"[MeasureDay]\"]", "[!Log \"Day\"]"),
            ("ä[#ö]#ü", "ä[#ö]#ü"),
            ("[[", "[["),
            ("", ""),
        ] {
            assert_eq!(expand(s, &Some_), v, "{s}");
        }
    }
    #[test]
    fn circles_end() {
        assert!(expand("#Loop#", &Some_).len() < 200);
        assert!(expand("#More#", &Some_).len() <= LONG);
        expand(&"[#".repeat(20_000), &Some_);
        expand(&format!("{}{}", "[#".repeat(3_000), "]".repeat(3_000)), &Some_);
    }
}
