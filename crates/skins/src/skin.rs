//! A skin that was read: its measures and meters, the options they inherit, and where the meters lie.
use crate::ini::{Ini, Section};
use crate::math;
use crate::vars::{expand, Names};
use skew_shapes::color::Color;
use skew_shapes::{rect, Rect};
use std::collections::HashMap;

/// How large the content of a meter is, with the width it has to keep to if there is one.
pub type Size<'a> = &'a dyn Fn(&Section, Option<f64>) -> (f64, f64);

/// Along one edge.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Place {
    /// From the corner of the skin.
    At(f64),
    /// From where the meter before begins: `10r`.
    Before(f64),
    /// From where it ends: `10R`.
    After(f64),
}
impl Place {
    fn read(s: &str, name: &dyn Fn(&str) -> Option<f64>) -> Place {
        let s = s.trim();
        let (n, how): (&str, fn(f64) -> Place) = match s.strip_suffix('r') {
            Some(n) => (n, Place::Before),
            None => s.strip_suffix('R').map_or((s, Place::At as _), |n| (n, Place::After as _)),
        };
        // `r` alone is `0r`.
        how(math::number(n, name).unwrap_or(0.0))
    }
    fn on(self, before: (f64, f64)) -> f64 {
        match self {
            Place::At(v) => v,
            Place::Before(v) => before.0 + v,
            Place::After(v) => before.0 + before.1 + v,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Skin {
    pub ini: Ini,
    /// With their names in small letters. `!SetVariable` changes them.
    pub variables: HashMap<String, String>,
}
impl Skin {
    /// `given`: the folders and the like, with their names in small letters.
    pub fn read(text: &str, given: &HashMap<String, String>, file: &dyn Fn(&str) -> Option<String>) -> Skin {
        let ini = Ini::read(text, given, file);
        let mut variables = given.clone();
        for (k, v) in ini.section("Variables").map_or(&[][..], |s| &s.keys) {
            // Nobody can give themselves another folder.
            variables.entry(k.to_lowercase()).or_insert_with(|| v.clone());
        }
        Skin { ini, variables }
    }
    fn with(&self, key: &str) -> impl Iterator<Item = &Section> {
        let key = key.to_string();
        self.ini.sections.iter().filter(move |s| !["rainmeter", "variables", "metadata"].contains(&s.name.to_lowercase().as_str()) && s.get(&key).is_some())
    }
    /// In the order in which they are asked.
    pub fn measures(&self) -> impl Iterator<Item = &Section> {
        self.with("Measure")
    }
    /// From the back to the front.
    pub fn meters(&self) -> impl Iterator<Item = &Section> {
        self.with("Meter")
    }
    /// An option as it is written: its own, or that of the last of its styles that has one.
    pub fn raw<'a>(&'a self, of: &'a Section, key: &str) -> Option<&'a str> {
        if let Some(v) = of.get(key) {
            return Some(v);
        }
        let from = of.get("@Inherit").filter(|v| !v.is_empty()).or_else(|| of.get("MeterStyle"))?;
        from.rsplit('|').find_map(|n| self.ini.section(n.trim())?.get(key))
    }
    /// The same with everything put in that stands for something else.
    pub fn text(&self, of: &Section, key: &str, names: &dyn Names) -> Option<String> {
        // Styles can be chosen by a variable.
        if of.get(key).is_none() {
            let from = of.get("@Inherit").filter(|v| !v.is_empty()).or_else(|| of.get("MeterStyle"))?;
            if from.contains(['#', '[']) {
                let from = expand(from, &In(of, names));
                return from.rsplit('|').find_map(|n| self.ini.section(n.trim())?.get(key)).map(|v| expand(v, &In(of, names)));
            }
        }
        self.raw(of, key).map(|v| expand(v, &In(of, names)))
    }
    pub fn number(&self, of: &Section, key: &str, names: &dyn Names) -> Option<f64> {
        math::number(&self.text(of, key, names)?, &numbers(names))
    }
    pub fn color(&self, of: &Section, key: &str, names: &dyn Names) -> Option<Color> {
        color(&self.text(of, key, names)?, &numbers(names))
    }
    /// Where every meter lies, in the order of `meters`. `size` says how large the content of one is that does not say
    /// it itself, such as a text, with the width it has to keep to if there is one.
    pub fn places(&self, names: &dyn Names, size: Size) -> Vec<Rect> {
        let mut before = ((0.0, 0.0), (0.0, 0.0));
        let word = numbers(names);
        let mut out = vec![];
        for m in self.meters() {
            let place = |key| self.text(m, key, names).map_or(Place::At(0.0), |v| Place::read(&v, &word));
            let (x, y) = (place("X").on(before.0), place("Y").on(before.1));
            let pad: Vec<f64> = self.text(m, "Padding", names).map_or(vec![], |p| commas(&p).iter().map(|v| math::number(v, &word).unwrap_or(0.0)).collect());
            let pad = |i: usize| pad.get(i).copied().unwrap_or(0.0).max(0.0);
            let (w, h) = (self.number(m, "W", names), self.number(m, "H", names));
            let (w, h) = match (w, h) {
                (Some(w), Some(h)) => (w, h),
                _ => {
                    let own = size(m, w);
                    (w.unwrap_or(own.0), h.unwrap_or(own.1))
                }
            };
            let (w, h) = (w.max(0.0) + pad(0) + pad(2), h.max(0.0) + pad(1) + pad(3));
            before = ((x, w), (y, h));
            out.push(rect(x as f32, y as f32, w as f32, h as f32));
        }
        out
    }
}
/// A measure can be used by its name in any formula.
pub(crate) fn numbers(names: &dyn Names) -> impl Fn(&str) -> Option<f64> + '_ {
    |n| names.section(n, Some("")).or_else(|| n.starts_with('$').then(|| names.place(&n[1..]))?)?.trim().parse().ok()
}
/// Names as one section sees them.
struct In<'a>(&'a Section, &'a dyn Names);
impl Names for In<'_> {
    fn variable(&self, name: &str) -> Option<String> {
        if name.eq_ignore_ascii_case("CURRENTSECTION") {
            return Some(self.0.name.clone());
        }
        self.1.variable(name)
    }
    fn section(&self, name: &str, how: Option<&str>) -> Option<String> {
        self.1.section(name, how)
    }
    fn place(&self, name: &str) -> Option<String> {
        self.1.place(name)
    }
    fn environment(&self, name: &str) -> Option<String> {
        self.1.environment(name)
    }
}

/// At commas that are not in brackets.
fn commas(s: &str) -> Vec<&str> {
    let (mut out, mut from, mut open) = (vec![], 0, 0);
    for (i, c) in s.char_indices() {
        match c {
            '(' => open += 1,
            ')' => open -= 1,
            ',' if open <= 0 => {
                out.push(&s[from..i]);
                from = i + 1;
            }
            _ => {}
        }
    }
    out.push(&s[from..]);
    out
}
/// `255,128,0`, `255,128,0,200` or `FF8000C8`.
pub fn color(s: &str, name: &dyn Fn(&str) -> Option<f64>) -> Option<Color> {
    let s = s.trim();
    let parts = commas(s);
    let v: Vec<f64> = if parts.len() > 1 {
        parts.iter().map(|p| math::number(p, name)).collect::<Option<_>>()?
    } else {
        if !matches!(s.len(), 6 | 8) || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        (0..s.len() / 2).map(|i| u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).map_or(0.0, |v| v as f64)).collect()
    };
    let part = |i: usize| v.get(i).map(|v| (v / 255.0).clamp(0.0, 1.0) as f32);
    Some(Color { r: part(0)?, g: part(1)?, b: part(2)?, a: part(3).unwrap_or(1.0) })
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Now<'a>(&'a Skin);
    impl Names for Now<'_> {
        fn variable(&self, name: &str) -> Option<String> {
            self.0.variables.get(&name.to_lowercase()).cloned()
        }
        fn section(&self, name: &str, how: Option<&str>) -> Option<String> {
            (name.eq_ignore_ascii_case("MeasureCPU")).then(|| if how.is_some() { "40".into() } else { "40 %".into() })
        }
    }
    const CLOCK: &str = r"
[Rainmeter]
Update=1000
[Metadata]
Name=Clock
[Variables]
Size=20
Look=StyleDark
@Include=#@#look.inc
[MeasureCPU]
Measure=CPU
[Back]
Meter=Shape
W=(#Size# * 10)
H=100
[Name]
Meter=String
MeterStyle=StyleText | #Look#
X=10
Y=10
Text=#CURRENTSECTION# [MeasureCPU]
[Bar]
Meter=Bar
X=r
Y=5R
W=(MeasureCPU * 2)
H=8
[Last]
Meter=String
MeterStyle=StyleText
X=4R
Y=-2r
Padding=1,2,3,4
";
    fn clock() -> Skin {
        let given = HashMap::from([("@".to_string(), r"C:\s\@Resources\".to_string())]);
        Skin::read(CLOCK, &given, &|p| (p == r"C:\s\@Resources\look.inc").then(|| "[StyleText]\nFontSize=#Size#\nFontColor=255,255,255\nW=60\n[StyleDark]\nFontColor=(100+100),0,0,128".into()))
    }
    #[test]
    fn a_whole_skin() {
        let s = clock();
        assert_eq!(s.measures().map(|m| m.name.as_str()).collect::<Vec<_>>(), ["MeasureCPU"]);
        assert_eq!(s.meters().map(|m| m.name.as_str()).collect::<Vec<_>>(), ["Back", "Name", "Bar", "Last"]);
        let (n, name) = (Now(&s), s.ini.section("Name").unwrap());
        assert_eq!(s.text(name, "Text", &n).as_deref(), Some("Name 40 %"));
        assert_eq!(s.number(name, "FontSize", &n), Some(20.0));
        // The last style counts, and it was chosen by a variable.
        let c = s.color(name, "FontColor", &n).unwrap();
        assert!((c.r - 200.0 / 255.0).abs() < 1e-3 && c.g == 0.0 && (c.a - 0.5).abs() < 0.01, "{c:?}");
    }
    #[test]
    fn where_the_meters_lie() {
        let s = clock();
        let v = s.places(&Now(&s), &|_, w| (w.unwrap_or(0.0), 30.0));
        assert_eq!(v, [rect(0.0, 0.0, 200.0, 100.0), rect(10.0, 10.0, 60.0, 30.0), rect(10.0, 45.0, 80.0, 8.0), rect(94.0, 43.0, 64.0, 36.0)]);
    }
    #[test]
    fn colours() {
        let c = |s| color(s, &|_| None);
        assert_eq!(c("FF0000"), c("255,0,0"));
        assert_eq!(c("00FF0080"), c("0, 255, 0, 128"));
        assert_eq!([c(""), c("red"), c("1,2"), c("ÄÄÄ"), c("12345")], [None; 5]);
        assert_eq!(c("300,-5,0"), c("255,0,0"));
    }
}
