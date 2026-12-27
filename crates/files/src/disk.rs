//! The real disk, and what a folder on it holds.
use crate::list::Entry;
use crate::ops::{Disk, Facts, Kind};
use skew_platform::disk as os;
use std::ffi::OsString;
use std::io::{ErrorKind, Result};
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};

const HIDDEN: u32 = 0x2;
const SYSTEM: u32 = 0x4;
const FOLDER: u32 = 0x10;
const OFFLINE: u32 = 0x1000;
const RECALL: u32 = 0x40_0000;
/// From 1601 to 1970, in seconds.
const EPOCH: i64 = 11_644_473_600;

pub struct Windows;

impl Disk for Windows {
    fn facts(&self, p: &Path) -> Result<Option<Facts>> {
        let m = match std::fs::symlink_metadata(p) {
            Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => return Ok(None),
            m => m?,
        };
        let folder = m.file_attributes() & FOLDER != 0;
        // Junctions count as links here; files that are only in the cloud do not.
        let kind = match (m.is_symlink(), folder) {
            (true, folder) => Kind::Link { folder },
            (_, true) => Kind::Folder,
            _ => Kind::File,
        };
        Ok(Some(Facts { kind, size: if kind == Kind::File { m.file_size() } else { 0 }, modified: m.last_write_time() }))
    }
    fn list(&self, p: &Path) -> Result<Vec<OsString>> {
        std::fs::read_dir(p)?.map(|e| Ok(e?.file_name())).collect()
    }
    fn real(&self, p: &Path) -> PathBuf {
        std::fs::canonicalize(p).unwrap_or_else(|_| p.into())
    }
    fn same_volume(&self, a: &Path, b: &Path) -> bool {
        os::same_volume(a, b)
    }
    fn room(&self, p: &Path) -> Option<u64> {
        os::room(p)
    }
    fn make_folder(&self, new: &Path, like: Option<&Path>) -> Result<()> {
        os::make_folder(new, like)
    }
    fn rename(&self, from: &Path, to: &Path) -> Result<()> {
        os::rename(from, to)
    }
    fn copy(&self, from: &Path, to: &Path, step: &mut dyn FnMut(u64) -> bool) -> Result<()> {
        os::copy(from, to, step)
    }
    fn remove(&self, p: &Path) -> Result<()> {
        os::remove(p)
    }
    fn recycle(&self, p: &[PathBuf]) -> Vec<Result<Option<PathBuf>>> {
        os::recycle(p)
    }
    fn restore(&self, bin: &Path, to: &Path) -> Result<()> {
        os::restore(bin, to)
    }
}

/// What is in a folder. Windows hands all of it out together with the names, so no file is opened.
pub fn read(p: &Path) -> Result<Vec<Entry>> {
    let mut out = vec![];
    for e in std::fs::read_dir(p)?.flatten() {
        let Ok(m) = e.metadata() else { continue };
        let a = m.file_attributes();
        // Windows' own files are not for anybody's hands, even where hidden ones are shown.
        if a & (HIDDEN | SYSTEM) == HIDDEN | SYSTEM {
            continue;
        }
        out.push(Entry {
            name: e.file_name().to_string_lossy().into_owned(),
            folder: a & FOLDER != 0,
            size: if a & FOLDER == 0 { m.file_size() } else { 0 },
            modified: (m.last_write_time() / 10_000_000) as i64 - EPOCH,
            hidden: a & HIDDEN != 0,
            link: m.is_symlink(),
            cloud: a & (OFFLINE | RECALL) != 0,
        });
    }
    Ok(out)
}
