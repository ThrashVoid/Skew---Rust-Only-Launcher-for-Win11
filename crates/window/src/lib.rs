//! A window for the bigger parts of Skew, each of which is a process of its own: the file manager, the task manager.
//!
//! A part implements [`App`] and calls [`run`]. It draws everything anew when something has changed, and never on a
//! timer. Movement (what lies under the pointer, scrolling) belongs to the compositor and costs the program nothing.
//! Slow work goes to a thread, which answers through a [`Link`]. See `examples/gallery.rs`.
mod host;
mod ui;
mod uia;

pub use host::{close_all, run, snapshot, Cx, Link};
pub use ui::{design, head, size, Kind, Spot, Ui};

use std::fmt::Debug;

/// The name of a list or a field.
pub type Id = &'static str;

/// How a window starts.
#[derive(Clone, Copy, Debug)]
pub struct Options {
    /// Windows and the dock put windows with the same name together: `Skew.Files`.
    pub name: &'static str,
    pub size: (f32, f32),
    pub least: (f32, f32),
}

pub trait App: Sized + 'static {
    /// What can be asked for by clicking something.
    type Act: Clone + PartialEq + Debug + 'static;
    /// What arrives from threads and timers.
    type Msg: Send + 'static;

    /// The title Windows shows in its lists of windows.
    fn title(&self) -> String;
    /// Draw everything but the rows of lists, which are only announced here with [`Ui::list`].
    fn draw(&self, ui: &mut Ui<Self::Act>);
    /// Draw one row of a list. Called for those in sight and a few around them.
    fn row(&self, _list: Id, _row: usize, _r: skew_core::Rect, _ui: &mut Ui<Self::Act>) {}
    /// A stage announced with [`Ui::stage`] is there, has another size or other colours, or lost what was on it with
    /// the graphics card. `None`: it is gone.
    fn staged(&mut self, _id: Id, _on: Option<&Stage>) {}
    /// The wheel over something that is no list, `by` notches, away from the person above zero. `true` when it meant something.
    fn wheel(&mut self, _by: f32, _at: (f32, f32), _mods: Mods, _cx: &mut Cx<Self>) -> bool {
        false
    }
    /// The pointer has moved, to `at`, or left the window. Called often, so nothing is drawn again unless `cx.redraw()` asks for it.
    fn moved(&mut self, _at: Option<(f32, f32)>, _cx: &mut Cx<Self>) {}
    /// A question or a form over the window, by its size, for as long as there is one. Everything behind it waits.
    fn sheet(&self) -> Option<(f32, f32)> {
        None
    }
    /// Draw that sheet. Its ground is there already, and it holds no lists.
    fn draw_sheet(&self, _r: skew_core::Rect, _ui: &mut Ui<Self::Act>) {}
    /// Escape, or a click beside the sheet: whatever it asks, the answer is no.
    fn leave_sheet(&mut self, _cx: &mut Cx<Self>) {}
    /// Something was clicked. The window is drawn again afterwards.
    fn act(&mut self, act: Self::Act, how: How, cx: &mut Cx<Self>);
    /// The mouse is dragged with the left button held.
    fn drag(&mut self, _d: Drag<Self::Act>, _cx: &mut Cx<Self>) {}
    /// A key that no field wanted. `true` when it meant something. Tab goes through buttons and fields by itself.
    fn key(&mut self, _k: Key, _cx: &mut Cx<Self>) -> bool {
        false
    }
    /// The text of a field has changed.
    fn typed(&mut self, _field: Id, _text: &str, _cx: &mut Cx<Self>) {}
    fn message(&mut self, _m: Self::Msg, _cx: &mut Cx<Self>) {}
    /// The window got or lost the keyboard; it is also a good moment to work less, or to look again.
    fn active(&mut self, _on: bool, _cx: &mut Cx<Self>) {}
    /// The window was minimized (`false`) or can be seen again, also in part.
    fn shown(&mut self, _on: bool, _cx: &mut Cx<Self>) {}
    /// Files were let go over the window, or over something in it.
    fn dropped(&mut self, _files: Vec<String>, _over: Option<Self::Act>, _cx: &mut Cx<Self>) {}
    /// The window is about to close. `false` keeps it open.
    fn closing(&mut self, _cx: &mut Cx<Self>) -> bool {
        true
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Button {
    #[default]
    Left,
    Middle,
    Right,
    /// The two on the side of the mouse.
    Back,
    Forward,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Mods {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct How {
    pub button: Button,
    pub double: bool,
    pub mods: Mods,
    /// Where in the window; a menu opens here.
    pub at: (f32, f32),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Key {
    /// A virtual key of Windows; letters and digits are their capital ASCII code.
    pub code: u16,
    pub mods: Mods,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Begin,
    Move,
    /// The button is up, or the mouse was taken away (`false`).
    End(bool),
}
#[derive(Clone, Debug, PartialEq)]
pub struct Drag<A> {
    pub phase: Phase,
    /// What was under the pointer when the button went down, and what is there now.
    pub act: Option<A>,
    pub over: Option<A>,
    pub from: (f32, f32),
    pub at: (f32, f32),
}
/// A line of a menu.
#[derive(Clone, Debug)]
pub enum Item<A> {
    Act {
        glyph: Option<char>,
        label: String,
        hint: String,
        act: A,
    },
    /// Can be seen but not chosen.
    Off(String),
    Line,
}
impl<A> Item<A> {
    pub fn new(glyph: char, label: &str, act: A) -> Item<A> {
        Item::Act { glyph: Some(glyph), label: label.into(), hint: String::new(), act }
    }
    /// With its shortcut at the right.
    pub fn hint(self, h: &str) -> Item<A> {
        match self {
            Item::Act { glyph, label, act, .. } => Item::Act { glyph, label, hint: h.into(), act },
            other => other,
        }
    }
}

/// A place in the window where the app puts visuals of its own, cut off at its edges. It lies over what is drawn, and
/// under sheets and menus.
pub struct Stage {
    pub visual: windows::UI::Composition::ContainerVisual,
    pub compositor: windows::UI::Composition::Compositor,
    /// To paint pictures for it.
    pub gfx: std::rc::Rc<skew_compose::Gfx>,
    pub motion: skew_motion::Motion,
    /// In pixels.
    pub size: (f32, f32),
    pub scale: f32,
    pub c: skew_core::color::Palette,
}

/// Which rows to paint for a view of `h` that has scrolled to `y`: those in sight and half a view on both sides.
/// Keeps what is painted already as long as it covers the view.
pub(crate) fn block(rows: usize, row: f32, h: f32, y: f32, now: Option<(usize, usize)>) -> (usize, usize) {
    let at = |v: f32| (v / row).max(0.0) as usize;
    let (first, last) = (at(y).min(rows), (at(y + h) + 1).min(rows));
    if let Some((a, b)) = now.filter(|n| n.0 <= first && n.1 >= last && n.1 <= rows) {
        return (a, b);
    }
    let more = (h / row / 2.0).ceil() as usize;
    (first.saturating_sub(more), (last + more).min(rows))
}
pub(crate) fn most(rows: usize, row: f32, h: f32) -> f32 {
    (rows as f32 * row - h).max(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_paints_only_what_is_near() {
        let (a, b) = block(100_000, 30.0, 600.0, 30_000.0, None);
        assert!(a < 1000 && b > 1020 && b - a < 60, "{a} {b}");
        // A little further on nothing has to be painted.
        assert_eq!(block(100_000, 30.0, 600.0, 30_200.0, Some((a, b))), (a, b));
        // A long way on it has.
        assert_ne!(block(100_000, 30.0, 600.0, 40_000.0, Some((a, b))), (a, b));
        // Rows that are gone are not painted.
        assert_eq!(block(3, 30.0, 600.0, 0.0, Some((a, b))), (0, 3));
        assert_eq!(block(0, 30.0, 600.0, 0.0, None), (0, 0));
    }
    #[test]
    fn a_short_list_does_not_scroll() {
        assert_eq!((most(3, 30.0, 600.0), most(100, 30.0, 600.0)), (0.0, 2400.0));
    }
}
