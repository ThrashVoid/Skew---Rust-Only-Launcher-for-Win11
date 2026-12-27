//! Writes the new file: its table first, so that it can be played while it is still being loaded.
use crate::plan::{plan, Lane, Placed};
use crate::read::{stamp, Source, Track};
use crate::{Fault, Piece};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

/// Pictures and sound take turns after this many seconds, so that a player never has to look far.
const TURN: f64 = 0.5;
/// What is copied at once.
const LUMP: u64 = 4 << 20;

#[derive(Clone, Debug, PartialEq)]
pub struct Report {
    pub path: PathBuf,
    pub bytes: u64,
    /// In seconds.
    pub length: f64,
}

/// A name next to the source that nothing has yet: `Holiday - cut.mp4`, `Holiday - cut 2.mp4`.
pub fn free_name(source: &Path, folder: &Path, word: &str) -> PathBuf {
    let stem = source.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let end = source.extension().map_or("mp4".into(), |e| e.to_string_lossy().into_owned());
    let name = |n: u32| folder.join(if n < 2 { format!("{stem} - {word}.{end}") } else { format!("{stem} - {word} {n}.{end}") });
    (1..).map(name).find(|p| fs::symlink_metadata(p).is_err()).unwrap_or_else(|| name(1))
}

/// Write these pieces, one after the other, into a new file. `to` must not exist yet. `tell` hears how far it is, from
/// 0 to 1, and ends it with `false`. If anything goes wrong, nothing is left behind.
pub fn export(sources: &[&Source], pieces: &[(usize, Piece)], to: &Path, tell: &mut dyn FnMut(f64) -> bool) -> Result<Report, Fault> {
    let lanes = plan(sources, pieces)?;
    let mut files = vec![];
    for s in sources {
        let f = File::open(&s.path).map_err(Fault::read)?;
        if stamp(&f).map_err(Fault::read)? != s.stamp {
            return Err(Fault::Changed);
        }
        files.push(f);
    }
    // The name is taken first, with an empty file: that fails if there is one already, whoever made it.
    OpenOptions::new().write(true).create_new(true).open(to).map_err(Fault::write)?;
    let part = to.with_file_name(format!("{}.part", to.file_name().unwrap_or_default().to_string_lossy()));
    let first = sources[pieces[0].0];
    let r = (|| {
        let mut out = OpenOptions::new().write(true).create_new(true).open(&part).map_err(Fault::write)?;
        let r = fill(first, &lanes, &mut files, &mut out, tell).and_then(|bytes| {
            // Only a file that is whole gets the name.
            out.sync_all().map_err(Fault::write)?;
            Ok(bytes)
        });
        drop(out);
        let r = r.and_then(|bytes| fs::rename(&part, to).map_err(Fault::write).map(|_| bytes));
        if r.is_err() {
            let _ = fs::remove_file(&part);
        }
        r
    })();
    match r {
        Ok(bytes) => Ok(Report { path: to.into(), bytes, length: first.lead.seconds(lanes[0].shown) }),
        Err(e) => {
            let _ = fs::remove_file(to);
            Err(e)
        }
    }
}

/// Packets of one track that lie together in the new file.
struct Chunk {
    lane: usize,
    from: usize,
    to: usize,
    at: f64,
    bytes: u64,
}

fn fill(first: &Source, lanes: &[Lane], files: &mut [File], out: &mut File, tell: &mut dyn FnMut(f64) -> bool) -> Result<u64, Fault> {
    let tracks: Vec<&Track> = std::iter::once(&first.lead).chain(&first.sound).collect();
    let mut chunks = vec![];
    for (l, lane) in lanes.iter().enumerate() {
        let mut from = 0;
        while from < lane.packets.len() {
            let at = tracks[l].seconds(lane.packets[from].packet.at);
            let more = lane.packets[from..].iter().take_while(|p| tracks[l].seconds(p.packet.at) < at + TURN).count().max(1);
            let bytes = lane.packets[from..from + more].iter().map(|p| p.packet.size as u64).sum();
            chunks.push(Chunk { lane: l, from, to: from + more, at, bytes });
            from += more;
        }
    }
    chunks.sort_by(|a, b| a.at.total_cmp(&b.at).then(a.lane.cmp(&b.lane)));
    let data: u64 = chunks.iter().map(|c| c.bytes).sum();

    let mut start = vec![];
    if !first.brand.is_empty() {
        put(&mut start, b"ftyp", &first.brand);
    }
    // Where the pictures begin depends on how long the table is, but its length does not depend on where they begin.
    let wide = start.len() as u64 + data + (64 << 20) > u32::MAX as u64;
    let table = movie(first, &tracks, lanes, &chunks, 0, wide);
    let begin = start.len() as u64 + table.len() as u64 + 16;
    start.extend(movie(first, &tracks, lanes, &chunks, begin, wide));
    start.extend(1u32.to_be_bytes());
    start.extend(b"mdat");
    start.extend((data + 16).to_be_bytes());
    debug_assert_eq!(start.len() as u64, begin);
    out.write_all(&start).map_err(Fault::write)?;

    let mut done = 0;
    let mut buffer = vec![];
    let mut run: Option<(usize, u64, u64)> = None;
    let packets = chunks.iter().flat_map(|c| &lanes[c.lane].packets[c.from..c.to]);
    for p in packets.map(Some).chain([None]) {
        // What lies together in the source is read together.
        if let (Some((s, at, long)), Some(Placed { source, packet })) = (&mut run, p) {
            if *s == *source as usize && *at + *long == packet.offset && *long + (packet.size as u64) <= LUMP {
                *long += packet.size as u64;
                continue;
            }
        }
        if let Some((s, at, long)) = run.take() {
            if !tell(done as f64 / data.max(1) as f64) {
                return Err(Fault::Stopped);
            }
            buffer.resize(long as usize, 0);
            files[s].seek(SeekFrom::Start(at)).and_then(|_| files[s].read_exact(&mut buffer)).map_err(Fault::read)?;
            out.write_all(&buffer).map_err(Fault::write)?;
            done += long;
        }
        run = p.map(|p| (p.source as usize, p.packet.offset, p.packet.size as u64));
    }
    Ok(begin + data)
}

fn put(out: &mut Vec<u8>, name: &[u8; 4], body: &[u8]) {
    out.extend((body.len() as u32 + 8).to_be_bytes());
    out.extend(name);
    out.extend(body);
}
fn boxed(name: &[u8; 4], fill: impl FnOnce(&mut Vec<u8>)) -> Vec<u8> {
    let mut b = vec![0, 0, 0, 0];
    b.extend(name);
    fill(&mut b);
    let n = (b.len() as u32).to_be_bytes();
    b[..4].copy_from_slice(&n);
    b
}
fn set(b: &mut [u8], at: usize, v: u32) {
    if let Some(s) = b.get_mut(at..at + 4) {
        s.copy_from_slice(&v.to_be_bytes());
    }
}
/// Some boxes have times of eight bytes in their second version. The rest is where it was.
fn set_long(b: &mut [u8], wide: bool, at: usize, v: u64) {
    if wide {
        set(b, at, (v >> 32) as u32);
        set(b, at + 4, v as u32);
    } else {
        set(b, at, v.min(u32::MAX as u64) as u32);
    }
}

fn movie(first: &Source, tracks: &[&Track], lanes: &[Lane], chunks: &[Chunk], begin: u64, wide: bool) -> Vec<u8> {
    // The clock of the pictures, so that nothing is rounded, unless the numbers get too large for it.
    let own = tracks[0].rate;
    let clock = if tracks[0].seconds(lanes[0].long) * own as f64 > 4e9 { 1000 } else { own };
    let whole = |s: f64| (s * clock as f64).round() as u64;
    let shown = |l: usize| tracks[l].seconds(lanes[l].shown);
    let used: Vec<usize> = (0..lanes.len()).filter(|l| !lanes[*l].packets.is_empty()).collect();
    let longest = used.iter().map(|l| whole(shown(*l) + lanes[*l].wait)).max().unwrap_or(0);
    boxed(b"moov", |b| {
        let mut head = first.movie.clone();
        let v1 = head.first() == Some(&1);
        set(&mut head, if v1 { 20 } else { 12 }, clock);
        set_long(&mut head, v1, if v1 { 24 } else { 16 }, longest);
        let end = head.len().saturating_sub(4);
        set(&mut head, end, tracks.len() as u32 + 1);
        put(b, b"mvhd", &head);
        for l in used {
            let mut offsets = vec![];
            let mut at = begin;
            for c in chunks {
                if c.lane == l {
                    offsets.push((at, c.to - c.from));
                }
                at += c.bytes;
            }
            b.extend(track(tracks[l], &lanes[l], l as u32 + 1, &offsets, (whole(shown(l)), whole(lanes[l].wait)), wide));
        }
        for n in &first.notes {
            b.extend(n);
        }
    })
}
fn track(t: &Track, l: &Lane, id: u32, chunks: &[(u64, usize)], (long, wait): (u64, u64), wide: bool) -> Vec<u8> {
    let list = |b: &mut Vec<u8>, name: &[u8; 4], rows: Vec<Vec<u32>>| {
        b.extend(boxed(name, |b| {
            b.extend([0; 4]);
            b.extend((rows.len() as u32).to_be_bytes());
            b.extend(rows.iter().flatten().flat_map(|v| v.to_be_bytes()));
        }));
    };
    boxed(b"trak", |b| {
        let mut head = t.head.clone();
        let v1 = head.first() == Some(&1);
        set(&mut head, if v1 { 20 } else { 12 }, id);
        set_long(&mut head, v1, if v1 { 28 } else { 20 }, long + wait);
        put(b, b"tkhd", &head);
        b.extend(boxed(b"edts", |b| {
            b.extend(boxed(b"elst", |b| {
                b.extend([1, 0, 0, 0]);
                b.extend((1 + (wait > 0) as u32).to_be_bytes());
                if wait > 0 {
                    b.extend(wait.to_be_bytes());
                    b.extend((-1i64).to_be_bytes());
                    b.extend(0x10000u32.to_be_bytes());
                }
                b.extend(long.to_be_bytes());
                b.extend(l.from.to_be_bytes());
                b.extend(0x10000u32.to_be_bytes());
            }))
        }));
        b.extend(boxed(b"mdia", |b| {
            b.extend(boxed(b"mdhd", |b| {
                b.extend([1, 0, 0, 0]);
                b.extend([0; 16]);
                b.extend(t.rate.to_be_bytes());
                b.extend(l.long.to_be_bytes());
                b.extend(t.language.to_be_bytes());
                b.extend([0; 2]);
            }));
            put(b, b"hdlr", &t.handler);
            b.extend(boxed(b"minf", |b| {
                for m in &t.media {
                    b.extend(m);
                }
                // The pictures are in this very file.
                b.extend(boxed(b"dinf", |b| put(b, b"dref", &[0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 12, b'u', b'r', b'l', b' ', 0, 0, 0, 1])));
                b.extend(boxed(b"stbl", |b| {
                    put(b, b"stsd", &t.describe);
                    list(b, b"stts", runs(l.packets.iter().flat_map(|p| steps(p.packet.count, p.packet.long))));
                    if l.packets.iter().any(|p| p.packet.late != 0) {
                        list(b, b"ctts", runs(l.packets.iter().map(|p| (p.packet.count, p.packet.late as u32))));
                    }
                    if !l.all_keys() {
                        list(b, b"stss", l.packets.iter().enumerate().filter(|p| p.1.packet.key).map(|p| vec![p.0 as u32 + 1]).collect());
                    }
                    sizes(b, l);
                    let mut rows: Vec<Vec<u32>> = vec![];
                    let mut from = 0;
                    for (i, c) in chunks.iter().enumerate() {
                        let n = l.packets[from..from + c.1].iter().map(|p| p.packet.count).sum();
                        from += c.1;
                        if rows.last().is_none_or(|r| r[1] != n) {
                            rows.push(vec![i as u32 + 1, n, 1]);
                        }
                    }
                    list(b, b"stsc", rows);
                    if wide {
                        b.extend(boxed(b"co64", |b| {
                            b.extend([0; 4]);
                            b.extend((chunks.len() as u32).to_be_bytes());
                            b.extend(chunks.iter().flat_map(|c| c.0.to_be_bytes()));
                        }));
                    } else {
                        list(b, b"stco", chunks.iter().map(|c| vec![c.0 as u32]).collect());
                    }
                }));
            }));
        }));
    })
}
fn sizes(b: &mut Vec<u8>, l: &Lane) {
    // Sound that is not packed is taken by the bundle, and has the same size everywhere.
    let one = l.packets.iter().find(|p| p.packet.count > 1).map_or(0, |p| p.packet.size / p.packet.count);
    b.extend(boxed(b"stsz", |b| {
        b.extend([0; 4]);
        b.extend(one.to_be_bytes());
        b.extend(l.packets.iter().map(|p| p.packet.count).sum::<u32>().to_be_bytes());
        if one == 0 {
            b.extend(l.packets.iter().flat_map(|p| p.packet.size.to_be_bytes()));
        }
    }));
}
/// How long each of `n` samples takes, if together they take `long`: the same for all, and the rest for the last.
fn steps(n: u32, long: u32) -> impl Iterator<Item = (u32, u32)> {
    let each = long / n.max(1);
    let last = long - each * n.saturating_sub(1);
    [(n.saturating_sub(1), each), (1, last)].into_iter().filter(|s| s.0 > 0)
}
/// The same ones in a row become one line.
fn runs(all: impl Iterator<Item = (u32, u32)>) -> Vec<Vec<u32>> {
    let mut rows: Vec<Vec<u32>> = vec![];
    for (n, v) in all {
        match rows.last_mut() {
            Some(r) if r[1] == v => r[0] += n,
            _ => rows.push(vec![n, v]),
        }
    }
    rows
}
