//! nc1.js `readNc1` as 0.16 reads it (the lenient reader) and its `dataRow` and `slotOf`: what real plate files from other
//! programs hold (checked in the JS against D.E.V.'s rules, from about 14,000 real plate files):
//!  - header: one field to a line, a field may hold spaces, a blank line is an empty field; the length line may carry the saw length
//!    after a comma (`4000.00,3996.00` → length 4000, sawLength 3996); a short header (fewer than the 24 lines, at least the 9 up to
//!    the length) reads, its missing fields NaN, with a note;
//!  - data lines: the face letter on its own or stuck to the first number (`v100.00`) or absent (face null); letters after a number are
//!    kept in `flags` (`slotOf` reads a slot), words in `text` (SI markings); quoted words keep their spaces;
//!  - blocks: a code may have words after it on its line; anything after EN is ignored with a note; `**` lines are comments anywhere.
//!
//! Still refused: no ST at the start, no EN (a file cut short would lose its last holes without a word), more than [`NC_LIMITS`].
//! A clean file gives exactly the shape [`crate::nc1::read_nc1`] gives (no notes, no flags, no text). `read_nc1` itself is the
//! older strict reader, which the add-on tests pin; this one is what 0.16 opens files with.

use cc_detail::i18n::{F, t, t0};
use cc_detail::js::{jnum, str_to_number};
use serde_json::{Map, Value, json};

/// The most text (UTF-16 units), lines and rows `read_nc1_lenient` takes from one file (input may be hostile).
pub const NC_LIMITS: NcLimits = NcLimits { bytes: 64 * 1024 * 1024, lines: 2_000_000, rows: 500_000 };

pub struct NcLimits {
    pub bytes: usize,
    pub lines: usize,
    pub rows: usize,
}

fn is_ws(c: char) -> bool {
    cc_cad::js::is_ws(c)
}
fn line_term(c: char) -> bool {
    matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}')
}

/// `BLOCK`, `/^([A-Z]{2})(?:[ \t].*)?$/`: a block opens on two capitals at column 1 (data lines are indented or start with a face
/// letter); its code.
fn block_of(l: &str) -> Option<&str> {
    let code = l.get(..2)?;
    if !code.bytes().all(|b| b.is_ascii_uppercase()) {
        return None;
    }
    let rest = l.get(2..)?;
    if rest.is_empty() {
        return Some(code);
    }
    let mut it = rest.chars();
    match it.next() {
        Some(' ' | '\t') if !it.any(line_term) => Some(code),
        _ => None,
    }
}

/// `NUM`, `/^([+-]?(?:\d+\.?\d*|\.\d+))([a-z]*)$/`: a number, then the letters some files put after it → (number text, letters).
fn num_of(tk: &str) -> Option<(&str, &str)> {
    let b = tk.as_bytes();
    let mut i = usize::from(matches!(b.first(), Some(b'+' | b'-')));
    let digits = |from: usize| b.get(from..).unwrap_or(&[]).iter().take_while(|c| c.is_ascii_digit()).count();
    let d1 = digits(i);
    if d1 > 0 {
        i += d1;
        if b.get(i) == Some(&b'.') {
            i += 1;
        }
        i += digits(i);
    } else if b.get(i) == Some(&b'.') && digits(i + 1) > 0 {
        i += 1 + digits(i + 1);
    } else {
        return None;
    }
    let (n, rest) = (tk.get(..i)?, tk.get(i..)?);
    rest.bytes().all(|c| c.is_ascii_lowercase()).then_some((n, rest))
}

/// `l.trim().match(/'[^']*'|\S+/g) || []`: the words of a line; a quoted word keeps its spaces.
fn tokens(l: &str) -> Vec<&str> {
    let s = cc_cad::js::trim(l);
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < s.len() {
        let rest = s.get(i..).unwrap_or("");
        let skip = rest.len() - rest.trim_start_matches(is_ws).len();
        i += skip;
        let rest = s.get(i..).unwrap_or("");
        let Some(c) = rest.chars().next() else { break };
        let end = if c == '\'' {
            match rest.get(1..).and_then(|r| r.find('\'')) {
                Some(k) => k + 2,
                None => rest.find(is_ws).unwrap_or(rest.len()),
            }
        } else {
            rest.find(is_ws).unwrap_or(rest.len())
        };
        if end == 0 {
            break;
        }
        out.push(rest.get(..end).unwrap_or(""));
        i += end;
    }
    out
}

/// One data line of a block: `{ face, nums }` + `flags` (the letters after numbers, by index; holes are null) and `text` (words that
/// are not numbers) when the line has them.
pub fn data_row(l: &str) -> Value {
    let mut toks: Vec<String> = tokens(l).iter().map(|s| (*s).to_string()).collect();
    let mut face: Option<String> = None;
    if let Some(first) = toks.first().cloned() {
        let mut cs = first.chars();
        let (c0, c1) = (cs.next(), cs.next());
        if matches!(c0, Some('v' | 'o' | 'h' | 'u')) && c1.is_none() {
            face = Some(first.clone());
            toks.remove(0);
        } else if let Some(c) = c0.filter(|c| matches!(c, 'v' | 'o' | 'h' | 'u')) {
            // the face stuck to the first number: v100.00
            let rest = first.get(1..).unwrap_or("");
            let after_sign = rest.strip_prefix(['+', '-']).unwrap_or(rest);
            if after_sign.chars().next().is_some_and(|d| d.is_ascii_digit() || d == '.') {
                face = Some(c.to_string());
                if let Some(t0) = toks.first_mut() {
                    *t0 = rest.to_string();
                }
            }
        }
    }
    let mut nums: Vec<f64> = Vec::new();
    let mut flags: Vec<Option<String>> = Vec::new();
    let mut text: Vec<String> = Vec::new();
    for tk in &toks {
        // after the first word, everything is text (an SI marking's words)
        let m = if text.is_empty() { num_of(tk) } else { None };
        if let Some((n, letters)) = m {
            if !letters.is_empty() {
                if flags.len() < nums.len() {
                    flags.resize(nums.len(), None);
                }
                flags.push(Some(letters.to_string()));
            }
            nums.push(str_to_number(n));
        } else {
            let s = tk.strip_prefix('\'').unwrap_or(tk);
            text.push(s.strip_suffix('\'').unwrap_or(s).to_string());
        }
    }
    let mut row = Map::new();
    row.insert("face".into(), face.map_or(Value::Null, Value::from));
    row.insert("nums".into(), Value::Array(nums.iter().map(|n| jnum(*n)).collect()));
    if !flags.is_empty() {
        row.insert("flags".into(), Value::Array(flags.into_iter().map(|f| f.map_or(Value::Null, Value::from)).collect()));
    }
    if !text.is_empty() {
        row.insert("text".into(), Value::from(text.join(" ")));
    }
    Value::Object(row)
}

/// `slotOf(row)`: a slot on a BO row (a depth flagged `l`: the run dx, dy and an angle that turns it counter-clockwise follow), else
/// None → (dx, dy, angle).
pub fn slot_of(row: &Value) -> Option<(f64, f64, f64)> {
    let flags = row.get("flags").and_then(Value::as_array)?;
    let i = flags.iter().position(|f| f.as_str() == Some("l"))?;
    let nums = row.get("nums").and_then(Value::as_array)?;
    let n = |k: usize| nums.get(k).and_then(Value::as_f64);
    if i == 3 && nums.len() >= 6 {
        let angle = n(6).filter(|a| *a != 0.0 && !a.is_nan()).unwrap_or(0.0);
        Some((n(4).unwrap_or(f64::NAN), n(5).unwrap_or(f64::NAN), angle))
    } else {
        None
    }
}

/// `readNc1(text)` → `{ header, blocks }` (+ `notes` when the reader had to be lenient), or the refusal.
pub fn read_nc1_lenient(text: &str) -> Result<Value, String> {
    if text.encode_utf16().count() > NC_LIMITS.bytes {
        return Err(t0("nc.read.too-big"));
    }
    // The header is positional: a blank line there is a real, empty field, so blank lines are kept until the first block starts.
    let all: Vec<&str> = text.split('\n').collect();
    if all.len() > NC_LIMITS.lines {
        return Err(t0("nc.read.too-big"));
    }
    let raw: Vec<&str> =
        all.iter().map(|l| l.trim_end_matches([' ', '\t', '\r'])).filter(|l| !l.trim_start_matches(is_ws).starts_with("**")).collect();
    let mut notes: Vec<String> = Vec::new();
    let mut s = 0usize;
    while raw.get(s).is_some_and(|l| cc_cad::js::trim(l).is_empty()) {
        s += 1;
    }
    if raw.get(s).and_then(|l| block_of(l)) != Some("ST") {
        return Err(t0("nc.read.start"));
    }
    let mut header: Vec<String> = Vec::new();
    let mut h0 = s + 1;
    while let Some(l) = raw.get(h0) {
        if block_of(l).is_some() {
            break;
        }
        header.push(cc_cad::js::trim(l).to_string());
        h0 += 1;
    }
    while header.last().is_some_and(String::is_empty) {
        header.pop();
    }
    if header.len() < 9 {
        return Err(t("nc.read.fields", &[("n", F::N(header.len() as f64)), ("min", F::N(9.0))]));
    }
    if header.len() < 20 {
        notes.push(t("nc.read.short-header", &[("n", F::N(header.len() as f64))]));
    }
    let hs = |k: usize| header.get(k).cloned().unwrap_or_default();
    let hn = |k: usize| jnum(header.get(k).map_or(f64::NAN, |s| str_to_number(s)));
    let mut parts = hs(8).split(',').map(str::to_string).collect::<Vec<_>>().into_iter();
    let len = parts.next().unwrap_or_default();
    let saw = parts.next();
    let mut h = Map::new();
    for (k, v) in [
        ("order", json!(hs(0))),
        ("drawing", json!(hs(1))),
        ("phase", json!(hs(2))),
        ("piece", json!(hs(3))),
        ("steel", json!(hs(4))),
        ("quantity", hn(5)),
        ("profile", json!(hs(6))),
        ("code", json!(hs(7))),
        ("length", jnum(str_to_number(&len))),
        ("height", hn(9)),
        ("flangeWidth", hn(10)),
        ("flangeThickness", hn(11)),
        ("webThickness", hn(12)),
        ("radius", hn(13)),
        ("kgPerM", hn(14)),
        ("paintPerM", hn(15)),
    ] {
        h.insert(k.into(), v);
    }
    if let Some(sw) = saw {
        h.insert("sawLength".into(), jnum(str_to_number(&sw)));
    }
    let mut blocks: Vec<(String, Vec<Value>)> = Vec::new();
    let mut cur: Option<usize> = None;
    let (mut rows, mut ended) = (0usize, false);
    for l in raw.iter().skip(h0) {
        if cc_cad::js::trim(l).is_empty() {
            continue;
        }
        if ended {
            notes.push(t0("nc.read.after-en"));
            break;
        }
        if let Some(code) = block_of(l) {
            if code == "EN" {
                blocks.push(("EN".into(), Vec::new()));
                cur = None;
                ended = true;
                continue;
            }
            blocks.push((code.to_string(), Vec::new()));
            cur = Some(blocks.len() - 1);
            continue;
        }
        let Some(ci) = cur else { return Err(t("nc.read.outside", &[("line", F::from(*l))])) };
        rows += 1;
        if rows > NC_LIMITS.rows {
            return Err(t0("nc.read.too-big"));
        }
        let row = data_row(l);
        let bt = blocks.get(ci).map(|b| b.0.clone()).unwrap_or_default();
        let numeric = matches!(bt.as_str(), "BO" | "AK" | "IK" | "KO" | "PU" | "KA");
        let no_nums = row.get("nums").and_then(Value::as_array).is_none_or(Vec::is_empty);
        if numeric && (row.get("text").is_some() || no_nums) {
            notes.push(t("nc.read.skipped", &[("block", F::from(bt.as_str())), ("line", F::from(cc_cad::js::trim(l)))]));
            continue;
        }
        if row.get("face").is_some_and(Value::is_null) && numeric {
            notes.push(t("nc.read.no-face", &[("block", F::from(bt.as_str())), ("line", F::from(cc_cad::js::trim(l)))]));
        }
        if let Some(b) = blocks.get_mut(ci) {
            b.1.push(row);
        }
    }
    if blocks.last().is_none_or(|b| b.0 != "EN") {
        return Err(t0("nc.read.no-en"));
    }
    let blocks: Vec<Value> = blocks.into_iter().map(|(ty, rows)| json!({ "type": ty, "rows": rows })).collect();
    let mut out = Map::new();
    out.insert("header".into(), Value::Object(h));
    out.insert("blocks".into(), Value::Array(blocks));
    if !notes.is_empty() {
        out.insert("notes".into(), Value::Array(notes.into_iter().map(Value::from).collect()));
    }
    Ok(Value::Object(out))
}

/// The block codes that end a header however early they come (`CODES`).
const CODES: [&str; 9] = ["BO", "AK", "IK", "SI", "KO", "PU", "KA", "SC", "EN"];
/// `rtrim(l)`: the line without its trailing spaces, tabs and CRs.
pub fn rtrim(l: &str) -> &str {
    l.trim_end_matches([' ', '\t', '\r'])
}
/// `headerNum(s)`: a header number by the rows' own test, with no letters after it; NaN when it is anything else (blank, 0x10, 1e999, abc).
pub fn header_num(s: &str) -> f64 {
    match num_of(cc_cad::js::trim(s)) {
        Some((n, "")) => {
            let v = str_to_number(n);
            if v.is_finite() { v } else { f64::NAN }
        }
        _ => f64::NAN,
    }
}
fn head40(s: &str) -> String {
    let u: Vec<u16> = s.encode_utf16().take(40).collect();
    String::from_utf16_lossy(&u)
}

/// `readNc1(text)` as 0.17 reads it: a byte-order mark is dropped and CR alone ends a line when the file has no LF; two capitals at column 1 end the
/// header only if they are a known block code or come after 9 header lines; a header number that is not one is NaN with a note; no length above zero is
/// refused; a saw length far from the length and a slot flag with no run get a note; a KA row names no face and is not noted for it.
pub fn read_nc1_017(text: &str) -> Result<Value, String> {
    if text.encode_utf16().count() > NC_LIMITS.bytes {
        return Err(t0("nc.read.too-big"));
    }
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let all: Vec<&str> = text.split(if text.contains('\n') { '\n' } else { '\r' }).collect();
    if all.len() > NC_LIMITS.lines {
        return Err(t0("nc.read.too-big"));
    }
    let raw: Vec<&str> = all.iter().map(|l| rtrim(l)).filter(|l| !l.trim_start_matches(is_ws).starts_with("**")).collect();
    let mut notes: Vec<String> = Vec::new();
    let mut s = 0usize;
    while raw.get(s).is_some_and(|l| cc_cad::js::trim(l).is_empty()) {
        s += 1;
    }
    if raw.get(s).and_then(|l| block_of(l)) != Some("ST") {
        return Err(t0("nc.read.start"));
    }
    let mut header: Vec<String> = Vec::new();
    let mut h0 = s + 1;
    while let Some(l) = raw.get(h0) {
        if let Some(code) = block_of(l)
            && (CODES.contains(&code) || header.len() >= 9)
        {
            break;
        }
        header.push(cc_cad::js::trim(l).to_string());
        h0 += 1;
    }
    while header.last().is_some_and(String::is_empty) {
        header.pop();
    }
    if header.len() < 9 {
        return Err(t("nc.read.fields", &[("n", F::N(header.len() as f64)), ("min", F::N(9.0))]));
    }
    if header.len() < 20 {
        notes.push(t("nc.read.short-header", &[("n", F::N(header.len() as f64))]));
    }
    let hs = |k: usize| header.get(k).cloned().unwrap_or_default();
    let mut number = |i: usize, s: &str| -> f64 {
        if i >= header.len() {
            return f64::NAN; // missing because the header is short: the short-header note says so
        }
        let v = header_num(s);
        if v.is_nan() {
            notes.push(t("nc.read.number", &[("n", F::N((i + 1) as f64)), ("value", F::from(head40(s).as_str()))]));
        }
        v
    };
    let h8 = hs(8);
    let mut parts = h8.split(',');
    let len = parts.next().unwrap_or_default();
    let saw = parts.next();
    let length = header_num(len);
    if length.is_nan() || length <= 0.0 {
        return Err(t("nc.read.length", &[("value", F::from(head40(&h8).as_str()))]));
    }
    let mut h = Map::new();
    for (k, v) in
        [("order", json!(hs(0))), ("drawing", json!(hs(1))), ("phase", json!(hs(2))), ("piece", json!(hs(3))), ("steel", json!(hs(4)))]
    {
        h.insert(k.into(), v);
    }
    // the fields in the order the JS object literal reads them (the notes follow it)
    let quantity = number(5, &hs(5));
    h.insert("quantity".into(), jnum(quantity));
    h.insert("profile".into(), json!(hs(6)));
    h.insert("code".into(), json!(hs(7)));
    h.insert("length".into(), jnum(length));
    for (k, i) in [
        ("height", 9),
        ("flangeWidth", 10),
        ("flangeThickness", 11),
        ("webThickness", 12),
        ("radius", 13),
        ("kgPerM", 14),
        ("paintPerM", 15),
    ] {
        let v = number(i, &hs(i));
        h.insert(k.into(), jnum(v));
    }
    if let Some(sw) = saw {
        let sv = number(8, sw);
        h.insert("sawLength".into(), jnum(sv));
        if (sv - length).abs() > 0.05 * length {
            notes.push(t("nc.read.saw", &[("length", F::N(length)), ("saw", F::N(sv))]));
        }
    }
    let mut blocks: Vec<(String, Vec<Value>)> = Vec::new();
    let mut cur: Option<usize> = None;
    let (mut rows, mut ended) = (0usize, false);
    for l in raw.iter().skip(h0) {
        if cc_cad::js::trim(l).is_empty() {
            continue;
        }
        if ended {
            notes.push(t0("nc.read.after-en"));
            break;
        }
        if let Some(code) = block_of(l) {
            if code == "EN" {
                blocks.push(("EN".into(), Vec::new()));
                cur = None;
                ended = true;
                continue;
            }
            blocks.push((code.to_string(), Vec::new()));
            cur = Some(blocks.len() - 1);
            continue;
        }
        let Some(ci) = cur else { return Err(t("nc.read.outside", &[("line", F::from(*l))])) };
        rows += 1;
        if rows > NC_LIMITS.rows {
            return Err(t0("nc.read.too-big"));
        }
        let row = data_row(l);
        let bt = blocks.get(ci).map(|b| b.0.clone()).unwrap_or_default();
        let numeric = matches!(bt.as_str(), "BO" | "AK" | "IK" | "KO" | "PU" | "KA");
        let no_nums = row.get("nums").and_then(Value::as_array).is_none_or(Vec::is_empty);
        if numeric && (row.get("text").is_some() || no_nums) {
            notes.push(t("nc.read.skipped", &[("block", F::from(bt.as_str())), ("line", F::from(cc_cad::js::trim(l)))]));
            continue;
        }
        if row.get("face").is_some_and(Value::is_null) && numeric && bt != "KA" {
            notes.push(t("nc.read.no-face", &[("block", F::from(bt.as_str())), ("line", F::from(cc_cad::js::trim(l)))]));
        }
        let has_l = row.get("flags").and_then(Value::as_array).is_some_and(|f| f.iter().any(|x| x.as_str() == Some("l")));
        if bt == "BO" && has_l && slot_of(&row).is_none() {
            notes.push(t("nc.read.slot", &[("line", F::from(cc_cad::js::trim(l)))]));
        }
        if let Some(b) = blocks.get_mut(ci) {
            b.1.push(row);
        }
    }
    if blocks.last().is_none_or(|b| b.0 != "EN") {
        return Err(t0("nc.read.no-en"));
    }
    let blocks: Vec<Value> = blocks.into_iter().map(|(ty, rows)| json!({ "type": ty, "rows": rows })).collect();
    let mut out = Map::new();
    out.insert("header".into(), Value::Object(h));
    out.insert("blocks".into(), Value::Array(blocks));
    if !notes.is_empty() {
        out.insert("notes".into(), Value::Array(notes.into_iter().map(Value::from).collect()));
    }
    Ok(Value::Object(out))
}
