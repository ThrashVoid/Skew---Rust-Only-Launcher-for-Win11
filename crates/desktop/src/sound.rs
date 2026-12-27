//! The sound of a video on the desktop. It follows the pictures, and steps back when anything else can be heard.
use crate::media::mf;
use skew_platform::util;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation;
use windows::Win32::Media::Audio::*;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::Com::*;
use windows::Win32::System::Threading::GetCurrentProcessId;

const AUDIO: u32 = MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32;
/// How long it takes to come or go.
const FADE: f32 = 0.45;
/// So far from the pictures people begin to notice.
const DRIFT: f64 = 0.12;
/// Others have to be silent for so long before it comes back, which covers the pause between two songs.
const PATIENCE: Duration = Duration::from_secs(4);
/// Below this nobody hears anything.
const HEARD: f32 = 0.002;

/// What should be heard.
#[derive(Clone, Debug, PartialEq)]
pub struct Want {
    pub path: String,
    pub volume: f32,
    pub polite: bool,
    pub speed: f32,
}
#[derive(Default)]
struct State {
    want: Option<Want>,
    /// Where the pictures are, in seconds of the file, and when that was.
    at: Option<(f64, Instant)>,
    running: bool,
    /// For the report.
    now: String,
}
#[derive(Default)]
struct Shared(Mutex<State>, Condvar);
impl Shared {
    fn get(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn wait(&self, ms: u64) {
        drop(self.1.wait_timeout(self.get(), Duration::from_millis(ms)));
    }
}
#[derive(Clone, Default)]
pub struct Speaker(Arc<Shared>);
impl Speaker {
    /// There is a thread only while something should be heard.
    pub fn follow(&self, want: Option<Want>) {
        let mut s = self.0.get();
        if s.want == want {
            return;
        }
        s.want = want;
        self.0 .1.notify_all();
        if s.want.is_some() && !s.running {
            s.running = true;
            let mine = self.0.clone();
            util::thread("video sound", move || run(&mine));
        }
    }
    /// The pictures are here now.
    pub fn at(&self, position: f64, when: Instant) {
        self.0.get().at = Some((position, when));
    }
    pub fn told(&self) -> String {
        let s = self.0.get();
        if s.running {
            s.now.clone()
        } else {
            "off".into()
        }
    }
}

fn run(s: &Shared) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    loop {
        let want = {
            let mut l = s.get();
            match &l.want {
                Some(w) => w.clone(),
                None => {
                    l.running = false;
                    l.now.clear();
                    return;
                }
            }
        };
        if let Err(e) = play(s, &want) {
            s.get().now = format!("error {:08x}", e.code().0);
            // No sound in the file, or no output: look again now and then, or when something else is wanted.
            let since = Instant::now();
            while since.elapsed() < Duration::from_secs(5) && s.get().want.as_ref() == Some(&want) {
                s.wait(1000);
            }
        }
    }
}

/// The sound of a file as pairs of samples, one after the other and from the beginning again.
pub struct Reader {
    reader: IMFSourceReader,
    channels: usize,
    float: bool,
    pub rate: u32,
    /// Seconds; 0 when it is not known.
    pub length: f64,
    /// Read already but not taken yet.
    kept: Vec<f32>,
    /// Where the next sample that is taken lies.
    pub at: f64,
    /// What comes before is left out, after a jump.
    from: f64,
}
impl Reader {
    pub fn open(path: &str) -> Result<Reader> {
        let m = mf()?;
        unsafe {
            let mut reader = None;
            (m.open)(PCWSTR(HSTRING::from(path).as_ptr()), std::ptr::null_mut(), &mut reader).ok()?;
            let reader = reader.ok_or(Error::from(E_FAIL))?;
            reader.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false)?;
            reader.SetStreamSelection(AUDIO, true)?;
            let set = |sub: &GUID| -> Result<()> {
                let mut t = None;
                (m.kind)(&mut t).ok()?;
                let t = t.ok_or(Error::from(E_FAIL))?;
                t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
                t.SetGUID(&MF_MT_SUBTYPE, sub)?;
                if *sub == MFAudioFormat_PCM {
                    t.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
                }
                reader.SetCurrentMediaType(AUDIO, None, &t)
            };
            let float = set(&MFAudioFormat_Float).is_ok();
            if !float {
                set(&MFAudioFormat_PCM)?;
            }
            let t = reader.GetCurrentMediaType(AUDIO)?;
            let (channels, rate) = (t.GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS)?, t.GetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND)?);
            if channels == 0 || channels > 16 || !(4000..=384_000).contains(&rate) {
                return Err(E_FAIL.into());
            }
            let length = reader.GetPresentationAttribute(MF_SOURCE_READER_MEDIASOURCE.0 as u32, &MF_PD_DURATION).ok().and_then(|v| u64::try_from(&v).ok()).unwrap_or(0) as f64 / 1e7;
            Ok(Reader { reader, channels: channels as usize, float, rate, length, kept: vec![], at: 0.0, from: 0.0 })
        }
    }
    pub fn seek(&mut self, to: f64) -> Result<()> {
        self.kept.clear();
        (self.at, self.from) = (to, to);
        unsafe { self.reader.SetCurrentPosition(&GUID::zeroed(), &PROPVARIANT::from((to * 1e7) as i64)) }
    }
    /// Fill `out`, which holds pairs.
    pub fn take(&mut self, out: &mut [f32]) -> Result<()> {
        let mut done = 0;
        let mut empty = 0;
        while done < out.len() {
            if self.kept.is_empty() {
                if !self.more()? {
                    // From the beginning. A file without any sound in it must not keep us here.
                    empty += 1;
                    if empty > 2 {
                        return Err(E_FAIL.into());
                    }
                    self.seek(0.0)?;
                }
                continue;
            }
            let n = self.kept.len().min(out.len() - done);
            out[done..done + n].copy_from_slice(&self.kept[..n]);
            self.kept.drain(..n);
            done += n;
            self.at += n as f64 / 2.0 / self.rate as f64;
        }
        Ok(())
    }
    /// Read the next piece. `false` at the end.
    fn more(&mut self) -> Result<bool> {
        loop {
            let (mut flags, mut time, mut sample) = (0u32, 0i64, None);
            unsafe { self.reader.ReadSample(AUDIO, 0, None, Some(&mut flags), Some(&mut time), Some(&mut sample))? };
            if flags & (MF_SOURCE_READERF_ERROR.0 | MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED.0) as u32 != 0 {
                return Err(E_FAIL.into());
            }
            if let Some(s) = sample {
                self.unpack(&s)?;
                let start = time as f64 / 1e7;
                // Jumps end a little before the place that was meant.
                let early = (((self.from - start) * self.rate as f64).max(0.0) as usize * 2).min(self.kept.len());
                self.kept.drain(..early);
                if !self.kept.is_empty() {
                    if self.from > 0.0 || self.at == 0.0 {
                        self.at = start + early as f64 / 2.0 / self.rate as f64;
                    }
                    self.from = 0.0;
                    return Ok(true);
                }
            }
            if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                return Ok(false);
            }
        }
    }
    fn unpack(&mut self, s: &IMFSample) -> Result<()> {
        unsafe {
            let b = s.ConvertToContiguousBuffer()?;
            let (mut p, mut n) = (std::ptr::null_mut(), 0);
            b.Lock(&mut p, None, Some(&mut n))?;
            let raw = std::slice::from_raw_parts(p, n as usize);
            let (c, bytes) = (self.channels, if self.float { 4 } else { 2 });
            for f in raw.chunks_exact(c * bytes) {
                let v = |i: usize| {
                    let i = i.min(c - 1) * bytes;
                    if self.float {
                        f32::from_le_bytes([f[i], f[i + 1], f[i + 2], f[i + 3]])
                    } else {
                        i16::from_le_bytes([f[i], f[i + 1]]) as f32 / 32768.0
                    }
                };
                // Of more than two the voices are in the third.
                let middle = if c > 2 { v(2) * 0.7 } else { 0.0 };
                self.kept.extend([v(0) + middle, v(1) + middle]);
            }
            b.Unlock()
        }
    }
}

fn enumerator() -> Result<IMMDeviceEnumerator> {
    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
}
/// Another program can be heard at this moment. The sounds of Windows itself do not count.
fn others(d: &IMMDevice) -> Result<bool> {
    unsafe {
        let me = GetCurrentProcessId();
        let l = d.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None)?.GetSessionEnumerator()?;
        for i in 0..l.GetCount()? {
            let c: IAudioSessionControl2 = l.GetSession(i)?.cast()?;
            if c.GetState()? != AudioSessionStateActive || c.IsSystemSoundsSession() == S_OK || c.GetProcessId().is_ok_and(|p| p == me) {
                continue;
            }
            if c.cast::<IAudioMeterInformation>().and_then(|m| m.GetPeakValue()).unwrap_or(0.0) > HEARD {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

/// The shortest way from one place in something that goes round and round to another.
pub fn apart(a: f64, b: f64, length: f64) -> f64 {
    let d = a - b;
    if length > 0.0 {
        d - (d / length).round() * length
    } else {
        d
    }
}

struct Out {
    client: IAudioClient,
    render: IAudioRenderClient,
    volume: IAudioStreamVolume,
    size: u32,
    rate: u32,
    gain: f32,
    on: bool,
}
impl Out {
    fn open(d: &IMMDevice, rate: u32) -> Result<Out> {
        unsafe {
            let client: IAudioClient = d.Activate(CLSCTX_ALL, None)?;
            // Windows brings it to what the output wants.
            let f = WAVEFORMATEX { wFormatTag: 3, nChannels: 2, nSamplesPerSec: rate, nAvgBytesPerSec: rate * 8, nBlockAlign: 8, wBitsPerSample: 32, cbSize: 0 };
            client.Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, 4_000_000, 0, &f, None)?;
            let (render, volume, size) = (client.GetService()?, client.GetService::<IAudioStreamVolume>()?, client.GetBufferSize()?);
            let o = Out { client, render, volume, size, rate, gain: 0.0, on: false };
            o.loud(0.0)?;
            Ok(o)
        }
    }
    fn loud(&self, v: f32) -> Result<()> {
        unsafe {
            let n = self.volume.GetChannelCount()?;
            self.volume.SetAllVolumes(&vec![v; n as usize])
        }
    }
    /// One step of the way to a volume. `true` when it is there.
    fn towards(&mut self, v: f32, seconds: f32) -> Result<bool> {
        let step = seconds / FADE;
        self.gain = if v > self.gain { (self.gain + step).min(v) } else { (self.gain - step).max(v) };
        // Ears work that way.
        self.loud(self.gain * self.gain)?;
        Ok(self.gain == v)
    }
    fn fill(&self, r: &mut Reader) -> Result<()> {
        unsafe {
            let free = self.size - self.client.GetCurrentPadding()?;
            if free > self.size / 4 {
                let p = self.render.GetBuffer(free)?;
                let got = r.take(std::slice::from_raw_parts_mut(p as *mut f32, free as usize * 2));
                self.render.ReleaseBuffer(free, if got.is_err() { AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 } else { 0 })?;
                got?;
            }
            Ok(())
        }
    }
    fn stop(&mut self) -> Result<()> {
        self.on = false;
        unsafe {
            self.client.Stop()?;
            self.client.Reset()
        }
    }
}

/// Until something else is wanted.
fn play(s: &Shared, want: &Want) -> Result<()> {
    let mut r = Reader::open(&want.path)?;
    unsafe {
        let e = enumerator()?;
        let d = e.GetDefaultAudioEndpoint(eRender, eMultimedia)?;
        let here = util::take(d.GetId()?);
        // Faster pictures have a higher sound, as with a tape.
        let rate = ((r.rate as f32 * want.speed) as u32).clamp(4000, 384_000);
        let mut out = Out::open(&d, rate)?;
        let (mut asked, mut heard, mut synced) = (None::<Instant>, None::<Instant>, Instant::now());
        loop {
            let (now, at) = {
                let l = s.get();
                (l.want.clone(), l.at)
            };
            let same = now.as_ref().filter(|n| n.path == want.path && n.speed == want.speed);
            let Some(w) = same else {
                while out.on && !out.towards(0.0, 0.015)? {
                    std::thread::sleep(Duration::from_millis(15));
                }
                return Ok(());
            };
            if asked.is_none_or(|t| t.elapsed() > Duration::from_millis(900)) {
                asked = Some(Instant::now());
                if w.polite && others(&d).unwrap_or(false) {
                    heard = asked;
                }
                // Headphones were put in, for example.
                if util::take(e.GetDefaultAudioEndpoint(eRender, eMultimedia)?.GetId()?) != here {
                    return Ok(());
                }
            }
            let quiet = w.polite && heard.is_some_and(|t| t.elapsed() < PATIENCE);
            // The pictures stand still when they say nothing for a while.
            let place = at.filter(|a| a.1.elapsed() < Duration::from_millis(1500)).map(|(p, t)| {
                let gone = Instant::now().saturating_duration_since(t).as_secs_f64() - t.saturating_duration_since(Instant::now()).as_secs_f64();
                p + gone * w.speed as f64
            });
            let target = if quiet || place.is_none() { 0.0 } else { w.volume };
            s.get().now = format!("{} at {:.1} gain {:.2}", if quiet { "quiet" } else { "on" }, r.at, out.gain);
            match place {
                Some(p) if target > 0.0 && !out.on => {
                    r.seek(if r.length > 0.0 { p.rem_euclid(r.length) } else { p.max(0.0) })?;
                    out.fill(&mut r)?;
                    out.client.Start()?;
                    (out.on, synced) = (true, Instant::now());
                }
                Some(p) if out.on && synced.elapsed() > Duration::from_secs(3) => {
                    let late = out.client.GetCurrentPadding()? as f64 / out.rate as f64 * w.speed as f64;
                    if apart(r.at - late, p, r.length).abs() > DRIFT {
                        out.stop()?;
                        continue;
                    }
                    synced = Instant::now();
                }
                _ => {}
            }
            if !out.on {
                s.wait(400);
                continue;
            }
            out.fill(&mut r)?;
            if out.towards(target, 0.015)? {
                if target == 0.0 {
                    out.stop()?;
                }
                s.wait(130);
            } else {
                std::thread::sleep(Duration::from_millis(15));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::apart;
    #[test]
    fn the_end_is_next_to_the_beginning() {
        assert!((apart(0.1, 9.9, 10.0) - 0.2).abs() < 1e-9);
        assert!((apart(9.9, 0.1, 10.0) + 0.2).abs() < 1e-9);
        assert!((apart(5.0, 4.0, 10.0) - 1.0).abs() < 1e-9);
        assert_eq!(apart(7.0, 2.0, 0.0), 5.0);
    }
}
