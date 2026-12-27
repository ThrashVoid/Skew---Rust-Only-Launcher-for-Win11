//! The blocky look: its ground, and shapes made of squares. Everything here is worked out, no picture is loaded.
//! A *cell* is one square of the drawing.
use crate::color::{rgb, Color, Palette};
use crate::{rect, Rect};
use serde::{Deserialize, Serialize};

/// What everything is made of.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Skin {
    #[default]
    Glass,
    Pixel,
}

/// A tile of the ground is so many cells wide and high, and repeats.
pub const TILE: usize = 16;
/// Grass hangs down at most this many cells.
pub const TURF: usize = 4;
/// How large a cell is, in units of the interface.
pub const CELL: f32 = 2.0;

impl Palette {
    /// Earth and stone. Nothing shines through, so there is no strength to choose.
    pub fn pixel(dark: bool, accent: Color) -> Palette {
        let base = Palette::new(dark, accent, 0.95);
        if dark {
            let solid = rgb(0x32261d);
            Palette {
                skin: Skin::Pixel,
                text: rgb(0xf6f2e6),
                dim: rgb(0xf6f2e6).alpha(0.76),
                faint: rgb(0xf6f2e6).alpha(0.56),
                card: Color::BLACK.alpha(0.22),
                track: rgb(0x67625d),
                well: Color::BLACK.alpha(0.38),
                raised: rgb(0x736d67),
                glow: Color::WHITE.alpha(0.13),
                line: Color::BLACK.alpha(0.4),
                tint: (solid, solid),
                solid,
                rim: rgb(0x0e0a07),
                ..base
            }
        } else {
            let solid = rgb(0xc9c5bc);
            let ink = |hex: u32| {
                let mut c = rgb(hex);
                while c.contrast(solid) < 4.5 {
                    c = c.mix(Color::BLACK, 0.06);
                }
                c
            };
            let mut accent = base.accent;
            while accent.contrast(solid) < 3.2 {
                accent = accent.mix(Color::BLACK, 0.06);
            }
            Palette {
                skin: Skin::Pixel,
                text: rgb(0x26221d),
                dim: rgb(0x26221d).alpha(0.8),
                faint: rgb(0x26221d).alpha(0.64),
                card: Color::WHITE.alpha(0.24),
                track: rgb(0xb3aea4),
                well: Color::BLACK.alpha(0.13),
                raised: rgb(0xece8df),
                glow: Color::WHITE.alpha(0.34),
                line: Color::BLACK.alpha(0.24),
                accent,
                on_accent: Color::WHITE,
                tint: (solid, solid),
                solid,
                rim: rgb(0x37322b),
                good: ink(0x16a34a),
                warn: ink(0xb45309),
                bad: ink(0xdc2626),
                ..base
            }
        }
    }
}

/// The same number for the same place, and no pattern to be seen.
fn grain(x: usize, y: usize, seed: u32) -> u32 {
    let mut h = (x as u32).wrapping_mul(0x9e37_79b1) ^ (y as u32).wrapping_mul(0x85eb_ca77) ^ seed.wrapping_mul(0xc2b2_ae3d);
    h = (h ^ (h >> 15)).wrapping_mul(0x2c1b_3c6d);
    h = (h ^ (h >> 12)).wrapping_mul(0x297a_2d39);
    h ^ (h >> 15)
}
fn bytes(c: Color) -> [u8; 4] {
    let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    [q(c.b), q(c.g), q(c.r), 255]
}

/// One tile of earth, or of stone when it is light. Opaque BGRA, row by row. Quiet enough for text on top.
pub fn ground(p: &Palette) -> Vec<u8> {
    let away = |t: f32| if t < 0.0 { p.solid.mix(Color::BLACK, -t) } else { p.solid.mix(if p.dark { rgb(0xb98a5e) } else { Color::WHITE }, t) };
    let mut out = Vec::with_capacity(TILE * TILE * 4);
    for y in 0..TILE {
        for x in 0..TILE {
            // Patches two cells wide, with single cells strewn over them.
            let patch = [-0.10, 0.0, 0.0, 0.05][grain(x / 2, y / 2, 7) as usize % 4];
            let speck = match grain(x, y, 3) % 16 {
                0 => -0.16,
                1 => 0.10,
                2..=4 => -0.05,
                5..=6 => 0.04,
                _ => 0.0,
            };
            // Dark text needs a quieter ground than light text.
            out.extend(bytes(away((patch + speck) * if p.dark { 1.0 } else { 0.5 })));
        }
    }
    out
}
/// How far the grass hangs down in a column.
fn blade(x: usize) -> usize {
    [2, 3, 3, 2, 4, 3, 2, 2, 3, 4, 3, 2, 3, 2, 4, 3][x % TILE]
}
/// The upper edge: `TILE` × `TURF` cells of grass, premultiplied BGRA, with nothing between the blades.
pub fn turf(p: &Palette) -> Vec<u8> {
    let greens = if p.dark { [0x5d9c3c, 0x6fb348, 0x528b35, 0x64a741] } else { [0x74b84c, 0x86ca5b, 0x68a944, 0x7dc254] };
    let mut out = Vec::with_capacity(TILE * TURF * 4);
    for y in 0..TURF {
        for x in 0..TILE {
            let c = rgb(greens[grain(x, y, 11) as usize % 4]);
            out.extend(match blade(x) {
                n if y + 1 == n => bytes(c.mix(Color::BLACK, 0.32)),
                n if y < n => bytes(c),
                _ => [0; 4],
            });
        }
    }
    out
}

/// A box without its corners, as strips that do not overlap. `u`: the size of a cell.
pub fn notched(a: Rect, u: f32) -> ([Rect; 3], usize) {
    if a.w < u * 4.0 || a.h < u * 4.0 {
        return ([a; 3], 1);
    }
    let side = a.w - 2.0 * u;
    ([rect(a.x + u, a.y, side, u), rect(a.x, a.y + u, a.w, a.h - 2.0 * u), rect(a.x + u, a.bottom() - u, side, u)], 3)
}

/// The cells of a ring around (0, 0) from `from` to `to`, clockwise from twelve o'clock, both in 0..=1.
/// A cell is named by its corner; radius and width are counted in cells.
pub fn ring(radius: f32, width: f32, from: f32, to: f32) -> Vec<(i32, i32)> {
    let half = width.max(1.15) / 2.0;
    let n = (radius + half).ceil() as i32;
    let mut out = vec![];
    for y in -n..n {
        for x in -n..n {
            let (cx, cy) = (x as f32 + 0.5, y as f32 + 0.5);
            let d = cx.hypot(cy) - radius;
            let at = (cx.atan2(-cy) / std::f32::consts::TAU).rem_euclid(1.0);
            if d >= -half && d < half && at >= from && at <= to {
                out.push((x, y));
            }
        }
    }
    out
}

/// Which cells a picture covers, as runs of neighbours: column, row, length. `mask` is `side` cells wide and high with
/// `fine` × `fine` points to a cell; anything but 0 is covered.
pub fn runs(mask: &[u8], side: usize, fine: usize) -> Vec<(u16, u16, u16)> {
    let covered = |x: usize, y: usize| {
        let row = |j: usize| (0..fine).filter(|i| mask[(y * fine + j) * side * fine + x * fine + i] != 0).count();
        // Thin lines often lie between two cells, and must not vanish.
        (0..fine).map(row).sum::<usize>() * 100 >= fine * fine * 38
    };
    let mut out: Vec<(u16, u16, u16)> = vec![];
    for y in 0..side {
        let mut on = false;
        for x in 0..side {
            let now = covered(x, y);
            match out.last_mut() {
                Some(r) if now && on => r.2 += 1,
                _ if now => out.push((x as u16, y as u16, 1)),
                _ => {}
            }
            on = now;
        }
    }
    out
}

/// A premultiplied picture made of `side` × `side` cells. A cell is either there or not.
pub fn coarse(px: &[u8], (w, h): (usize, usize), side: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(side * side * 4);
    for y in 0..side {
        let (top, end) = (y * h / side, ((y + 1) * h / side).max(y * h / side + 1).min(h));
        for x in 0..side {
            let (left, right) = (x * w / side, ((x + 1) * w / side).max(x * w / side + 1).min(w));
            let (mut sum, mut n) = ([0u32; 4], 0);
            for j in top..end {
                for p in px[(j * w + left) * 4..(j * w + right) * 4].as_chunks::<4>().0 {
                    (0..4).for_each(|i| sum[i] += p[i] as u32);
                    n += 1;
                }
            }
            if n == 0 || sum[3] < n * 110 {
                out.extend([0; 4]);
            } else {
                out.extend([sum[0], sum[1], sum[2]].map(|v| (v * 255 / sum[3]).min(255) as u8));
                out.push(255);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_can_be_read_on_every_accent() {
        for h in (0..360).step_by(15) {
            for dark in [true, false] {
                let p = Palette::pixel(dark, crate::color::vivid(Color::from_hsl(h as f32, 0.9, 0.4)));
                for px in ground(&p).as_chunks::<4>().0 {
                    let c = Color { r: px[2] as f32 / 255.0, g: px[1] as f32 / 255.0, b: px[0] as f32 / 255.0, a: 1.0 };
                    assert!(p.text.contrast(c) > 6.0, "dark {dark} {}", c.hex());
                    let faint = c.mix(p.faint.alpha(1.0), p.faint.a);
                    assert!(faint.contrast(c) > 3.0, "faint, dark {dark} {}: {}", c.hex(), faint.contrast(c));
                }
                for (ink, on) in [(p.text, p.track), (p.text, p.raised), (p.on_accent, p.accent)] {
                    assert!(ink.contrast(on) > 4.0, "hue {h} dark {dark}: {}", ink.contrast(on));
                }
                assert!(p.accent.contrast(p.solid) > 3.0, "hue {h} dark {dark}");
            }
        }
    }
    #[test]
    fn strips_cover_the_box_once() {
        let a = rect(3.0, 5.0, 40.0, 20.0);
        let (s, n) = notched(a, 2.0);
        assert_eq!(s[..n].iter().map(|r| r.w * r.h).sum::<f32>(), 40.0 * 20.0 - 4.0 * 4.0);
        assert_eq!(notched(rect(0.0, 0.0, 40.0, 4.0), 2.0).1, 1, "too thin to lose its corners");
    }
    #[test]
    fn a_ring_is_whole_and_its_parts_make_it_up() {
        let all = ring(6.0, 1.0, 0.0, 1.0);
        for (x, y) in &all {
            assert!(all.contains(&(-x - 1, *y)) && all.contains(&(*x, -y - 1)), "the same on every side");
        }
        let (a, b) = (ring(6.0, 1.0, 0.0, 0.3), ring(6.0, 1.0, 0.3, 1.0));
        assert_eq!(a.len() + b.len(), all.len());
        assert!(ring(6.0, 1.0, 0.0, 0.25).iter().all(|(x, y)| *x >= 0 && *y < 0), "starts at the top, goes to the right");
    }
    #[test]
    fn runs_are_the_covered_cells() {
        // Two cells wide and high, four points each: the upper row covered, and one point of the last cell.
        let mut m = vec![0u8; 16];
        m[..8].fill(1);
        m[15] = 1;
        assert_eq!(runs(&m, 2, 2), [(0, 0, 2)]);
    }
    #[test]
    fn coarse_pictures_have_no_soft_edges() {
        let mut px = vec![0u8; 8 * 8 * 4];
        for (i, p) in px.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            if i % 8 < 4 {
                *p = [10, 100, 200, 255];
            } else if i % 8 == 4 {
                *p = [5, 50, 100, 128];
            }
        }
        let c = coarse(&px, (8, 8), 4);
        assert_eq!((&c[..4], &c[12..16]), (&[10, 100, 200, 255][..], &[0; 4][..]));
        assert!(c.as_chunks::<4>().0.iter().all(|p| p[3] == 0 || p[3] == 255));
        // Smaller than the cells asked for.
        assert_eq!(coarse(&[1, 2, 3, 255], (1, 1), 4).len(), 64);
    }
    #[test]
    fn grass_hangs_from_the_edge() {
        for dark in [true, false] {
            let t = turf(&Palette::pixel(dark, Color::WHITE));
            let there = |x: usize, y: usize| t[(y * TILE + x) * 4 + 3] == 255;
            for x in 0..TILE {
                assert!(there(x, 0) && there(x, 1) && (1..TURF).all(|y| !there(x, y) || there(x, y - 1)));
            }
        }
    }
}
