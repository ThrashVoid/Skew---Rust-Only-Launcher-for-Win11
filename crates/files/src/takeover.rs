//! Folders open in Skew instead of File Explorer, for this user only, and all of it can be taken back.
//!
//! What is changed are a few entries in the user's own part of the registry. Before the first change everything that
//! was there is written to `explorer.json`; as long as that file exists there is something to give back. Every key
//! made for it is of the kind that Windows forgets when the user signs out. So even if Skew is deleted by hand,
//! File Explorer is back after the next sign-in.
//!
//! The entries are only there while Skew runs: when it ends, in whatever way, folders open in File Explorer again.
//! `folders.on` remembers that the switch is on, and the next start puts the entries in place again.
//! Whatever carries our name is taken away with them, whether it is written down or not.
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// The part of the registry that is needed, so that the rules can be tried without one.
pub trait Registry {
    /// The empty name is the default value of a key.
    fn get(&self, key: &str, name: &str) -> Option<String>;
    fn set(&mut self, key: &str, name: &str, value: &str) -> Result<(), String>;
    fn unset(&mut self, key: &str, name: &str);
    fn exists(&self, key: &str) -> bool;
    /// Only if nothing is in it.
    fn drop_empty(&mut self, key: &str);
}

/// What was there before, value by value in the order they were changed.
#[derive(Serialize, Deserialize, Default, Debug, PartialEq)]
struct Note {
    values: Vec<Was>,
    /// Keys that were not there at all, the outer ones first.
    keys: Vec<String>,
}
#[derive(Serialize, Deserialize, Debug, PartialEq)]
struct Was {
    key: String,
    name: String,
    ours: String,
    before: Option<String>,
}

const VERB: &str = "skewfiles";
/// What Win+E and the shortcut called File Explorer open.
const NEW_WINDOW: &str = r"CLSID\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}\shell\opennewwindow\command";

/// What opens in Skew, and what it is told to show. Folders, drives, and the archives that Windows itself opens as
/// folders: `.zip`, and `.7z`, `.rar`, `.tar` and the like. Whoever has given those to another program keeps it, as they
/// are of another kind then.
/// The last two are This PC and the Recycle Bin.
const CLASSES: [(&str, &str); 6] = [
    ("Directory", "%1"),
    ("Drive", "%1"),
    ("CompressedFolder", "%1"),
    ("ArchiveFolder", "%1"),
    (r"CLSID\{20D04FE0-3AEA-1069-A2D8-08002B30309D}", "shell:MyComputerFolder"),
    (r"CLSID\{645FF040-5081-101B-9F08-00AA002F954E}", "shell:RecycleBinFolder"),
];

fn wanted(exe: &Path) -> Vec<(String, &'static str, String)> {
    let exe = exe.display();
    let mut v = vec![];
    // First what the entry does, and only then that it is the one to use.
    for (class, what) in CLASSES {
        v.push((format!(r"{class}\shell\{VERB}\command"), "", format!("\"{exe}\" --files \"{what}\"")));
        v.push((format!(r"{class}\shell\{VERB}"), "", skew_core::i18n::tr("Open in Skew").to_string()));
        v.push((format!(r"{class}\shell"), "", VERB.into()));
    }
    v.push((NEW_WINDOW.into(), "", format!("\"{exe}\" --files")));
    // Empty, or Windows would hand the request to Explorer in another way.
    v.push((NEW_WINDOW.into(), "DelegateExecute", String::new()));
    v
}
/// `a\b\c` and what is around it, outermost first.
fn around(key: &str) -> impl Iterator<Item = &str> {
    key.match_indices('\\').map(|(i, _)| &key[..i]).chain([key])
}

fn file(dir: &Path) -> PathBuf {
    dir.join("explorer.json")
}
fn note(dir: &Path) -> Option<Note> {
    serde_json::from_slice(&std::fs::read(file(dir)).ok()?).ok()
}
fn mark(dir: &Path) -> PathBuf {
    dir.join("folders.on")
}
/// Whether it is switched on. The entries themselves are missing while Skew does not run.
/// Version 0.1.0 had only the note.
pub fn is_on(dir: &Path) -> bool {
    mark(dir).exists() || file(dir).exists()
}
/// Whether the switch has been turned on once by itself.
fn once(dir: &Path) -> PathBuf {
    dir.join("folders.once")
}
/// It is on from the beginning. Whoever turns it off keeps it off, so this happens only once.
fn begin(dir: &Path) {
    if !once(dir).exists() && std::fs::write(once(dir), "").is_ok() {
        let _ = std::fs::write(mark(dir), "");
    }
}
/// The switch.
pub fn switch(r: &mut dyn Registry, dir: &Path, exe: &Path, on: bool) -> Result<(), String> {
    if on {
        turn_on(r, dir, exe)?;
        return std::fs::write(mark(dir), "").map_err(|e| {
            turn_off(r, dir);
            e.to_string()
        });
    }
    let _ = std::fs::remove_file(mark(dir));
    turn_off(r, dir);
    Ok(())
}

pub fn turn_on(r: &mut dyn Registry, dir: &Path, exe: &Path) -> Result<(), String> {
    // Start from how it was, or the note would remember ourselves.
    turn_off(r, dir);
    let want = wanted(exe);
    let mut n = Note::default();
    for (key, name, ours) in &want {
        for k in around(key) {
            if !r.exists(k) && !n.keys.iter().any(|x| x == k) {
                n.keys.push(k.into());
            }
        }
        n.values.push(Was { key: key.clone(), name: name.to_string(), ours: ours.clone(), before: r.get(key, name) });
    }
    let text = serde_json::to_vec_pretty(&n).map_err(|e| e.to_string())?;
    skew_core::store::write_atomic(&file(dir), &text).map_err(|e| e.to_string())?;
    for (key, name, ours) in &want {
        if let Err(e) = r.set(key, name, ours) {
            turn_off(r, dir);
            return Err(e);
        }
    }
    Ok(())
}
/// Safe at any time, also twice or halfway through. Says whether there was anything to take away.
pub fn turn_off(r: &mut dyn Registry, dir: &Path) -> bool {
    let noted = file(dir).exists();
    let known = noted && take_back(r, &note(dir).unwrap_or_default());
    // The note can be damaged or gone, or hold ourselves as what was there before.
    let ours = ours_in(r);
    let left = take_back(r, &ours);
    let _ = std::fs::remove_file(file(dir));
    noted || known || left
}
fn take_back(r: &mut dyn Registry, n: &Note) -> bool {
    for w in n.values.iter().rev() {
        // Whoever has changed it since then knows better.
        if r.get(&w.key, &w.name).as_ref() == Some(&w.ours) {
            match &w.before {
                Some(b) => {
                    let _ = r.set(&w.key, &w.name, b);
                }
                None => r.unset(&w.key, &w.name),
            }
        }
    }
    for k in n.keys.iter().rev() {
        r.drop_empty(k);
    }
    !n.values.is_empty()
}
/// What is certainly ours, told by its name.
fn ours_in(r: &dyn Registry) -> Note {
    let window = r.get(NEW_WINDOW, "");
    let ours = |key: &str, name: &str, v: &str| {
        if key.ends_with("\\shell") {
            v == VERB
        } else if name == "DelegateExecute" {
            // Belongs to the command beside it, which may be somebody else's.
            v.is_empty() && window.as_ref().is_none_or(|w| w.ends_with("\" --files"))
        } else {
            key.contains(VERB) || v.ends_with("\" --files")
        }
    };
    let mut n = Note::default();
    for (key, name, _) in wanted(Path::new("")) {
        if let Some(v) = r.get(&key, name).filter(|v| ours(&key, name, v)) {
            for k in around(&key) {
                if !n.keys.iter().any(|x| x == k) {
                    n.keys.push(k.into());
                }
            }
            n.values.push(Was { key, name: name.into(), ours: v, before: None });
        }
    }
    n
}

/// The path in what Windows passes on. `"C:\"` arrives as `C:"`, because the backslash protects the quote.
pub fn target(arg: &str) -> PathBuf {
    PathBuf::from(match arg.strip_suffix('"') {
        Some(a) => format!("{a}\\"),
        None if arg.len() == 2 && arg.ends_with(':') => format!("{arg}\\"),
        None => arg.into(),
    })
}

#[cfg(windows)]
mod real {
    use super::Registry;
    use skew_platform::{apps, disk, util};
    use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
    use std::sync::Mutex;
    use windows::Win32::System::Registry::HKEY_CURRENT_USER as USER;

    pub struct User;
    fn at(key: &str) -> String {
        format!(r"Software\Classes\{key}")
    }
    impl Registry for User {
        fn get(&self, key: &str, name: &str) -> Option<String> {
            util::reg_text(USER, &at(key), name)
        }
        fn set(&mut self, key: &str, name: &str, value: &str) -> Result<(), String> {
            util::reg_set_for_now(USER, &at(key), name, value).map_err(|e| e.message())
        }
        fn unset(&mut self, key: &str, name: &str) {
            util::reg_delete(USER, &at(key), name);
        }
        fn exists(&self, key: &str) -> bool {
            util::reg_exists(USER, &at(key))
        }
        fn drop_empty(&mut self, key: &str) {
            util::reg_delete_empty(USER, &at(key));
        }
    }
    /// A start and the switch must not write at the same time: one would take the other's entries for those of Windows.
    static ONE: Mutex<()> = Mutex::new(());

    fn change(on: bool) -> Result<(), String> {
        let exe = std::env::current_exe().and_then(|exe| match on {
            // Entries that lead nowhere are worse than none.
            true => exe.metadata().map(|_| exe),
            false => Ok(exe),
        });
        let r = exe.map_err(|e| e.to_string()).and_then(|exe| super::switch(&mut User, &util::data_dir(), &exe, on));
        disk::kinds_changed();
        r
    }
    /// The switch in the settings.
    pub fn set(on: bool) -> Result<(), String> {
        let _one = ONE.lock();
        change(on)
    }
    pub fn on() -> bool {
        super::is_on(&util::data_dir())
    }
    /// At the start, before anything asks whether it is on. Not without the file explorer that is to show the folders.
    pub fn first() {
        if crate::ready::exe().is_some() {
            super::begin(&util::data_dir());
        }
    }
    /// Skew is removed. Should it ever come back, it begins as it did the first time.
    pub fn forget() {
        give_back();
        let _ = std::fs::remove_file(super::once(&util::data_dir()));
    }
    /// For `--restore` and for removing Skew. Also finds what nothing remembers any more.
    pub fn give_back() {
        let _ = set(false);
    }
    /// Skew ends: folders open in File Explorer until it runs again.
    pub fn pause() {
        let _one = ONE.lock();
        let dir = util::data_dir();
        if on() {
            // Version 0.1.0 had no mark yet.
            let _ = std::fs::write(super::mark(&dir), "");
        }
        if super::turn_off(&mut User, &dir) {
            disk::kinds_changed();
        }
    }
    /// Windows lets a program that runs be moved away or renamed. Then no folder would open at all, so they go back to
    /// Explorer until the file is there again. Does not return.
    pub fn watch() {
        let Ok(exe) = std::env::current_exe() else { return };
        let Some(dir) = exe.parent().map(std::path::Path::to_path_buf) else { return };
        let there = AtomicBool::new(true);
        apps::watch_folder(&dir, move || {
            // An update puts another file in its place at once.
            std::thread::sleep(std::time::Duration::from_secs(2));
            let now = exe.exists();
            if there.swap(now, SeqCst) != now {
                if now {
                    resume();
                } else {
                    pause();
                }
            }
        });
    }
    /// Skew starts: put the entries in place again, or take away what is left of them if the switch is off.
    pub fn resume() {
        let _one = ONE.lock();
        if on() {
            let _ = change(true);
        } else if super::turn_off(&mut User, &util::data_dir()) {
            disk::kinds_changed();
        }
    }
}
#[cfg(windows)]
pub use real::*;

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{BTreeMap, BTreeSet};

    #[derive(Default, Clone, PartialEq, Debug)]
    struct Fake {
        keys: BTreeSet<String>,
        values: BTreeMap<(String, String), String>,
        /// Refuses the change with this number.
        refuse: Option<usize>,
        changes: usize,
    }
    impl Registry for Fake {
        fn get(&self, key: &str, name: &str) -> Option<String> {
            self.values.get(&(key.into(), name.into())).cloned()
        }
        fn set(&mut self, key: &str, name: &str, value: &str) -> Result<(), String> {
            self.changes += 1;
            if self.refuse == Some(self.changes) {
                return Err("no".into());
            }
            self.keys.extend(around(key).map(String::from));
            self.values.insert((key.into(), name.into()), value.into());
            Ok(())
        }
        fn unset(&mut self, key: &str, name: &str) {
            self.values.remove(&(key.into(), name.into()));
        }
        fn exists(&self, key: &str) -> bool {
            self.keys.contains(key)
        }
        fn drop_empty(&mut self, key: &str) {
            let inside = format!("{key}\\");
            if !self.keys.iter().any(|k| k.starts_with(&inside)) && !self.values.keys().any(|k| k.0 == key) {
                self.keys.remove(key);
            }
        }
    }
    struct Dir(PathBuf);
    impl Dir {
        fn new(name: &str) -> Dir {
            let d = std::env::temp_dir().join(format!("skew-takeover-{}-{name}", std::process::id()));
            std::fs::create_dir_all(&d).unwrap();
            Dir(d)
        }
    }
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    /// Somebody who uses another file manager already.
    fn other() -> Fake {
        let mut r = Fake::default();
        r.set(r"Directory\shell", "", "other").unwrap();
        r.set(r"Directory\shell\other\command", "", "other.exe").unwrap();
        r.set(r"Drive\shell\find", "", "x").unwrap();
        r.changes = 0;
        r
    }
    fn same(a: &Fake, b: &Fake) {
        assert_eq!((&a.keys, &a.values), (&b.keys, &b.values));
    }
    const EXE: &str = r"C:\Apps\skew.exe";

    #[test]
    fn on_and_off_leaves_nothing() {
        for (i, before) in [Fake::default(), other()].into_iter().enumerate() {
            let d = Dir::new(&format!("off{i}"));
            let mut r = before.clone();
            turn_on(&mut r, &d.0, Path::new(EXE)).unwrap();
            assert!(is_on(&d.0));
            assert_eq!(r.get(r"Directory\shell", "").as_deref(), Some(VERB));
            for (class, what) in CLASSES {
                assert_eq!(r.get(&format!(r"{class}\shell\skewfiles\command"), "").unwrap(), format!(r#""C:\Apps\skew.exe" --files "{what}""#));
            }
            // Again, from another place, as after an update.
            turn_on(&mut r, &d.0, Path::new(r"D:\skew.exe")).unwrap();
            turn_off(&mut r, &d.0);
            same(&r, &before);
            assert!(!is_on(&d.0));
            turn_off(&mut r, &d.0);
            same(&r, &before);
        }
    }
    #[test]
    fn a_refusal_at_any_point_leaves_nothing() {
        let d = Dir::new("refusal");
        for n in 1..=wanted(Path::new(EXE)).len() {
            let before = other();
            let mut r = Fake { refuse: Some(n), ..before.clone() };
            assert!(turn_on(&mut r, &d.0, Path::new(EXE)).is_err());
            same(&r, &before);
            assert!(!is_on(&d.0));
        }
    }
    #[test]
    fn a_crash_at_any_point_can_be_taken_back() {
        for (key, _, _) in wanted(Path::new(EXE)) {
            let d = Dir::new("crash");
            let before = other();
            let mut r = before.clone();
            turn_on(&mut r, &d.0, Path::new(EXE)).unwrap();
            // As if the program had ended before it got to this key.
            let missing: Vec<_> = r.values.keys().filter(|k| k.0 == key && !before.values.contains_key(*k)).cloned().collect();
            missing.iter().for_each(|k| drop(r.values.remove(k)));
            turn_off(&mut r, &d.0);
            same(&r, &before);
        }
    }
    #[test]
    fn signing_out_forgets_it_and_the_next_start_brings_it_back() {
        let d = Dir::new("sign-out");
        let before = other();
        let mut r = before.clone();
        turn_on(&mut r, &d.0, Path::new(EXE)).unwrap();
        // Windows drops the keys that were made for now. A value in a key of somebody else stays.
        r.keys.clone_from(&before.keys);
        r.values.retain(|k, _| before.keys.contains(&k.0));
        turn_on(&mut r, &d.0, Path::new(EXE)).unwrap();
        turn_off(&mut r, &d.0);
        same(&r, &before);
    }
    #[test]
    fn what_somebody_changed_since_stays() {
        let d = Dir::new("since");
        let mut r = Fake::default();
        turn_on(&mut r, &d.0, Path::new(EXE)).unwrap();
        r.set(r"Directory\shell", "", "newer").unwrap();
        turn_off(&mut r, &d.0);
        assert_eq!(r.values.len(), 1);
        assert_eq!(r.get(r"Directory\shell", "").as_deref(), Some("newer"));
    }
    #[test]
    fn a_damaged_note_is_no_dead_end() {
        let d = Dir::new("damaged");
        let mut r = Fake::default();
        turn_on(&mut r, &d.0, Path::new(EXE)).unwrap();
        std::fs::write(file(&d.0), "{ half").unwrap();
        turn_off(&mut r, &d.0);
        same(&r, &Fake::default());
        assert!(!is_on(&d.0));
    }
    #[test]
    fn entries_that_nothing_remembers_are_found() {
        for before in [Fake::default(), other()] {
            let d = Dir::new("forgotten");
            let mut r = before.clone();
            switch(&mut r, &d.0, Path::new(EXE), true).unwrap();
            std::fs::remove_file(file(&d.0)).unwrap();
            // Switched on once more, our own entries are not what was there before.
            switch(&mut r, &d.0, Path::new(EXE), true).unwrap();
            assert!(note(&d.0).unwrap().values.iter().all(|w| w.before.as_deref() != Some(VERB)));
            std::fs::remove_file(file(&d.0)).unwrap();
            switch(&mut r, &d.0, Path::new(EXE), false).unwrap();
            assert!(!is_on(&d.0));
            assert_ne!(r.get(r"Directory\shell", "").as_deref(), Some(VERB));
            assert!(!r.keys.iter().any(|k| k.contains(VERB)), "{:?}", r.keys);
            assert!(!r.values.keys().any(|k| k.0 == NEW_WINDOW));
        }
    }
    #[test]
    fn a_note_that_holds_ourselves_is_no_dead_end() {
        let d = Dir::new("ourselves");
        let mut r = Fake::default();
        turn_on(&mut r, &d.0, Path::new(EXE)).unwrap();
        let mut n = note(&d.0).unwrap();
        n.keys.clear();
        n.values.iter_mut().for_each(|w| w.before = Some(w.ours.clone()));
        std::fs::write(file(&d.0), serde_json::to_vec(&n).unwrap()).unwrap();
        turn_off(&mut r, &d.0);
        same(&r, &Fake::default());
    }
    #[test]
    fn an_end_keeps_the_switch_but_not_the_entries() {
        let d = Dir::new("end");
        let before = other();
        let mut r = before.clone();
        switch(&mut r, &d.0, Path::new(EXE), true).unwrap();
        assert!(turn_off(&mut r, &d.0));
        same(&r, &before);
        assert!(is_on(&d.0));
        assert!(!turn_off(&mut r, &d.0));
        switch(&mut r, &d.0, Path::new(EXE), false).unwrap();
        assert!(!is_on(&d.0));
    }
    #[test]
    fn it_begins_switched_on_and_stays_off_once_somebody_turns_it_off() {
        let d = Dir::new("begin");
        begin(&d.0);
        assert!(is_on(&d.0));
        switch(&mut Fake::default(), &d.0, Path::new(EXE), false).unwrap();
        begin(&d.0);
        assert!(!is_on(&d.0));
    }
    #[test]
    fn another_file_manager_on_win_e_stays() {
        let d = Dir::new("another");
        let mut before = Fake::default();
        before.set(NEW_WINDOW, "", "other.exe").unwrap();
        before.set(NEW_WINDOW, "DelegateExecute", "").unwrap();
        let mut r = before.clone();
        turn_off(&mut r, &d.0);
        same(&r, &before);
    }
    #[test]
    fn what_windows_passes_on() {
        assert_eq!(target(r"C:\Users"), Path::new(r"C:\Users"));
        assert_eq!(target("C:\""), Path::new(r"C:\"));
        assert_eq!(target("D:"), Path::new(r"D:\"));
    }
}
