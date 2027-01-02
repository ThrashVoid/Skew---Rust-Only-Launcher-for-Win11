//! Works out which packets a piece needs, and when each of them is shown in the new file.
use crate::exact::{Exact, Part};
use crate::read::{Packet, Source, Track};
use crate::{Cut, Fault, Piece};

/// Marks are set by eye and numbers are rounded, so this close (in seconds) counts as the same moment.
const NEAR: f64 = 0.001;

/// The packets of a piece, in the order they are unpacked, and what they show, in ticks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Span {
    pub first: usize,
    /// The one after the last.
    pub last: usize,
    pub start: i64,
    pub end: i64,
}

/// A packet in the new file. The times are ticks of its new track.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Placed {
    /// After the last source come the new packets of each piece that has some.
    pub source: u16,
    pub packet: Packet,
}
pub(crate) struct Lane {
    pub packets: Vec<Placed>,
    /// Shown from this tick on, after waiting for as many seconds.
    pub from: i64,
    pub wait: f64,
    /// In ticks: all of it, and what is shown of that.
    pub long: i64,
    pub shown: i64,
}

/// From the key picture at or before the mark to a place where nothing is missing.
///
/// Pictures are not packed in the order they are shown: one can need another that comes after it. So a piece ends where
/// all packets so far are all pictures so far, which is at most a few pictures after the mark.
pub(crate) fn span(s: &Source, piece: Piece, opening: bool) -> Option<Span> {
    let t = &s.lead;
    let near = t.ticks(NEAR).max(1);
    let from = t.ticks(piece.from.max(0.0)) + near;
    let to = t.ticks(piece.to.min(s.length)) - near;
    let key = |ok: &dyn Fn(i64) -> bool| t.packets.iter().enumerate().filter(|p| p.1.key).map(|p| (p.0, t.shown(p.1))).filter(|p| ok(p.1)).collect::<Vec<_>>();
    // What the source itself hides before its beginning can stay hidden only at the beginning of the new file.
    let before = key(&|at| at <= from && (opening || at >= 0)).into_iter().max_by_key(|p| p.1);
    let (first, start) = before.or_else(|| key(&|at| at >= 0).into_iter().min_by_key(|p| p.1))?;
    let mut high = start;
    for n in first + 1..=t.packets.len() {
        high = high.max(t.shown(&t.packets[n - 1]));
        if s.lows[n] > high && s.lows[n] >= to || n == t.packets.len() {
            // Pictures that belong before the key picture need others that are not there.
            return Some(Span { first, last: n, start, end: s.lows[n].max(high + 1) }).filter(|x| x.start < to);
        }
    }
    None
}

impl Source {
    /// What a piece really is once it is cut: it begins at a key picture. `opening`: it is the first of its file.
    pub fn snap(&self, piece: Piece, opening: bool) -> Option<Piece> {
        if self.rough {
            // Where it ends is seen when the packets are looked for. It is a few pictures later at most.
            let (keys, to) = (self.keys(), piece.to.min(self.length));
            let from = *keys.get(keys.partition_point(|k| *k <= piece.from + NEAR).saturating_sub(1))?;
            return (from < to).then_some(Piece { from, to });
        }
        let s = span(self, piece, opening)?;
        Some(Piece { from: self.lead.seconds(s.start.max(0)), to: self.lead.seconds(s.end).min(self.length) })
    }
    /// Whether both can be in one file.
    pub fn fits(&self, other: &Source) -> bool {
        let same = |a: &Track, b: &Track| a.head.is_empty() == b.head.is_empty() && a.kind == b.kind && a.alike == b.alike && a.size == b.size;
        same(&self.lead, &other.lead) && self.sound.len() == other.sound.len() && self.sound.iter().zip(&other.sound).all(|(a, b)| same(a, b))
    }
}

/// Everything for one new file: the lead first, then the sound.
pub(crate) fn plan(sources: &[&Source], pieces: &[Cut]) -> Result<Vec<Lane>, Fault> {
    let first = sources.get(pieces.first().ok_or(Fault::Nothing)?.source).ok_or(Fault::Nothing)?;
    let mut spans = vec![];
    let mut fresh = sources.len();
    for p in pieces {
        let s = sources.get(p.source).ok_or(Fault::Nothing)?;
        if !first.fits(s) {
            return Err(Fault::Different);
        }
        let span = match &p.exact {
            Some(e) => {
                fresh += 1;
                Stretch { source: p.source, start: e.start, end: e.end, exact: Some((e, fresh - 1)), span: None }
            }
            None => {
                let s = span(s, p.piece, spans.is_empty()).ok_or(Fault::Nothing)?;
                Stretch { source: p.source, start: s.start, end: s.end, exact: None, span: Some(s) }
            }
        };
        spans.push(span);
    }
    let (lead, starts) = lead(sources, &spans)?;
    let mut lanes = vec![lead];
    for n in 0..first.sound.len() {
        lanes.push(follow(sources, &spans, &starts, n));
    }
    Ok(lanes)
}
/// A piece on its way into the new file, in ticks of its source.
struct Stretch<'a> {
    source: usize,
    start: i64,
    end: i64,
    exact: Option<(&'a Exact, usize)>,
    span: Option<Span>,
}
impl Stretch<'_> {
    /// Its pictures: where each comes from, the packet, and when it is shown.
    fn pictures(&self, t: &Track, lows: &[i64], each: &mut dyn FnMut(usize, Packet, i64)) -> Option<()> {
        let mut copy = |first: usize, last: usize, start: i64| {
            // Pictures that belong before the key picture need others that are not there.
            t.packets[first..last].iter().filter(|p| t.shown(p) >= start).for_each(|p| each(self.source, *p, t.shown(p)));
        };
        if let Some(s) = self.span {
            copy(s.first, s.last, s.start);
        }
        let Some((e, from)) = self.exact else { return Some(()) };
        for part in &e.parts {
            match part {
                Part::Copy(start, end) => {
                    let first = t.packets.iter().position(|p| p.key && t.shown(p) == *start)?;
                    let last = (first + 1..=t.packets.len()).find(|i| lows[*i] >= *end)?;
                    let mut copy = |p: &Packet| each(self.source, *p, t.shown(p));
                    t.packets[first..last].iter().filter(|p| t.shown(p) >= *start).for_each(&mut copy);
                }
                Part::Fresh(v) => v.iter().for_each(|f| each(from, Packet { offset: f.offset, size: f.size, count: 1, at: 0, late: 0, long: 0, key: f.key }, f.shown)),
            }
        }
        Some(())
    }
}

/// The pictures, and the second each piece begins at in the new file, with the end as the last.
fn lead(sources: &[&Source], spans: &[Stretch]) -> Result<(Lane, Vec<f64>), Fault> {
    let rate = sources[spans[0].source].lead.rate;
    let (mut packets, mut starts, mut total) = (vec![], vec![], 0i64);
    for s in spans {
        let t = &sources[s.source].lead;
        let ticks = |v: i64| (v as i128 * rate as i128 / t.rate as i128) as i64;
        starts.push(total as f64 / rate as f64);
        s.pictures(t, &sources[s.source].lows, &mut |from, p, shown| packets.push((from, p, total + ticks(shown - s.start)))).ok_or(Fault::Changed)?;
        total += ticks(s.end - s.start);
    }
    starts.push(total as f64 / rate as f64);
    // Unpacking follows the clock of showing, ahead of it by as much as the most scattered picture needs.
    let mut times: Vec<i64> = packets.iter().map(|p| p.2).collect();
    times.sort_unstable();
    let ahead = times.iter().zip(&packets).map(|(t, p)| t - p.2).max().unwrap_or(0).max(0);
    let packets = (packets.iter().enumerate())
        .map(|(n, (i, p, shown))| {
            let next = times.get(n + 1).copied().unwrap_or(total);
            Placed { source: *i as u16, packet: Packet { at: times[n], late: (shown + ahead - times[n]) as i32, long: (next - times[n]).max(0) as u32, ..*p } }
        })
        .collect();
    // What the source hides at its beginning stays hidden.
    let hidden = (-spans[0].start).max(0) * rate as i64 / sources[spans[0].source].lead.rate as i64;
    Ok((Lane { packets, from: ahead + hidden, wait: 0.0, long: total, shown: total - hidden }, starts))
}

/// Sound that goes with the pictures. Its packets are some 20 ms long, so it never fits exactly. Each piece takes up
/// the sound where the clock of the new file is by then, and what does not fit never adds up.
fn follow(sources: &[&Source], spans: &[Stretch], starts: &[f64], n: usize) -> Lane {
    let rate = sources[spans[0].source].sound[n].rate;
    let hidden = (-sources[spans[0].source].lead.seconds(spans[0].start)).max(0.0);
    let (mut packets, mut times): (Vec<Placed>, Vec<f64>) = (vec![], vec![]);
    // Where the sound of the new file has come to.
    let mut now = 0.0;
    for (k, span) in spans.iter().enumerate() {
        let t = &sources[span.source].sound[n];
        let shift = starts[k] - sources[span.source].lead.seconds(span.start);
        let last = k + 1 == spans.len();
        let end = starts[k + 1] + t.seconds(t.delay);
        for p in &t.packets {
            let at = t.seconds(t.shown(p)) + shift;
            let long = t.seconds(p.long as i64);
            let fresh = packets.is_empty();
            // The very first may begin a little early: the file says from where on it is heard.
            let early = if fresh { at + long <= hidden + 1e-6 } else { at < now - long / 2.0 };
            if early || t.shown(p) >= t.until {
                continue;
            }
            if at >= end - if last { 1e-6 } else { long / 2.0 } {
                break;
            }
            if fresh || at > now + long {
                now = at;
            }
            packets.push(Placed { source: span.source as u16, packet: *p });
            times.push(now);
            now += long;
        }
    }
    let begin = times.first().copied().unwrap_or(0.0);
    let ticks = |s: f64| ((s - begin) * rate as f64).round() as i64;
    let long = ticks(now);
    for (n, p) in packets.iter_mut().enumerate() {
        p.packet.at = ticks(times[n]);
        p.packet.late = 0;
        p.packet.long = (times.get(n + 1).map_or(long, |t| ticks(*t)) - p.packet.at) as u32;
    }
    let from = ((hidden - begin).max(0.0) * rate as f64).round() as i64;
    Lane { packets, from, wait: (begin - hidden).max(0.0), long, shown: (long - from).max(0) }
}

impl Lane {
    /// Whether every packet stands on its own, as with sound.
    pub fn all_keys(&self) -> bool {
        self.packets.iter().all(|p| p.packet.key)
    }
}
