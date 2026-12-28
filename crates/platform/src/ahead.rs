//! The parts of Windows a window is drawn with, read from the disk before they are needed.
use crate::slow::note;
use windows::core::{w, PCWSTR};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{PrefetchVirtualMemory, WIN32_MEMORY_RANGE_ENTRY};
use windows::Win32::System::ProcessStatus::{GetModuleInformation, MODULEINFO};
use windows::Win32::System::Threading::GetCurrentProcess;

const ALL: [PCWSTR; 9] = [w!("d2d1"), w!("dwrite"), w!("dcomp"), w!("d3d11"), w!("d3d10warp"), w!("dxgi"), w!("coremessaging"), w!("windows.ui"), w!("textinputframework")];

/// The signs come first: a window may show the first of them long after its first picture.
const FONTS: [&str; 2] = ["SegoeIcons.ttf", "SegUIVar.ttf"];

/// Windows reads a library or a font page by page, where it is used for the first time. While something else keeps the
/// disk busy that one page can take seconds, in the middle of drawing. This asks for all of them at once. They are then in
/// the memory that all programs share and that Windows can have back at any time, so it does not count as ours.
pub fn read() {
    crate::util::thread("fonts", || FONTS.iter().for_each(|f| font(f)));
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
    });
}

/// Through the cache of the disk, where the page is found when somebody draws a letter.
fn font(name: &str) {
    let Some(windows) = std::env::var_os("SystemRoot") else { return };
    let file = std::path::Path::new(&windows).join("Fonts").join(name);
    let _ = note(|| format!("reading {name} ahead"), || std::io::copy(&mut std::fs::File::open(file)?, &mut std::io::sink()));
}
