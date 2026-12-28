//! What is being cut, and what the buttons do to it. No windows, no files.
use skew_cut::{Exact, Piece, Source};
use std::collections::HashMap;
use std::sync::Arc;

/// Shorter than this a piece cannot be taken with the mouse any more, nor is it of use.
const LEAST: f64 = 0.02;
/// The most that can be taken back.
const STEPS: usize = 200;
/// How near one can look: this many seconds from edge to edge.
const NEAREST: f64 = 1.0;

/// A piece, and the source it is from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Clip {
    pub source: usize,
    pub piece: Piece,
}
/// A piece as a key: what its new pictures are kept under.
pub type Mark = (usize, u64, u64);
impl Clip {
    pub fn mark(&self) -> Mark {
        (self.source, self.piece.from.to_bits(), self.piece.to.to_bits())
    }
}
#[derive(Clone, Debug, Default, PartialEq)]
struct State {
    clips: Vec<Clip>,
    chosen: usize,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Edge {
    From,
    To,
}

#[derive(Default)]
pub struct Model {
    pub sources: Vec<Arc<Source>>,
    now: State,
    before: Vec<State>,
    after: Vec<State>,
    /// A mark is being dragged, so all of it is one step.
    held: bool,
    /// The source that is on screen, and the moment of it.
    pub source: usize,
    pub at: f64,
    /// What the strip shows, from here to there.
    pub from: f64,
    pub to: f64,
    /// All pieces in one file.
    pub joined: bool,
    /// Pieces begin and end at any picture, for which a few are packed anew. Otherwise nothing ever is.
    pub exact: bool,
    /// What was packed anew so far, or `None` for a piece that does not need it or cannot have it.
    pub fresh: HashMap<Mark, Option<Arc<Exact>>>,
}

impl Model {
    pub fn new() -> Model {
        Model { joined: true, exact: true, ..Default::default() }
    }
    pub fn clips(&self) -> &[Clip] {
        &self.now.clips
    }
    /// The piece the marks belong to.
    pub fn chosen(&self) -> Option<usize> {
        (self.now.chosen < self.now.clips.len()).then_some(self.now.chosen)
    }
    pub fn clip(&self) -> Option<Clip> {
        self.now.clips.get(self.now.chosen).copied()
    }
    pub fn current(&self) -> Option<&Arc<Source>> {
        self.sources.get(self.source)
    }
    /// How long all pieces are together, as they will be saved.
    pub fn total(&self) -> f64 {
        self.runs().iter().enumerate().filter_map(|(i, c)| self.whole(c, i == 0 || !self.joined)).map(|p| p.length()).sum()
    }

    fn change(&mut self, f: impl FnOnce(&mut State)) {
        let was = self.now.clone();
        f(&mut self.now);
        self.now.chosen = self.now.chosen.min(self.now.clips.len().saturating_sub(1));
        if self.now.clips != was.clips && !self.held {
            self.before.push(was);
            if self.before.len() > STEPS {
                self.before.remove(0);
            }
            self.after.clear();
        }
    }
    pub fn undo(&mut self) -> bool {
        let Some(s) = self.before.pop() else { return false };
        self.after.push(std::mem::replace(&mut self.now, s));
        self.settle();
        true
    }
    pub fn redo(&mut self) -> bool {
        let Some(s) = self.after.pop() else { return false };
        self.before.push(std::mem::replace(&mut self.now, s));
        self.settle();
        true
    }
    pub fn can_undo(&self) -> bool {
        !self.before.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.after.is_empty()
    }
    /// Show what the chosen piece is from.
    fn settle(&mut self) {
        if let Some(c) = self.clip() {
            self.look(c.source);
        }
    }
    fn look(&mut self, source: usize) {
        if source != self.source || self.to <= self.from {
            self.source = source;
            self.at = 0.0;
            (self.from, self.to) = (0.0, self.length());
        }
    }
    /// Of the source on screen.
    pub fn length(&self) -> f64 {
        self.current().map_or(0.0, |s| s.length)
    }

    /// A new video, all of it as one piece at the end.
    pub fn add(&mut self, s: Arc<Source>) {
        let piece = Piece { from: 0.0, to: s.length };
        // The same file again is the same source.
        let source = self.sources.iter().position(|o| o.path == s.path && o.bytes == s.bytes).unwrap_or(self.sources.len());
        if source == self.sources.len() {
            self.sources.push(s);
        }
        self.change(|n| {
            n.clips.push(Clip { source, piece });
            n.chosen = n.clips.len() - 1;
        });
        self.look(source);
    }
    pub fn choose(&mut self, i: usize) {
        if let Some(c) = self.now.clips.get(i).copied() {
            self.now.chosen = i;
            self.look(c.source);
            self.go(c.piece.from);
        }
    }
    /// The piece at the moment on screen is the chosen one now, if there is one.
    pub fn touch(&mut self) {
        let here = |c: &Clip| c.source == self.source && self.at >= c.piece.from && self.at < c.piece.to;
        if !self.clip().is_some_and(|c| here(&c)) {
            if let Some(i) = self.now.clips.iter().position(here) {
                self.now.chosen = i;
            }
        }
    }
    /// The next piece in the list, or the one before.
    pub fn step(&mut self, by: isize) {
        if let Some(i) = self.chosen().and_then(|c| c.checked_add_signed(by)) {
            self.choose(i);
        }
    }
    /// To the picture that is on screen at this time.
    pub fn go(&mut self, t: f64) {
        let Some(s) = self.current().cloned() else { return };
        self.at = if t >= s.length { s.length } else { s.time(s.picture(t.max(0.0))) };
        self.follow();
    }
    /// Move the strip along if the moment is outside of it.
    pub fn follow(&mut self) -> bool {
        let (wide, was) = (self.to - self.from, self.from);
        if self.at < self.from || self.at > self.to {
            self.from = (self.at - wide * 0.1).clamp(0.0, (self.length() - wide).max(0.0));
            self.to = self.from + wide;
        }
        self.from != was
    }
    /// One picture on or back.
    pub fn frame(&mut self, by: isize) {
        let Some(s) = self.current().cloned() else { return };
        let i = s.picture(self.at.min(s.length - 1e-6)) as isize;
        // From the very end the last picture is the first one back.
        let i = if self.at >= s.length && by < 0 { i + 1 } else { i };
        self.at = s.time((i + by).max(0) as usize);
        self.follow();
    }
    /// To the next place where a piece can begin, or the last one.
    pub fn key(&mut self, on: bool) {
        let Some(s) = self.current().cloned() else { return };
        self.at = if on { s.key_after(self.at).unwrap_or(s.length) } else { s.key_before(self.at).unwrap_or(0.0) };
        self.follow();
    }

    /// The piece begins or ends at the moment on screen. If that lies outside of it, the other end gives way.
    pub fn mark(&mut self, e: Edge) {
        let (at, all) = (self.at, self.length());
        self.set(e, at, |p| match e {
            Edge::From => p.to = all,
            Edge::To => p.from = 0.0,
        });
    }
    fn set(&mut self, e: Edge, t: f64, give_way: impl Fn(&mut Piece)) {
        let (all, source) = (self.length(), self.source);
        self.change(|n| {
            let Some(c) = n.clips.get_mut(n.chosen).filter(|c| c.source == source) else { return };
            let mut p = c.piece;
            match e {
                Edge::From => p.from = t.clamp(0.0, all),
                Edge::To => p.to = t.clamp(0.0, all),
            }
            if p.length() < LEAST {
                give_way(&mut p);
            }
            if p.length() >= LEAST {
                c.piece = p;
            }
        });
    }
    /// Take a mark with the mouse, move it, let it go.
    pub fn drag(&mut self, i: usize, e: Edge, t: f64) {
        if !self.held {
            // One step for all of it, which is what there was before.
            self.before.push(self.now.clone());
            self.after.clear();
            self.held = true;
        }
        if i < self.now.clips.len() {
            self.now.chosen = i;
        }
        self.go(t);
        let at = self.at;
        self.set(e, at, |_| {});
    }
    pub fn let_go(&mut self) {
        self.held = false;
        if self.before.last().is_some_and(|b| b.clips == self.now.clips) {
            self.before.pop();
        }
    }
    /// Two pieces out of the one that is on screen.
    pub fn split(&mut self) -> bool {
        let (at, source) = (self.at, self.source);
        let inside = |c: &Clip| c.source == source && at - c.piece.from >= LEAST && c.piece.to - at >= LEAST;
        let Some(i) = self.chosen().filter(|i| inside(&self.now.clips[*i])).or_else(|| self.now.clips.iter().position(inside)) else { return false };
        self.change(|n| {
            let mut second = n.clips[i];
            n.clips[i].piece.to = at;
            second.piece.from = at;
            n.clips.insert(i + 1, second);
            n.chosen = i + 1;
        });
        true
    }
    pub fn remove(&mut self) {
        self.change(|n| {
            if n.chosen < n.clips.len() {
                n.clips.remove(n.chosen);
            }
        });
        self.settle();
    }
    /// Another place in the order.
    pub fn shift(&mut self, by: isize) {
        self.change(|n| {
            if let Some(to) = n.chosen.checked_add_signed(by).filter(|to| *to < n.clips.len()) {
                n.clips.swap(n.chosen, to);
                n.chosen = to;
            }
        });
    }
    /// Put this one before that one.
    pub fn place(&mut self, i: usize, to: usize) {
        self.change(|n| {
            if i < n.clips.len() && to <= n.clips.len() {
                let c = n.clips.remove(i);
                let to = if to > i { to - 1 } else { to };
                n.clips.insert(to, c);
                n.chosen = to;
            }
        });
    }

    /// Look nearer (above 1) or from further away, with this moment staying where it is.
    pub fn zoom(&mut self, by: f64, around: f64) {
        let all = self.length();
        let wide = ((self.to - self.from) / by).clamp(NEAREST.min(all), all);
        let share = ((around - self.from) / (self.to - self.from).max(1e-9)).clamp(0.0, 1.0);
        self.from = (around - share * wide).clamp(0.0, all - wide);
        self.to = self.from + wide;
    }
    /// Along the strip, by a share of what is shown.
    pub fn pan(&mut self, by: f64) {
        let wide = self.to - self.from;
        self.from = (self.from + by * wide).clamp(0.0, (self.length() - wide).max(0.0));
        self.to = self.from + wide;
    }

    /// While it plays: when the piece on screen ends, and which one comes then. Outside of all pieces there is nothing
    /// to stop at.
    pub fn next(&self) -> Option<(f64, Option<usize>)> {
        let inside = |c: &Clip| c.source == self.source && self.at >= c.piece.from - 0.001 && self.at < c.piece.to - 0.001;
        let i = self.chosen().filter(|i| inside(&self.now.clips[*i])).or_else(|| self.now.clips.iter().position(inside))?;
        Some((self.now.clips[i].piece.to, (i + 1 < self.now.clips.len()).then_some(i + 1)))
    }

    /// Whether anything here can begin at any picture.
    pub fn exactly(&self) -> bool {
        self.sources.iter().any(|s| s.exactly())
    }
    /// Pieces that need new pictures which are not there yet.
    pub fn missing(&self) -> Vec<Clip> {
        let mut v = self.runs();
        v.retain(|c| self.exact && !self.fresh.contains_key(&c.mark()) && between(&self.sources[c.source], &c.piece) && self.sources[c.source].exactly());
        v
    }
    /// Forget the new pictures of pieces that are gone.
    pub fn tidy(&mut self) {
        let runs: Vec<Mark> = self.runs().iter().map(|c| c.mark()).collect();
        self.fresh.retain(|m, _| runs.contains(m));
    }
    /// What becomes of a run. New pictures that are still being packed are as good as there.
    fn whole(&self, c: &Clip, opens: bool) -> Option<Piece> {
        let s = &self.sources[c.source];
        if self.exact && between(s, &c.piece) && s.exactly() {
            match self.fresh.get(&c.mark()) {
                Some(Some(e)) => return Some(e.piece),
                None => return Some(c.piece),
                Some(None) => {}
            }
        }
        s.snap(c.piece, opens)
    }
    /// Where a piece really begins and ends once it is saved.
    pub fn real(&self, i: usize) -> Option<Piece> {
        let c = self.now.clips.get(i)?;
        let opens = !self.joined || i == 0;
        if self.joined && i > 0 && seamless(&self.now.clips[i - 1], c) {
            // It goes on from the last one, so nothing is needed in front of it.
            return self.sources[c.source].snap(c.piece, opens).map(|p| Piece { from: c.piece.from, ..p });
        }
        // It begins as the run does that it is the first one of.
        let all = self.runs().into_iter().find(|r| r.source == c.source && r.piece.from == c.piece.from && r.piece.to >= c.piece.to).unwrap_or(*c);
        let from = self.whole(&all, opens)?.from;
        self.sources[c.source].snap(c.piece, opens).map(|p| Piece { from, to: if all == *c { self.whole(c, opens).map_or(p.to, |w| w.to) } else { p.to } })
    }
    /// What to save as one: pieces that follow each other in the source as well are one piece, without a seam.
    pub fn runs(&self) -> Vec<Clip> {
        if !self.joined {
            return self.now.clips.clone();
        }
        let mut v: Vec<Clip> = vec![];
        for c in &self.now.clips {
            match v.last_mut() {
                Some(l) if seamless(l, c) => l.piece.to = c.piece.to,
                _ => v.push(*c),
            }
        }
        v
    }
    /// All pieces can be in one file.
    pub fn joins(&self) -> bool {
        self.now.clips.iter().all(|c| self.sources[self.now.clips[0].source].fits(&self.sources[c.source]))
    }
}
/// It begins between two key pictures, or ends before the end.
fn between(s: &Source, p: &Piece) -> bool {
    s.keys().iter().all(|k| (k - p.from).abs() > 0.001) || p.to < s.length - 0.001
}
fn seamless(a: &Clip, b: &Clip) -> bool {
    a.source == b.source && (a.piece.to - b.piece.from).abs() < 0.001
}

/// `1:02:03.45`, or without the hours.
pub fn clock(t: f64) -> String {
    let c = (t.max(0.0) * 100.0).round() as u64;
    let (h, m, s, c) = (c / 360_000, c / 6000 % 60, c / 100 % 60, c % 100);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}.{c:02}")
    } else {
        format!("{m}:{s:02}.{c:02}")
    }
}
/// Where the ruler has its numbers: every so many seconds, with room between them.
pub fn ruler(seconds: f64, most: usize) -> f64 {
    const STEPS: [f64; 16] = [0.1, 0.2, 0.5, 1.0, 2.0, 5.0, 10.0, 15.0, 30.0, 60.0, 120.0, 300.0, 600.0, 900.0, 1800.0, 3600.0];
    STEPS.into_iter().find(|s| seconds / s <= most.max(1) as f64).unwrap_or(7200.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    /// Three seconds, with key pictures at 0, 0.75, 1.5 and 2.25.
    fn model() -> Model {
        let mut m = Model::new();
        m.exact = false;
        m.add(Arc::new(Source::open(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../cut/tests/small.mp4")).unwrap()));
        m
    }
    fn times(m: &Model) -> Vec<(f64, f64)> {
        m.clips().iter().map(|c| (c.piece.from, c.piece.to)).collect()
    }

    #[test]
    fn a_part_in_the_middle_is_taken_out() {
        let mut m = model();
        assert_eq!((times(&m), m.chosen(), m.to), (vec![(0.0, 3.0)], Some(0), 3.0));
        m.go(1.01);
        assert_eq!(m.at, 1.0);
        assert!(m.split());
        m.go(2.25);
        assert!(m.split());
        m.choose(1);
        m.remove();
        assert_eq!(times(&m), [(0.0, 1.0), (2.25, 3.0)]);
        assert_eq!(m.runs().len(), 2);
        // Where nothing is, there is nothing to split.
        m.go(1.5);
        assert!(!m.split());
        while m.undo() {}
        // Not even the video.
        assert_eq!((times(&m), m.can_undo()), (vec![], false));
        while m.redo() {}
        assert_eq!(times(&m), [(0.0, 1.0), (2.25, 3.0)]);
    }
    #[test]
    fn a_split_without_a_change_leaves_no_seam() {
        let mut m = model();
        m.go(1.0);
        m.split();
        assert_eq!(m.runs(), [Clip { source: 0, piece: Piece { from: 0.0, to: 3.0 } }]);
        assert_eq!((m.total(), m.real(1).unwrap().from), (3.0, 1.0));
        // In files of their own, the second one needs a key picture.
        m.joined = false;
        assert_eq!((m.runs().len(), m.real(1).unwrap().from), (2, 0.75));
        // And so it does in another order.
        m.joined = true;
        m.shift(-1);
        assert_eq!((times(&m), m.runs().len(), m.chosen()), (vec![(1.0, 3.0), (0.0, 1.0)], 2, Some(0)));
        m.place(0, 2);
        assert_eq!((times(&m), m.chosen()), (vec![(0.0, 1.0), (1.0, 3.0)], Some(1)));
    }
    #[test]
    fn a_piece_that_can_be_exact_is_shown_so() {
        let mut m = model();
        m.exact = true;
        assert!(m.exactly() && m.missing().is_empty());
        m.go(1.0);
        m.split();
        // Together they are the whole video still.
        assert!(m.missing().is_empty());
        m.choose(0);
        m.remove();
        let c = m.missing()[0];
        assert_eq!((c.piece.from, m.real(0).unwrap().from, m.total()), (1.0, 1.0, 2.0));
        // Windows could not do it.
        m.fresh.insert(c.mark(), None);
        assert_eq!((m.missing(), m.real(0).unwrap().from, m.total()), (vec![], 0.75, 2.25));
        m.fresh.clear();
        m.exact = false;
        assert_eq!((m.missing(), m.real(0).unwrap().from), (vec![], 0.75));
        m.tidy();
    }
    #[test]
    fn marks_never_cross() {
        let mut m = model();
        m.go(2.0);
        m.mark(Edge::To);
        m.go(1.0);
        m.mark(Edge::From);
        assert_eq!(times(&m), [(1.0, 2.0)]);
        // Behind the end: everything from there on.
        m.go(2.5);
        m.mark(Edge::From);
        assert_eq!(times(&m), [(2.5, 3.0)]);
        m.go(1.0);
        m.mark(Edge::To);
        assert_eq!(times(&m), [(0.0, 1.0)]);
        m.go(0.0);
        m.mark(Edge::To);
        assert_eq!(times(&m), [(0.0, 1.0)]);
        // Dragging stops there, and is one step however long it takes.
        for t in [0.2, 0.5, 0.9, 1.4, 2.0] {
            m.drag(0, Edge::From, t);
        }
        m.let_go();
        assert_eq!(times(&m), [(0.9, 1.0)]);
        m.undo();
        assert_eq!(times(&m), [(0.0, 1.0)]);
        m.drag(0, Edge::From, 0.0);
        m.let_go();
        m.undo();
        assert_eq!(times(&m), [(2.5, 3.0)]);
    }
    #[test]
    fn going_through_the_pictures() {
        let mut m = model();
        m.frame(1);
        assert_eq!(m.at, 0.05);
        m.frame(-3);
        assert_eq!(m.at, 0.0);
        m.go(99.0);
        assert_eq!(m.at, 3.0);
        m.frame(1);
        assert_eq!(m.at, 3.0);
        m.frame(-1);
        assert_eq!(m.at, 2.95);
        m.key(false);
        assert_eq!(m.at, 2.25);
        m.key(true);
        assert_eq!(m.at, 3.0);
        m.key(false);
        m.key(false);
        assert_eq!(m.at, 1.5);
    }
    #[test]
    fn playing_goes_from_piece_to_piece() {
        let mut m = model();
        m.go(1.0);
        m.split();
        m.go(2.0);
        m.split();
        m.choose(1);
        m.remove();
        m.go(0.5);
        assert_eq!(m.next(), Some((1.0, Some(1))));
        m.go(1.5);
        assert_eq!(m.next(), None);
        m.go(2.5);
        assert_eq!(m.next(), Some((3.0, None)));
    }
    #[test]
    fn looking_nearer_keeps_the_place() {
        let mut m = model();
        m.zoom(2.0, 1.0);
        assert!((m.from - 0.5).abs() < 1e-9 && (m.to - 2.0).abs() < 1e-9);
        m.zoom(100.0, 1.0);
        assert!((m.to - m.from - 1.0).abs() < 1e-9);
        m.pan(-9.0);
        assert_eq!(m.from, 0.0);
        m.go(2.9);
        assert!(m.from > 1.9 && m.to <= 3.0 + 1e-9);
        m.zoom(0.0001, 1.0);
        assert_eq!((m.from, m.to), (0.0, 3.0));
    }
    #[test]
    fn times_are_easy_to_read() {
        assert_eq!((clock(0.0), clock(61.239), clock(3723.5)), ("0:00.00".into(), "1:01.24".into(), "1:02:03.50".into()));
        assert_eq!((ruler(3.0, 10), ruler(600.0, 10), ruler(1e6, 10)), (0.5, 60.0, 7200.0));
    }
}
