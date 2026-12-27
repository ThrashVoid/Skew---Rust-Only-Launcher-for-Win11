//! What a folder shows: its entries in order, and which of them are selected.
use crate::names;
use std::cmp::Ordering;
use std::collections::HashSet;

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Entry {
    pub name: String,
    pub folder: bool,
    pub size: u64,
    /// Seconds since 1970.
    pub modified: i64,
    pub hidden: bool,
    /// Leads somewhere else.
    pub link: bool,
    /// Only in the cloud: opening it downloads it.
    pub cloud: bool,
}
impl Entry {
    /// The ending in small letters, without its dot.
    pub fn ending(&self) -> String {
        if self.folder {
            return String::new();
        }
        self.name.rfind('.').filter(|i| *i > 0).map_or(String::new(), |i| self.name[i + 1..].to_lowercase())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum By {
    #[default]
    Name,
    Modified,
    Kind,
    Size,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Sort {
    pub by: By,
    pub down: bool,
}

/// Folders come first, whichever way round. What is equal is in order of names.
pub fn compare(a: &Entry, b: &Entry, s: Sort) -> Ordering {
    let by = match s.by {
        By::Name => Ordering::Equal,
        By::Modified => a.modified.cmp(&b.modified),
        By::Kind => a.ending().cmp(&b.ending()),
        By::Size => a.size.cmp(&b.size),
    };
    let turned = |o: Ordering| if s.down { o.reverse() } else { o };
    b.folder.cmp(&a.folder).then(turned(by)).then_with(|| {
        let o = names::order(&a.name, &b.name);
        if s.by == By::Name {
            turned(o)
        } else {
            o
        }
    })
}

/// A folder as it is shown. Places count in the order on screen.
#[derive(Default)]
pub struct List {
    all: Vec<Entry>,
    /// Which entries are shown, in order.
    shown: Vec<usize>,
    pub sort: Sort,
    pub hidden: bool,
    filter: String,
    /// By name, so that they stay selected when the order changes or the folder is read again.
    selected: HashSet<String>,
    /// The entry the keyboard is on.
    focus: Option<String>,
    /// Where a range starts.
    anchor: Option<String>,
}

impl List {
    /// The folder was read, for the first time or again. What is gone is no longer selected.
    pub fn set(&mut self, all: Vec<Entry>) {
        let at = self.focus_at();
        self.all = all;
        self.arrange();
        // The keyboard stays where it was when its entry is gone.
        if self.focus.is_none() {
            if let Some(i) = at.filter(|_| !self.shown.is_empty()) {
                self.focus = Some(self.get(i.min(self.len() - 1)).unwrap().name.clone());
                self.anchor.clone_from(&self.focus);
            }
        }
    }
    pub fn order(&mut self, sort: Sort) {
        self.sort = sort;
        self.arrange();
    }
    pub fn show_hidden(&mut self, on: bool) {
        self.hidden = on;
        self.arrange();
    }
    pub fn filter(&mut self, text: &str) {
        self.filter = text.trim().to_lowercase();
        self.arrange();
    }
    fn arrange(&mut self) {
        let words: Vec<&str> = self.filter.split_whitespace().collect();
        let mut shown: Vec<usize> = (0..self.all.len())
            .filter(|i| {
                let e = &self.all[*i];
                (self.hidden || !e.hidden)
                    && (words.is_empty() || {
                        let n = e.name.to_lowercase();
                        words.iter().all(|w| n.contains(w))
                    })
            })
            .collect();
        let (all, sort) = (&self.all, self.sort);
        shown.sort_by(|a, b| compare(&all[*a], &all[*b], sort));
        self.shown = shown;
        // Nothing may stay selected that cannot be seen: the next key could be Delete.
        let there: HashSet<&str> = self.shown.iter().map(|i| self.all[*i].name.as_str()).collect();
        self.selected.retain(|n| there.contains(n.as_str()));
        for o in [&mut self.focus, &mut self.anchor] {
            if o.as_ref().is_some_and(|n| !there.contains(n.as_str())) {
                *o = None;
            }
        }
    }
    pub fn len(&self) -> usize {
        self.shown.len()
    }
    pub fn is_empty(&self) -> bool {
        self.shown.is_empty()
    }
    /// Entries that are there but not shown.
    pub fn unseen(&self) -> usize {
        self.all.len() - self.shown.len()
    }
    pub fn get(&self, i: usize) -> Option<&Entry> {
        self.shown.get(i).map(|i| &self.all[*i])
    }
    pub fn iter(&self) -> impl Iterator<Item = &Entry> {
        self.shown.iter().map(|i| &self.all[*i])
    }
    pub fn find(&self, name: &str) -> Option<usize> {
        self.iter().position(|e| e.name == name)
    }
    pub fn is_selected(&self, i: usize) -> bool {
        self.get(i).is_some_and(|e| self.selected.contains(&e.name))
    }
    /// In the order on screen.
    pub fn selection(&self) -> Vec<&Entry> {
        self.iter().filter(|e| self.selected.contains(&e.name)).collect()
    }
    pub fn focus_at(&self) -> Option<usize> {
        self.focus.as_deref().and_then(|n| self.find(n))
    }

    fn name(&self, i: usize) -> Option<String> {
        self.get(i).map(|e| e.name.clone())
    }
    /// Only this one.
    pub fn pick(&mut self, i: usize) {
        if let Some(n) = self.name(i) {
            self.selected = HashSet::from([n.clone()]);
            self.focus = Some(n.clone());
            self.anchor = Some(n);
        }
    }
    /// By name, for something that was just made or renamed.
    pub fn pick_all(&mut self, names: &[String]) {
        self.clear();
        for n in names {
            if self.find(n).is_some() {
                self.selected.insert(n.clone());
                self.focus.get_or_insert(n.clone());
            }
        }
        self.anchor.clone_from(&self.focus);
    }
    /// With Ctrl: in or out, the others stay.
    pub fn flip(&mut self, i: usize) {
        if let Some(n) = self.name(i) {
            if !self.selected.remove(&n) {
                self.selected.insert(n.clone());
            }
            self.focus = Some(n.clone());
            self.anchor = Some(n);
        }
    }
    /// With Shift: from where the range started to here. With Ctrl as well, what was selected stays.
    pub fn reach(&mut self, i: usize, add: bool) {
        let Some(n) = self.name(i) else { return };
        let from = self.anchor.as_deref().and_then(|a| self.find(a)).unwrap_or(0);
        if !add {
            self.selected.clear();
        }
        for j in from.min(i)..=from.max(i) {
            self.selected.extend(self.name(j));
        }
        if self.anchor.is_none() {
            self.anchor = self.name(from);
        }
        self.focus = Some(n);
    }
    /// The pointer drew a box over these. `before` was selected when it began.
    pub fn frame(&mut self, inside: impl IntoIterator<Item = usize>, before: &HashSet<String>) {
        let names: Vec<_> = inside.into_iter().filter_map(|i| self.name(i)).collect();
        self.selected = before.iter().cloned().chain(names).collect();
    }
    pub fn selected(&self) -> &HashSet<String> {
        &self.selected
    }
    pub fn all(&mut self) {
        self.selected = self.iter().map(|e| e.name.clone()).collect();
    }
    pub fn invert(&mut self) {
        self.selected = self.iter().filter(|e| !self.selected.contains(&e.name)).map(|e| e.name.clone()).collect();
    }
    pub fn clear(&mut self) {
        self.selected.clear();
        self.focus = None;
        self.anchor = None;
    }
    /// An arrow key: `by` places on. Returns where the keyboard is now.
    pub fn step(&mut self, by: isize, shift: bool) -> Option<usize> {
        let last = self.len().checked_sub(1)?;
        let i = match self.focus_at() {
            Some(i) => i.saturating_add_signed(by).min(last),
            None if by < 0 => last,
            None => 0,
        };
        if shift {
            self.reach(i, false);
        } else {
            self.pick(i);
        }
        Some(i)
    }
    /// Letters typed quickly after each other. One letter again and again goes through everything that starts with it.
    pub fn type_to(&mut self, typed: &str) -> Option<usize> {
        let typed = typed.to_lowercase();
        let first = typed.chars().next()?;
        let again = typed.chars().all(|c| c == first);
        let n = self.len();
        let at = self.focus_at();
        let begins = |i: usize, w: &str| self.get(i).is_some_and(|e| e.name.to_lowercase().starts_with(w));
        // A longer word may still mean the entry it is on already.
        let start = at.map_or(0, |i| if again { i + 1 } else { i });
        let look = |w: &str| (0..n).map(|k| (start + k) % n).find(|i| begins(*i, w));
        let i = look(&typed).filter(|_| typed.chars().count() == 1 || !again || (0..n).any(|i| begins(i, &typed))).or_else(|| if again { look(&first.to_string()) } else { None })?;
        self.pick(i);
        Some(i)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(name: &str, size: u64) -> Entry {
        Entry { name: name.trim_end_matches('/').into(), folder: name.ends_with('/'), size, modified: size as i64, hidden: name.starts_with('.'), ..Default::default() }
    }
    fn list(names: &[&str]) -> List {
        let mut l = List::default();
        l.set(names.iter().enumerate().map(|(i, n)| e(n, i as u64)).collect());
        l
    }
    fn names(l: &List) -> Vec<&str> {
        l.iter().map(|e| e.name.as_str()).collect()
    }
    fn picked(l: &List) -> Vec<&str> {
        l.selection().iter().map(|e| e.name.as_str()).collect()
    }

    #[test]
    fn folders_first_both_ways() {
        let mut l = list(&["b", "z/", "a10", "a9", "y/"]);
        assert_eq!(names(&l), ["y", "z", "a9", "a10", "b"]);
        l.order(Sort { by: By::Name, down: true });
        assert_eq!(names(&l), ["z", "y", "b", "a10", "a9"]);
        l.order(Sort { by: By::Size, down: true });
        assert_eq!(names(&l), ["y", "z", "a9", "a10", "b"]);
    }
    #[test]
    fn what_is_not_seen_is_not_selected() {
        let mut l = list(&["a", ".b", "c"]);
        l.show_hidden(true);
        l.all();
        assert_eq!(picked(&l).len(), 3);
        l.show_hidden(false);
        assert_eq!(picked(&l), ["a", "c"]);
        l.filter("C");
        assert_eq!(picked(&l), ["c"]);
        l.filter("");
        assert_eq!(picked(&l), ["c"], "and does not come back by itself");
    }
    #[test]
    fn a_selection_outlives_a_new_order_and_a_new_look() {
        let mut l = list(&["a", "b", "c"]);
        l.pick(1);
        l.order(Sort { by: By::Name, down: true });
        l.set(["b", "c", "d"].map(|n| e(n, 0)).to_vec());
        assert_eq!(picked(&l), ["b"]);
        assert_eq!(l.focus_at(), l.find("b"));
    }
    #[test]
    fn after_deleting_the_keyboard_stays_near_but_nothing_is_selected() {
        let mut l = list(&["a", "b", "c"]);
        l.pick(1);
        l.set(["a", "c"].map(|n| e(n, 0)).to_vec());
        assert!(picked(&l).is_empty(), "a second Delete must not take the next one");
        assert_eq!(l.focus_at(), Some(1));
        l.set(vec![]);
        assert_eq!(l.focus_at(), None);
    }
    #[test]
    fn shift_and_ctrl() {
        let mut l = list(&["a", "b", "c", "d", "e"]);
        l.pick(1);
        l.reach(3, false);
        assert_eq!(picked(&l), ["b", "c", "d"]);
        l.reach(0, false);
        assert_eq!(picked(&l), ["a", "b"], "a range turns around where it began");
        l.flip(4);
        assert_eq!(picked(&l), ["a", "b", "e"]);
        l.flip(0);
        l.reach(2, true);
        assert_eq!(picked(&l), ["a", "b", "c", "e"]);
        l.invert();
        assert_eq!(picked(&l), ["d"]);
    }
    #[test]
    fn arrows() {
        let mut l = list(&["a", "b", "c"]);
        assert_eq!(l.step(1, false), Some(0));
        assert_eq!(l.step(10, false), Some(2));
        assert_eq!(l.step(-1, true), Some(1));
        assert_eq!(picked(&l), ["b", "c"]);
        assert_eq!(list(&[]).step(1, false), None);
    }
    #[test]
    fn typing_a_name() {
        let mut l = list(&["alpha", "beta", "bus", "bbq"]);
        let mut to = |t: &str| l.type_to(t).map(|i| names(&l)[i].to_string());
        assert_eq!(to("b").as_deref(), Some("bbq"));
        assert_eq!(to("b").as_deref(), Some("beta"));
        assert_eq!(to("bu").as_deref(), Some("bus"));
        assert_eq!(to("bb").as_deref(), Some("bbq"));
        assert_eq!(to("x"), None);
        assert_eq!(list(&[]).type_to("a"), None);
    }
    #[test]
    fn a_large_folder_is_quick() {
        let all: Vec<_> = (0..100_000).map(|i| e(&format!("Picture {}.jpg", (i * 7919) % 100_003), i)).collect();
        let t = std::time::Instant::now();
        let mut l = List::default();
        l.set(all);
        l.all();
        l.filter("99");
        assert!(l.len() > 100);
        assert!(t.elapsed().as_secs() < 10, "{:?} even in a slow test build", t.elapsed());
    }
}
