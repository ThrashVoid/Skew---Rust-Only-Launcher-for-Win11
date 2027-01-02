//! Moments as Windows counts them, in steps of 100 nanoseconds since 1601, and how skins write and read them.

pub const SECOND: i64 = 10_000_000;
const DAY: i64 = 86_400 * SECOND;
/// From 1601 to 1970.
const DAYS: i64 = 134_774;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Date {
    pub year: i64,
    pub month: i64,
    pub day: i64,
    pub hour: i64,
    pub minute: i64,
    pub second: i64,
}
impl Date {
    pub fn of(ticks: i64) -> Date {
        let (days, rest) = (ticks.div_euclid(DAY) - DAYS, ticks.rem_euclid(DAY) / SECOND);
        // Years are counted from the first of March, so that a leap day comes last.
        let z = days + 719_468;
        let (era, doe) = (z.div_euclid(146_097), z.rem_euclid(146_097));
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let month = if mp < 10 { mp + 3 } else { mp - 9 };
        Date { year: yoe + era * 400 + (month <= 2) as i64, month, day: doy - (153 * mp + 2) / 5 + 1, hour: rest / 3600, minute: rest / 60 % 60, second: rest % 60 }
    }
    /// Days since 1970.
    fn days(&self) -> i64 {
        let y = self.year - (self.month <= 2) as i64;
        let (era, yoe) = (y.div_euclid(400), y.rem_euclid(400));
        let doy = (153 * ((self.month + 9) % 12) + 2) / 5 + self.day - 1;
        era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
    }
    pub fn ticks(&self) -> i64 {
        (self.days() + DAYS) * DAY + (self.hour * 3600 + self.minute * 60 + self.second) * SECOND
    }
    /// 0 is Sunday.
    pub fn weekday(&self) -> i64 {
        (self.days() + 4).rem_euclid(7)
    }
    /// 0 is the first of January.
    fn yearday(&self) -> i64 {
        self.days() - Date { month: 1, day: 1, ..*self }.days()
    }
    /// The year and the number of the week that ISO 8601 puts it in.
    fn week(&self) -> (i64, i64) {
        let thursday = self.days() + 3 - (self.weekday() + 6) % 7;
        let year = Date::of((thursday + DAYS) * DAY).year;
        (year, (thursday - Date { year, month: 1, day: 1, ..Date::default() }.days()) / 7 + 1)
    }
}

/// Names of days and months in a language.
#[derive(Clone, Debug, PartialEq)]
pub struct Words {
    /// From Sunday on, long and short.
    pub days: [Vec<String>; 2],
    pub months: [Vec<String>; 2],
    pub halves: [String; 2],
}
impl Words {
    pub fn english() -> Words {
        let list = |s: &str| s.split(' ').map(String::from).collect::<Vec<_>>();
        let days = list("Sunday Monday Tuesday Wednesday Thursday Friday Saturday");
        let months = list("January February March April May June July August September October November December");
        let short = |v: &[String]| v.iter().map(|s| s[..3].to_string()).collect::<Vec<_>>();
        Words { days: [days.clone(), short(&days)], months: [months.clone(), short(&months)], halves: ["AM".into(), "PM".into()] }
    }
}
/// What a language writes in its own way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Own {
    Date,
    LongDate,
    Time,
}
pub struct Style<'a> {
    pub words: &'a Words,
    /// Minutes east of Greenwich, and what the zone is called.
    pub offset: i64,
    pub zone: &'a str,
    pub own: &'a dyn Fn(Own, i64) -> Option<String>,
}

/// Write a moment as `format` says.
pub fn write(ticks: i64, format: &str, s: &Style) -> String {
    let d = Date::of(ticks);
    let half = if d.hour % 12 == 0 { 12 } else { d.hour % 12 };
    let own = |o, plain: &str| (s.own)(o, ticks).unwrap_or_else(|| write(ticks, plain, s));
    let name = |v: &[Vec<String>; 2], short: bool, i: i64| v[short as usize].get(i as usize).cloned().unwrap_or_default();
    let mut out = String::new();
    let mut c = format.chars().peekable();
    while let Some(a) = c.next() {
        if a != '%' {
            out.push(a);
            continue;
        }
        let bare = c.next_if_eq(&'#').is_some();
        if !bare {
            c.next_if(|c| matches!(c, 'E' | 'O'));
        }
        let Some(code) = c.next() else {
            out.push('%');
            break;
        };
        let n = |v: i64, wide: usize| if bare { v.to_string() } else { format!("{v:0wide$}") };
        out += &match code {
            'a' | 'A' => name(&s.words.days, code == 'a', d.weekday()),
            'b' | 'B' | 'h' => name(&s.words.months, code != 'B', d.month - 1),
            'c' => format!("{} {}", own(if bare { Own::LongDate } else { Own::Date }, "%m/%d/%y"), own(Own::Time, "%H:%M:%S")),
            'x' => own(if bare { Own::LongDate } else { Own::Date }, "%m/%d/%y"),
            'X' => own(Own::Time, "%H:%M:%S"),
            'C' => n(d.year.div_euclid(100), 2),
            'd' => n(d.day, 2),
            'D' => write(ticks, "%m/%d/%y", s),
            'e' if bare => d.day.to_string(),
            'e' => format!("{:2}", d.day),
            'F' => write(ticks, "%Y-%m-%d", s),
            'g' => n(d.week().0.rem_euclid(100), 2),
            'G' => d.week().0.to_string(),
            'H' => n(d.hour, 2),
            'I' => n(half, 2),
            'j' => n(d.yearday() + 1, 3),
            'm' => n(d.month, 2),
            'M' => n(d.minute, 2),
            'n' => "\n".into(),
            'p' => s.words.halves[(d.hour >= 12) as usize].clone(),
            'r' => write(ticks, "%I:%M:%S %p", s),
            'R' => write(ticks, "%H:%M", s),
            'S' => n(d.second, 2),
            't' => "\t".into(),
            'T' => write(ticks, "%H:%M:%S", s),
            'u' => (if d.weekday() == 0 { 7 } else { d.weekday() }).to_string(),
            'U' => n((d.yearday() + 7 - d.weekday()) / 7, 2),
            'V' => n(d.week().1, 2),
            'w' => d.weekday().to_string(),
            'W' => n((d.yearday() + 7 - (d.weekday() + 6) % 7) / 7, 2),
            'y' => n(d.year.rem_euclid(100), 2),
            'Y' => d.year.to_string(),
            'z' => format!("{}{:02}{:02}", if s.offset < 0 { '-' } else { '+' }, s.offset.abs() / 60, s.offset.abs() % 60),
            'Z' => s.zone.into(),
            '%' => "%".into(),
            // Nothing that is known: as it is written.
            o => format!("%{}{o}", if bare { "#" } else { "" }),
        };
    }
    out
}

/// Read what `format` describes. With a time zone in it the result is that of Greenwich.
pub fn read(text: &str, format: &str, words: &Words) -> Option<i64> {
    let mut r = Reading { t: text.trim(), d: Date { year: 1900, month: 1, day: 1, ..Date::default() }, late: None, zone: 0, words };
    r.go(format)?;
    let d = &mut r.d;
    if let Some(late) = r.late {
        d.hour = d.hour % 12 + if late { 12 } else { 0 };
    }
    ((1..=12).contains(&d.month) && (1..=31).contains(&d.day) && d.hour < 24 && d.minute < 60 && d.second < 61).then(|| d.ticks() - r.zone * 60 * SECOND)
}
struct Reading<'a> {
    t: &'a str,
    d: Date,
    late: Option<bool>,
    zone: i64,
    words: &'a Words,
}
impl Reading<'_> {
    fn number(&mut self, most: usize) -> Option<i64> {
        self.t = self.t.trim_start();
        let n = self.t.bytes().take(most).take_while(u8::is_ascii_digit).count();
        let v = self.t[..n].parse().ok()?;
        self.t = &self.t[n..];
        Some(v)
    }
    /// Which of the names comes next, the long one if both do.
    fn name(&mut self, lists: &[Vec<String>]) -> Option<i64> {
        let low = self.t.to_lowercase();
        let (len, i) = lists.iter().flat_map(|l| l.iter().enumerate()).filter(|(_, n)| !n.is_empty() && low.starts_with(&n.to_lowercase())).map(|(i, n)| (n.len(), i)).max()?;
        self.t = self.t.get(len..)?;
        Some(i as i64)
    }
    fn go(&mut self, format: &str) -> Option<()> {
        let mut c = format.chars();
        while let Some(a) = c.next() {
            if a.is_whitespace() {
                self.t = self.t.trim_start();
                continue;
            }
            if a != '%' {
                self.t = self.t.strip_prefix(a)?;
                continue;
            }
            let mut code = c.next()?;
            if matches!(code, '#' | 'E' | 'O') {
                code = c.next()?;
            }
            match code {
                'a' | 'A' => drop(self.name(&self.words.days)?),
                'b' | 'B' | 'h' => self.d.month = self.name(&self.words.months)? + 1,
                'd' | 'e' => self.d.day = self.number(2)?,
                'D' => self.go("%m/%d/%y")?,
                'F' => self.go("%Y-%m-%d")?,
                'H' | 'I' => self.d.hour = self.number(2)?,
                'j' => {
                    (self.d.month, self.d.day) = {
                        let n = self.number(3)?;
                        let d = Date::of(Date { month: 1, day: 1, ..self.d }.ticks() + (n - 1) * DAY);
                        (d.month, d.day)
                    }
                }
                'm' => self.d.month = self.number(2)?,
                'M' => self.d.minute = self.number(2)?,
                'n' | 't' => self.t = self.t.trim_start(),
                'p' => self.late = Some(self.name(std::slice::from_ref(&self.words.halves.to_vec()))? == 1),
                'r' => self.go("%I:%M:%S %p")?,
                'R' => self.go("%H:%M")?,
                'S' => self.d.second = self.number(2)?,
                'T' => self.go("%H:%M:%S")?,
                'u' | 'w' => drop(self.number(1)?),
                'y' => {
                    let y = self.number(2)?;
                    self.d.year = y + if y < 69 { 2000 } else { 1900 };
                }
                'Y' => self.d.year = self.number(4)?,
                'z' => {
                    if let Some(rest) = self.t.strip_prefix(['Z', 'z']) {
                        self.t = rest;
                        continue;
                    }
                    let west = self.t.starts_with('-');
                    self.t = self.t.strip_prefix(['+', '-'])?;
                    let h = self.number(2)?;
                    self.t = self.t.strip_prefix(':').unwrap_or(self.t);
                    self.zone = (h * 60 + self.number(2).unwrap_or(0)) * if west { -1 } else { 1 };
                }
                'Z' => self.zone = zone(&mut self.t)?,
                '%' => self.t = self.t.strip_prefix('%')?,
                _ => return None,
            }
        }
        Some(())
    }
}
/// The short names of time zones that dates on the web are written with.
fn zone(t: &mut &str) -> Option<i64> {
    let n = t.bytes().take_while(u8::is_ascii_alphabetic).count();
    let hours = match t[..n].to_uppercase().as_str() {
        "GMT" | "UTC" | "Z" => 0,
        "EDT" => -4,
        "EST" | "CDT" => -5,
        "CST" | "MDT" => -6,
        "MST" | "PDT" => -7,
        "PST" => -8,
        _ => return None,
    };
    *t = &t[n..];
    Some(hours * 60)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn at(year: i64, month: i64, day: i64, hour: i64, minute: i64, second: i64) -> i64 {
        Date { year, month, day, hour, minute, second }.ticks()
    }
    fn say(t: i64, f: &str) -> String {
        write(t, f, &Style { words: &Words::english(), offset: -330, zone: "Here", own: &|_, _| None })
    }
    #[test]
    fn days_there_and_back() {
        assert_eq!(at(1601, 1, 1, 0, 0, 0), 0);
        assert_eq!(at(1970, 1, 1, 0, 0, 0), 116_444_736_000_000_000);
        for d in (0..400_000).step_by(37) {
            let t = d * DAY + 12_345 * SECOND;
            assert_eq!(Date::of(t).ticks(), t);
        }
    }
    #[test]
    fn written() {
        let t = at(2026, 1, 4, 0, 5, 9);
        for (f, v) in [
            ("%A, %B %#d, %Y", "Sunday, January 4, 2026"),
            ("%a %b %d %e|%H:%M:%S", "Sun Jan 04  4|00:05:09"),
            ("%#I:%M %p", "12:05 AM"),
            ("%j %U %W %V %G %u %w", "004 01 00 01 2026 7 0"),
            ("%F %D %z %Z", "2026-01-04 01/04/26 -0530 Here"),
            ("%c", "01/04/26 00:05:09"),
            ("100%% %Q %", "100% %Q %"),
            ("%Oy", "26"),
        ] {
            assert_eq!(say(t, f), v, "{f}");
        }
        assert_eq!(say(at(2027, 1, 1, 13, 0, 0), "%V %G %I%p"), "53 2026 01PM");
    }
    #[test]
    fn read_back() {
        let r = |t, f| read(t, f, &Words::english());
        assert_eq!(r("Tue, 29 Dec 2026 16:06:27 +0530", "%a, %d %b %Y %H:%M:%S %z"), Some(at(2026, 12, 29, 10, 36, 27)));
        assert_eq!(r("2026-12-29T16:06:27Z", "%Y-%m-%dT%H:%M:%S%z"), Some(at(2026, 12, 29, 16, 6, 27)));
        assert_eq!(r("may 3 2026 12:10 am", "%B %d %Y %I:%M %p"), Some(at(2026, 5, 3, 0, 10, 0)));
        assert_eq!(r("2026 060", "%Y %j"), Some(at(2026, 3, 1, 0, 0, 0)));
        for (t, f) in [("x", "%Y"), ("13", "%m"), ("", "%d"), ("1 ä", "%d %B"), ("5", "%"), ("5 +", "%d %z")] {
            assert_eq!(r(t, f), None, "{t}");
        }
    }
}
