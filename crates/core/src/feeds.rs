//! Parsers for the few things that come from the network, and for Steam's own files.
use crate::date::Date;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Town {
    pub name: String,
    pub region: String,
    pub lat: f64,
    pub lon: f64,
}

/// Open-Meteo's geocoding answer: every town of that name, so the user can pick.
pub fn towns(json: &str) -> Vec<Town> {
    let v: Value = serde_json::from_str(json).unwrap_or_default();
    let s = |x: &Value, k: &str| x.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    v["results"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|t| {
            let region = [s(t, "admin1"), s(t, "country")].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(", ");
            Some(Town { name: s(t, "name"), region, lat: t["latitude"].as_f64()?, lon: t["longitude"].as_f64()? })
        })
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sky {
    Clear,
    Partly,
    Cloudy,
    Fog,
    Rain,
    Snow,
    Storm,
}

pub fn sky(code: i64) -> Sky {
    match code {
        0 | 1 => Sky::Clear,
        2 => Sky::Partly,
        45 | 48 => Sky::Fog,
        51..=67 | 80..=82 => Sky::Rain,
        71..=77 | 85 | 86 => Sky::Snow,
        95.. => Sky::Storm,
        _ => Sky::Cloudy,
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Weather {
    pub temp: f32,
    pub feels: f32,
    pub wind: f32,
    pub humidity: f32,
    pub sky: Sky,
    pub day: bool,
    /// Local hour, temperature, sky, chance of rain.
    pub hours: Vec<(u8, f32, Sky, f32)>,
    /// Date, low, high, sky.
    pub days: Vec<(Date, f32, f32, Sky)>,
}

pub fn weather(json: &str) -> Option<Weather> {
    let v: Value = serde_json::from_str(json).ok()?;
    let c = v.get("current")?;
    let f = |x: &Value| x.as_f64().unwrap_or(0.0) as f32;
    let now = c["time"].as_str()?;
    let h = &v["hourly"];
    let hours = h["time"]
        .as_array()?
        .iter()
        .enumerate()
        .filter(|(_, t)| t.as_str().is_some_and(|t| t >= now.get(..13).unwrap_or(now)))
        .take(24)
        .filter_map(|(i, t)| Some((t.as_str()?.get(11..13)?.parse().ok()?, f(&h["temperature_2m"][i]), sky(h["weather_code"][i].as_i64()?), f(&h["precipitation_probability"][i]))))
        .collect();
    let d = &v["daily"];
    let days = d["time"]
        .as_array()?
        .iter()
        .enumerate()
        .filter_map(|(i, t)| Some((Date::parse(t.as_str()?)?, f(&d["temperature_2m_min"][i]), f(&d["temperature_2m_max"][i]), sky(d["weather_code"][i].as_i64()?))))
        .collect();
    Some(Weather {
        temp: f(&c["temperature_2m"]),
        feels: f(&c["apparent_temperature"]),
        wind: f(&c["wind_speed_10m"]),
        humidity: f(&c["relative_humidity_2m"]),
        sky: sky(c["weather_code"].as_i64()?),
        day: c["is_day"].as_i64() != Some(0),
        hours,
        days,
    })
}

/// The public contributions calendar of a GitHub profile: `(date, level 0-4, count)`, oldest first.
pub fn contributions(html: &str) -> Vec<(Date, u8, u32)> {
    let attr = |tag: &str, k: &str| -> Option<String> {
        let s = tag.find(&format!("{k}=\""))? + k.len() + 2;
        Some(tag[s..].split('"').next()?.to_string())
    };
    let mut counts = std::collections::HashMap::new();
    for t in html.split("<tool-tip").skip(1) {
        let (Some(id), Some(text)) = (attr(t.split('>').next().unwrap_or(""), "for"), t.split('>').nth(1)) else { continue };
        let n = text.trim_start().split(' ').next().unwrap_or("").replace(',', "").parse::<u32>().unwrap_or(0);
        counts.insert(id, n);
    }
    let mut out: Vec<_> = html
        .split("<td")
        .skip(1)
        .filter_map(|t| {
            let tag = t.split('>').next()?;
            let date = Date::parse(&attr(tag, "data-date")?)?;
            let n = attr(tag, "id").and_then(|id| counts.get(&id).copied()).unwrap_or(0);
            Some((date, attr(tag, "data-level")?.parse().ok()?, n))
        })
        .collect();
    out.sort();
    out
}

/// What one unit of a currency costs in another, day by day, the newest last.
#[derive(Clone, Debug, PartialEq)]
pub struct Rate {
    pub code: String,
    pub days: Vec<f64>,
}
impl Rate {
    /// The newest one, and the one before it.
    pub fn last(&self) -> (f64, f64) {
        let now = self.days.last().copied().unwrap_or(1.0);
        (now, self.days.iter().rev().nth(1).copied().unwrap_or(now))
    }
    /// For a small picture, from 0 to 1.
    pub fn line(&self) -> Vec<f32> {
        let (lo, hi) = self.days.iter().fold((f64::MAX, f64::MIN), |(l, h), v| (l.min(*v), h.max(*v)));
        self.days.iter().map(|v| if hi > lo { ((v - lo) / (hi - lo)) as f32 } else { 0.5 }).collect()
    }
}
/// `USD, eur` as codes, the first one is what the others are measured in. Some common ones where nothing is said.
pub fn currencies(text: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for c in text.split(|c: char| !c.is_ascii_alphabetic()).filter(|c| c.len() == 3).map(str::to_ascii_uppercase) {
        if !out.contains(&c) {
            out.push(c);
        }
    }
    for c in ["USD", "EUR", "GBP", "INR", "JPY"] {
        // One alone has nothing to be compared with.
        if (out.len() < 2 || text.trim().is_empty()) && !out.iter().any(|o| o == c) {
            out.push(c.into());
        }
    }
    out.truncate(5);
    out
}
/// The rates of the European Central Bank, as Frankfurter hands them out to everybody.
pub fn rates_address(codes: &[String], from: Date) -> String {
    format!("https://api.frankfurter.dev/v1/{}..?base={}&symbols={}", from.key(), codes[0], codes[1..].join(","))
}
pub fn rates(json: &str, codes: &[String]) -> Vec<Rate> {
    let Ok(v) = serde_json::from_str::<Value>(json) else { return vec![] };
    let Some(days) = v["rates"].as_object() else { return vec![] };
    let mut keys: Vec<_> = days.keys().collect();
    keys.sort();
    let of = |code: &String| Rate { code: code.clone(), days: keys.iter().filter_map(|k| days[*k][code.as_str()].as_f64()).filter(|v| *v > 0.0).collect() };
    codes.iter().skip(1).map(of).filter(|r| !r.days.is_empty()).collect()
}

/// `"key" "value"` pairs anywhere in a Valve KeyValues file.
pub fn vdf<'a>(text: &'a str, key: &str) -> Vec<&'a str> {
    text.lines()
        .filter_map(|l| {
            let mut q = l.split('"');
            q.next()?;
            let k = q.next()?;
            q.next()?;
            let v = q.next()?;
            k.eq_ignore_ascii_case(key).then_some(v)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exchange_rates_are_read_in_the_order_they_were_asked_for() {
        let codes = currencies("usd, inr eur, dollars");
        assert_eq!(codes, ["USD", "INR", "EUR"]);
        assert_eq!(currencies(""), ["USD", "EUR", "GBP", "INR", "JPY"]);
        assert_eq!(currencies("EUR"), ["EUR", "USD"]);
        assert!(rates_address(&codes, Date::new(2026, 12, 1)).ends_with("/2026-12-01..?base=USD&symbols=INR,EUR"));
        let json = r#"{"amount":1.0,"base":"USD","start_date":"2026-12-22","end_date":"2026-12-24","rates":{"2026-12-24":{"EUR":0.85,"INR":90.5},"2026-12-22":{"EUR":0.84,"INR":90.0}}}"#;
        let r = rates(json, &codes);
        assert_eq!(r[0], Rate { code: "INR".into(), days: vec![90.0, 90.5] });
        assert_eq!((r[1].last(), r[1].line()), ((0.85, 0.84), vec![0.0, 1.0]));
        assert!(rates(r#"{"message":"not found"}"#, &codes).is_empty());
    }
    #[test]
    fn picks_a_london() {
        let t = towns(
            r#"{"results":[{"name":"London","admin1":"England","country":"United Kingdom","latitude":51.5,"longitude":-0.1},{"name":"London","admin1":"Ontario","country":"Canada","latitude":42.9,"longitude":-81.2}]}"#,
        );
        assert_eq!(t[1].region, "Ontario, Canada");
        assert!(towns("{}").is_empty() && towns("x").is_empty());
    }
    #[test]
    fn reads_weather() {
        let w = weather(
            r#"{"current":{"time":"2026-12-24T11:15","temperature_2m":5.1,"apparent_temperature":2.0,"wind_speed_10m":9,"relative_humidity_2m":80,"weather_code":61,"is_day":1},
          "hourly":{"time":["2026-12-24T10:00","2026-12-24T11:00","2026-12-24T12:00"],"temperature_2m":[4,5,6],"weather_code":[3,61,0],"precipitation_probability":[1,2,3]},
          "daily":{"time":["2026-12-24"],"temperature_2m_min":[1],"temperature_2m_max":[7],"weather_code":[95]}}"#,
        )
        .unwrap();
        assert_eq!((w.sky, w.hours.len(), w.hours[0].0, w.days[0].3), (Sky::Rain, 2, 11, Sky::Storm));
        assert!(weather("{}").is_none());
    }
    #[test]
    fn reads_contributions() {
        let h = r#"<td data-date="2026-12-24" id="d-0-1" data-level="3" role="x"></td><td data-date="2026-12-23" id="d-0-0" data-level="0"></td>
          <tool-tip id="t1" for="d-0-1" x>13 contributions on December 24th.</tool-tip><tool-tip for="d-0-0">No contributions on December 23rd.</tool-tip>"#;
        assert_eq!(contributions(h), [(Date::new(2026, 12, 23), 0, 0), (Date::new(2026, 12, 24), 3, 13)]);
    }
    #[test]
    fn reads_steam() {
        assert_eq!(vdf("\"AppState\"\n{\n\t\"appid\"\t\t\"322170\"\n\t\"name\"\t\t\"Geometry Dash\"\n}", "name"), ["Geometry Dash"]);
    }
}
