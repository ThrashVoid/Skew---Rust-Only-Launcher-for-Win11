//! What some widgets ask Windows or the network for: clocks of other cities, words of a song, a folder, this PC.
use skew_core::lyrics::{self, Line};
use skew_core::zones::named;
use skew_core::zones::zone;
use skew_platform::image::Pixels;
use skew_platform::{apps, util, web};
use std::ffi::c_void;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use windows::core::{s, w, HSTRING};
use windows::Win32::Foundation::{FILETIME, LPARAM, SYSTEMTIME, WPARAM};
use windows::Win32::Graphics::Gdi::{EnumDisplaySettingsW, DEVMODEW, ENUM_CURRENT_SETTINGS};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
use windows::Win32::System::SystemInformation::{GetTickCount64, GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToFileTime, SystemTimeToTzSpecificLocalTime, TIME_ZONE_INFORMATION};
use windows::Win32::UI::WindowsAndMessaging::{SendMessageTimeoutW, HWND_BROADCAST, SMTO_ABORTIFHUNG, WM_SETTINGCHANGE};

/// How many seconds the clocks of a city are ahead of ours at this moment.
pub fn ahead(city: &str) -> Option<i64> {
    let path = format!(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Time Zones\{}", zone(city)?);
    let raw = util::reg_bytes(HKEY_LOCAL_MACHINE, &path, "TZI")?;
    // Three numbers, then the days on which winter and summer begin.
    let n = |i: usize| Some(i32::from_le_bytes(raw.get(i..i + 4)?.try_into().ok()?));
    let day = |i: usize| {
        let w = |k: usize| Some(u16::from_le_bytes(raw.get(i + k * 2..i + k * 2 + 2)?.try_into().ok()?));
        Some(SYSTEMTIME { wYear: w(0)?, wMonth: w(1)?, wDayOfWeek: w(2)?, wDay: w(3)?, wHour: w(4)?, wMinute: w(5)?, wSecond: w(6)?, wMilliseconds: w(7)? })
    };
    let z = TIME_ZONE_INFORMATION { Bias: n(0)?, StandardBias: n(4)?, DaylightBias: n(8)?, StandardDate: day(12)?, DaylightDate: day(28)?, ..Default::default() };
    const EPOCH: i64 = 11_644_473_600;
    let now = util::now();
    let t = ((now + EPOCH) * 10_000_000) as u64;
    let (mut utc, mut there, mut out) = (SYSTEMTIME::default(), SYSTEMTIME::default(), FILETIME::default());
    unsafe {
        FileTimeToSystemTime(&FILETIME { dwLowDateTime: t as u32, dwHighDateTime: (t >> 32) as u32 }, &mut utc).ok()?;
        SystemTimeToTzSpecificLocalTime(Some(&z), &utc, &mut there).ok()?;
        SystemTimeToFileTime(&there, &mut out).ok()?;
    }
    let there = ((out.dwHighDateTime as u64) << 32 | out.dwLowDateTime as u64) as i64 / 10_000_000 - EPOCH;
    Some(there - util::to_local(now))
}

/// The words of a song: from SkewPlay, which keeps them on this computer, or, if `online`, from LRCLIB.
pub fn words(title: &str, artist: &str, length: f64, online: bool) -> Vec<Line> {
    let found = skewplay(title).unwrap_or_default();
    if !found.is_empty() || !online {
        return found;
    }
    let Some(ask) = lyrics::Song::new(title, artist, length) else { return vec![] };
    for url in ask.addresses() {
        match web::get(&url).map(|json| ask.read(&json)) {
            Ok(v) if !v.is_empty() => return v,
            Err(e) if !web::missing(&e) => break,
            _ => {}
        }
    }
    vec![]
}
fn skewplay(title: &str) -> Option<Vec<Line>> {
    let read = |p: PathBuf| std::fs::metadata(&p).ok().filter(|m| m.is_file() && m.len() < 4 << 20).and_then(|_| std::fs::read_to_string(p).ok());
    // Its folder still has the name it had before.
    let now = read(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join(r"NIGTUBE-Rust\now.json"))?;
    let (file, shift) = lyrics::playing(&now, title)?;
    Some(lyrics::theirs(&read(file.into())?, shift))
}

/// Numbers as words in the language of a tag such as `en-US`. Windows knows how since version 1903; it is asked for
/// that only here, so that nobody else has to load it.
pub fn spell(numbers: &[i32], tag: &str) -> Option<Vec<String>> {
    type Open = unsafe extern "C" fn(i32, *const u16, i32, *const u8, *mut c_void, *mut i32) -> *mut c_void;
    type Format = unsafe extern "C" fn(*const c_void, i32, *mut u16, i32, *mut c_void, *mut i32) -> i32;
    type Close = unsafe extern "C" fn(*mut c_void);
    const SPELLOUT: i32 = 5;
    unsafe {
        let icu = LoadLibraryExW(w!("icu.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
        let open: Open = std::mem::transmute(GetProcAddress(icu, s!("unum_open"))?);
        let format: Format = std::mem::transmute(GetProcAddress(icu, s!("unum_format"))?);
        let close: Close = std::mem::transmute(GetProcAddress(icu, s!("unum_close"))?);
        let tag = std::ffi::CString::new(tag).ok()?;
        // Below zero these are only remarks.
        let mut trouble = 0;
        let f = open(SPELLOUT, std::ptr::null(), 0, tag.as_ptr() as _, std::ptr::null_mut(), &mut trouble);
        if f.is_null() || trouble > 0 {
            return None;
        }
        let word = |n: &i32| {
            let (mut b, mut trouble) = ([0u16; 128], 0);
            let len = format(f, *n, b.as_mut_ptr(), b.len() as i32, std::ptr::null_mut(), &mut trouble);
            // Some languages mark where a word may be broken.
            (trouble <= 0 && len > 0).then(|| String::from_utf16_lossy(&b[..(len as usize).min(b.len())]).replace('\u{ad}', ""))
        };
        let all = numbers.iter().map(word).collect();
        close(f);
        all
    }
}

/// Light or dark, for Windows and all programs that follow it.
pub fn darken(on: bool) {
    const P: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";
    for name in ["AppsUseLightTheme", "SystemUsesLightTheme"] {
        let _ = util::reg_set_u32(HKEY_CURRENT_USER, P, name, !on as u32);
    }
    unsafe {
        let what = w!("ImmersiveColorSet");
        let _ = SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, WPARAM(0), LPARAM(what.as_ptr() as isize), SMTO_ABORTIFHUNG, 500, None);
    }
}

/// So many files of a folder are shown.
pub const FILES: usize = 8;
/// The newest things in a folder, without what Windows hides.
pub fn newest(folder: &str) -> Vec<String> {
    const HIDDEN: u32 = 0x2 | 0x4;
    let Ok(all) = std::fs::read_dir(folder) else { return vec![] };
    let mut all: Vec<_> = all.flatten().filter_map(|e| Some((e.metadata().ok()?, e.path()))).filter(|(m, _)| m.file_attributes() & HIDDEN == 0).map(|(m, p)| (m.last_write_time(), p)).collect();
    all.sort_by(|a, b| b.cmp(a));
    all.into_iter().take(FILES).map(|(_, p)| p.to_string_lossy().into_owned()).collect()
}
pub fn icon(path: &str) -> Option<Pixels> {
    apps::icon(path, 96)
}
/// `Holiday.jpg` for a path.
pub fn name(path: &str) -> String {
    Path::new(path).file_name().map_or(path.to_string(), |n| n.to_string_lossy().into_owned())
}

/// The name Windows has for an app, the one people know, and its icon.
pub type Found = (String, String, Option<Pixels>);
/// The apps that widgets ask for by name, or the pins of the dock where they name none. Those of the taskbar if Skew has
/// no pins of its own.
pub fn apps(texts: &[String], pins: Option<Vec<String>>) -> Vec<(String, Vec<Found>)> {
    let all = apps::installed();
    let names: Vec<_> = all.iter().map(|a| (a.name.as_str(), a.extra)).collect();
    let find = |text: &String| {
        let ids: Vec<(String, String)> = if text.trim().is_empty() {
            let pins = pins.clone().unwrap_or_else(|| apps::taskbar_pins().into_iter().map(|p| p.id).collect());
            let known = |id: &String| all.iter().find(|a| a.id.eq_ignore_ascii_case(id)).map_or_else(|| util::file_stem(id), |a| a.name.clone());
            pins.into_iter().map(|id| (id.clone(), known(&id))).collect()
        } else {
            named(text, &names).into_iter().map(|i| (all[i].id.clone(), all[i].name.clone())).collect()
        };
        let v = ids.into_iter().take(crate::faces::APPS).map(|(id, name)| (id.clone(), name, apps::icon(&id, 96))).collect();
        (text.clone(), v)
    };
    texts.iter().map(find).collect()
}

/// What this computer is made of. Read once, as it stays the same.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Machine {
    pub name: String,
    pub windows: String,
    pub processor: String,
    pub graphics: String,
    /// In bytes.
    pub memory: u64,
}
pub fn machine() -> Machine {
    let text = |path: &str, name: &str| util::reg_text(HKEY_LOCAL_MACHINE, path, name).unwrap_or_default().split_whitespace().collect::<Vec<_>>().join(" ");
    let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    let _ = unsafe { GlobalMemoryStatusEx(&mut m) };
    // The first one that is a real card, which the plain driver of Windows is not.
    const CARDS: &str = r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}";
    let cards: Vec<_> = (0..8).map(|i| text(&format!(r"{CARDS}\{i:04}"), "DriverDesc")).filter(|c| !c.is_empty()).collect();
    let graphics = cards.iter().find(|c| !c.starts_with("Microsoft")).or(cards.first()).cloned().unwrap_or_default();
    let version = text(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion", "DisplayVersion");
    Machine {
        name: std::env::var("COMPUTERNAME").unwrap_or_default(),
        windows: format!("Windows {} {version}", if util::win11() { 11 } else { 10 }),
        processor: text(r"HARDWARE\DESCRIPTION\System\CentralProcessor\0", "ProcessorNameString"),
        graphics,
        memory: m.ullTotalPhys,
    }
}
/// The size, speed and scale of every screen.
pub fn screens(all: &[util::Monitor]) -> Vec<crate::faces::Display> {
    all.iter()
        .map(|m| {
            let mut d = DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, ..Default::default() };
            let known = unsafe { EnumDisplaySettingsW(&HSTRING::from(m.name.as_str()), ENUM_CURRENT_SETTINGS, &mut d) }.as_bool();
            crate::faces::Display { size: (m.w, m.h), hertz: if known { d.dmDisplayFrequency } else { 0 }, scale: m.scale }
        })
        .collect()
}
/// Seconds since Windows has started.
pub fn uptime() -> i64 {
    (unsafe { GetTickCount64() } / 1000) as i64
}
