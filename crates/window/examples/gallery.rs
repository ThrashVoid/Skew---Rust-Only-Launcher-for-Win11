//! Everything a window can do, with nothing behind it. `gallery` opens it, `gallery picture.png [light]` draws it.
use skew_core::{rect, Rect};
use skew_window::*;

struct Gallery {
    chosen: usize,
    count: usize,
    found: usize,
}
#[derive(Clone, Debug, PartialEq)]
enum Act {
    Row(usize),
    More,
    Reset,
}
enum Msg {
    Counted(usize),
}

impl App for Gallery {
    type Act = Act;
    type Msg = Msg;

    fn title(&self) -> String {
        "Gallery".into()
    }
    fn draw(&self, ui: &mut Ui<Act>) {
        let mut a = ui.area();
        let mut top = ui.top(a.cut_top(52.0)).inset(16.0, 0.0);
        ui.text("Gallery", top.cut_left(90.0), 15.0, 600, ui.c.text);
        ui.field(top.cut_left(280.0).inset(0.0, 9.0), "find", "Find a row", Some('\u{E721}'));
        let mut foot = a.cut_bottom(52.0).inset(16.0, 9.0);
        ui.button(foot.cut_right(120.0), None, "Add more", Kind::Main, Act::More);
        foot.cut_right(10.0);
        ui.button(foot.cut_right(90.0), None, "Reset", Kind::Normal, Act::Reset);
        ui.text(&format!("{} rows, counted {}", self.count, self.found), foot, 13.0, 400, ui.c.dim);
        ui.list("rows", a.inset(8.0, 0.0), 34.0, self.count);
    }
    fn row(&self, _: Id, i: usize, r: Rect, ui: &mut Ui<Act>) {
        let q = r.inset(6.0, 1.0);
        if i == self.chosen {
            ui.p.slant(rect(q.x - 2.0, q.cy() - 8.0, 9.0, 16.0), EASE, 1.5, ui.c.accent);
        }
        ui.picture(None, &i.to_string(), rect(q.x + 14.0, q.cy() - 11.0, 22.0, 22.0));
        ui.text(&format!("Row {i}"), rect(q.x + 46.0, q.y, 200.0, q.h), 13.0, if i == self.chosen { 600 } else { 400 }, ui.c.text);
        ui.right(&format!("{} KB", i * 37 % 911), q.inset(14.0, 0.0), 12.5, 400, ui.c.dim);
        ui.spot(q, &format!("Row {i}"), Some(9.0), Act::Row(i));
    }
    fn act(&mut self, act: Act, how: How, cx: &mut Cx<Self>) {
        match act {
            Act::Row(i) => {
                self.chosen = i;
                if how.button == Button::Right {
                    cx.menu(how.at, vec![Item::new('\u{E710}', "Add more", Act::More).hint("Ctrl+N"), Item::Line, Item::new('\u{E72C}', "Reset", Act::Reset)]);
                }
            }
            Act::More => {
                self.count *= 10;
                let n = self.count;
                cx.link().work(move |l| {
                    l.send(Msg::Counted((0..n).count()));
                });
            }
            Act::Reset => {
                *self = Gallery { chosen: 0, count: 100, found: 0 };
                cx.rewind("rows");
            }
        }
    }
    fn key(&mut self, k: Key, cx: &mut Cx<Self>) -> bool {
        match k.code {
            0x26 => self.chosen = self.chosen.saturating_sub(1),
            0x28 => self.chosen = (self.chosen + 1).min(self.count - 1),
            _ => return false,
        }
        cx.see("rows", self.chosen);
        true
    }
    fn typed(&mut self, _: Id, text: &str, cx: &mut Cx<Self>) {
        if let Ok(n) = text.parse::<usize>() {
            self.chosen = n.min(self.count - 1);
            cx.see("rows", self.chosen);
        }
    }
    fn message(&mut self, m: Msg, _: &mut Cx<Self>) {
        let Msg::Counted(n) = m;
        self.found = n;
    }
}

fn main() -> windows::core::Result<()> {
    let new = Gallery { chosen: 3, count: 1000, found: 0 };
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first() {
        Some(f) => skew_platform::image::save_png(f.as_ref(), &snapshot(&new, (820.0, 560.0), 2.0, args.get(1).is_none_or(|a| a != "light"), 0.0)?),
        None => run(Options { name: "Skew.Gallery", size: (820.0, 560.0), least: (480.0, 320.0) }, |_| new),
    }
}
