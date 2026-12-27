//! Choosing the part of a picture that the profile shows. The rest stays visible around the frame, only paler.
use crate::state::*;
use crate::ui::*;
use skew_core::i18n::tr;
use skew_core::{rect, Rect};

pub const SIZE: (f32, f32) = (520.0, 540.0);
/// The side of the frame. The picture in it moves as far as the pointer does.
pub const FRAME: f32 = 260.0;
const STAGE: f32 = 320.0;

pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area().inset(24.0, 22.0);
    ui.text(tr("Choose the part to show"), a.cut_top(28.0), 18.0, 600, c.text);
    ui.text(tr("Drag to move, scroll to zoom"), a.cut_top(22.0), 13.0, 400, c.dim);
    a.cut_top(12.0);
    let stage = a.cut_top(STAGE);
    ui.p.fill(stage, 16.0, c.well);
    let Some(crop) = &st.crop else { return };
    let (b, v) = (&crop.whole, crop.view);
    let frame = stage.center(FRAME, FRAME);
    let k = FRAME / v.side(b.w, b.h);
    let at = (frame.cx() - v.x * b.w as f32 * k, frame.cy() - v.y * b.h as f32 * k);
    ui.p.image_at(b, common(stage, rect(at.0, at.1, b.w as f32 * k, b.h as f32 * k)), 16.0, 0.28, k, at);
    // The shape the picture has everywhere else.
    ui.p.image_at(b, frame, FRAME * 0.3, 1.0, k, at);
    let s = ui.spot(stage, tr("Drag to move, scroll to zoom"), 16.0, Act::PushPicture);
    s.glow = None;
    a.cut_top(14.0);
    let mut line = a.cut_top(30.0);
    ui.text(tr("Zoom"), line.cut_left(84.0), 13.0, 600, c.text);
    ui.slider(line.center(line.w, 24.0), v.level(), None, tr("Zoom"), Slide::Zoom);
    let mut foot = a.cut_bottom(38.0);
    let wide = |ui: &Ui, t: &str| ui.p.measure(t, 13.0, 600) + 36.0;
    let (done, no, other) = (tr("Use this"), tr("Cancel"), tr("Another picture"));
    let w = wide(ui, done);
    ui.button(foot.cut_right(w), None, done, Kind::Primary, Act::CropDone);
    foot.cut_right(8.0);
    let w = wide(ui, no);
    ui.button(foot.cut_right(w), None, no, Kind::Quiet, Act::CropCancel);
    let w = wide(ui, other).min(foot.w - 8.0);
    ui.button(foot.cut_left(w), None, other, Kind::Quiet, Act::ChoosePicture);
}

fn common(a: Rect, b: Rect) -> Rect {
    let (x, y) = (a.x.max(b.x), a.y.max(b.y));
    rect(x, y, (a.right().min(b.right()) - x).max(0.0), (a.bottom().min(b.bottom()) - y).max(0.0))
}
