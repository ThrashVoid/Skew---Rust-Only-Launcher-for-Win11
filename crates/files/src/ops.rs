//! What happens to people's files. The rules, each with a test in `tests/safety.rs`:
//!
//! 1. Nothing is ever overwritten. What somebody wants replaced goes to the Recycle Bin first.
//! 2. A copy gets its name only once all of it is there. Until then it is called `~skew….part`.
//! 3. A file that moves to another disk is removed here only after its copy is complete.
//! 4. Links are never followed by anything that moves or deletes.
//! 5. Deleting for good is only done when asked for in those words. Where there is no Recycle Bin, that is a question.
//! 6. All that was done is written down in the order it happened, so that it can be undone.
use crate::names;
use std::collections::HashSet;
use std::ffi::{OsStr, OsString};
use std::io::{Error, ErrorKind, Result};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    File,
    Folder,
    /// A link to a file, or to a folder: a symbolic link or a junction.
    Link {
        folder: bool,
    },
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Facts {
    pub kind: Kind,
    pub size: u64,
    /// Only compared with itself.
    pub modified: u64,
}

/// What is asked of the disk. None of it replaces anything that is there.
pub trait Disk {
    /// `None` if there is nothing. Links are described, not followed.
    fn facts(&self, p: &Path) -> Result<Option<Facts>>;
    fn list(&self, p: &Path) -> Result<Vec<OsString>>;
    /// The path without links and other spellings, or as it is if that cannot be told.
    fn real(&self, p: &Path) -> PathBuf;
    fn same_volume(&self, a: &Path, b: &Path) -> bool;
    /// Room left, if known.
    fn room(&self, p: &Path) -> Option<u64>;
    fn make_folder(&self, new: &Path, like: Option<&Path>) -> Result<()>;
    fn rename(&self, from: &Path, to: &Path) -> Result<()>;
    /// `step` hears how much of the file is done; `false` stops with `Interrupted`. Nothing is left then.
    fn copy(&self, from: &Path, to: &Path, step: &mut dyn FnMut(u64) -> bool) -> Result<()>;
    /// Remove a file, an empty folder, or a link itself.
    fn remove(&self, p: &Path) -> Result<()>;
    /// Into the Recycle Bin, or `no_bin()` with nothing changed. Says where each one is now, if that is known.
    fn recycle(&self, p: &[PathBuf]) -> Vec<Result<Option<PathBuf>>>;
    fn restore(&self, bin: &Path, to: &Path) -> Result<()>;
}

/// The error of a disk without a Recycle Bin.
pub fn no_bin() -> Error {
    Error::new(ErrorKind::Unsupported, "no Recycle Bin")
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    /// Something with this name is there.
    Taken,
    Gone,
    NotAllowed,
    InUse,
    Full,
    NoBin,
    IntoItself,
    /// Links are not copied to other disks.
    Link,
    /// It changed while it was being copied.
    Changed,
    NotEmpty,
    BadName(names::Bad),
    Other(String),
}
impl From<Error> for Problem {
    fn from(e: Error) -> Self {
        #[cfg(windows)]
        match e.raw_os_error() {
            Some(32 | 33) => return Problem::InUse,
            Some(112 | 39) => return Problem::Full,
            _ => {}
        }
        match e.kind() {
            ErrorKind::AlreadyExists => Problem::Taken,
            ErrorKind::NotFound => Problem::Gone,
            ErrorKind::PermissionDenied => Problem::NotAllowed,
            ErrorKind::StorageFull => Problem::Full,
            ErrorKind::ResourceBusy => Problem::InUse,
            ErrorKind::DirectoryNotEmpty => Problem::NotEmpty,
            ErrorKind::Unsupported => Problem::NoBin,
            _ => Problem::Other(e.to_string()),
        }
    }
}

/// One thing that was done.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Done {
    /// New. `whole`: with everything that is in it; otherwise only the folder itself.
    Made {
        path: PathBuf,
        whole: bool,
    },
    Moved {
        from: PathBuf,
        to: PathBuf,
    },
    Binned {
        from: PathBuf,
        bin: PathBuf,
    },
    /// An empty folder that was removed.
    Gone {
        path: PathBuf,
    },
}

#[derive(Debug, Default, PartialEq)]
pub struct Report {
    pub done: Vec<Done>,
    pub problems: Vec<(PathBuf, Problem)>,
    pub stopped: bool,
    /// What the things are called where they ended up, to select them there.
    pub names: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Progress {
    pub files: u64,
    pub of_files: u64,
    pub bytes: u64,
    pub of_bytes: u64,
    pub name: String,
}
/// Hears about every step; `false` stops.
pub type Watch<'a> = &'a mut dyn FnMut(&Progress) -> bool;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    Copy,
    Move,
}
/// What to do where a name is taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Answer {
    #[default]
    Skip,
    KeepBoth,
    /// What was there goes to the Recycle Bin.
    Replace,
    /// What was there is deleted, because there is no Recycle Bin and somebody said so.
    ReplaceForGood,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Clash {
    pub theirs: Facts,
    /// Only a file can take the place of a file.
    pub replace: bool,
    pub answer: Answer,
}

#[derive(Clone, Debug)]
pub struct Todo {
    pub from: PathBuf,
    /// What it will be called.
    pub name: OsString,
    pub facts: Facts,
    pub clash: Option<Clash>,
    /// The folder is there already, so only what is in it goes over.
    merge: bool,
    /// What is in the folder; `None` if it can go in one piece.
    parts: Option<Vec<Todo>>,
}

#[derive(Debug)]
pub struct Plan {
    pub how: How,
    pub into: PathBuf,
    pub todo: Vec<Todo>,
    pub problems: Vec<(PathBuf, Problem)>,
    pub files: u64,
    pub bytes: u64,
    /// Bytes that will need room where they go.
    pub needs: u64,
}
impl Plan {
    /// Every question to ask before anything happens.
    pub fn clashes(&mut self) -> Vec<&mut Todo> {
        fn go<'a>(v: &'a mut Vec<Todo>, out: &mut Vec<&'a mut Todo>) {
            for t in v {
                if t.clash.is_some() {
                    out.push(t);
                } else if let Some(p) = &mut t.parts {
                    go(p, out);
                }
            }
        }
        let mut out = vec![];
        go(&mut self.todo, &mut out);
        out
    }
    pub fn answer_all(&mut self, a: Answer) {
        for t in self.clashes() {
            let c = t.clash.as_mut().unwrap();
            c.answer = if c.replace || matches!(a, Answer::Skip | Answer::KeepBoth) { a } else { Answer::Skip };
        }
    }
}

/// Folders deeper than this are left alone; nobody made them on purpose.
const DEEPEST: usize = 400;

/// Look at everything before touching anything.
pub fn plan(d: &dyn Disk, how: How, items: &[PathBuf], into: &Path) -> std::result::Result<Plan, Problem> {
    let real = d.real(into);
    if !matches!(d.facts(&real)?, Some(Facts { kind: Kind::Folder, .. })) {
        return Err(Problem::Gone);
    }
    let mut p = Plan { how, into: into.into(), todo: vec![], problems: vec![], files: 0, bytes: 0, needs: 0 };
    let mut names_here: HashSet<PathBuf> = HashSet::new();
    for from in items {
        let Some(name) = from.file_name().map(|n| n.to_os_string()) else {
            p.problems.push((from.clone(), Problem::NotAllowed));
            continue;
        };
        let facts = match d.facts(from) {
            Ok(Some(f)) => f,
            Ok(None) => {
                p.problems.push((from.clone(), Problem::Gone));
                continue;
            }
            Err(e) => {
                p.problems.push((from.clone(), e.into()));
                continue;
            }
        };
        if facts.kind == Kind::Folder && names::within(&real, &d.real(from)) {
            p.problems.push((from.clone(), Problem::IntoItself));
            continue;
        }
        let at_home = from.parent().is_some_and(|q| names::same(&d.real(q), &real));
        if at_home && how == How::Move {
            continue;
        }
        // A copy next to the original, or two things of one name from different folders: both get a name of their own.
        let twice = names_here.contains(&names::fold(Path::new(&name)));
        let name = if at_home || twice { free_name(d, into, &name, facts.kind, &names_here) } else { name };
        names_here.insert(names::fold(Path::new(&name)));
        let apart = how == How::Copy || !d.same_volume(from, into);
        if let Some(t) = look(d, &mut p, from, name, into, facts, apart, 0) {
            p.todo.push(t);
        }
    }
    Ok(p)
}

fn free_name(d: &dyn Disk, dir: &Path, name: &OsStr, kind: Kind, also: &HashSet<PathBuf>) -> OsString {
    let taken = |n: &str| also.contains(&names::fold(Path::new(n))) || !matches!(d.facts(&dir.join(n)), Ok(None));
    names::free(&name.to_string_lossy(), kind != Kind::File, taken).into()
}

/// `apart`: every file goes on its own, because it is a copy or goes to another disk.
#[allow(clippy::too_many_arguments)]
fn look(d: &dyn Disk, p: &mut Plan, from: &Path, name: OsString, into: &Path, facts: Facts, apart: bool, deep: usize) -> Option<Todo> {
    let mut no = |why: Problem| {
        p.problems.push((from.into(), why));
        None
    };
    if deep > DEEPEST {
        return no(Problem::Other("too many folders in each other".into()));
    }
    let linked = match (facts.kind, p.how) {
        (Kind::Link { folder: true }, How::Copy) => true,
        (Kind::Link { .. }, How::Move) => apart,
        _ => false,
    };
    if linked {
        return no(Problem::Link);
    }
    let to = into.join(&name);
    let theirs = match d.facts(&to) {
        Ok(t) => t,
        Err(e) => return no(e.into()),
    };
    let merge = facts.kind == Kind::Folder && theirs.is_some_and(|t| t.kind == Kind::Folder);
    let clash = theirs.filter(|_| !merge).map(|theirs| Clash { theirs, replace: facts.kind != Kind::Folder && theirs.kind == Kind::File, answer: Answer::Skip });
    let mut parts = None;
    if facts.kind == Kind::Folder && (merge || apart) {
        let inside = match d.list(from) {
            Ok(l) => l,
            Err(e) => return no(e.into()),
        };
        let mut v = Vec::with_capacity(inside.len());
        for n in inside {
            let f = from.join(&n);
            match d.facts(&f) {
                Ok(Some(x)) => v.extend(look(d, p, &f, n, &to, x, apart, deep + 1)),
                Ok(None) => {}
                Err(e) => p.problems.push((f, e.into())),
            }
        }
        parts = Some(v);
    } else {
        p.files += 1;
        p.bytes += facts.size;
        p.needs += if apart { facts.size } else { 0 };
    }
    Some(Todo { from: from.into(), name, facts, clash, merge, parts })
}

struct Work<'a> {
    d: &'a dyn Disk,
    how: How,
    watch: Watch<'a>,
    at: Progress,
    out: Report,
}

/// Do what was planned. What has appeared since then is not overwritten either: that is a problem to report.
pub fn run(d: &dyn Disk, plan: Plan, watch: Watch) -> Report {
    let mut w = Work { d, how: plan.how, watch, at: Progress { of_files: plan.files, of_bytes: plan.bytes, ..Default::default() }, out: Report { problems: plan.problems, ..Default::default() } };
    if plan.needs > 0 && d.room(&plan.into).is_some_and(|r| r < plan.needs) {
        w.out.problems.push((plan.into, Problem::Full));
        return w.out;
    }
    for t in &plan.todo {
        if let Some(name) = w.one(t, &plan.into, false) {
            w.out.names.push(name.to_string_lossy().into_owned());
        }
        if w.out.stopped {
            break;
        }
    }
    w.out
}

impl Work<'_> {
    fn no(&mut self, p: &Path, why: impl Into<Problem>) {
        let why = why.into();
        // With the disk full, everything after it would only fail as well.
        self.out.stopped |= why == Problem::Full;
        self.out.problems.push((p.into(), why));
    }
    fn go_on(&mut self, name: &OsStr) -> bool {
        self.at.name = name.to_string_lossy().into_owned();
        if !(self.watch)(&self.at) {
            self.out.stopped = true;
        }
        !self.out.stopped
    }
    /// `quiet`: it is part of a copy that is written down as a whole. Returns the name it got.
    fn one(&mut self, t: &Todo, into: &Path, quiet: bool) -> Option<OsString> {
        if self.out.stopped || !self.go_on(&t.name) {
            return None;
        }
        let mut name = t.name.clone();
        let mut old = Answer::Skip;
        if let Some(c) = &t.clash {
            match c.answer {
                Answer::Skip => return None,
                Answer::KeepBoth => name = free_name(self.d, into, &name, t.facts.kind, &HashSet::new()),
                a if c.replace => old = a,
                _ => {
                    self.no(&t.from, Problem::Taken);
                    return None;
                }
            }
        }
        let to = into.join(&name);
        let ok = match (&t.parts, t.facts.kind) {
            (Some(parts), _) => self.folder(t, parts, &to, quiet),
            (None, Kind::Folder) => self.whole(t, &name, into, &to),
            (None, _) => self.file(t, &to, old, quiet),
        };
        ok.then_some(name)
    }
    /// A folder that goes in one piece, because it stays on its disk.
    fn whole(&mut self, t: &Todo, name: &OsStr, into: &Path, to: &Path) -> bool {
        match self.d.rename(&t.from, to) {
            Ok(()) => {
                self.at.files += 1;
                self.out.done.push(Done::Moved { from: t.from.clone(), to: to.into() });
                true
            }
            // Another disk can be hooked in anywhere. Then it goes file by file after all.
            Err(e) if e.kind() == ErrorKind::CrossesDevices => {
                let mut p = Plan { how: How::Move, into: into.into(), todo: vec![], problems: vec![], files: 0, bytes: 0, needs: 0 };
                let new = look(self.d, &mut p, &t.from, name.into(), into, t.facts, true, 0);
                self.out.problems.append(&mut p.problems);
                self.at.of_files += p.files;
                self.at.of_bytes += p.bytes;
                match new {
                    Some(n) if n.clash.is_none() && !n.merge => self.one(&n, into, false).is_some(),
                    Some(_) => {
                        self.no(&t.from, Problem::Taken);
                        false
                    }
                    None => false,
                }
            }
            Err(e) => {
                self.no(&t.from, e);
                false
            }
        }
    }
    fn folder(&mut self, t: &Todo, parts: &[Todo], to: &Path, quiet: bool) -> bool {
        let copy = self.how == How::Copy;
        let fresh = !t.merge || t.clash.is_some();
        if fresh {
            if let Err(e) = self.d.make_folder(to, Some(&t.from)) {
                self.no(&t.from, e);
                return false;
            }
            if !quiet {
                self.out.done.push(Done::Made { path: to.into(), whole: copy });
            }
        }
        for p in parts {
            self.one(p, to, copy && (fresh || quiet));
            if self.out.stopped {
                return true;
            }
        }
        // Only an empty folder can be removed, so what was left behind, or is new, keeps it.
        if !copy && self.d.list(&t.from).is_ok_and(|l| l.is_empty()) {
            match self.d.remove(&t.from) {
                Ok(()) => self.out.done.push(Done::Gone { path: t.from.clone() }),
                Err(e) => self.no(&t.from, e),
            }
        }
        true
    }
    fn file(&mut self, t: &Todo, to: &Path, old: Answer, quiet: bool) -> bool {
        let before = self.at.bytes;
        let done = self.place(t, to, old, quiet);
        self.at.bytes = before + t.facts.size;
        match done {
            Ok(()) => {
                self.at.files += 1;
                true
            }
            Err(Problem::Other(s)) if s == STOPPED => {
                self.out.stopped = true;
                false
            }
            Err(why) => {
                self.no(&t.from, why);
                false
            }
        }
    }
    fn place(&mut self, t: &Todo, to: &Path, old: Answer, quiet: bool) -> std::result::Result<(), Problem> {
        let d = self.d;
        if self.how == How::Move {
            let r = self.swap(&t.from, to, old);
            match r {
                Err(e) if e.kind() == ErrorKind::CrossesDevices => {}
                r => {
                    r?;
                    self.out.done.push(Done::Moved { from: t.from.clone(), to: to.into() });
                    return Ok(());
                }
            }
            if matches!(t.facts.kind, Kind::Link { .. }) {
                return Err(Problem::Link);
            }
        }
        let part = part(to);
        let begin = d.facts(&t.from)?.ok_or(Problem::Gone)?;
        let start = self.at.bytes;
        let (at, watch) = (&mut self.at, &mut self.watch);
        let copied = d.copy(&t.from, &part, &mut |n| {
            at.bytes = start + n;
            watch(at)
        });
        let whole = copied.map_err(|e| if e.kind() == ErrorKind::Interrupted { Problem::Other(STOPPED.into()) } else { e.into() }).and_then(|()| {
            let (now, new) = (d.facts(&t.from)?, d.facts(&part)?);
            // The size of a link is not that of the file it leads to.
            let whole = matches!(begin.kind, Kind::Link { .. }) || new.is_some_and(|n| n.size == begin.size);
            if now == Some(begin) && whole {
                Ok(())
            } else {
                Err(Problem::Changed)
            }
        });
        if let Err(e) = whole.and_then(|()| self.swap(&part, to, old).map_err(Problem::from)) {
            let _ = d.remove(&part);
            return Err(e);
        }
        if self.how == How::Copy {
            if !quiet {
                self.out.done.push(Done::Made { path: to.into(), whole: true });
            }
            return Ok(());
        }
        match d.remove(&t.from) {
            Ok(()) => self.out.done.push(Done::Moved { from: t.from.clone(), to: to.into() }),
            // It cannot leave here. Better twice than not at all.
            Err(e) => {
                self.out.done.push(Done::Made { path: to.into(), whole: true });
                return Err(e.into());
            }
        }
        Ok(())
    }
    /// Give a file its new name, and take what was there out of the way. If that fails, it comes back.
    fn swap(&mut self, from: &Path, to: &Path, old: Answer) -> Result<()> {
        let d = self.d;
        // It may have been taken away in the meantime.
        if matches!(old, Answer::Skip | Answer::KeepBoth) || d.facts(to)?.is_none() {
            return d.rename(from, to);
        }
        // To another disk there is no way with a new name only, so nothing needs to make room yet.
        if !d.same_volume(from, to) {
            return Err(ErrorKind::CrossesDevices.into());
        }
        if d.facts(to)?.is_some_and(|f| f.kind == Kind::Folder) {
            return Err(ErrorKind::AlreadyExists.into());
        }
        if old == Answer::ReplaceForGood {
            let aside = part(to);
            d.rename(to, &aside)?;
            return match d.rename(from, to) {
                Ok(()) => d.remove(&aside),
                Err(e) => {
                    d.rename(&aside, to)?;
                    Err(e)
                }
            };
        }
        let bin = d.recycle(&[to.into()]).pop().unwrap_or_else(|| Err(no_bin()))?;
        if let Err(e) = d.rename(from, to) {
            if let Some(b) = bin {
                d.restore(&b, to)?;
            }
            return Err(e);
        }
        if let Some(bin) = bin {
            self.out.done.push(Done::Binned { from: to.into(), bin });
        }
        Ok(())
    }
}
const STOPPED: &str = "stopped";

/// A name next to `to` for something that is not finished.
fn part(to: &Path) -> PathBuf {
    static N: AtomicU32 = AtomicU32::new(0);
    to.with_file_name(format!("~skew{}-{}.part", std::process::id(), N.fetch_add(1, Relaxed)))
}

/// Into the Recycle Bin, or away for good.
pub fn delete(d: &dyn Disk, items: &[PathBuf], for_good: bool, watch: Watch) -> Report {
    let mut w = Work { d, how: How::Move, watch, at: Progress { of_files: items.len() as u64, ..Default::default() }, out: Report::default() };
    let (items, roots): (Vec<_>, Vec<_>) = items.iter().cloned().partition(|p| p.parent().is_some() && p.file_name().is_some());
    roots.iter().for_each(|r| w.no(r, Problem::NotAllowed));
    if for_good {
        for p in &items {
            if !w.go_on(p.file_name().unwrap_or_default()) {
                break;
            }
            w.wipe(p, 0);
            w.at.files += 1;
        }
        return w.out;
    }
    if items.is_empty() || !w.go_on(items[0].file_name().unwrap_or_default()) {
        return w.out;
    }
    let mut bins = d.recycle(&items).into_iter();
    for p in items {
        match bins.next().unwrap_or_else(|| Err(no_bin())) {
            Ok(Some(bin)) => w.out.done.push(Done::Binned { from: p, bin }),
            Ok(None) => {}
            Err(e) => w.no(&p, e),
        }
    }
    w.out
}
impl Work<'_> {
    fn wipe(&mut self, p: &Path, deep: usize) {
        let facts = match self.d.facts(p) {
            Ok(Some(f)) => f,
            Ok(None) => return self.no(p, Problem::Gone),
            Err(e) => return self.no(p, e),
        };
        let before = self.out.problems.len();
        if facts.kind == Kind::Folder {
            match self.d.list(p) {
                Ok(_) if deep > DEEPEST => return self.no(p, Problem::NotEmpty),
                Ok(l) => {
                    for n in l {
                        if !self.go_on(&n) {
                            return;
                        }
                        self.wipe(&p.join(n), deep + 1);
                    }
                }
                Err(e) => return self.no(p, e),
            }
        }
        // The folder around something that stays has to stay too, and that has been said.
        if self.out.problems.len() == before {
            if let Err(e) = self.d.remove(p) {
                self.no(p, e);
            }
        }
    }
}

/// Another name for the same thing in the same folder.
pub fn rename(d: &dyn Disk, from: &Path, name: &str) -> Report {
    let mut out = Report::default();
    let to = from.with_file_name(name);
    if from.file_name().is_some_and(|n| n == name) {
        return out;
    }
    let r = names::check(name).map_err(Problem::BadName).and_then(|()| match d.facts(&to) {
        // Only capitals changed: what is there is the thing itself.
        Ok(Some(_)) if !names::same(from, &to) => Err(Problem::Taken),
        Ok(_) => d.rename(from, &to).map_err(Problem::from),
        Err(e) => Err(e.into()),
    });
    match r {
        Ok(()) => {
            out.done.push(Done::Moved { from: from.into(), to });
            out.names.push(name.into());
        }
        Err(e) => out.problems.push((from.into(), e)),
    }
    out
}

/// A new, empty folder with the first free name like this one.
pub fn new_folder(d: &dyn Disk, into: &Path, name: &str) -> Report {
    let mut out = Report::default();
    let name = free_name(d, into, OsStr::new(name), Kind::Folder, &HashSet::new());
    let path = into.join(&name);
    match d.make_folder(&path, None) {
        Ok(()) => {
            out.names.push(name.to_string_lossy().into_owned());
            out.done.push(Done::Made { path, whole: false });
        }
        Err(e) => out.problems.push((path, e.into())),
    }
    out
}

/// Take back what a report says was done, last thing first. What stands in the way stays, and is reported.
/// The result can be taken back in the same way.
pub fn undo(d: &dyn Disk, done: &[Done], watch: Watch) -> Report {
    let mut w = Work { d, how: How::Move, watch, at: Progress { of_files: done.len() as u64, ..Default::default() }, out: Report::default() };
    for (i, step) in done.iter().rev().enumerate() {
        w.at.files = i as u64;
        let p = match step {
            Done::Made { path, .. } | Done::Gone { path } => path,
            Done::Moved { from, .. } | Done::Binned { from, .. } => from,
        };
        if !w.go_on(p.file_name().unwrap_or_default()) {
            break;
        }
        if let Err(why) = w.back(step) {
            w.no(p, why);
        }
    }
    w.out
}
impl Work<'_> {
    fn back(&mut self, step: &Done) -> std::result::Result<(), Problem> {
        let d = self.d;
        let empty = |p: &Path| match d.facts(p)? {
            None => Ok(()),
            Some(_) => Err(Problem::Taken),
        };
        match step {
            Done::Made { path, whole } => {
                let facts = d.facts(path)?.ok_or(Problem::Gone)?;
                if facts.kind == Kind::Folder && d.list(path)?.is_empty() {
                    d.remove(path)?;
                    self.out.done.push(Done::Gone { path: path.clone() });
                    return Ok(());
                }
                if !whole {
                    return Err(Problem::NotEmpty);
                }
                // It may have been worked on since, so it is not simply deleted.
                if let Some(bin) = d.recycle(std::slice::from_ref(path)).pop().unwrap_or_else(|| Err(no_bin()))? {
                    self.out.done.push(Done::Binned { from: path.clone(), bin });
                }
            }
            Done::Moved { from, to } => {
                let facts = d.facts(to)?.ok_or(Problem::Gone)?;
                if !names::same(from, to) {
                    empty(from)?;
                }
                let (Some(dir), Some(name)) = (from.parent(), from.file_name()) else { return Err(Problem::Gone) };
                let t = Todo { from: to.clone(), name: name.into(), facts, clash: None, merge: false, parts: None };
                let (files, n) = (self.at.files, self.at.of_files);
                self.one(&t, dir, false);
                (self.at.files, self.at.of_files) = (files, n);
            }
            Done::Binned { from, bin } => {
                empty(from)?;
                d.restore(bin, from)?;
                self.out.done.push(Done::Made { path: from.clone(), whole: true });
            }
            Done::Gone { path } => {
                d.make_folder(path, None)?;
                self.out.done.push(Done::Made { path: path.clone(), whole: false });
            }
        }
        Ok(())
    }
}
