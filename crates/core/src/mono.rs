//! App icons in black and white on dark: every icon becomes light shapes on a dark plate of the same form.

/// How much of the picture the plate leaves free on each side, and how round it is.
const ROUND: f32 = 0.24;
/// The size of an icon with a shape of its own on the plate.
const SHARE: f32 = 0.72;
const PLATE: (f32, f32) = (0.135, 0.075);

/// `bgra` is premultiplied, and so is the result, which has the same size.
pub fn plate(bgra: &[u8], w: usize, h: usize) -> Vec<u8> {
    let Some(tones) = Tones::of(bgra, w, h) else { return bgra.to_vec() };
    let side = w.min(h) as f32;
    let (l, t, bw, bh) = tones.bounds;
    // An icon that is a tile already keeps its size, one with a shape of its own is put on the plate.
    let long = bw.max(bh);
    let k = if tones.tile { long / side } else { long / (side * SHARE) };
    let (cx, cy) = (l + bw / 2.0, t + bh / 2.0);
    let mut out = vec![0; w * h * 4];
    for y in 0..h {
        for x in 0..w {
            let (dx, dy) = (x as f32 + 0.5 - w as f32 / 2.0, y as f32 + 0.5 - h as f32 / 2.0);
            let cover = rounded(dx, dy, side / 2.0, side * ROUND);
            if cover <= 0.0 {
                continue;
            }
            let ground = PLATE.0 + (PLATE.1 - PLATE.0) * (y as f32 + 0.5) / h as f32;
            let (light, a) = sample(bgra, w, h, cx + dx * k, cy + dy * k, k);
            let v = ground * (1.0 - a) + tones.map(light) * a;
            let i = (y * w + x) * 4;
            out[i..i + 3].fill((v * cover * 255.0 + 0.5) as u8);
            out[i + 3] = (cover * 255.0 + 0.5) as u8;
        }
    }
    out
}

/// Without a plate, for the small signs beside the clock: as light as can be, in their own shape.
pub fn sign(bgra: &[u8], w: usize, h: usize) -> Vec<u8> {
    let Some(tones) = Tones::of(bgra, w, h) else { return bgra.to_vec() };
    let mut out = bgra.to_vec();
    for p in out.as_chunks_mut::<4>().0 {
        let a = p[3] as f32 / 255.0;
        if a > 0.0 {
            let v = tones.map(light(p) / a).max(0.3);
            p[..3].fill((v * a * 255.0 + 0.5) as u8);
        }
    }
    out
}

/// Only the light shapes of `plate`, in one tone: what was dark lets the ground show. For themes that draw the plate themselves.
pub fn shape(bgra: &[u8], w: usize, h: usize, tone: u8) -> Vec<u8> {
    let Some(tones) = Tones::of(bgra, w, h) else { return bgra.to_vec() };
    let (l, t, bw, bh) = tones.bounds;
    // What lies on a tile is drawn as large as what stands alone.
    let k = if tones.tile { bw.max(bh) * 0.74 } else { bw.max(bh) } / w.min(h) as f32;
    let (cx, cy) = (l + bw / 2.0, t + bh / 2.0);
    let mut out = vec![0; w * h * 4];
    for (i, p) in out.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let (dx, dy) = ((i % w) as f32 + 0.5 - w as f32 / 2.0, (i / w) as f32 + 0.5 - h as f32 / 2.0);
        let (light, a) = sample(bgra, w, h, cx + dx * k, cy + dy * k, k);
        let v = tones.map(light);
        // Something without a plate has to stay whole, so its dark parts are only dimmed.
        let a = a * if tones.tile { ((v - 0.17) / 0.79).clamp(0.0, 1.0) } else { 0.35 + 0.65 * v };
        p[..3].fill((tone as f32 * a + 0.5) as u8);
        p[3] = (a * 255.0 + 0.5) as u8;
    }
    out
}

struct Tones {
    /// Left, top, width and height of what can be seen.
    bounds: (f32, f32, f32, f32),
    tile: bool,
    /// The darkest and the lightest tone that matter.
    low: f32,
    high: f32,
    /// What most of a tile is made of; it belongs into the dark.
    ground: f32,
}
impl Tones {
    fn of(bgra: &[u8], w: usize, h: usize) -> Option<Tones> {
        if w == 0 || h == 0 || bgra.len() < w * h * 4 {
            return None;
        }
        let at = |x: usize, y: usize| &bgra[(y * w + x) * 4..][..4];
        let (mut l, mut t, mut r, mut b) = (w, h, 0, 0);
        let mut seen = vec![];
        for y in 0..h {
            for x in 0..w {
                let p = at(x, y);
                if p[3] > 24 {
                    (l, t, r, b) = (l.min(x), t.min(y), r.max(x + 1), b.max(y + 1));
                }
                if p[3] > 128 {
                    seen.push(light(p) / (p[3] as f32 / 255.0));
                }
            }
        }
        if seen.is_empty() {
            return None;
        }
        let (bw, bh) = (r - l, b - t);
        // A tile fills its box but for its round corners, and is about square.
        let full = seen.len() as f32 / (bw * bh) as f32;
        let tile = full > 0.9 && bw.min(bh) as f32 / bw.max(bh) as f32 > 0.92 && bw.max(bh) as f32 > w.min(h) as f32 * 0.6;
        seen.sort_by(f32::total_cmp);
        let part = |q: f32| seen[((seen.len() - 1) as f32 * q) as usize];
        let (low, high) = (part(0.03), part(0.97));
        let ground = if tile {
            let inset = (bw.min(bh) / 12).max(1);
            let mut rim: Vec<f32> = vec![];
            for i in bw / 4..bw * 3 / 4 {
                rim.extend([at(l + i, t + inset), at(l + i, b - 1 - inset)].map(light));
            }
            for i in bh / 4..bh * 3 / 4 {
                rim.extend([at(l + inset, t + i), at(r - 1 - inset, t + i)].map(light));
            }
            rim.sort_by(f32::total_cmp);
            rim.get(rim.len() / 2).map_or(low, |m| m.clamp(low, high))
        } else {
            low
        };
        Some(Tones { bounds: (l as f32, t as f32, bw as f32, bh as f32), tile, low, high, ground })
    }
    /// The new tone of a light one, both from 0 to 1.
    fn map(&self, light: f32) -> f32 {
        let wide = self.high - self.low;
        // One tone only: a plain sign, which is white, or a plain tile, which is dark.
        if wide < 0.06 {
            return if self.tile { PLATE.0 } else { 0.94 };
        }
        if !self.tile {
            // Its darkest part can still be told from the plate.
            return 0.36 + 0.6 * ((light - self.low) / wide).clamp(0.0, 1.0);
        }
        // Whatever is furthest from the ground is the sign, and becomes the lightest.
        let (up, down) = (self.high - self.ground, self.ground - self.low);
        let (far, near, d) = if up >= down { (up, down, light - self.ground) } else { (down, up, self.ground - light) };
        if d >= 0.0 {
            0.15 + 0.81 * (d / far).min(1.0)
        } else {
            0.15 - 0.11 * (-d / near.max(0.01)).min(1.0)
        }
    }
}

/// How light a premultiplied pixel is, as the eye sees it.
fn light(p: &[u8]) -> f32 {
    (0.114 * p[0] as f32 + 0.587 * p[1] as f32 + 0.299 * p[2] as f32) / 255.0
}
/// Light (not premultiplied) and alpha around a point, over a box `k` pixels wide.
fn sample(bgra: &[u8], w: usize, h: usize, x: f32, y: f32, k: f32) -> (f32, f32) {
    let n = (k * 2.0).ceil().clamp(2.0, 6.0) as i32;
    let (mut sum, mut a) = (0.0, 0.0);
    for j in 0..n {
        for i in 0..n {
            let off = |i: i32| ((i as f32 + 0.5) / n as f32 - 0.5) * k.max(1.0);
            let (u, v) = (x + off(i) - 0.5, y + off(j) - 0.5);
            let (fx, fy) = (u - u.floor(), v - v.floor());
            for (dx, dy, q) in [(0, 0, (1.0 - fx) * (1.0 - fy)), (1, 0, fx * (1.0 - fy)), (0, 1, (1.0 - fx) * fy), (1, 1, fx * fy)] {
                let (px, py) = (u.floor() as i32 + dx, v.floor() as i32 + dy);
                if px >= 0 && py >= 0 && (px as usize) < w && (py as usize) < h {
                    let p = &bgra[(py as usize * w + px as usize) * 4..][..4];
                    sum += light(p) * q;
                    a += p[3] as f32 / 255.0 * q;
                }
            }
        }
    }
    let all = (n * n) as f32;
    if a > 0.0 {
        (sum / a, (a / all).min(1.0))
    } else {
        (0.0, 0.0)
    }
}
/// How much of a pixel a rounded square covers, whose middle is at 0.
fn rounded(x: f32, y: f32, half: f32, radius: f32) -> f32 {
    let (x, y) = (x.abs() - (half - radius), y.abs() - (half - radius));
    let far = x.max(0.0).hypot(y.max(0.0)) + x.max(y).min(0.0) - radius;
    (0.5 - far).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    const N: usize = 32;
    fn picture(f: impl Fn(usize, usize) -> [u8; 4]) -> Vec<u8> {
        (0..N * N).flat_map(|i| f(i % N, i / N)).collect()
    }
    fn at(p: &[u8], x: usize, y: usize) -> &[u8] {
        &p[(y * N + x) * 4..][..4]
    }
    #[test]
    fn nothing_keeps_its_colour() {
        let p = picture(|x, y| if (8..24).contains(&x) && y > 10 { [200, (y * 7) as u8, 30, 255] } else { [0; 4] });
        for q in [plate(&p, N, N), sign(&p, N, N)] {
            assert!(q.as_chunks::<4>().0.iter().all(|p| p[0] == p[1] && p[1] == p[2] && p[2] <= p[3]));
        }
    }
    #[test]
    fn a_light_tile_turns_dark_and_its_sign_light() {
        let p = picture(|x, y| if (12..20).contains(&x) && (12..20).contains(&y) { [160, 60, 20, 255] } else { [250, 250, 250, 255] });
        let q = plate(&p, N, N);
        assert!(at(&q, 16, 4)[0] < 60 && at(&q, 16, 16)[0] > 200, "{:?} {:?}", at(&q, 16, 4), at(&q, 16, 16));
        assert_eq!(at(&q, 0, 0)[3], 0, "round corners");
    }
    #[test]
    fn a_dark_sign_without_ground_can_be_seen() {
        let p = picture(|x, y| if x.abs_diff(16) + y.abs_diff(16) < 10 { [0, 0, 0, 255] } else { [0; 4] });
        let q = plate(&p, N, N);
        assert!(at(&q, 16, 16)[0] > 200 && at(&q, 16, 2)[0] < 60 && at(&q, 16, 2)[3] == 255);
        assert!(at(&sign(&p, N, N), 16, 16)[0] > 200);
    }
    #[test]
    fn a_shape_has_no_plate() {
        let tile = picture(|x, y| if (12..20).contains(&x) && (12..20).contains(&y) { [160, 60, 20, 255] } else { [250, 250, 250, 255] });
        let q = shape(&tile, N, N, 255);
        assert!(at(&q, 3, 16)[3] < 12 && at(&q, 16, 16)[3] > 200, "{:?} {:?}", at(&q, 3, 16), at(&q, 16, 16));
        assert!(shape(&tile, N, N, 0).as_chunks::<4>().0.iter().all(|p| p[..3] == [0; 3]));
    }
    #[test]
    fn nothing_stays_nothing() {
        assert_eq!(plate(&vec![0; N * N * 4], N, N), vec![0; N * N * 4]);
        assert_eq!((plate(&[], 0, 0), shape(&[], 0, 0, 255)), (vec![], vec![]));
    }
}
