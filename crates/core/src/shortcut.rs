//! Shortcuts with the Windows key that open something of Skew, and can be changed.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// What a shortcut opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Place {
    Search,
    Quick,
    Sound,
    Tray,
    Home,
    Notifications,
    Todo,
    Clips,
    Settings,
    Power,
}
impl Place {
    pub const ALL: [Place; 10] = [Place::Search, Place::Quick, Place::Sound, Place::Tray, Place::Home, Place::Notifications, Place::Todo, Place::Clips, Place::Settings, Place::Power];
    /// Win+X stays with Windows, whose menu there has things of its own.
    fn usual(self) -> Chord {
        let key = |c: char| Chord { vk: c as u16, ..Chord::NONE };
        match self {
            Place::Search => key('S'),
            Place::Quick => key('A'),
            Place::Sound => Chord { ctrl: true, ..key('V') },
            Place::Tray => key('B'),
            Place::Home => key('C'),
            Place::Notifications => key('N'),
            Place::Todo => key('T'),
            Place::Clips => key('V'),
            Place::Settings => Chord { vk: COMMA, ..Chord::NONE },
            Place::Power => Chord::NONE,
        }
    }
}

const COMMA: u16 = 0xBC;
const PERIOD: u16 = 0xBE;
const F1: u16 = 0x70;

/// What is pressed together with the Windows key.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Chord {
    /// Virtual key of Windows; 0 for no shortcut at all.
    pub vk: u16,
    pub ctrl: bool,
    pub shift: bool,
}
impl Chord {
    pub const NONE: Chord = Chord { vk: 0, ctrl: false, shift: false };
    /// Letters, F1 to F12, comma and full stop. Not what nobody can take from Windows (Win+L), nor what screenshots need.
    pub fn allowed(self) -> bool {
        let key = matches!(self.vk, 0x41..=0x5A | 0x70..=0x7B | COMMA | PERIOD);
        key && self.vk != 'L' as u16 && !(self.vk == 'S' as u16 && self.shift && !self.ctrl)
    }
    /// In one number, for the thread that watches the keys.
    pub fn pack(self) -> u32 {
        self.vk as u32 | (self.ctrl as u32) << 16 | (self.shift as u32) << 17
    }
    pub fn unpack(n: u32) -> Chord {
        Chord { vk: n as u16, ctrl: n >> 16 & 1 == 1, shift: n >> 17 & 1 == 1 }
    }
    fn parse(s: &str) -> Option<Chord> {
        if s == "none" {
            return Some(Chord::NONE);
        }
        let mut c = Chord::NONE;
        for part in s.split('+').map(|p| p.trim().to_ascii_lowercase()) {
            match part.as_str() {
                "win" => {}
                "ctrl" => c.ctrl = true,
                "shift" => c.shift = true,
                "comma" => c.vk = COMMA,
                "period" => c.vk = PERIOD,
                k if k.len() == 1 => c.vk = k.as_bytes()[0].to_ascii_uppercase() as u16,
                k => c.vk = F1 - 1 + k.strip_prefix('f')?.parse::<u16>().ok().filter(|n| (1..=12).contains(n))?,
            }
        }
        c.allowed().then_some(c)
    }
    fn write(self) -> String {
        match self.vk {
            0 => "none".into(),
            COMMA => self.with("comma", "+").to_lowercase(),
            PERIOD => self.with("period", "+").to_lowercase(),
            _ => self.with(&self.key(), "+").to_lowercase(),
        }
    }
    fn key(self) -> String {
        match self.vk {
            COMMA => ",".into(),
            PERIOD => ".".into(),
            0x70..=0x7B => format!("F{}", self.vk - F1 + 1),
            k => char::from(k as u8).to_string(),
        }
    }
    fn with(self, key: &str, plus: &str) -> String {
        ["Win", if self.ctrl { "Ctrl" } else { "" }, if self.shift { "Shift" } else { "" }, key].into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join(plus)
    }
}
/// As people read it.
impl std::fmt::Display for Chord {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(&if self.vk == 0 { "–".into() } else { self.with(&self.key(), " + ") })
    }
}

/// Only what differs from the usual ones is kept.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Shortcuts(BTreeMap<Place, String>);
impl Shortcuts {
    pub fn of(&self, p: Place) -> Chord {
        self.0.get(&p).and_then(|s| Chord::parse(s)).unwrap_or(p.usual())
    }
    /// Whatever else had the same keys loses them.
    pub fn set(&mut self, p: Place, c: Chord) {
        for other in Place::ALL {
            if other != p && c.vk != 0 && self.of(other) == c {
                self.put(other, Chord::NONE);
            }
        }
        self.put(p, c);
    }
    fn put(&mut self, p: Place, c: Chord) {
        if c == p.usual() {
            self.0.remove(&p);
        } else {
            self.0.insert(p, c.write());
        }
    }
    pub fn usual(&self) -> bool {
        self.0.is_empty()
    }
    pub fn all(&self) -> [Chord; Place::ALL.len()] {
        Place::ALL.map(|p| self.of(p))
    }
    /// A file written by hand may say nonsense, or give two places the same keys.
    pub fn repair(&mut self) {
        self.0.retain(|_, s| Chord::parse(s).is_some());
        let mut seen: Vec<Chord> = vec![];
        for p in Place::ALL {
            let c = self.of(p);
            if c.vk != 0 && seen.contains(&c) {
                self.put(p, Chord::NONE);
            }
            seen.push(c);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn written_and_read_again() {
        for s in ["win+a", "win+ctrl+v", "win+ctrl+shift+f12", "win+comma", "win+shift+period", "none"] {
            assert_eq!(Chord::parse(s).unwrap().write(), s);
        }
        for s in ["", "win", "win+l", "win+shift+s", "win+1", "win+f13", "win+ü", "win+escape"] {
            assert_eq!(Chord::parse(s), None, "{s}");
        }
        for c in Shortcuts::default().all() {
            assert_eq!(Chord::unpack(c.pack()), c);
        }
        assert_eq!(Shortcuts::default().of(Place::Sound).to_string(), "Win + Ctrl + V");
    }
    #[test]
    fn two_places_never_share_keys() {
        let mut s = Shortcuts::default();
        s.set(Place::Home, Place::Quick.usual());
        assert_eq!((s.of(Place::Home).to_string(), s.of(Place::Quick)), ("Win + A".into(), Chord::NONE));
        // Both without keys is no conflict.
        s.set(Place::Tray, Chord::NONE);
        assert_eq!(s.of(Place::Quick), Chord::NONE);
        s.set(Place::Quick, Place::Quick.usual());
        s.set(Place::Home, Place::Home.usual());
        s.set(Place::Tray, Place::Tray.usual());
        assert!(s.usual());
    }
    #[test]
    fn a_file_with_mistakes() {
        let c = crate::config::Config::parse("[shortcuts]\nquick = \"win+n\"\nhome = \"hello\"\nnowhere = \"win+j\"\npower = \"win+x\"\n");
        assert_eq!(c.shortcuts.of(Place::Quick).to_string(), "Win + N");
        assert_eq!(c.shortcuts.of(Place::Notifications), Chord::NONE, "the first one keeps them");
        assert_eq!((c.shortcuts.of(Place::Home), c.shortcuts.of(Place::Power).vk), (Place::Home.usual(), 'X' as u16));
        assert_eq!(crate::config::Config::parse(&c.text().unwrap()), c);
    }
}
