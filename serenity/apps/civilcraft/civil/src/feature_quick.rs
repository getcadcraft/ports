//! feature-quick.js (0.17, s-3311): two time savers for grading — [`outside_boundary`] (the outline round the outside of the picked
//! elements) and [`quick_template`] (a feature template along a source whose outermost top point is controlled by each control
//! element over that element's own extent). The project is the [`QuickEnv`]: its state, `refPoints(id)` (the 3D points of a feature
//! line, alignment, offset alignment or curve return) and `featureTemplateRig(ft)`; the Rust project has neither `refPoints` nor
//! the 0.17 rig, so the host supplies them.

use crate::js::JsHypot;
use crate::corridor_parts::section_hit;
use crate::feature_templates_17::Rig;
use crate::feature_templates_17::{MAX_RANGES, clean_feature_template_17};
use crate::geo::P3;
use crate::intersection_corridor::{Found, outer_loop};
use crate::js::{self, max, min};
use crate::tin::point_in_poly;
use serde_json::{Map, Value, json};

/// What the two functions need from the project.
pub trait QuickEnv {
    /// `p.state`.
    fn state(&self) -> &Value;
    /// `p.refPoints(id)`: the element as a 3D polyline (empty = gone, or it has no elevations).
    fn ref_points(&self, id: &str) -> Vec<P3>;
    /// `p.featureTemplateRig(ft)`.
    fn feature_template_rig(&mut self, ft: &Value) -> Rig;
}

fn metric(p: &dyn QuickEnv) -> bool {
    p.state().get("units") == Some(&json!("m"))
}

/// `elementName(p, id)`: the name of a feature line, offset alignment, curve return or alignment (`?` when it has none).
pub fn element_name(p: &dyn QuickEnv, id: &str) -> String {
    let s = p.state();
    for k in ["features", "offsetAlignments", "curveReturns", "alignments"] {
        if let Some(x) = js::arr(s.get(k)).iter().find(|x| x.get("id").and_then(Value::as_str) == Some(id)) {
            let n = js::string_or_empty(x.get("name"));
            return if n.is_empty() { "?".to_string() } else { n };
        }
    }
    "?".to_string()
}
/// `elementPoints(p, id)`.
pub fn element_points(p: &dyn QuickEnv, id: &str) -> Vec<P3> {
    p.ref_points(id)
}

/// `distToLoop(q, loop)`: the distance from a point to the outline.
pub fn dist_to_loop(q: (f64, f64), lp: &[P3]) -> f64 {
    let mut best = f64::INFINITY;
    for i in 0..lp.len() {
        let (a, b) = (lp[i], lp[(i + 1) % lp.len()]);
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let den = dx * dx + dy * dy;
        let u = max(0.0, min(1.0, ((q.0 - a.x) * dx + (q.1 - a.y) * dy) / if den == 0.0 || den.is_nan() { 1.0 } else { den }));
        best = min(best, (q.0 - a.x - dx * u).hypot2(q.1 - a.y - dy * u));
    }
    best
}
fn area(r: &[P3]) -> f64 {
    let mut s = 0.0;
    for (i, a) in r.iter().enumerate() {
        let b = r[(i + 1) % r.len()];
        s += (a.x - r[0].x) * (b.y - r[0].y) - (b.x - r[0].x) * (a.y - r[0].y);
    }
    s.abs() / 2.0
}
/// `outsideShare(pts, loop, tol)`: the share of a line's length that lies outside the outline.
pub fn outside_share(pts: &[P3], lp: &[P3], tol: f64) -> f64 {
    let (mut all, mut outer) = (0.0, 0.0);
    for i in 1..pts.len() {
        let (a, b) = (pts[i - 1], pts[i]);
        let len = (b.x - a.x).hypot2(b.y - a.y);
        let n = max(1.0, min(200.0, (len / (tol * 20.0)).ceil()));
        let nn = n as usize;
        for k in 0..nn {
            let q = (a.x + ((b.x - a.x) * (k as f64 + 0.5)) / n, a.y + ((b.y - a.y) * (k as f64 + 0.5)) / n);
            all += len / n;
            if !point_in_poly(q.0, q.1, lp) && dist_to_loop(q, lp) > tol {
                outer += len / n;
            }
        }
    }
    if all != 0.0 && !all.is_nan() { outer / all } else { 0.0 }
}
/// `pairs(loose, most)`: the nearest pairs of loose ends — where an outline is open.
pub fn pairs(loose: &[(f64, f64)], most: usize) -> Vec<Value> {
    let l: Vec<(f64, f64)> = loose.iter().take(400).copied().collect();
    let mut all: Vec<(f64, usize, usize)> = Vec::new();
    for i in 0..l.len() {
        for j in i + 1..l.len() {
            all.push(((l[i].0 - l[j].0).hypot2(l[i].1 - l[j].1), i, j));
        }
    }
    js::sort_by(&mut all, |a, b| a.0 - b.0);
    let mut used: Vec<usize> = Vec::new();
    let mut out: Vec<Value> = Vec::new();
    for (d, i, j) in all {
        if used.contains(&i) || used.contains(&j) || out.len() >= most {
            continue;
        }
        used.push(i);
        used.push(j);
        out.push(json!({ "d": d, "x": (l[i].0 + l[j].0) / 2.0, "y": (l[i].1 + l[j].1) / 2.0 }));
    }
    out
}

/// `outsideBoundary(p, ids)` → `{status, loop, names, gaps, sticking, out, loose}`: the outline round the outside of the picked
/// elements. `ok` = closed from the lines as they are; `gaps` = closed only by joining small gaps (up to 3 ft / 1 m); `open` = no
/// closed outline (`loose` says where, `out` which elements are left outside).
pub fn outside_boundary(p: &dyn QuickEnv, ids: &[String]) -> Value {
    let mut lines: Vec<Vec<P3>> = Vec::new();
    let mut names: Vec<String> = Vec::new();
    for id in ids {
        let pts = element_points(p, id);
        if pts.len() < 2 {
            continue;
        }
        lines.push(pts);
        names.push(element_name(p, id));
    }
    let mut out = json!({ "status": "open", "loop": null, "names": names, "gaps": [], "sticking": [], "out": [], "loose": [] });
    if lines.is_empty() {
        return out;
    }
    let m = metric(p);
    let (tol, join) = (if m { 0.015 } else { 0.05 }, if m { 1.0 } else { 3.0 });
    let (mut plain, mut joined) = (Found::default(), Found::default());
    let exact = outer_loop(&lines, 0.005, 0.0, Some(&mut plain));
    let near = outer_loop(&lines, 0.005, join, Some(&mut joined));
    let by_join = near.as_ref().is_some_and(|n| !joined.gaps.is_empty() && exact.as_ref().is_none_or(|e| area(n) > area(e) * 1.001));
    let lp = if by_join { near } else { exact };
    out["loose"] = Value::Array(pairs(&plain.loose, 5));
    let Some(lp) = lp else { return out };
    let (mut outside, mut sticking): (Vec<String>, Vec<String>) = (Vec::new(), Vec::new());
    for (i, l) in lines.iter().enumerate() {
        let share = outside_share(l, &lp, if by_join { join } else { tol });
        if share > 0.5 {
            outside.push(names[i].clone());
        } else if share > 0.001 {
            sticking.push(names[i].clone());
        }
    }
    out["sticking"] = json!(sticking);
    out["out"] = json!(outside);
    if !out["out"].as_array().is_some_and(Vec::is_empty) {
        return out;
    }
    out["loop"] = json!(lp.iter().map(|q| json!({ "x": q.x, "y": q.y, "z": q.z })).collect::<Vec<_>>());
    out["status"] = json!(if by_join { "gaps" } else { "ok" });
    if by_join {
        out["gaps"] = json!(joined.gaps.iter().map(|q| json!({ "x": q.0, "y": q.1, "d": q.2 })).collect::<Vec<_>>());
    }
    out
}

/// `outermostTop(tpl)`: the point of a template a point control can place at its outer edge — the last top point that is not a tie
/// to the ground — as its code, or `None`.
pub fn outermost_top(tpl: Option<&Value>) -> Option<Value> {
    let top: Vec<&Value> = js::arr(tpl.and_then(|t| t.get("points")))
        .iter()
        .filter(|q| js::truthy(q.get("top")) && matches!(q.get("kind").and_then(Value::as_str), Some("slope" | "delta" | "vertical")))
        .collect();
    let c = top.last()?.get("code")?;
    js::truthy(Some(c)).then(|| c.clone())
}

struct Ctl {
    id: String,
    pts: Vec<Value>,
    name: String,
    side: Option<&'static str>,
}

/// `quickTemplate(p, sourceId, controlIds, tplId)` → `{ft, ranges, noHit}` | `{problem, names?}`: a feature template along the source,
/// its outermost top point controlled by each control element over that element's own extent (where the section, square to the
/// source, reaches it). Where two elements on one side overlap, the nearer one governs.
pub fn quick_template(p: &mut dyn QuickEnv, source_id: &str, control_ids: &[String], tpl_id: &str) -> Value {
    let tpl = js::arr(p.state().get("templates")).iter().find(|x| x.get("id").and_then(Value::as_str) == Some(tpl_id)).cloned();
    let Some(tpl) = tpl.filter(|t| matches!(t.get("kind").and_then(Value::as_str), Some("pavement" | "site"))) else {
        return json!({ "problem": "tpl" });
    };
    let Some(code) = outermost_top(Some(&tpl)) else { return json!({ "problem": "tpl" }) };
    let Some(probe) = clean_feature_template_17(
        Some(&json!({ "id": "ft999999999", "name": "probe", "line": source_id, "tpl": tpl_id, "side": "both" })),
        false,
    ) else {
        return json!({ "problem": "source" });
    };
    let rig = p.feature_template_rig(&probe);
    if !rig.ok {
        return json!({ "problem": "rig", "names": rig.problems });
    }
    let Some(al) = rig.al.clone() else { return json!({ "problem": "rig", "names": rig.problems }) };
    let m = metric(p);
    let far = if m { 150.0 } else { 500.0 };
    let mut ctl: Vec<Ctl> = Vec::new();
    for id in control_ids.iter().filter(|id| id.as_str() != source_id) {
        let pts: Vec<Value> = element_points(p, id).iter().map(|q| json!({ "x": q.x, "y": q.y, "z": q.z })).collect();
        ctl.push(Ctl { id: id.clone(), pts, name: element_name(p, id), side: None });
    }
    if ctl.is_empty() || ctl.iter().any(|c| c.pts.len() < 2) {
        return json!({ "problem": "control", "names": ctl.iter().filter(|c| c.pts.len() < 2).map(|c| c.name.clone()).collect::<Vec<_>>() });
    }
    let len = al.end - al.start;
    let n = max(1.0, min(4000.0, (len / if m { 0.15 } else { 0.5 }).ceil()));
    let nn = n as usize;
    let hit = |c: &Ctl, side: &str, s: f64| -> Option<f64> {
        let q = al.point_at(s)?;
        let sx = if side == "L" { -1.0 } else { 1.0 };
        let (t, _) = section_hit(q.x, q.y, q.dir.sin() * sx, -q.dir.cos() * sx, &c.pts)?;
        (t <= far).then_some(t)
    };
    let stations: Vec<f64> = (0..=nn).map(|i| al.start + (len * i as f64) / n).collect();
    for c in &mut ctl {
        let cov = |side: &str| stations.iter().filter(|s| hit(c, side, **s).is_some()).count();
        let (l, r) = (cov("L"), cov("R"));
        c.side = if l == 0 && r == 0 {
            None
        } else if l >= r {
            Some("L")
        } else {
            Some("R")
        };
    }
    let no_hit: Vec<String> = ctl.iter().filter(|c| c.side.is_none()).map(|c| c.name.clone()).collect();
    if no_hit.len() == ctl.len() {
        return json!({ "problem": "nohit", "names": no_hit });
    }
    let mut ranges: Vec<Map<String, Value>> = Vec::new();
    let min_len = if m { 0.15 } else { 0.5 };
    for side in ["L", "R"] {
        let group: Vec<&Ctl> = ctl.iter().filter(|c| c.side == Some(side)).collect();
        if group.is_empty() {
            continue;
        }
        let owner = |s: f64| -> Option<usize> {
            let (mut best, mut d) = (None, f64::INFINITY);
            for (k, c) in group.iter().enumerate() {
                if let Some(t) = hit(c, side, s) {
                    if t < d - 1e-9 {
                        d = t;
                        best = Some(k);
                    }
                }
            }
            best
        };
        let edge = |a: f64, b: f64, who: usize| -> f64 {
            let (mut lo, mut hi) = (a, b);
            for _ in 0..44 {
                let mid = (lo + hi) / 2.0;
                if owner(mid) == Some(who) {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            lo
        };
        let (mut cur, mut from, mut prev): (Option<usize>, f64, f64) = (None, 0.0, stations[0]);
        let mut close = |cur: Option<usize>, from: f64, to: f64, ranges: &mut Vec<Map<String, Value>>| {
            if let Some(k) = cur {
                if to - from > min_len {
                    let mut r = Map::new();
                    r.insert("code".into(), code.clone());
                    r.insert("from".into(), json!(from));
                    r.insert("to".into(), json!(to));
                    r.insert("src".into(), json!(group[k].id));
                    r.insert("z".into(), json!(true));
                    r.insert("side".into(), json!(side));
                    ranges.push(r);
                }
            }
        };
        for &s in &stations {
            let o = owner(s);
            if o != cur {
                if let Some(c) = cur {
                    let to = edge(prev, s, c);
                    close(cur, from, to, &mut ranges);
                }
                if let Some(ow) = o {
                    from = if prev == s { s } else { edge(s, prev, ow) };
                }
                cur = o;
            }
            prev = s;
        }
        if cur.is_some() {
            close(cur, from, stations[stations.len() - 1], &mut ranges);
        }
    }
    if ranges.is_empty() {
        return json!({ "problem": "nohit", "names": ctl.iter().map(|c| c.name.clone()).collect::<Vec<_>>() });
    }
    // a construction line's heights are only where it was drawn: the point follows it in plan and keeps the template's own slope
    for r in &mut ranges {
        let src = r.get("src").and_then(Value::as_str).unwrap_or("").to_string();
        if js::arr(p.state().get("features"))
            .iter()
            .find(|x| x.get("id").and_then(Value::as_str) == Some(src.as_str()))
            .is_some_and(|f| f.get("construction") == Some(&json!(true)))
        {
            r.remove("z");
        }
    }
    let mut sides: Vec<&str> = Vec::new();
    for r in &ranges {
        let s = if r.get("side") == Some(&json!("L")) { "L" } else { "R" };
        if !sides.contains(&s) {
            sides.push(s);
        }
    }
    js::sort_by(&mut ranges, |a, b| a["from"].as_f64().unwrap_or(f64::NAN) - b["from"].as_f64().unwrap_or(f64::NAN));
    let lo = ranges.iter().fold(f64::INFINITY, |a, r| min(a, r["from"].as_f64().unwrap_or(f64::NAN)));
    let hi = ranges.iter().fold(f64::NEG_INFINITY, |a, r| max(a, r["to"].as_f64().unwrap_or(f64::NAN)));
    let ctl_in: Vec<Value> = ranges
        .iter()
        .take(MAX_RANGES)
        .map(|r| {
            let mut q = r.clone();
            q.remove("side");
            Value::Object(q)
        })
        .collect();
    let side = if sides.len() == 2 { "both" } else { sides[0] };
    let ft = clean_feature_template_17(
        Some(
            &json!({ "id": "ft1", "name": "probe", "line": source_id, "tpl": tpl_id, "side": side, "on": true, "noEnd": true, "from": lo, "to": hi, "ctl": ctl_in }),
        ),
        false,
    );
    let Some(mut ft) = ft else { return json!({ "problem": "source" }) };
    if let Some(o) = ft.as_object_mut() {
        o.remove("id");
    }
    json!({ "ranges": ft.get("ctl").cloned().unwrap_or(Value::Null), "ft": ft, "noHit": no_hit })
}

/// A project as the [`QuickEnv`] of [`outside_boundary`] and [`quick_template`]: `refPoints` and `featureTemplateRig` are the project's
/// own (a line reference is built with the project's memo, so the project sits behind a `RefCell`). `state` is the state as it was
/// when the environment was made.
pub struct ProjectEnv<'a> {
    state: Value,
    project: std::cell::RefCell<&'a mut crate::project::Project>,
}
impl<'a> ProjectEnv<'a> {
    pub fn new(project: &'a mut crate::project::Project) -> ProjectEnv<'a> {
        ProjectEnv { state: project.state.clone(), project: std::cell::RefCell::new(project) }
    }
}
impl QuickEnv for ProjectEnv<'_> {
    fn state(&self) -> &Value {
        &self.state
    }
    fn ref_points(&self, id: &str) -> Vec<P3> {
        self.project.try_borrow_mut().map(|mut p| p.ref_points(id)).unwrap_or_default()
    }
    fn feature_template_rig(&mut self, ft: &Value) -> Rig {
        match self.project.try_borrow_mut() {
            Ok(mut p) => p.feature_template_rig(ft),
            Err(_) => Rig { ok: false, problems: Vec::new(), al: None, prof: None, asm: None, length: 0.0, line: Value::Null },
        }
    }
}
