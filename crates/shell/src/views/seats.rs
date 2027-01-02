//! Alt+Tab in the themes. Every app has its seat, see `skew_core::seats`; a seat shows one window of the app.
use crate::state::*;
use crate::ui::*;
use skew_core::color::{rgb, Color};
use skew_core::design::Design;
use skew_core::i18n::tr;
use skew_core::kinds::Kind as Sort;
use skew_core::seats::COUNT;
use skew_core::{rect, Rect};
use std::time::{Duration, Instant};

/// The full screen reaches a little over the edges, so that no rim is to be seen.
const OVER: f32 = 3.0;
/// The line of what has no seat.
const MORE: f32 = 54.0;
/// How long it takes a seat to grow.
pub const GROWS: Duration = Duration::from_millis(190);

/// Which seat is growing, and which one gives up its room.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Lean {
    pub from: Option<usize>,
    pub to: Option<usize>,
    pub at: Option<Instant>,
}
impl Lean {
    pub fn rests(&self) -> bool {
        self.at.is_none_or(|t| t.elapsed() >= GROWS)
    }
    /// How much of its full size each seat has reached.
    fn sizes(&self) -> [f32; COUNT] {
        let t = self.at.map_or(1.0, |t| (t.elapsed().as_secs_f32() / GROWS.as_secs_f32()).min(1.0));
        let done = 1.0 - (1.0 - t).powi(3);
        let mut v = [0.0; COUNT];
        if let Some(i) = self.from.filter(|i| *i < COUNT) {
            v[i] = 1.0 - done;
        }
        if let Some(i) = self.to.filter(|i| *i < COUNT) {
            v[i] = done;
        }
        v
    }
}

/// A window in its seat, and how many the app has.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sits {
    pub window: isize,
    pub count: usize,
}
/// Who sits where, and the apps that have to stand.
pub fn seated(st: &State) -> ([Option<Sits>; COUNT], Vec<Sits>) {
    let (mut seats, mut more): ([Option<Sits>; COUNT], Vec<(&str, Sits)>) = ([None; COUNT], vec![]);
    for (i, w) in st.switch.iter().enumerate() {
        let app = st.owner.get(w).map_or("", |s| s.as_str());
        let here = match st.seats.of(app) {
            Some(n) => &mut seats[n],
            None => match more.iter().position(|m| m.0 == app && !app.is_empty()) {
                Some(k) => {
                    more[k].1.count += 1;
                    if i == st.selected {
                        more[k].1.window = *w;
                    }
                    continue;
                }
                None => {
                    more.push((app, Sits { window: *w, count: 1 }));
                    continue;
                }
            },
        };
        match here {
            Some(s) => {
                s.count += 1;
                if i == st.selected {
                    s.window = *w;
                }
            }
            None => *here = Some(Sits { window: *w, count: 1 }),
        }
    }
    (seats, more.into_iter().map(|m| m.1).collect())
}
/// The window that a key leads to, and whether it is the only one it can mean. Where the app is chosen already, its next one.
pub fn behind(st: &State, seat: usize) -> Option<(isize, bool)> {
    let app = &st.seats.0.get(seat)?.app;
    let all: Vec<isize> = st.switch.iter().filter(|w| st.owner.get(w) == Some(app)).copied().collect();
    let here = st.switch.get(st.selected).and_then(|s| all.iter().position(|w| w == s));
    Some((*all.get(here.map_or(0, |i| (i + 1) % all.len().max(1)))?, all.len() == 1))
}
/// The seat of the window that is chosen.
pub fn chosen(st: &State) -> Option<usize> {
    st.seats.of(st.owner.get(st.switch.get(st.selected)?)?)
}

/// Whether the switcher takes the whole screen.
pub fn full(st: &State) -> bool {
    !matches!(st.pal.design, Design::Cove | Design::Classic)
}
pub fn size(st: &State, ctx: Ctx) -> (f32, f32) {
    if full(st) {
        return (ctx.w + 2.0 * OVER, ctx.h + 2.0 * OVER);
    }
    let (seats, more) = seated(st);
    let rows = rows(&seats);
    let k = (ctx.w * 0.66 / 992.0).min(ctx.h * 0.80 / 704.0).clamp(0.4, 1.5);
    (992.0 * k, 30.0 * 2.0 + (rows * (ROW * k + 14.0)) - 14.0 + foot(&more) + extra(st))
}
/// A row of Cove.
const ROW: f32 = 195.0;
/// The line for apps without a seat, when there are any. Otherwise the edge below is as wide as the one above.
fn foot(more: &[Sits]) -> f32 {
    if more.is_empty() {
        0.0
    } else {
        MORE
    }
}
fn extra(st: &State) -> f32 {
    if st.draft(Field::Filter).is_empty() {
        0.0
    } else {
        40.0
    }
}
/// Rows that nobody sits in are left out at the end, so that two windows are not lost in a corner.
fn rows(seats: &[Option<Sits>; COUNT]) -> f32 {
    (seats.iter().rposition(|s| s.is_some()).unwrap_or(0) / 3 + 1) as f32
}

/// Where the seats are, in `a`. Empty ones have a place too where there is a grid.
fn places(design: Design, seats: &[Option<Sits>; COUNT], grown: [f32; COUNT], a: Rect) -> Vec<(usize, Rect)> {
    let n = rows(seats);
    let all = 0..n as usize * 3;
    match design {
        // The chosen one pushes the others aside, along its row and its column.
        Design::Clear => {
            let gap = 16.0;
            let share = |way: &dyn Fn(usize) -> usize, i: usize, much: f32| 1.0 + (much - 1.0) * grown.iter().enumerate().filter(|g| way(g.0) == i).map(|g| g.1).sum::<f32>();
            let (cols, lines): (Vec<f32>, Vec<f32>) = ((0..3).map(|i| share(&|g| g % 3, i, 2.5)).collect(), (0..n as usize).map(|i| share(&|g| g / 3, i, 2.7)).collect());
            let (w, h) = ((a.w - 2.0 * gap) / cols.iter().sum::<f32>(), (a.h - (n - 1.0) * gap) / lines.iter().sum::<f32>());
            let at = |v: &[f32], i: usize| v[..i].iter().sum::<f32>();
            all.map(|i| {
                let (x, y) = (i % 3, i / 3);
                (i, rect(a.x + at(&cols, x) * w + x as f32 * gap, a.y + at(&lines, y) * h + y as f32 * gap, cols[x] * w, lines[y] * h))
            })
            .collect()
        }
        Design::Daylight => {
            let there: Vec<usize> = (0..COUNT).filter(|i| seats[*i].is_some()).collect();
            let gap = 12.0;
            let sum: f32 = there.iter().map(|i| 1.0 + 6.5 * grown[*i]).sum();
            let one = ((a.w - gap * (there.len().max(1) - 1) as f32) / sum.max(1.0)).min(a.h * 0.19);
            let wide = one * sum + gap * (there.len().max(1) - 1) as f32;
            let mut x = a.cx() - wide / 2.0;
            there
                .into_iter()
                .map(|i| {
                    let w = one * (1.0 + 6.5 * grown[i]);
                    let r = rect(x, a.y, w, a.h);
                    x += w + gap;
                    (i, r)
                })
                .collect()
        }
        _ => {
            let gap = if design == Design::Cove { 14.0 } else { 18.0 };
            let (w, h) = ((a.w - 2.0 * gap) / 3.0, (a.h - (n - 1.0) * gap) / n);
            all.map(|i| (i, rect(a.x + (i % 3) as f32 * (w + gap), a.y + (i / 3) as f32 * (h + gap), w, h))).collect()
        }
    }
}

pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let (seats, more) = seated(st);
    let whole = ui.p.area();
    // Beside everything: leave it as it was.
    let s = ui.spot(whole, tr("Close"), 0.0, Act::Close);
    s.glow = None;
    let (w, h) = (whole.w, whole.h);
    let filter = !st.draft(Field::Filter).is_empty();
    if filter {
        let y = if full(st) { h * 0.03 } else { 14.0 };
        let f = rect(whole.cx() - 150.0, y, 300.0, 40.0);
        ui.p.fill(f, 20.0, c.well);
        let mut f = f.inset(16.0, 0.0);
        ui.p.icon(g::SEARCH, f.cut_left(16.0), 15.0, c.dim);
        f.cut_left(10.0);
        ui.edit(f, Field::Filter, "", 15.0);
    }
    if st.switch.is_empty() {
        return ui.empty(whole.center(380.0, 120.0), g::WINDOW, tr("No windows"), if filter { tr("Nothing matches") } else { "" });
    }
    let n = rows(&seats);
    let a = match c.design {
        Design::Clear => {
            let high = h * if n > 2.0 { 0.875 } else { 0.30 + 0.24 * n };
            whole.center(w * 0.812, high)
        }
        Design::Daylight => rect(w * 0.056, h * 0.165, w * 0.888, h * 0.535),
        Design::Cove => rect(20.0, 30.0 + extra(st), w - 40.0, h - 60.0 - foot(&more) - extra(st)),
        _ => {
            // The picture 372 by 206, and the line below it.
            let k = (w * 0.73 / 1164.0).min(h * 0.86 / (n * 248.0 + (n - 1.0) * 18.0)).min(1.7);
            whole.center(1164.0 * k, (n * 248.0 + (n - 1.0) * 18.0) * k)
        }
    };
    for (i, r) in places(c.design, &seats, st.lean.sizes(), a) {
        seat(ui, i, r, seats[i]);
    }
    let line = match c.design {
        Design::Cove => rect(20.0, h - MORE - 6.0, w - 40.0, 40.0),
        Design::Daylight => rect(a.x, h * 0.90, a.w, 40.0),
        _ => rect(a.x, (a.bottom() + h) / 2.0 - 20.0, a.w, 40.0),
    };
    standing(ui, line, &more);
}

/// The apps that have no seat, each with a number.
fn standing(ui: &mut Ui, r: Rect, more: &[Sits]) {
    let (st, c) = (ui.st, ui.c);
    let names: Vec<String> = more.iter().map(|m| st.app_name(st.owner.get(&m.window).map_or("", |s| s.as_str()))).collect();
    let wide: Vec<f32> = names.iter().map(|n| 72.0 + ui.p.measure(n, 13.5, 500).min(150.0)).collect();
    let mut x = (r.cx() - (wide.iter().sum::<f32>() + 8.0 * (wide.len().max(1) - 1) as f32) / 2.0).max(r.x);
    for (i, ((m, name), w)) in more.iter().zip(names).zip(wide).enumerate() {
        if x + w > r.right() + 1.0 {
            break;
        }
        let on = st.switch.get(st.selected) == Some(&m.window);
        let q = rect(x, r.y, w, r.h);
        x += w + 8.0;
        ui.p.fill(q, q.h / 2.0, if on { c.accent } else { c.card });
        let ink = if on { c.on_accent } else { c.text };
        let app = st.owner.get(&m.window).cloned().unwrap_or_default();
        ui.picture(&IconRef::App(app), rect(q.x + 7.0, q.cy() - 13.0, 26.0, 26.0));
        ui.text(&name, rect(q.x + 41.0, q.y, q.w - 66.0, q.h), 13.5, 500, ink);
        if i < 9 {
            ui.right(&(i + 1).to_string(), rect(q.x, q.y, q.w - 14.0, q.h), 12.0, 500, ink.alpha(ink.a * 0.6));
        }
        window(ui, q, m.window, q.h / 2.0, on);
    }
}
fn window(ui: &mut Ui, r: Rect, window: isize, round: f32, on: bool) {
    let title = ui.st.wins.iter().find(|w| w.hwnd == window).map_or(String::new(), |w| w.title.clone());
    let s = ui.spot(r, &title, round, Act::Window(window));
    s.role = Role::Radio(on);
    s.glow = None;
}
/// The live picture of a window in `r`, and what is there until it comes.
fn live(ui: &mut Ui, r: Rect, round: f32, w: &skew_platform::wins::Win, app: &str) {
    ui.p.fill(r, round, if ui.c.design == Design::Daylight { Color::WHITE } else { ui.c.card });
    if r.w < 60.0 || r.h < 60.0 {
        return;
    }
    if w.minimized {
        // The window manager keeps the last picture of it, which covers this. One that was never open has none.
        ui.picture(&IconRef::App(app.into()), r.center(56.0, 56.0));
    }
    ui.out.thumbs.push((w.hwnd, r));
    ui.out.round = Some(round);
}

fn seat(ui: &mut Ui, i: usize, r: Rect, sits: Option<Sits>) {
    let (st, c) = (ui.st, ui.c);
    let key = st.seat_keys[i].to_string();
    let Some((s, win)) = sits.and_then(|s| Some((s, st.wins.iter().find(|w| w.hwnd == s.window)?))) else {
        // Somebody's place, who is not there now.
        let q = if c.design == Design::Graphite { rect(r.x, r.y, r.w, r.h * 206.0 / 248.0) } else { r };
        ui.p.stroke(q, if c.design == Design::Graphite { 20.0 } else { 28.0 }, 1.0, c.line.alpha(c.line.a * 0.8));
        ui.center(&key, q, 15.0, 500, c.faint.alpha(c.faint.a * 0.6));
        return;
    };
    let on = st.switch.get(st.selected) == Some(&s.window);
    let app = st.owner.get(&s.window).cloned().unwrap_or_default();
    let title = if win.title.is_empty() { st.app_name(&app) } else { win.title.clone() };
    let many = (s.count > 1).then(|| s.count.to_string());
    match c.design {
        Design::Clear => {
            ui.p.fill(r, 30.0, if on { c.raised } else { c.card });
            let shot = rect(r.x + 8.0, r.y + 8.0, r.w - 16.0, r.h - 58.0);
            live(ui, shot, 22.0, win, &app);
            let mut foot = rect(r.x + 14.0, r.bottom() - 42.0, r.w - 28.0, 34.0);
            let k = foot.cut_left(28.0).center(28.0, 28.0);
            ui.p.circle(k.cx(), k.cy(), 14.0, Color::WHITE);
            ui.center(&key, k, 14.0, 700, c.on_accent);
            foot.cut_left(10.0);
            if let Some(n) = many {
                ui.right(&n, foot.cut_right(18.0), 13.0, 500, c.dim);
            }
            ui.text(&title, foot, 14.5, if on { 600 } else { 500 }, if on { c.text } else { c.dim });
            if on {
                ui.out.ring = Some((r, 30.0));
            }
            window(ui, r, s.window, 30.0, on);
        }
        Design::Daylight => {
            let grown = st.lean.sizes()[i];
            let (top, low) = Sort::of(&app, &st.app_name(&app)).map_or((0xc3c7cf, 0x747a86), |k| k.colours());
            ui.p.fill_gradient(r, 34.0, &[(0.0, rgb(top)), (1.0, rgb(low))], false);
            if grown < 0.98 {
                let light = Color::WHITE.alpha(1.0 - grown);
                ui.p.turned(rect(r.cx() - 14.0, r.y + 24.0, 28.0, r.h - 48.0), |p| p.text(&title, p.area(), Ui::style(17.0, 600, light, skew_compose::painter::Align::Left)));
            }
            if grown > 0.0 {
                live(ui, r.inset(6.0 * grown, 6.0 * grown), 28.0, win, &app);
            }
            let icon = rect(r.cx() - 23.0, r.bottom() + 16.0, 46.0, 46.0);
            ui.picture(&IconRef::App(app), icon);
            let label = if on { format!("{key}   {title}") } else { key };
            let w = (ui.p.measure(&label, 13.5, 600) + 24.0).clamp(28.0, (r.w + 40.0).max(28.0));
            let chip = rect(r.cx() - w / 2.0, icon.bottom() + 9.0, w, 28.0);
            ui.p.fill(chip, 14.0, if on { c.accent } else { c.well });
            ui.center(&label, chip.inset(8.0, 0.0), 13.5, 600, if on { c.on_accent } else { c.text });
            window(ui, rect(r.x, r.y, r.w, chip.bottom() - r.y), s.window, 34.0, on);
        }
        Design::Cove => {
            ui.p.fill(r, 24.0, if on { c.raised } else { c.well });
            let mut head = rect(r.x + 8.0, r.y + 6.0, r.w - 16.0, 34.0);
            ui.picture(&IconRef::App(app.clone()), head.cut_left(34.0).center(32.0, 32.0));
            head.cut_left(10.0);
            let k = head.cut_right(32.0).center(28.0, 28.0);
            ui.p.circle(k.cx(), k.cy(), 14.0, if on { c.accent } else { c.track });
            ui.center(&key, k, 13.5, 600, if on { c.on_accent } else { c.text });
            if let Some(n) = many {
                ui.right(&n, head.cut_right(18.0), 13.0, 600, c.dim);
                head.cut_right(8.0);
            }
            ui.text(&title, head, 14.0, 600, c.text);
            live(ui, rect(r.x + 6.0, r.y + 46.0, r.w - 12.0, r.h - 52.0), 18.0, win, &app);
            if on {
                ui.out.ring = Some((r, 24.0));
            }
            window(ui, r, s.window, 24.0, on);
        }
        _ => {
            let shot = rect(r.x, r.y, r.w, r.h * 206.0 / 248.0);
            live(ui, shot, 20.0, win, &app);
            ui.p.stroke(shot, 20.0, 1.0, c.rim);
            let mut line = rect(r.x + 4.0, shot.bottom() + 6.0, r.w - 8.0, 32.0);
            let k = line.cut_left(25.0).center(24.0, 24.0);
            if on {
                ui.p.fill(k, 7.0, c.accent);
                ui.out.ring = Some((shot.inset(-4.0, -4.0), 24.0));
            } else {
                ui.p.stroke(k, 7.0, 1.0, c.track);
            }
            ui.center(&key, k, 13.0, 600, if on { c.on_accent } else { c.dim });
            line.cut_left(10.0);
            let name = st.app_name(&app);
            let name = many.map_or(name.clone(), |n| format!("{name}, {n}"));
            let w = ui.p.measure(&name, 14.0, 400).min(line.w * 0.45) + 2.0;
            ui.right(&name, line.cut_right(w), 14.0, 400, c.faint);
            line.cut_right(10.0);
            ui.text(&title, line, 14.5, 500, if on { c.text } else { c.text.alpha(0.82) });
            window(ui, r, s.window, 20.0, on);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use skew_core::seats::Seats;

    fn state(windows: &[(isize, &str)]) -> State {
        let mut st = State::new(Default::default(), skew_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None });
        for (w, app) in windows {
            st.owner.insert(*w, app.to_string());
            st.switch.push(*w);
        }
        let apps: Vec<&str> = windows.iter().map(|w| w.1).collect();
        st.seats = Seats::default();
        st.seats.welcome(&apps, 1);
        st
    }
    #[test]
    fn a_seat_shows_the_chosen_window_of_its_app() {
        let mut st = state(&[(1, "a"), (2, "b"), (3, "a")]);
        let show = |st: &State| seated(st).0.iter().flatten().map(|s| (s.window, s.count)).collect::<Vec<_>>();
        assert_eq!(show(&st), [(1, 2), (2, 1)]);
        st.selected = 2;
        assert_eq!((show(&st), chosen(&st)), (vec![(3, 2), (2, 1)], Some(0)));
        // The key goes around the windows of the app; where there is one it is meant.
        assert_eq!((behind(&st, 0), behind(&st, 1), behind(&st, 2)), (Some((1, false)), Some((2, true)), None));
    }
    #[test]
    fn the_tenth_app_stands() {
        let names: Vec<String> = (0..10).map(|i| format!("app{i}")).collect();
        let all: Vec<(isize, &str)> = names.iter().enumerate().map(|(i, n)| (i as isize + 1, n.as_str())).collect();
        let st = state(&all);
        let (seats, more) = seated(&st);
        assert!(seats.iter().all(|s| s.is_some()));
        assert_eq!(more, [Sits { window: 10, count: 1 }]);
    }
    #[test]
    fn seats_stay_inside_and_apart() {
        let a = rect(40.0, 60.0, 1200.0, 700.0);
        for design in [Design::Graphite, Design::Clear, Design::Daylight, Design::Cove] {
            for n in 1..=COUNT {
                for big in 0..n {
                    let seats = std::array::from_fn(|i| (i < n).then_some(Sits { window: i as isize, count: 1 }));
                    let mut grown = [0.0; COUNT];
                    grown[big] = 1.0;
                    let v = places(design, &seats, grown, a);
                    assert!(v.len() >= n);
                    for (i, (_, r)) in v.iter().enumerate() {
                        assert!(r.x >= a.x - 0.1 && r.right() <= a.right() + 0.1 && r.y >= a.y - 0.1 && r.bottom() <= a.bottom() + 0.1, "{design:?} {n} {big} {r:?}");
                        assert!(r.w > 30.0 && r.h > 30.0);
                        for (_, q) in &v[..i] {
                            assert!(q.right() <= r.x + 0.1 || q.bottom() <= r.y + 0.1 || r.right() <= q.x + 0.1, "{design:?} {n} {big}");
                        }
                    }
                }
            }
        }
    }
}
