//! What must hold whatever the file is: nothing that exists is touched, nothing half done stays, and no file can bring
//! the program down.
use skew_cut::{export, free_name, Cut, Fault, Piece, Source};
use std::fs;
use std::path::PathBuf;

const SMALL: &[u8] = include_bytes!("small.mp4");
const MATROSKA: &[u8] = include_bytes!("small.mkv");
const ALL: Piece = Piece { from: 0.0, to: 99.0 };

struct Folder(PathBuf);
impl Folder {
    fn new(name: &str) -> Folder {
        let d = std::env::temp_dir().join(format!("skew-cut-{}-{name}", std::process::id()));
        fs::create_dir_all(&d).unwrap();
        fs::write(d.join("a.mp4"), SMALL).unwrap();
        Folder(d)
    }
    fn at(&self, n: &str) -> PathBuf {
        self.0.join(n)
    }
    fn names(&self) -> Vec<String> {
        let mut v: Vec<String> = fs::read_dir(&self.0).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        v.sort();
        v
    }
}
impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_piece_begins_at_a_key_picture() {
    let d = Folder::new("keys");
    let s = Source::open(&d.at("a.mp4")).unwrap();
    assert_eq!((s.length, s.keys()), (3.0, &[0.0, 0.75, 1.5, 2.25][..]));
    assert_eq!(s.video().unwrap().size, (96, 54));
    let p = s.snap(Piece { from: 1.0, to: 2.0 }, true).unwrap();
    assert!(p.from == 0.75 && p.to >= 2.0 && p.to <= 2.1501, "{p:?}");
    // Going from key picture to key picture gives exactly that.
    assert_eq!(s.snap(Piece { from: 0.75, to: 1.5 }, true), Some(Piece { from: 0.75, to: 1.5 }));
    assert_eq!(s.snap(Piece { from: 1.0, to: 1.0 }, true).map(|p| p.from), Some(0.75));
    assert_eq!(s.snap(Piece { from: 5.0, to: 9.0 }, true).map(|p| p.from), Some(2.25));
    assert_eq!((s.key_before(0.75), s.key_after(0.75), s.key_after(2.5)), (Some(0.0), Some(1.5), None));
    assert_eq!((s.picture(0.0), s.picture(0.049), s.picture(0.05), s.picture(99.0)), (0, 0, 1, 59));
    assert_eq!((s.time(1), s.time(60)), (0.05, 3.0));
}

#[test]
fn nothing_that_exists_is_replaced() {
    let d = Folder::new("replace");
    let s = Source::open(&d.at("a.mp4")).unwrap();
    // The source itself, some other file, a folder.
    fs::write(d.at("b.mp4"), "precious").unwrap();
    fs::create_dir(d.at("c.mp4")).unwrap();
    for n in ["a.mp4", "b.mp4", "c.mp4"] {
        assert!(matches!(export(&[&s], &[(0, ALL).into()], &d.at(n), &mut |_| true), Err(Fault::Write(_))), "{n}");
    }
    // Something of somebody else that looks like a file of ours in the making.
    fs::write(d.at("e.mp4.part"), "precious").unwrap();
    assert!(export(&[&s], &[(0, ALL).into()], &d.at("e.mp4"), &mut |_| true).is_err());
    assert_eq!(fs::read(d.at("a.mp4")).unwrap(), SMALL);
    assert_eq!((fs::read(d.at("b.mp4")).unwrap(), fs::read(d.at("e.mp4.part")).unwrap()), (b"precious".to_vec(), b"precious".to_vec()));
    assert_eq!(d.names(), ["a.mp4", "b.mp4", "c.mp4", "e.mp4.part"]);
}

#[test]
fn a_name_is_always_free() {
    let d = Folder::new("names");
    let a = d.at("a.mp4");
    let one = free_name(&a, &d.0, "cut");
    assert_eq!(one, d.at("a - cut.mp4"));
    fs::write(&one, "").unwrap();
    assert_eq!(free_name(&a, &d.0, "cut"), d.at("a - cut 2.mp4"));
}

#[test]
fn stopping_leaves_nothing_behind() {
    let d = Folder::new("stop");
    let s = Source::open(&d.at("a.mp4")).unwrap();
    let mut n = 0;
    let r = export(&[&s], &[(0, ALL).into()], &d.at("out.mp4"), &mut |_| {
        n += 1;
        n < 3
    });
    assert_eq!(r, Err(Fault::Stopped));
    assert_eq!(d.names(), ["a.mp4"]);
    assert_eq!(export(&[&s], &[], &d.at("out.mp4"), &mut |_| true), Err(Fault::Nothing));
    fs::write(d.at("a.mp4"), &SMALL[..SMALL.len() - 1]).unwrap();
    assert_eq!(export(&[&s], &[(0, ALL).into()], &d.at("out.mp4"), &mut |_| true), Err(Fault::Changed));
    assert_eq!(d.names(), ["a.mp4"]);
}

#[test]
fn a_cut_can_be_cut_again() {
    let d = Folder::new("again");
    let s = Source::open(&d.at("a.mp4")).unwrap();
    let r = export(&[&s], &[(0, Piece { from: 1.6, to: 99.0 }).into(), (0, Piece { from: 0.0, to: 0.7 }).into()], &d.at("b.mp4"), &mut |_| true).unwrap();
    assert_eq!(r.length, 2.25);
    assert_eq!(r.bytes, fs::metadata(&r.path).unwrap().len());
    let b = Source::open(&r.path).unwrap();
    assert_eq!((b.length, b.keys()), (2.25, &[0.0, 0.75, 1.5][..]));
    assert!(s.fits(&b));
    let r = export(&[&b, &s], &[(0, ALL).into(), (1, ALL).into()], &d.at("c.mp4"), &mut |_| true).unwrap();
    assert_eq!(Source::open(&r.path).unwrap().length, 5.25);
}

#[test]
fn other_files_are_refused_politely() {
    let d = Folder::new("others");
    for (name, bytes, want) in [
        ("text", &b"Dear diary, today I cut a video."[..], Fault::Unknown),
        ("empty", b"", Fault::Unknown),
        ("matroska", b"\x1a\x45\xdf\xa3\x01\x00\x00\x00\x00\x00\x00\x23", Fault::Broken),
        ("half", &SMALL[..SMALL.len() / 2], Fault::Broken),
    ] {
        fs::write(d.at(name), bytes).unwrap();
        assert_eq!(Source::open(&d.at(name)).err(), Some(want), "{name}");
    }
    assert!(matches!(Source::open(&d.at("missing")), Err(Fault::Read(_))));
}

/// Changes a few bytes of a file again and again, and does with it all that can be done.
fn shake(name: &str, small: &[u8], table: std::ops::Range<usize>, rounds: usize) -> usize {
    let d = Folder::new(name);
    let (bad, out) = (d.at(name), d.at("out"));
    let mut seed = 7u64;
    let mut dice = |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n as u64) as usize
    };
    let mut fine = 0;
    for _ in 0..rounds {
        let mut b = small.to_vec();
        for _ in 0..1 + dice(3) {
            let at = table.start + dice(table.len());
            b[at] = [0, 1, 0x7f, 0x80, 0xff, dice(256) as u8][dice(6)];
        }
        fs::write(&bad, &b).unwrap();
        if let Ok(s) = Source::open(&bad) {
            fine += 1;
            for p in [ALL, Piece { from: 1.0, to: 2.0 }] {
                let _ = s.snap(p, false);
                let _ = export(&[&s], &[(0, p).into(), (0, p).into()], &out, &mut |_| true);
                let _ = fs::remove_file(&out);
            }
            // The pictures of the source itself, as if they had been packed anew.
            let piece = Piece { from: 1.0, to: 2.0 };
            if let Ok(Some(e)) = s.exact(piece, &|j| j.packets.get(..j.to.checked_sub(j.from)?).map(|p| p.to_vec())) {
                let _ = export(&[&s], &[Cut { source: 0, piece, exact: Some(e.into()) }], &out, &mut |_| true);
                let _ = fs::remove_file(&out);
            }
        }
        assert_eq!(d.names().len(), 2);
    }
    fine
}

#[test]
fn no_file_brings_it_down() {
    let moov = SMALL.windows(4).position(|w| w == b"moov").unwrap();
    let mdat = SMALL.windows(4).position(|w| w == b"mdat").unwrap();
    let table = if moov > mdat { moov..SMALL.len() } else { moov..mdat };
    let fine = shake("bad.mp4", SMALL, table, 3000);
    // Most changes are to sizes and times, which nobody can tell from right ones.
    assert!(fine > 300, "{fine}");
}
#[test]
fn no_matroska_file_brings_it_down() {
    let fine = shake("bad.mkv", MATROSKA, 0..MATROSKA.len(), 2000) + shake("head.mkv", MATROSKA, 0..900, 2000);
    assert!(fine > 1000, "{fine}");
    // Cut off anywhere, it is as long as what is there.
    let d = Folder::new("short");
    for n in (0..MATROSKA.len()).step_by(97) {
        fs::write(d.at("b.mkv"), &MATROSKA[..n]).unwrap();
        if let Ok(s) = Source::open(&d.at("b.mkv")) {
            let _ = export(&[&s], &[(0, ALL).into()], &d.at("out.mkv"), &mut |_| true);
            let _ = fs::remove_file(d.at("out.mkv"));
        }
    }
}

#[test]
fn matroska_stays_matroska() {
    let d = Folder::new("matroska");
    fs::write(d.at("b.mkv"), MATROSKA).unwrap();
    let s = Source::open(&d.at("b.mkv")).unwrap();
    assert_eq!((s.keys(), s.video().unwrap().size), (&[0.0, 0.75, 1.5, 2.25][..], (96, 54)));
    let r = export(&[&s], &[(0, Piece { from: 1.6, to: 99.0 }).into(), (0, Piece { from: 0.0, to: 0.7 }).into()], &d.at("c.mkv"), &mut |_| true).unwrap();
    assert!((r.length - 2.25).abs() < 0.01 && r.bytes == fs::metadata(&r.path).unwrap().len(), "{r:?}");
    let c = Source::open(&r.path).unwrap();
    assert_eq!(c.keys(), [0.0, 0.75, 1.5]);
    assert!(s.fits(&c) && !s.fits(&Source::open(&d.at("a.mp4")).unwrap()));
}

#[test]
fn what_does_not_go_together_leaves_nothing_behind() {
    let d = Folder::new("apart");
    fs::write(d.at("b.mkv"), MATROSKA).unwrap();
    let (a, b) = (Source::open(&d.at("a.mp4")).unwrap(), Source::open(&d.at("b.mkv")).unwrap());
    assert_eq!(export(&[&a, &b], &[(0, ALL).into(), (1, ALL).into()], &d.at("out.mp4"), &mut |_| true), Err(Fault::Different));
    assert_eq!(d.names(), ["a.mp4", "b.mkv"]);
}
