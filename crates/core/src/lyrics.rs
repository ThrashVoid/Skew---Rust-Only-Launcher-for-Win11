//! Words of a song with the moment each line is sung: reading them, and choosing the right ones.
use crate::search::encode;
use serde_json::Value;

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    /// Seconds from the beginning of the song.
    pub at: f64,
    /// Empty while nobody sings.
    pub text: String,
}

/// Lyrics for a song of another length belong to another recording, and would drift.
const OFF: f64 = 5.0;
/// No song has more. Whatever has is not lyrics.
const MOST: usize = 2000;

/// The line that is sung at this moment, if the first one has begun.
pub fn current(lines: &[Line], now: f64) -> Option<usize> {
    lines.partition_point(|l| l.at <= now).checked_sub(1)
}
/// When the next line begins.
pub fn next(lines: &[Line], now: f64) -> Option<f64> {
    lines.get(lines.partition_point(|l| l.at <= now)).map(|l| l.at)
}

/// The LRC format: `[01:02.34] words`, where a line sung more than once has several times in front.
pub fn lrc(s: &str) -> Vec<Line> {
    let mut out = vec![];
    for line in s.lines() {
        let (mut rest, mut times) = (line.trim(), vec![]);
        while let Some((tag, after)) = rest.strip_prefix('[').and_then(|r| r.split_once(']')) {
            let Some(t) = time(tag) else { break };
            times.push(t);
            rest = after.trim_start();
        }
        out.extend(times.into_iter().map(|at| Line { at, text: plain(rest) }));
    }
    tidy(out)
}
fn time(s: &str) -> Option<f64> {
    let (m, s) = s.split_once(':')?;
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit() || b == b'.' || b == b':');
    // Some write the hundredths after a second colon.
    (digits(m) && digits(s)).then(|| Some(m.parse::<u32>().ok()? as f64 * 60.0 + s.replacen(':', ".", 1).parse::<f64>().ok()?))?
}
/// Without the times of single words, `<01:02.34>`.
fn plain(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find('<') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        match rest.find('>').filter(|e| time(&rest[1..*e]).is_some()) {
            Some(e) => rest = &rest[e + 1..],
            None => {
                out.push('<');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}
/// In order, and nothing if no words are left.
fn tidy(mut lines: Vec<Line>) -> Vec<Line> {
    lines.retain(|l| l.at.is_finite() && l.at >= 0.0);
    lines.sort_by(|a, b| a.at.total_cmp(&b.at));
    lines.truncate(MOST);
    if lines.iter().all(|l| l.text.is_empty()) {
        lines.clear();
    }
    lines
}

/// What to ask for, without what players add to the name of a song.
#[derive(Clone, Debug, PartialEq)]
pub struct Song {
    pub title: String,
    pub artist: String,
    /// In seconds.
    pub length: f64,
}
impl Song {
    /// `None` when too little is known to find the right one.
    pub fn new(title: &str, artist: &str, length: f64) -> Option<Song> {
        let s = Song { title: name(title), artist: artist.trim().trim_end_matches(" - Topic").to_string(), length };
        (!s.title.is_empty() && !s.artist.is_empty() && length >= 20.0).then_some(s)
    }
    /// Addresses at LRCLIB, the best first: this very recording, then whatever has the name.
    pub fn addresses(&self) -> [String; 2] {
        let (t, a) = (encode(&self.title), encode(&self.artist));
        [format!("https://lrclib.net/api/get?track_name={t}&artist_name={a}&duration={}", self.length.round()), format!("https://lrclib.net/api/search?track_name={t}&artist_name={a}")]
    }
    /// The lines in an answer to one of them.
    pub fn read(&self, json: &str) -> Vec<Line> {
        let v: Value = serde_json::from_str(json).unwrap_or_default();
        let all = match &v {
            Value::Array(a) => a.iter().collect(),
            v => vec![v],
        };
        let off = |r: &Value| r["duration"].as_f64().map_or(f64::MAX, |d| (d - self.length).abs());
        let mut fit: Vec<(f64, Vec<Line>)> = all.into_iter().filter(|r| off(r) <= OFF).filter_map(|r| Some((off(r), lrc(r["syncedLyrics"].as_str()?)))).filter(|r| !r.1.is_empty()).collect();
        fit.sort_by(|a, b| a.0.total_cmp(&b.0));
        fit.into_iter().next().map_or(vec![], |r| r.1)
    }
}
/// "Song (Official Video)" is the song called "Song". Other brackets belong to the name: "(Live)" is not the same.
fn name(title: &str) -> String {
    let mut s = title.trim().to_string();
    for (open, close) in [('(', ')'), ('[', ']')] {
        while let Some((i, j)) = s.char_indices().filter(|c| c.1 == open).find_map(|(i, _)| {
            let j = i + s[i..].find(close)?;
            let inner = s[i..j].to_lowercase();
            ["official", "lyric", "music video", "audio", "visuali"].iter().any(|w| inner.contains(w)).then_some((i, j))
        }) {
            s.replace_range(i..=j, "");
        }
    }
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// What SkewPlay writes down about the song it plays: where the lyrics are, and how far they are to be shifted.
pub fn playing(json: &str, title: &str) -> Option<(String, f64)> {
    let v: Value = serde_json::from_str(json).ok()?;
    (v["version"] == 1 && v["title"] == title).then_some(())?;
    Some((v["lyrics"].as_str()?.to_string(), v["lyricsOffset"].as_f64().unwrap_or(0.0)))
}
/// Whether the song SkewPlay wrote down plays at a moment, in seconds since 1970. One that must have ended since does not:
/// then SkewPlay was ended in the middle of it.
pub fn plays(json: &str, now: f64) -> bool {
    let v: Value = serde_json::from_str(json).unwrap_or_default();
    let n = |k: &str| v[k].as_f64().filter(|n| n.is_finite()).unwrap_or(0.0);
    let speed = if n("speed") > 0.0 { n("speed") } else { 1.0 };
    let over = n("duration") > 0.0 && n("position") + (now - n("at")).max(0.0) * speed > n("duration") + 20.0;
    v["playing"] == true && v["id"].as_str().is_some_and(|i| !i.is_empty()) && !over
}
/// The lyrics themselves. A shift of a second means that the words are a second late.
pub fn theirs(json: &str, shift: f64) -> Vec<Line> {
    let v: Value = serde_json::from_str(json).unwrap_or_default();
    let line = |l: &Value| Some(Line { at: (l["time"].as_f64()? - shift).max(0.0), text: plain(l["text"].as_str()?) });
    tidy(v["lines"].as_array().map_or(vec![], |a| a.iter().filter_map(line).collect()))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn line(at: f64, text: &str) -> Line {
        Line { at, text: text.into() }
    }
    #[test]
    fn reads_lrc() {
        let s = "[ar: Somebody]\n[00:12.50] First\n[00:20.00][01:05.5] Again and  again\n[00:30:25] <00:30.25> Word <00:31.00> by word\n[00:40.00]\nno time\n[xx:1] no";
        assert_eq!(lrc(s), [line(12.5, "First"), line(20.0, "Again and again"), line(30.25, "Word by word"), line(40.0, ""), line(65.5, "Again and again")]);
        assert_eq!(lrc("[00:01.00] I <3 you"), [line(1.0, "I <3 you")]);
        assert!(lrc("[00:01.00]\n[00:02.00]").is_empty());
        assert!(lrc("only words").is_empty());
    }
    #[test]
    fn a_song_that_must_be_over_does_not_play() {
        let s = r#"{"version":1,"id":"x","playing":true,"position":10.0,"at":1000.0,"duration":60.0,"speed":2.0}"#;
        assert_eq!([0.0, 1000.0, 1034.0, 1036.0].map(|t| plays(s, t)), [true, true, true, false]);
        assert!(!plays(&s.replace("true", "false"), 1000.0) && !plays(&s.replace("\"x\"", "\"\""), 1000.0) && !plays("{", 0.0));
        // A radio has no end.
        assert!(plays(&s.replace("60.0", "0"), 1e9));
    }
    #[test]
    fn knows_the_line() {
        let l = [line(5.0, "a"), line(10.0, "b")];
        assert_eq!([0.0, 5.0, 9.9, 10.0, 99.0].map(|t| current(&l, t)), [None, Some(0), Some(0), Some(1), Some(1)]);
        assert_eq!([0.0, 5.0, 10.0].map(|t| next(&l, t)), [Some(5.0), Some(10.0), None]);
        assert_eq!((current(&[], 3.0), next(&[], 3.0)), (None, None));
    }
    #[test]
    fn asks_for_the_song_itself() {
        let s = Song::new("Northern Lights (Official Video) [Lyrics]", "The Quiet Hours - Topic", 201.4).unwrap();
        assert_eq!((s.title.as_str(), s.artist.as_str()), ("Northern Lights", "The Quiet Hours"));
        assert_eq!(s.addresses()[0], "https://lrclib.net/api/get?track_name=Northern%20Lights&artist_name=The%20Quiet%20Hours&duration=201");
        assert_eq!(Song::new("Lights (Live)", "A", 100.0).unwrap().title, "Lights (Live)");
        assert_eq!(Song::new("Broken (official", "A", 100.0).unwrap().title, "Broken (official");
        // Too little to be sure.
        assert_eq!([Song::new("A", "", 100.0), Song::new("", "A", 100.0), Song::new("A", "A", 0.0)], [None, None, None]);
    }
    #[test]
    fn another_recording_is_refused() {
        let s = Song::new("A", "B", 200.0).unwrap();
        let one = r#"{"duration": 230, "syncedLyrics": "[00:01.00] far"}"#;
        assert!(s.read(one).is_empty());
        let many = r#"[{"duration": 204, "syncedLyrics": "[00:01.00] near"}, {"duration": 201, "syncedLyrics": "[00:01.00] nearest"}, {"duration": 200, "syncedLyrics": null}, {"syncedLyrics": "[00:01.00] unknown"}]"#;
        assert_eq!(s.read(many), [line(1.0, "nearest")]);
        for bad in ["", "null", "[]", "<html>", r#"{"code": 404}"#] {
            assert!(s.read(bad).is_empty(), "{bad}");
        }
    }
    #[test]
    fn reads_what_skewplay_writes() {
        let now = r#"{"version": 1, "title": "A", "lyrics": "C:\\x\\a.json", "lyricsOffset": 0.5}"#;
        assert_eq!(playing(now, "A"), Some((r"C:\x\a.json".into(), 0.5)));
        assert_eq!(playing(now, "B"), None);
        assert_eq!(playing(r#"{"version": 1, "title": "A", "lyrics": null}"#, "A"), None);
        assert_eq!(playing(r#"{"version": 2, "title": "A", "lyrics": "x"}"#, "A"), None);
        let file = r#"{"lines": [{"time": 4.5, "text": "two", "words": []}, {"time": 0.2, "text": "one"}, {"text": "no time"}]}"#;
        assert_eq!(theirs(file, 0.5), [line(0.0, "one"), line(4.0, "two")]);
    }
}
