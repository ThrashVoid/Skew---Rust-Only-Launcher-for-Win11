//! VoidPad's page in the settings. A picture of the touchpad stays on top: every side says what it does and
//! can be changed there, and while the key is held the fingers show on it. The rest is a list as on other pages.
use crate::state::*;
use crate::ui::*;
use skew_core::config::{HoldKey, Swipe, Tap};
use skew_core::i18n::tr;
use skew_core::{rect, Rect};
use skew_platform::pad::{does, Action, Gesture};

const PAD_H: f32 = 208.0;
/// The picture, a line about how things are, and the space below.
pub const TOP: f32 = PAD_H + 42.0;
pub const RADIUS: f32 = 22.0;
pub const CELL: f32 = 14.0;
/// How large a finger is.
pub const FINGER: f32 = 30.0;

/// Where a gesture stands on the picture.
pub fn cell(pad: Rect, g: Gesture) -> Rect {
    let a = pad.inset(12.0, 12.0);
    let w = (a.w - 3.0 * 8.0) / 4.0;
    let column = |i: f32, h: f32| rect(a.x + i * (w + 8.0), a.cy() - h / 2.0, w, h);
    let middle = |y: f32| rect(a.cx() - w / 2.0, y, w, 46.0);
    match g {
        Gesture::SwipeLeft => column(0.0, 76.0),
        Gesture::Tap => column(1.0, 76.0),
        Gesture::TwoFingerTap => column(2.0, 76.0),
        Gesture::SwipeRight => column(3.0, 76.0),
        Gesture::SwipeUp => middle(a.y),
        Gesture::SwipeDown => middle(a.bottom() - 46.0),
    }
}
/// Where a finger shows that is at `x` and `y` of the touchpad, both from 0 to 1.
pub fn finger(pad: Rect, (x, y): (f32, f32)) -> Rect {
    let a = pad.inset(FINGER / 2.0 + 4.0, FINGER / 2.0 + 4.0);
    rect(a.x + a.w * x.clamp(0.0, 1.0) - FINGER / 2.0, a.y + a.h * y.clamp(0.0, 1.0) - FINGER / 2.0, FINGER, FINGER)
}

pub fn gesture(g: Gesture) -> &'static str {
    match g {
        Gesture::SwipeLeft => tr("Swipe left"),
        Gesture::SwipeRight => tr("Swipe right"),
        Gesture::SwipeUp => tr("Swipe up"),
        Gesture::SwipeDown => tr("Swipe down"),
        Gesture::Tap => tr("Tap"),
        Gesture::TwoFingerTap => tr("Tap with two fingers"),
    }
}
pub fn action(a: Action) -> (char, &'static str) {
    match a {
        Action::Previous => (g::PREV, tr("Previous track")),
        Action::Next => (g::NEXT, tr("Next track")),
        Action::PlayPause => (g::PLAY, tr("Play or pause")),
        Action::Mute => (g::MUTE, tr("Mute")),
        Action::VolumeUp => (g::VOLUME[3], tr("Volume up")),
        Action::VolumeDown => (g::VOLUME[1], tr("Volume down")),
    }
}
pub fn swipe(s: Swipe) -> (char, &'static str) {
    match s {
        Swipe::Tracks => (g::NEXT, tr("Previous and next track")),
        Swipe::Volume => (g::VOLUME[3], tr("Volume")),
        Swipe::Nothing => (g::CLOSE, tr("Nothing")),
    }
}
pub fn tap(t: Tap) -> (char, &'static str) {
    match t {
        Tap::PlayPause => action(Action::PlayPause),
        Tap::Mute => action(Action::Mute),
        Tap::Next => action(Action::Next),
        Tap::Previous => action(Action::Previous),
        Tap::Nothing => (g::CLOSE, tr("Nothing")),
    }
}

pub fn top(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let v = &st.cfg.voidpad;
    let on = v.on(st.touchpad);
    let pad = a.cut_top(PAD_H);
    ui.p.fill(pad, RADIUS, c.well);
    ui.p.stroke(pad, RADIUS, if st.pad.held { 2.0 } else { 1.0 }, if st.pad.held { c.accent } else { c.line });
    ui.out.pad = Some(pad);
    for g in Gesture::ALL {
        let r = cell(pad, g);
        let does = does(v, g).map(action);
        let strong = on && does.is_some();
        ui.p.fill(r, CELL, c.card);
        let (glyph, what) = does.unwrap_or((g::CLOSE, tr("Nothing")));
        let (icon, text) = if strong { (c.accent, c.text) } else { (c.faint, c.dim) };
        if r.h > 60.0 {
            ui.p.icon(glyph, rect(r.x, r.y + 9.0, r.w, 20.0), 17.0, icon);
            ui.center(what, rect(r.x + 6.0, r.y + 32.0, r.w - 12.0, 18.0), 12.5, 600, text);
            ui.center(gesture(g), rect(r.x + 6.0, r.y + 50.0, r.w - 12.0, 16.0), 11.5, 400, c.faint);
        } else {
            let mut q = r.inset(12.0, 0.0);
            ui.p.icon(glyph, q.cut_left(20.0), 16.0, icon);
            q.cut_left(9.0);
            ui.text(what, rect(q.x, r.y + 6.0, q.w, 18.0), 12.5, 600, text);
            ui.text(gesture(g), rect(q.x, r.y + 23.0, q.w, 16.0), 11.5, 400, c.faint);
        }
        let menu = match g {
            Gesture::SwipeLeft | Gesture::SwipeRight => Menu::Sideways,
            Gesture::SwipeUp | Gesture::SwipeDown => Menu::Upright,
            Gesture::Tap => Menu::Tap,
            Gesture::TwoFingerTap => Menu::TwoFingers,
        };
        ui.spot(r, gesture(g), CELL, Act::Open(What::Menu(menu))).detail = what.into();
    }
    a.cut_top(8.0);
    let mut line = a.cut_top(26.0).inset(4.0, 0.0);
    if on && st.pad.theirs {
        let label = tr("Use Skew instead");
        let w = ui.p.measure(label, 13.0, 600) + 28.0;
        ui.button(line.cut_right(w), None, label, Kind::Normal, Act::QuitVoidPad);
        line.cut_right(10.0);
    }
    let key = v.key.name();
    let (dot, say) = if !on {
        (c.faint, tr("Gestures are off").to_string())
    } else if st.pad.theirs {
        (c.warn, tr("The VoidPad app is running, so it goes first").to_string())
    } else if st.pad.held {
        (c.accent, tr("Now swipe or tap").to_string())
    } else if st.touchpad {
        (c.good, tr("Hold {} and try it here").replace("{}", key))
    } else {
        (c.warn, tr("No precision touchpad: hold {} and move the mouse, turn the wheel or click").replace("{}", key))
    };
    ui.p.circle(line.x + 4.0, line.cy(), 3.5, dot);
    line.cut_left(16.0);
    ui.text(&say, line, 12.5, 400, c.dim);
}

/// Room for the widest name of a key, so that the button keeps its size.
pub fn widest(ui: &Ui) -> f32 {
    HoldKey::ALL.iter().map(|k| ui.p.measure(k.name(), 13.0, 600)).fold(0.0, f32::max) + 12.0
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_gesture_has_a_place_of_its_own() {
        let pad = rect(0.0, 0.0, 612.0, PAD_H);
        let all = Gesture::ALL.map(|g| cell(pad, g));
        for (i, a) in all.iter().enumerate() {
            assert!(a.x >= 12.0 && a.right() <= pad.w - 11.9 && a.y >= 12.0 && a.bottom() <= pad.h - 11.9, "{a:?}");
            for b in &all[i + 1..] {
                let apart = a.right() <= b.x || b.right() <= a.x || a.bottom() <= b.y || b.bottom() <= a.y;
                assert!(apart, "{a:?} {b:?}");
            }
        }
    }
    #[test]
    fn fingers_stay_on_the_picture() {
        let pad = rect(20.0, 30.0, 612.0, PAD_H);
        for p in [(0.0, 0.0), (1.0, 1.0), (-3.0, 9.0), (0.5, 0.5)] {
            let f = finger(pad, p);
            assert!(f.x >= pad.x && f.right() <= pad.right() && f.y >= pad.y && f.bottom() <= pad.bottom(), "{f:?}");
        }
    }
}
