//! The file explorer is a program of its own, `skewfiles.exe` beside `skew.exe`. The setup brings both. An update inside Skew
//! replaces only `skew.exe`, which then fetches the explorer that belongs to it: its checksum is built in, so nothing else
//! is ever put in place. Until it is there the one before goes on working, or the small file manager in `skew.exe`.
use crate::update::says;
use skew_core::release::{Version, REPO};
use skew_platform::util::{self, Sum};
use skew_platform::web;
use std::io::{Read, Write};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;
use windows::Win32::System::Threading::CREATE_NO_WINDOW;

/// Of the file this program was built with. Whoever builds only `skew.exe` has none, and nothing is fetched.
const SUM: Option<&str> = option_env!("SKEW_FILES_SUM");
/// Nothing it has a reason to be bigger than.
const LARGEST: u64 = 160 << 20;

/// Where it lies for the Skew at `skew`.
pub fn beside(skew: &Path) -> PathBuf {
    skew.with_file_name("skewfiles.exe")
}
/// The one to come and the one before.
pub fn rest(file: &Path) -> [PathBuf; 2] {
    [file.with_extension("new.exe"), file.with_extension("old.exe")]
}
/// Ask every copy of it that runs to end. It does not while it copies files, and says so after some seconds.
pub fn quit(file: &Path) -> bool {
    !file.exists() || Command::new(file).arg("--quit").creation_flags(CREATE_NO_WINDOW.0).status().is_ok_and(|s| s.success())
}
/// So that another can be written in its place. Windows lets a program that is running be renamed.
pub fn make_room(file: &Path) -> std::io::Result<()> {
    if !file.exists() || std::fs::remove_file(file).is_ok() {
        return Ok(());
    }
    let [_, old] = rest(file);
    let _ = std::fs::remove_file(&old);
    std::fs::rename(file, &old)
}

fn sum(file: &Path) -> Option<String> {
    let (mut f, mut s, mut b) = (std::fs::File::open(file).ok()?, Sum::new().ok()?, vec![0u8; 1 << 16]);
    loop {
        match f.read(&mut b).ok()? {
            0 => return s.end().ok(),
            n => s.add(&b[..n]).ok()?,
        }
    }
}
/// What is written down once a file has been found to be the right one, as reading all of it at every start would be a waste.
fn mark(file: &Path, sum: &str) -> Option<String> {
    let m = file.metadata().ok()?;
    let at = m.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_nanos();
    Some(format!("{sum} {} {at}", m.len()))
}

/// Fetch the one that belongs to this program, if it is not there. In a quiet moment: it waits for the network.
pub fn ensure() {
    let Some(want) = SUM else { return };
    util::thread("explorer", move || {
        let url = format!("https://github.com/{REPO}/releases/download/v{}/skewfiles.exe", Version::own());
        let file = beside(&std::env::current_exe().unwrap_or_default());
        let note = util::data_dir().join("skewfiles.txt");
        let marked = mark(&file, want);
        if marked.is_some() && std::fs::read_to_string(&note).ok() == marked {
            return;
        }
        // The network may be gone for a while. After that the next start tries again.
        for wait in [0, 5, 30, 120] {
            std::thread::sleep(Duration::from_secs(wait * 60));
            if sum(&file).as_deref() == Some(want) || fetch(&url, &file, want, "Skew Files ") {
                if let Some(m) = mark(&file, want) {
                    let _ = std::fs::write(&note, m);
                }
                return;
            }
        }
    });
}
/// `name`: what it answers to `--version` begins with that.
fn fetch(url: &str, file: &Path, want: &str, name: &str) -> bool {
    let [new, _] = rest(file);
    let there = || -> windows::core::Result<String> {
        let (mut f, mut s, mut n) = (std::fs::File::create(&new)?, Sum::new()?, 0);
        web::stream(url, |b| {
            n += b.len() as u64;
            s.add(b)?;
            f.write_all(b)?;
            Ok(n <= LARGEST)
        })?;
        f.sync_all()?;
        s.end()
    };
    let right = there().is_ok_and(|s| s == want) && says(&new).is_some_and(|t| t.starts_with(name));
    let done = right && put(&new, file);
    let _ = std::fs::remove_file(&new);
    done
}
/// In place of the one before, which stays if that does not work.
fn put(new: &Path, file: &Path) -> bool {
    if make_room(file).is_err() {
        return false;
    }
    let done = std::fs::rename(new, file).is_ok();
    if !done && !file.exists() {
        let _ = std::fs::rename(&rest(file)[1], file);
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::windows::fs::OpenOptionsExt;
    #[test]
    fn takes_the_place_of_one_that_runs() {
        let dir = std::env::temp_dir().join(format!("skew-explorer-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = beside(&dir.join("skew.exe"));
        let [new, old] = rest(&file);
        std::fs::write(&file, "before").unwrap();
        std::fs::write(&new, "abc").unwrap();
        assert_eq!(sum(&new).unwrap(), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        // As with a program that runs: it can be renamed, but neither written nor deleted.
        let runs = std::fs::OpenOptions::new().read(true).share_mode(1).open(&file).unwrap();
        assert!(!put(&new, &file), "not even renamed while somebody holds it for good");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "before");
        drop(runs);
        assert!(put(&new, &file));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "abc");
        assert!(!new.exists() && !old.exists());
        assert_ne!(mark(&file, "a"), mark(&file, "b"));
        let _ = std::fs::remove_dir_all(dir);
    }
    /// With a file that is published, as this one is only once its Skew is.
    #[test]
    #[ignore]
    fn only_the_file_with_the_right_sum_is_put_in_place() {
        let dir = std::env::temp_dir().join(format!("skew-explorer-net-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = beside(&dir.join("skew.exe"));
        std::fs::write(&file, "before").unwrap();
        let url = format!("https://github.com/{REPO}/releases/download/v0.1.1/skew.exe");
        let right = "2a8909199c95064c070556104f64d506b7b4f54debebd80d436016e3f61c9cee";
        assert!(!fetch(&url, &file, &right.replace('1', "2"), "Skew "));
        assert!(!fetch(&url, &file, right, "Something else"));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "before");
        assert!(fetch(&url, &file, right, "Skew "));
        assert_eq!(sum(&file).as_deref(), Some(right));
        assert!(rest(&file).iter().all(|f| !f.exists()));
        let _ = std::fs::remove_dir_all(dir);
    }
}
