//! Changing files, one step at a time. Nothing in here replaces anything that is there: whoever wants that has to
//! move the old thing out of the way first. Errors carry the number Windows gave.
use crate::slow::note;
use std::cell::RefCell;
use std::ffi::c_void;
use std::io::{Error, ErrorKind, Result};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf, Prefix};
use std::rc::Rc;
use windows::core::{implement, Ref, HRESULT, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Com::*;
use windows::Win32::UI::Shell::*;

/// For Windows, with room for paths of any length.
fn long(p: &Path) -> HSTRING {
    let s = p.as_os_str();
    let plain = p.is_absolute() && !matches!(p.components().next(), Some(std::path::Component::Prefix(x)) if x.kind().is_verbatim());
    if !plain || s.encode_wide().count() < 240 {
        return HSTRING::from(s);
    }
    let text = s.to_string_lossy().replace('/', "\\");
    HSTRING::from(match text.strip_prefix(r"\\") {
        Some(share) => format!(r"\\?\UNC\{share}"),
        None => format!(r"\\?\{text}"),
    })
}
/// For the shell, which does not know the long way of writing.
fn short(p: &Path) -> HSTRING {
    let s = p.to_string_lossy().replace('/', "\\");
    HSTRING::from(match (s.strip_prefix(r"\\?\UNC\"), s.strip_prefix(r"\\?\")) {
        (Some(share), _) => format!(r"\\{share}"),
        (_, Some(rest)) => rest.to_string(),
        _ => s,
    })
}
fn done(r: windows::core::Result<()>) -> Result<()> {
    // The error of the crate has another number than the one Windows left behind.
    r.map_err(|_| Error::last_os_error())
}

/// Move within one disk. To another one it fails with `CrossesDevices`.
pub fn rename(from: &Path, to: &Path) -> Result<()> {
    unsafe { done(MoveFileExW(&long(from), &long(to), MOVE_FILE_FLAGS(0))) }
}

type Step<'a> = &'a mut dyn FnMut(u64) -> bool;
unsafe extern "system" fn progress(_: i64, copied: i64, _: i64, _: i64, _: u32, _: LPPROGRESS_ROUTINE_CALLBACK_REASON, _: HANDLE, _: HANDLE, data: *const c_void) -> COPYPROGRESSROUTINE_PROGRESS {
    let step = unsafe { &mut *(data as *mut Step) };
    if step(copied as u64) {
        PROGRESS_CONTINUE
    } else {
        PROGRESS_CANCEL
    }
}
/// With its times, attributes and hidden streams, such as the mark of a download. Stopped halfway, nothing is left.
pub fn copy(from: &Path, to: &Path, mut step: Step) -> Result<()> {
    let r = unsafe { done(CopyFileExW(&long(from), &long(to), Some(progress), Some(&mut step as *mut Step as *const c_void), None, COPYFILE_FLAGS(COPY_FILE_FAIL_IF_EXISTS.0))) };
    r.map_err(|e| if e.raw_os_error() == Some(ERROR_REQUEST_ABORTED.0 as i32) { ErrorKind::Interrupted.into() } else { e })
}

pub fn make_folder(new: &Path, like: Option<&Path>) -> Result<()> {
    std::fs::create_dir(new)?;
    if let Some(m) = like.and_then(|p| std::fs::metadata(p).ok()) {
        let keep = m.file_attributes() & (FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM | FILE_ATTRIBUTE_READONLY).0;
        if keep != 0 {
            let _ = unsafe { SetFileAttributesW(&long(new), FILE_FLAGS_AND_ATTRIBUTES(keep)) };
        }
    }
    Ok(())
}

/// A file, an empty folder, or a link itself.
pub fn remove(p: &Path) -> Result<()> {
    let m = std::fs::symlink_metadata(p)?;
    let folder = m.file_attributes() & FILE_ATTRIBUTE_DIRECTORY.0 != 0;
    let go = || if folder { std::fs::remove_dir(p) } else { std::fs::remove_file(p) };
    let r = go();
    let locked = m.file_attributes() & FILE_ATTRIBUTE_READONLY.0 != 0;
    if !locked || !r.as_ref().is_err_and(|e| e.kind() == ErrorKind::PermissionDenied) {
        return r;
    }
    let set = |a: u32| {
        let _ = unsafe { SetFileAttributesW(&long(p), FILE_FLAGS_AND_ATTRIBUTES(a)) };
    };
    set(m.file_attributes() & !FILE_ATTRIBUTE_READONLY.0);
    go().inspect_err(|_| set(m.file_attributes()))
}

fn volume(p: &Path) -> Option<String> {
    let mut b = [0u16; 1024];
    unsafe { GetVolumePathNameW(&long(p), &mut b) }.ok()?;
    Some(short(Path::new(&crate::util::text(&b))).to_string_lossy().to_lowercase())
}
pub fn same_volume(a: &Path, b: &Path) -> bool {
    volume(a).is_some_and(|v| Some(v) == volume(b))
}
/// Bytes this user may still write there.
pub fn room(p: &Path) -> Option<u64> {
    let mut n = 0;
    unsafe { GetDiskFreeSpaceExW(&long(p), Some(&mut n), None, None) }.ok()?;
    Some(n)
}

/// What became of one thing: where it is in the bin, or why it is not there.
type Fate = Result<Option<PathBuf>>;

#[implement(IFileOperationProgressSink)]
struct Watcher {
    fates: Rc<RefCell<Vec<(String, Fate)>>>,
}
fn path_of(i: &IShellItem) -> Option<String> {
    unsafe { i.GetDisplayName(SIGDN_FILESYSPATH) }.ok().map(crate::util::take)
}
#[allow(non_snake_case)]
impl IFileOperationProgressSink_Impl for Watcher_Impl {
    fn StartOperations(&self) -> windows::core::Result<()> {
        Ok(())
    }
    fn FinishOperations(&self, _: HRESULT) -> windows::core::Result<()> {
        Ok(())
    }
    fn PreRenameItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> windows::core::Result<()> {
        Ok(())
    }
    fn PostRenameItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR, _: HRESULT, _: Ref<IShellItem>) -> windows::core::Result<()> {
        Ok(())
    }
    fn PreMoveItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR) -> windows::core::Result<()> {
        Ok(())
    }
    fn PostMoveItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR, _: HRESULT, _: Ref<IShellItem>) -> windows::core::Result<()> {
        Ok(())
    }
    fn PreCopyItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR) -> windows::core::Result<()> {
        Ok(())
    }
    fn PostCopyItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR, _: HRESULT, _: Ref<IShellItem>) -> windows::core::Result<()> {
        Ok(())
    }
    /// The last moment to say no: without this flag Windows is about to delete for good.
    fn PreDeleteItem(&self, flags: u32, _: Ref<IShellItem>) -> windows::core::Result<()> {
        if flags & TSF_DELETE_RECYCLE_IF_POSSIBLE.0 as u32 == 0 {
            return Err(COPYENGINE_E_RECYCLE_BIN_NOT_FOUND.into());
        }
        Ok(())
    }
    fn PostDeleteItem(&self, _: u32, item: Ref<IShellItem>, how: HRESULT, new: Ref<IShellItem>) -> windows::core::Result<()> {
        if let Some(p) = item.as_ref().and_then(path_of) {
            let fate = if how.is_err() { Err(number(how)) } else { Ok(new.as_ref().and_then(path_of).map(PathBuf::from)) };
            self.fates.borrow_mut().push((p.to_lowercase(), fate));
        }
        Ok(())
    }
    fn PreNewItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> windows::core::Result<()> {
        Ok(())
    }
    fn PostNewItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR, _: &PCWSTR, _: u32, _: HRESULT, _: Ref<IShellItem>) -> windows::core::Result<()> {
        Ok(())
    }
    fn UpdateProgress(&self, _: u32, _: u32) -> windows::core::Result<()> {
        Ok(())
    }
    fn ResetTimer(&self) -> windows::core::Result<()> {
        Ok(())
    }
    fn PauseTimer(&self) -> windows::core::Result<()> {
        Ok(())
    }
    fn ResumeTimer(&self) -> windows::core::Result<()> {
        Ok(())
    }
}
/// The number of Windows inside an error of the shell, which has numbers of its own as well.
fn number(h: HRESULT) -> Error {
    match h.0 as u32 {
        n if n >> 16 == 0x8007 => Error::from_raw_os_error((n & 0xffff) as i32),
        n if n == COPYENGINE_E_RECYCLE_BIN_NOT_FOUND.0 as u32 => ErrorKind::Unsupported.into(),
        // COPYENGINE_E_SHARING_VIOLATION_SRC and _DEST.
        0x8027_0027 | 0x8027_0028 => Error::from_raw_os_error(ERROR_SHARING_VIOLATION.0 as i32),
        // COPYENGINE_E_ACCESS_DENIED_SRC and _DEST.
        0x8027_0021 | 0x8027_0022 => ErrorKind::PermissionDenied.into(),
        _ => Error::other(windows::core::Error::from(h).message()),
    }
}

/// The path without shortened names such as `RUNNER~1`, which older programs still hand over.
pub fn whole_name(p: &Path) -> PathBuf {
    let from = HSTRING::from(p);
    let mut b = vec![0u16; 1024];
    let mut n = unsafe { GetLongPathNameW(&from, Some(&mut b)) } as usize;
    if n > b.len() {
        b.resize(n, 0);
        n = unsafe { GetLongPathNameW(&from, Some(&mut b)) } as usize;
    }
    if n == 0 || n > b.len() {
        return p.into();
    }
    PathBuf::from(String::from_utf16_lossy(&b[..n]))
}
/// Into the Recycle Bin. Where there is none, nothing happens and the answer is `Unsupported`.
pub fn recycle(items: &[PathBuf]) -> Vec<Fate> {
    // The shell wants a thread that nothing else has made plans with.
    let run = || unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
        let out = recycle_here(items);
        CoUninitialize();
        out
    };
    std::thread::scope(|s| s.spawn(run).join()).unwrap_or_else(|_| items.iter().map(|_| Err(ErrorKind::Other.into())).collect())
}
unsafe fn recycle_here(items: &[PathBuf]) -> Vec<Fate> {
    let fates: Rc<RefCell<Vec<(String, Fate)>>> = Default::default();
    let mut early: Vec<Option<Error>> = vec![];
    // Windows tells of them by their whole names. Afterwards there is nothing left to ask for one.
    let names: Vec<String> = items.iter().map(|p| short(&whole_name(p)).to_string_lossy().to_lowercase()).collect();
    let all = (|| -> windows::core::Result<()> {
        unsafe {
            let op: IFileOperation = note(|| "asking for the shell".into(), || CoCreateInstance(&FileOperation, None, CLSCTX_ALL))?;
            // Windows still asks if something is too large for the bin.
            op.SetOperationFlags(FOF_ALLOWUNDO | FOFX_RECYCLEONDELETE | FOF_NOCONFIRMATION | FOF_WANTNUKEWARNING | FOF_NOERRORUI | FOF_SILENT)?;
            let sink: IFileOperationProgressSink = Watcher { fates: fates.clone() }.into();
            let cookie = op.Advise(&sink)?;
            for p in items {
                let r = SHCreateItemFromParsingName::<_, _, IShellItem>(&short(p), None).and_then(|i| op.DeleteItem(&i, None));
                early.push(r.err().map(|e| number(e.code())));
            }
            let r = if early.iter().any(|e| e.is_none()) { note(|| "moving to the Recycle Bin".into(), || op.PerformOperations()) } else { Ok(()) };
            let _ = op.Unadvise(cookie);
            r
        }
    })();
    early.resize_with(items.len(), || None);
    let mut fates = fates.take();
    items
        .iter()
        .zip(early)
        .zip(names)
        .map(|((p, early), name)| {
            if let Some(e) = early {
                return Err(e);
            }
            let told = fates.iter().position(|f| f.0 == name).map(|i| fates.swap_remove(i).1);
            // What counts in the end is whether it is still there.
            let there = std::fs::symlink_metadata(p).is_ok();
            match told {
                Some(Err(e)) => Err(e),
                Some(ok) if !there => ok,
                None if !there => Ok(None),
                _ => Err(all.as_ref().err().map_or_else(|| Error::from(ErrorKind::PermissionDenied), |e| number(e.code()))),
            }
        })
        .collect()
}
/// Out of the Recycle Bin again. The bin keeps a note next to each thing, `$I…` for `$R…`, which goes with it.
pub fn restore(bin: &Path, to: &Path) -> Result<()> {
    rename(bin, to)?;
    let inside = bin.components().any(|c| c.as_os_str().eq_ignore_ascii_case("$Recycle.Bin"));
    if let Some(rest) = bin.file_name().and_then(|n| n.to_str()).and_then(|n| n.strip_prefix("$R")).filter(|_| inside) {
        let _ = std::fs::remove_file(bin.with_file_name(format!("$I{rest}")));
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DriveKind {
    Fixed,
    Removable,
    Network,
    Disc,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Drive {
    pub path: PathBuf,
    pub label: String,
    pub kind: DriveKind,
    pub free: u64,
    pub size: u64,
}
/// The disks with a letter. Slow when one of them is asleep or far away.
pub fn drives() -> Vec<Drive> {
    let bits = unsafe { GetLogicalDrives() };
    (0..26u8)
        .filter(|i| bits >> i & 1 == 1)
        .filter_map(|i| {
            let path = PathBuf::from(format!("{}:\\", (b'A' + i) as char));
            let root = HSTRING::from(path.as_os_str());
            // The numbers of GetDriveTypeW.
            let kind = match unsafe { GetDriveTypeW(&root) } {
                2 => DriveKind::Removable,
                3 | 6 => DriveKind::Fixed,
                4 => DriveKind::Network,
                5 => DriveKind::Disc,
                _ => return None,
            };
            let (mut name, mut free, mut size) = ([0u16; 261], 0, 0);
            unsafe {
                // An empty reader has neither.
                GetDiskFreeSpaceExW(&root, Some(&mut free), Some(&mut size), None).ok().or(if kind == DriveKind::Network { Some(()) } else { None })?;
                let _ = GetVolumeInformationW(&root, Some(&mut name), None, None, None, None);
            }
            Some(Drive { path, label: crate::util::text(&name), kind, free, size })
        })
        .collect()
}
/// Where the user's own folders are; they can be moved, and OneDrive does so.
pub fn known(id: &windows::core::GUID) -> Option<PathBuf> {
    let p: PWSTR = unsafe { SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None) }.ok()?;
    Some(PathBuf::from(crate::util::take(p))).filter(|p| p.is_dir())
}
/// Home, Desktop, Documents, Downloads, Pictures, Music and Videos, as far as they are there.
pub fn own_folders() -> [Option<PathBuf>; 7] {
    [&FOLDERID_Profile, &FOLDERID_Desktop, &FOLDERID_Documents, &FOLDERID_Downloads, &FOLDERID_Pictures, &FOLDERID_Music, &FOLDERID_Videos].map(known)
}
/// Only a path on a drive or a share can be shown as files.
pub fn is_place(p: &Path) -> bool {
    matches!(p.components().next(), Some(std::path::Component::Prefix(x)) if matches!(x.kind(), Prefix::Disk(_) | Prefix::UNC(..) | Prefix::VerbatimDisk(_) | Prefix::VerbatimUNC(..)))
}

/// Tells when something in a folder has changed, for as long as it is kept.
pub struct Watch(isize);
impl Watch {
    /// `on` runs on a thread of its own, which sleeps until there is something to tell.
    pub fn new(folder: &Path, on: impl Fn() + Send + 'static) -> Result<Watch> {
        use windows::Win32::System::Threading::*;
        unsafe {
            let what = FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_DIR_NAME | FILE_NOTIFY_CHANGE_SIZE | FILE_NOTIFY_CHANGE_LAST_WRITE | FILE_NOTIFY_CHANGE_ATTRIBUTES;
            let change = FindFirstChangeNotificationW(&long(folder), false, what).map_err(|_| Error::last_os_error())?.0 as isize;
            let Ok(stop) = CreateEventW(None, true, false, None) else {
                let _ = FindCloseChangeNotification(HANDLE(change as _));
                return Err(Error::last_os_error());
            };
            let stop = stop.0 as isize;
            crate::util::thread("folder", move || {
                let (change, stop) = (HANDLE(change as _), HANDLE(stop as _));
                while WaitForMultipleObjects(&[stop, change], false, INFINITE).0 == WAIT_OBJECT_0.0 + 1 {
                    on();
                    if FindNextChangeNotification(change).is_err() {
                        break;
                    }
                }
                let _ = FindCloseChangeNotification(change);
                // Whoever keeps the watch may still want to end it.
                WaitForSingleObject(stop, INFINITE);
                let _ = CloseHandle(stop);
            });
            Ok(Watch(stop))
        }
    }
}
impl Drop for Watch {
    fn drop(&mut self) {
        let _ = unsafe { windows::Win32::System::Threading::SetEvent(HANDLE(self.0 as _)) };
    }
}
/// A drive that can be pulled out. Watching a folder on it would keep Windows from letting go of it.
pub fn leaves(p: &Path) -> bool {
    volume(p).is_none_or(|v| unsafe { GetDriveTypeW(&HSTRING::from(v)) } != 3)
}

/// Icons and previews come from parts of the shell that want a thread like this one.
pub fn shell_thread(name: &str, f: impl FnOnce() + Send + 'static) {
    crate::util::thread(name, move || unsafe {
        // The thread began as another kind.
        CoUninitialize();
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
        f();
        CoUninitialize();
    });
}

fn shell_items(items: &[PathBuf]) -> windows::core::Result<IShellItemArray> {
    unsafe {
        let ids: Vec<_> = items.iter().map(|p| ILCreateFromPathW(&short(p))).collect();
        let refs: Vec<*const Common::ITEMIDLIST> = ids.iter().map(|i| *i as *const _).collect();
        let r = if refs.iter().any(|r| r.is_null()) { Err(E_FAIL.into()) } else { SHCreateShellItemArrayFromIDLists(&refs) };
        ids.iter().for_each(|i| ILFree(Some(*i)));
        r
    }
}
/// Hand the files to the mouse, for other programs. Comes back when they were let go.
pub fn drag(window: isize, items: &[PathBuf]) -> windows::core::Result<()> {
    use windows::Win32::System::Ole::*;
    unsafe {
        let data: IDataObject = shell_items(items)?.BindToHandler(None, &BHID_DataObject)?;
        // Nobody may take the files away: a program that wants to move them gets a copy.
        SHDoDragDrop(Some(crate::util::hwnd(window)), &data, None, DROPEFFECT_COPY | DROPEFFECT_LINK).map(|_| ())
    }
}

/// The menu Windows and other programs have for these files, at a point of the screen.
pub fn windows_menu(window: isize, items: &[PathBuf], at: (i32, i32)) -> windows::core::Result<()> {
    use windows::Win32::UI::WindowsAndMessaging::*;
    const FIRST: u32 = 1;
    unsafe {
        let h = crate::util::hwnd(window);
        let menu: IContextMenu = shell_items(items)?.BindToHandler(None, &BHID_SFUIObject)?;
        let m = CreatePopupMenu()?;
        menu.QueryContextMenu(m, 0, FIRST, 0x7fff, CMF_NORMAL | CMF_EXPLORE).ok()?;
        // Submenus such as "Send to" are filled when they open, by messages that arrive at our window.
        let more: Box<Option<IContextMenu2>> = Box::new(windows::core::Interface::cast(&menu).ok());
        let more = Box::into_raw(more);
        let _ = SetWindowSubclass(h, Some(menu_messages), 77, more as usize);
        let chosen = TrackPopupMenuEx(m, (TPM_RETURNCMD | TPM_RIGHTBUTTON).0, at.0, at.1, h, None).0 as u32;
        let _ = RemoveWindowSubclass(h, Some(menu_messages), 77);
        drop(Box::from_raw(more));
        let r = if chosen >= FIRST {
            let verb = windows::core::PCSTR((chosen - FIRST) as usize as *const u8);
            let i = CMINVOKECOMMANDINFO { cbSize: size_of::<CMINVOKECOMMANDINFO>() as u32, hwnd: h, lpVerb: verb, nShow: SW_SHOWNORMAL.0, ..Default::default() };
            menu.InvokeCommand(&i)
        } else {
            Ok(())
        };
        let _ = DestroyMenu(m);
        r
    }
}
unsafe extern "system" fn menu_messages(h: HWND, m: u32, w: WPARAM, l: LPARAM, _: usize, more: usize) -> LRESULT {
    use windows::Win32::UI::WindowsAndMessaging::*;
    unsafe {
        if matches!(m, WM_INITMENUPOPUP | WM_DRAWITEM | WM_MEASUREITEM) {
            if let Some(c) = &*(more as *const Option<IContextMenu2>) {
                if c.HandleMenuMsg(m, w, l).is_ok() {
                    return LRESULT(0);
                }
            }
        }
        DefSubclassProc(h, m, w, l)
    }
}
/// The window of Windows with everything about a file.
pub fn properties(window: isize, p: &Path) -> bool {
    unsafe { SHObjectProperties(Some(crate::util::hwnd(window)), SHOP_FILEPATH, &short(p), None) }.as_bool()
}

/// The icon Windows gives to a folder or to files with this ending. No file is touched.
pub fn kind_icon(name: &str, folder: bool) -> Option<crate::image::Pixels> {
    unsafe {
        let mut i = SHFILEINFOW::default();
        let a = if folder { FILE_ATTRIBUTE_DIRECTORY } else { FILE_ATTRIBUTE_NORMAL };
        let n = SHGetFileInfoW(&HSTRING::from(name), a, Some(&mut i), size_of::<SHFILEINFOW>() as u32, SHGFI_ICON | SHGFI_LARGEICON | SHGFI_USEFILEATTRIBUTES);
        if n == 0 || i.hIcon.is_invalid() {
            return None;
        }
        let p = crate::image::from_hicon(i.hIcon);
        let _ = windows::Win32::UI::WindowsAndMessaging::DestroyIcon(i.hIcon);
        p
    }
}
/// `Text Document`, in the language of Windows.
pub fn kind_name(name: &str, folder: bool) -> String {
    unsafe {
        let mut i = SHFILEINFOW::default();
        let a = if folder { FILE_ATTRIBUTE_DIRECTORY } else { FILE_ATTRIBUTE_NORMAL };
        SHGetFileInfoW(&HSTRING::from(name), a, Some(&mut i), size_of::<SHFILEINFOW>() as u32, SHGFI_TYPENAME | SHGFI_USEFILEATTRIBUTES);
        crate::util::text(&i.szTypeName)
    }
}
/// Tell every program that what opens a kind of file or folder is another one now.
pub fn kinds_changed() {
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) }
}
/// A moment as Windows is set to write it: the time today, else the date with the time.
pub fn when(secs: i64) -> String {
    use windows::Win32::Globalization::*;
    use windows::Win32::System::Time::FileTimeToSystemTime;
    let local = crate::util::to_local(secs);
    let ticks = ((local + 11_644_473_600).max(0) as u64) * 10_000_000;
    let f = FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 };
    let mut t = SYSTEMTIME::default();
    let (mut day, mut time) = ([0u16; 80], [0u16; 80]);
    unsafe {
        if FileTimeToSystemTime(&f, &mut t).is_err() {
            return String::new();
        }
        GetDateFormatEx(PCWSTR::null(), DATE_SHORTDATE, Some(&t), PCWSTR::null(), Some(&mut day), PCWSTR::null());
        GetTimeFormatEx(PCWSTR::null(), TIME_NOSECONDS, Some(&t), PCWSTR::null(), Some(&mut time));
    }
    let (day, time) = (crate::util::text(&day), crate::util::text(&time));
    if local.div_euclid(86_400) == crate::util::local_now().div_euclid(86_400) {
        time
    } else {
        format!("{day}  {time}")
    }
}
/// The question of Windows which program should open a file.
pub fn open_with(p: &Path) {
    let i = OPENASINFO { pcszFile: PCWSTR::null(), pcszClass: PCWSTR::null(), oaifInFlags: OAIF_ALLOW_REGISTRATION | OAIF_EXEC };
    let path = short(p);
    let _ = unsafe { SHOpenWithDialog(None, &OPENASINFO { pcszFile: PCWSTR(path.as_ptr()), ..i }) };
}
