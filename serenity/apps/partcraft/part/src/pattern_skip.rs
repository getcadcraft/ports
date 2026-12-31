//! pattern-skip.js (0.13 MW.5, 0.14 MW.171, MW.540): skip single copies of a linear or circular pattern (DOM-free). `lpattern` / `cpattern`
//! gain `skip: [n, ...]`, the copy numbers left out; copy 1 is the first copy after the original, the last is `count - 1`. A copy keeps
//! its number and place when others are skipped; its faces are named `...@<pattern id>#<n>`. On a feature (a JSON object).
//!
//! A message the JS words with `t()` is a [`Say`] (the catalog key and its fills).

use crate::js;
use crate::jv;
use crate::pattern_extent::{Say, SayVar, places};
use serde_json::Value;
use std::collections::BTreeSet;

/// `SKIP_MAX`.
pub const SKIP_MAX: f64 = 1000.0;

/// JS `Number(v)` of a JSON value (an array of one item is that item's number, as JS says).
pub fn to_number(v: &Value) -> f64 {
    match v {
        Value::Number(n) => n.as_f64().unwrap_or(f64::NAN),
        Value::String(s) => js::str_num(s),
        Value::Bool(b) => f64::from(u8::from(*b)),
        Value::Null => 0.0,
        Value::Array(a) => match a.as_slice() {
            [] => 0.0,
            [x] => to_number(x),
            _ => f64::NAN,
        },
        Value::Object(_) => f64::NAN,
    }
}

fn is_type(f: &Value, t: &str) -> bool {
    jv::is_str(f.get("type"), t)
}
/// `second(f)`: a linear pattern with a second direction (`count2 > 1`).
pub fn second(f: &Value) -> bool {
    is_type(f, "lpattern") && jv::int(f.get("count2")).is_some_and(|c| c > 1.0)
}
/// `copyTotal(f)`: how many places the pattern has, the original included.
pub fn copy_total(f: &Value) -> f64 {
    if is_type(f, "lpattern") || is_type(f, "cpattern") { places(f) } else { jv::finite(f.get("count")).unwrap_or(1.0) }
}
/// `usesPattern2(part)`: a pattern with a second direction (file version 8).
pub fn uses_pattern2(part: &Value) -> bool {
    jv::arr(part.get("features")).iter().any(second)
}
/// `hasSkip(f)`: a non-empty skip list.
pub fn has_skip(f: &Value) -> bool {
    f.get("skip").and_then(Value::as_array).is_some_and(|a| !a.is_empty())
}
/// `usesPatternSkip(part)`.
pub fn uses_pattern_skip(part: &Value) -> bool {
    jv::arr(part.get("features")).iter().any(|f| (is_type(f, "lpattern") || is_type(f, "cpattern")) && has_skip(f))
}
/// `usesPathSkip(part)`: a Path pattern with a skip list (file version 47).
pub fn uses_path_skip(part: &Value) -> bool {
    jv::arr(part.get("features")).iter().any(|f| is_type(f, "pathpattern") && has_skip(f))
}

/// `cleanSkip(list)`: whole numbers 1 .. 1000, no repeats, in order.
pub fn clean_skip(list: Option<&Value>) -> Vec<i64> {
    let mut set: BTreeSet<i64> = BTreeSet::new();
    for v in jv::arr(list) {
        let n = to_number(v);
        if js::is_integer(n) && (1.0..=SKIP_MAX).contains(&n) {
            set.insert(n as i64);
        }
    }
    set.into_iter().collect()
}

/// `activeSkips(f)`: the numbers that act for the count the pattern has now, plus `outside` (the copies a boundary leaves out; never stored).
pub fn active_skips(f: &Value, outside: Option<&BTreeSet<i64>>) -> BTreeSet<i64> {
    let mut out: BTreeSet<i64> = BTreeSet::new();
    if has_skip(f) {
        let total = copy_total(f);
        for n in clean_skip(f.get("skip")) {
            if (n as f64) < total {
                out.insert(n);
            }
        }
    }
    if let Some(o) = outside {
        out.extend(o.iter().copied());
    }
    out
}

/// `copiesMade(f)`: how many of 1 .. count - 1 are not skipped.
pub fn copies_made(f: &Value, outside: Option<&BTreeSet<i64>>) -> f64 {
    js::max(0.0, copy_total(f) - 1.0 - active_skips(f, outside).len() as f64)
}

fn say(key: &'static str, text: &str) -> Say {
    Say { key, vars: vec![("text", SayVar::S(text.to_string()))] }
}
/// `parseSkip(text)`: `"2, 4-6, 9"` to `[2, 4, 5, 6, 9]`; a word that is not a number or a range is the refusal.
pub fn parse_skip(text: &str) -> Result<Vec<i64>, Say> {
    let mut out: Vec<Value> = Vec::new();
    for raw in text.split(|c: char| c == ',' || c == ';' || js::is_ws(c)) {
        if raw.is_empty() {
            continue;
        }
        // /^(\d+)(?:\s*[-–:]\s*(\d+))?$/ (raw has no whitespace)
        let digits = raw.bytes().take_while(u8::is_ascii_digit).count();
        let rest = &raw[digits..];
        let range = if rest.is_empty() {
            Some(None)
        } else {
            let mut it = rest.chars();
            match it.next() {
                Some('-' | '–' | ':') => {
                    let tail = it.as_str();
                    if !tail.is_empty() && tail.bytes().all(|b| b.is_ascii_digit()) { Some(Some(tail)) } else { None }
                }
                _ => None,
            }
        };
        let (true, Some(b)) = (digits > 0, range) else { return Err(say("skip.err.bad", raw)) };
        let a = js::str_num(&raw[..digits]);
        let b = b.map_or(a, js::str_num);
        if a < 1.0 || b < a || b > SKIP_MAX {
            return Err(say("skip.err.range", raw));
        }
        let mut n = a;
        while n <= b {
            out.push(jv::num(n));
            n += 1.0;
        }
    }
    Ok(clean_skip(Some(&Value::Array(out))))
}

/// `formatSkip(list)`: `[2, 4, 5, 6, 9]` to `"2, 4-6, 9"`.
pub fn format_skip(list: Option<&Value>) -> String {
    let l = clean_skip(list);
    let mut parts: Vec<String> = Vec::new();
    let mut i = 0;
    while i < l.len() {
        let mut j = i;
        while j + 1 < l.len() && l[j + 1] == l[j] + 1 {
            j += 1;
        }
        parts.push(if j > i + 1 {
            format!("{}-{}", l[i], l[j])
        } else if j == i + 1 {
            format!("{}, {}", l[i], l[j])
        } else {
            l[i].to_string()
        });
        i = j + 1;
    }
    parts.join(", ")
}

/// `setSkipped(f, n, on)`: put copy `n` on or off the list of feature `f`; the list is deleted when empty.
pub fn set_skipped(f: &mut Value, n: f64, on: bool) {
    let mut s: BTreeSet<i64> = clean_skip(f.get("skip")).into_iter().collect();
    // the JS Set holds the number as given (a non-integer stays, then cleanSkip drops it)
    let k = if js::is_integer(n) { Some(n as i64) } else { None };
    if let Some(k) = k {
        if on {
            s.insert(k)
        } else {
            s.remove(&k)
        };
    }
    // a Set that holds a number cleanSkip will drop still has a size
    if s.is_empty() && !(on && k.is_none()) {
        jv::del(f, "skip");
    } else {
        let l: Vec<Value> = s.into_iter().map(|x| jv::num(x as f64)).collect();
        let c = clean_skip(Some(&Value::Array(l)));
        jv::set(f, "skip", Value::Array(c.into_iter().map(|x| jv::num(x as f64)).collect()));
    }
}

/// `copyOfName(name, id)`: the copy number a face name belongs to for pattern `id` (`<face>@<id>#<n>...`), else 0.
pub fn copy_of_name(name: &str, id: &str) -> f64 {
    if name.is_empty() || id.is_empty() {
        return 0.0;
    }
    let pat = format!("@{id}#");
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let mut from = 0;
    while let Some(p) = name[from..].find(&pat) {
        let start = from + p + pat.len();
        let tail = &name[start..];
        let digits = tail.bytes().take_while(u8::is_ascii_digit).count();
        // (\d+)(?![\w]): backtracking to fewer digits would be followed by a digit, a word character: only the full run can match
        if digits > 0 && !tail[digits..].chars().next().is_some_and(word) {
            return js::str_num(&tail[..digits]);
        }
        from += p + 1;
    }
    0.0
}
