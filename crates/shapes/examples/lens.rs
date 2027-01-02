//! How long bent glass takes, for the pieces of a desktop: `lens [wallpaper.bgra width height out.bgra]`.
use skew_shapes::lens::{bend, Lens, Picture};
use skew_shapes::rect;
use std::time::Instant;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let given = a.len() == 4;
    let (w, h): (usize, usize) = if given { (a[1].parse().unwrap(), a[2].parse().unwrap()) } else { (2560, 1440) };
    let mut px = if given { std::fs::read(&a[0]).unwrap() } else { (0..w * h).flat_map(|i| [(i % w / 10) as u8, (i / w / 6) as u8, (i % 251) as u8, 255]).collect() };
    let best = |what: &str, f: &mut dyn FnMut()| {
        let t = (0..9).map(|_| {
            let t = Instant::now();
            f();
            t.elapsed().as_secs_f64() * 1000.0
        });
        let mut t: Vec<f64> = t.collect();
        t.sort_by(f64::total_cmp);
        println!("{what}: {:.2} ms, at worst {:.2}", t[4], t[8]);
    };
    let wall = Picture::new(w, h, &px).unwrap();
    let k = w as f32 / 1600.0;
    let lens = Lens { band: 26.0 * k, reach: 44.0 * k, spread: 0.05 };
    for (what, x, y, pw, ph, r, blur) in [
        ("button", 394.0, 802.0, 76.0, 76.0, 38.0, 2.2),
        ("apps", 482.0, 802.0, 536.0, 76.0, 38.0, 2.2),
        ("status", 1030.0, 802.0, 176.0, 76.0, 38.0, 2.2),
        ("Start", 420.0, 134.0, 760.0, 606.0, 52.0, 15.0),
    ] {
        let at = rect((x * k).round(), (y * k).round(), (pw * k).round(), (ph * k).round());
        let mut v = vec![];
        let mut from = wall.part(at, 3.0 * blur * k).soft(blur * k);
        best(&format!("{what}, out of focus"), &mut || from = wall.part(at, 3.0 * blur * k).soft(blur * k));
        best(&format!("{what}, bent"), &mut || v = bend(&from, at, r * k, lens));
        if what == "Start" {
            let from = wall.part(at, 3.0 * blur * k).soft(blur * k).scaled(0.5);
            let half = Lens { band: lens.band / 2.0, reach: lens.reach / 2.0, ..lens };
            best("Start at a half, bent", &mut || drop(bend(&from, at.scale(0.5), r * k / 2.0, half)));
        }
        for (j, row) in v.chunks(at.w as usize * 4).enumerate() {
            for (i, p) in row.as_chunks::<4>().0.iter().enumerate() {
                let o = ((at.y as usize + j) * w + at.x as usize + i) * 4;
                (0..3).for_each(|c| px[o + c] = (p[c] as u32 + px[o + c] as u32 * (255 - p[3] as u32) / 255) as u8);
            }
        }
    }
    if given {
        std::fs::write(&a[3], &px).unwrap();
    }
}
