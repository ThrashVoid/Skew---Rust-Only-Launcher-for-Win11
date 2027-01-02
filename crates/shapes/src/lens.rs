//! Glass that bends. The compositor can blur and tint what is behind a piece of glass, but not bend it, so the bent
//! picture is worked out here, once for a place, a shape and a wallpaper. After that it lies still and costs nothing.
use crate::Rect;

/// A picture, four bytes a point, blue first and without transparency. It may be smaller than what it stands for.
pub struct Picture {
    w: usize,
    h: usize,
    px: Vec<[u8; 4]>,
    /// How many points of the screen one of its points covers.
    step: f32,
    /// Where on the screen its first point is.
    from: (f32, f32),
}

/// What the rim does to the light. Everything in points of the screen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lens {
    /// How wide the part is that bends.
    pub band: f32,
    /// How far from the outermost point the light comes that is seen there.
    pub reach: f32,
    /// By how much red goes further than blue, as a part of the way.
    pub spread: f32,
}

impl Picture {
    /// `None` when there are not enough bytes for its size.
    pub fn new(w: usize, h: usize, bgra: &[u8]) -> Option<Picture> {
        let px = bgra.as_chunks::<4>().0;
        (w > 0 && h > 0 && px.len() >= w * h).then(|| Picture { w, h, px: px[..w * h].to_vec(), step: 1.0, from: (0.0, 0.0) })
    }
    /// Only what glass at `r` can show, so that nothing else has to be blurred for it.
    pub fn part(&self, r: Rect, more: f32) -> Picture {
        let cut = |from: f32, long: f32, zero: f32, n: usize| {
            let a = (((from - more - zero) / self.step).floor().max(0.0) as usize).min(n - 1);
            let b = (((from + long + more - zero) / self.step).ceil().max(0.0) as usize).clamp(a + 1, n);
            (a, b)
        };
        let ((l, r), (t, b)) = (cut(r.x, r.w, self.from.0, self.w), cut(r.y, r.h, self.from.1, self.h));
        let px = self.px.chunks(self.w).take(b).skip(t).flat_map(|row| &row[l..r]).copied().collect();
        Picture { w: r - l, h: b - t, px, step: self.step, from: (self.from.0 + l as f32 * self.step, self.from.1 + t as f32 * self.step) }
    }
    /// The same on a screen `k` times as large. With everything at a half the bent picture takes a quarter of the time
    /// and of the memory, and what is well out of focus looks no different.
    pub fn scaled(self, k: f32) -> Picture {
        Picture { step: self.step * k, from: (self.from.0 * k, self.from.1 * k), ..self }
    }
    /// The same out of focus. What is blurred has no small parts left, so it can be kept small too.
    pub fn soft(&self, sigma: f32) -> Picture {
        let n = ((sigma / self.step / 2.0) as usize).clamp(1, 16);
        let mut out = self.smaller(n);
        let radius = (sigma / out.step).round() as usize;
        if radius > 0 {
            // Two passes of a box are close to a bell, and take the same time for every size.
            for _ in 0..2 {
                out = out.boxed(radius).turned().boxed(radius).turned();
            }
        }
        out
    }
    fn smaller(&self, n: usize) -> Picture {
        let (w, h) = (self.w.div_ceil(n), self.h.div_ceil(n));
        let mut px = Vec::with_capacity(w * h);
        for y in 0..h {
            let rows = y * n..((y + 1) * n).min(self.h);
            for x in 0..w {
                let cols = x * n..((x + 1) * n).min(self.w);
                let mut sum = [0u32; 3];
                for r in rows.clone() {
                    for p in &self.px[r * self.w + cols.start..r * self.w + cols.end] {
                        (0..3).for_each(|i| sum[i] += p[i] as u32);
                    }
                }
                let all = (rows.len() * cols.len()) as u32;
                px.push([(sum[0] / all) as u8, (sum[1] / all) as u8, (sum[2] / all) as u8, 255]);
            }
        }
        Picture { w, h, px, step: self.step * n as f32, from: self.from }
    }
    /// Every point becomes the middle of those up to `radius` beside it.
    fn boxed(&self, radius: usize) -> Picture {
        let all = (2 * radius + 1) as u32;
        let mut px = Vec::with_capacity(self.px.len());
        for row in self.px.chunks(self.w) {
            let at = |x: isize| row[x.clamp(0, self.w as isize - 1) as usize];
            let mut sum = [0u32; 3];
            for x in -(radius as isize)..=radius as isize {
                (0..3).for_each(|i| sum[i] += at(x)[i] as u32);
            }
            for x in 0..self.w as isize {
                px.push([(sum[0] / all) as u8, (sum[1] / all) as u8, (sum[2] / all) as u8, 255]);
                let (new, old) = (at(x + radius as isize + 1), at(x - radius as isize));
                (0..3).for_each(|i| sum[i] = sum[i] + new[i] as u32 - old[i] as u32);
            }
        }
        Picture { px, ..*self }
    }
    fn turned(&self) -> Picture {
        let px = (0..self.w).flat_map(|x| (0..self.h).map(move |y| (x, y))).map(|(x, y)| self.px[y * self.w + x]).collect();
        Picture { w: self.h, h: self.w, px, step: self.step, from: self.from }
    }
    /// The two columns around a place on the screen, and how far it is to the second.
    fn column(&self, x: f32) -> (usize, usize, f32) {
        place((x - self.from.0) / self.step, self.w)
    }
    fn line(&self, y: f32) -> (usize, usize, f32) {
        place((y - self.from.1) / self.step, self.h)
    }
    /// What is at a place of the screen, mixed from the four points around it.
    fn at(&self, x: f32, y: f32) -> [f32; 3] {
        let ((l, r, u), (t, b, v)) = (self.column(x), self.line(y));
        let (a, b) = (&self.px[t * self.w..][..self.w], &self.px[b * self.w..][..self.w]);
        mix(mix(part(a[l]), part(a[r]), u), mix(part(b[l]), part(b[r]), u), v)
    }
}
/// Rounds some points up and some down, so that slow changes get no steps.
fn grain(x: usize, y: usize) -> f32 {
    const ORDER: [[u8; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];
    (ORDER[y % 4][x % 4] as f32 + 0.5) / 16.0
}
fn place(v: f32, n: usize) -> (usize, usize, f32) {
    let v = (v - 0.5).clamp(0.0, (n - 1) as f32);
    let i = v as usize;
    (i, (i + 1).min(n - 1), v - i as f32)
}
fn part(p: [u8; 4]) -> [f32; 3] {
    [p[0] as f32, p[1] as f32, p[2] as f32]
}
fn mix(a: [f32; 3], b: [f32; 3], k: f32) -> [f32; 3] {
    [a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k, a[2] + (b[2] - a[2]) * k]
}

/// What is seen of `behind` through glass at `r` with round corners. The points of the result are premultiplied, blue
/// first, `r.w` wide and `r.h` high; both are rounded up. Outside the corners there is nothing.
pub fn bend(behind: &Picture, r: Rect, radius: f32, lens: Lens) -> Vec<u8> {
    let (w, h) = (r.w.ceil().max(0.0) as usize, r.h.ceil().max(0.0) as usize);
    let (hw, hh) = (r.w / 2.0, r.h / 2.0);
    let radius = radius.clamp(0.0, hw.min(hh));
    let band = lens.band.clamp(1.0, hw.min(hh).max(1.0));
    let near = band.max(radius);
    let mut out = vec![0u8; w * h * 4];
    // Most of it does not bend. There each row is two rows of the picture, mixed once.
    let columns: Vec<_> = (0..w).map(|i| behind.column(r.x + i as f32 + 0.5)).collect();
    let mut mixed = vec![];
    for (j, row) in out.chunks_exact_mut((w * 4).max(1)).enumerate() {
        let y = j as f32 + 0.5 - hh;
        let middle = hh - y.abs() > near;
        if middle {
            let (t, b, v) = behind.line(r.y + hh + y);
            mixed.clear();
            mixed.extend(behind.px[t * behind.w..][..behind.w].iter().zip(&behind.px[b * behind.w..][..behind.w]).map(|(a, b)| mix(part(*a), part(*b), v)));
        }
        for (i, o) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let x = i as f32 + 0.5 - hw;
            let (sx, sy) = (r.x + hw + x, r.y + hh + y);
            if middle && hw - x.abs() > near {
                let (l, r, u) = columns[i];
                let c = mix(mixed[l], mixed[r], u);
                let g = grain(i, j);
                *o = [(c[0] + g) as u8, (c[1] + g) as u8, (c[2] + g) as u8, 255];
                continue;
            }
            // How far inside it is, and which way is out.
            let (ax, ay) = (x.abs() - hw + radius, y.abs() - hh + radius);
            let (mx, my) = (ax.max(0.0), ay.max(0.0));
            let long = mx.hypot(my);
            let inside = radius - long - ax.max(ay).min(0.0);
            let cover = (inside + 0.5).clamp(0.0, 1.0);
            if cover == 0.0 {
                continue;
            }
            let t = (1.0 - inside / band).clamp(0.0, 1.0);
            let c = if t == 0.0 {
                behind.at(sx, sy)
            } else {
                let (nx, ny) = if long > 0.0 {
                    (mx / long, my / long)
                } else if ax > ay {
                    (1.0, 0.0)
                } else {
                    (0.0, 1.0)
                };
                let (nx, ny) = (nx * x.signum(), ny * y.signum());
                let far = t * t * lens.reach;
                let one = |k: f32, i: usize| behind.at(sx - nx * far * k, sy - ny * far * k)[i];
                [one(1.0 - lens.spread, 0), one(1.0, 1), one(1.0 + lens.spread, 2)]
            };
            let (a, g) = ((cover * 255.0 + 0.5) as u8, grain(i, j));
            *o = [((c[0] * cover + g) as u8).min(a), ((c[1] * cover + g) as u8).min(a), ((c[2] * cover + g) as u8).min(a), a];
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rect;
    const LENS: Lens = Lens { band: 26.0, reach: 44.0, spread: 0.05 };
    /// Blue grows to the right and green downwards.
    fn slope(w: usize, h: usize) -> Picture {
        let px: Vec<u8> = (0..h).flat_map(|y| (0..w).flat_map(move |x| [x as u8, y as u8, 0, 255])).collect();
        Picture::new(w, h, &px).unwrap()
    }
    fn at(v: &[u8], w: usize, x: usize, y: usize) -> [u8; 4] {
        v.as_chunks::<4>().0[y * w + x]
    }
    #[test]
    fn the_middle_is_what_lies_behind_and_the_rim_comes_from_further_in() {
        let v = bend(&slope(256, 200), rect(20.0, 30.0, 200.0, 120.0), 30.0, LENS);
        assert_eq!(v.len(), 200 * 120 * 4);
        assert_eq!(at(&v, 200, 100, 60), [120, 90, 0, 255]);
        let left = at(&v, 200, 0, 60);
        assert!(left[0] > 55 && left[1] == 90, "{left:?}");
        let low = at(&v, 200, 100, 119);
        assert!(low[1] < 112 && low[0] == 120, "{low:?}");
    }
    #[test]
    fn a_part_shows_the_same_as_the_whole() {
        let (p, r) = (slope(256, 200), rect(60.0, 40.0, 120.0, 90.0));
        assert_eq!(bend(&p, r, 30.0, LENS), bend(&p.part(r, 1.0), r, 30.0, LENS));
        assert_eq!(p.part(rect(900.0, 900.0, 10.0, 10.0), 0.0).px.len(), 1);
    }
    #[test]
    fn corners_are_round_and_clear_outside() {
        let v = bend(&slope(256, 200), rect(0.0, 0.0, 100.0, 80.0), 40.0, LENS);
        for (x, y) in [(0, 0), (99, 0), (0, 79), (99, 79)] {
            assert_eq!(at(&v, 100, x, y), [0; 4]);
        }
        assert!(v.as_chunks::<4>().0.iter().all(|p| p[..3].iter().all(|c| *c <= p[3])), "premultiplied");
    }
    #[test]
    fn it_takes_any_place_and_any_size() {
        let p = slope(64, 64);
        for r in [rect(-50.0, -50.0, 40.0, 30.0), rect(60.0, 60.0, 90.5, 33.3), rect(0.0, 0.0, 1.0, 1.0), rect(5.0, 5.0, 0.0, 9.0)] {
            assert_eq!(bend(&p, r, 99.0, LENS).len(), r.w.ceil() as usize * r.h.ceil() as usize * 4);
        }
        assert!(Picture::new(2, 2, &[0; 15]).is_none() && Picture::new(0, 2, &[]).is_none());
    }
    #[test]
    fn out_of_focus_keeps_the_light_and_loses_the_lines() {
        let px: Vec<u8> = (0..120 * 90).flat_map(|i| if i % 2 == 0 { [200, 200, 200, 255] } else { [0, 0, 0, 255] }).collect();
        for sigma in [1.0, 4.0, 20.0, 60.0] {
            let p = Picture::new(120, 90, &px).unwrap().soft(sigma);
            let c = p.at(60.0, 45.0)[0];
            assert!((90.0..=110.0).contains(&c), "{sigma}: {c}");
        }
    }
}
