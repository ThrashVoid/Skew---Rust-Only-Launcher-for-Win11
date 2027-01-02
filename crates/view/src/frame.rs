//! Where a picture lies in the window: how large, which part of it can be seen, and how it was turned.
//!
//! Lengths are pixels: those of the screen for the window, its own for the picture.
use skew_core::{rect, Rect};

/// Nobody needs a pixel larger than this.
const MOST: f32 = 32.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    /// The picture, upright.
    pub size: (f32, f32),
    /// The window's room for it.
    pub room: (f32, f32),
    /// Screen pixels for one of the picture.
    pub k: f32,
    /// The point of the picture in the middle of the room.
    pub at: (f32, f32),
    /// All of it is shown, also when the window changes.
    pub whole: bool,
}

impl Frame {
    pub fn new(size: (u32, u32), room: (f32, f32)) -> Frame {
        let size = (size.0.max(1) as f32, size.1.max(1) as f32);
        let mut f = Frame { size, room, k: 1.0, at: (0.0, 0.0), whole: true };
        f.fit();
        f
    }
    /// The scale at which all of it can be seen. A small picture stays as it is.
    pub fn least(&self) -> f32 {
        (self.room.0 / self.size.0).min(self.room.1 / self.size.1).clamp(1e-4, 1.0)
    }
    pub fn fit(&mut self) {
        (self.k, self.whole, self.at) = (self.least(), true, (self.size.0 / 2.0, self.size.1 / 2.0));
    }
    /// The window has another size.
    pub fn resize(&mut self, room: (f32, f32)) {
        self.room = room;
        if self.whole {
            self.fit();
        } else {
            self.zoom(self.k, (room.0 / 2.0, room.1 / 2.0));
        }
    }
    /// To this scale. What is at `p` in the room stays there.
    pub fn zoom(&mut self, k: f32, p: (f32, f32)) {
        let least = self.least();
        let k = k.clamp(least, MOST.max(least));
        let (dx, dy) = (p.0 - self.room.0 / 2.0, p.1 - self.room.1 / 2.0);
        let fixed = (self.at.0 + dx / self.k, self.at.1 + dy / self.k);
        self.k = k;
        self.at = (fixed.0 - dx / k, fixed.1 - dy / k);
        self.whole = k <= least * 1.001;
        self.hold();
    }
    /// Move it by so many screen pixels.
    pub fn pan(&mut self, dx: f32, dy: f32) {
        self.at = (self.at.0 - dx / self.k, self.at.1 - dy / self.k);
        self.hold();
    }
    /// It never leaves the room, and stays in the middle where it is smaller.
    fn hold(&mut self) {
        let one = |at: f32, size: f32, room: f32| {
            let half = room / self.k / 2.0;
            if size <= half * 2.0 {
                size / 2.0
            } else {
                at.clamp(half, size - half)
            }
        };
        self.at = (one(self.at.0, self.size.0, self.room.0), one(self.at.1, self.size.1, self.room.1));
    }
    /// It is larger than the room, so it can be moved.
    pub fn loose(&self) -> bool {
        self.size.0 * self.k > self.room.0 + 0.5 || self.size.1 * self.k > self.room.1 + 0.5
    }
    /// Where the whole picture lies in the room. Its corner is on a pixel, so nothing is blurred that need not be.
    pub fn place(&self) -> Rect {
        let (w, h) = (self.size.0 * self.k, self.size.1 * self.k);
        rect((self.room.0 / 2.0 - self.at.0 * self.k).round(), (self.room.1 / 2.0 - self.at.1 * self.k).round(), w, h)
    }
    /// What of the picture can be seen, in whole pixels of its own.
    pub fn seen(&self) -> [u32; 4] {
        let p = self.place();
        let one = |from: f32, room: f32, size: f32| {
            let a = (-from / self.k).max(0.0).floor();
            let b = ((room - from) / self.k).min(size).ceil();
            (a as u32, (b - a).max(1.0) as u32)
        };
        let ((x, w), (y, h)) = (one(p.x, self.room.0, self.size.0), one(p.y, self.room.1, self.size.1));
        [x, y, w.min(self.size.0 as u32 - x.min(self.size.0 as u32 - 1)), h.min(self.size.1 as u32 - y.min(self.size.1 as u32 - 1))]
    }
    /// A quarter turn to the right was made.
    pub fn turned(&mut self) {
        let at = (self.size.1 - self.at.1, self.at.0);
        self.size = (self.size.1, self.size.0);
        self.at = at;
        if self.whole {
            self.fit();
        } else {
            self.zoom(self.k, (self.room.0 / 2.0, self.room.1 / 2.0));
        }
    }
}

/// How photos say in which way they were held: 1 to 8. One more quarter turn to the right.
pub fn turn(how: u16) -> u16 {
    match how {
        2 => 7,
        3 => 8,
        4 => 5,
        5 => 2,
        6 => 3,
        7 => 4,
        8 => 1,
        _ => 6,
    }
}
pub fn sideways(how: u16) -> bool {
    (5..=8).contains(&how)
}
/// Which part of the file holds this part of the upright picture of `size`.
pub fn lying(part: [u32; 4], size: (u32, u32), how: u16) -> [u32; 4] {
    let ([x, y, w, h], (sw, sh)) = (part, size);
    let (right, below) = (sw - x - w, sh - y - h);
    match how {
        2 => [right, y, w, h],
        3 => [right, below, w, h],
        4 => [x, below, w, h],
        5 => [y, x, h, w],
        6 => [y, right, h, w],
        7 => [below, right, h, w],
        8 => [below, x, h, w],
        _ => part,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_fits_and_small_ones_stay_small() {
        let f = Frame::new((4000, 3000), (1000.0, 500.0));
        assert_eq!(f.place(), rect(167.0, 0.0, 4000.0 / 6.0, 500.0));
        assert_eq!(f.seen(), [0, 0, 4000, 3000]);
        assert!(!f.loose());
        assert_eq!(Frame::new((32, 16), (1000.0, 500.0)).place(), rect(484.0, 242.0, 32.0, 16.0));
    }
    #[test]
    fn what_is_under_the_pointer_stays_there() {
        let mut f = Frame::new((4000, 3000), (1000.0, 500.0));
        f.zoom(1.0, (500.0, 250.0));
        let p = (700.0, 100.0);
        let under = |f: &Frame| (f.at.0 + (p.0 - 500.0) / f.k, f.at.1 + (p.1 - 250.0) / f.k);
        let was = under(&f);
        f.zoom(3.0, p);
        let is = under(&f);
        assert!((was.0 - is.0).abs() < 0.01 && (was.1 - is.1).abs() < 0.01, "{was:?} {is:?}");
        assert!(f.loose() && !f.whole);
        // Out again as far as it goes, and it lies in the middle.
        f.zoom(0.0, p);
        assert_eq!(f, Frame::new((4000, 3000), (1000.0, 500.0)));
    }
    #[test]
    fn it_cannot_be_lost() {
        let mut f = Frame::new((4000, 3000), (1000.0, 500.0));
        f.zoom(1.0, (0.0, 0.0));
        f.pan(1e6, 1e6);
        assert_eq!(f.seen(), [0, 0, 1000, 500]);
        f.pan(-1e6, -1e6);
        assert_eq!(f.seen(), [3000, 2500, 1000, 500]);
        // A larger window shows more, and a zoomed one keeps its scale.
        f.resize((2000.0, 1000.0));
        assert_eq!((f.k, f.seen()), (1.0, [2000, 2000, 2000, 1000]));
    }
    #[test]
    fn all_of_it_stays_visible_when_the_window_changes() {
        let mut f = Frame::new((4000, 3000), (1000.0, 500.0));
        f.resize((400.0, 3000.0));
        assert_eq!(f.place().w, 400.0);
        f.turned();
        assert_eq!((f.size, f.place().w.round()), ((3000.0, 4000.0), 400.0));
    }
    /// Every way a camera can be held, checked pixel by pixel against the plain way of doing it.
    #[test]
    fn a_part_is_found_in_the_file() {
        // The file: 5 wide, 4 high, numbered.
        let (w, h) = (5u32, 4u32);
        let at = |x: u32, y: u32| y * w + x;
        // The same as `Pixels::turned`.
        let upright = |how: u16, x: u32, y: u32| match how {
            2 => at(w - 1 - x, y),
            3 => at(w - 1 - x, h - 1 - y),
            4 => at(x, h - 1 - y),
            5 => at(y, x),
            6 => at(y, h - 1 - x),
            7 => at(w - 1 - y, h - 1 - x),
            8 => at(w - 1 - y, x),
            _ => at(x, y),
        };
        for how in 1..=8 {
            let size = if sideways(how) { (h, w) } else { (w, h) };
            let part = [1, 2, 2, 1];
            let mut want: Vec<u32> = (0..2).map(|i| upright(how, 1 + i, 2)).collect();
            let [x, y, pw, ph] = lying(part, size, how);
            let mut got: Vec<u32> = (0..pw * ph).map(|i| at(x + i % pw, y + i / pw)).collect();
            want.sort();
            got.sort();
            assert_eq!(got, want, "{how}");
            // Four quarter turns are none.
            assert_eq!((0..4).fold(how, |h, _| turn(h)), how);
        }
        // One more turn to the right: what was at the left is at the top.
        for how in 1..=8 {
            let (sw, sh) = if sideways(how) { (h, w) } else { (w, h) };
            for (x, y) in (0..sw).flat_map(|x| (0..sh).map(move |y| (x, y))) {
                assert_eq!(upright(turn(how), sh - 1 - y, x), upright(how, x, y), "{how}");
            }
        }
    }
}
