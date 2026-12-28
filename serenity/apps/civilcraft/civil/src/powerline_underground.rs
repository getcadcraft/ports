//! powerline/underground.js (0.17.0): underground cable routes: length, the cable's profile under the surface and its
//! cover, crossings with CivilCraft's pipe network, other cable routes and overhead lines, joints from the drum length,
//! trench quantities. A design aid: trench depths, cover and clearances are the user's. No thermal rating.
//!
//! Routes, the project state, pipe networks and library items are JSON values shaped as in the JS; the library is a map
//! from key to item; `ground_at(x, y)` is the ground elevation in project units, or `None` off the surface. Results
//! are JSON values with the JS's keys. Everything the JS wraps in `try / catch` cannot fail here.

use std::collections::HashMap;

use serde_json::Value;

use crate::js::{self, fin, hypot};
use crate::powerline_sag::unit_m;

const DEFAULT_CLEAR_M: f64 = 0.2;

/// Ground elevation at a plan point (project units), `None` off the surface.
pub type GroundAt<'a> = &'a dyn Fn(f64, f64) -> Option<f64>;

fn get_item<'a>(lib: &'a HashMap<String, Value>, k: Option<&Value>) -> Option<&'a Value> {
    let k = k.filter(|x| js::truthy(Some(x)))?;
    lib.get(&js::to_js_string(k))
}
fn finv(v: Option<&Value>) -> Option<f64> {
    fin(v)
}

/// `goodPts(route)`: the route's points with finite coordinates.
pub fn good_pts(route: Option<&Value>) -> Vec<(f64, f64)> {
    js::arr(route.and_then(|r| r.get("pts"))).iter().filter_map(|p| Some((fin(p.get("x"))?, fin(p.get("y"))?))).collect()
}
fn good_pts_of(list: Option<&Value>) -> Vec<(f64, f64)> {
    js::arr(list).iter().filter_map(|p| Some((fin(p.get("x"))?, fin(p.get("y"))?))).collect()
}

/// `routeLength(route)`: the plan length in project units (0 for a bad route).
pub fn route_length(route: &Value) -> f64 {
    let p = good_pts(Some(route));
    let mut l = 0.0;
    for i in 1..p.len() {
        l += hypot(p[i].0 - p[i - 1].0, p[i].1 - p[i - 1].1);
    }
    l
}

/// `cumul(P)`: the chainage at each vertex (project units).
pub fn cumul(p: &[(f64, f64)]) -> Vec<f64> {
    let mut c = vec![0.0];
    for i in 1..p.len() {
        let prev = c[i - 1];
        c.push(prev + hypot(p[i].0 - p[i - 1].0, p[i].1 - p[i - 1].1));
    }
    c
}
/// `pointAt(P, cum, ch)`: the plan point at chainage `ch`.
pub fn point_at(p: &[(f64, f64)], cum: &[f64], ch: f64) -> (f64, f64) {
    for i in 1..p.len() {
        if ch <= cum[i] + 1e-12 || i == p.len() - 1 {
            let seg = cum[i] - cum[i - 1];
            let t = if seg > 0.0 { js::min(1.0, js::max(0.0, (ch - cum[i - 1]) / seg)) } else { 0.0 };
            return (p[i - 1].0 + (p[i].0 - p[i - 1].0) * t, p[i - 1].1 + (p[i].1 - p[i - 1].1) * t);
        }
    }
    p.first().copied().unwrap_or((0.0, 0.0))
}

/// The trench's numbers in metres, and the cable band's thickness (`trenchOf`).
#[derive(Clone, Debug)]
pub struct Trench<'a> {
    pub tr: Option<&'a Value>,
    pub cab: Option<&'a Value>,
    pub depth: Option<f64>,
    pub bedding: f64,
    pub ducts: f64,
    pub duct_d: f64,
    pub cab_d: f64,
    pub band: f64,
    pub cover: Option<f64>,
    pub clearance: f64,
    pub width: Option<f64>,
}
/// `trenchOf(route, lib)`.
pub fn trench_of<'a>(route: Option<&Value>, lib: &'a HashMap<String, Value>) -> Trench<'a> {
    let tr = get_item(lib, route.and_then(|r| r.get("trench")));
    let cab = get_item(lib, route.and_then(|r| r.get("cable")));
    let t = |k: &str| finv(tr.and_then(|t| t.get(k)));
    let depth = t("depth_m");
    let bedding = t("bedding_m").unwrap_or(0.0);
    let ducts = t("ducts").unwrap_or(0.0);
    let duct_d = t("ductDiam_mm").map_or(0.0, |d| d / 1000.0);
    let cab_d = finv(cab.and_then(|c| c.get("diameter_mm"))).map_or(0.0, |d| d / 1000.0);
    let band = if ducts > 0.0 && duct_d > 0.0 { duct_d } else { cab_d };
    let mut cover = t("cover_m");
    if cover.is_none() {
        if let Some(d) = depth {
            cover = Some(js::max(0.0, d - bedding - band));
        }
    }
    Trench {
        tr,
        cab,
        depth,
        bedding,
        ducts,
        duct_d,
        cab_d,
        band,
        cover,
        clearance: t("clearance_m").unwrap_or(DEFAULT_CLEAR_M),
        width: t("width_m"),
    }
}

fn num(x: f64) -> Value {
    js::jnum(x)
}
fn opt(x: Option<f64>) -> Value {
    x.map_or(Value::Null, js::jnum)
}

/// `routeProfile(route, { groundAt, lib, units, step, rules })`: samples every `step` project units (default: length /
/// 100) and at both ends; `ground` = the surface (null off it), `cable` = the top of the cable = ground - cover.
pub fn route_profile(
    route: &Value,
    ground_at: Option<GroundAt>,
    lib: &HashMap<String, Value>,
    units: &str,
    step: Option<f64>,
    rules: Option<&Value>,
) -> Value {
    let um = unit_m(units);
    let p = good_pts(Some(route));
    let mut samples: Vec<Value> = Vec::new();
    let mut min_cover: Option<f64> = None;
    let mut no_ground = 0usize;
    if p.len() < 2 {
        return crate::jo! { "samples" => Value::Array(vec![]), "minCover_m" => Value::Null, "need_m" => Value::Null, "ok" => Value::Null, "noGround" => 0 };
    }
    let cum = cumul(&p);
    let l = cum[cum.len() - 1];
    let t = trench_of(Some(route), lib);
    let st = match step {
        Some(s) if s.is_finite() && s > 0.0 => s,
        _ => l / 100.0,
    };
    let n = if l > 0.0 { js::min(5000.0, js::max(1.0, (l / st - 1e-9).ceil())) } else { 1.0 };
    let n_us = if n.is_finite() { n as usize } else { 1 };
    for j in 0..=n_us {
        let ch = if j == n_us { l } else { js::min(l, j as f64 * st) };
        let q = point_at(&p, &cum, ch);
        let z = ground_at.and_then(|g| g(q.0, q.1)).filter(|z| z.is_finite());
        if z.is_none() {
            no_ground += 1;
        }
        let cable = match (z, t.cover) {
            (Some(zz), Some(c)) => Some(zz - c / um),
            _ => None,
        };
        if let (Some(_), Some(c)) = (z, t.cover) {
            if min_cover.is_none_or(|m| c < m) {
                min_cover = Some(c);
            }
        }
        samples.push(crate::jo! { "ch" => ch, "ground" => opt(z), "cable" => opt(cable) });
    }
    let need = finv(rules.and_then(|r| r.get("coverMin_m"))).or_else(|| finv(t.tr.and_then(|x| x.get("cover_m"))));
    let ok = match (min_cover, need) {
        (Some(m), Some(nd)) => Some(m >= nd - 1e-9),
        _ => None,
    };
    crate::jo! { "samples" => Value::Array(samples), "minCover_m" => opt(min_cover), "need_m" => opt(need), "ok" => ok, "noGround" => no_ground }
}

/// `segHit(a, b, p, q)`: where segment a-b meets segment p-q: `(t on a-b, u on p-q)`.
pub fn seg_hit(a: (f64, f64), b: (f64, f64), p: (f64, f64), q: (f64, f64)) -> Option<(f64, f64)> {
    let (dx, dy, ex, ey) = (b.0 - a.0, b.1 - a.1, q.0 - p.0, q.1 - p.1);
    let den = dx * ey - dy * ex;
    if den.abs() < 1e-12 {
        return None;
    }
    let t = ((p.0 - a.0) * ey - (p.1 - a.1) * ex) / den;
    let u = ((p.0 - a.0) * dy - (p.1 - a.1) * dx) / den;
    if t >= -1e-12 && t <= 1.0 + 1e-12 && u >= -1e-12 && u <= 1.0 + 1e-12 { Some((t, u)) } else { None }
}
/// A crossing found by [`hits_on_route`].
#[derive(Clone, Copy, Debug)]
pub struct Hit {
    pub ch: f64,
    pub x: f64,
    pub y: f64,
    pub u: f64,
}
/// `hitsOnRoute(P, cum, p, q)`: every crossing of polyline `P` with segment p-q (a crossing on a shared vertex once).
pub fn hits_on_route(pl: &[(f64, f64)], cum: &[f64], p: (f64, f64), q: (f64, f64)) -> Vec<Hit> {
    let mut out: Vec<Hit> = Vec::new();
    for i in 1..pl.len() {
        let Some((t, u)) = seg_hit(pl[i - 1], pl[i], p, q) else { continue };
        out.push(Hit {
            ch: cum[i - 1] + t * (cum[i] - cum[i - 1]),
            x: pl[i - 1].0 + (pl[i].0 - pl[i - 1].0) * t,
            y: pl[i - 1].1 + (pl[i].1 - pl[i - 1].1) * t,
            u,
        });
    }
    let all = out.clone();
    out.into_iter().enumerate().filter(|(k, h)| !all[..*k].iter().any(|o| (o.ch - h.ch).abs() < 1e-9)).map(|(_, h)| h).collect()
}
/// `gap(lo1, hi1, lo2, hi2)`: the clear gap between two vertical bands (negative = overlap).
pub fn gap(lo1: f64, hi1: f64, lo2: f64, hi2: f64) -> f64 {
    js::max(lo1 - hi2, lo2 - hi1)
}

fn nets(network: Option<&Value>) -> Vec<&Value> {
    match network {
        Some(Value::Array(a)) => a.iter().collect(),
        Some(v) if js::truthy(Some(v)) => vec![v],
        _ => vec![],
    }
}
/// The network's structures by id (those with finite coordinates).
fn structures(nw: &Value) -> HashMap<String, (f64, f64)> {
    let mut m = HashMap::new();
    for s in js::arr(nw.get("structures")) {
        if let (Some(x), Some(y)) = (fin(s.get("x")), fin(s.get("y"))) {
            m.insert(serde_json::to_string(s.get("id").unwrap_or(&Value::Null)).unwrap_or_default(), (x, y));
        }
    }
    m
}
fn sid(v: Option<&Value>) -> String {
    serde_json::to_string(v.unwrap_or(&Value::Null)).unwrap_or_default()
}

/// `routeCrossings(route, state, network, { groundAt, lib, units })`: `[{ kind: 'pipe'|'route'|'line', id, at_ch,
/// sep_m, need_m, ok }]` by `at_ch` (a line also has `span`).
pub fn route_crossings(
    route: &Value,
    state: &Value,
    network: Option<&Value>,
    ground_at: Option<GroundAt>,
    lib: &HashMap<String, Value>,
    units: &str,
) -> Vec<Value> {
    let mut out: Vec<(f64, Value)> = Vec::new();
    let um = unit_m(units);
    let p = good_pts(Some(route));
    if p.len() < 2 {
        return vec![];
    }
    let cum = cumul(&p);
    let a = trench_of(Some(route), lib);
    let rules = state.get("rules");
    let rule_min = |id: Option<&Value>| -> Option<&Value> {
        let id = id.filter(|x| js::truthy(Some(x)))?;
        let found = js::arr(rules.and_then(|r| r.get("clearances"))).iter().find(|c| c.get("id") == Some(id))?;
        present(found.get("min_m"))
    };
    let need_of = |rt: Option<&Value>, t: &Trench| -> f64 {
        let v = match rule_min(rt.and_then(|r| r.get("clearance"))) {
            Some(x) => Some(x),
            None => rule_min(rules.and_then(|r| r.get("ugCross"))),
        };
        fin(v).unwrap_or(t.clearance)
    };
    let need_a = need_of(Some(route), &a);
    let g = |x: f64, y: f64| -> Option<f64> { ground_at.and_then(|f| f(x, y)).filter(|z| z.is_finite()) };
    let per_unit = if units == "m" { 1000.0 } else { 12.0 };
    for nw in nets(network) {
        let s = structures(nw);
        for pp in js::arr(nw.get("pipes")) {
            let (Some(sa), Some(sb)) = (s.get(&sid(pp.get("from"))), s.get(&sid(pp.get("to")))) else { continue };
            for h in hits_on_route(&p, &cum, *sa, *sb) {
                let z = g(h.x, h.y);
                let mut sep: Option<f64> = None;
                if let (Some(z), Some(cover), Some(up), Some(dn)) = (z, a.cover, finv(pp.get("invUp")), finv(pp.get("invDn"))) {
                    let inv = (up + (dn - up) * h.u) * um;
                    let dia = finv(pp.get("dia")).map_or(0.0, |d| d / per_unit);
                    let top = inv + dia * um;
                    let c_top = z * um - cover;
                    sep = Some(gap(c_top - a.band, c_top, inv, top));
                }
                out.push((h.ch, crate::jo! { "kind" => "pipe", "id" => pp.get("id").cloned(), "at_ch" => h.ch, "sep_m" => opt(sep), "need_m" => need_a, "ok" => sep.map(|s| s >= need_a - 1e-9) }));
            }
        }
    }
    for r in js::arr(state.get("routes")) {
        if !js::truthy(Some(r)) || r.get("id") == route.get("id") {
            continue;
        }
        let q = good_pts(Some(r));
        let b = trench_of(Some(r), lib);
        let need = js::max(need_a, need_of(Some(r), &b));
        for j in 1..q.len() {
            for h in hits_on_route(&p, &cum, q[j - 1], q[j]) {
                let sep = match (a.cover, b.cover) {
                    (Some(ac), Some(bc)) => Some(gap(-ac - a.band, -ac, -bc - b.band, -bc)),
                    _ => None,
                };
                out.push((h.ch, crate::jo! { "kind" => "route", "id" => r.get("id").cloned(), "at_ch" => h.ch, "sep_m" => opt(sep), "need_m" => need, "ok" => sep.map(|s| s >= need - 1e-9) }));
            }
        }
    }
    for l in js::arr(state.get("lines")) {
        let q = good_pts_of(l.get("supports"));
        for j in 1..q.len() {
            for h in hits_on_route(&p, &cum, q[j - 1], q[j]) {
                out.push((h.ch, crate::jo! { "kind" => "line", "id" => l.get("id").cloned(), "at_ch" => h.ch, "sep_m" => Value::Null, "need_m" => Value::Null, "ok" => true, "span" => j - 1 }));
            }
        }
    }
    let _ = um;
    js::sort_by(&mut out, |a, b| a.0 - b.0);
    out.into_iter().map(|x| x.1).collect()
}
fn present(v: Option<&Value>) -> Option<&Value> {
    match v {
        None | Some(Value::Null) => None,
        x => x,
    }
}

/// `lineUnderground(line, state, network, { groundAt, lib, units })`: the cable routes and pipes an overhead line's
/// spans cross in plan, at the line's chainage: `[{ kind, id, name, ch, z }]` by `ch`.
pub fn line_underground(
    line: &Value,
    state: &Value,
    network: Option<&Value>,
    ground_at: Option<GroundAt>,
    lib: &HashMap<String, Value>,
    units: &str,
) -> Vec<Value> {
    let um = unit_m(units);
    let s = good_pts_of(line.get("supports"));
    if s.len() < 2 {
        return vec![];
    }
    let cum = cumul(&s);
    let g = |x: f64, y: f64| -> Option<f64> { ground_at.and_then(|f| f(x, y)).filter(|z| z.is_finite()) };
    let mut out: Vec<(f64, Value)> = Vec::new();
    for r in js::arr(state.get("routes")) {
        let q = good_pts(Some(r));
        let a = trench_of(Some(r), lib);
        for j in 1..q.len() {
            for h in hits_on_route(&s, &cum, q[j - 1], q[j]) {
                let z = g(h.x, h.y);
                let zz = match (z, a.cover) {
                    (Some(z), Some(c)) => Some(z - c / um),
                    _ => None,
                };
                let name = if js::truthy(r.get("name")) { r.get("name").cloned() } else { r.get("id").cloned() };
                out.push((
                    h.ch,
                    crate::jo! { "kind" => "route", "id" => r.get("id").cloned(), "name" => name, "ch" => h.ch, "z" => opt(zz) },
                ));
            }
        }
    }
    let per_unit = if units == "m" { 1000.0 } else { 12.0 };
    for nw in nets(network) {
        let st = structures(nw);
        for p in js::arr(nw.get("pipes")) {
            let (Some(sa), Some(sb)) = (st.get(&sid(p.get("from"))), st.get(&sid(p.get("to")))) else { continue };
            for h in hits_on_route(&s, &cum, *sa, *sb) {
                let z = match (finv(p.get("invUp")), finv(p.get("invDn"))) {
                    (Some(up), Some(dn)) => Some(up + (dn - up) * h.u + finv(p.get("dia")).map_or(0.0, |d| d / per_unit)),
                    _ => None,
                };
                let name = if js::truthy(p.get("name")) { p.get("name").cloned() } else { p.get("id").cloned() };
                out.push((
                    h.ch,
                    crate::jo! { "kind" => "pipe", "id" => p.get("id").cloned(), "name" => name, "ch" => h.ch, "z" => opt(z) },
                ));
            }
        }
    }
    js::sort_by(&mut out, |a, b| a.0 - b.0);
    out.into_iter().map(|x| x.1).collect()
}

/// `joints(route, { lib, units })`: `{ count, perCable, at, cableRun_m, drum_m }`: each cable run = length x (1 +
/// slack_pct / 100); joints per cable = ceil(run / drum_m) - 1, placed every drum_m of cable.
pub fn joints(route: &Value, lib: &HashMap<String, Value>, units: &str) -> Value {
    let um = unit_m(units);
    let cab = get_item(lib, route.get("cable"));
    let lm = route_length(route) * um;
    let slack = 1.0 + finv(route.get("slack_pct")).unwrap_or(0.0) / 100.0;
    let count = match finv(route.get("count")) {
        Some(c) if c >= 1.0 => c,
        _ => 1.0,
    };
    let run = lm * slack;
    let drum = finv(cab.and_then(|c| c.get("drum_m"))).filter(|d| *d > 0.0);
    let Some(drum) = drum.filter(|_| run > 0.0) else {
        return crate::jo! { "count" => 0, "perCable" => 0, "at" => Value::Array(vec![]), "cableRun_m" => run, "drum_m" => opt(drum) };
    };
    let per = js::max(0.0, (run / drum - 1e-9).ceil() - 1.0);
    let mut at: Vec<f64> = Vec::new();
    let mut k = 1.0;
    while k <= per {
        at.push((k * drum) / slack / um);
        k += 1.0;
    }
    crate::jo! { "count" => per * count, "perCable" => per, "at" => at, "cableRun_m" => run, "drum_m" => drum }
}

/// `trenchQuantities(route, { lib, units, groundAt })`: `{ length_m, trench_m, excavation_m3, bedding_m3, backfill_m3,
/// duct_m, cable_m, joints }`; volumes are null when the trench has no item.
pub fn trench_quantities(route: &Value, lib: &HashMap<String, Value>, units: &str) -> Value {
    let um = unit_m(units);
    let t = trench_of(Some(route), lib);
    let length = route_length(route) * um;
    let slack = 1.0 + finv(route.get("slack_pct")).unwrap_or(0.0) / 100.0;
    let count = match finv(route.get("count")) {
        Some(c) if c >= 1.0 => c,
        _ => 1.0,
    };
    let j = joints(route, lib, units);
    let mut cable: Option<f64> = None;
    if js::truthy(route.get("cable")) {
        cable = Some((length * slack + 2.0 * t.depth.unwrap_or(0.0)) * count);
    }
    let (mut exc, mut bed, mut back, mut duct_m) = (None, None, None, 0.0);
    if let (Some(_), Some(depth), Some(width)) = (t.tr, t.depth, t.width) {
        let e = width * depth * length;
        let b = width * t.bedding * length;
        duct_m = t.ducts * length;
        let duct_vol = t.ducts * std::f64::consts::PI * js::pow(t.duct_d / 2.0, 2.0) * length;
        exc = Some(e);
        bed = Some(b);
        back = Some(js::max(0.0, e - b - duct_vol));
    }
    crate::jo! { "length_m" => length, "trench_m" => length, "excavation_m3" => opt(exc), "bedding_m3" => opt(bed), "backfill_m3" => opt(back), "duct_m" => duct_m, "cable_m" => opt(cable),
    "joints" => j.get("count").cloned() }
}
