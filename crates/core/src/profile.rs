//! Profiles: a name, a picture, and a look and bar of one's own. Each is a folder with a `config.toml`:
//!
//! ```text
//! profile.txt                  the one in use
//! profiles/main/config.toml
//! profiles/main/picture-….png
//! ```
//!
//! Notes, to-dos and what was copied belong to the person, not to a look, so they stay outside.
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
/// Take away every picture but this one.
pub fn keep_picture(home: &Path, name: &str) {
    for f in std::fs::read_dir(home).into_iter().flatten().flatten() {
        let f = (f.file_name().to_string_lossy().into_owned(), f.path());
        if is_picture(&f.0) && f.0 != name {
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
    fn only_pictures_go() {
        let d = dir("picture");
        for f in ["config.toml", "picture-1.png", "picture-2.png", "picture-x.png"] {
            std::fs::write(d.join(f), "").unwrap();
        }
        keep_picture(&d, &picture_name(2));
        let mut left: Vec<_> = std::fs::read_dir(&d).unwrap().flatten().map(|f| f.file_name().into_string().unwrap()).collect();
        left.sort();
        assert_eq!(left, ["config.toml", "picture-2.png", "picture-x.png"]);
        assert!(!is_picture("..\\picture-1.png") && !is_picture("picture-.png"));
        let _ = std::fs::remove_dir_all(d);
    }
}
