//! A small vocabulary for drawing interface: rounded boxes, text, icons, rings, charts.
//! All coordinates are device-independent pixels.
use crate::gfx::Gfx;
use crate::{faces, pixel};
use skew_shapes::color::{Color, Palette};
use skew_shapes::design::Design;
use skew_shapes::pixel::{notched, ring, Skin, CELL};
use skew_shapes::{rect, swirl, Rect};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use windows::core::*;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows_numerics::{Matrix3x2, Vector2};

const ICONS: &str = "Segoe Fluent Icons";
const ICONS_FALLBACK: &str = "Segoe MDL2 Assets";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextStyle {
    pub size: f32,
    pub weight: u16,
    pub align: Align,
    pub color: Color,
    /// Break into lines instead of ending with an ellipsis.
    pub wrap: bool,
}

type Key = (u32, u16, Align, bool, Letters);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Letters {
    Text,
    /// Signs of the icon font of Windows, and our own.
    Signs,
    OwnSigns,
}

/// Fonts; the same for every device.
pub struct Shared {
    dwrite: IDWriteFactory,
    formats: RefCell<HashMap<Key, IDWriteTextFormat>>,
    family: RefCell<(HSTRING, HSTRING)>,
    /// The language of the texts. It decides which typeface stands in for signs that the chosen one does not have.
    locale: RefCell<HSTRING>,
    round: ID2D1StrokeStyle,
    /// Figures of equal width, so clocks and percentages do not wobble.
    tabular: IDWriteTypography,
    widths: RefCell<Widths>,
    /// The colours of the blocky look, while it is the one chosen. Everything here asks for it.
    blocky: Cell<Option<Palette>>,
    /// The theme. It decides about letters, signs and the form of corners.
    design: Cell<Design>,
    /// The typefaces of the themes, loaded when the first of them is needed.
    faces: RefCell<Option<IDWriteFontCollection>>,
    /// What the radius of every corner is multiplied by.
    corners: Cell<f32>,
    /// Its typeface, loaded when it is first needed.
    letters: RefCell<Option<IDWriteFontCollection>>,
    /// The typeface was chosen by the person, who gets it in every look.
    chosen: Cell<bool>,
    /// Signs of the icon font as cells: sign, cells to its size.
    signs: RefCell<HashMap<(char, u32), Rc<pixel::Sign>>>,
    /// Texts that did not fit where they were drawn, once somebody asked for them.
    cut: RefCell<Option<std::collections::BTreeSet<String>>>,
}

/// The size of a line of text, by its text, size and weight.
type Widths = HashMap<(String, u32, u16, Option<u32>), (f32, f32)>;

/// Load the fonts of these texts away from the painting, because the first sign of another script can take a tenth of a
/// second. The factory belongs to the whole process, so whoever paints them later finds them ready. Works once.
pub fn foresee(texts: impl FnOnce() -> Vec<String>) {
    static DONE: std::sync::Once = std::sync::Once::new();
    DONE.call_once(|| {
        let texts = texts();
        std::thread::spawn(move || {
            // What is just being opened comes first.
            std::thread::sleep(std::time::Duration::from_millis(400));
            let _ = (|| -> Result<()> {
                unsafe {
                    let dwrite: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
                    let f = dwrite.CreateTextFormat(w!("Segoe UI Variable Text"), None, DWRITE_FONT_WEIGHT(400), DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, 13.0, w!(""))?;
                    for t in texts {
                        let mut m = DWRITE_TEXT_METRICS::default();
                        dwrite.CreateTextLayout(&t.encode_utf16().collect::<Vec<_>>(), &f, 1e5, 1e5)?.GetMetrics(&mut m)?;
                    }
                    Ok(())
                }
            })();
        });
    });
}

impl Shared {
    pub(crate) fn new(factory: &ID2D1Factory1) -> Result<Self> {
        unsafe {
            let cap = D2D1_STROKE_STYLE_PROPERTIES { startCap: D2D1_CAP_STYLE_ROUND, endCap: D2D1_CAP_STYLE_ROUND, lineJoin: D2D1_LINE_JOIN_ROUND, miterLimit: 1.0, ..Default::default() };
            let dwrite: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let tabular = dwrite.CreateTypography()?;
            tabular.AddFontFeature(DWRITE_FONT_FEATURE { nameTag: DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES, parameter: 1 })?;
            Ok(Self {
                dwrite,
                tabular,
                widths: Default::default(),
                cut: Default::default(),
                blocky: Default::default(),
                design: Cell::new(Design::Classic),
                faces: Default::default(),
                corners: Cell::new(1.0),
                letters: Default::default(),
                chosen: Default::default(),
                signs: Default::default(),
                formats: Default::default(),
                family: RefCell::new(("Segoe UI Variable Text".into(), "Segoe UI Variable Display".into())),
                locale: Default::default(),
                round: factory.cast::<ID2D1Factory>()?.CreateStrokeStyle(&cap, None)?,
            })
        }
    }
    /// Empty name: the system's own typeface.
    pub fn set_family(&self, name: &str) {
        let sys = name.is_empty() || !self.has_family(name);
        self.chosen.set(!sys);
        *self.family.borrow_mut() = if sys { ("Segoe UI Variable Text".into(), "Segoe UI Variable Display".into()) } else { (name.into(), name.into()) };
        self.formats.borrow_mut().clear();
        self.widths.borrow_mut().clear();
    }
    /// Paint in the look of this palette from now on.
    pub fn set_skin(&self, p: &Palette) {
        if self.design.replace(p.design) != p.design {
            if !p.design.classic() && self.faces.borrow().is_none() {
                *self.faces.borrow_mut() = faces::load(&self.dwrite).ok();
            }
            self.formats.borrow_mut().clear();
            self.widths.borrow_mut().clear();
        }
        let on = p.skin == Skin::Pixel;
        if on != self.blocky.replace(on.then_some(*p)).is_some() {
            if on && self.letters.borrow().is_none() {
                *self.letters.borrow_mut() = pixel::letters(&self.dwrite).ok();
            }
            self.formats.borrow_mut().clear();
            self.widths.borrow_mut().clear();
            self.signs.borrow_mut().clear();
        }
    }
    /// Draw corners rounder or less so from now on.
    pub fn set_corners(&self, k: f32) {
        self.corners.set(k);
    }
    /// The radius to draw a box of this size with. What is a circle or a pill stays one.
    pub fn corner(&self, w: f32, h: f32, radius: f32) -> f32 {
        let most = w.min(h) / 2.0;
        if radius >= most - 0.5 {
            most
        } else {
            radius * self.corners.get()
        }
    }
    /// Whether a box of this size has the soft corners of Daylight. Pills and small things do not.
    fn soft(&self, a: Rect, radius: f32) -> bool {
        self.design.get() == Design::Daylight && radius >= 9.0 && radius < a.w.min(a.h) / 2.0 - 0.6
    }
    pub fn design(&self) -> Design {
        self.design.get()
    }
    /// The theme's own typefaces, unless the person chose another one.
    fn themed(&self, size: f32) -> Option<(IDWriteFontCollection, &'static str)> {
        let name = faces::family(self.design.get(), size).filter(|_| !self.chosen.get())?;
        Some((self.faces.borrow().clone()?, name))
    }
    fn own_signs(&self) -> Option<IDWriteFontCollection> {
        self.faces.borrow().clone().filter(|_| self.design.get().kit().signs)
    }
    pub fn blocky(&self) -> Option<Palette> {
        self.blocky.get()
    }
    /// The letters made of squares. They have no signs for some languages, which keep the typeface of the system.
    fn lettered(&self) -> Option<IDWriteFontCollection> {
        let tag = self.locale.borrow().to_string();
        let lacks = ["ja", "ko", "zh", "vi"].iter().any(|l| tag.starts_with(l));
        self.letters.borrow().clone().filter(|_| self.blocky.get().is_some() && !self.chosen.get() && !lacks)
    }
    fn sign(&self, glyph: char, cells: u32) -> Option<Rc<pixel::Sign>> {
        if let Some(s) = self.signs.borrow().get(&(glyph, cells)) {
            return Some(s.clone());
        }
        let name = if self.has_family(ICONS) { ICONS } else { ICONS_FALLBACK };
        let made = Rc::new(pixel::sign(&self.dwrite, name, glyph, cells).ok()?);
        self.signs.borrow_mut().insert((glyph, cells), made.clone());
        Some(made)
    }
    /// Texts that were drawn since the last call and had to be cut. Nothing is collected before the first one.
    pub fn cut(&self) -> Vec<String> {
        self.cut.replace(Some(Default::default())).into_iter().flatten().collect()
    }
    /// A tag such as `ja-JP`.
    pub fn set_locale(&self, tag: &str) {
        if *self.locale.borrow() != tag {
            *self.locale.borrow_mut() = tag.into();
            self.formats.borrow_mut().clear();
            self.widths.borrow_mut().clear();
        }
    }
    pub fn has_family(&self, name: &str) -> bool {
        unsafe {
            let mut c = None;
            let (mut i, mut ok) = (0, BOOL(0));
            self.dwrite.GetSystemFontCollection(&mut c, false).is_ok() && c.is_some_and(|c: IDWriteFontCollection| c.FindFamilyName(&HSTRING::from(name), &mut i, &mut ok).is_ok()) && ok.as_bool()
        }
    }
    fn format(&self, size: f32, weight: u16, align: Align, wrap: bool, what: Letters) -> Result<IDWriteTextFormat> {
        let icon = what != Letters::Text;
        let key = ((size * 100.0) as u32, weight, align, wrap, what);
        if let Some(f) = self.formats.borrow().get(&key) {
            return Ok(f.clone());
        }
        let squares = self.lettered().filter(|_| !icon);
        let themed = match what {
            Letters::Text => self.themed(size).filter(|_| squares.is_none()),
            Letters::Signs => None,
            Letters::OwnSigns => self.own_signs().map(|c| (c, faces::SIGNS)),
        };
        unsafe {
            let fam = self.family.borrow();
            let name = if squares.is_some() {
                HSTRING::from(pixel::FAMILY)
            } else if let Some((_, name)) = &themed {
                HSTRING::from(*name)
            } else if icon {
                HSTRING::from(if self.has_family(ICONS) { ICONS } else { ICONS_FALLBACK })
            } else if size >= 18.0 {
                fam.1.clone()
            } else {
                fam.0.clone()
            };
            // Squares only look like squares in their own size and one weight.
            let (weight, size) = match (&squares, &themed) {
                (Some(_), _) => (400, pixel::fit(size)),
                (_, Some(_)) => (faces::weight(weight), size),
                _ => (weight, size),
            };
            let from = squares.or(themed.map(|t| t.0));
            let f = self.dwrite.CreateTextFormat(&name, from.as_ref(), DWRITE_FONT_WEIGHT(weight as i32), DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size, &*self.locale.borrow())?;
            f.SetTextAlignment(match align {
                Align::Left => DWRITE_TEXT_ALIGNMENT_LEADING,
                Align::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
                Align::Right => DWRITE_TEXT_ALIGNMENT_TRAILING,
            })?;
            f.SetParagraphAlignment(if wrap { DWRITE_PARAGRAPH_ALIGNMENT_NEAR } else { DWRITE_PARAGRAPH_ALIGNMENT_CENTER })?;
            f.SetWordWrapping(if wrap { DWRITE_WORD_WRAPPING_WRAP } else { DWRITE_WORD_WRAPPING_NO_WRAP })?;
            if !icon {
                let dots = self.dwrite.CreateEllipsisTrimmingSign(&f)?;
                f.SetTrimming(&DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() }, &dots)?;
            }
            self.formats.borrow_mut().insert(key, f.clone());
            Ok(f)
        }
    }
    fn layout(&self, text: &str, size: f32, weight: u16, wrap: Option<f32>) -> Result<IDWriteTextLayout> {
        unsafe {
            let f = self.format(size, weight, Align::Left, wrap.is_some(), Letters::Text)?;
            let l = self.dwrite.CreateTextLayout(&text.encode_utf16().collect::<Vec<_>>(), &f, wrap.unwrap_or(1e5), 1e5)?;
            l.SetTypography(&self.tabular, DWRITE_TEXT_RANGE { startPosition: 0, length: u32::MAX })?;
            Ok(l)
        }
    }
    /// Width and height of one line, or of a wrapped paragraph.
    pub fn measure(&self, text: &str, size: f32, weight: u16, wrap: Option<f32>) -> (f32, f32) {
        let key = (text.to_string(), (size * 100.0) as u32, weight, wrap.map(f32::to_bits));
        if let Some(m) = self.widths.borrow().get(&key) {
            return *m;
        }
        let mut m = DWRITE_TEXT_METRICS::default();
        let Ok(()) = self.layout(text, size, weight, wrap).and_then(|l| unsafe { l.GetMetrics(&mut m) }) else { return (0.0, 0.0) };
        let out = (m.widthIncludingTrailingWhitespace, m.height);
        let mut w = self.widths.borrow_mut();
        if w.len() > 2000 {
            w.clear();
        }
        w.insert(key, out);
        out
    }
    /// Which character is at `x`.
    pub fn char_at(&self, text: &str, size: f32, weight: u16, x: f32) -> usize {
        unsafe {
            let (mut trail, mut inside, mut m) = (BOOL(0), BOOL(0), DWRITE_HIT_TEST_METRICS::default());
            let Ok(l) = self.layout(text, size, weight, None) else { return 0 };
            if l.HitTestPoint(x, 1.0, &mut trail, &mut inside, &mut m).is_err() {
                return 0;
            }
            let u16s = m.textPosition as usize + if trail.as_bool() { m.length as usize } else { 0 };
            let mut n = 0;
            text.chars()
                .take_while(|c| {
                    n += c.len_utf16();
                    n <= u16s
                })
                .count()
        }
    }
}

/// An image in main memory; uploaded once per device.
pub struct Bitmap {
    pub w: u32,
    pub h: u32,
    /// Premultiplied BGRA.
    pub bgra: Vec<u8>,
    gpu: RefCell<Option<(u64, ID2D1Bitmap1)>>,
    /// The same made of few cells, for the blocky look.
    coarse: RefCell<Option<Rc<Bitmap>>>,
}

impl Bitmap {
    pub fn new(w: u32, h: u32, bgra: Vec<u8>) -> Rc<Bitmap> {
        assert_eq!(bgra.len(), (w * h * 4) as usize);
        Rc::new(Bitmap { w, h, bgra, gpu: Default::default(), coarse: Default::default() })
    }
    fn coarse(&self, side: u32) -> Rc<Bitmap> {
        if let Some(b) = self.coarse.borrow().as_ref().filter(|b| b.w == side) {
            return b.clone();
        }
        let b = Bitmap::new(side, side, skew_shapes::pixel::coarse(&self.bgra, (self.w as usize, self.h as usize), side as usize));
        *self.coarse.borrow_mut() = Some(b.clone());
        b
    }
}

pub struct Painter<'a> {
    dc: &'a ID2D1DeviceContext,
    gfx: &'a Gfx,
    base: Matrix3x2,
    pub scale: f32,
    pub size: (f32, f32),
    /// What can be seen of the area; anything outside is not worth drawing.
    seen: Rect,
    clips: Vec<Rect>,
    blocky: Option<Palette>,
}

fn c(v: Color) -> D2D1_COLOR_F {
    D2D1_COLOR_F { r: v.r, g: v.g, b: v.b, a: v.a }
}
fn r(v: Rect) -> D2D_RECT_F {
    D2D_RECT_F { left: v.x, top: v.y, right: v.right(), bottom: v.bottom() }
}
fn v2(x: f32, y: f32) -> Vector2 {
    Vector2 { X: x, Y: y }
}

impl<'a> Painter<'a> {
    pub(crate) fn new(dc: &'a ID2D1DeviceContext, gfx: &'a Gfx, base: Matrix3x2, scale: f32, size: (f32, f32)) -> Self {
        let blocky = gfx.shared.blocky();
        unsafe {
            dc.SetTransform(&base);
            dc.SetAntialiasMode(if blocky.is_some() { D2D1_ANTIALIAS_MODE_ALIASED } else { D2D1_ANTIALIAS_MODE_PER_PRIMITIVE });
            dc.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
        }
        Self { dc, gfx, base, scale, size, seen: rect(0.0, 0.0, size.0, size.1), clips: vec![], blocky }
    }
    pub fn shared(&self) -> &'a Shared {
        &self.gfx.shared
    }
    pub fn area(&self) -> Rect {
        rect(0.0, 0.0, self.size.0, self.size.1)
    }
    /// Whether any of `a` shows.
    pub fn sees(&self, a: Rect) -> bool {
        a.x < self.seen.right() && a.right() > self.seen.x && a.y < self.seen.bottom() && a.bottom() > self.seen.y
    }
    fn brush(&self, col: Color) -> Option<ID2D1SolidColorBrush> {
        unsafe { self.dc.CreateSolidColorBrush(&c(col), None).ok() }
    }
    fn gradient(&self, stops: &[(f32, Color)], a: (f32, f32), b: (f32, f32)) -> Option<ID2D1LinearGradientBrush> {
        unsafe {
            let s: Vec<_> = stops.iter().map(|s| D2D1_GRADIENT_STOP { position: s.0, color: c(s.1) }).collect();
            let col = self.dc.cast::<ID2D1RenderTarget>().ok()?.CreateGradientStopCollection(&s, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP).ok()?;
            self.dc.CreateLinearGradientBrush(&D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: v2(a.0, a.1), endPoint: v2(b.0, b.1) }, None, &col).ok()
        }
    }
    /// The size of a cell. It is a whole number of points of the screen.
    fn cell(&self) -> f32 {
        (CELL * self.scale).round().max(1.0) / self.scale
    }
    /// The nearest place where a point of the screen begins.
    fn snap(&self, x: f32, y: f32) -> (f32, f32) {
        let at = |v: f32, from: f32| ((from + v * self.scale).round() - from) / self.scale;
        (at(x, self.base.M31), at(y, self.base.M32))
    }
    fn snapped(&self, a: Rect) -> Rect {
        let ((x, y), (right, bottom)) = (self.snap(a.x, a.y), self.snap(a.right(), a.bottom()));
        rect(x, y, right - x, bottom - y)
    }
    /// The nearest place of `a` where its edges lie between points of the screen. At 125 or 150 percent they would often lie
    /// in the middle of one, and look soft. Something thin keeps its thickness, and something square stays square.
    pub fn crisp(&self, a: Rect) -> Rect {
        let ((x, y), (right, bottom)) = (self.snap(a.x, a.y), self.snap(a.right(), a.bottom()));
        let square = (a.w - a.h).abs() < 0.01;
        let size = |long: f32, edges: f32| if square || long * self.scale < 3.0 { (long * self.scale).round().max(1.0) / self.scale } else { edges };
        rect(x, y, size(a.w, right - x), size(a.h, bottom - y))
    }
    /// A box with round corners, or without its corners.
    fn boxed(&self, a: Rect, radius: f32, b: &ID2D1Brush) {
        if self.blocky.is_some() {
            let a = self.snapped(a);
            let (strips, n) = if radius >= 2.0 { notched(a, self.cell()) } else { ([a; 3], 1) };
            strips[..n].iter().for_each(|s| unsafe { self.dc.FillRectangle(&r(*s), b) });
        } else if let Some(g) = self.shared().soft(a, radius).then(|| self.squircle(self.crisp(a), radius)).flatten() {
            unsafe { self.dc.FillGeometry(&g, b, None) }
        } else {
            let a = self.crisp(a);
            unsafe { self.dc.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r(a), radiusX: radius, radiusY: radius }, b) }
        }
    }
    /// A box whose sides run into its corners without a seam. `radius` is where the sides begin to bend.
    fn squircle(&self, a: Rect, radius: f32) -> Option<ID2D1PathGeometry1> {
        // So much of a side that is bent pulls straight on.
        self.bent(a, radius, 0.907)
    }
    fn bent(&self, a: Rect, radius: f32, pull: f32) -> Option<ID2D1PathGeometry1> {
        let q = radius.min(a.w / 2.0).min(a.h / 2.0);
        let (l, t, r, b, h) = (a.x, a.y, a.right(), a.bottom(), q * (1.0 - pull));
        self.path(|s| unsafe {
            s.BeginFigure(v2(l + q, t), D2D1_FIGURE_BEGIN_FILLED);
            for (line, one, two, to) in [
                (v2(r - q, t), v2(r - h, t), v2(r, t + h), v2(r, t + q)),
                (v2(r, b - q), v2(r, b - h), v2(r - h, b), v2(r - q, b)),
                (v2(l + q, b), v2(l + h, b), v2(l, b - h), v2(l, b - q)),
                (v2(l, t + q), v2(l, t + h), v2(l + h, t), v2(l + q, t)),
            ] {
                s.AddLine(line);
                s.AddBezier(&D2D1_BEZIER_SEGMENT { point1: one, point2: two, point3: to });
            }
            s.EndFigure(D2D1_FIGURE_END_CLOSED);
        })
    }
    /// An app picture stands on a squircle, in Cove on a circle.
    fn shape_of_plate(&self, a: Rect) -> Option<ID2D1PathGeometry1> {
        match self.shared().design() {
            Design::Cove => self.bent(a, a.w * 0.5, 0.5523),
            _ => self.squircle(a, a.w * 0.48),
        }
    }
    /// The plate of an app picture.
    pub fn plate(&self, a: Rect, stops: &[(f32, Color)]) {
        if !self.sees(a) {
            return;
        }
        let Some(b) = self.gradient(stops, (a.x, a.y), (a.x + a.w * 0.26, a.bottom())) else { return };
        if let Some(g) = self.shape_of_plate(a) {
            unsafe { self.dc.FillGeometry(&g, &b, None) }
        }
    }
    /// The line around such a plate.
    pub fn plate_line(&self, a: Rect, width: f32, stops: &[(f32, Color)]) {
        let Some(b) = self.gradient(stops, (a.x, a.y), (a.x, a.bottom())) else { return };
        if let Some(g) = self.shape_of_plate(a.inset(width / 2.0, width / 2.0)) {
            unsafe { self.dc.DrawGeometry(&g, &b, width, None) }
        }
    }
    /// Light from the upper left on what stands out, and shade there on what lies deeper.
    fn bevel(&self, a: Rect, deep: bool, strength: f32) {
        let (a, u) = (self.snapped(a), self.cell());
        let (mut light, mut shade) = (Color::WHITE.alpha(0.24 * strength), Color::BLACK.alpha(0.34 * strength));
        if deep {
            (light, shade) = (shade, light.alpha(light.a * 0.5));
        }
        let long = a.h - 2.0 * u;
        for (col, x, y) in [(light, a.x, a.y), (shade, a.right() - u, a.bottom() - u)] {
            if let Some(b) = self.brush(col) {
                for s in [rect(a.x + u, y, a.w - 2.0 * u, u), rect(x, a.y + u, u, long)] {
                    unsafe { self.dc.FillRectangle(&r(s), &b) }
                }
            }
        }
    }
    /// What a window or a panel stands on.
    pub fn ground(&self, a: Rect, radius: f32) {
        let Some(p) = self.blocky else { return };
        let a = self.snapped(a);
        let tile = |px: Vec<u8>, h: usize, a: Rect| {
            let b = Bitmap::new(skew_shapes::pixel::TILE as u32, h as u32, px);
            let Some(img) = self.upload(&b) else { return };
            let props = D2D1_BITMAP_BRUSH_PROPERTIES1 { extendModeX: D2D1_EXTEND_MODE_WRAP, extendModeY: D2D1_EXTEND_MODE_WRAP, interpolationMode: D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR };
            let k = self.cell();
            let bp = D2D1_BRUSH_PROPERTIES { opacity: 1.0, transform: Matrix3x2 { M11: k, M12: 0.0, M21: 0.0, M22: k, M31: a.x, M32: a.y } };
            unsafe {
                if let Ok(br) = self.dc.CreateBitmapBrush(&img, Some(&props), Some(&bp)) {
                    self.dc.FillRectangle(&r(a), &br);
                }
            }
        };
        tile(skew_shapes::pixel::ground(&p), skew_shapes::pixel::TILE, a);
        if radius > 0.0 {
            self.rim(a, &p);
        }
        if a.h >= pixel::LOW {
            let turf = skew_shapes::pixel::TURF;
            tile(skew_shapes::pixel::turf(&p), turf, rect(a.x, a.y, a.w, turf as f32 * self.cell()));
        }
    }
    /// The dark line around a piece of ground, with light inside it.
    pub(crate) fn rim(&self, a: Rect, p: &Palette) {
        let u = self.cell();
        self.stroke(a, 0.0, u, p.rim);
        let i = a.inset(u, u);
        for (col, x, y) in [(Color::WHITE.alpha(0.16), i.x, i.y), (Color::BLACK.alpha(0.28), i.right() - u, i.bottom() - u)] {
            self.fill(rect(i.x, y, i.w, u), 0.0, col);
            self.fill(rect(x, i.y + u, u, i.h - 2.0 * u), 0.0, col);
        }
    }
    pub fn fill(&self, a: Rect, radius: f32, col: Color) {
        if col.a <= 0.0 || a.w <= 0.0 || a.h <= 0.0 || !self.sees(a) {
            return;
        }
        let q = self.shared().corner(a.w, a.h, radius);
        if let Some(b) = self.brush(col) {
            self.boxed(a, q, &b);
        }
        if let Some(p) = self.blocky.filter(|p| radius > 4.0 && a.w >= 14.0 && a.h >= 14.0 && col != p.glow) {
            self.bevel(a, col == p.well || col == p.card, if col == p.card { 0.5 } else { 1.0 });
        }
    }
    pub fn fill_gradient(&self, a: Rect, radius: f32, stops: &[(f32, Color)], horizontal: bool) {
        let q = self.shared().corner(a.w, a.h, radius);
        let end = if horizontal { (a.right(), a.y) } else { (a.x, a.bottom()) };
        if let Some(b) = self.gradient(stops, (a.x, a.y), end) {
            self.boxed(a, q, &b);
        }
    }
    pub fn stroke(&self, a: Rect, radius: f32, width: f32, col: Color) {
        if self.blocky.is_some() {
            let a = self.snapped(a);
            let (u, w) = (if radius >= 2.0 { self.cell() } else { 0.0 }, (width * self.scale).round().max(1.0) / self.scale);
            if let Some(b) = self.brush(col) {
                let long = a.h - 2.0 * u.max(w);
                for s in [rect(a.x + u, a.y, a.w - 2.0 * u, w), rect(a.x + u, a.bottom() - w, a.w - 2.0 * u, w), rect(a.x, a.y + u.max(w), w, long), rect(a.right() - w, a.y + u.max(w), w, long)] {
                    unsafe { self.dc.FillRectangle(&r(s), &b) }
                }
            }
            return;
        }
        let width = (width * self.scale).round().max(1.0) / self.scale;
        let a = self.crisp(a).inset(width / 2.0, width / 2.0);
        let q = self.shared().corner(a.w, a.h, (radius - width / 2.0).max(0.0));
        if let Some(b) = self.brush(col) {
            unsafe { self.dc.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r(a), radiusX: q, radiusY: q }, &b, width, None) }
        }
    }
    pub fn circle(&self, x: f32, y: f32, radius: f32, col: Color) {
        if self.blocky.is_some() {
            let k = radius * 0.92;
            return self.fill(rect(x - k, y - k, k * 2.0, k * 2.0), radius, col);
        }
        if let Some(b) = self.brush(col) {
            unsafe { self.dc.FillEllipse(&D2D1_ELLIPSE { point: v2(x, y), radiusX: radius, radiusY: radius }, &b) }
        }
    }
    fn path(&self, build: impl FnOnce(&ID2D1GeometrySink)) -> Option<ID2D1PathGeometry1> {
        unsafe {
            let g = self.gfx.factory.CreatePathGeometry().ok()?;
            let s = g.Open().ok()?;
            build(&s);
            s.Close().ok()?;
            Some(g)
        }
    }
    /// A line of any form, with round ends.
    pub(crate) fn line(&self, col: Color, width: f32, build: impl FnOnce(&ID2D1GeometrySink)) {
        if let (Some(g), Some(b)) = (self.path(build), self.brush(col)) {
            unsafe { self.dc.DrawGeometry(&g, &b, width, &self.gfx.shared.round) }
        }
    }
    /// The mark of Skew, as large as `a`: the first blade in one colour, the others in another.
    pub fn swirl(&self, a: Rect, first: Color, others: Color) {
        let (x, y, k) = (a.cx(), a.cy(), a.w.min(a.h) / 2.0);
        for n in 0..swirl::BLADES {
            let Some(b) = self.brush(if n == 0 { first } else { others }) else { return };
            let shape = swirl::blade(n);
            if self.blocky.is_some() {
                let (q, u) = (self.snapped(a), 1.0 / self.scale.max(0.1) * (self.scale * a.h / 16.0).round().max(1.0));
                let cells = (q.w / u).ceil() as i32;
                for i in 0..cells * cells {
                    let c = rect(q.x + (i % cells) as f32 * u, q.y + (i / cells) as f32 * u, u, u);
                    if swirl::within(&shape, (c.cx() - x) / k, (c.cy() - y) / k) {
                        unsafe { self.dc.FillRectangle(&r(c), &b) }
                    }
                }
                continue;
            }
            let g = self.path(|s| unsafe {
                let at = |p: &(f32, f32)| v2(x + p.0 * k, y + p.1 * k);
                s.BeginFigure(at(&shape[0]), D2D1_FIGURE_BEGIN_FILLED);
                shape[1..].iter().for_each(|p| s.AddLine(at(p)));
                s.EndFigure(D2D1_FIGURE_END_CLOSED);
            });
            if let (true, Some(g)) = (self.sees(a), g) {
                unsafe { self.dc.FillGeometry(&g, &b, None) }
            }
        }
    }
    /// An arc from twelve o'clock, clockwise; `from` and `to` in 0..=1.
    #[allow(clippy::too_many_arguments)]
    pub fn arc(&self, x: f32, y: f32, radius: f32, width: f32, from: f32, to: f32, col: Color) {
        let len = (to - from).clamp(0.0, 1.0);
        if len <= 0.002 {
            return;
        }
        if self.blocky.is_some() {
            let Some(b) = self.brush(col) else { return };
            // Small rings need finer cells, or nothing round is left of them.
            let u = if radius < 9.0 { (self.scale).round().max(1.0) / self.scale } else { self.cell() };
            let (x, y) = self.snap(x, y);
            for (i, j) in ring(radius / u, width / u, from, from + len) {
                unsafe { self.dc.FillRectangle(&r(rect(x + i as f32 * u, y + j as f32 * u, u, u)), &b) }
            }
            return;
        }
        if len >= 0.999 {
            if let Some(b) = self.brush(col) {
                unsafe { self.dc.DrawEllipse(&D2D1_ELLIPSE { point: v2(x, y), radiusX: radius, radiusY: radius }, &b, width, None) }
            }
            return;
        }
        let at = |t: f32| {
            let (s, c) = (t * std::f32::consts::TAU).sin_cos();
            v2(x + radius * s, y - radius * c)
        };
        let g = self.path(|s| unsafe {
            s.BeginFigure(at(from), D2D1_FIGURE_BEGIN_HOLLOW);
            s.AddArc(&D2D1_ARC_SEGMENT {
                point: at(from + len),
                size: D2D_SIZE_F { width: radius, height: radius },
                rotationAngle: 0.0,
                sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                arcSize: if len > 0.5 { D2D1_ARC_SIZE_LARGE } else { D2D1_ARC_SIZE_SMALL },
            });
            s.EndFigure(D2D1_FIGURE_END_OPEN);
        });
        if let (Some(g), Some(b)) = (g, self.brush(col)) {
            unsafe { self.dc.DrawGeometry(&g, &b, width, &self.gfx.shared.round) }
        }
    }
    #[allow(clippy::too_many_arguments)]
    pub fn ring(&self, x: f32, y: f32, radius: f32, width: f32, value: f32, col: Color, track: Color) {
        self.arc(x, y, radius, width, 0.0, 1.0, track);
        self.arc(x, y, radius, width, 0.0, value.clamp(0.0, 1.0), col);
    }
    /// A four-sided shape that leans to the right by `lean` of its height, with rounded corners.
    pub fn slant(&self, a: Rect, lean: f32, radius: f32, col: Color) {
        if self.blocky.is_some() {
            let Some(b) = self.brush(col) else { return };
            // Each row of cells is a step further to the left.
            let (a, u, d) = (self.snapped(a), (self.scale).round().max(1.0) / self.scale, a.h * lean);
            let rows = (a.h / u).round() as i32;
            for i in 0..rows {
                let x = ((1.0 - i as f32 / rows as f32) * d / u).round() * u;
                unsafe { self.dc.FillRectangle(&r(rect(a.x + x, a.y + i as f32 * u, a.w - d, u)), &b) }
            }
            return;
        }
        if let (true, Some(g), Some(b)) = (self.sees(a), self.slanted(a, lean, radius), self.brush(col)) {
            unsafe { self.dc.FillGeometry(&g, &b, None) }
        }
    }
    fn slanted(&self, a: Rect, lean: f32, radius: f32) -> Option<ID2D1PathGeometry1> {
        let d = a.h * lean;
        let points = [(a.x + d, a.y), (a.right(), a.y), (a.right() - d, a.bottom()), (a.x, a.bottom())];
        let part = |i: usize, j: usize| {
            let (p, q) = (points[i % 4], points[j % 4]);
            let (x, y) = (q.0 - p.0, q.1 - p.1);
            let k = (radius / x.hypot(y).max(0.01)).min(0.5);
            v2(p.0 + x * k, p.1 + y * k)
        };
        self.path(|s| unsafe {
            s.BeginFigure(part(0, 1), D2D1_FIGURE_BEGIN_FILLED);
            for i in 1..=4 {
                // Along the side to where the corner begins, then around it.
                s.AddLine(part(i, i + 3));
                s.AddQuadraticBezier(&D2D1_QUADRATIC_BEZIER_SEGMENT { point1: v2(points[i % 4].0, points[i % 4].1), point2: part(i, i + 1) });
            }
            s.EndFigure(D2D1_FIGURE_END_CLOSED);
        })
    }
    /// A smooth line through `values` (0..=1, left to right), optionally with a soft fill below.
    pub fn chart(&self, a: Rect, values: &[f32], width: f32, col: Color, fill: bool) {
        if values.len() < 2 {
            return;
        }
        if self.blocky.is_some() {
            // Columns instead of a curve.
            let (a, u) = (self.snapped(a), self.cell());
            let n = (a.w / (2.0 * u)).floor().max(1.0) as usize;
            for i in 0..n {
                let v = values[(i * (values.len() - 1) + (n - 1).max(1) / 2) / (n - 1).max(1)].clamp(0.0, 1.0);
                let h = ((v * a.h / u).round() * u).max(u);
                let col_at = rect(a.x + i as f32 * 2.0 * u, a.bottom() - h, 2.0 * u, h);
                if fill {
                    self.fill(col_at, 0.0, col.alpha(col.a * 0.3));
                }
                self.fill(Rect { h: u, ..col_at }, 0.0, col);
            }
            return;
        }
        let step = a.w / (values.len() - 1) as f32;
        let p = |i: usize| (a.x + i as f32 * step, a.bottom() - values[i].clamp(0.0, 1.0) * a.h);
        let curve = |s: &ID2D1GeometrySink| unsafe {
            for i in 1..values.len() {
                let (p0, p1) = (p(i - 1), p(i));
                let mx = (p0.0 + p1.0) / 2.0;
                s.AddBezier(&D2D1_BEZIER_SEGMENT { point1: v2(mx, p0.1), point2: v2(mx, p1.1), point3: v2(p1.0, p1.1) });
            }
        };
        if fill {
            let g = self.path(|s| unsafe {
                s.BeginFigure(v2(a.x, a.bottom()), D2D1_FIGURE_BEGIN_FILLED);
                s.AddLine(v2(p(0).0, p(0).1));
                curve(s);
                s.AddLine(v2(a.right(), a.bottom()));
                s.EndFigure(D2D1_FIGURE_END_CLOSED);
            });
            if let (Some(g), Some(b)) = (g, self.gradient(&[(0.0, col.alpha(col.a * 0.35)), (1.0, col.alpha(0.0))], (a.x, a.y), (a.x, a.bottom()))) {
                unsafe { self.dc.FillGeometry(&g, &b, None) }
            }
        }
        let g = self.path(|s| unsafe {
            s.BeginFigure(v2(p(0).0, p(0).1), D2D1_FIGURE_BEGIN_HOLLOW);
            curve(s);
            s.EndFigure(D2D1_FIGURE_END_OPEN);
        });
        if let (Some(g), Some(b)) = (g, self.brush(col)) {
            unsafe { self.dc.DrawGeometry(&g, &b, width, &self.gfx.shared.round) }
        }
    }
    /// One line, vertically centred in `a`, ending with an ellipsis when it does not fit.
    pub fn text(&self, s: &str, a: Rect, t: TextStyle) {
        if let Some(cut) = self.gfx.shared.cut.borrow_mut().as_mut() {
            let (w, h) = self.gfx.shared.measure(s, t.size, t.weight, t.wrap.then_some(a.w));
            if a.w > 0.0 && if t.wrap { h > a.h + 0.5 } else { w > a.w + 0.5 } {
                cut.insert(s.to_string());
            }
        }
        if s.is_empty() || a.w <= 0.0 || !self.sees(a) {
            return;
        }
        let Some(b) = self.brush(t.color) else { return };
        unsafe {
            let sh = &self.gfx.shared;
            let Ok(f) = sh.format(t.size, t.weight, t.align, t.wrap, Letters::Text) else { return };
            let utf: Vec<u16> = s.encode_utf16().collect();
            let Ok(l) = sh.dwrite.CreateTextLayout(&utf, &f, a.w, a.h) else { return };
            let _ = l.SetTypography(&sh.tabular, DWRITE_TEXT_RANGE { startPosition: 0, length: utf.len() as u32 });
            if self.blocky.is_some() {
                // On whole points, or the squares are smeared over two; and light letters throw a hard shadow.
                let ((x, y), one) = (self.snap(a.x, a.y), pixel::fit(t.size) / pixel::EM);
                if let Some(b) = (t.color.luminance() > 0.4).then(|| self.brush(Color::BLACK.alpha(0.5 * t.color.a))).flatten() {
                    self.dc.DrawTextLayout(v2(x + one, y + one), &l, &b, D2D1_DRAW_TEXT_OPTIONS_CLIP);
                }
                self.dc.DrawTextLayout(v2(x, y), &l, &b, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT | D2D1_DRAW_TEXT_OPTIONS_CLIP);
                return;
            }
            self.dc.DrawTextLayout(v2(a.x, a.y), &l, &b, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT | D2D1_DRAW_TEXT_OPTIONS_CLIP);
        }
    }
    pub fn measure(&self, s: &str, size: f32, weight: u16) -> f32 {
        self.gfx.shared.measure(s, size, weight, None).0
    }
    /// How high the text gets when it is broken into lines of this width.
    pub fn height(&self, s: &str, size: f32, weight: u16, w: f32) -> f32 {
        self.gfx.shared.measure(s, size, weight, Some(w)).1
    }
    /// A glyph from the system icon font, centred in `a`.
    pub fn icon(&self, glyph: char, a: Rect, size: f32, col: Color) {
        if !self.sees(a) {
            return;
        }
        let Some(b) = self.brush(col) else { return };
        if self.blocky.is_some() {
            let u = (size * self.scale / 15.0).round().max(1.0) / self.scale;
            let cells = (size / u).round().max(4.0) as u32;
            if let Some(s) = self.gfx.shared.sign(glyph, cells) {
                let half = s.side as f32 * u / 2.0;
                let (x, y) = self.snap(a.cx() - half, a.cy() - half);
                for (i, j, n) in &s.runs {
                    unsafe { self.dc.FillRectangle(&r(rect(x + *i as f32 * u, y + *j as f32 * u, *n as f32 * u, u)), &b) }
                }
                return;
            }
        }
        unsafe {
            let sh = &self.gfx.shared;
            let what = if faces::has(glyph) && sh.own_signs().is_some() { Letters::OwnSigns } else { Letters::Signs };
            let Ok(f) = sh.format(size, 400, Align::Center, false, what) else { return };
            let mut buf = [0u16; 2];
            let grow = a.inset(-size, -size);
            self.dc.DrawText(glyph.encode_utf16(&mut buf), &f, &r(grow), &b, D2D1_DRAW_TEXT_OPTIONS_NONE, DWRITE_MEASURING_MODE_NATURAL);
        }
    }
    fn upload(&self, b: &Bitmap) -> Option<ID2D1Bitmap1> {
        let gen = self.gfx.generation();
        if let Some((g, x)) = b.gpu.borrow().as_ref() {
            if *g == gen {
                return Some(x.clone());
            }
        }
        let made = unsafe {
            self.dc.CreateBitmap(
                D2D_SIZE_U { width: b.w, height: b.h },
                Some(b.bgra.as_ptr() as _),
                b.w * 4,
                &D2D1_BITMAP_PROPERTIES1 {
                    pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
                    dpiX: 96.0,
                    dpiY: 96.0,
                    ..Default::default()
                },
            )
        }
        .ok()?;
        *b.gpu.borrow_mut() = Some((gen, made.clone()));
        Some(made)
    }
    /// The image covering `a` (cropped, never stretched), with rounded corners.
    pub fn image(&self, b: &Bitmap, a: Rect, radius: f32, opacity: f32) {
        if !self.sees(a) {
            return;
        }
        let k = (a.w / b.w as f32).max(a.h / b.h as f32);
        let (w, h) = (b.w as f32 * k, b.h as f32 * k);
        self.image_at(b, a, radius, opacity, k, (a.cx() - w / 2.0, a.cy() - h / 2.0));
    }
    /// What of an image lies in `a`, when it is drawn `k` times as large with its corner at `at`.
    pub fn image_at(&self, b: &Bitmap, a: Rect, radius: f32, opacity: f32, k: f32, at: (f32, f32)) {
        if !self.sees(a) {
            return;
        }
        let Some(img) = self.upload(b) else { return };
        unsafe {
            let props = D2D1_BITMAP_BRUSH_PROPERTIES1 { extendModeX: D2D1_EXTEND_MODE_CLAMP, extendModeY: D2D1_EXTEND_MODE_CLAMP, interpolationMode: D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC };
            let bp = D2D1_BRUSH_PROPERTIES { opacity, transform: Matrix3x2 { M11: k, M12: 0.0, M21: 0.0, M22: k, M31: at.0, M32: at.1 } };
            if let Ok(br) = self.dc.CreateBitmapBrush(&img, Some(&props), Some(&bp)) {
                self.boxed(a, radius, &br);
            }
        }
    }
    /// The whole image inside `a`, keeping its shape.
    pub fn image_fit(&self, b: &Bitmap, a: Rect, opacity: f32) {
        if !self.sees(a) {
            return;
        }
        // Pictures of apps and files are small and square. Anything else is something to look at.
        if self.blocky.is_some() && b.w == b.h && a.w.min(a.h) <= 64.0 {
            let points = (a.w.min(a.h) * self.scale).round();
            let u = (points / 16.0).round().max(1.0);
            let side = (points / u).floor().max(1.0);
            let c = b.coarse((side as u32).min(b.w));
            let size = side * u / self.scale;
            let ((x, y), Some(img)) = (self.snap(a.cx() - size / 2.0, a.cy() - size / 2.0), self.upload(&c)) else { return };
            return unsafe { self.dc.DrawBitmap(&img, Some(&r(rect(x, y, size, size))), opacity, D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR, None, None) };
        }
        let Some(img) = self.upload(b) else { return };
        let k = (a.w / b.w as f32).min(a.h / b.h as f32);
        let to = r(self.crisp(a.center(b.w as f32 * k, b.h as f32 * k)));
        unsafe { self.dc.DrawBitmap(&img, Some(&to), opacity, D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC, None, None) }
    }
    /// Draw inside `r` turned to the left: what would go to the right goes up.
    pub fn turned(&mut self, r: Rect, draw: impl FnOnce(&mut Painter)) {
        if !self.sees(r) {
            return;
        }
        let k = self.scale;
        let base = Matrix3x2 { M11: 0.0, M12: -1.0, M21: 1.0, M22: 0.0, M31: self.base.M31 + r.x * k, M32: self.base.M32 + r.bottom() * k };
        let mut p = Painter::new(self.dc, self.gfx, base, k, (r.h, r.w));
        draw(&mut p);
        drop(p);
        unsafe { self.dc.SetTransform(&self.base) }
    }
    /// Draw inside `r` as if it were a painter of its own.
    pub fn inner(&mut self, r: Rect, draw: impl FnOnce(&mut Painter)) {
        let base = Matrix3x2 { M31: self.base.M31 + r.x * self.scale, M32: self.base.M32 + r.y * self.scale, ..self.base };
        let mut p = Painter::new(self.dc, self.gfx, base, self.scale, (r.w, r.h));
        // Things may stick out of `r`, so only the outer limits count.
        p.seen = self.seen.offset(-r.x, -r.y);
        draw(&mut p);
        drop(p);
        unsafe { self.dc.SetTransform(&self.base) }
    }
    pub fn clip(&mut self, a: Rect) {
        unsafe { self.dc.PushAxisAlignedClip(&r(a), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE) }
        self.clips.push(self.seen);
        let s = self.seen;
        let (x, y) = (s.x.max(a.x), s.y.max(a.y));
        self.seen = rect(x, y, (s.right().min(a.right()) - x).max(0.0), (s.bottom().min(a.bottom()) - y).max(0.0));
    }
    pub fn unclip(&mut self) {
        if let Some(s) = self.clips.pop() {
            self.seen = s;
            unsafe { self.dc.PopAxisAlignedClip() }
        }
    }
    /// Black pixels of a rounded, blurred box: the shadow texture.
    pub(crate) fn raw(&self, w: u32, h: u32, bgra: &[u8]) {
        let b = Bitmap::new(w, h, bgra.to_vec());
        if let Some(img) = self.upload(&b) {
            unsafe { self.dc.DrawBitmap(&img, Some(&r(rect(0.0, 0.0, w as f32 / self.scale, h as f32 / self.scale))), 1.0, D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR, None, None) }
        }
    }
}

impl Drop for Painter<'_> {
    fn drop(&mut self) {
        while !self.clips.is_empty() {
            self.unclip();
        }
    }
}
