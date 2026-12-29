//! sldprt/shape.js (0.17.0) — the bodies of a transmit file as triangles: the parts that stand alone, on the transmit model as
//! plain JSON nodes ([`Xt`], the shape `sldprt/xt.js` reads a file into: `nodes` keyed by node number). `knotVector`,
//! `polySearch`, `polyIndex`, `inMillimeters`, `modelSize`, `exactSurf`, `closer` and `seamStarts` (the last two on a surface
//! given as a [`SurfaceFns`]).
//!
//! Not here (blocked on `step/geom.js` and `step/tess.js` (cc-step's geometry and tessellator), `sldprt/container.js` and
//! `sldprt/xt.js`, none in the Rust tree): `makeGeometry`, `makeEdges`, `wholeSpun`, `xtBodies`.

use crate::js;
use crate::jv;
use serde_json::{Map, Value};
use std::cell::RefCell;

type V3 = [f64; 3];
const MAX_CHAIN: usize = 400_000;

/// `cc-step`'s `V3.len` / `V3.norm` (a zero vector normalises to +Z).
fn glen(a: V3) -> f64 {
    js::hypot3(a[0], a[1], a[2])
}
fn gnorm(a: V3) -> V3 {
    let l = glen(a);
    if l > 0.0 { [a[0] / l, a[1] / l, a[2] / l] } else { [0.0, 0.0, 1.0] }
}
fn gsub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn gadd(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn gmul(a: V3, s: f64) -> V3 {
    [a[0] * s, a[1] * s, a[2] * s]
}
fn gdot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// The transmit model: `nodes` by node number (insertion order kept).
#[derive(Clone, Debug, Default)]
pub struct Xt {
    pub nodes: Map<String, Value>,
}
impl Xt {
    /// `xt.nodes.get(id)`: only a number finds a node.
    pub fn get(&self, id: Option<&Value>) -> Option<&Value> {
        let n = id.and_then(Value::as_f64)?;
        self.nodes.get(&js::num_str(n))
    }
}
fn p3(v: Option<&Value>) -> Option<V3> {
    let a = v?.as_array()?;
    if a.len() != 3 {
        return None;
    }
    let f = |i: usize| a.get(i).and_then(Value::as_f64).filter(|x| x.is_finite());
    Some([f(0)?, f(1)?, f(2)?])
}
fn num3(v: Option<&Value>) -> V3 {
    let a = jv::arr(v);
    let f = |i: usize| a.get(i).and_then(Value::as_f64).unwrap_or(f64::NAN);
    [f(0), f(1), f(2)]
}

/// `chain(xt, first, next, limit)`: a singly linked chain of nodes, safe against loops.
pub fn chain<'a>(xt: &'a Xt, first: Option<&Value>, next: &str, limit: usize) -> Vec<&'a Value> {
    let mut out: Vec<&Value> = Vec::new();
    let mut seen: Vec<f64> = Vec::new();
    let mut i: Option<Value> = first.cloned();
    while let Some(iv) = i.as_ref().filter(|x| jv::truthy(Some(x))) {
        let key = iv.as_f64();
        if key.is_some_and(|k| seen.contains(&k)) || out.len() >= limit {
            break;
        }
        let Some(n) = xt.get(Some(iv)) else { break };
        if let Some(k) = key {
            seen.push(k);
        }
        out.push(n);
        i = n.get(next).cloned();
    }
    out
}
/// `chain` with the default limit.
pub fn chain_default<'a>(xt: &'a Xt, first: Option<&Value>, next: &str) -> Vec<&'a Value> {
    chain(xt, first, next, MAX_CHAIN)
}

/// `knotVector(xt, nurbsKnots, nurbsMult, count)`: the knots written out with their multiplicities, or none.
pub fn knot_vector(xt: &Xt, nurbs_knots: &Value, nurbs_mult: &Value, count: f64) -> Option<Vec<f64>> {
    let k = xt.get(Some(nurbs_knots)).and_then(|n| n.get("knots"));
    let m = xt.get(Some(nurbs_mult)).and_then(|n| n.get("mult"));
    if !jv::truthy(k) || !jv::truthy(m) {
        return None;
    }
    let (ka, ma) = (jv::arr(k), jv::arr(m));
    let is_arr = |x: Option<&Value>| x.is_some_and(Value::is_array);
    if (is_arr(k) && (ka.len() as f64) < count) || (is_arr(m) && (ma.len() as f64) < count) {
        return None;
    }
    let mut out: Vec<f64> = Vec::new();
    let mut i = 0.0;
    while i < count {
        let mi = if is_arr(m) { ma.get(i as usize).and_then(Value::as_f64) } else { None };
        let ki = if is_arr(k) { ka.get(i as usize).and_then(Value::as_f64) } else { None };
        let mv = mi.unwrap_or(f64::NAN);
        if !(mv > 0.0) || mv > 64.0 || !ki.is_some_and(f64::is_finite) {
            return None;
        }
        let mut j = 0.0;
        while j < mv {
            out.push(ki.unwrap_or(f64::NAN));
            j += 1.0;
        }
        if out.len() > 100_000 {
            return None;
        }
        i += 1.0;
    }
    Some(out)
}

/// `polySearch(at, [lo, hi], q)`: the parameter on a curve nearest a point: sampling, then a shrinking three-point search.
pub fn poly_search(at: &dyn Fn(f64) -> V3, lo: f64, hi: f64, q: V3) -> f64 {
    let m = 128.0;
    let span = if hi - lo != 0.0 && !(hi - lo).is_nan() { hi - lo } else { 1.0 };
    let mut best = lo;
    let mut bd = f64::INFINITY;
    let mut k = 0.0;
    while k <= m {
        let t = lo + span * k / m;
        let d = glen(gsub(at(t), q));
        if d < bd {
            bd = d;
            best = t;
        }
        k += 1.0;
    }
    let mut step = span / m;
    let mut i = 0;
    while i < 80 && step > 1e-13 * span.abs() {
        let l = js::max(lo, best - step);
        let r = js::min(hi, best + step);
        let dl = glen(gsub(at(l), q));
        let dr = glen(gsub(at(r), q));
        if dl < bd && dl <= dr {
            bd = dl;
            best = l;
        } else if dr < bd {
            bd = dr;
            best = r;
        } else {
            step /= 2.0;
        }
        i += 1;
    }
    best
}

/// A polyline as a smooth curve (`polyIndex`): `at(t)` along it, `nearest(x)`.
pub struct PolyIndex<'a> {
    pub pts: Vec<V3>,
    pub t0: f64,
    pub t1: f64,
    pub period: f64,
    cum: Vec<f64>,
    closed: bool,
    total: f64,
    refine: Option<&'a dyn Fn(V3) -> V3>,
}
/// What `nearest` answers.
#[derive(Clone, Copy, Debug)]
pub struct Near {
    pub t: f64,
    pub p: V3,
    pub d: f64,
}
/// `polyIndex(pts, refine)`; None for fewer than two points (the JS fails there).
pub fn poly_index<'a>(pts: &[V3], refine: Option<&'a dyn Fn(V3) -> V3>) -> Option<PolyIndex<'a>> {
    if pts.len() < 2 {
        return None;
    }
    let mut cum = vec![0.0];
    for i in 1..pts.len() {
        cum.push(cum[i - 1] + glen(gsub(pts[i], pts[i - 1])));
    }
    let last = cum[cum.len() - 1];
    let total = if last != 0.0 && !last.is_nan() { last } else { 1.0 };
    let closed = glen(gsub(pts[0], pts[pts.len() - 1])) <= 1e-9 * total;
    Some(PolyIndex { pts: pts.to_vec(), t0: 0.0, t1: total, period: if closed { total } else { 0.0 }, cum, closed, total, refine })
}
impl PolyIndex<'_> {
    fn smooth(&self, t: f64, pull: bool) -> V3 {
        let pts = &self.pts;
        let t = if self.closed { ((t % self.total) + self.total) % self.total } else { t };
        let i: usize = if t <= 0.0 {
            1
        } else if t >= self.total {
            pts.len() - 1
        } else {
            let (mut lo, mut hi) = (0usize, pts.len() - 1);
            while hi - lo > 1 {
                let m = (lo + hi) >> 1;
                if self.cum[m] <= t {
                    lo = m;
                } else {
                    hi = m;
                }
            }
            hi
        };
        let a = pts[i - 1];
        let b = pts[i];
        let d = self.cum[i] - self.cum[i - 1];
        let f = if d > 0.0 { (t - self.cum[i - 1]) / d } else { 0.0 };
        let p = if i >= 2 {
            pts[i - 2]
        } else if self.closed {
            pts[pts.len() - 2]
        } else {
            gsub(gmul(a, 2.0), b)
        };
        let q = if i + 1 < pts.len() {
            pts[i + 1]
        } else if self.closed {
            pts[1]
        } else {
            gsub(gmul(b, 2.0), a)
        };
        if !(f > 0.0 && f < 1.0) {
            return gadd(a, gmul(gsub(b, a), f));
        }
        let f2 = f * f;
        let f3 = f2 * f;
        let mut out = [0.0; 3];
        for k in 0..3 {
            out[k] = 0.5
                * (2.0 * a[k]
                    + (b[k] - p[k]) * f
                    + (2.0 * p[k] - 5.0 * a[k] + 4.0 * b[k] - q[k]) * f2
                    + (3.0 * a[k] - p[k] - 3.0 * b[k] + q[k]) * f3);
        }
        match (pull, self.refine) {
            (true, Some(r)) => r(out),
            _ => out,
        }
    }
    /// `at(t)`.
    pub fn at(&self, t: f64) -> V3 {
        self.smooth(t, true)
    }
    /// `nearest(x)`.
    pub fn nearest(&self, x: V3) -> Near {
        let pts = &self.pts;
        let mut bt = 0.0;
        let mut bd = f64::INFINITY;
        let mut bi = 1usize;
        for i in 1..pts.len() {
            let a = pts[i - 1];
            let d = gsub(pts[i], a);
            let l2 = gdot(d, d);
            let mut f = if l2 > 0.0 { gdot(gsub(x, a), d) / l2 } else { 0.0 };
            if i > 1 || self.closed {
                f = js::max(0.0, f);
            }
            if i < pts.len() - 1 || self.closed {
                f = js::min(1.0, f);
            }
            let e = glen(gsub(gadd(a, gmul(d, f)), x));
            if e < bd {
                bd = e;
                bi = i;
                bt = self.cum[i - 1] + f * (self.cum[i] - self.cum[i - 1]);
            }
        }
        let mut step = js::max((self.cum[bi] - self.cum[bi - 1]) / 2.0, self.total * 1e-9);
        let mut best = bt;
        let mut d0 = glen(gsub(self.smooth(best, false), x));
        let mut it = 0;
        while it < 40 && step > self.total * 1e-9 {
            let l = self.smooth(best - step, false);
            let r = self.smooth(best + step, false);
            let dl = glen(gsub(l, x));
            let dr = glen(gsub(r, x));
            if dl < d0 && dl <= dr {
                best -= step;
                d0 = dl;
            } else if dr < d0 {
                best += step;
                d0 = dr;
            } else {
                step /= 2.0;
            }
            it += 1;
        }
        Near { t: best, p: self.at(best), d: d0 }
    }
}

fn times(p: &Value, k: f64) -> Value {
    match p {
        Value::Array(a) => Value::Array(a.iter().map(|x| if x.is_null() { Value::Null } else { jv::num(js_times(x, k)) }).collect()),
        Value::Null => Value::Null,
        other => jv::num(js_times(other, k)),
    }
}
/// `x * k` for a JSON value (a number, else NaN or the string's number).
fn js_times(x: &Value, k: f64) -> f64 {
    match x {
        Value::Number(n) => n.as_f64().unwrap_or(f64::NAN) * k,
        Value::String(s) => js::str_num(s) * k,
        Value::Bool(b) => f64::from(u8::from(*b)) * k,
        Value::Null => 0.0,
        _ => f64::NAN,
    }
}
/// `inMillimeters(xt, k)`: a copy of the model with every length multiplied by `k`.
pub fn in_millimeters(xt: &Xt, k: f64) -> Xt {
    let fields = |name: &str| -> Option<&'static [&'static str]> {
        Some(match name {
            "POINT" | "LINE" | "PLANE" => &["pvec"],
            "CIRCLE" => &["centre", "radius"],
            "ELLIPSE" => &["centre", "major_radius", "minor_radius"],
            "CYLINDER" | "CONE" => &["pvec", "radius"],
            "SPHERE" => &["centre", "radius"],
            "TORUS" => &["centre", "major_radius", "minor_radius"],
            "OFFSET_SURF" => &["offset"],
            "SPUN_SURF" => &["base"],
            "BLENDED_EDGE" => &["range"],
            "TRIMMED_CURVE" => &["point_1", "point_2"],
            "VERTEX" | "EDGE" => &["tolerance"],
            _ => return None,
        })
    };
    let mut nodes: Map<String, Value> = Map::new();
    for n in xt.nodes.values() {
        let name = jv::as_str(n.get("name")).unwrap_or("");
        let mut m = n.clone();
        if let Some(f) = fields(name) {
            for key in f {
                if let Some(x) = n.get(*key) {
                    jv::set(&mut m, key, times(x, k));
                }
            }
        } else if name == "CHART" || name == "LIMIT" {
            let hv: Vec<Value> = jv::arr(n.get("hvec")).iter().map(|x| times(x, k)).collect();
            jv::set(&mut m, "hvec", Value::Array(hv));
        }
        let id = m.get("i").map(|v| match v.as_f64() {
            Some(x) => js::num_str(x),
            None => "undefined".to_string(),
        });
        nodes.insert(id.unwrap_or_else(|| "undefined".to_string()), m);
    }
    let mut parametric: Vec<(String, Vec<f64>)> = Vec::new();
    for n in xt.nodes.values() {
        if jv::is_str(n.get("name"), "SP_CURVE") {
            let on = xt.get(n.get("surface")).and_then(|s| jv::as_str(s.get("name")));
            let at: Vec<f64> = match on {
                Some("PLANE") => vec![0.0, 1.0],
                Some("CYLINDER") | Some("CONE") => vec![1.0],
                _ => vec![],
            };
            let key = n.get("b_curve").and_then(Value::as_f64).map(js::num_str).unwrap_or_default();
            parametric.retain(|(k2, _)| *k2 != key);
            parametric.push((key, at));
        }
    }
    let mut listed: Vec<(String, f64, Vec<f64>)> = Vec::new();
    for n in xt.nodes.values() {
        if !(jv::is_str(n.get("name"), "B_CURVE") || jv::is_str(n.get("name"), "B_SURFACE")) {
            continue;
        }
        let Some(u) = xt.get(n.get("nurbs")) else { continue };
        let dim = jv::as_num(u.get("vertex_dim")).unwrap_or(f64::NAN);
        let me = n.get("i").and_then(Value::as_f64).map(js::num_str).unwrap_or_default();
        let at: Vec<f64> = match parametric.iter().find(|(k2, _)| *k2 == me) {
            Some((_, a)) => a.clone(),
            None => {
                let upto = if jv::truthy(u.get("rational")) { dim - 1.0 } else { dim };
                let cap = if upto.is_nan() {
                    0.0
                } else if upto < 0.0 {
                    (3.0 + upto).max(0.0)
                } else {
                    upto.min(3.0)
                };
                (0..cap as usize).map(|x| x as f64).collect()
            }
        };
        let id = u.get("bspline_vertices").and_then(Value::as_f64).map(js::num_str).unwrap_or_default();
        listed.retain(|(k2, _, _)| *k2 != id);
        listed.push((id, dim, at));
    }
    for (id, dim, at) in listed {
        let Some(n) = nodes.get(&id) else { continue };
        if !jv::truthy(n.get("vertices")) || !(dim > 0.0) {
            continue;
        }
        let verts: Vec<Value> = jv::arr(n.get("vertices"))
            .iter()
            .enumerate()
            .map(|(j, x)| if at.contains(&((j as f64) % dim)) { jv::num(js_times(x, k)) } else { x.clone() })
            .collect();
        let mut m = n.clone();
        jv::set(&mut m, "vertices", Value::Array(verts));
        nodes.insert(id, m);
    }
    Xt { nodes }
}

/// `vertexPoint(xt, id)`: a vertex's point, or none.
pub fn vertex_point(xt: &Xt, id: Option<&Value>) -> Option<V3> {
    if !jv::truthy(id) {
        return None;
    }
    let v = xt.get(id)?;
    p3(xt.get(v.get("point")).and_then(|n| n.get("pvec")))
}

/// `modelSize(xt)`: the box of the model's vertices and circles: what the tolerance is measured against.
pub fn model_size(xt: &Xt) -> f64 {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    let mut n = 0usize;
    let mut see = |p: V3| {
        n += 1;
        for k in 0..3 {
            if p[k] < lo[k] {
                lo[k] = p[k];
            }
            if p[k] > hi[k] {
                hi[k] = p[k];
            }
        }
    };
    for node in xt.nodes.values() {
        let name = jv::as_str(node.get("name"));
        if name == Some("VERTEX") {
            if let Some(p) = vertex_point(xt, node.get("i")) {
                see(p);
            }
        }
        if name == Some("EDGE") && jv::truthy(node.get("curve")) {
            if let Some(c) = xt.get(node.get("curve")) {
                if jv::is_str(c.get("name"), "CIRCLE") {
                    let r = jv::as_num(c.get("radius")).unwrap_or(f64::NAN);
                    for k in 0..3 {
                        for s in [r, -r] {
                            let mut p = num3(c.get("centre"));
                            p[k] += s;
                            see(p);
                        }
                    }
                }
            }
        }
        if name == Some("SPHERE") {
            let r = jv::as_num(node.get("radius")).unwrap_or(f64::NAN);
            for k in 0..3 {
                for s in [r, -r] {
                    let mut p = num3(node.get("centre"));
                    p[k] += s;
                    see(p);
                }
            }
        }
    }
    let size = if n > 1 { js::hypot3(hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]) } else { 0.0 };
    if size > 0.0 && size < 1e9 { size } else { 100.0 }
}

/// `exactSurf(n, k)`: a face's elementary surface as plain numbers (what PartCraft keeps with an imported body), or none.
pub fn exact_surf(n: Option<&Value>, k: f64) -> Option<Value> {
    let n = n.filter(|x| jv::truthy(Some(x)))?;
    let pm = |p: V3| -> Value { jv::pt3(gmul(p, k)) };
    let f = |key: &str| jv::as_num(n.get(key)).unwrap_or(f64::NAN);
    let name = jv::as_str(n.get("name"));
    let mut put = |pairs: Vec<(&str, Value)>| Some(jv::obj(pairs));
    match name {
        Some("PLANE") => put(vec![("type", "plane".into()), ("n", jv::pt3(gnorm(num3(n.get("normal"))))), ("o", pm(num3(n.get("pvec"))))]),
        Some("CYLINDER") if f("radius") > 0.0 => put(vec![
            ("type", "cylinder".into()),
            ("o", pm(num3(n.get("pvec")))),
            ("d", jv::pt3(gnorm(num3(n.get("axis"))))),
            ("r", jv::num(f("radius") * k)),
        ]),
        Some("SPHERE") if f("radius") > 0.0 => {
            put(vec![("type", "sphere".into()), ("c", pm(num3(n.get("centre")))), ("r", jv::num(f("radius") * k))])
        }
        Some("TORUS") if f("major_radius") > 0.0 && f("minor_radius") > 0.0 => put(vec![
            ("type", "torus".into()),
            ("c", pm(num3(n.get("centre")))),
            ("d", jv::pt3(gnorm(num3(n.get("axis"))))),
            ("R", jv::num(f("major_radius") * k)),
            ("r", jv::num(f("minor_radius") * k)),
        ]),
        Some("CONE") if f("cos_half_angle").abs() > 1e-9 => {
            let g = f("sin_half_angle") / f("cos_half_angle");
            if !(g.abs() > 1e-12) {
                return None;
            }
            let z = gnorm(num3(n.get("axis")));
            let apex = gadd(num3(n.get("pvec")), gmul(z, -f("radius") / g));
            put(vec![
                ("type", "cone".into()),
                ("o", pm(apex)),
                ("d", jv::pt3(if g > 0.0 { z } else { gmul(z, -1.0) })),
                ("k", jv::num(g.abs())),
            ])
        }
        _ => None,
    }
}

/// What `closer` and `seamStarts` need of a surface (the JS passes an object with these closures and ranges).
pub trait SurfaceFns {
    fn at(&self, u: f64, v: f64) -> V3;
    /// `S.project(q, from)`: (u, v) of the point nearest `q`, started from `from` when given.
    fn project(&self, q: V3, from: Option<[f64; 2]>) -> [f64; 2];
    fn ru(&self) -> [f64; 2];
    fn rv(&self) -> [f64; 2];
    fn period_u(&self) -> f64;
}
/// `closer(S, nu, nv, inTime)`: the surface with a projection that falls back on a coarse sampling of the surface.
pub struct Closer<'a> {
    s: &'a dyn SurfaceFns,
    a: f64,
    b: f64,
    grid: RefCell<Option<Vec<(f64, f64, V3)>>>,
    last: RefCell<Option<[f64; 2]>>,
}
pub fn closer(s: &dyn SurfaceFns, nu: f64, nv: f64) -> Closer<'_> {
    let max = 60000.0;
    let mut a = js::max(24.0, 4.0 * nu);
    let mut b = js::max(24.0, 4.0 * nv);
    if a * b > max {
        let k = (max / (a * b)).sqrt();
        a = js::max(12.0, (a * k).floor());
        b = js::max(12.0, (b * k).floor());
    }
    Closer { s, a, b, grid: RefCell::new(None), last: RefCell::new(None) }
}
impl Closer<'_> {
    fn off(&self, uv: [f64; 2], q: V3) -> f64 {
        glen(gsub(self.s.at(uv[0], uv[1]), q))
    }
    /// `project(q, hint)`; `in_time` is the deadline check the JS calls first (an Err is what it throws).
    pub fn project(&self, q: V3, hint: Option<[f64; 2]>, in_time: &dyn Fn() -> Result<(), String>) -> Result<Option<[f64; 2]>, String> {
        in_time()?;
        let last = *self.last.borrow();
        for from in [hint, last].into_iter().flatten() {
            let r = self.s.project(q, Some(from));
            if self.off(r, q) < 1e-3 {
                *self.last.borrow_mut() = Some(r);
                return Ok(Some(r));
            }
        }
        if self.grid.borrow().is_none() {
            let (ru, rv) = (self.s.ru(), self.s.rv());
            let mut g = Vec::new();
            let mut i = 0.0;
            while i <= self.a {
                let mut j = 0.0;
                while j <= self.b {
                    let u = ru[0] + (ru[1] - ru[0]) * i / self.a;
                    let v = rv[0] + (rv[1] - rv[0]) * j / self.b;
                    g.push((u, v, self.s.at(u, v)));
                    j += 1.0;
                }
                i += 1.0;
            }
            *self.grid.borrow_mut() = Some(g);
        }
        let mut best: Vec<(f64, f64, f64)> = Vec::new();
        if let Some(g) = self.grid.borrow().as_ref() {
            for s in g {
                let d = (s.2[0] - q[0]).powi(2) + (s.2[1] - q[1]).powi(2) + (s.2[2] - q[2]).powi(2);
                if best.len() < 3 || d < best[2].0 {
                    best.push((d, s.0, s.1));
                    best.sort_by(|x, y| (x.0 - y.0).partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal));
                    if best.len() > 3 {
                        best.pop();
                    }
                }
            }
        }
        let mut uv: Option<[f64; 2]> = None;
        let mut od = f64::INFINITY;
        for (_, u, v) in best {
            let r = self.s.project(q, Some([u, v]));
            let d = self.off(r, q);
            if d < od {
                od = d;
                uv = Some(r);
            }
            if od < 1e-6 {
                break;
            }
        }
        *self.last.borrow_mut() = uv;
        Ok(uv)
    }
}

/// One boundary loop for `seamStarts`: its points and the second-seam mark (`l.seam2`; none = undefined).
#[derive(Clone, Debug)]
pub struct SeamLoop {
    pub seam2: Option<f64>,
    pub pts: Vec<V3>,
}
/// `seamStarts(S, loops)`: two boundaries that each run all the way round are turned to start where each comes nearest the other.
pub fn seam_starts(s: &dyn SurfaceFns, loops: &mut [SeamLoop]) {
    let period = s.period_u();
    struct Round {
        li: usize,
        v: Vec<f64>,
    }
    let mut round: Vec<Round> = Vec::new();
    for (li, l) in loops.iter().enumerate() {
        if l.seam2.is_some_and(|x| x >= 0.0) || l.pts.len() < 4 {
            continue;
        }
        let uv: Vec<[f64; 2]> = l.pts.iter().map(|&p| s.project(p, None)).collect();
        let mut total = 0.0;
        for i in 0..uv.len() {
            let d = uv[(i + 1) % uv.len()][0] - uv[i][0];
            total += d - js::round(d / period) * period;
        }
        if js::round(total / period).abs() == 1.0 {
            round.push(Round { li, v: uv.iter().map(|q| q[1]).collect() });
        }
    }
    if round.len() != 2 {
        return;
    }
    let mean = |r: &Round| r.v.iter().fold(0.0, |a, b| a + b) / r.v.len() as f64;
    for (me_i, ot_i) in [(0usize, 1usize), (1, 0)] {
        let up = mean(&round[ot_i]) > mean(&round[me_i]);
        let me = &round[me_i];
        let mx = js::max_of(me.v.iter().copied());
        let mn = js::min_of(me.v.iter().copied());
        let edge = if up { mx } else { mn };
        let n = me.v.len();
        let span = mx - mn;
        let near = |i: usize| (me.v[i] - edge).abs() <= js::max(span * 1e-3, 1e-9);
        let mut best: i64 = -1;
        let mut length = 0usize;
        for i in 0..n {
            if !near(i) || near((i + n - 1) % n) {
                continue;
            }
            let mut k = 1usize;
            while k < n && near((i + k) % n) {
                k += 1;
            }
            if k > length {
                length = k;
                best = ((i + (k >> 1)) % n) as i64;
            }
        }
        if best > 0 {
            let l = &mut loops[round[me_i].li];
            let b = best as usize;
            let mut np: Vec<V3> = l.pts[b..].to_vec();
            np.extend_from_slice(&l.pts[..b]);
            l.pts = np;
        }
    }
}
