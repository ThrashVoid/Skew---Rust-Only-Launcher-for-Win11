//! Skew without Explorer, seen from the dock: when Explorer may leave, what the dock does in its place, and when it comes back.
//! How that works is in `platform/alone.rs`, and the desktop that is painted instead in the crate `ground`.
use crate::app::{App, Tick};
use crate::jobs::Msg;
use crate::views::topic;
use skew_platform::alone::{self, No};
use skew_platform::{keys, media, util};
use std::sync::atomic::Ordering::Relaxed;
use std::time::Duration;

/// How long until the next look, in milliseconds, while folders are open or a game runs.
const AGAIN: u64 = 30_000;
/// The shell hook, when nobody else wanted a key such as “next song”.
pub const COMMAND: u32 = 12;

impl App {
    fn without_explorer(&self) -> bool {
        let g = &self.st.cfg.general;
        !self.run.trial && g.without_explorer && g.replace_taskbar
    }
    /// At the start, and when the settings have changed.
    pub fn explorer_or_not(&mut self) {
        if self.run.trial {
            return;
        }
        self.cancel(Tick::Alone);
        if !self.without_explorer() {
            self.bring_explorer();
        } else if alone::on() {
            // The copy before us had come that far.
            self.alone_now();
        } else {
            self.after(Tick::Alone, 1000);
        }
    }
    /// Ask Explorer to leave, if this is a good moment.
    pub fn leave_explorer(&mut self) {
        if !self.without_explorer() || self.st.alone {
            return;
        }
        if self.game {
            return self.after(Tick::Alone, AGAIN);
        }
        let link = self.link.clone();
        util::thread("alone", move || link.send(Msg::Alone(alone::leave())));
    }
    pub fn left(&mut self, r: Result<(), No>) {
        match r {
            Ok(()) if self.without_explorer() => self.alone_now(),
            // It was turned off in the meantime.
            Ok(()) => self.bring_explorer(),
            Err(No::Young(secs)) => self.after(Tick::Alone, secs * 1000 + 500),
            Err(No::Folders) => self.after(Tick::Alone, AGAIN),
            // Everything stays as it is until the next start.
            Err(No::Runtime | No::Rights | No::Explorer) => {}
        }
    }
    fn alone_now(&mut self) {
        self.st.alone = true;
        self.dirty |= topic::VIEW;
        self.take_keys();
        self.reserve_again();
        // What paints the desktop, and is the second one to bring Explorer back. It ends by itself when there is a taskbar.
        util::thread("ground", || {
            for _ in 0..5 {
                let me = std::process::id().to_string();
                let _ = std::env::current_exe().and_then(|exe| std::process::Command::new(exe).args(["--ground", &me]).status());
                if !alone::on() {
                    return;
                }
                std::thread::sleep(Duration::from_secs(1));
            }
        });
    }
    /// The taskbar is there again, whoever has seen to it. It may stay until the next start: somebody may have wanted it.
    pub fn explorer_is_back(&mut self) {
        if std::mem::take(&mut self.st.alone) {
            self.dirty |= topic::VIEW;
            self.take_keys();
        }
    }
    pub fn bring_explorer(&mut self) {
        if alone::owed() {
            util::thread("alone", || _ = alone::back());
        }
    }
    /// Keys for the player, which Explorer passes on otherwise.
    pub fn command(&mut self, of: isize) {
        if !keys::ALONE.load(Relaxed) {
            return;
        }
        let c = match of >> 16 & 0xfff {
            11 => media::Cmd::Next,
            12 => media::Cmd::Prev,
            14 | 46 | 47 => media::Cmd::Toggle,
            _ => return,
        };
        let _ = self.to.media.send(c);
    }
}
