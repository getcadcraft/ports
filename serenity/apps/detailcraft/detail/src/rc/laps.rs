//! rc/laps.js — where the laps of a bar group go (cc-rc, 0.14 MW.501). No DOM, no words. Millimetres.
//!
//!   `cleanLapPlan(x)` → `{ mode, at, free, draw }` (untrusted input; defaults = the old behaviour)
//!   `lapShare(plan, n)` → % of the n bars of a group that lap at one section
//!   `lapShift(lapL)` → the distance between the laps of neighbouring bars when staggered
//!   `planRun(o)` → `{ pieces, centres, issues }` one bar's pieces
//!   `lapMarks(draw, a, b, side, h)` → the drawing marks of one lap

use crate::js::{max, min, round, to_number};
use serde_json::{Value, json};

pub const LAP_MODES: [&str; 3] = ["equal", "stagger", "at"];
pub const LAP_DRAWS: [&str; 3] = ["side", "ticks", "mark"];
pub const TOL: f64 = 0.5;
pub const MAX_AT: usize = 40;
pub const MAX_FREE: usize = 40;
const STEP: f64 = 25.0;

fn fin(v: Option<&Value>, lo: f64, hi: f64) -> Option<f64> {
    let n = to_number(v?);
    (n.is_finite() && n >= lo && n <= hi).then_some(n)
}
fn r1(v: f64) -> f64 {
    round(v * 10.0) / 10.0
}
/// `cleanLapPlan(x)`.
pub fn clean_lap_plan(x: &Value) -> Value {
    let mut mode = "equal";
    let mut at: Vec<f64> = Vec::new();
    let mut free: Vec<Value> = Vec::new();
    let mut draw = "side";
    if x.is_object() {
        if let Some(m) = x.get("mode").and_then(Value::as_str)
            && LAP_MODES.contains(&m)
        {
            mode = m;
        }
        if let Some(d) = x.get("draw").and_then(Value::as_str)
            && LAP_DRAWS.contains(&d)
        {
            draw = d;
        }
        if let Some(a) = x.get("at").and_then(Value::as_array) {
            let mut vals: Vec<f64> = a.iter().filter_map(|v| fin(Some(v), 0.0, 1e6)).filter(|v| !v.is_nan()).collect();
            vals.sort_by(|p, q| p.total_cmp(q));
            vals.dedup_by(|a, b| *a == *b);
            at = vals.into_iter().take(MAX_AT).collect();
        }
        if let Some(f) = x.get("free").and_then(Value::as_array) {
            for z in f.iter().take(MAX_FREE) {
                let Some(a) = fin(z.get("from"), -1e6, 1e6) else { continue };
                let Some(b) = fin(z.get("to"), -1e6, 1e6) else { continue };
                if b - a < TOL {
                    continue;
                }
                let role = match z.get("role").and_then(Value::as_str) {
                    Some("top") => "top",
                    Some("bot") => "bot",
                    _ => "all",
                };
                free.push(json!({ "from": a, "to": b, "role": role }));
            }
        }
    }
    let mut o = json!({ "mode": mode, "at": at, "free": free, "draw": draw });
    if let Some(by) = clean_by(x.get("by").unwrap_or(&Value::Null)) {
        o["by"] = by;
    }
    o
}
/// The most bars a layer's places can be given for.
pub const MAX_BARS_BY: usize = 200;
fn places(v: Option<&Value>) -> Vec<f64> {
    let mut a: Vec<f64> = v.and_then(Value::as_array).into_iter().flatten().filter_map(|q| fin(Some(q), 0.0, 1e6)).collect();
    a.sort_by(|p, q| p.total_cmp(q));
    a.dedup();
    a.truncate(MAX_AT);
    a
}
fn bar_key(n: f64) -> Option<usize> {
    (n.fract() == 0.0 && n >= 0.0 && n < MAX_BARS_BY as f64).then_some(n as usize)
}
/// The per-layer and per-bar places of a plan (MW.1410), cleaned; None when there are none (then the plan reads as before).
fn clean_by(x: &Value) -> Option<Value> {
    let mut out = serde_json::Map::new();
    for layer in ["top", "bottom"] {
        let Some(src) = x.get(layer).filter(|s| s.is_object()) else { continue };
        let mut o = serde_json::Map::new();
        let at = places(src.get("at"));
        let mut bars = serde_json::Map::new();
        if let Some(b) = src.get("bars").filter(|b| b.is_object()).and_then(Value::as_object) {
            for (k, v) in b {
                let a = places(Some(v));
                if let (Some(i), false) = (bar_key(crate::js::str_to_number(k)), a.is_empty()) {
                    bars.insert(i.to_string(), json!(a));
                }
            }
        }
        if !at.is_empty() {
            o.insert("at".into(), json!(at));
        }
        if !bars.is_empty() {
            // a JS object keeps integer keys in ascending order
            let mut keyed: Vec<(usize, Value)> = bars.into_iter().filter_map(|(k, v)| k.parse().ok().map(|i| (i, v))).collect();
            keyed.sort_by_key(|(i, _)| *i);
            o.insert("bars".into(), Value::Object(keyed.into_iter().map(|(i, v)| (i.to_string(), v)).collect()));
        }
        let mut gone: Vec<usize> =
            src.get("gone").and_then(Value::as_array).into_iter().flatten().filter_map(|v| bar_key(to_number(v))).collect();
        gone.sort_unstable();
        gone.dedup();
        if !gone.is_empty() {
            o.insert("gone".into(), json!(gone));
        }
        if !o.is_empty() {
            out.insert(layer.into(), Value::Object(o));
        }
    }
    (!out.is_empty()).then_some(Value::Object(out))
}
/// `layerKey(role)`.
pub fn layer_key(role: &str) -> Option<&'static str> {
    match role {
        "bot" => Some("bottom"),
        "top" => Some("top"),
        _ => None,
    }
}
/// `barPlaces(plan, role, index)`: the places bar `index` of a layer was given, or None (then the mode places them).
pub fn bar_places(plan: &Value, role: &str, index: f64) -> Option<Vec<f64>> {
    let b = plan.get("by")?.get(layer_key(role)?)?;
    let nums = |v: &Value| -> Vec<f64> { v.as_array().into_iter().flatten().filter_map(Value::as_f64).collect() };
    if let Some(v) = b.get("bars").and_then(|m| m.get(crate::js::num_to_string(index))) {
        return Some(nums(v));
    }
    b.get("at").map(nums)
}
/// `lapShareAt(c, centres, L)`: the share (%) of a layer's bars lapped at the section c (MW.1410): the bars with a lap centre no
/// further than one lap length L from c.
pub fn lap_share_at(c: f64, centres: &[Vec<f64>], l: f64) -> f64 {
    let n = centres.len();
    if n == 0 {
        return 100.0;
    }
    100.0 * centres.iter().filter(|list| list.iter().any(|q| (q - c).abs() <= l + TOL)).count() as f64 / n as f64
}
/// `runPieces(x0, x1, centres, lens)`: the pieces of one bar lapped at `centres` (sorted), lap j being lens[j] long.
pub fn run_pieces(x0: f64, x1: f64, centres: &[f64], lens: &[f64]) -> Vec<Value> {
    build(x0, x1, centres, &|j| lens.get(j).copied().unwrap_or(f64::NAN))
}
/// `lapShare(plan, n)`.
pub fn lap_share(plan: &Value, n: f64) -> f64 {
    if plan.get("mode").and_then(Value::as_str) == Some("stagger") && n > 1.0 { 100.0 * (n / 2.0).ceil() / n } else { 100.0 }
}
/// `lapShift(lapL)`.
pub fn lap_shift(lap_l: f64) -> f64 {
    (1.3 * lap_l / STEP - 1e-9).ceil() * STEP
}
fn hit(c: f64, l: f64, zones: &[Value]) -> Option<&Value> {
    zones.iter().find(|z| {
        let to = z.get("to").and_then(Value::as_f64).unwrap_or(0.0);
        let from = z.get("from").and_then(Value::as_f64).unwrap_or(0.0);
        c - l / 2.0 < to - TOL && c + l / 2.0 > from + TOL
    })
}
fn build(x0: f64, x1: f64, cs: &[f64], len: &dyn Fn(usize) -> f64) -> Vec<Value> {
    let mut out = Vec::new();
    let n = cs.len();
    for j in 0..=n {
        let s = if j == 0 { x0 } else { cs.get(j - 1).copied().unwrap_or(x0) - len(j - 1) / 2.0 };
        let e = if j == n { x1 } else { cs.get(j).copied().unwrap_or(x1) + len(j) / 2.0 };
        out.push(json!({ "s": s, "e": e, "first": j == 0, "last": j == n }));
    }
    out
}
fn piece_len(p: &Value, h0: f64, h1: f64) -> f64 {
    let s = p.get("s").and_then(Value::as_f64).unwrap_or(0.0);
    let e = p.get("e").and_then(Value::as_f64).unwrap_or(0.0);
    e - s
        + if p.get("first").and_then(Value::as_bool) == Some(true) { h0 } else { 0.0 }
        + if p.get("last").and_then(Value::as_bool) == Some(true) { h1 } else { 0.0 }
}
/// The old equal-step pieces (elements.js `pieces(x0, x1, stock, lapL, h0, h1)`).
pub fn equal_pieces(x0: f64, x1: f64, stock: f64, lap_l: f64, h0: f64, h1: f64) -> Vec<Value> {
    let run = x1 - x0;
    let total = run + h0 + h1;
    if total <= stock + 1e-6 || lap_l >= stock - 1.0 {
        return vec![json!({ "s": x0, "e": x1, "first": true, "last": true })];
    }
    let mut k = 2.0;
    while k < 200.0 && (total + (k - 1.0) * lap_l) / k > stock + 1e-6 {
        k += 1.0;
    }
    let step = (run + (k - 1.0) * lap_l) / k;
    let count = usize::try_from(cc_civil::js::i64_of(k).unwrap_or(0)).unwrap_or(0);
    let mut out = Vec::new();
    for i in 0..count {
        let fi = i as f64;
        let s = x0 + fi * (step - lap_l);
        let e = if i + 1 == count { x1 } else { s + step };
        out.push(json!({ "s": s, "e": e, "first": i == 0, "last": i + 1 == count }));
    }
    out
}
/// `planRun(o)` with the standard equal-step pieces.
pub fn plan_run(o: &Value) -> Value {
    let x0 = o.get("x0").and_then(Value::as_f64).unwrap_or(0.0);
    let x1 = o.get("x1").and_then(Value::as_f64).unwrap_or(0.0);
    let stock = o.get("stock").and_then(Value::as_f64).unwrap_or(0.0);
    let lap_l = o.get("lapL").and_then(Value::as_f64).unwrap_or(0.0);
    let h0 = o.get("h0").and_then(Value::as_f64).unwrap_or(0.0);
    let h1 = o.get("h1").and_then(Value::as_f64).unwrap_or(0.0);
    let plan = o.get("plan").cloned().unwrap_or_else(|| clean_lap_plan(&json!({})));
    let index = o.get("index").and_then(Value::as_f64).unwrap_or(0.0);
    let n = o.get("n").and_then(Value::as_f64).unwrap_or(1.0);
    let role = o.get("role").and_then(Value::as_str).unwrap_or("all").to_string();
    let zones: Vec<Value> = plan
        .get("free")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|z| {
            let r = z.get("role").and_then(Value::as_str).unwrap_or("all");
            r == "all" || r == role
        })
        .cloned()
        .collect();
    let total = x1 - x0 + h0 + h1;
    let mut issues: Vec<Value> = Vec::new();
    if total <= stock + 1e-6 || lap_l >= stock - 1.0 {
        return json!({ "pieces": [{ "s": x0, "e": x1, "first": true, "last": true }], "centres": [], "issues": [] });
    }
    let mut cs: Vec<f64> = Vec::new();
    let mode = plan.get("mode").and_then(Value::as_str).unwrap_or("equal");
    // MW.1410: places given to this bar or its layer; no stagger shift for those
    let own = bar_places(&plan, &role, index);
    if own.is_some() || mode == "at" {
        let lo = x0 + lap_l / 2.0;
        let hi = x1 - lap_l / 2.0;
        let list: Vec<f64> = match own {
            Some(v) => v,
            None => plan.get("at").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_f64).collect(),
        };
        for c in list {
            if c < lo - TOL || c > hi + TOL {
                issues.push(json!({ "code": "lap-out", "at": r1(c) }));
            } else {
                cs.push(min(hi, max(lo, c)));
            }
        }
        cs.sort_by(|a, b| a.total_cmp(b));
        let mut keep: Vec<f64> = Vec::new();
        for c in cs {
            if keep.is_empty() || c - keep.last().copied().unwrap_or(f64::NEG_INFINITY) >= lap_l - TOL {
                keep.push(c);
            } else {
                issues.push(json!({ "code": "lap-out", "at": r1(c) }));
            }
        }
        cs = keep;
    } else {
        let shift = if mode == "stagger" && n > 1.0 { lap_shift(lap_l) } else { 0.0 };
        let half = if stock - shift / 2.0 > lap_l + 1.0 { shift / 2.0 } else { 0.0 };
        let base = equal_pieces(x0, x1, stock - half, lap_l, h0, h1);
        let sign =
            if shift != 0.0 && half != 0.0 { if (cc_civil::js::i64_of(index).unwrap_or(0) % 2) != 0 { 1.0 } else { -1.0 } } else { 0.0 };
        for p in &base {
            if p.get("last").and_then(Value::as_bool) == Some(false) {
                let e = p.get("e").and_then(Value::as_f64).unwrap_or(0.0);
                cs.push(e - lap_l / 2.0 + sign * half);
            }
        }
    }
    let ok = |j: usize, c: f64, cs: &[f64]| -> bool {
        if hit(c, lap_l, &zones).is_some() {
            return false;
        }
        if c - lap_l / 2.0 < x0 - TOL || c + lap_l / 2.0 > x1 + TOL {
            return false;
        }
        if j > 0 && cs.get(j - 1).is_some_and(|prev| c - prev < lap_l - TOL) {
            return false;
        }
        if let Some(next) = cs.get(j + 1)
            && next - c < lap_l - TOL
        {
            return false;
        }
        let prev_start = if j == 0 { x0 } else { cs.get(j - 1).copied().unwrap_or(x0) - lap_l / 2.0 };
        let next_end = if let Some(next) = cs.get(j + 1) { next + lap_l / 2.0 } else { x1 };
        let a = c + lap_l / 2.0 - prev_start + if j == 0 { h0 } else { 0.0 };
        let b = next_end - (c - lap_l / 2.0) + if j + 1 == cs.len() { h1 } else { 0.0 };
        a <= stock + 1e-6 && b <= stock + 1e-6
    };
    if !zones.is_empty() {
        let mut j = 0;
        while j < cs.len() {
            let Some(cj) = cs.get(j).copied() else { break };
            let Some(z) = hit(cj, lap_l, &zones).cloned() else {
                j += 1;
                continue;
            };
            let mut found: Option<f64> = None;
            let mut d = STEP;
            while d <= total && found.is_none() {
                for sg in [-1.0, 1.0] {
                    let c = cj + sg * d;
                    if ok(j, c, &cs) {
                        found = Some(c);
                        break;
                    }
                }
                d += STEP;
            }
            match found {
                Some(c) => {
                    if let Some(slot) = cs.get_mut(j) {
                        *slot = c;
                    }
                }
                None => issues.push(json!({
                    "code": "lap-zone", "at": r1(cj),
                    "from": r1(z.get("from").and_then(Value::as_f64).unwrap_or(0.0)),
                    "to": r1(z.get("to").and_then(Value::as_f64).unwrap_or(0.0))
                })),
            }
            j += 1;
        }
    }
    let ps = build(x0, x1, &cs, &|_| lap_l);
    for p in &ps {
        let pl = piece_len(p, h0, h1);
        if pl > stock + 1e-6 {
            issues.push(json!({
                "code": "lap-long",
                "at": r1(p.get("e").and_then(Value::as_f64).unwrap_or(0.0)),
                "len": r1(pl),
                "stock": stock
            }));
        }
    }
    json!({ "pieces": ps, "centres": cs, "issues": issues })
}
/// `lapMarks(draw, a, b, side, h)`.
pub fn lap_marks(draw: &str, a: [f64; 3], b: [f64; 3], side: [f64; 3], h: f64) -> Vec<Value> {
    let add = |p: [f64; 3], k: f64| -> Value { json!([p[0] + side[0] * k, p[1] + side[1] * k, p[2] + side[2] * k]) };
    if draw == "ticks" {
        return vec![json!({ "kind": "tick", "pts": [add(a, -h), add(a, h)] }), json!({ "kind": "tick", "pts": [add(b, -h), add(b, h)] })];
    }
    if draw == "mark" {
        return vec![
            json!({ "kind": "mark", "pts": [add(a, h), add(b, h)] }),
            json!({ "kind": "mark", "pts": [add(a, h * 0.5), add(a, h * 1.5)] }),
            json!({ "kind": "mark", "pts": [add(b, h * 0.5), add(b, h * 1.5)] }),
        ];
    }
    Vec::new()
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn lap_plan_share_shift_and_run() {
        let p = clean_lap_plan(&json!({ "mode": "stagger", "draw": "ticks", "free": [{ "from": 100, "to": 300, "role": "top" }] }));
        assert_eq!(p["mode"], json!("stagger"));
        assert_eq!(p["draw"], json!("ticks"));
        assert_eq!(p["free"][0]["from"], json!(100.0));
        assert!((lap_share(&p, 4.0) - 50.0).abs() < 1e-12);
        assert!((lap_share(&clean_lap_plan(&json!({ "mode": "equal" })), 4.0) - 100.0).abs() < 1e-12);
        assert!((lap_shift(400.0) - 525.0).abs() < 1e-12);
        let o = json!({ "x0": 0, "x1": 12000, "stock": 6000, "lapL": 400, "h0": 0, "h1": 0, "plan": clean_lap_plan(&json!({ "mode": "equal" })), "index": 0, "n": 4, "role": "all" });
        let r = plan_run(&o);
        assert_eq!(r["centres"], json!([4066.666666666667, 7933.333333333334]));
        assert_eq!(r["pieces"][0]["e"], json!(4266.666666666667));
        assert_eq!(r["pieces"][2]["s"], json!(7733.333333333334));
        let st0 = plan_run(
            &json!({ "x0": 0, "x1": 12000, "stock": 6000, "lapL": 400, "plan": clean_lap_plan(&json!({ "mode": "stagger" })), "index": 0, "n": 4 }),
        );
        assert_eq!(st0["centres"], json!([3804.166666666667, 7670.833333333334]));
        let st1 = plan_run(
            &json!({ "x0": 0, "x1": 12000, "stock": 6000, "lapL": 400, "plan": clean_lap_plan(&json!({ "mode": "stagger" })), "index": 1, "n": 4 }),
        );
        assert_eq!(st1["centres"], json!([4329.166666666667, 8195.833333333334]));
        let at = plan_run(
            &json!({ "x0": 0, "x1": 12000, "stock": 6000, "lapL": 400, "h0": 100, "h1": 100, "plan": clean_lap_plan(&json!({ "mode": "at", "at": [3000, 8000] })), "role": "top" }),
        );
        assert_eq!(at["centres"], json!([3000.0, 8000.0]));
        let ticks = lap_marks("ticks", [0.0, 0.0, 0.0], [400.0, 0.0, 0.0], [0.0, 1.0, 0.0], 50.0);
        assert_eq!(ticks[0], json!({ "kind": "tick", "pts": [[0.0, -50.0, 0.0], [0.0, 50.0, 0.0]] }));
        let marks = lap_marks("mark", [0.0, 0.0, 0.0], [400.0, 0.0, 0.0], [0.0, 1.0, 0.0], 50.0);
        assert_eq!(marks.len(), 3);
        assert_eq!(marks[1], json!({ "kind": "mark", "pts": [[0.0, 25.0, 0.0], [0.0, 75.0, 0.0]] }));
        assert!(lap_marks("side", [0.0; 3], [0.0; 3], [0.0; 3], 1.0).is_empty());
    }
}

/// `lapPlace(o)` (MW.631): where a lap dragged along its bar may go. The lap (length `lapL`, centre `from`) is asked to go to
/// `want`; it moves in 5 mm steps and stops at the last place that keeps it out of a free zone (for its role), inside the bar's
/// run `[x0, x1]`, and a lap length from the other laps. `o = { x0, x1, lapL, role, from, want, others, free }` →
/// `{ at, stop }` (`stop` = what held it: `zone`, `end` or `lap`; null = it went all the way).
pub fn lap_place(o: &Value) -> Value {
    let f = |k: &str| o.get(k).and_then(Value::as_f64).unwrap_or(f64::NAN);
    let (x0, x1, lap_l, from) = (f("x0"), f("x1"), f("lapL"), f("from"));
    let role = match o.get("role") {
        None | Some(Value::Null) => "all".to_string(),
        Some(Value::String(s)) => s.clone(),
        Some(v) => crate::js::to_js_string(v),
    };
    let others: Vec<f64> =
        o.get("others").and_then(Value::as_array).map(|a| a.iter().map(|v| v.as_f64().unwrap_or(f64::NAN)).collect()).unwrap_or_default();
    let zones: Vec<Value> = o
        .get("free")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter().filter(|z| matches!(z.get("role").and_then(Value::as_str), Some(r) if r == "all" || r == role)).cloned().collect()
        })
        .unwrap_or_default();
    let (lo, hi, step5) = (x0 + lap_l / 2.0, x1 - lap_l / 2.0, 5.0);
    let why = |c: f64| -> Option<&'static str> {
        if c < lo - TOL || c > hi + TOL {
            return Some("end");
        }
        if hit(c, lap_l, &zones).is_some() {
            return Some("zone");
        }
        if others.iter().any(|q| (q - c).abs() < lap_l - TOL) {
            return Some("lap");
        }
        None
    };
    let want_n = match o.get("want") {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(f64::NAN),
        Some(Value::String(s)) => crate::js::str_to_number(s),
        Some(Value::Null) => 0.0,
        Some(Value::Bool(b)) => f64::from(u8::from(*b)),
        _ => f64::NAN,
    };
    let want = round(want_n / step5) * step5;
    if !want.is_finite() {
        return json!({ "at": from, "stop": null });
    }
    let dir = if want >= from { 1.0 } else { -1.0 };
    let (mut at, mut stop): (f64, Option<&str>) = (from, None);
    while (want - at).abs() > 1e-9 {
        let next = if dir > 0.0 { want.min(at + step5) } else { want.max(at - step5) };
        if let Some(w) = why(next) {
            stop = Some(w);
            break;
        }
        at = next;
    }
    json!({ "at": round(at * 10.0) / 10.0, "stop": stop })
}
