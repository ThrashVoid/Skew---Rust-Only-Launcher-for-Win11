//! A skin with everything it needs to run, and the commands it gives itself.
use crate::live::{Host, Live};
use crate::math;
use crate::scene::{Canvas, Scene, Stage};
use crate::skin::{numbers, Skin};
use crate::vars::expand;

/// What a skin has asked for that it cannot do itself.
#[derive(Clone, Debug, PartialEq)]
pub enum Wish {
    /// Read its file again.
    Refresh,
    /// A program, a file or an address, and what comes after it.
    Open(Vec<String>),
    /// To this place on the screen.
    Move(f64, f64),
    /// A command that is not known here, for whoever wants to say so.
    Unknown(Vec<String>),
}
/// Something is to be done, and the section that says so.
#[derive(Clone, Debug, PartialEq)]
pub struct Action {
    pub of: String,
    /// As written: names are filled in only once it has been taken apart, so that the title of a song cannot be a command.
    pub text: String,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Press {
    Left,
    Right,
    Middle,
    Double,
    Up,
    Down,
}
impl Press {
    fn key(self) -> &'static str {
        match self {
            Press::Left => "LeftMouseUpAction",
            Press::Right => "RightMouseUpAction",
            Press::Middle => "MiddleMouseUpAction",
            Press::Double => "LeftMouseDoubleClickAction",
            Press::Up => "MouseScrollUpAction",
            Press::Down => "MouseScrollDownAction",
        }
    }
}
/// An action that sets off itself would never end.
const MANY: usize = 500;

pub struct Running {
    pub skin: Skin,
    pub live: Live,
    stage: Stage,
    scene: Scene,
    /// It says itself how it is called to others.
    begun: bool,
}
impl Running {
    pub fn new(skin: Skin) -> Running {
        Running { live: Live::new(&skin), skin, stage: Stage::default(), scene: Scene::default(), begun: false }
    }
    fn own(&self, host: &dyn Host, key: &str) -> Option<f64> {
        self.skin.number(self.skin.ini.section("Rainmeter")?, key, &self.live.now(&self.skin, host))
    }
    /// Milliseconds between two rounds. `None`: it stays as it is.
    pub fn every(&self, host: &dyn Host) -> Option<u32> {
        let v = self.own(host, "Update").unwrap_or(1000.0);
        (v >= 0.0).then_some(v.clamp(16.0, 86_400_000.0) as u32)
    }
    pub fn scene(&self) -> &Scene {
        &self.scene
    }
    /// One round: measure, do what follows from it, and see how it looks now.
    pub fn round(&mut self, host: &dyn Host, canvas: &dyn Canvas) -> Vec<Wish> {
        let first = !std::mem::replace(&mut self.begun, true);
        let todo = self.live.update(&self.skin, host);
        let mut out = vec![];
        self.act(todo, host, &mut out);
        self.scene = self.stage.show(&self.skin, &mut self.live, host, canvas, true);
        let mut then: Vec<Action> = vec![];
        let own = |key: &str| self.skin.ini.section("Rainmeter").and_then(|s| s.get(key)).map(|t| Action { of: "Rainmeter".into(), text: t.into() });
        then.extend(first.then(|| own("OnRefreshAction")).flatten());
        then.extend(own("OnUpdateAction"));
        if !then.is_empty() {
            self.act(then, host, &mut out);
            self.scene = self.stage.show(&self.skin, &mut self.live, host, canvas, false);
        }
        out
    }
    /// Somebody pressed a button at a place in the skin. `None` if that means nothing to it.
    pub fn press(&mut self, at: (f32, f32), what: Press, host: &dyn Host, canvas: &dyn Canvas) -> Option<Vec<Wish>> {
        let a = self.under(at, what)?;
        let mut out = vec![];
        self.act(vec![a], host, &mut out);
        self.scene = self.stage.show(&self.skin, &mut self.live, host, canvas, false);
        Some(out)
    }
    /// Whether there is something to press.
    pub fn takes(&self, at: (f32, f32), what: Press) -> bool {
        self.under(at, what).is_some()
    }
    fn under(&self, at: (f32, f32), what: Press) -> Option<Action> {
        let on = |name: &str| {
            let s = self.skin.ini.section(name)?;
            let text = self.skin.raw(s, what.key()).filter(|t| !t.trim().is_empty())?;
            Some(Action { of: s.name.clone(), text: text.into() })
        };
        self.scene.items.iter().rev().filter(|i| !i.hidden && !i.form && i.area.contains(at.0, at.1)).find_map(|i| on(&i.name)).or_else(|| on("Rainmeter"))
    }

    fn act(&mut self, todo: Vec<Action>, host: &dyn Host, out: &mut Vec<Wish>) {
        let mut left = MANY;
        // The next one last.
        let mut todo: Vec<Action> = todo.into_iter().rev().collect();
        while let Some(a) = todo.pop() {
            for c in commands(&a.text) {
                if left == 0 {
                    return;
                }
                left -= 1;
                let c: Vec<String> = {
                    let now = self.live.now(&self.skin, host);
                    let seen = Seen(&a.of, &now);
                    c.iter().map(|w| expand(w, &seen)).collect()
                };
                let more = self.command(c, host, out);
                todo.extend(more.into_iter().rev());
            }
        }
    }
    /// One command. Gives back what follows from it.
    fn command(&mut self, mut c: Vec<String>, host: &dyn Host, out: &mut Vec<Wish>) -> Vec<Action> {
        let Some(first) = c.first().filter(|f| !f.is_empty()) else { return vec![] };
        let Some(name) = first.strip_prefix('!') else {
            out.push(Wish::Open(c));
            return vec![];
        };
        let name = name.to_lowercase();
        let name = name.strip_prefix("rainmeter").unwrap_or(&name).to_string();
        // How many words it takes. One more is the skin that is meant.
        let takes = match name.as_str() {
            "setoption" | "setoptiongroup" | "movemeter" => 3,
            "setvariable" | "commandmeasure" | "move" => 2,
            "update" | "redraw" | "refresh" => 0,
            _ => 1,
        };
        if let Some(who) = c.get(takes + 1) {
            let me = self.skin.variables.get("currentconfig").cloned().unwrap_or_default();
            if *who != "*" && !who.is_empty() && !who.eq_ignore_ascii_case(&me) {
                out.push(Wish::Unknown(c));
                return vec![];
            }
        }
        c.remove(0);
        c.resize(c.len().max(takes), String::new());
        let sum = |s: &Self, t: &str| math::number(t, &numbers(&s.live.now(&s.skin, host)));
        // A formula is worked out, everything else is taken as it is.
        let worked = |s: &Self, t: &str| if t.trim_start().starts_with('(') { sum(s, t).map(|v| crate::live::decimals(v, 5, true)) } else { None }.unwrap_or_else(|| t.to_string());
        let (base, group) = match name.strip_suffix("group") {
            Some(b) => (b, true),
            None => (name.as_str(), false),
        };
        match base {
            "setoption" => {
                let v = worked(self, &c[2]);
                for s in self.those(&c[0], group, None) {
                    self.set(&s, &c[1], &v);
                }
            }
            "setvariable" => {
                let v = worked(self, &c[1]);
                self.skin.variables.insert(c[0].to_lowercase(), v);
            }
            "showmeter" | "hidemeter" | "togglemeter" => self.switch(&c[0], group, "Meter", "Hidden", base.strip_prefix("toggle").is_none().then_some(base == "hidemeter"), host),
            "enablemeasure" | "disablemeasure" | "togglemeasure" => self.switch(&c[0], group, "Measure", "Disabled", base.strip_prefix("toggle").is_none().then_some(base == "disablemeasure"), host),
            "pausemeasure" | "unpausemeasure" | "togglepausemeasure" => self.switch(&c[0], group, "Measure", "Paused", base.strip_prefix("toggle").is_none().then_some(base == "pausemeasure"), host),
            "movemeter" => {
                for s in self.those(&c[2], group, Some("Meter")) {
                    let (x, y) = (worked(self, &c[0]), worked(self, &c[1]));
                    self.set(&s, "X", &x);
                    self.set(&s, "Y", &y);
                }
            }
            "updatemeasure" => return self.those(&c[0], group, Some("Measure")).iter().flat_map(|s| self.live.update_one(&self.skin, host, s)).collect(),
            "update" => return self.live.update(&self.skin, host),
            "commandmeasure" if c[1].trim().eq_ignore_ascii_case("reset") => self.live.reset(&c[0]),
            // What they do happens after every action.
            "updatemeter" | "redraw" | "log" => {}
            "refresh" => out.push(Wish::Refresh),
            "move" => {
                if let (Some(x), Some(y)) = (sum(self, &c[0]), sum(self, &c[1])) {
                    out.push(Wish::Move(x, y));
                }
            }
            "execute" => {
                let text = c.join(" ");
                return vec![Action { of: String::new(), text }];
            }
            _ => {
                c.insert(0, format!("!{name}"));
                out.push(Wish::Unknown(c));
            }
        }
        vec![]
    }
    /// The sections that are meant: one by its name, all with `*`, or a group.
    fn those(&self, name: &str, group: bool, kind: Option<&str>) -> Vec<String> {
        let all = self.skin.ini.sections.iter().filter(|s| kind.is_none_or(|k| s.get(k).is_some()));
        all.filter(|s| {
            if group {
                self.skin.raw(s, "Group").is_some_and(|g| g.split('|').any(|g| g.trim().eq_ignore_ascii_case(name)))
            } else {
                name == "*" && kind.is_some() || s.name.eq_ignore_ascii_case(name)
            }
        })
        .map(|s| s.name.clone())
        .collect()
    }
    fn set(&mut self, section: &str, key: &str, value: &str) {
        let Some(s) = self.skin.ini.sections.iter_mut().find(|s| s.name == section) else { return };
        if value.is_empty() {
            // Back to what its styles say.
            s.keys.retain(|k| !k.0.eq_ignore_ascii_case(key));
        } else {
            s.set(key, value);
        }
        self.live.changed(Some(section));
        self.stage.changed(Some(section));
    }
    /// `None` turns it the other way round.
    fn switch(&mut self, name: &str, group: bool, kind: &str, key: &str, on: Option<bool>, host: &dyn Host) {
        for s in self.those(name, group, Some(kind)) {
            let is = self.skin.ini.section(&s).and_then(|m| self.skin.number(m, key, &self.live.now(&self.skin, host))).is_some_and(|v| v != 0.0);
            self.set(&s, key, if on.unwrap_or(!is) { "1" } else { "0" });
        }
    }
}
struct Seen<'a>(&'a str, &'a dyn crate::vars::Names);
impl crate::vars::Names for Seen<'_> {
    fn variable(&self, name: &str) -> Option<String> {
        if name.eq_ignore_ascii_case("CURRENTSECTION") {
            return Some(self.0.into());
        }
        self.1.variable(name)
    }
    fn section(&self, name: &str, how: Option<&str>) -> Option<String> {
        self.1.section(name, how)
    }
    fn place(&self, name: &str) -> Option<String> {
        self.1.place(name)
    }
    fn environment(&self, name: &str) -> Option<String> {
        self.1.environment(name)
    }
}

/// `[!One a b]["C:\two.exe" c]`, or a single one without brackets.
fn commands(text: &str) -> Vec<Vec<String>> {
    let text = text.trim();
    if !text.starts_with('[') {
        return vec![words(text)].into_iter().filter(|w| !w.is_empty()).collect();
    }
    let (mut out, mut open, mut from, mut quoted) = (vec![], 0, 0, false);
    for (i, c) in text.char_indices() {
        match c {
            '"' => quoted = !quoted,
            '[' => {
                if open == 0 {
                    from = i + 1;
                    quoted = false;
                }
                open += 1;
            }
            // One within a text is part of it, if the text ends at all.
            ']' if open == 1 && quoted && text[i..].contains('"') => {}
            ']' if open > 0 => {
                open -= 1;
                // A bracket that was never closed in a text does not swallow the rest.
                if open == 0 || !quoted && text[i + 1..].trim_start().starts_with("[!") {
                    open = 0;
                    out.push(words(&text[from..i]));
                }
            }
            _ => {}
        }
    }
    out.retain(|w| !w.is_empty());
    out
}
/// At spaces, but not within `"…"`, `"""…"""` or brackets.
fn words(s: &str) -> Vec<String> {
    let mut out = vec![];
    let mut rest = s.trim();
    while !rest.is_empty() {
        let (word, after) = if let Some((w, a)) = rest.strip_prefix("\"\"\"").and_then(|r| r.split_once("\"\"\"")) {
            (w, a)
        } else if let Some((w, a)) = rest.strip_prefix('"').and_then(|r| r.split_once('"')) {
            (w, a)
        } else {
            let mut open = 0;
            let end = rest.char_indices().find(|(_, c)| {
                open += matches!(c, '[' | '(') as i32 - matches!(c, ']' | ')') as i32;
                c.is_whitespace() && open <= 0
            });
            rest.split_at(end.map_or(rest.len(), |e| e.0))
        };
        out.push(word.to_string());
        rest = after.trim_start();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::live::{Clock, Options, Reading};
    use crate::scene::{Look, What};
    use std::collections::HashMap;
    struct Pc;
    impl Host for Pc {
        fn clock(&self) -> Clock {
            Clock { ticks: 1, ..Clock::default() }
        }
        fn uptime(&self) -> f64 {
            0.0
        }
        fn measure(&self, _: &str, kind: &str, _: &Options) -> Option<Reading> {
            // Somebody has given a song a nasty name.
            (kind == "nowplaying").then(|| Reading { text: Some("a\"][C:\\evil.exe][!Refresh]".into()), ..Reading::default() })
        }
    }
    struct Paper;
    impl Canvas for Paper {
        fn text(&self, _: &str, _: &Look, _: Option<f32>) -> (f32, f32) {
            (50.0, 10.0)
        }
        fn image(&self, _: &str) -> Option<(f32, f32)> {
            None
        }
    }
    fn run(text: &str) -> Running {
        Running::new(Skin::read(text, &HashMap::from([("currentconfig".into(), "My\\Clock".into())]), &|_| None))
    }
    fn say(r: &Running) -> Vec<String> {
        r.scene.items.iter().filter(|i| !i.hidden).flat_map(|i| &i.what).filter_map(|w| if let What::Text { text, .. } = w { Some(text.clone()) } else { None }).collect()
    }
    /// The skin that the tests on Windows use, where a click counts and wants to start a program.
    #[test]
    fn the_button_of_the_tryout_skin() {
        let file = |f: &str| f.ends_with("look.inc").then(|| include_str!("../../desktop/examples/skins/Tryout/@Resources/look.inc").to_string());
        let mut r = Running::new(Skin::read(include_str!("../../desktop/examples/skins/Tryout/Tryout.ini"), &HashMap::from([("@".into(), "R\\".into())]), &file));
        r.round(&Pc, &Paper);
        for (n, at) in [(1, (95.0, 218.0)), (2, (30.0, 218.0))] {
            let w = r.press(at, Press::Left, &Pc, &Paper).unwrap();
            assert_eq!(w, [Wish::Open(vec!["C:\\Windows\\System32\\notepad.exe".into()])]);
            r.round(&Pc, &Paper);
            assert!(say(&r).contains(&format!("Pressed {n}")), "{:?}", say(&r));
        }
    }
    #[test]
    fn taken_apart() {
        assert_eq!(
            commands(r#"[!SetOption A Text "x [B] ]y"][!Redraw] [ "C:\a b.exe" -v (1 + 2) ]"#),
            [vec!["!SetOption", "A", "Text", "x [B] ]y"], vec!["!Redraw"], vec!["C:\\a b.exe", "-v", "(1 + 2)"]]
        );
        assert_eq!(commands(r#"!SetOption A Text """say "hi"""""#)[0][3], "say \"hi");
        assert_eq!(commands("https://example.org"), [["https://example.org"]]);
        for t in ["", "[", "]", "[]", "[[", "[\"", "[!A \"b][!C]", "\"\"\""] {
            commands(t);
        }
    }
    #[test]
    fn commands_do_what_they_say() {
        let mut r = run(r#"
[Rainmeter]
OnRefreshAction=[!SetVariable N (2 * 3)][!SetOption T Text "[#N]"][!HideMeterGroup G]
[Variables]
N=1
[T]
Meter=String
Text=#N#
[U]
Meter=String
Text=u
Group=F | G
LeftMouseUpAction=[!Execute]
[V]
Meter=String
Text=v
Y=100
LeftMouseUpAction=[!ToggleMeter U][!SetOption #CURRENTSECTION# Text ""][!Refresh][!Refresh Other][!Move 5 6]["https://example.org"]
"#);
        assert_eq!(r.round(&Pc, &Paper), []);
        assert_eq!(say(&r), ["6", "v"]);
        assert_eq!(r.press((5.0, 5.0), Press::Left, &Pc, &Paper), None);
        assert!(r.takes((5.0, 105.0), Press::Left));
        let out = r.press((5.0, 105.0), Press::Left, &Pc, &Paper).unwrap();
        assert_eq!(out, [Wish::Refresh, Wish::Unknown(vec!["!Refresh".into(), "Other".into()]), Wish::Move(5.0, 6.0), Wish::Open(vec!["https://example.org".into()])]);
        assert_eq!(say(&r), ["6", "u"]);
    }
    #[test]
    fn a_title_is_no_command() {
        let mut r = run("[Song]\nMeasure=NowPlaying\nOnUpdateAction=[!SetOption T Text \"[Song]\"]\n[T]\nMeter=String");
        assert_eq!(r.round(&Pc, &Paper), []);
        assert_eq!(say(&r), ["a\"][C:\\evil.exe][!Refresh]"]);
    }
    #[test]
    fn what_sets_off_itself_ends() {
        let mut r = run("[A]\nMeasure=Calc\nOnUpdateAction=[!UpdateMeasure A][!UpdateMeasure A]");
        r.round(&Pc, &Paper);
    }
}
