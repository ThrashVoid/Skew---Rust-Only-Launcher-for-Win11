use skew_platform::slow::note;
use std::sync::Once;
use std::time::Duration;
use windows::core::HSTRING;
use windows::Win32::Foundation::FreeLibrary;
use windows::Win32::System::LibraryLoader::*;

/// What Windows loads for a video, those first that others need.
const ALL: [&str; 16] = [
    "bcrypt",
    "XmlLite",
    "WinTypes",
    "DEVOBJ",
    "PROPSYS",
    "MMDevAPI",
    "twinapi.appcore",
    "Windows.Media.Devices",
    "Windows.Media.MediaControl",
    "mfplat",
    "mfreadwrite",
    "MFCORE",
    "MFMediaEngine",
    "Windows.Media.Playback.ProxyStub",
    "Windows.Media.Playback.MediaPlayer",
    "Windows.Media",
];

pub fn warm() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let how = std::env::var("SKEW_WARM").unwrap_or_default();
        let name = |n: &str| HSTRING::from(format!("{n}.dll"));
        unsafe {
            match how.as_str() {
                "map" => {
                    for n in ALL {
                        let m = note(|| format!("mapping {n}"), || LoadLibraryExW(&name(n), None, LOAD_LIBRARY_AS_IMAGE_RESOURCE | LOAD_LIBRARY_AS_DATAFILE | LOAD_LIBRARY_SEARCH_SYSTEM32));
                        if let Ok(m) = m {
                            let _ = FreeLibrary(m);
                        }
                    }
                }
                "one" => {
                    for n in ALL {
                        let _ = note(|| format!("loading {n}"), || LoadLibraryExW(&name(n), None, LOAD_LIBRARY_SEARCH_SYSTEM32));
                        std::thread::sleep(Duration::from_millis(20));
                    }
                }
                "later" => std::thread::sleep(Duration::from_millis(1000)),
                _ => {}
            }
        }
    });
}
