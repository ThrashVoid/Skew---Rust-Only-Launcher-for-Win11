//! What is in a video, and how to read the table of contents of an MP4 or MOV file. A file can claim anything, so every length is checked.
use crate::mkv::{self, Mkv};
use crate::{Fault, Piece};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// A table larger than this is a mistake: a whole day of video needs some 60 MB.
const TABLE: u64 = 400 << 20;
/// Sound without packing has a "sample" for every 1/48000 of a second. They are taken this many at a time.
const BUNDLE: u32 = 1024;
pub(crate) const PACKETS: usize = 40_000_000;
/// No moment is later than this, so that sums of a few of them always fit.
pub(crate) const FAR: i64 = 1 << 50;

/// A packed picture, or a little sound.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Packet {
    pub offset: u64,
    pub size: u32,
    /// How many samples of the file this is; more than one only for sound that is not packed.
    pub count: u32,
    /// When it is unpacked, and how much later it is shown, in ticks of the track.
    pub at: i64,
    pub late: i32,
    pub long: u32,
    pub key: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Video,
    Sound,
    Other,
}

#[derive(Clone, Debug)]
pub struct Track {
    pub kind: Kind,
    /// Four letters: `avc1`, `hvc1`, `mp4a`.
    pub codec: String,
    /// As it is shown, so a video held upright is higher than wide.
    pub size: (u32, u32),
    /// Ticks in a second.
    pub(crate) rate: u32,
    pub(crate) packets: Vec<Packet>,
    /// The tick that is shown at the very beginning.
    pub(crate) zero: i64,
    /// What comes later is not shown.
    pub(crate) until: i64,
    /// Boxes that go into the new file as they are.
    pub(crate) head: Vec<u8>,
    pub(crate) language: u16,
    pub(crate) handler: Vec<u8>,
    pub(crate) media: Vec<Vec<u8>>,
    pub(crate) describe: Vec<u8>,
    /// The same without what differs between two recordings of the same camera.
    pub(crate) alike: Vec<u8>,
    pub(crate) id: u32,
    /// How much of the beginning is thrown away by whoever unpacks it, where the times do not say so.
    pub(crate) delay: i64,
}
impl Track {
    /// When a packet is shown.
    pub(crate) fn shown(&self, p: &Packet) -> i64 {
        p.at + p.late as i64 - self.zero
    }
    pub(crate) fn seconds(&self, ticks: i64) -> f64 {
        ticks as f64 / self.rate as f64
    }
    pub(crate) fn ticks(&self, seconds: f64) -> i64 {
        (seconds * self.rate as f64).round() as i64
    }
    /// Settings for unpacking H.264, as they are inside of the description.
    pub(crate) fn private(&self) -> Option<&[u8]> {
        if self.head.is_empty() {
            return mkv::private(&self.describe);
        }
        // Eight bytes, the entry with its name, 78 bytes of numbers, and then boxes.
        let entry = boxes(self.describe.get(8..)?).next()?.1;
        find(entry.get(78..)?, b"avcC")
    }
    pub(crate) fn with_private(&self, new: &[u8]) -> Vec<u8> {
        if self.head.is_empty() {
            return mkv::describe(&self.describe, new);
        }
        let mut out = self.describe.get(..8).unwrap_or_default().to_vec();
        for (name, entry, _) in boxes(self.describe.get(8..).unwrap_or_default()) {
            let mut b = entry.get(..78).unwrap_or_default().to_vec();
            for (name, _, whole) in boxes(entry.get(78..).unwrap_or_default()) {
                if &name == b"avcC" {
                    b.extend((new.len() as u32 + 8).to_be_bytes());
                    b.extend(b"avcC");
                    b.extend(new);
                } else {
                    b.extend(whole);
                }
            }
            out.extend((b.len() as u32 + 8).to_be_bytes());
            out.extend(name);
            out.extend(b);
        }
        out
    }
}

/// A video that can be cut.
#[derive(Debug)]
pub struct Source {
    pub path: PathBuf,
    /// In seconds.
    pub length: f64,
    pub bytes: u64,
    /// The track everything is measured by: the pictures, or the sound if there are none.
    pub(crate) lead: Track,
    pub(crate) sound: Vec<Track>,
    /// How many tracks are not taken along: subtitles, positions, thumbnails.
    pub left_out: usize,
    pub(crate) brand: Vec<u8>,
    pub(crate) movie: Vec<u8>,
    pub(crate) notes: Vec<Vec<u8>>,
    pub(crate) stamp: (u64, Option<SystemTime>),
    /// When each picture is shown, in order, and which of them are key pictures.
    shown: Vec<f64>,
    keys: Vec<f64>,
    /// The earliest picture among this packet and all after it.
    pub(crate) lows: Vec<i64>,
    pub(crate) mkv: Option<Mkv>,
    /// Only the key pictures are known for sure. The packets are looked for when a piece needs them.
    pub(crate) rough: bool,
}

pub(crate) fn stamp(f: &File) -> std::io::Result<(u64, Option<SystemTime>)> {
    let m = f.metadata()?;
    Ok((m.len(), m.modified().ok()))
}

impl Source {
    pub fn open(path: &Path) -> Result<Source, Fault> {
        let mut f = File::open(path).map_err(Fault::read)?;
        let stamp = stamp(&f).map_err(Fault::read)?;
        let mut start = [0; 4];
        if stamp.0 >= 4 {
            f.read_exact(&mut start).map_err(Fault::read)?;
            if mkv::is(&start) {
                f.seek(SeekFrom::Start(0)).map_err(Fault::read)?;
                return mkv::open(path, f, stamp);
            }
        }
        let top = Top::read(&mut f, stamp.0)?;
        let Some(moov) = top.moov else {
            // Without a table: either another kind of file, or one whose end was never written.
            return Err(if top.known { Fault::Broken } else { Fault::Unknown });
        };
        let mut movie = None;
        let (mut tracks, mut notes, mut defaults) = (vec![], vec![], vec![]);
        for (kind, body, whole) in boxes(&moov) {
            match &kind {
                b"cmov" => return Err(Fault::Unusual),
                b"mvhd" => movie = Some(body.to_vec()),
                b"udta" | b"meta" => notes.push(whole.to_vec()),
                b"mvex" => defaults.extend(boxes(body).filter(|b| &b.0 == b"trex").filter_map(|b| Defaults::read(b.1))),
                _ => {}
            }
        }
        let movie = movie.ok_or(Fault::Broken)?;
        let ticks = if movie.first() == Some(&1) { be32(&movie, 20) } else { be32(&movie, 12) }.filter(|t| *t > 0).ok_or(Fault::Broken)?;
        for (_, body, _) in boxes(&moov).filter(|b| &b.0 == b"trak") {
            // What cannot be understood matters only if it is a picture or a sound.
            match track(body, ticks) {
                Ok(t) => tracks.push(t),
                Err((Kind::Other, _)) => tracks.push(None),
                Err((_, e)) => return Err(e),
            }
        }
        for (at, moof) in &top.parts {
            part(moof, *at, stamp.0, &defaults, &mut tracks)?;
        }
        let all = tracks.len();
        let mut tracks: Vec<Track> = tracks.into_iter().flatten().filter(|t| !t.packets.is_empty()).collect();
        for t in &tracks {
            if t.packets.iter().any(|p| p.offset.checked_add(p.size as u64).is_none_or(|e| e > stamp.0) || !(0..FAR).contains(&p.at)) {
                return Err(Fault::Broken);
            }
        }
        // A cover is a video track too, of one picture.
        let most = tracks.iter().filter(|t| t.kind == Kind::Video).map(|t| t.packets.len()).max();
        let lead = tracks.iter().position(|t| t.kind == Kind::Video && Some(t.packets.len()) == most).or_else(|| tracks.iter().position(|t| t.kind == Kind::Sound));
        let lead = tracks.remove(lead.ok_or(Fault::Broken)?);
        tracks.retain(|t| t.kind == Kind::Sound);
        Ok(Source::new(path, stamp, lead, tracks, all, top.brand, movie, notes))
    }
    #[allow(clippy::too_many_arguments)]
    fn new(path: &Path, stamp: (u64, Option<SystemTime>), lead: Track, sound: Vec<Track>, all: usize, brand: Vec<u8>, movie: Vec<u8>, notes: Vec<Vec<u8>>) -> Source {
        let end = lead.packets.iter().map(|p| lead.shown(p) + p.long as i64).max().unwrap_or(0);
        let mut lows = vec![end; lead.packets.len() + 1];
        for (i, p) in lead.packets.iter().enumerate().rev() {
            lows[i] = lows[i + 1].min(lead.shown(p));
        }
        let times = |only_keys: bool| {
            let mut v: Vec<f64> = lead.packets.iter().filter(|p| p.key || !only_keys).map(|p| lead.shown(p)).filter(|t| (0..lead.until).contains(t)).map(|t| lead.seconds(t)).collect();
            v.sort_by(f64::total_cmp);
            v
        };
        let (shown, keys) = (times(false), times(true));
        let left_out = all - sound.len() - 1;
        Source { path: path.into(), length: lead.seconds(end.min(lead.until)), bytes: stamp.0, lead, sound, left_out, brand, movie, notes, stamp, shown, keys, lows, mkv: None, rough: false }
    }
    pub(crate) fn whole(path: &Path, stamp: (u64, Option<SystemTime>), lead: Track, sound: Vec<Track>, all: usize, mkv: Mkv) -> Source {
        let mut s = Source::new(path, stamp, lead, sound, all, vec![], vec![], vec![]);
        s.mkv = Some(mkv);
        s
    }
    /// Known so far: how long it is, the key pictures, and about when the others are shown.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn rough(path: &Path, stamp: (u64, Option<SystemTime>), lead: Track, sound: Vec<Track>, all: usize, mkv: Mkv, length: f64, shown: Vec<f64>, keys: Vec<f64>) -> Source {
        Source { length, shown, keys, rough: true, ..Source::whole(path, stamp, lead, sound, all, mkv) }
    }
    /// With these packets, which are enough for some pieces.
    pub(crate) fn with(&self, lead: Track, sound: Vec<Track>) -> Source {
        let all = self.left_out + sound.len() + 1;
        let new = Source::new(&self.path, self.stamp, lead, sound, all, vec![], vec![], vec![]);
        Source { length: self.length, shown: self.shown.clone(), keys: self.keys.clone(), mkv: self.mkv.clone(), ..new }
    }
    /// The same source with every packet that these pieces need, unless it has them already.
    pub fn near(&self, pieces: &[Piece]) -> Result<Option<Source>, Fault> {
        let Some(m) = self.mkv.as_ref().filter(|_| self.rough) else { return Ok(None) };
        let f = File::open(&self.path).map_err(Fault::read)?;
        if stamp(&f).map_err(Fault::read)? != self.stamp {
            return Err(Fault::Changed);
        }
        mkv::gather(self, m, f, pieces).map(Some)
    }

    /// The pictures, if there are any.
    pub fn video(&self) -> Option<&Track> {
        (self.lead.kind == Kind::Video).then_some(&self.lead)
    }
    /// All sound there is; languages are tracks of their own.
    pub fn sounds(&self) -> impl Iterator<Item = &Track> {
        self.sound.iter().chain((self.lead.kind == Kind::Sound).then_some(&self.lead))
    }
    /// Pictures in a second, on average.
    pub fn pace(&self) -> f64 {
        self.shown.len() as f64 / self.length.max(0.001)
    }
    /// Where a piece can begin.
    pub fn keys(&self) -> &[f64] {
        &self.keys
    }
    /// The picture that is on screen at this time.
    pub fn picture(&self, t: f64) -> usize {
        self.shown.partition_point(|s| *s <= t + 0.0005).saturating_sub(1)
    }
    /// When a picture begins; past the last one, the end.
    pub fn time(&self, picture: usize) -> f64 {
        self.shown.get(picture).copied().unwrap_or(self.length)
    }
    /// The nearest place before or after `t` where a piece can begin.
    pub fn key_before(&self, t: f64) -> Option<f64> {
        self.keys[..self.keys.partition_point(|k| *k < t - 0.0005)].last().copied()
    }
    pub fn key_after(&self, t: f64) -> Option<f64> {
        self.keys.get(self.keys.partition_point(|k| *k <= t + 0.0005)).copied()
    }
}

// Boxes: four bytes of length, four letters, then what is in it.

type Name = [u8; 4];
pub(crate) fn be32(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(at..at.checked_add(4)?)?.try_into().ok()?))
}
fn be64(b: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_be_bytes(b.get(at..at.checked_add(8)?)?.try_into().ok()?))
}
fn be16(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes(b.get(at..at.checked_add(2)?)?.try_into().ok()?))
}
/// Name, inside, and all of it.
fn boxes(mut b: &[u8]) -> impl Iterator<Item = (Name, &[u8], &[u8])> {
    std::iter::from_fn(move || {
        let name: Name = b.get(4..8)?.try_into().ok()?;
        let (head, long) = match be32(b, 0)? {
            0 => (8, b.len()),
            1 => (16, usize::try_from(be64(b, 8)?).ok()?),
            n => (8, n as usize),
        };
        let whole = b.get(..long)?;
        let inside = whole.get(head..)?;
        b = &b[long..];
        Some((name, inside, whole))
    })
}
fn find<'a>(b: &'a [u8], name: &Name) -> Option<&'a [u8]> {
    boxes(b).find(|x| &x.0 == name).map(|x| x.1)
}

#[derive(Default)]
struct Top {
    known: bool,
    brand: Vec<u8>,
    moov: Option<Vec<u8>>,
    /// Files that were written while they grew have further tables between the pictures.
    parts: Vec<(u64, Vec<u8>)>,
}
impl Top {
    fn read(f: &mut File, len: u64) -> Result<Top, Fault> {
        let mut t = Top::default();
        let (mut at, mut held) = (0u64, 0u64);
        while at + 8 <= len {
            f.seek(SeekFrom::Start(at)).map_err(Fault::read)?;
            let mut h = [0u8; 16];
            let n = (len - at).min(16) as usize;
            f.read_exact(&mut h[..n]).map_err(Fault::read)?;
            let name: Name = h[4..8].try_into().unwrap_or_default();
            let (head, long) = match be32(&h, 0) {
                Some(0) => (8, len - at),
                Some(1) if n == 16 => (16, be64(&h, 8).unwrap_or(0)),
                Some(n) => (8, n as u64),
                None => break,
            };
            let ours = matches!(&name, b"ftyp" | b"moov" | b"mdat" | b"moof" | b"free" | b"skip" | b"wide" | b"pnot" | b"styp" | b"sidx" | b"uuid" | b"meta" | b"udta" | b"mfra" | b"emsg" | b"prft");
            if at == 0 && !ours {
                return Ok(t);
            }
            t.known = true;
            if long < head {
                break;
            }
            if matches!(&name, b"ftyp" | b"moov" | b"moof") {
                held += long;
                if at + long > len || held > TABLE {
                    // The last part of a recording that was cut off. What came before it is fine.
                    if &name == b"moof" && at + long > len {
                        break;
                    }
                    return Err(Fault::Broken);
                }
                let mut body = vec![0; (long - head) as usize];
                f.seek(SeekFrom::Start(at + head)).map_err(Fault::read)?;
                f.read_exact(&mut body).map_err(Fault::read)?;
                match &name {
                    b"ftyp" => t.brand = body,
                    b"moov" => t.moov = Some(body),
                    _ => t.parts.push((at, body)),
                }
            }
            at = match at.checked_add(long) {
                Some(n) => n,
                None => break,
            };
        }
        Ok(t)
    }
}

/// `None` for a track that is not taken along.
fn track(b: &[u8], movie_ticks: u32) -> Result<Option<Track>, (Kind, Fault)> {
    let mut kind = Kind::Other;
    let r = (|| -> Result<Option<Track>, Fault> {
        let mdia = find(b, b"mdia").ok_or(Fault::Broken)?;
        let hdlr = find(mdia, b"hdlr").ok_or(Fault::Broken)?;
        kind = match hdlr.get(8..12) {
            Some(b"vide") => Kind::Video,
            Some(b"soun") => Kind::Sound,
            _ => return Ok(None),
        };
        let head = find(b, b"tkhd").ok_or(Fault::Broken)?.to_vec();
        let id = be32(&head, if head.first() == Some(&1) { 20 } else { 12 }).ok_or(Fault::Broken)?;
        let mdhd = find(mdia, b"mdhd").ok_or(Fault::Broken)?;
        let (rate, language) = if mdhd.first() == Some(&1) { (be32(mdhd, 20), be16(mdhd, 32)) } else { (be32(mdhd, 12), be16(mdhd, 20)) };
        let rate = rate.filter(|r| *r > 0).ok_or(Fault::Broken)?;
        let minf = find(mdia, b"minf").ok_or(Fault::Broken)?;
        let stbl = find(minf, b"stbl").ok_or(Fault::Broken)?;
        // The pictures can be in another file altogether.
        if let Some(d) = find(minf, b"dinf").and_then(|d| find(d, b"dref")) {
            if boxes(d.get(8..).unwrap_or_default()).any(|r| r.1.get(3).is_some_and(|f| f & 1 == 0)) {
                return Err(Fault::Unusual);
            }
        }
        let describe = find(stbl, b"stsd").ok_or(Fault::Broken)?;
        let mut kinds = boxes(describe.get(8..).unwrap_or_default());
        let (codec, inside, _) = kinds.next().ok_or(Fault::Broken)?;
        if matches!(&codec, b"encv" | b"enca" | b"drmi" | b"drms") {
            return Err(Fault::Locked);
        }
        if kinds.next().is_some() {
            return Err(Fault::Unusual);
        }
        // Sound that is not packed: how many bytes one moment of it has.
        let raw = kind == Kind::Sound && matches!(&codec, b"sowt" | b"twos" | b"lpcm" | b"in24" | b"in32" | b"fl32" | b"fl64" | b"raw " | b"ipcm" | b"fpcm" | b"ulaw" | b"alaw" | b"NONE");
        let frame = match (be16(inside, 8), be16(inside, 16), be16(inside, 18)) {
            _ if !raw => 0,
            (Some(2), ..) => be32(inside, 28 + 28).unwrap_or(0),
            (_, Some(ch), Some(bits)) => ch as u32 * (bits as u32).div_ceil(8),
            _ => 0,
        };
        let packets = table(stbl, raw, frame)?;
        let (zero, until) = shown(b, rate, movie_ticks)?;
        let media = boxes(minf).filter(|x| matches!(&x.0, b"vmhd" | b"smhd" | b"gmhd" | b"hdlr")).map(|x| x.2.to_vec()).collect();
        let size = if kind == Kind::Video { shape(&head) } else { (0, 0) };
        let codec = codec.iter().map(|c| *c as char).collect();
        Ok(Some(Track {
            kind,
            codec,
            size,
            rate,
            packets,
            zero,
            until,
            head,
            language: language.unwrap_or(0x55C4),
            handler: hdlr.to_vec(),
            media,
            describe: describe.to_vec(),
            alike: alike(inside, kind),
            id,
            delay: 0,
        }))
    })();
    r.map_err(|e| (kind, e))
}

/// What a player has to know to unpack a track, without how many bits a second it happened to need.
fn alike(entry: &[u8], kind: Kind) -> Vec<u8> {
    // In front of the boxes are a few numbers; how many depends on the version for sound.
    let head = match (kind, be16(entry, 8)) {
        (Kind::Video, _) => 78,
        (_, Some(1)) => 44,
        (_, Some(2)) => 64,
        _ => 28,
    };
    let mut out = entry[..head.min(entry.len())].to_vec();
    fn inside(b: &[u8], out: &mut Vec<u8>) {
        for (name, body, _) in boxes(b) {
            if &name == b"btrt" {
                continue;
            }
            out.extend(name);
            match &name {
                b"wave" => inside(body, out),
                b"esds" => {
                    let mut e = body.to_vec();
                    if let Some(at) = rates(&e) {
                        e.get_mut(at..at + 11).unwrap_or_default().fill(0);
                    }
                    out.extend(e);
                }
                _ => out.extend(body),
            }
        }
    }
    inside(entry.get(head..).unwrap_or_default(), &mut out);
    out
}
/// Where the bits a second are in an `esds` box: 3 and 4 are the names of what holds them.
fn rates(e: &[u8]) -> Option<usize> {
    // A length has seven bits in each byte, and the highest says that there is more.
    let skip = |mut at: usize| {
        while e.get(at)? & 0x80 != 0 {
            at += 1;
        }
        Some(at + 1)
    };
    let at = skip((e.get(4) == Some(&3)).then_some(5)?)? + 3;
    Some(skip((e.get(at) == Some(&4)).then_some(at + 1)?)? + 2)
}

/// Width and height after turning.
fn shape(head: &[u8]) -> (u32, u32) {
    let at = if head.first() == Some(&1) { 52 } else { 40 };
    let n = |i: usize| be32(head, at + i * 4).unwrap_or(0) as i32 as f64;
    let (a, b, c, d) = (n(0) / 65536.0, n(1) / 65536.0, n(3) / 65536.0, n(4) / 65536.0);
    let (w, h) = (n(9) / 65536.0, n(10) / 65536.0);
    let turned = (a * w + c * h).abs() < 1.0 && (b * w + d * h).abs() < 1.0;
    if turned {
        return (w as u32, h as u32);
    }
    ((a * w).abs().max((c * h).abs()).round() as u32, (b * w).abs().max((d * h).abs()).round() as u32)
}

/// Which tick is the beginning, and how long it is shown from there. A file can say that its first ticks are not to be
/// shown, or shown later; a phone does that when somebody shortens a video.
fn shown(b: &[u8], rate: u32, movie_ticks: u32) -> Result<(i64, i64), Fault> {
    let Some(l) = find(b, b"edts").and_then(|e| find(e, b"elst")) else { return Ok((0, FAR)) };
    let wide = l.first() == Some(&1);
    let step = if wide { 20 } else { 12 };
    let (mut wait, mut from, mut until) = (0i64, None, 0i64);
    for i in 0..(be32(l, 4).ok_or(Fault::Broken)? as usize).min(l.len() / step) {
        let at = 8 + i * step;
        let (long, time, speed) =
            if wide { (be64(l, at), be64(l, at + 8).map(|v| v as i64), be32(l, at + 16)) } else { (be32(l, at).map(|v| v as u64), be32(l, at + 4).map(|v| v as i32 as i64), be32(l, at + 8)) };
        let (Some(long), Some(time), Some(speed)) = (long, time, speed) else { return Err(Fault::Broken) };
        let long = (long as f64 * rate as f64 / movie_ticks as f64).round() as i64;
        if !(0..FAR).contains(&long) || !(-1..FAR).contains(&time) {
            return Err(Fault::Broken);
        }
        match (time, from) {
            (-1, None) => wait += long,
            _ if speed != 0x10000 => return Err(Fault::Unusual),
            (_, None) => (from, until) = (Some(time), time + long),
            // Goes on where the last one ended, as if there were only one.
            (t, Some(_)) if (t - until).abs() <= 1 + rate as i64 / 1000 => until += long,
            _ => return Err(Fault::Unusual),
        }
    }
    let from = from.unwrap_or(0);
    let zero = from - wait;
    Ok((zero, if until > from { until - zero } else { FAR }))
}

/// Entries of a table: `n` numbers of four bytes each.
struct Runs<'a>(&'a [u8], usize);
impl<'a> Runs<'a> {
    fn new(stbl: &'a [u8], name: &Name, wide: usize) -> Option<Runs<'a>> {
        let b = find(stbl, name)?;
        let n = be32(b, 4)? as usize;
        let rows = b.get(8..)?;
        (rows.len() / (wide * 4) >= n).then(|| Runs(&rows[..n * wide * 4], wide))
    }
    fn rows(&self) -> impl Iterator<Item = [u32; 3]> + 'a {
        let wide = self.1;
        self.0.chunks_exact(wide * 4).map(move |r| std::array::from_fn(|i| if i < wide { be32(r, i * 4).unwrap_or(0) } else { 0 }))
    }
}
/// The same number for a while, then the next.
struct Spread<I> {
    rows: I,
    left: u32,
    value: u32,
}
impl<I: Iterator<Item = [u32; 3]>> Spread<I> {
    fn new(rows: I) -> Self {
        Spread { rows, left: 0, value: 0 }
    }
    /// The value for the next `n`, if it is the same for all of them; else for fewer.
    fn take(&mut self, n: u32) -> Option<(u32, u32)> {
        while self.left == 0 {
            [self.left, self.value, _] = self.rows.next()?;
        }
        let n = n.min(self.left);
        self.left -= n;
        Some((n, self.value))
    }
}

fn table(stbl: &[u8], raw: bool, frame: u32) -> Result<Vec<Packet>, Fault> {
    let bad = || Fault::Broken;
    if find(stbl, b"stz2").is_some() {
        return Err(Fault::Unusual);
    }
    let stsz = find(stbl, b"stsz").ok_or_else(bad)?;
    let (same, count) = (be32(stsz, 4).ok_or_else(bad)?, be32(stsz, 8).ok_or_else(bad)? as usize);
    if count == 0 {
        return Ok(vec![]);
    }
    let sizes = stsz.get(12..).unwrap_or_default();
    if same == 0 && sizes.len() / 4 < count {
        return Err(bad());
    }
    // An old habit of QuickTime: "one byte", whatever it is.
    let same = if raw && same == 1 && frame > 0 { frame } else { same };
    let bundle = if raw && same > 0 { BUNDLE } else { 1 };
    if count / bundle as usize > PACKETS {
        return Err(bad());
    }
    let offsets: Vec<u64> = match (Runs::new(stbl, b"stco", 1), find(stbl, b"co64")) {
        (Some(r), _) => r.rows().map(|r| r[0] as u64).collect(),
        (None, Some(b)) => {
            let n = be32(b, 4).ok_or_else(bad)? as usize;
            let rows = b.get(8..).filter(|r| r.len() / 8 >= n).ok_or_else(bad)?;
            rows.as_chunks().0.iter().take(n).map(|r| u64::from_be_bytes(*r)).collect()
        }
        _ => return Err(bad()),
    };
    let chunks: Vec<[u32; 3]> = Runs::new(stbl, b"stsc", 3).ok_or_else(bad)?.rows().collect();
    let mut long = Spread::new(Runs::new(stbl, b"stts", 2).ok_or_else(bad)?.rows());
    let mut late = Runs::new(stbl, b"ctts", 2).map(|r| Spread::new(r.rows()));
    // Without this table every picture stands on its own.
    let keys: Option<Vec<u32>> = Runs::new(stbl, b"stss", 1).map(|r| r.rows().map(|r| r[0]).collect());
    let mut next_key = 0;

    let mut out = Vec::with_capacity(count / bundle as usize + 1);
    let (mut i, mut at, mut row) = (0usize, 0i64, 0usize);
    for (c, start) in offsets.iter().enumerate() {
        while chunks.get(row + 1).is_some_and(|r| r[0] as usize <= c + 1) {
            row += 1;
        }
        let r = chunks.get(row).ok_or_else(bad)?;
        if r[2] != 1 {
            return Err(Fault::Unusual);
        }
        let (mut left, mut offset) = (r[1], *start);
        while left > 0 && i < count {
            let want = left.min(bundle).min((count - i) as u32);
            // The last ones of a table that is too short take no time.
            let (n, step) = long.take(want).unwrap_or((want, 0));
            let one = if same > 0 { same } else { be32(sizes, i * 4).ok_or_else(bad)? };
            let size = one.checked_mul(n).ok_or_else(bad)?;
            let l = match &mut late {
                Some(l) if n == 1 => l.take(1).map_or(0, |l| l.1 as i32),
                _ => 0,
            };
            let key = match &keys {
                None => true,
                Some(k) => {
                    while k.get(next_key).is_some_and(|k| (*k as usize) < i + 1) {
                        next_key += 1;
                    }
                    k.get(next_key) == Some(&(i as u32 + 1))
                }
            };
            let all = step.checked_mul(n).ok_or_else(bad)?;
            out.push(Packet { offset, size, count: n, at, late: l, long: all, key });
            at += all as i64;
            offset = offset.checked_add(size as u64).ok_or_else(bad)?;
            i += n as usize;
            left -= n;
        }
    }
    if i < count {
        return Err(bad());
    }
    Ok(out)
}

// Files written while they grew.

#[derive(Clone, Copy, Default)]
struct Defaults {
    id: u32,
    long: u32,
    size: u32,
    flags: u32,
}
impl Defaults {
    fn read(b: &[u8]) -> Option<Defaults> {
        Some(Defaults { id: be32(b, 4)?, long: be32(b, 12)?, size: be32(b, 16)?, flags: be32(b, 20)? })
    }
}
fn part(moof: &[u8], start: u64, len: u64, defaults: &[Defaults], tracks: &mut [Option<Track>]) -> Result<(), Fault> {
    let bad = || Fault::Broken;
    // Without a word about it, the data of a track begins where that of the last one ended.
    let mut next = start;
    for (_, traf, _) in boxes(moof).filter(|b| &b.0 == b"traf") {
        let h = find(traf, b"tfhd").ok_or_else(bad)?;
        let (flags, id) = (be32(h, 0).ok_or_else(bad)?, be32(h, 4).ok_or_else(bad)?);
        let mut d = defaults.iter().find(|d| d.id == id).copied().unwrap_or_default();
        let mut at = 8;
        let mut base = if flags & 0x20000 != 0 { start } else { next };
        if flags & 1 != 0 {
            base = be64(h, at).ok_or_else(bad)?;
            at += 8;
        }
        if flags & 2 != 0 {
            at += 4;
        }
        for (bit, to) in [(8, &mut d.long), (0x10, &mut d.size), (0x20, &mut d.flags)] {
            if flags & bit != 0 {
                *to = be32(h, at).ok_or_else(bad)?;
                at += 4;
            }
        }
        let track = tracks.iter_mut().flatten().find(|t| t.id == id);
        let mut time = match find(traf, b"tfdt") {
            Some(b) if b.first() == Some(&1) => be64(b, 4).map(|v| v.min(FAR as u64) as i64),
            Some(b) => be32(b, 4).map(|v| v as i64),
            None => track.as_ref().and_then(|t| t.packets.last()).map(|p| p.at + p.long as i64),
        }
        .unwrap_or(0);
        let mut found = vec![];
        let mut offset = base;
        for (_, r, _) in boxes(traf).filter(|b| &b.0 == b"trun") {
            let (f, n) = (be32(r, 0).ok_or_else(bad)?, be32(r, 4).ok_or_else(bad)?);
            let mut at = 8;
            if f & 1 != 0 {
                offset = base.checked_add_signed(be32(r, at).ok_or_else(bad)? as i32 as i64).ok_or_else(bad)?;
                at += 4;
            }
            let mut first = None;
            if f & 4 != 0 {
                first = be32(r, at);
                at += 4;
            }
            let wide = [0x100, 0x200, 0x400, 0x800].iter().filter(|b| f & **b != 0).count() * 4;
            if wide == 0 && n > 1_000_000 || wide > 0 && r.len().saturating_sub(at) / wide < n as usize {
                return Err(bad());
            }
            for i in 0..n {
                let mut one = |bit: u32, or: u32| {
                    if f & bit == 0 {
                        return or;
                    }
                    at += 4;
                    be32(r, at - 4).unwrap_or(or)
                };
                let (long, size) = (one(0x100, d.long), one(0x200, d.size));
                let flags = one(0x400, if i == 0 { first.unwrap_or(d.flags) } else { d.flags });
                let late = one(0x800, 0) as i32;
                // The end of a recording that was cut off is left away.
                if offset.checked_add(size as u64).is_some_and(|e| e <= len) {
                    found.push(Packet { offset, size, count: 1, at: time, late, long, key: flags & 0x10000 == 0 });
                }
                offset = offset.checked_add(size as u64).ok_or_else(bad)?;
                time += long as i64;
            }
        }
        next = offset;
        if let Some(t) = track {
            t.packets.extend(found);
            if t.packets.len() > PACKETS {
                return Err(bad());
            }
        }
    }
    Ok(())
}
