//! What took long, for the tests: with `SKEW_SLOW` naming a file, every step that was longer than a moment gets a line in
//! it, so that a window that kept somebody waiting also says where. Without it nothing is measured.
use std::fs::File;
use std::io::Write;
use std::sync::OnceLock;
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
    let Some(mut file) = file() else { return f() };
    let name = what();
    let from = unsafe { GetTickCount64() };
    let r = f();
    let took = unsafe { GetTickCount64() } - from;
    if took >= LONG {
        let me = std::thread::current();
        let _ = file.write_all(format!("{from} {took} {}: {name}\n", me.name().unwrap_or("?")).as_bytes());
    }
    r
}
