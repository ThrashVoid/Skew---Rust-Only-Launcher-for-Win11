//! Alt+Tab in the themes: nine apps have a seat each, and a key that belongs to it. An app finds its seat again, today
//! and next week, so the hand learns where it is.
use serde::{Deserialize, Serialize};

pub const COUNT: usize = 9;
/// Where the keys are on the keyboard, three in a row: what Windows calls their scan codes. What is printed on them
/// depends on the keyboard; here it would be Q W E, A S D, Z X C.
pub const KEYS: [u16; COUNT] = [0x10, 0x11, 0x12, 0x1e, 0x1f, 0x20, 0x2c, 0x2d, 0x2e];

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Seat {
    pub app: String,
    /// When it was last seen open.
    pub last: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Seats(pub Vec<Seat>);

impl Seats {
    pub fn of(&self, app: &str) -> Option<usize> {
        self.0.iter().take(COUNT).position(|s| !app.is_empty() && s.app == app)
    }
    /// Give a seat to everyone who is there, the one used last first. Nobody who is there loses theirs.
    /// Returns whether somebody new has sat down.
    pub fn welcome(&mut self, open: &[&str], now: i64) -> bool {
        self.0.truncate(COUNT);
        for s in self.0.iter_mut().filter(|s| open.contains(&s.app.as_str())) {
            s.last = now;
        }
        let mut new = false;
        for app in open.iter().filter(|a| !a.is_empty()) {
            if self.of(app).is_some() {
                continue;
            }
            let seat = Seat { app: app.to_string(), last: now };
            if let Some(free) = self.0.iter_mut().find(|s| s.app.is_empty()) {
                *free = seat;
            } else if self.0.len() < COUNT {
                self.0.push(seat);
            } else if let Some(left) = self.0.iter_mut().filter(|s| !open.contains(&s.app.as_str())).min_by_key(|s| s.last) {
                // Whoever has been away for longest.
                *left = seat;
            } else {
                break;
            }
            new = true;
        }
        new
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn names(s: &Seats) -> String {
        s.0.iter().map(|s| s.app.as_str()).collect()
    }
    #[test]
    fn an_app_finds_its_seat_again() {
        let mut s = Seats::default();
        assert!(s.welcome(&["a", "b", "c"], 1));
        assert!(!s.welcome(&["c", "a"], 2));
        assert!(s.welcome(&["d", "b"], 3));
        assert_eq!((names(&s).as_str(), s.of("c"), s.of("x"), s.of("")), ("abcd", Some(2), None, None));
    }
    #[test]
    fn only_who_has_been_away_for_longest_loses_a_seat() {
        let mut s = Seats::default();
        s.welcome(&["a", "b", "c", "d", "e", "f", "g", "h", "i"], 1);
        s.welcome(&["a", "b", "d", "e", "f", "g", "h", "i"], 2);
        s.welcome(&["a", "b"], 3);
        assert!(s.welcome(&["x"], 4));
        assert_eq!(names(&s), "abxdefghi");
        // Everyone is there: the tenth stands.
        assert!(!s.welcome(&["a", "b", "x", "d", "e", "f", "g", "h", "i", "y"], 5));
        assert_eq!(s.of("y"), None);
    }
}
