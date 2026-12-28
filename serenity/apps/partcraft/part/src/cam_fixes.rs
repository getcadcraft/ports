//! cam-fixes.js — Fix buttons for the warnings that name their own remedy (0.16 MW.1039), DOM-free. A warning stays
//! the finished sentence; beside it the place that finds it may hand over a record `{kind, …the figures the warning
//! read…}` ([`stickout_fix`], [`flute_fix`], [`overlap_fix`], [`spacing_fix`], [`feed_fix`], [`pocket_fix`]).
//! [`apply_fix`] changes a copy of the study; [`fix_label`] gives the words of the button (a language key and its
//! figures); [`fix_who`] the operations that use the tool a fix changes.

use crate::cam_holder::HOLDER_LIMITS;
use crate::cam_pattern::{clean_pattern, place_problems, places_of};
use crate::js;
use crate::jv;
use serde_json::Value;

/// `FIX_KINDS`.
pub const FIX_KINDS: [&str; 6] = ["stickout", "flute", "spacing", "sides_overlap", "feed", "pocket"];
const FLUTE_MAX: f64 = 500.0;
const OVERLAP_MAX: f64 = 50.0;

fn up(v: f64, step: f64) -> f64 {
    ((v / step) - 1e-9).ceil() * step
}
fn clean(v: f64) -> f64 {
    js::fixed_num(v, 6)
}
fn same(a: Option<&Value>, b: Option<&Value>) -> bool {
    match (a.and_then(Value::as_f64), b.and_then(Value::as_f64)) {
        (Some(x), Some(y)) => (x - y).abs() < 1e-6,
        _ => false,
    }
}
fn nn(v: Option<&Value>) -> Option<&Value> {
    v.filter(|x| !x.is_null())
}
fn id_of(v: &Value) -> Option<&Value> {
    v.get("id")
}

/// `toolOf(study, id)`: the first tool of the study with that id.
pub fn tool_of<'a>(study: &'a Value, id: Option<&Value>) -> Option<&'a Value> {
    jv::arr(study.get("tools")).iter().find(|x| jv::strict_eq(id_of(x), id))
}
fn tool_index(study: &Value, id: Option<&Value>) -> Option<usize> {
    jv::arr(study.get("tools")).iter().position(|x| jv::strict_eq(id_of(x), id))
}

/// `stickoutFix(tool, r)`: the record of a holder warning (only the "a stickout of at least" kind has one).
pub fn stickout_fix(tool: Option<&Value>, r: &Value) -> Option<Value> {
    let tool = tool.filter(|t| jv::truthy(Some(t)))?;
    if !(jv::is_str(r.get("status"), "hit") && jv::n(r, "clears") <= HOLDER_LIMITS.2) {
        return None;
    }
    let to = up(jv::n(r, "clears"), 0.5);
    if !(to <= HOLDER_LIMITS.2) || !(to > jv::n(r, "stickout")) {
        return None;
    }
    Some(jv::obj(vec![
        ("kind", "stickout".into()),
        ("tool", tool.get("id").cloned().unwrap_or(Value::Null)),
        ("from", r.get("stickout").cloned().unwrap_or(Value::Null)),
        ("to", jv::num(clean(to))),
    ]))
}

/// `fluteFix(tool, depth)`: the record of a "deeper than the flute length" warning.
pub fn flute_fix(tool: Option<&Value>, depth: f64) -> Option<Value> {
    let tool = tool.filter(|t| jv::truthy(Some(t)))?;
    if !(depth > jv::n(tool, "fluteLen")) {
        return None;
    }
    let to = up(depth, 1.0);
    if !(to <= FLUTE_MAX) {
        return None;
    }
    Some(jv::obj(vec![
        ("kind", "flute".into()),
        ("tool", tool.get("id").cloned().unwrap_or(Value::Null)),
        ("from", tool.get("fluteLen").cloned().unwrap_or(Value::Null)),
        ("to", jv::num(clean(to))),
    ]))
}

/// `overlapFix(tool, overlap)`: the record of the two-sided ball cutter overlap warning.
pub fn overlap_fix(tool: &Value, overlap: f64) -> Option<Value> {
    let d = jv::n(tool, "d");
    let to = up(d / 2.0, 0.1);
    if !(overlap < d / 2.0 - 1e-9) || !(to <= OVERLAP_MAX) {
        return None;
    }
    Some(jv::obj(vec![("kind", "sides_overlap".into()), ("from", jv::num(overlap)), ("to", jv::num(clean(to)))]))
}

/// `spacingFix(pattern, box, cutterD)`: the record of the program's overlap of places, from the part's box and the
/// program's largest cutter; none for typed offsets.
pub fn spacing_fix(pattern: Option<&Value>, bx: Option<&Value>, cutter_d: f64) -> Option<Value> {
    let pattern = pattern.filter(|p| jv::truthy(Some(p)))?;
    let bx = bx.filter(|b| jv::truthy(Some(b)))?;
    if !jv::is_str(pattern.get("kind"), "grid") {
        return None;
    }
    let g = |k: &str, i: usize| jv::arr(bx.get(k)).get(i).and_then(|x| jv::as_num(Some(x))).unwrap_or(f64::NAN);
    let w = g("max", 0) - g("min", 0);
    let h = g("max", 1) - g("min", 1);
    let gap = cutter_d + 1.0;
    let (nx, ny, pdx, pdy) = (jv::n(pattern, "nx"), jv::n(pattern, "ny"), jv::n(pattern, "dx"), jv::n(pattern, "dy"));
    let dx = if nx > 1.0 { up(w + gap, 1.0) } else { pdx };
    let dy = if ny > 1.0 { up(h + gap, 1.0) } else { pdy };
    Some(jv::obj(vec![
        ("kind", "spacing".into()),
        ("nx", jv::num(nx)),
        ("ny", jv::num(ny)),
        ("from", jv::nums(&[pdx, pdy])),
        ("to", jv::nums(&[clean(if pdx < 0.0 { -dx } else { dx }), clean(if pdy < 0.0 { -dy } else { dy })])),
        ("box", jv::nums(&[w, h])),
    ]))
}

/// `feedFix(path, max)`: the record of the travel check's feed line.
pub fn feed_fix(path: &Value, max: f64) -> Option<Value> {
    let tool = path.get("tool").filter(|t| jv::truthy(Some(t)))?;
    if !(max > 0.0) {
        return None;
    }
    Some(jv::obj(vec![
        ("kind", "feed".into()),
        ("tool", tool.get("id").cloned().unwrap_or(Value::Null)),
        ("op", path.get("op").and_then(|o| o.get("id")).cloned().unwrap_or(Value::Null)),
        ("from", path.get("speeds").and_then(|s| s.get("feed")).cloned().unwrap_or(Value::Null)),
        ("toolFeed", nn(tool.get("feed")).cloned().unwrap_or(Value::Null)),
        ("to", jv::num(max)),
    ]))
}

/// `pocketFix(path, pockets)`: the record of the travel check's pockets line.
pub fn pocket_fix(path: &Value, pockets: f64) -> Option<Value> {
    let tool = path.get("tool").filter(|t| jv::truthy(Some(t)))?;
    Some(jv::obj(vec![
        ("kind", "pocket".into()),
        ("tool", tool.get("id").cloned().unwrap_or(Value::Null)),
        ("from", tool.get("number").cloned().unwrap_or(Value::Null)),
        ("pockets", jv::num(pockets)),
    ]))
}

/// `freePocket(study, tool, n)`: the lowest pocket 1…n that no tool of the study but `tool` stands in, or 0.
pub fn free_pocket(study: &Value, tool: &Value, n: f64) -> f64 {
    let used: Vec<f64> = jv::arr(study.get("tools"))
        .iter()
        .filter(|x| !jv::strict_eq(id_of(x), id_of(tool)))
        .filter_map(|x| x.get("number").and_then(Value::as_f64))
        .collect();
    let mut i = 1.0;
    while i <= n {
        if !used.contains(&i) {
            return i;
        }
        i += 1.0;
    }
    0.0
}

/// `fixWho(study, fix)`: the operations (names) that use a tool.
pub fn fix_who(study: &Value, fix: &Value) -> Vec<String> {
    if !jv::truthy(fix.get("tool")) {
        return Vec::new();
    }
    jv::arr(study.get("ops"))
        .iter()
        .filter(|o| jv::strict_eq(o.get("tool"), fix.get("tool")))
        .map(|o| if jv::truthy(o.get("name")) { js::str_of(o.get("name")) } else { js::str_of(o.get("id")) })
        .collect()
}

/// `fixLabel(fix, study)`: the words of a button: a language key and its figures (`kinds` says how the panel shows each
/// in the part's unit); `None` for no button (e.g. no free pocket).
pub fn fix_label(fix: &Value, study: &Value) -> Option<Value> {
    let fv = |k: &str| fix.get(k).cloned().unwrap_or(Value::Null);
    let to_i = |i: usize| jv::arr(fix.get("to")).get(i).and_then(|x| jv::as_num(Some(x))).unwrap_or(f64::NAN);
    let one = |key: &str, vars: Vec<(&str, Value)>, kinds: Vec<(&str, Value)>| {
        Some(jv::obj(vec![("key", key.into()), ("vars", jv::obj(vars)), ("kinds", jv::obj(kinds))]))
    };
    match jv::s(fix, "kind") {
        "stickout" => one("mfg.fix1.stickout", vec![("to", fv("to"))], vec![("to", "len".into())]),
        "flute" => one("mfg.fix1.flute", vec![("to", fv("to"))], vec![("to", "len".into())]),
        "sides_overlap" => one("mfg.fix1.overlap", vec![("to", fv("to"))], vec![("to", "len".into())]),
        "spacing" => {
            if jv::n(fix, "nx") > 1.0 && jv::n(fix, "ny") > 1.0 {
                one(
                    "mfg.fix1.spacing",
                    vec![("dx", jv::num(to_i(0).abs())), ("dy", jv::num(to_i(1).abs()))],
                    vec![("dx", "len".into()), ("dy", "len".into())],
                )
            } else {
                let v = if jv::n(fix, "nx") > 1.0 { to_i(0) } else { to_i(1) };
                one("mfg.fix1.spacing_one", vec![("d", jv::num(v.abs()))], vec![("d", "len".into())])
            }
        }
        "feed" => one("mfg.fix1.feed", vec![("to", fv("to"))], vec![("to", "feed".into())]),
        "pocket" => {
            let tool = tool_of(study, fix.get("tool"));
            let n = tool.map_or(0.0, |t| free_pocket(study, t, jv::n(fix, "pockets")));
            if n != 0.0 { one("mfg.fix1.pocket", vec![("to", jv::num(n))], vec![]) } else { None }
        }
        _ => None,
    }
}

fn refused(why: &str) -> Value {
    jv::obj(vec![("refused", why.into())])
}
fn changed(label: Option<Value>, what: &str, from: Value, to: Value) -> Value {
    jv::obj(vec![("label", label.unwrap_or(Value::Null)), ("changed", jv::obj(vec![("what", what.into()), ("from", from), ("to", to)]))])
}

/// `applyFix(study, fix)`: do the fix on `study` (a copy the caller owns). Checks that it is still valid on the study
/// as it is NOW. → `{label, changed: {what, from, to}}` or `{refused: 'stale' | 'limit'}`.
pub fn apply_fix(study: &mut Value, fix: &Value) -> Value {
    if !jv::is_obj_like(Some(study)) || !jv::is_obj_like(Some(fix)) || !FIX_KINDS.contains(&jv::s(fix, "kind")) {
        return refused("stale");
    }
    let fv = |k: &str| fix.get(k).cloned().unwrap_or(Value::Null);
    let (to, from) = (jv::n(fix, "to"), fix.get("from"));
    match jv::s(fix, "kind") {
        "stickout" | "flute" => {
            let is_stick = jv::s(fix, "kind") == "stickout";
            let Some(ti) = tool_index(study, fix.get("tool")) else { return refused("stale") };
            let tool = &study["tools"][ti];
            let cur = if is_stick {
                tool.get("holder").filter(|h| jv::truthy(Some(h))).and_then(|h| h.get("stickout"))
            } else {
                tool.get("fluteLen")
            };
            if (is_stick && !tool.get("holder").is_some_and(|h| jv::truthy(Some(h)))) || !same(cur, from) {
                return refused("stale");
            }
            let max = if is_stick { HOLDER_LIMITS.2 } else { FLUTE_MAX };
            if !(to > 0.0 && to <= max) {
                return refused("limit");
            }
            let label = fix_label(fix, study);
            if is_stick {
                jv::set(&mut study["tools"][ti]["holder"], "stickout", fv("to"));
            } else {
                jv::set(&mut study["tools"][ti], "fluteLen", fv("to"));
            }
            changed(label, if is_stick { "stickout" } else { "flute" }, fv("from"), fv("to"))
        }
        "sides_overlap" => {
            let sd = study.get("setup").and_then(|s| s.get("sides")).filter(|s| jv::truthy(Some(s)));
            let Some(sd) = sd else { return refused("stale") };
            if !same(sd.get("overlap"), from) {
                return refused("stale");
            }
            if !(to >= 0.0 && to <= OVERLAP_MAX) {
                return refused("limit");
            }
            let label = fix_label(fix, study);
            jv::set(&mut study["setup"]["sides"], "overlap", fv("to"));
            changed(label, "overlap", fv("from"), fv("to"))
        }
        "spacing" => {
            let Some(p) = study.get("setup").and_then(|s| s.get("pattern")).filter(|p| jv::truthy(Some(p))).cloned() else {
                return refused("stale");
            };
            let ff = |i: usize| jv::arr(fix.get("from")).get(i);
            let fb = |i: usize| jv::arr(fix.get("box")).get(i).and_then(|x| jv::as_num(Some(x))).unwrap_or(f64::NAN);
            let ft = |i: usize| jv::arr(fix.get("to")).get(i).cloned().unwrap_or(Value::Null);
            if !jv::is_str(p.get("kind"), "grid")
                || jv::n(&p, "nx") != jv::n(fix, "nx")
                || jv::n(&p, "ny") != jv::n(fix, "ny")
                || !same(p.get("dx"), ff(0))
                || !same(p.get("dy"), ff(1))
            {
                return refused("stale");
            }
            let mut cand = p.clone();
            jv::set(&mut cand, "dx", ft(0));
            jv::set(&mut cand, "dy", ft(1));
            let Ok(next) = clean_pattern(Some(&cand)) else { return refused("limit") };
            let bx = jv::obj(vec![("min", jv::nums(&[0.0, 0.0, 0.0])), ("max", jv::nums(&[fb(0), fb(1), 0.0]))]);
            let big = jv::obj(vec![("min", jv::nums(&[-1e9, -1e9, 0.0])), ("max", jv::nums(&[1e9, 1e9, 0.0]))]);
            if place_problems(&bx, &big, &places_of(&next)).1 {
                return refused("limit");
            }
            let label = fix_label(fix, study);
            jv::set(&mut study["setup"], "pattern", next);
            changed(label, "spacing", fv("from"), fv("to"))
        }
        "feed" => {
            let ti = tool_index(study, fix.get("tool"));
            let def = study.get("setup").and_then(|s| s.get("machine")).and_then(|m| m.get("def")).filter(|d| jv::truthy(Some(d)));
            let (Some(ti), Some(def)) = (ti, def) else { return refused("stale") };
            let tf = nn(study["tools"][ti].get("feed"));
            let want = nn(fix.get("toolFeed"));
            let feed_same = match (tf.and_then(Value::as_f64), want.and_then(Value::as_f64)) {
                (Some(a), Some(b)) => a == b,
                _ => tf.is_none() && want.is_none(),
            };
            if !same(def.get("feedMax"), fix.get("to")) || !feed_same {
                return refused("stale");
            }
            if !(to > 0.0 && to < 1e6) {
                return refused("limit");
            }
            let label = fix_label(fix, study);
            jv::set(&mut study["tools"][ti], "feed", fv("to"));
            changed(label, "feed", fv("from"), fv("to"))
        }
        _ => {
            let ti = tool_index(study, fix.get("tool"));
            let def = study.get("setup").and_then(|s| s.get("machine")).and_then(|m| m.get("def")).filter(|d| jv::truthy(Some(d)));
            let (Some(ti), Some(def)) = (ti, def) else { return refused("stale") };
            if !jv::strict_eq(study["tools"][ti].get("number"), fix.get("from")) || !jv::strict_eq(def.get("pockets"), fix.get("pockets")) {
                return refused("stale");
            }
            let n = free_pocket(study, &study["tools"][ti], jv::n(fix, "pockets"));
            if n == 0.0 {
                return refused("limit");
            }
            let label = fix_label(fix, study);
            jv::set(&mut study["tools"][ti], "number", jv::num(n));
            changed(label, "pocket", fv("from"), jv::num(n))
        }
    }
}
