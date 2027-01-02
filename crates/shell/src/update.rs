//! Updating. The setup of the new version is fetched, checked and unpacked, and the program in it is tried before anything is replaced. The old file
//! stays next to it, and that old program watches over the first seconds of the new one: if it does not
//! start, everything goes back to how it was.
use crate::jobs::{Link, Msg};
use crate::{explorer, guard, win};
use skew_core::i18n::tr;
use skew_core::release::{self, Memory, Release, Version, REPO};
use skew_core::store;
use skew_platform::util::thread;
use skew_platform::web;
use std::io::Write;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows::Win32::System::Threading::{CREATE_NEW_PROCESS_GROUP, CREATE_NO_WINDOW, DETACHED_PROCESS};

/// What came of looking for a new version.
pub enum Answer {
    Newest(Release),
    /// There is no release, or none this program could use.
    Nothing,
    Silence,
}

/// What is remembered between two runs.
pub fn memory_file() -> PathBuf {
    crate::app::file("update.json")
}
fn exe() -> PathBuf {
    std::env::current_exe().unwrap_or_default()
}
/// The files next to the program that updating needs: the one to come and the one before.
fn new(exe: &Path) -> PathBuf {
    exe.with_extension("new.exe")
}
fn old(exe: &Path) -> PathBuf {
    exe.with_extension("old.exe")
}
/// Where a setup is unpacked: on the same disk, so that what is in it only has to be renamed.
fn room(exe: &Path) -> PathBuf {
    exe.with_file_name("skew.update")
}
/// Some time after the start, when it is clear that this version stays: the file explorer that came with it
/// takes its place, and what is left of the update goes.
pub fn settle() {
    thread("update", || {
        let exe = exe();
        // Whoever looks for viruses, or translates programs for another processor, can hold a file for a while.
        for wait in [0, 2, 5, 10, 20, 30, 60, 120] {
            std::thread::sleep(Duration::from_secs(wait));
            let next = ROOM.lock().unwrap_or_else(|e| e.into_inner());
            if *next {
                return;
            }
            match explorer::take(&room(&exe), &exe) {
                Ok(new) => {
                    if new {
                        crate::install::refresh();
                    }
                    let _ = std::fs::remove_file(trouble());
                    return clean_beside(&exe);
                }
                Err(e) => drop(std::fs::write(trouble(), format!("{}: {e}\n", explorer::beside(&exe).display()))),
            }
        }
        // It stays where it was unpacked, and the next start tries again.
    });
}
/// Keep the file explorer ready, or no longer, as the switch says. Not while the one of an update is still to be put in its
/// place, or the one before it still runs: that one knows nothing of it.
pub fn explorer_ready(after: Duration) {
    thread("explorer-ready", move || {
        std::thread::sleep(after);
        let exe = exe();
        while room(&exe).exists() || explorer::before(&explorer::beside(&exe)).exists() {
            std::thread::sleep(Duration::from_secs(5));
            let _ = std::fs::remove_file(explorer::before(&explorer::beside(&exe)));
        }
        skew_files::ready();
    });
}
/// Why the file explorer could not be replaced, for whoever looks into it.
fn trouble() -> PathBuf {
    crate::app::file("update.txt")
}
pub fn clean_beside(exe: &Path) {
    for f in [new(exe), old(exe), explorer::before(&explorer::beside(exe))] {
        let _ = std::fs::remove_file(f);
    }
    let _ = std::fs::remove_dir_all(room(exe));
}

/// GitHub shows a private repository only to those who have signed in, and `gh` has, if it is there.
/// Skew itself never sees a password or a token.
fn gh(args: &[&str]) -> Option<Vec<u8>> {
    let out = Command::new("gh").arg("api").args(args).stdin(Stdio::null()).stderr(Stdio::null()).creation_flags(CREATE_NO_WINDOW.0).output().ok()?;
    out.status.success().then_some(out.stdout)
}

pub fn look(link: &Link) {
    let link = link.clone();
    thread("update", move || {
        let path = format!("repos/{REPO}/releases/latest");
        let text = match web::get(&format!("https://api.github.com/{path}")) {
            Err(e) if web::missing(&e) => Ok(gh(&[&path]).map(|b| String::from_utf8_lossy(&b).into_owned())),
            r => r.map(Some),
        };
        link.send(Msg::Release(match text {
            Ok(t) => t.and_then(|t| release::read(&t)).map_or(Answer::Nothing, Answer::Newest),
            Err(_) => Answer::Silence,
        }));
    });
}

/// Only one at a time writes to the folder a setup is unpacked to, or deletes it. `true`: what is in it is for the
/// next version, which is about to start.
static ROOM: Mutex<bool> = Mutex::new(false);

/// Fetch the setup, unpack it and put the program in it in place. When that has worked, this program only has to end.
pub fn fetch(link: &Link, r: Release, trial: bool) {
    let link = link.clone();
    thread("update", move || {
        let mut next = ROOM.lock().unwrap_or_else(|e| e.into_inner());
        let (exe, room) = (exe(), room(&exe()));
        let done = bring(&link, &r, &room).and_then(|_| replace(&exe, &room.join("skew.exe"), &r, trial));
        *next = done.is_ok();
        if done.is_err() {
            let _ = std::fs::remove_dir_all(&room);
        }
        link.send(Msg::Updated(done));
    });
}
fn cannot_write(e: impl std::fmt::Display) -> String {
    format!("{} {e}", tr("Skew cannot change its own file:"))
}
/// Afterwards `room` holds both programs of that version.
fn bring(link: &Link, r: &Release, room: &Path) -> Result<(), String> {
    let _ = std::fs::remove_dir_all(room);
    // A folder that belongs to administrators, for example.
    std::fs::create_dir_all(room).map_err(cannot_write)?;
    let setup = room.join("Skew-Setup.exe");
    let mut told = 0;
    let mut part = |n: u64| {
        let p = (n * 100 / r.size.max(1)).min(100);
        if p >= told + 2 {
            told = p;
            link.send(Msg::Fetched(p as f32 / 100.0));
        }
    };
    let mut file = std::fs::File::create(&setup).map_err(cannot_write)?;
    let mut n = 0;
    let there = web::stream(&r.url, |b| {
        n += b.len() as u64;
        file.write_all(b)?;
        part(n);
        Ok(n <= r.size)
    });
    match there {
        Err(e) if web::missing(&e) => {
            let path = r.api.strip_prefix("https://api.github.com/").unwrap_or(&r.api);
            let b = gh(&["-H", "Accept: application/octet-stream", path]).ok_or(e.message())?;
            file.write_all(&b).map_err(cannot_write)?;
        }
        r => r.map_err(|e| e.message())?,
    }
    drop(file);
    if explorer::sum(&setup).as_deref() != Some(&r.sum) {
        return Err(tr("What arrived is not what was published").into());
    }
    unpack(&setup, room);
    let _ = std::fs::remove_file(setup);
    Ok(())
}
/// The setup only puts its files there and does nothing else. What came of it shows in the files.
fn unpack(setup: &Path, room: &Path) {
    let mut c = Command::new(setup);
    c.raw_arg(format!("/S /UNPACK=\"{}\"", room.display()));
    if let Ok(mut p) = c.spawn() {
        // Whoever looks for viruses reads all of it first.
        if wait(&mut p, Duration::from_secs(180)).is_none() {
            let _ = p.kill();
        }
    }
}

fn replace(exe: &Path, next: &Path, r: &Release, trial: bool) -> Result<(), String> {
    let (new, old) = (new(exe), old(exe));
    if says(next).as_deref() != Some(&format!("{} {}", skew_core::APP, r.version)) {
        return Err(tr("The new version does not start on this computer").into());
    }
    // On the disk for good, before the one that works is taken away.
    let _ = std::fs::File::options().write(true).open(next).and_then(|f| f.sync_all());
    make_room(&old, Duration::from_secs(30));
    // Windows lets a program that is running be renamed, but not overwritten.
    let swapped = std::fs::rename(exe, &old).and_then(|_| std::fs::rename(next, exe).inspect_err(|_| drop(std::fs::rename(&old, exe))));
    swapped.map_err(cannot_write)?;
    let mut c = Command::new(&old);
    c.args(["--handover", &std::process::id().to_string(), &r.version.to_string()]).args(trial.then_some("--try"));
    c.creation_flags(CREATE_NEW_PROCESS_GROUP.0 | DETACHED_PROCESS.0).spawn().map(drop).map_err(|e| {
        let _ = std::fs::rename(exe, &new);
        let _ = std::fs::rename(&old, exe);
        e.to_string()
    })
}
/// Right after an update the program before it still watches over this one, and Windows keeps the file of whatever is running.
fn make_room(old: &Path, time: Duration) {
    let since = Instant::now();
    while std::fs::remove_file(old).is_err() && old.exists() && since.elapsed() < time {
        std::thread::sleep(Duration::from_millis(200));
    }
}
/// What a program answers to `--version`, if it does so within a moment.
pub fn says(exe: &Path) -> Option<String> {
    let mut p = Command::new(exe).arg("--version").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).creation_flags(CREATE_NO_WINDOW.0).spawn().ok()?;
    // Whoever looks for viruses wants to see a new program first, and may take a while.
    let end = wait(&mut p, Duration::from_secs(20));
    if end.is_none() {
        let _ = p.kill();
    }
    let out = p.wait_with_output().ok()?;
    end.filter(|ok| *ok).map(|_| String::from_utf8_lossy(&out.stdout).trim().to_string())
}
/// Whether another file runs that is an older Skew. Opening a newer one means that one, not the settings of the old.
pub fn older_runs() -> Option<u32> {
    let pid = win::running()?;
    let path = Some(PathBuf::from(skew_platform::util::process_path(pid)?)).filter(|p| *p != exe())?;
    let version = Version::parse(says(&path)?.strip_prefix(skew_core::APP)?)?;
    (version < Version::own()).then_some(pid)
}
/// `Some(true)`: it has ended well. `None`: it is still running after that time.
fn wait(p: &mut Child, time: Duration) -> Option<bool> {
    let since = Instant::now();
    loop {
        if let Ok(Some(s)) = p.try_wait() {
            return Some(s.success());
        }
        if since.elapsed() > time {
            return None;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// The old program, started under its new name: wait for the running copy to end, start the new one,
/// and take its place again if it ends badly or never gets anywhere.
pub fn hand_over(pid: u32, version: &str, args: &[String]) {
    if !guard::ended(pid, Duration::from_secs(20)) {
        skew_platform::wins::end(pid);
    }
    let me = exe();
    // skew.old.exe → skew.exe
    let exe = me.with_extension("").with_extension("exe");
    if exe == me {
        return;
    }
    let start = || Command::new(&exe).args(args).creation_flags(CREATE_NEW_PROCESS_GROUP.0 | DETACHED_PROCESS.0).spawn();
    let ok = start().is_ok_and(|mut p| match wait(&mut p, Duration::from_secs(20)) {
        // Somebody may have closed it already.
        Some(ok) => ok,
        None if win::there() => true,
        None => {
            let _ = p.kill();
            false
        }
    });
    if ok {
        return;
    }
    // Its guard may still be busy with the taskbar, so the file can be renamed but not deleted.
    let _ = std::fs::remove_file(new(&exe));
    if std::fs::rename(&exe, new(&exe)).and_then(|_| std::fs::rename(&me, &exe)).is_ok() {
        let mut m: Memory = store::load(&memory_file());
        m.failed = version.into();
        let _ = store::save(&memory_file(), &m);
    }
    let _ = start();
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_of_the_files() {
        let exe = Path::new(r"C:\Some.folder\skew.exe");
        assert_eq!(new(exe), Path::new(r"C:\Some.folder\skew.new.exe"));
        assert_eq!(old(exe).with_extension("").with_extension("exe"), exe);
    }
    /// Two updates in a row: the second one waits for the watch of the first to end.
    #[test]
    fn waits_for_a_file_in_use() {
        use std::os::windows::fs::OpenOptionsExt;
        let old = std::env::temp_dir().join(format!("skew-room-{}.exe", std::process::id()));
        std::fs::write(&old, "the one before").unwrap();
        let held = std::fs::OpenOptions::new().read(true).share_mode(0).open(&old).unwrap();
        make_room(&old, Duration::from_millis(100));
        assert!(old.exists());
        let t = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            drop(held);
        });
        make_room(&old, Duration::from_secs(20));
        assert!(!old.exists());
        t.join().unwrap();
    }
    /// Something that is not the program must leave the running one alone.
    #[test]
    fn a_wrong_file_changes_nothing() {
        let dir = std::env::temp_dir().join(format!("skew-update-{}", std::process::id()));
        std::fs::create_dir_all(room(&dir.join("skew.exe"))).unwrap();
        let exe = dir.join("skew.exe");
        std::fs::write(&exe, "the old one").unwrap();
        let r = Release { version: release::Version(9, 9, 9), notes: vec![], url: String::new(), api: String::new(), size: 0, sum: String::new(), page: String::new() };
        let next = room(&exe).join("skew.exe");
        assert!(replace(&exe, &next, &r, false).is_err(), "nothing was in the setup");
        std::fs::write(&next, "not a program").unwrap();
        assert!(replace(&exe, &next, &r, false).is_err());
        clean_beside(&exe);
        assert_eq!(std::fs::read_to_string(&exe).unwrap(), "the old one");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
