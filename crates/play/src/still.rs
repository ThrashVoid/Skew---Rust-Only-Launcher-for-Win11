use skew_platform::image::Pixels;
use std::path::Path;
use windows::core::*;
use windows::Win32::Foundation::E_FAIL;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::Com::*;

const VIDEO: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;

/// The key pictures at these times (in seconds), `height` high. A key picture is quick, because it needs no other, and the
/// nearest one before the time is taken. `each` gets them one by one, with the place in `times`, and ends it with `false`.
/// It takes a while, so it belongs on a thread of its own.
pub fn pictures(file: &Path, times: &[f64], height: u32, mut each: impl FnMut(usize, Pixels) -> bool) -> Result<()> {
    crate::warm::warm();
    unsafe {
        let com = CoInitializeEx(None, COINIT_MULTITHREADED);
        let r = MFStartup(MF_VERSION, MFSTARTUP_LITE).and_then(|_| {
            let r = Reader::new(file, height).map(|r| {
                for (i, t) in times.iter().enumerate() {
                    // One that cannot be read is no reason to go without the others.
                    if let Ok(p) = r.at(*t) {
                        if !each(i, p) {
                            break;
                        }
                    }
                }
            });
            let _ = MFShutdown();
            r
        });
        if com.is_ok() {
            CoUninitialize();
        }
        r
    }
}

struct Reader {
    reader: IMFSourceReader,
    w: u32,
    h: u32,
    /// As photos say it: 6 is a quarter turn to the right.
    turn: u16,
}
impl Reader {
    unsafe fn new(file: &Path, height: u32) -> Result<Reader> {
        unsafe {
            let mut a = None;
            MFCreateAttributes(&mut a, 1)?;
            let a = a.ok_or(E_FAIL)?;
            // Windows makes them small and turns them into colours of a screen.
            a.SetUINT32(&MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING, 1)?;
            // Not by its name, which would be read as an address: `100%.mp4`, `#1.mp4`.
            let bytes = MFCreateMFByteStreamOnStreamEx(&crate::file(file)?)?;
            bytes.cast::<IMFAttributes>()?.SetString(&MF_BYTESTREAM_CONTENT_TYPE, crate::kind(file))?;
            let reader = MFCreateSourceReaderFromByteStream(&bytes, &a)?;
            reader.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false)?;
            reader.SetStreamSelection(VIDEO, true)?;
            let native = reader.GetNativeMediaType(VIDEO, 0)?;
            let size = native.GetUINT64(&MF_MT_FRAME_SIZE)?;
            let (fw, fh) = ((size >> 32) as u32, size as u32);
            if fw == 0 || fh == 0 {
                return Err(E_FAIL.into());
            }
            // Degrees against the clock.
            let turn = match native.GetUINT32(&MF_MT_VIDEO_ROTATION).unwrap_or(0) {
                90 => 8,
                180 => 3,
                270 => 6,
                _ => 1,
            };
            let short = if turn >= 6 { fw } else { fh };
            let k = (height as f64 / short as f64).min(1.0);
            // Even numbers, which every step on the way can handle.
            let even = |v: u32| ((v as f64 * k / 2.0).round() as u32 * 2).max(2);
            let (w, h) = (even(fw), even(fh));
            let t = MFCreateMediaType()?;
            t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            t.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)?;
            t.SetUINT64(&MF_MT_FRAME_SIZE, (w as u64) << 32 | h as u64)?;
            t.SetUINT32(&MF_MT_DEFAULT_STRIDE, w * 4)?;
            reader.SetCurrentMediaType(VIDEO, None, &t)?;
            Ok(Reader { reader, w, h, turn })
        }
    }
    unsafe fn at(&self, time: f64) -> Result<Pixels> {
        unsafe {
            self.reader.SetCurrentPosition(&GUID::zeroed(), &PROPVARIANT::from((time.max(0.0) * 1e7) as i64))?;
            // The first answers can be empty: a change of format, a gap.
            for _ in 0..50 {
                let (mut flags, mut sample) = (0u32, None);
                self.reader.ReadSample(VIDEO, 0, None, Some(&mut flags), None, Some(&mut sample))?;
                if let Some(s) = sample {
                    return self.pixels(&s);
                }
                if flags & (MF_SOURCE_READERF_ENDOFSTREAM.0 | MF_SOURCE_READERF_ERROR.0) as u32 != 0 {
                    break;
                }
            }
            Err(E_FAIL.into())
        }
    }
    unsafe fn pixels(&self, s: &IMFSample) -> Result<Pixels> {
        unsafe {
            let b = s.ConvertToContiguousBuffer()?;
            let (mut data, mut len) = (std::ptr::null_mut(), 0);
            b.Lock(&mut data, None, Some(&mut len))?;
            let want = (self.w * self.h * 4) as usize;
            let bgra = (len as usize >= want && !data.is_null()).then(|| std::slice::from_raw_parts(data, want).to_vec());
            b.Unlock()?;
            let mut bgra = bgra.ok_or(E_FAIL)?;
            // The fourth byte means nothing here.
            bgra.iter_mut().skip(3).step_by(4).for_each(|a| *a = 255);
            Ok(Pixels { w: self.w, h: self.h, bgra }.turned(self.turn))
        }
    }
}
