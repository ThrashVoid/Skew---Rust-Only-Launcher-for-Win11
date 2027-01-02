//! Which files the viewer shows, and in which order files come.
use std::cmp::Ordering;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Picture,
    Film,
}

/// Windows reads the first dozen on its own. The others need an add-on from its store, which many computers have.
pub const PICTURES: [&str; 30] = [
    "jpg", "jpeg", "jpe", "jfif", "png", "gif", "bmp", "dib", "tif", "tiff", "ico", "webp", // The add-ons begin here.
    "heic", "heif", "avif", "jxl", "jxr", "wdp", "dds", "dng", "cr2", "cr3", "nef", "arw", "orf", "rw2", "raf", "pef", "srw", "hif",
];
pub const FILMS: [&str; 18] = ["mp4", "m4v", "mov", "mkv", "webm", "avi", "wmv", "asf", "mpg", "mpeg", "m2v", "ts", "m2ts", "mts", "3gp", "3g2", "3gpp", "qt"];

/// By the ending of its name, or of its path.
pub fn kind(name: &str) -> Option<Kind> {
    let name = name.rsplit(['\\', '/']).next()?;
    let (before, end) = name.rsplit_once('.')?;
    let is = |list: &[&str]| list.iter().any(|e| end.eq_ignore_ascii_case(e));
    if before.is_empty() {
        None
    } else if is(&PICTURES) {
        Some(Kind::Picture)
    } else {
        is(&FILMS).then_some(Kind::Film)
    }
}

/// As people expect it: `file 2` before `file 10`, capitals and small letters alike.
pub fn order(a: &str, b: &str) -> Ordering {
    let (mut x, mut y) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (x.peek().copied(), y.peek().copied()) {
            (None, None) => return a.cmp(b),
            (None, _) => return Ordering::Less,
            (_, None) => return Ordering::Greater,
            (Some(p), Some(q)) if p.is_ascii_digit() && q.is_ascii_digit() => {
                let number = |i: &mut std::iter::Peekable<std::str::Chars>| {
                    let mut s = String::new();
                    while let Some(c) = i.next_if(|c| c.is_ascii_digit()) {
                        if !(s.is_empty() && c == '0') {
                            s.push(c);
                        }
                    }
                    s
                };
                let (m, n) = (number(&mut x), number(&mut y));
                let o = m.len().cmp(&n.len()).then_with(|| m.cmp(&n));
                if o != Ordering::Equal {
                    return o;
                }
            }
            (Some(p), Some(q)) => {
                let o = p.to_lowercase().cmp(q.to_lowercase());
                if o != Ordering::Equal {
                    return o;
                }
                x.next();
                y.next();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_viewer_shows() {
        assert_eq!(kind(r"C:\a.b\Sea.JPG"), Some(Kind::Picture));
        assert_eq!(kind("sea 1.0.mkv"), Some(Kind::Film));
        for no in ["notes.txt", "jpg", ".png", r"C:\pictures.png\readme", "", "a."] {
            assert_eq!(kind(no), None, "{no}");
        }
    }
}
