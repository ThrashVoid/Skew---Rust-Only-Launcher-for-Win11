//! As much of H.264 as it takes to put newly packed pictures between old ones.
//!
//! Every picture names the settings it was packed with by a number. New pictures bring settings of their own, which get
//! a number that the old ones do not use; then both can stand in one track, and nothing of the old ones changes.

struct Bits<'a> {
    b: &'a [u8],
    at: usize,
}
impl Bits<'_> {
    fn bit(&mut self) -> Option<u32> {
        let v = self.b.get(self.at / 8)? >> (7 - self.at % 8) & 1;
        self.at += 1;
        Some(v as u32)
    }
    fn bits(&mut self, n: usize) -> Option<u32> {
        (0..n).try_fold(0u32, |v, _| Some(v << 1 | self.bit()?))
    }
    /// Small numbers are short: as many zeros as the number has bits after its first.
    fn ue(&mut self) -> Option<u32> {
        let mut zeros = 0;
        while self.bit()? == 0 {
            zeros += 1;
            if zeros > 31 {
                return None;
            }
        }
        Some((1u64 << zeros) as u32 - 1 + self.bits(zeros)?)
    }
    fn skip_ue(&mut self, n: usize) -> Option<()> {
        (0..n).try_for_each(|_| self.ue().map(|_| ()))
    }
}
#[derive(Default)]
struct Pen {
    b: Vec<u8>,
    n: usize,
}
impl Pen {
    fn bit(&mut self, v: u32) {
        if self.n.is_multiple_of(8) {
            self.b.push(0);
        }
        if let (true, Some(l)) = (v & 1 != 0, self.b.last_mut()) {
            *l |= 1 << (7 - self.n % 8);
        }
        self.n += 1;
    }
    fn bits(&mut self, v: u32, n: usize) {
        (0..n).rev().for_each(|i| self.bit(v >> i));
    }
    fn ue(&mut self, v: u32) {
        let v = v as u64 + 1;
        let n = 64 - v.leading_zeros() as usize;
        (0..n - 1).for_each(|_| self.bit(0));
        (0..n).rev().for_each(|i| self.bit((v >> i) as u32));
    }
    /// Everything from here to the mark at the end, with the mark.
    fn rest(&mut self, r: &Bits) -> Option<()> {
        let last = r.b.iter().rposition(|b| *b != 0)?;
        let end = last * 8 + 8 - r.b[last].trailing_zeros() as usize;
        let mut at = r.at;
        while at < end && !self.n.is_multiple_of(8) {
            self.bit((r.b[at / 8] >> (7 - at % 8)) as u32);
            at += 1;
        }
        // Whole bytes from here on: a picture has a great many.
        let shift = at % 8;
        while at + 8 <= end {
            let i = at / 8;
            self.b.push(if shift == 0 { r.b[i] } else { r.b[i] << shift | r.b[i + 1] >> (8 - shift) });
            self.n += 8;
            at += 8;
        }
        while at < end {
            self.bit((r.b[at / 8] >> (7 - at % 8)) as u32);
            at += 1;
        }
        Some(())
    }
    /// With the header in front, and so that no three bytes look like the beginning of the next one.
    fn done(self, header: u8) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.b.len() + self.b.len() / 64 + 1);
        out.push(header);
        let mut zeros = 0;
        for b in self.b {
            if zeros >= 2 && b <= 3 {
                out.push(3);
                zeros = 0;
            }
            zeros = if b == 0 { zeros + 1 } else { 0 };
            out.push(b);
        }
        out
    }
}
/// The bytes of a unit without its header and without what was put in against false beginnings.
fn plain(unit: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(unit.len());
    let mut zeros = 0;
    for b in unit.iter().skip(1) {
        if zeros >= 2 && *b == 3 {
            zeros = 0;
            continue;
        }
        zeros = if *b == 0 { zeros + 1 } else { 0 };
        out.push(*b);
    }
    out
}

/// Units with a beginning in front of each: two or three zeros and a one.
pub(crate) fn units(b: &[u8]) -> impl Iterator<Item = &[u8]> {
    let next = |from: usize| (from..b.len().saturating_sub(2)).find(|i| b[*i] == 0 && b[i + 1] == 0 && b[i + 2] == 1);
    let mut at = next(0);
    std::iter::from_fn(move || {
        let from = at? + 3;
        at = next(from);
        let unit = &b[from..at.unwrap_or(b.len())];
        // Zeros behind a unit belong to the next beginning.
        Some(&unit[..unit.iter().rposition(|b| *b != 0).map_or(0, |i| i + 1)])
    })
    .filter(|u| !u.is_empty())
}

/// The settings of a track, as the file keeps them.
#[derive(Clone, Debug)]
pub(crate) struct Settings {
    head: [u8; 4],
    /// How many bytes the length of a unit has.
    pub wide: usize,
    pub sps: Vec<Vec<u8>>,
    pub pps: Vec<Vec<u8>>,
    tail: Vec<u8>,
}
impl Settings {
    pub fn read(b: &[u8]) -> Option<Settings> {
        let head: [u8; 4] = b.get(..4)?.try_into().ok()?;
        let wide = (b.get(4)? & 3) as usize + 1;
        let mut at = 5;
        let mut list = |mask: u8| -> Option<Vec<Vec<u8>>> {
            let n = b.get(at)? & mask;
            at += 1;
            (0..n)
                .map(|_| {
                    let long = u16::from_be_bytes(b.get(at..at + 2)?.try_into().ok()?) as usize;
                    let unit = b.get(at + 2..at + 2 + long).filter(|u| !u.is_empty())?;
                    at += 2 + long;
                    Some(unit.to_vec())
                })
                .collect()
        };
        let (sps, pps) = (list(31)?, list(255)?);
        (head[0] == 1 && wide != 3 && !sps.is_empty() && !pps.is_empty()).then(|| Settings { head, wide, sps, pps, tail: b[at..].to_vec() })
    }
    pub fn write(&self) -> Vec<u8> {
        let mut b = self.head.to_vec();
        b.push(0xFC | (self.wide - 1) as u8);
        for (list, mark) in [(&self.sps, 0xE0), (&self.pps, 0)] {
            b.push(mark | list.len() as u8);
            for u in list {
                b.extend((u.len() as u16).to_be_bytes());
                b.extend(u);
            }
        }
        b.extend(&self.tail);
        b
    }
    /// The units of a packet.
    pub fn split<'a>(&self, mut b: &'a [u8]) -> Option<Vec<&'a [u8]>> {
        let mut v = vec![];
        while !b.is_empty() {
            let long = b.get(..self.wide)?.iter().fold(0usize, |n, b| n << 8 | *b as usize);
            v.push(b.get(self.wide..self.wide.checked_add(long)?)?);
            b = &b[self.wide + long..];
        }
        Some(v)
    }
}

/// What a set of settings says about the pictures.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Look {
    pub size: (u32, u32),
    /// Whether these are pictures that Windows can pack: 8 bits, colours at half the size, no half pictures.
    pub plain: bool,
    /// Where the part about colours begins, in bits.
    about: usize,
    /// The shape of a pixel, and what the numbers of a colour mean, as bits to copy.
    shape: Option<Vec<(u32, usize)>>,
    colours: Option<Vec<(u32, usize)>>,
}
pub(crate) fn look(sps: &[u8]) -> Option<Look> {
    let p = plain(sps);
    let mut r = Bits { b: &p, at: 0 };
    let profile = r.bits(8)?;
    r.bits(16)?;
    r.ue()?;
    let mut ordinary = true;
    if matches!(profile, 100 | 110 | 122 | 244 | 44 | 83 | 86 | 118 | 128 | 138 | 139 | 134 | 135) {
        let chroma = r.ue()?;
        if chroma == 3 {
            r.bit()?;
        }
        let (a, b) = (r.ue()?, r.ue()?);
        ordinary = chroma == 1 && a == 0 && b == 0 && r.bit()? == 0;
        if r.bit()? == 1 {
            for i in 0..if chroma == 3 { 12 } else { 8 } {
                if r.bit()? == 1 {
                    let (mut last, mut next) = (8i64, 8i64);
                    for _ in 0..if i < 6 { 16 } else { 64 } {
                        if next != 0 {
                            let v = r.ue()? as i64;
                            next = (last + if v & 1 == 1 { (v + 1) / 2 } else { -v / 2 } + 256) % 256;
                        }
                        last = if next == 0 { last } else { next };
                    }
                }
            }
        }
    }
    r.ue()?;
    match r.ue()? {
        0 => r.skip_ue(1)?,
        1 => {
            r.bit()?;
            r.skip_ue(2)?;
            let n = r.ue()?.min(255);
            r.skip_ue(n as usize)?;
        }
        _ => {}
    }
    r.ue()?;
    r.bit()?;
    let (w, h) = (r.ue()?.min(4096) + 1, r.ue()?.min(4096) + 1);
    let whole = r.bit()?;
    if whole == 0 {
        r.bit()?;
    }
    r.bit()?;
    let mut crop = [0; 4];
    if r.bit()? == 1 {
        for c in &mut crop {
            *c = r.ue()?.min(8192);
        }
    }
    let about = r.at;
    let (mut shape, mut colours) = (None, None);
    if r.bit()? == 1 {
        if r.bit()? == 1 {
            let kind = r.bits(8)?;
            let mut v = vec![(kind, 8)];
            if kind == 255 {
                v.extend([(r.bits(16)?, 16), (r.bits(16)?, 16)]);
            }
            shape = Some(v);
        }
        if r.bit()? == 1 {
            r.bit()?;
        }
        if r.bit()? == 1 {
            let mut v = vec![(r.bits(4)?, 4)];
            let more = r.bit()?;
            v.push((more, 1));
            if more == 1 {
                v.push((r.bits(24)?, 24));
            }
            colours = Some(v);
        }
    }
    let size = ((w * 16).checked_sub((crop[0] + crop[1]) * 2)?, (h * 16 * (2 - whole)).checked_sub((crop[2] + crop[3]) * 2 * (2 - whole))?);
    Some(Look { size, plain: ordinary && whole == 1, about, shape, colours })
}

/// The new settings under a number of their own, saying about shape and colours what the old ones say.
pub(crate) fn sps(new: &[u8], old: &Look, id: u32) -> Option<Vec<u8>> {
    let l = look(new)?;
    if !l.plain || l.size != old.size {
        return None;
    }
    let p = plain(new);
    let mut r = Bits { b: &p, at: 0 };
    let mut w = Pen::default();
    w.bits(r.bits(24)?, 24);
    r.ue()?;
    w.ue(id);
    while r.at < l.about {
        w.bit(r.bit()?);
    }
    w.bit(1);
    for (i, part) in [&old.shape, &None, &old.colours].into_iter().enumerate() {
        w.bit(part.is_some() as u32);
        for (v, n) in part.iter().flatten() {
            w.bits(*v, *n);
        }
        debug_assert!(i != 1 || part.is_none());
    }
    // Nothing about places of colours between pixels, the clock, or buffers.
    w.bits(0, 6);
    w.bit(1);
    Some(w.done(*new.first()?))
}
/// `None` if the pictures are packed in the closer way, whose bits cannot simply be moved.
pub(crate) fn pps(new: &[u8], id: u32, sps: u32) -> Option<Vec<u8>> {
    let p = plain(new);
    let mut r = Bits { b: &p, at: 0 };
    r.skip_ue(2)?;
    let close = r.bit()?;
    let mut w = Pen::default();
    w.ue(id);
    w.ue(sps);
    w.bit(close);
    w.rest(&r)?;
    (close == 0).then(|| w.done(new[0]))
}
/// A part of a picture that names other settings.
pub(crate) fn slice(unit: &[u8], id: u32) -> Option<Vec<u8>> {
    let p = plain(unit);
    let mut r = Bits { b: &p, at: 0 };
    let mut w = Pen::default();
    w.ue(r.ue()?);
    w.ue(r.ue()?);
    r.ue()?;
    w.ue(id);
    w.rest(&r)?;
    Some(w.done(*unit.first()?))
}
/// The numbers that settings go by: the first for `sps`, the second for `pps`.
pub(crate) fn sps_id(u: &[u8]) -> Option<u32> {
    let p = plain(u);
    Bits { b: &p, at: 24 }.ue()
}
pub(crate) fn pps_id(u: &[u8]) -> Option<u32> {
    let p = plain(u);
    Bits { b: &p, at: 0 }.ue()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_and_false_beginnings_survive() {
        let mut w = Pen::default();
        for v in [0, 1, 2, 7, 8, 255, 65535, 1 << 20] {
            w.ue(v);
        }
        w.bits(0, 32);
        w.bits(3, 8);
        w.bit(1);
        let was = w.b.clone();
        let unit = w.done(0x65);
        assert!(!unit.windows(3).any(|w| w[0] == 0 && w[1] == 0 && w[2] < 3), "{unit:?}");
        let p = plain(&unit);
        assert_eq!(p, was);
        let mut r = Bits { b: &p, at: 0 };
        for v in [0, 1, 2, 7, 8, 255, 65535, 1 << 20] {
            assert_eq!(r.ue(), Some(v));
        }
    }
    #[test]
    fn a_part_of_a_picture_only_changes_its_number() {
        for (long, id) in [(1, 0), (5, 1), (99, 3), (1000, 200)] {
            let mut w = Pen::default();
            w.ue(12);
            w.ue(7);
            w.ue(0);
            (0..long).for_each(|i| w.bits((i * 77 % 256) & 0xC3, 8));
            w.bit(1);
            let unit = w.done(0x65);
            let new = slice(&unit, id).unwrap();
            let p = plain(&new);
            let mut r = Bits { b: &p, at: 0 };
            assert_eq!((r.ue(), r.ue(), r.ue()), (Some(12), Some(7), Some(id)));
            assert_eq!(slice(&new, 0).unwrap(), unit);
        }
    }
    #[test]
    fn units_are_found() {
        let b = [0, 0, 0, 1, 9, 16, 0, 0, 1, 103, 1, 2, 0, 0, 0, 1, 101, 5];
        assert_eq!(units(&b).collect::<Vec<_>>(), [&[9, 16][..], &[103, 1, 2], &[101, 5]]);
        assert_eq!(units(&[1, 2, 3]).count(), 0);
    }
}
