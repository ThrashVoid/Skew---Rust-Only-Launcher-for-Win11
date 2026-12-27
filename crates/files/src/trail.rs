//! Where a tab has been: back, forward and up.
use std::path::{Path, PathBuf};

/// Older places than these are forgotten.
const MOST: usize = 100;

#[derive(Clone, Debug)]
pub struct Trail {
    places: Vec<PathBuf>,
    at: usize,
}

impl Trail {
    pub fn new(p: impl Into<PathBuf>) -> Self {
        Trail { places: vec![p.into()], at: 0 }
    }
    pub fn here(&self) -> &Path {
        &self.places[self.at]
    }
    /// Go somewhere new. What was ahead is gone.
    pub fn go(&mut self, p: impl Into<PathBuf>) {
        let p = p.into();
        if crate::names::same(&p, self.here()) {
            return;
        }
        self.places.truncate(self.at + 1);
        self.places.push(p);
        if self.places.len() > MOST {
            self.places.remove(0);
        }
        self.at = self.places.len() - 1;
    }
    pub fn can_back(&self) -> bool {
        self.at > 0
    }
    pub fn can_forward(&self) -> bool {
        self.at + 1 < self.places.len()
    }
    pub fn back(&mut self) -> bool {
        let can = self.can_back();
        self.at -= can as usize;
        can
    }
    pub fn forward(&mut self) -> bool {
        let can = self.can_forward();
        self.at += can as usize;
        can
    }
    /// The folder around this one. Returns the one that was left, to select it there.
    pub fn up(&mut self) -> Option<PathBuf> {
        let from = self.here().to_path_buf();
        self.go(from.parent()?.to_path_buf());
        Some(from)
    }
}

/// The pieces of a path for the row of names on top: what each says, and where it leads.
pub fn crumbs(p: &Path) -> Vec<(String, PathBuf)> {
    let mut v: Vec<_> = p.ancestors().filter(|a| !a.as_os_str().is_empty()).map(|a| (crate::names::shown(a), a.to_path_buf())).collect();
    v.reverse();
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn back_and_forward() {
        let mut t = Trail::new("/a");
        t.go("/a/b");
        t.go("/a/b/c");
        t.go("/a/b/c");
        assert!(t.back() && t.back() && !t.back());
        assert_eq!(t.here(), Path::new("/a"));
        assert!(t.forward());
        t.go("/x");
        assert!(!t.can_forward(), "a new way leaves the old one");
        t.back();
        assert_eq!(t.here(), Path::new("/a/b"));
    }
    #[test]
    fn up_says_where_from() {
        let mut t = Trail::new("/a/b");
        assert_eq!(t.up(), Some("/a/b".into()));
        assert_eq!(t.here(), Path::new("/a"));
        t.up();
        assert_eq!(t.up(), None, "there is nothing above the root");
        assert!(t.back());
        assert_eq!(t.here(), Path::new("/a"));
    }
    #[test]
    fn it_does_not_grow_for_ever() {
        let mut t = Trail::new("/");
        (0..500).for_each(|i| t.go(format!("/{i}")));
        assert_eq!(t.here(), Path::new("/499"));
        assert!(t.places.len() <= MOST);
    }
    #[test]
    fn crumbs_lead_back() {
        let c = crumbs(Path::new("/a/b"));
        assert_eq!(c.iter().map(|c| c.1.to_str().unwrap()).collect::<Vec<_>>(), ["/", "/a", "/a/b"]);
        assert_eq!(c[2].0, "b");
    }
    #[cfg(windows)]
    #[test]
    fn crumbs_of_drives() {
        let c = crumbs(Path::new(r"C:\Users\Ada"));
        assert_eq!(c.iter().map(|c| c.0.as_str()).collect::<Vec<_>>(), ["C:", "Users", "Ada"]);
        assert_eq!(c[0].1, Path::new(r"C:\"));
    }
}
