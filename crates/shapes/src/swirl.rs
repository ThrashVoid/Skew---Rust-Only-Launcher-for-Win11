//! The mark of Skew: three blades on their way around the middle. The same numbers made `res/skew.ico`, see `scripts/icon.py`.
use std::f32::consts::PI;

pub const BLADES: usize = 3;
const STEPS: usize = 40;
/// How far a blade goes around, and from which distance to which.
const SPAN: f32 = -156.0 * PI / 180.0;
const FROM: f32 = 0.70;
const TO: f32 = 0.25;
const WIDE: f32 = 0.185;

/// The outline of one blade in a circle of radius 1 around 0. It begins with a round head and ends in a point.
pub fn blade(n: usize) -> Vec<(f32, f32)> {
    let start = 2.0 * PI * n as f32 / BLADES as f32 - PI / 2.0;
    let on = |i: usize, side: f32| {
        let t = i as f32 / STEPS as f32;
        let (a, r) = (start + SPAN * t, FROM + (TO - FROM) * t + side * WIDE * (1.0 - t).powf(0.6));
        (a.cos() * r, a.sin() * r)
    };
    let (x, y) = (start.cos() * FROM, start.sin() * FROM);
    let head = (1..16).map(|k| start + PI + SPAN.signum() * PI * k as f32 / 16.0).map(|a| (x + WIDE * a.cos(), y + WIDE * a.sin()));
    (0..=STEPS).map(|i| on(i, 1.0)).chain((0..STEPS).rev().map(|i| on(i, -1.0))).chain(head).collect()
}

/// Whether a point lies in a shape.
pub fn within(shape: &[(f32, f32)], x: f32, y: f32) -> bool {
    let mut inside = false;
    for (i, &(ax, ay)) in shape.iter().enumerate() {
        let (bx, by) = shape[(i + 1) % shape.len()];
        if (ay > y) != (by > y) && x < ax + (y - ay) / (by - ay) * (bx - ax) {
            inside = !inside;
        }
    }
    inside
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn blades_stay_in_the_circle_and_do_not_touch() {
        let all: Vec<_> = (0..BLADES).map(blade).collect();
        assert!(all.iter().flatten().all(|p| p.0.hypot(p.1) < 1.0));
        for (i, b) in all.iter().enumerate() {
            assert!(all.iter().enumerate().all(|(k, o)| k == i || !b.iter().any(|p| within(o, p.0, p.1))), "blade {i}");
        }
    }
}
