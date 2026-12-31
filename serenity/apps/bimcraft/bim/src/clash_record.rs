//! `clash-record.js` (MW.441): what one clash run covered. No DOM, no model code. Kept as `record` on the saved clash
//! result (`clash_results`), so it travels with the file. The record is a JSON value (it is saved as one); the words
//! of the panel come through the `t` function passed in, as in the JavaScript.
//!
//! [`rules_of`], [`build_record`], [`diff_records`], [`clean_record`], [`describe_record`], [`record_csv`],
//! [`run_line`].

use std::collections::{HashMap, HashSet};

use serde_json::{Map, Value as J, json};

use crate::js::{locale_cmp, num_str, round, slice16, to_fixed};
use crate::jsv::{fin, get, jnum, jstr, sval, truthy};

pub const REASONS: [&str; 6] = ["neither", "nogeom", "joined", "system", "host", "touching"];
const PAIR_REASONS: [&str; 4] = ["joined", "system", "host", "touching"];
pub const RULE_KINDS: [&str; 7] = ["hard", "clearance", "joined", "system", "host", "touching", "touch"];
/// a set that lost more than a tenth of its elements is pointed out
pub const DROP: f64 = 0.1;
const CAP_IDS: usize = 500;
const CAP_NAMES: usize = 50;
const CAP_LEVELS: usize = 100;
const CAP_FILES: usize = 63;
const CAP_CHECKS: usize = 60;
const CAP_DIFF: usize = 60;

/// The words function: key and `{name}` values → text.
pub type Words<'a> = &'a dyn Fn(&str, &[(&str, String)]) -> String;

fn is_pair_reason(r: &str) -> bool {
    PAIR_REASONS.contains(&r)
}

/// `str(v, n)`: a string cut to n UTF-16 units, '' for anything else.
pub(crate) fn str_of(v: Option<&J>, n: usize) -> String {
    match v {
        Some(J::String(s)) => slice16(s, n),
        _ => String::new(),
    }
}
/// `num(v)`: `Number(v)` when finite (null and '' are 0), else 0.
pub(crate) fn num_of(v: Option<&J>) -> f64 {
    fin(v, 0.0)
}
/// `x.k` on anything: only an object has own keys here.
pub(crate) fn prop<'a>(v: Option<&'a J>, k: &str) -> Option<&'a J> {
    v.and_then(|x| get(x, k))
}
/// `list(v, n)`: an array's first n items.
pub(crate) fn list(v: Option<&J>, n: usize) -> Vec<&J> {
    match v {
        Some(J::Array(a)) => a.iter().take(n).collect(),
        _ => Vec::new(),
    }
}
fn uniq<T: Clone + Eq + std::hash::Hash>(items: impl IntoIterator<Item = T>) -> Vec<T> {
    let mut seen = HashSet::new();
    items.into_iter().filter(|x| seen.insert(x.clone())).collect()
}

/// `rulesOf(set, { tol = 0, joined = true, touch = false })`: the rules a run used, as `{ kind, tol? }` objects.
pub fn rules_of(set: Option<&J>, tol: f64, joined: bool, touch: bool) -> Vec<J> {
    let Some(set) = set.filter(|s| truthy(Some(s))) else {
        let mut v = vec![json!({"kind": "hard", "tol": jnum(num_of(Some(&jnum(tol))))})];
        if joined {
            v.push(json!({"kind": "joined"}));
        }
        if touch {
            v.push(json!({"kind": "touch"}));
        }
        return v;
    };
    let ig_v = prop(Some(set), "ignore").filter(|x| truthy(Some(x)));
    let ig = |k: &str| prop(ig_v, k);
    let gt0 = |v: Option<&J>| crate::jsv::num(v) > 0.0;
    let mut v = vec![json!({"kind": "hard", "tol": jnum(num_of(prop(Some(set), "tolerance")))})];
    if gt0(prop(Some(set), "clearance")) {
        v.push(json!({"kind": "clearance", "tol": jnum(num_of(prop(Some(set), "clearance")))}));
    }
    if ig("joined") != Some(&J::Bool(false)) {
        v.push(json!({"kind": "joined"}));
    }
    if truthy(ig("sameSystem")) {
        v.push(json!({"kind": "system"}));
    }
    if truthy(ig("sameHost")) {
        v.push(json!({"kind": "host"}));
    }
    if gt0(ig("touching")) {
        v.push(json!({"kind": "touching", "tol": jnum(num_of(ig("touching")))}));
    }
    if prop(Some(set), "touching") == Some(&jstr("warn")) {
        v.push(json!({"kind": "touch"}));
    }
    v
}

/// One side of a check: its definition (an object as the panel keeps it) and the viewer keys it picked.
#[derive(Debug, Clone, Default)]
pub struct SideIn {
    pub def: J,
    pub keys: Vec<i64>,
}
/// A check: set A against set B.
#[derive(Debug, Clone, Default)]
pub struct CheckIn {
    pub a: SideIn,
    pub b: SideIn,
}
/// An element that has no shape to test.
#[derive(Debug, Clone, Default)]
pub struct NoShape {
    pub key: i64,
    pub guid: String,
    pub name: String,
}
/// A pair a rule dropped, with the reason ('joined', 'system', 'host', 'touching').
#[derive(Debug, Clone, Default)]
pub struct Dropped {
    pub a: i64,
    pub b: i64,
    pub why: String,
}

/// The input of `buildRecord`.
pub struct BuildInput<'a> {
    pub at: J,
    pub who: String,
    pub ms: f64,
    pub files: Vec<J>,
    pub rule_set: String,
    pub rules: Vec<J>,
    pub checks: Vec<CheckIn>,
    pub universe: Vec<i64>,
    pub no_shape: Vec<NoShape>,
    pub drawn: HashSet<i64>,
    pub joined: Vec<[i64; 2]>,
    pub dropped: Vec<Dropped>,
    pub level_of: &'a dyn Fn(i64) -> String,
    pub guid_of: &'a dyn Fn(i64) -> Option<String>,
    pub tested: f64,
    pub found: f64,
    pub approved: f64,
}

/// `buildRecord(input)` → (the cleaned record or None, the viewer keys left out per reason).
pub fn build_record(input: &BuildInput<'_>) -> (Option<J>, Vec<(&'static str, Vec<i64>)>) {
    let side_a = uniq(input.checks.iter().flat_map(|c| c.a.keys.iter().copied()));
    let side_b = uniq(input.checks.iter().flat_map(|c| c.b.keys.iter().copied()));
    let in_sets: Vec<i64> = uniq(side_a.iter().chain(side_b.iter()).copied());
    let in_set: HashSet<i64> = in_sets.iter().copied().collect();
    let mut keys: Vec<(&'static str, Vec<i64>)> = Vec::new();
    let neither: Vec<i64> = input.universe.iter().copied().filter(|k| !in_set.contains(k)).collect();
    let nogeom = uniq(in_sets.iter().copied().filter(|k| !input.drawn.contains(k)).chain(input.no_shape.iter().map(|e| e.key)));
    keys.push(("neither", neither));
    keys.push(("nogeom", nogeom));
    // pairs per reason, in the order they were first noted
    let mut pairs: HashMap<&str, Vec<(i64, i64)>> = PAIR_REASONS.iter().map(|r| (*r, Vec::new())).collect();
    let mut note = |why: &str, a: i64, b: i64| {
        if let Some(p) = pairs.get_mut(why) {
            let k = if a < b { (a, b) } else { (b, a) };
            if !p.contains(&k) {
                p.push(k);
            }
        }
    };
    for c in &input.checks {
        let a: HashSet<i64> = c.a.keys.iter().copied().collect();
        let b: HashSet<i64> = c.b.keys.iter().copied().collect();
        for [x, y] in &input.joined {
            if (a.contains(x) && b.contains(y)) || (a.contains(y) && b.contains(x)) {
                note("joined", *x, *y);
            }
        }
    }
    for d in &input.dropped {
        note(&d.why, d.a, d.b);
    }
    for r in PAIR_REASONS {
        let p = pairs.get(r).cloned().unwrap_or_default();
        keys.push((r, uniq(p.iter().flat_map(|(a, b)| [*a, *b]))));
    }
    let named: HashMap<i64, &NoShape> = input.no_shape.iter().map(|e| (e.key, e)).collect();
    let mut out = Map::new();
    for r in REASONS {
        let ks = keys.iter().find(|k| k.0 == r).map(|k| k.1.clone()).unwrap_or_default();
        if ks.is_empty() {
            continue;
        }
        let ids: Vec<J> = ks
            .iter()
            .filter_map(|k| {
                let g = named.get(k).map(|e| e.guid.clone()).filter(|g| !g.is_empty());
                g.or_else(|| (input.guid_of)(*k)).filter(|g| !g.is_empty())
            })
            .take(CAP_IDS)
            .map(J::String)
            .collect();
        let mut o = Map::new();
        o.insert("n".into(), json!(ks.len()));
        o.insert("ids".into(), J::Array(ids));
        if is_pair_reason(r) {
            o.insert("pairs".into(), json!(pairs.get(r).map_or(0, Vec::len)));
        }
        if r == "nogeom" {
            let names: Vec<J> = ks
                .iter()
                .filter_map(|k| named.get(k).map(|e| e.name.clone()).filter(|n| !n.is_empty()))
                .take(CAP_NAMES)
                .map(J::String)
                .collect();
            o.insert("names".into(), J::Array(names));
        }
        out.insert(r.to_string(), J::Object(o));
    }
    let mut by_level: Vec<(String, usize)> = Vec::new();
    for k in &in_sets {
        if !input.drawn.contains(k) {
            continue;
        }
        let l = (input.level_of)(*k);
        match by_level.iter_mut().find(|e| e.0 == l) {
            Some(e) => e.1 += 1,
            None => by_level.push((l, 1)),
        }
    }
    by_level.sort_by(|x, y| locale_cmp(&x.0, &y.0));
    let side_json = |s: &SideIn| {
        let mut d = match &s.def {
            J::Object(m) => m.clone(),
            _ => Map::new(),
        };
        d.insert("n".into(), json!(s.keys.len()));
        J::Object(d)
    };
    let record = json!({
        "v": 1, "at": input.at, "who": input.who, "ms": jnum(crate::js::max(0.0, round(num_of(Some(&jnum(input.ms)))))),
        "ruleSet": input.rule_set, "rules": input.rules, "files": input.files, "a": side_a.len(), "b": side_b.len(),
        "checks": input.checks.iter().map(|c| json!({"a": side_json(&c.a), "b": side_json(&c.b)})).collect::<Vec<_>>(),
        "levels": by_level.iter().map(|(name, n)| json!({"name": name, "n": n})).collect::<Vec<_>>(),
        "out": out, "tested": jnum(num_of(Some(&jnum(input.tested)))), "found": jnum(num_of(Some(&jnum(input.found)))),
        "approved": jnum(num_of(Some(&jnum(input.approved)))), "diff": [],
    });
    (clean_record(&record), keys)
}

/// `defKey(d)`: `JSON.stringify([d.value, d.mode || '', d.rules || []])`.
pub fn def_key(d: &J) -> String {
    let value = get(d, "value").cloned().unwrap_or(J::Null);
    let mode = get(d, "mode").filter(|m| truthy(Some(m))).cloned().unwrap_or_else(|| jstr(""));
    let rules = get(d, "rules").filter(|m| truthy(Some(m))).cloned().unwrap_or_else(|| json!([]));
    J::Array(vec![value, mode, rules]).to_string()
}

fn utf16_cmp(a: &String, b: &String) -> std::cmp::Ordering {
    utf16_cmp_str(a, b)
}

/// JavaScript's default string order (UTF-16 code units).
pub fn utf16_cmp_str(a: &str, b: &str) -> std::cmp::Ordering {
    a.encode_utf16().cmp(b.encode_utf16())
}

fn by_kind(r: &J) -> Vec<(String, &J)> {
    let mut v: Vec<(String, &J)> = Vec::new();
    for x in list(get(r, "rules"), usize::MAX) {
        let k = sval(get(x, "kind"));
        match v.iter_mut().find(|e| e.0 == k) {
            Some(e) => e.1 = x,
            None => v.push((k, x)),
        }
    }
    v
}

/// `diffRecords(prev, next)`: what changed from the run before that is worth reading (at most 60 entries). A missing
/// list in a record counts as empty (the JavaScript would throw).
pub fn diff_records(prev: Option<&J>, next: Option<&J>) -> Vec<J> {
    let (Some(prev), Some(next)) = (prev.filter(|p| truthy(Some(p))), next.filter(|p| truthy(Some(p)))) else { return Vec::new() };
    let mut out: Vec<J> = Vec::new();
    for s in ["a", "b"] {
        let (pv, nv) = (crate::jsv::num(get(prev, s)), crate::jsv::num(get(next, s)));
        if nv < pv * (1.0 - DROP) {
            out.push(json!({"code": "set", "side": s, "from": jnum(pv), "to": jnum(nv)}));
        }
        let defs = |r: &J| -> String {
            let mut k = uniq(list(get(r, "checks"), usize::MAX).iter().map(|c| def_key(get(c, s).unwrap_or(&J::Null))));
            k.sort_by(utf16_cmp);
            k.join(",")
        };
        if defs(prev) != defs(next) {
            out.push(json!({"code": "def", "side": s}));
        }
    }
    let (was, now) = (by_kind(prev), by_kind(next));
    let tol_of = |r: &J| get(r, "tol").filter(|t| !t.is_null()).cloned();
    for (kind, r) in &now {
        match was.iter().find(|w| &w.0 == kind) {
            None => {
                let mut m = json!({"code": "rule.added", "kind": kind});
                if let (Some(t), Some(o)) = (get(r, "tol"), m.as_object_mut()) {
                    o.insert("to".into(), t.clone());
                }
                out.push(m);
            }
            Some((_, o)) => {
                if tol_of(o) != tol_of(r) {
                    out.push(json!({"code": "rule.tol", "kind": kind, "from": tol_of(o).unwrap_or_else(|| json!(0)), "to": tol_of(r).unwrap_or_else(|| json!(0))}));
                }
            }
        }
    }
    for (kind, r) in &was {
        if !now.iter().any(|n| &n.0 == kind) {
            let mut m = json!({"code": "rule.removed", "kind": kind});
            if let (Some(t), Some(o)) = (get(r, "tol"), m.as_object_mut()) {
                o.insert("to".into(), t.clone());
            }
            out.push(m);
        }
    }
    let mut files: Vec<(String, &J)> = Vec::new();
    for f in list(get(prev, "files"), usize::MAX) {
        let k = sval(get(f, "name"));
        match files.iter_mut().find(|e| e.0 == k) {
            Some(e) => e.1 = f,
            None => files.push((k, f)),
        }
    }
    let mut seen: HashSet<String> = HashSet::new();
    for f in list(get(next, "files"), usize::MAX) {
        let name = sval(get(f, "name"));
        seen.insert(name.clone());
        match files.iter().find(|e| e.0 == name) {
            None => out.push(json!({"code": "file.added", "name": name})),
            Some((_, o)) => {
                if get(o, "size") != get(f, "size") || get(o, "mod") != get(f, "mod") {
                    out.push(json!({"code": "file.changed", "name": name}));
                }
            }
        }
    }
    for f in list(get(prev, "files"), usize::MAX) {
        let name = sval(get(f, "name"));
        if !seen.contains(&name) {
            out.push(json!({"code": "file.removed", "name": name}));
        }
    }
    out.truncate(CAP_DIFF);
    out
}

/// `cleanDef(d)`.
pub fn clean_def(d: Option<&J>) -> J {
    let x = d.filter(|v| matches!(v, J::Object(_) | J::Array(_)));
    let mut o = Map::new();
    o.insert("value".into(), jstr(&str_of(prop(x, "value"), 120)));
    o.insert("n".into(), jnum(num_of(prop(x, "n"))));
    if truthy(prop(x, "label")) {
        o.insert("label".into(), jstr(&str_of(prop(x, "label"), 200)));
    }
    if let Some(J::Array(rules)) = prop(x, "rules") {
        o.insert("mode".into(), jstr(if prop(x, "mode") == Some(&jstr("any")) { "any" } else { "all" }));
        let rs: Vec<J> = rules
            .iter()
            .take(20)
            .map(|r| {
                let r = Some(r);
                let value = match prop(r, "value") {
                    None | Some(J::Null) => String::new(),
                    v => sval(v),
                };
                json!({"field": str_of(prop(r, "field"), 300), "op": str_of(prop(r, "op"), 20), "value": slice16(&value, 300)})
            })
            .collect();
        o.insert("rules".into(), J::Array(rs));
    }
    J::Object(o)
}

/// `cleanRecord(x)`: a record from anything saved; None unless it has an `at` string.
pub fn clean_record(x: &J) -> Option<J> {
    let x = Some(Some(x).filter(|v| matches!(v, J::Object(_)))?);
    if !matches!(prop(x, "at"), Some(J::String(_))) {
        return None;
    }
    let mut out = Map::new();
    for r in REASONS {
        let o = prop(prop(x, "out"), r).filter(|v| matches!(v, J::Object(_) | J::Array(_)));
        let Some(o) = o else { continue };
        let ids: Vec<J> =
            list(prop(Some(o), "ids"), CAP_IDS).into_iter().filter_map(|i| i.as_str().map(|s| jstr(&slice16(s, 60)))).collect();
        let mut e = Map::new();
        e.insert("n".into(), jnum(num_of(prop(Some(o), "n"))));
        e.insert("ids".into(), J::Array(ids));
        if is_pair_reason(r) {
            e.insert("pairs".into(), jnum(num_of(prop(Some(o), "pairs"))));
        }
        if r == "nogeom" {
            e.insert(
                "names".into(),
                J::Array(list(prop(Some(o), "names"), CAP_NAMES).into_iter().map(|n| jstr(&str_of(Some(n), 200))).collect()),
            );
        }
        out.insert(r.to_string(), J::Object(e));
    }
    let rules: Vec<J> = list(prop(x, "rules"), RULE_KINDS.len())
        .into_iter()
        .filter(|r| prop(Some(r), "kind").and_then(J::as_str).is_some_and(|k| RULE_KINDS.contains(&k)))
        .map(|r| {
            let kind = sval(prop(Some(r), "kind"));
            match prop(Some(r), "tol") {
                None => json!({"kind": kind}),
                t => json!({"kind": kind, "tol": jnum(num_of(t))}),
            }
        })
        .collect();
    let files: Vec<J> = list(prop(x, "files"), CAP_FILES)
        .into_iter()
        .map(|f| {
            let f = Some(f);
            json!({"name": str_of(prop(f, "name"), 260), "size": jnum(num_of(prop(f, "size"))), "mod": str_of(prop(f, "mod"), 40), "linked": prop(f, "linked") == Some(&J::Bool(true))})
        })
        .collect();
    let checks: Vec<J> = list(prop(x, "checks"), CAP_CHECKS)
        .into_iter()
        .map(|c| json!({"a": clean_def(prop(Some(c), "a")), "b": clean_def(prop(Some(c), "b"))}))
        .collect();
    let levels: Vec<J> = list(prop(x, "levels"), CAP_LEVELS)
        .into_iter()
        .map(|l| json!({"name": str_of(prop(Some(l), "name"), 120), "n": jnum(num_of(prop(Some(l), "n")))}))
        .collect();
    let diff: Vec<J> = list(prop(x, "diff"), CAP_DIFF)
        .into_iter()
        .filter(|d| matches!(prop(Some(d), "code"), Some(J::String(_))))
        .map(|d| {
            let d = Some(d);
            let mut m = Map::new();
            m.insert("code".into(), jstr(&str_of(prop(d, "code"), 20)));
            if truthy(prop(d, "side")) {
                m.insert("side".into(), jstr(if prop(d, "side") == Some(&jstr("b")) { "b" } else { "a" }));
            }
            if truthy(prop(d, "kind")) {
                m.insert("kind".into(), jstr(&str_of(prop(d, "kind"), 20)));
            }
            if truthy(prop(d, "name")) {
                m.insert("name".into(), jstr(&str_of(prop(d, "name"), 260)));
            }
            if prop(d, "from").is_some_and(J::is_number) {
                m.insert("from".into(), jnum(num_of(prop(d, "from"))));
            }
            if prop(d, "to").is_some_and(J::is_number) {
                m.insert("to".into(), jnum(num_of(prop(d, "to"))));
            }
            J::Object(m)
        })
        .collect();
    Some(json!({
        "v": 1, "at": str_of(prop(x, "at"), 40), "who": str_of(prop(x, "who"), 120), "ms": jnum(num_of(prop(x, "ms"))),
        "ruleSet": str_of(prop(x, "ruleSet"), 120), "rules": rules, "files": files, "a": jnum(num_of(prop(x, "a"))),
        "b": jnum(num_of(prop(x, "b"))), "checks": checks, "levels": levels, "out": out, "tested": jnum(num_of(prop(x, "tested"))),
        "found": jnum(num_of(prop(x, "found"))), "approved": jnum(num_of(prop(x, "approved"))), "diff": diff,
    }))
}

/// `leftOut(rec)`: elements the run did not test (in no set, or with no shape).
pub fn left_out(rec: &J) -> f64 {
    let n = |r: &str| crate::jsv::num(prop(prop(prop(Some(rec), "out"), r), "n"));
    let f = |v: f64| if v.is_nan() || v == 0.0 { 0.0 } else { v };
    f(n("neither")) + f(n("nogeom"))
}

/// `when(at)`: 'YYYY-MM-DD HH:MM UTC'.
fn when(at: &str) -> String {
    format!("{} UTC", slice16(&at.replacen('T', " ", 1), 16))
}

/// `Number.prototype.toLocaleString()` (en-US): grouped thousands, up to three decimals, rounded half away from zero
/// on the number's shortest decimal digits (as ICU does).
pub fn locale_n(v: f64) -> String {
    if v.is_nan() {
        return "NaN".into();
    }
    if v.is_infinite() {
        return if v < 0.0 { "-∞".into() } else { "∞".into() };
    }
    let e = format!("{:e}", v.abs());
    let (mant, exp) = e.split_once('e').unwrap_or((&e, "0"));
    let exp: i64 = exp.parse().unwrap_or(0);
    let digits: Vec<u8> = mant.bytes().filter(u8::is_ascii_digit).map(|b| b - b'0').collect();
    // the value is 0.d1d2d3… × 10^(exp+1)
    let point = exp + 1;
    let mut int: Vec<u8> = Vec::new();
    let mut frac: Vec<u8> = Vec::new();
    for (i, d) in digits.iter().enumerate() {
        if (i as i64) < point {
            int.push(*d);
        } else {
            frac.push(*d);
        }
    }
    while (int.len() as i64) < point {
        int.push(0);
    }
    if point < 0 {
        let mut z = vec![0u8; usize::try_from(-point).unwrap_or(0)];
        z.extend(frac);
        frac = z;
    }
    if frac.len() > 3 {
        let up = frac[3] >= 5;
        frac.truncate(3);
        if up {
            let mut i = frac.len();
            let mut carry = true;
            while carry && i > 0 {
                i -= 1;
                if frac[i] == 9 {
                    frac[i] = 0;
                } else {
                    frac[i] += 1;
                    carry = false;
                }
            }
            let mut j = int.len();
            while carry && j > 0 {
                j -= 1;
                if int[j] == 9 {
                    int[j] = 0;
                } else {
                    int[j] += 1;
                    carry = false;
                }
            }
            if carry {
                int.insert(0, 1);
            }
        }
    }
    while frac.last() == Some(&0) {
        frac.pop();
    }
    if int.is_empty() {
        int.push(0);
    }
    let mut grouped = String::new();
    for (i, d) in int.iter().enumerate() {
        if i > 0 && (int.len() - i).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(char::from(b'0' + d));
    }
    let f: String = frac.iter().map(|d| char::from(b'0' + d)).collect();
    let neg = v < 0.0 || (v == 0.0 && v.is_sign_negative());
    format!("{}{}{}{}", if neg { "-" } else { "" }, grouped, if f.is_empty() { "" } else { "." }, f)
}

/// `setWords(d, t)`: the words of one set as it was defined.
pub fn set_words(d: &J, t: Words<'_>) -> String {
    let v = sval(get(d, "value"));
    if v == "pick" {
        return t("clash.rec.set.pick", &[]);
    }
    if v == "all" {
        return t("clash.src.all", &[]);
    }
    if let Some(rest) = v.strip_prefix("cls:") {
        let cls = rest.strip_prefix("Ifc").unwrap_or(rest).to_string();
        return t("clash.rec.set.class", &[("cls", cls)]);
    }
    if let Some(rest) = v.strip_prefix("set:") {
        let name = t("clash.src.set", &[("name", rest.to_string())]);
        let rules = list(get(d, "rules"), usize::MAX);
        if rules.is_empty() {
            return name;
        }
        let parts: Vec<String> = rules
            .iter()
            .map(|r| {
                let field = sval(get(r, "field"));
                let field = match field.as_bytes() {
                    [c, b':', ..] if c.is_ascii_lowercase() => field[2..].to_string(),
                    _ => field,
                };
                let op = t(&format!("find.op.{}", sval(get(r, "op"))), &[]);
                [field, op, sval(get(r, "value"))].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" ")
            })
            .collect();
        let sep = if get(d, "mode") == Some(&jstr("any")) {
            format!(" {} ", t("clash.rec.or", &[]))
        } else {
            format!(" {} ", t("clash.rec.and", &[]))
        };
        return format!("{name} ({})", parts.join(&sep));
    }
    let label = sval(get(d, "label"));
    if label.is_empty() { v } else { label }
}

/// `ruleWords(r, t)`.
pub fn rule_words(r: &J, t: Words<'_>) -> String {
    let v = match get(r, "tol") {
        None | Some(J::Null) => "0".to_string(),
        x => sval(x),
    };
    t(&format!("clash.rec.rule.{}", sval(get(r, "kind"))), &[("v", v)])
}

/// `diffWords(d, rec, t)`.
pub fn diff_words(d: &J, rec: &J, t: Words<'_>) -> String {
    let side = get(d, "side").and_then(J::as_str).map(str::to_uppercase).unwrap_or_default();
    let code = sval(get(d, "code"));
    let nz = |k: &str| match get(d, k) {
        None => "undefined".to_string(),
        v => sval(v),
    };
    let tol_rule = |kind: &str, to: Option<&J>| {
        let mut r = Map::new();
        r.insert("kind".into(), jstr(kind));
        if let Some(to) = to {
            r.insert("tol".into(), to.clone());
        }
        rule_words(&J::Object(r), t)
    };
    let kind = sval(get(d, "kind"));
    match code.as_str() {
        "set" => t("clash.rec.diff.set", &[("side", side), ("from", nz("from")), ("to", nz("to"))]),
        "def" => {
            let s = sval(get(d, "side"));
            let what = uniq(list(get(rec, "checks"), usize::MAX).iter().map(|c| set_words(get(c, &s).unwrap_or(&J::Null), t))).join(", ");
            t("clash.rec.diff.def", &[("side", side), ("what", what)])
        }
        "rule.tol" => t("clash.rec.diff.tol", &[("rule", tol_rule(&kind, get(d, "to"))), ("from", nz("from"))]),
        "rule.added" => t("clash.rec.diff.ruleadded", &[("rule", tol_rule(&kind, get(d, "to")))]),
        "rule.removed" => t("clash.rec.diff.ruleremoved", &[("rule", tol_rule(&kind, get(d, "to")))]),
        _ => t(&format!("clash.rec.diff.{}", code.replacen('.', "", 1)), &[("name", nz("name"))]),
    }
}

/// One line of a described record: its text and the reason it is about, when it has one.
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub text: String,
    pub reason: Option<String>,
}
/// A section of a described record.
#[derive(Debug, Clone, PartialEq)]
pub struct Section {
    pub id: &'static str,
    pub title: String,
    pub lines: Vec<Line>,
}

/// `describeRecord(rec, t)` → (summary, sections).
pub fn describe_record(rec: &J, t: Words<'_>) -> (String, Vec<Section>) {
    let g = |k: &str| crate::jsv::num(get(rec, k));
    let n = |v: f64| locale_n(v);
    let rules = list(get(rec, "rules"), usize::MAX);
    let summary = t(
        "clash.rec.summary",
        &[
            ("a", n(g("a"))),
            ("b", n(g("b"))),
            ("rules", t("clash.rec.rules.n", &[("n", num_str(rules.len() as f64))])),
            ("out", n(left_out(rec))),
        ],
    );
    let line = |text: String| Line { text, reason: None };
    let mut sections: Vec<Section> = Vec::new();
    let mut add = |id: &'static str, lines: Vec<Line>| {
        if !lines.is_empty() {
            sections.push(Section { id, title: t(&format!("clash.rec.h.{id}"), &[]), lines });
        }
    };
    add("diff", list(get(rec, "diff"), usize::MAX).iter().map(|d| line(diff_words(d, rec, t))).collect());
    let at = sval(get(rec, "at"));
    let who = match get(rec, "who").filter(|w| truthy(Some(w))) {
        Some(w) => sval(Some(w)),
        None => t("clash.rec.noname", &[]),
    };
    add(
        "run",
        vec![
            line(t("clash.rec.when", &[("when", when(&at))])),
            line(t("clash.rec.who", &[("who", who)])),
            line(t("clash.rec.took", &[("s", to_fixed(g("ms") / 1000.0, 1))])),
        ],
    );
    add(
        "files",
        list(get(rec, "files"), usize::MAX)
            .iter()
            .map(|f| {
                let m = sval(get(f, "mod"));
                let modt = if m.is_empty() { t("clash.rec.unknown", &[]) } else { when(&m) };
                let mut s =
                    t("clash.rec.file", &[("name", sval(get(f, "name"))), ("size", n(crate::jsv::num(get(f, "size")))), ("mod", modt)]);
                if get(f, "linked") == Some(&J::Bool(true)) {
                    s = format!("{s} {}", t("clash.rec.linked", &[]));
                }
                line(s)
            })
            .collect(),
    );
    add(
        "sets",
        list(get(rec, "checks"), usize::MAX)
            .iter()
            .flat_map(|c| {
                let (a, b) = (get(c, "a").unwrap_or(&J::Null), get(c, "b").unwrap_or(&J::Null));
                [
                    line(t("clash.rec.seta", &[("what", set_words(a, t)), ("n", n(crate::jsv::num(get(a, "n"))))])),
                    line(t("clash.rec.setb", &[("what", set_words(b, t)), ("n", n(crate::jsv::num(get(b, "n"))))])),
                ]
            })
            .collect(),
    );
    let rs = get(rec, "ruleSet").filter(|w| truthy(Some(w))).map(|w| sval(Some(w))).unwrap_or_else(|| t("clash.rec.noruleset", &[]));
    let mut rl = vec![line(t("clash.rec.ruleset", &[("name", rs)]))];
    rl.extend(rules.iter().map(|r| line(rule_words(r, t))));
    add("rules", rl);
    add(
        "levels",
        list(get(rec, "levels"), usize::MAX)
            .iter()
            .map(|l| {
                let name = get(l, "name").filter(|w| truthy(Some(w))).map(|w| sval(Some(w))).unwrap_or_else(|| t("clash.rec.nolevel", &[]));
                line(t("clash.rec.level", &[("name", name), ("n", n(crate::jsv::num(get(l, "n"))))]))
            })
            .collect(),
    );
    let mut outl = Vec::new();
    for r in REASONS {
        let Some(o) = prop(prop(Some(rec), "out"), r).filter(|o| truthy(Some(o))) else { continue };
        let text = if is_pair_reason(r) {
            t(&format!("clash.rec.out.{r}"), &[("pairs", n(crate::jsv::num(get(o, "pairs")))), ("n", n(crate::jsv::num(get(o, "n"))))])
        } else {
            t(&format!("clash.rec.out.{r}"), &[("n", n(crate::jsv::num(get(o, "n"))))])
        };
        let names = list(get(o, "names"), usize::MAX);
        let text =
            if names.is_empty() { text } else { format!("{text}: {}", names.iter().map(|x| sval(Some(x))).collect::<Vec<_>>().join(", ")) };
        outl.push(Line { text, reason: Some(r.to_string()) });
    }
    add("out", outl);
    add(
        "result",
        vec![
            line(t("clash.rec.tested", &[("n", n(g("tested")))])),
            line(t("clash.rec.foundn", &[("n", n(g("found")))])),
            line(t("clash.rec.approved", &[("n", n(g("approved")))])),
        ],
    );
    (summary, sections)
}

/// `recordCsv(rec, t)`: the record as CSV text (BOM, CRLF, formula-guarded cells).
pub fn record_csv(rec: &J, t: Words<'_>) -> String {
    let (summary, sections) = describe_record(rec, t);
    let mut rows: Vec<[String; 2]> = vec![[t("clash.rec.title", &[]), summary]];
    for s in &sections {
        for l in &s.lines {
            rows.push([s.title.clone(), l.text.clone()]);
        }
    }
    let body: Vec<String> =
        rows.iter().map(|r| r.iter().map(|c| crate::doc_permit_package::csv_cell(c)).collect::<Vec<_>>().join(",")).collect();
    format!("\u{feff}{}\r\n", body.join("\r\n"))
}

/// `runLine(rec)`: the line an issue made from the result carries (BCF text, English).
pub fn run_line(rec: Option<&J>) -> String {
    let Some(rec) = rec else { return String::new() };
    let at = match get(rec, "at") {
        Some(J::String(s)) if !s.is_empty() => s.clone(),
        _ => return String::new(),
    };
    let rs = sval(get(rec, "ruleSet"));
    format!(
        "Check run {}{}: the record of what was checked is with the clash results.",
        when(&at),
        if rs.is_empty() { String::new() } else { format!(", rule set {rs}") }
    )
}
