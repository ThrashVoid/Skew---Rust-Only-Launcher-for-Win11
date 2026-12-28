use skew_cut::Job;
use std::mem::ManuallyDrop;
use windows::core::*;
use windows::Win32::Foundation::{E_ABORT, E_FAIL};
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Variant::VARIANT;

/// Of 100: high enough that nobody finds the seam.
const QUALITY: u32 = 90;
/// Pictures are told apart by their time, and this is far enough from one to the next.
const STEP: i64 = 100_000;

/// Unpacks what a piece of a video begins or ends with and packs the pictures that are wanted again, for
/// [`skew_cut::Source::exact`]. Windows has all it takes, on every PC and without a graphics card.
/// It takes a while, so it belongs on a thread of its own. `stop` is asked before every picture.
pub fn recode(job: &Job, stop: &dyn Fn() -> bool) -> Option<Vec<Vec<u8>>> {
    unsafe {
        let com = CoInitializeEx(None, COINIT_MULTITHREADED);
        let r = MFStartup(MF_VERSION, MFSTARTUP_LITE).and_then(|_| {
            let r = run(job, stop);
            let _ = MFShutdown();
            r
        });
        if com.is_ok() {
            CoUninitialize();
        }
        r.ok()
    }
}

unsafe fn run(job: &Job, stop: &dyn Fn() -> bool) -> Result<Vec<Vec<u8>>> {
    unsafe {
        let mut unpack = Unpack::new(job)?;
        let mut pack = Pack::new(job)?;
        let mut out = vec![];
        let mut next = job.from;
        let mut each = |place: usize, picture: Vec<u8>, pack: &mut Pack| -> Result<()> {
            // They come in the order they are shown, and none may be missing.
            if place >= job.from && place < job.to {
                if place != next {
                    return Err(E_FAIL.into());
                }
                next += 1;
                pack.put(place, &picture, &mut out)?;
            }
            Ok(())
        };
        for (p, place) in job.packets.iter().zip(&job.places) {
            if stop() {
                return Err(E_ABORT.into());
            }
            unpack.put(p, *place)?;
            while let Some((place, picture)) = unpack.get()? {
                each(place, picture, &mut pack)?;
            }
        }
        unpack.m.ProcessMessage(MFT_MESSAGE_COMMAND_DRAIN, 0)?;
        while let Some((place, picture)) = unpack.get()? {
            each(place, picture, &mut pack)?;
        }
        pack.finish(&mut out)?;
        Ok(out)
    }
}

unsafe fn sample(bytes: &[u8], place: usize) -> Result<IMFSample> {
    unsafe {
        let b = MFCreateMemoryBuffer(bytes.len() as u32)?;
        let mut data = std::ptr::null_mut();
        b.Lock(&mut data, None, None)?;
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), data, bytes.len());
        b.Unlock()?;
        b.SetCurrentLength(bytes.len() as u32)?;
        let s = MFCreateSample()?;
        s.AddBuffer(&b)?;
        s.SetSampleTime(place as i64 * STEP)?;
        s.SetSampleDuration(STEP)?;
        Ok(s)
    }
}
unsafe fn bytes(s: &IMFSample) -> Result<Vec<u8>> {
    unsafe {
        let b = s.ConvertToContiguousBuffer()?;
        let (mut data, mut len) = (std::ptr::null_mut(), 0);
        b.Lock(&mut data, None, Some(&mut len))?;
        let v = std::slice::from_raw_parts(data, len as usize).to_vec();
        b.Unlock()?;
        Ok(v)
    }
}
enum Got {
    Sample(IMFSample),
    /// It wants more first.
    Nothing,
    /// Its pictures look different from now on.
    Other,
}
unsafe fn output(m: &IMFTransform) -> Result<Got> {
    unsafe {
        let info = m.GetOutputStreamInfo(0)?;
        let own = info.dwFlags & MFT_OUTPUT_STREAM_PROVIDES_SAMPLES.0 as u32 != 0;
        let mut empty = None;
        if !own {
            let s = MFCreateSample()?;
            s.AddBuffer(&MFCreateMemoryBuffer(info.cbSize.max(1 << 16))?)?;
            empty = Some(s);
        }
        let mut o = [MFT_OUTPUT_DATA_BUFFER { pSample: ManuallyDrop::new(empty), ..Default::default() }];
        let r = m.ProcessOutput(0, &mut o, &mut 0);
        let [mut o] = o;
        let got = ManuallyDrop::take(&mut o.pSample);
        drop(ManuallyDrop::take(&mut o.pEvents));
        match r {
            Ok(()) => got.map(Got::Sample).ok_or(E_FAIL.into()),
            Err(e) if e.code() == MF_E_TRANSFORM_NEED_MORE_INPUT => Ok(Got::Nothing),
            Err(e) if e.code() == MF_E_TRANSFORM_STREAM_CHANGE => Ok(Got::Other),
            Err(e) => Err(e),
        }
    }
}
unsafe fn video(kind: &GUID, (w, h): (u32, u32)) -> Result<IMFMediaType> {
    unsafe {
        let t = MFCreateMediaType()?;
        t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        t.SetGUID(&MF_MT_SUBTYPE, kind)?;
        t.SetUINT64(&MF_MT_FRAME_SIZE, (w as u64) << 32 | h as u64)?;
        t.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
        Ok(t)
    }
}
/// Half of the processor at most: somebody is at work on the same computer.
fn threads() -> u32 {
    std::thread::available_parallelism().map_or(1, |n| (n.get() as u32 / 2).clamp(1, 8))
}

struct Unpack {
    m: IMFTransform,
    size: (u32, u32),
    /// From one line to the next, and from the brightness to the colours.
    stride: usize,
    lines: usize,
}
impl Unpack {
    unsafe fn new(job: &Job) -> Result<Unpack> {
        unsafe {
            let m: IMFTransform = CoCreateInstance(&CMSH264DecoderMFT, None, CLSCTX_INPROC_SERVER)?;
            if let Ok(a) = m.GetAttributes() {
                let _ = a.SetUINT32(&CODECAPI_AVDecNumWorkerThreads, threads());
            }
            m.SetInputType(0, &video(&MFVideoFormat_H264, job.size)?, 0)?;
            let mut u = Unpack { m, size: job.size, stride: 0, lines: 0 };
            u.settle()?;
            u.m.ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0)?;
            u.m.ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0)?;
            Ok(u)
        }
    }
    unsafe fn settle(&mut self) -> Result<()> {
        unsafe {
            for i in 0.. {
                let t = self.m.GetOutputAvailableType(0, i)?;
                if t.GetGUID(&MF_MT_SUBTYPE)? == MFVideoFormat_NV12 {
                    self.m.SetOutputType(0, &t, 0)?;
                    let size = t.GetUINT64(&MF_MT_FRAME_SIZE)?;
                    let (w, h) = ((size >> 32) as usize, size as u32 as usize);
                    self.stride = t.GetUINT32(&MF_MT_DEFAULT_STRIDE).map_or(w, |s| (s as usize).max(w));
                    self.lines = h;
                    return Ok(());
                }
            }
            Err(E_FAIL.into())
        }
    }
    unsafe fn put(&mut self, packet: &[u8], place: usize) -> Result<()> {
        unsafe { self.m.ProcessInput(0, &sample(packet, place)?, 0) }
    }
    /// The next picture and its place, without what lies outside of its edges.
    unsafe fn get(&mut self) -> Result<Option<(usize, Vec<u8>)>> {
        unsafe {
            loop {
                match output(&self.m)? {
                    Got::Nothing => return Ok(None),
                    Got::Other => self.settle()?,
                    Got::Sample(s) => {
                        let all = bytes(&s)?;
                        let place = (s.GetSampleTime()? as f64 / STEP as f64).round() as usize;
                        let (w, h) = (self.size.0 as usize, self.size.1 as usize);
                        let mut v = Vec::with_capacity(w * h * 3 / 2);
                        for y in (0..h).chain(self.lines..self.lines + h / 2) {
                            v.extend(all.get(y * self.stride..y * self.stride + w).ok_or(E_FAIL)?);
                        }
                        return Ok(Some((place, v)));
                    }
                }
            }
        }
    }
}

struct Pack {
    m: IMFTransform,
}
impl Pack {
    unsafe fn new(job: &Job) -> Result<Pack> {
        unsafe {
            let m: IMFTransform = CoCreateInstance(&CMSH264EncoderMFT, None, CLSCTX_INPROC_SERVER)?;
            let c: ICodecAPI = m.cast()?;
            let set = |id: &GUID, v: VARIANT| c.SetValue(id, &v);
            // What it can do depends on the version of Windows. What must be so is looked at in the result.
            let _ = set(&CODECAPI_AVEncCommonRateControlMode, VARIANT::from(eAVEncCommonRateControlMode_Quality.0 as u32));
            let _ = set(&CODECAPI_AVEncCommonQuality, VARIANT::from(QUALITY));
            let _ = set(&CODECAPI_AVEncMPVDefaultBPictureCount, VARIANT::from(0u32));
            let _ = set(&CODECAPI_AVEncH264CABACEnable, VARIANT::from(false));
            let _ = set(&CODECAPI_AVEncMPVGOPSize, VARIANT::from(1000u32));
            let _ = set(&CODECAPI_AVLowLatencyMode, VARIANT::from(true));
            let _ = set(&CODECAPI_AVEncNumWorkerThreads, VARIANT::from(threads()));
            let pace = (job.pace.clamp(1.0, 240.0) * 1000.0).round() as u64;
            // The same for every piece, so that all of them share their settings. The quality decides how much it really is.
            let rate = (job.size.0 as f64 * job.size.1 as f64 * job.pace * 0.25).clamp(2e6, 1e8) as u32;
            let t = video(&MFVideoFormat_H264, job.size)?;
            t.SetUINT32(&MF_MT_AVG_BITRATE, rate)?;
            t.SetUINT64(&MF_MT_FRAME_RATE, pace << 32 | 1000)?;
            t.SetUINT32(&MF_MT_MPEG2_PROFILE, eAVEncH264VProfile_Base.0 as u32)?;
            m.SetOutputType(0, &t, 0)?;
            let t = video(&MFVideoFormat_NV12, job.size)?;
            t.SetUINT64(&MF_MT_FRAME_RATE, pace << 32 | 1000)?;
            m.SetInputType(0, &t, 0)?;
            m.ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0)?;
            m.ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0)?;
            Ok(Pack { m })
        }
    }
    unsafe fn put(&mut self, place: usize, picture: &[u8], out: &mut Vec<Vec<u8>>) -> Result<()> {
        unsafe {
            self.m.ProcessInput(0, &sample(picture, place)?, 0)?;
            self.take(out)
        }
    }
    unsafe fn take(&mut self, out: &mut Vec<Vec<u8>>) -> Result<()> {
        unsafe {
            loop {
                match output(&self.m)? {
                    Got::Nothing => return Ok(()),
                    Got::Other => return Err(E_FAIL.into()),
                    Got::Sample(s) => {
                        let mut b = bytes(&s)?;
                        if out.is_empty() {
                            // Its settings, for the case that they are only told and not written.
                            let t = self.m.GetOutputCurrentType(0)?;
                            let mut head = vec![0; t.GetBlobSize(&MF_MT_MPEG_SEQUENCE_HEADER).unwrap_or(0) as usize];
                            if !head.is_empty() && !b.windows(4).take(64).any(|w| w[..3] == [0, 0, 1] && w[3] & 31 == 7) {
                                t.GetBlob(&MF_MT_MPEG_SEQUENCE_HEADER, &mut head, None)?;
                                head.append(&mut b);
                                b = head;
                            }
                        }
                        out.push(b);
                    }
                }
            }
        }
    }
    unsafe fn finish(&mut self, out: &mut Vec<Vec<u8>>) -> Result<()> {
        unsafe {
            self.m.ProcessMessage(MFT_MESSAGE_COMMAND_DRAIN, 0)?;
            self.take(out)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    /// A picture with something in it that moves, and some grain as cameras have it.
    fn picture((w, h): (u32, u32), n: usize) -> Vec<u8> {
        let mut seed = n as u32 + 1;
        let mut v: Vec<u8> = (0..w * h)
            .map(|i| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let (x, y) = (i % w + n as u32 * 3, i / w + n as u32);
                (((x / 2) ^ (y / 3)) as u8 / 2).wrapping_add(40 + (seed >> 30) as u8)
            })
            .collect();
        v.extend((0..w * h / 2).map(|i| 110 + (i / w / 16 % 32) as u8));
        v
    }

    /// Ten seconds lie between two key pictures at most in what people have, and the mark can be anywhere.
    #[test]
    fn large_pictures_are_packed_in_time() {
        for (size, n) in [((1280, 720), 125), ((1920, 1080), 125), ((3840, 2160), 30)] {
            let mut job = Job { size, pace: 30.0, packets: vec![], places: (0..n).collect(), from: n / 2, to: n };
            unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                MFStartup(MF_VERSION, MFSTARTUP_LITE).unwrap();
                let mut p = Pack::new(&job).unwrap();
                for i in 0..n {
                    p.put(i, &picture(size, i), &mut job.packets).unwrap();
                }
                p.finish(&mut job.packets).unwrap();
            }
            assert_eq!(job.packets.len(), n);
            let t = Instant::now();
            let made = recode(&job, &|| false).expect("Windows packs it");
            println!("{size:?}: {n} pictures read and {} packed in {:?}, {} KB each", made.len(), t.elapsed(), made.iter().map(|m| m.len()).sum::<usize>() / made.len() / 1024);
            assert_eq!(made.len(), n - n / 2);
        }
    }
}
