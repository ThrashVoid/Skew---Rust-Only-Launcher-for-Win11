//! The store: all apps side by side, or one of them with what is known about its file.
use crate::icons::{shots, STORE};
use crate::market::Step;
use crate::state::*;
use crate::ui::*;
use skew_core::i18n::tr;
use skew_core::market::{self, App, Group, Status};
use skew_core::{rect, Rect};

const PAD: f32 = 20.0;
const TOP: f32 = 44.0;
const COLS: usize = 2;
const CARD: f32 = 104.0;
const GAP: f32 = 10.0;
const FOOT: f32 = 18.0;
/// What the tile and the edges of a card leave out of the width of its text.
const TEXT: f32 = 14.0 + 58.0 + 12.0 + 14.0;

pub fn size(ctx: Ctx) -> (f32, f32) {
    (820.0f32.min(ctx.w - 24.0), 620.0f32.min(ctx.h - 24.0))
}

pub fn group_name(g: Group) -> &'static str {
    match g {
        Group::Create => tr("Create"),
        Group::Office => tr("Office"),
        Group::Code => tr("Coding"),
        Group::Tools => tr("Tools"),
    }
}

pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area().inset(PAD, PAD);
    // It belongs under everything the store offers.
    let foot = a.cut_bottom(FOOT);
    ui.center(tr("The checks find known dangers. They cannot promise that an app is harmless."), foot, 11.5, 400, c.faint);
    a.cut_bottom(12.0);
    if let Some(app) = st.market.open.and_then(|id| market::apps().iter().find(|a| a.id == id)) {
        return one(ui, app, a);
    }
    let mut top = a.cut_top(TOP);
    let mut groups = vec![(tr("All").to_string(), st.market.group.is_none(), Act::Shelf(None))];
    groups.extend(Group::ALL.map(|g| (group_name(g).to_string(), st.market.group == Some(g), Act::Shelf(Some(g)))));
    let w = groups.iter().map(|s| ui.p.measure(&s.0, 12.5, 600) + 26.0).fold(0.0, f32::max) * groups.len() as f32;
    ui.segments(top.cut_right(w.min(top.w * 0.6)), &groups);
    top.cut_right(10.0);
    ui.field(top, Field::Market, tr("Search the store"), Some(g::SEARCH), 15.0);
    a.cut_top(12.0);
    let n = st.market.shown(st).len();
    if n == 0 {
        return ui.empty(a, g::SEARCH, tr("Nothing found"), st.draft(Field::Market));
    }
    ui.out.body = Some((a, n.div_ceil(COLS) as f32 * (CARD + GAP) - GAP));
}

pub fn body(ui: &mut Ui) {
    let mut a = ui.p.area();
    for row in ui.st.market.shown(ui.st).chunks(COLS) {
        let cells = a.cut_top(CARD).columns(COLS, GAP);
        a.cut_top(GAP);
        // Side by side they start at the same height, also when only one of them needs two lines.
        let h = row.iter().zip(&cells).map(|(app, r)| ui.p.shared().measure(words(ui.st, app).0, 12.0, 400, Some(r.w - TEXT)).1.ceil()).fold(0.0, f32::max);
        for (app, r) in row.iter().zip(cells) {
            card(ui, app, r, h);
        }
    }
}

/// The icon of an app as its makers drew it, or its first letter on a tile until that is there.
fn tile(ui: &Ui, app: &App, r: Rect) {
    if let Some(b) = ui.st.icon(&format!("{STORE}{}", app.id)) {
        return ui.p.image_fit(&b, r, 1.0);
    }
    let c = ui.c;
    ui.p.fill(r, r.h * 0.26, c.accent.alpha(0.22));
    let first: String = app.name.chars().take(1).collect();
    ui.center(&first, r, r.h * 0.46, 600, c.text);
}
fn instead(app: &App) -> String {
    if app.like.is_empty() {
        String::new()
    } else {
        tr("Instead of {}").replace("{}", &app.like)
    }
}

/// The line under an app's name: what it does, or what went wrong with it.
fn words<'a>(st: &'a State, app: &'static App) -> (&'a str, bool) {
    match st.market.steps.get(app.id.as_str()) {
        Some(Step::Failed(e)) => (e, true),
        _ => (tr(&app.about), false),
    }
}

/// `h` is the room for the words below the name.
fn card(ui: &mut Ui, app: &'static App, r: Rect, h: f32) {
    let (st, c) = (ui.st, ui.c);
    ui.card(r);
    ui.spot(r, &format!("{}. {}", app.name, tr(&app.about)), 16.0, Act::Closer(Some(&app.id)));
    let mut a = r.inset(14.0, 14.0);
    tile(ui, app, a.cut_left(58.0).center(58.0, 52.0));
    a.cut_left(12.0);
    a = a.center(a.w, (40.0 + h).min(a.h));
    let mut head = a.cut_top(36.0);
    button(ui, app, &mut head, 30.0);
    head.cut_right(8.0);
    let like = instead(app);
    let y = if like.is_empty() { head.y + 8.0 } else { head.y };
    ui.text(&app.name, rect(head.x, y, head.w, 20.0), 14.0, 600, c.text);
    ui.text(&like, rect(head.x, head.y + 19.0, head.w, 16.0), 11.5, 400, c.accent);
    a.cut_top(4.0);
    let (text, bad) = words(st, app);
    ui.para(text, a, 12.0, if bad { c.bad } else { c.dim });
}

/// What can be done with an app now, or how far it is. It takes its place from the right of `row`.
fn button(ui: &mut Ui, app: &'static App, row: &mut Rect, h: f32) {
    let (st, c) = (ui.st, ui.c);
    let mut place = |ui: &Ui, label: &str| {
        let w = (ui.p.measure(label, 13.0, 600) + 28.0).max(76.0).min(row.w * 0.7);
        let r = row.cut_right(w);
        rect(r.x, r.cy() - h / 2.0, r.w, h)
    };
    let part = match st.market.steps.get(app.id.as_str()) {
        Some(Step::Fetching(v)) => Some((*v, tr("Fetching"))),
        Some(Step::Checking) => Some((1.0, tr("Checking"))),
        Some(Step::Installing) => {
            let label = tr("Installer is open");
            let r = place(ui, label);
            return ui.center(label, r, 12.5, 600, c.dim);
        }
        _ => None,
    };
    if let Some((v, label)) = part {
        let r = place(ui, label);
        let done = r.w * v;
        for (x, w, back, ink) in [(done, r.w - done, c.track, c.text), (0.0, done, c.accent, c.on_accent)] {
            ui.p.clip(rect(r.x + x, r.y, w, r.h));
            ui.p.fill(r, if c.design.classic() { 14.0 } else { r.h / 2.0 }, back);
            ui.center(label, r, 13.0, 600, ink);
            ui.p.unclip();
        }
        let s = ui.spot(r, label, 14.0, Act::None);
        s.glow = None;
        s.detail = format!("{:.0} %", v * 100.0);
        return;
    }
    let (label, kind) = match st.market.status(app) {
        Status::Ready if st.market.steps.contains_key(app.id.as_str()) => (tr("Try again"), Kind::Primary),
        Status::Ready => (tr("Get"), Kind::Primary),
        Status::Old(_) => (tr("Update now"), Kind::Primary),
        s => {
            let label = if s == Status::Installed { tr("Installed") } else { tr("Not offered yet") };
            let r = place(ui, label);
            return ui.center(label, r, 12.5, 600, if s == Status::Installed { c.dim } else { c.faint });
        }
    };
    let r = place(ui, label);
    ui.button(r, None, label, kind, Act::Get(&app.id)).label = format!("{label}: {}", app.name);
}

fn one(ui: &mut Ui, app: &'static App, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let many = shots(&app.id);
    if st.market.big && many > 0 {
        return big(ui, app, many, a);
    }
    let mut top = a.cut_top(TOP);
    let b = top.cut_left(TOP);
    ui.icon_button(b.center(34.0, 34.0), g::BACK, tr("Back"), Act::Closer(None));
    a.cut_top(10.0);

    let mut head = a.cut_top(74.0);
    tile(ui, app, head.cut_left(74.0));
    head.cut_left(18.0);
    let mut side = head.cut_right(240.0);
    button(ui, app, &mut side, 38.0);
    if let Some(id) = st.apps.iter().find(|x| x.name == app.name || x.name == app.entry()).map(|x| x.id.clone()) {
        side.cut_right(8.0);
        let label = tr("Open");
        let w = (ui.p.measure(label, 13.0, 600) + 28.0).max(76.0);
        let r = side.cut_right(w);
        ui.button(rect(r.x, r.cy() - 19.0, r.w, 38.0), None, label, Kind::Normal, Act::Launch(id));
    }
    ui.text(&app.name, rect(head.x, head.y + 4.0, head.w, 30.0), 23.0, 600, c.text);
    ui.text(tr(&app.about), rect(head.x, head.y + 36.0, head.w, 18.0), 13.0, 400, c.dim);
    ui.text(&instead(app), rect(head.x, head.y + 55.0, head.w, 17.0), 12.0, 400, c.accent);
    a.cut_top(18.0);

    if let Some(Step::Failed(e)) = st.market.steps.get(app.id.as_str()) {
        let h = ui.para(e, a, 13.0, c.bad);
        a.cut_top(h + 14.0);
    }
    if !app.warn.is_empty() {
        let text = tr(&app.warn);
        let h = ui.p.shared().measure(text, 13.0, 400, Some(a.w - 60.0)).1.ceil() + 24.0;
        let r = a.cut_top(h);
        ui.card(r);
        ui.p.icon(g::WARN, rect(r.x + 14.0, r.y, 18.0, r.h), 16.0, c.text);
        ui.para(text, rect(r.x + 44.0, r.y + 12.0, r.w - 60.0, h - 24.0), 13.0, c.text);
        a.cut_top(14.0);
    }

    let link = a.cut_bottom(34.0);
    let pin = st.market.pins.apps.get(&app.id);
    let mut facts = vec![app.licence.clone()];
    if let Some(p) = pin {
        facts.insert(0, format!("{} {}", tr("Version"), p.version));
        facts.insert(1, bytes(p.size));
    }
    ui.text(&facts.join("  ·  "), rect(link.x, link.y, link.w - 220.0, link.h), 12.5, 400, c.dim);
    let label = tr("Look at its page");
    let w = ui.p.measure(label, 13.0, 600) + 28.0;
    let r = rect(link.right() - w, link.y, w, link.h);
    ui.button(r, None, label, Kind::Quiet, Act::Url(app.page()));
    a.cut_bottom(10.0);

    if many > 0 {
        let side = a.cut_right((a.w * 0.55).round());
        a.cut_right(24.0);
        beside(ui, app, many, side);
    }
    let Some(p) = pin else {
        ui.para(tr("No version for Windows has passed the checks yet."), a, 13.0, c.dim);
        return;
    };
    ui.text(tr("What was checked"), a.cut_top(26.0), 13.0, 600, c.dim);
    let maker = app.repo.split('/').next().unwrap_or("");
    let signed = if p.signer.is_empty() { tr("It has no signature, so Windows may warn you before it starts").to_string() } else { tr("Signed by {}").replace("{}", &p.signer) };
    let mut list = vec![
        (true, tr("Comes straight from its makers on GitHub: {}").replace("{}", maker)),
        (true, tr("Started only if it is exactly the file that was checked").into()),
        (p.scanned, tr("Microsoft Defender found nothing in it").into()),
        (true, tr("Out for at least a week before it was offered here").into()),
        (!p.signer.is_empty(), signed),
    ];
    if p.built {
        list.push((true, tr("GitHub confirms that it was built from the public source").into()));
    }
    if p.winget {
        list.push((true, tr("Microsoft's own list of apps has the same file").into()));
    }
    for (good, text) in list {
        let h = ui.p.shared().measure(&text, 13.0, 400, Some(a.w - 32.0)).1.ceil().max(18.0) + 10.0;
        if a.h < h {
            break;
        }
        let r = a.cut_top(h);
        ui.p.icon(if good { g::CHECK } else { g::INFO }, rect(r.x, r.y, 18.0, 18.0), 14.0, if good { c.accent } else { c.dim });
        ui.para(&text, rect(r.x + 32.0, r.y, r.w - 32.0, r.h), 13.0, if good { c.text } else { c.dim });
    }
}

/// One screenshot, with all of it to be seen if there is `all` the room for it.
fn screenshot(ui: &mut Ui, app: &App, n: usize, r: Rect, all: bool) {
    match ui.st.icon(&format!("{STORE}{}-{n}", app.id)) {
        Some(b) if all => ui.p.image_fit(&b, r, 1.0),
        Some(b) => ui.p.image(&b, r, 12.0, 1.0),
        None => ui.p.fill(r, 12.0, ui.c.card),
    }
}

/// The chosen screenshot next to what was checked, and below it all of them to choose from.
fn beside(ui: &mut Ui, app: &App, many: usize, mut a: Rect) {
    let (now, c) = (ui.st.market.shot.clamp(1, many), ui.c);
    let r = a.cut_top((a.w * 0.625).round().min(a.h));
    screenshot(ui, app, now, r, false);
    ui.spot(r, &label(app), 12.0, Act::Shot(now, true));
    a.cut_top(10.0);
    let mut row = a.cut_top(45.0);
    if row.h < 45.0 {
        return;
    }
    if many > 1 {
        for n in 1..=many {
            let r = row.cut_left(72.0);
            row.cut_left(10.0);
            if n == now {
                ui.p.fill(r.inset(-2.0, -2.0), 9.0, c.accent);
            }
            match ui.st.icon(&format!("{STORE}{}-{n}", app.id)) {
                Some(b) => ui.p.image(&b, r, 7.0, 1.0),
                None => ui.p.fill(r, 7.0, c.card),
            }
            ui.spot(r, &format!("{} {n}", label(app)), 7.0, Act::Shot(n, false));
        }
    }
    let text = tr("Pictures from its makers");
    ui.text(text, rect(row.right() - ui.p.measure(text, 11.5, 400).min(row.w), row.y, row.w, 16.0), 11.5, 400, c.faint);
}
fn label(app: &App) -> String {
    tr("Screenshot of {}").replace("{}", &app.name)
}

/// A screenshot in all the room there is.
fn big(ui: &mut Ui, app: &App, many: usize, mut a: Rect) {
    let now = ui.st.market.shot.clamp(1, many);
    let mut top = a.cut_top(TOP);
    let b = top.cut_left(TOP);
    ui.icon_button(b.center(34.0, 34.0), g::BACK, tr("Back"), Act::Shot(now, false));
    if many > 1 {
        let next = top.cut_right(TOP);
        ui.icon_button(next.center(34.0, 34.0), g::RIGHT, tr("Next"), Act::Shot(now % many + 1, true));
        let last = top.cut_right(TOP);
        ui.icon_button(last.center(34.0, 34.0), g::LEFT, tr("Previous"), Act::Shot((now + many - 2) % many + 1, true));
    }
    ui.text(&app.name, top.inset(8.0, 0.0), 15.0, 600, ui.c.text);
    a.cut_top(10.0);
    screenshot(ui, app, now, a, true);
    ui.spot(a, &label(app), 12.0, Act::Shot(now, false)).glow = None;
}
