//! What a skin looks like at one moment: a list of things to draw, from the back to the front.
use crate::ini::Section;
use crate::live::{decimals, Host, Live, Now, Options};
use crate::math;
use crate::shape::*;
use crate::skin::{color, commas, numbers, Place, Skin};
use crate::vars::Names;
use skew_shapes::color::Color;
use skew_shapes::{rect, Rect};
use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::f32::consts::{PI, TAU};

/// Whoever draws knows how large letters and pictures are.
pub trait Canvas {
    /// In lines no wider than `wide`, if there is a width.
    fn text(&self, text: &str, look: &Look, wide: Option<f32>) -> (f32, f32);
    /// `None` if there is no such picture.
    fn image(&self, file: &str) -> Option<(f32, f32)>;
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Along {
    #[default]
    Start,
    Middle,
    End,
    /// Both edges straight.
    Both,
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Wrap {
    #[default]
    No,
    /// Dots where it does not fit.
    Cut,
    /// On to the next line.
    Flow,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    pub face: String,
    /// In points of the screen at 100 %.
    pub size: f32,
    pub weight: u16,
    pub italic: bool,
    pub across: Along,
    pub down: Along,
    pub wrap: Wrap,
    pub trailing: bool,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Effect {
    Shadow,
    Border,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fit {
    Stretch,
    /// All of it can be seen.
    Inside,
    /// Nothing stays empty.
    Cover,
    Tile,
    /// Edges that keep their size: left, top, right, bottom.
    Margins([f32; 4]),
}
#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    pub file: String,
    /// The part of it that is used, in its own points.
    pub part: Option<Rect>,
    pub fit: Fit,
    /// What becomes of the colours; the last row is added. `None` leaves them.
    pub colors: Option<[[f32; 5]; 5]>,
    pub flip: (bool, bool),
    /// In degrees, clockwise, before it is fitted in.
    pub turn: f32,
}
#[derive(Clone, Debug, PartialEq)]
pub enum What {
    Text {
        text: String,
        look: Look,
        area: Rect,
        color: Color,
        effect: Option<(Effect, Color)>,
        /// Turned clockwise about a point.
        radians: f32,
        about: Point,
    },
    /// `shown` is the part of the area that can be seen.
    Image {
        picture: Picture,
        area: Rect,
        shown: Rect,
    },
    /// A picture that turns about a point.
    Turned {
        picture: Picture,
        area: Rect,
        about: Point,
        radians: f32,
    },
    Shape {
        outline: Outline,
        fill: Option<Paint>,
        stroke: Option<Stroke>,
    },
}
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    /// Of the meter.
    pub name: String,
    pub area: Rect,
    /// Only where that item has something, which is not drawn itself.
    pub inside: Option<usize>,
    /// It lends its form to others and is not drawn itself.
    pub form: bool,
    pub hidden: bool,
    pub smooth: bool,
    pub matrix: Matrix,
    pub what: Vec<What>,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scene {
    pub size: (f32, f32),
    pub ground: Vec<What>,
    pub items: Vec<Item>,
}

/// What the meters of a skin remember from one time to the next.
#[derive(Default)]
pub struct Stage {
    seen: HashMap<String, RefCell<HashMap<String, Option<String>>>>,
    /// The latest value first.
    past: HashMap<String, VecDeque<Vec<f64>>>,
    rounds: u64,
}
/// Nobody has a wider screen.
const WIDE: usize = 8192;

impl Stage {
    /// An option of this section was changed, or a variable.
    pub fn changed(&mut self, name: Option<&str>) {
        match name {
            Some(n) => drop(self.seen.remove(&n.to_lowercase())),
            None => self.seen.clear(),
        }
    }
    /// How it looks now. `round` is true once for every time the measures were updated, which moves the charts on.
    pub fn show(&mut self, skin: &Skin, live: &mut Live, host: &dyn Host, canvas: &dyn Canvas, round: bool) -> Scene {
        self.rounds += round as u64;
        let mut items: Vec<Item> = vec![];
        // Those in a container follow each other, and all others do too.
        let mut before: HashMap<Option<usize>, Rect> = HashMap::new();
        let names: Vec<String> = skin.meters().map(|m| m.name.to_lowercase()).collect();
        for (m, low) in skin.meters().zip(&names) {
            let seen = self.seen.entry(low.clone()).or_default();
            let now = live.now(skin, host);
            let dynamic = skin.number(m, "DynamicVariables", &now).is_some_and(|v| v != 0.0);
            let o = Options::new(skin, m, &now, (!dynamic).then_some(&*seen));
            let every = o.number("UpdateDivider").unwrap_or(1.0).max(1.0) as u64;
            let push = round && (self.rounds - 1).is_multiple_of(every);
            let word = numbers(&now);
            let inside = o.text("Container").and_then(|c| names.iter().position(|n| *n == c.trim().to_lowercase())).filter(|i| *i < items.len() && items[*i].inside.is_none());
            let last = before.get(&inside).copied();
            let place = |key| o.text(key).map_or(Place::At(0.0), |v| Place::read(&v, &word));
            let (mut px, mut py) = (place("X"), place("Y"));
            let base = last.unwrap_or_else(|| inside.map_or(rect(0.0, 0.0, 0.0, 0.0), |i| rect(items[i].area.x, items[i].area.y, 0.0, 0.0)));
            let from = inside.map_or((0.0, 0.0), |i| (items[i].area.x as f64, items[i].area.y as f64));
            for (p, f) in [(&mut px, from.0), (&mut py, from.1)] {
                if let Place::At(v) = p {
                    *v += f;
                }
            }
            let at = (px.on((base.x as f64, base.w as f64)) as f32, py.on((base.y as f64, base.h as f64)) as f32);
            let pad = list(&o, "Padding", &word);
            let pad: [f32; 4] = std::array::from_fn(|i| pad.get(i).copied().flatten().unwrap_or(0.0).max(0.0));
            let side = |key| o.number(key).map(|v| v.max(0.0) as f32);
            let hidden = o.on("Hidden");
            let past = self.past.entry(low.clone()).or_default();
            let mut d = Drawing { o: &o, now: &now, live, canvas, at: (at.0 + pad[0], at.1 + pad[1]), w: side("W"), h: side("H"), out: vec![] };
            let (inner, shift) = d.meter(past, push);
            let what = std::mem::take(&mut d.out);
            let outer = rect(at.0 + shift.0, at.1 + shift.1, inner.0 + pad[0] + pad[2], inner.1 + pad[1] + pad[3]);
            let mut all = vec![];
            all.extend(solid(&o, outer, &word, None));
            all.extend(what);
            let matrix = o.text("TransformationMatrix").map(|t| t.split(';').filter_map(|v| math::number(v, &word)).map(|v| v as f32).collect::<Vec<_>>());
            let matrix = matrix.and_then(|v| Matrix::try_from(v).ok()).unwrap_or(STILL);
            let smooth = o.on("AntiAlias") || matches!(o.text("Meter").unwrap_or_default().trim().to_lowercase().as_str(), "string" | "shape");
            // Without the shift: the next one lies next to where this one was put.
            let own = rect(at.0, at.1, outer.w, outer.h);
            before.insert(inside, if hidden { rect(own.x, own.y, 0.0, 0.0) } else { own });
            if let Some(i) = inside {
                items[i].form = true;
            }
            items.push(Item { name: m.name.clone(), area: outer, inside, form: false, hidden, smooth, matrix, what: all });
            drop(word);
            live.places.insert(low.clone(), outer);
        }
        self.whole(skin, live, host, canvas, items)
    }
    /// The skin around its meters.
    fn whole(&mut self, skin: &Skin, live: &Live, host: &dyn Host, canvas: &dyn Canvas, items: Vec<Item>) -> Scene {
        let empty = Section::default();
        let now = live.now(skin, host);
        let o = Options::new(skin, skin.ini.section("Rainmeter").unwrap_or(&empty), &now, None);
        let word = numbers(&now);
        let far = |f: fn(&Rect) -> f32| items.iter().filter(|i| !i.hidden && i.inside.is_none()).map(|i| f(&i.area).ceil()).fold(0.0, f32::max);
        let mut size = (far(Rect::right), far(Rect::bottom));
        let margins = list(&o, "BackgroundMargins", &word);
        let margin: [f32; 4] = std::array::from_fn(|i| margins.get(i).copied().flatten().unwrap_or(0.0));
        let file = o.text("Background").filter(|b| !b.trim().is_empty()).map(|b| file(&b, None, &now));
        let own = file.as_deref().and_then(|f| canvas.image(f));
        let mode = o.number("BackgroundMode").unwrap_or(1.0) as i64;
        match (mode, own) {
            (2, _) => size = (size.0.max(margin[0]) + margin[2], size.1.max(margin[1]) + margin[3]),
            (0 | 3 | 4, Some(own)) => size = (size.0.max(own.0), size.1.max(own.1)),
            _ => {}
        }
        for (key, v) in [("SkinWidth", &mut size.0), ("SkinHeight", &mut size.1)] {
            if let Some(n) = o.number(key).filter(|n| *n > 0.0) {
                *v = n as f32;
            }
        }
        size = (size.0.min(WIDE as f32), size.1.min(WIDE as f32));
        let area = rect(0.0, 0.0, size.0, size.1);
        let mut ground = vec![];
        match (mode, own.and(file)) {
            (2, _) => ground.extend(solid(&o, area, &word, Some(Color { r: 0.5, g: 0.5, b: 0.5, a: 1.0 }))),
            (0 | 3 | 4, Some(file)) => {
                let fit = match mode {
                    3 => Fit::Margins(margin),
                    4 => Fit::Tile,
                    _ => Fit::Stretch,
                };
                let area = own.filter(|_| mode == 0).map_or(area, |own| rect(0.0, 0.0, own.0, own.1));
                ground.push(What::Image { picture: Picture { file, part: None, fit, colors: None, flip: (false, false), turn: 0.0 }, area, shown: area });
            }
            _ => {}
        }
        Scene { size, ground, items }
    }
}

/// `SolidColor`, or the way from it to `SolidColor2`.
fn solid(o: &Options, area: Rect, word: &dyn Fn(&str) -> Option<f64>, or: Option<Color>) -> Option<What> {
    let first = o.text("SolidColor").and_then(|c| color(&c, word)).or(or)?;
    let paint = match o.text("SolidColor2").and_then(|c| color(&c, word)) {
        Some(second) => Paint::across(area, (o.number("GradientAngle").unwrap_or(0.0) as f32).to_radians(), vec![(0.0, first), (1.0, second)]),
        None => Paint::Plain(first),
    };
    paint.seen().then(|| What::Shape { outline: Outline::path(rectangle(area, 0.0, 0.0)), fill: Some(paint), stroke: None })
}
/// Numbers with commas between them. `*` leaves one out.
fn read_list(s: &str, word: &dyn Fn(&str) -> Option<f64>) -> Vec<Option<f32>> {
    commas(s).iter().map(|v| math::number(v, word).map(|v| v as f32)).collect()
}
fn list(o: &Options, key: &str, word: &dyn Fn(&str) -> Option<f64>) -> Vec<Option<f32>> {
    o.text(key).filter(|t| !t.trim().is_empty()).map_or(vec![], |t| read_list(&t, word))
}
/// The whole path of a picture. Without an ending it is a PNG, and without a folder it lies with the skin.
fn file(name: &str, folder: Option<String>, names: &dyn Names) -> String {
    let name = name.trim().trim_matches('"').replace('/', "\\");
    let whole = |s: &str| s.starts_with('\\') || s.as_bytes().get(1) == Some(&b':');
    let join = |a: &str, b: &str| if a.is_empty() || a.ends_with('\\') { format!("{a}{b}") } else { format!("{a}\\{b}") };
    let mut path = match folder.filter(|f| !f.trim().is_empty()) {
        Some(f) if !whole(&name) => join(&f.trim().replace('/', "\\"), &name),
        _ => name,
    };
    if !whole(&path) {
        path = join(&names.variable("CURRENTPATH").unwrap_or_default(), &path);
    }
    if !path.rsplit('\\').next().is_some_and(|n| n.contains('.')) {
        path += ".png";
    }
    path
}
fn nth(key: &str, n: usize) -> String {
    if n == 1 {
        key.into()
    } else {
        format!("{key}{n}")
    }
}

struct Drawing<'a> {
    o: &'a Options<'a>,
    now: &'a Now<'a>,
    live: &'a Live,
    canvas: &'a dyn Canvas,
    at: Point,
    w: Option<f32>,
    h: Option<f32>,
    out: Vec<What>,
}
impl Drawing<'_> {
    fn color(&self, key: &str) -> Option<Color> {
        color(&self.o.text(key)?, &numbers(self.now))
    }
    fn n(&self, key: &str) -> Option<f32> {
        self.o.number(key).map(|v| v as f32)
    }
    fn is(&self, key: &str, what: &str) -> bool {
        self.o.text(key).is_some_and(|v| v.trim().eq_ignore_ascii_case(what))
    }
    fn measure(&self, n: usize) -> Option<String> {
        self.o.text(&nth("MeasureName", n)).map(|m| m.trim().to_string()).filter(|m| !m.is_empty())
    }
    fn area(&self) -> Rect {
        rect(self.at.0, self.at.1, self.w.unwrap_or(0.0), self.h.unwrap_or(0.0))
    }
    /// How large it is, and how far it lies from where it was put.
    fn meter(&mut self, past: &mut VecDeque<Vec<f64>>, push: bool) -> (Point, Point) {
        let mut size = (self.w.unwrap_or(0.0), self.h.unwrap_or(0.0));
        let mut shift = (0.0, 0.0);
        match self.o.text("Meter").unwrap_or_default().trim().to_lowercase().as_str() {
            "string" => (size, shift) = self.string(),
            "image" => size = self.image(),
            "bitmap" | "button" => size = self.frames(),
            "bar" => size = self.bar(),
            "shape" => size = self.shapes(),
            "roundline" => self.roundline(),
            "rotator" => self.rotator(),
            "line" => self.chart(past, push, true),
            "histogram" => self.chart(past, push, false),
            _ => {}
        }
        (size, shift)
    }

    fn string(&mut self) -> (Point, Point) {
        let o = self.o;
        let mut text = o.text("Text").unwrap_or_else(|| if self.measure(1).is_some() { "%1".into() } else { String::new() });
        let mut values = vec![];
        while let Some(m) = self.measure(values.len() + 1) {
            values.push(self.value(&m));
        }
        // From the last, so that %10 is not taken for %1.
        for (i, v) in values.iter().enumerate().rev() {
            text = text.replace(&format!("%{}", i + 1), v);
        }
        text = format!("{}{text}{}", o.text("Prefix").unwrap_or_default(), o.text("Postfix").unwrap_or_default());
        text = match o.text("StringCase").unwrap_or_default().trim().to_lowercase().as_str() {
            "upper" => text.to_uppercase(),
            "lower" => text.to_lowercase(),
            "proper" => {
                let mut first = true;
                text.chars()
                    .flat_map(|c| {
                        let up = std::mem::replace(&mut first, !c.is_alphanumeric() && c != '\'');
                        if up {
                            c.to_uppercase().collect::<Vec<_>>()
                        } else {
                            c.to_lowercase().collect()
                        }
                    })
                    .collect()
            }
            _ => text,
        };
        let style = o.text("StringStyle").unwrap_or_default().to_lowercase();
        let align = o.text("StringAlign").unwrap_or_default().trim().to_lowercase();
        // `CenterCenter` is both, `Center` alone only across.
        let (across, down) = [("left", Along::Start), ("center", Along::Middle), ("right", Along::End), ("justify", Along::Both)]
            .into_iter()
            .find_map(|(n, a)| align.strip_prefix(n).map(|r| (a, r)))
            .unwrap_or((Along::Start, &align));
        let down = match down {
            "center" => Along::Middle,
            "bottom" => Along::End,
            _ => Along::Start,
        };
        let clip = o.number("ClipString").unwrap_or(0.0) as i64;
        let look = Look {
            face: o.text("FontFace").filter(|f| !f.trim().is_empty()).unwrap_or_else(|| "Arial".into()),
            size: (self.n("FontSize").unwrap_or(10.0) * 96.0 / 72.0).clamp(0.0, 4000.0),
            weight: self.n("FontWeight").map_or(if style.contains("bold") { 700 } else { 400 }, |w| w.clamp(1.0, 999.0) as u16),
            italic: style.contains("italic"),
            across,
            down,
            wrap: match clip {
                1 => Wrap::Cut,
                2 => Wrap::Flow,
                _ => Wrap::No,
            },
            trailing: o.on("TrailingSpaces"),
        };
        let (most, tall) = (self.w.or(self.n("ClipStringW").filter(|_| clip == 2)), self.h.or(self.n("ClipStringH").filter(|_| clip == 2)));
        let own = if self.w.is_some() && self.h.is_some() { (0.0, 0.0) } else { self.canvas.text(&text, &look, most.filter(|_| look.wrap == Wrap::Flow)) };
        let own = (most.map_or(own.0, |m| own.0.min(m)), tall.map_or(own.1, |t| own.1.min(t)));
        let size = (self.w.unwrap_or(own.0.ceil()), self.h.unwrap_or(own.1.ceil()));
        // It lies around the place that was given.
        let part = |a| match a {
            Along::Middle => -0.5,
            Along::End => -1.0,
            _ => 0.0,
        };
        let shift = (size.0 * part(across), size.1 * part(down));
        let area = rect(self.at.0 + shift.0, self.at.1 + shift.1, size.0, size.1);
        let effect = match o.text("StringEffect").unwrap_or_default().trim().to_lowercase().as_str() {
            "shadow" => Some(Effect::Shadow),
            "border" => Some(Effect::Border),
            _ => None,
        };
        let black = Color { r: 0.0, g: 0.0, b: 0.0, a: 1.0 };
        let effect = effect.map(|e| (e, self.color("FontEffectColor").unwrap_or(black)));
        if !text.is_empty() && look.size > 0.0 {
            self.out.push(What::Text { text, look, area, color: self.color("FontColor").unwrap_or(black), effect, radians: self.n("Angle").unwrap_or(0.0), about: self.at });
        }
        (size, shift)
    }
    /// A measure as a text shows it.
    fn value(&self, name: &str) -> String {
        let o = self.o;
        let Some(text) = self.live.text(name) else { return String::new() };
        let percent = o.on("Percentual");
        if !percent && !self.live.plain(name) {
            return text.into();
        }
        let auto = o.text("AutoScale").unwrap_or_default().trim().to_lowercase();
        let scale = o.text("Scale").unwrap_or_else(|| "1".into());
        let by = if auto.starts_with(['1', '2']) { 1.0 } else { o.number("Scale").filter(|s| *s != 0.0).unwrap_or(1.0) };
        let mut v = if percent { self.live.part(name).unwrap_or(0.0) * 100.0 } else { self.live.number(name).unwrap_or(0.0) / by };
        let scaled = !percent && auto.starts_with(['1', '2']);
        let places = o.number("NumOfDecimals").filter(|n| *n >= 0.0).map_or(((scaled || !percent && scale.contains('.')) && !text.is_empty()) as usize, |n| n.min(20.0) as usize);
        if !scaled {
            return decimals(v, places, false);
        }
        let k = if auto.starts_with('1') { 1024.0 } else { 1000.0 };
        let mut unit = 0;
        while (v.abs() >= k || unit == 0 && auto.ends_with('k')) && unit < 5 {
            v /= k;
            unit += 1;
        }
        format!("{} {}", decimals(v, places, false), ["", "k", "M", "G", "T", "P"][unit])
    }

    /// A picture with its general options, and how large it is by itself. `key` stands before the name of each.
    fn picture(&self, name: &str, key: &str) -> Option<(Picture, Point)> {
        let o = self.o;
        let get = |k: &str| format!("{key}{k}");
        let file = file(name, o.text(&get("ImagePath")), self.now);
        let own = self.canvas.image(&file)?;
        let word = numbers(self.now);
        let crop = list(o, &get("ImageCrop"), &word);
        let part = match crop[..] {
            [Some(x), Some(y), Some(w), Some(h), ..] => {
                let from = match crop.get(4).copied().flatten().unwrap_or(1.0) as i64 {
                    2 => (own.0, 0.0),
                    3 => own,
                    4 => (0.0, own.1),
                    5 => (own.0 / 2.0, own.1 / 2.0),
                    _ => (0.0, 0.0),
                };
                Some(rect(from.0 + x, from.1 + y, w.max(0.0), h.max(0.0)))
            }
            _ => None,
        };
        let flip = o.text(&get("ImageFlip")).unwrap_or_default().trim().to_lowercase();
        let turn = self.n(&get("ImageRotate")).unwrap_or(0.0);
        let mut size = part.map_or(own, |p| (p.w, p.h));
        if turn != 0.0 {
            let (s, c) = turn.to_radians().sin_cos();
            size = ((size.0 * c.abs() + size.1 * s.abs()).round(), (size.0 * s.abs() + size.1 * c.abs()).round());
        }
        let flip = (matches!(flip.as_str(), "horizontal" | "both"), matches!(flip.as_str(), "vertical" | "both"));
        Some((Picture { file, part, fit: Fit::Stretch, colors: self.colors(key), flip, turn }, size))
    }
    fn colors(&self, key: &str) -> Option<[[f32; 5]; 5]> {
        let o = self.o;
        let none: [[f32; 5]; 5] = std::array::from_fn(|i| std::array::from_fn(|j| (i == j) as u8 as f32));
        let word = numbers(self.now);
        let mut m = none;
        let mut own = false;
        for (i, row) in m.iter_mut().enumerate() {
            let Some(t) = o.text(&format!("{key}ColorMatrix{}", i + 1)) else { continue };
            own = true;
            for (to, v) in row.iter_mut().zip(t.split(';')) {
                *to = math::number(v, &word).unwrap_or(0.0) as f32;
            }
        }
        if !own {
            let c = self.color(&format!("{key}ImageTint")).unwrap_or(Color { r: 1.0, g: 1.0, b: 1.0, a: 1.0 });
            let tint = [c.r, c.g, c.b];
            let grey = o.on(&format!("{key}Greyscale"));
            for (i, light) in [0.299, 0.587, 0.114].into_iter().enumerate() {
                for j in 0..3 {
                    m[i][j] = tint[j] * if grey { light } else { (i == j) as u8 as f32 };
                }
            }
            m[3][3] = self.n(&format!("{key}ImageAlpha")).map_or(c.a, |a| (a / 255.0).clamp(0.0, 1.0));
        }
        (m != none).then_some(m)
    }
    fn image(&mut self) -> Point {
        let o = self.o;
        let mut name = o.text("ImageName");
        let mut n = 1;
        let mut values = vec![];
        while let Some(m) = self.measure(n) {
            values.push(self.live.text(&m).unwrap_or_default().to_string());
            n += 1;
        }
        if name.is_none() {
            name = values.first().cloned();
        }
        let mut name = name.unwrap_or_default();
        for (i, v) in values.iter().enumerate().rev() {
            name = name.replace(&format!("%{}", i + 1), v);
        }
        let given = (self.w.unwrap_or(0.0), self.h.unwrap_or(0.0));
        if name.trim().is_empty() {
            return given;
        }
        let Some((mut p, own)) = self.picture(&name, "") else { return given };
        let size = match (self.w, self.h) {
            (Some(w), Some(h)) => (w, h),
            (Some(w), None) if own.0 > 0.0 => (w, (w * own.1 / own.0).round()),
            (None, Some(h)) if own.1 > 0.0 => ((h * own.0 / own.1).round(), h),
            _ => own,
        };
        let margins = list(o, "ScaleMargins", &numbers(self.now));
        p.fit = match o.number("PreserveAspectRatio").unwrap_or(0.0) as i64 {
            _ if o.on("Tile") => Fit::Tile,
            1 => Fit::Inside,
            2 => Fit::Cover,
            _ if margins.len() == 4 => Fit::Margins(std::array::from_fn(|i| margins[i].unwrap_or(0.0).max(0.0))),
            _ => Fit::Stretch,
        };
        let area = rect(self.at.0, self.at.1, size.0, size.1);
        self.out.push(What::Image { picture: p, area, shown: area });
        size
    }
    /// A strip of pictures, of which one is shown.
    fn frames(&mut self) -> Point {
        let button = self.is("Meter", "Button");
        let Some((mut p, own)) = self.o.text(if button { "ButtonImage" } else { "BitmapImage" }).and_then(|n| self.picture(&n, "")) else { return self.area().into_size() };
        let n = if button { 3.0 } else { self.n("BitmapFrames").unwrap_or(1.0).max(1.0).floor() };
        // Side by side if it is wider than high.
        let wide = own.0 > own.1;
        let one = if wide { (own.0 / n, own.1) } else { (own.0, own.1 / n) };
        let digits = self.n("BitmapDigits").unwrap_or(0.0).clamp(0.0, 32.0) as usize;
        let mut shown = vec![0.0];
        if !button {
            let name = self.measure(1);
            let (v, part) = name.map_or((0.0, 0.0), |m| (self.live.number(&m).unwrap_or(0.0), self.live.part(&m).unwrap_or(0.0)));
            if self.o.on("BitmapExtend") {
                let mut left = v.abs() as u64;
                shown.clear();
                while shown.is_empty() || if digits > 0 { shown.len() < digits } else { left > 0 && shown.len() < 32 } {
                    shown.push((left % n as u64) as f32);
                    left /= (n as u64).max(2);
                }
                shown.reverse();
            } else {
                shown = vec![(part as f32 * n).floor().min(n - 1.0)];
            }
        }
        let gap = self.n("BitmapSeparation").unwrap_or(0.0);
        let from = p.part.map_or((0.0, 0.0), |p| (p.x, p.y));
        for (i, f) in shown.iter().enumerate() {
            p.part = Some(if wide { rect(from.0 + f * one.0, from.1, one.0, one.1) } else { rect(from.0, from.1 + f * one.1, one.0, one.1) });
            let area = rect(self.at.0 + i as f32 * (one.0 + gap), self.at.1, one.0, one.1);
            self.out.push(What::Image { picture: p.clone(), area, shown: area });
        }
        (shown.len() as f32 * (one.0 + gap) - gap, one.1)
    }
    fn bar(&mut self) -> Point {
        let v = self.measure(1).and_then(|m| self.live.part(&m)).unwrap_or(0.0) as f32;
        let picture = self.o.text("BarImage").filter(|n| !n.trim().is_empty()).and_then(|n| self.picture(&n, ""));
        let size = picture.as_ref().map_or(self.area().into_size(), |p| p.1);
        let a = rect(self.at.0, self.at.1, size.0, size.1);
        let (flat, flip) = (self.is("BarOrientation", "Horizontal"), self.o.on("Flip"));
        let border = picture.as_ref().map_or(0.0, |_| self.n("BarBorder").unwrap_or(0.0).max(0.0));
        let full = if flat { a.w } else { a.h };
        let long = (border * 2.0 + (full - border * 2.0).max(0.0) * v).min(full);
        // Upright ones grow from below.
        let shown = match (flat, flip) {
            (true, false) => rect(a.x, a.y, long, a.h),
            (true, true) => rect(a.right() - long, a.y, long, a.h),
            (false, false) => rect(a.x, a.bottom() - long, a.w, long),
            (false, true) => rect(a.x, a.y, a.w, long),
        };
        if shown.w > 0.0 && shown.h > 0.0 {
            match picture {
                Some((picture, _)) => self.out.push(What::Image { picture, area: a, shown }),
                None => {
                    let green = Color { r: 0.0, g: 128.0 / 255.0, b: 0.0, a: 1.0 };
                    self.fill(rectangle(shown, 0.0, 0.0), self.color("BarColor").unwrap_or(green));
                }
            }
        }
        size
    }
    fn fill(&mut self, steps: Vec<Step>, c: Color) {
        self.out.push(What::Shape { outline: Outline::path(steps), fill: Some(Paint::Plain(c)), stroke: None });
    }
    /// How far a hand has turned; without a measure all the way.
    fn turn(&self) -> f32 {
        let Some(m) = self.measure(1) else { return 1.0 };
        match self.o.number("ValueRemainder").filter(|r| *r > 0.0) {
            Some(r) => {
                let v = self.live.ticks(&m).map_or_else(|| self.live.number(&m).unwrap_or(0.0), |t| (t / crate::time::SECOND) as f64);
                (v.rem_euclid(r) / r) as f32
            }
            None => self.live.part(&m).unwrap_or(0.0) as f32,
        }
    }
    fn roundline(&mut self) {
        let at = if self.w.is_some() || self.h.is_some() { self.area().center_point() } else { self.at };
        let v = self.turn();
        let n = |key| self.n(key).unwrap_or(0.0);
        let mut by = n("RotationAngle");
        if self.n("ControlAngle").is_none_or(|c| c != 0.0) {
            by *= v;
        }
        let solid = self.o.on("Solid");
        let from = n("StartAngle");
        let near = n("LineStart") + if self.o.on("ControlStart") { n("StartShift") * v } else { 0.0 };
        let far = n("LineLength") + if self.o.on("ControlLength") { n("LengthShift") * v } else { 0.0 };
        let c = self.color("LineColor").unwrap_or(Color { r: 1.0, g: 1.0, b: 1.0, a: 1.0 });
        let on = |a: f32, r: f32| (at.0 + r * a.cos(), at.1 + r * a.sin());
        if !solid {
            let a = if self.n("ControlAngle").is_some_and(|c| c == 0.0) { from } else { from + by };
            let steps = vec![Step::Move(on(a, near)), Step::Line(on(a, far))];
            self.out.push(What::Shape { outline: Outline::path(steps), fill: None, stroke: Some(Stroke::plain(c, self.n("LineWidth").unwrap_or(1.0))) });
            return;
        }
        if by == 0.0 {
            return;
        }
        let by = by.clamp(-TAU, TAU);
        let mut steps = vec![Step::Move(on(from, far))];
        steps.extend(sweep(at, (far, far), from, by));
        if by.abs() >= TAU - 1e-4 {
            // A whole ring has no seam.
            steps.push(Step::Close);
            if near > 0.0 {
                steps.push(Step::Move(on(from, near)));
                steps.extend(sweep(at, (near, near), from, by));
                steps.push(Step::Close);
            }
        } else {
            steps.push(Step::Line(on(from + by, near)));
            if near > 0.0 {
                steps.extend(sweep(at, (near, near), from + by, -by));
            }
            steps.push(Step::Close);
        }
        self.fill(steps, c);
    }
    fn rotator(&mut self) {
        let Some((p, own)) = self.o.text("ImageName").and_then(|n| self.picture(&n, "")) else { return };
        let a = self.area();
        let angle = self.n("StartAngle").unwrap_or(0.0) + self.n("RotationAngle").unwrap_or(TAU) * self.turn();
        let hold = (self.n("OffsetX").unwrap_or(0.0), self.n("OffsetY").unwrap_or(0.0));
        let area = rect(a.cx() - hold.0, a.cy() - hold.1, own.0, own.1);
        self.out.push(What::Turned { picture: p, area, about: a.center_point(), radians: angle });
    }
    /// The last values of some measures, as lines or as areas.
    fn chart(&mut self, past: &mut VecDeque<Vec<f64>>, push: bool, lines: bool) {
        let a = self.area();
        let flat = self.is("GraphOrientation", "Horizontal");
        let (long, high) = if flat { (a.h, a.w) } else { (a.w, a.h) };
        let many = if lines { self.n("LineCount").unwrap_or(1.0).clamp(1.0, 64.0) as usize } else { 2 };
        let names: Vec<Option<String>> = (1..=many).map(|n| self.measure(n).or_else(|| self.o.text("SecondaryMeasureName").filter(|_| !lines && n == 2))).collect();
        if push {
            past.push_front(names.iter().map(|m| m.as_ref().and_then(|m| self.live.number(m)).unwrap_or(0.0)).collect());
        }
        past.truncate((long.ceil() as usize + 1).min(WIDE));
        let scale: Vec<f64> = (1..=many).map(|n| if lines { self.o.number(&nth("Scale", n)).unwrap_or(1.0) } else { 1.0 }).collect();
        let auto = self.o.on("AutoScale");
        let ranges: Vec<(f64, f64)> = names.iter().map(|m| m.as_ref().and_then(|m| self.live.range(m)).unwrap_or((0.0, 0.0))).collect();
        let top = if auto { past.iter().flat_map(|v| v.iter().zip(&scale)).map(|(v, s)| v * s).fold(0.0, f64::max) } else { ranges.iter().map(|r| r.1).fold(0.0, f64::max) };
        let share = |n: usize, v: &Vec<f64>| {
            let v = v.get(n).copied().unwrap_or(0.0) * scale[n];
            let (low, top) = if lines || auto { (0.0, top) } else { ranges[n] };
            if top > low {
                ((v - low) / (top - low)).clamp(0.0, 1.0) as f32
            } else {
                0.0
            }
        };
        let (left, flip) = (self.is("GraphStart", "Left"), self.o.on("Flip"));
        // Along the chart and up from its ground.
        let on = |i: f32, up: f32| {
            let along = if left { i } else { long - i };
            let up = if flip { up } else { high - up };
            if flat {
                (a.x + up, a.y + along)
            } else {
                (a.x + along, a.y + up)
            }
        };
        if !lines {
            let color = |key, r, g| self.color(key).unwrap_or(Color { r, g, b: 0.0, a: 1.0 });
            let (first, second, both) = (color("PrimaryColor", 0.0, 128.0 / 255.0), color("SecondaryColor", 1.0, 0.0), color("BothColor", 1.0, 1.0));
            // Each value is one point wide.
            let area = |low: &dyn Fn(&Vec<f64>) -> f32, up: &dyn Fn(&Vec<f64>) -> f32| {
                let mut steps = vec![];
                for (i, v) in past.iter().enumerate().take(long.ceil() as usize) {
                    let (from, to) = ((low(v) * high).round(), (up(v) * high).round());
                    if to > from {
                        let (i, j) = (i as f32, (i as f32 + 1.0).min(long));
                        steps.extend([Step::Move(on(i, from)), Step::Line(on(i, to)), Step::Line(on(j, to)), Step::Line(on(j, from)), Step::Close]);
                    }
                }
                steps
            };
            let least = |v: &Vec<f64>| if names[1].is_some() { share(0, v).min(share(1, v)) } else { 0.0 };
            let parts = [(area(&least, &|v| share(0, v)), first), (area(&least, &|v| if names[1].is_some() { share(1, v) } else { 0.0 }), second), (area(&|_| 0.0, &least), both)];
            for (steps, c) in parts.into_iter().filter(|p| !p.0.is_empty()) {
                self.fill(steps, c);
            }
            return;
        }
        if self.o.on("HorizontalLines") {
            let c = self.color("HorizontalLineColor").unwrap_or(Color { r: 0.0, g: 0.0, b: 0.0, a: 1.0 });
            let steps = (1..4).flat_map(|i| [Step::Move(on(0.0, high * i as f32 / 4.0)), Step::Line(on(long, high * i as f32 / 4.0))]).collect();
            self.out.push(What::Shape { outline: Outline::path(steps), fill: None, stroke: Some(Stroke::plain(c, 1.0)) });
        }
        for n in 0..many {
            let steps: Vec<Step> = past.iter().enumerate().map(|(i, v)| on(i as f32, share(n, v) * high)).enumerate().map(|(i, p)| if i == 0 { Step::Move(p) } else { Step::Line(p) }).collect();
            if steps.len() < 2 {
                continue;
            }
            let mut s = Stroke::plain(self.color(&nth("LineColor", n + 1)).unwrap_or(Color { r: 1.0, g: 1.0, b: 1.0, a: 1.0 }), self.n("LineWidth").unwrap_or(1.0));
            s.corner = corner(&self.o.text("LineJoin").unwrap_or_default());
            s.miter = self.n("MiterLimit").filter(|m| *m > 0.0).unwrap_or(10.0);
            self.out.push(What::Shape { outline: Outline::path(steps), fill: None, stroke: Some(s) });
        }
    }

    fn shapes(&mut self) -> Point {
        let mut all: Vec<(String, Option<Form>)> = vec![];
        loop {
            let key = nth("Shape", all.len() + 1);
            let Some(t) = self.o.text(&key) else { break };
            let form = self.form(&t, &mut all);
            all.push((key.to_lowercase(), form));
        }
        let mut far = (0.0f32, 0.0f32);
        for f in all.into_iter().filter_map(|a| a.1) {
            let b = f.outline.bounds();
            let line = f.stroke.as_ref().map_or(0.0, |s| s.width / 2.0);
            far = (far.0.max((b.right() + line).ceil()), far.1.max((b.bottom() + line).ceil()));
            let there = [1.0, 0.0, 0.0, 1.0, self.at.0, self.at.1];
            let stroke = f.stroke.map(|s| Stroke { paint: s.paint.moved(&there), ..s });
            self.out.push(What::Shape { outline: f.outline.moved(&there), fill: f.fill.map(|p| p.moved(&there)), stroke });
        }
        (self.w.unwrap_or(far.0), self.h.unwrap_or(far.1))
    }
    /// `Rectangle 0,0,10,10 | Fill Color 255,0,0 | …`
    fn form(&self, text: &str, others: &mut [(String, Option<Form>)]) -> Option<Form> {
        let word = numbers(self.now);
        let mut parts = text.split('|').map(str::trim);
        let (kind, rest) = head(parts.next()?);
        let v = read_list(rest, &word);
        let n = |i: usize| v.get(i).copied().flatten();
        let mut open = false;
        let mut base: Option<Form> = None;
        let mut children = 0;
        let outline = match kind.to_lowercase().as_str() {
            "rectangle" => {
                let rx = n(4).unwrap_or(0.0);
                Outline::path(rectangle(rect(n(0)?, n(1)?, n(2)?, n(3)?), rx, n(5).unwrap_or(rx)))
            }
            "ellipse" => Outline::path(ellipse(n(0)?, n(1)?, n(2)?, n(3).or(n(2))?)),
            "line" => {
                open = true;
                Outline::path(vec![Step::Move((n(0)?, n(1)?)), Step::Line((n(2)?, n(3)?))])
            }
            "arc" => {
                let from = (n(0)?, n(1)?);
                let mut s = vec![Step::Move(from)];
                s.extend(arc_to(from, &v[2..])?);
                open = !ends(&mut s, n(9));
                Outline::path(s)
            }
            "curve" => {
                let from = (n(0)?, n(1)?);
                let mut s = vec![Step::Move(from)];
                // One handle and an ending, or two handles.
                let two = v.len() >= 8;
                s.extend(curve_to(from, &v[2..if two { 8 } else { v.len().min(6) }])?);
                open = !ends(&mut s, if two { n(8) } else { n(6) });
                Outline::path(s)
            }
            low @ ("path" | "path1") => {
                let t = self.o.text(rest)?;
                let mut s = vec![];
                let mut at = (0.0, 0.0);
                open = true;
                for (i, p) in t.split('|').map(str::trim).enumerate() {
                    if i == 0 {
                        let v = read_list(p, &word);
                        at = (v.first().copied()??, v.get(1).copied()??);
                        s.push(Step::Move(at));
                        continue;
                    }
                    let (what, rest) = head(p);
                    let v = read_list(rest, &word);
                    let steps = match what.to_lowercase().as_str() {
                        "lineto" => vec![Step::Line((v.first().copied()??, v.get(1).copied()??))],
                        "arcto" => arc_to(at, &v)?,
                        "curveto" => curve_to(at, &v)?,
                        "closepath" => {
                            open = !ends(&mut s, v.first().copied().flatten());
                            continue;
                        }
                        _ => continue,
                    };
                    if let Some(Step::Line(p) | Step::Curve(_, _, p)) = steps.last() {
                        at = *p;
                    }
                    s.extend(steps);
                }
                Outline::Path { steps: s, whole: low == "path1" }
            }
            "combine" => {
                let mut take = |name: &str| others.iter_mut().find(|o| o.0 == name.trim().to_lowercase()).and_then(|o| o.1.take());
                let parent = take(rest)?;
                let mut with = vec![];
                for p in text.split('|').skip(1) {
                    let (how, child) = head(p.trim());
                    let how = match how.to_lowercase().as_str() {
                        "union" => Join::Union,
                        "intersect" => Join::Intersect,
                        "xor" => Join::Xor,
                        "exclude" => Join::Exclude,
                        _ => break,
                    };
                    children += 1;
                    with.extend(take(child).map(|c| (how, c.outline)));
                }
                let o = Outline::Joined(Box::new(parent.outline.clone()), with);
                base = Some(parent);
                o
            }
            _ => return None,
        };
        let mut mods: Vec<String> = vec![];
        for p in parts.skip(children) {
            match head(p) {
                (e, names) if e.eq_ignore_ascii_case("extend") => {
                    mods.extend(names.split(',').filter_map(|n| self.o.text(n.trim())).flat_map(|t| t.split('|').map(|p| p.trim().to_string()).collect::<Vec<_>>()))
                }
                _ => mods.push(p.into()),
            }
        }
        let white = Color { r: 1.0, g: 1.0, b: 1.0, a: 1.0 };
        let mut f = base.map(|b| Form { outline: outline.clone(), ..b }).unwrap_or_else(|| Form {
            outline,
            fill: (!open).then_some(Paint::Plain(white)),
            stroke: Some(Stroke::plain(Color { r: 0.0, g: 0.0, b: 0.0, a: 1.0 }, 1.0)),
        });
        self.modify(&mut f, &mods, &word);
        f.fill = f.fill.filter(Paint::seen);
        f.stroke = f.stroke.filter(|s| s.width > 0.0 && s.paint.seen());
        Some(f)
    }
    fn modify(&self, f: &mut Form, mods: &[String], word: &dyn Fn(&str) -> Option<f64>) {
        let b = f.outline.bounds();
        let mut order = vec!["rotate", "scale", "skew", "offset"];
        let mut moves: HashMap<&str, Matrix> = HashMap::new();
        for m in mods {
            let (what, rest) = head(m);
            let what = what.to_lowercase();
            let v = read_list(rest, word);
            let n = |i: usize, or: f32| v.get(i).copied().flatten().unwrap_or(or);
            // From the corner of the shape; else its middle.
            let hold = |i: usize| match (v.get(i).copied().flatten(), v.get(i + 1).copied().flatten()) {
                (Some(x), Some(y)) => (b.x + x, b.y + y),
                _ => b.center_point(),
            };
            if what == "fill" {
                f.fill = self.paint(rest, b, word).or(f.fill.take());
                continue;
            }
            if what == "stroke" {
                if let (Some(p), Some(s)) = (self.paint(rest, b, word), f.stroke.as_mut()) {
                    s.paint = p;
                }
                continue;
            }
            match what.as_str() {
                "rotate" => drop(moves.insert("rotate", about(turned(n(0, 0.0).to_radians()), hold(1)))),
                "scale" => {
                    let x = n(0, 1.0);
                    moves.insert("scale", about([x, 0.0, 0.0, n(1, x), 0.0, 0.0], hold(2)));
                }
                "skew" => {
                    let tan = |i| n(i, 0.0).clamp(-89.0, 89.0).to_radians().tan();
                    moves.insert("skew", about([1.0, tan(1), tan(0), 1.0, 0.0, 0.0], hold(2)));
                }
                "offset" => drop(moves.insert("offset", [1.0, 0.0, 0.0, 1.0, n(0, 0.0), n(1, 0.0)])),
                "transformorder" => {
                    let first: Vec<&str> = rest.split(',').filter_map(|w| ["rotate", "scale", "skew", "offset"].into_iter().find(|o| o.eq_ignore_ascii_case(w.trim()))).collect();
                    order.retain(|o| !first.contains(o));
                    order.splice(0..0, first);
                }
                _ => {}
            }
            let Some(s) = f.stroke.as_mut() else { continue };
            match what.as_str() {
                "strokewidth" => s.width = n(0, 1.0).max(0.0),
                "strokestartcap" => s.caps[0] = cap(rest),
                "strokeendcap" => s.caps[1] = cap(rest),
                "strokedashcap" => s.caps[2] = cap(rest),
                "strokedashes" => s.dashes = v.iter().map(|v| v.unwrap_or(0.0).max(0.0)).collect(),
                "strokedashoffset" => s.shift = n(0, 0.0),
                "strokelinejoin" => {
                    s.corner = corner(rest.split(',').next().unwrap_or_default());
                    s.miter = n(1, 10.0);
                }
                _ => {}
            }
            // Nothing but gaps would never end.
            if s.dashes.iter().sum::<f32>() <= 0.0 {
                s.dashes.clear();
            }
        }
        let m = order.iter().filter_map(|o| moves.get(o)).fold(STILL, |a, b| then(&a, b));
        if m != STILL {
            f.outline = f.outline.moved(&m);
            f.fill = f.fill.take().map(|p| p.moved(&m));
            f.stroke = f.stroke.take().map(|s| Stroke { paint: s.paint.moved(&m), ..s });
        }
    }
    /// `Color 255,0,0` or `LinearGradient Name`.
    fn paint(&self, s: &str, b: Rect, word: &dyn Fn(&str) -> Option<f64>) -> Option<Paint> {
        let (kind, rest) = head(s);
        let kind = kind.to_lowercase();
        if kind == "color" {
            return color(rest, word).map(Paint::Plain);
        }
        let t = self.o.text(rest)?;
        let mut parts = t.split('|');
        let v = read_list(parts.next()?, word);
        let n = |i: usize, or: f32| v.get(i).copied().flatten().unwrap_or(or);
        let mut stops: Vec<(f32, Color)> = parts
            .filter_map(|p| {
                let (c, at) = p.split_once(';')?;
                Some((math::number(at, word)?.clamp(0.0, 1.0) as f32, color(c, word)?))
            })
            .collect();
        stops.sort_by(|a, b| a.0.total_cmp(&b.0));
        if stops.is_empty() {
            return None;
        }
        match kind.trim_end_matches('1') {
            // Nought is from the right to the left.
            "lineargradient" => Some(Paint::across(b, n(0, 0.0).to_radians() + PI, stops)),
            "radialgradient" => Some(Paint::Radial { center: (b.cx() + n(0, 0.0), b.cy() + n(1, 0.0)), offset: (n(2, 0.0), n(3, 0.0)), radius: (n(4, b.w / 2.0), n(5, b.h / 2.0)), stops }),
            _ => None,
        }
    }
}
#[derive(Clone)]
struct Form {
    outline: Outline,
    fill: Option<Paint>,
    stroke: Option<Stroke>,
}
trait Size {
    fn into_size(self) -> Point;
}
impl Size for Rect {
    fn into_size(self) -> Point {
        (self.w, self.h)
    }
}
/// The first word and the rest.
fn head(s: &str) -> (&str, &str) {
    s.split_once(char::is_whitespace).map_or((s, ""), |(a, b)| (a, b.trim()))
}
/// Whether it goes back to where it began.
fn ends(s: &mut Vec<Step>, v: Option<f32>) -> bool {
    let is = v.is_some_and(|v| v != 0.0);
    if is {
        s.push(Step::Close);
    }
    is
}
fn arc_to(from: Point, v: &[Option<f32>]) -> Option<Vec<Step>> {
    let n = |i: usize| v.get(i).copied().flatten();
    let to = (n(0)?, n(1)?);
    let rx = n(2).unwrap_or_else(|| ((to.0 - from.0).powi(2) + (to.1 - from.1).powi(2)).sqrt() / 2.0);
    let on = |i| n(i).is_some_and(|v| v != 0.0);
    Some(arc(from, to, (rx, n(3).unwrap_or(rx)), n(4).unwrap_or(0.0).to_radians(), !on(5), on(6)))
}
fn curve_to(from: Point, v: &[Option<f32>]) -> Option<Vec<Step>> {
    let n = |i: usize| v.get(i).copied().flatten();
    let (to, a) = ((n(0)?, n(1)?), (n(2)?, n(3)?));
    Some(vec![match (n(4), n(5)) {
        (Some(x), Some(y)) => Step::Curve(a, (x, y), to),
        _ => {
            let two = |p: Point| (p.0 + (a.0 - p.0) * 2.0 / 3.0, p.1 + (a.1 - p.1) * 2.0 / 3.0);
            Step::Curve(two(from), two(to), to)
        }
    }])
}
fn cap(s: &str) -> Cap {
    match s.trim().to_lowercase().as_str() {
        "round" => Cap::Round,
        "square" => Cap::Square,
        "triangle" => Cap::Triangle,
        _ => Cap::Flat,
    }
}
fn corner(s: &str) -> Corner {
    match s.trim().to_lowercase().as_str() {
        "bevel" => Corner::Bevel,
        "round" => Corner::Round,
        "miterorbevel" => Corner::MiterOrBevel,
        _ => Corner::Miter,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::live::{Clock, Reading};
    use std::cell::Cell;
    struct Pc(Cell<f64>);
    impl Host for Pc {
        fn clock(&self) -> Clock {
            // Half past nine in the evening.
            Clock { ticks: 134_270_000_000_000_000 / 864_000_000_000 * 864_000_000_000 + (21 * 3600 + 1800) * crate::time::SECOND, ..Clock::default() }
        }
        fn uptime(&self) -> f64 {
            0.0
        }
        fn measure(&self, _: &str, kind: &str, _: &Options) -> Option<Reading> {
            Some(match kind {
                "cpu" => Reading { number: self.0.get(), text: None, range: Some((0.0, 100.0)) },
                "memory" => Reading { number: 1_610_612_736.0, text: None, range: Some((0.0, 3_221_225_472.0)) },
                _ => return None,
            })
        }
    }
    /// Each letter is as wide as half its size.
    struct Paper;
    impl Canvas for Paper {
        fn text(&self, text: &str, look: &Look, wide: Option<f32>) -> (f32, f32) {
            let w = text.chars().count() as f32 * look.size / 2.0;
            let lines = wide.map_or(1.0, |m| (w / m).ceil().max(1.0));
            (wide.map_or(w, |m| w.min(m)), lines * look.size)
        }
        fn image(&self, file: &str) -> Option<(f32, f32)> {
            file.ends_with("bg.png").then_some((40.0, 20.0)).or_else(|| file.ends_with("strip.png").then_some((100.0, 10.0)))
        }
    }
    struct Run(Skin, Live, Stage, Pc);
    fn run(text: &str) -> Run {
        let given = HashMap::from([("currentpath".to_string(), "C:\\Skins\\Clock\\".to_string())]);
        let s = Skin::read(text, &given, &|_| None);
        let l = Live::new(&s);
        Run(s, l, Stage::default(), Pc(Cell::new(25.0)))
    }
    impl Run {
        fn go(&mut self) -> Scene {
            self.1.update(&self.0, &self.3);
            self.2.show(&self.0, &mut self.1, &self.3, &Paper, true)
        }
    }
    fn texts(s: &Scene) -> Vec<&str> {
        s.items.iter().flat_map(|i| &i.what).filter_map(|w| if let What::Text { text, .. } = w { Some(text.as_str()) } else { None }).collect()
    }
    fn areas(s: &Scene) -> Vec<Rect> {
        s.items.iter().map(|i| i.area).collect()
    }
    fn bounds(w: &What) -> Rect {
        let What::Shape { outline, .. } = w else { panic!("{w:?}") };
        let b = outline.bounds();
        rect(b.x.round(), b.y.round(), b.w.round(), b.h.round())
    }
    #[test]
    fn where_the_meters_lie() {
        let mut r = run("[Rainmeter]\nBackgroundMode=2\nSolidColor=0,0,0,128\n[Back]\nMeter=Image\nW=200\nH=100\n[Name]\nMeter=String\nText=12345678\nFontSize=7.5\nX=10\nY=10\n[Bar]\nMeter=Bar\nX=r\nY=5R\nW=([Name:W] * 2)\nDynamicVariables=1\nH=8\n[Gone]\nMeter=String\nText=x\nHidden=1\nX=300\n[Last]\nMeter=String\nText=ab\nFontSize=7.5\nX=4R\nY=-2r\nPadding=1,2,3,4\n[Mid]\nMeter=String\nText=abcd\nFontSize=7.5\nStringAlign=CenterBottom\nX=100\nY=50");
        let s = r.go();
        assert_eq!(
            areas(&s),
            [rect(0.0, 0.0, 200.0, 100.0), rect(10.0, 10.0, 40.0, 10.0), rect(10.0, 25.0, 80.0, 8.0), rect(300.0, 0.0, 7.0, 14.0), rect(304.0, -2.0, 14.0, 16.0), rect(90.0, 40.0, 20.0, 10.0)]
        );
        assert_eq!(s.size, (318.0, 100.0));
        assert_eq!(s.ground.len(), 1);
    }
    #[test]
    fn numbers_in_texts() {
        let head = "[C]\nMeasure=CPU\n[M]\nMeasure=Memory\n[S]\nMeasure=String\nString=hello wORLD\n";
        let say = |o: &str| texts(&run(&format!("{head}[T]\nMeter=String\n{o}")).go()).join("");
        for (o, v) in [
            ("MeasureName=C\nPostfix=%", "25%"),
            ("MeasureName=C\nNumOfDecimals=2", "25.00"),
            ("MeasureName=C\nScale=10.0", "2.5"),
            ("MeasureName=M\nPercentual=1", "50"),
            ("MeasureName=M\nAutoScale=1\nText=%1B", "1.5 GB"),
            ("MeasureName=M\nAutoScale=2\nNumOfDecimals=0\nText=%1B", "2 GB"),
            ("MeasureName=C\nAutoScale=1k\nNumOfDecimals=3", "0.024 k"),
            ("MeasureName=S\nMeasureName2=C\nText=%2 %1\nStringCase=Proper", "25 Hello World"),
            ("Text=%1", "%1"),
        ] {
            assert_eq!(say(o), v, "{o}");
        }
    }
    #[test]
    fn bars_and_pictures() {
        let mut r = run("[C]\nMeasure=CPU\n[A]\nMeter=Bar\nMeasureName=C\nW=10\nH=100\n[B]\nMeter=Bar\nMeasureName=C\nBarOrientation=Horizontal\nFlip=1\nBarImage=bg\nBarBorder=4\n[I]\nMeter=Image\nImageName=bg\nW=80\nImageAlpha=51\n[Missing]\nMeter=Image\nImageName=no.png\n[N]\nMeter=Bitmap\nMeasureName=C\nBitmapImage=strip\nBitmapFrames=10\nBitmapExtend=1\nBitmapDigits=3");
        let s = r.go();
        assert_eq!(bounds(&s.items[0].what[0]), rect(0.0, 75.0, 10.0, 25.0));
        let What::Image { shown, area, .. } = &s.items[1].what[0] else { panic!() };
        assert_eq!((*shown, *area), (rect(24.0, 0.0, 16.0, 20.0), rect(0.0, 0.0, 40.0, 20.0)));
        let What::Image { picture, area, .. } = &s.items[2].what[0] else { panic!() };
        assert_eq!((picture.file.as_str(), *area, picture.colors.unwrap()[3][3]), ("C:\\Skins\\Clock\\bg.png", rect(0.0, 0.0, 80.0, 40.0), 0.2));
        assert!(s.items[3].what.is_empty());
        let parts: Vec<f32> = s.items[4].what.iter().map(|w| if let What::Image { picture, .. } = w { picture.part.unwrap().x } else { panic!() }).collect();
        assert_eq!(parts, [0.0, 20.0, 50.0]);
    }
    #[test]
    fn hands_and_rings() {
        let mut r = run("[T]\nMeasure=Time\n[C]\nMeasure=CPU\n[Hour]\nMeter=Roundline\nMeasureName=T\nValueRemainder=43200\nW=100\nH=100\nStartAngle=(Rad(-90))\nRotationAngle=(PI*2)\nLineLength=40\n[Ring]\nMeter=Roundline\nMeasureName=C\nW=100\nH=100\nStartAngle=0\nRotationAngle=(PI*2)\nLineStart=30\nLineLength=40\nSolid=1\n[Whole]\nMeter=Roundline\nX=50\nY=50\nRotationAngle=(PI*2)\nLineLength=10\nSolid=1");
        let s = r.go();
        // Half past nine: between nine and ten.
        assert_eq!(bounds(&s.items[0].what[0]), rect(11.0, 40.0, 39.0, 10.0));
        assert_eq!(bounds(&s.items[1].what[0]), rect(50.0, 50.0, 40.0, 40.0));
        assert_eq!(bounds(&s.items[2].what[0]), rect(40.0, 40.0, 20.0, 20.0));
    }
    #[test]
    fn charts_move_on() {
        let mut r = run(
            "[C]\nMeasure=CPU\n[L]\nMeter=Line\nMeasureName=C\nW=50\nH=100\n[H]\nMeter=Histogram\nMeasureName=C\nW=50\nH=100\n[Slow]\nMeter=Histogram\nMeasureName=C\nW=50\nH=100\nUpdateDivider=2",
        );
        r.go();
        r.3 .0.set(50.0);
        let s = r.go();
        assert_eq!(bounds(&s.items[0].what[0]), rect(49.0, 50.0, 1.0, 25.0));
        assert_eq!(bounds(&s.items[1].what[0]), rect(48.0, 50.0, 2.0, 50.0));
        assert_eq!(bounds(&s.items[2].what[0]), rect(49.0, 75.0, 1.0, 25.0));
        for _ in 0..200 {
            r.go();
        }
        assert!(r.2.past["l"].len() <= 51);
        // Only drawing it again changes nothing.
        let a = r.2.show(&r.0, &mut r.1, &r.3, &Paper, false);
        assert_eq!(a, r.2.show(&r.0, &mut r.1, &r.3, &Paper, false));
    }
    #[test]
    fn shapes() {
        let mut r = run("
[A]
Meter=Shape
X=5
Shape=Rectangle 0,0,20,10 | Fill LinearGradient G | StrokeWidth 0 | Rotate 90
Shape2=Ellipse 50,50,10 | Extend Look
Shape3=Path P | StrokeWidth 4 | StrokeDashes 2,1
Shape4=Rectangle 0,0,30,30 | StrokeWidth 0 | Fill Color 0,255,0
Shape5=Rectangle 20,0,30,30
Shape6=Combine Shape4 | Intersect Shape5 | Offset 100,0
Shape7=Nonsense 1,2
Look=Fill Color 255,0,0,128 | Stroke Color 0,0,255 | StrokeWidth 2
P=0,60 | LineTo 10,60 | ArcTo 20,70 | CurveTo 30,80,30,70 | ClosePath 1
G=180 | 255,0,0 ; 0.0 | 0,0,255 ; 1.0");
        let s = r.go();
        let w = &s.items[0].what;
        assert_eq!(w.iter().map(bounds).collect::<Vec<_>>(), [rect(10.0, -5.0, 10.0, 20.0), rect(45.0, 40.0, 20.0, 20.0), rect(5.0, 58.0, 30.0, 22.0), rect(125.0, 0.0, 10.0, 30.0)]);
        // The colours turn with it: red was on the left and is on top now.
        let What::Shape { fill: Some(Paint::Linear { from, to, .. }), stroke: None, .. } = &w[0] else { panic!("{:?}", w[0]) };
        assert!((from.1 + 5.0).abs() < 0.01 && (to.1 - 15.0).abs() < 0.01, "{from:?} {to:?}");
        let What::Shape { stroke: Some(l), .. } = &w[2] else { panic!() };
        assert_eq!((l.width, l.dashes.as_slice()), (4.0, &[2.0, 1.0][..]));
        let What::Shape { fill: Some(Paint::Plain(c)), stroke: None, .. } = &w[3] else { panic!("{:?}", w[3]) };
        assert_eq!(c.g, 1.0);
        assert_eq!(s.items[0].area, rect(5.0, 0.0, 130.0, 82.0));
    }
    #[test]
    fn containers() {
        let mut r = run("[Box]\nMeter=Shape\nX=100\nY=50\nW=60\nH=40\nShape=Ellipse 30,20,30,20\n[In]\nMeter=Image\nSolidColor=255,0,0\nW=10\nH=10\nX=5R\nY=3\nContainer=Box\n[In2]\nMeter=Image\nW=500\nH=10\nX=2R\nContainer=box\n[Out]\nMeter=Image\nX=R\nW=1\nH=1");
        let s = r.go();
        assert_eq!(areas(&s)[1..], [rect(105.0, 53.0, 10.0, 10.0), rect(117.0, 50.0, 500.0, 10.0), rect(160.0, 0.0, 1.0, 1.0)]);
        assert_eq!((s.items[0].form, s.items[1].inside, s.size), (true, Some(0), (161.0, 90.0)));
    }
    #[test]
    fn nonsense_is_no_trouble() {
        for o in [
            "Meter=Shape\nShape=Arc 1,2\nShape2=Curve\nShape3=Path\nShape4=Combine Shape9\nShape5=Line 1,2,3,4 | Fill | Rotate | StrokeDashes 0,0",
            "Meter=Line\nLineCount=1000000\nW=1000000000\nH=1",
            "Meter=Bitmap\nBitmapImage=strip\nBitmapFrames=0\nBitmapExtend=1",
            "Meter=Histogram",
            "Meter=Roundline\nSolid=1",
            "Meter=Image\nImageName=bg\nImageCrop=1,2,-5,x,9",
            "Meter=String\nText=a\nFontSize=-3",
            "Meter=\nContainer=A",
        ] {
            run(&format!("[A]\n{o}")).go();
        }
    }
}
