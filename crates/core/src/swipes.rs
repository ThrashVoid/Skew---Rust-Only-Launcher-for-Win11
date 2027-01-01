//! Three and four fingers on the touchpad. Explorer answers them, so without it somebody else has to.
//!
//! What comes in is where the fingers are, in widths of the touchpad, and when. What goes out is what was meant. All fingers have to
//! go the same way: two of them pinching, or a hand that lies down, mean nothing.

/// Where one finger is. `y` grows downwards.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Finger {
    /// Stays the same for as long as the finger touches.
    pub id: u32,
    pub x: f32,
    pub y: f32,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    Left,
    Right,
    Up,
    Down,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Did {
    /// Left and right come again for each further bit of the way.
    Go(Way, usize),
    /// The fingers are off the touchpad after going left or right.
    Let,
    Tap(usize),
}

/// What the dock is asked for. The numbers go from one process to the other.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(isize)]
pub enum Wish {
    Next = 101,
    Before = 102,
    /// The window that is chosen now.
    Take = 103,
    /// All windows to choose from, or those back that were put away.
    Windows = 104,
    Desktop = 105,
    Search = 106,
    Notifications = 107,
}
impl Wish {
    pub const ALL: [Wish; 7] = [Wish::Next, Wish::Before, Wish::Take, Wish::Windows, Wish::Desktop, Wish::Search, Wish::Notifications];
    pub fn of(n: isize) -> Option<Wish> {
        Wish::ALL.into_iter().find(|w| *w as isize == n)
    }
}

/// What is set in Windows for three and for four fingers, as its own numbers. Nothing there means as it comes.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Set {
    pub slides: [Option<u32>; 2],
    pub taps: [Option<u32>; 2],
}
impl Set {
    pub fn wish(&self, d: Did) -> Option<Wish> {
        // 0 is nothing and 3 the volume, which are not ours. Another desktop (2) there is not without Explorer, so the next window.
        let slides = |n: usize| !matches!(self.slides.get(n - 3), Some(Some(0 | 3)) | None);
        match d {
            Did::Go(way, n) if slides(n) => Some(match way {
                Way::Left => Wish::Before,
                Way::Right => Wish::Next,
                Way::Up => Wish::Windows,
                Way::Down => Wish::Desktop,
            }),
            Did::Go(..) => None,
            Did::Let => Some(Wish::Take),
            // As it comes, three fingers search and four show the notifications. The other numbers Windows carries out by itself.
            Did::Tap(n) => match self.taps.get(n - 3)?.unwrap_or(n as u32 - 2) {
                1 => Some(Wish::Search),
                2 => Some(Wish::Notifications),
                _ => None,
            },
        }
    }
}

/// How far until it counts, in widths of the touchpad, and how far for each further window.
const FIRST: f32 = 0.07;
const NEXT: f32 = 0.11;
/// A tap is short and stays where it is.
const TAP_MS: u64 = 250;
const STILL: f32 = 0.025;
/// By then all fingers of a hand are down. One that comes later does not belong to them.
const LANDING_MS: u64 = 150;

#[derive(Debug, Default)]
pub struct Swipes {
    began: u64,
    /// Where each finger of the hand was when the last thing happened.
    from: Vec<Finger>,
    /// The most fingers there were.
    most: usize,
    moved: bool,
    last: Option<Way>,
    /// Too many, or a palm: nothing until all are off.
    spoilt: bool,
}
impl Swipes {
    pub fn touch(&mut self, t: u64, fingers: &[Finger], palm: bool) -> Option<Did> {
        if fingers.is_empty() {
            let was = std::mem::take(self);
            return match was.last {
                Some(Way::Left | Way::Right) => Some(Did::Let),
                Some(_) => None,
                None => (!was.spoilt && !palm && !was.moved && (3..=4).contains(&was.most) && t.saturating_sub(was.began) <= TAP_MS).then_some(Did::Tap(was.most)),
            };
        }
        if self.most == 0 {
            self.began = t;
        }
        self.spoilt |= palm && self.last.is_none() || fingers.len() > 4;
        if self.spoilt {
            self.most = self.most.max(1);
            return None;
        }
        if fingers.len() > self.most {
            if self.last.is_some() || self.most >= 3 && t.saturating_sub(self.began) > LANDING_MS {
                // It only rests there.
            } else {
                (self.most, self.from) = (fingers.len(), fingers.to_vec());
                return None;
            }
        }
        if self.most < 3 {
            // Two fingers scroll, and may wait for the third as long as they like.
            self.began = if self.moved(fingers) > STILL { 0 } else { self.began };
            self.from = fingers.to_vec();
            return None;
        }
        // While they are lifted one after the other nothing more is meant.
        let ways: Vec<(f32, f32)> = self.from.iter().filter_map(|a| fingers.iter().find(|b| b.id == a.id).map(|b| (b.x - a.x, b.y - a.y))).collect();
        if ways.len() < self.most {
            return None;
        }
        self.moved |= self.moved(fingers) > STILL;
        let n = ways.len() as f32;
        let (x, y) = (ways.iter().map(|w| w.0).sum::<f32>() / n, ways.iter().map(|w| w.1).sum::<f32>() / n);
        let far = x.hypot(y);
        let way = match (x.abs() > y.abs(), x > 0.0, y > 0.0) {
            (true, true, _) => Way::Right,
            (true, false, _) => Way::Left,
            (_, _, true) => Way::Down,
            (_, _, false) => Way::Up,
        };
        let along = |w: Way| matches!(w, Way::Left | Way::Right);
        if self.last.is_some_and(|l| along(l) != along(way) || !along(way) && l == way) {
            // It goes on the way it began, and up or down count once.
            if far >= NEXT && self.last == Some(way) {
                self.from = fingers.to_vec();
            }
            return None;
        }
        let together = ways.iter().all(|w| w.0 * x + w.1 * y > far * far * 0.3);
        if far < if self.last.is_some() { NEXT } else { FIRST } || !together {
            return None;
        }
        self.last = Some(way);
        self.from = fingers.to_vec();
        Some(Did::Go(way, self.most))
    }
    fn moved(&self, fingers: &[Finger]) -> f32 {
        self.from.iter().filter_map(|a| fingers.iter().find(|b| b.id == a.id).map(|b| (b.x - a.x).hypot(b.y - a.y))).fold(0.0, f32::max)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn hand(n: u32, x: f32, y: f32) -> Vec<Finger> {
        (0..n).map(|id| Finger { id, x: 0.3 + id as f32 * 0.12 + x, y: 0.3 + y }).collect()
    }
    /// `n` fingers come down one after the other, go that way in steps of 10 ms, and are lifted one after the other.
    fn swipe(n: u32, to: (f32, f32), steps: u32) -> Vec<Did> {
        let (mut s, mut out, mut t) = (Swipes::default(), vec![], 1000);
        for i in 1..=n {
            out.extend(s.touch(t, &hand(i, 0.0, 0.0), false));
            t += 8;
        }
        for i in 1..=steps {
            let part = i as f32 / steps as f32;
            out.extend(s.touch(t, &hand(n, to.0 * part, to.1 * part), false));
            t += 10;
        }
        for i in (0..n).rev() {
            out.extend(s.touch(t, &hand(i, to.0, to.1), false));
            t += 8;
        }
        out
    }
    #[test]
    fn each_way_is_understood() {
        for n in [3, 4] {
            let many = n as usize;
            assert_eq!(swipe(n, (0.0, -0.2), 20), [Did::Go(Way::Up, many)]);
            assert_eq!(swipe(n, (0.01, 0.25), 20), [Did::Go(Way::Down, many)]);
            assert_eq!(swipe(n, (0.1, 0.02), 10), [Did::Go(Way::Right, many), Did::Let]);
            assert_eq!(swipe(n, (-0.1, 0.0), 10), [Did::Go(Way::Left, many), Did::Let]);
        }
    }
    #[test]
    fn a_long_way_passes_several_windows() {
        let v = swipe(3, (0.32, 0.0), 40);
        assert_eq!(v.iter().filter(|d| **d == Did::Go(Way::Right, 3)).count(), 3, "{v:?}");
        assert_eq!(v.last(), Some(&Did::Let));
    }
    #[test]
    fn there_and_back_in_one_go() {
        let mut s = Swipes::default();
        let mut out = vec![];
        let ys: Vec<f32> = (0..=20).map(|i| -0.01 * i as f32).chain((0..=20).map(|i| -0.2 + 0.01 * i as f32)).collect();
        for (i, y) in ys.iter().enumerate() {
            out.extend(s.touch(i as u64 * 10, &hand(3, 0.0, *y), false));
        }
        assert_eq!(out, [Did::Go(Way::Up, 3), Did::Go(Way::Down, 3)]);
        assert_eq!(s.touch(900, &[], false), None);
    }
    #[test]
    fn taps() {
        assert_eq!(swipe(3, (0.0, 0.0), 3), [Did::Tap(3)]);
        assert_eq!(swipe(4, (0.005, 0.0), 3), [Did::Tap(4)]);
        assert_eq!(swipe(3, (0.0, 0.0), 60), [], "they only lay there");
        assert_eq!(swipe(3, (0.05, 0.0), 5), [], "neither one nor the other");
    }
    #[test]
    fn what_is_not_meant() {
        assert_eq!(swipe(1, (0.5, 0.0), 20), []);
        assert_eq!(swipe(2, (0.0, 0.5), 20), [], "scrolling");
        assert_eq!(swipe(2, (0.0, 0.0), 3), [], "a right click");
        assert_eq!(swipe(5, (0.0, -0.3), 20), []);
        // Two together and one the other way.
        let mut s = Swipes::default();
        let out: Vec<_> = (0..30)
            .filter_map(|i| {
                let d = i as f32 * 0.01;
                let mut h = hand(3, d, 0.0);
                h[0].x -= 2.0 * d;
                s.touch(i * 10, &h, false)
            })
            .collect();
        assert_eq!(out, []);
        // A palm.
        let mut s = Swipes::default();
        s.touch(0, &hand(3, 0.0, 0.0), true);
        assert!((1..30).all(|i| s.touch(i * 10, &hand(3, 0.0, i as f32 * 0.02), false).is_none()));
        assert_eq!(s.touch(400, &[], false), None);
        assert_eq!(s.touch(500, &hand(3, 0.0, 0.0), false), None);
        assert_eq!(s.touch(600, &hand(3, 0.0, 0.1), false), Some(Did::Go(Way::Down, 3)), "the next one counts again");
    }
    #[test]
    fn a_finger_that_comes_later_changes_nothing() {
        let mut s = Swipes::default();
        s.touch(0, &hand(3, 0.0, 0.0), false);
        assert_eq!(s.touch(300, &hand(4, 0.0, -0.1), false), Some(Did::Go(Way::Up, 3)));
    }
    #[test]
    fn scrolling_and_then_a_third_finger_is_no_tap() {
        let mut s = Swipes::default();
        for i in 0..10 {
            s.touch(1000 + i * 10, &hand(2, 0.0, i as f32 * 0.03), false);
        }
        s.touch(1110, &hand(3, 0.0, 0.27), false);
        assert_eq!(s.touch(1130, &[], false), None);
    }
    #[test]
    fn what_is_set_in_windows_counts() {
        let usual = Set::default();
        assert_eq!(usual.wish(Did::Go(Way::Up, 3)), Some(Wish::Windows));
        assert_eq!(usual.wish(Did::Go(Way::Left, 4)), Some(Wish::Before));
        assert_eq!(usual.wish(Did::Tap(3)), Some(Wish::Search));
        assert_eq!(usual.wish(Did::Tap(4)), Some(Wish::Notifications));
        let off = Set { slides: [Some(0), Some(3)], taps: [Some(0), Some(4)] };
        for d in [Did::Go(Way::Up, 3), Did::Go(Way::Right, 4), Did::Tap(3), Did::Tap(4)] {
            assert_eq!(off.wish(d), None);
        }
        assert!(Wish::ALL.iter().all(|w| Wish::of(*w as isize) == Some(*w)));
    }
}
