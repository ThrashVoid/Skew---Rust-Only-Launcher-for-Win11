//! Makes videos of many kinds with FFmpeg, cuts them, and has FFmpeg unpack every picture of the result: they must be the
//! same as in the source, to the bit, each at its time. FFmpeg is only the judge here; Skew does not use it.
//!     cargo test -p skew-cut -- --ignored
use skew_cut::{export, Cut, Job, Piece, Source};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;

const VIDEO: &str = "-f lavfi -i testsrc2=s=160x90:r=30:d=9";
const SOUND: &str = "-f lavfi -i aevalsrc=0.4*sin(2*PI*(200+90*t)*t)+0.05*random(0):s=48000:d=9";

fn ffmpeg(args: &str, files: &[&Path]) -> String {
    let mut c = Command::new("ffmpeg");
    c.args(["-nostdin", "-v", "error", "-y"]);
    let ours = files.first().and_then(|f| f.file_name()).is_some_and(|f| f.to_string_lossy().starts_with("out"));
    let mut files = files.iter();
    for a in args.split_whitespace() {
        match a {
            "@" => c.arg(files.next().unwrap()),
            a => c.arg(a),
        };
    }
    let o = c.output().expect("ffmpeg is needed for this test");
    let said = String::from_utf8_lossy(&o.stderr);
    // FFmpeg 8 stumbles over the end of Opus in the files it writes itself, too. In ours it may, once it did there.
    static STUMBLES: AtomicBool = AtomicBool::new(false);
    let opus = said.contains("Error parsing Opus packet header");
    if opus && !ours {
        STUMBLES.store(true, Ordering::Relaxed);
    }
    let known = |l: &str| l.contains("Error parsing Opus packet header") && STUMBLES.load(Ordering::Relaxed);
    // Where two groups of pictures meet that leaned on each other, some advice on what to forget is about pictures that are not there.
    assert!(o.status.success() && said.lines().all(|l| l.trim().is_empty() || l.contains("mmco: unref short failure") || known(l)), "ffmpeg {args}\n{said}");
    String::from_utf8(o.stdout).unwrap()
}
/// When each one is shown, in seconds, and its sum.
fn sums(file: &Path, what: &str) -> Vec<(f64, String)> {
    // Matroska has thousandths of a second, which FFmpeg would round to whole pictures.
    let (before, after) = if file.extension().is_some_and(|e| e != "mp4" && e != "mov") { ("-copyts", if what.contains("copy") { "" } else { "-enc_time_base demux" }) } else { ("", "") };
    let out = ffmpeg(&format!("{before} -i @ -map 0:{what} {after} -f framemd5 -"), &[file]);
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
    let report = export(&open.iter().collect::<Vec<_>>(), &pieces.iter().map(|p| (*p).into()).collect::<Vec<_>>(), out, &mut |_| true).unwrap_or_else(|e| panic!("{name}: {e}"));
    let real: Vec<Piece> = (pieces.iter().enumerate())
        .map(|(i, p)| {
            let s = &open[p.0];
            let near = s.near(&[p.1]).unwrap();
            near.as_ref().unwrap_or(s).snap(p.1, i == 0).unwrap()
        })
        .collect();
    let again = Source::open(out).unwrap();
    assert!((again.length - report.length).abs() < 0.12, "{name}: {} {}", again.length, report.length);

    if open[0].video().is_some() {
        let mut want = vec![];
        let mut at = 0.0;
        for ((s, asked), real) in pieces.iter().zip(&real) {
            assert!(real.from <= asked.from + 0.002 || real.from == open[*s].keys()[0], "{name}: begins too late: {asked:?} {real:?}");
            assert!((real.to >= asked.to - 0.002 || asked.to == open[*s].length && real.to > asked.to - 0.12) && real.to < asked.to + 0.35, "{name}: ends at the wrong place: {asked:?} {real:?}");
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
        let long = (got[got.len() - 1].0 - got[0].0) / (got.len() - 1) as f64;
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
fn matroska_comes_out_as_it_was() {
    let d = folder("mkv");
    let kinds = [
        ("h264.mkv", "-c:v libx264 -g 50 -bf 3 -c:a aac"),
        ("open.mkv", "-c:v libx264 -x264-params open-gop=1:keyint=48:bframes=3 -c:a ac3"),
        ("hevc.mkv", "-c:v libx265 -x265-params log-level=none:open-gop=1:keyint=48 -c:a flac"),
        ("vp9.webm", "-c:v libvpx-vp9 -g 40 -deadline realtime -cpu-used 8 -c:a libopus"),
        ("vp8.webm", "-c:v libvpx -g 40 -deadline realtime -cpu-used 8 -auto-alt-ref 0 -c:a libvorbis"),
        ("live.webm", "-c:v libvpx-vp9 -g 40 -deadline realtime -cpu-used 8 -c:a libopus -live 1"),
        ("pcm.mkv", "-c:v mjpeg -c:a pcm_s16le"),
        ("uneven.mkv", "-vf select='not(mod(n\\,7))+lt(mod(n\\,50)\\,20)' -fps_mode vfr -c:v libx264 -g 40 -bf 2 -c:a aac"),
        ("mute.mkv", "-an -c:v libx264 -g 45"),
        ("sound.mka", "-vn -c:a libopus"),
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
    assert_eq!(export(&[&a, &c], &[(0, all).into(), (1, all).into()], &f("no.mp4"), &mut |_| true), Err(skew_cut::Fault::Different));
    assert!(!f("no.mp4").exists());
    let _ = std::fs::remove_dir_all(d);
}

/// Packs with FFmpeg what Windows would pack in Skew: no picture needs a later one, and the simpler method.
fn recode(d: &Path, job: &Job) -> Option<Vec<Vec<u8>>> {
    static N: AtomicUsize = AtomicUsize::new(0);
    let n = N.fetch_add(1, Ordering::Relaxed);
    let (a, b) = (d.join(format!("job{n}.h264")), d.join(format!("made{n}.h264")));
    std::fs::write(&a, job.packets.concat()).unwrap();
    ffmpeg(
        &format!("-flags +output_corrupt -flags2 +showall -f h264 -i @ -fps_mode passthrough -vf select=between(n\\,{}\\,{}),setpts=N/30/TB -c:v libx264 -qp 2 -bf 0 -x264-params cabac=0:slices=1:aud=1:sliced-threads=0 -f h264 @", job.from, job.to - 1),
        &[&a, &b],
    );
    let all = std::fs::read(&b).unwrap();
    // Each one begins with a mark of its own.
    let mut at: Vec<usize> = all.windows(5).enumerate().filter(|w| w.1 == [0, 0, 0, 1, 9]).map(|w| w.0).collect();
    at.push(all.len());
    Some(at.windows(2).map(|w| all[w[0]..w[1]].to_vec()).collect())
}
/// Every picture, small and grey, with its time.
fn pictures(file: &Path) -> Vec<(f64, Vec<u8>)> {
    let raw = file.with_extension("raw");
    ffmpeg("-i @ -map 0:v:0 -fps_mode passthrough -pix_fmt gray -f rawvideo @", &[file, &raw]);
    let all = std::fs::read(&raw).unwrap();
    let times: Vec<f64> = sums(file, "v:0 -fps_mode passthrough").iter().map(|s| s.0).collect();
    assert_eq!(times.len(), all.len() / (160 * 90));
    times.into_iter().zip(all.chunks(160 * 90).map(|c| c.to_vec())).collect()
}

#[test]
#[ignore = "needs ffmpeg"]
fn a_piece_can_begin_and_end_at_any_picture() {
    let d = folder("exact");
    let kinds = [
        ("h264.mp4", "-c:v libx264 -g 60 -bf 3 -c:a aac"),
        ("plain.mp4", "-c:v libx264 -profile:v baseline -g 60 -c:a aac"),
        ("open.mp4", "-c:v libx264 -x264-params open-gop=1:keyint=48:bframes=3 -c:a aac"),
        ("long.mov", "-c:v libx264 -g 999 -bf 2 -c:a aac"),
        ("slices.mp4", "-c:v libx264 -x264-params keyint=60:slices=4:bframes=3:b-pyramid=normal -c:a aac"),
        ("h264.mkv", "-c:v libx264 -g 60 -bf 3 -c:a libopus"),
    ];
    let pieces = [&[(2.5f64, 7.1f64)][..], &[(0.0, 3.3)], &[(4.1, 4.4)], &[(3.0, 99.0), (0.0, 1.0)], &[(0.7, 1.4), (6.2, 8.3), (2.1, 5.7)], &[(8.7, 99.0), (1.95, 4.05)]];
    std::thread::scope(|s| {
        for (name, how) in kinds {
            let d = d.join(name.replace('.', "-"));
            s.spawn(move || {
                let d = &d;
                std::fs::create_dir_all(d).unwrap();
                let f = d.join(name);
                ffmpeg(&format!("{VIDEO} {SOUND} {how} @"), &[&f]);
                let all = pictures(&f);
                let s = Source::open(&f).unwrap();
                assert!(s.exactly(), "{name}");
                let out = d.join(format!("out-{name}"));
                for p in pieces {
                    let _ = std::fs::remove_file(&out);
                    let mut want = vec![];
                    let mut at = 0.0;
                    let mut fresh = 0;
                    let cuts: Vec<Cut> = (p.iter())
                        .map(|p| {
                            let piece = Piece { from: p.0, to: p.1.min(s.length) };
                            let exact = s.exact(piece, &|job| recode(d, job)).unwrap().map(Arc::new);
                            fresh += exact.as_ref().map_or(0, |e| e.fresh());
                            let near = s.near(&[piece]).unwrap();
                            let real = exact.as_ref().map(|e| e.piece).unwrap_or_else(|| near.as_ref().unwrap_or(&s).snap(piece, false).unwrap());
                            let first = all[0].0;
                            assert!((real.from - piece.from).abs() < 0.035 && (real.to - piece.to).abs() < 0.035 + if p.1 > 9.0 { 0.1 } else { 0.0 }, "{name}: {piece:?} {real:?}");
                            for (t, b) in all.iter().map(|a| (a.0 - first, &a.1)).filter(|a| a.0 > real.from - 0.001 && a.0 < real.to - 0.001) {
                                want.push((at + t - real.from, b));
                            }
                            at += real.length();
                            Cut { source: 0, piece, exact }
                        })
                        .collect();
                    let report = export(&[&s], &cuts, &out, &mut |_| true).unwrap();
                    assert!((report.length - at).abs() < 0.05, "{name} {p:?}: {} {at}", report.length);
                    let got = pictures(&out);
                    assert_eq!(got.len(), want.len(), "{name} {p:?}: pictures");
                    let mut same = 0;
                    for (i, (g, w)) in got.iter().zip(&want).enumerate() {
                        let off: f64 = g.1.iter().zip(w.1).map(|(a, b)| a.abs_diff(*b) as f64).sum::<f64>() / g.1.len() as f64;
                        assert!(off < 1.5, "{name} {p:?}: picture {i} is another one, {off}");
                        assert!((g.0 - got[0].0 - w.0).abs() < 0.003, "{name} {p:?}: picture {i} is at {} instead of {}", g.0, w.0);
                        same += (off == 0.0) as usize;
                    }
                    println!("{name} {p:?}: {} pictures, {fresh} packed anew, {same} the same to the bit", got.len());
                    assert!(same + fresh >= got.len(), "{name} {p:?}: {same} the same, {fresh} packed anew, of {}", got.len());
                }
            });
        }
    });
    let _ = std::fs::remove_dir_all(d);
}
