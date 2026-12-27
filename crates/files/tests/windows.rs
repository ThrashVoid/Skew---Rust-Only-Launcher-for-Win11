//! The real disk of Windows, with what only it has: the Recycle Bin, locked files, links, very long paths.
#![cfg(windows)]
mod common;
use common::Temp;
use skew_files::disk::{read, Windows};
use skew_files::ops::*;
use std::fs;
use std::os::windows::fs::OpenOptionsExt;
use std::path::PathBuf;

fn go() -> impl FnMut(&Progress) -> bool {
    |_| true
}
fn paste(how: How, items: &[PathBuf], into: PathBuf, a: Answer) -> Report {
    let mut p = plan(&Windows, how, items, &into).unwrap();
    p.answer_all(a);
    run(&Windows, p, &mut go())
}

#[test]
fn into_the_bin_and_back() {
    let t = Temp::new();
    t.fill(&[("a.txt", "a"), ("f/in/b.txt", "b"), ("stays.txt", "s")]);
    let before = t.tree();
    let r = delete(&Windows, &[t.at("a.txt"), t.at("f")], false, &mut go());
    assert_eq!((r.problems.len(), r.done.len()), (0, 2), "{r:?}");
    assert_eq!(t.tree().len(), 1);
    let Done::Binned { bin, .. } = &r.done[0] else { panic!("{r:?}") };
    let note = bin.with_file_name(bin.file_name().unwrap().to_string_lossy().replacen("$R", "$I", 1));
    assert!(bin.exists() && note.exists() && note != *bin, "{bin:?}");
    let u = undo(&Windows, &r.done, &mut go());
    assert!(u.problems.is_empty(), "{u:?}");
    assert_eq!(t.tree(), before);
    assert!(!note.exists(), "the bin shows nothing that is not in it");
}
#[test]
fn replaced_and_undone() {
    let t = Temp::new();
    t.fill(&[("a/x.txt", "new"), ("b/x.txt", "old")]);
    let before = t.tree();
    for how in [How::Copy, How::Move] {
        let r = paste(how, &[t.at("a/x.txt")], t.at("b"), Answer::Replace);
        assert!(r.problems.is_empty(), "{r:?}");
        assert_eq!(t.tree()["b/x.txt"], "new");
        let u = undo(&Windows, &r.done, &mut go());
        assert!(u.problems.is_empty(), "{u:?}");
        assert_eq!(t.tree(), before);
    }
}
#[test]
fn a_locked_file_stays() {
    let t = Temp::new();
    t.fill(&[("a/x.txt", "mine"), ("b/", "")]);
    let x = t.at("a/x.txt");
    let held = fs::OpenOptions::new().read(true).share_mode(0).open(&x).unwrap();
    for good in [false, true] {
        let r = delete(&Windows, std::slice::from_ref(&x), good, &mut go());
        assert_eq!((r.problems.len(), r.done.len()), (1, 0), "{r:?}");
    }
    let r = paste(How::Move, std::slice::from_ref(&x), t.at("b"), Answer::Skip);
    assert_eq!(r.problems, [(x.clone(), Problem::InUse)]);
    assert_eq!(paste(How::Copy, std::slice::from_ref(&x), t.at("b"), Answer::Skip).problems, [(x.clone(), Problem::InUse)]);
    drop(held);
    assert_eq!(t.tree()["a/x.txt"], "mine");
    assert_eq!(t.tree().len(), 3, "nothing half done lies around: {:?}", t.tree());
}
#[test]
fn a_copy_keeps_what_belongs_to_the_file() {
    let t = Temp::new();
    t.fill(&[("x.exe", "x"), ("b/", "")]);
    // The mark that a file came from the internet is a stream of its own.
    let stream = |p: PathBuf| PathBuf::from(format!("{}:Zone.Identifier", p.display()));
    fs::write(stream(t.at("x.exe")), "[ZoneTransfer]").unwrap();
    let mut a = fs::metadata(t.at("x.exe")).unwrap().permissions();
    a.set_readonly(true);
    fs::set_permissions(t.at("x.exe"), a).unwrap();
    assert!(paste(How::Copy, &[t.at("x.exe")], t.at("b"), Answer::Skip).problems.is_empty());
    let (old, new) = (fs::metadata(t.at("x.exe")).unwrap(), fs::metadata(t.at("b/x.exe")).unwrap());
    assert_eq!(old.modified().unwrap(), new.modified().unwrap());
    assert!(new.permissions().readonly());
    assert_eq!(fs::read_to_string(stream(t.at("b/x.exe"))).unwrap(), "[ZoneTransfer]");
    // Read-only does not stop somebody who asked for it to go.
    let r = delete(&Windows, &[t.at("x.exe"), t.at("b")], true, &mut go());
    assert!(r.problems.is_empty(), "{r:?}");
    assert!(t.tree().is_empty());
}
#[test]
fn a_junction_is_removed_and_what_it_leads_to_is_not() {
    let t = Temp::new();
    t.fill(&[("precious/x.txt", "x"), ("a/y.txt", "y"), ("b/", "")]);
    let plain = |p: PathBuf| p.to_string_lossy().trim_start_matches(r"\\?\").to_string();
    let made = std::process::Command::new("cmd").args(["/c", "mklink", "/J", &plain(t.at("a/link")), &plain(t.at("precious"))]).output().unwrap();
    assert!(made.status.success(), "{made:?}");
    assert_eq!(Windows.facts(&t.at("a/link")).unwrap().unwrap().kind, Kind::Link { folder: true });
    assert_eq!(paste(How::Copy, &[t.at("a")], t.at("b"), Answer::Skip).problems, [(t.at("a/link"), Problem::Link)]);
    let r = delete(&Windows, &[t.at("a")], true, &mut go());
    assert!(r.problems.is_empty(), "{r:?}");
    assert_eq!(t.tree()["precious/x.txt"], "x");
    assert!(!t.at("a").exists());
}
#[test]
fn very_long_paths() {
    let t = Temp::new();
    let deep = (0..6).map(|i| format!("{i}{}", "n".repeat(60))).collect::<Vec<_>>().join("/");
    t.fill(&[(&format!("a/{deep}/x.txt"), "x"), ("b/", "")]);
    let plain = |p: PathBuf| PathBuf::from(p.to_string_lossy().trim_start_matches(r"\\?\"));
    let r = paste(How::Copy, &[plain(t.at("a"))], plain(t.at("b")), Answer::Skip);
    assert!(r.problems.is_empty(), "{r:?}");
    assert_eq!(t.tree()[&format!("b/a/{deep}/x.txt")], "x");
    // Whatever the Recycle Bin says about it, it is either there or still here.
    let r = delete(&Windows, &[plain(t.at("b/a"))], false, &mut go());
    assert_ne!(r.done.is_empty(), r.problems.is_empty(), "{r:?}");
    assert_eq!(t.at("b/a").exists(), r.done.is_empty());
    let u = undo(&Windows, &r.done, &mut go());
    assert!(u.problems.is_empty(), "{u:?}");
    let r = delete(&Windows, &[plain(t.at("a")), plain(t.at("b/a"))], true, &mut go());
    assert!(r.problems.is_empty(), "{r:?}");
}
#[test]
fn only_capitals() {
    let t = Temp::new();
    t.fill(&[("Name.txt", "x"), ("other.txt", "o")]);
    assert!(rename(&Windows, &t.at("Name.txt"), "name.TXT").problems.is_empty());
    assert!(t.tree().contains_key("name.TXT"));
    assert_eq!(rename(&Windows, &t.at("name.TXT"), "OTHER.txt").problems, [(t.at("name.TXT"), Problem::Taken)]);
    assert_eq!(t.tree().len(), 2);
}
#[test]
fn stopped_in_the_middle_of_a_file() {
    let t = Temp::new();
    fs::create_dir(t.at("b")).unwrap();
    fs::write(t.at("big"), vec![7u8; 30_000_000]).unwrap();
    let mut n = 0;
    let p = plan(&Windows, How::Copy, &[t.at("big")], &t.at("b")).unwrap();
    let r = run(&Windows, p, &mut |_| {
        n += 1;
        n < 4
    });
    assert!(r.stopped && r.problems.is_empty() && r.done.is_empty(), "{r:?}");
    assert_eq!(fs::read_dir(t.at("b")).unwrap().count(), 0);
    assert_eq!(fs::metadata(t.at("big")).unwrap().len(), 30_000_000);
}
#[test]
fn what_a_folder_holds() {
    let t = Temp::new();
    t.fill(&[("b.txt", "12345"), ("a/", "")]);
    let mut l = read(&t.0).unwrap();
    l.sort_by(|a, b| a.name.cmp(&b.name));
    assert_eq!(l.iter().map(|e| (e.name.as_str(), e.folder, e.size)).collect::<Vec<_>>(), [("a", true, 0), ("b.txt", false, 5)]);
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64;
    assert!((now - l[1].modified).abs() < 60);
}
