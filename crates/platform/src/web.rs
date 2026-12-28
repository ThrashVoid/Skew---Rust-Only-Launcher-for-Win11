//! Fetching documents, and new versions of the program.
use std::ffi::c_void;
use windows::core::*;
use windows::Win32::Foundation::E_INVALIDARG;
use windows::Win32::Networking::WinHttp::*;
use windows::Win32::System::LibraryLoader::{LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};

struct Handle(*mut c_void);
impl Handle {
    fn new(p: *mut c_void) -> Result<Handle> {
        if p.is_null() {
            Err(Error::from_thread())
        } else {
            Ok(Handle(p))
        }
    }
}
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            let _ = WinHttpCloseHandle(self.0);
        }
    }
}

/// What Windows loads for the first request of a process. While it does, everybody else in the process who needs
/// something of Windows for the first time waits, windows too: up to 400 ms on a computer that has just started.
const PARTS: [PCWSTR; 19] = [
    w!("winhttp.dll"),
    w!("webio.dll"),
    w!("mswsock.dll"),
    w!("iphlpapi.dll"),
    w!("winnsi.dll"),
    w!("dnsapi.dll"),
    w!("rasadhlp.dll"),
    w!("fwpuclnt.dll"),
    w!("schannel.dll"),
    w!("mskeyprotect.dll"),
    w!("ntasn1.dll"),
    w!("ncrypt.dll"),
    w!("ncryptsslp.dll"),
    w!("cryptsp.dll"),
    w!("rsaenh.dll"),
    w!("dpapi.dll"),
    w!("dhcpcsvc.dll"),
    w!("dhcpcsvc6.dll"),
    w!("sspicli.dll"),
];
/// Load all that in a quiet moment. Nothing is sent anywhere.
pub fn ready() {
    for p in PARTS {
        // One after the other, with room for others in between. Where one is missing Windows does without it.
        let _ = unsafe { LoadLibraryExW(p, None, LOAD_LIBRARY_SEARCH_SYSTEM32) };
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

const LIMIT: usize = 8 << 20;

pub fn get(url: &str) -> Result<String> {
    fetch(url, LIMIT, |_| {}).map(|b| String::from_utf8_lossy(&b).into_owned())
}
/// The server has answered that there is no such thing.
pub fn missing(e: &Error) -> bool {
    e.code() == status(404)
}
fn status(code: u32) -> HRESULT {
    HRESULT(0x8019_0000u32 as i32 | code as i32)
}

/// Not more than about `limit` bytes. `so_far` hears how many there are.
pub fn fetch(url: &str, limit: usize, mut so_far: impl FnMut(usize)) -> Result<Vec<u8>> {
    let mut out = vec![];
    stream(url, |b| {
        out.extend_from_slice(b);
        so_far(out.len());
        Ok(out.len() <= limit)
    })?;
    Ok(out)
}

/// Hand on a document piece by piece, for as long as `take` wants more.
pub fn stream(url: &str, mut take: impl FnMut(&[u8]) -> Result<bool>) -> Result<()> {
    unsafe {
        let wide: Vec<u16> = url.encode_utf16().collect();
        // A length of 0 tells WinHTTP to look for a terminating NUL, which wide does not have.
        if wide.is_empty() {
            return Err(E_INVALIDARG.into());
        }
        let mut u = URL_COMPONENTS { dwStructSize: size_of::<URL_COMPONENTS>() as u32, dwHostNameLength: u32::MAX, dwUrlPathLength: u32::MAX, ..Default::default() };
        WinHttpCrackUrl(&wide, 0, &mut u)?;
        // Nothing the shell fetches has a reason to travel unencrypted.
        if u.nScheme != WINHTTP_INTERNET_SCHEME_HTTPS {
            return Err(E_INVALIDARG.into());
        }
        let host = HSTRING::from_wide(std::slice::from_raw_parts(u.lpszHostName.0, u.dwHostNameLength as usize));
        // SAFETY: the host pointer lies inside wide, which outlives this block.
        let after = u.lpszHostName.0.offset_from(wide.as_ptr()) as usize + u.dwHostNameLength as usize;
        let path = HSTRING::from_wide(&request_path(&wide[after..]));
        let agent = HSTRING::from(concat!("Skew/", env!("CARGO_PKG_VERSION")));
        let s = Handle::new(WinHttpOpen(&agent, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, None, None, 0))?;
        WinHttpSetTimeouts(s.0, 5000, 5000, 5000, 10000)?;
        // No compression: with it, reading fails on some machines, and the documents are small.
        let c = Handle::new(WinHttpConnect(s.0, &host, u.nPort, 0))?;
        let r = Handle::new(WinHttpOpenRequest(c.0, w!("GET"), &path, None, None, std::ptr::null(), WINHTTP_FLAG_SECURE))?;
        WinHttpSendRequest(r.0, None, None, 0, 0, 0)?;
        WinHttpReceiveResponse(r.0, std::ptr::null_mut())?;
        let (mut code, mut n) = (0u32, 4u32);
        WinHttpQueryHeaders(r.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, None, Some(&mut code as *mut _ as _), &mut n, std::ptr::null_mut())?;
        if code != 200 {
            return Err(Error::new(status(code), format!("HTTP {code}")));
        }
        let mut b = [0u8; 16384];
        loop {
            let mut n = 0;
            WinHttpReadData(r.0, b.as_mut_ptr() as _, b.len() as u32, &mut n)?;
            if n == 0 || !take(&b[..n as usize])? {
                break;
            }
        }
        Ok(())
    }
}

/// What follows the host in a URL, as the path of a request: `:port` is dropped, a missing path
/// becomes `/` (also before a query), and the `#fragment` is never sent.
fn request_path(rest: &[u16]) -> Vec<u16> {
    let rest = rest.strip_prefix(&[b':' as u16]).map_or(rest, |r| {
        let n = r.iter().take_while(|c| (b'0' as u16..=b'9' as u16).contains(c)).count();
        &r[n..]
    });
    let rest = &rest[..rest.iter().position(|c| *c == b'#' as u16).unwrap_or(rest.len())];
    let mut out = vec![];
    if rest.first() != Some(&(b'/' as u16)) {
        out.push(b'/' as u16);
    }
    out.extend_from_slice(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn path(s: &str) -> String {
        String::from_utf16(&request_path(&s.encode_utf16().collect::<Vec<_>>())).unwrap()
    }
    #[test]
    fn a_missing_path_is_the_root() {
        assert_eq!(path(""), "/");
        assert_eq!(path("?ics=1"), "/?ics=1");
        assert_eq!(path(":8443"), "/");
        assert_eq!(path(":8443?x=1#f"), "/?x=1");
    }
    #[test]
    fn paths_stay_and_fragments_go() {
        assert_eq!(path("/a/b?x=1#frag"), "/a/b?x=1");
        assert_eq!(path(":443/cal.ics#top"), "/cal.ics");
    }
    #[test]
    fn only_https_is_fetched() {
        assert!(fetch("http://example.com/a", 10, |_| {}).is_err());
        assert!(fetch("", 10, |_| {}).is_err());
    }

    /// The names of everything this process has loaded.
    fn loaded() -> std::collections::BTreeSet<String> {
        use windows::Win32::Foundation::HMODULE;
        use windows::Win32::System::ProcessStatus::{K32EnumProcessModules, K32GetModuleBaseNameW};
        use windows::Win32::System::Threading::GetCurrentProcess;
        let (mut all, mut n) = ([HMODULE::default(); 1024], 0);
        unsafe {
            K32EnumProcessModules(GetCurrentProcess(), all.as_mut_ptr(), size_of_val(&all) as u32, &mut n).unwrap();
            let name = |m: &HMODULE| {
                let mut b = [0u16; 260];
                let n = K32GetModuleBaseNameW(GetCurrentProcess(), Some(*m), &mut b);
                String::from_utf16_lossy(&b[..n as usize]).to_lowercase()
            };
            all[..n as usize / size_of::<HMODULE>()].iter().map(name).collect()
        }
    }
    /// Needs the network.
    #[test]
    #[ignore]
    fn the_first_request_finds_its_parts_loaded() {
        let bare = loaded();
        ready();
        let before = loaded();
        let since = std::time::Instant::now();
        get("https://github.com/robots.txt").unwrap();
        let took = since.elapsed();
        let late: Vec<_> = loaded().difference(&before).cloned().collect();
        println!("{} were loaded ahead, the request took {took:?} and loaded {late:?}", before.difference(&bare).count());
        assert!(late.len() <= 4, "{late:?}");
    }
}
