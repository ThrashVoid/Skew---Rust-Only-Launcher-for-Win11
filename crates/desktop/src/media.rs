//! Videos, moving pictures and photographs, one frame at a time.
use crate::gpu::{late, Canvas, Gpu};
use skew_core::desktop::{Fit, Play};
use skew_platform::image::Pixels;
use std::sync::OnceLock;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::Com::*;

const VIDEO: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;

/// What we need of Media Foundation.
pub(crate) struct Mf {
    attributes: unsafe extern "system" fn(*mut Option<IMFAttributes>, u32) -> HRESULT,
    pub kind: unsafe extern "system" fn(*mut Option<IMFMediaType>) -> HRESULT,
    manager: unsafe extern "system" fn(*mut u32, *mut Option<IMFDXGIDeviceManager>) -> HRESULT,
    pub open: unsafe extern "system" fn(PCWSTR, *mut std::ffi::c_void, *mut Option<IMFSourceReader>) -> HRESULT,
}
pub(crate) fn mf() -> Result<&'static Mf> {
    static MF: OnceLock<Option<Mf>> = OnceLock::new();
    #[allow(clippy::missing_transmute_annotations)]
    let load = || -> Result<Mf> {
        let (plat, read) = (w!("mfplat.dll"), w!("mfreadwrite.dll"));
        unsafe {
            let start: unsafe extern "system" fn(u32, u32) -> HRESULT = std::mem::transmute(late(plat, s!("MFStartup"))?);
            start(MF_VERSION, MFSTARTUP_LITE).ok()?;
            Ok(Mf {
                attributes: std::mem::transmute(late(plat, s!("MFCreateAttributes"))?),
                kind: std::mem::transmute(late(plat, s!("MFCreateMediaType"))?),
                manager: std::mem::transmute(late(plat, s!("MFCreateDXGIDeviceManager"))?),
                open: std::mem::transmute(late(read, s!("MFCreateSourceReaderFromURL"))?),
            })
        }
    };
    // Some editions of Windows come without it.
    MF.get_or_init(|| load().ok()).as_ref().ok_or(E_NOTIMPL.into())
}

pub struct Video {
    reader: IMFSourceReader,
    _manager: Option<IMFDXGIDeviceManager>,
    /// Of the frames as they come, and of the video itself.
    size: (u32, u32),
    pub own: (f32, f32),
    /// Seconds of the last frame, and what the rounds before it add up to.
    at: f64,
    before: f64,
    canvas: Canvas,
}
impl Video {
    /// Frames come no larger than they are shown.
    pub fn open(g: &Gpu, path: &str, fit: Fit, screen: (u32, u32), play: &Play, at: f64) -> Result<Video> {
        let mut last = Error::empty();
        // On the graphics card if it can, then with the better of the two converters, then with what is always there.
        for (card, better) in [(true, true), (false, true), (false, false)] {
            if card && !g.video {
                continue;
            }
            match Self::with(g, path, fit, screen, play, at, (card, better)) {
                Ok(v) => return Ok(v),
                Err(e) => last = e,
            }
        }
        Err(last)
    }
    fn with(g: &Gpu, path: &str, fit: Fit, screen: (u32, u32), play: &Play, at: f64, (card, better): (bool, bool)) -> Result<Video> {
        let m = mf()?;
        unsafe {
            let mut a = None;
            (m.attributes)(&mut a, 4).ok()?;
            let a = a.ok_or(Error::from(E_FAIL))?;
            let mut manager = None;
            if card {
                let mut token = 0;
                (m.manager)(&mut token, &mut manager).ok()?;
                let d = manager.as_ref().ok_or(Error::from(E_FAIL))?;
                d.ResetDevice(&g.dev, token)?;
                a.SetUnknown(&MF_SOURCE_READER_D3D_MANAGER, d)?;
                a.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, 1)?;
            }
            a.SetUINT32(if better { &MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING } else { &MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING }, 1)?;
            let mut reader = None;
            (m.open)(PCWSTR(HSTRING::from(path).as_ptr()), a.as_raw(), &mut reader).ok()?;
            let reader = reader.ok_or(Error::from(E_FAIL))?;
            reader.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false)?;
            reader.SetStreamSelection(VIDEO, true)?;
            let own = size(&reader.GetNativeMediaType(VIDEO, 0)?)?;
            let turned = play.turned((own.0 as f32, own.1 as f32));
            let r = fit.place(turned, (screen.0 as f32, screen.1 as f32));
            let k = (r.w / turned.0).max(r.h / turned.1).min(1.0);
            let even = |v: u32| (((v as f32 * k / 2.0).round() as u32) * 2).max(2);
            let want = if better && k < 0.98 { (even(own.0), even(own.1)) } else { own };
            let set = |sub: &GUID| -> Result<()> {
                let mut t = None;
                (m.kind)(&mut t).ok()?;
                let t = t.ok_or(Error::from(E_FAIL))?;
                t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
                t.SetGUID(&MF_MT_SUBTYPE, sub)?;
                if better {
                    t.SetUINT64(&MF_MT_FRAME_SIZE, (want.0 as u64) << 32 | want.1 as u64)?;
                }
                reader.SetCurrentMediaType(VIDEO, None, &t)
            };
            set(&MFVideoFormat_RGB32).or_else(|_| set(&MFVideoFormat_ARGB32))?;
            let size = size(&reader.GetCurrentMediaType(VIDEO)?)?;
            let mut v = Video { reader, _manager: manager, size, own: (own.0 as f32, own.1 as f32), at: 0.0, before: 0.0, canvas: g.canvas(size.0, size.1)? };
            if at > 0.0 {
                // Only close to it: decoders can begin at some frames and not at others.
                let _ = v.seek(at);
            }
            Ok(v)
        }
    }
    fn seek(&mut self, at: f64) -> Result<()> {
        unsafe { self.reader.SetCurrentPosition(&GUID::zeroed(), &PROPVARIANT::from((at * 1e7) as i64)) }
    }
    /// Where it is in the file, to go on from there later.
    pub fn position(&self) -> f64 {
        self.at
    }
    pub fn canvas(&self) -> &Canvas {
        &self.canvas
    }
    /// Take the next frame and say when it is due, in seconds from the beginning, all rounds counted.
    pub fn next(&mut self, g: &Gpu) -> Result<f64> {
        let mut empty = 0;
        loop {
            let (mut flags, mut time, mut sample) = (0u32, 0i64, None);
            unsafe { self.reader.ReadSample(VIDEO, 0, None, Some(&mut flags), Some(&mut time), Some(&mut sample))? };
            if flags & MF_SOURCE_READERF_ERROR.0 as u32 != 0 {
                return Err(E_FAIL.into());
            }
            if flags & MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED.0 as u32 != 0 {
                self.size = size(&unsafe { self.reader.GetCurrentMediaType(VIDEO)? })?;
                self.canvas = g.canvas(self.size.0, self.size.1)?;
            }
            if let Some(s) = sample {
                let t = time as f64 / 1e7;
                self.take(g, &s)?;
                self.at = t;
                return Ok(self.before + t);
            }
            if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                // Round and round. A file without a single frame must not keep us here.
                empty += 1;
                if empty > 1 {
                    return Err(E_FAIL.into());
                }
                self.before += self.at + 1.0 / 30.0;
                self.seek(0.0)?;
            }
        }
    }
    fn take(&self, g: &Gpu, s: &IMFSample) -> Result<()> {
        unsafe {
            if let Ok(b) = s.GetBufferByIndex(0).and_then(|b| b.cast::<IMFDXGIBuffer>()) {
                let mut t: Option<ID3D11Texture2D> = None;
                b.GetResource(&ID3D11Texture2D::IID, &mut t as *mut _ as _)?;
                let t = t.ok_or(Error::from(E_FAIL))?;
                let part = D3D11_BOX { right: self.canvas.w, bottom: self.canvas.h, back: 1, ..Default::default() };
                g.ctx.CopySubresourceRegion(&self.canvas.texture, 0, 0, 0, 0, &t, b.GetSubresourceIndex()?, Some(&part));
                return Ok(());
            }
            let b = s.ConvertToContiguousBuffer()?;
            let (w, h) = self.size;
            if let Ok(two) = b.cast::<IMF2DBuffer>() {
                let (mut top, mut pitch) = (std::ptr::null_mut(), 0);
                two.Lock2D(&mut top, &mut pitch)?;
                if pitch > 0 {
                    g.fill(&self.canvas, top, pitch as u32);
                } else {
                    let rows: Vec<u8> = (0..h as isize).flat_map(|y| std::slice::from_raw_parts(top.offset(y * pitch as isize), w as usize * 4)).copied().collect();
                    g.fill(&self.canvas, rows.as_ptr(), w * 4);
                }
                return two.Unlock2D();
            }
            let (mut p, mut n) = (std::ptr::null_mut(), 0);
            b.Lock(&mut p, None, Some(&mut n))?;
            if n >= w * h * 4 {
                g.fill(&self.canvas, p, w * 4);
            }
            b.Unlock()
        }
    }
}
fn size(t: &IMFMediaType) -> Result<(u32, u32)> {
    let v = unsafe { t.GetUINT64(&MF_MT_FRAME_SIZE)? };
    let s = ((v >> 32) as u32, v as u32);
    if s.0 == 0 || s.1 == 0 || s.0 > 16384 || s.1 > 16384 {
        return Err(E_FAIL.into());
    }
    Ok(s)
}

fn wic() -> Result<IWICImagingFactory> {
    unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }
}
fn number(q: &IWICMetadataQueryReader, name: PCWSTR) -> Option<u32> {
    let mut v = PROPVARIANT::default();
    unsafe { q.GetMetadataByName(name, &mut v).ok()? };
    u16::try_from(&v).map(|v| v as u32).or_else(|_| u32::try_from(&v)).ok().or_else(|| unsafe {
        // Single bytes have no conversion of their own.
        let raw = &v.Anonymous.Anonymous;
        (raw.vt.0 == 17).then(|| raw.Anonymous.bVal as u32)
    })
}

/// A moving picture. Its frames are only parts, laid over what is there already.
pub struct Gif {
    f: IWICImagingFactory,
    d: IWICBitmapDecoder,
    pub count: u32,
    at: u32,
    pub size: (u32, u32),
    whole: Vec<u8>,
    /// What to do with the last part before the next one: its place, and how it was there before.
    undo: Option<([u32; 4], Option<Vec<u8>>)>,
    due: f64,
    canvas: Canvas,
}
impl Gif {
    pub fn open(g: &Gpu, path: &str) -> Result<Gif> {
        unsafe {
            let f = wic()?;
            let d = f.CreateDecoderFromFilename(&HSTRING::from(path), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)?;
            let count = d.GetFrameCount()?;
            let (mut w, mut h) = (0, 0);
            d.GetFrame(0)?.GetSize(&mut w, &mut h)?;
            if let Ok(q) = d.GetMetadataQueryReader() {
                w = number(&q, w!("/logscrdesc/Width")).unwrap_or(w).max(1);
                h = number(&q, w!("/logscrdesc/Height")).unwrap_or(h).max(1);
            }
            if count == 0 || w > 8192 || h > 8192 {
                return Err(E_FAIL.into());
            }
            Ok(Gif { f, d, count, at: 0, size: (w, h), whole: vec![0; (w * h * 4) as usize], undo: None, due: 0.0, canvas: g.canvas(w, h)? })
        }
    }
    pub fn canvas(&self) -> &Canvas {
        &self.canvas
    }
    pub fn next(&mut self, g: &Gpu) -> Result<f64> {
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
            let (mut fw, mut fh) = (0, 0);
            fr.GetSize(&mut fw, &mut fh)?;
            let (pw, ph) = (fw.min(self.size.0 - x), fh.min(self.size.1 - y));
            let c = self.f.CreateFormatConverter()?;
            c.Initialize(&fr, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
            let mut part = vec![0u8; (pw * ph * 4) as usize];
            c.CopyPixels(&WICRect { X: 0, Y: 0, Width: pw as i32, Height: ph as i32 }, pw * 4, &mut part)?;
            let after = get(w!("/grctlext/Disposal"));
            let mut kept = Vec::with_capacity(if after == 3 { part.len() } else { 0 });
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
            g.fill(&self.canvas, self.whole.as_ptr(), self.size.0 * 4);
            let now = self.due;
            // Everybody shows those without a time, or with a silly one, at ten a second.
            let wait = get(w!("/grctlext/Delay"));
            self.due += if wait < 2 { 0.1 } else { wait as f64 / 100.0 };
            self.at = (self.at + 1) % self.count;
            Ok(now)
        }
    }
}

/// A photograph as the screen shows it. Read and scaled in strips, so even a huge one needs no more than the screen.
pub fn photo(path: &str, fit: Fit, screen: (u32, u32), play: &Play) -> Result<Pixels> {
    unsafe {
        let f = wic()?;
        let fr = f.CreateDecoderFromFilename(&HSTRING::from(path), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)?.GetFrame(0)?;
        let how = fr.GetMetadataQueryReader().ok().and_then(|q| number(&q, w!("/app1/ifd/{ushort=274}"))).unwrap_or(1);
        let mut src: IWICBitmapSource = fr.cast()?;
        // As the camera was held, and then as somebody wants it.
        let held = match how {
            6 => 1,
            3 => 2,
            8 => 3,
            _ => 0,
        };
        let turn = [None, Some(WICBitmapTransformRotate90), Some(WICBitmapTransformRotate180), Some(WICBitmapTransformRotate270)][(held + play.turn as usize) % 4];
        let (mut w, mut h) = (0, 0);
        src.GetSize(&mut w, &mut h)?;
        if let Some(t) = turn {
            // First smaller, because turning needs all of it in memory.
            let k = (screen.0.max(screen.1) as f32 * 1.5 / w.min(h) as f32).min(1.0);
            let s = f.CreateBitmapScaler()?;
            s.Initialize(&src, ((w as f32 * k) as u32).max(1), ((h as f32 * k) as u32).max(1), WICBitmapInterpolationModeFant)?;
            let kept = f.CreateBitmapFromSource(&s, WICBitmapCacheOnLoad)?;
            let r = f.CreateBitmapFlipRotator()?;
            r.Initialize(&kept, t)?;
            src = r.cast()?;
            src.GetSize(&mut w, &mut h)?;
        }
        if w == 0 || h == 0 {
            return Err(E_FAIL.into());
        }
        let r = fit.place((w as f32, h as f32), (screen.0 as f32, screen.1 as f32));
        let (rw, rh) = ((r.w.round() as u32).max(1), (r.h.round() as u32).max(1));
        if (rw, rh) != (w, h) {
            let s = f.CreateBitmapScaler()?;
            let mode = if rw < w { WICBitmapInterpolationModeFant } else { WICBitmapInterpolationModeCubic };
            s.Initialize(&src, rw, rh, mode)?;
            src = s.cast()?;
        }
        let c = f.CreateFormatConverter()?;
        c.Initialize(&src, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
        let (x, y) = (r.x.round() as i32, r.y.round() as i32);
        let (sx, sy) = ((-x).max(0), (-y).max(0));
        let (dx, dy) = (x.max(0) as usize, y.max(0) as usize);
        let (cw, ch) = ((rw as i32 - sx).min(screen.0 as i32 - dx as i32).max(0), (rh as i32 - sy).min(screen.1 as i32 - dy as i32).max(0));
        let stride = screen.0 as usize * 4;
        let mut bgra = vec![0u8; stride * screen.1 as usize];
        if cw > 0 && ch > 0 {
            c.CopyPixels(&WICRect { X: sx, Y: sy, Width: cw, Height: ch }, stride as u32, &mut bgra[dy * stride + dx * 4..])?;
        }
        if play.sharpness != 0.0 && cw > 0 && ch > 0 {
            sharpen(&mut bgra, screen.0 as usize, (dx, dy, cw as usize, ch as usize), play.sharpness);
        }
        grade(&mut bgra, play);
        Ok(Pixels { w: screen.0, h: screen.1, bgra })
    }
}
/// The same as `frame` does on the graphics card, for the part of the screen the picture lies in: left, top, width, height.
fn sharpen(bgra: &mut [u8], width: usize, (x, y, w, h): (usize, usize, usize, usize), amount: f32) {
    let from = bgra.to_vec();
    let (d, k) = if amount < 0.0 { (2, amount) } else { (1, amount * 1.6) };
    for j in 0..h {
        let rows = [j.saturating_sub(d), j, (j + d).min(h - 1)].map(|r| (y + r) * width);
        for i in 0..w {
            let cols = [i.saturating_sub(d), i, (i + d).min(w - 1)].map(|c| x + c);
            for n in 0..3 {
                let at = |r: usize, c: usize| from[(rows[r] + cols[c]) * 4 + n] as i32;
                let c = at(1, 1);
                let around = at(0, 0) + at(0, 1) + at(0, 2) + at(1, 0) + at(1, 2) + at(2, 0) + at(2, 1) + at(2, 2);
                bgra[(rows[1] + cols[1]) * 4 + n] = (c as f32 + (c as f32 - around as f32 / 8.0) * k + 0.5).clamp(0.0, 255.0) as u8;
            }
        }
    }
}
/// The same as `graded` does on the graphics card; it is made for solid pictures.
fn grade(bgra: &mut [u8], p: &Play) {
    let plain = [p.brightness, p.contrast, p.saturation, p.hue] == [0.0; 4];
    let (s, k) = (p.hue * std::f32::consts::PI).sin_cos();
    for px in bgra.as_chunks_mut::<4>().0 {
        if !plain {
            let mut c = [px[2], px[1], px[0]].map(|v| (v as f32 / 255.0 - 0.5) * (1.0 + p.contrast * 0.8) + 0.5 + p.brightness * 0.4);
            let g = c[0] * 0.2126 + c[1] * 0.7152 + c[2] * 0.0722;
            c = c.map(|v| g + (v - g) * (1.0 + p.saturation));
            if p.hue != 0.0 {
                let n = 0.57735;
                let dot = n * (c[0] + c[1] + c[2]) * n * (1.0 - k);
                c = [c[0] * k + n * (c[2] - c[1]) * s + dot, c[1] * k + n * (c[0] - c[2]) * s + dot, c[2] * k + n * (c[1] - c[0]) * s + dot];
            }
            let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
            (px[0], px[1], px[2]) = (q(c[2]), q(c[1]), q(c[0]));
        }
        px[3] = 255;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sharper_and_softer() {
        // Dark at the left and light at the right, inside of a frame that is not part of the picture.
        let made = |amount| {
            let mut v = vec![0u8; 8 * 6 * 4];
            for y in 1..5 {
                for x in 1..7 {
                    v[(y * 8 + x) * 4..][..3].fill(if x < 4 { 80 } else { 160 });
                }
            }
            sharpen(&mut v, 8, (1, 1, 6, 4), amount);
            (0..8).map(|x| v[(2 * 8 + x) * 4]).collect::<Vec<_>>()
        };
        let (hard, soft) = (made(1.0), made(-1.0));
        assert!(hard[3] < 80 && hard[4] > 160, "{hard:?}");
        assert!(soft[3] > 80 && soft[4] < 160, "{soft:?}");
        // Away from the edge nothing changes, also not next to the frame.
        assert_eq!((hard[0], hard[1], hard[6], hard[7]), (0, 80, 160, 0));
    }
}
