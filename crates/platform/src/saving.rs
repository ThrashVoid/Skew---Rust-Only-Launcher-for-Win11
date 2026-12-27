//! Lets Windows save energy for a while, and puts back what was there, also after a crash.
//!
//! What was there is written down before anything changes, the way `taskbar` does it, so that whoever
//! comes after us can put it back: the guard, `--restore`, or the next start.
use crate::util::data_dir;
use skew_core::laptop::{step, Before, Saving, Step};
use std::path::PathBuf;
use std::sync::Mutex;
use windows::core::*;

/// The mode Windows calls "best power efficiency".
pub(crate) const EFFICIENCY: GUID = GUID::from_u128(0x961cc777_2547_4f9d_8174_7d86181b8a7a);

fn note() -> PathBuf {
    data_dir().join("power.txt")
}

type Get = unsafe extern "system" fn(*mut GUID) -> u32;
type Set = unsafe extern "system" fn(*const GUID) -> u32;

/// One of the two modes Windows keeps: with the plug in, and on battery.
struct Source {
    get: Get,
    set: Set,
}
impl Source {
    /// `None` on a Windows that does not have these.
    fn new(plugged: bool) -> Option<Source> {
        let (get, set) = if plugged {
            (s!("PowerGetUserConfiguredACPowerMode"), s!("PowerSetUserConfiguredACPowerMode"))
        } else {
            (s!("PowerGetUserConfiguredDCPowerMode"), s!("PowerSetUserConfiguredDCPowerMode"))
        };
        let find = crate::power::powrprof;
        unsafe { Some(Source { get: std::mem::transmute::<unsafe extern "system" fn() -> isize, Get>(find(get)?), set: std::mem::transmute::<unsafe extern "system" fn() -> isize, Set>(find(set)?) }) }
    }
    fn get(&self) -> Option<u128> {
        let mut g = GUID::zeroed();
        (unsafe { (self.get)(&mut g) } == 0).then(|| g.to_u128())
    }
    fn set(&self, id: u128) -> bool {
        unsafe { (self.set)(&GUID::from_u128(id)) == 0 }
    }
}

/// True once the program is on its way out. Nothing may be changed again after it was put back.
static OVER: Mutex<bool> = Mutex::new(false);

/// Save energy there, and nowhere else. May take a moment, so not on the thread of the interface.
pub fn save(want: Saving) {
    let over = OVER.lock().unwrap_or_else(|e| e.into_inner());
    if !*over {
        apply(want);
    }
}
/// Put everything back. Safe to call at any time, from any process.
pub fn restore() {
    let _one = OVER.lock().unwrap_or_else(|e| e.into_inner());
    apply(Saving::default());
}
/// The same, and for good.
pub fn finish() {
    *OVER.lock().unwrap_or_else(|e| e.into_inner()) = true;
    restore();
}

fn write(b: &Before) -> bool {
    if b.is_empty() {
        return match std::fs::remove_file(note()) {
            Err(e) => e.kind() == std::io::ErrorKind::NotFound,
            Ok(()) => true,
        };
    }
    skew_core::store::write_atomic(&note(), b.text().as_bytes()).is_ok()
}

fn apply(want: Saving) {
    let mut kept = std::fs::read_to_string(note()).map_or(Before::default(), |t| Before::parse(&t));
    if want == Saving::default() && kept.is_empty() {
        return;
    }
    for plugged in [true, false] {
        let Some(source) = Source::new(plugged) else { return };
        let (want, was) = if plugged { (want.plugged, kept.plugged) } else { (want.battery, kept.battery) };
        let Some(now) = source.get() else { continue };
        let mut keep = |v| {
            *(if plugged { &mut kept.plugged } else { &mut kept.battery }) = v;
            write(&kept)
        };
        match step(want, now, was, EFFICIENCY.to_u128()) {
            Step::Nothing => {}
            // Without the note nobody could put it back, so then it stays as it is.
            Step::Save(was) => {
                if keep(Some(was)) && !source.set(EFFICIENCY.to_u128()) {
                    keep(None);
                }
            }
            // The other way round: only what is back may be forgotten.
            Step::Back(was) => {
                if source.set(was) {
                    keep(None);
                }
            }
            Step::Forget => {
                keep(None);
            }
        }
    }
}
