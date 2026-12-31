//! `clash-rules.js` (0.13 ORS5.3): clash rule sets and the clearance (soft) check. No DOM.
//!
//! A RULE SET is saved by name: which categories are tested against which, the overlap tolerance, the clearance
//! distance, the ignore rules. Rule sets are JSON values (they are saved and shared as JSON): [`clean_rule_set`],
//! [`clean_rule_sets`], [`upsert_rule_set`], [`copy_rule_set`], [`remove_rule_set`], [`export_rule_sets`],
//! [`import_rule_sets`]. The clearance check is [`soft_clashes`] (with [`point_tri`], [`gap_box`], [`surface_gap`]) and
//! [`run_rule_set`] runs a whole set. The JavaScript's default clash engine takes `skip` and `touch`; the Rust one
//! (`clash::clashes`) does not yet, so the engine is always passed in as `RunEnv::clashes`, and `soft_clashes` takes
//! the hard clashes it must leave out as an argument.

use std::collections::HashSet;

use serde_json::{Value as J, json};

use crate::clash::Element;
use crate::clash_record::utf16_cmp_str;
use crate::js::{hypot3, num_str, slice16};
use crate::jsv::{get, jnum, jstr, truthy};

pub const FORMAT: &str = "cadcraft-clash-rules";
pub const VERSION: u32 = 1;
pub const LIMIT_SETS: usize = 200;
pub const LIMIT_PAIRS: usize = 60;
pub const LIMIT_NAME: usize = 80;
pub const LIMIT_NOTE: usize = 400;
pub const LIMIT_FILE: usize = 2_000_000;
pub const LIMIT_MAX: f64 = 1000.0;
pub const DEFAULT_TOLERANCE: f64 = 0.01;
pub const DEFAULT_CLEARANCE: f64 = 0.0;

/// `num(v, d, lo, hi)`: a number from a value (a string may use a comma for the point), clamped; `d` when it is not one.
fn num_in(v: Option<&J>, d: f64, lo: f64, hi: f64) -> f64 {
    let n = match v {
        Some(J::String(s)) => crate::jsv::num(Some(&J::String(s.replacen(',', ".", 1)))),
        other => crate::jsv::num(other),
    };
    let empty = matches!(v, Some(J::String(s)) if s.is_empty());
    if n.is_finite() && !empty && v != Some(&J::Null) { crate::js::min(hi, crate::js::max(lo, n)) } else { d }
}
/// `text(v, n)`: a string with control characters turned into spaces, trimmed, cut to n UTF-16 units.
fn text(v: Option<&J>, n: usize) -> String {
    match v {
        Some(J::String(s)) => {
            let t: String = s.chars().map(|c| if (c as u32) <= 0x1f { ' ' } else { c }).collect();
            slice16(cc_cad::js::trim(&t), n)
        }
        _ => String::new(),
    }
}
fn is_obj(v: Option<&J>) -> bool {
    matches!(v, Some(J::Object(_) | J::Array(_)))
}

/// `cleanRuleSet(x)`: a rule set from anything saved or imported; None for a non-object or a set with no name.
pub fn clean_rule_set(x: &J) -> Option<J> {
    if !is_obj(Some(x)) {
        return None;
    }
    let name = text(get(x, "name"), LIMIT_NAME);
    if name.is_empty() {
        return None;
    }
    let mut pairs: Vec<J> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    if let Some(J::Array(list)) = get(x, "pairs") {
        for p in list {
            let a = text(get(p, "a"), 120);
            let b = text(get(p, "b"), 120);
            if a.is_empty() || b.is_empty() {
                continue;
            }
            let k = if utf16_cmp_str(&a, &b).is_lt() { format!("{a}\n{b}") } else { format!("{b}\n{a}") };
            if !seen.insert(k) {
                continue;
            }
            pairs.push(json!({"a": a, "b": b}));
            if pairs.len() >= LIMIT_PAIRS {
                break;
            }
        }
    }
    let ig = get(x, "ignore").filter(|v| is_obj(Some(v)));
    let g = |k: &str| ig.and_then(|i| get(i, k));
    Some(json!({
        "name": name, "note": text(get(x, "note"), LIMIT_NOTE), "pairs": pairs,
        "tolerance": jnum(num_in(get(x, "tolerance"), DEFAULT_TOLERANCE, 0.0, LIMIT_MAX)),
        "clearance": jnum(num_in(get(x, "clearance"), DEFAULT_CLEARANCE, 0.0, LIMIT_MAX)),
        "ignore": {"sameSystem": g("sameSystem") == Some(&J::Bool(true)), "sameHost": g("sameHost") == Some(&J::Bool(true)),
                   "joined": g("joined") != Some(&J::Bool(false)), "touching": jnum(num_in(g("touching"), 0.0, 0.0, LIMIT_MAX))},
        "touching": if get(x, "touching") == Some(&jstr("warn")) { "warn" } else { "ignore" },
    }))
}

fn name_of(x: &J) -> String {
    crate::jsv::sval(get(x, "name"))
}

/// `cleanRuleSets(list)`: every set cleaned, names unique, at most 200.
pub fn clean_rule_sets(list: &[J]) -> Vec<J> {
    let mut out: Vec<J> = Vec::new();
    let mut names: HashSet<String> = HashSet::new();
    for x in list {
        if let Some(s) = clean_rule_set(x) {
            if names.insert(name_of(&s)) {
                out.push(s);
                if out.len() >= LIMIT_SETS {
                    break;
                }
            }
        }
    }
    out
}

/// `upsertRuleSet(list, set, { was })`: save a set by name (a new one, or `was` = the name it had when edited, which may
/// be renamed). Err `clash.rules.noname` / `clash.rules.exists` as the JavaScript throws.
pub fn upsert_rule_set(list: &[J], set: &J, was: Option<&str>) -> Result<Vec<J>, &'static str> {
    let s = clean_rule_set(set).ok_or("clash.rules.noname")?;
    let sname = name_of(&s);
    let target = was.map_or_else(|| sname.clone(), str::to_string);
    let rest_has = list.iter().filter(|x| name_of(x) != target).any(|x| name_of(x) == sname);
    if rest_has {
        return Err("clash.rules.exists");
    }
    let at = match was {
        Some(w) => list.iter().position(|x| name_of(x) == w),
        None => list.iter().position(|x| name_of(x) == sname),
    };
    let out: Vec<J> = match at {
        Some(i) => list.iter().enumerate().map(|(j, x)| if j == i { s.clone() } else { x.clone() }).collect(),
        None => list.iter().cloned().chain(std::iter::once(s)).collect(),
    };
    Ok(clean_rule_sets(&out))
}

fn free_name(names: &HashSet<String>, base: &str) -> String {
    if !names.contains(base) {
        return base.to_string();
    }
    let mut i = 2;
    loop {
        let n = format!("{base} ({i})");
        i += 1;
        if !names.contains(&n) {
            return n;
        }
    }
}

/// `copyRuleSet(list, name)`: a copy of the set, named "<name> copy" (numbered when taken).
pub fn copy_rule_set(list: &[J], name: &str) -> Vec<J> {
    let Some(src) = list.iter().find(|x| name_of(x) == name) else { return list.to_vec() };
    let names: HashSet<String> = list.iter().map(name_of).collect();
    let mut copy = src.clone();
    if let Some(m) = copy.as_object_mut() {
        m.insert("name".into(), jstr(&free_name(&names, &slice16(&format!("{} copy", name_of(src)), LIMIT_NAME))));
    }
    let all: Vec<J> = list.iter().cloned().chain(std::iter::once(copy)).collect();
    clean_rule_sets(&all)
}

/// `removeRuleSet(list, name)`.
pub fn remove_rule_set(list: &[J], name: &str) -> Vec<J> {
    list.iter().filter(|x| name_of(x) != name).cloned().collect()
}

/// `exportRuleSets(list, names)`: the sets (all, or those named) as JSON text, indented by two spaces.
pub fn export_rule_sets(list: &[J], names: Option<&[String]>) -> String {
    let sets: Vec<J> = list.iter().filter(|x| names.is_none_or(|n| n.contains(&name_of(x)))).cloned().collect();
    serde_json::to_string_pretty(&json!({"format": FORMAT, "version": VERSION, "sets": sets})).unwrap_or_default()
}

/// What `importRuleSets` returns.
#[derive(Debug, Clone, PartialEq)]
pub struct Imported {
    pub list: Vec<J>,
    pub added: usize,
    pub renamed: usize,
    pub replaced: usize,
    pub skipped: usize,
    pub error: Option<&'static str>,
}

/// `importRuleSets(src, list, { onClash })`: untrusted text (None = not a string); size capped, unknown fields dropped.
/// `on_clash` says what a name that is already there does: "rename" (the default), "replace" or "skip".
pub fn import_rule_sets(src: Option<&str>, list: &[J], on_clash: &str) -> Imported {
    let fail = |e: &'static str| Imported { list: list.to_vec(), added: 0, renamed: 0, replaced: 0, skipped: 0, error: Some(e) };
    let Some(src) = src.filter(|s| s.encode_utf16().count() <= LIMIT_FILE) else { return fail("clash.rules.import.size") };
    let Ok(doc) = serde_json::from_str::<J>(src) else { return fail("clash.rules.import.json") };
    let sets = match (get(&doc, "format"), get(&doc, "sets")) {
        (Some(f), Some(J::Array(sets))) if f == &jstr(FORMAT) => sets,
        _ => return fail("clash.rules.import.format"),
    };
    let mut out: Vec<J> = list.to_vec();
    let (mut added, mut renamed, mut replaced, mut skipped) = (0, 0, 0, 0);
    for x in sets.iter().take(LIMIT_SETS) {
        let Some(s) = clean_rule_set(x) else {
            skipped += 1;
            continue;
        };
        let sname = name_of(&s);
        match out.iter().position(|y| name_of(y) == sname) {
            None => {
                out.push(s);
                added += 1;
            }
            Some(at) => {
                if on_clash == "replace" {
                    out[at] = s;
                    replaced += 1;
                } else if on_clash == "skip" {
                    skipped += 1;
                } else {
                    let names: HashSet<String> = out.iter().map(name_of).collect();
                    let mut m = s.as_object().cloned().unwrap_or_default();
                    m.insert("name".into(), jstr(&free_name(&names, &slice16(&sname, LIMIT_NAME - 4))));
                    out.push(J::Object(m));
                    renamed += 1;
                    added += 1;
                }
            }
        }
    }
    Imported { list: clean_rule_sets(&out), added, renamed, replaced, skipped, error: None }
}

type V3 = [f64; 3];

/// `pointTri(p, a, b, c)`: distance from a point to a triangle (Ericson, Real-Time Collision Detection 5.1.5) and the
/// nearest point.
pub fn point_tri(p: V3, a: V3, b: V3, c: V3) -> (f64, V3) {
    let sub = |x: V3, y: V3| [x[0] - y[0], x[1] - y[1], x[2] - y[2]];
    let dot = |u: V3, v: V3| u[0] * v[0] + u[1] * v[1] + u[2] * v[2];
    let at = |t: f64, u: V3| [a[0] + t * u[0], a[1] + t * u[1], a[2] + t * u[2]];
    let (ab, ac, ap) = (sub(b, a), sub(c, a), sub(p, a));
    let (d1, d2) = (dot(ab, ap), dot(ac, ap));
    let q: V3;
    if d1 <= 0.0 && d2 <= 0.0 {
        q = a;
    } else {
        let bp = sub(p, b);
        let (d3, d4) = (dot(ab, bp), dot(ac, bp));
        if d3 >= 0.0 && d4 <= d3 {
            q = b;
        } else {
            let vc = d1 * d4 - d3 * d2;
            if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
                q = at(d1 / (d1 - d3), ab);
            } else {
                let cp = sub(p, c);
                let (d5, d6) = (dot(ab, cp), dot(ac, cp));
                if d6 >= 0.0 && d5 <= d6 {
                    q = c;
                } else {
                    let vb = d5 * d2 - d1 * d6;
                    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
                        q = at(d2 / (d2 - d6), ac);
                    } else {
                        let va = d3 * d6 - d5 * d4;
                        if va <= 0.0 && d4 - d3 >= 0.0 && d5 - d6 >= 0.0 {
                            let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
                            q = [b[0] + w * (c[0] - b[0]), b[1] + w * (c[1] - b[1]), b[2] + w * (c[2] - b[2])];
                        } else {
                            let den = 1.0 / (va + vb + vc);
                            let (v, w) = (vb * den, vc * den);
                            q = [a[0] + ab[0] * v + ac[0] * w, a[1] + ab[1] * v + ac[1] * w, a[2] + ab[2] * v + ac[2] * w];
                        }
                    }
                }
            }
        }
    }
    (hypot3(p[0] - q[0], p[1] - q[1], p[2] - q[2]), q)
}

/// `gapBox(a, b)`: the distance between two boxes `[x0, y0, z0, x1, y1, z1]` (0 where they overlap).
pub fn gap_box(a: &[f64; 6], b: &[f64; 6]) -> f64 {
    let m = crate::js::max;
    hypot3(m(0.0, m(a[0] - b[3], b[0] - a[3])), m(0.0, m(a[1] - b[4], b[1] - a[4])), m(0.0, m(a[2] - b[5], b[2] - a[5])))
}

/// `surfaceGap(a, b, limit)`: the nearest distance between two elements' surfaces by corner-to-face tests both ways,
/// and the middle of the nearest pair (None when nothing is within `limit` on the box test). It is never below the true
/// gap; it can be above it where two long edges pass each other with no corner near.
pub fn surface_gap(a: &Element, b: &Element, limit: f64) -> (f64, Option<V3>) {
    let mut best = f64::INFINITY;
    let mut at: Option<V3> = None;
    let g = |t: &[f32], i: usize| t.get(i).map_or(f64::NAN, |v| f64::from(*v));
    let mut run = |x: &[f32], y: &[f32], box_y: &[f64; 6]| {
        let mut i = 0;
        while i < x.len() {
            let p = [g(x, i), g(x, i + 1), g(x, i + 2)];
            i += 3;
            if p[0] < box_y[0] - limit
                || p[0] > box_y[3] + limit
                || p[1] < box_y[1] - limit
                || p[1] > box_y[4] + limit
                || p[2] < box_y[2] - limit
                || p[2] > box_y[5] + limit
            {
                continue;
            }
            let mut j = 0;
            while j < y.len() {
                let t = |o: usize| [g(y, j + o), g(y, j + o + 1), g(y, j + o + 2)];
                let (ta, tb, tc) = (t(0), t(3), t(6));
                j += 9;
                let lo = crate::js::min(ta[0], crate::js::min(tb[0], tc[0])) - limit;
                let hi = crate::js::max(ta[0], crate::js::max(tb[0], tc[0])) + limit;
                if p[0] < lo || p[0] > hi {
                    continue;
                }
                let (d, q) = point_tri(p, ta, tb, tc);
                if d < best {
                    best = d;
                    at = Some([(p[0] + q[0]) / 2.0, (p[1] + q[1]) / 2.0, (p[2] + q[2]) / 2.0]);
                }
            }
        }
    };
    run(&a.tris, &b.tris, &b.bx);
    run(&b.tris, &a.tris, &a.bx);
    (best, at)
}

/// One clash row as the panel and `toHits` take it.
#[derive(Debug, Clone, PartialEq)]
pub struct ClashRow {
    pub a: f64,
    pub b: f64,
    pub point: Option<V3>,
    pub depth: f64,
    pub kind: Option<String>,
    pub touch: bool,
    pub gap: Option<f64>,
}

/// The pair key `a|b`, the smaller key first.
fn pair_key(a: f64, b: f64) -> String {
    if a < b { format!("{}|{}", num_str(a), num_str(b)) } else { format!("{}|{}", num_str(b), num_str(a)) }
}

/// `skip` as a function of two element keys.
pub type Skip<'a> = &'a dyn Fn(f64, f64) -> bool;

/// `skip` given as a list of pairs (the JavaScript accepts that too).
pub fn skip_from_pairs(pairs: &[[f64; 2]]) -> impl Fn(f64, f64) -> bool + '_ {
    let set: HashSet<String> = pairs.iter().map(|p| pair_key(p[0], p[1])).collect();
    move |a, b| set.contains(&pair_key(a, b))
}

/// `softClashes(A, B, { clearance, skip, hard, shouldStop })`: pairs one from each set that come within `clearance`
/// (metres) of each other without a hard clash between them (`hard` = the hard clashes already found: a pair whose
/// surfaces cross is the hard check's). depth = how far inside the clearance the gap is (clearance - gap); gap = the
/// distance. Deepest first.
pub fn soft_clashes(
    a: &[Element],
    b: &[Element],
    clearance: f64,
    skip: Option<Skip<'_>>,
    hard: &[ClashRow],
    should_stop: Option<&dyn Fn() -> bool>,
) -> Vec<ClashRow> {
    if !(clearance > 0.0) {
        return Vec::new();
    }
    let hard_set: HashSet<String> = hard.iter().map(|h| pair_key(h.a, h.b)).collect();
    let mut all: Vec<(&Element, u8)> = a.iter().map(|e| (e, 0u8)).chain(b.iter().map(|e| (e, 1u8))).collect();
    all.sort_by(|p, q| crate::js::sign_ord(p.0.bx[0] - q.0.bx[0]));
    let mut out: Vec<ClashRow> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut active: Vec<(&Element, u8)> = Vec::new();
    for it in &all {
        let mut i = active.len();
        while i > 0 {
            i -= 1;
            if active[i].0.bx[3] + clearance < it.0.bx[0] {
                active.remove(i);
            }
        }
        for o in &active {
            if o.1 == it.1 || o.0.key == it.0.key {
                continue;
            }
            if skip.is_some_and(|f| f(o.0.key, it.0.key)) {
                continue;
            }
            let (ea, eb) = if o.1 == 0 { (o.0, it.0) } else { (it.0, o.0) };
            let id = pair_key(ea.key, eb.key);
            if seen.contains(&id) || hard_set.contains(&id) {
                continue;
            }
            seen.insert(id);
            if should_stop.is_some_and(|f| f()) {
                return out;
            }
            if gap_box(&ea.bx, &eb.bx) >= clearance {
                continue;
            }
            let (gap, point) = surface_gap(ea, eb, clearance);
            if gap > 1e-9 && gap < clearance {
                out.push(ClashRow {
                    a: ea.key,
                    b: eb.key,
                    point,
                    depth: clearance - gap,
                    kind: Some("soft".into()),
                    touch: false,
                    gap: Some(gap),
                });
            }
        }
        active.push(*it);
    }
    out.sort_by(|x, y| crate::js::sign_ord(y.depth - x.depth));
    out
}

/// What `env.prepare(ka, kb, joined)` returns: the two element lists and the pairs to skip.
pub struct Prepared {
    pub a: Vec<Element>,
    pub b: Vec<Element>,
    pub skip: Option<Box<dyn Fn(f64, f64) -> bool>>,
}

/// The environment of `runRuleSet`.
pub struct RunEnv<'a> {
    pub keys_of: &'a dyn Fn(&str) -> Vec<f64>,
    pub prepare: &'a dyn Fn(&[f64], &[f64], bool) -> Prepared,
    /// the clash engine: `(A, B, tolerance, skip, touch)`
    pub clashes: &'a dyn Fn(&[Element], &[Element], f64, Option<Skip<'_>>, bool) -> Vec<ClashRow>,
    pub system_of: Option<&'a dyn Fn(f64) -> Option<String>>,
    pub host_of: Option<&'a dyn Fn(f64) -> Option<f64>>,
    pub stop: Option<&'a dyn Fn() -> bool>,
    /// what a pair of categories covered: `(a, b, ka, kb)`
    pub checked: Option<&'a mut dyn FnMut(&str, &str, &[f64], &[f64])>,
    /// a clash a rule dropped, with the reason
    pub dropped: Option<&'a mut dyn FnMut(&ClashRow, &str)>,
}

/// `runRuleSet(rs, env)` → (raw, notes): every pair of categories, hard clashes through the engine, clearance checks when
/// the set has a clearance, then the ignore rules. `raw` is the list the panel and `toHits` take, hard clashes first.
/// Err `clash.rules.noname` for a rule set that does not clean (the JavaScript throws a TypeError there).
pub fn run_rule_set(rs: &J, env: &mut RunEnv<'_>) -> Result<(Vec<ClashRow>, Vec<String>), &'static str> {
    let set = clean_rule_set(rs).ok_or("clash.rules.noname")?;
    let mut notes: Vec<String> = Vec::new();
    let mut raw: Vec<ClashRow> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let g = |k: &str| crate::jsv::num(get(&set, k));
    let ig = get(&set, "ignore").cloned().unwrap_or(J::Null);
    let ig_joined = get(&ig, "joined") == Some(&J::Bool(true));
    let ig_system = truthy(get(&ig, "sameSystem"));
    let ig_host = truthy(get(&ig, "sameHost"));
    let ig_touching = crate::jsv::num(get(&ig, "touching"));
    let (tolerance, clearance) = (g("tolerance"), g("clearance"));
    let warn = get(&set, "touching") == Some(&jstr("warn"));
    let pairs: Vec<(String, String)> = match get(&set, "pairs") {
        Some(J::Array(p)) => p.iter().map(|x| (crate::jsv::sval(get(x, "a")), crate::jsv::sval(get(x, "b")))).collect(),
        _ => Vec::new(),
    };
    for (pa, pb) in pairs {
        if env.stop.is_some_and(|f| f()) {
            notes.push("stopped".into());
            break;
        }
        let ka = (env.keys_of)(&pa);
        let kb = (env.keys_of)(&pb);
        if ka.is_empty() || kb.is_empty() {
            notes.push(format!("empty:{pa}|{pb}"));
            continue;
        }
        let prep = (env.prepare)(&ka, &kb, ig_joined);
        if let Some(f) = env.checked.as_mut() {
            f(&pa, &pb, &ka, &kb);
        }
        let skip: Option<Skip<'_>> = prep.skip.as_deref().map(|f| f as Skip<'_>);
        let found = (env.clashes)(&prep.a, &prep.b, tolerance, skip, warn);
        let hard: Vec<ClashRow> = found.iter().filter(|c| !c.touch).cloned().collect();
        let touches: Vec<ClashRow> = found.iter().filter(|c| c.touch).cloned().collect();
        let why = |c: &ClashRow, env: &RunEnv<'_>| -> &'static str {
            if ig_touching > 0.0
                && c.kind.as_deref() != Some("soft")
                && c.kind.as_deref() != Some("touch")
                && c.depth <= ig_touching + 1e-12
            {
                return "touching";
            }
            if ig_system {
                if let Some(s) = env.system_of.and_then(|f| f(c.a)).filter(|s| !s.is_empty()) {
                    if env.system_of.and_then(|f| f(c.b)).as_deref() == Some(s.as_str()) {
                        return "system";
                    }
                }
            }
            if ig_host {
                let ha = env.host_of.and_then(|f| f(c.a));
                let hb = env.host_of.and_then(|f| f(c.b));
                if ha.is_some_and(|h| h == c.b || Some(h) == hb) || hb.is_some_and(|h| h == c.a) {
                    return "host";
                }
            }
            ""
        };
        let mut keep = |c: &ClashRow, env: &mut RunEnv<'_>| -> bool {
            let w = why(c, env);
            if !w.is_empty() {
                if let Some(f) = env.dropped.as_mut() {
                    f(c, w);
                }
            }
            w.is_empty()
        };
        let mut add = |c: ClashRow, raw: &mut Vec<ClashRow>| {
            if seen.insert(pair_key(c.a, c.b)) {
                raw.push(c);
            }
        };
        let kept: Vec<ClashRow> =
            hard.iter().filter(|c| keep(c, env)).map(|c| ClashRow { kind: Some("hard".into()), ..c.clone() }).collect();
        for c in kept {
            add(c, &mut raw);
        }
        if clearance > 0.0 {
            let soft = soft_clashes(&prep.a, &prep.b, clearance, skip, &hard, env.stop);
            for c in soft.into_iter().filter(|c| keep(c, env)) {
                add(c, &mut raw);
            }
        }
        let touched: Vec<ClashRow> =
            touches.iter().map(|c| ClashRow { kind: Some("touch".into()), touch: false, ..c.clone() }).filter(|c| keep(c, env)).collect();
        for c in touched {
            add(c, &mut raw);
        }
    }
    let rank = |k: &Option<String>| match k.as_deref() {
        Some("hard") => 0.0,
        Some("soft") => 1.0,
        Some("touch") => 2.0,
        _ => f64::NAN,
    };
    raw.sort_by(|x, y| {
        let r = rank(&x.kind) - rank(&y.kind);
        let c = if r == 0.0 || r.is_nan() { y.depth - x.depth } else { r };
        crate::js::sign_ord(c)
    });
    Ok((raw, notes))
}
