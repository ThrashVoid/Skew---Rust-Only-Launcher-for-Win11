//! The words of the song that plays, with the line that is sung in the middle.
use super::home::transport_keys;
use crate::state::*;
use crate::ui::*;
use skew_compose::{Align, TextStyle};
use skew_core::date::countdown;
use skew_core::i18n::tr;
use skew_core::{lyrics, rect, Rect};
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

/// The music panel of the themes: the cover, or the words in its place.
const COVER: f32 = 300.0;
fn music(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let k = c.design.kit();
    let mut a = ui.p.area().inset(k.inner, k.inner);
    let Some(t) = &st.track else { return ui.empty(a, g::MUSIC, tr("Nothing is playing"), "") };
    let mut keys = a.cut_bottom(76.0);
    let line = a.cut_bottom(38.0);
    let mut head = a.cut_bottom(64.0);
    let top = a;
    if st.reading {
        words(ui, top.inset(10.0, 4.0));
    } else {
        match &st.cover {
            Some(b) => ui.p.image(&b.1, top, k.card, 1.0),
            None => {
                ui.p.fill(top, k.card, c.card);
                ui.picture(&IconRef::App(t.app.clone()), top.center(96.0, 96.0));
            }
        }
    }
    head = head.inset(8.0, 0.0);
    let b = head.cut_right(40.0).center(40.0, 40.0);
    if st.reading {
        ui.p.circle(b.cx(), b.cy(), 20.0, c.accent);
    }
    ui.p.icon(g::TEXT, b, 17.0, if st.reading { c.on_accent } else { c.text });
    let s = ui.spot(b, tr("Lyrics"), 20.0, Act::Words);
    s.role = Role::Toggle(st.reading);
    s.tip = Some(tr("Lyrics").into());
    head.cut_right(8.0);
    ui.text(&t.title, rect(head.x, head.y + 10.0, head.w, 27.0), 21.0, 600, c.text);
    ui.text(if t.artist.is_empty() { tr("Unknown artist") } else { &t.artist }, rect(head.x, head.y + 37.0, head.w, 20.0), 13.5, 400, c.dim);
    if t.duration > 0.0 {
        let l = line.inset(8.0, 0.0);
        let v = (t.now() / t.duration).clamp(0.0, 1.0) as f32;
        let bar = rect(l.x, l.y + 8.0, l.w, 4.0);
        ui.p.fill(bar, 2.0, c.track);
        ui.p.fill(rect(bar.x, bar.y, (bar.w * v).max(4.0), 4.0), 2.0, c.accent);
        if t.can_seek {
            ui.p.circle(bar.x + bar.w * v, bar.cy(), 6.0, c.accent);
            let s = ui.spot(rect(l.x, l.y, l.w, 20.0), tr("Position"), 0.0, Act::Slide(Slide::Seek));
            (s.role, s.glow, s.value) = (Role::Slider, None, v);
        }
        let times = rect(l.x, l.y + 18.0, l.w, 18.0);
        ui.text(&countdown(t.now() as i64), times, 12.0, 400, c.dim);
        ui.right(&countdown(t.duration as i64), times, 12.0, 400, c.dim);
    }
    keys = keys.center(216.0, 60.0);
    let play = keys.center(60.0, 60.0);
    for (r, on, glyph, name, cmd) in [
        (rect(keys.x + 12.0, keys.cy() - 22.0, 44.0, 44.0), t.can_prev, g::PREV, tr("Previous"), Cmd::Prev),
        (rect(keys.right() - 56.0, keys.cy() - 22.0, 44.0, 44.0), t.can_next, g::NEXT, tr("Next"), Cmd::Next),
    ] {
        if on {
            ui.p.icon(glyph, r, 20.0, c.text);
            ui.spot(r, name, 22.0, Act::Media(cmd));
        }
    }
    ui.p.circle(play.cx(), play.cy(), 30.0, c.accent);
    ui.p.icon(if t.playing { g::PAUSE } else { g::PLAY }, play, 24.0, c.on_accent);
    ui.spot(play, if t.playing { tr("Pause") } else { tr("Play") }, 30.0, Act::Media(Cmd::Toggle));
}

pub fn size(st: &State, ctx: Ctx) -> (f32, f32) {
    if !st.pal.design.classic() {
        let pad = 2.0 * st.pal.design.kit().inner;
        return (392.0 + pad, (COVER + 178.0 + pad).min(ctx.h - 24.0));
    }
    (480.0, 600.0f32.min(ctx.h - super::super::layout::strip(st) - 24.0))
}

pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    if !c.design.classic() {
        return music(ui);
    }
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
    words(ui, a);
}
/// The words, with the line that is sung a little above the middle.
fn words(ui: &mut Ui, a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let Some(t) = &st.track else { return };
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
