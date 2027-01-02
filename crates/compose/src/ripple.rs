//! How far a song has got: a wave that travels up to the thumb, and the straight rest of the way. The compositor
//! moves all of it, so it runs at the speed of the screen and costs the program nothing.
use crate::gfx::Gfx;
use crate::glass::{put, span, ui_color};
use crate::Painter;
use skew_motion::Spring;
use skew_shapes::color::Color;
use skew_shapes::{rect, Rect};
use std::f32::consts::TAU;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Graphics::{IGeometrySource2D, IGeometrySource2D_Impl};
use windows::Win32::Foundation::E_NOTIMPL;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::System::WinRT::Graphics::Direct2D::{IGeometrySource2DInterop, IGeometrySource2DInterop_Impl};
use windows::UI::Composition::*;
use windows_numerics::Vector2;

/// What a view asks for. Sizes are units of the interface.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rippled {
    pub r: Rect,
    /// How much of the way is behind it.
    pub value: f32,
    /// Seconds until the end, while it plays.
    pub left: Option<f32>,
    /// Straight, and only moved when it is painted.
    pub calm: bool,
    /// From crest to crest, how far it swings to each side, and how thick the line is.
    pub length: f32,
    pub swing: f32,
    pub thick: f32,
    /// What is behind it, the rest, the thumb. A thumb without a colour is none.
    pub colors: [Color; 3],
}
/// Between the thumb and what is on either side of it, and the size of the thumb.
const GAP: f32 = 4.0;
const THUMB: (f32, f32) = (4.0, 14.0);
/// One crest takes the place of the one before it in this time.
const PERIOD: Duration = Duration::from_millis(1500);
/// The way from a straight line to a wave.
const SWELL: Spring = Spring::new(9.0, 1.0);

impl Rippled {
    /// From the middle of the thumb to the ends of the lines, which are round and reach beyond them.
    fn gap(&self) -> f32 {
        if self.colors[2].a > 0.0 {
            THUMB.0 / 2.0 + GAP + self.thick / 2.0
        } else {
            GAP
        }
    }
    /// Where the thumb is, if the lines go from `thick / 2` to the same distance from the right.
    fn way(&self) -> f32 {
        (self.r.w - self.thick).max(1.0)
    }
}

/// The curve in short pieces: `n` waves, each `length` long.
fn curve(s: &ID2D1GeometrySink, at: (f32, f32), length: f32, swing: f32, to: f32) {
    const STEPS: f32 = 24.0;
    let point = |x: f32| Vector2 { X: at.0 + x, Y: at.1 + swing * (x / length * TAU).sin() };
    unsafe {
        s.BeginFigure(point(0.0), D2D1_FIGURE_BEGIN_HOLLOW);
        for i in 1..=(to / length * STEPS).ceil() as usize {
            s.AddLine(point((i as f32 * length / STEPS).min(to)));
        }
        s.EndFigure(D2D1_FIGURE_END_OPEN);
    }
}

#[implement(IGeometrySource2D, IGeometrySource2DInterop)]
struct Source(ID2D1Geometry);
impl IGeometrySource2D_Impl for Source_Impl {}
impl IGeometrySource2DInterop_Impl for Source_Impl {
    fn GetGeometry(&self) -> Result<ID2D1Geometry> {
        Ok(self.0.clone())
    }
    fn TryGetGeometryUsingFactory(&self, _: Ref<ID2D1Factory>) -> Result<ID2D1Geometry> {
        Err(E_NOTIMPL.into())
    }
}

pub struct Ripple {
    pub visual: ShapeVisual,
    props: CompositionPropertySet,
    shapes: [CompositionSpriteShape; 3],
    is: Rippled,
    /// Where it set off, and when.
    since: Instant,
}

impl Ripple {
    /// `k`: how many points of the screen a unit is.
    pub fn new(gfx: &Gfx, is: Rippled, k: f32) -> Result<Ripple> {
        let c = &gfx.compositor;
        let visual = c.CreateShapeVisual()?;
        // Its thumb and its round ends reach beyond the line.
        let (pad, high) = (THUMB.0.max(is.thick) * k, is.r.h.max(THUMB.1 + 2.0) * k);
        visual.SetSize(Vector2 { X: is.r.w * k + pad * 2.0, Y: high })?;
        visual.SetOffset(windows_numerics::Vector3 { X: (is.r.x * k).round() - pad, Y: ((is.r.y + is.r.h / 2.0) * k - high / 2.0).round(), Z: 0.0 })?;
        let props = c.CreatePropertySet()?;
        // Where the thumb is, how far the wave has travelled, and how high it is.
        for n in [h!("at"), h!("phase"), h!("swing")] {
            props.InsertScalar(n, 0.0)?;
        }
        let expr = |e: String| -> Result<ExpressionAnimation> {
            let x = c.CreateExpressionAnimationWithExpression(&HSTRING::from(e))?;
            x.SetReferenceParameter(h!("p"), &props)?;
            Ok(x)
        };
        let (x, y, way) = (pad + is.thick / 2.0 * k, high / 2.0, is.way() * k);
        let (gap, thick, length) = (is.gap() * k, is.thick * k, is.length * k);

        // A wave longer than the line moves to the left, and only the part that lies on the line shows. A crest takes
        // the same share of its path as of the way, so what is cut off is where the thumb is.
        let whole = ((way / length).ceil() + 1.0) * length;
        let path = unsafe {
            let g = gfx.factory.CreatePathGeometry()?;
            let s = g.Open()?;
            curve(&s, (x, y), length, is.swing * k, whole);
            s.Close()?;
            g
        };
        let source: IGeometrySource2D = Source(path.cast()?).into();
        let wave = c.CreatePathGeometryWithPath(&CompositionPath::Create(&source)?)?;
        wave.StartAnimation(h!("TrimStart"), &expr(format!("p.phase * {}", length / whole))?)?;
        wave.StartAnimation(h!("TrimEnd"), &expr(format!("p.phase * {} + Max(p.at * {way} - {gap}, 0.01) / {whole}", length / whole))?)?;
        let rest = c.CreateLineGeometry()?;
        rest.StartAnimation(h!("Start"), &expr(format!("Vector2({x} + Min(p.at * {way} + {gap}, {way}), {y})"))?)?;
        rest.SetEnd(Vector2 { X: x + way, Y: y })?;
        let thumb = c.CreateRoundedRectangleGeometry()?;
        let (tw, th) = (THUMB.0 * k, THUMB.1 * k);
        thumb.SetSize(Vector2 { X: tw, Y: th })?;
        thumb.SetCornerRadius(Vector2 { X: tw / 2.0, Y: tw / 2.0 })?;
        thumb.StartAnimation(h!("Offset"), &expr(format!("Vector2({x} + p.at * {way} - {}, {})", tw / 2.0, y - th / 2.0))?)?;

        let shapes = [c.CreateSpriteShapeWithGeometry(&wave)?, c.CreateSpriteShapeWithGeometry(&rest)?, c.CreateSpriteShapeWithGeometry(&thumb)?];
        for s in &shapes[..2] {
            s.SetStrokeThickness(thick)?;
            s.SetStrokeStartCap(CompositionStrokeCap::Round)?;
            s.SetStrokeEndCap(CompositionStrokeCap::Round)?;
            s.SetStrokeLineJoin(CompositionStrokeLineJoin::Round)?;
        }
        // Lower, but as thick as before.
        shapes[0].SetIsStrokeNonScaling(true)?;
        shapes[0].SetCenterPoint(Vector2 { X: 0.0, Y: y })?;
        shapes[0].StartAnimation(h!("Scale"), &expr("Vector2(1, p.swing)".into())?)?;
        shapes[0].StartAnimation(h!("Offset"), &expr(format!("Vector2(-p.phase * {length}, 0)"))?)?;
        // Nothing of the rest is left at the end, nor of the wave at the beginning.
        shapes[1].StartAnimation(h!("Scale"), &expr(format!("p.at * {way} + {gap} < {way} ? Vector2(1, 1) : Vector2(0, 0)"))?)?;
        shapes.iter().try_for_each(|s| visual.Shapes()?.Append(s))?;
        let r = Ripple { visual, props, shapes, is, since: Instant::now() };
        r.paint(gfx)?;
        r.run(None)?;
        Ok(r)
    }
    fn paint(&self, gfx: &Gfx) -> Result<()> {
        let brush = |i: usize| gfx.compositor.CreateColorBrushWithColor(ui_color(self.is.colors[i]));
        self.shapes[0].SetStrokeBrush(&brush(0)?)?;
        self.shapes[1].SetStrokeBrush(&brush(1)?)?;
        self.shapes[2].SetFillBrush(&brush(2)?)
    }
    /// Where the thumb is right now.
    fn value(&self) -> f32 {
        match self.is.left.filter(|l| *l > 0.0 && !self.is.calm) {
            Some(l) => self.is.value + (1.0 - self.is.value) * (self.since.elapsed().as_secs_f32() / l).min(1.0),
            None => self.is.value,
        }
    }
    /// Go on from here. `was`: what it did before, or nothing if it is new.
    fn run(&self, was: Option<bool>) -> Result<()> {
        let c = self.props.Compositor()?;
        let line = c.CreateLinearEasingFunction()?;
        let from = self.is.value.clamp(0.0, 1.0);
        let runs = self.is.left.filter(|l| *l > 0.0 && !self.is.calm);
        put(&self.props, h!("at"), from)?;
        if let Some(left) = runs {
            let a = c.CreateScalarKeyFrameAnimation()?;
            a.InsertKeyFrame(0.0, from)?;
            a.InsertKeyFrameWithEasingFunction(1.0, 1.0, &line)?;
            a.SetDuration(span(Duration::from_secs_f32(left.min(86_400.0))))?;
            self.props.StartAnimation(h!("at"), &a)?;
        }
        if was == Some(runs.is_some()) {
            return Ok(());
        }
        if runs.is_some() {
            let a = c.CreateScalarKeyFrameAnimation()?;
            a.InsertKeyFrame(0.0, 0.0)?;
            a.InsertKeyFrameWithEasingFunction(1.0, 1.0, &line)?;
            a.SetDuration(span(PERIOD))?;
            a.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
            self.props.StartAnimation(h!("phase"), &a)?;
        } else {
            self.props.StopAnimation(h!("phase"))?;
        }
        crate::glass::go(&self.props, h!("swing"), None, if runs.is_some() { 1.0 } else { 0.0 }, was.map(|_| SWELL).or(runs.map(|_| SWELL)), Duration::ZERO)
    }
    /// Show this now. Says whether it can: another place needs another one.
    pub fn update(&mut self, gfx: &Gfx, to: Rippled) -> Result<bool> {
        let same = |a: &Rippled, b: &Rippled| (a.r, a.length, a.swing, a.thick) == (b.r, b.length, b.swing, b.thick) && (a.colors[2].a > 0.0) == (b.colors[2].a > 0.0);
        if !same(&self.is, &to) {
            return Ok(false);
        }
        let ran = |r: &Rippled| r.left.is_some_and(|l| l > 0.0) && !r.calm;
        let (was, off) = (ran(&self.is), (self.value() - to.value).abs() * self.is.way());
        let painted = self.is.colors == to.colors;
        if was != ran(&to) || off > 0.6 {
            (self.is, self.since) = (to, Instant::now());
            self.run(Some(was))?;
        } else {
            self.is.colors = to.colors;
        }
        if !painted {
            self.paint(gfx)?;
        }
        Ok(true)
    }
}

impl Painter<'_> {
    /// The same as it stands at one moment, for pictures of the interface.
    pub fn ripple(&self, w: &Rippled) {
        let (x, y, at) = (w.r.x + w.thick / 2.0, w.r.cy(), w.way() * w.value.clamp(0.0, 1.0));
        let done = (at - w.gap()).max(0.01);
        let swing = if w.left.is_some() && !w.calm { w.swing } else { 0.0 };
        self.line(w.colors[0], w.thick, |s| curve(s, (x, y), w.length, swing, done));
        if at + w.gap() < w.way() {
            self.line(w.colors[1], w.thick, |s| curve(s, (x + at + w.gap(), y), w.length, 0.0, w.way() - at - w.gap()));
        }
        if w.colors[2].a > 0.0 {
            self.fill(rect(x + at - THUMB.0 / 2.0, y - THUMB.1 / 2.0, THUMB.0, THUMB.1), THUMB.0 / 2.0, w.colors[2]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_crest_takes_the_same_share_of_the_path_as_of_the_way() {
        // The path is cut by its length, but the thumb goes by the way. How far apart can they be?
        let (length, swing) = (26.0f32, 2.6f32);
        let step = |x: f32| (1.0 + (swing * TAU / length * (x / length * TAU).cos()).powi(2)).sqrt() * 0.01;
        let whole: f32 = (0..2600).map(|i| step(i as f32 * 0.01)).sum();
        let (mut gone, mut worst) = (0.0, 0.0f32);
        for i in 0..2600 {
            gone += step(i as f32 * 0.01);
            worst = worst.max((gone / whole * length - (i + 1) as f32 * 0.01).abs());
        }
        assert!(worst < 0.4, "{worst}");
    }
}
