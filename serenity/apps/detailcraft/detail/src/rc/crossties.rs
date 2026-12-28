//! rc/crossties.js — cross-ties of a rectangular concrete column (RC.3): which middle bars get one, the bars, and the check. No DOM, mm.
//!
//!   `clean_cross_ties(x, nw, nd)`   -> auto | hand { w, d } | None (none)   untrusted input
//!   `cross_ties_needed(n, s, db, code)`   -> the middle bars of a face of n bars, s between centres, that the code has held
//!   `place_cross_ties(...)`   -> { w, d, sw, sd }   adds the bars (role 'xtie', shape CT) to the collector
//!   `cross_tie_checks(...)`   -> the 'crossties' check (ACI 318-19 25.7.2.3, EN 1992-1-1 9.5.3 (6))
//!
//! w, d = middle bars of the width faces and of the depth faces that get a cross-tie (1 = next to the corner at the start of the face).
//! A cross-tie at a bar of a width face crosses the depth to the same bar of the other face, one of a depth face crosses the width.

use super::anchorage::{ACI, EC2};
use super::bars::{cross_tie, hook_tail};
use crate::js::{round, to_number};
use crate::rebar::Bar;
use serde_json::{Value, json};

type V3 = [f64; 3];

/// The cross-ties of a column: every middle bar the code holds, or the ones typed.
#[derive(Clone, Debug, PartialEq)]
pub enum CrossTies {
    Auto,
    Hand { w: Vec<usize>, d: Vec<usize> },
}
/// `cleanCrossTies(x, long)`; `nw`, `nd` = the bars on the width and depth faces.
pub fn clean_cross_ties(x: &Value, nw: f64, nd: f64) -> Option<CrossTies> {
    match x.get("mode").and_then(Value::as_str) {
        Some("auto") => return Some(CrossTies::Auto),
        Some("hand") => {}
        _ => return None,
    }
    let middle = |list: Option<&Value>, n: f64| -> Vec<usize> {
        let mut v: Vec<usize> = list
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .take(40)
            .map(to_number)
            .filter(|i| i.fract() == 0.0 && *i >= 1.0 && *i <= n - 2.0)
            .map(|i| i as usize)
            .collect();
        v.sort_unstable();
        v.dedup();
        v
    };
    Some(CrossTies::Hand { w: middle(x.get("w"), nw), d: middle(x.get("d"), nd) })
}

/// The fewest middle bars of a face of n bars to hold, evenly, so that no two held bars (the corners count) are more than `gap` bars
/// apart.
fn every_nth(n: f64, gap: f64) -> Vec<usize> {
    let m = ((n - 1.0) / gap - 1e-9).ceil();
    let count = crate::js::max(0.0, m - 1.0);
    if !count.is_finite() {
        return vec![];
    }
    (0..count as usize).map(|j| round((j as f64 + 1.0) * (n - 1.0) / m) as usize).collect()
}
/// `crossTiesNeeded(n, s, db, code)`: ACI 318-19 25.7.2.3: every corner and alternate bar held, and no bar farther than 150 mm clear
/// from a held one (past that, all of them). EN 1992-1-1 9.5.3 (6): no bar farther than 150 mm from a held bar, taken between centres
/// (the stricter reading).
pub fn cross_ties_needed(n: f64, s: f64, db: f64, code: &str) -> Vec<usize> {
    if code != "ec2" {
        return every_nth(n, if s - db > 150.0 + 1e-6 { 1.0 } else { 2.0 });
    }
    let k = (150.0 / s + 1e-9).floor();
    every_nth(n, if k < 1.0 { 1.0 } else { 2.0 * k + 1.0 })
}

/// What `placeCrossTies` is given: the column's size and cover, its ties and long bars, and the frame.
pub struct Place<'a> {
    pub tie_bar_name: &'a str,
    pub cover: f64,
    /// the column's width and depth
    pub w: f64,
    pub d: f64,
    pub nw: f64,
    pub nd: f64,
    pub cross_ties: Option<&'a CrossTies>,
    pub tb: &'a Bar,
    pub lb: &'a Bar,
    pub code: &'a str,
    /// the long bars' outermost centres
    pub xm: f64,
    pub ym: f64,
    /// the tie heights
    pub levels: &'a [f64],
    /// the tie bend radius
    pub rc: f64,
}
/// What `placeCrossTies` answers.
#[derive(Clone, Debug, PartialEq)]
pub struct Placed {
    pub w: Vec<usize>,
    pub d: Vec<usize>,
    pub sw: f64,
    pub sd: f64,
}
/// `placeCrossTies(C, el, o)`: `p(x, y, z)` = a point in the column's frame; `add(role, bar, shape, pts, rc)` = the collector.
pub fn place_cross_ties(add: &mut dyn FnMut(&str, &str, &str, Vec<V3>, f64), p: &dyn Fn(f64, f64, f64) -> V3, o: &Place) -> Placed {
    let (xm, ym) = (o.xm, o.ym);
    let sw = 2.0 * xm / (o.nw - 1.0);
    let sd = 2.0 * ym / (o.nd - 1.0);
    let (w, d) = match o.cross_ties {
        Some(CrossTies::Auto) => (cross_ties_needed(o.nw, sw, o.lb.db, o.code), cross_ties_needed(o.nd, sd, o.lb.db, o.code)),
        Some(CrossTies::Hand { w, d }) => (w.clone(), d.clone()),
        None => (vec![], vec![]),
    };
    let t135 = hook_tail(o.tb, 135.0, o.code, "tie").value;
    let t90 = hook_tail(o.tb, 90.0, o.code, "tie").value;
    let beside = (o.lb.db + o.tb.db) / 2.0;
    // one bar: its plane's u runs along the leg, v from the leg toward the bar it holds and past it
    let mut one = |plane: &dyn Fn(f64, f64) -> V3, size: f64, end: f64| {
        let pts = cross_tie(plane, -beside, size / 2.0 - o.cover - o.tb.db / 2.0, end, t135, t90, o.rc);
        add("xtie", o.tie_bar_name, "CT", pts, o.rc);
    };
    for (level, z) in o.levels.iter().enumerate() {
        // on the tie of its level (the two directions on one another), the 90 degree hook alternating end for end
        let end = if level % 2 == 1 { -1.0 } else { 1.0 };
        for i in &w {
            one(&|u, v| p(-xm + *i as f64 * sw + v, u, z + o.tb.db), o.d, end);
        }
        for i in &d {
            one(&|u, v| p(u, -ym + *i as f64 * sd + v, z + 2.0 * o.tb.db), o.w, end);
        }
    }
    Placed { w, d, sw, sd }
}

/// `faceUnheld(n, held, s, db, aci)`: what a face's held bars leave wrong: None, or `Some(found)` = the distance from a bar that needs
/// a cross-tie to the held bar (`Some(None)` when, under ACI, two bars side by side are held by nothing). held = the middle bars with
/// a cross-tie.
fn face_unheld(n: f64, held: &[usize], s: f64, db: f64, aci: bool) -> Option<Option<f64>> {
    let mut at: Vec<f64> = vec![0.0];
    at.extend(held.iter().map(|h| *h as f64));
    at.push(n - 1.0);
    let mut worst: Option<f64> = None;
    for i in 1..at.len() {
        let gap = at[i] - at[i - 1];
        if gap < 2.0 {
            continue;
        }
        if aci && gap > 2.0 {
            return Some(None);
        }
        let far = if aci { s - db } else { (gap / 2.0).floor() * s };
        if far > 150.0 + 1e-6 && worst.is_none_or(|w| far > w) {
            worst = Some(far);
        }
    }
    worst.map(Some)
}
/// `crossTieChecks(el, X, db, aci)`: the perimeter tie holds the corner bars; a middle bar is held by a cross-tie or near enough to a
/// held one. X = placeCrossTies' answer, db = the long bar's diameter. A column that needs none and has none gets no line.
pub fn cross_tie_checks(nw: f64, nd: f64, x: &Placed, db: f64, aci: bool) -> Vec<Value> {
    let wrong: Vec<Option<f64>> =
        [face_unheld(nw, &x.w, x.sw, db, aci), face_unheld(nd, &x.d, x.sd, db, aci)].into_iter().flatten().collect();
    let line = |code: &str, status: &str, found: Option<Value>| {
        let mut v = json!({ "id": "crossties", "clause": if aci { format!("{ACI} 25.7.2.3") } else { format!("{EC2} 9.5.3 (6)") },
            "severity": "warning", "req": { "op": "<=", "value": 150, "unit": "mm" }, "vars": {}, "code": code, "status": status });
        if let Some(f) = found {
            v["found"] = f;
        }
        v
    };
    if wrong.is_empty() {
        return if !x.w.is_empty() || !x.d.is_empty() { vec![line("crossties-ok", "ok", None)] } else { vec![] };
    }
    let alt = wrong.iter().any(Option::is_none);
    let found =
        if alt { Value::Null } else { json!(round(wrong.iter().flatten().fold(f64::NEG_INFINITY, |a, b| a.max(*b)) * 10.0) / 10.0) };
    let code = if alt {
        "crossties-alt"
    } else if aci {
        "crossties"
    } else {
        "crossties-held"
    };
    vec![line(code, "fail", Some(json!({ "value": found, "unit": "mm" })))]
}
