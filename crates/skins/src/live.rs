//! A skin while it runs: what its measures come to, and what is to be done when they change.
use crate::ini::Section;
use crate::math;
use crate::run::Action;
use crate::skin::{numbers, Skin};
use crate::time::{self, Own, Style, Words, SECOND};
use crate::vars::Names;
use fancy_regex::{Captures, Regex};
use skew_shapes::Rect;
use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;

/// What is measured outside of the skin.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reading {
    pub number: f64,
    /// Where it is not just the number.
    pub text: Option<String>,
    /// The range it lies in, if that is known.
    pub range: Option<(f64, f64)>,
}
/// Now, as the clock of this computer has it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Clock {
    /// In Greenwich, as Windows counts.
    pub ticks: i64,
    /// Minutes east of it, with summer time.
    pub offset: i64,
    pub summer: bool,
    pub zone: String,
}
/// The computer a skin runs on.
pub trait Host {
    fn clock(&self) -> Clock;
    /// Seconds since it was started.
    fn uptime(&self) -> f64;
    /// A measure by its kind in small letters, such as `cpu`. `None` keeps the last value, as one that takes time does.
    fn measure(&self, name: &str, kind: &str, options: &Options) -> Option<Reading>;
    /// When summer time begins or ends in a year, by the local clock.
    fn summer(&self, _year: i64, _begins: bool) -> Option<i64> {
        None
    }
    /// The names in a language; `local` is that of Windows.
    fn words(&self, _locale: &str) -> Option<Words> {
        None
    }
    fn own(&self, _locale: &str, _what: Own, _ticks: i64) -> Option<String> {
        None
    }
    fn place(&self, _name: &str) -> Option<String> {
        None
    }
    fn environment(&self, _name: &str) -> Option<String> {
        None
    }
}

/// The options of one section. Without `DynamicVariables=1` they stay as they were when first asked for.
pub struct Options<'a> {
    skin: &'a Skin,
    of: &'a Section,
    names: &'a dyn Names,
    seen: Option<&'a RefCell<HashMap<String, Option<String>>>>,
}
impl<'a> Options<'a> {
    pub(crate) fn new(skin: &'a Skin, of: &'a Section, names: &'a dyn Names, seen: Option<&'a RefCell<HashMap<String, Option<String>>>>) -> Options<'a> {
        Options { skin, of, names, seen }
    }
    pub fn text(&self, key: &str) -> Option<String> {
        let Some(seen) = self.seen else { return self.skin.text(self.of, key, self.names) };
        if let Some(v) = seen.borrow().get(key) {
            return v.clone();
        }
        let v = self.skin.text(self.of, key, &Still(self.names));
        seen.borrow_mut().insert(key.into(), v.clone());
        v
    }
    pub fn number(&self, key: &str) -> Option<f64> {
        math::number(&self.text(key)?, &numbers(self.names))
    }
    pub fn on(&self, key: &str) -> bool {
        self.number(key).is_some_and(|v| v != 0.0)
    }
}
/// Names without those that change by themselves.
struct Still<'a>(&'a dyn Names);
impl Names for Still<'_> {
    fn variable(&self, name: &str) -> Option<String> {
        self.0.variable(name)
    }
    fn place(&self, name: &str) -> Option<String> {
        self.0.place(name)
    }
    fn environment(&self, name: &str) -> Option<String> {
        self.0.environment(name)
    }
}

#[derive(Default)]
struct State {
    name: String,
    number: f64,
    text: String,
    range: (f64, f64),
    /// Of a clock with a format of its own.
    ticks: Option<i64>,
    seen: RefCell<HashMap<String, Option<String>>>,
    /// Which conditions were met the last time.
    met: HashMap<String, bool>,
    past: VecDeque<f64>,
    /// Rounds until its turn; -1 is never again.
    wait: i64,
    begun: bool,
    plain: bool,
    /// How often it was asked.
    count: u64,
    round: Round,
    chance: Chance,
}
#[derive(Default)]
struct Round {
    how: [i64; 5],
    at: Option<i64>,
    done: i64,
}
#[derive(Default)]
struct Chance {
    last: Option<f64>,
    bounds: (i64, i64),
    left: Vec<i64>,
}

#[derive(Default)]
pub struct Live {
    measures: Vec<State>,
    index: HashMap<String, usize>,
    /// Where the meters lie, by their names in small letters.
    pub places: HashMap<String, Rect>,
    seed: u64,
}
impl Live {
    pub fn new(skin: &Skin) -> Live {
        let measures: Vec<State> = skin.measures().map(|m| State { name: m.name.clone(), range: (0.0, 1.0), ..State::default() }).collect();
        let index = measures.iter().enumerate().map(|(i, m)| (m.name.to_lowercase(), i)).collect();
        Live { measures, index, ..Live::default() }
    }
    /// An option of this section was changed, or a variable (`None`: of all of them).
    pub fn changed(&mut self, name: Option<&str>) {
        for m in self.measures.iter_mut().filter(|m| name.is_none_or(|n| n.eq_ignore_ascii_case(&m.name))) {
            m.seen.borrow_mut().clear();
        }
    }
    /// A loop begins anew.
    pub fn reset(&mut self, name: &str) {
        if let Some(i) = self.index.get(&name.to_lowercase()) {
            self.measures[*i].round = Round::default();
        }
    }
    fn state(&self, name: &str) -> Option<&State> {
        self.measures.get(*self.index.get(&name.to_lowercase())?)
    }
    pub fn text(&self, name: &str) -> Option<&str> {
        self.state(name).map(|s| s.text.as_str())
    }
    pub fn number(&self, name: &str) -> Option<f64> {
        self.state(name).map(|s| s.number)
    }
    /// From 0 to 1, for bars and rings.
    pub fn part(&self, name: &str) -> Option<f64> {
        self.state(name).map(State::part)
    }
    pub(crate) fn now<'a>(&'a self, skin: &'a Skin, host: &'a dyn Host) -> Now<'a> {
        Now { skin, live: self, host }
    }
    /// Whether it has nothing to say but its number.
    pub(crate) fn plain(&self, name: &str) -> bool {
        self.state(name).is_some_and(|s| s.plain)
    }
    pub(crate) fn range(&self, name: &str) -> Option<(f64, f64)> {
        self.state(name).map(|s| s.range)
    }
    /// Of a clock.
    pub(crate) fn ticks(&self, name: &str) -> Option<i64> {
        self.state(name)?.ticks
    }
    /// One round. Gives back what is to be done now, in order.
    pub fn update(&mut self, skin: &Skin, host: &dyn Host) -> Vec<Action> {
        let mut out = vec![];
        for (i, m) in skin.measures().enumerate() {
            if i < self.measures.len() && self.turn(skin, host, i, m) {
                self.ask(skin, host, i, m, &mut out);
            }
        }
        out
    }
    /// One measure at once, whoever's turn it is.
    pub fn update_one(&mut self, skin: &Skin, host: &dyn Host, name: &str) -> Vec<Action> {
        let mut out = vec![];
        if let Some((i, m)) = skin.measures().enumerate().find(|m| m.1.name.eq_ignore_ascii_case(name)).filter(|m| m.0 < self.measures.len()) {
            self.ask(skin, host, i, m, &mut out);
        }
        out
    }
    fn turn(&mut self, skin: &Skin, host: &dyn Host, i: usize, m: &Section) -> bool {
        let every = self.with(skin, host, i, m, |o, _| o.number("UpdateDivider")).unwrap_or(1.0) as i64;
        let s = &mut self.measures[i];
        if s.wait < 0 || s.wait > 1 {
            // One that was asked once can be given turns later.
            s.wait = if s.wait < 0 { every.clamp(-1, 0) } else { s.wait - 1 };
            return false;
        }
        s.wait = if every < 0 { -1 } else { every };
        true
    }
    fn with<T>(&self, skin: &Skin, host: &dyn Host, i: usize, m: &Section, f: impl FnOnce(&Options, &Now) -> T) -> T {
        let now = Now { skin, live: self, host };
        let dynamic = skin.number(m, "DynamicVariables", &now).is_some_and(|v| v != 0.0);
        f(&Options::new(skin, m, &now, (!dynamic).then_some(&self.measures[i].seen)), &now)
    }
    fn ask(&mut self, skin: &Skin, host: &dyn Host, i: usize, m: &Section, out: &mut Vec<Action>) {
        if self.seed == 0 {
            self.seed = host.clock().ticks as u64 | 1;
        }
        let (off, paused) = self.with(skin, host, i, m, |o, _| (o.on("Disabled"), o.on("Paused")));
        if off {
            // The text stays, says the documentation.
            self.measures[i].number = 0.0;
            return;
        }
        if paused {
            return;
        }
        // Those that remember something are taken out for the moment.
        let s = &mut self.measures[i];
        s.count += 1;
        let (mut round, mut chance, count) = (std::mem::take(&mut s.round), std::mem::take(&mut s.chance), s.count);
        let mut seed = self.seed;
        let new = self.with(skin, host, i, m, |o, now| {
            let kind = o.text("Measure").unwrap_or_default().trim().to_lowercase();
            let mut ticks = None;
            let r = match kind.as_str() {
                "calc" => Some(calc(o, now, count, &mut chance, &mut seed)),
                "string" => {
                    let t = o.text("String").unwrap_or_default();
                    Some(Reading { number: math::number(&t, &numbers(now)).unwrap_or(0.0), text: Some(t), range: None })
                }
                "loop" => Some(round.next(o)),
                "uptime" => Some(uptime(o, host)),
                "time" => {
                    let (r, t) = clock(o, host);
                    ticks = Some(t);
                    Some(r)
                }
                _ => host.measure(&m.name, &kind, o),
            }?;
            let known = r.range.unwrap_or((0.0, 1.0));
            // A loop has its own.
            let range = if kind == "loop" { known } else { (o.number("MinValue").unwrap_or(known.0), o.number("MaxValue").unwrap_or(known.1)) };
            let turned = kind != "string" && o.on("InvertMeasure");
            let average = if kind == "loop" { 0 } else { o.number("AverageSize").unwrap_or(0.0).clamp(0.0, 10_000.0) as usize };
            Some((r, range, turned, average, ticks, o.text("Substitute"), o.on("RegExpSubstitute")))
        });
        self.seed = seed;
        let s = &mut self.measures[i];
        (s.round, s.chance) = (round, chance);
        let mut changed = false;
        if let Some((r, range, turned, average, ticks, substitute, regular)) = new {
            let mut v = if turned { range.1 - r.number + range.0 } else { r.number };
            if average > 1 {
                s.past.push_back(v);
                while s.past.len() > average {
                    s.past.pop_front();
                }
                v = s.past.iter().sum::<f64>() / s.past.len() as f64;
            }
            let mut plain = r.text.is_none();
            let mut text = r.text.unwrap_or_else(|| decimals(v, 5, true));
            if let Some(p) = substitute.filter(|p| !p.is_empty()) {
                let new = replace(text.clone(), &p, regular);
                plain &= new == text;
                text = new;
            }
            changed = s.begun && (s.number != v || s.text != text);
            s.begun = true;
            s.plain = plain;
            (s.number, s.text, s.range, s.ticks) = (v, text, range, ticks);
        }
        if !self.measures[i].begun {
            return;
        }
        let mut met = std::mem::take(&mut self.measures[i].met);
        let now = Now { skin, live: self, host };
        let action = |key: &str, out: &mut Vec<Action>| out.extend(skin.raw(m, key).filter(|a| !a.trim().is_empty()).map(|a| Action { of: m.name.clone(), text: a.into() }));
        conditions(skin, m, &now, &self.measures[i], &mut met, |key| action(key, out));
        action("OnUpdateAction", out);
        if changed {
            action("OnChangeAction", out);
        }
        self.measures[i].met = met;
    }
}

/// `IfAbove…`, `IfCondition…` and `IfMatch…`.
fn conditions(skin: &Skin, m: &Section, now: &Now, s: &State, met: &mut HashMap<String, bool>, mut act: impl FnMut(&str)) {
    let word = numbers(now);
    let v = s.number;
    // Whether something is to be done: only when it changes, unless each time is asked for.
    let mut news = |key: &str, is: bool, always: bool| met.insert(key.to_string(), is) != Some(is) || always;
    for (key, value, is) in
        [("IfAboveAction", "IfAboveValue", (|v, w| v > w) as fn(f64, f64) -> bool), ("IfBelowAction", "IfBelowValue", |v, w| v < w), ("IfEqualAction", "IfEqualValue", |v, w| v.trunc() == w.trunc())]
    {
        if skin.raw(m, key).is_some() {
            let is = is(v, skin.number(m, value, now).unwrap_or(0.0));
            if news(key, is, false) && is {
                act(key);
            }
        }
    }
    let nth = |s: &str, n: usize| if n == 1 { s.to_string() } else { format!("{s}{n}") };
    let on = |key| skin.number(m, key, now).is_some_and(|v| v != 0.0);
    for (what, mode, yes, no) in [("IfCondition", "IfConditionMode", "IfTrueAction", "IfFalseAction"), ("IfMatch", "IfMatchMode", "IfMatchAction", "IfNotMatchAction")] {
        let always = on(mode);
        for n in 1.. {
            let key = nth(what, n);
            let Some(t) = skin.text(m, &key, now) else { break };
            let is = if what == "IfMatch" { pattern(&t).and_then(|r| r.is_match(&s.text).ok()) } else { math::eval(&t, &word).map(|v| v != 0.0) };
            if let Some(is) = is.filter(|is| news(&key, *is, always)) {
                act(&nth(if is { yes } else { no }, n));
            }
        }
    }
}

/// What the names stand for right now.
pub(crate) struct Now<'a> {
    skin: &'a Skin,
    live: &'a Live,
    host: &'a dyn Host,
}
impl Names for Now<'_> {
    fn variable(&self, name: &str) -> Option<String> {
        self.skin.variables.get(&name.to_lowercase()).cloned()
    }
    fn section(&self, name: &str, how: Option<&str>) -> Option<String> {
        if let Some(s) = self.live.state(name) {
            return how.map_or_else(|| Some(s.text.clone()), |h| s.say(h));
        }
        let r = self.live.places.get(&name.to_lowercase())?;
        let v = match how?.trim().to_uppercase().as_str() {
            "X" => r.x,
            "Y" => r.y,
            "W" => r.w,
            "H" => r.h,
            "XW" => r.x + r.w,
            "YH" => r.y + r.h,
            _ => return None,
        };
        Some(decimals(v as f64, 0, true))
    }
    fn place(&self, name: &str) -> Option<String> {
        self.host.place(name)
    }
    fn environment(&self, name: &str) -> Option<String> {
        self.host.environment(name)
    }
}
impl State {
    fn part(&self) -> f64 {
        let (low, high) = self.range;
        if high > low {
            ((self.number - low) / (high - low)).clamp(0.0, 1.0)
        } else {
            0.0
        }
    }
    /// What `[Name:how]` stands for.
    fn say(&self, how: &str) -> Option<String> {
        match how.trim().to_lowercase().as_str() {
            "" => return Some(decimals(self.number, 10, true)),
            "minvalue" => return Some(decimals(self.range.0, 10, true)),
            "maxvalue" => return Some(decimals(self.range.1, 10, true)),
            "escaperegexp" => return Some(self.text.chars().flat_map(|c| ".^$*+?()[{\\|".contains(c).then_some('\\').into_iter().chain([c])).collect()),
            "encodeurl" => return Some(self.text.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()),
            "timestamp" => return self.ticks.map(|t| t.to_string()),
            _ => {}
        }
        let (mut v, mut places) = (self.number, None);
        for p in how.split(',').map(str::trim) {
            if p == "%" {
                v = self.part() * 100.0;
            }
        }
        for p in how.split(',').map(str::trim).filter(|p| *p != "%") {
            match p.strip_prefix('/') {
                Some(d) => v /= d.trim().parse::<f64>().ok().filter(|d| *d != 0.0)?,
                None => places = Some(p.parse::<usize>().ok()?.min(20)),
            }
        }
        Some(places.map_or_else(|| decimals(v, 10, true), |n| decimals(v, n, false)))
    }
}
/// A number with so many places behind the point; `short` leaves out noughts at the end.
pub fn decimals(v: f64, places: usize, short: bool) -> String {
    let mut s = format!("{v:.places$}");
    if short && s.contains('.') {
        s.truncate(s.trim_end_matches('0').trim_end_matches('.').len());
    }
    // There is no nought below nought.
    if s.starts_with('-') && s.bytes().all(|b| b"-0.".contains(&b)) {
        s.remove(0);
    }
    s
}

/// Making a pattern takes much longer than using it, and the same ones are needed each second.
fn pattern(s: &str) -> Option<Rc<Regex>> {
    const MOST: usize = 256;
    thread_local!(static MADE: RefCell<HashMap<String, Option<Rc<Regex>>>> = RefCell::default());
    MADE.with_borrow_mut(|made| {
        if let Some(r) = made.get(s) {
            return r.clone();
        }
        // Those with a changing value in them would pile up.
        if made.len() >= MOST {
            made.clear();
        }
        let r = Regex::new(s).ok().map(Rc::new);
        made.insert(s.into(), r.clone());
        r
    })
}

/// `"this":"by that","and":"so on"`.
fn replace(mut text: String, pairs: &str, regular: bool) -> String {
    /// Texts from the web can be long, and a few pairs could double them again and again.
    const LONG: usize = 1 << 22;
    for (from, to) in read_pairs(pairs) {
        text = if regular {
            match pattern(from) {
                Some(r) => r.try_replacen(&text, 0, |c: &Captures| captured(to, c)).map(|t| t.into_owned()).unwrap_or(text),
                None => text,
            }
        } else if from.is_empty() {
            // Nothing at all can only be a whole text.
            if text.is_empty() {
                to.into()
            } else {
                text
            }
        } else {
            text.replace(from, to)
        };
        if text.len() > LONG {
            break;
        }
    }
    text
}
fn read_pairs(s: &str) -> Vec<(&str, &str)> {
    fn quoted(s: &str) -> Option<(&str, &str)> {
        let s = s.trim_start();
        let q = s.chars().next().filter(|c| matches!(c, '"' | '\''))?;
        s[1..].split_once(q)
    }
    let (mut out, mut rest) = (vec![], s);
    while let Some((from, r)) = quoted(rest) {
        let Some((to, r)) = r.trim_start().strip_prefix(':').and_then(quoted) else { break };
        out.push((from, to));
        let Some(r) = r.trim_start().strip_prefix(',') else { break };
        rest = r;
    }
    out
}
/// `\1` is what the first brackets found.
fn captured(to: &str, c: &Captures) -> String {
    let (mut out, mut s) = (String::new(), to.chars().peekable());
    while let Some(a) = s.next() {
        match s.peek().and_then(|d| d.to_digit(10)).filter(|_| a == '\\') {
            Some(n) => {
                s.next();
                out += c.get(n as usize).map_or("", |m| m.as_str());
            }
            None => out.push(a),
        }
    }
    out
}

fn calc(o: &Options, now: &Now, count: u64, chance: &mut Chance, seed: &mut u64) -> Reading {
    let Some(formula) = o.text("Formula") else { return Reading::default() };
    let bounds = (o.number("LowBound").unwrap_or(0.0) as i64, o.number("HighBound").unwrap_or(100.0) as i64);
    let any = if formula.to_lowercase().contains("random") { chance.next(bounds, o.on("UpdateRandom"), o.on("UniqueRandom"), seed) } else { 0.0 };
    let word = numbers(now);
    let v = math::eval(&formula, &|n| match n.to_lowercase().as_str() {
        "random" => Some(any),
        "counter" => Some(count as f64),
        // A measure that has no number yet counts as nought.
        _ => word(n).or_else(|| now.live.state(n).map(|s| s.number)),
    });
    Reading { number: v.unwrap_or(0.0), ..Reading::default() }
}
impl Chance {
    fn next(&mut self, bounds: (i64, i64), always: bool, once: bool, seed: &mut u64) -> f64 {
        if let Some(v) = self.last.filter(|_| !always) {
            return v;
        }
        let mut any = |n: u64| {
            // Marsaglia's xorshift; nobody guards anything with it.
            *seed ^= *seed << 13;
            *seed ^= *seed >> 7;
            *seed ^= *seed << 17;
            seed.wrapping_mul(0x2545_f491_4f6c_dd1d) % n.max(1)
        };
        let (low, high) = (bounds.0.min(bounds.1), bounds.0.max(bounds.1));
        let wide = (high.saturating_sub(low) as u64).saturating_add(1);
        let v = if once && wide <= 65_535 {
            if self.left.is_empty() || self.bounds != bounds {
                (self.left, self.bounds) = ((low..=high).collect(), bounds);
            }
            self.left.swap_remove(any(self.left.len() as u64) as usize)
        } else {
            low.saturating_add(any(wide) as i64)
        } as f64;
        self.last = Some(v);
        v
    }
}
impl Round {
    fn next(&mut self, o: &Options) -> Reading {
        let n = |key, other: f64| o.number(key).unwrap_or(other) as i64;
        let how = [n("StartValue", 1.0), n("EndValue", 100.0), n("Increment", 1.0), n("LoopCount", 0.0), o.on("InvertMeasure") as i64];
        if self.how != how {
            *self = Round { how, ..Round::default() };
        }
        let [start, end, step, times, _] = how;
        // Whichever sign it has, it goes to the end.
        let step = step.saturating_abs().max(1);
        let v = match self.at {
            None => start,
            Some(v) if v == end => {
                self.done += 1;
                if times > 0 && self.done >= times {
                    // It rests here.
                    self.done = times;
                    end
                } else {
                    start
                }
            }
            Some(v) if end > v => v.saturating_add(step).min(end),
            Some(v) => v.saturating_sub(step).max(end),
        };
        self.at = Some(v);
        Reading { number: v as f64, text: None, range: Some((start.min(end) as f64, start.max(end) as f64)) }
    }
}
fn uptime(o: &Options, host: &dyn Host) -> Reading {
    let secs = o.number("SecondsValue").unwrap_or_else(|| host.uptime()).max(0.0);
    let format = o.text("Format").unwrap_or_else(|| "%4!i!d %3!i!:%2!02i!".into());
    let s = secs as u64;
    let days = s / 86_400;
    let whole = o.number("AddDaysToHours").is_none_or(|v| v != 0.0) && !format.contains("%4");
    let hours = s / 3600 % 24 + if whole { days * 24 } else { 0 };
    let (mut text, mut rest) = (String::new(), format.as_str());
    while let Some((before, after)) = rest.split_once('%') {
        text += before;
        let v = match after.as_bytes().first() {
            Some(b'1') => s % 60,
            Some(b'2') => s / 60 % 60,
            Some(b'3') => hours,
            Some(b'4') => days,
            _ => {
                text.push('%');
                rest = after;
                continue;
            }
        };
        rest = &after[1..];
        let mut wide = 0;
        if let Some((how, r)) = rest.strip_prefix('!').and_then(|r| r.split_once('!')).filter(|(how, _)| how.ends_with(['i', 'u', 'd'])) {
            wide = how[..how.len() - 1].parse::<usize>().unwrap_or(0).min(20);
            rest = r;
        }
        text += &format!("{v:0wide$}");
    }
    text += rest;
    Reading { number: s as f64, text: Some(text), range: None }
}
/// Also gives the moment itself.
fn clock(o: &Options, host: &dyn Host) -> (Reading, i64) {
    let now = host.clock();
    let local = |t: Option<String>| t.filter(|t| !t.trim().is_empty() && !t.trim().eq_ignore_ascii_case("local"));
    let mut offset = now.offset;
    if let Some(z) = local(o.text("TimeZone")).and_then(|_| o.number("TimeZone")) {
        offset = (z.clamp(-24.0, 24.0) * 60.0) as i64;
        if now.summer && o.number("DaylightSavingTime").is_none_or(|v| v != 0.0) {
            offset += 60;
        }
    }
    let here = now.ticks + offset * 60 * SECOND;
    let stamp = o.text("TimeStamp").filter(|t| !t.trim().is_empty());
    let ticks = match &stamp {
        None => here,
        Some(t) => {
            let t = t.trim();
            if let Some(mask) = o.text("TimeStampFormat").filter(|m| !m.is_empty()) {
                let words = o.text("TimeStampLocale").and_then(|l| host.words(&l)).unwrap_or_else(Words::english);
                time::read(t, &mask, &words).unwrap_or(0)
            } else if t.get(..3).is_some_and(|d| d.eq_ignore_ascii_case("dst")) {
                let low = t[3..].to_lowercase();
                let begins = low.contains("start");
                let bare = low.trim_start_matches("next").trim_start_matches("start").trim_start_matches("end");
                let year = bare.parse().unwrap_or(time::Date::of(now.ticks + now.offset * 60 * SECOND).year);
                let at = host.summer(year, begins).unwrap_or(0);
                if low.starts_with("next") && at < now.ticks + now.offset * 60 * SECOND {
                    host.summer(year + 1, begins).unwrap_or(0)
                } else {
                    at
                }
            } else {
                // Longer than a fraction can hold exactly, so not by way of one if it can be helped.
                t.parse::<i64>().ok().or_else(|| o.number("TimeStamp").map(|v| v as i64)).unwrap_or(0)
            }
        }
    }
    // Nobody writes a year of five digits.
    .clamp(0, 2_650_467_743_999_999_999);
    let format = o.text("Format").filter(|f| !f.is_empty());
    let locale = o.text("FormatLocale").filter(|l| !l.trim().is_empty());
    let words = locale.as_deref().and_then(|l| host.words(l)).unwrap_or_else(Words::english);
    let own = |what, t| host.own(locale.as_deref()?, what, t);
    let style = Style { words: &words, offset, zone: &now.zone, own: &own };
    let system = |what, plain: &str| host.own("local", what, ticks).unwrap_or_else(|| time::write(ticks, plain, &style));
    let text = match format.as_deref() {
        Some(f) if f.eq_ignore_ascii_case("locale-time") => system(Own::Time, "%H:%M:%S"),
        Some(f) if f.eq_ignore_ascii_case("locale-date") => system(Own::Date, "%m/%d/%y"),
        f => time::write(ticks, f.unwrap_or("%H:%M:%S"), &style),
    };
    let number = if format.is_some() { math::number(&text, &|_| None).unwrap_or(0.0) } else { ticks as f64 };
    (Reading { number, text: Some(text), range: None }, ticks)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vars::expand;
    use std::cell::Cell;
    struct Pc(Cell<f64>);
    impl Host for Pc {
        fn clock(&self) -> Clock {
            // 2026-12-29 16:06:27 in Greenwich.
            let ticks = time::read("2026-12-29 16:06:27", "%F %T", &Words::english()).unwrap();
            Clock { ticks, offset: 330, summer: false, zone: "India".into() }
        }
        fn uptime(&self) -> f64 {
            (2 * 86_400 + 3 * 3600 + 4 * 60 + 5) as f64
        }
        fn measure(&self, _: &str, kind: &str, _: &Options) -> Option<Reading> {
            (kind == "cpu").then(|| Reading { number: self.0.get(), text: None, range: Some((0.0, 100.0)) })
        }
        fn summer(&self, year: i64, begins: bool) -> Option<i64> {
            Some(time::Date { year, month: if begins { 3 } else { 10 }, day: 28, ..Default::default() }.ticks())
        }
    }
    struct Run(Skin, Live, Pc);
    fn run(text: &str) -> Run {
        let s = Skin::read(text, &HashMap::new(), &|_| None);
        let l = Live::new(&s);
        Run(s, l, Pc(Cell::new(25.0)))
    }
    impl Run {
        fn go(&mut self) -> Vec<String> {
            self.1.update(&self.0, &self.2).into_iter().map(|a| a.text).collect()
        }
        fn say(&self, s: &str) -> String {
            expand(s, &Now { skin: &self.0, live: &self.1, host: &self.2 })
        }
    }
    #[test]
    fn numbers_and_how_they_are_said() {
        let mut r = run("[C]\nMeasure=CPU\n[Half]\nMeasure=Calc\nFormula=C / 8 + Counter\n[Left]\nMeasure=CPU\nInvertMeasure=1\n[None]\nMeasure=Nonsense");
        r.go();
        assert_eq!(r.say("[C] [C:%]% [Half] [Half:1] [Half:/2,2] [Left] [C:MaxValue] [None]"), "25 25% 4.125 4.1 2.06 75 100 ");
        r.2 .0.set(50.0);
        r.go();
        assert_eq!((r.say("[Half:]"), r.1.part("C")), ("8.25".into(), Some(0.5)));
        assert_eq!([decimals(-0.0001, 2, false), decimals(1.0 / 3.0, 5, true), decimals(100.0, 0, true)], ["0.00", "0.33333", "100"]);
    }
    #[test]
    fn options_change_only_when_asked_to() {
        let mut r = run("[Variables]\nV=1\n[A]\nMeasure=String\nString=#V#[C]\n[B]\nMeasure=String\nString=#V#[C]\nDynamicVariables=1\n[C]\nMeasure=CPU");
        r.go();
        r.0.variables.insert("v".into(), "2".into());
        r.go();
        assert_eq!((r.1.text("A"), r.1.text("B")), (Some("1[C]"), Some("225")));
        r.1.changed(Some("a"));
        r.go();
        assert_eq!(r.1.text("A"), Some("2[C]"));
    }
    #[test]
    fn turns() {
        let mut r =
            run("[A]\nMeasure=Calc\nFormula=Counter\nUpdateDivider=3\n[B]\nMeasure=Calc\nFormula=Counter\nUpdateDivider=-1\n[C]\nMeasure=Calc\nFormula=Counter\n[D]\nMeasure=CPU\nAverageSize=2");
        let mut seen = vec![];
        for i in 0..7 {
            r.2 .0.set(i as f64 * 10.0);
            r.go();
            seen.push(r.say("[A][B][C]"));
        }
        assert_eq!(seen, ["111", "112", "113", "214", "215", "216", "317"]);
        assert_eq!(r.1.number("D"), Some(55.0));
    }
    #[test]
    fn substitutes() {
        for (text, pairs, regular, v) in [
            ("110", r#""1":"a","10":"b""#, false, "aa0"),
            ("110", r#""10":"b","1":"a""#, false, "ab"),
            ("a\"b", r#"'"':"-""#, false, "a-b"),
            ("", r#""":"nothing""#, false, "nothing"),
            ("x", r#""":"nothing""#, false, "x"),
            ("Red, Green", r#""^(\w+), (\w+)$":"\2 \1 \0 \7","Red":"Blue""#, true, "Green Blue Blue, Green "),
            ("price", r#""(?=p)(.)":"$1""#, true, "$1rice"),
            ("same", r#""(":"x","same":"ok""#, true, "ok"),
            ("same", r#""broken"#, false, "same"),
        ] {
            assert_eq!(replace(text.into(), pairs, regular), v, "{pairs}");
        }
    }
    #[test]
    fn what_is_to_be_done() {
        let mut r = run(r#"
[C]
Measure=CPU
IfAboveValue=49
IfAboveAction=[Above [C]]
IfCondition=(C < 30) || (C > 90)
IfTrueAction=[Yes]
IfFalseAction=[No]
IfCondition2=C = 80
IfTrueAction2=[Eighty]
IfMatch=^2
IfNotMatchAction=[NotTwo]
OnChangeAction=[Changed]
[T]
Measure=Calc
OnUpdateAction=[Tick]
"#);
        assert_eq!(r.go(), ["[Yes]", "[Tick]"]);
        assert_eq!(r.go(), ["[Tick]"]);
        r.2 .0.set(80.0);
        assert_eq!(r.go(), ["[Above [C]]", "[No]", "[Eighty]", "[NotTwo]", "[Changed]", "[Tick]"]);
        r.0.ini.sections[0].set("IfConditionMode", "1");
        assert_eq!(r.go(), ["[No]", "[Eighty]", "[Tick]"]);
        r.0.ini.sections[0].set("Disabled", "1");
        r.1.changed(Some("C"));
        assert_eq!(r.go(), ["[Tick]"]);
        assert_eq!((r.1.number("C"), r.1.text("C")), (Some(0.0), Some("80")));
    }
    #[test]
    fn loops() {
        let mut r = run("[A]\nMeasure=Loop\nStartValue=1\nEndValue=6\nIncrement=2\n[B]\nMeasure=Loop\nStartValue=3\nEndValue=1\nIncrement=-1\nLoopCount=1");
        let seen: Vec<String> = (0..6)
            .map(|_| {
                r.go();
                r.say("[A][B]")
            })
            .collect();
        assert_eq!(seen, ["13", "32", "51", "61", "11", "31"]);
    }
    #[test]
    fn clocks() {
        let mut r = run("
[Now]
Measure=Time
[Day]
Measure=Time
Format=%#H and %A
[Tokyo]
Measure=Time
TimeZone=9
Format=%F %H:%M %z
[Read]
Measure=Time
TimeStamp=3 May 2026
TimeStampFormat=%d %B %Y
Format=%a
[Summer]
Measure=Time
TimeStamp=DSTNextStart
Format=%F
[Same]
Measure=Time
TimeStamp=[Now:Timestamp]
Format=%H:%M:%S
DynamicVariables=1
[Up]
Measure=Uptime
[Hours]
Measure=Uptime
Format=%3!i! h %2!02i!
[Given]
Measure=Uptime
SecondsValue=3661
Format=%3!02i!:%2!02i!:%1!02i!");
        r.go();
        assert_eq!(r.say("[Now]|[Day]|[Tokyo]|[Read]|[Summer]|[Same]"), "21:36:27|21 and Tuesday|2026-12-30 01:06 +0900|Sun|2027-03-28|21:36:27");
        assert_eq!(r.say("[Up]|[Hours]|[Given]"), "2d 3:04|51 h 04|01:01:01");
        assert_eq!(r.1.number("Day"), Some(21.0));
    }
    #[test]
    fn chance() {
        let mut r = run("[A]\nMeasure=Calc\nFormula=Random\nLowBound=1\nHighBound=5\nUpdateRandom=1\nUniqueRandom=1\n[B]\nMeasure=Calc\nFormula=Random + 0.5");
        let mut seen = vec![];
        for _ in 0..5 {
            r.go();
            seen.push(r.1.number("A").unwrap() as i64);
        }
        let first = r.1.number("B");
        r.go();
        assert_eq!(first, r.1.number("B"));
        seen.sort();
        assert_eq!(seen, [1, 2, 3, 4, 5]);
    }
    #[test]
    fn meters_can_be_asked_too() {
        let mut r = run("[M]\nMeter=String");
        r.1.places.insert("m".into(), skew_shapes::rect(3.0, 4.0, 10.0, 20.0));
        assert_eq!(r.say("[M:X] [M:yh] [M:W] [M:q] [M]"), "3 24 10 [M:q] [M]");
        r.go();
    }
}
