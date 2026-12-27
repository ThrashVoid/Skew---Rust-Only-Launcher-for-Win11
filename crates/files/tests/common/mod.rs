//! Disks to try things on. All of them refuse, by ending the test, to change anything outside the test's own folder.
#![allow(dead_code)]
use skew_files::ops::*;
use std::cell::Cell;
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;
use std::io::{Error, ErrorKind, Result, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

/// A folder of its own for a test, gone when the test is over.
pub struct Temp(pub PathBuf);
impl Temp {
    pub fn new() -> Temp {
        static N: AtomicU32 = AtomicU32::new(0);
        let p = std::env::temp_dir().join(format!("skew-files-{}-{}", std::process::id(), N.fetch_add(1, Relaxed)));
        fs::create_dir(&p).unwrap();
        Temp(fs::canonicalize(p).unwrap())
    }
    pub fn at(&self, p: &str) -> PathBuf {
        p.split('/').filter(|s| !s.is_empty()).fold(self.0.clone(), |a, b| a.join(b))
    }
    /// Files with their content; a name with a slash at the end is a folder.
    pub fn fill(&self, l: &[(&str, &str)]) {
        for (p, c) in l {
            let to = self.at(p);
            if p.ends_with('/') {
                fs::create_dir_all(to).unwrap();
            } else {
                fs::create_dir_all(to.parent().unwrap()).unwrap();
                fs::write(to, c).unwrap();
            }
        }
    }
    /// Everything there is, folders with a slash, without the Recycle Bin.
    pub fn tree(&self) -> BTreeMap<String, String> {
        fn go(dir: &Path, name: &str, out: &mut BTreeMap<String, String>) {
            for e in fs::read_dir(dir).unwrap().flatten() {
                let n = format!("{name}{}", e.file_name().to_string_lossy());
                let t = e.file_type().unwrap();
                if n == "bin" {
                } else if t.is_symlink() {
                    out.insert(format!("{n}@"), String::new());
                } else if t.is_dir() {
                    out.insert(format!("{n}/"), String::new());
                    go(&e.path(), &format!("{n}/"), out);
                } else {
                    out.insert(n, fs::read_to_string(e.path()).unwrap());
                }
            }
        }
        let mut out = BTreeMap::new();
        go(&self.0, "", &mut out);
        out
    }
    /// The content of the files in the Recycle Bin.
    pub fn binned(&self) -> Vec<String> {
        fn go(dir: &Path, out: &mut Vec<String>) {
            for e in fs::read_dir(dir).into_iter().flatten().flatten() {
                if e.file_type().unwrap().is_dir() {
                    go(&e.path(), out);
                } else {
                    out.extend(fs::read_to_string(e.path()));
                }
            }
        }
        let mut out = vec![];
        go(&self.0.join("bin"), &mut out);
        out
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Folders called `disk…` directly below the root are disks of their own.
pub struct Plain {
    root: PathBuf,
    /// Without it there is no Recycle Bin.
    pub bin: bool,
    pub room: Option<u64>,
    n: Cell<u32>,
}
impl Plain {
    pub fn new(t: &Temp) -> Plain {
        Plain { root: t.0.clone(), bin: true, room: None, n: Cell::new(0) }
    }
    /// The fence around the test.
    fn ours(&self, p: &Path) {
        assert!(p != self.root && p.starts_with(&self.root) && !p.components().any(|c| c.as_os_str() == ".."), "{p:?} is not part of the test");
    }
    fn volume(&self, p: &Path) -> Option<OsString> {
        let first = p.strip_prefix(&self.root).ok()?.components().next()?.as_os_str().to_os_string();
        first.to_string_lossy().starts_with("disk").then_some(first)
    }
}
impl Disk for Plain {
    fn facts(&self, p: &Path) -> Result<Option<Facts>> {
        let m = match fs::symlink_metadata(p) {
            Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => return Ok(None),
            m => m?,
        };
        let kind = if m.is_symlink() {
            Kind::Link { folder: fs::metadata(p).is_ok_and(|m| m.is_dir()) }
        } else if m.is_dir() {
            Kind::Folder
        } else {
            Kind::File
        };
        let modified = m.modified()?.duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos() as u64;
        Ok(Some(Facts { kind, size: if kind == Kind::File { m.len() } else { 0 }, modified }))
    }
    fn list(&self, p: &Path) -> Result<Vec<OsString>> {
        let mut v = fs::read_dir(p)?.map(|e| Ok(e?.file_name())).collect::<Result<Vec<_>>>()?;
        v.sort();
        Ok(v)
    }
    fn real(&self, p: &Path) -> PathBuf {
        fs::canonicalize(p).unwrap_or_else(|_| p.into())
    }
    fn same_volume(&self, a: &Path, b: &Path) -> bool {
        self.volume(a) == self.volume(b)
    }
    fn room(&self, _: &Path) -> Option<u64> {
        self.room
    }
    fn make_folder(&self, new: &Path, _: Option<&Path>) -> Result<()> {
        self.ours(new);
        fs::create_dir(new)
    }
    fn rename(&self, from: &Path, to: &Path) -> Result<()> {
        self.ours(from);
        self.ours(to);
        if !self.same_volume(from, to) {
            return Err(ErrorKind::CrossesDevices.into());
        }
        if fs::symlink_metadata(to).is_ok() && !skew_files::names::same(from, to) {
            return Err(ErrorKind::AlreadyExists.into());
        }
        fs::rename(from, to)
    }
    fn copy(&self, from: &Path, to: &Path, step: &mut dyn FnMut(u64) -> bool) -> Result<()> {
        self.ours(to);
        let data = fs::read(from)?;
        let mut f = fs::File::create_new(to)?;
        let half = data.len() / 2;
        f.write_all(&data[..half])?;
        if !step(half as u64) {
            drop(f);
            fs::remove_file(to)?;
            return Err(ErrorKind::Interrupted.into());
        }
        f.write_all(&data[half..])
    }
    fn remove(&self, p: &Path) -> Result<()> {
        self.ours(p);
        if fs::symlink_metadata(p)?.is_dir() {
            fs::remove_dir(p)
        } else {
            fs::remove_file(p)
        }
    }
    fn recycle(&self, l: &[PathBuf]) -> Vec<Result<Option<PathBuf>>> {
        l.iter()
            .map(|p| {
                self.ours(p);
                if !self.bin {
                    return Err(no_bin());
                }
                let dir = self.root.join("bin");
                fs::create_dir_all(&dir)?;
                let to = dir.join(self.n.replace(self.n.get() + 1).to_string());
                fs::rename(p, &to)?;
                Ok(Some(to))
            })
            .collect()
    }
    fn restore(&self, bin: &Path, to: &Path) -> Result<()> {
        self.ours(bin);
        self.ours(to);
        if fs::symlink_metadata(to).is_ok() {
            return Err(ErrorKind::AlreadyExists.into());
        }
        fs::rename(bin, to)
    }
}

/// Counts what changes the disk, and at a given count fails, or ends the program.
pub struct Faulty<'a> {
    pub disk: &'a Plain,
    pub at: u32,
    pub crash: bool,
    pub n: Cell<u32>,
}
impl<'a> Faulty<'a> {
    pub fn new(disk: &'a Plain, at: u32, crash: bool) -> Self {
        Faulty { disk, at, crash, n: Cell::new(0) }
    }
    fn due(&self) -> Result<()> {
        let n = self.n.replace(self.n.get() + 1);
        if n != self.at {
            return Ok(());
        }
        if self.crash {
            std::panic::resume_unwind(Box::new("the program ended here"));
        }
        Err(Error::new(ErrorKind::PermissionDenied, "on purpose"))
    }
}
impl Disk for Faulty<'_> {
    fn facts(&self, p: &Path) -> Result<Option<Facts>> {
        self.disk.facts(p)
    }
    fn list(&self, p: &Path) -> Result<Vec<OsString>> {
        self.disk.list(p)
    }
    fn real(&self, p: &Path) -> PathBuf {
        self.disk.real(p)
    }
    fn same_volume(&self, a: &Path, b: &Path) -> bool {
        self.disk.same_volume(a, b)
    }
    fn room(&self, p: &Path) -> Option<u64> {
        self.disk.room(p)
    }
    fn make_folder(&self, new: &Path, like: Option<&Path>) -> Result<()> {
        self.due()?;
        self.disk.make_folder(new, like)
    }
    fn rename(&self, from: &Path, to: &Path) -> Result<()> {
        self.due()?;
        self.disk.rename(from, to)
    }
    fn copy(&self, from: &Path, to: &Path, step: &mut dyn FnMut(u64) -> bool) -> Result<()> {
        if let Err(e) = self.due() {
            // The worst a copy can do is to leave a piece behind.
            self.disk.ours(to);
            fs::write(to, "ha")?;
            return Err(e);
        }
        // Halfway is a moment of its own.
        let mut halfway = Ok(());
        let r = self.disk.copy(from, to, &mut |n| {
            halfway = self.due();
            halfway.is_ok() && step(n)
        });
        halfway.and(r)
    }
    fn remove(&self, p: &Path) -> Result<()> {
        self.due()?;
        self.disk.remove(p)
    }
    fn recycle(&self, p: &[PathBuf]) -> Vec<Result<Option<PathBuf>>> {
        match self.due() {
            Ok(()) => self.disk.recycle(p),
            Err(e) => p.iter().map(|_| Err(e.kind().into())).collect(),
        }
    }
    fn restore(&self, bin: &Path, to: &Path) -> Result<()> {
        self.due()?;
        self.disk.restore(bin, to)
    }
}

/// A disk that exists only in words: everything on it is a folder, and nothing may be changed.
pub struct Untouchable;
impl Disk for Untouchable {
    fn facts(&self, _: &Path) -> Result<Option<Facts>> {
        Ok(Some(Facts { kind: Kind::Folder, size: 0, modified: 0 }))
    }
    fn list(&self, _: &Path) -> Result<Vec<OsString>> {
        Ok(vec![])
    }
    fn real(&self, p: &Path) -> PathBuf {
        p.into()
    }
    fn same_volume(&self, _: &Path, _: &Path) -> bool {
        true
    }
    fn room(&self, _: &Path) -> Option<u64> {
        None
    }
    fn make_folder(&self, _: &Path, _: Option<&Path>) -> Result<()> {
        panic!("touched")
    }
    fn rename(&self, _: &Path, _: &Path) -> Result<()> {
        panic!("touched")
    }
    fn copy(&self, _: &Path, _: &Path, _: &mut dyn FnMut(u64) -> bool) -> Result<()> {
        panic!("touched")
    }
    fn remove(&self, _: &Path) -> Result<()> {
        panic!("touched")
    }
    fn recycle(&self, _: &[PathBuf]) -> Vec<Result<Option<PathBuf>>> {
        panic!("touched")
    }
    fn restore(&self, _: &Path, _: &Path) -> Result<()> {
        panic!("touched")
    }
}
