//! Makes videos of many kinds with FFmpeg, cuts them, and has FFmpeg unpack every picture of the result: they must be the
//! same as in the source, to the bit, each at its time. FFmpeg is only the judge here; Skew does not use it.
//!     cargo test -p skew-cut -- --ignored
use skew_cut::{export, Piece, Source};
use std::path::{Path, PathBuf};
use std::process::Command;

const VIDEO: &str = "-f lavfi -i testsrc2=s=160x90:r=30:d=9";
const SOUND: &str = "-f lavfi -i aevalsrc=0.4*sin(2*PI*(200+90*t)*t)+0.05*random(0):s=48000:d=9";

fn ffmpeg(args: &str, files: &[&Path]) -> String {
    let mut c = Command::new("ffmpeg");
    c.args(["-nostdin", "-v", "error", "-y"]);
    let mut files = files.iter();
    for a in args.split_whitespace() {
        match a {
            "@" => c.arg(files.next().unwrap()),
            a => c.arg(a),
        };
    }
    let o = c.output().expect("ffmpeg is needed for this test");
    let said = String::from_utf8_lossy(&o.stderr);
    // Where two groups of pictures meet that leaned on each other, some advice on what to forget is about pictures that are not there.
    assert!(o.status.success() && said.lines().all(|l| l.trim().is_empty() || l.contains("mmco: unref short failure")), "ffmpeg {args}\n{said}");
    String::from_utf8(o.stdout).unwrap()
}
/// When each one is shown, in seconds, and its sum.
fn sums(file: &Path, what: &str) -> Vec<(f64, String)> {
    let out = ffmpeg(&format!("-i @ -map 0:{what} -f framemd5 -"), &[file]);
    let tick = out.lines().find_map(|l| l.strip_prefix("#tb 0: ")).unwrap().split_once('/').map(|(a, b)| a.parse::<f64>().unwrap() / b.parse::<f64>().unwrap()).unwrap();
    let mut v: Vec<(f64, String)> = (out.lines().filter(|l| !l.starts_with('#')))
        .map(|l| {
            let f: Vec<&str> = l.split(',').map(|f| f.trim()).collect();
            (f[2].parse::<f64>().unwrap() * tick, f[5].to_string())
        })
        .collect();
    v.sort_by(|a, b| a.0.total_cmp(&b.0));
    v
}
fn folder(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("skew-cut-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn check(name: &str, sources: &[&Path], pieces: &[(usize, f64, f64)], out: &Path) {
    let _ = std::fs::remove_file(out);
    let open: Vec<Source> = sources.iter().map(|s| Source::open(s).unwrap()).collect();
    let pieces: Vec<(usize, Piece)> = pieces.iter().map(|p| (p.0, Piece { from: p.1, to: p.2.min(open[p.0].length) })).collect();
    let report = export(&open.iter().collect::<Vec<_>>(), &pieces, out, &mut |_| true).unwrap_or_else(|e| panic!("{name}: {e}"));
    let real: Vec<Piece> = pieces.iter().enumerate().map(|(i, p)| open[p.0].snap(p.1, i == 0).unwrap()).collect();
    let again = Source::open(out).unwrap();
    assert!((again.length - report.length).abs() < 0.05, "{name}: {} {}", again.length, report.length);

    if open[0].video().is_some() {
        let mut want = vec![];
        let mut at = 0.0;
        for ((s, asked), real) in pieces.iter().zip(&real) {
            assert!(real.from <= asked.from + 0.002 || real.from == open[*s].keys()[0], "{name}: begins too late: {asked:?} {real:?}");
            assert!(real.to >= asked.to - 0.002 && real.to < asked.to + 0.35, "{name}: ends at the wrong place: {asked:?} {real:?}");
            for (t, sum) in sums(sources[*s], "v:0 -fps_mode passthrough") {
                if t >= real.from - 0.001 && t < real.to - 0.001 {
                    want.push((at + t - real.from, sum));
                }
            }
            at += real.length();
        }
        let got = sums(out, "v:0 -fps_mode passthrough");
        assert_eq!(got.len(), want.len(), "{name}: pictures");
        for (i, (g, w)) in got.iter().zip(&want).enumerate() {
            assert_eq!(g.1, w.1, "{name}: picture {i} is another one");
            assert!((g.0 - w.0).abs() < 0.002, "{name}: picture {i} is at {} instead of {}", g.0, w.0);
        }
    }
    for n in 0..again.sounds().count() {
        let all: Vec<_> = sources.iter().map(|s| sums(s, &format!("a:{n} -c copy"))).collect();
        let got = sums(out, &format!("a:{n} -c copy"));
        let long = got[1].0 - got[0].0;
        let (mut at, mut heard) = (0.0, 0);
        for ((s, _), real) in pieces.iter().zip(&real) {
            for (t, sum) in &got {
                // What lies across a seam can be from either side.
                if at > 0.0 && *t < at + long * 0.6 || *t >= at + real.length() - long {
                    continue;
                }
                // The same packet, where it was next to the same picture; half a packet is as near as it gets.
                let near = all[*s].iter().filter(|p| &p.1 == sum).map(|p| (p.0 - real.from + at - t).abs()).fold(f64::MAX, f64::min);
                assert!(near <= long * 0.75 + 0.002, "{name}: sound at {t} is {near} off");
                heard += 1;
            }
            at += real.length();
        }
        assert!(heard as f64 * long > at - 0.6 - pieces.len() as f64 * long * 2.0, "{name}: only {heard} packets of sound for {at} s");
    }
}

#[test]
#[ignore = "needs ffmpeg"]
fn every_picture_comes_out_as_it_was() {
    let d = folder("kinds");
    let kinds = [
        ("h264.mp4", "-c:v libx264 -g 50 -bf 3 -c:a aac"),
        ("open.mp4", "-c:v libx264 -x264-params open-gop=1:keyint=48:bframes=3 -c:a aac"),
        ("hevc.mp4", "-c:v libx265 -x265-params log-level=none:open-gop=1:keyint=48 -tag:v hvc1 -c:a aac"),
        ("pcm.mov", "-c:v libx264 -g 30 -c:a pcm_s16le"),
        ("pcm24.mov", "-c:v mjpeg -c:a pcm_s24le"),
        ("grown.mp4", "-c:v libx264 -g 30 -bf 2 -c:a aac -movflags frag_keyframe+empty_moov"),
        ("dash.mp4", "-c:v libx264 -g 30 -bf 2 -c:a aac -movflags frag_keyframe+empty_moov+default_base_moof -frag_duration 400000"),
        ("uneven.mp4", "-vf select='not(mod(n\\,7))+lt(mod(n\\,50)\\,20)' -fps_mode vfr -c:v libx264 -g 40 -bf 2 -c:a aac"),
        ("mpeg4.mp4", "-c:v mpeg4 -g 25 -bf 2 -c:a ac3"),
        ("mute.mp4", "-an -c:v libx264 -g 45"),
        ("sound.m4a", "-vn -c:a aac"),
        ("whole.mp4", "-c:v libx264 -g 9999 -c:a aac"),
    ];
    std::thread::scope(|s| {
        for (name, how) in kinds {
            let d = &d;
            s.spawn(move || {
                let f = d.join(name);
                ffmpeg(&format!("{VIDEO} {SOUND} {how} @"), &[&f]);
                let out = d.join(format!("out-{name}"));
                for p in [&[(0, 0.0, 99.0)][..], &[(0, 2.2, 4.9)], &[(0, 5.0, 99.0)], &[(0, 0.0, 1.0), (0, 3.9, 5.03), (0, 6.5, 99.0)], &[(0, 6.0, 8.0), (0, 1.0, 2.0), (0, 1.0, 2.0)]] {
                    check(&format!("{name} {p:?}"), &[&f], p, &out);
                }
            });
        }
    });
    let _ = std::fs::remove_dir_all(d);
}

#[test]
#[ignore = "needs ffmpeg"]
fn what_was_hidden_or_late_or_turned_stays_that_way() {
    let d = folder("odd");
    let f = |n: &str| d.join(n);
    ffmpeg(&format!("{VIDEO} {SOUND} -c:v libx264 -g 50 -bf 3 -c:a aac @"), &[&f("a.mp4")]);
    ffmpeg("-i @ -itsoffset 0.35 -i @ -map 0:v -map 1:a -c copy @", &[&f("a.mp4"), &f("a.mp4"), &f("late.mp4")]);
    ffmpeg("-itsoffset 0.4 -i @ -i @ -map 0:v -map 1:a -c copy @", &[&f("a.mp4"), &f("a.mp4"), &f("early.mp4")]);
    ffmpeg("-ss 1.2 -i @ -c copy @", &[&f("a.mp4"), &f("hidden.mp4")]);
    ffmpeg("-display_rotation 90 -i @ -c copy @", &[&f("a.mp4"), &f("turned.mp4")]);
    ffmpeg("-i @ -i @ -map 0:v -map 0:a -map 1:a -c copy @", &[&f("a.mp4"), &f("late.mp4"), &f("two.mp4")]);
    for n in ["late.mp4", "early.mp4", "hidden.mp4", "turned.mp4", "two.mp4"] {
        for p in [&[(0, 0.0, 99.0)][..], &[(0, 2.2, 4.9)], &[(0, 0.0, 2.0), (0, 4.0, 99.0)]] {
            check(&format!("{n} {p:?}"), &[&f(n)], p, &f("out.mp4"));
        }
    }
    assert_eq!(Source::open(&f("turned.mp4")).unwrap().video().unwrap().size, (90, 160));
    // Many short pieces, so that a small mistake in the sound would add up.
    let many: Vec<_> = (0..60).map(|i| (0, (i % 5) as f64 * 1.7, (i % 5) as f64 * 1.7 + 0.4)).collect();
    check("many", &[&f("a.mp4")], &many, &f("out.mp4"));
    let _ = std::fs::remove_dir_all(d);
}

#[test]
#[ignore = "needs ffmpeg"]
fn two_recordings_become_one() {
    let d = folder("join");
    let f = |n: &str| d.join(n);
    let same = "-c:v libx264 -g 30 -bf 2 -c:a aac";
    ffmpeg(&format!("{VIDEO} {SOUND} {same} @"), &[&f("a.mp4")]);
    ffmpeg(&format!("{VIDEO} {SOUND} -vf hue=h=90 {same} @"), &[&f("b.mp4")]);
    ffmpeg(&format!("{VIDEO} {SOUND} -s 80x60 {same} @"), &[&f("c.mp4")]);
    check("join", &[&f("a.mp4"), &f("b.mp4")], &[(0, 1.0, 3.5), (1, 0.0, 99.0), (0, 5.0, 6.0)], &f("out.mp4"));
    let (a, c) = (Source::open(&f("a.mp4")).unwrap(), Source::open(&f("c.mp4")).unwrap());
    let all = Piece { from: 0.0, to: 9.0 };
    assert_eq!(export(&[&a, &c], &[(0, all), (1, all)], &f("no.mp4"), &mut |_| true), Err(skew_cut::Fault::Different));
    assert!(!f("no.mp4").exists());
    let _ = std::fs::remove_dir_all(d);
}
