//! The promises about people's files, tried out on real files, and with something going wrong at every single step.
mod common;
use common::*;
use skew_files::ops::*;
use skew_files::undo::{History, What};
use std::collections::BTreeMap;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::PathBuf;

fn go() -> impl FnMut(&Progress) -> bool {
    |_| true
}
fn paste(d: &dyn Disk, how: How, items: &[PathBuf], into: PathBuf, a: Answer) -> Report {
    let mut p = plan(d, how, items, &into).unwrap();
    p.answer_all(a);
    run(d, p, &mut go())
}
fn tree(l: &[(&str, &str)]) -> BTreeMap<String, String> {
    l.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
}

/// Both folders have `same.txt` and `in/same.txt`; two disks.
const WORLD: [(&str, &str); 10] = [
    ("disk1/a/same.txt", "mine"),
    ("disk1/a/only.txt", "only mine"),
    ("disk1/a/in/same.txt", "mine inside"),
    ("disk1/a/in/new/deep.txt", "deep"),
    ("disk1/a/empty/", ""),
    ("disk1/b/a/same.txt", "theirs"),
    ("disk1/b/a/in/same.txt", "theirs inside"),
    ("disk1/b/a/in/theirs.txt", "only theirs"),
    ("disk2/a/same.txt", "far"),
    ("disk2/a/in/same.txt", "far inside"),
];

#[test]
fn a_copy_is_complete_and_leaves_the_original() {
    let t = Temp::new();
    t.fill(&[("a/x.txt", "x"), ("a/in/y.txt", "y"), ("a/none/", ""), ("b/", "")]);
    let r = paste(&Plain::new(&t), How::Copy, &[t.at("a")], t.at("b"), Answer::Skip);
    assert_eq!((r.problems.len(), r.names.as_slice()), (0, &["a".to_string()][..]));
    let all = t.tree();
    for p in ["a/x.txt", "b/a/x.txt", "a/in/y.txt", "b/a/in/y.txt", "b/a/none/"] {
        assert!(all.contains_key(p), "{p} in {all:?}");
    }
}
#[test]
fn a_copy_in_the_same_folder_gets_a_name() {
    let t = Temp::new();
    t.fill(&[("a.txt", "a")]);
    let d = Plain::new(&t);
    paste(&d, How::Copy, &[t.at("a.txt")], t.at(""), Answer::Replace);
    paste(&d, How::Move, &[t.at("a.txt")], t.at(""), Answer::Replace);
    assert_eq!(t.tree(), tree(&[("a.txt", "a"), ("a (2).txt", "a")]));
}
#[test]
fn two_things_of_one_name_both_arrive() {
    let t = Temp::new();
    t.fill(&[("a/x.txt", "1"), ("b/x.txt", "2"), ("c/", "")]);
    let r = paste(&Plain::new(&t), How::Move, &[t.at("a/x.txt"), t.at("b/x.txt")], t.at("c"), Answer::Replace);
    assert_eq!(r.names, ["x.txt", "x (2).txt"]);
    assert_eq!((t.tree()["c/x.txt"].as_str(), t.tree()["c/x (2).txt"].as_str()), ("1", "2"));
}
#[test]
fn a_folder_does_not_go_into_itself() {
    let t = Temp::new();
    t.fill(&[("a/in/x.txt", "x"), ("ab/", "")]);
    let d = Plain::new(&t);
    let before = t.tree();
    for into in ["a", "a/in"] {
        for how in [How::Copy, How::Move] {
            let r = paste(&d, how, &[t.at("a")], t.at(into), Answer::KeepBoth);
            assert_eq!(r.problems, [(t.at("a"), Problem::IntoItself)]);
        }
    }
    assert_eq!(t.tree(), before);
    assert!(paste(&d, How::Move, &[t.at("a")], t.at("ab"), Answer::Skip).problems.is_empty());
}
#[test]
fn without_an_answer_nothing_is_replaced() {
    for (how, into) in [(How::Copy, "disk1/b"), (How::Move, "disk1/b"), (How::Copy, "disk2"), (How::Move, "disk2")] {
        let t = Temp::new();
        t.fill(&WORLD);
        let before = t.tree();
        paste(&Plain::new(&t), how, &[t.at("disk1/a")], t.at(into), Answer::Skip);
        let after = t.tree();
        for (p, c) in before.iter().filter(|(p, _)| p.starts_with(into)) {
            assert_eq!(after.get(p), Some(c), "{p}");
        }
        // What could not go is still where it was.
        assert_eq!(after["disk1/a/same.txt"], "mine");
        assert_eq!(after[&format!("{into}/a/only.txt")], "only mine");
    }
}
#[test]
fn what_is_replaced_goes_to_the_bin() {
    let t = Temp::new();
    t.fill(&WORLD);
    let r = paste(&Plain::new(&t), How::Copy, &[t.at("disk1/a")], t.at("disk2"), Answer::Replace);
    assert!(r.problems.is_empty());
    assert_eq!(t.tree()["disk2/a/same.txt"], "mine");
    let mut b = t.binned();
    b.sort();
    assert_eq!(b, ["far", "far inside"]);
}
#[test]
fn without_a_bin_nothing_is_replaced_until_somebody_says_so() {
    let t = Temp::new();
    t.fill(&[("a/x", "new"), ("b/x", "old")]);
    let mut d = Plain::new(&t);
    d.bin = false;
    let r = paste(&d, How::Move, &[t.at("a/x")], t.at("b"), Answer::Replace);
    assert_eq!(r.problems, [(t.at("a/x"), Problem::NoBin)]);
    assert_eq!(t.tree(), tree(&[("a/", ""), ("b/", ""), ("a/x", "new"), ("b/x", "old")]));
    assert_eq!(delete(&d, &[t.at("b/x")], false, &mut go()).problems, [(t.at("b/x"), Problem::NoBin)]);
    assert_eq!(t.tree()["b/x"], "old");
    let r = paste(&d, How::Copy, &[t.at("a/x")], t.at("b"), Answer::ReplaceForGood);
    assert!(r.problems.is_empty());
    assert_eq!(t.tree(), tree(&[("a/", ""), ("b/", ""), ("a/x", "new"), ("b/x", "new")]));
}
#[test]
fn a_file_and_a_folder_of_one_name() {
    let t = Temp::new();
    t.fill(&[("a/x", "file"), ("b/x/in", "folder")]);
    let d = Plain::new(&t);
    let before = t.tree();
    for (from, into) in [("a/x", "b"), ("b/x", "a")] {
        let r = paste(&d, How::Move, &[t.at(from)], t.at(into), Answer::Replace);
        assert!(r.done.is_empty());
        assert_eq!(t.tree(), before);
    }
    paste(&d, How::Move, &[t.at("b/x")], t.at("a"), Answer::KeepBoth);
    assert_eq!(t.tree()["a/x (2)/in"], "folder");
}
#[test]
fn what_appears_in_the_meantime_is_safe() {
    for into in ["disk1/b", "disk2"] {
        for how in [How::Copy, How::Move] {
            let t = Temp::new();
            t.fill(&[("disk1/x", "mine"), ("disk1/f/y", "mine too"), ("disk1/b/", ""), ("disk2/", "")]);
            let d = Plain::new(&t);
            let p = plan(&d, how, &[t.at("disk1/x"), t.at("disk1/f")], &t.at(into)).unwrap();
            t.fill(&[(&format!("{into}/x"), "sudden"), (&format!("{into}/f"), "sudden too")]);
            let r = run(&d, p, &mut go());
            assert_eq!(r.problems.len(), 2, "{:?}", r.problems);
            assert!(r.problems.iter().all(|p| p.1 == Problem::Taken));
            let all = t.tree();
            assert_eq!((all[&format!("{into}/x")].as_str(), all["disk1/x"].as_str()), ("sudden", "mine"));
            assert_eq!((all[&format!("{into}/f")].as_str(), all["disk1/f/y"].as_str()), ("sudden too", "mine too"));
            assert!(!all.keys().any(|k| k.ends_with(".part")));
        }
    }
}
#[test]
fn a_full_disk_is_noticed_first() {
    let t = Temp::new();
    t.fill(&[("disk1/x", "123456"), ("disk2/", "")]);
    let mut d = Plain::new(&t);
    d.room = Some(5);
    let r = paste(&d, How::Move, &[t.at("disk1/x")], t.at("disk2"), Answer::Skip);
    assert_eq!(r.problems, [(t.at("disk2"), Problem::Full)]);
    assert_eq!(t.tree().len(), 3);
}
#[test]
fn stopping_keeps_everything() {
    for stop in 0..14 {
        for how in [How::Copy, How::Move] {
            let t = Temp::new();
            t.fill(&WORLD);
            let before = contents(&t);
            let d = Plain::new(&t);
            let mut p = plan(&d, how, &[t.at("disk1/a")], &t.at("disk2")).unwrap();
            p.answer_all(Answer::Replace);
            let mut n = 0;
            let r = run(&d, p, &mut |_| {
                n += 1;
                n <= stop
            });
            assert!(r.stopped || n <= stop);
            nothing_lost(&t, &before, &format!("stopped after {stop}"));
            assert!(!t.tree().keys().any(|k| k.ends_with(".part")));
        }
    }
}
#[cfg(unix)]
#[test]
fn links_are_not_followed() {
    let t = Temp::new();
    t.fill(&[("disk1/precious/x", "x"), ("disk1/a/y", "y"), ("disk1/b/", ""), ("disk2/", "")]);
    std::os::unix::fs::symlink(t.at("disk1/precious"), t.at("disk1/a/link")).unwrap();
    let d = Plain::new(&t);
    let r = paste(&d, How::Copy, &[t.at("disk1/a")], t.at("disk1/b"), Answer::Skip);
    assert_eq!(r.problems, [(t.at("disk1/a/link"), Problem::Link)]);
    let r = paste(&d, How::Move, &[t.at("disk1/a")], t.at("disk2"), Answer::Skip);
    assert_eq!(r.problems, [(t.at("disk1/a/link"), Problem::Link)]);
    assert!(t.tree().contains_key("disk1/a/link@"), "it stays, and so does its folder");
    assert!(delete(&d, &[t.at("disk1/a")], true, &mut go()).problems.is_empty());
    assert!(!t.tree().contains_key("disk1/a/"));
    assert_eq!(t.tree()["disk1/precious/x"], "x");
}
#[test]
fn renaming() {
    let t = Temp::new();
    t.fill(&[("a", "1"), ("b", "2")]);
    let d = Plain::new(&t);
    assert_eq!(rename(&d, &t.at("a"), "b").problems, [(t.at("a"), Problem::Taken)]);
    assert!(matches!(rename(&d, &t.at("a"), "c/d").problems[..], [(_, Problem::BadName(_))]));
    assert!(matches!(rename(&d, &t.at("a"), "..").problems[..], [(_, Problem::BadName(_))]));
    let r = rename(&d, &t.at("a"), "A");
    assert!(r.problems.is_empty());
    assert_eq!(t.tree(), tree(&[("A", "1"), ("b", "2")]));
    undo(&d, &r.done, &mut go());
    assert_eq!(t.tree(), tree(&[("a", "1"), ("b", "2")]));
}
#[test]
fn a_root_is_never_deleted() {
    // Tried on a disk that exists only in words, so that a mistake here costs nothing.
    let root = PathBuf::from(if cfg!(windows) { r"C:\" } else { "/" });
    for good in [false, true] {
        assert_eq!(delete(&Untouchable, std::slice::from_ref(&root), good, &mut go()).problems, [(root.clone(), Problem::NotAllowed)]);
    }
}

type Deed = Box<dyn Fn(&dyn Disk, &Temp) -> Report>;
/// Every way of doing something, for the tests below.
fn deeds() -> Vec<(String, Deed)> {
    let mut v: Vec<(String, Deed)> = vec![];
    for how in [How::Copy, How::Move] {
        for into in ["disk1/b", "disk2"] {
            for a in [Answer::Skip, Answer::KeepBoth, Answer::Replace] {
                v.push((format!("{how:?} into {into} with {a:?}"), Box::new(move |d, t| paste(d, how, &[t.at("disk1/a")], t.at(into), a))));
            }
        }
    }
    v.push(("delete".into(), Box::new(|d, t| delete(d, &[t.at("disk1/a"), t.at("disk2/a/same.txt")], false, &mut go()))));
    v.push(("rename".into(), Box::new(|d, t| rename(d, &t.at("disk1/a"), "z"))));
    v.push(("new folder".into(), Box::new(|d, t| new_folder(d, &t.at("disk1/a"), "in"))));
    v
}
#[test]
fn everything_can_be_undone_and_done_again() {
    for (name, deed) in deeds() {
        let t = Temp::new();
        t.fill(&WORLD);
        let d = Plain::new(&t);
        let before = t.tree();
        let r = deed(&d, &t);
        assert!(r.problems.is_empty(), "{name}: {:?}", r.problems);
        let after = t.tree();
        assert_ne!(before, after, "{name} does something");
        let mut h = History::default();
        h.add(What::Copy, &r);
        for round in 0..3 {
            let s = h.take_undo().unwrap();
            let r = s.run(&d, &mut go());
            assert!(r.problems.is_empty(), "{name}, undone {round}: {:?}", r.problems);
            assert_eq!(t.tree(), before, "{name}, undone {round}");
            h.undone(s.what, &r);
            let s = h.take_redo().unwrap();
            let r = s.run(&d, &mut go());
            assert!(r.problems.is_empty(), "{name}, again {round}: {:?}", r.problems);
            assert_eq!(t.tree(), after, "{name}, again {round}");
            h.redone(s.what, &r);
        }
    }
}
#[test]
fn undo_does_not_touch_what_is_new() {
    let t = Temp::new();
    t.fill(&[("a/x", "x"), ("b/", "")]);
    let d = Plain::new(&t);
    let r = paste(&d, How::Move, &[t.at("a/x")], t.at("b"), Answer::Skip);
    t.fill(&[("a/x", "another one")]);
    assert_eq!(undo(&d, &r.done, &mut go()).problems, [(t.at("a/x"), Problem::Taken)]);
    assert_eq!((t.tree()["a/x"].as_str(), t.tree()["b/x"].as_str()), ("another one", "x"));
    let r = new_folder(&d, &t.at("b"), "n");
    t.fill(&[("b/n/work", "work")]);
    assert_eq!(undo(&d, &r.done, &mut go()).problems, [(t.at("b/n"), Problem::NotEmpty)]);
    assert_eq!(t.tree()["b/n/work"], "work");
}

/// What all files say, wherever they are.
fn contents(t: &Temp) -> Vec<String> {
    let mut v: Vec<String> = t.tree().into_iter().filter(|(p, _)| !p.ends_with('/') && !p.ends_with(".part")).map(|p| p.1).chain(t.binned()).collect();
    v.sort();
    v
}
fn nothing_lost(t: &Temp, before: &[String], when: &str) {
    let now = contents(t);
    for c in before {
        assert!(now.contains(c), "{when}: \"{c}\" is lost, there is {:?}", t.tree());
    }
    for c in &now {
        assert!(before.contains(c), "{when}: \"{c}\" is only a part of a file");
    }
}
/// Fails, or ends the program, at the first change to the disk, the second, and so on until nothing is left to fail.
fn at_every_step(crash: bool) {
    let mut tried = 0;
    for (name, deed) in deeds() {
        for undoing in [false, true] {
            for at in 0.. {
                let t = Temp::new();
                t.fill(&WORLD);
                let before = contents(&t);
                let world = t.tree();
                let d = Plain::new(&t);
                let done = if undoing { deed(&d, &t).done } else { vec![] };
                let f = Faulty::new(&d, at, crash);
                let r = catch_unwind(AssertUnwindSafe(|| if undoing { undo(&f, &done, &mut go()) } else { deed(&f, &t) }));
                let when = format!("{name}, undoing {undoing}, step {at}");
                nothing_lost(&t, &before, &when);
                if f.n.get() <= at {
                    break;
                }
                tried += 1;
                if crash {
                    continue;
                }
                let r = r.unwrap();
                assert!(!r.problems.is_empty(), "{when}: it has to be said");
                assert!(!t.tree().keys().any(|k| k.ends_with(".part")), "{when}: {:?}", t.tree());
                // Half of it was done. That half can be undone.
                if !undoing {
                    let u = undo(&d, &r.done, &mut go());
                    assert!(u.problems.is_empty(), "{when}: {:?}", u.problems);
                    assert_eq!(t.tree(), world, "{when}: undone");
                }
            }
        }
    }
    assert!(tried > 150, "only {tried} steps were tried");
}
#[test]
fn a_failure_at_any_step_loses_nothing() {
    at_every_step(false);
}
#[test]
fn a_crash_at_any_step_loses_nothing() {
    at_every_step(true);
}
