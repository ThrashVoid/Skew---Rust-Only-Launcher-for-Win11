//! Pictures out of files, with what Windows has for it: only as many points as the screen needs, in the colours they were
//! taken in, the right way up. A file is never held open, so it can be deleted while it is looked at.
use crate::frame::{lying, sideways, turn};
use skew_platform::image::Pixels;
use std::path::{Path, PathBuf};
use std::sync::{Condvar, Mutex};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::StructuredStorage::{PropVariantToStringAlloc, PROPVARIANT};
use windows::Win32::System::Com::*;

/// A picture, or a part of it, as it is wanted.
#[derive(Clone, Debug, PartialEq)]
pub struct Job {
    pub path: PathBuf,
    /// Quarter turns to the right somebody has given it.
    pub turns: u8,
    /// So many points at most. For a part, the size it is wanted in.
    pub room: (u32, u32),
    /// In points of the upright picture.
    pub part: Option<[u32; 4]>,
}
#[derive(Debug)]
pub struct Shot {
    pub px: Pixels,
    /// Of the whole picture, upright.
    pub size: (u32, u32),
    /// Something shines through.
    pub clear: bool,
    /// It has more frames.
    pub moves: bool,
    pub about: Vec<String>,
}

fn wic() -> Result<IWICImagingFactory> {
    unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }
}
fn decoder(f: &IWICImagingFactory, path: &Path) -> Result<IWICBitmapDecoder> {
    unsafe { f.CreateDecoderFromFilename(&HSTRING::from(path), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand) }
}
fn size_of(s: &IWICBitmapSource) -> Result<(u32, u32)> {
    let (mut w, mut h) = (0, 0);
    unsafe { s.GetSize(&mut w, &mut h)? };
    if w == 0 || h == 0 || w > 200_000 || h > 200_000 {
        return Err(E_FAIL.into());
    }
    Ok((w, h))
}
fn value(q: &IWICMetadataQueryReader, name: PCWSTR) -> Option<PROPVARIANT> {
    let mut v = PROPVARIANT::default();
    unsafe { q.GetMetadataByName(name, &mut v).ok()? };
    Some(v)
}
fn number(q: &IWICMetadataQueryReader, name: PCWSTR) -> Option<u32> {
    let v = value(q, name)?;
    u16::try_from(&v).map(|v| v as u32).or_else(|_| u32::try_from(&v)).ok().or_else(|| unsafe {
        // Single bytes have no conversion of their own.
        let raw = &v.Anonymous.Anonymous;
        (raw.vt.0 == 17).then(|| raw.Anonymous.bVal as u32)
    })
}

pub fn read(job: &Job) -> Result<Shot> {
    unsafe {
        let f = wic()?;
        let d = decoder(&f, &job.path)?;
        let kind = d.GetContainerFormat()?;
        let count = d.GetFrameCount()?;
        let mut frame = d.GetFrame(0)?;
        if kind == GUID_ContainerFormatIco {
            // Icons hold several sizes; the largest is meant.
            for i in 1..count.min(32) {
                let other = d.GetFrame(i)?;
                if size_of(&other.cast()?)? > size_of(&frame.cast()?)? {
                    frame = other;
                }
            }
        }
        let q = frame.GetMetadataQueryReader().ok();
        // The newer kinds are turned by whatever unpacks them, whatever the camera has written down as well.
        let own = [GUID_ContainerFormatJpeg, GUID_ContainerFormatTiff, GUID_ContainerFormatPng, GUID_ContainerFormatWebp].contains(&kind);
        let held = q.as_ref().filter(|_| own).and_then(|q| number(q, w!("System.Photo.Orientation"))).filter(|h| (1..=8).contains(h)).unwrap_or(1) as u16;
        let how = (0..job.turns % 4).fold(held, |h, _| turn(h));

        let mut src: IWICBitmapSource = frame.cast()?;
        let lies = size_of(&src)?;
        let flip = |s: (u32, u32)| if sideways(how) { (s.1, s.0) } else { s };
        let size = flip(lies);
        let mut from = lies;
        let mut to = job.room;
        if let Some(part) = job.part {
            let [x, y, w, h] = lying(part, size, how);
            if w == 0 || h == 0 || x + w > lies.0 || y + h > lies.1 {
                return Err(E_BOUNDS.into());
            }
            let c = f.CreateBitmapClipper()?;
            c.Initialize(&src, &WICRect { X: x as i32, Y: y as i32, Width: w as i32, Height: h as i32 })?;
            (src, from) = (c.cast()?, (w, h));
        } else {
            let k = (to.0 as f64 / size.0 as f64).min(to.1 as f64 / size.1 as f64);
            to = ((size.0 as f64 * k).round().max(1.0) as u32, (size.1 as f64 * k).round().max(1.0) as u32);
        }
        let to = flip(to);
        if to.0 < from.0 && to.1 < from.1 {
            let s = f.CreateBitmapScaler()?;
            s.Initialize(&src, to.0, to.1, WICBitmapInterpolationModeFant)?;
            (src, from) = (s.cast()?, to);
        }
        if let Some(c) = colours(&f, &frame).and_then(|c| screen(&f, &src, &c).ok()) {
            src = c;
        }
        let c = f.CreateFormatConverter()?;
        c.Initialize(&src, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
        let mut bgra = vec![0u8; from.0 as usize * from.1 as usize * 4];
        c.CopyPixels(std::ptr::null(), from.0 * 4, &mut bgra)?;
        let clear = bgra.iter().skip(3).step_by(4).any(|a| *a != 255);
        let px = Pixels { w: from.0, h: from.1, bgra }.turned(how);
        Ok(Shot { px, size, clear, moves: kind == GUID_ContainerFormatGif && count > 1, about: q.map_or(vec![], |q| about(&q)) })
    }
}
/// The colours the picture was made for, unless they are those of every screen.
fn colours(f: &IWICImagingFactory, frame: &IWICBitmapFrameDecode) -> Option<IWICColorContext> {
    unsafe {
        let mut n = 0;
        frame.GetColorContexts(&mut [], &mut n).ok()?;
        let mut all: Vec<Option<IWICColorContext>> = (0..n.min(4)).map(|_| f.CreateColorContext().ok()).collect();
        if all.is_empty() || all.iter().any(|c| c.is_none()) {
            return None;
        }
        frame.GetColorContexts(&mut all, &mut n).ok()?;
        // A profile says more than the number a camera writes.
        let profile = all.iter().flatten().find(|c| c.GetType().is_ok_and(|t| t == WICColorContextProfile));
        profile.or_else(|| all.iter().flatten().find(|c| c.GetExifColorSpace().is_ok_and(|s| s == 2))).cloned()
    }
}
fn screen(f: &IWICImagingFactory, src: &IWICBitmapSource, from: &IWICColorContext) -> Result<IWICBitmapSource> {
    unsafe {
        let to = f.CreateColorContext()?;
        to.InitializeFromExifColorSpace(1)?;
        let t = f.CreateColorTransformer()?;
        t.Initialize(src, from, &to, &GUID_WICPixelFormat32bppBGRA)?;
        t.cast()
    }
}
/// What the camera has written down, a line each.
fn about(q: &IWICMetadataQueryReader) -> Vec<String> {
    let text = |n: PCWSTR| -> Option<String> {
        let v = value(q, n)?;
        let s = unsafe { PropVariantToStringAlloc(&v).ok().map(skew_platform::util::take)? };
        Some(s.trim().to_string()).filter(|s| !s.is_empty())
    };
    let real = |n: PCWSTR| value(q, n).and_then(|v| f64::try_from(&v).ok()).filter(|v| *v > 0.0 && v.is_finite());
    let mut how = vec![];
    if let Some(t) = real(w!("System.Photo.ExposureTime")) {
        how.push(if t < 0.5 { format!("1/{:.0} s", 1.0 / t) } else { format!("{t:.1} s") });
    }
    how.extend(real(w!("System.Photo.FNumber")).map(|v| format!("f/{v:.1}")));
    how.extend(number(q, w!("System.Photo.ISOSpeed")).map(|v| format!("ISO {v}")));
    text(w!("System.Photo.CameraModel")).into_iter().chain((!how.is_empty()).then(|| how.join("  "))).collect()
}

/// What is wanted, the most urgent first. Only the newest list counts, so whoever leafs quickly does not wait for what has
/// long gone by.
#[derive(Default)]
pub struct Desk {
    jobs: Mutex<(Vec<Job>, Option<Job>)>,
    bell: Condvar,
}
impl Desk {
    pub fn set(&self, jobs: Vec<Job>) {
        let mut l = self.jobs.lock().unwrap();
        // One that is under way will arrive anyway.
        let busy = l.1.take();
        l.0 = jobs.into_iter().filter(|j| busy.as_ref() != Some(j)).collect();
        l.1 = busy;
        self.bell.notify_all();
    }
    /// Work until `done` says that nobody waits any more.
    pub fn serve(&self, mut done: impl FnMut(Job, Result<Shot>) -> bool) {
        loop {
            let job = {
                let mut l = self.bell.wait_while(self.jobs.lock().unwrap(), |l| l.0.is_empty()).unwrap();
                let j = l.0.remove(0);
                l.1 = Some(j.clone());
                j
            };
            let r = read(&job);
            self.jobs.lock().unwrap().1 = None;
            if !done(job, r) {
                return;
            }
        }
    }
}

/// A moving picture. Its frames are only parts, laid over what is there already.
pub struct Gif {
    f: IWICImagingFactory,
    d: IWICBitmapDecoder,
    count: u32,
    at: u32,
    pub size: (u32, u32),
    whole: Vec<u8>,
    /// What to do with the last part before the next one: its place, and how it was there before.
    undo: Option<([u32; 4], Option<Vec<u8>>)>,
}
impl Gif {
    pub fn open(path: &Path) -> Result<Gif> {
        // From memory, so that the file is free.
        let bytes = std::fs::read(path)?;
        unsafe {
            let f = wic()?;
            let s: IStream = windows::Win32::UI::Shell::SHCreateMemStream(Some(&bytes)).ok_or(E_OUTOFMEMORY)?;
            let d = f.CreateDecoderFromStream(&s, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?;
            let count = d.GetFrameCount()?;
            let (mut w, mut h) = size_of(&d.GetFrame(0)?.cast()?)?;
            if let Ok(q) = d.GetMetadataQueryReader() {
                w = number(&q, w!("/logscrdesc/Width")).unwrap_or(w).max(1);
                h = number(&q, w!("/logscrdesc/Height")).unwrap_or(h).max(1);
            }
            if count == 0 || w > 8192 || h > 8192 {
                return Err(E_FAIL.into());
            }
            Ok(Gif { f, d, count, at: 0, size: (w, h), whole: vec![0; (w * h * 4) as usize], undo: None })
        }
    }
    /// The next frame, and how many milliseconds it stays.
    pub fn next(&mut self) -> Result<(Pixels, u64)> {
        let w = self.size.0 as usize;
        if self.at == 0 {
            self.whole.fill(0);
            self.undo = None;
        }
        if let Some(([x, y, pw, ph], old)) = self.undo.take() {
            for r in 0..ph as usize {
                let (from, n) = (((y as usize + r) * w + x as usize) * 4, pw as usize * 4);
                match &old {
                    Some(o) => self.whole[from..from + n].copy_from_slice(&o[r * n..(r + 1) * n]),
                    None => self.whole[from..from + n].fill(0),
                }
            }
        }
        unsafe {
            let fr = self.d.GetFrame(self.at)?;
            let q = fr.GetMetadataQueryReader().ok();
            let get = |n: PCWSTR| q.as_ref().and_then(|q| number(q, n)).unwrap_or(0);
            let (x, y) = (get(w!("/imgdesc/Left")).min(self.size.0), get(w!("/imgdesc/Top")).min(self.size.1));
            let (fw, fh) = size_of(&fr.cast()?)?;
            let (pw, ph) = (fw.min(self.size.0 - x), fh.min(self.size.1 - y));
            let after = get(w!("/grctlext/Disposal"));
            let mut kept = vec![];
            if pw > 0 && ph > 0 {
                let c = self.f.CreateFormatConverter()?;
                c.Initialize(&fr, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
                let mut part = vec![0u8; (pw * ph * 4) as usize];
                c.CopyPixels(&WICRect { X: 0, Y: 0, Width: pw as i32, Height: ph as i32 }, pw * 4, &mut part)?;
                for r in 0..ph as usize {
                    let row = &mut self.whole[((y as usize + r) * w + x as usize) * 4..][..pw as usize * 4];
                    if after == 3 {
                        kept.extend_from_slice(row);
                    }
                    for (to, from) in row.as_chunks_mut::<4>().0.iter_mut().zip(part[r * pw as usize * 4..].as_chunks::<4>().0) {
                        if from[3] != 0 {
                            *to = *from;
                        }
                    }
                }
                self.undo = match after {
                    2 => Some(([x, y, pw, ph], None)),
                    3 => Some(([x, y, pw, ph], Some(kept))),
                    _ => None,
                };
            }
            self.at = (self.at + 1) % self.count;
            // Everybody shows those without a time, or with a silly one, at ten a second.
            let wait = get(w!("/grctlext/Delay"));
            Ok((Pixels { w: self.size.0, h: self.size.1, bgra: self.whole.clone() }, if wait < 2 { 100 } else { wait as u64 * 10 }))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use skew_platform::util::thread;

    fn file(name: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join(name)
    }
    /// The parts of Windows this needs want a thread that has asked for them.
    fn apart(f: fn()) {
        let (done, wait) = std::sync::mpsc::channel();
        thread("test", move || {
            f();
            let _ = done.send(());
        });
        wait.recv().expect("the test failed on its thread");
    }
    fn colour(p: &Pixels, x: u32, y: u32) -> char {
        let i = ((y * p.w + x) * 4) as usize;
        match p.bgra[i..i + 3] {
            [b, g, r] if r > 180 && g > 180 && b > 180 => 'w',
            [b, g, r] if r > b && r > g => 'r',
            [b, g, _] if g > b => 'g',
            _ => 'b',
        }
    }
    fn corners(p: &Pixels) -> String {
        let (x, y) = (p.w / 8, p.h / 8);
        [(x, y), (p.w - x, y), (x, p.h - y), (p.w - x, p.h - y)].iter().map(|c| colour(p, c.0, c.1)).collect()
    }
    #[test]
    fn a_picture_comes_the_right_way_up() {
        apart(|| {
            let job = |turns, room, part| Job { path: file("held.jpg"), turns, room, part };
            let s = read(&job(0, (1000, 1000), None)).unwrap();
            assert_eq!((s.size, (s.px.w, s.px.h), corners(&s.px).as_str()), ((208, 304), (208, 304), "rgbw"));
            assert!(!s.clear && !s.moves && s.about.iter().any(|a| a.contains("Test Camera")), "{:?}", s.about);
            // Smaller for a small window, and turned once more by hand.
            let s = read(&job(1, (152, 152), None)).unwrap();
            assert_eq!((s.size, (s.px.w, s.px.h), corners(&s.px).as_str()), ((304, 208), (152, 104), "brwg"));
            // The upper right quarter alone.
            let s = read(&job(0, (104, 152), Some([104, 0, 104, 152]))).unwrap();
            assert_eq!(((s.px.w, s.px.h), corners(&s.px).as_str()), ((104, 152), "gggg"));
            assert!(read(&Job { path: file("nothing.jpg"), ..job(0, (9, 9), None) }).is_err());
        });
    }
    #[test]
    fn a_moving_picture_goes_round() {
        apart(|| {
            assert!(read(&Job { path: file("moving.gif"), turns: 0, room: (500, 500), part: None }).unwrap().moves);
            let mut g = Gif::open(&file("moving.gif")).unwrap();
            for i in [0, 1, 2, 3, 0, 1u32] {
                let (p, ms) = g.next().unwrap();
                assert_eq!(((p.w, p.h), ms), ((120, 90), 120));
                for n in 0..4 {
                    assert_eq!(colour(&p, 20 + n * 25, 45), if n == i { 'r' } else { 'b' }, "frame {i}, place {n}");
                }
            }
        });
    }
}
