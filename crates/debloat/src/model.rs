//! What the window knows, and what a click means. Nothing here asks Windows for anything.
use skew_core::debloat::*;
use std::collections::{BTreeSet, HashMap};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Changes,
    /// What is about to be changed, down to each value.
    Review,
    Apps,
    Undo,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    Go(Page),
    Look(&'static str),
    /// Show only these changes, or all of them.
    Only(Option<Group>),
    /// Plan to switch something, or don't.
    Flip(&'static str),
    Suggest,
    Clear,
    Apply,
    /// Mark an app, by the full name of its package.
    Mark(String),
    Remove,
    Cancel,
    Back(String),
    BackAll,
    /// Find a removed app in the store.
    Get(String),
}
/// What is done with one of the changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Job {
    On,
    Off,
    Undo,
}
impl Job {
    pub const ALL: [Job; 3] = [Job::On, Job::Off, Job::Undo];
    pub fn word(self) -> &'static str {
        match self {
            Job::On => "on",
            Job::Off => "off",
            Job::Undo => "undo",
        }
    }
}
/// What is left to do once the window has taken note of a click.
#[derive(Clone, Debug, PartialEq)]
pub enum Do {
    Nothing,
    Jobs(Vec<(&'static str, Job)>),
    /// Full names of packages, and what people call them.
    Remove(Vec<(String, String)>),
    Get(String),
}
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Package {
    pub full: String,
    pub name: String,
    /// The name under which its icon can be found.
    pub id: String,
    /// Few people miss it.
    pub rarely: bool,
}
/// An app Skew has removed.
#[derive(Clone, Debug, PartialEq)]
pub struct Removed {
    pub family: String,
    pub name: String,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Said {
    Done(When),
    Undone(When),
    /// Somebody changed values after Skew; those were not touched.
    Left,
    /// Windows asked for an administrator, and the answer was no.
    Declined,
    Failed,
    Removed,
    NotRemoved,
}

/// One line of the list on a page.
#[derive(Clone, Debug, PartialEq)]
pub enum Line {
    Head(&'static str),
    Tweak(&'static Tweak),
    /// One of the values of a change, by its place there.
    Value(&'static Tweak, usize),
    App(usize),
    Removed(usize),
}

#[derive(Default)]
pub struct Model {
    page: Option<Page>,
    /// The kind of changes that is shown.
    pub only: Option<Group>,
    pub states: HashMap<&'static str, State>,
    pub planned: BTreeSet<&'static str>,
    pub looked: Option<&'static str>,
    pub apps: Vec<Package>,
    pub apps_known: bool,
    pub marked: BTreeSet<String>,
    /// Asked for once; the second click removes.
    pub armed: bool,
    pub removed: Vec<Removed>,
    pub busy: bool,
    pub said: Option<Said>,
}
impl Model {
    pub fn page(&self) -> Page {
        self.page.unwrap_or(Page::Changes)
    }
    /// The changes that make sense on this computer.
    pub fn offered(&self) -> impl Iterator<Item = &'static Tweak> + '_ {
        TWEAKS.iter().filter(|t| self.states.contains_key(t.id))
    }
    pub fn state(&self, id: &str) -> &State {
        const NONE: &State = &State { on: false, ours: None, partly: false, now: vec![] };
        self.states.get(id).unwrap_or(NONE)
    }
    pub fn job(&self, id: &str) -> Job {
        let s = self.state(id);
        match (&s.ours, s.on) {
            (Some(_), _) => Job::Undo,
            (None, true) => Job::Off,
            (None, false) => Job::On,
        }
    }
    /// Whether it will be on, once what is planned has been done.
    pub fn will_be_on(&self, t: &Tweak) -> bool {
        let s = self.state(t.id);
        if !self.planned.contains(t.id) {
            return s.on;
        }
        match self.job(t.id) {
            Job::On => true,
            Job::Off => false,
            Job::Undo => (0..t.values.len()).all(|i| self.after(t, i) == t.values[i].on.raw()),
        }
    }
    /// What a value will be, once what is planned has been done.
    pub fn after(&self, t: &Tweak, i: usize) -> Option<Raw> {
        let v = &t.values[i];
        let s = self.state(t.id);
        let now = s.now.get(i).cloned().flatten();
        match self.job(t.id) {
            Job::On => v.on.raw(),
            Job::Off => v.usual.raw(),
            Job::Undo => match s.ours.iter().flat_map(|n| &n.list).find(|s| s.path == v.path && s.name == v.name) {
                Some(s) if s.now == now => s.was.clone(),
                _ => now,
            },
        }
    }
    pub fn plan(&self) -> Vec<&'static Tweak> {
        self.offered().filter(|t| self.planned.contains(t.id)).collect()
    }
    pub fn ours(&self) -> Vec<&'static Tweak> {
        self.offered().filter(|t| self.state(t.id).ours.is_some()).collect()
    }
    pub fn lines(&self) -> Vec<Line> {
        let mut out = vec![];
        match self.page() {
            Page::Changes => {
                for g in Group::ALL.into_iter().filter(|g| self.only.is_none_or(|o| o == *g)) {
                    let v: Vec<Line> = self.offered().filter(|t| t.group == g).map(Line::Tweak).collect();
                    if !v.is_empty() {
                        if self.only.is_none() {
                            out.push(Line::Head(g.name()));
                        }
                        out.extend(v);
                    }
                }
            }
            Page::Review => {
                for t in self.plan() {
                    out.push(Line::Tweak(t));
                    out.extend((0..t.values.len()).filter(|i| self.state(t.id).now.get(*i) != Some(&self.after(t, *i))).map(|i| Line::Value(t, i)));
                }
            }
            Page::Apps => {
                for (head, rarely) in [("Rarely missed", true), ("Some people use these", false)] {
                    let v: Vec<Line> = (0..self.apps.len()).filter(|i| self.apps[*i].rarely == rarely).map(Line::App).collect();
                    if !v.is_empty() {
                        out.push(Line::Head(head));
                        out.extend(v);
                    }
                }
            }
            Page::Undo => {
                out.extend(self.ours().into_iter().map(Line::Tweak));
                if !self.removed.is_empty() {
                    out.push(Line::Head("Removed apps"));
                    out.extend((0..self.removed.len()).map(Line::Removed));
                }
            }
        }
        out
    }

    pub fn act(&mut self, a: Act) -> Do {
        // Looking around is always possible, changing something else in the meantime is not.
        if self.busy && !matches!(a, Act::Go(_) | Act::Look(_) | Act::Only(_)) {
            return Do::Nothing;
        }
        if !matches!(a, Act::Look(_) | Act::Only(_)) {
            self.said = None;
        }
        if a != Act::Remove {
            self.armed = false;
        }
        match a {
            Act::Go(Page::Review) if self.planned.is_empty() => {}
            Act::Go(p) => self.page = Some(p),
            Act::Look(id) => self.looked = Some(id),
            Act::Only(g) => {
                (self.page, self.only) = (Some(Page::Changes), g);
                // What is told at the side is about something in the list.
                let first = self.offered().find(|t| g.is_none_or(|g| t.group == g)).map(|t| t.id);
                if self.looked.and_then(find).is_none_or(|t| g.is_some_and(|g| t.group != g)) {
                    self.looked = first;
                }
            }
            Act::Flip(id) => {
                self.looked = Some(id);
                if !self.planned.remove(id) {
                    self.planned.insert(id);
                }
            }
            Act::Suggest => {
                let v: Vec<_> = self.suggested().collect();
                self.planned.extend(v);
            }
            Act::Clear => self.planned.clear(),
            Act::Apply => {
                // Only from the page that shows what will happen.
                if self.page() == Page::Review && !self.planned.is_empty() {
                    self.busy = true;
                    return Do::Jobs(self.plan().iter().map(|t| (t.id, self.job(t.id))).collect());
                }
            }
            Act::Mark(full) => {
                if !self.marked.remove(&full) {
                    self.marked.insert(full);
                }
            }
            Act::Remove => {
                // The first click only asks.
                if self.page() == Page::Apps && !self.marked.is_empty() && std::mem::replace(&mut self.armed, true) {
                    self.armed = false;
                    self.busy = true;
                    return Do::Remove(self.apps.iter().filter(|a| self.marked.contains(&a.full)).map(|a| (a.full.clone(), a.name.clone())).collect());
                }
            }
            Act::Cancel => {}
            Act::Back(id) => {
                if let Some(t) = find(&id) {
                    self.busy = true;
                    return Do::Jobs(vec![(t.id, Job::Undo)]);
                }
            }
            Act::BackAll => {
                let v: Vec<_> = self.ours().iter().map(|t| (t.id, Job::Undo)).collect();
                if !v.is_empty() {
                    self.busy = true;
                    return Do::Jobs(v);
                }
            }
            Act::Get(family) => return Do::Get(family),
        }
        Do::Nothing
    }
    /// What is suggested and not there yet.
    pub fn suggested(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.offered().filter(|t| t.good && !self.state(t.id).on && !self.planned.contains(t.id)).map(|t| t.id)
    }

    pub fn known(&mut self, states: HashMap<&'static str, State>) {
        self.states = states;
        self.looked = self.looked.or_else(|| self.offered().next().map(|t| t.id));
    }
    /// The jobs are finished, and this is what the registry says now.
    pub fn finished(&mut self, jobs: &[(&'static str, Job)], states: HashMap<&'static str, State>, declined: bool, left: bool) {
        self.busy = false;
        self.known(states);
        let there = |id: &str, j: Job| match j {
            Job::On => self.state(id).on,
            Job::Off => !self.state(id).on,
            Job::Undo => self.state(id).ours.is_none(),
        };
        let open: Vec<&'static str> = jobs.iter().filter(|(id, j)| !there(id, *j)).map(|j| j.0).collect();
        let when = jobs.iter().filter_map(|j| find(j.0)).map(|t| t.when).max_by_key(|w| *w as u8).unwrap_or(When::Now);
        self.said = Some(match (open.is_empty(), declined, left) {
            (false, true, _) => Said::Declined,
            (false, ..) => Said::Failed,
            (_, _, true) => Said::Left,
            _ if jobs.iter().all(|j| j.1 == Job::Undo) => Said::Undone(when),
            _ => Said::Done(when),
        });
        // What did not work stays planned, to try it again.
        let from_plan = self.page() == Page::Review;
        self.planned.retain(|id| if from_plan { open.contains(id) } else { !jobs.iter().any(|j| j.0 == *id) });
        if from_plan && self.planned.is_empty() {
            self.page = Some(Page::Changes);
        }
    }
    pub fn found(&mut self, mut apps: Vec<Package>) {
        apps.sort_by_key(|a| a.name.to_lowercase());
        self.marked.retain(|m| apps.iter().any(|a| a.full == *m));
        self.apps = apps;
        self.apps_known = true;
    }
}

/// What is handed to the copy with the rights of an administrator: `on:a,b undo:c`.
pub fn pack(jobs: &[(&'static str, Job)]) -> String {
    let of = |j: Job| jobs.iter().filter(|x| x.1 == j).map(|x| x.0).collect::<Vec<_>>().join(",");
    Job::ALL.iter().map(|j| (j.word(), of(*j))).filter(|x| !x.1.is_empty()).map(|(w, v)| format!("{w}:{v}")).collect::<Vec<_>>().join(" ")
}
/// Names that are not on the list are no jobs.
pub fn unpack(args: &[String]) -> Vec<(&'static str, Job)> {
    let mut out = vec![];
    for a in args {
        let Some((w, ids)) = a.split_once(':') else { continue };
        let Some(j) = Job::ALL.into_iter().find(|j| j.word() == w) else { continue };
        out.extend(ids.split(',').filter_map(find).map(|t| (t.id, j)));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(t: &Tweak, on: bool, ours: bool) -> State {
        let raw = |on: bool| t.values.iter().map(|v| if on { v.on } else { v.usual }.raw()).collect::<Vec<_>>();
        let (now, was) = (raw(on), raw(!on));
        let list = t.values.iter().enumerate().map(|(i, v)| Saved { path: v.path.into(), name: v.name.into(), was: was[i].clone(), now: now[i].clone(), made: vec![] }).collect();
        State { on, ours: ours.then(|| Note { id: t.id.into(), on, at: 0, list }), partly: false, now }
    }
    fn all(on: bool, ours: bool) -> HashMap<&'static str, State> {
        TWEAKS.iter().map(|t| (t.id, state(t, on, ours))).collect()
    }
    fn fresh() -> Model {
        let mut m = Model::default();
        m.known(all(false, false));
        m
    }

    #[test]
    fn nothing_happens_before_it_was_shown() {
        let mut m = fresh();
        assert_eq!(m.act(Act::Suggest), Do::Nothing);
        assert!(!m.planned.is_empty());
        // Not from the first page.
        assert_eq!(m.act(Act::Apply), Do::Nothing);
        m.act(Act::Go(Page::Review));
        let n = m.planned.len();
        assert_eq!(m.lines().iter().filter(|l| matches!(l, Line::Tweak(_))).count(), n);
        let Do::Jobs(j) = m.act(Act::Apply) else { panic!() };
        assert!(j.len() == n && j.iter().all(|j| j.1 == Job::On));
        // Once is enough.
        assert_eq!(m.act(Act::Apply), Do::Nothing);
    }
    #[test]
    fn suggestions_never_lose_anything() {
        let mut m = fresh();
        m.act(Act::Suggest);
        assert!(m.plan().iter().all(|t| t.good && !t.loses));
        // What is there already is not done again.
        m.act(Act::Clear);
        m.known(all(true, false));
        m.act(Act::Suggest);
        assert!(m.planned.is_empty());
    }
    #[test]
    fn a_switch_goes_back_to_what_was_there() {
        let mut m = fresh();
        assert_eq!(m.job("tips"), Job::On);
        m.known(all(true, true));
        assert_eq!(m.job("tips"), Job::Undo);
        let t = find("tips").unwrap();
        m.act(Act::Flip("tips"));
        assert!(!m.will_be_on(t));
        assert_eq!(m.after(t, 0), t.values[0].usual.raw());
        m.known(all(true, false));
        assert_eq!(m.job("tips"), Job::Off);
        m.act(Act::Flip("tips"));
        assert!(m.will_be_on(t) && m.planned.is_empty());
    }
    #[test]
    fn what_was_refused_can_be_tried_again() {
        let mut m = fresh();
        m.act(Act::Flip("tips"));
        m.act(Act::Flip("diagnostics"));
        m.act(Act::Go(Page::Review));
        let Do::Jobs(j) = m.act(Act::Apply) else { panic!() };
        let mut s = all(false, false);
        s.insert("tips", state(find("tips").unwrap(), true, true));
        m.finished(&j, s, true, false);
        assert_eq!((m.said, m.page(), m.busy), (Some(Said::Declined), Page::Review, false));
        assert_eq!(m.planned.iter().copied().collect::<Vec<_>>(), ["diagnostics"]);
        let Do::Jobs(j) = m.act(Act::Apply) else { panic!() };
        m.finished(&j, all(true, true), false, false);
        assert_eq!((m.said, m.page()), (Some(Said::Done(When::Restart)), Page::Changes));
    }
    #[test]
    fn apps_need_a_second_click_that_directly_follows() {
        let mut m = fresh();
        m.act(Act::Go(Page::Apps));
        m.found(vec![Package { full: "a".into(), name: "A".into(), ..Default::default() }, Package { full: "b".into(), ..Default::default() }]);
        assert_eq!(m.act(Act::Remove), Do::Nothing);
        assert!(!m.armed, "nothing is marked");
        m.act(Act::Mark("a".into()));
        assert_eq!(m.act(Act::Remove), Do::Nothing);
        assert!(m.armed);
        // Another app was marked: ask again.
        m.act(Act::Mark("b".into()));
        assert!(!m.armed);
        m.act(Act::Mark("b".into()));
        m.act(Act::Remove);
        assert_eq!(m.act(Act::Remove), Do::Remove(vec![("a".into(), "A".into())]));
    }
    #[test]
    fn one_kind_of_changes_stands_without_a_headline() {
        let mut m = fresh();
        m.act(Act::Go(Page::Undo));
        m.act(Act::Only(Some(Group::Privacy)));
        assert_eq!(m.page(), Page::Changes);
        assert!(m.lines().iter().all(|l| matches!(l, Line::Tweak(t) if t.group == Group::Privacy)) && !m.lines().is_empty());
        assert!(m.looked.and_then(find).is_some_and(|t| t.group == Group::Privacy), "the side tells about one of them");
        m.act(Act::Only(None));
        assert!(matches!(m.lines()[0], Line::Head(_)));
    }
    #[test]
    fn undoing_all_takes_back_only_what_skew_did() {
        let mut m = fresh();
        assert_eq!(m.act(Act::BackAll), Do::Nothing);
        let mut s = all(true, false);
        s.insert("tips", state(find("tips").unwrap(), true, true));
        m.known(s);
        assert_eq!(m.act(Act::BackAll), Do::Jobs(vec![("tips", Job::Undo)]));
    }
    #[test]
    fn jobs_survive_the_way_to_the_other_copy() {
        let j = vec![("tips", Job::On), ("recall", Job::On), ("mouse", Job::Undo)];
        let args: Vec<String> = pack(&j).split(' ').map(String::from).collect();
        assert_eq!(args, ["on:tips,recall", "undo:mouse"]);
        assert_eq!(unpack(&args), j);
        assert!(unpack(&["on:format-disk,".into(), "eat:tips".into(), "tips".into()]).is_empty());
    }
}
