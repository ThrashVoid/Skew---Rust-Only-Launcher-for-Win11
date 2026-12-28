//! Pieces that begin and end at any picture.
//!
//! What lies between the mark and the next key picture is packed anew, because it leans on pictures that are not taken
//! along; everything after that is copied as always. The same goes for the last few pictures if they lean on later ones.
//! Whoever calls brings the machine that packs ([`Recode`]): this crate only says what is needed, and joins it.
use crate::avc::{self, Settings};
use crate::read::{stamp, Kind, Packet, Source, Track};
use crate::{Fault, Piece};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};

/// More pictures than this are not packed anew: somebody would have to wait for it.
const MOST: usize = 600;
/// No more is read for it than this.
const HEAVY: u64 = 200 << 20;

/// Pictures to be unpacked, and some of them packed again, as H.264.
pub struct Job {
    pub size: (u32, u32),
    /// Pictures in a second.
    pub pace: f64,
    /// Bits in a second that the source has.
    pub rate: u32,
    /// In the order they are unpacked. Units begin with 0 0 0 1, and the first packet has the settings in front.
    pub packets: Vec<Vec<u8>>,
    /// Which place each of them has when they are shown.
    pub places: Vec<usize>,
    /// The places that are wanted, from here to the one before that.
    pub from: usize,
    pub to: usize,
}
/// Gives one packet for each picture that is wanted, in order, with the settings in front of the first, which is a key
/// picture. None may need a later one, and they must be packed with the simpler method (CAVLC). `None` if it cannot be
/// done, or not quickly.
pub type Recode<'a> = dyn Fn(&Job) -> Option<Vec<Vec<u8>>> + 'a;

#[derive(Debug)]
pub(crate) struct Fresh {
    /// Ticks of the source.
    pub shown: i64,
    pub offset: u64,
    pub size: u32,
    pub key: bool,
}
#[derive(Debug)]
pub(crate) enum Part {
    Fresh(Vec<Fresh>),
    /// From the key picture that is shown at the first to a place where the second comes next.
    Copy(i64, i64),
}
/// The new packets of a piece that begins and ends exactly where it should.
#[derive(Debug)]
pub struct Exact {
    /// What was asked for, on whole pictures.
    pub piece: Piece,
    pub(crate) start: i64,
    pub(crate) end: i64,
    pub(crate) parts: Vec<Part>,
    pub(crate) bytes: Vec<u8>,
    /// Settings that the new pictures need.
    pub(crate) sps: Vec<Vec<u8>>,
    pub(crate) pps: Vec<Vec<u8>>,
}
impl Exact {
    /// How many pictures were packed anew.
    pub fn fresh(&self) -> usize {
        self.parts.iter().map(|p| if let Part::Fresh(v) = p { v.len() } else { 0 }).sum()
    }
}

impl Track {
    /// Where the settings are inside of the description.
    fn settings(&self) -> Option<Settings> {
        if self.codec != "avc1" {
            return None;
        }
        Settings::read(self.private()?)
    }
}

impl Source {
    /// Whether pieces of it can begin at any picture at all.
    pub fn exactly(&self) -> bool {
        let Some(s) = self.video().and_then(|v| v.settings()) else { return false };
        s.sps.iter().all(|u| avc::look(u).is_some_and(|l| l.plain))
    }
    /// The same piece without anything too early or too late. `Ok(None)` if it is that already, or cannot be.
    /// It takes a moment, so it belongs on a thread of its own.
    pub fn exact(&self, piece: Piece, recode: &Recode) -> Result<Option<Exact>, Fault> {
        if !self.exactly() {
            return Ok(None);
        }
        let near = self.near(&[piece])?;
        near.as_ref().unwrap_or(self).find(piece, recode)
    }
    fn find(&self, piece: Piece, recode: &Recode) -> Result<Option<Exact>, Fault> {
        let t = &self.lead;
        let (Some(settings), Some(snapped)) = (t.settings(), crate::plan::span(self, piece, true)) else { return Ok(None) };
        let near = t.ticks(0.001).max(1);
        let n = t.packets.len();
        let shown = |i: usize| t.shown(&t.packets[i]);
        let (from, to) = (t.ticks(piece.from.max(0.0)) - near, t.ticks(piece.to.min(self.length)) - near);
        // Whole pictures: from the first that is wanted to the first that is not.
        let mut times: Vec<i64> = t.packets.iter().map(|p| t.shown(p)).filter(|s| *s >= 0).collect();
        times.sort_unstable();
        let Some(start) = times.get(times.partition_point(|s| *s < from)).copied().filter(|s| *s < to) else { return Ok(None) };
        let end = times.get(times.partition_point(|s| *s < to)).copied().unwrap_or(snapped.end);
        let early = snapped.start < start && !(snapped.start <= 0 && start <= near);
        if !early && snapped.end <= end {
            return Ok(None);
        }
        let start = if early { start } else { snapped.start };

        let mut f = File::open(&self.path).map_err(Fault::read)?;
        if stamp(&f).map_err(Fault::read)? != self.stamp {
            return Err(Fault::Changed);
        }
        let mut read = |p: &Packet| -> Result<Vec<u8>, Fault> {
            let mut b = vec![0; p.size as usize];
            f.seek(SeekFrom::Start(p.offset)).and_then(|_| f.read_exact(&mut b)).map_err(Fault::read)?;
            Ok(b)
        };
        // Where copying can begin: at a picture after which everything is forgotten.
        let mut resume = (!early).then_some(snapped.first);
        if early {
            let after = (snapped.first + 1..n).filter(|i| t.packets[*i].key && shown(*i) >= start && self.lows[*i] == shown(*i));
            for i in after.take_while(|i| i - snapped.first <= MOST) {
                if shown(i) >= end {
                    break;
                }
                let b = read(&t.packets[i])?;
                if settings.split(&b).is_some_and(|u| u.iter().any(|u| u.first().is_some_and(|h| h & 31 == 5))) {
                    resume = Some(i);
                    break;
                }
            }
        }
        // The last place where a copy can end without anything too late, with nothing missing before it.
        let mut close = None;
        if let Some(r) = resume {
            let mut high = shown(r);
            for i in r + 1..=n {
                high = high.max(shown(i - 1));
                if self.lows[i] > end || high >= end {
                    break;
                }
                if self.lows[i] > high {
                    close = Some(i);
                }
            }
        }
        // From there on, pictures lean on what is shown after them.
        let resume = resume.filter(|_| close.is_some());
        let mut wanted: Vec<(usize, i64, i64)> = vec![];
        let mut parts = vec![];
        match (resume, close) {
            (Some(r), Some(c)) => {
                if early {
                    wanted.push((snapped.first, start, shown(r)));
                }
                if self.lows[c] < end {
                    let key = (0..c).rev().find(|i| t.packets[*i].key && shown(*i) <= self.lows[c]).unwrap_or(r);
                    wanted.push((key, self.lows[c], end));
                }
                parts.push(Part::Copy(shown(r), self.lows[c]));
            }
            _ => wanted.push((snapped.first, start, end)),
        }

        let mut out = Exact { piece: Piece { from: t.seconds(start.max(0)), to: t.seconds(end).min(self.length) }, start, end, parts: vec![], bytes: vec![], sps: vec![], pps: vec![] };
        let mut old = vec![];
        for s in &settings.sps {
            let Some(l) = avc::look(s) else { return Ok(None) };
            old.push(l);
        }
        let free = |used: Vec<Option<u32>>, most: u32| (0..most).find(|i| !used.contains(&Some(*i)));
        let ids = (free(settings.sps.iter().map(|s| avc::sps_id(s)).collect(), 32), free(settings.pps.iter().map(|p| avc::pps_id(p)).collect(), 256));
        let (Some(sps_id), Some(pps_id)) = ids else { return Ok(None) };
        for (key, a, b) in wanted {
            // Everything until all that is wanted is there.
            let last = (key + 1..=n).find(|i| self.lows[*i] >= b).unwrap_or(n);
            // What is shown before the key picture leans on pictures before it, and nothing after it leans on that.
            let used: Vec<&Packet> = t.packets[key..last].iter().filter(|p| t.shown(p) >= shown(key)).collect();
            if used.len() > MOST || used.iter().map(|p| p.size as u64).sum::<u64>() > HEAVY {
                return Ok(None);
            }
            let mut packets = vec![];
            for (i, p) in used.iter().enumerate() {
                let raw = read(p)?;
                let Some(units) = settings.split(&raw) else { return Ok(None) };
                let mut b = Vec::with_capacity(raw.len() + 64);
                let front = settings.sps.iter().chain(&settings.pps).filter(|_| i == 0).map(|u| &u[..]);
                for u in front.chain(units) {
                    b.extend([0, 0, 0, 1]);
                    b.extend(u);
                }
                packets.push(b);
            }
            let mut order: Vec<i64> = used.iter().map(|p| t.shown(p)).collect();
            order.sort_unstable();
            let place = |v: i64| order.partition_point(|o| *o < v);
            let (from, to) = (place(a), place(b));
            let bits = used.iter().map(|p| p.size as f64 * 8.0).sum::<f64>() / t.seconds(order[order.len() - 1] - order[0]).max(0.2);
            let job = Job { size: old[0].size, pace: self.pace(), rate: bits.min(4e8) as u32, places: used.iter().map(|p| place(t.shown(p))).collect(), packets, from, to };
            let Some(made) = recode(&job).filter(|m| m.len() == to - from && from < to) else { return Ok(None) };
            let mut fresh = vec![];
            for (i, b) in made.iter().enumerate() {
                let offset = out.bytes.len();
                let mut key = false;
                for u in avc::units(b) {
                    let new = match u[0] & 31 {
                        7 => {
                            let Some(s) = avc::sps(u, &old[0], sps_id) else { return Ok(None) };
                            if !out.sps.contains(&s) {
                                out.sps.push(s);
                            }
                            continue;
                        }
                        8 => {
                            let Some(p) = avc::pps(u, pps_id, sps_id) else { return Ok(None) };
                            if !out.pps.contains(&p) {
                                out.pps.push(p);
                            }
                            continue;
                        }
                        k @ (1 | 5) => {
                            key |= k == 5;
                            avc::slice(u, pps_id)
                        }
                        // Notes that nobody needs.
                        _ => continue,
                    };
                    let Some(new) = new else { return Ok(None) };
                    let long = (new.len() as u64).to_be_bytes();
                    if settings.wide < 4 && new.len() >> (8 * settings.wide) != 0 {
                        return Ok(None);
                    }
                    out.bytes.extend(&long[8 - settings.wide..]);
                    out.bytes.extend(new);
                }
                let size = (out.bytes.len() - offset) as u32;
                if size == 0 || i == 0 && !key {
                    return Ok(None);
                }
                fresh.push(Fresh { shown: order[from + i], offset: offset as u64, size, key });
            }
            // The beginning goes in front of the copy, the end behind it.
            let at = if a == start { 0 } else { parts.len() };
            parts.insert(at, Part::Fresh(fresh));
        }
        // One number, one meaning.
        if out.sps.len() != 1 || out.pps.len() != 1 {
            return Ok(None);
        }
        out.parts = parts;
        Ok(Some(out))
    }
}

/// The description of a track with what the new pictures need. `None` if two of them disagree.
pub(crate) fn describe(t: &Track, exact: &[&Exact]) -> Option<Vec<u8>> {
    if exact.is_empty() || t.kind != Kind::Video {
        return Some(t.describe.clone());
    }
    let mut s = t.settings()?;
    for e in exact {
        if e.sps != exact[0].sps || e.pps != exact[0].pps {
            return None;
        }
    }
    s.sps.extend(exact[0].sps.iter().cloned());
    s.pps.extend(exact[0].pps.iter().cloned());
    (s.sps.len() < 32 && s.pps.len() < 256).then(|| t.with_private(&s.write()))
}
