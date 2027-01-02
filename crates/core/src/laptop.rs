//! Laptop mode: what changes while the computer runs on its battery.
use crate::config::{HoldKey, Laptop, When};

/// What is in force right now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Now {
    pub on: bool,
    /// Glass that need not follow what is behind it, and nothing that moves without being asked.
    pub light: bool,
    pub save: Saving,
}

/// Where Windows should save energy. It keeps a power mode for each of the two.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Saving {
    pub plugged: bool,
    pub battery: bool,
}

/// `plugged` is `None` on a computer without a battery. There is no laptop mode there, whatever the settings say.
pub fn now(cfg: &Laptop, plugged: Option<bool>) -> Now {
    let on = match (cfg.when, plugged) {
        (_, None) | (When::Never, _) => false,
        (When::Always, _) => true,
        (When::OnBattery, Some(plugged)) => !plugged,
    };
    let save = on && cfg.save;
    Now { on, light: on && cfg.light, save: Saving { plugged: save && cfg.when == When::Always, battery: save } }
}

impl HoldKey {
    /// Not translated: it is what stands on the key.
    pub fn name(self) -> &'static str {
        match self {
            HoldKey::CapsLock => "Caps Lock",
            HoldKey::RightCtrl => "Ctrl →",
            HoldKey::RightAlt => "Alt →",
            HoldKey::RightShift => "Shift →",
            HoldKey::LeftCtrl => "← Ctrl",
            HoldKey::LeftAlt => "← Alt",
        }
    }
}

/// The power modes that were there before, as they are kept in a file until they are put back.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Before {
    pub plugged: Option<u128>,
    pub battery: Option<u128>,
}

impl Before {
    pub fn is_empty(&self) -> bool {
        self.plugged.is_none() && self.battery.is_none()
    }
    pub fn text(&self) -> String {
        let line = |name: &str, v: Option<u128>| v.map_or(String::new(), |v| format!("{name} {v:032x}\n"));
        line("plugged", self.plugged) + &line("battery", self.battery)
    }
    pub fn parse(text: &str) -> Before {
        let find = |name: &str| text.lines().find_map(|l| l.trim().strip_prefix(name)).and_then(|v| u128::from_str_radix(v.trim(), 16).ok());
        Before { plugged: find("plugged "), battery: find("battery ") }
    }
}

/// What to do with one of the two power modes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Nothing,
    /// Remember this one, then save energy.
    Save(u128),
    /// Set this again and forget it.
    Back(u128),
    /// Somebody has chosen another one meanwhile, and that stays.
    Forget,
}

/// `now` is what Windows has, `kept` what was there before we changed it, and `saving` the mode we set.
pub fn step(want: bool, now: u128, kept: Option<u128>, saving: u128) -> Step {
    match (want, kept) {
        (true, None) if now != saving => Step::Save(now),
        (false, Some(was)) if now == saving => Step::Back(was),
        (false, Some(_)) => Step::Forget,
        _ => Step::Nothing,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_with_a_battery_and_only_when_wanted() {
        let auto = Laptop::default();
        assert_eq!(now(&auto, None), Now::default());
        assert_eq!(now(&auto, Some(true)), Now::default());
        assert_eq!(now(&auto, Some(false)), Now { on: true, light: true, save: Saving { plugged: false, battery: true } });
        let always = Laptop { when: When::Always, ..auto.clone() };
        assert_eq!(now(&always, None), Now::default(), "a desktop computer");
        assert_eq!(now(&always, Some(true)).save, Saving { plugged: true, battery: true });
        let never = Laptop { when: When::Never, ..auto.clone() };
        assert_eq!(now(&never, Some(false)), Now::default());
        let plain = Laptop { light: false, save: false, ..auto };
        assert_eq!(now(&plain, Some(false)), Now { on: true, ..Now::default() });
    }

    #[test]
    fn what_was_there_comes_back_unless_somebody_chose_another() {
        const SAVER: u128 = 1;
        assert_eq!(step(true, 5, None, SAVER), Step::Save(5));
        assert_eq!(step(true, SAVER, Some(5), SAVER), Step::Nothing, "asked twice");
        assert_eq!(step(false, SAVER, Some(5), SAVER), Step::Back(5));
        assert_eq!(step(false, 7, Some(5), SAVER), Step::Forget);
        assert_eq!(step(true, 7, Some(5), SAVER), Step::Nothing, "a choice made meanwhile is not fought");
        assert_eq!(step(true, SAVER, None, SAVER), Step::Nothing, "saved already, so there is nothing to put back");
        assert_eq!(step(false, SAVER, None, SAVER), Step::Nothing);
    }

    #[test]
    fn the_note_survives_a_round_trip_and_damage() {
        let all = [Before::default(), Before { plugged: Some(0), battery: None }, Before { plugged: Some(3), battery: Some(u128::MAX) }];
        for b in all {
            assert_eq!(Before::parse(&b.text()), b);
        }
        assert!(Before::parse("").is_empty() && Before::parse("battery xyz\nplugged").is_empty());
        assert_eq!(Before::parse("rubbish\nbattery 0f\r\n"), Before { plugged: None, battery: Some(15) });
    }
}
