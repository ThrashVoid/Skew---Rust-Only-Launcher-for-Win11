//! The parts of Windows a window is drawn with, read from the disk before they are needed.
use skew_platform::slow::note;
use windows::core::{w, PCWSTR};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{PrefetchVirtualMemory, WIN32_MEMORY_RANGE_ENTRY};
use windows::Win32::System::ProcessStatus::{GetModuleInformation, MODULEINFO};
use windows::Win32::System::Threading::GetCurrentProcess;

const ALL: [PCWSTR; 9] = [w!("d2d1"), w!("dcomp"), w!("d3d11"), w!("d3d10warp"), w!("dxgi"), w!("dwrite"), w!("coremessaging"), w!("windows.ui"), w!("textinputframework")];

/// Windows reads a library page by page, where it is used for the first time. While something else keeps the disk busy that
/// one page can take seconds, in the middle of drawing. This asks for all of them at once; they lie in memory that anybody
/// can have back, and nothing waits for them.
pub fn read() {
    skew_platform::util::thread("ahead", || unsafe {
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
    });
}
