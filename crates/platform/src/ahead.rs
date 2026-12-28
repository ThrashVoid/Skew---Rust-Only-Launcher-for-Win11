//! The parts of Windows a window is drawn with, read from the disk before they are needed.
use crate::slow::note;
use windows::core::{w, PCWSTR};
use windows::Win32::System::Diagnostics::Debug::ReadProcessMemory;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{PrefetchVirtualMemory, WIN32_MEMORY_RANGE_ENTRY};
use windows::Win32::System::ProcessStatus::{GetModuleInformation, MODULEINFO};
use windows::Win32::System::Threading::GetCurrentProcess;

const ALL: [PCWSTR; 9] = [w!("d2d1"), w!("dwrite"), w!("dcomp"), w!("d3d11"), w!("d3d10warp"), w!("dxgi"), w!("coremessaging"), w!("windows.ui"), w!("textinputframework")];

/// Windows reads a library page by page, where it is used for the first time. While something else keeps the disk busy that
/// one page can take seconds, in the middle of drawing. This asks for all of them at once, and then looks at each, so that
/// it is not only in memory but ours already. All programs share that memory, and Windows can have it back.
pub fn read() {
    crate::util::thread("ahead", || unsafe {
        let me = GetCurrentProcess();
        let mut all = vec![];
        for n in ALL {
            let mut i = MODULEINFO::default();
            if GetModuleHandleW(n).and_then(|m| GetModuleInformation(me, m, &mut i, size_of::<MODULEINFO>() as u32)).is_ok() {
                all.push(WIN32_MEMORY_RANGE_ENTRY { VirtualAddress: i.lpBaseOfDll, NumberOfBytes: i.SizeOfImage as usize });
            }
        }
        if !all.is_empty() {
            let _ = note(|| "reading ahead".into(), || PrefetchVirtualMemory(me, &all, 0));
        }
        // Asked for politely, so that a page that is not there is no crash.
        let touch = |at: usize| {
            let mut b = 0u8;
            let _ = ReadProcessMemory(me, at as _, &raw mut b as _, 1, None);
        };
        let few = std::env::var("SKEW_TOUCH").map_or(2, |v| v.parse().unwrap_or(2));
        for l in all.iter().take(few) {
            note(|| "looking at it".into(), || (0..l.NumberOfBytes).step_by(4096).for_each(|n| touch(l.VirtualAddress as usize + n)));
        }
    });
}
