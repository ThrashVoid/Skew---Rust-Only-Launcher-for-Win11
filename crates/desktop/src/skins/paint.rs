//! Draws a skin into memory, with the processor alone: most change once a second, and none of them keeps a graphics card
//! awake or needs its memory. What comes out goes straight into a window that is see-through where nothing was drawn.
use skew_core::color::Color;
use skew_core::{rect, Rect};
use skew_platform::image::{self, Pixels};
use skew_skins::scene::{Along, Canvas, Effect, Fit, Item, Look, Picture, Scene, What, Wrap};
use skew_skins::shape::{self, Cap, Corner, Join, Matrix, Outline, Paint, Step, Stroke};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::Path;
use std::time::SystemTime;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::*;
use windows_numerics::{Matrix3x2, Vector2};

/// Larger pictures are made smaller.
const LARGE: u32 = 4096;

/// The points a skin is drawn into.
struct Sheet {
    dc: HDC,
    map: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u8,
    size: (i32, i32),
}
impl Sheet {
    fn new(size: (i32, i32)) -> Result<Sheet> {
        unsafe {
            let dc = CreateCompatibleDC(None);
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: size.0, biHeight: -size.1, biPlanes: 1, biBitCount: 32, ..Default::default() },
                ..Default::default()
            };
            let mut bits = std::ptr::null_mut();
            let map = match CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0) {
                Ok(m) => m,
                Err(e) => {
                    let _ = DeleteDC(dc);
                    return Err(e);
                }
            };
            Ok(Sheet { dc, map, old: SelectObject(dc, map.into()), bits: bits as _, size })
        }
    }
}
impl Drop for Sheet {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            let _ = DeleteObject(self.map.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

pub struct Brush {
    d2d: ID2D1Factory,
    write: IDWriteFactory,
    /// The fonts a skin brings along.
    fonts: Option<IDWriteFontCollection>,
    rt: ID2D1DCRenderTarget,
    sheet: Option<Sheet>,
    /// How large pictures are, and when they were last changed.
    sizes: RefCell<HashMap<String, Known>>,
    maps: HashMap<String, (ID2D1Bitmap, bool)>,
}
type Known = (Option<SystemTime>, Option<(f32, f32)>);

fn c(v: Color) -> D2D1_COLOR_F {
    D2D1_COLOR_F { r: v.r, g: v.g, b: v.b, a: v.a }
}
fn v2(p: shape::Point) -> Vector2 {
    Vector2 { X: p.0, Y: p.1 }
}
fn r(a: Rect) -> D2D_RECT_F {
    D2D_RECT_F { left: a.x, top: a.y, right: a.right(), bottom: a.bottom() }
}
fn m(v: &Matrix) -> Matrix3x2 {
    Matrix3x2 { M11: v[0], M12: v[1], M21: v[2], M22: v[3], M31: v[4], M32: v[5] }
}
const FORMAT: D2D1_PIXEL_FORMAT = D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED };

impl Brush {
    /// `fonts`: a folder with fonts of its own.
    pub fn new(fonts: Option<&Path>) -> Result<Brush> {
        unsafe {
            let d2d: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let write: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let props = D2D1_RENDER_TARGET_PROPERTIES { r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE, pixelFormat: FORMAT, dpiX: 96.0, dpiY: 96.0, ..Default::default() };
            let rt = d2d.CreateDCRenderTarget(&props)?;
            let fonts = fonts.and_then(|f| own(&write, f));
            Ok(Brush { d2d, write, fonts, rt, sheet: None, sizes: RefCell::default(), maps: HashMap::new() })
        }
    }
    /// Draw it, `k` points of the screen for each of its own. What it is drawn on, and how large that is.
    pub fn draw(&mut self, s: &Scene, k: f32) -> Result<(HDC, (i32, i32))> {
        let size = ((s.size.0 * k).ceil().clamp(1.0, 8192.0) as i32, (s.size.1 * k).ceil().clamp(1.0, 8192.0) as i32);
        if self.sheet.as_ref().is_none_or(|s| s.size != size) {
            self.sheet = None;
            self.sheet = Some(Sheet::new(size)?);
        }
        let dc = self.sheet.as_ref().map(|s| s.dc).ok_or(E_FAIL)?;
        self.maps.values_mut().for_each(|b| b.1 = false);
        let base: Matrix = [k, 0.0, 0.0, k, 0.0, 0.0];
        unsafe {
            self.rt.BindDC(dc, &RECT { left: 0, top: 0, right: size.0, bottom: size.1 })?;
            self.rt.BeginDraw();
            self.rt.Clear(None);
            self.rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let rt: ID2D1RenderTarget = self.rt.cast()?;
            // One thing that cannot be drawn does not take the others with it.
            for w in &s.ground {
                let _ = self.one(&rt, w, &base);
            }
            for i in s.items.iter().filter(|i| !i.hidden && !i.form) {
                let _ = self.item(&rt, s, i, &base);
            }
            self.rt.EndDraw(None, None)?;
            let _ = GdiFlush();
        }
        // What was not needed this time is let go.
        self.maps.retain(|_, b| b.1);
        Ok((dc, size))
    }
    /// The points of the last drawing.
    pub fn pixels(&self) -> Option<Pixels> {
        let s = self.sheet.as_ref()?;
        let n = (s.size.0 * s.size.1 * 4) as usize;
        Some(Pixels { w: s.size.0 as u32, h: s.size.1 as u32, bgra: unsafe { std::slice::from_raw_parts(s.bits, n) }.to_vec() })
    }

    unsafe fn item(&mut self, rt: &ID2D1RenderTarget, s: &Scene, i: &Item, base: &Matrix) -> Result<()> {
        unsafe {
            rt.SetAntialiasMode(if i.smooth { D2D1_ANTIALIAS_MODE_PER_PRIMITIVE } else { D2D1_ANTIALIAS_MODE_ALIASED });
            let at = shape::then(&i.matrix, base);
            let form = i.inside.and_then(|f| s.items.get(f)).filter(|f| !f.hidden);
            let Some(form) = form else {
                if i.inside.is_none() {
                    for w in &i.what {
                        let _ = self.one(rt, w, &at);
                    }
                }
                return Ok(());
            };
            // The form is drawn by itself, and then says how much of the content can be seen where.
            let own = rt.CreateCompatibleRenderTarget(None, None, None, D2D1_COMPATIBLE_RENDER_TARGET_OPTIONS_NONE)?;
            own.BeginDraw();
            own.Clear(None);
            let to: ID2D1RenderTarget = own.cast()?;
            let there = shape::then(&form.matrix, base);
            for w in &form.what {
                let _ = self.one(&to, w, &there);
            }
            own.EndDraw(None, None)?;
            let mask = rt.CreateBitmapBrush(&own.GetBitmap()?, None, None)?;
            rt.SetTransform(&m(&shape::STILL));
            let a = form.area;
            let bounds = shape::Outline::path(shape::rectangle(a, 0.0, 0.0)).moved(&there).bounds();
            let layer =
                D2D1_LAYER_PARAMETERS { contentBounds: r(bounds), maskTransform: m(&shape::STILL), opacity: 1.0, opacityBrush: std::mem::ManuallyDrop::new(Some(mask.cast()?)), ..Default::default() };
            rt.PushLayer(&layer, None);
            let _ = std::mem::ManuallyDrop::into_inner(layer.opacityBrush);
            for w in &i.what {
                let _ = self.one(rt, w, &at);
            }
            rt.PopLayer();
            Ok(())
        }
    }
    unsafe fn one(&mut self, rt: &ID2D1RenderTarget, w: &What, at: &Matrix) -> Result<()> {
        unsafe {
            rt.SetTransform(&m(at));
            match w {
                What::Text { text, look, area, color, effect, radians, about } => {
                    if *radians != 0.0 {
                        rt.SetTransform(&m(&shape::then(&shape::about(shape::turned(*radians), *about), at)));
                    }
                    let layout = self.layout(text, look, area.w, area.h)?;
                    let draw = |dx: f32, dy: f32, col: Color| -> Result<()> {
                        let b = rt.CreateSolidColorBrush(&c(col), None)?;
                        rt.DrawTextLayout(v2((area.x + dx, area.y + dy)), &layout, &b, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT);
                        Ok(())
                    };
                    match effect {
                        Some((Effect::Shadow, col)) => draw(1.0, 1.0, *col)?,
                        Some((Effect::Border, col)) => {
                            for (x, y) in [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0)] {
                                draw(x, y, *col)?;
                            }
                        }
                        None => {}
                    }
                    draw(0.0, 0.0, *color)
                }
                What::Shape { outline, fill, stroke } => {
                    let g = self.geometry(outline)?;
                    if let Some(p) = fill {
                        rt.FillGeometry(&g, &brush(rt, p)?, None);
                    }
                    if let Some(s) = stroke {
                        rt.DrawGeometry(&g, &brush(rt, &s.paint)?, s.width, &self.style(s)?);
                    }
                    Ok(())
                }
                What::Image { picture, area, shown } => {
                    let b = self.map(rt, picture)?;
                    rt.PushAxisAlignedClip(&r(shape::common(*shown, *area)), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                    let done = put(rt, &b, picture, *area, at);
                    rt.PopAxisAlignedClip();
                    done
                }
                What::Turned { picture, area, about, radians } => {
                    let b = self.map(rt, picture)?;
                    let at = shape::then(&shape::about(shape::turned(*radians), *about), at);
                    rt.SetTransform(&m(&at));
                    put(rt, &b, picture, *area, &at)
                }
            }
        }
    }

    fn layout(&self, text: &str, l: &Look, w: f32, h: f32) -> Result<IDWriteTextLayout> {
        unsafe {
            let style = if l.italic { DWRITE_FONT_STYLE_ITALIC } else { DWRITE_FONT_STYLE_NORMAL };
            let face = HSTRING::from(l.face.trim());
            // Its own fonts first.
            let own = self.fonts.as_ref().filter(|f| {
                let (mut i, mut ok) = (0, BOOL(0));
                f.FindFamilyName(&face, &mut i, &mut ok).is_ok() && ok.as_bool()
            });
            let f = self.write.CreateTextFormat(&face, own, DWRITE_FONT_WEIGHT(l.weight as i32), style, DWRITE_FONT_STRETCH_NORMAL, l.size.max(0.1), w!(""))?;
            f.SetWordWrapping(if l.wrap == Wrap::No { DWRITE_WORD_WRAPPING_NO_WRAP } else { DWRITE_WORD_WRAPPING_WRAP })?;
            f.SetTextAlignment(match l.across {
                Along::Start => DWRITE_TEXT_ALIGNMENT_LEADING,
                Along::Middle => DWRITE_TEXT_ALIGNMENT_CENTER,
                Along::End => DWRITE_TEXT_ALIGNMENT_TRAILING,
                Along::Both => DWRITE_TEXT_ALIGNMENT_JUSTIFIED,
            })?;
            f.SetParagraphAlignment(match l.down {
                Along::Middle => DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                Along::End => DWRITE_PARAGRAPH_ALIGNMENT_FAR,
                _ => DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
            })?;
            let t: Vec<u16> = text.encode_utf16().collect();
            let layout = self.write.CreateTextLayout(&t, &f, w.max(0.0), h.max(0.0))?;
            if l.wrap != Wrap::No {
                // Where not even two lines fit, there is one, with dots at its end.
                let mut line = DWRITE_TEXT_METRICS::default();
                layout.GetMetrics(&mut line)?;
                let one = line.height / line.lineCount.max(1) as f32;
                if l.wrap == Wrap::Cut && h < one * 2.0 {
                    layout.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                }
                let dots = self.write.CreateEllipsisTrimmingSign(&f)?;
                layout.SetTrimming(&DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() }, &dots)?;
            }
            Ok(layout)
        }
    }
    fn geometry(&self, o: &Outline) -> Result<ID2D1Geometry> {
        unsafe {
            match o {
                Outline::Path { steps, whole } => {
                    let g = self.d2d.CreatePathGeometry()?;
                    let to = g.Open()?;
                    to.SetFillMode(if *whole { D2D1_FILL_MODE_WINDING } else { D2D1_FILL_MODE_ALTERNATE });
                    let mut open = false;
                    for s in steps {
                        match *s {
                            Step::Move(p) => {
                                if open {
                                    to.EndFigure(D2D1_FIGURE_END_OPEN);
                                }
                                to.BeginFigure(v2(p), D2D1_FIGURE_BEGIN_FILLED);
                                open = true;
                            }
                            Step::Line(p) if open => to.AddLine(v2(p)),
                            Step::Curve(a, b, p) if open => to.AddBezier(&D2D1_BEZIER_SEGMENT { point1: v2(a), point2: v2(b), point3: v2(p) }),
                            Step::Close if open => {
                                to.EndFigure(D2D1_FIGURE_END_CLOSED);
                                open = false;
                            }
                            _ => {}
                        }
                    }
                    if open {
                        to.EndFigure(D2D1_FIGURE_END_OPEN);
                    }
                    to.Close()?;
                    g.cast()
                }
                Outline::Joined(first, with) => {
                    let mut g = self.geometry(first)?;
                    for (how, o) in with {
                        let all = self.d2d.CreatePathGeometry()?;
                        let to = all.Open()?;
                        let how = match how {
                            Join::Union => D2D1_COMBINE_MODE_UNION,
                            Join::Intersect => D2D1_COMBINE_MODE_INTERSECT,
                            Join::Xor => D2D1_COMBINE_MODE_XOR,
                            Join::Exclude => D2D1_COMBINE_MODE_EXCLUDE,
                        };
                        g.CombineWithGeometry(&self.geometry(o)?, how, None, 0.1, &to)?;
                        to.Close()?;
                        g = all.cast()?;
                    }
                    Ok(g)
                }
            }
        }
    }
    fn style(&self, s: &Stroke) -> Result<ID2D1StrokeStyle> {
        let cap = |c: Cap| match c {
            Cap::Flat => D2D1_CAP_STYLE_FLAT,
            Cap::Round => D2D1_CAP_STYLE_ROUND,
            Cap::Square => D2D1_CAP_STYLE_SQUARE,
            Cap::Triangle => D2D1_CAP_STYLE_TRIANGLE,
        };
        let props = D2D1_STROKE_STYLE_PROPERTIES {
            startCap: cap(s.caps[0]),
            endCap: cap(s.caps[1]),
            dashCap: cap(s.caps[2]),
            lineJoin: match s.corner {
                Corner::Miter => D2D1_LINE_JOIN_MITER,
                Corner::Bevel => D2D1_LINE_JOIN_BEVEL,
                Corner::Round => D2D1_LINE_JOIN_ROUND,
                Corner::MiterOrBevel => D2D1_LINE_JOIN_MITER_OR_BEVEL,
            },
            miterLimit: s.miter.max(1.0),
            dashStyle: if s.dashes.is_empty() { D2D1_DASH_STYLE_SOLID } else { D2D1_DASH_STYLE_CUSTOM },
            dashOffset: s.shift,
        };
        unsafe { self.d2d.CreateStrokeStyle(&props, (!s.dashes.is_empty()).then_some(&s.dashes[..])) }
    }
    /// A picture as the skin wants it, kept while it is shown.
    fn map(&mut self, rt: &ID2D1RenderTarget, p: &Picture) -> Result<ID2D1Bitmap> {
        let when = self.sizes.borrow().get(&p.file).and_then(|s| s.0);
        let key = format!("{:?}", (&p.file, p.part, p.colors, p.flip, when));
        if let Some(b) = self.maps.get_mut(&key) {
            b.1 = true;
            return Ok(b.0.clone());
        }
        let d = dress(image::load(&p.file, LARGE)?, p);
        let props = D2D1_BITMAP_PROPERTIES { pixelFormat: FORMAT, dpiX: 96.0, dpiY: 96.0 };
        let b = unsafe { rt.CreateBitmap(D2D_SIZE_U { width: d.w, height: d.h }, Some(d.bgra.as_ptr() as _), d.w * 4, &props)? };
        self.maps.insert(key, (b.clone(), true));
        Ok(b)
    }
}
impl Canvas for Brush {
    fn text(&self, text: &str, look: &Look, wide: Option<f32>) -> (f32, f32) {
        const FAR: f32 = 100_000.0;
        // Measured from the left, as the middle of far away is not exact.
        let look = Look { across: Along::Start, down: Along::Start, wrap: if wide.is_some() { Wrap::Flow } else { Wrap::No }, ..look.clone() };
        let mut m = DWRITE_TEXT_METRICS::default();
        match self.layout(text, &look, wide.unwrap_or(FAR), FAR).and_then(|l| unsafe { l.GetMetrics(&mut m) }) {
            Ok(()) => (if look.trailing { m.widthIncludingTrailingWhitespace } else { m.width }, m.height),
            Err(_) => (0.0, 0.0),
        }
    }
    fn image(&self, file: &str) -> Option<(f32, f32)> {
        if !super::near(file) {
            return None;
        }
        let when = std::fs::metadata(file).ok().and_then(|m| m.modified().ok());
        let mut all = self.sizes.borrow_mut();
        if let Some(k) = all.get(file).filter(|k| k.0 == when) {
            return k.1;
        }
        // Names with a number in them could pile up.
        if all.len() > 500 {
            all.clear();
        }
        let size = when.and_then(|_| image::load(file, LARGE).ok()).map(|p| (p.w as f32, p.h as f32));
        all.insert(file.into(), (when, size));
        size
    }
}

/// All fonts in a folder, without installing them.
fn own(write: &IDWriteFactory, folder: &Path) -> Option<IDWriteFontCollection> {
    let files: Vec<_> =
        std::fs::read_dir(folder).ok()?.flatten().map(|f| f.path()).filter(|f| f.extension().is_some_and(|e| ["ttf", "otf", "ttc"].iter().any(|k| e.eq_ignore_ascii_case(k)))).collect();
    if files.is_empty() {
        return None;
    }
    unsafe {
        let f: IDWriteFactory5 = write.cast().ok()?;
        let set = f.CreateFontSetBuilder().ok()?;
        for p in files {
            if let Ok(file) = f.CreateFontFileReference(&HSTRING::from(p.as_path()), None) {
                let _ = set.AddFontFile(&file);
            }
        }
        f.CreateFontCollectionFromFontSet(&set.CreateFontSet().ok()?).ok()?.cast().ok()
    }
}
fn brush(rt: &ID2D1RenderTarget, p: &Paint) -> Result<ID2D1Brush> {
    unsafe {
        let stops = |s: &[(f32, Color)]| {
            let s: Vec<_> = s.iter().map(|s| D2D1_GRADIENT_STOP { position: s.0, color: c(s.1) }).collect();
            rt.CreateGradientStopCollection(&s, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)
        };
        match p {
            Paint::Plain(v) => rt.CreateSolidColorBrush(&c(*v), None)?.cast(),
            Paint::Linear { from, to, stops: s } => rt.CreateLinearGradientBrush(&D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: v2(*from), endPoint: v2(*to) }, None, &stops(s)?)?.cast(),
            Paint::Radial { center, offset, radius, stops: s } => rt
                .CreateRadialGradientBrush(&D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES { center: v2(*center), gradientOriginOffset: v2(*offset), radiusX: radius.0, radiusY: radius.1 }, None, &stops(s)?)?
                .cast(),
        }
    }
}
/// A picture into its area.
fn put(rt: &ID2D1RenderTarget, b: &ID2D1Bitmap, p: &Picture, area: Rect, at: &Matrix) -> Result<()> {
    unsafe {
        let own = b.GetSize();
        let (w, h) = (own.width, own.height);
        if w <= 0.0 || h <= 0.0 || area.w <= 0.0 || area.h <= 0.0 {
            return Ok(());
        }
        let draw = |to: Rect, from: Option<Rect>| {
            let from = from.map(r);
            rt.DrawBitmap(b, Some(&r(to)), 1.0, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, from.as_ref().map(|f| f as _));
        };
        if p.turn != 0.0 {
            // First turned, then fitted in with all its corners.
            let (s, c) = p.turn.to_radians().sin_cos();
            let (bw, bh) = (w * c.abs() + h * s.abs(), w * s.abs() + h * c.abs());
            let (kx, ky) = scale(p.fit, (bw, bh), area);
            let turned = shape::then(&shape::turned(p.turn.to_radians()), &[kx, 0.0, 0.0, ky, area.cx(), area.cy()]);
            rt.SetTransform(&m(&shape::then(&turned, at)));
            draw(rect(-w / 2.0, -h / 2.0, w, h), None);
            rt.SetTransform(&m(at));
            return Ok(());
        }
        match p.fit {
            Fit::Tile => {
                let props = D2D1_BITMAP_BRUSH_PROPERTIES { extendModeX: D2D1_EXTEND_MODE_WRAP, extendModeY: D2D1_EXTEND_MODE_WRAP, interpolationMode: D2D1_BITMAP_INTERPOLATION_MODE_LINEAR };
                let look = D2D1_BRUSH_PROPERTIES { opacity: 1.0, transform: Matrix3x2 { M11: 1.0, M12: 0.0, M21: 0.0, M22: 1.0, M31: area.x, M32: area.y } };
                rt.FillRectangle(&r(area), &rt.CreateBitmapBrush(b, Some(&props), Some(&look))?);
            }
            Fit::Margins([l, t, right, bottom]) if l + right < w && t + bottom < h => {
                let xs = [(0.0, l, area.x, l), (l, w - l - right, area.x + l, area.w - l - right), (w - right, right, area.right() - right, right)];
                let ys = [(0.0, t, area.y, t), (t, h - t - bottom, area.y + t, area.h - t - bottom), (h - bottom, bottom, area.bottom() - bottom, bottom)];
                for (sy, sh, y, dh) in ys {
                    for (sx, sw, x, dw) in xs {
                        if sw > 0.0 && sh > 0.0 && dw > 0.0 && dh > 0.0 {
                            draw(rect(x, y, dw, dh), Some(rect(sx, sy, sw, sh)));
                        }
                    }
                }
            }
            fit => {
                let (kx, ky) = scale(fit, (w, h), area);
                draw(area.center(w * kx, h * ky), None);
            }
        }
        Ok(())
    }
}
fn scale(fit: Fit, own: (f32, f32), area: Rect) -> (f32, f32) {
    let (x, y) = (area.w / own.0, area.h / own.1);
    match fit {
        Fit::Inside => (x.min(y), x.min(y)),
        Fit::Cover => (x.max(y), x.max(y)),
        _ => (x, y),
    }
}
/// The part of a picture that is wanted, turned over and in other colours.
fn dress(p: Pixels, how: &Picture) -> Pixels {
    let whole = rect(0.0, 0.0, p.w as f32, p.h as f32);
    let a = how.part.unwrap_or(whole);
    if a == whole && how.colors.is_none() && how.flip == (false, false) {
        return p;
    }
    let (w, h) = (a.w.round().clamp(1.0, LARGE as f32) as usize, a.h.round().clamp(1.0, LARGE as f32) as usize);
    let (ax, ay) = (a.x.round() as i64, a.y.round() as i64);
    let mut out = vec![0u8; w * h * 4];
    for y in 0..h {
        for x in 0..w {
            let sx = ax + if how.flip.0 { w - 1 - x } else { x } as i64;
            let sy = ay + if how.flip.1 { h - 1 - y } else { y } as i64;
            if sx < 0 || sy < 0 || sx >= p.w as i64 || sy >= p.h as i64 {
                continue;
            }
            let from = (sy as usize * p.w as usize + sx as usize) * 4;
            let mut v: [u8; 4] = std::array::from_fn(|i| p.bgra[from + i]);
            if let Some(c) = &how.colors {
                let alpha = v[3] as f32 / 255.0;
                // The colours are kept as much weaker as the point is see-through.
                let k = if alpha > 0.0 { 1.0 / (alpha * 255.0) } else { 0.0 };
                let is = [v[2] as f32 * k, v[1] as f32 * k, v[0] as f32 * k, alpha, 1.0];
                let new: [f32; 4] = std::array::from_fn(|j| (0..5).map(|i| is[i] * c[i][j]).sum::<f32>().clamp(0.0, 1.0));
                let put = |c: f32| (c * new[3] * 255.0).round() as u8;
                v = [put(new[2]), put(new[1]), put(new[0]), (new[3] * 255.0).round() as u8];
            }
            out[(y * w + x) * 4..][..4].copy_from_slice(&v);
        }
    }
    Pixels { w: w as u32, h: h as u32, bgra: out }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn picture() -> Picture {
        Picture { file: String::new(), part: None, fit: Fit::Stretch, colors: None, flip: (false, false), turn: 0.0 }
    }
    #[test]
    fn pictures_are_dressed() {
        // Red, green; half red, nothing.
        let p = || Pixels { w: 2, h: 2, bgra: vec![0, 0, 255, 255, 0, 255, 0, 255, 0, 0, 128, 128, 0, 0, 0, 0] };
        let d = dress(p(), &Picture { flip: (true, false), part: Some(rect(0.0, 0.0, 2.0, 1.0)), ..picture() });
        assert_eq!((d.w, d.h, &d.bgra[..]), (2, 1, &[0, 255, 0, 255, 0, 0, 255, 255][..]));
        // Red and blue change places, and all is half there.
        let mut c = [[0.0; 5]; 5];
        (c[0][2], c[1][1], c[2][0], c[3][3]) = (1.0, 1.0, 1.0, 0.5);
        let d = dress(p(), &Picture { colors: Some(c), ..picture() });
        assert_eq!(d.bgra, [128, 0, 0, 128, 0, 128, 0, 128, 64, 0, 0, 64, 0, 0, 0, 0]);
        // Beyond its edge there is nothing.
        let d = dress(p(), &Picture { part: Some(rect(1.0, 1.0, 5.0, 5.0)), ..picture() });
        assert_eq!((d.w, d.bgra.iter().max()), (5, Some(&0)));
    }
}
