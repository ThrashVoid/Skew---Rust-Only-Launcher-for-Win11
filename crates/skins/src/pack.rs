//! Skin packages: `.rmskin` files, which are zip files with a few bytes more at their end, and plain zip files.
//!
//! A package comes from a stranger. So nothing in it may name a place outside of the folder of skins, programs in it are
//! left out (Skew starts none for a skin), and it can't fill the disk.
use crate::ini::decode;
use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use zip::ZipArchive;

/// More than any skin has.
const FILES: usize = 20_000;
const LARGE: u64 = 1 << 30;
/// What Windows could run. Skew never does, so it does not lay it on the disk either.
const PROGRAMS: [&str; 22] = ["exe", "dll", "com", "scr", "bat", "cmd", "ps1", "psm1", "vbs", "vbe", "js", "jse", "wsf", "wsh", "hta", "msi", "msp", "lnk", "url", "reg", "cpl", "ocx"];

#[derive(Debug, PartialEq)]
pub enum Trouble {
    /// Not a package, or a broken one.
    Broken,
    /// There is no skin in it.
    Empty,
    /// It names places outside of the folder of skins.
    Outside,
    TooLarge,
    Disk(String),
}
impl From<io::Error> for Trouble {
    fn from(e: io::Error) -> Self {
        Self::Disk(e.to_string())
    }
}
impl From<zip::result::ZipError> for Trouble {
    fn from(e: zip::result::ZipError) -> Self {
        match e {
            zip::result::ZipError::Io(e) if e.kind() != io::ErrorKind::UnexpectedEof => e.into(),
            _ => Self::Broken,
        }
    }
}

/// What a package says about itself, to ask before it is installed.
#[derive(Debug, Default, PartialEq)]
pub struct Pack {
    pub name: String,
    pub author: String,
    pub version: String,
    /// The folders it brings, which take the place of those of the same name.
    pub folders: Vec<String>,
    /// Its skins, from the folder of skins on.
    pub skins: Vec<String>,
    /// The one its author wants to be seen first.
    pub first: Option<String>,
    /// It brings plugins or programs, which are left out: some of it may not work.
    pub programs: usize,
    merge: bool,
    /// Files whose variables stay as the user has them.
    keep: Vec<String>,
}

pub struct Package {
    zip: ZipArchive<BufReader<File>>,
    pub about: Pack,
    /// Number in the zip file, and where it goes.
    files: Vec<(usize, PathBuf)>,
}

/// The parts of a name in a package, or none if it leads elsewhere or can't be a file's name in Windows.
fn parts(name: &str) -> Option<Vec<&str>> {
    let all: Vec<&str> = name.split(['/', '\\']).filter(|p| !p.is_empty() && *p != ".").collect();
    let fine = |p: &&str| {
        let stem = p.split('.').next().unwrap_or("").trim_end().to_ascii_uppercase();
        let port = |s: &str| stem.strip_prefix(s).is_some_and(|n| n.chars().count() == 1 && !n.starts_with(char::is_alphabetic));
        !p.ends_with(['.', ' '])
            && !p.contains(|c: char| c < ' ' || "<>:\"|?*".contains(c))
            && !["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"].contains(&stem.as_str())
            && !port("COM")
            && !port("LPT")
    };
    (!name.starts_with(['/', '\\']) && !all.is_empty() && all.iter().all(fine)).then_some(all)
}
fn ends(name: &str, all: &[&str]) -> bool {
    name.rsplit_once('.').is_some_and(|(_, e)| all.iter().any(|a| e.eq_ignore_ascii_case(a)))
}

impl Package {
    pub fn open(file: &Path) -> Result<Self, Trouble> {
        let mut zip = ZipArchive::new(BufReader::new(File::open(file)?))?;
        if zip.len() > FILES {
            return Err(Trouble::TooLarge);
        }
        let mut names = vec![];
        let mut size = 0u64;
        for n in 0..zip.len() {
            let f = zip.by_index_raw(n)?;
            size = size.saturating_add(f.size());
            if f.is_symlink() {
                return Err(Trouble::Outside);
            }
            if !f.is_dir() {
                names.push((n, f.name()?.into_owned()));
            }
        }
        if size > LARGE {
            return Err(Trouble::TooLarge);
        }
        let mut about = Pack::default();
        // A package has its skins in a folder `Skins`; a plain zip file has the skin's folder itself.
        let own = names.iter().find(|(_, n)| n.eq_ignore_ascii_case("RMSKIN.ini")).map(|(n, _)| *n);
        if let Some(n) = own {
            let mut text = vec![];
            zip.by_index(n)?.take(1 << 20).read_to_end(&mut text)?;
            about.read(&decode(&text));
        }
        let mut files = vec![];
        let mut folders = BTreeSet::new();
        for (n, name) in &names {
            let all = parts(name).ok_or(Trouble::Outside)?;
            let all = match own {
                Some(_) if all[0].eq_ignore_ascii_case("Skins") => &all[1..],
                Some(_) => {
                    about.programs += all[0].eq_ignore_ascii_case("Plugins") as usize;
                    continue;
                }
                None => &all[..],
            };
            // A file beside the folders is no skin's.
            let [folder, .., last] = all else { continue };
            if ends(last, &PROGRAMS) {
                about.programs += 1;
                continue;
            }
            folders.insert(folder.to_string());
            let inner = all[1..].iter().any(|p| p.eq_ignore_ascii_case("@Resources"));
            if ends(last, &["ini"]) && !inner && !last.eq_ignore_ascii_case("desktop.ini") {
                about.skins.push(all.join("\\"));
            }
            files.push((*n, all.iter().collect()));
        }
        // Two that differ in capitals alone are one folder to Windows.
        let mut seen = BTreeSet::new();
        about.folders = folders.into_iter().filter(|f| seen.insert(f.to_lowercase())).collect();
        about.skins.sort();
        let there = |f: &String| about.skins.iter().find(|s| s.eq_ignore_ascii_case(&f.replace('/', "\\"))).cloned();
        about.first = about.first.as_ref().and_then(there);
        if about.name.is_empty() {
            about.name = about.folders.first().cloned().unwrap_or_default();
        }
        if about.skins.is_empty() {
            Err(Trouble::Empty)
        } else {
            Ok(Self { zip, about, files })
        }
    }

    /// Unpack it into the folder of skins. What it replaces is moved to `before`, and nothing of the old is touched until
    /// all of the new lies on the disk.
    pub fn install(mut self, skins: &Path, before: &Path) -> Result<Pack, Trouble> {
        fs::create_dir_all(skins)?;
        let new = free(skins, ".new");
        let done = self.unpack(&new).and_then(|_| self.place(&new, skins, before));
        let _ = fs::remove_dir_all(&new);
        done.map(|_| self.about)
    }
    fn unpack(&mut self, to: &Path) -> Result<(), Trouble> {
        fs::create_dir(to)?;
        let mut left = LARGE;
        for (n, name) in &self.files {
            let path = to.join(name);
            fs::create_dir_all(path.parent().unwrap_or(to))?;
            // What the package says about its size may be a lie.
            let mut from = self.zip.by_index(*n)?.take(left + 1);
            let mut file = BufWriter::new(File::create(&path)?);
            let size = io::copy(&mut from, &mut file).map_err(|e| match e.kind() {
                io::ErrorKind::InvalidData | io::ErrorKind::UnexpectedEof | io::ErrorKind::InvalidInput => Trouble::Broken,
                _ => e.into(),
            })?;
            file.flush()?;
            left = left.checked_sub(size).ok_or(Trouble::TooLarge)?;
        }
        Ok(())
    }
    fn place(&self, new: &Path, skins: &Path, before: &Path) -> Result<(), Trouble> {
        for f in &self.about.keep {
            let Some(name) = parts(f).map(|p| p.iter().collect::<PathBuf>()) else { continue };
            if let (Ok(old), Ok(text)) = (fs::read(skins.join(&name)), fs::read(new.join(&name))) {
                // Written so that every program that reads skins takes it for what it is.
                let text = keep(&decode(&old), &decode(&text));
                let bytes = [0xFF, 0xFE].into_iter().chain(text.encode_utf16().flat_map(u16::to_le_bytes));
                fs::write(new.join(&name), bytes.collect::<Vec<u8>>())?;
            }
        }
        // Those already moved, to be put back if a later one fails.
        let mut moved: Vec<(PathBuf, Option<PathBuf>)> = vec![];
        for f in &self.about.folders {
            let to = skins.join(f);
            let old = to.exists().then(|| free(before, f));
            let step = (|| {
                if let Some(old) = &old {
                    fs::create_dir_all(before)?;
                    if self.about.merge {
                        copy(&to, old)?
                    } else {
                        fs::rename(&to, old)?
                    }
                }
                if self.about.merge && old.is_some() {
                    copy(&new.join(f), &to)
                } else {
                    fs::rename(new.join(f), &to)
                }
            })();
            if let Err(e) = step {
                // This one first: its old folder may be away already.
                if let Some(old) = old.filter(|o| o.exists() && !to.exists()) {
                    let _ = fs::rename(old, &to);
                }
                for (to, old) in moved.into_iter().rev() {
                    let _ = fs::rename(&to, new.join(to.file_name().unwrap_or_default()));
                    if let Some(old) = old {
                        let _ = fs::rename(old, &to);
                    }
                }
                return Err(e.into());
            }
            moved.push((to, old));
        }
        Ok(())
    }
}

impl Pack {
    fn read(&mut self, text: &str) {
        let mut mine = false;
        for l in text.lines().map(str::trim) {
            if l.starts_with('[') {
                mine = l.eq_ignore_ascii_case("[rmskin]");
            }
            let Some((k, v)) = l.split_once('=').filter(|_| mine) else { continue };
            let v = v.trim().trim_matches('"').to_string();
            match k.trim().to_ascii_lowercase().as_str() {
                "name" => self.name = v,
                "author" => self.author = v,
                "version" => self.version = v,
                "load" => self.first = Some(v),
                "mergeskins" => self.merge = v == "1",
                "variablefiles" => self.keep = v.split('|').map(|f| f.trim().to_string()).filter(|f| !f.is_empty()).collect(),
                _ => {}
            }
        }
        // Texts of strangers, shown in a window.
        for t in [&mut self.name, &mut self.author, &mut self.version] {
            *t = t.chars().filter(|c| !c.is_control()).take(100).collect();
        }
    }
}

/// The new file, with the values that the old one gives its variables.
fn keep(old: &str, new: &str) -> String {
    let mut had = vec![];
    each(old, |l, k| {
        if let Some(k) = k {
            had.push((k, l.split_once('=').map_or("", |l| l.1).to_string()));
        }
    });
    let mut out = String::new();
    each(new, |l, k| {
        let was = k.and_then(|k| had.iter().find(|h| h.0 == k));
        match (was, l.split_once('=')) {
            (Some((_, v)), Some((name, _))) => out.extend([name, "=", v]),
            _ => out.push_str(l),
        }
        out.push_str("\r\n");
    });
    out
}
/// Every line, and which variable it sets.
fn each(text: &str, mut f: impl FnMut(&str, Option<String>)) {
    let mut mine = false;
    for l in text.lines() {
        let t = l.trim();
        if t.starts_with('[') {
            mine = t.eq_ignore_ascii_case("[variables]");
        }
        let name = t.split_once('=').filter(|_| mine && !t.starts_with(';')).map(|(k, _)| k.trim().to_lowercase());
        f(l, name);
    }
}
/// A name that is not taken: `Name`, `Name 2`, and so on.
fn free(folder: &Path, name: &str) -> PathBuf {
    let first = folder.join(name);
    if !first.exists() {
        return first;
    }
    (2..).map(|n| folder.join(format!("{name} {n}"))).find(|p| !p.exists()).unwrap_or(first)
}
fn copy(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir_all(to)?;
    for f in fs::read_dir(from)? {
        let f = f?;
        // A link could lead anywhere.
        let kind = f.file_type()?;
        if kind.is_dir() {
            copy(&f.path(), &to.join(f.file_name()))?;
        } else if kind.is_file() {
            fs::copy(f.path(), to.join(f.file_name()))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use zip::write::SimpleFileOptions;

    struct Desk(PathBuf);
    impl Desk {
        fn new(name: &str) -> Self {
            let d = std::env::temp_dir().join(format!("skew-pack-{name}-{}", std::process::id()));
            fs::create_dir_all(&d).unwrap();
            Self(d)
        }
        fn pack(&self, files: &[(&str, &str)]) -> PathBuf {
            let path = self.0.join("a.rmskin");
            let mut z = zip::ZipWriter::new(File::create(&path).unwrap());
            for (name, text) in files {
                z.start_file(*name, SimpleFileOptions::default()).unwrap();
                z.write_all(text.as_bytes()).unwrap();
            }
            let mut f = z.finish().unwrap();
            let size = f.metadata().unwrap().len();
            f.write_all(&size.to_le_bytes()).unwrap();
            f.write_all(b"\0RMSKIN\0").unwrap();
            path
        }
        fn put(&self, files: &[(&str, &str)]) -> Result<Pack, Trouble> {
            Package::open(&self.pack(files))?.install(&self.0.join("skins"), &self.0.join("before"))
        }
        fn text(&self, f: &str) -> Option<String> {
            fs::read(self.0.join(f)).ok().map(|b| decode(&b))
        }
    }
    impl Drop for Desk {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    const ABOUT: &str = "[rmskin]\nName=Clock\nAuthor=Me\nVersion=2\nLoadType=Skin\nLoad=Clock\\Big\\Big.ini\n";

    #[test]
    fn a_package_is_unpacked() {
        let d = Desk::new("plain");
        let p = d
            .put(&[
                ("RMSKIN.ini", ABOUT),
                ("Skins/Clock/Big/Big.ini", "[Rainmeter]"),
                ("Skins/Clock/Small.ini", "[Rainmeter]"),
                ("Skins/Clock/@Resources/look.ini", "[Variables]"),
                ("Skins/Clock/@Resources/tool.EXE", "MZ"),
                ("Plugins/64bit/Own.dll", "MZ"),
                ("Layouts/All/Rainmeter.ini", ""),
            ])
            .unwrap();
        assert_eq!((p.name.as_str(), p.author.as_str(), p.version.as_str()), ("Clock", "Me", "2"));
        assert_eq!(p.skins, ["Clock\\Big\\Big.ini", "Clock\\Small.ini"]);
        assert_eq!(p.first.as_deref(), Some("Clock\\Big\\Big.ini"));
        assert_eq!((p.programs, p.folders), (2, vec!["Clock".to_string()]));
        assert_eq!(d.text("skins/Clock/Big/Big.ini").unwrap(), "[Rainmeter]");
        assert!(d.text("skins/Clock/@Resources/tool.EXE").is_none());
        assert_eq!(fs::read_dir(d.0.join("skins")).unwrap().count(), 1, "nothing is left of the unpacking");
    }
    #[test]
    fn a_new_version_keeps_the_values_and_the_old_folder() {
        let d = Desk::new("again");
        let about = format!("{ABOUT}VariableFiles=Clock\\my.inc | ..\\..\\x.inc\n");
        d.put(&[("RMSKIN.ini", &about), ("Skins/Clock/a.ini", "1"), ("Skins/Clock/gone.txt", ""), ("Skins/Clock/my.inc", "")]).unwrap();
        fs::write(d.0.join("skins/Clock/my.inc"), "[Variables]\nSize = 40\n;Ink=1\n[Other]\nMore=1").unwrap();
        let my = "[Variables]\r\nsize=10\r\nInk=2\r\n[Other]\r\nMore=5";
        d.put(&[("RMSKIN.ini", &about), ("Skins/Clock/a.ini", "2"), ("Skins/Clock/my.inc", my)]).unwrap();
        assert_eq!(d.text("skins/Clock/a.ini").unwrap(), "2");
        assert_eq!(d.text("skins/Clock/my.inc").unwrap(), "[Variables]\r\nsize= 40\r\nInk=2\r\n[Other]\r\nMore=5\r\n");
        assert!(d.text("skins/Clock/gone.txt").is_none());
        assert_eq!(d.text("before/Clock/a.ini").unwrap(), "1");
        d.put(&[("RMSKIN.ini", &format!("{ABOUT}MergeSkins=1")), ("Skins/Clock/b.ini", "3")]).unwrap();
        assert_eq!((d.text("skins/Clock/a.ini").unwrap(), d.text("skins/Clock/b.ini").unwrap()), ("2".into(), "3".into()));
        assert_eq!(d.text("before/Clock 2/a.ini").unwrap(), "2");
    }
    #[test]
    fn nothing_leads_outside() {
        let d = Desk::new("outside");
        for name in ["Skins/../../x.ini", "/x/x.ini", "Skins/C:/x.ini", "Skins/a/x.ini:y", "Skins/a/nul.ini", "Skins\\..\\..\\x.ini"] {
            let r = d.put(&[("RMSKIN.ini", ABOUT), ("Skins/a/a.ini", ""), (name, "")]);
            assert_eq!(r, Err(Trouble::Outside), "{name}");
        }
        assert!(!d.0.join("skins").exists());
        assert!(parts("Skins/COM1/x").is_none() && parts("Skins/Comic/x").is_some() && parts("a./b").is_none());
    }
    #[test]
    fn what_is_no_package_is_told() {
        let d = Desk::new("broken");
        assert_eq!(d.put(&[("RMSKIN.ini", ABOUT), ("Layouts/a/b.ini", "")]), Err(Trouble::Empty));
        fs::write(d.0.join("b"), "not a zip").unwrap();
        assert_eq!(Package::open(&d.0.join("b")).err(), Some(Trouble::Broken));
        assert!(matches!(Package::open(&d.0.join("c")).err(), Some(Trouble::Disk(_))));
        // A plain zip file with the folder of a skin will do too.
        assert_eq!(d.put(&[("Clock/a.ini", ""), ("readme.txt", "")]).unwrap().skins, ["Clock\\a.ini"]);
        // One that was cut or changed on its way leaves nothing behind.
        let p = d.pack(&[("Clock/a.ini", "some words that are here")]);
        let mut b = fs::read(&p).unwrap();
        let at = b.windows(5).position(|w| w == b"a.ini").unwrap() + 7;
        b[at] ^= 0xFF;
        fs::write(&p, b).unwrap();
        let r = Package::open(&p).and_then(|p| p.install(&d.0.join("other"), &d.0.join("before")));
        assert_eq!(r, Err(Trouble::Broken));
        assert_eq!(fs::read_dir(d.0.join("other")).unwrap().count(), 0);
    }
}
