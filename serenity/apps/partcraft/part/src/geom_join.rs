//! geom-join.js (0.16 MW.1374): the surface side of Check geometry, between the NURBS patch set and geom-check.js's `checkSurfaces`. No DOM.
//!
//! `surface_entries(doc, tol)` → the shown surfaces: their triangles and their exact rims; `join_surfaces(doc, gaps, opts)` joins the gaps
//! that run along a whole untrimmed side of both surfaces: the two sides are given the same degree and knots, their control points are moved to
//! the middle, and then a set that closes (`heal_faces`) becomes one solid; otherwise two surfaces that share a whole side become one surface.
//! The set is never changed in place: one new doc comes back.

use crate::js;
use cc_m3d::nurbs_doc::{self as nd, Doc, Geom, Item};
use cc_m3d::nurbs_heal::{self as heal, HealItem, HealOpts};
use cc_m3d::nurbs_solid as so;
use cc_m3d::nurbs_surface::{self as sf, Surface};
use cc_m3d::nurbs_trim::{self as nt, TessOpts};
use std::collections::{HashMap, HashSet};

type V3 = [f64; 3];
const MAX_CVS: usize = 100_000;
const MAX_DEG: usize = 15;
/// `N.surface.EDGES`.
pub const EDGES: [&str; 4] = ["u0", "u1", "v0", "v1"];

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn len(a: V3) -> f64 {
    js::hypot3(a[0], a[1], a[2])
}
fn unit(a: V3) -> V3 {
    let l = len(a);
    if l > 0.0 { [a[0] / l, a[1] / l, a[2] / l] } else { [0.0, 0.0, 0.0] }
}

/// The rim of a surface: its trim loops (or its domain rectangle) sampled on the surface, with the direction into the face at each point.
#[derive(Clone, Debug, PartialEq)]
pub struct Rim {
    pub points: Vec<V3>,
    pub inward: Vec<V3>,
}

fn surface_of(it: &Item) -> Option<&Surface> {
    match &it.geom {
        Geom::Surface(s) => Some(s),
        _ => None,
    }
}

/// `rimsOf(N, item, { steps })`.
pub fn rims_of(it: &Item, steps: f64) -> Vec<Rim> {
    let Some(s) = surface_of(it) else { return Vec::new() };
    let (ua, ub) = sf::domain_u(s);
    let (va, vb) = sf::domain_v(s);
    let rect = vec![[ua, va], [ub, va], [ub, vb], [ua, vb]];
    let mut loops: Vec<Vec<[f64; 2]>> = vec![it.trim.as_ref().and_then(|t| t.outer.clone()).unwrap_or(rect)];
    if let Some(t) = &it.trim {
        loops.extend(t.holes.iter().cloned());
    }
    let (eu, ev) = ((ub - ua) * 1e-4, (vb - va) * 1e-4);
    loops
        .iter()
        .enumerate()
        .map(|(li, l)| {
            let mut area = 0.0;
            for i in 0..l.len() {
                if let (Some(a), Some(b)) = (l.get(i), l.get((i + 1) % l.len())) {
                    area += a[0] * b[1] - b[0] * a[1];
                }
            }
            let sign = (if area >= 0.0 { 1.0 } else { -1.0 }) * (if li == 0 { 1.0 } else { -1.0 });
            let (mut points, mut inward) = (Vec::new(), Vec::new());
            for i in 0..l.len() {
                let (Some(a), Some(b)) = (l.get(i), l.get((i + 1) % l.len())) else { continue };
                let (du, dv) = (b[0] - a[0], b[1] - a[1]);
                let m = js::hypot2(du / (ub - ua), dv / (vb - va));
                if !(m > 0.0) {
                    continue;
                }
                let nu = -dv / (vb - va) / m * sign;
                let nv = du / (ub - ua) / m * sign;
                let n = js::max(1.0, (m * steps).ceil());
                for k in 0..js::count(n, 1_000_000) {
                    let kf = js::f(k);
                    let (u, v) = (a[0] + du * kf / n, a[1] + dv * kf / n);
                    let p = sf::point(s, u, v);
                    let q = sf::point(s, js::max(ua, js::min(ub, u + nu * eu)), js::max(va, js::min(vb, v + nv * ev)));
                    points.push(p);
                    inward.push(unit(sub(q, p)));
                }
            }
            Rim { points, inward }
        })
        .collect()
}

/// One shown surface: `{ id, name, positions, indices, edges }`.
#[derive(Clone, Debug)]
pub struct Entry {
    pub id: String,
    pub name: String,
    pub positions: Vec<f64>,
    pub indices: Vec<u32>,
    pub edges: Vec<Rim>,
}

/// `surfaceEntries(N, doc, { tol })`: the shown surfaces: their triangles and their exact rims.
pub fn surface_entries(doc: &Doc, tol: f64) -> Vec<Entry> {
    doc.items
        .iter()
        .filter(|i| i.is_surface() && !i.hidden)
        .filter_map(|it| {
            let s = surface_of(it)?;
            let t = nt::tessellate(s, it.trim.as_ref(), &TessOpts { tol, ..TessOpts::default() });
            Some(Entry {
                id: it.id.clone(),
                name: if it.name.is_empty() { it.id.clone() } else { it.name.clone() },
                positions: t.positions.iter().flatten().copied().collect(),
                indices: t.indices.clone(),
                edges: rims_of(it, 64.0),
            })
        })
        .collect()
}

fn point_at(s: &Surface, e: &str, t: f64) -> Result<V3, String> {
    let (u, v) = sf::edge_uv(s, e, t).map_err(String::from)?;
    Ok(sf::point(s, u, v))
}
/// The domain of the direction a side runs along (`e` fixes u: it runs along v).
fn run_domain(s: &Surface, e: &str) -> (f64, f64) {
    if e.starts_with('u') { sf::domain_v(s) } else { sf::domain_u(s) }
}

/// `sideAt(N, item, pts, near)`: which whole side of an untrimmed surface the points run along (`u0`|`u1`|`v0`|`v1`), or None.
pub fn side_at(it: &Item, pts: &[V3], near: f64) -> Result<Option<&'static str>, String> {
    if it.trim.is_some() {
        return Ok(None);
    }
    let Some(s) = surface_of(it) else { return Ok(None) };
    let length: f64 = pts.windows(2).map(|w| len(sub(w[1], w[0]))).fold(0.0, |a, b| a + b);
    for e in EDGES {
        let mut line: Vec<V3> = Vec::with_capacity(201);
        for i in 0..=200 {
            let t = js::f(i) / 200.0;
            let (a, b) = run_domain(s, e);
            line.push(point_at(s, e, a + (b - a) * t)?);
        }
        let el: f64 = line.windows(2).map(|w| len(sub(w[1], w[0]))).fold(0.0, |a, b| a + b);
        if !(el > 0.0) || length < el - js::max(4.0 * near, el * 0.03) {
            continue;
        }
        let off = |p: V3| {
            let mut best = f64::INFINITY;
            for w in line.windows(2) {
                let a = w[0];
                let ab = sub(w[1], a);
                let l2 = ab[0] * ab[0] + ab[1] * ab[1] + ab[2] * ab[2];
                let f = if l2 != 0.0 && !l2.is_nan() {
                    js::max(0.0, js::min(1.0, ((p[0] - a[0]) * ab[0] + (p[1] - a[1]) * ab[1] + (p[2] - a[2]) * ab[2]) / l2))
                } else {
                    0.0
                };
                best = js::min(best, len(sub(p, [a[0] + ab[0] * f, a[1] + ab[1] * f, a[2] + ab[2] * f])));
            }
            best
        };
        if pts.iter().all(|&p| off(p) <= js::max(near, el * 1e-4)) {
            return Ok(Some(e));
        }
    }
    Ok(None)
}

fn along(e: &str) -> char {
    if e.starts_with('u') { 'v' } else { 'u' }
}
fn side_count(s: &Surface, e: &str) -> usize {
    if e.starts_with('u') { s.cvs.first().map_or(0, Vec::len) } else { s.cvs.len() }
}
/// `sideIndex(s, e, k)`.
pub fn side_index(s: &Surface, e: &str, k: usize) -> (usize, usize) {
    if e.starts_with('u') {
        (if e == "u0" { 0 } else { s.cvs.len().saturating_sub(1) }, k)
    } else {
        (k, if e == "v0" { 0 } else { s.cvs.first().map_or(0, Vec::len).saturating_sub(1) })
    }
}
fn side_end(s: &Surface, e: &str, at: bool) -> Result<V3, String> {
    let (a, b) = if along(e) == 'v' { sf::domain_v(s) } else { sf::domain_u(s) };
    point_at(s, e, if at { b } else { a })
}
fn deg_along(s: &Surface, e: &str) -> usize {
    if along(e) == 'v' { s.deg_v } else { s.deg_u }
}
fn knots_along<'a>(s: &'a Surface, e: &str) -> &'a [f64] {
    if along(e) == 'v' { &s.knots_v } else { &s.knots_u }
}
fn to01(s: &Surface) -> Surface {
    sf::reparam(s, (0.0, 1.0), (0.0, 1.0))
}
fn code(e: &'static str) -> String {
    e.to_string()
}

/// `missing(have, want)`: the knots of `want` that `have` lacks (one for one).
fn missing(have: &[f64], want: &[f64]) -> Vec<f64> {
    let mut rest = have.to_vec();
    let mut out = Vec::new();
    for &k in want {
        match rest.iter().position(|x| js::abs(x - k) < 1e-9) {
            Some(i) => {
                rest.remove(i);
            }
            None => out.push(k),
        }
    }
    out
}
/// `knots.slice(deg + 1, -(deg + 1))`.
fn inner(s: &Surface, e: &str) -> Vec<f64> {
    let (k, d) = (knots_along(s, e), deg_along(s, e).saturating_add(1));
    k.get(d..k.len().saturating_sub(d)).map(<[f64]>::to_vec).unwrap_or_default()
}

/// `compatible(N, A, ea, B, eb, flip)`: two sides brought to the same degree and knots. `flip`: B's side runs the other way.
pub fn compatible(sa: &Surface, ea: &str, sb: &Surface, eb: &str, flip: bool) -> Result<Option<(Surface, Surface)>, String> {
    let (da, db) = (along(ea), along(eb));
    let (mut a, mut b) = (to01(sa), to01(sb));
    if flip {
        b = to01(&sf::reverse(&b, db).map_err(code)?);
    }
    let p = deg_along(&a, ea).max(deg_along(&b, eb));
    if deg_along(&a, ea) < p {
        a = to01(&sf::elevate(&a, da, p - deg_along(&a, ea)).map_err(code)?);
    }
    if deg_along(&b, eb) < p {
        b = to01(&sf::elevate(&b, db, p - deg_along(&b, eb)).map_err(code)?);
    }
    let xa = missing(&inner(&a, ea), &inner(&b, eb));
    let xb = missing(&inner(&b, eb), &inner(&a, ea));
    if !xa.is_empty() {
        a = sf::refine(&a, da, &xa).map_err(code)?;
    }
    if !xb.is_empty() {
        b = sf::refine(&b, db, &xb).map_err(code)?;
    }
    if side_count(&a, ea) != side_count(&b, eb) {
        return Ok(None);
    }
    if flip {
        b = to01(&sf::reverse(&b, db).map_err(code)?);
    }
    Ok(Some((a, b)))
}

/// `reversedOf(N, A, ea, B, eb)`: does B's side run against A's?
pub fn reversed_of(a: &Surface, ea: &str, b: &Surface, eb: &str) -> Result<bool, String> {
    let (a0, a1, b0, b1) = (side_end(a, ea, false)?, side_end(a, ea, true)?, side_end(b, eb, false)?, side_end(b, eb, true)?);
    Ok(len(sub(a0, b1)) + len(sub(a1, b0)) < len(sub(a0, b0)) + len(sub(a1, b1)))
}

/// `mergeTwo(N, A, ea, B, eb)`: two surfaces whose sides coincide, as one surface (a knot of full strength along the seam).
pub fn merge_two(sa: &Surface, ea: &str, sb: &Surface, eb: &str) -> Result<Option<Surface>, String> {
    let flip = reversed_of(sa, ea, sb, eb)?;
    let Some((mut a, mut b)) = compatible(sa, ea, sb, eb, flip)? else { return Ok(None) };
    let (mut fa, mut fb) = (ea.to_string(), eb.to_string());
    if flip {
        b = sf::reverse(&b, along(&fb)).map_err(code)?;
    }
    if fa.starts_with('v') {
        a = sf::swap(&a);
        fa = format!("u{}", fa.get(1..).unwrap_or(""));
    }
    if fb.starts_with('v') {
        b = sf::swap(&b);
        fb = format!("u{}", fb.get(1..).unwrap_or(""));
    }
    if fa == "u0" {
        a = sf::reverse(&a, 'u').map_err(code)?;
    }
    if fb == "u1" {
        b = sf::reverse(&b, 'u').map_err(code)?;
    }
    let p = a.deg_u.max(b.deg_u);
    if a.deg_u < p {
        a = sf::elevate(&a, 'u', p - a.deg_u).map_err(code)?;
    }
    if b.deg_u < p {
        b = sf::elevate(&b, 'u', p - b.deg_u).map_err(code)?;
    }
    let chord = |s: &Surface| {
        let mut l = 0.0;
        for w in s.cvs.windows(2) {
            if let (Some(p1), Some(p0)) = (w[1].first(), w[0].first()) {
                l += len(sub(*p1, *p0));
            }
        }
        if l != 0.0 && !l.is_nan() { l } else { 1.0 }
    };
    let (la, lb) = (chord(&a), chord(&b));
    a = sf::reparam(&a, (0.0, la / (la + lb)), (0.0, 1.0));
    b = sf::reparam(&b, (la / (la + lb), 1.0), (0.0, 1.0));
    let (na, nb) = (a.cvs.first().map_or(0, Vec::len), b.cvs.first().map_or(0, Vec::len));
    if na != nb || a.knots_v.iter().enumerate().any(|(i, k)| js::abs(k - b.knots_v.get(i).copied().unwrap_or(f64::NAN)) > 1e-7) {
        return Ok(None);
    }
    let last = a.cvs.len().saturating_sub(1);
    for j in 0..na {
        let (Some(pa), Some(pb)) = (a.cvs.get(last).and_then(|r| r.get(j)), b.cvs.first().and_then(|r| r.get(j))) else { return Ok(None) };
        if len(sub(*pa, *pb)) > 1e-6 {
            return Ok(None);
        }
        let wa = a.w.as_ref().and_then(|w| w.get(last)).and_then(|r| r.get(j)).copied().unwrap_or(1.0);
        let wb = b.w.as_ref().and_then(|w| w.first()).and_then(|r| r.get(j)).copied().unwrap_or(1.0);
        if js::abs(wa - wb) > 1e-9 {
            return Ok(None);
        }
    }
    let ones = |s: &Surface| s.cvs.iter().map(|r| r.iter().map(|_| 1.0).collect::<Vec<f64>>()).collect::<Vec<_>>();
    let w = if a.w.is_some() || b.w.is_some() {
        let mut w = a.w.clone().unwrap_or_else(|| ones(&a));
        w.extend(b.w.clone().unwrap_or_else(|| ones(&b)).into_iter().skip(1));
        Some(w)
    } else {
        None
    };
    let mut knots_u: Vec<f64> = a.knots_u.iter().take(a.knots_u.len().saturating_sub(1)).copied().collect();
    knots_u.extend(b.knots_u.iter().skip(p + 1).copied());
    let mut cvs = a.cvs.clone();
    cvs.extend(b.cvs.iter().skip(1).cloned());
    Ok(Some(Surface { deg_u: p, deg_v: a.deg_v, knots_u, knots_v: a.knots_v.clone(), cvs, w }))
}

/// One gap of `checkSurfaces().gaps`.
#[derive(Clone, Debug)]
pub struct Gap {
    pub kind: String,
    pub a: String,
    pub b: String,
    pub widest: f64,
    pub where_: Vec<V3>,
    pub to: Vec<V3>,
}

/// `joinSurfaces`' answer.
#[derive(Debug)]
pub enum Joined {
    /// `{ ok: true, doc, moved, solids, merged, skipped, surfaces }`.
    Done { doc: Box<Doc>, moved: f64, solids: usize, merged: usize, skipped: usize, surfaces: usize },
    /// `{ ok: false, why: 'limit', limit }`.
    Limit { limit: f64 },
    /// `{ ok: false, why: 'nothing', skipped? }`.
    Nothing { skipped: Option<usize> },
}

fn clean(s: &Surface) -> Result<Surface, String> {
    sf::clean_surface(s.deg_u as i64, s.deg_v as i64, &s.knots_u, &s.knots_v, &s.cvs, s.w.as_deref(), MAX_CVS, MAX_DEG).map_err(code)
}

fn set_surface(it: &Item, s: Surface) -> Item {
    let mut c = it.clone();
    c.geom = Geom::Surface(s);
    c.patch = None;
    c
}

/// `joinSurfaces(N, doc, gaps, { dist, all, links })`: `all` is every gap of the report (default: `gaps`), `links` the pairs already joined.
pub fn join_surfaces(doc: &Doc, gaps: &[Gap], dist: f64, all: Option<&[Gap]>, links: &[(String, String)]) -> Result<Joined, String> {
    let all = all.unwrap_or(gaps);
    let items: Vec<&Item> = doc.items.iter().filter(|i| i.is_surface() && !i.hidden).collect();
    let item_of = |id: &str| items.iter().find(|i| i.id == id).copied();
    if items.is_empty() {
        return Ok(Joined::Nothing { skipped: None });
    }
    let limit = items.iter().filter_map(|i| surface_of(i)).map(sf::size).fold(f64::NEG_INFINITY, js::max) * heal::JOIN_SHARE;
    if dist > limit * (1.0 + 1e-9) {
        return Ok(Joined::Limit { limit });
    }
    let mut surf: HashMap<String, Surface> = HashMap::new();
    let get = |surf: &HashMap<String, Surface>, id: &str| -> Option<Surface> {
        surf.get(id).cloned().or_else(|| item_of(id).and_then(surface_of).cloned())
    };
    struct Pair {
        a: String,
        ea: &'static str,
        b: String,
        eb: &'static str,
    }
    let mut pairs: Vec<Pair> = Vec::new();
    let in_solid = |id: &str| so::solid_of(doc, id).is_some();
    let mut skipped = 0usize;
    for g in gaps {
        if g.kind != "gap" || g.widest > dist || item_of(&g.a).is_none() || item_of(&g.b).is_none() || in_solid(&g.a) || in_solid(&g.b) {
            skipped += 1;
            continue;
        }
        let near = js::max(1e-3, g.widest * 0.05);
        let (Some(ia), Some(ib)) = (item_of(&g.a), item_of(&g.b)) else { continue };
        let (ea, eb) = (side_at(ia, &g.where_, near)?, side_at(ib, &g.to, near)?);
        let (Some(ea), Some(eb)) = (ea, eb) else {
            skipped += 1;
            continue;
        };
        if g.a == g.b && ea == eb {
            skipped += 1;
            continue;
        }
        pairs.push(Pair { a: g.a.clone(), ea, b: g.b.clone(), eb });
    }
    if pairs.is_empty() {
        return Ok(Joined::Nothing { skipped: Some(skipped) });
    }
    // the same degree and knots on both sides of every pair (twice: a later pair can refine a side an earlier one used)
    for _pass in 0..2 {
        for q in &pairs {
            if q.a == q.b {
                continue;
            }
            let (Some(sa), Some(sb)) = (get(&surf, &q.a), get(&surf, &q.b)) else { continue };
            let flip = reversed_of(&sa, q.ea, &sb, q.eb)?;
            if let Some((a, b)) = compatible(&sa, q.ea, &sb, q.eb, flip)? {
                surf.insert(q.a.clone(), a);
                surf.insert(q.b.clone(), b);
            }
        }
    }
    // the control points of the paired sides, and every one they meet through a corner, go to their middle
    let mut order: Vec<String> = Vec::new();
    let mut up: HashMap<String, String> = HashMap::new();
    let mut place: HashMap<String, (String, usize, usize)> = HashMap::new();
    fn find(up: &HashMap<String, String>, k: &str) -> String {
        let mut k = k.to_string();
        while let Some(n) = up.get(&k) {
            if *n == k {
                break;
            }
            k = n.clone();
        }
        k
    }
    let mut node = |up: &mut HashMap<String, String>, id: &str, i: usize, j: usize| -> String {
        let k = format!("{id}|{i}|{j}");
        if !up.contains_key(&k) {
            up.insert(k.clone(), k.clone());
            order.push(k.clone());
            place.insert(k.clone(), (id.to_string(), i, j));
        }
        k
    };
    let mut good: Vec<&Pair> = Vec::new();
    for q in &pairs {
        let (Some(sa), Some(sb)) = (get(&surf, &q.a), get(&surf, &q.b)) else { continue };
        let n = side_count(&sa, q.ea);
        if n != side_count(&sb, q.eb) {
            skipped += 1;
            continue;
        }
        let flip = reversed_of(&sa, q.ea, &sb, q.eb)?;
        for k in 0..n {
            let (ia, ja) = side_index(&sa, q.ea, k);
            let (ib, jb) = side_index(&sb, q.eb, if flip { n - 1 - k } else { k });
            let ka = node(&mut up, &q.a, ia, ja);
            let x = find(&up, &ka);
            let kb = node(&mut up, &q.b, ib, jb);
            let y = find(&up, &kb);
            if x != y {
                up.insert(y, x);
            }
        }
        good.push(q);
    }
    if good.is_empty() {
        return Ok(Joined::Nothing { skipped: Some(skipped) });
    }
    let mut group_roots: Vec<String> = Vec::new();
    let mut groups: HashMap<String, Vec<(String, usize, usize)>> = HashMap::new();
    for k in &order {
        let r = find(&up, k);
        if !groups.contains_key(&r) {
            group_roots.push(r.clone());
        }
        if let Some(p) = place.get(k) {
            groups.entry(r).or_default().push(p.clone());
        }
    }
    let mut next: HashMap<String, Surface> = HashMap::new();
    let mut next_order: Vec<String> = Vec::new();
    let mut moved = 0.0;
    for r in &group_roots {
        let Some(g) = groups.get(r) else { continue };
        let (mut mid, mut w) = ([0.0f64; 3], 0.0);
        let count = js::f(g.len());
        for (id, i, j) in g {
            let Some(s) = get(&surf, id) else { continue };
            let Some(p) = s.cvs.get(*i).and_then(|r| r.get(*j)) else { continue };
            for k in 0..3 {
                mid[k] += p[k] / count;
            }
            w += s.w.as_ref().and_then(|w| w.get(*i)).and_then(|r| r.get(*j)).copied().unwrap_or(1.0) / count;
        }
        for (id, i, j) in g {
            if !next.contains_key(id) {
                if let Some(o) = get(&surf, id) {
                    next.insert(id.clone(), o);
                    next_order.push(id.clone());
                }
            }
            let Some(s) = next.get_mut(id) else { continue };
            if let Some(p) = s.cvs.get_mut(*i).and_then(|r| r.get_mut(*j)) {
                moved = js::max(moved, len(sub(*p, mid)));
                *p = mid;
            }
            if let Some(ws) = s.w.as_mut() {
                if let Some(c) = ws.get_mut(*i).and_then(|r| r.get_mut(*j)) {
                    *c = w;
                }
            } else if js::abs(w - 1.0) > 1e-9 {
                let mut ws: Vec<Vec<f64>> = s.cvs.iter().map(|r| r.iter().map(|_| 1.0).collect()).collect();
                if let Some(c) = ws.get_mut(*i).and_then(|r| r.get_mut(*j)) {
                    *c = w;
                }
                s.w = Some(ws);
            }
        }
    }
    let touched = next_order.len();
    let mut out: Doc = doc.clone();
    out.items = Vec::with_capacity(doc.items.len());
    for i in &doc.items {
        match next.get(&i.id) {
            Some(s) => out.items.push(set_surface(i, clean(s)?)),
            None => out.items.push(i.clone()),
        }
    }

    // surfaces that hang together and now close become one solid
    let (mut solids, mut merged) = (0usize, 0usize);
    let free: Vec<String> =
        out.items.iter().filter(|i| i.is_surface() && !i.hidden && so::solid_of(&out, &i.id).is_none()).map(|i| i.id.clone()).collect();
    let mut root: HashMap<String, String> = free.iter().map(|id| (id.clone(), id.clone())).collect();
    fn top(root: &HashMap<String, String>, id: &str) -> String {
        let mut id = id.to_string();
        while let Some(r) = root.get(&id) {
            if *r == id {
                break;
            }
            id = r.clone();
        }
        id
    }
    let joined: Vec<(String, String)> = links.iter().cloned().chain(good.iter().map(|q| (q.a.clone(), q.b.clone()))).collect();
    for (x, y) in &joined {
        if free.contains(x) && free.contains(y) {
            let (tx, ty) = (top(&root, x), top(&root, y));
            root.insert(tx, ty);
        }
    }
    let mut set_roots: Vec<String> = Vec::new();
    let mut sets: HashMap<String, Vec<String>> = HashMap::new();
    for id in &free {
        if good.iter().any(|q| top(&root, &q.a) == top(&root, id)) {
            let t = top(&root, id);
            if !sets.contains_key(&t) {
                set_roots.push(t.clone());
            }
            sets.entry(t).or_default().push(id.clone());
        }
    }
    let mut in_one: HashSet<String> = HashSet::new();
    for r in &set_roots {
        let Some(ids) = sets.get(r) else { continue };
        let faces: Vec<HealItem> = ids
            .iter()
            .filter_map(|id| nd::item(&out, id))
            .filter_map(|i| surface_of(i).map(|s| HealItem::new(s.clone(), i.trim.clone())))
            .collect();
        let healed = heal::heal_faces(&faces, &HealOpts { join: Some(js::min(dist, limit)), ..HealOpts::default() });
        if !healed.ok || !healed.closed || ids.len() < 2 {
            continue;
        }
        if let Ok((d, _, _)) = so::add_solid(&out, ids, &so::AddSolidOpts::default()) {
            out = d;
            solids += 1;
            in_one.extend(ids.iter().cloned());
        }
    }
    // otherwise two surfaces that have nothing else to join become one surface
    let mut uses: HashMap<String, usize> = HashMap::new();
    for g in all {
        let mut ids = vec![g.a.clone()];
        if g.b != g.a {
            ids.push(g.b.clone());
        }
        for id in ids {
            *uses.entry(id).or_insert(0) += 1;
        }
    }
    for (x, y) in links {
        let mut ids = vec![x.clone()];
        if y != x {
            ids.push(y.clone());
        }
        for id in ids {
            *uses.entry(id).or_insert(0) += 1;
        }
    }
    for q in &good {
        let (a, b) = (&q.a, &q.b);
        if a == b
            || in_one.contains(a)
            || in_one.contains(b)
            || uses.get(a).copied().unwrap_or(0) > 1
            || uses.get(b).copied().unwrap_or(0) > 1
        {
            continue;
        }
        let (Some(ia), Some(ib)) = (nd::item(&out, a), nd::item(&out, b)) else { continue };
        if ia.trim.is_some() || ib.trim.is_some() {
            continue;
        }
        let (Some(sa), Some(sb)) = (surface_of(ia), surface_of(ib)) else { continue };
        let Some(done) = merge_two(sa, q.ea, sb, q.eb)? else { continue };
        let cleaned = clean(&done)?;
        let items: Vec<Item> =
            out.items.iter().filter(|i| i.id != *b).map(|i| if i.id == *a { set_surface(i, cleaned.clone()) } else { i.clone() }).collect();
        out.items = items;
        out.links.retain(|l| l.a != *a && l.b != *a && l.a != *b && l.b != *b);
        merged += 1;
    }
    Ok(Joined::Done { doc: Box::new(out), moved, solids, merged, skipped, surfaces: touched })
}
