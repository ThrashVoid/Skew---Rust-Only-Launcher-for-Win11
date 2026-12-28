//! All processes at once, and ending one of them.
//!
//! Windows hands over the whole list in a single call. Asking process by process takes a hundred times as long on a computer that
//! is out of breath, and the most important ones do not answer at all.
use crate::image::{self, Pixels};
use crate::util::{process_path, text};
use skew_core::procs::{care, Care, Id, Meter, Proc, Raw};
use std::collections::HashMap;
use std::time::{Duration, Instant};
use windows::core::BOOL;
use windows::Win32::Foundation::*;
use windows::Win32::System::SystemInformation::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetShellWindow, PrivateExtractIconsW, HICON};

#[link(name = "ntdll", kind = "raw-dylib")]
extern "system" {
    fn NtQuerySystemInformation(class: u32, out: *mut u8, len: u32, needed: *mut u32) -> i32;
}
const PROCESSES: u32 = 5;
const TOO_SMALL: i32 = 0xC000_0004_u32 as i32;

/// `SYSTEM_PROCESS_INFORMATION`. Microsoft documents only parts of it, but it has not changed since Windows Vista.
#[repr(C)]
#[derive(Clone, Copy)]
struct Entry {
    next: u32,
    threads: u32,
    private: i64,
    faults: u32,
    most_threads: u32,
    cycles: u64,
    born: i64,
    user: i64,
    kernel: i64,
    name_bytes: u16,
    name_room: u16,
    name: *const u16,
    priority: i32,
    pid: usize,
    parent: usize,
    handles: u32,
    session: u32,
    /// Key, virtual sizes, page faults, working sets, pools, page file, private pages.
    sizes: [usize; 13],
    operations: [i64; 3],
    read: i64,
    written: i64,
    other: i64,
}
#[cfg(target_pointer_width = "64")]
const _: () = assert!(size_of::<Entry>() == 256 && std::mem::offset_of!(Entry, pid) == 80 && std::mem::offset_of!(Entry, read) == 232);

/// Everything that runs. `buf` is kept between calls, so that nothing has to be found for it when memory is short.
fn list(buf: &mut Vec<u64>) -> Option<Vec<Raw>> {
    if buf.is_empty() {
        buf.resize(64 * 1024, 0);
    }
    let mut left = 8;
    let len = loop {
        let mut need = 0;
        let r = unsafe { NtQuerySystemInformation(PROCESSES, buf.as_mut_ptr() as _, (buf.len() * 8) as u32, &mut need) };
        if r == TOO_SMALL && left > 0 {
            left -= 1;
            // More may start before the next try.
            buf.resize((need as usize / 8).max(buf.len()) + 8 * 1024, 0);
            continue;
        }
        if r < 0 {
            return None;
        }
        break (need as usize).min(buf.len() * 8);
    };
    let (base, mut at, mut out) = (buf.as_ptr() as *const u8, 0, Vec::with_capacity(400));
    while at + size_of::<Entry>() <= len {
        // Inside the buffer, as just checked; names point into the same buffer.
        let e = unsafe { (base.add(at) as *const Entry).read_unaligned() };
        let n = e.name_bytes as usize / 2;
        let from = (e.name as usize).wrapping_sub(base as usize);
        let inside = n > 0 && from.checked_add(n * 2).is_some_and(|end| end <= len);
        let name = if inside { text(unsafe { std::slice::from_raw_parts(e.name, n) }) } else { String::new() };
        // Windows keeps quiet about this one too: what lies in it belongs to the other programs.
        if name != "Memory Compression" {
            out.push(Raw {
                id: Id { pid: e.pid as u32, born: e.born as u64 },
                parent: e.parent as u32,
                name,
                used: (e.user + e.kernel) as u64,
                memory: e.private.max(0) as u64,
                moved: (e.read as u64).wrapping_add(e.written as u64),
            });
        }
        if e.next == 0 {
            break;
        }
        at += e.next as usize;
    }
    Some(out)
}

/// Looks at all processes, again and again.
pub struct Looker {
    buf: Vec<u64>,
    meter: Meter,
    paths: HashMap<Id, String>,
    clock: Instant,
    cores: u32,
}
impl Default for Looker {
    fn default() -> Self {
        Looker { buf: vec![], meter: Meter::default(), paths: HashMap::new(), clock: Instant::now(), cores: cores() }
    }
}
impl Looker {
    pub fn look(&mut self) -> Vec<Proc> {
        let Some(raw) = list(&mut self.buf) else { return vec![] };
        let at = (self.clock.elapsed().as_nanos() / 100) as u64;
        let mut all = self.meter.turn(raw, at, self.cores);
        let mut known = std::mem::take(&mut self.paths);
        for p in &mut all {
            // A path does not change, and asking for one is the slow part.
            p.path = known.remove(&p.id).unwrap_or_else(|| if p.id.pid > 4 { process_path(p.id.pid).unwrap_or_default() } else { String::new() });
            self.paths.insert(p.id, p.path.clone());
        }
        all
    }
    /// Before a break, so that the next look does not take the whole of it for one second.
    pub fn rest(&mut self) {
        self.meter.rest();
    }
}
pub fn cores() -> u32 {
    unsafe { GetActiveProcessorCount(ALL_PROCESSOR_GROUPS) }.max(1)
}
/// Such as `C:\Windows`.
pub fn windows_folder() -> String {
    let mut b = [0u16; 260];
    unsafe { GetSystemWindowsDirectoryW(Some(&mut b)) };
    text(&b)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ended {
    Done,
    /// It had ended already.
    Gone,
    /// Windows needs it, so it was left alone.
    Vital,
    /// It belongs to somebody else, or runs as administrator.
    Denied,
    /// Windows took the request, but the process hangs in a driver.
    Stuck,
}
/// End exactly this process. Whoever asks, whatever Windows cannot do without is refused here. May take two seconds.
pub fn end(id: Id) -> Ended {
    unsafe {
        let p = match OpenProcess(PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE, false, id.pid) {
            Ok(p) => p,
            Err(e) if e.code() == ERROR_INVALID_PARAMETER.to_hresult() => return Ended::Gone,
            Err(_) => return Ended::Denied,
        };
        let r = end_open(p, id);
        let _ = CloseHandle(p);
        r
    }
}
unsafe fn end_open(p: HANDLE, id: Id) -> Ended {
    unsafe {
        let (mut born, mut a, mut b, mut c) = Default::default();
        if GetProcessTimes(p, &mut born, &mut a, &mut b, &mut c).is_err() {
            return Ended::Denied;
        }
        // From here on the number cannot be given to another process, because we hold this one.
        if (born.dwHighDateTime as u64) << 32 | born.dwLowDateTime as u64 != id.born {
            return Ended::Gone;
        }
        let path = process_path(id.pid).unwrap_or_default();
        let name = path.rsplit('\\').next().unwrap_or_default().to_string();
        let mut critical = BOOL(1);
        let unsure = IsProcessCritical(p, &mut critical).is_err();
        if unsure || critical.as_bool() || care(&Proc { id, name, path, ..Default::default() }, &windows_folder(), "") == Care::Never {
            return Ended::Vital;
        }
        if TerminateProcess(p, 1).is_err() {
            // One that is on its way out refuses too.
            return if WaitForSingleObject(p, 0) == WAIT_OBJECT_0 { Ended::Gone } else { Ended::Denied };
        }
        if WaitForSingleObject(p, 2000) == WAIT_OBJECT_0 {
            Ended::Done
        } else {
            Ended::Stuck
        }
    }
}

/// End the desktop and see to it that there is one again. Windows starts it by itself, but not always. Takes seconds.
pub fn restart_desktop(id: Id) -> Ended {
    let r = end(id);
    if r == Ended::Done {
        for _ in 0..25 {
            std::thread::sleep(Duration::from_millis(200));
            if unsafe { !GetShellWindow().is_invalid() } {
                return r;
            }
        }
        crate::util::run(&format!(r"{}\explorer.exe", windows_folder()), "", false);
    }
    r
}

/// The first icon in a program, straight from the file. Asking the shell for the same picture costs 40 MB that never come back,
/// and it gives every program without an icon the same blank one.
pub fn icon(path: &str, px: i32) -> Option<Pixels> {
    let mut name = [0u16; 260];
    let long: Vec<u16> = path.encode_utf16().collect();
    // The last place is for the zero at the end.
    name[..259].get_mut(..long.len())?.copy_from_slice(&long);
    unsafe {
        let mut h = [HICON::default()];
        PrivateExtractIconsW(&name, 0, px, px, Some(&mut h), None, 0);
        if h[0].is_invalid() {
            return None;
        }
        let p = image::from_hicon(h[0]);
        let _ = DestroyIcon(h[0]);
        p.map(image::trim).map(image::dressed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::windows::process::CommandExt;
    use std::process::{Child, Command};

    fn sleeper() -> Child {
        Command::new("ping").args(["-n", "60", "127.0.0.1"]).creation_flags(CREATE_NO_WINDOW.0).stdout(std::process::Stdio::null()).spawn().unwrap()
    }
    fn find(l: &mut Looker, pid: u32) -> Proc {
        l.look().into_iter().find(|p| p.id.pid == pid).unwrap()
    }
    #[test]
    fn sees_itself_and_the_heart_of_windows() {
        let mut l = Looker::default();
        let all = l.look();
        let me = all.iter().find(|p| p.id.pid == std::process::id()).unwrap();
        assert_eq!(me.path.to_lowercase(), std::env::current_exe().unwrap().to_string_lossy().to_lowercase());
        assert!(me.path.ends_with(&me.name), "{me:?}");
        assert!((1 << 18..1 << 30).contains(&me.memory), "{}", me.memory);
        for n in ["csrss.exe", "services.exe", "lsass.exe", "wininit.exe"] {
            let p = all.iter().find(|p| p.name.eq_ignore_ascii_case(n)).unwrap_or_else(|| panic!("no {n}"));
            assert_eq!(care(p, &windows_folder(), ""), Care::Never, "{p:?}");
            assert!(!matches!(end(p.id), Ended::Done | Ended::Gone), "{n}");
        }
    }
    #[test]
    fn a_busy_thread_is_one_core() {
        let mut l = Looker::default();
        l.look();
        let until = Instant::now() + Duration::from_millis(1000);
        while Instant::now() < until {
            std::hint::black_box(0);
        }
        let cpu = find(&mut l, std::process::id()).cpu * cores() as f32;
        // Other tests of this process run at the same time, and the machine may be busy.
        assert!(cpu > 0.4 && cpu <= cores() as f32, "{cpu}");
    }
    #[test]
    fn ends_the_one_that_was_meant() {
        let mut c = sleeper();
        let id = find(&mut Looker::default(), c.id()).id;
        assert_eq!(end(Id { born: id.born + 1, ..id }), Ended::Gone, "another one with the same number");
        assert!(c.try_wait().unwrap().is_none(), "it was left alone");
        assert_eq!(end(id), Ended::Done);
        assert!(c.wait().is_ok());
        assert_eq!(end(id), Ended::Gone);
    }
    #[test]
    fn icons_come_from_the_file() {
        let p = icon(&format!(r"{}\explorer.exe", windows_folder()), 40).unwrap();
        assert!(p.w > 20 && p.w <= 40 && p.h > 20 && p.h <= 40, "{}x{}", p.w, p.h);
        assert!(icon(&format!(r"{}\System32\lsass.exe", windows_folder()), 40).is_none(), "it has none");
        assert!(icon(r"C:\not\there.exe", 40).is_none());
        assert!(icon(&"x".repeat(400), 40).is_none());
    }
    #[test]
    fn one_look_is_quick() {
        let mut l = Looker::default();
        l.look();
        let t = Instant::now();
        (0..20).for_each(|_| drop(l.look()));
        assert!(t.elapsed() < Duration::from_secs(1), "{:?}", t.elapsed() / 20);
    }
}
