//! Colours: the accent taken from the wallpaper and the palettes built from it.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

pub const fn rgb(hex: u32) -> Color {
    Color { r: ((hex >> 16) & 255) as f32 / 255.0, g: ((hex >> 8) & 255) as f32 / 255.0, b: (hex & 255) as f32 / 255.0, a: 1.0 }
}

impl Color {
    pub const WHITE: Color = rgb(0xffffff);
    pub const BLACK: Color = rgb(0);
    pub const fn alpha(self, a: f32) -> Color {
        Color { a, ..self }
    }
    pub fn mix(self, o: Color, t: f32) -> Color {
        let m = |a: f32, b: f32| a + (b - a) * t;
        Color { r: m(self.r, o.r), g: m(self.g, o.g), b: m(self.b, o.b), a: m(self.a, o.a) }
    }
    pub fn luminance(self) -> f32 {
        let f = |c: f32| if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) };
        0.2126 * f(self.r) + 0.7152 * f(self.g) + 0.0722 * f(self.b)
    }
    pub fn contrast(self, o: Color) -> f32 {
        let (a, b) = (self.luminance(), o.luminance());
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }
    pub fn hsl(self) -> (f32, f32, f32) {
        let (mx, mn) = (self.r.max(self.g).max(self.b), self.r.min(self.g).min(self.b));
        let (l, d) = ((mx + mn) / 2.0, mx - mn);
        if d < 1e-5 {
            return (0.0, 0.0, l);
        }
        let s = d / (1.0 - (2.0 * l - 1.0).abs()).max(1e-5);
        let h = if mx == self.r {
            ((self.g - self.b) / d).rem_euclid(6.0)
        } else if mx == self.g {
            (self.b - self.r) / d + 2.0
        } else {
            (self.r - self.g) / d + 4.0
        };
        (h * 60.0, s.min(1.0), l)
    }
    pub fn from_hsl(h: f32, s: f32, l: f32) -> Color {
        let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
        let hp = h.rem_euclid(360.0) / 60.0;
        let x = c * (1.0 - (hp % 2.0 - 1.0).abs());
        let (r, g, b) = match hp as u32 {
            0 => (c, x, 0.0),
            1 => (x, c, 0.0),
            2 => (0.0, c, x),
            3 => (0.0, x, c),
            4 => (x, 0.0, c),
            _ => (c, 0.0, x),
        };
        let m = l - c / 2.0;
        Color { r: r + m, g: g + m, b: b + m, a: 1.0 }
    }
    /// By how light it looks, how strong it is and its hue in degrees: what has the same lightness here also looks equally light.
    pub fn oklch(l: f32, c: f32, h: f32) -> Color {
        let of = |c: f32| {
            let (a, b) = (c * h.to_radians().cos(), c * h.to_radians().sin());
            let cube = |x: f32, y: f32| (l + x * a + y * b).powi(3);
            let (l, m, s) = (cube(0.396_337_78, 0.215_803_76), cube(-0.105_561_346, -0.063_854_17), cube(-0.089_484_18, -1.291_485_5));
            [4.076_741_7 * l - 3.307_711_6 * m + 0.230_969_94 * s, -1.268_438 * l + 2.609_757_4 * m - 0.341_319_4 * s, -0.004_196_086_3 * l - 0.703_418_6 * m + 1.707_614_7 * s]
        };
        // What no screen can show gets weaker, not another hue.
        let mut c = c;
        while c > 0.0 && of(c).iter().any(|v| !(-0.002..=1.002).contains(v)) {
            c -= 0.004;
        }
        let [r, g, b] = of(c.max(0.0)).map(|v| {
            let v = v.clamp(0.0, 1.0);
            if v <= 0.003_130_8 {
                v * 12.92
            } else {
                1.055 * v.powf(1.0 / 2.4) - 0.055
            }
        });
        Color { r, g, b, a: 1.0 }
    }
    /// The hue that goes with `oklch`.
    pub fn hue(self) -> f32 {
        let f = |c: f32| if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) };
        let (r, g, b) = (f(self.r), f(self.g), f(self.b));
        let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
        let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
        let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
        let (a, b) = (1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s, 0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s);
        b.atan2(a).to_degrees().rem_euclid(360.0)
    }
    pub fn hex(self) -> String {
        let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        format!("#{:02x}{:02x}{:02x}", q(self.r), q(self.g), q(self.b))
    }
    pub fn parse(s: &str) -> Option<Color> {
        let h = s.trim().trim_start_matches('#');
        (h.len() == 6).then(|| u32::from_str_radix(h, 16).ok()).flatten().map(rgb)
    }
}

/// The hue covering the most of an image, weighted towards colours that read as colours.
/// `None` for a grey image.
pub fn accent(rgba: &[u8]) -> Option<Color> {
    let mut w = [0f32; 36];
    let mut sum = [(0f32, 0f32, 0f32); 36];
    let mut n = 0f32;
    for p in rgba.as_chunks::<4>().0.iter().filter(|p| p[3] > 128) {
        let c = Color { r: p[0] as f32 / 255.0, g: p[1] as f32 / 255.0, b: p[2] as f32 / 255.0, a: 1.0 };
        let (h, s, l) = c.hsl();
        n += 1.0;
        let k = s * (1.0 - (2.0 * l - 1.0).abs()).powf(0.7);
        if k < 0.06 {
            continue;
        }
        let i = (h / 10.0) as usize % 36;
        w[i] += k;
        sum[i].0 += c.r * k;
        sum[i].1 += c.g * k;
        sum[i].2 += c.b * k;
    }
    let smooth = |i: usize| w[i] + 0.6 * (w[(i + 1) % 36] + w[(i + 35) % 36]);
    let i = (0..36).max_by(|&a, &b| smooth(a).total_cmp(&smooth(b)))?;
    if w[i] < n * 0.004 || w[i] == 0.0 {
        return None;
    }
    let c = Color { r: sum[i].0 / w[i], g: sum[i].1 / w[i], b: sum[i].2 / w[i], a: 1.0 };
    Some(vivid(c))
}

/// What stands for a picture without colours: a light grey, cool enough that the glass does not turn brown.
pub const PLAIN: Color = rgb(0xc3c9d6);
/// The accent that goes with a wallpaper, whatever it shows. All of Skew asks here, so that it has one colour.
pub fn theme(rgba: &[u8]) -> Color {
    accent(rgba).unwrap_or(PLAIN)
}
/// The colours a picture is made of, the most important one first. Those that are much alike count once.
pub fn swatches(rgba: &[u8], most: usize) -> Vec<Color> {
    // By the upper four bits of each part.
    let mut bins = vec![(0u32, [0u32; 3]); 4096];
    for p in rgba.as_chunks::<4>().0.iter().filter(|p| p[3] > 128) {
        let b = &mut bins[(p[0] as usize >> 4) << 8 | (p[1] as usize >> 4) << 4 | p[2] as usize >> 4];
        b.0 += 1;
        for (sum, v) in b.1.iter_mut().zip(p) {
            *sum += *v as u32;
        }
    }
    let all: Vec<(f32, Color)> = bins
        .iter()
        .filter(|b| b.0 > 0)
        .map(|(n, s)| {
            let part = |v: u32| v as f32 / *n as f32 / 255.0;
            let c = Color { r: part(s[0]), g: part(s[1]), b: part(s[2]), a: 1.0 };
            let most = c.r.max(c.g).max(c.b) - c.r.min(c.g).min(c.b);
            // A little of a strong colour is seen before a lot of grey.
            ((*n as f32).sqrt() * (0.35 + most), c)
        })
        .collect();
    let far = |a: Color, b: Color| ((a.r - b.r).powi(2) + (a.g - b.g).powi(2) + (a.b - b.b).powi(2)).sqrt();
    let mut out: Vec<Color> = vec![];
    while out.len() < most {
        let score = |x: &(f32, Color)| {
            let near = out.iter().map(|o| far(*o, x.1)).fold(1.0, f32::min);
            if near < 0.12 {
                0.0
            } else {
                x.0 * near
            }
        };
        match all.iter().map(|x| (score(x), x.1)).max_by(|a, b| a.0.total_cmp(&b.0)) {
            Some((s, c)) if s > 0.0 => out.push(c),
            _ => break,
        }
    }
    out
}

/// Same hue, in the range where it works as an accent on dark and light glass.
pub fn vivid(c: Color) -> Color {
    let (h, s, l) = c.hsl();
    readable(Color::from_hsl(h, s.clamp(0.55, 0.85), l.clamp(0.58, 0.68)))
}
/// Same colour, only lighter where it would be lost on dark glass. A grey one stays grey.
pub fn readable(mut out: Color) -> Color {
    // Blues and violets look darker than their lightness says.
    for _ in 0..8 {
        if out.contrast(rgb(0x131318)) >= 5.0 {
            break;
        }
        out = out.mix(Color::WHITE, 0.08);
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub design: crate::design::Design,
    pub skin: crate::pixel::Skin,
    pub dark: bool,
    pub text: Color,
    pub dim: Color,
    pub faint: Color,
    pub card: Color,
    /// Buttons and the empty part of sliders, rings and switches.
    pub track: Color,
    /// What fields and pickers sit in, and what lies on top there: the chosen item.
    pub well: Color,
    pub raised: Color,
    /// Under the pointer.
    pub glow: Color,
    pub line: Color,
    pub accent: Color,
    pub on_accent: Color,
    /// Glass tint, top and bottom.
    pub tint: (Color, Color),
    /// The opaque fallback when Windows' transparency effects are off.
    pub solid: Color,
    pub rim: Color,
    pub good: Color,
    pub warn: Color,
    pub bad: Color,
}

impl Palette {
    pub fn new(dark: bool, accent: Color, strength: f32) -> Self {
        let (h, _, _) = accent.hsl();
        let strength = strength.clamp(0.3, 0.95);
        let on_accent = if accent.contrast(rgb(0x101014)) >= accent.contrast(Color::WHITE) { rgb(0x101014) } else { Color::WHITE };
        if dark {
            let base = Color::from_hsl(h, 0.16, 0.075);
            let deep = Color::from_hsl(h, 0.20, 0.055);
            Self {
                design: crate::design::Design::Classic,
                skin: Default::default(),
                dark,
                text: rgb(0xf6f6f8),
                dim: Color::WHITE.alpha(0.66),
                faint: Color::WHITE.alpha(0.42),
                card: Color::WHITE.alpha(0.065),
                track: Color::WHITE.alpha(0.12),
                well: Color::WHITE.alpha(0.065),
                raised: Color::WHITE.alpha(0.17),
                glow: Color::WHITE.alpha(0.065),
                line: Color::WHITE.alpha(0.09),
                accent,
                on_accent,
                tint: (base.alpha(strength), deep.alpha((strength + 0.08).min(0.97))),
                solid: Color::from_hsl(h, 0.10, 0.09),
                rim: Color::WHITE.alpha(0.16),
                good: rgb(0x4ade80),
                warn: rgb(0xfbbf24),
                bad: rgb(0xf87171),
            }
        } else {
            // White glass needs more body than black, or a dark wallpaper makes it look dirty.
            let strength = 1.0 - (1.0 - strength) * 0.62;
            let base = Color::from_hsl(h, 0.30, 0.97);
            let mut accent = accent;
            while accent.contrast(Color::WHITE) < 4.5 {
                accent = accent.mix(Color::BLACK, 0.06);
            }
            Self {
                design: crate::design::Design::Classic,
                skin: Default::default(),
                dark,
                text: rgb(0x16161a),
                dim: Color::BLACK.alpha(0.62),
                faint: Color::BLACK.alpha(0.44),
                card: Color::WHITE.alpha(0.46),
                track: Color::BLACK.alpha(0.08),
                well: Color::BLACK.alpha(0.055),
                raised: Color::WHITE.alpha(0.88),
                glow: Color::BLACK.alpha(0.045),
                line: Color::BLACK.alpha(0.08),
                accent,
                on_accent: Color::WHITE,
                tint: (base.alpha(strength), base.mix(Color::from_hsl(h, 0.35, 0.9), 0.6).alpha((strength + 0.06).min(0.97))),
                solid: Color::from_hsl(h, 0.16, 0.95),
                rim: Color::WHITE.alpha(0.7),
                good: rgb(0x16a34a),
                warn: rgb(0xb45309),
                bad: rgb(0xdc2626),
            }
        }
    }
}

impl Palette {
    /// The same with glass in the colour of the accent. A grey accent has none to give.
    pub fn colourful(mut self) -> Self {
        let (h, s, _) = self.accent.hsl();
        if s < 0.08 {
            return self;
        }
        let s = s.min(0.6);
        let (top, bottom, solid) = if self.dark { ((s, 0.15), (s, 0.1), (s * 0.8, 0.14)) } else { ((s, 0.9), (s, 0.85), (s * 0.8, 0.9)) };
        let of = |(s, l): (f32, f32)| Color::from_hsl(h, s, l);
        self.tint = (of(top).alpha(self.tint.0.a), of(bottom).alpha(self.tint.1.a));
        self.solid = of(solid);
        self
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn colourful_glass_stays_readable() {
        for dark in [true, false] {
            for hue in (0..360).step_by(15) {
                let p = Palette::new(dark, readable(Color::from_hsl(hue as f32, 0.9, 0.5)), 0.74).colourful();
                for ground in [p.tint.0.alpha(1.0), p.tint.1.alpha(1.0), p.solid] {
                    assert!(ground.contrast(p.text) >= 7.0, "{hue} {dark}");
                }
            }
        }
        let grey = Palette::new(true, rgb(0x808080), 0.6);
        assert_eq!(grey.colourful(), grey);
    }
    use super::*;
    #[test]
    fn hsl_round_trip() {
        for c in [0x336699, 0xffcc00, 0x10ff80, 0x7f7f7f, 0xd76689] {
            let (h, s, l) = rgb(c).hsl();
            assert_eq!(Color::from_hsl(h, s, l).hex(), rgb(c).hex());
        }
    }
    #[test]
    fn even_lightness_round_trip() {
        for (l, c, h) in [(0.8, 0.1, 205.0), (0.5, 0.1, 62.0), (0.24, 0.035, 350.0), (0.9, 0.02, 158.0)] {
            let x = Color::oklch(l, c, h);
            assert!((x.hue() - h).abs() < 1.0, "{h}: {}", x.hue());
        }
        assert_eq!(Color::oklch(1.0, 0.0, 0.0).hex(), "#ffffff");
        assert_eq!(Color::oklch(0.627_96, 0.257_68, 29.23).hex(), "#ff0000");
    }
    #[test]
    fn a_dull_colour_becomes_readable_and_keeps_its_hue() {
        let c = readable(rgb(0x7b797d));
        assert!(c.contrast(rgb(0x131318)) >= 5.0);
        assert!(c.hsl().1 < 0.1, "grey stays grey");
        assert_eq!(readable(Color::WHITE), Color::WHITE);
    }
    #[test]
    fn every_picture_has_a_theme() {
        let img = |hex: u32| [(hex >> 16) as u8, (hex >> 8) as u8, hex as u8, 255].repeat(500);
        assert_eq!(theme(&img(0x808080)), PLAIN);
        assert_eq!(theme(&[]), PLAIN);
        assert_eq!(readable(PLAIN), PLAIN);
        assert_eq!(Some(theme(&img(0x2050c0))), accent(&img(0x2050c0)));
    }
    #[test]
    fn swatches_are_the_colours_of_the_picture() {
        let part = |hex: u32, n: usize| [(hex >> 16) as u8, (hex >> 8) as u8, hex as u8, 255].repeat(n);
        let v = swatches(&[part(0x203040, 600), part(0x223242, 300), part(0xe04020, 100)].concat(), 5);
        assert_eq!(v.len(), 2, "two that are alike are one: {v:?}");
        assert!(v.iter().any(|c| c.hex() == "#e04020"));
        assert!(swatches(&[], 5).is_empty());
    }
    #[test]
    fn accent_follows_the_image() {
        let img = |hex: u32, n: usize| [(hex >> 16) as u8, (hex >> 8) as u8, hex as u8, 255].repeat(n);
        let mut px = img(0x808080, 600);
        px.extend(img(0xd05070, 300));
        px.extend(img(0x3060c0, 100));
        let (h, ..) = accent(&px).unwrap().hsl();
        assert!(!(20.0..=330.0).contains(&h), "{h}");
        assert_eq!(accent(&img(0x404040, 100)), None);
        assert_eq!(accent(&[]), None);
    }
    #[test]
    fn text_is_readable_on_every_accent() {
        for h in (0..360).step_by(15) {
            for dark in [true, false] {
                let p = Palette::new(dark, vivid(Color::from_hsl(h as f32, 0.9, 0.4)), 0.7);
                assert!(p.text.contrast(p.solid) > 7.0);
                assert!(p.on_accent.contrast(p.accent) > 3.0, "hue {h} dark {dark}: {}", p.on_accent.contrast(p.accent));
            }
        }
    }
}
