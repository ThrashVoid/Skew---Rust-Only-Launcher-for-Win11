//! Music on the touchpad while a key is held: VoidPad, built in. Its own app goes first: while that
//! runs, nothing happens here.
//!
//! VoidPad listens on one thread, which only wakes up for the touchpad and for the key. It presses
//! nothing by itself and hears of the keys from our hook.
use crate::Post;
use skew_core::config::{HoldKey, Listen, Swipe, Tap, VoidPad};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::*};
use std::sync::RwLock;
use voidpad_core::settings::{SwipeAction, TapAction};
use voidpad_core::{Event, Listener, Options, Role, Settings};
use windows::core::w;
use windows::Win32::UI::WindowsAndMessaging::*;

pub use voidpad_core::{Action, Gesture, KeyEvent, PadFrame};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pad {
    Fired {
        gesture: Gesture,
        action: Action,
        /// For the volume: by how many hundredths.
        steps: u32,
    },
    /// The key went down or up.
    Held(bool),
    /// Gestures count here now, or in another program.
    Active(bool),
    Touchpad(bool),
    /// `fingers` has something new. Only while somebody watches.
    Fingers,
}

static LISTENER: RwLock<Option<Listener>> = RwLock::new(None);
static ON: AtomicBool = AtomicBool::new(false);
static WATCHED: AtomicBool = AtomicBool::new(false);

/// Is there a touchpad that tells where the fingers are?
pub fn present() -> bool {
    voidpad_core::touchpad_present()
}

/// Our settings and VoidPad's, side by side.
const KEYS: [(HoldKey, voidpad_core::HoldKey); 6] = [
    (HoldKey::CapsLock, voidpad_core::HoldKey::CapsLock),
    (HoldKey::RightCtrl, voidpad_core::HoldKey::RightCtrl),
    (HoldKey::RightAlt, voidpad_core::HoldKey::RightAlt),
    (HoldKey::RightShift, voidpad_core::HoldKey::RightShift),
    (HoldKey::LeftCtrl, voidpad_core::HoldKey::LeftCtrl),
    (HoldKey::LeftAlt, voidpad_core::HoldKey::LeftAlt),
];
const SWIPES: [(Swipe, SwipeAction); 3] = [(Swipe::Tracks, SwipeAction::Tracks), (Swipe::Volume, SwipeAction::Volume), (Swipe::Nothing, SwipeAction::Nothing)];
const TAPS: [(Tap, TapAction); 5] =
    [(Tap::PlayPause, TapAction::PlayPause), (Tap::Mute, TapAction::Mute), (Tap::Next, TapAction::Next), (Tap::Previous, TapAction::Previous), (Tap::Nothing, TapAction::Nothing)];

fn there<A: Copy + PartialEq, B: Copy>(all: &[(A, B)], a: A) -> B {
    all.iter().find(|p| p.0 == a).unwrap_or(&all[0]).1
}
fn back<A: Copy, B: Copy + PartialEq>(all: &[(A, B)], b: B) -> A {
    all.iter().find(|p| p.1 == b).unwrap_or(&all[0]).0
}

fn settings(c: &VoidPad) -> Settings {
    Settings {
        enabled: true,
        hold_key: there(&KEYS, c.key),
        sensitivity: c.sensitivity,
        swipe_x: there(&SWIPES, c.sideways),
        swipe_y: there(&SWIPES, c.upright),
        tap: there(&TAPS, c.tap),
        two_finger_tap: there(&TAPS, c.two_fingers),
        swap_tracks: c.swap_tracks,
        freeze_pointer: c.freeze_pointer,
        ..Settings::default()
    }
}
fn ours(s: &Settings) -> VoidPad {
    VoidPad {
        // Who has the app wants the gestures, with or without a touchpad.
        listen: if s.enabled { Listen::On } else { Listen::Off },
        key: back(&KEYS, s.hold_key),
        sensitivity: s.sensitivity,
        sideways: back(&SWIPES, s.swipe_x),
        upright: back(&SWIPES, s.swipe_y),
        tap: back(&TAPS, s.tap),
        two_fingers: back(&TAPS, s.two_finger_tap),
        swap_tracks: s.swap_tracks,
        freeze_pointer: s.freeze_pointer,
        feedback: s.show_feedback,
        looked: true,
    }
}

/// What a gesture does with these settings.
pub fn does(c: &VoidPad, g: Gesture) -> Option<Action> {
    g.action(&settings(c))
}

fn app_file() -> Option<PathBuf> {
    std::env::var_os("APPDATA").filter(|p| !p.is_empty()).map(|p| PathBuf::from(p).join("VoidPad").join("settings.ini"))
}
/// The settings of the VoidPad app, if it was ever used here.
pub fn from_app() -> Option<VoidPad> {
    let b = std::fs::read(app_file()?).ok()?;
    Some(ours(&Settings::parse(&String::from_utf8_lossy(&b))))
}
/// What to begin with where the app never was. Screen readers use Caps Lock themselves.
pub fn fresh(c: &VoidPad) -> VoidPad {
    let mut on = windows::core::BOOL(0);
    let reader = unsafe { SystemParametersInfoW(SPI_GETSCREENREADER, 0, Some(&mut on as *mut _ as _), Default::default()) }.is_ok() && on.as_bool();
    let key = if reader && c.key == HoldKey::CapsLock { HoldKey::RightCtrl } else { c.key };
    VoidPad { key, looked: true, ..c.clone() }
}

fn app_window() -> Option<windows::Win32::Foundation::HWND> {
    unsafe { FindWindowW(w!("VoidPadMain"), None) }.ok().filter(|h| !h.is_invalid())
}
pub fn app_running() -> bool {
    app_window().is_some()
}
/// Ask the app to end, the way its own menu does. Its settings are saved already.
pub fn quit_app() {
    let Some(exe) = app_window().and_then(|h| crate::util::process_path(crate::wins::pid(h))) else { return };
    crate::util::run(&exe, "--quit", false);
}

/// Listen with these settings, also when it does already.
pub fn start(cfg: &VoidPad, post: impl FnOnce() -> Post<Pad>) {
    let settings = settings(cfg);
    if let Some(l) = LISTENER.read().unwrap_or_else(|e| e.into_inner()).as_ref() {
        return l.configure(settings);
    }
    let post = post();
    let options = Options { act: false, keyboard_hook: false, ..Options::new(Role::Extension, settings) };
    let l = voidpad_core::start(options, move |e| {
        post(match e {
            Event::Fired { gesture, action, steps, .. } => Pad::Fired { gesture, action, steps },
            Event::Hold(on) => Pad::Held(on),
            Event::Active(on) => Pad::Active(on),
            Event::Touchpad(on) => Pad::Touchpad(on),
            Event::Fingers => Pad::Fingers,
            Event::Listening(_) => return,
        });
    });
    if let Some(l) = &l {
        l.watch(WATCHED.load(Acquire));
    }
    ON.store(l.is_some(), Release);
    *LISTENER.write().unwrap_or_else(|e| e.into_inner()) = l;
}

pub fn stop() {
    ON.store(false, Release);
    // Dropped after the lock is free, because the hook may be asking.
    let l = LISTENER.write().unwrap_or_else(|e| e.into_inner()).take();
    drop(l);
}

/// Tell of every movement on the touchpad, because somebody looks at it. Costs nothing while it is off.
pub fn watch(on: bool) {
    if WATCHED.swap(on, AcqRel) != on {
        if let Some(l) = LISTENER.read().unwrap_or_else(|e| e.into_inner()).as_ref() {
            l.watch(on);
        }
    }
}
/// Where the fingers are, once for each time something moved.
pub fn fingers() -> Option<PadFrame> {
    LISTENER.read().unwrap_or_else(|e| e.into_inner()).as_ref()?.fingers()
}

/// For the keyboard hook. True: keep this key from everybody else.
pub fn key(k: KeyEvent) -> bool {
    // VoidPad may send Caps Lock again, and that comes by here while the first call still waits. So never wait for the lock.
    ON.load(Acquire) && LISTENER.try_read().is_ok_and(|l| l.as_ref().is_some_and(|l| l.key(k)))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_settings_of_the_app_come_over_whole() {
        let ini = "enabled=1\nhold_key=lalt\nsensitivity=9\nswipe_left_right=volume\nswipe_up_down=nothing\ntap=next\ntwo_finger_tap=previous\nreverse_swipe=1\nfreeze_pointer=0\nshow_feedback=0\n";
        let theirs = Settings::parse(ini);
        let c = ours(&theirs);
        assert_eq!((c.listen, c.key, c.sensitivity), (Listen::On, HoldKey::LeftAlt, 9));
        assert!(!c.feedback && c.looked);
        // And back again, apart from what only the app has.
        assert_eq!(settings(&c), Settings { show_feedback: true, ..theirs });
        assert_eq!(ours(&Settings::parse("enabled=0")).listen, Listen::Off);
        assert_eq!(ours(&Settings::default()), VoidPad { listen: Listen::On, looked: true, ..Default::default() });
    }
    #[test]
    fn every_choice_has_its_counterpart() {
        for (a, b) in KEYS {
            assert_eq!((there(&KEYS, a), back(&KEYS, b)), (b, a));
        }
        for (a, b) in SWIPES {
            assert_eq!((there(&SWIPES, a), back(&SWIPES, b)), (b, a));
        }
        for (a, b) in TAPS {
            assert_eq!((there(&TAPS, a), back(&TAPS, b)), (b, a));
        }
        assert_eq!((KEYS.len(), SWIPES.len(), TAPS.len()), (HoldKey::ALL.len(), Swipe::ALL.len(), Tap::ALL.len()));
    }
}
