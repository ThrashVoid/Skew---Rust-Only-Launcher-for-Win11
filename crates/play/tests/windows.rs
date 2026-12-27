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
    })
    .unwrap();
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
    })
    .unwrap();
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
