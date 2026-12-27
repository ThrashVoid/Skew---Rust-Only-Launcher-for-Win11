//! Where somebody stopped watching, so that a long film goes on from there. `watched.json` in Skew's data folder.
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Shorter ones start at the beginning.
const LONG: f64 = 300.0;
const KEPT: usize = 60;

#[derive(Serialize, Deserialize, Default, Debug)]
pub struct Left {
    /// The newest last.
    films: Vec<(String, f64)>,
}
fn file(dir: &Path) -> PathBuf {
    dir.join("watched.json")
}
impl Left {
    /// Read right before it is used: there may be several windows.
    pub fn load(dir: &Path) -> Left {
        std::fs::read(file(dir)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }
    pub fn of(&self, film: &str) -> Option<f64> {
        self.films.iter().find(|f| f.0 == film).map(|f| f.1)
    }
    /// The film was closed at `at`. Nothing is kept of one that has hardly begun, or is as good as over.
    pub fn set(&mut self, film: &str, at: f64, length: f64) {
        self.films.retain(|f| f.0 != film);
        if length >= LONG && at > 30.0 && at < length - (length * 0.04).min(180.0) {
            self.films.push((film.into(), at));
            let more = self.films.len().saturating_sub(KEPT);
            self.films.drain(..more);
        }
    }
    pub fn save(&self, dir: &Path) {
        if let Ok(b) = serde_json::to_vec(self) {
            let _ = skew_core::store::write_atomic(&file(dir), &b);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_is_worth_it() {
        let mut l = Left::default();
        l.set("a", 1000.0, 6000.0);
        l.set("short", 100.0, 200.0);
        l.set("begun", 10.0, 6000.0);
        l.set("over", 5900.0, 6000.0);
        assert_eq!(l.films, [("a".to_string(), 1000.0)]);
        // Watched to the end the next time.
        l.set("a", 6000.0, 6000.0);
        assert!(l.films.is_empty());
        for i in 0..KEPT + 5 {
            l.set(&i.to_string(), 400.0, 6000.0);
        }
        assert_eq!((l.films.len(), l.of("4"), l.of("5")), (KEPT, None, Some(400.0)));
    }
}
