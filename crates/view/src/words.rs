//! Subtitles from a file beside the film: SubRip (`.srt`) and WebVTT (`.vtt`).
use std::path::{Path, PathBuf};

pub const ENDINGS: [&str; 2] = ["srt", "vtt"];

#[derive(Clone, Debug, PartialEq)]
pub struct Cue {
    pub from: f64,
    pub to: f64,
    pub text: String,
}

/// In whatever way somebody has saved it.
pub fn decode(b: &[u8]) -> String {
    let wide = |b: &[u8], f: fn([u8; 2]) -> u16| String::from_utf16_lossy(&b.as_chunks::<2>().0.iter().map(|c| f(*c)).collect::<Vec<_>>());
    match b {
        [0xEF, 0xBB, 0xBF, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        [0xFF, 0xFE, rest @ ..] => wide(rest, u16::from_le_bytes),
        [0xFE, 0xFF, rest @ ..] => wide(rest, u16::from_be_bytes),
        // Old files are in the code page of western Windows, more often than in any other.
        _ => std::str::from_utf8(b).map_or_else(|_| b.iter().map(|c| western(*c)).collect(), String::from),
    }
}
fn western(c: u8) -> char {
    const HIGH: [char; 32] =
        ['€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž', '\u{8f}', '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}', 'ž', 'Ÿ'];
    match c {
        0x80..=0x9F => HIGH[(c - 0x80) as usize],
        c => c as char,
    }
}

/// `00:01:02,500`, `01:02.500`.
fn time(s: &str) -> Option<f64> {
    let s = s.trim().replace(',', ".");
    let parts: Vec<&str> = s.split(':').collect();
    if !(2..=3).contains(&parts.len()) {
        return None;
    }
    parts.iter().try_fold(0.0, |all, p| Some(all * 60.0 + p.trim().parse::<f64>().ok().filter(|v| *v >= 0.0 && v.is_finite())?))
}
/// Without `<i>` and `{\an8}`.
fn plain(line: &str) -> String {
    let mut out = String::new();
    let mut rest = line;
    while let Some(i) = rest.find(['<', '{']) {
        out += &rest[..i];
        let tail = &rest[i..];
        let second = tail[1..].chars().next();
        let (close, is) = if tail.starts_with('<') { ('>', second.is_some_and(|c| c.is_ascii_alphanumeric() || c == '/')) } else { ('}', second == Some('\\')) };
        match tail.find(close).filter(|_| is) {
            Some(end) => rest = &tail[end + 1..],
            None => {
                out += &tail[..1];
                rest = &tail[1..];
            }
        }
    }
    out += rest;
    out.replace("&lt;", "<").replace("&gt;", ">").replace("&nbsp;", " ").replace("&amp;", "&").trim().to_string()
}

/// Everything that can be made sense of, in the order of time.
pub fn read(text: &str) -> Vec<Cue> {
    let mut out: Vec<Cue> = vec![];
    let mut lines = text.lines().peekable();
    while let Some(line) = lines.next() {
        let Some((a, b)) = line.split_once("-->") else { continue };
        // Behind the time WebVTT says where on the screen it goes.
        let (Some(from), Some(to)) = (time(a), b.split_whitespace().next().and_then(time)) else { continue };
        let mut words = vec![];
        while let Some(l) = lines.next_if(|l| !l.trim().is_empty() && !l.contains("-->")) {
            // The number of the next one, where the empty line was forgotten.
            if l.trim().bytes().all(|c| c.is_ascii_digit()) && lines.peek().is_some_and(|n| n.contains("-->")) {
                break;
            }
            words.push(plain(l));
        }
        words.retain(|w| !w.is_empty());
        if to > from && !words.is_empty() {
            out.push(Cue { from, to, text: words.join("\n") });
        }
    }
    out.sort_by(|a, b| a.from.total_cmp(&b.from));
    out
}
/// What is said now; two at once stand below each other.
pub fn at(cues: &[Cue], t: f64) -> String {
    let end = cues.partition_point(|c| c.from <= t);
    // One that lasts longer than the many after it is rare, and gone after 200.
    let now: Vec<&str> = cues[end.saturating_sub(200)..end].iter().filter(|c| c.to > t).map(|c| c.text.as_str()).collect();
    now.join("\n")
}

/// Those that belong to a film by their name, `Film.srt` first, then `Film.en.srt`, each with what the name adds.
pub fn beside(film: &Path, names: &[String]) -> Vec<(PathBuf, String)> {
    let Some(stem) = film.file_stem().map(|s| s.to_string_lossy().to_lowercase()) else { return vec![] };
    let mut v: Vec<(PathBuf, String)> = names
        .iter()
        .filter_map(|n| {
            let (name, end) = n.rsplit_once('.')?;
            let more = name.to_lowercase();
            let more = more.strip_prefix(&stem)?;
            let fits = ENDINGS.iter().any(|e| end.eq_ignore_ascii_case(e)) && (more.is_empty() || more.starts_with(['.', ' ', '_', '-']));
            fits.then(|| (film.with_file_name(n), more.trim_matches(['.', ' ', '_', '-']).to_string()))
        })
        .collect();
    v.sort_by(|a, b| a.1.cmp(&b.1));
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subrip_and_webvtt() {
        let srt = "1\r\n00:00:01,000 --> 00:00:02,500\r\n<i>Hello</i> {\\an8}there\r\nyou\r\n\r\n2\r\n00:01:00,000 --> 00:01:02,000\r\n3 < 4 {or so}\r\n";
        let c = read(srt);
        assert_eq!(c[0], Cue { from: 1.0, to: 2.5, text: "Hello there\nyou".into() });
        assert_eq!((c[1].from, c[1].text.as_str(), c.len()), (60.0, "3 < 4 {or so}", 2));
        let vtt = "WEBVTT\n\nNOTE nothing\n\nintro\n00:01.000 --> 00:02.000 align:start line:0\n<v Ada>Hi &amp; bye\n";
        assert_eq!(read(vtt), [Cue { from: 1.0, to: 2.0, text: "Hi & bye".into() }]);
    }
    #[test]
    fn broken_ones_give_what_they_have() {
        // No empty line in between, a time that is none, an end before its beginning, and nothing said.
        let t = "1\n00:00:01,000 --> 00:00:02,000\none\n2\n00:00:03,000 --> 00:00:04,000\ntwo\n\nx --> y\nno\n\n00:00:09,000 --> 00:00:08,000\nno\n\n00:00:09,000 --> 00:00:10,000\n\n<b";
        assert_eq!(read(t).iter().map(|c| c.text.as_str()).collect::<Vec<_>>(), ["one", "two"]);
        assert!(read("").is_empty() && read("-->").is_empty() && read("00:00:nan --> 00:00:inf\nx").is_empty());
        assert_eq!(plain("a < b <ü {"), "a < b <ü {");
    }
    #[test]
    fn who_speaks_when() {
        let c = |from, to, t: &str| Cue { from, to, text: t.into() };
        let v = [c(1.0, 5.0, "a"), c(2.0, 3.0, "b"), c(6.0, 7.0, "c")];
        assert_eq!([0.5, 1.0, 2.5, 3.0, 5.0, 6.5, 9.0].map(|t| at(&v, t)), ["", "a", "a\nb", "a", "", "c", ""]);
    }
    #[test]
    fn any_encoding() {
        let s = "Grüße „ja“";
        let wide: Vec<u8> = [0xFF, 0xFE].into_iter().chain(s.encode_utf16().flat_map(u16::to_le_bytes)).collect();
        assert_eq!(decode(&wide), s);
        assert_eq!(decode(s.as_bytes()), s);
        assert_eq!(decode(b"Gr\xfc\xdfe \x84ja\x93"), s);
    }
    #[test]
    fn found_by_name() {
        let names = ["Film.en.srt", "film.SRT", "Film 2.srt", "Films.srt", "Film.txt", "Other.srt", "Film_de.vtt"].map(String::from);
        let got: Vec<String> = beside(Path::new("/x/Film.mkv"), &names).into_iter().map(|b| b.1).collect();
        assert_eq!(got, ["", "2", "de", "en"]);
    }
}
