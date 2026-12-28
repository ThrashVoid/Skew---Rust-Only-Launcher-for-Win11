//! With what Windows has for videos, on a real file. A Windows without media features, as some servers are, has nothing
//! to test.
#![cfg(windows)]
use skew_play::{pictures, News, Player};
use std::path::Path;
use std::sync::mpsc::{channel, Receiver};
use std::time::Duration;

fn small() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../cut/tests/small.mp4").canonicalize().unwrap()
}
fn wait(news: &Receiver<News>, want: impl Fn(News) -> bool) -> News {
    loop {
        let n = news.recv_timeout(Duration::from_secs(20)).expect("no answer");
        if want(n) {
            return n;
        }
    }
}

#[test]
fn small_pictures_come_from_the_right_place() {
    let source = skew_cut::Source::open(&small()).unwrap();
    let mut got = vec![];
    pictures(&small(), source.keys(), 36, |i, p| {
        got.push((i, p));
        true
    })
    .unwrap();
    assert_eq!(got.iter().map(|g| g.0).collect::<Vec<_>>(), [0, 1, 2, 3]);
    for (_, p) in &got {
        assert_eq!((p.w, p.h), (64, 36));
        assert!(p.bgra.iter().skip(3).step_by(4).all(|a| *a == 255));
    }
    // The test picture moves, so no two are the same, and none is black.
    for w in got.windows(2) {
        assert!(w[0].1 != w[1].1);
    }
    assert!(got.iter().all(|g| g.1.bgra.iter().map(|b| *b as u64).sum::<u64>() / g.1.bgra.len() as u64 > 90));
    // One is enough for whoever says so. And a name can hold anything.
    let mut n = 0;
    let odd = std::env::temp_dir().join(format!("100% #1 {} ü.mp4", std::process::id()));
    std::fs::copy(small(), &odd).unwrap();
    pictures(&odd, &[0.0, 1.0], 36, |_, _| {
        n += 1;
        false
    })
    .unwrap();
    assert_eq!(n, 1);
    std::fs::remove_file(odd).unwrap();
}

#[test]
fn it_opens_jumps_and_plays() {
    let (tx, news) = channel();
    let mut p = Player::new(move |n| {
        let _ = tx.send(n);
    });
    p.volume(0.0);
    p.open(&small());
    assert_eq!(wait(&news, |n| matches!(n, News::Opened(..) | News::Failed)), News::Opened(96, 54));
    // Three wishes at once: the last one counts.
    p.seek(0.5);
    p.seek(1.0);
    p.seek(2.0);
    wait(&news, |n| n == News::Arrived);
    assert!(!p.arrived());
    wait(&news, |n| n == News::Arrived);
    assert!(p.arrived());
    assert!((p.position() - 2.0).abs() < 0.06, "{}", p.position());
    p.play();
    wait(&news, |n| n == News::Playing(true));
    wait(&news, |n| n == News::Ended);
    assert!(p.position() > 2.8, "{}", p.position());
    p.open(Path::new("nothing.mp4"));
    wait(&news, |n| n == News::Failed);
}

#[test]
fn a_film_can_be_watched() {
    let (tx, news) = channel();
    let mut p = Player::film(move |n| {
        let _ = tx.send(n);
    });
    p.volume(0.0);
    p.open(&small());
    assert_eq!(wait(&news, |n| matches!(n, News::Opened(..) | News::Failed)), News::Opened(96, 54));
    assert!((p.length() - 3.0).abs() < 0.2, "{}", p.length());
    let (tracks, chosen) = p.tracks();
    assert!(chosen < tracks.len().max(1), "{tracks:?}");
    p.speed(2.0);
    p.play();
    wait(&news, |n| n == News::Playing(true));
    let since = std::time::Instant::now();
    wait(&news, |n| n == News::Ended);
    assert!(since.elapsed() < Duration::from_millis(2900), "{:?}", since.elapsed());
}

/// Whoever holds a window must never wait for Windows to get ready for its first video.
#[test]
fn nobody_waits_for_it() {
    let (tx, news) = channel();
    let since = std::time::Instant::now();
    let mut p = Player::film(move |n| {
        let _ = tx.send(n);
    });
    // The first two are not wanted any more when their turn comes, and nothing may be heard of them.
    for f in [Path::new("nothing.mp4"), Path::new("neither.mp4"), &small()] {
        p.open(f);
        p.seek(1.0);
        p.play();
    }
    assert_eq!((p.position(), p.length()), (0.0, 0.0));
    let took = since.elapsed();
    assert_eq!(wait(&news, |n| matches!(n, News::Opened(..) | News::Failed)), News::Opened(96, 54));
    println!("asking took {took:?}, the film {:?}", since.elapsed());
    assert!(took < Duration::from_millis(100), "{took:?}");
    // One that is loading can be left at once as well.
    p.open(&small());
    let since = std::time::Instant::now();
    drop(p);
    assert!(since.elapsed() < Duration::from_millis(100), "{:?}", since.elapsed());
}

/// Every picture as Windows unpacks it, small and grey enough to compare.
fn at_every(file: &Path, times: &[f64]) -> Vec<Vec<u8>> {
    let mut v = vec![];
    pictures(file, times, 54, |_, p| {
        v.push(p.bgra);
        true
    })
    .unwrap();
    v
}

#[test]
fn a_piece_begins_where_it_should() {
    use skew_cut::{export, Cut, Piece, Source};
    let d = std::env::temp_dir().join(format!("skew-exact-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    for (name, from, to) in [("../cut/tests/small.mp4", 1.0, 2.0), ("../cut/tests/small.mkv", 1.0, 2.0), ("../video/tests/valley.mp4", 13.3, 17.8)] {
        let f = Path::new(env!("CARGO_MANIFEST_DIR")).join(name).canonicalize().unwrap();
        let s = Source::open(&f).unwrap();
        assert!(s.exactly());
        let piece = Piece { from, to };
        let t = std::time::Instant::now();
        let e = s.exact(piece, &|j| skew_play::recode(j, &|| false)).unwrap().expect("Windows packs it");
        println!("{name}: {} pictures packed anew in {:?}", e.fresh(), t.elapsed());
        assert!((e.piece.from - from).abs() < 0.04 && (e.piece.to - to).abs() < 0.05, "{:?}", e.piece);
        // Whoever has something better to do gets away.
        assert!(s.exact(piece, &|j| skew_play::recode(j, &|| true)).unwrap().is_none());
        let real = e.piece;
        let out = d.join(Path::new(name).file_name().unwrap());
        let _ = std::fs::remove_file(&out);
        let r = export(&[&s], &[Cut { source: 0, piece, exact: Some(std::sync::Arc::new(e)) }], &out, &mut |_| true).unwrap();
        assert!((r.length - real.length()).abs() < 0.01);
        let new = Source::open(&out).unwrap();
        if std::env::var("SKEW_SHOW").is_ok() {
            println!("FILE {} {:?}\n{}\nEND", out.file_name().unwrap().display(), real, base64(&std::fs::read(&out).unwrap()));
        }
        // The picture at a key picture of the new one is the one that was there before. Going there needs no other.
        let keys = new.keys().to_vec();
        let got = at_every(&out, &keys);
        assert_eq!(got.len(), keys.len());
        // Only key pictures of the source can be asked for, and those that were copied are the same to the bit.
        for (k, g) in keys.iter().zip(&got).skip(1) {
            let was = at_every(&f, &[k + real.from]);
            assert!(was[0] == *g, "{name}: the picture at {k}");
        }
    }
    let _ = std::fs::remove_dir_all(d);
}
fn base64(b: &[u8]) -> String {
    const A: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::new();
    for c in b.chunks(3) {
        let v = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        (0..4).for_each(|i| s.push(if i <= c.len() { A[(v >> (18 - 6 * i) & 63) as usize] as char } else { '=' }));
        if s.len() % 4000 < 4 && s.len() > 4 {
            s.push('\n');
        }
    }
    s
}
