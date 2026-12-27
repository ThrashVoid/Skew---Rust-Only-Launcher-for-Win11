//! Music on the touchpad while a key is held: VoidPad, built in. Its own app goes first: while that
//! runs, nothing happens here.
//!
//! VoidPad listens on one thread, which only wakes up for the touchpad and for the key. It presses
//! nothing by itself and hears of the keys from our hook.
use crate::Post;
use skew_core::config::{HoldKey, Laptop, Reach};
use std::sync::atomic::{AtomicBool, Ordering::*};
use std::sync::RwLock;
use voidpad_core::{Action, Event, Listener, Options, Role, Settings};

pub use voidpad_core::KeyEvent;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pad {
    Previous,
    Next,
    Toggle,
    Mute,
    /// Change by hundredths.
    Volume(i32),
}

static LISTENER: RwLock<Option<Listener>> = RwLock::new(None);
static ON: AtomicBool = AtomicBool::new(false);

/// Is there a touchpad that tells where the fingers are?
pub fn present() -> bool {
    voidpad_core::touchpad_present()
}

fn settings(cfg: &Laptop) -> Settings {
    Settings {
        hold_key: match cfg.key {
            HoldKey::CapsLock => voidpad_core::HoldKey::CapsLock,
            HoldKey::RightCtrl => voidpad_core::HoldKey::RightCtrl,
            HoldKey::RightAlt => voidpad_core::HoldKey::RightAlt,
        },
        sensitivity: match cfg.swipe {
            Reach::Short => 8,
            Reach::Normal => 5,
            Reach::Long => 2,
        },
        ..Settings::default()
    }
}

/// Listen with these settings, also when it does already.
pub fn start(cfg: &Laptop, post: impl FnOnce() -> Post<Pad>) {
    let settings = settings(cfg);
    if let Some(l) = LISTENER.read().unwrap_or_else(|e| e.into_inner()).as_ref() {
        return l.configure(settings);
    }
    let post = post();
    let options = Options { act: false, keyboard_hook: false, ..Options::new(Role::Extension, settings) };
    let l = voidpad_core::start(options, move |e| {
        if let Event::Fired { action, steps, .. } = e {
            post(match action {
                Action::Previous => Pad::Previous,
                Action::Next => Pad::Next,
                Action::PlayPause => Pad::Toggle,
                Action::Mute => Pad::Mute,
                Action::VolumeUp => Pad::Volume(steps as i32),
                Action::VolumeDown => Pad::Volume(-(steps as i32)),
            });
        }
    });
    ON.store(l.is_some(), Release);
    *LISTENER.write().unwrap_or_else(|e| e.into_inner()) = l;
}

pub fn stop() {
    ON.store(false, Release);
    // Dropped after the lock is free, because the hook may be asking.
    let l = LISTENER.write().unwrap_or_else(|e| e.into_inner()).take();
    drop(l);
}

/// For the keyboard hook. True: keep this key from everybody else.
pub fn key(k: KeyEvent) -> bool {
    // VoidPad may send Caps Lock again, and that comes by here while the first call still waits. So never wait for the lock.
    ON.load(Acquire) && LISTENER.try_read().is_ok_and(|l| l.as_ref().is_some_and(|l| l.key(k)))
}
