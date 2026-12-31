//! narration.js — a narrated walkthrough (0.8 EG.50): cues of text at times, in a language, as subtitles (.srt / .vtt).
//! `clean_narration`, `parse_script`, `script_of`, `read_seconds`, `end_of`, `cue_at`, `fit`, `to_srt`, `to_vtt`, `encode`,
//! `decode`, `voice_for`. Not here: `narrationTools` of narration-agents.js (needs the saved views of the model).

use serde_json::Value as J;

use crate::js::{max, min, num_str, round, slice16, str_num, to_fixed, trim};
use crate::jsv::{get, num, sval, truthy};

pub const MAX_CUES: usize = 200;
pub const MAX_TEXT: usize = 400;

/// One cue: the time (seconds from the start of the walk) and what is said.
#[derive(Clone, Debug, PartialEq)]
pub struct Cue {
    pub t: f64,
    pub text: String,
}

/// A narration: its language tag ("" for none) and cues.
#[derive(Clone, Debug, PartialEq)]
pub struct Narration {
    pub lang: String,
    pub cues: Vec<Cue>,
}

/// What `parseScript` reports besides the cues.
#[derive(Clone, Debug, PartialEq)]
pub struct Problem {
    pub code: &'static str,
    pub severity: &'static str,
    pub text: String,
}

/// JS `\s`.
fn is_ws(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\u{b}' | '\u{c}' | '\r' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200a}' | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}' | '\u{feff}'
    )
}

/// `clean(s)`: control characters to spaces, white space collapsed, trimmed, cut to `MAX_TEXT` UTF-16 units.
fn clean(s: &str) -> String {
    let mut out = String::new();
    let mut in_ws = false;
    for c in s.chars() {
        let c = if matches!(c, '\u{0}'..='\u{1f}' | '\u{7f}' | '\u{2028}' | '\u{2029}') { ' ' } else { c };
        if is_ws(c) {
            in_ws = true;
        } else {
            if in_ws {
                out.push(' ');
            }
            in_ws = false;
            out.push(c);
        }
    }
    // the collapse above keeps one space between words; a leading one (from leading white space) is trimmed here
    slice16(trim(&out), MAX_TEXT)
}

/// `readSeconds(text)`: how long the sentence takes to say (2.5 words a second, at least 2 s).
pub fn read_seconds(text: &str) -> f64 {
    let words = text.split(is_ws).filter(|w| !w.is_empty()).count();
    max(2.0, round(f64::from(u32::try_from(words).unwrap_or(u32::MAX)) / 2.5 * 10.0) / 10.0)
}

/// `LANG_RE`: `^[A-Za-z]{2,3}(-[A-Za-z0-9]{2,8}){0,2}$`.
fn lang_ok(s: &str) -> bool {
    let mut parts = s.split('-');
    let Some(first) = parts.next() else { return false };
    if !(2..=3).contains(&first.len()) || !first.chars().all(|c| c.is_ascii_alphabetic()) {
        return false;
    }
    let rest: Vec<&str> = parts.collect();
    rest.len() <= 2 && rest.iter().all(|p| (2..=8).contains(&p.len()) && p.chars().all(|c| c.is_ascii_alphanumeric()))
}

/// `cleanNarration({ lang, cues })`: None when it is not a narration or no cue survives.
pub fn clean_narration(n: &J) -> Option<Narration> {
    let J::Object(_) = n else { return None };
    let Some(J::Array(raw)) = get(n, "cues") else { return None };
    let mut cues: Vec<Cue> = Vec::new();
    for c in raw {
        let (t, text) = match c {
            J::Array(a) => (num(a.first()), clean(&sval(a.get(1)))),
            J::Object(_) => (num(get(c, "t")), clean(&sval(get(c, "text")))),
            _ => (f64::NAN, String::new()),
        };
        if !t.is_finite() || t < 0.0 || t > 86400.0 || text.is_empty() {
            continue;
        }
        cues.push(Cue { t: round(t * 10.0) / 10.0, text });
        if cues.len() >= MAX_CUES {
            break;
        }
    }
    if cues.is_empty() {
        return None;
    }
    cues.sort_by(|a, b| crate::js::sign_ord(a.t - b.t));
    let lang = match get(n, "lang") {
        Some(v) if truthy(Some(v)) => {
            let s = sval(Some(v));
            if lang_ok(&s) { s } else { String::new() }
        }
        _ => String::new(),
    };
    Some(Narration { lang, cues })
}

/// `TIME_RE` on a trimmed line: `^\s*(?:(\d+):)?(\d{1,2}(?:\.\d+)?|\d+(?:\.\d+)?)\s+(.+)$` → (minutes, seconds, rest).
fn time_re(line: &str) -> Option<(Option<&str>, &str, &str)> {
    fn digits(s: &str) -> usize {
        s.bytes().take_while(u8::is_ascii_digit).count()
    }
    fn number(s: &str) -> usize {
        let d = digits(s);
        if d == 0 {
            return 0;
        }
        match s.get(d..).and_then(|r| r.strip_prefix('.')) {
            Some(f) if digits(f) > 0 => d + 1 + digits(f),
            _ => d,
        }
    }
    fn tail(s: &str) -> Option<&str> {
        let rest = s.trim_start_matches(is_ws);
        if rest.len() == s.len() || rest.is_empty() || rest.contains(['\n', '\r', '\u{2028}', '\u{2029}']) {
            return None;
        }
        Some(rest)
    }
    let s = line.trim_start_matches(is_ws);
    // with the minutes group first, else without it
    let d = digits(s);
    if d > 0
        && let Some(after) = s.get(d..).and_then(|r| r.strip_prefix(':'))
    {
        let n = number(after);
        if n > 0
            && let (Some(sec), Some(rest)) = (after.get(..n), after.get(n..))
            && let Some(r) = tail(rest)
        {
            return Some((s.get(..d), sec, r));
        }
    }
    let n = number(s);
    if n > 0
        && let (Some(sec), Some(rest)) = (s.get(..n), s.get(n..))
        && let Some(r) = tail(rest)
    {
        return Some((None, sec, r));
    }
    None
}

fn starts_digit(s: &str) -> bool {
    s.bytes().next().is_some_and(|b| b.is_ascii_digit())
}

/// `parseScript(text, duration)`: lines "12 text", "0:12 text", "01:02.5 text" or plain text.
pub fn parse_script(text: &str, duration: f64) -> (Vec<Cue>, Vec<Problem>) {
    let lines: Vec<&str> = text.split('\n').map(trim).filter(|l| !l.is_empty()).collect();
    let mut cues: Vec<Cue> = Vec::new();
    let mut problems: Vec<Problem> = Vec::new();
    let mut at = 0.0;
    for line in &lines {
        let m = time_re(line);
        let (mut t, body) = match &m {
            Some((mins, sec, rest)) if starts_digit(line) => (mins.map_or(0.0, |x| str_num(x) * 60.0) + str_num(sec), clean(rest)),
            _ => (at, clean(line)),
        };
        if body.is_empty() {
            continue;
        }
        if cues.len() >= MAX_CUES {
            problems.push(Problem { code: "narr.toomany", severity: "warning", text: format!("Only the first {MAX_CUES} cues are kept.") });
            break;
        }
        if let Some(last) = cues.last()
            && t < last.t
        {
            t = last.t;
            problems.push(Problem {
                code: "narr.order",
                severity: "note",
                text: "A cue started before the one above it; it follows it.".into(),
            });
        }
        let rs = read_seconds(&body);
        cues.push(Cue { t: round(t * 10.0) / 10.0, text: body });
        at = t + rs;
    }
    if duration > 0.0 && !cues.is_empty() && at > duration && !lines.iter().any(|l| time_re(l).is_some() && starts_digit(l)) {
        let k = duration / at;
        for c in &mut cues {
            c.t = round(c.t * k * 10.0) / 10.0;
        }
        problems.push(Problem {
            code: "narr.squeezed",
            severity: "note",
            text: format!(
                "The narration was longer than the walk ({} s of speech in {} s); the cues were placed closer together.",
                num_str(round(at)),
                num_str(round(duration))
            ),
        });
    }
    (cues, problems)
}

fn pad(n: f64, w: usize) -> String {
    let s = num_str(n);
    format!("{s:0>w$}")
}

fn stamp(s: f64) -> String {
    let m = (s / 60.0).floor();
    let frac = to_fixed(s % 1.0, 1);
    format!("{}:{}.{}", pad(m, 2), pad((s % 60.0).floor(), 2), frac.get(2..).unwrap_or(""))
}

/// `scriptOf(cues)`: the inverse of `parseScript` (`mm:ss.s text` per line).
pub fn script_of(cues: &[Cue]) -> String {
    cues.iter().map(|c| format!("{} {}", stamp(c.t), c.text)).collect::<Vec<_>>().join("\n")
}

/// `endOf(cues, i, duration)`: when cue `i` stops showing.
pub fn end_of(cues: &[Cue], i: usize, duration: f64) -> f64 {
    let next = cues.get(i.saturating_add(1)).map_or(f64::INFINITY, |c| c.t);
    let me = cues.get(i);
    let end = min(next, me.map_or(f64::NAN, |c| c.t) + me.map_or(f64::NAN, |c| read_seconds(&c.text)) + 1.0);
    if duration > 0.0 { min(end, duration) } else { end }
}

/// `cueAt(cues, t, duration)`: the index of the cue showing at time `t` (a cue lasts to the next one, or its reading time).
pub fn cue_at(cues: &[Cue], t: f64, duration: f64) -> Option<usize> {
    for i in (0..cues.len()).rev() {
        if cues.get(i).is_some_and(|c| c.t <= t) {
            return if t < end_of(cues, i, duration) { Some(i) } else { None };
        }
    }
    None
}

/// `fit(cues, duration)`: the cues that start inside the walk, and how many start after it ends.
pub fn fit(cues: &[Cue], duration: f64) -> (Vec<Cue>, usize) {
    if duration > 0.0 {
        (cues.iter().filter(|c| c.t < duration).cloned().collect(), cues.iter().filter(|c| c.t >= duration).count())
    } else {
        (cues.to_vec(), 0)
    }
}

fn clock(s: f64, comma: bool) -> String {
    let ms = round(s * 1000.0);
    let h = (ms / 3_600_000.0).floor();
    let m = ((ms % 3_600_000.0) / 60_000.0).floor();
    let sec = ((ms % 60_000.0) / 1000.0).floor();
    let r = ms % 1000.0;
    format!("{}:{}:{}{}{}", pad(h, 2), pad(m, 2), pad(sec, 2), if comma { ',' } else { '.' }, pad(r, 3))
}

/// `toSrt(cues, duration)`.
pub fn to_srt(cues: &[Cue], duration: f64) -> String {
    let (f, _) = fit(cues, duration);
    f.iter()
        .enumerate()
        .map(|(i, c)| format!("{}\n{} --> {}\n{}\n", i + 1, clock(c.t, true), clock(end_of(&f, i, duration), true), c.text))
        .collect::<Vec<_>>()
        .join("\n")
}

/// `toVtt(cues, duration)`.
pub fn to_vtt(cues: &[Cue], duration: f64) -> String {
    let (f, _) = fit(cues, duration);
    let body = f
        .iter()
        .enumerate()
        .map(|(i, c)| {
            format!(
                "{} --> {}\n{}\n",
                clock(c.t, false),
                clock(end_of(&f, i, duration), false),
                c.text.replace('&', "&amp;").replace('<', "&lt;")
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    format!("WEBVTT\n\n{body}")
}

/// `encode(n)`: the string kept in the IFC (`{"lang":…,"cues":[[t,"text"],…]}`), "" when nothing survives cleaning.
pub fn encode(n: &J) -> String {
    let Some(c) = clean_narration(n) else { return String::new() };
    let lang = serde_json::to_string(&c.lang).unwrap_or_default();
    let cues: Vec<String> =
        c.cues.iter().map(|x| format!("[{},{}]", num_str(x.t), serde_json::to_string(&x.text).unwrap_or_default())).collect();
    format!("{{\"lang\":{lang},\"cues\":[{}]}}", cues.join(","))
}

/// `decode(s)`: None for text that is not a narration.
pub fn decode(s: &str) -> Option<Narration> {
    serde_json::from_str::<J>(s).ok().and_then(|v| clean_narration(&v))
}

/// `voiceFor(voices, lang)`: the index of the voice whose language matches (exact, then the language part), local voices
/// first. `Err` is the TypeError the JavaScript throws for a `null` in the list.
pub fn voice_for(voices: &J, lang: &J) -> Result<Option<usize>, String> {
    let l = if truthy(Some(lang)) { sval(Some(lang)).to_lowercase() } else { String::new() };
    let J::Array(list) = voices else { return Ok(None) };
    if l.is_empty() {
        return Ok(None);
    }
    let vlang = |v: &J| -> Result<String, String> {
        if v.is_null() {
            return Err("Cannot read properties of null (reading 'lang')".into());
        }
        Ok(match get(v, "lang") {
            Some(x) if truthy(Some(x)) => sval(Some(x)).to_lowercase(),
            _ => String::new(),
        })
    };
    let mut same: Vec<usize> = Vec::new();
    for (i, v) in list.iter().enumerate() {
        if vlang(v)?.replacen('_', "-", 1) == l {
            same.push(i);
        }
    }
    let l0 = l.split('-').next().unwrap_or("");
    let mut part: Vec<usize> = Vec::new();
    for (i, v) in list.iter().enumerate() {
        if vlang(v)?.split(['-', '_']).next().unwrap_or("") == l0 {
            part.push(i);
        }
    }
    let pick = |a: &[usize]| -> Option<usize> {
        a.iter().copied().find(|&i| list.get(i).is_some_and(|v| truthy(get(v, "localService")))).or_else(|| a.first().copied())
    };
    Ok(pick(&same).or_else(|| pick(&part)))
}
