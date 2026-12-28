//! rc/barops.js — Flip and Split of a bar or set placed by hand (cc-rc, MW.1656). Neither moves a bar or a lap.
//!
//!   `flip_rec(rec, bar, settings)`     -> Ok(rec): the start and the end change round
//!   `split_rec(rec, bar, k, settings)` -> Ok([a, b]): bars 0 … k-1 and k … n-1 of a set become two sets
//!   `bar_at_place(rec, bar, s)`        -> the number (from 0) of the first bar at or past s mm along the path, -1 when none
//!
//! Records are the JS objects (`serde_json::Value`), as handbars.rs has them.

use super::barlaps::{LapOpts, bar_line, clean_bar_lap, lap_bar};
use super::bars::center_length;
use super::handbars::{Bad, Layout, clean_placed, layout, local_pts};
use super::v3::{V3, add, cross, len, mul, norm, r1, sub};
use crate::js::{atan2, cos, round, sin};
use crate::rebar::Bar;
use serde_json::{Map, Value, json};

fn r6(v: f64) -> f64 {
    round(v * 1e6) / 1e6 + 0.0
}
fn bad(code: &str) -> Bad {
    Bad { code: code.to_string(), vars: json!({}) }
}
fn one(bar: &Bar) -> impl Fn(&str) -> Option<Bar> + '_ {
    move |n: &str| (n == bar.name).then(|| bar.clone())
}
fn spread(a: &Value, b: &Value) -> Map<String, Value> {
    let mut m = a.as_object().cloned().unwrap_or_default();
    for (k, v) in b.as_object().into_iter().flatten() {
        m.insert(k.clone(), v.clone());
    }
    m
}

/// `lapPlaces(rec, bar, settings)`: the lap places of every bar of a record, from each bar's start; None = the record has no laps.
pub fn lap_places(rec: &Value, bar: &Bar, settings: Option<&Value>) -> Option<Vec<Vec<f64>>> {
    let plan = clean_bar_lap(rec.get("lapPlan").unwrap_or(&Value::Null));
    let settings = settings?;
    if plan.mode == "none" {
        return None;
    }
    let l = layout(rec, bar).ok()?;
    let code = settings.get("code").and_then(Value::as_str).unwrap_or("aci");
    let loc = local_pts(rec, bar, code).loc;
    let n = l.frames.len();
    let spacing = if l.info.n > 1 { l.info.min } else { 0.0 };
    Some(
        (0..n)
            .map(|i| {
                let o = LapOpts {
                    settings,
                    index: i,
                    n,
                    spacing,
                    share: None,
                    rec_cover: rec.get("cover").and_then(Value::as_f64),
                    lap_plan: rec.get("lapPlan").unwrap_or(&Value::Null),
                    shape: rec.get("shape").and_then(Value::as_str).unwrap_or(""),
                };
                lap_bar(bar, &loc, &o).laps.iter().map(|l| l.at).collect()
            })
            .collect(),
    )
}
/// `samePlaces(a, b)`
fn same_places(a: &Option<Vec<Vec<f64>>>, b: &[Vec<f64>]) -> bool {
    let Some(a) = a else { return false };
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.len() == y.len() && x.iter().zip(y).all(|(p, q)| (p - q).abs() <= 0.6))
}
/// `keepLaps(rec, bar, want, settings)`: the record with its lap places kept: as planned when that already gives them, else written out
/// bar by bar.
fn keep_laps(rec: Value, bar: &Bar, want: Option<&[Vec<f64>]>, settings: Option<&Value>) -> Value {
    let Some(want) = want else { return rec };
    if same_places(&lap_places(&rec, bar, settings), want) {
        return rec;
    }
    let mut plan = clean_bar_lap(rec.get("lapPlan").unwrap_or(&Value::Null)).to_json();
    let mut bars = Map::new();
    for (i, list) in want.iter().enumerate() {
        bars.insert(i.to_string(), json!(list.iter().map(|v| r1(*v)).collect::<Vec<_>>()));
    }
    let first = bars.get("0").cloned().unwrap_or(json!([]));
    if let Some(p) = plan.as_object_mut() {
        p.insert("mode".into(), json!("at"));
        p.insert("half".into(), json!(false));
        p.remove("odd");
        p.insert("at".into(), first);
        p.insert("bars".into(), Value::Object(bars));
    }
    let mut m = rec.as_object().cloned().unwrap_or_default();
    m.insert("lapPlan".into(), plan);
    Value::Object(m)
}
fn sorted(mut v: Vec<f64>) -> Vec<f64> {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    v
}
/// `flipRec(rec, bar, settings)`.
pub fn flip_rec(rec: &Value, bar: &Bar, settings: Option<&Value>) -> Result<Value, Bad> {
    if rec.get("shape").and_then(Value::as_str) == Some("T") {
        return Err(bad("end-tie"));
    }
    let code = settings.and_then(|s| s.get("code")).and_then(Value::as_str).unwrap_or("aci");
    let before = local_pts(rec, bar, code);
    let l = center_length(&before.loc.base.pts, &before.loc.base.rc);
    let want = lap_places(rec, bar, settings);
    let total = bar_line(&before.loc.core.pts, &before.loc.core.rc, 0.0).total;
    let cranks: Option<Vec<Value>> = rec.get("cranks").and_then(Value::as_array).map(|a| {
        a.iter()
            .map(|c| {
                let mut m = c.as_object().cloned().unwrap_or_default();
                let at = c.get("at").and_then(Value::as_f64).unwrap_or(f64::NAN);
                let ln = c.get("length").and_then(Value::as_f64).unwrap_or(f64::NAN);
                let side = c.get("side").and_then(Value::as_f64).unwrap_or(f64::NAN);
                m.insert("at".into(), json!(r6(l - at - ln)));
                m.insert("side".into(), json!(if side.abs() == 1.0 { -side } else { side }));
                if c.get("lap").is_some_and(|v| crate::js::truthy(Some(v))) {
                    m.insert("lap".into(), if c["lap"] == json!("after") { json!(true) } else { json!("after") });
                }
                Value::Object(m)
            })
            .collect()
    });
    let mut next = rec.as_object().cloned().unwrap_or_default();
    next.insert("flip".into(), json!(!crate::js::truthy(rec.get("flip"))));
    if let Some(c) = &cranks {
        next.insert("cranks".into(), Value::Array(c.clone()));
    }
    let c = clean_placed(&Value::Object(next), &one(bar))?;
    let mut next = spread(rec, &c);
    next.insert("flip".into(), json!(c.get("flip") == Some(&json!(true))));
    let mut next = Value::Object(next);
    if let Some(want) = want {
        let places: Vec<Vec<f64>> = want.iter().map(|list| sorted(list.iter().map(|at| total - at).collect())).collect();
        let plan = clean_bar_lap(rec.get("lapPlan").unwrap_or(&Value::Null));
        let at = sorted(plan.at.iter().map(|v| r1(total - v)).collect());
        let mut pj = plan.to_json();
        if let Some(p) = pj.as_object_mut() {
            p.insert("at".into(), json!(at));
            if let Some(b) = &plan.bars {
                let mut own = Map::new();
                for (i, list) in b {
                    own.insert(i.to_string(), json!(sorted(list.iter().map(|v| r1(total - v)).collect())));
                }
                p.insert("bars".into(), Value::Object(own));
            }
        }
        if let Some(m) = next.as_object_mut() {
            m.insert("lapPlan".into(), pj);
        }
        next = keep_laps(next, bar, Some(&places), settings);
    }
    Ok(next)
}
/// `barAtPlace(rec, bar, s)`.
pub fn bar_at_place(rec: &Value, bar: &Bar, s: f64) -> i64 {
    match layout(rec, bar) {
        Ok(l) => l.frames.iter().position(|f| f.at >= s - 1e-6).map_or(-1, |i| i as i64),
        Err(_) => -1,
    }
}
fn same_place(frames: &[super::handbars::FrameAt], l: &Result<Layout, Bad>) -> bool {
    match l {
        Ok(l) => {
            l.frames.len() == frames.len()
                && l.frames.iter().zip(frames).all(|(f, g)| len(sub(f.o, g.o)) <= 0.5 && len(sub(f.x, g.x)) <= 2e-3)
        }
        Err(_) => false,
    }
}
fn p3(v: &Value) -> V3 {
    let g = |i: usize| v.get(i).and_then(Value::as_f64).unwrap_or(f64::NAN);
    [g(0), g(1), g(2)]
}
/// One half of a split set: the stretch of the path from a to b holding the bars from … to − 1.
fn half(rec: &Value, bar: &Bar, l: &Layout, from: usize, to: usize, a: f64, b: f64) -> Value {
    let set = rec.get("set").unwrap_or(&Value::Null);
    let path: Vec<V3> = set.get("path").and_then(Value::as_array).into_iter().flatten().map(p3).collect();
    let side = set.get("side").and_then(Value::as_f64).unwrap_or(f64::NAN);
    let rule = set.get("rule").cloned().unwrap_or(Value::Null);
    let mut cum = vec![0.0];
    for i in 1..path.len() {
        cum.push(cum[i - 1] + len(sub(path[i], path[i - 1])));
    }
    let at = |s: f64| -> V3 {
        let mut i = 0;
        while i + 2 < path.len() && s > cum[i + 1] + 1e-9 {
            i += 1;
        }
        add(path[i], mul(norm(sub(path[i + 1], path[i])), s - cum[i]))
    };
    // the path's points are kept to 0.001 mm (as the record keeps them), so the offsets are worked from the rounded ones
    let mut pts: Vec<V3> = vec![at(a)];
    pts.extend(path.iter().enumerate().filter(|(i, _)| cum[*i] > a + 0.6 && cum[*i] < b - 0.6).map(|(_, p)| *p));
    pts.push(at(b));
    let pts: Vec<V3> = pts.into_iter().map(|q| q.map(|v| round(v * 1000.0) / 1000.0 + 0.0)).collect();
    let frames = &l.frames[from..to];
    let (first, last) = (&frames[0], &frames[frames.len() - 1]);
    // the frame's x on the new path's first leg, so that with the set's side it gives the bars the same turn
    let lead = first.corner.then(|| norm(sub(pts[1], pts[0])));
    let turn_back = || -> V3 {
        let Some(lead) = lead else { return first.x };
        let k = cross(first.z, lead);
        let s = len(k);
        if s < 1e-9 {
            return first.x;
        }
        let u = mul(k, 1.0 / s);
        let th = atan2(s, first.z[0] * lead[0] + first.z[1] * lead[1] + first.z[2] * lead[2]);
        let c = cos(th);
        let d = u[0] * first.x[0] + u[1] * first.x[1] + u[2] * first.x[2];
        add(add(mul(first.x, c), mul(cross(u, first.x), sin(th))), mul(u, d * (1.0 - c)))
    };
    let x = mul(turn_back(), side);
    let dir = norm(sub(pts[1], pts[0]));
    let y = norm(cross(dir, x));
    let frame = json!({ "o": first.o, "x": x, "y": y });
    let stations: Vec<f64> = frames.iter().map(|f| r6(crate::js::max(0.0, f.at - a))).collect();
    let total = pts.iter().skip(1).enumerate().fold(0.0, |t, (i, q)| t + len(sub(*q, pts[i])));
    let span = last.at - first.at;
    let start_off = crate::js::max(0.0, crate::js::min(r6(stations[0]), total - span - 1e-6));
    let end_off = crate::js::max(0.0, total - start_off - span - 1e-7);
    let mut tries: Vec<Value> = Vec::new();
    if rule.get("kind").and_then(Value::as_str) != Some("at") {
        let mut r = rule.clone();
        if r.get("n").is_some()
            && let Some(m) = r.as_object_mut()
        {
            m.insert("n".into(), json!(frames.len()));
        }
        tries.push(r);
    }
    tries.push(json!({ "kind": "fixed", "n": frames.len() }));
    let with = |set: Value| -> Value {
        let mut m = rec.as_object().cloned().unwrap_or_default();
        m.insert("frame".into(), frame.clone());
        m.insert("set".into(), set);
        Value::Object(m)
    };
    for r in tries {
        let set = json!({ "path": pts, "rule": r, "startOff": start_off, "endOff": end_off, "side": side });
        let cand = with(set);
        if same_place(frames, &layout(&cand, bar)) {
            return cand;
        }
    }
    with(json!({ "path": pts, "rule": { "kind": "at", "stations": stations }, "startOff": start_off, "endOff": end_off, "side": side }))
}
/// `splitRec(rec, bar, k, settings)`: a set's bars 0 … k-1 and k … n-1 become two sets. `k` is as the JS caller gives it (an integer).
pub fn split_rec(rec: &Value, bar: &Bar, k: f64, settings: Option<&Value>) -> Result<[Value; 2], Bad> {
    if !rec.get("set").is_some_and(|s| crate::js::truthy(Some(s))) {
        return Err(bad("split-single"));
    }
    let l = layout(rec, bar)?;
    let n = l.frames.len();
    if !(k.is_finite() && k.fract() == 0.0) || k < 1.0 || k >= n as f64 {
        return Err(Bad { code: "split-at".into(), vars: json!({ "n": n }) });
    }
    let k = k as usize;
    let cut = (l.frames[k - 1].at + l.frames[k].at) / 2.0;
    let want = lap_places(rec, bar, settings);
    let plan = clean_bar_lap(rec.get("lapPlan").unwrap_or(&Value::Null));
    // what a set works out from all its bars is fixed for the halves, so no lap length changes
    let mut keep: Option<Value> = None;
    if let (Some(_), Some(s)) = (&want, settings) {
        let code = s.get("code").and_then(Value::as_str).unwrap_or("aci");
        let loc = local_pts(rec, bar, code).loc;
        let o = LapOpts {
            settings: s,
            index: 0,
            n,
            spacing: if l.info.n > 1 { l.info.min } else { 0.0 },
            share: None,
            rec_cover: rec.get("cover").and_then(Value::as_f64),
            lap_plan: rec.get("lapPlan").unwrap_or(&Value::Null),
            shape: rec.get("shape").and_then(Value::as_str).unwrap_or(""),
        };
        let r = lap_bar(bar, &loc, &o);
        let mut kj = plan.to_json();
        if let Some(m) = kj.as_object_mut() {
            if plan.half {
                m.insert("share".into(), json!(r.share));
            }
            if let Some(c) = r.inputs.clear {
                m.insert("clear".into(), json!(c));
            }
        }
        keep = Some(kj);
    }
    let mut out: Vec<Value> = Vec::new();
    for (from, to, a, b) in [(0, k, 0.0, cut), (k, n, cut, l.info.path)] {
        let mut next = half(rec, bar, &l, from, to, a, b);
        if let Some(m) = next.as_object_mut() {
            m.remove("id");
        }
        if let (Some(keep), Some(want)) = (&keep, &want) {
            let mut own = Map::new();
            if let Some(bars) = keep.get("bars").and_then(Value::as_object) {
                for (i, v) in bars {
                    let j = i.parse::<f64>().unwrap_or(f64::NAN) - from as f64;
                    if j >= 0.0 && j < (to - from) as f64 {
                        own.insert(crate::js::num_to_string(j), v.clone());
                    }
                }
            }
            let odd = plan.half && (from + usize::from(plan.odd)) % 2 == 1;
            let mut kp = keep.clone();
            if let Some(m) = kp.as_object_mut() {
                m.insert("odd".into(), json!(odd));
                m.insert("bars".into(), Value::Object(own));
            }
            if let Some(m) = next.as_object_mut() {
                m.insert("lapPlan".into(), kp);
            }
            next = keep_laps(next, bar, Some(&want[from..to]), settings);
        }
        out.push(next);
    }
    for r in &out {
        clean_placed(r, &one(bar))?;
    }
    let b = out.pop().unwrap_or(Value::Null);
    let a = out.pop().unwrap_or(Value::Null);
    Ok([a, b])
}
