//! What skins can find out about this computer.
use crate::cores::Cores;
use skew_platform::stats::{self, Sampler, Stats};
use skew_platform::util;
use skew_skins::live::{Clock, Host, Options, Reading};
use std::cell::RefCell;
use std::time::{Duration, Instant};
use windows::Win32::Globalization::*;
use windows::Win32::System::SystemInformation::*;
use windows::Win32::System::Time::*;

/// Several skins, and several measures of one, share what was found out just now.
const FRESH: Duration = Duration::from_millis(400);
/// Free space changes slowly, and asking can wake a disk.
const DISKS: Duration = Duration::from_secs(10);

#[derive(Default)]
struct Found {
    sampler: Sampler,
    stats: Option<(Instant, Stats)>,
    cores: Cores,
    each: Option<(Instant, Vec<f32>)>,
    disks: Option<(Instant, Vec<stats::Disk>)>,
    /// The fastest so far, as nobody says how fast the line is.
    most: (f64, f64),
}
#[derive(Default)]
pub struct Pc {
    found: RefCell<Found>,
    /// Where the skin that is asked lies, in its own points: the skin and its screen.
    pub at: std::cell::Cell<[f32; 8]>,
}
fn old<T>(v: &Option<(Instant, T)>, than: Duration) -> bool {
    v.as_ref().is_none_or(|v| v.0.elapsed() >= than)
}
impl Pc {
    fn stats(&self) -> Stats {
        let mut f = self.found.borrow_mut();
        if old(&f.stats, FRESH) {
            let s = f.sampler.sample(false, false, true);
            f.most = (f.most.0.max(s.down), f.most.1.max(s.up));
            f.stats = Some((Instant::now(), s));
        }
        f.stats.as_ref().map(|s| s.1.clone()).unwrap_or_default()
    }
    fn core(&self, n: usize) -> f32 {
        let mut f = self.found.borrow_mut();
        if old(&f.each, FRESH) {
            let v = f.cores.sample();
            f.each = Some((Instant::now(), v));
        }
        f.each.as_ref().and_then(|v| v.1.get(n - 1)).copied().unwrap_or(0.0)
    }
    fn disk(&self, o: &Options) -> Option<Reading> {
        let mut f = self.found.borrow_mut();
        if old(&f.disks, DISKS) {
            f.disks = Some((Instant::now(), stats::disks()));
        }
        let letter = o.text("Drive").and_then(|d| d.trim().chars().next()).unwrap_or('C').to_ascii_uppercase();
        let d = f.disks.as_ref()?.1.iter().find(|d| d.letter.to_ascii_uppercase() == letter)?;
        Some(Reading { number: if o.on("Total") { d.total } else { d.free } as f64, text: o.on("Label").then(|| d.label.clone()), range: Some((0.0, d.total as f64)) })
    }
}
fn memory() -> MEMORYSTATUSEX {
    let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    unsafe {
        let _ = GlobalMemoryStatusEx(&mut m);
    }
    m
}
impl Host for Pc {
    fn clock(&self) -> Clock {
        unsafe {
            let t = GetSystemTimePreciseAsFileTime();
            let mut z = TIME_ZONE_INFORMATION::default();
            let kind = GetTimeZoneInformation(&mut z);
            // 2 is summer.
            let summer = kind == 2;
            let (more, name) = if summer { (z.DaylightBias, &z.DaylightName) } else { (z.StandardBias, &z.StandardName) };
            let n = name.iter().position(|c| *c == 0).unwrap_or(name.len());
            Clock { ticks: ((t.dwHighDateTime as i64) << 32) | t.dwLowDateTime as i64, offset: -(z.Bias + more) as i64, summer, zone: String::from_utf16_lossy(&name[..n]) }
        }
    }
    fn uptime(&self) -> f64 {
        unsafe { GetTickCount64() as f64 / 1000.0 }
    }
    fn measure(&self, _: &str, kind: &str, o: &Options) -> Option<Reading> {
        let of = |used: f64, total: f64| Some(Reading { number: if o.on("Total") { total } else { used }, text: None, range: Some((0.0, total)) });
        match kind {
            "cpu" => {
                let n = o.number("Processor").unwrap_or(0.0).max(0.0) as usize;
                let v = if n == 0 { self.stats().cpu } else { self.core(n) };
                Some(Reading { number: v as f64 * 100.0, text: None, range: Some((0.0, 100.0)) })
            }
            "memory" | "physicalmemory" | "swapmemory" => {
                let m = memory();
                let (real, page) = ((m.ullTotalPhys, m.ullAvailPhys), (m.ullTotalPageFile, m.ullAvailPageFile));
                let sum = |a: (u64, u64)| of(a.0.saturating_sub(a.1) as f64, a.0 as f64);
                match kind {
                    "physicalmemory" => sum(real),
                    "swapmemory" => sum(page),
                    _ => sum((real.0 + page.0, real.1 + page.1)),
                }
            }
            "netin" | "netout" | "nettotal" => {
                let s = self.stats();
                let most = self.found.borrow().most;
                let (v, most) = match kind {
                    "netin" => (s.down, most.0),
                    "netout" => (s.up, most.1),
                    _ => (s.down + s.up, most.0 + most.1),
                };
                let k = if o.on("UseBits") { 8.0 } else { 1.0 };
                // What is written there is meant in bits.
                Some(Reading { number: v * k, text: None, range: Some((0.0, o.number("MaxValue").map_or(most * k, |m| m * k / 8.0).max(1.0))) })
            }
            "freediskspace" => self.disk(o),
            _ => None,
        }
    }
    fn summer(&self, year: i64, begins: bool) -> Option<i64> {
        unsafe {
            let mut z = TIME_ZONE_INFORMATION::default();
            GetTimeZoneInformationForYear(year as u16, None, &mut z).ok()?;
            let t = if begins { z.DaylightDate } else { z.StandardDate };
            if t.wMonth == 0 {
                return None;
            }
            let day = if t.wYear != 0 {
                t.wDay as i64
            } else {
                // Such as the last Sunday: which one of its weekday in that month.
                let first = skew_skins::time::Date { year, month: t.wMonth as i64, day: 1, ..Default::default() };
                let long = skew_core::date::Date::new(year as i32, t.wMonth as u8, 1).month_len() as i64;
                let from = 1 + (t.wDayOfWeek as i64 - first.weekday()).rem_euclid(7);
                let mut day = from + 7 * (t.wDay as i64 - 1);
                while day > long {
                    day -= 7;
                }
                day
            };
            Some(skew_skins::time::Date { year, month: t.wMonth as i64, day, hour: t.wHour as i64, minute: t.wMinute as i64, second: 0 }.ticks())
        }
    }
    fn words(&self, locale: &str) -> Option<skew_skins::time::Words> {
        let all = |from: u32, n: u32| (from..from + n).map(|k| ask(locale, k)).collect::<Option<Vec<String>>>();
        // Windows begins its week on Monday.
        let days = |from: u32| {
            let mut v = all(from, 7)?;
            v.rotate_right(1);
            Some(v)
        };
        Some(skew_skins::time::Words {
            days: [days(LOCALE_SDAYNAME1)?, days(LOCALE_SABBREVDAYNAME1)?],
            months: [all(LOCALE_SMONTHNAME1, 12)?, all(LOCALE_SABBREVMONTHNAME1, 12)?],
            halves: [ask(locale, LOCALE_SAM)?, ask(locale, LOCALE_SPM)?],
        })
    }
    fn own(&self, locale: &str, what: skew_skins::time::Own, ticks: i64) -> Option<String> {
        use skew_skins::time::Own;
        let d = skew_skins::time::Date::of(ticks);
        let t = windows::Win32::Foundation::SYSTEMTIME {
            wYear: d.year as u16,
            wMonth: d.month as u16,
            wDayOfWeek: d.weekday() as u16,
            wDay: d.day as u16,
            wHour: d.hour as u16,
            wMinute: d.minute as u16,
            wSecond: d.second as u16,
            wMilliseconds: 0,
        };
        let name = tag(locale);
        let mut b = [0u16; 200];
        let n = unsafe {
            match what {
                Own::Time => GetTimeFormatEx(&name, Default::default(), Some(&t), None, Some(&mut b)),
                Own::Date => GetDateFormatEx(&name, DATE_SHORTDATE, Some(&t), None, Some(&mut b), None),
                Own::LongDate => GetDateFormatEx(&name, DATE_LONGDATE, Some(&t), None, Some(&mut b), None),
            }
        };
        (n > 1).then(|| String::from_utf16_lossy(&b[..n as usize - 1]))
    }
    fn place(&self, name: &str) -> Option<String> {
        let a = self.at.get();
        let i = ["skinx", "skiny", "skinw", "skinh", "displayx", "displayy", "displayw", "displayh"].iter().position(|n| name.eq_ignore_ascii_case(n))?;
        Some((a[i].round() as i64).to_string())
    }
    fn environment(&self, name: &str) -> Option<String> {
        std::env::var(name).ok()
    }
}
fn tag(locale: &str) -> windows::core::HSTRING {
    // Nothing at all is the language of whoever is signed in.
    if locale.trim().eq_ignore_ascii_case("local") {
        "".into()
    } else {
        locale.trim().into()
    }
}
fn ask(locale: &str, what: u32) -> Option<String> {
    let mut b = [0u16; 120];
    let name = tag(locale);
    let own = windows::core::PCWSTR::null();
    let n = unsafe { GetLocaleInfoEx(if name.is_empty() { own } else { windows::core::PCWSTR(name.as_ptr()) }, what, Some(&mut b)) };
    (n > 1).then(|| String::from_utf16_lossy(&b[..n as usize - 1]))
}
/// The folder where skins are kept.
pub fn folder() -> std::path::PathBuf {
    util::data_dir().join("skins")
}
