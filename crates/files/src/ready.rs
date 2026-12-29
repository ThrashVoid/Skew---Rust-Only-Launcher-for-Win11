//! The file explorer kept ready: while folders open in Skew, one copy of it waits without a window. A folder is then there at
//! once, and the windows of File Explorer that other programs open by name are taken over.
use crate::takeover;
use skew_platform::wins;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;
use windows::Win32::System::Threading::CREATE_NO_WINDOW;

/// The first one that can wait. One from before would open a window.
const SINCE: [u32; 3] = [0, 1, 5];

pub(crate) fn exe() -> Option<PathBuf> {
    std::env::current_exe().ok().map(|e| e.with_file_name("skewfiles.exe")).filter(|e| e.is_file())
}
/// Start it, or let it go when the switch is off. It ends by itself when this process does, and windows that are open stay.
/// Takes a moment, so not for the thread of the interface.
pub fn ready() {
    let Some(exe) = exe() else { return };
    let said = Command::new(&exe).arg("--version").creation_flags(CREATE_NO_WINDOW.0).output();
    if !said.is_ok_and(|o| can_wait(&String::from_utf8_lossy(&o.stdout))) {
        return;
    }
    let whom = if takeover::on() { std::process::id() } else { 0 };
    wins::let_forward();
    // The folder it starts in would stay locked for as long as it runs.
    let _ = Command::new(&exe).args(["--stay", &whom.to_string()]).current_dir(exe.with_file_name("")).spawn();
}
/// `Skew Files 0.1.5`
fn can_wait(said: &str) -> bool {
    let v: Vec<u32> = said.split_whitespace().last().unwrap_or("").split('.').map_while(|n| n.parse().ok()).collect();
    v.len() == 3 && v[..] >= SINCE[..]
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_one_that_knows_how_is_asked_to_wait() {
        for (said, can) in [("Skew Files 0.1.4\r\n", false), ("Skew Files 0.1.5\r\n", true), ("Skew Files 0.2.0", true), ("Skew Files 1.0.0", true), ("", false), ("Skew Files", false), ("5.6", false)]
        {
            assert_eq!(super::can_wait(said), can, "{said}");
        }
    }
}
