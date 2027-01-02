//! The file explorer is a program of its own, `skewfiles.exe` beside `skew.exe`. The setup brings both, also when Skew updates
//! itself with it. Then the new Skew puts the explorer in place once it runs well, and only the one it was built with: its
//! checksum is built in. If there is none, folders open in File Explorer.
use skew_platform::util::Sum;
use std::io::Read;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use windows::Win32::System::Threading::CREATE_NO_WINDOW;

/// Of the file this program was built with. Whoever builds only `skew.exe` has none, and leaves the explorer alone.
const SUM: Option<&str> = option_env!("SKEW_FILES_SUM");

/// Where it lies for the Skew at `skew`.
pub fn beside(skew: &Path) -> PathBuf {
    skew.with_file_name("skewfiles.exe")
}
/// The name of the one before, while it still runs.
pub fn before(file: &Path) -> PathBuf {
    file.with_extension("old.exe")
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
    let old = before(file);
    let _ = std::fs::remove_file(&old);
    std::fs::rename(file, &old)
}

pub fn sum(file: &Path) -> Option<String> {
    read_sum(file).ok()
}
fn read_sum(file: &Path) -> std::io::Result<String> {
    let (mut f, mut s, mut b) = (std::fs::File::open(file)?, Sum::new()?, vec![0u8; 1 << 16]);
    loop {
        match f.read(&mut b)? {
            0 => return Ok(s.end()?),
            n => s.add(&b[..n])?,
        }
    }
}
/// Take the explorer out of an unpacked setup, if it is the one that belongs to this program. Says whether there was one.
pub fn take(from: &Path, skew: &Path) -> std::io::Result<bool> {
    let new = beside(&from.join("skew.exe"));
    let Some(want) = SUM.filter(|_| new.exists()) else { return Ok(false) };
    if read_sum(&new)? != want {
        return Ok(false);
    }
    put(&new, &beside(skew)).map(|_| true)
}
/// In place of the one before, which stays if that does not work.
fn put(new: &Path, file: &Path) -> std::io::Result<()> {
    make_room(file)?;
    let done = std::fs::rename(new, file);
    if done.is_err() && !file.exists() {
        let _ = std::fs::rename(before(file), file);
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
        let (new, old) = (dir.join("new"), before(&file));
        std::fs::write(&file, "before").unwrap();
        std::fs::write(&new, "abc").unwrap();
        assert_eq!(sum(&new).unwrap(), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        // As with a program that runs: it can be renamed, but neither written nor deleted.
        let runs = std::fs::OpenOptions::new().read(true).share_mode(1).open(&file).unwrap();
        assert!(put(&new, &file).is_err(), "not even renamed while somebody holds it for good");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "before");
        drop(runs);
        put(&new, &file).unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "abc");
        assert!(!new.exists() && !old.exists());
        // What is not the one this program was built with stays where it is.
        std::fs::create_dir_all(dir.join("room")).unwrap();
        std::fs::write(beside(&dir.join("room").join("skew.exe")), "another").unwrap();
        assert!(!take(&dir.join("room"), &dir.join("skew.exe")).unwrap());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "abc");
        let _ = std::fs::remove_dir_all(dir);
    }
}
