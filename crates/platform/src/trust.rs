//! Programs from elsewhere: who signed them, and starting an installer.
use std::path::Path;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Security::Cryptography::*;
use windows::Win32::Security::WinTrust::*;
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
use windows::Win32::System::Threading::{WaitForSingleObject, INFINITE};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

#[derive(Clone, Debug, PartialEq)]
pub enum Signature {
    /// Many small projects do not sign, since certificates cost money.
    None,
    /// Whole, and by somebody Windows trusts: their name.
    Good(String),
    /// There is one, but it does not hold: the file was changed, or the certificate was taken back.
    Bad(String),
}

/// What Windows says about the signature inside a file. May ask the network whether the certificate still holds.
pub fn signature(file: &Path) -> Signature {
    let path = HSTRING::from(file.as_os_str());
    let mut info = WINTRUST_FILE_INFO { cbStruct: size_of::<WINTRUST_FILE_INFO>() as u32, pcwszFilePath: PCWSTR(path.as_ptr()), ..Default::default() };
    let mut data = WINTRUST_DATA {
        cbStruct: size_of::<WINTRUST_DATA>() as u32,
        dwUIChoice: WTD_UI_NONE,
        fdwRevocationChecks: WTD_REVOKE_WHOLECHAIN,
        dwUnionChoice: WTD_CHOICE_FILE,
        Anonymous: WINTRUST_DATA_0 { pFile: &mut info },
        dwStateAction: WTD_STATEACTION_VERIFY,
        ..Default::default()
    };
    let mut action = WINTRUST_ACTION_GENERIC_VERIFY_V2;
    let none = HWND(INVALID_HANDLE_VALUE.0);
    // SAFETY: everything data points to lives until the state is closed below.
    unsafe {
        let r = HRESULT(WinVerifyTrust(none, &mut action, &mut data as *mut _ as _));
        let who = signer(data.hWVTStateData);
        data.dwStateAction = WTD_STATEACTION_CLOSE;
        WinVerifyTrust(none, &mut action, &mut data as *mut _ as _);
        match r {
            r if r.is_ok() => Signature::Good(who.unwrap_or_default()),
            TRUST_E_NOSIGNATURE | TRUST_E_SUBJECT_FORM_UNKNOWN | TRUST_E_PROVIDER_UNKNOWN => Signature::None,
            r => Signature::Bad(r.message()),
        }
    }
}
/// The name on the certificate.
unsafe fn signer(state: HANDLE) -> Option<String> {
    unsafe {
        let p = WTHelperProvDataFromStateData(state);
        if p.is_null() {
            return None;
        }
        let s = WTHelperGetProvSignerFromChain(p, 0, false, 0);
        if s.is_null() {
            return None;
        }
        let c = WTHelperGetProvCertFromChain(s, 0).as_ref()?.pCert;
        if c.is_null() {
            return None;
        }
        let mut name = [0u16; 256];
        CertGetNameStringW(c, CERT_NAME_SIMPLE_DISPLAY_TYPE, 0, None, Some(&mut name));
        Some(crate::util::text(&name)).filter(|n| !n.is_empty())
    }
}

/// Tell Windows that a file came from the internet, the way browsers do. The virus scanner of this computer looks at it now, and
/// Windows says what it thinks of it when it is started. An error means that it must not be used.
pub fn came_from(file: &Path, url: &str) -> Result<()> {
    unsafe {
        let a: IAttachmentExecute = CoCreateInstance(&AttachmentServices, None, CLSCTX_INPROC_SERVER)?;
        a.SetClientGuid(&GUID::from_u128(0x5d0e6d0b_3f0c_4c1e_9a55_5b1c7a0f5e21))?;
        a.SetLocalPath(&HSTRING::from(file.as_os_str()))?;
        a.SetSource(&HSTRING::from(url))?;
        a.Save()
    }
}

/// Start an installer in the ordinary way, with every question Windows has about it, and wait for it to end.
/// `Ok(false)`: somebody has thought better of it.
pub fn install(file: &Path) -> Result<bool> {
    let path = HSTRING::from(file.as_os_str());
    let msi = file.extension().is_some_and(|e| e.eq_ignore_ascii_case("msi"));
    let (program, args) = if msi { (h!("msiexec.exe").clone(), HSTRING::from(format!("/i \"{}\"", file.display()))) } else { (path, HSTRING::new()) };
    let mut i = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        lpVerb: w!("open"),
        lpFile: PCWSTR(program.as_ptr()),
        lpParameters: PCWSTR(args.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    unsafe {
        if let Err(e) = ShellExecuteExW(&mut i) {
            return if e.code() == ERROR_CANCELLED.to_hresult() { Ok(false) } else { Err(e) };
        }
        if !i.hProcess.is_invalid() {
            WaitForSingleObject(i.hProcess, INFINITE);
            let _ = CloseHandle(i.hProcess);
        }
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signatures() {
        let dir = std::env::temp_dir().join(format!("skew-trust-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // Ours is never signed here.
        assert_eq!(signature(&std::env::current_exe().unwrap()), Signature::None);
        // Most of Windows is signed in a list next to it, but this one carries its own.
        let edge = Path::new(r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe");
        if edge.is_file() {
            assert_eq!(signature(edge), Signature::Good("Microsoft Corporation".into()));
            let mut b = std::fs::read(edge).unwrap();
            // Somewhere in the program itself.
            b[0x1000] ^= 1;
            let changed = dir.join("changed.exe");
            std::fs::write(&changed, b).unwrap();
            assert!(matches!(signature(&changed), Signature::Bad(_)));
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn marked_as_downloaded() {
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
        }
        let f = std::env::temp_dir().join(format!("skew-mark-{}.txt", std::process::id()));
        std::fs::write(&f, "hello").unwrap();
        came_from(&f, "https://github.com/a/b/releases/download/v1/x.txt").unwrap();
        let mark = std::fs::read_to_string(format!("{}:Zone.Identifier", f.display())).unwrap();
        assert!(mark.contains("ZoneId=3"), "{mark}");
        std::fs::remove_file(f).unwrap();
    }
}
