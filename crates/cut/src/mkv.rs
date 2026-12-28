//! Reads and writes Matroska files: MKV, and WebM, which is a smaller kind of it.
//!
//! Such a file has no table of all its packets, only a list of places to jump to. Looking for the packets of a whole film
//! would mean to go through all of it, so [`open`] takes the list alone, and [`gather`] looks only where pieces are.
use crate::plan::Lane;
use crate::read::{Kind, Packet, Source, Track, FAR, PACKETS};
use crate::{Fault, Piece};
use std::fs::File;
use std::io::{BufReader, Read, Write};
use std::path::Path;

/// Lists and descriptions are never larger than this.
const LIST: u64 = 64 << 20;
/// Ticks in a second, for every track. The file counts in milliseconds as a rule.
const RATE: u32 = 1_000_000;
/// Sound may lie this many seconds away from the pictures it belongs to.
const APART: f64 = 1.0;
/// After a key picture at most this many can come that are shown before it.
const SCATTER: usize = 20;

const EBML: u32 = 0x1A45DFA3;
const SEGMENT: u32 = 0x18538067;
const SEEK_HEAD: u32 = 0x114D9B74;
const INFO: u32 = 0x1549A966;
const TRACKS: u32 = 0x1654AE6B;
const CUES: u32 = 0x1C53BB6B;
const CLUSTER: u32 = 0x1F43B675;
const TIME: u32 = 0xE7;
const SIMPLE: u32 = 0xA3;
const GROUP: u32 = 0xA0;
const BLOCK: u32 = 0xA1;
const ENTRY: u32 = 0xAE;
const PRIVATE: u32 = 0x63A2;

#[derive(Clone, Debug)]
pub(crate) struct Mkv {
    /// How many billionths of a second one tick of the file has.
    scale: u64,
    webm: bool,
    title: Option<Vec<u8>>,
    /// Places to jump to: when, and the byte the group of packets begins at.
    cues: Vec<(f64, u64)>,
    /// The numbers of the tracks, the lead first, and how long a packet of each is said to be, in billionths of a second.
    numbers: Vec<(u64, Option<u64>)>,
}

// Reading: a name of one to four bytes, a length of one to eight, then what is in it.

/// A number whose first byte says by its leading zeros how long it is. `None` for a length that is not known.
fn number(b: &[u8]) -> Option<(Option<u64>, usize)> {
    let long = b.first()?.leading_zeros() as usize + 1;
    if long > 8 {
        return None;
    }
    let raw = b.get(..long)?.iter().fold(0u64, |n, b| n << 8 | *b as u64);
    let most = (1u64 << (7 * long)) - 1;
    Some((Some(raw & most).filter(|v| *v != most), long))
}
fn name(b: &[u8]) -> Option<(u32, usize)> {
    let long = b.first()?.leading_zeros() as usize + 1;
    (long <= 4).then_some(())?;
    Some((b.get(..long)?.iter().fold(0u32, |n, b| n << 8 | *b as u32), long))
}
/// Name, inside, and all of it.
fn elements(mut b: &[u8]) -> impl Iterator<Item = (u32, &[u8], &[u8])> {
    std::iter::from_fn(move || {
        let (id, n) = name(b)?;
        let (long, m) = number(&b[n..])?;
        let end = (n + m).checked_add(usize::try_from(long?).ok()?)?;
        let whole = b.get(..end)?;
        b = &b[end..];
        Some((id, &whole[n + m..], whole))
    })
}
fn find(b: &[u8], id: u32) -> Option<&[u8]> {
    elements(b).find(|e| e.0 == id).map(|e| e.1)
}
fn uint(b: &[u8]) -> u64 {
    b.iter().take(8).fold(0, |n, b| n << 8 | *b as u64)
}
fn float(b: &[u8]) -> f64 {
    match b.len() {
        4 => f32::from_be_bytes([b[0], b[1], b[2], b[3]]) as f64,
        8 => f64::from_bits(uint(b)),
        _ => 0.0,
    }
}

struct Walk {
    f: BufReader<File>,
    at: u64,
    len: u64,
}
impl Walk {
    fn new(f: File, len: u64) -> Walk {
        Walk { f: BufReader::with_capacity(1 << 20, f), at: 0, len }
    }
    fn go(&mut self, at: u64) -> Result<(), Fault> {
        // What is already there is not read again.
        let by = at as i64 - self.at as i64;
        self.f.seek_relative(by).map_err(Fault::read)?;
        self.at = at;
        Ok(())
    }
    /// Up to so many bytes, without going on.
    fn peek(&mut self, most: usize, into: &mut [u8; 16]) -> Result<usize, Fault> {
        let n = most.min(16).min((self.len - self.at.min(self.len)) as usize);
        self.f.read_exact(&mut into[..n]).map_err(Fault::read)?;
        self.f.seek_relative(-(n as i64)).map_err(Fault::read)?;
        Ok(n)
    }
    /// The next name and length. Goes on to the inside. `None` at the end.
    fn head(&mut self) -> Result<Option<(u32, Option<u64>)>, Fault> {
        let mut b = [0; 16];
        let n = self.peek(12, &mut b)?;
        let Some((id, a)) = name(&b[..n]) else { return Ok(None) };
        let Some((long, c)) = number(&b[a..n]) else { return Ok(None) };
        self.go(self.at + (a + c) as u64)?;
        Ok(Some((id, long)))
    }
    fn body(&mut self, long: Option<u64>) -> Result<Vec<u8>, Fault> {
        let long = long.filter(|l| *l <= LIST && self.at + l <= self.len).ok_or(Fault::Broken)?;
        let mut b = vec![0; long as usize];
        self.f.read_exact(&mut b).map_err(Fault::read)?;
        self.at += long;
        Ok(b)
    }
}

pub(crate) fn is(start: &[u8]) -> bool {
    start.starts_with(&EBML.to_be_bytes())
}

pub(crate) fn open(path: &Path, f: File, stamp: (u64, Option<std::time::SystemTime>)) -> Result<Source, Fault> {
    let mut w = Walk::new(f, stamp.0);
    let (id, long) = w.head()?.ok_or(Fault::Unknown)?;
    if id != EBML || long.is_none_or(|l| l > 4096) {
        return Err(Fault::Unknown);
    }
    let head = w.body(long)?;
    let webm = match find(&head, 0x4282) {
        Some(b) if b.starts_with(b"webm") => true,
        Some(b) if b.starts_with(b"matroska") => false,
        _ => return Err(Fault::Unknown),
    };
    match w.head()? {
        Some((SEGMENT, _)) => {}
        _ => return Err(Fault::Broken),
    }
    let base = w.at;
    let (mut info, mut tracks, mut cues, mut first) = (None, None, None, None);
    let mut places: Vec<(u32, u64)> = vec![];
    // What stands in front of the pictures, and then what the file says is behind them.
    while let Some((id, long)) = w.head()? {
        match id {
            SEEK_HEAD => {
                for (_, s, _) in elements(&w.body(long)?).filter(|e| e.0 == 0x4DBB) {
                    if let (Some(id), Some(at)) = (find(s, 0x53AB), find(s, 0x53AC)) {
                        places.push((uint(id) as u32, base.saturating_add(uint(at))));
                    }
                }
            }
            INFO => info = Some(w.body(long)?),
            TRACKS => tracks = Some(w.body(long)?),
            CUES => cues = Some(w.body(long)?),
            CLUSTER => {
                // The name and the length were read already.
                first = Some(w.at);
                break;
            }
            _ => {
                let Some(to) = long.and_then(|l| w.at.checked_add(l)).filter(|t| *t <= w.len) else { break };
                w.go(to)?;
            }
        }
    }
    for (id, at) in places {
        let wanted = match id {
            INFO => info.is_none(),
            TRACKS => tracks.is_none(),
            CUES => cues.is_none(),
            _ => false,
        };
        if !wanted || at >= w.len {
            continue;
        }
        w.go(at)?;
        if let Some((found, long)) = w.head()? {
            if found == id {
                // A list that cannot be read is as good as none.
                let b = w.body(long).ok();
                match id {
                    INFO => info = b,
                    TRACKS => tracks = b,
                    _ => cues = b,
                }
            }
        }
    }
    let (info, tracks) = (info.unwrap_or_default(), tracks.ok_or(Fault::Broken)?);
    let scale = find(&info, 0x2AD7B1).map_or(1_000_000, uint);
    if !(1..=1_000_000_000).contains(&scale) {
        return Err(Fault::Broken);
    }
    let length = find(&info, 0x4489).map(|b| float(b) * scale as f64 / 1e9).filter(|l| l.is_finite() && *l > 0.0 && *l < FAR as f64 / RATE as f64);

    let mut all = 0;
    let (mut lead, mut sound): (Option<Told>, Vec<_>) = (None, vec![]);
    for (_, e, _) in elements(&tracks).filter(|e| e.0 == ENTRY) {
        all += 1;
        let Some((t, n)) = track(e)? else { continue };
        match t.kind {
            Kind::Video if lead.is_none() => lead = Some((t, n)),
            Kind::Sound => sound.push((t, n)),
            _ => {}
        }
    }
    let lead = match lead {
        Some(l) => l,
        None if sound.is_empty() => return Err(Fault::Broken),
        None => sound.remove(0),
    };
    let numbers = std::iter::once(lead.1).chain(sound.iter().map(|s| s.1)).collect::<Vec<_>>();
    let mut list: Vec<(f64, u64)> = vec![];
    for (_, c, _) in elements(cues.as_deref().unwrap_or_default()).filter(|e| e.0 == 0xBB) {
        let Some(t) = find(c, 0xB3).map(uint) else { continue };
        for (_, p, _) in elements(c).filter(|e| e.0 == 0xB7) {
            if let (Some(n), Some(at)) = (find(p, 0xF7).map(uint), find(p, 0xF1).map(uint)) {
                let at = base.saturating_add(at);
                if n == numbers[0].0 && at < stamp.0 {
                    list.push((t as f64 * scale as f64 / 1e9, at));
                }
            }
        }
    }
    list.sort_by(|a, b| a.0.total_cmp(&b.0));
    list.dedup_by(|a, b| a.0 == b.0);
    // In the order of the file too, or it is not a list to go by.
    if !list.is_sorted_by_key(|c| c.1) {
        list.clear();
    }
    let mkv = Mkv { scale, webm, title: find(&info, 0x7BA9).map(|t| t.to_vec()), cues: list, numbers };
    let (mut lead, mut sound) = (lead.0, sound.into_iter().map(|s| s.0).collect::<Vec<_>>());
    let first = first.ok_or(Fault::Broken)?;

    if let (Some(length), false, true) = (length, mkv.cues.is_empty(), lead.kind == Kind::Video) {
        let step = match mkv.numbers[0].1 {
            Some(d) => d as f64 / 1e9,
            // Nobody says how many pictures a second has, so the first ones are looked at.
            None => {
                let mut s = Scan::new(&mut w, &mkv);
                s.run(first, Some(0.5))?;
                let mut t: Vec<i64> = s.found[0].iter().map(|p| p.at).collect();
                t.sort_unstable();
                usual(&t).map_or(1.0 / 30.0, |t| t as f64 / RATE as f64)
            }
        };
        let step = step.max(length / PACKETS as f64).max(0.001);
        let keys: Vec<f64> = mkv.cues.iter().map(|c| c.0).filter(|c| *c < length).collect();
        let mut shown = vec![];
        for (i, k) in keys.iter().enumerate() {
            let end = keys.get(i + 1).copied().unwrap_or(length);
            // Rounded times: the last one before the next key picture is not that one itself.
            let n = ((end - k) / step).round().max(1.0) as usize;
            shown.extend((0..n).map(|n| k + n as f64 * step));
        }
        return Ok(Source::rough(path, stamp, lead, sound, all, mkv, length, shown, keys));
    }
    let mut s = Scan::new(&mut w, &mkv);
    s.run(first, None)?;
    let found = s.found;
    fill(&mut lead, &mut sound, found);
    if lead.packets.is_empty() {
        return Err(Fault::Broken);
    }
    sound.retain(|t| !t.packets.is_empty());
    let mut mkv = mkv;
    mkv.cues.clear();
    Ok(Source::whole(path, stamp, lead, sound, all, mkv))
}

/// `None` for a track that is not taken along.
/// A track, its number, and how many nanoseconds each of its pictures is there.
type Told = (Track, (u64, Option<u64>));
fn track(e: &[u8]) -> Result<Option<Told>, Fault> {
    let kind = match find(e, 0x83).map(uint) {
        Some(1) => Kind::Video,
        Some(2) => Kind::Sound,
        _ => return Ok(None),
    };
    let n = find(e, 0xD7).map(uint).filter(|n| (1..127).contains(n)).ok_or(Fault::Broken)?;
    for (_, c, _) in elements(find(e, 0x6D80).unwrap_or_default()).filter(|c| c.0 == 0x6240) {
        if find(c, 0x5033).map(uint) == Some(1) {
            return Err(Fault::Locked);
        }
    }
    let codec = String::from_utf8_lossy(find(e, 0x86).ok_or(Fault::Broken)?).trim_end_matches('\0').to_string();
    let v = find(e, 0xE0).unwrap_or_default();
    if find(v, 0x53C0).map(uint).unwrap_or(0) != 0 {
        // What can be seen through is kept beside the pictures.
        return Err(Fault::Unusual);
    }
    let get = |id| find(v, id).map(uint).filter(|v| (1..65536).contains(v)).map(|v| v as u32);
    let (pw, ph) = (get(0xB0).unwrap_or(0), get(0xBA).unwrap_or(0));
    // Pixels are not always square. Other units than pixels only give the shape.
    let size = match (get(0x54B0), get(0x54BA)) {
        (Some(w), Some(h)) if find(v, 0x54B2).map_or(0, uint) == 0 => (w, h),
        (Some(w), Some(h)) => ((ph as u64 * w as u64 / h as u64) as u32, ph),
        _ => (pw, ph),
    };
    let four = match codec.as_str() {
        "V_MPEG4/ISO/AVC" => "avc1",
        "V_MPEGH/ISO/HEVC" => "hvc1",
        "V_VP8" => "vp08",
        "V_VP9" => "vp09",
        "V_AV1" => "av01",
        c => c,
    };
    // What a player has to know to unpack it. The rest is names and languages.
    let mut alike = vec![];
    for (id, _, whole) in elements(e) {
        match id {
            0x86 | PRIVATE | 0x6D80 | 0xE1 => alike.extend(whole),
            0xE0 => elements(whole.get(whole.len() - v.len()..).unwrap_or_default()).filter(|x| matches!(x.0, 0xB0 | 0xBA)).for_each(|x| alike.extend(x.2)),
            _ => {}
        }
    }
    let long = find(e, 0x23E383).map(uint).filter(|d| (1000..60_000_000_000).contains(d));
    let t = Track {
        kind,
        codec: four.into(),
        size: if kind == Kind::Video { size } else { (0, 0) },
        rate: RATE,
        packets: vec![],
        zero: 0,
        until: FAR,
        head: vec![],
        language: 0,
        handler: vec![],
        media: vec![],
        // Without a sum over all of it, which would be wrong after a change, and without empty room.
        describe: elements(e).filter(|x| !matches!(x.0, 0xBF | 0xEC)).flat_map(|x| x.2.to_vec()).collect(),
        alike,
        id: n as u32,
        // Sound is heard this much earlier than it is written down for.
        delay: find(e, 0x56AA).map_or(0, uint).min(1_000_000_000) as i64 / 1000,
    };
    Ok(Some((t, (n, long))))
}

/// The step that is in the middle of all steps.
fn usual(times: &[i64]) -> Option<i64> {
    let mut d: Vec<i64> = times.windows(2).map(|t| t[1] - t[0]).filter(|d| *d > 0).collect();
    let n = d.len() / 2;
    (!d.is_empty()).then(|| *d.select_nth_unstable(n).1)
}

/// Goes through groups of packets.
struct Scan<'a> {
    w: &'a mut Walk,
    m: &'a Mkv,
    found: Vec<Vec<Packet>>,
    /// The byte after the last group that was looked at.
    done: u64,
}
impl<'a> Scan<'a> {
    fn new(w: &'a mut Walk, m: &'a Mkv) -> Scan<'a> {
        Scan { w, m, found: vec![vec![]; m.numbers.len()], done: 0 }
    }
    /// From the inside of a group on, up to a place where everything until this second is there, or to the end.
    fn run(&mut self, inside: u64, until: Option<f64>) -> Result<(), Fault> {
        self.w.go(inside)?;
        let since = self.found[0].len();
        let mut time = 0i64;
        let ticks = |raw: i64, scale: u64| (raw as i128 * scale as i128 / 1000).clamp(0, FAR as i128 - 1) as i64;
        loop {
            let at = self.w.at;
            // A recording that was cut off, or something else behind it: what came before is fine.
            let Ok(Some((id, long))) = self.w.head() else { break };
            let end = long.and_then(|l| self.w.at.checked_add(l));
            match id {
                CLUSTER => {
                    self.done = at;
                    if until.is_some_and(|t| self.enough(since, t, ticks(time, self.m.scale) as f64 / RATE as f64)) {
                        return Ok(());
                    }
                }
                TIME => time = uint(&self.w.body(long.filter(|l| *l <= 8))?).min(FAR as u64) as i64,
                SIMPLE | GROUP => {
                    let Some(end) = end.filter(|e| *e <= self.w.len) else { break };
                    let (mut key, mut wide, mut block) = (true, None, (self.w.at, end));
                    if id == GROUP {
                        block = (0, 0);
                        while self.w.at < end {
                            let Some((id, long)) = self.w.head()? else { return Err(Fault::Broken) };
                            let to = long.and_then(|l| self.w.at.checked_add(l)).filter(|t| *t <= end).ok_or(Fault::Broken)?;
                            match id {
                                BLOCK => block = (self.w.at, to),
                                0x9B if to - self.w.at <= 8 => {
                                    wide = Some(uint(&self.w.body(long)?));
                                    continue;
                                }
                                0xFB => key = false,
                                _ => {}
                            }
                            self.w.go(to)?;
                        }
                        self.w.go(block.0)?;
                    }
                    if block.1 > block.0 {
                        self.block(block.1, time, id == SIMPLE, key, wide)?;
                    }
                    self.w.go(end)?;
                }
                _ => {
                    let Some(end) = end.filter(|e| *e <= self.w.len) else { break };
                    self.w.go(end)?;
                }
            }
        }
        self.done = self.w.len;
        Ok(())
    }
    /// Whether the pictures until `t` and the sound to them are there, and what is needed to see where a piece can end.
    fn enough(&self, since: usize, t: f64, now: f64) -> bool {
        let new = &self.found[0][since..];
        let to = (t * RATE as f64) as i64;
        now >= t + APART && new.iter().position(|p| p.key && p.at >= to).is_some_and(|k| new.len() - k > SCATTER)
    }
    fn block(&mut self, end: u64, time: i64, simple: bool, key: bool, wide: Option<u64>) -> Result<(), Fault> {
        let mut h = [0; 16];
        let n = self.w.peek((end - self.w.at) as usize, &mut h)?;
        let (Some((Some(track), a)), true) = (number(&h[..n]), n >= 4) else { return Err(Fault::Broken) };
        let Some(lane) = self.m.numbers.iter().position(|x| x.0 == track) else { return Ok(()) };
        let (Some(rel), Some(flags)) = (h.get(a..a + 2).map(|b| i16::from_be_bytes([b[0], b[1]])), h.get(a + 2).filter(|_| n >= a + 3)) else { return Err(Fault::Broken) };
        let mut at = self.w.at + a as u64 + 3;
        let scale = self.m.scale;
        let us = |raw: i64| (raw as i128 * scale as i128 / 1000).clamp(0, FAR as i128 - 1) as i64;
        let start = us(time.saturating_add(rel as i64));
        let key = if simple { flags & 0x80 != 0 } else { key };
        let sizes = match flags & 6 {
            0 => vec![end - at],
            lacing => {
                self.w.go(at)?;
                let b = self.w.body(Some((end - at).min(2048)))?;
                let (sizes, used) = laces(&b, lacing, end - at).ok_or(Fault::Broken)?;
                at += used;
                sizes
            }
        };
        let step = self.m.numbers[lane].1.map(|d| d as f64 / 1000.0);
        let step = step.or(wide.map(|d| us(d as i64) as f64 / sizes.len() as f64)).unwrap_or(0.0);
        let long = match (wide, sizes.len()) {
            (Some(d), 1) => us(d as i64).min(u32::MAX as i64) as u32,
            _ => step.min(u32::MAX as f64) as u32,
        };
        for (i, size) in sizes.into_iter().enumerate() {
            let size = u32::try_from(size).map_err(|_| Fault::Broken)?;
            self.found[lane].push(Packet { offset: at, size, count: 1, at: start + (step * i as f64).round() as i64, late: 0, long, key });
            at += size as u64;
        }
        if self.found[lane].len() > PACKETS {
            return Err(Fault::Broken);
        }
        Ok(())
    }
}
/// Several small packets in one: how long each is, and how many bytes it took to say so.
fn laces(b: &[u8], how: u8, all: u64) -> Option<(Vec<u64>, u64)> {
    let count = *b.first()? as usize + 1;
    let mut at = 1;
    let mut v: Vec<u64> = vec![];
    match how {
        4 => {
            let each = (all - 1) / count as u64;
            return (all - 1).is_multiple_of(count as u64).then(|| (vec![each; count], 1));
        }
        2 => {
            for _ in 1..count {
                let mut n = 0;
                loop {
                    let b = *b.get(at)?;
                    at += 1;
                    n += b as u64;
                    if b < 255 {
                        break;
                    }
                }
                v.push(n);
            }
        }
        _ => {
            for i in 1..count {
                let (n, long) = number(b.get(at..)?)?;
                at += long;
                // The first as it is, the others by how much they differ from the one before.
                let n = n? as i64;
                v.push(if i == 1 { n as u64 } else { u64::try_from(*v.last()? as i64 + n - ((1i64 << (7 * long - 1)) - 1)).ok()? });
            }
        }
    }
    let used = v.iter().try_fold(at as u64, |a, n| a.checked_add(*n))?;
    v.push(all.checked_sub(used)?);
    Some((v, at as u64))
}

/// Packets into their tracks, and how long each of them is, which the file rarely says.
fn fill(lead: &mut Track, sound: &mut [Track], found: Vec<Vec<Packet>>) {
    for (t, mut p) in std::iter::once(lead).chain(sound).zip(found) {
        let mut times: Vec<i64> = p.iter().map(|p| p.at).collect();
        times.sort_unstable();
        let step = usual(&times).unwrap_or(0);
        for p in &mut p {
            let next = times.get(times.partition_point(|t| *t <= p.at)).map(|t| t - p.at);
            // A longer way to the next one is a gap.
            p.long = match next {
                Some(n) if n <= step * 5 / 2 || t.kind == Kind::Video && p.long == 0 => n,
                _ if p.long > 0 => p.long as i64,
                _ => step,
            }
            .clamp(0, u32::MAX as i64) as u32;
        }
        t.packets = p;
    }
}

/// The same source with all packets that these pieces need.
pub(crate) fn gather(s: &Source, m: &Mkv, f: File, pieces: &[Piece]) -> Result<Source, Fault> {
    let mut w = Walk::new(f, s.stamp.0);
    let mut scan = Scan::new(&mut w, m);
    let mut wanted: Vec<Piece> = pieces.to_vec();
    wanted.sort_by(|a, b| a.from.total_cmp(&b.from));
    for p in wanted {
        let i = m.cues.partition_point(|c| c.0 <= p.from - APART).saturating_sub(1);
        // Never back over what is there already.
        let at = m.cues.get(i).ok_or(Fault::Broken)?.1.max(scan.done);
        if at >= scan.w.len {
            break;
        }
        scan.w.go(at)?;
        match scan.w.head()? {
            Some((CLUSTER, _)) => {}
            _ => return Err(Fault::Broken),
        }
        let inside = scan.w.at;
        scan.run(inside, Some(p.to))?;
    }
    let found = scan.found;
    let (mut lead, mut sound) = (s.lead.clone(), s.sound.clone());
    fill(&mut lead, &mut sound, found);
    Ok(s.with(lead, sound))
}

// Writing.

fn size(n: u64) -> [u8; 8] {
    (n | 1 << 56).to_be_bytes()
}
fn put(out: &mut Vec<u8>, id: u32, body: &[u8]) {
    let id = id.to_be_bytes();
    out.extend(&id[id.iter().position(|b| *b != 0).unwrap_or(3)..]);
    // The shortest way to write a length, but not the one that means "unknown".
    let n = body.len() as u64;
    let long = (1..8).find(|l| n < (1 << (7 * l)) - 1).unwrap_or(8);
    out.extend(&(n | 1 << (7 * long)).to_be_bytes()[8 - long..]);
    out.extend(body);
}
fn put_uint(out: &mut Vec<u8>, id: u32, v: u64) {
    let b = v.to_be_bytes();
    put(out, id, &b[b.iter().position(|b| *b != 0).unwrap_or(7)..]);
}
fn nested(out: &mut Vec<u8>, id: u32, fill: impl FnOnce(&mut Vec<u8>)) {
    let mut b = vec![];
    fill(&mut b);
    put(out, id, &b);
}

/// What the description says, with other settings for unpacking.
pub(crate) fn describe(entry: &[u8], private: &[u8]) -> Vec<u8> {
    let mut out = vec![];
    for (id, _, whole) in elements(entry) {
        if id == PRIVATE {
            put(&mut out, PRIVATE, private);
        } else {
            out.extend(whole);
        }
    }
    out
}
pub(crate) fn private(entry: &[u8]) -> Option<&[u8]> {
    // Packets that are packed once more are not to be looked into.
    find(entry, 0x6D80).is_none().then(|| find(entry, PRIVATE)).flatten()
}

/// One packet with what goes in front of it.
struct Block {
    lane: usize,
    packet: usize,
    time: i64,
    key: bool,
}
struct Cluster {
    time: i64,
    blocks: Vec<Block>,
    bytes: u64,
}
/// A group ends after so many bytes or milliseconds, and before a key picture.
const HEAVY: u64 = 5 << 20;
const LONG: i64 = 5000;

/// Writes what stands in front of a packet, and then the packet: of this lane, the one with this number.
pub(crate) type Copy<'a> = dyn FnMut(&mut dyn Write, &[u8], usize, usize) -> Result<(), Fault> + 'a;

/// Writes everything but the packets themselves; `copy` brings those, by lane and place, in the order of the file.
pub(crate) fn write(first: &Source, m: &Mkv, describe: &[Vec<u8>], lanes: &[Lane], out: &mut dyn Write, copy: &mut Copy) -> Result<u64, Fault> {
    let raw = |seconds: f64| (seconds * 1e9 / m.scale as f64).round() as i64;
    let mut blocks: Vec<(i64, Block)> = vec![];
    for (l, lane) in lanes.iter().enumerate() {
        for (i, p) in lane.packets.iter().enumerate() {
            let shown = p.packet.at + p.packet.late as i64 - lane.from;
            let time = raw(lane.wait + shown as f64 / RATE as f64);
            // The first sound can begin a little before the pictures, and there is no time before zero.
            if time >= 0 {
                blocks.push((p.packet.at - lane.from + (lane.wait * RATE as f64) as i64, Block { lane: l, packet: i, time, key: p.packet.key }));
            }
        }
    }
    // Sorted by when they are unpacked; every lane stays in its own order.
    blocks.sort_by_key(|b| (b.0, b.1.lane));
    let of = |b: &Block| lanes[b.lane].packets[b.packet].packet.size as u64 + 4;
    let mut clusters: Vec<Cluster> = vec![];
    for (_, b) in blocks {
        let bytes = of(&b);
        let ms = |t: i64| (t as i128 * m.scale as i128 / 1_000_000) as i64;
        let new = clusters.last().is_none_or(|c| {
            let away = b.time - c.time;
            c.bytes + bytes > HEAVY || ms(away) > LONG || !(-30_000..30_000).contains(&away) || b.lane == 0 && b.key && first.lead.kind == Kind::Video
        });
        if new {
            clusters.push(Cluster { time: b.time, blocks: vec![], bytes: 0 });
        }
        if let Some(c) = clusters.last_mut() {
            c.bytes += bytes;
            c.blocks.push(b);
        }
    }

    let length = lanes.iter().map(|l| l.wait + l.shown as f64 / RATE as f64).fold(0.0, f64::max);
    let mut head = vec![];
    nested(&mut head, EBML, |b| {
        for (id, v) in [(0x4286, 1), (0x42F7, 1), (0x42F2, 4), (0x42F3, 8)] {
            put_uint(b, id, v);
        }
        put(b, 0x4282, if m.webm { b"webm" } else { b"matroska" });
        put_uint(b, 0x4287, 4);
        put_uint(b, 0x4285, 2);
    });
    let mut info = vec![];
    nested(&mut info, INFO, |b| {
        put_uint(b, 0x2AD7B1, m.scale);
        put(b, 0x4489, &(length * 1e9 / m.scale as f64).to_bits().to_be_bytes());
        put(b, 0x4D80, b"Skew");
        put(b, 0x5741, b"Skew");
        if let Some(t) = &m.title {
            put(b, 0x7BA9, t);
        }
    });
    let mut tracks = vec![];
    nested(&mut tracks, TRACKS, |b| describe.iter().zip(lanes).filter(|d| !d.1.packets.is_empty()).for_each(|d| put(b, ENTRY, d.0)));
    // Numbers of a fixed length, so that where things are does not depend on where they are.
    let wide = |c: &Cluster| 4 + 8 + stamp(c).len() as u64 + c.blocks.iter().map(|b| 1 + 8 + of(b)).sum::<u64>();
    let cues = |begin: u64| {
        let mut at = begin;
        let mut v = vec![];
        nested(&mut v, CUES, |b| {
            for c in &clusters {
                if let Some(k) = c.blocks.iter().find(|b| b.lane == 0 && b.key) {
                    nested(b, 0xBB, |b| {
                        put(b, 0xB3, &(k.time as u64).to_be_bytes());
                        nested(b, 0xB7, |b| {
                            put_uint(b, 0xF7, m.numbers[0].0);
                            put(b, 0xF1, &at.to_be_bytes());
                        });
                    });
                }
                at += wide(c);
            }
        });
        v
    };
    let seek = |info_at: u64, tracks_at: u64, cues_at: u64| {
        let mut v = vec![];
        nested(&mut v, SEEK_HEAD, |b| {
            for (id, at) in [(INFO, info_at), (TRACKS, tracks_at), (CUES, cues_at)] {
                nested(b, 0x4DBB, |b| {
                    put(b, 0x53AB, &id.to_be_bytes());
                    put(b, 0x53AC, &at.to_be_bytes());
                });
            }
        });
        v
    };
    let n = seek(0, 0, 0).len() as u64;
    let (tracks_at, cues_at) = (n + info.len() as u64, n + (info.len() + tracks.len()) as u64);
    let begin = cues_at + cues(0).len() as u64;
    let all = begin + clusters.iter().map(&wide).sum::<u64>();
    head.extend(SEGMENT.to_be_bytes());
    head.extend(size(all));
    let total = head.len() as u64 + all;
    head.extend(seek(n, tracks_at, cues_at));
    head.extend(info);
    head.extend(tracks);
    head.extend(cues(begin));
    out.write_all(&head).map_err(Fault::write)?;
    for c in &clusters {
        let mut front = CLUSTER.to_be_bytes().to_vec();
        front.extend(size(wide(c) - 12));
        front.extend(stamp(c));
        for b in &c.blocks {
            front.push(SIMPLE as u8);
            front.extend(size(of(b)));
            front.push(0x80 | m.numbers[b.lane].0 as u8);
            front.extend(((b.time - c.time) as i16).to_be_bytes());
            front.push(if b.key { 0x80 } else { 0 });
            copy(out, &front, b.lane, b.packet)?;
            front.clear();
        }
    }
    Ok(total)
}
fn stamp(c: &Cluster) -> Vec<u8> {
    let mut v = vec![];
    put_uint(&mut v, TIME, c.time as u64);
    v
}
