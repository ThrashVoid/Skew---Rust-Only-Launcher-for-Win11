//! Profiles: a name, a picture, and a look and bar of one's own. Each is a folder with a `config.toml`:
//!
//! ```text
//! profile.txt                  the one in use
//! profiles/main/config.toml
//! profiles/main/picture-….png
//! ```
//!
//! Notes, to-dos and what was copied belong to the person, not to a look, so they stay outside.
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// The one everybody starts with.
pub const FIRST: &str = "main";
/// The side of a profile picture, in pixels.
pub const PICTURE: u32 = 256;

/// Names of folders come from a file people can edit, so nothing may lead out of `profiles`.
fn valid(id: &str) -> bool {
    (1..=40).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}
/// The profile in use.
pub fn active(data: &Path) -> String {
    let id = crate::store::read(&data.join("profile.txt")).unwrap_or_default().trim().to_string();
    if valid(&id) && folder(data, &id).is_dir() {
        id
    } else {
        FIRST.into()
    }
}
pub fn folder(data: &Path, id: &str) -> PathBuf {
    data.join("profiles").join(id)
}
/// Where the profile in use keeps its files.
pub fn home(data: &Path) -> PathBuf {
    folder(data, &active(data))
}
pub fn settings(data: &Path) -> PathBuf {
    home(data).join("config.toml")
}

/// The picture is kept under a new name each time, because pictures are remembered by their name.
pub fn picture_name(now: i64) -> String {
    format!("picture-{now}.png")
}
/// Whether the settings may name this file as the picture.
pub fn is_picture(name: &str) -> bool {
    name.strip_prefix("picture-").and_then(|n| n.strip_suffix(".png")).is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}
/// The picture as it was chosen, for cutting it anew.
pub fn whole_name(now: i64) -> String {
    format!("whole-{now}.png")
}
/// Whether a file can be cut anew. Pictures from before Skew kept the whole one count for it.
pub fn is_whole(name: &str) -> bool {
    is_picture(name) || name.strip_prefix("whole-").is_some_and(|n| is_picture(&format!("picture-{n}")))
}

/// Which part of a picture is shown: the middle of it, from 0 to 1 each way, and how much larger than it has to be.
/// The part is a square.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct View {
    pub x: f32,
    pub y: f32,
    pub zoom: f32,
}
impl Default for View {
    fn default() -> Self {
        View { x: 0.5, y: 0.5, zoom: 1.0 }
    }
}
impl View {
    /// Closer than this a face is only squares: the whole picture is kept with four times the pixels needed.
    pub const MOST: f32 = 4.0;
    /// The side of the part, in pixels of a picture of `w`×`h`.
    pub fn side(self, w: u32, h: u32) -> f32 {
        w.min(h) as f32 / self.zoom
    }
    /// The nearest one that shows nothing beyond the edges.
    pub fn within(self, w: u32, h: u32) -> View {
        let or = |v: f32, d: f32| if v.is_finite() { v } else { d };
        let zoom = or(self.zoom, 1.0).clamp(1.0, View::MOST);
        let s = View { zoom, ..self }.side(w, h) / 2.0;
        let on = |v: f32, len: u32| {
            let half = (s / len.max(1) as f32).min(0.5);
            or(v, 0.5).clamp(half, 1.0 - half)
        };
        View { x: on(self.x, w), y: on(self.y, h), zoom }
    }
    /// The picture is pushed by parts of what is shown: `(1, 0)` brings in what is a whole frame to the left.
    pub fn pushed(self, w: u32, h: u32, by: (f32, f32)) -> View {
        let s = self.side(w, h);
        View { x: self.x - by.0 * s / w.max(1) as f32, y: self.y - by.1 * s / h.max(1) as f32, ..self }.within(w, h)
    }
    /// Zoom as a slider has it, from 0 to 1. Each step on it makes the picture larger by the same factor.
    pub fn level(self) -> f32 {
        self.zoom.ln() / View::MOST.ln()
    }
    pub fn at_level(self, w: u32, h: u32, level: f32) -> View {
        View { zoom: View::MOST.powf(level), ..self }.within(w, h)
    }
    /// The part in whole pixels: x, y and side.
    pub fn part(self, w: u32, h: u32) -> (u32, u32, u32) {
        let v = self.within(w, h);
        let s = (v.side(w, h).round() as u32).clamp(1, w.min(h).max(1));
        let at = |c: f32, len: u32| ((c * len as f32 - s as f32 / 2.0).round().max(0.0) as u32).min(len.saturating_sub(s));
        (at(v.x, w), at(v.y, h), s)
    }
}

/// Take away every picture but these.
pub fn keep_pictures(home: &Path, names: &[&str]) {
    for f in std::fs::read_dir(home).into_iter().flatten().flatten() {
        let f = (f.file_name().to_string_lossy().into_owned(), f.path());
        if is_whole(&f.0) && !names.contains(&f.0.as_str()) {
            let _ = std::fs::remove_file(f.1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("skew-profile-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }
    #[test]
    fn the_first_one_unless_another_is_there() {
        let d = dir("active");
        assert_eq!(active(&d), FIRST);
        std::fs::write(d.join("profile.txt"), "work\r\n").unwrap();
        assert_eq!(active(&d), FIRST, "its folder is missing");
        std::fs::create_dir_all(folder(&d, "work")).unwrap();
        assert_eq!(settings(&d), d.join("profiles").join("work").join("config.toml"));
        for bad in ["../..", "", "C:\\Windows", "Work", "a/b", "."] {
            std::fs::write(d.join("profile.txt"), bad).unwrap();
            assert_eq!(active(&d), FIRST, "{bad}");
        }
        let _ = std::fs::remove_dir_all(d);
    }
    #[test]
    fn a_part_stays_on_the_picture() {
        let v = View::default();
        assert_eq!(v.part(400, 200), (100, 0, 200), "the middle, as large as it goes");
        assert_eq!(v.pushed(400, 200, (9.0, 9.0)).part(400, 200), (0, 0, 200), "pushed right shows the left end");
        assert_eq!(v.pushed(400, 200, (-9.0, 0.0)).part(400, 200), (200, 0, 200));
        let close = v.at_level(400, 200, 0.5);
        assert!((close.zoom - 2.0).abs() < 1e-4 && (close.level() - 0.5).abs() < 1e-4);
        assert_eq!(close.pushed(400, 200, (0.0, -0.5)).part(400, 200), (150, 100, 100));
        assert_eq!(close.pushed(400, 200, (0.0, -0.5)).at_level(400, 200, 0.0).part(400, 200), (100, 0, 200), "zooming out leaves no gap");
        for bad in [f32::NAN, f32::INFINITY, -7.0, 1e9] {
            let (x, y, s) = View { x: bad, y: bad, zoom: bad }.part(300, 500);
            assert!(s > 0 && x + s <= 300 && y + s <= 500, "{bad}");
        }
        assert_eq!(View::default().part(1, 1), (0, 0, 1));
    }
    #[test]
    fn only_pictures_go() {
        let d = dir("picture");
        for f in ["config.toml", "picture-1.png", "picture-2.png", "picture-x.png", "whole-2.png", "whole-3.png"] {
            std::fs::write(d.join(f), "").unwrap();
        }
        keep_pictures(&d, &[&picture_name(2), &whole_name(3)]);
        let mut left: Vec<_> = std::fs::read_dir(&d).unwrap().flatten().map(|f| f.file_name().into_string().unwrap()).collect();
        left.sort();
        assert_eq!(left, ["config.toml", "picture-2.png", "picture-x.png", "whole-3.png"]);
        assert!(!is_whole("whole-..\\1.png") && !is_whole("whole-.png") && !is_picture("whole-1.png"));
        assert!(!is_picture("..\\picture-1.png") && !is_picture("picture-.png"));
        let _ = std::fs::remove_dir_all(d);
    }
}
