//! Names of files: which ones Windows takes, how they are put in order, and what a second copy is called.
use std::cmp::Ordering;
use std::path::{Component, Path, PathBuf};

/// Why a name cannot be used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bad {
    Empty,
    /// This sign is not allowed.
    Sign(char),
    /// Windows would cut off a dot or a space at the end without a word.
    End,
    /// `CON`, `NUL` and the like belong to devices.
    Reserved,
    TooLong,
}

const DEVICES: [&str; 6] = ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"];
/// In UTF-16 units, as Windows counts.
const LONGEST: usize = 255;

pub fn check(name: &str) -> Result<(), Bad> {
    if name.trim().is_empty() || name == "." || name == ".." {
        return Err(Bad::Empty);
    }
    if let Some(c) = name.chars().find(|c| c.is_control() || r#"<>:"/\|?*"#.contains(*c)) {
        return Err(Bad::Sign(c));
    }
    if name.ends_with(['.', ' ']) {
        return Err(Bad::End);
    }
    // What counts is everything before the first dot, without spaces at its end.
    let stem = name.split('.').next().unwrap_or("").trim_end().to_uppercase();
    let port = ["COM", "LPT"].iter().find_map(|p| stem.strip_prefix(p)).is_some_and(|n| n.chars().count() == 1 && n.chars().all(|c| "123456789¹²³".contains(c)));
    if port || DEVICES.contains(&stem.as_str()) {
        return Err(Bad::Reserved);
    }
    if name.encode_utf16().count() > LONGEST {
        return Err(Bad::TooLong);
    }
    Ok(())
}

/// The name and its ending, dot included. A name that starts with its only dot has no ending.
pub fn split(name: &str) -> (&str, &str) {
    const DOUBLE: [&str; 4] = [".tar.gz", ".tar.xz", ".tar.bz2", ".tar.zst"];
    let lower = name.to_ascii_lowercase();
    if let Some(d) = DOUBLE.iter().find(|d| lower.ends_with(*d) && lower.len() > d.len()) {
        return name.split_at(name.len() - d.len());
    }
    match name.rfind('.') {
        Some(i) if i > 0 => name.split_at(i),
        _ => (name, ""),
    }
}

/// The first name like `name` that is not taken: `a (2).txt`, `a (3).txt`. A number that is there already is counted on.
pub fn free(name: &str, folder: bool, taken: impl Fn(&str) -> bool) -> String {
    if !taken(name) {
        return name.into();
    }
    let (stem, end) = if folder { (name, "") } else { split(name) };
    let numbered = stem.strip_suffix(')').and_then(|s| s.rsplit_once(" (")).and_then(|(s, n)| Some((s, n.parse::<u64>().ok()?)));
    let (stem, from) = match numbered {
        Some((s, n)) if !s.is_empty() && n < u64::MAX / 2 => (s, n + 1),
        _ => (stem, 2),
    };
    let mut n = from;
    loop {
        let tail = format!(" ({n}){end}");
        // A long name gives way to the number, never the other way round.
        let room = LONGEST.saturating_sub(tail.encode_utf16().count());
        let mut used = 0;
        let short: String = stem
            .chars()
            .take_while(|c| {
                used += c.len_utf16();
                used <= room
            })
            .collect();
        let new = format!("{}{tail}", short.trim_end());
        if !taken(&new) {
            return new;
        }
        n += 1;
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

/// Two spellings of one path are the same for Windows.
pub fn fold(p: &Path) -> PathBuf {
    if !cfg!(windows) {
        return p.components().collect();
    }
    p.components().map(|c| PathBuf::from(c.as_os_str().to_string_lossy().to_lowercase())).collect()
}
pub fn same(a: &Path, b: &Path) -> bool {
    fold(a) == fold(b)
}
/// `a` is `b`, or somewhere in it.
pub fn within(a: &Path, b: &Path) -> bool {
    fold(a).starts_with(fold(b))
}
/// The part of a path that is shown: its last name, or the drive.
pub fn shown(p: &Path) -> String {
    match p.components().next_back() {
        Some(Component::Normal(n)) => n.to_string_lossy().into_owned(),
        _ => p.to_string_lossy().trim_end_matches('\\').into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_windows_does_not_take() {
        for ok in ["a", ".gitignore", "a.b.c", "Übung 1.txt", "COM", "COM10", "console", "nul-list.txt", "日本語"] {
            assert_eq!(check(ok), Ok(()), "{ok}");
        }
        assert_eq!(check("  "), Err(Bad::Empty));
        assert_eq!(check(".."), Err(Bad::Empty));
        assert_eq!(check("a:b"), Err(Bad::Sign(':')));
        assert_eq!(check("a\u{7}"), Err(Bad::Sign('\u{7}')));
        for end in ["a.", "a ", "a.txt."] {
            assert_eq!(check(end), Err(Bad::End), "{end}");
        }
        for device in ["con", "NUL.txt", "nul.tar.gz", "Com1", "LPT³.x", "aux .txt"] {
            assert_eq!(check(device), Err(Bad::Reserved), "{device}");
        }
        assert_eq!(check(&"a".repeat(255)), Ok(()));
        assert_eq!(check(&"a".repeat(256)), Err(Bad::TooLong));
        assert_eq!(check(&"😀".repeat(128)), Err(Bad::TooLong), "counted as Windows counts");
    }
    #[test]
    fn endings() {
        assert_eq!(split("a.txt"), ("a", ".txt"));
        assert_eq!(split("a.tar.gz"), ("a", ".tar.gz"));
        assert_eq!(split(".gitignore"), (".gitignore", ""));
        assert_eq!(split("a"), ("a", ""));
        assert_eq!(split("ß.TAR.GZ"), ("ß", ".TAR.GZ"));
    }
    #[test]
    fn a_free_name() {
        let taken = |l: &'static [&'static str]| move |n: &str| l.contains(&n);
        assert_eq!(free("a.txt", false, taken(&[])), "a.txt");
        assert_eq!(free("a.txt", false, taken(&["a.txt"])), "a (2).txt");
        assert_eq!(free("a.txt", false, taken(&["a.txt", "a (2).txt"])), "a (3).txt");
        assert_eq!(free("a (2).txt", false, taken(&["a (2).txt"])), "a (3).txt");
        assert_eq!(free("v1.2", true, taken(&["v1.2"])), "v1.2 (2)", "a folder has no ending");
        assert_eq!(free("(2)", true, taken(&["(2)"])), "(2) (2)");
        let long = format!("{}.txt", "a".repeat(251));
        let new = free(&long, false, |n| n == long);
        assert_eq!(check(&new), Ok(()));
        assert!(new.ends_with(" (2).txt"));
    }
    #[test]
    fn natural_order() {
        let mut l = vec!["file 10", "File 2", "file 1", "b", "a10b", "a9b", "a09b", "", "ä", "file"];
        l.sort_by(|a, b| order(a, b));
        assert_eq!(l, ["", "a09b", "a9b", "a10b", "b", "file", "file 1", "File 2", "file 10", "ä"]);
        // Longer than any number a computer counts with.
        let (big, bigger) = ("9".repeat(60), format!("1{}", "0".repeat(60)));
        assert_eq!(order(&big, &bigger), Ordering::Less);
    }
    #[test]
    fn paths() {
        assert!(within(Path::new("/a/b"), Path::new("/a")));
        assert!(within(Path::new("/a"), Path::new("/a/")));
        assert!(!within(Path::new("/ab"), Path::new("/a")), "a name that starts the same is another folder");
    }
}
