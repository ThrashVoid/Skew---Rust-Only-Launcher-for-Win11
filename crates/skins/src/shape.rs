//! Outlines: everything that a skin draws with lines comes down to straight pieces and curves with two handles.
use skew_shapes::color::Color;
use skew_shapes::{rect, Rect};
use std::f32::consts::{PI, TAU};

pub type Point = (f32, f32);
/// How a point moves: `x·0 + y·2 + 4`, `x·1 + y·3 + 5`.
pub type Matrix = [f32; 6];
pub const STILL: Matrix = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

pub fn apply(m: &Matrix, p: Point) -> Point {
    (p.0 * m[0] + p.1 * m[2] + m[4], p.0 * m[1] + p.1 * m[3] + m[5])
}
/// First `a`, then `b`.
pub fn then(a: &Matrix, b: &Matrix) -> Matrix {
    let (x, y, o) = (apply(b, (a[0], a[1])), apply(b, (a[2], a[3])), apply(b, (a[4], a[5])));
    [x.0 - b[4], x.1 - b[5], y.0 - b[4], y.1 - b[5], o.0, o.1]
}
/// The same about another point than the corner.
pub fn about(m: Matrix, at: Point) -> Matrix {
    then(&then(&[1.0, 0.0, 0.0, 1.0, -at.0, -at.1], &m), &[1.0, 0.0, 0.0, 1.0, at.0, at.1])
}
/// Clockwise, as the screen has its y downwards.
pub fn turned(radians: f32) -> Matrix {
    let (s, c) = radians.sin_cos();
    [c, s, -s, c, 0.0, 0.0]
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Move(Point),
    Line(Point),
    Curve(Point, Point, Point),
    Close,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Join {
    Union,
    Intersect,
    Xor,
    Exclude,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Outline {
    Path {
        steps: Vec<Step>,
        /// Where outlines lie over each other all of it is filled, not every other part.
        whole: bool,
    },
    Joined(Box<Outline>, Vec<(Join, Outline)>),
}
impl Outline {
    pub fn path(steps: Vec<Step>) -> Outline {
        Outline::Path { steps, whole: false }
    }
    pub fn moved(&self, m: &Matrix) -> Outline {
        match self {
            Outline::Path { steps, whole } => {
                let steps = steps.iter().map(|s| match *s {
                    Step::Move(p) => Step::Move(apply(m, p)),
                    Step::Line(p) => Step::Line(apply(m, p)),
                    Step::Curve(a, b, p) => Step::Curve(apply(m, a), apply(m, b), apply(m, p)),
                    Step::Close => Step::Close,
                });
                Outline::Path { steps: steps.collect(), whole: *whole }
            }
            Outline::Joined(o, with) => Outline::Joined(Box::new(o.moved(m)), with.iter().map(|(j, o)| (*j, o.moved(m))).collect()),
        }
    }
    /// The smallest box around it, without its line.
    pub fn bounds(&self) -> Rect {
        match self {
            Outline::Path { steps, .. } => {
                let mut b: Option<(f32, f32, f32, f32)> = None;
                let mut add = |p: Point| b = Some(b.map_or((p.0, p.1, p.0, p.1), |b| (b.0.min(p.0), b.1.min(p.1), b.2.max(p.0), b.3.max(p.1))));
                let mut at = (0.0, 0.0);
                for s in steps {
                    match *s {
                        Step::Move(p) | Step::Line(p) => {
                            add(p);
                            at = p;
                        }
                        Step::Curve(a, b, p) => {
                            for i in 1..=16 {
                                let t = i as f32 / 16.0;
                                let u = 1.0 - t;
                                let on = |from: f32, a: f32, b: f32, to: f32| u * u * u * from + 3.0 * u * u * t * a + 3.0 * u * t * t * b + t * t * t * to;
                                add((on(at.0, a.0, b.0, p.0), on(at.1, a.1, b.1, p.1)));
                            }
                            at = p;
                        }
                        Step::Close => {}
                    }
                }
                b.map_or(rect(0.0, 0.0, 0.0, 0.0), |b| rect(b.0, b.1, b.2 - b.0, b.3 - b.1))
            }
            Outline::Joined(o, with) => with.iter().fold(o.bounds(), |a, (j, o)| match j {
                Join::Union | Join::Xor => around(a, o.bounds()),
                Join::Intersect => common(a, o.bounds()),
                Join::Exclude => a,
            }),
        }
    }
}
pub fn around(a: Rect, b: Rect) -> Rect {
    let (x, y) = (a.x.min(b.x), a.y.min(b.y));
    rect(x, y, a.right().max(b.right()) - x, a.bottom().max(b.bottom()) - y)
}
pub fn common(a: Rect, b: Rect) -> Rect {
    let (x, y) = (a.x.max(b.x), a.y.max(b.y));
    rect(x, y, (a.right().min(b.right()) - x).max(0.0), (a.bottom().min(b.bottom()) - y).max(0.0))
}

/// How long the handles of a curve are that follows a quarter of a circle.
const QUARTER: f32 = 0.552_284_8;

pub fn rectangle(a: Rect, rx: f32, ry: f32) -> Vec<Step> {
    let (rx, ry) = (rx.clamp(0.0, a.w.abs() / 2.0), ry.clamp(0.0, a.h.abs() / 2.0));
    let (l, t, r, b) = (a.x, a.y, a.right(), a.bottom());
    if rx == 0.0 || ry == 0.0 {
        return vec![Step::Move((l, t)), Step::Line((r, t)), Step::Line((r, b)), Step::Line((l, b)), Step::Close];
    }
    let (x, y) = (rx * (1.0 - QUARTER), ry * (1.0 - QUARTER));
    vec![
        Step::Move((l + rx, t)),
        Step::Line((r - rx, t)),
        Step::Curve((r - x, t), (r, t + y), (r, t + ry)),
        Step::Line((r, b - ry)),
        Step::Curve((r, b - y), (r - x, b), (r - rx, b)),
        Step::Line((l + rx, b)),
        Step::Curve((l + x, b), (l, b - y), (l, b - ry)),
        Step::Line((l, t + ry)),
        Step::Curve((l, t + y), (l + x, t), (l + rx, t)),
        Step::Close,
    ]
}
pub fn ellipse(x: f32, y: f32, rx: f32, ry: f32) -> Vec<Step> {
    let mut v = vec![Step::Move((x + rx, y))];
    v.extend(sweep((x, y), (rx, ry), 0.0, TAU));
    v.push(Step::Close);
    v
}
/// Along an ellipse by an angle, from where the pen is.
pub fn sweep(at: Point, r: Point, from: f32, by: f32) -> Vec<Step> {
    let by = by.clamp(-TAU, TAU);
    let n = (by.abs() / (PI / 2.0) - 1e-3).ceil().max(1.0);
    let each = by / n;
    let handle = 4.0 / 3.0 * (each / 4.0).tan();
    let on = |a: f32| (at.0 + r.0 * a.cos(), at.1 + r.1 * a.sin());
    (0..n as usize)
        .map(|i| {
            let (a, b) = (from + each * i as f32, from + each * (i + 1) as f32);
            let (p, q) = (on(a), on(b));
            Step::Curve((p.0 - handle * r.0 * a.sin(), p.1 + handle * r.1 * a.cos()), (q.0 + handle * r.0 * b.sin(), q.1 - handle * r.1 * b.cos()), q)
        })
        .collect()
}
/// From one point to another on an ellipse of which only the size is known, as SVG has it.
pub fn arc(from: Point, to: Point, r: Point, turn: f32, clockwise: bool, large: bool) -> Vec<Step> {
    let (mut rx, mut ry) = (r.0.abs(), r.1.abs());
    if from == to || rx < 1e-3 || ry < 1e-3 {
        return vec![Step::Line(to)];
    }
    let back = turned(-turn);
    let (x, y) = apply(&back, ((from.0 - to.0) / 2.0, (from.1 - to.1) / 2.0));
    // One that is too small to reach is made just large enough.
    let far = (x / rx).powi(2) + (y / ry).powi(2);
    if far > 1.0 {
        (rx, ry) = (rx * far.sqrt(), ry * far.sqrt());
    }
    let (a, b) = ((rx * y).powi(2), (ry * x).powi(2));
    let k = (((rx * ry).powi(2) - a - b) / (a + b)).max(0.0).sqrt() * if large == clockwise { -1.0 } else { 1.0 };
    let (cx, cy) = (k * rx * y / ry, -k * ry * x / rx);
    let angle = |x: f32, y: f32| (y / ry).atan2(x / rx);
    let start = angle(x - cx, y - cy);
    let mut by = angle(-x - cx, -y - cy) - start;
    if clockwise && by <= 0.0 {
        by += TAU;
    }
    if !clockwise && by >= 0.0 {
        by -= TAU;
    }
    let there = then(&turned(turn), &[1.0, 0.0, 0.0, 1.0, (from.0 + to.0) / 2.0, (from.1 + to.1) / 2.0]);
    let Outline::Path { steps, .. } = Outline::path(sweep((cx, cy), (rx, ry), start, by)).moved(&there) else { return vec![] };
    steps
}

/// What an area or a line is filled with.
#[derive(Clone, Debug, PartialEq)]
pub enum Paint {
    Plain(Color),
    Linear { from: Point, to: Point, stops: Vec<(f32, Color)> },
    Radial { center: Point, offset: Point, radius: Point, stops: Vec<(f32, Color)> },
}
impl Paint {
    /// Across a box, in the direction of `radians` from the left to the right.
    pub fn across(a: Rect, radians: f32, stops: Vec<(f32, Color)>) -> Paint {
        let (s, c) = radians.sin_cos();
        let half = (a.w * c.abs() + a.h * s.abs()) / 2.0;
        Paint::Linear { from: (a.cx() - c * half, a.cy() - s * half), to: (a.cx() + c * half, a.cy() + s * half), stops }
    }
    pub fn moved(self, m: &Matrix) -> Paint {
        match self {
            Paint::Linear { from, to, stops } => Paint::Linear { from: apply(m, from), to: apply(m, to), stops },
            Paint::Radial { center, offset, radius, stops } => Paint::Radial { center: apply(m, center), offset, radius, stops },
            p => p,
        }
    }
    pub fn seen(&self) -> bool {
        match self {
            Paint::Plain(c) => c.a > 0.0,
            Paint::Linear { stops, .. } | Paint::Radial { stops, .. } => stops.iter().any(|s| s.1.a > 0.0),
        }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Cap {
    #[default]
    Flat,
    Round,
    Square,
    Triangle,
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Corner {
    #[default]
    Miter,
    Bevel,
    Round,
    MiterOrBevel,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Stroke {
    pub paint: Paint,
    pub width: f32,
    /// At the start, at the end, and of each dash.
    pub caps: [Cap; 3],
    pub corner: Corner,
    pub miter: f32,
    /// How long dashes and gaps are, in widths of the line.
    pub dashes: Vec<f32>,
    pub shift: f32,
}
impl Stroke {
    pub fn plain(color: Color, width: f32) -> Stroke {
        Stroke { paint: Paint::Plain(color), width, caps: Default::default(), corner: Corner::Miter, miter: 10.0, dashes: vec![], shift: 0.0 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn near(a: Rect, b: Rect) {
        assert!((a.x - b.x).abs() < 0.1 && (a.y - b.y).abs() < 0.1 && (a.w - b.w).abs() < 0.1 && (a.h - b.h).abs() < 0.1, "{a:?} {b:?}");
    }
    #[test]
    fn boxes_around() {
        near(Outline::path(ellipse(50.0, 40.0, 30.0, 20.0)).bounds(), rect(20.0, 20.0, 60.0, 40.0));
        near(Outline::path(rectangle(rect(1.0, 2.0, 30.0, 20.0), 5.0, 5.0)).bounds(), rect(1.0, 2.0, 30.0, 20.0));
        let o = Outline::path(rectangle(rect(0.0, 0.0, 10.0, 20.0), 0.0, 0.0));
        near(o.moved(&about(turned(PI / 2.0), (5.0, 10.0))).bounds(), rect(-5.0, 5.0, 20.0, 10.0));
        let two = Outline::Joined(Box::new(o.clone()), vec![(Join::Intersect, o.moved(&[1.0, 0.0, 0.0, 1.0, 4.0, 0.0]))]);
        near(two.bounds(), rect(4.0, 0.0, 6.0, 20.0));
        near(Outline::path(vec![]).bounds(), rect(0.0, 0.0, 0.0, 0.0));
    }
    #[test]
    fn arcs_go_the_way_they_are_told() {
        let go = |clockwise, large| {
            let mut s = vec![Step::Move((0.0, 0.0))];
            s.extend(arc((0.0, 0.0), (20.0, 0.0), (10.0, 10.0), 0.0, clockwise, large));
            Outline::path(s).bounds()
        };
        // Clockwise from the left to the right is over the top.
        near(go(true, false), rect(0.0, -10.0, 20.0, 10.0));
        near(go(false, false), rect(0.0, 0.0, 20.0, 10.0));
        let quarter = arc((10.0, 0.0), (0.0, 10.0), (10.0, 10.0), 0.0, true, false);
        assert_eq!(quarter.len(), 1);
        assert_eq!(arc((10.0, 0.0), (0.0, 10.0), (10.0, 10.0), 0.0, true, true).len(), 3);
        assert_eq!(arc((1.0, 1.0), (1.0, 1.0), (5.0, 5.0), 0.0, true, true), [Step::Line((1.0, 1.0))]);
    }
}
