//! stair-plan-graphics.js (MW.81) — how a stair is drawn in one plan view: the view's stair settings (clean, compare),
//! the detail a view draws by its scale, and the plan graphics of a stair layout (footprint, treads, break line,
//! nosings, stringers, railing, tread numbers, the "UP" word). No DOM (the JavaScript 0.17.0
//! `app/stair-plan-graphics.js`).

#![allow(clippy::arithmetic_side_effects, clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::indexing_slicing)]

use serde_json::{Map, Value as J};

use crate::js::{self, num_str};
use crate::jsv::{get, is_obj, jarr_f, jnum, jobj, jstr, num, sval, truthy};

pub const STAIR_DETAILS: [&str; 4] = ["outline", "simple", "full", "scale"];
pub const STAIR_NUMBERS: [&str; 4] = ["none", "all", "fifth", "ends"];
pub const STAIR_SCALE_SIMPLE: f64 = 75.0;
pub const STAIR_SCALE_OUTLINE: f64 = 200.0;
pub const STAIR_SCALE_DRAWING: f64 = 50.0;
/// `STAIR_SETTINGS`: the start value of a view's `stairs`.
pub fn stair_settings() -> J {
    jobj(vec![
        ("detail", jstr("scale")),
        ("text", J::Bool(false)),
        ("numbers", jstr("none")),
        ("breakLine", J::Bool(true)),
        ("above", J::Bool(true)),
    ])
}

/// `cleanStairSettings(s)`: any record → a full, valid one.
pub fn clean_stair_settings(s: Option<&J>) -> J {
    let o = s.filter(|x| is_obj(Some(x)));
    let g = |k: &str| o.and_then(|x| get(x, k));
    let detail = match g("detail") {
        Some(J::String(d)) if STAIR_DETAILS.contains(&d.as_str()) => d.clone(),
        _ => "scale".to_string(),
    };
    let numbers = match g("numbers") {
        Some(J::String(d)) if STAIR_NUMBERS.contains(&d.as_str()) => d.clone(),
        _ => "none".to_string(),
    };
    jobj(vec![
        ("detail", jstr(&detail)),
        ("text", J::Bool(g("text") == Some(&J::Bool(true)))),
        ("numbers", jstr(&numbers)),
        ("breakLine", J::Bool(g("breakLine") != Some(&J::Bool(false)))),
        ("above", J::Bool(g("above") != Some(&J::Bool(false)))),
    ])
}
/// `sameStairSettings(a, b)`.
pub fn same_stair_settings(a: Option<&J>, b: Option<&J>) -> bool {
    clean_stair_settings(a) == clean_stair_settings(b)
}
/// `stairDetailFor(view)`: 'outline' | 'simple' | 'full' | 'scale-now' for a view's settings and print scale.
pub fn stair_detail_for(view: Option<&J>) -> String {
    let st = clean_stair_settings(view.and_then(|v| get(v, "stairs")));
    let d = sval(get(&st, "detail"));
    if d != "scale" {
        return d;
    }
    let sc = num(view.and_then(|v| get(v, "scale")));
    let ratio = if sc > 0.0 { sc } else { STAIR_SCALE_DRAWING };
    if ratio >= STAIR_SCALE_OUTLINE {
        return "outline".into();
    }
    if ratio >= STAIR_SCALE_SIMPLE {
        return "simple".into();
    }
    if sc > 0.0 { "full".into() } else { "scale-now".into() }
}

const EPS: f64 = 1e-6;
const NOSING: f64 = 25.0;
const STRINGER: f64 = 50.0;
const ARROW: f64 = 250.0;
type P2 = [f64; 2];

fn pt(v: &J) -> P2 {
    match v {
        J::Array(a) => [num(a.first()), num(a.get(1))],
        _ => [f64::NAN; 2],
    }
}
fn poly(v: Option<&J>) -> Vec<P2> {
    match v {
        Some(J::Array(a)) => a.iter().map(pt).collect(),
        _ => Vec::new(),
    }
}
/// `edges(poly)`: flat segments of a closed outline.
pub fn edges(p: &[P2]) -> Vec<f64> {
    let mut o = Vec::new();
    for i in 0..p.len() {
        let (a, b) = (p[i], p[(i + 1) % p.len()]);
        o.extend([a[0], a[1], b[0], b[1]]);
    }
    o
}
fn centroid(p: &[P2]) -> P2 {
    let n = p.len() as f64;
    [p.iter().fold(0.0, |s, q| s + q[0]) / n, p.iter().fold(0.0, |s, q| s + q[1]) / n]
}
fn unit(v: P2) -> P2 {
    let h = js::hypot3(v[0], v[1], 0.0);
    let l = if h == 0.0 || h.is_nan() { 1.0 } else { h };
    [v[0] / l, v[1] / l]
}
/// `arrowSegs(walk)`.
pub fn arrow_segs(walk: &[P2]) -> Vec<f64> {
    if walk.len() < 2 {
        return Vec::new();
    }
    let mut segs = Vec::new();
    for i in 0..walk.len() - 1 {
        segs.extend([walk[i][0], walk[i][1], walk[i + 1][0], walk[i + 1][1]]);
    }
    let (a, b) = (walk[walk.len() - 2], walk[walk.len() - 1]);
    let u = unit([b[0] - a[0], b[1] - a[1]]);
    let n = [-u[1], u[0]];
    let base = [b[0] - u[0] * ARROW, b[1] - u[1] * ARROW];
    segs.extend([
        b[0],
        b[1],
        base[0] + n[0] * ARROW / 3.0,
        base[1] + n[1] * ARROW / 3.0,
        b[0],
        b[1],
        base[0] - n[0] * ARROW / 3.0,
        base[1] - n[1] * ARROW / 3.0,
    ]);
    segs
}
#[derive(Clone, Debug)]
pub struct Tread {
    pub poly: Vec<P2>,
    pub z: f64,
    pub landing: bool,
    pub piece: usize,
    pub i: f64,
    pub k: usize,
    pub winder: bool,
    pub spiral: bool,
    pub at: &'static str,
}
/// `treadList(layout, cutZ)`: treads of the layout, flat, in walking order, with where each stands against the cut.
pub fn tread_list(layout: &J, cut_z: f64) -> Vec<Tread> {
    let mut out = Vec::new();
    if let Some(J::Array(pcs)) = get(layout, "pieces") {
        for (pi, pc) in pcs.iter().enumerate() {
            if get(pc, "kind").and_then(J::as_str) == Some("landing") {
                out.push(Tread {
                    poly: poly(get(pc, "poly")),
                    z: num(get(pc, "z")),
                    landing: true,
                    piece: pi,
                    i: -1.0,
                    k: 0,
                    winder: false,
                    spiral: false,
                    at: "above",
                });
                continue;
            }
            let winders = get(pc, "kind").and_then(J::as_str) == Some("winders");
            let spiral = truthy(get(pc, "spiral")) || truthy(get(pc, "curved"));
            if let Some(J::Array(ts)) = get(pc, "treads") {
                for (k, t) in ts.iter().enumerate() {
                    out.push(Tread {
                        poly: poly(get(t, "poly")),
                        z: num(get(t, "z")),
                        landing: false,
                        piece: pi,
                        i: num(get(t, "i")),
                        k,
                        winder: winders,
                        spiral,
                        at: "above",
                    });
                }
            }
        }
    }
    let r = num(get(layout, "riser"));
    for t in &mut out {
        t.at = if t.z <= cut_z + EPS {
            "below"
        } else if t.z - r < cut_z - EPS {
            "cut"
        } else {
            "above"
        };
    }
    out
}
/// `nosing(t, flight)`: the nosing line of a straight tread: its front edge moved a little into the tread.
pub fn nosing(t: &Tread, flight: &[&Tread]) -> Option<[f64; 4]> {
    if t.poly.len() != 4 || t.winder || t.spiral || flight.len() < 2 {
        return None;
    }
    let k = t.k;
    let c = centroid(&t.poly);
    let nb = if k + 1 < flight.len() { Some(centroid(&flight[k + 1].poly)) } else { None };
    let pv = if k > 0 { flight.get(k - 1).map(|f| centroid(&f.poly)) } else { None };
    let dir = match (nb, pv) {
        (Some(n), _) => unit([n[0] - c[0], n[1] - c[1]]),
        (None, Some(p)) => unit([c[0] - p[0], c[1] - p[1]]),
        _ => return None,
    };
    let mut best: Option<(P2, P2)> = None;
    let mut bd = f64::INFINITY;
    for i in 0..4 {
        let (a, b) = (t.poly[i], t.poly[(i + 1) % 4]);
        let d = ((a[0] + b[0]) / 2.0 - c[0]) * dir[0] + ((a[1] + b[1]) / 2.0 - c[1]) * dir[1];
        if d < bd {
            bd = d;
            best = Some((a, b));
        }
    }
    let (a, b) = best?;
    Some([a[0] + dir[0] * NOSING, a[1] + dir[1] * NOSING, b[0] + dir[0] * NOSING, b[1] + dir[1] * NOSING])
}
/// `stringers(flight, th)`: the two stringer lines of a straight flight (its long edges moved in by a stringer's thickness).
pub fn stringers(flight: &[&Tread], th: f64) -> Vec<[f64; 4]> {
    if flight.len() < 2 || flight.iter().any(|t| t.winder || t.spiral || t.poly.len() != 4) {
        return Vec::new();
    }
    let c0 = centroid(&flight[0].poly);
    let c1 = centroid(&flight[flight.len() - 1].poly);
    let u = unit([c1[0] - c0[0], c1[1] - c0[1]]);
    let n = [-u[1], u[0]];
    let (mut s0, mut s1, mut t0, mut t1) = (f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY);
    for t in flight {
        for p in &t.poly {
            let s = p[0] * u[0] + p[1] * u[1];
            let l = p[0] * n[0] + p[1] * n[1];
            s0 = js::min(s0, s);
            s1 = js::max(s1, s);
            t0 = js::min(t0, l);
            t1 = js::max(t1, l);
        }
    }
    if t1 - t0 < 3.0 * th {
        return Vec::new();
    }
    let p = |s: f64, l: f64| [u[0] * s + n[0] * l, u[1] * s + n[1] * l];
    [t0 + th, t1 - th]
        .iter()
        .map(|l| {
            let (a, b) = (p(s0, *l), p(s1, *l));
            [a[0], a[1], b[0], b[1]]
        })
        .collect()
}
/// `breakLine(t, flight)`: a Z across the flight where the cut passes through a tread.
pub fn break_line(t: &Tread, flight: &[&Tread]) -> Vec<f64> {
    if t.landing || t.poly.len() < 3 {
        return Vec::new();
    }
    let c = centroid(&t.poly);
    let u = if flight.len() > 1 {
        let k = t.k;
        let nb = if k + 1 < flight.len() { Some(centroid(&flight[k + 1].poly)) } else { None };
        let pv = if k > 0 { flight.get(k - 1).map(|f| centroid(&f.poly)) } else { None };
        match (nb, pv) {
            (Some(n), _) => unit([n[0] - c[0], n[1] - c[1]]),
            (None, Some(p)) => unit([c[0] - p[0], c[1] - p[1]]),
            _ => return Vec::new(),
        }
    } else {
        unit([t.poly[1][0] - t.poly[0][0], t.poly[1][1] - t.poly[0][1]])
    };
    let n = [-u[1], u[0]];
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for p in &t.poly {
        let l = (p[0] - c[0]) * n[0] + (p[1] - c[1]) * n[1];
        lo = js::min(lo, l);
        hi = js::max(hi, l);
    }
    let at = |l: f64, s: f64| [c[0] + n[0] * l + u[0] * s, c[1] + n[1] * l + u[1] * s];
    let j = js::max(30.0, (hi - lo) * 0.08);
    let pts = [
        at(lo - 100.0, 0.0),
        at(lo + (hi - lo) * 0.4, 0.0),
        at(lo + (hi - lo) * 0.45, j),
        at(lo + (hi - lo) * 0.55, -j),
        at(lo + (hi - lo) * 0.6, 0.0),
        at(hi + 100.0, 0.0),
    ];
    let mut segs = Vec::new();
    for i in 0..pts.len() - 1 {
        segs.extend([pts[i][0], pts[i][1], pts[i + 1][0], pts[i + 1][1]]);
    }
    segs
}

/// `stairPlanGraphics(stair, opts)` → `{ detail, noTreadData, rows: [{ kind, segs }], labels }`.
/// opts: `detail`, `cutZ`, `upText`, `show` (a record laid over [`stair_settings`]).
pub fn stair_plan_graphics(stair: Option<&J>, opts: Option<&J>) -> J {
    let layout = stair.and_then(|s| get(s, "layout")).filter(|l| truthy(Some(l)));
    let mut show = stair_settings().as_object().cloned().unwrap_or_default();
    if let Some(J::Object(o)) = opts.and_then(|o| get(o, "show")) {
        for (k, v) in o {
            show.insert(k.clone(), v.clone());
        }
    }
    let cut_z = match opts.and_then(|o| get(o, "cutZ")) {
        Some(J::Number(n)) if n.as_f64().is_some_and(f64::is_finite) => n.as_f64().unwrap_or(1200.0),
        _ => 1200.0,
    };
    let foot = stair.and_then(|s| get(s, "outline")).filter(|x| truthy(Some(x))).or_else(|| layout.and_then(|l| get(l, "outline")));
    let row = |kind: &str, segs: &[f64]| jobj(vec![("kind", jstr(kind)), ("segs", jarr_f(segs))]);
    let no_pieces = layout.is_none_or(|l| truthy(get(l, "error")) || !matches!(get(l, "pieces"), Some(J::Array(a)) if !a.is_empty()));
    let Some(layout) = layout.filter(|_| !no_pieces) else {
        let rows = match foot {
            Some(J::Array(f)) if !f.is_empty() => {
                let mut segs = Vec::new();
                for p in f {
                    segs.extend(edges(&poly(Some(p))));
                }
                vec![row("cut", &segs)]
            }
            _ => Vec::new(),
        };
        return jobj(vec![
            ("detail", jstr("outline")),
            ("noTreadData", J::Bool(true)),
            ("rows", J::Array(rows)),
            ("labels", J::Array(vec![])),
        ]);
    };
    let detail = match opts.and_then(|o| get(o, "detail")) {
        Some(J::String(d)) if ["outline", "simple", "full"].contains(&d.as_str()) => d.clone(),
        _ => "full".to_string(),
    };
    let mut rows: Vec<J> = Vec::new();
    let mut labels: Vec<J> = Vec::new();
    let list = tread_list(layout, cut_z);
    let mut draw = |kind: &str, segs: Vec<f64>| {
        if !segs.is_empty() {
            rows.push(row(kind, &segs));
        }
    };
    let mut outline_segs = Vec::new();
    if let Some(J::Array(loops)) = get(layout, "outline") {
        for l in loops {
            outline_segs.extend(edges(&poly(Some(l))));
        }
    }
    draw("cut", outline_segs);
    let arrow = arrow_segs(&poly(get(layout, "walk")));
    let sh = |k: &str| show.get(k);
    if detail == "outline" {
        draw("below", arrow);
    } else {
        for t in &list {
            let e = edges(&t.poly);
            match t.at {
                "cut" => draw("cut", e),
                "below" => draw("below", e),
                _ => {
                    if truthy(sh("above")) {
                        draw("above", e)
                    }
                }
            }
        }
        draw("below", arrow);
        let mut flights: Vec<(usize, Vec<&Tread>)> = Vec::new();
        for t in list.iter().filter(|t| !t.landing) {
            match flights.iter_mut().find(|f| f.0 == t.piece) {
                Some(f) => f.1.push(t),
                None => flights.push((t.piece, vec![t])),
            }
        }
        if truthy(sh("breakLine")) {
            if let Some(ct) = list.iter().find(|t| t.at == "cut" && !t.landing) {
                let fl: Vec<&Tread> = flights.iter().find(|f| f.0 == ct.piece).map(|f| f.1.clone()).unwrap_or_else(|| vec![ct]);
                draw("cut", break_line(ct, &fl));
            }
        }
        if detail == "full" {
            let built_stringers = get(layout, "built").and_then(|b| get(b, "mode")).and_then(J::as_str) == Some("stringers");
            let plate = if built_stringers { num(get(layout, "built").and_then(|b| get(b, "plate"))) } else { STRINGER };
            for (_, f) in &flights {
                for t in f {
                    if let Some(ns) = nosing(t, f) {
                        draw(if t.at == "above" { "above" } else { "below" }, ns.to_vec());
                    }
                }
                draw("below", stringers(f, plate).iter().flatten().copied().collect());
            }
            if let Some(J::Array(sides)) = get(layout, "sides") {
                for s in sides {
                    let p = poly(Some(s));
                    let mut segs = Vec::new();
                    for i in 0..p.len().saturating_sub(1) {
                        segs.extend([p[i][0], p[i][1], p[i + 1][0], p[i + 1][1]]);
                    }
                    draw("below", segs);
                }
            }
        }
        let numbers = sval(sh("numbers"));
        if numbers != "none" {
            let mut walk: Vec<&Tread> = list.iter().filter(|t| !t.landing).collect();
            walk.sort_by(|a, b| a.i.partial_cmp(&b.i).unwrap_or(std::cmp::Ordering::Equal));
            let last = walk.len();
            for (idx, t) in walk.iter().enumerate() {
                let n = idx + 1;
                let on = numbers == "all" || (numbers == "fifth" && n % 5 == 0) || (numbers == "ends" && (n == 1 || n == last));
                if on {
                    let c = centroid(&t.poly);
                    labels.push(jobj(vec![("p", jarr_f(&c)), ("text", jstr(&num_str(n as f64))), ("rot", jnum(0.0)), ("h", jnum(80.0))]));
                }
            }
        }
    }
    let walk = poly(get(layout, "walk"));
    if truthy(sh("text")) && !walk.is_empty() {
        let a = walk[0];
        let b = walk.get(1).copied().unwrap_or(a);
        let u = unit([b[0] - a[0], b[1] - a[1]]);
        let text = match opts.and_then(|o| get(o, "upText")) {
            Some(x) if truthy(Some(x)) => sval(Some(x)),
            _ => "UP".to_string(),
        };
        labels.push(jobj(vec![
            ("p", jarr_f(&[a[0] + u[0] * 150.0 - u[1] * 180.0, a[1] + u[1] * 150.0 + u[0] * 180.0])),
            ("text", jstr(&text)),
            ("along", J::Bool(true)),
            ("rot", jnum(u[1].atan2(u[0]) * 180.0 / std::f64::consts::PI)),
            ("h", jnum(90.0)),
        ]));
    }
    let mut m = Map::new();
    m.insert("detail".into(), jstr(&detail));
    m.insert("noTreadData".into(), J::Bool(false));
    m.insert("rows".into(), J::Array(rows));
    m.insert("labels".into(), J::Array(labels));
    J::Object(m)
}
