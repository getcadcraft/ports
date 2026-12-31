//! path-runs.js (0.17.0): part of a sketch as a path (DOM-free). The runs of a sketch's curves that a click means, and the path items
//! `{ sketch, entities? }` they are stored as: `describe` (2D or 3D), `tangent_run`, `whole_chain`, `check_path`, `order_ids`, `picked`,
//! `with_curves`, `polylines3d`.
//!
//! Not the JS: a `conic` or an `ellipse` of a 2D sketch is left out of `describe` (the Rust `sketch_intersect::curve_of` has no rational
//! B-spline form of them); a point id that names no point makes `describe` an `Err` with the JS TypeError text.

use crate::js;
use crate::jv;
use crate::sketch as s;
use crate::sketch_intersect as si;
use crate::sketch3d as s3;
use cc_m3d::nurbs_curve as crv;
use serde_json::{Value, json};
use std::collections::HashSet;

/// `TANGENT_TOL`: 2 degrees.
pub const TANGENT_TOL: f64 = 2.0 * std::f64::consts::PI / 180.0;

/// A sketch: a 2D one as the JSON holds it, or a 3D one as `sketch3d` reads it.
pub enum Sk<'a> {
    D2(&'a Value),
    D3(&'a s3::Sketch3d),
}

/// One curve of `describe`: `{ id, construction, kind, ends: [p, p] | [], out: [d, d] }`.
#[derive(Clone, Debug, PartialEq)]
pub struct CurveDesc {
    pub id: String,
    pub construction: bool,
    pub kind: String,
    pub ends: Vec<Vec<f64>>,
    pub out: Vec<Vec<f64>>,
}
impl CurveDesc {
    pub fn to_json(&self) -> Value {
        json!({"id": self.id, "construction": self.construction, "kind": self.kind, "ends": self.ends.iter().map(|p| jv::nums(p)).collect::<Vec<_>>(),
               "out": self.out.iter().map(|p| jv::nums(p)).collect::<Vec<_>>()})
    }
}

/// `is3d(sk)`.
pub fn is_3d(sk: &Value) -> bool {
    sk.get("points").is_some_and(Value::is_array) && sk.get("lines").is_some_and(Value::is_array) && !jv::truthy(sk.get("entities"))
}

fn sub(a: &[f64], b: &[f64]) -> Vec<f64> {
    a.iter().zip(b).map(|(x, y)| x - y).collect()
}
fn len(a: &[f64]) -> f64 {
    js::hypot(a)
}
fn unit(a: &[f64]) -> Option<Vec<f64>> {
    let l = len(a);
    if l > 1e-12 { Some(a.iter().map(|v| v / l).collect()) } else { None }
}
fn neg(a: &[f64]) -> Vec<f64> {
    a.iter().map(|v| -v).collect()
}
/// The angle between two unit vectors (2D or 3D), accurate near 0.
fn angle(a: &[f64], b: &[f64]) -> f64 {
    let d = sub(a, b);
    let s: Vec<f64> = a.iter().zip(b).map(|(x, y)| x + y).collect();
    2.0 * js::atan2(len(&d), len(&s))
}
/// `Math.max(1, ...xs)`: NaN if any is NaN.
fn max1(xs: impl Iterator<Item = f64>) -> f64 {
    xs.fold(1.0, |m, x| {
        if m.is_nan() || x.is_nan() {
            f64::NAN
        } else if x > m {
            x
        } else {
            m
        }
    })
}

const NULL_MAP: &str = "Cannot read properties of null (reading '0')";

fn describe2(sk: &Value) -> Result<Vec<CurveDesc>, String> {
    let mut out = Vec::new();
    for e in s::entities(sk) {
        if jv::is_str(e.get("type"), "point") {
            continue;
        }
        let ent = s::Ent::E(e);
        let Ok(Some(cv)) = si::curve_of(sk, &ent) else { continue };
        let mut d = CurveDesc {
            id: ent.id().to_string(),
            construction: jv::truthy(e.get("construction")),
            kind: ent.ty().to_string(),
            ends: Vec::new(),
            out: Vec::new(),
        };
        let eps: Vec<Option<[f64; 2]>> = s::ends_of(&ent).iter().map(|p| s::point_xy(sk, p)).collect();
        if eps.len() == 2 {
            let (Some(e0), Some(e1)) = (eps[0], eps[1]) else { return Err(NULL_MAP.into()) };
            let (lo, hi, _) = si::range_of(&cv);
            // which end of the parameter range is which end point
            let lop = si::point_on(&cv, lo);
            let flip = len(&sub(&lop, &e0)) > len(&sub(&lop, &e1));
            let at = |end: usize| -> Vec<f64> {
                let at_lo = (end == 0) != flip;
                let t = if at_lo { lo } else { hi };
                let dir = unit(&si::tangent_on(&cv, t)).unwrap_or_else(|| {
                    let a = si::point_on(&cv, lo + (hi - lo) * if at_lo { 1e-4 } else { 1.0 });
                    let b = si::point_on(&cv, lo + (hi - lo) * if at_lo { 0.0 } else { 1.0 - 1e-4 });
                    unit(&sub(&a, &b)).unwrap_or_else(|| vec![1.0, 0.0])
                });
                if at_lo { neg(&dir) } else { dir }
            };
            d.ends = vec![e0.to_vec(), e1.to_vec()];
            d.out = vec![at(0), at(1)];
        }
        out.push(d);
    }
    Ok(out)
}

fn describe3(sk: &s3::Sketch3d) -> Result<Vec<CurveDesc>, String> {
    let ids: Vec<String> = sk
        .lines
        .iter()
        .map(|e| e.id.clone())
        .chain(sk.splines.iter().map(|e| e.id.clone()))
        .chain(sk.arcs.iter().map(|e| e.id.clone()))
        .chain(sk.circles.iter().map(|e| e.id.clone()))
        .collect();
    let made = s3::path_segments(sk, Some(&ids)).map_err(str::to_string)?;
    let one = |id: &str, construction: bool, kind: &str| -> Option<CurveDesc> {
        let seg = made.iter().find(|m| m.id == id)?;
        let mut d = CurveDesc { id: id.to_string(), construction, kind: kind.to_string(), ends: Vec::new(), out: Vec::new() };
        if !seg.closed {
            let chord = unit(&sub(&seg.b, &seg.a));
            let (t0, t1) = match &seg.curve {
                None => (chord.clone(), chord),
                Some(c) => {
                    let (lo, hi) = crv::domain(c);
                    let at = |u: f64| crv::derivs(c, u, 1).get(1).and_then(|v| unit(v));
                    (at(lo).or_else(|| chord.clone()), at(hi).or(chord))
                }
            };
            if let (Some(t0), Some(t1)) = (t0, t1) {
                d.ends = vec![seg.a.to_vec(), seg.b.to_vec()];
                d.out = vec![neg(&t0), t1];
            }
        }
        Some(d)
    };
    let mut out = Vec::new();
    out.extend(sk.lines.iter().filter_map(|e| one(&e.id, e.construction, "line")));
    out.extend(sk.splines.iter().filter_map(|e| one(&e.id, e.construction, "spline")));
    out.extend(sk.arcs.iter().filter_map(|e| one(&e.id, e.construction, "arc")));
    out.extend(sk.circles.iter().filter_map(|e| one(&e.id, e.construction, "circle")));
    Ok(out)
}

/// `describe(sk)`.
pub fn describe(sk: &Sk) -> Result<Vec<CurveDesc>, String> {
    match sk {
        Sk::D2(v) => describe2(v),
        Sk::D3(v) => describe3(v),
    }
}

/// Ends are joined when they are this close (the tolerance of the builders that join a path).
fn tol_of(curves: &[CurveDesc]) -> f64 {
    1e-6 * max1(curves.iter().flat_map(|c| c.ends.iter().map(|p| len(p))))
}

/// What `tangentRun` / `wholeChain` answer.
#[derive(Clone, Debug, PartialEq)]
pub struct Run {
    pub ids: Vec<String>,
    pub closed: bool,
    pub branch: Vec<Vec<f64>>,
}
impl Run {
    pub fn to_json(&self) -> Value {
        json!({"ids": self.ids, "closed": self.closed, "branch": self.branch.iter().map(|p| jv::nums(p)).collect::<Vec<_>>()})
    }
}

/// `walkRun(curves, id, tangent)`.
pub fn walk_run(curves: &[CurveDesc], id: &str, tangent: bool) -> Run {
    let Some(i0) = curves.iter().position(|c| c.id == id) else { return Run { ids: Vec::new(), closed: false, branch: Vec::new() } };
    let Some(e0) = curves.get(i0) else { return Run { ids: Vec::new(), closed: false, branch: Vec::new() } };
    if e0.ends.is_empty() {
        return Run { ids: vec![id.to_string()], closed: true, branch: Vec::new() };
    }
    let tol = tol_of(curves);
    let pool: Vec<usize> =
        curves.iter().enumerate().filter(|(_, c)| !c.ends.is_empty() && c.construction == e0.construction).map(|(i, _)| i).collect();
    let mut ids: Vec<String> = vec![id.to_string()];
    let mut used: HashSet<String> = HashSet::from([id.to_string()]);
    let mut branch: Vec<Vec<f64>> = Vec::new();
    let mut walk = |first: usize| -> bool {
        let (mut cur, mut end) = (i0, first);
        for _ in 0..curves.len().saturating_add(2) {
            let Some(c) = curves.get(cur) else { return false };
            let Some(p) = c.ends.get(end) else { return false };
            let mut meet: Vec<(usize, usize)> = Vec::new();
            for &ci in &pool {
                if ci == cur {
                    continue;
                }
                if let Some(cc) = curves.get(ci) {
                    for (k, q) in cc.ends.iter().enumerate().take(2) {
                        if len(&sub(q, p)) <= tol {
                            meet.push((ci, k));
                        }
                    }
                }
            }
            if meet.len() != 1 {
                if meet.len() > 1 {
                    branch.push(p.clone());
                }
                return false;
            }
            let Some(&(nx, k)) = meet.first() else { return false };
            let Some(n) = curves.get(nx) else { return false };
            if tangent {
                let (Some(a), Some(b)) = (c.out.get(end), n.out.get(k)) else { return false };
                if angle(a, &neg(b)) > TANGENT_TOL {
                    return false;
                }
            }
            if used.contains(&n.id) {
                return nx == i0;
            }
            used.insert(n.id.clone());
            if first == 1 {
                ids.push(n.id.clone());
            } else {
                ids.insert(0, n.id.clone());
            }
            cur = nx;
            end = 1usize.saturating_sub(k);
        }
        false
    };
    let closed = walk(1);
    if !closed {
        walk(0);
    }
    Run { ids, closed, branch }
}

/// `tangentRun(sk, id)`.
pub fn tangent_run(sk: &Sk, id: &str) -> Result<Run, String> {
    Ok(walk_run(&describe(sk)?, id, true))
}
/// `wholeChain(sk, id)`.
pub fn whole_chain(sk: &Sk, id: &str) -> Result<Run, String> {
    Ok(walk_run(&describe(sk)?, id, false))
}

/// `orderIds(sk, ids)` over described curves: the given curves in the order of their chains.
pub fn order_ids_of(all: &[CurveDesc], ids: &[String]) -> Vec<String> {
    let want: HashSet<&str> = ids.iter().map(String::as_str).collect();
    let curves: Vec<CurveDesc> = all.iter().filter(|c| want.contains(c.id.as_str())).cloned().collect();
    let plain: Vec<CurveDesc> = curves.iter().map(|c| CurveDesc { construction: false, ..c.clone() }).collect();
    let (mut out, mut seen): (Vec<String>, HashSet<String>) = (Vec::new(), HashSet::new());
    for c in &curves {
        if seen.contains(&c.id) {
            continue;
        }
        let run: Vec<String> = walk_run(&plain, &c.id, false).ids.into_iter().filter(|i| !seen.contains(i)).collect();
        for i in run {
            seen.insert(i.clone());
            out.push(i);
        }
    }
    out
}
/// `orderIds(sk, ids)`.
pub fn order_ids(sk: &Sk, ids: &[String]) -> Result<Vec<String>, String> {
    Ok(order_ids_of(&describe(sk)?, ids))
}

/// `checkPath(curves)`: a point where three or more ends meet, how many separate chains there are, and where the gap is.
#[derive(Clone, Debug, PartialEq)]
pub struct PathCheck {
    pub branch: Option<Vec<f64>>,
    pub parts: usize,
    pub gap: Option<(Vec<f64>, Vec<f64>)>,
}
impl PathCheck {
    pub fn to_json(&self) -> Value {
        json!({"branch": self.branch.as_ref().map(|p| jv::nums(p)), "parts": self.parts,
               "gap": self.gap.as_ref().map(|(a, b)| json!([jv::nums(a), jv::nums(b)]))})
    }
}
fn root(group: &mut [usize], mut i: usize) -> usize {
    for _ in 0..group.len().saturating_add(2) {
        let g = group.get(i).copied().unwrap_or(i);
        if g == i {
            return i;
        }
        let gg = group.get(g).copied().unwrap_or(g);
        if let Some(slot) = group.get_mut(i) {
            *slot = gg;
        }
        i = gg;
    }
    i
}
pub fn check_path(curves: &[CurveDesc]) -> PathCheck {
    if curves.is_empty() {
        return PathCheck { branch: None, parts: 0, gap: None };
    }
    let tol = tol_of(curves);
    let mut nodes: Vec<(Vec<f64>, Vec<usize>)> = Vec::new();
    let mut group: Vec<usize> = (0..curves.len()).collect();
    for (i, c) in curves.iter().enumerate() {
        for p in &c.ends {
            match nodes.iter_mut().find(|(q, _)| len(&sub(q, p)) <= tol) {
                Some((_, l)) => l.push(i),
                None => nodes.push((p.clone(), vec![i])),
            }
        }
    }
    for (_, list) in &nodes {
        for &i in list {
            let (a, b) = (root(&mut group, i), root(&mut group, list.first().copied().unwrap_or(i)));
            if let Some(slot) = group.get_mut(a) {
                *slot = b;
            }
        }
    }
    let branch = nodes.iter().find(|(_, l)| l.len() > 2).map(|(p, _)| p.clone());
    let roots: HashSet<usize> = (0..curves.len()).map(|i| root(&mut group, i)).collect();
    let parts = roots.len();
    let mut gap = None;
    if parts > 1 {
        let free: Vec<&(Vec<f64>, Vec<usize>)> = nodes.iter().filter(|(_, l)| l.len() == 1).collect();
        let mut near = f64::INFINITY;
        for x in &free {
            for y in &free {
                let rx = root(&mut group, x.1.first().copied().unwrap_or(0));
                let ry = root(&mut group, y.1.first().copied().unwrap_or(0));
                let d = len(&sub(&x.0, &y.0));
                if rx < ry && d < near {
                    near = d;
                    gap = Some((x.0.clone(), y.0.clone()));
                }
            }
        }
    }
    PathCheck { branch, parts, gap }
}

/// `usableIds(sk)`: the curves of a sketch a whole-sketch path takes (construction left out).
pub fn usable_ids(sk: &Sk) -> Result<Vec<String>, String> {
    Ok(describe(sk)?.into_iter().filter(|c| !c.construction).map(|c| c.id).collect())
}

/// What `picked` answers.
#[derive(Clone, Debug, PartialEq)]
pub struct Picked {
    pub there: bool,
    pub whole: bool,
    pub ids: Vec<Value>,
    pub total: usize,
    pub gone: usize,
}
impl Picked {
    pub fn to_json(&self) -> Value {
        json!({"there": self.there, "whole": self.whole, "ids": self.ids, "total": self.total, "gone": self.gone})
    }
}
fn is_mine(x: &Value, sid: &Value) -> bool {
    jv::truthy(Some(x)) && x.get("sketch").is_some_and(|v| v == sid)
}
fn push_unique(v: &mut Vec<Value>, x: &Value) {
    if !v.contains(x) {
        v.push(x.clone());
    }
}
/// `picked(items, sid, sk)`.
pub fn picked(items: &[Value], sid: &Value, sk: &Sk) -> Result<Picked, String> {
    let mine: Vec<&Value> = items.iter().filter(|x| is_mine(x, sid)).collect();
    let all = describe(sk)?;
    let usable: Vec<Value> = all.iter().filter(|c| !c.construction).map(|c| Value::String(c.id.clone())).collect();
    let there = !mine.is_empty();
    let whole = mine.iter().any(|x| !x.get("entities").is_some_and(Value::is_array));
    let listed: Vec<Value> = if whole {
        usable.clone()
    } else {
        let mut l = Vec::new();
        for x in &mine {
            for e in jv::arr(x.get("entities")) {
                push_unique(&mut l, e);
            }
        }
        l
    };
    let ids: Vec<Value> = listed.iter().filter(|i| i.as_str().is_some_and(|s| all.iter().any(|c| c.id == s))).cloned().collect();
    let mut total = usable.clone();
    for i in &ids {
        push_unique(&mut total, i);
    }
    Ok(Picked { there, whole: there && whole, total: total.len(), gone: listed.len().saturating_sub(ids.len()), ids })
}

/// `withCurves(items, sid, sk, add, remove)`: one item to a sketch, its ids in the order of the run; the whole sketch (`{ sketch }`) when
/// the curves are exactly those that are not construction; no item when none is left.
pub fn with_curves(items: &[Value], sid: &Value, sk: &Sk, add: &[String], remove: &[String]) -> Result<Vec<Value>, String> {
    let now = picked(items, sid, sk)?;
    let mut set: Vec<Value> = Vec::new();
    for i in &now.ids {
        push_unique(&mut set, i);
    }
    for i in add {
        push_unique(&mut set, &Value::String(i.clone()));
    }
    set.retain(|x| !remove.iter().any(|r| x.as_str() == Some(r.as_str())));
    let mut item: Option<Value> = None;
    if !set.is_empty() {
        let usable = usable_ids(sk)?;
        let whole = set.len() == usable.len() && usable.iter().all(|i| set.contains(&Value::String(i.clone())));
        item = Some(if whole {
            json!({"sketch": sid})
        } else {
            let want: Vec<String> = set.iter().filter_map(|x| x.as_str().map(str::to_string)).collect();
            json!({"sketch": sid, "entities": order_ids(sk, &want)?})
        });
    }
    let at = items.iter().position(|x| is_mine(x, sid));
    let mut rest: Vec<Value> = items.iter().filter(|x| !is_mine(x, sid)).cloned().collect();
    if let Some(item) = item {
        let pos = at.map_or(rest.len(), |a| a.min(rest.len()));
        rest.insert(pos, item);
    }
    Ok(rest)
}

/// `polylines3d(sk)`: every curve of a 3D sketch as a polyline `[{ id, pts, construction }]`.
pub fn polylines3d(sk: &s3::Sketch3d) -> Vec<Value> {
    let at = |id: &str| -> Value { sk.points.iter().find(|p| p.id == id).map_or(Value::Null, |p| jv::pt3([p.x, p.y, p.z])) };
    let mut out: Vec<Value> =
        sk.lines.iter().map(|l| json!({"id": l.id, "pts": [at(&l.a), at(&l.b)], "construction": l.construction})).collect();
    let sampled = |id: &str, construction: bool, curve: Result<crv::Curve, &'static str>| -> Option<Value> {
        let c = curve.ok()?;
        let pts: Vec<Value> = s3::curve_points(&c, 48).into_iter().map(jv::pt3).collect();
        Some(json!({"id": id, "pts": pts, "construction": construction}))
    };
    for c in &sk.splines {
        out.extend(sampled(&c.id, c.construction, s3::spline_curve(sk, c)));
    }
    for c in sk.arcs.iter().chain(sk.circles.iter()) {
        out.extend(sampled(&c.id, c.construction, s3::curve_nurbs(sk, &c.id)));
    }
    out
}
