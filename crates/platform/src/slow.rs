//! What took long, for the tests: with `SKEW_SLOW` naming a file, every step that was longer than a moment gets a line in
//! it, so that a window that kept somebody waiting also says where. Without it nothing is measured.
use std::fs::File;
use std::io::Write;
use std::sync::{Mutex, OnceLock};
use windows::Win32::System::SystemInformation::GetTickCount64;

/// In milliseconds.
const LONG: u64 = 50;

fn file() -> Option<&'static File> {
    static FILE: OnceLock<Option<File>> = OnceLock::new();
    FILE.get_or_init(|| File::options().create(true).append(true).open(std::env::var_os("SKEW_SLOW")?).ok()).as_ref()
}

/// Do it, and note it if it took long: when it began, on the clock that counts since Windows was started, for how long,
/// on which thread, and what it was. Steps inside of others come before them.
pub fn note<T>(what: impl FnOnce() -> String, f: impl FnOnce() -> T) -> T {
    step(what, LONG, f)
}
/// The same for what may take as long as it likes, such as waiting for the next message. It only shows as the place where
/// a thread is.
pub fn rest<T>(what: impl FnOnce() -> String, f: impl FnOnce() -> T) -> T {
    step(what, u64::MAX, f)
}
/// Every step that somebody is in now: its thread, its name and since when.
static NOW: Mutex<Vec<(String, u64)>> = Mutex::new(vec![]);
fn step<T>(what: impl FnOnce() -> String, long: u64, f: impl FnOnce() -> T) -> T {
    let Some(mut file) = file() else { return f() };
    let name = format!("{}: {}", std::thread::current().name().unwrap_or("?"), what());
    let from = unsafe { GetTickCount64() };
    NOW.lock().unwrap().push((name.clone(), from));
    let r = f();
    let took = unsafe { GetTickCount64() } - from;
    let mut now = NOW.lock().unwrap();
    if let Some(i) = now.iter().rposition(|n| n.0 == name) {
        now.remove(i);
    }
    drop(now);
    if took >= long {
        let _ = file.write_all(format!("{from} {took} {name}\n").as_bytes());
    }
    r
}

/// Ask a window in its first seconds, over and over, whether it answers. While it does not, look at where every thread is,
/// also in the middle of what Windows does by itself, and note that afterwards.
#[cfg(target_arch = "x86_64")]
pub fn watch(window: isize) {
    use std::time::{Duration, Instant};
    use windows::Win32::Foundation::{LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{SendMessageTimeoutW, SMTO_NORMAL};
    let Some(mut file) = file() else { return };
    libraries();
    crate::util::thread("watch", move || {
        let begun = Instant::now();
        let mut seen = vec![];
        while begun.elapsed() < Duration::from_secs(4) {
            let answers = unsafe { SendMessageTimeoutW(crate::util::hwnd(window), 0, WPARAM(0), LPARAM(0), SMTO_NORMAL, 100, None) }.0 != 0;
            if !answers {
                if seen.len() < 4 {
                    let steps = NOW.lock().unwrap().clone();
                    seen.push((unsafe { GetTickCount64() }, steps, stack::all()));
                }
                continue;
            }
            for (at, steps, threads) in seen.drain(..) {
                for (name, from) in steps {
                    let _ = file.write_all(format!("{at} 0 since {} ms in {name}\n", at - from).as_bytes());
                }
                for (name, s) in threads {
                    let _ = file.write_all(format!("{at} 0 {name} is in {}\n", stack::names(&s)).as_bytes());
                }
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    });
}
/// Note every library that is loaded from now on, and which thread wanted it: only one can load at a time, and whoever needs
/// one meanwhile waits.
#[cfg(target_arch = "x86_64")]
fn libraries() {
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
    use windows::core::{s, w, PWSTR};
    use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
    use windows::Win32::System::Threading::GetCurrentThreadId;
    static WINDOW: AtomicU32 = AtomicU32::new(0);
    WINDOW.store(unsafe { GetCurrentThreadId() }, Relaxed);
    /// LDR_DLL_LOADED_NOTIFICATION_DATA; the names are counted in bytes.
    #[repr(C)]
    struct Loaded {
        flags: u32,
        full: *const Name,
        base: *const Name,
    }
    #[repr(C)]
    struct Name {
        len: u16,
        room: u16,
        text: PWSTR,
    }
    unsafe extern "system" fn told(why: u32, l: *const Loaded, _: *const c_void) {
        let Some(mut file) = file().filter(|_| why == 1) else { return };
        unsafe {
            let name = &*(*l).base;
            let name = String::from_utf16_lossy(std::slice::from_raw_parts(name.text.0, name.len as usize / 2));
            let _ = file.write_all(
                format!("{} 0 {} loads {name}\n", GetTickCount64(), if GetCurrentThreadId() == WINDOW.load(Relaxed) { "the window".into() } else { GetCurrentThreadId().to_string() }).as_bytes(),
            );
        }
    }
    type Register = unsafe extern "system" fn(u32, unsafe extern "system" fn(u32, *const Loaded, *const c_void), *const c_void, *mut *mut c_void) -> i32;
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| unsafe {
        let Ok(ntdll) = GetModuleHandleW(w!("ntdll.dll")) else { return };
        if let Some(f) = GetProcAddress(ntdll, s!("LdrRegisterDllNotification")) {
            let mut cookie = std::ptr::null_mut();
            std::mem::transmute::<unsafe extern "system" fn() -> isize, Register>(f)(0, told, std::ptr::null(), &mut cookie);
        }
    });
}
#[cfg(not(target_arch = "x86_64"))]
pub fn watch(_window: isize) {}

#[cfg(target_arch = "x86_64")]
mod stack {
    use std::ffi::c_void;
    use windows::Win32::Foundation::{CloseHandle, FILETIME, HANDLE};
    use windows::Win32::System::Diagnostics::Debug::*;
    use windows::Win32::System::Diagnostics::ToolHelp::*;
    use windows::Win32::System::Threading::*;

    #[repr(align(16))]
    struct Aligned(CONTEXT);

    fn read(at: u64, to: &mut [u8]) -> usize {
        let mut n = 0;
        let _ = unsafe { ReadProcessMemory(GetCurrentProcess(), at as *const c_void, to.as_mut_ptr() as _, to.len(), Some(&mut n)) };
        n
    }
    /// Every thread but this one, by its name.
    pub fn all() -> Vec<(String, Vec<u64>)> {
        let mut r = vec![];
        unsafe {
            let (process, me) = (GetCurrentProcessId(), GetCurrentThreadId());
            let Ok(list) = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) else { return r };
            let mut e = THREADENTRY32 { dwSize: size_of::<THREADENTRY32>() as u32, ..Default::default() };
            let mut more = Thread32First(list, &mut e).is_ok();
            while more {
                if e.th32OwnerProcessID == process && e.th32ThreadID != me {
                    if let Ok(t) = OpenThread(THREAD_SUSPEND_RESUME | THREAD_GET_CONTEXT | THREAD_QUERY_LIMITED_INFORMATION, false, e.th32ThreadID) {
                        let name = GetThreadDescription(t).ok().and_then(|n| n.to_string().ok()).unwrap_or_default();
                        let mut b = [0u8; 8];
                        let s = of(t);
                        read(s.first().copied().unwrap_or_default(), &mut b);
                        let mut times = [FILETIME::default(); 4];
                        let [a, z, k, u] = &mut times;
                        let _ = GetThreadTimes(t, a, z, k, u);
                        let ms = |f: FILETIME| ((f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64) / 10_000;
                        r.push((format!("{} {name}, used {} + {} ms, at {b:02x?},", e.th32ThreadID, ms(times[2]), ms(times[3])), s));
                        let _ = CloseHandle(t);
                    }
                }
                more = Thread32Next(list, &mut e).is_ok();
            }
            let _ = CloseHandle(list);
        }
        r
    }
    /// Where a thread is, and everything on its stack that may be a place it returns to. Nothing in here may wait for
    /// anything while the thread stands still, because the thread could be what it waits for.
    fn of(thread: HANDLE) -> Vec<u64> {
        let mut all = vec![0u8; 16 * 1024];
        let mut c = Aligned(CONTEXT { ContextFlags: CONTEXT_CONTROL_AMD64, ..Default::default() });
        let mut n = 0;
        unsafe {
            if SuspendThread(thread) == u32::MAX {
                return vec![];
            }
            if GetThreadContext(thread, &mut c.0).is_ok() {
                // Page by page, since the stack may end before.
                while n < all.len() {
                    let at = c.0.Rsp + n as u64;
                    let to = (4096 - at as usize % 4096).min(all.len() - n);
                    let got = read(at, &mut all[n..n + to]);
                    n += got;
                    if got < to {
                        break;
                    }
                }
            }
            ResumeThread(thread);
        }
        std::iter::once(c.0.Rip).chain(all[..n].as_chunks().0.iter().map(|b| u64::from_le_bytes(*b))).collect()
    }
    /// Is there a call just before it? Windows on ARM has code of its own kind in its libraries, also for our programs.
    fn after_call(at: u64) -> bool {
        let mut b = [0u8; 7];
        if at < 0x10000 || read(at - 7, &mut b) < 7 {
            return false;
        }
        let arm = u32::from_le_bytes([b[3], b[4], b[5], b[6]]);
        b[2] == 0xe8
            || b[1..3] == [0xff, 0x15]
            || (b[5] == 0xff && b[6] & 0xf8 == 0xd0)
            || (b[4] == 0xff && b[5] & 0xf8 == 0x50)
            || (at.is_multiple_of(4) && (arm >> 26 == 0x25 || arm & 0xffff_fc1f == 0xd63f_0000))
    }
    pub fn names(all: &[u64]) -> String {
        static READY: std::sync::Once = std::sync::Once::new();
        let me = unsafe { GetCurrentProcess() };
        READY.call_once(|| drop(unsafe { SymInitializeW(me, None, true) }));
        let mut r: Vec<String> = vec![];
        for (i, at) in all.iter().enumerate() {
            if i > 0 && !after_call(*at) {
                continue;
            }
            let mut m = IMAGEHLP_MODULE64 { SizeOfStruct: size_of::<IMAGEHLP_MODULE64>() as u32, ..Default::default() };
            if unsafe { SymGetModuleInfo64(me, *at, &mut m) }.is_err() {
                continue;
            }
            let module: String = m.ModuleName.iter().take_while(|c| **c != 0).map(|c| *c as u8 as char).collect();
            // The name follows the description of the symbol.
            let mut room = [0u64; 64];
            let s = room.as_mut_ptr() as *mut SYMBOL_INFO;
            let mut off = 0;
            let name = unsafe {
                (*s).SizeOfStruct = size_of::<SYMBOL_INFO>() as u32;
                (*s).MaxNameLen = 256;
                if SymFromAddr(me, *at, Some(&mut off), s).is_ok() {
                    std::ffi::CStr::from_ptr(&raw const (*s).Name as _).to_string_lossy().into_owned()
                } else {
                    off = at - m.BaseOfImage;
                    String::new()
                }
            };
            r.push(format!("{module}!{name}+{off:x}"));
            if r.len() == 40 {
                break;
            }
        }
        r.join(" < ")
    }
}
