//! The registry of Windows, as `skew_core::debloat` wants it, and starting ourselves with the rights of an administrator.
use skew_core::debloat::{Hive, Raw, Registry};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Security::Authorization::ConvertSidToStringSidW;
use windows::Win32::Security::{GetTokenInformation, TokenUser, TOKEN_QUERY, TOKEN_USER};
use windows::Win32::System::Registry::*;
use windows::Win32::System::Threading::{GetCurrentProcess, GetExitCodeProcess, OpenProcessToken, WaitForSingleObject, INFINITE};
use windows::Win32::UI::Shell::{SHChangeNotify, ShellExecuteExW, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHELLEXECUTEINFOW};
use windows::Win32::UI::WindowsAndMessaging::{SendMessageTimeoutW, HWND_BROADCAST, SMTO_ABORTIFHUNG, SW_HIDE, WM_SETTINGCHANGE};

/// Notes about earlier values. In the hive they are about: whoever may not change the values may not change the notes
/// either, so nobody can have an administrator write something else than what was there.
const NOTES: &str = r"Software\Skew\Undo";

/// The account this process runs as, `S-1-5-…`.
pub fn account() -> Option<String> {
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).ok()?;
        // Aligned like the pointer it begins with; no account has a longer one.
        let mut b = [0u64; 32];
        let mut n = 0;
        let r = GetTokenInformation(token, TokenUser, Some(b.as_mut_ptr() as _), size_of_val(&b) as u32, &mut n);
        let _ = CloseHandle(token);
        r.ok()?;
        let mut s = PWSTR::null();
        ConvertSidToStringSidW((*(b.as_ptr() as *const TOKEN_USER)).User.Sid, &mut s).ok()?;
        let out = s.to_string().ok();
        LocalFree(Some(HLOCAL(s.0 as _)));
        out
    }
}

/// The settings of one account and of the computer. The account matters when somebody else's password was used to
/// become administrator: `HKEY_CURRENT_USER` is that person's then.
pub struct Windows {
    account: String,
}
impl Windows {
    pub fn new(account: &str) -> Option<Windows> {
        let fine = account.starts_with("S-1-") && account.len() < 190 && account.bytes().all(|b| b.is_ascii_digit() || b == b'-' || b == b'S');
        let w = Windows { account: account.into() };
        (fine && matches!(open(HKEY_USERS, account, KEY_QUERY_VALUE), Ok(Some(_)))).then_some(w)
    }
    fn at(&self, h: Hive, path: &str) -> (HKEY, String) {
        match h {
            Hive::User | Hive::Policy => (HKEY_USERS, format!("{}\\{path}", self.account)),
            Hive::Machine => (HKEY_LOCAL_MACHINE, path.into()),
        }
    }
    fn notes(&self, h: Hive) -> (HKEY, String) {
        match h {
            Hive::User => self.at(h, NOTES),
            Hive::Policy => (HKEY_LOCAL_MACHINE, format!("{NOTES}\\{}", self.account)),
            Hive::Machine => (HKEY_LOCAL_MACHINE, NOTES.into()),
        }
    }
}

struct Key(HKEY);
impl Drop for Key {
    fn drop(&mut self) {
        unsafe {
            let _ = RegCloseKey(self.0);
        }
    }
}
/// `None`: there is no such key.
fn open(root: HKEY, path: &str, rights: REG_SAM_FLAGS) -> Result<Option<Key>> {
    let mut k = HKEY::default();
    match unsafe { RegOpenKeyExW(root, &HSTRING::from(path), None, rights | KEY_WOW64_64KEY, &mut k) } {
        ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND => Ok(None),
        e => e.ok().map(|_| Some(Key(k))),
    }
}
fn make(root: HKEY, path: &str) -> Result<Key> {
    let mut k = HKEY::default();
    unsafe { RegCreateKeyExW(root, &HSTRING::from(path), None, None, REG_OPTION_NON_VOLATILE, KEY_READ | KEY_WRITE | KEY_WOW64_64KEY, None, &mut k, None) }.ok()?;
    Ok(Key(k))
}
fn get(root: HKEY, path: &str, name: &str) -> Result<Option<Raw>> {
    let Some(k) = open(root, path, KEY_QUERY_VALUE)? else { return Ok(None) };
    let name = HSTRING::from(name);
    loop {
        let (mut kind, mut n) = (REG_VALUE_TYPE::default(), 0u32);
        match unsafe { RegQueryValueExW(k.0, &name, None, Some(&mut kind), None, Some(&mut n)) } {
            ERROR_FILE_NOT_FOUND => return Ok(None),
            e => e.ok()?,
        }
        let mut data = vec![0u8; n as usize];
        match unsafe { RegQueryValueExW(k.0, &name, None, Some(&mut kind), Some(data.as_mut_ptr()), Some(&mut n)) } {
            // It has grown in the meantime.
            ERROR_MORE_DATA => continue,
            ERROR_FILE_NOT_FOUND => return Ok(None),
            e => e.ok()?,
        }
        data.truncate(n as usize);
        return Ok(Some(Raw { kind: kind.0, data }));
    }
}
fn put(root: HKEY, path: &str, name: &str, v: Option<&Raw>) -> Result<()> {
    let name = HSTRING::from(name);
    match v {
        Some(v) => unsafe { RegSetValueExW(make(root, path)?.0, &name, None, REG_VALUE_TYPE(v.kind), Some(&v.data)) }.ok(),
        None => {
            let Some(k) = open(root, path, KEY_SET_VALUE)? else { return Ok(()) };
            match unsafe { RegDeleteValueW(k.0, &name) } {
                ERROR_FILE_NOT_FOUND => Ok(()),
                e => e.ok(),
            }
        }
    }
}
fn sync(root: HKEY, path: &str) -> Result<()> {
    match open(root, path, KEY_QUERY_VALUE)? {
        Some(k) => unsafe { RegFlushKey(k.0) }.ok(),
        None => Ok(()),
    }
}
fn text(r: Raw) -> String {
    let v: Vec<u16> = r.data.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).take_while(|c| *c != 0).collect();
    String::from_utf16_lossy(&v)
}

impl Registry for Windows {
    type Error = Error;
    fn read(&self, h: Hive, path: &str, name: &str) -> Result<Option<Raw>> {
        let (root, path) = self.at(h, path);
        get(root, &path, name)
    }
    fn write(&mut self, h: Hive, path: &str, name: &str, v: Option<&Raw>) -> Result<()> {
        let (root, path) = self.at(h, path);
        put(root, &path, name, v)
    }
    fn has_key(&self, h: Hive, path: &str) -> Result<bool> {
        let (root, path) = self.at(h, path);
        Ok(open(root, &path, KEY_QUERY_VALUE)?.is_some())
    }
    fn prune(&mut self, h: Hive, path: &str) -> Result<()> {
        let (root, path) = self.at(h, path);
        let (mut keys, mut values) = (0, 0);
        {
            let Some(k) = open(root, &path, KEY_QUERY_VALUE)? else { return Ok(()) };
            unsafe { RegQueryInfoKeyW(k.0, None, None, None, Some(&mut keys), None, None, Some(&mut values), None, None, None, None) }.ok()?;
        }
        if keys > 0 || values > 0 {
            return Ok(());
        }
        match unsafe { RegDeleteKeyExW(root, &HSTRING::from(path), KEY_WOW64_64KEY.0, None) } {
            ERROR_FILE_NOT_FOUND => Ok(()),
            e => e.ok(),
        }
    }
    fn note(&self, h: Hive, id: &str) -> Result<Option<String>> {
        let (root, path) = self.notes(h);
        Ok(get(root, &path, id)?.map(text))
    }
    fn set_note(&mut self, h: Hive, id: &str, t: Option<&str>) -> Result<()> {
        let (root, path) = self.notes(h);
        let raw = t.map(|t| Raw { kind: REG_SZ.0, data: t.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect() });
        put(root, &path, id, raw.as_ref())?;
        sync(root, &path)
    }
    fn flush(&mut self, h: Hive) -> Result<()> {
        // A hive goes to the disk as a whole, whichever of its keys is asked for.
        match h {
            Hive::Machine => ["SOFTWARE", "SYSTEM"].iter().try_for_each(|k| sync(HKEY_LOCAL_MACHINE, k)),
            _ => sync(HKEY_USERS, &self.account),
        }
    }
}

/// Tell running programs that settings have changed.
pub fn announce() {
    unsafe {
        for what in [w!("Policy"), w!("Environment"), PCWSTR::null()] {
            SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, WPARAM(0), LPARAM(what.0 as isize), SMTO_ABORTIFHUNG, 200, None);
        }
        SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None);
    }
}

/// Start this program with the rights of an administrator and wait for it. Windows asks first.
/// `None`: the answer was no.
pub fn as_admin(owner: isize, args: &str) -> Result<Option<u32>> {
    let exe = HSTRING::from(std::env::current_exe().map_err(|_| Error::from(ERROR_FILE_NOT_FOUND))?.as_os_str());
    let args = HSTRING::from(args);
    let mut i = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        hwnd: crate::util::hwnd(owner),
        lpVerb: w!("runas"),
        lpFile: PCWSTR(exe.as_ptr()),
        lpParameters: PCWSTR(args.as_ptr()),
        nShow: SW_HIDE.0,
        ..Default::default()
    };
    unsafe {
        if let Err(e) = ShellExecuteExW(&mut i) {
            return if e.code() == ERROR_CANCELLED.to_hresult() { Ok(None) } else { Err(e) };
        }
        WaitForSingleObject(i.hProcess, INFINITE);
        let mut code = 1;
        let r = GetExitCodeProcess(i.hProcess, &mut code);
        let _ = CloseHandle(i.hProcess);
        r.map(|_| Some(code))
    }
}
