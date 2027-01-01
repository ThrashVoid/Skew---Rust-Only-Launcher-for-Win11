//! The words of the song that plays, with the line that is sung in the middle.
use super::home::transport_keys;
use crate::state::*;
use crate::ui::*;
use skew_compose::{Align, TextStyle};
use skew_core::i18n::tr;
use skew_core::{lyrics, rect};
use skew_platform::media::Cmd;

const PAD: f32 = 26.0;
/// Stands for a while without words.
pub const BREAK: &str = "· · ·";
/// Between two lines.
const GAP: f32 = 14.0;

pub fn shown(text: &str) -> &str {
    if text.is_empty() {
        BREAK
    } else {
        text
    }
}

pub fn size(st: &State, ctx: Ctx) -> (f32, f32) {
    (480.0, 600.0f32.min(ctx.h - super::super::layout::strip(st) - 24.0))
}

pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area().inset(PAD, PAD);
    let mut head = a.cut_top(48.0);
    ui.icon_button(head.cut_right(36.0).center(34.0, 34.0), g::CLOSE, tr("Close"), Act::Close);
    let Some(t) = &st.track else { return ui.empty(a, g::MUSIC, tr("Nothing is playing"), "") };
    let cover = head.cut_left(48.0);
    match &st.cover {
        Some(k) => ui.p.image(&k.1, cover, 10.0, 1.0),
        None => ui.picture(&IconRef::App(t.app.clone()), cover.center(32.0, 32.0)),
    }
    head.cut_left(14.0);
    ui.text(&t.title, rect(head.x, head.y + 3.0, head.w, 22.0), 15.0, 600, c.text);
    ui.text(&t.artist, rect(head.x, head.y + 25.0, head.w, 19.0), 12.5, 400, c.dim);
    a.cut_top(16.0);
    let keys = a.cut_bottom(32.0);
    transport_keys(ui, keys, t.playing, t.can_prev.then_some(Cmd::Prev), Some(Cmd::Toggle), t.can_next.then_some(Cmd::Next));
    a.cut_bottom(16.0);

    let lines = st.words();
    if lines.is_empty() {
        let why = if st.cfg.feeds.lyrics { "" } else { tr("They can be looked up online, if you allow it under Privacy") };
        return ui.empty(a, g::MUSIC, tr("No lyrics for this song"), why);
    }
    let now = lyrics::current(lines, t.now());
    let first = now.unwrap_or(0);
    let mut one = |i: usize, y: f32, up: bool| -> Option<f32> {
        let l = lines.get(i)?;
        let on = now == Some(i);
        let (size, weight) = if on { (22.0, 600) } else { (16.0, 400) };
        let h = ui.p.shared().measure(shown(&l.text), size, weight, Some(a.w)).1;
        let r = rect(a.x, if up { y - h } else { y }, a.w, h);
        // Never half a line.
        if r.y < a.y || r.bottom() > a.bottom() {
            return None;
        }
        if t.can_seek && !l.text.is_empty() {
            ui.spot(r.inset(-10.0, -5.0), &l.text, 10.0, Act::Seek(l.at));
        }
        let color = if on {
            c.text
        } else if i.abs_diff(first) < 3 {
            c.dim
        } else {
            c.faint
        };
        ui.p.text(shown(&l.text), rect(r.x, r.y, r.w, r.h + 1.0), TextStyle { size, weight, align: Align::Left, color, wrap: true });
        Some(h)
    };
    let middle = a.y + a.h * 0.36;
    let (mut y, mut i) = (middle, first);
    while let Some(h) = one(i, y, false) {
        (y, i) = (y + h + GAP, i + 1);
    }
    (y, i) = (middle - GAP, first);
    while let Some(h) = i.checked_sub(1).and_then(|i| one(i, y, true)) {
        (y, i) = (y - h - GAP, i - 1);
    }
}
