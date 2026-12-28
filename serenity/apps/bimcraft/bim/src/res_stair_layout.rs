//! res-stair.js (BimCraft 0.17.0), the layout half as pure logic over JSON: `stairLayout(spec)` for every kind (straight, L, U with a
//! landing or with winders, winder, spiral, curved), the folded / cantilevered / stringer solids (`builtSolids`, `frontEdge`), the
//! raise of a layout by a ground foot's base offset, and the foot search `findStairFoot`. A spec and a layout are the JSON objects
//! the JavaScript uses. The model reads and writes (`readStairs`, `writeStair`, `changeStairIn`, ...) are not here: they need the
//! ModelWriter.

#![allow(clippy::arithmetic_side_effects, clippy::indexing_slicing, clippy::too_many_arguments, clippy::type_complexity)]

use serde_json::{Map, Value as J, json};

use crate::draw::rooms::plan_loops_snap;
use crate::js::{self, round};
use crate::jsv::{get, jnum, jstr, num, truthy};

type P2 = [f64; 2];
const IN: f64 = 25.4;
pub const STRINGER_DEPTH: f64 = 250.0;
pub const TREAD_BOARD: f64 = 40.0;
pub const RISER_BOARD: f64 = 20.0;
pub const WINDER_NARROW: f64 = 6.0 * IN;
pub const WINDER_WALK: f64 = 12.0 * IN;
const SPIRAL_RISER_MAX: f64 = 9.5 * IN;
const SPIRAL_TREAD_MIN: f64 = 6.75 * IN;
const SPIRAL_WIDTH_MIN: f64 = 26.0 * IN;
const SPIRAL_WALK: f64 = 12.0 * IN;
const SPIRAL_RAIL_MIN: f64 = 34.0 * IN;
const SPIRAL_RAIL_MAX: f64 = 38.0 * IN;
const SPIRAL_POST: f64 = 4.5 * IN;
const RISER_LEAST: f64 = 100.0;
const BUILT_AS: [&str; 4] = ["solid", "folded", "cantilever", "stringers"];

/// The limits in force (`stairLimits()`): a limit of None is not checked.
#[derive(Debug, Clone, PartialEq)]
pub struct Limits {
    pub riser_max: Option<f64>,
    pub tread_min: Option<f64>,
    pub width_min: Option<f64>,
    pub headroom: Option<f64>,
    pub rail_min: Option<f64>,
    pub rail_max: Option<f64>,
}
impl Limits {
    /// `STAIR_LIMITS`.
    pub fn standard() -> Limits {
        Limits {
            riser_max: Some(7.75 * IN),
            tread_min: Some(10.0 * IN),
            width_min: Some(36.0 * IN),
            headroom: Some(80.0 * IN),
            rail_min: Some(34.0 * IN),
            rail_max: Some(38.0 * IN),
        }
    }
    /// `useStairLimits(limits)`: a missing limit is not checked; None = the standard.
    pub fn use_limits(limits: Option<&J>) -> Limits {
        let Some(l) = limits.filter(|v| truthy(Some(v))) else { return Limits::standard() };
        let f = |k: &str| get(l, k).filter(|v| !v.is_null()).map(|v| num(Some(v)));
        Limits {
            riser_max: f("riserMax"),
            tread_min: f("treadMin"),
            width_min: f("widthMin"),
            headroom: f("headroom"),
            rail_min: f("railMin"),
            rail_max: f("railMax"),
        }
    }
    pub fn to_json(&self) -> J {
        let o = |v: Option<f64>| v.map_or(J::Null, jnum);
        json!({ "riserMax": o(self.riser_max), "treadMin": o(self.tread_min), "widthMin": o(self.width_min), "headroom": o(self.headroom), "railMin": o(self.rail_min), "railMax": o(self.rail_max) })
    }
}
/// `STAIR_DEFAULTS`.
pub fn stair_defaults() -> Map<String, J> {
    let v = json!({ "kind": "straight", "turn": "left", "width": 36.0 * IN, "riserMax": 7.75 * IN, "tread": 10.0 * IN, "split": 0.5, "gap": 2.0 * IN, "railings": "both", "railHeight": 36.0 * IN,
        "well": true, "top": "level", "rise": 0, "built": "solid", "plate": 0, "wallSide": "left", "embed": 100, "sdepth": 0, "open": false, "uturn": "landing" });
    v.as_object().cloned().unwrap_or_default()
}
fn spiral_defaults() -> Map<String, J> {
    let v = json!({ "riserMax": SPIRAL_RISER_MAX, "tread": 7.5 * IN, "width": 30.0 * IN, "post": SPIRAL_POST });
    v.as_object().cloned().unwrap_or_default()
}

fn jp(p: P2) -> J {
    json!([jnum(p[0]), jnum(p[1])])
}
fn jpoly(p: &[P2]) -> J {
    J::Array(p.iter().map(|q| jp(*q)).collect())
}
fn jp3(p: [f64; 3]) -> J {
    json!([jnum(p[0]), jnum(p[1]), jnum(p[2])])
}
fn pt(v: Option<&J>) -> P2 {
    let a = v.and_then(J::as_array).map_or(&[][..], Vec::as_slice);
    [num(a.first()), num(a.get(1))]
}
fn poly_of(v: Option<&J>) -> Vec<P2> {
    v.and_then(J::as_array).map(|a| a.iter().map(|q| pt(Some(q))).collect()).unwrap_or_default()
}
fn ring_area(r: &[P2]) -> f64 {
    let mut s = 0.0;
    for i in 0..r.len() {
        let (p, q) = (r[i], r[(i + 1) % r.len()]);
        s += p[0] * q[1] - p[1] * q[0];
    }
    s / 2.0
}
fn ccw(mut poly: Vec<P2>) -> Vec<P2> {
    if ring_area(&poly) < 0.0 {
        poly.reverse();
    }
    poly
}
/// `for (let i = 0; i < t; i++)`: how many times.
fn upto(t: f64) -> usize {
    if t > 0.0 { t.ceil() as usize } else { 0 }
}
fn sgn(x: f64) -> f64 {
    if x > 0.0 {
        1.0
    } else if x < 0.0 {
        -1.0
    } else {
        x
    }
}

/// `segDist(p, a, b)`.
pub fn seg_dist(p: P2, a: P2, b: P2) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l2 = dx * dx + dy * dy;
    let k = if l2 != 0.0 { js::max(0.0, js::min(1.0, ((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l2)) } else { 0.0 };
    (p[0] - a[0] - k * dx).hypot(p[1] - a[1] - k * dy)
}
/// `meanOf(poly)`.
pub fn mean_of(poly: &[P2]) -> P2 {
    let n = poly.len() as f64;
    [poly.iter().fold(0.0, |q, v| q + v[0]) / n, poly.iter().fold(0.0, |q, v| q + v[1]) / n]
}
/// `frontEdge(poly, prev, foot)`: the edge a step is entered by: `(a, b, n)` (n unit, into the step), None when no edge is 1 mm long.
pub fn front_edge(poly: &[P2], prev: Option<&[P2]>, foot: P2) -> Option<(P2, P2, P2)> {
    let c = mean_of(poly);
    let mut best: Option<(P2, P2, f64, f64)> = None;
    for i in 0..poly.len() {
        let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
        let len = (b[0] - a[0]).hypot(b[1] - a[1]);
        if len < 1.0 {
            continue;
        }
        let m = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
        let score = match prev {
            Some(pv) => {
                let shared = [a, b].iter().all(|v| pv.iter().enumerate().any(|(j, q)| seg_dist(*v, *q, pv[(j + 1) % pv.len()]) < 1.5));
                if shared {
                    1e6 + len
                } else {
                    let pm = mean_of(pv);
                    -(m[0] - pm[0]).hypot(m[1] - pm[1])
                }
            }
            None => -(m[0] - foot[0]).hypot(m[1] - foot[1]),
        };
        if best.is_none_or(|b0| score > b0.3) {
            best = Some((a, b, len, score));
        }
    }
    let (a, b, len, _) = best?;
    let e = [(b[0] - a[0]) / len, (b[1] - a[1]) / len];
    let mut n = [-e[1], e[0]];
    let m = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
    if (c[0] - m[0]) * n[0] + (c[1] - m[1]) * n[1] < 0.0 {
        n = [-n[0], -n[1]];
    }
    Some((a, b, n))
}

fn tread_j(poly: Vec<P2>, z: f64, i: f64) -> Map<String, J> {
    let mut m = Map::new();
    m.insert("poly".into(), jpoly(&poly));
    m.insert("z".into(), jnum(z));
    m.insert("i".into(), jnum(i));
    m
}
fn flight_j(treads: Vec<Map<String, J>>, risers: f64, n: f64, extra: Vec<(&str, J)>) -> J {
    let mut m = Map::new();
    m.insert("kind".into(), jstr("flight"));
    m.insert("treads".into(), J::Array(treads.into_iter().map(J::Object).collect()));
    m.insert("risers".into(), jnum(risers));
    m.insert("n".into(), jnum(n));
    for (k, v) in extra {
        m.insert(k.to_string(), v);
    }
    J::Object(m)
}

/// The merged settings `{ ...STAIR_DEFAULTS, ...(spiral ? SPIRAL_DEFAULTS : {}), ...spec0 }`.
struct S {
    m: Map<String, J>,
}
impl S {
    fn new(spec0: &J) -> S {
        let mut m = stair_defaults();
        if get(spec0, "kind").and_then(J::as_str) == Some("spiral") {
            m.extend(spiral_defaults());
        }
        if let Some(o) = spec0.as_object() {
            for (k, v) in o {
                m.insert(k.clone(), v.clone());
            }
        }
        S { m }
    }
    fn n(&self, k: &str) -> f64 {
        num(self.m.get(k))
    }
    fn s(&self, k: &str) -> &str {
        self.m.get(k).and_then(J::as_str).unwrap_or("")
    }
    fn is(&self, k: &str, v: &str) -> bool {
        self.m.get(k).and_then(J::as_str) == Some(v)
    }
    fn t(&self, k: &str) -> bool {
        truthy(self.m.get(k))
    }
}

struct Ctx {
    start: P2,
    u: P2,
    nl: P2,
}
impl Ctx {
    fn p(&self, si: f64, ti: f64) -> P2 {
        [self.start[0] + self.u[0] * si + self.nl[0] * ti, self.start[1] + self.u[1] * si + self.nl[1] * ti]
    }
    fn rect(&self, s0: f64, s1: f64, t0: f64, t1: f64) -> Vec<P2> {
        vec![self.p(s0, t0), self.p(s1, t0), self.p(s1, t1), self.p(s0, t1)]
    }
}
fn side_j(v: &[[f64; 3]]) -> J {
    J::Array(v.iter().map(|q| jp3(*q)).collect())
}
fn p3(p: P2, z: f64) -> [f64; 3] {
    [p[0], p[1], z]
}

fn checks_of(s: &S, lim: &Limits, r: f64, d: f64, w: f64) -> Map<String, J> {
    let rail_ok = s.is("railings", "none")
        || (lim.rail_min.is_none_or(|m| s.n("railHeight") >= m - 1e-6) && lim.rail_max.is_none_or(|m| s.n("railHeight") <= m + 1e-6));
    let mut c = Map::new();
    c.insert("riser".into(), J::Bool(r <= s.n("riserMax") + 1e-6 && lim.riser_max.is_none_or(|m| r <= m + 1e-6)));
    c.insert("tread".into(), J::Bool(lim.tread_min.is_none_or(|m| d >= m - 1e-6)));
    c.insert("width".into(), J::Bool(lim.width_min.is_none_or(|m| w >= m - 1e-6)));
    c.insert("rail".into(), J::Bool(rail_ok));
    c
}

/// `stairLayout(spec)`: the layout (`{ n, riser, tread, treads, run, pieces, outline, sides, walk, checks, spec, ... }`) or
/// `{ error, n, riser, tread }`. Err is a JS TypeError (an input the JS throws on).
pub fn stair_layout(spec0: &J, lim: &Limits) -> Result<J, String> {
    // the JS reads `spec.start[0]` at once
    if get(spec0, "start").and_then(J::as_array).is_none() {
        return Err("TypeError: start".into());
    }
    let mut l = stair_layout_base(spec0, lim);
    let is_err = get(&l, "error").is_some();
    let kind0 = get(spec0, "kind").and_then(J::as_str);
    let built = if kind0 == Some("spiral") || is_err {
        "solid"
    } else {
        get(spec0, "built").and_then(J::as_str).filter(|b| BUILT_AS.contains(b)).unwrap_or("solid")
    };
    if built != "solid" {
        let b = built_solids(&mut l, built, spec0)?;
        if let Some(m) = l.as_object_mut() {
            m.insert("built".into(), b);
        }
    }
    if !is_err && truthy(get(spec0, "baseOffset")) {
        raise_layout(&mut l, num(get(spec0, "baseOffset")));
    }
    Ok(l)
}
/// `raiseLayout(L, dz)`: every height of a layout moved by `dz`.
pub fn raise_layout(l: &mut J, dz: f64) {
    let Some(m) = l.as_object_mut() else { return };
    if let Some(J::Array(pieces)) = m.get_mut("pieces") {
        for pc in pieces {
            let kind = get(pc, "kind").and_then(J::as_str).unwrap_or("").to_string();
            let Some(o) = pc.as_object_mut() else { continue };
            if kind == "post" {
                for k in ["z0", "z1"] {
                    let v = num(o.get(k)) + dz;
                    o.insert(k.into(), jnum(v));
                }
                continue;
            }
            let bump = |e: &mut Map<String, J>| {
                let z = num(e.get("z")) + dz;
                e.insert("z".into(), jnum(z));
                if let Some(J::Array(sol)) = e.get_mut("solids") {
                    for b in sol {
                        if let Some(bo) = b.as_object_mut() {
                            let z0 = num(bo.get("z0")) + dz;
                            bo.insert("z0".into(), jnum(z0));
                        }
                    }
                }
            };
            if kind == "landing" {
                bump(o);
            } else if let Some(J::Array(tr)) = o.get_mut("treads") {
                for t in tr {
                    if let Some(to) = t.as_object_mut() {
                        bump(to);
                    }
                }
            }
        }
    }
    if let Some(J::Array(sides)) = m.get_mut("sides") {
        for side in sides {
            if let J::Array(pts) = side {
                for q in pts {
                    if let J::Array(c) = q {
                        let z = num(c.get(2)) + dz;
                        if c.len() > 2 {
                            c[2] = jnum(z);
                        }
                    }
                }
            }
        }
    }
    m.insert("base".into(), jnum(dz));
}

struct Build {
    pieces: Vec<J>,
    sides: Vec<J>,
    walk: Vec<P2>,
}

fn stair_layout_base(spec0: &J, lim: &Limits) -> J {
    let s = S::new(spec0);
    let (h, w, d) = (if s.m.contains_key("height") { s.n("height") } else { f64::NAN }, s.n("width"), s.n("tread"));
    let mr = if s.t("minRisers") { s.n("minRisers") } else { 0.0 };
    let n = js::max(js::max(2.0, (h / s.n("riserMax") - 1e-9).ceil()), mr);
    let r = h / n;
    let big_t = n - 1.0;
    let a0 = (if s.t("angle") { s.n("angle") } else { 0.0 }) * std::f64::consts::PI / 180.0;
    let u = [a0.cos(), a0.sin()];
    let start = pt(s.m.get("start"));
    let cx = Ctx { start, u, nl: [-u[1], u[0]] };
    let t_side = if s.is("turn", "right") { -1.0 } else { 1.0 };
    let mut b = Build { pieces: vec![], sides: vec![], walk: vec![] };
    let mut checks = checks_of(&s, lim, r, d, w);
    let ins = 2.0 * IN;
    let rail_l = s.is("railings", "both") || s.is("railings", "left");
    let rail_r = s.is("railings", "both") || s.is("railings", "right");
    let nosing = |c: &Ctx, sa: f64, sb: f64, t: f64, za: f64, zb: f64| -> J { side_j(&[p3(c.p(sa, t), za), p3(c.p(sb, t), zb)]) };
    let finish = |b: Build, s: &S, extra: Vec<(&str, J)>, checks: Map<String, J>, run: J, tread: f64, outline: Vec<Vec<P2>>| -> J {
        let mut m = Map::new();
        m.insert("n".into(), jnum(n));
        m.insert("riser".into(), jnum(r));
        m.insert("tread".into(), jnum(tread));
        m.insert("treads".into(), jnum(big_t));
        m.insert("run".into(), run);
        m.insert("pieces".into(), J::Array(b.pieces));
        m.insert("outline".into(), J::Array(outline.iter().map(|o| jpoly(o)).collect()));
        m.insert("sides".into(), J::Array(b.sides));
        m.insert("walk".into(), jpoly(&b.walk));
        m.insert("checks".into(), J::Object(checks));
        m.insert("spec".into(), J::Object(s.m.clone()));
        for (k, v) in extra {
            m.insert(k.to_string(), v);
        }
        J::Object(m)
    };
    if s.is("kind", "curved") {
        return curved_layout(&s, lim, n, r, big_t, w, ins, &mut b, &finish);
    }
    if s.is("kind", "spiral") {
        return spiral_layout(&s, n, r, big_t, d, w, a0, ins, b, &finish);
    }
    let err = |n: f64, r: f64, d: f64| json!({ "error": "res.err.stairshort", "n": jnum(n), "riser": jnum(r), "tread": jnum(d) });
    if s.is("kind", "straight") {
        let mut treads = vec![];
        for i in 0..upto(big_t) {
            let fi = i as f64;
            treads.push(tread_j(ccw(cx.rect(fi * d, (fi + 1.0) * d, -w / 2.0, w / 2.0)), (fi + 1.0) * r, fi));
        }
        b.pieces.push(flight_j(treads, n, big_t, vec![]));
        if rail_l {
            b.sides.push(nosing(&cx, 0.0, (big_t - 1.0) * d + d, w / 2.0 - ins, r, big_t * r + r));
        }
        if rail_r {
            b.sides.push(nosing(&cx, 0.0, (big_t - 1.0) * d + d, -w / 2.0 + ins, r, big_t * r + r));
        }
        b.walk.push(cx.p(0.0, 0.0));
        b.walk.push(cx.p(big_t * d, 0.0));
    } else {
        let uw = s.is("kind", "u") && s.is("uturn", "winders");
        let turn_treads = if uw {
            6.0
        } else if s.is("kind", "winder") {
            3.0
        } else {
            1.0
        };
        let keep = s.n("keepAfter");
        let before = if keep > 0.0 {
            big_t - turn_treads - keep
        } else {
            js::max(1.0, js::min(big_t - turn_treads - 1.0, round((big_t - turn_treads) * s.n("split"))))
        };
        if before < 1.0 || before.is_nan() {
            return err(n, r, d);
        }
        let after = big_t - before - turn_treads;
        if after < 1.0 || after.is_nan() {
            return err(n, r, d);
        }
        let s0 = before * d;
        let mut f1 = vec![];
        for i in 0..upto(before) {
            let fi = i as f64;
            f1.push(tread_j(ccw(cx.rect(fi * d, (fi + 1.0) * d, -w / 2.0, w / 2.0)), (fi + 1.0) * r, fi));
        }
        b.pieces.push(flight_j(f1, before + 1.0, before, vec![]));
        let (t_in, t_out) = (t_side * w / 2.0, -t_side * w / 2.0);
        if uw {
            u_winders(&s, &cx, &mut b, before, after, s0, w, d, r, t_side, t_in, ins, rail_l, rail_r);
        } else if s.is("kind", "u") {
            let gap = s.n("gap");
            let wide = 2.0 * w + gap;
            let (t0, t1) = (js::min(t_out, t_out + t_side * wide), js::max(t_out, t_out + t_side * wide));
            let z_l = (before + 1.0) * r;
            b.pieces.push(json!({ "kind": "landing", "poly": jpoly(&ccw(cx.rect(s0, s0 + w, t0, t1))), "z": jnum(z_l) }));
            let c2 = t_side * (w + gap);
            let mut f2 = vec![];
            for j in 0..upto(after) {
                let fj = j as f64;
                f2.push(tread_j(
                    ccw(cx.rect(s0 - (fj + 1.0) * d, s0 - fj * d, c2 - w / 2.0, c2 + w / 2.0)),
                    z_l + (fj + 1.0) * r,
                    before + 1.0 + fj,
                ));
            }
            b.pieces.push(flight_j(f2, after + 1.0, after, vec![]));
            let out1 = t_out - sgn(t_out) * ins;
            let out2 = c2 + t_side * (w / 2.0 - ins);
            let in1 = t_in - sgn(t_in) * ins;
            let in2 = c2 - t_side * (w / 2.0 - ins);
            let z1 = before * r + r;
            let right = s.is("turn", "right");
            let outer = if right { rail_l } else { rail_r };
            let inner = if right { rail_r } else { rail_l };
            if outer {
                b.sides.push(side_j(&[
                    p3(cx.p(0.0, out1), r),
                    p3(cx.p(s0, out1), z1),
                    p3(cx.p(s0 + w - ins, out1), z_l),
                    p3(cx.p(s0 + w - ins, out2), z_l),
                    p3(cx.p(s0, out2), z_l + r),
                    p3(cx.p(s0 - after * d, out2), z_l + (after + 1.0) * r),
                ]));
            }
            if inner {
                b.sides.push(nosing(&cx, 0.0, s0, in1, r, z1));
                b.sides.push(side_j(&[p3(cx.p(s0, in2), z_l + r), p3(cx.p(s0 - after * d, in2), z_l + (after + 1.0) * r)]));
            }
            b.walk.push(cx.p(0.0, 0.0));
            b.walk.push(cx.p(s0 + w / 2.0, 0.0));
            b.walk.push(cx.p(s0 + w / 2.0, c2));
            b.walk.push(cx.p(s0 - after * d, c2));
        } else {
            let z_t = |k: f64| (before + 1.0 + k) * r;
            let is_l = s.is("kind", "l");
            if is_l {
                b.pieces
                    .push(json!({ "kind": "landing", "poly": jpoly(&ccw(cx.rect(s0, s0 + w, -w / 2.0, w / 2.0))), "z": jnum(z_t(0.0)) }));
            } else {
                let c = cx.p(s0, t_in);
                let path = [cx.p(s0, t_out), cx.p(s0 + w, t_out), cx.p(s0 + w, t_in)];
                let at = |len: f64| -> P2 {
                    if len <= w {
                        [path[0][0] + (path[1][0] - path[0][0]) * len / w, path[0][1] + (path[1][1] - path[0][1]) * len / w]
                    } else {
                        [path[1][0] + (path[2][0] - path[1][0]) * (len - w) / w, path[1][1] + (path[2][1] - path[1][1]) * (len - w) / w]
                    }
                };
                let mut wt = vec![];
                for k in 0..3 {
                    let fk = f64::from(k);
                    let (l0, l1) = (2.0 * w * fk / 3.0, 2.0 * w * (fk + 1.0) / 3.0);
                    let mut poly = vec![c, at(l0)];
                    if l0 < w && l1 > w {
                        poly.push(path[1]);
                    }
                    poly.push(at(l1));
                    wt.push(tread_j(ccw(poly), z_t(fk), before + fk));
                }
                b.pieces.push(json!({ "kind": "winders", "treads": wt.into_iter().map(J::Object).collect::<Vec<_>>() }));
            }
            let base = before + turn_treads;
            let mut f2 = vec![];
            for j in 0..upto(after) {
                let fj = j as f64;
                let (t0, t1) = (t_in + t_side * fj * d, t_in + t_side * (fj + 1.0) * d);
                f2.push(tread_j(ccw(cx.rect(s0, s0 + w, js::min(t0, t1), js::max(t0, t1))), (base + 1.0 + fj) * r, base + fj));
            }
            b.pieces.push(flight_j(f2, after + 1.0, after, vec![]));
            let z_end = (base + after) * r + r;
            let z_land = z_t(0.0);
            let right = s.is("turn", "right");
            let outer = if right { rail_l } else { rail_r };
            let inner = if right { rail_r } else { rail_l };
            let s_out = s0 + w - ins;
            let t_o = t_out - sgn(t_out) * ins;
            if outer {
                let z_mid = if is_l { z_land } else { z_t(1.0) };
                b.sides.push(side_j(&[
                    p3(cx.p(0.0, t_o), r),
                    p3(cx.p(s0, t_o), before * r + r),
                    p3(cx.p(s_out, t_o), z_mid),
                    p3(cx.p(s_out, t_in), if is_l { z_land } else { z_t(2.0) }),
                    p3(cx.p(s_out, t_in + t_side * after * d), z_end),
                ]));
            }
            if inner {
                let t_i = t_in - sgn(t_in) * ins;
                let s_i = s0 + ins;
                b.sides.push(side_j(&[
                    p3(cx.p(0.0, t_i), r),
                    p3(cx.p(s0, t_i), before * r + r),
                    p3(cx.p(s_i, t_in), (base + 1.0) * r),
                    p3(cx.p(s_i, t_in + t_side * after * d), z_end),
                ]));
            }
            b.walk.push(cx.p(0.0, 0.0));
            b.walk.push(cx.p(s0 + w / 2.0, 0.0));
            b.walk.push(cx.p(s0 + w / 2.0, t_in + t_side * after * d));
        }
    }
    // the outline: every tread and landing joined
    let mut polys: Vec<Vec<P2>> = vec![];
    for pc in &b.pieces {
        if get(pc, "kind").and_then(J::as_str) == Some("landing") {
            polys.push(poly_of(get(pc, "poly")));
        } else if let Some(J::Array(tr)) = get(pc, "treads") {
            for t in tr {
                polys.push(poly_of(get(t, "poly")));
            }
        }
    }
    let outline: Vec<Vec<P2>> = plan_loops_snap(&polys, 0.5).outlines.into_iter().map(|o| o.poly).collect();
    let run = if s.is("kind", "straight") { jnum(big_t * d) } else { J::Null };
    let wl: Vec<&J> = b.pieces.iter().filter(|pc| get(pc, "kind").and_then(J::as_str) == Some("winders")).collect();
    let winders = if wl.is_empty() { None } else { winder_figures(&wl, lim) };
    if let Some(wf) = &winders {
        checks.insert("winderGoing".into(), J::Bool(lim.tread_min.is_none_or(|m| num(get(wf, "going")) >= m - 1e-6)));
        checks.insert("winderNarrow".into(), J::Bool(num(get(wf, "narrow")) >= WINDER_NARROW - 1e-6));
    }
    let extra: Vec<(&str, J)> = winders.map(|wf| vec![("winders", wf)]).unwrap_or_default();
    finish(b, &s, extra, checks, run, d, outline)
}

fn u_winders(
    s: &S,
    cx: &Ctx,
    b: &mut Build,
    before: f64,
    after: f64,
    s0: f64,
    w: f64,
    d: f64,
    r: f64,
    t_side: f64,
    t_in: f64,
    ins: f64,
    rail_l: bool,
    rail_r: bool,
) {
    let q = js::min(9.0 * IN, w / 3.0);
    let gap = if s.t("gap") { s.n("gap") } else { 0.0 };
    let te = t_in + t_side * js::max(0.0, gap);
    let sub = |a: P2, b: P2| [a[0] - b[0], a[1] - b[1]];
    let add = |a: P2, b: P2| [a[0] + b[0], a[1] + b[1]];
    let mul = |a: P2, k: f64| [a[0] * k, a[1] * k];
    let turn = |c0: P2, a: P2, bb: P2, k0: f64| -> Vec<Map<String, J>> {
        let (ua, ub) = (mul(a, 1.0 / w), mul(bb, 1.0 / w));
        let out = [add(c0, a), add(add(c0, a), bb), add(c0, bb)];
        let inn = [add(c0, mul(ua, q)), add(c0, add(mul(ua, q), mul(ub, q))), add(c0, mul(ub, q))];
        let at = |pth: &[P2; 3], l1: f64, len: f64| -> P2 {
            if len <= l1 { add(pth[0], mul(sub(pth[1], pth[0]), len / l1)) } else { add(pth[1], mul(sub(pth[2], pth[1]), (len - l1) / l1)) }
        };
        let mut tr = vec![];
        for k in 0..3 {
            let fk = f64::from(k);
            let (f0, f1) = (fk / 3.0, (fk + 1.0) / 3.0);
            let (o0, o1) = (at(&out, w, 2.0 * w * f0), at(&out, w, 2.0 * w * f1));
            let (i0, i1) = (at(&inn, q, 2.0 * q * f0), at(&inn, q, 2.0 * q * f1));
            let corner = f0 < 0.5 - 1e-9 && f1 > 0.5 + 1e-9;
            let mut poly = vec![i0, o0];
            if corner {
                poly.push(out[1]);
            }
            poly.push(o1);
            poly.push(i1);
            if corner {
                poly.push(inn[1]);
            }
            let mut t = tread_j(ccw(poly), (before + k0 + fk + 1.0) * r, before + k0 + fk);
            let mid = if corner { json!([jp(at(&inn, q, q)), jp(at(&out, w, w))]) } else { J::Null };
            t.insert(
                "winder".into(),
                json!({ "inner": [jp(i0), jp(i1)], "outer": [jp(o0), jp(o1)], "narrow": jnum(2.0 * q * (f1 - f0)), "mid": mid }),
            );
            tr.push(t);
        }
        tr
    };
    let st = |si: f64, ti: f64| cx.p(si, ti);
    let (c1, c2) = (st(s0, t_in), st(s0, te));
    let fill = js::max(0.0, gap) > 1.0;
    let a1 = sub(st(s0, t_in - t_side * w), c1);
    let b1 = sub(st(s0 + w, t_in), c1);
    let a2 = sub(st(s0 + w, te), c2);
    let b2 = sub(st(s0, te + t_side * w), c2);
    let mut t1 = turn(c1, a1, b1, 0.0);
    let t2 = turn(c2, a2, b2, 3.0);
    if fill && let Some(last) = t1.get_mut(2) {
        let p = poly_of(last.get("poly"));
        let ex = st(s0 + w, t_in);
        if let Some(k) = p.iter().position(|v| (v[0] - ex[0]).hypot(v[1] - ex[1]) < 0.5) {
            let mut np = p.clone();
            np.insert(k + 1, c1);
            np.insert(k + 1, st(s0, te));
            np.insert(k + 1, st(s0 + w, te));
            last.insert("poly".into(), jpoly(&ccw(np)));
        }
    }
    b.pieces.push(json!({ "kind": "winders", "treads": t1.into_iter().map(J::Object).collect::<Vec<_>>() }));
    b.pieces.push(json!({ "kind": "winders", "treads": t2.into_iter().map(J::Object).collect::<Vec<_>>() }));
    let c2t = te + t_side * w / 2.0;
    let mut f2 = vec![];
    for j in 0..upto(after) {
        let fj = j as f64;
        let poly = ccw(vec![
            st(s0 - (fj + 1.0) * d, c2t - w / 2.0),
            st(s0 - fj * d, c2t - w / 2.0),
            st(s0 - fj * d, c2t + w / 2.0),
            st(s0 - (fj + 1.0) * d, c2t + w / 2.0),
        ]);
        f2.push(tread_j(poly, (before + 7.0 + fj) * r, before + 6.0 + fj));
    }
    b.pieces.push(flight_j(f2, after + 1.0, after, vec![]));
    let z_w = |k: f64| (before + 1.0 + k) * r;
    let z1 = before * r + r;
    let z_end = (before + 6.0 + after) * r + r;
    let outer = if t_side > 0.0 { rail_r } else { rail_l };
    let inner = if t_side > 0.0 { rail_l } else { rail_r };
    let out1 = t_in - t_side * w + t_side * ins;
    let s_out = s0 + w - ins;
    let out2 = te + t_side * (w - ins);
    if outer {
        b.sides.push(side_j(&[
            p3(st(0.0, out1), r),
            p3(st(s0, out1), z1),
            p3(st(s_out, out1), z_w(1.0)),
            p3(st(s_out, t_in), z_w(2.0)),
            p3(st(s_out, te), z_w(3.0)),
            p3(st(s_out, out2), z_w(4.0)),
            p3(st(s0, out2), z_w(5.0)),
            p3(st(s0 - after * d, out2), z_end),
        ]));
    }
    if inner {
        let in1 = t_in - t_side * ins;
        let in2 = te + t_side * ins;
        b.sides.push(side_j(&[
            p3(st(0.0, in1), r),
            p3(st(s0, in1), z1),
            p3(st(s0, t_in - t_side * q), z_w(0.0)),
            p3(st(s0 + q, t_in - t_side * q), z_w(1.0)),
            p3(st(s0 + q, t_in), z_w(2.0)),
            p3(st(s0 + q, te), z_w(3.0)),
            p3(st(s0 + q, te + t_side * q), z_w(4.0)),
            p3(st(s0, te + t_side * q), z_w(5.0)),
            p3(st(s0, in2), z_w(5.0)),
            p3(st(s0 - after * d, in2), z_end),
        ]));
    }
    b.walk.push(cx.p(0.0, 0.0));
    b.walk.push(cx.p(s0 + w / 2.0, 0.0));
    b.walk.push(cx.p(s0 + w / 2.0, te + t_side * w / 2.0));
    b.walk.push(cx.p(s0 - after * d, c2t));
}

fn winder_figures(pieces: &[&J], lim: &Limits) -> Option<J> {
    let (mut going, mut narrow, mut n) = (f64::INFINITY, f64::INFINITY, 0);
    for pc in pieces {
        for t in arr(get(pc, "treads")) {
            let Some(wd) = get(t, "winder").filter(|v| truthy(Some(v))) else { continue };
            n += 1;
            let (inner, outer) = (arr(get(wd, "inner")), arr(get(wd, "outer")));
            let (i0, i1, o0, o1) = (pt(inner.first()), pt(inner.get(1)), pt(outer.first()), pt(outer.get(1)));
            narrow = js::min(narrow, num(get(wd, "narrow")));
            let pt_at = |i: P2, o: P2| -> P2 {
                let l1 = {
                    let l = (o[0] - i[0]).hypot(o[1] - i[1]);
                    if l != 0.0 { l } else { 1.0 }
                };
                let k = js::min(1.0, WINDER_WALK / l1);
                [i[0] + (o[0] - i[0]) * k, i[1] + (o[1] - i[1]) * k]
            };
            let (a, b) = (pt_at(i0, o0), pt_at(i1, o1));
            let dist = |u: P2, v: P2| (v[0] - u[0]).hypot(v[1] - u[1]);
            let m = get(wd, "mid").filter(|v| !v.is_null()).map(|mm| {
                let a = arr(Some(mm));
                pt_at(pt(a.first()), pt(a.get(1)))
            });
            going = js::min(
                going,
                match m {
                    Some(m) => dist(a, m) + dist(m, b),
                    None => dist(a, b),
                },
            );
        }
    }
    (n > 0).then(|| json!({ "going": jnum(going), "narrow": jnum(narrow), "goingMin": lim.tread_min.map_or(J::Null, jnum), "narrowMin": jnum(WINDER_NARROW), "treads": n }))
}
fn arr(v: Option<&J>) -> &[J] {
    v.and_then(J::as_array).map_or(&[], Vec::as_slice)
}

fn spiral_layout(
    s: &S,
    n: f64,
    r: f64,
    big_t: f64,
    d: f64,
    w: f64,
    a0: f64,
    ins: f64,
    mut b: Build,
    finish: &dyn Fn(Build, &S, Vec<(&str, J)>, Map<String, J>, J, f64, Vec<Vec<P2>>) -> J,
) -> J {
    let rp = (if s.n("post") > 0.0 { s.n("post") } else { SPIRAL_POST }) / 2.0;
    let ro = rp + w;
    let walk_r = rp + SPIRAL_WALK;
    let da = d / walk_r;
    let dir = if s.is("turn", "right") { -1.0 } else { 1.0 };
    let c = pt(s.m.get("start"));
    let ptf = |rad: f64, a: f64| [c[0] + rad * a.cos(), c[1] + rad * a.sin()];
    let arc = |rad: f64, from: f64, to: f64| -> Vec<P2> {
        let k = js::max(2.0, ((to - from).abs() / (6.0 * std::f64::consts::PI / 180.0)).ceil()) as usize;
        (0..=k).map(|j| ptf(rad, from + (to - from) * j as f64 / k as f64)).collect()
    };
    let mut treads = vec![];
    for i in 0..upto(big_t) {
        let fi = i as f64;
        let (b0, b1) = (a0 + dir * fi * da, a0 + dir * fi * da + dir * da);
        let mut poly = arc(rp, b0, b1);
        poly.extend(arc(ro, b1, b0));
        treads.push(tread_j(ccw(poly), (fi + 1.0) * r, fi));
    }
    b.pieces.push(flight_j(treads, n, big_t, vec![("spiral", J::Bool(true))]));
    let z1 = s.n("height") + if s.is("railings", "none") { 0.0 } else { s.n("railHeight") };
    b.pieces.push(json!({ "kind": "post", "c": jp(c), "r": jnum(rp), "z0": 0, "z1": jnum(z1) }));
    if !s.is("railings", "none") {
        let mut side = vec![];
        for j in 0..=(2 * upto(big_t)) {
            let p = ptf(ro - ins, a0 + dir * j as f64 * da / 2.0);
            side.push(p3(p, r + j as f64 * r / 2.0));
        }
        b.sides.push(side_j(&side));
    }
    for j in 0..=upto(big_t) {
        b.walk.push(ptf(walk_r, a0 + dir * j as f64 * da));
    }
    let sweep = big_t * da;
    let circle = |rad: f64| -> Vec<P2> {
        let mut v = arc(rad, 0.0, 2.0 * std::f64::consts::PI);
        v.pop();
        v
    };
    let first = if sweep >= 2.0 * std::f64::consts::PI - 1e-6 {
        ccw(circle(ro))
    } else {
        let mut p = arc(rp, a0, a0 + dir * sweep);
        p.extend(arc(ro, a0 + dir * sweep, a0));
        ccw(p)
    };
    let outline = vec![first, ccw(circle(rp))];
    let mut checks = Map::new();
    checks.insert("riser".into(), J::Bool(r <= s.n("riserMax") + 1e-6 && r <= SPIRAL_RISER_MAX + 1e-6));
    checks.insert("tread".into(), J::Bool(d >= SPIRAL_TREAD_MIN - 1e-6));
    checks.insert("width".into(), J::Bool(w >= SPIRAL_WIDTH_MIN - 1e-6));
    checks.insert(
        "rail".into(),
        J::Bool(s.is("railings", "none") || (s.n("railHeight") >= SPIRAL_RAIL_MIN - 1e-6 && s.n("railHeight") <= SPIRAL_RAIL_MAX + 1e-6)),
    );
    let spiral = json!({ "post": jnum(rp * 2.0), "outer": jnum(ro), "walk": jnum(walk_r), "angle": jnum(da * 180.0 / std::f64::consts::PI), "sweep": jnum(sweep * 180.0 / std::f64::consts::PI) });
    finish(b, s, vec![("spiral", spiral)], checks, J::Null, d, outline)
}

fn curved_layout(
    s: &S,
    lim: &Limits,
    n: f64,
    r: f64,
    big_t: f64,
    w: f64,
    ins: f64,
    b: &mut Build,
    finish: &dyn Fn(Build, &S, Vec<(&str, J)>, Map<String, J>, J, f64, Vec<Vec<P2>>) -> J,
) -> J {
    let tread = s.n("tread");
    let err = |k: &str| json!({ "error": k, "n": jnum(n), "riser": jnum(r), "tread": jnum(tread) });
    let has = |k: &str| truthy(s.m.get(k));
    if !has("start") || !has("through") || !has("end") {
        return err("res.err.curvedpts");
    }
    let (pa, pb, pc) = (pt(s.m.get("start")), pt(s.m.get("through")), pt(s.m.get("end")));
    let dd = 2.0 * (pa[0] * (pb[1] - pc[1]) + pb[0] * (pc[1] - pa[1]) + pc[0] * (pa[1] - pb[1]));
    if dd.abs() < 1e-6 {
        return err("res.err.curvedline");
    }
    let (a2, b2, c2) = (pa[0].powi(2) + pa[1].powi(2), pb[0].powi(2) + pb[1].powi(2), pc[0].powi(2) + pc[1].powi(2));
    let c = [
        (a2 * (pb[1] - pc[1]) + b2 * (pc[1] - pa[1]) + c2 * (pa[1] - pb[1])) / dd,
        (a2 * (pc[0] - pb[0]) + b2 * (pa[0] - pc[0]) + c2 * (pb[0] - pa[0])) / dd,
    ];
    let rw = (pa[0] - c[0]).hypot(pa[1] - c[1]);
    let dir = if (pb[0] - pa[0]) * (pc[1] - pb[1]) - (pb[1] - pa[1]) * (pc[0] - pb[0]) > 0.0 { 1.0 } else { -1.0 };
    let a0 = (pa[1] - c[1]).atan2(pa[0] - c[0]);
    let tau = 2.0 * std::f64::consts::PI;
    let wrap = |x: f64| {
        let mut y = x % tau;
        if y < 0.0 {
            y += tau;
        }
        y
    };
    let sweep = wrap(dir * ((pc[1] - c[1]).atan2(pc[0] - c[0]) - a0));
    let ri = rw - SPIRAL_WALK;
    let ro = ri + w;
    if !(ri > 1.0) {
        return err("res.err.curvedtight");
    }
    let land_v = num(s.m.get("land"));
    let land = if land_v.fract() == 0.0 && land_v >= 1.0 && land_v <= big_t - 1.0 { land_v } else { 0.0 };
    let big_s = big_t + if land > 0.0 { 1.0 } else { 0.0 };
    let da = sweep / big_s;
    let d = rw * da;
    let ptf = |rad: f64, a: f64| [c[0] + rad * a.cos(), c[1] + rad * a.sin()];
    let arc = |rad: f64, from: f64, to: f64| -> Vec<P2> {
        let k = js::max(1.0, ((to - from).abs() / (6.0 * std::f64::consts::PI / 180.0)).ceil()) as usize;
        (0..=k).map(|j| ptf(rad, from + (to - from) * j as f64 / k as f64)).collect()
    };
    let sector = |b0: f64, b1: f64| -> Vec<P2> {
        let mut p = arc(ri, b0, b1);
        p.extend(arc(ro, b1, b0));
        ccw(p)
    };
    let at = |k: f64| a0 + dir * k * da;
    let mut cur: Vec<Map<String, J>> = vec![];
    let mut sec = 0.0;
    let mut first_flight = true;
    let mut close = |cur: &mut Vec<Map<String, J>>, pieces: &mut Vec<J>| {
        if !cur.is_empty() {
            let len = cur.len() as f64;
            let _ = first_flight;
            pieces.push(flight_j(std::mem::take(cur), len + 1.0, len, vec![("curved", J::Bool(true))]));
        }
    };
    for i in 0..upto(big_t) {
        let fi = i as f64;
        if land > 0.0 && fi == land - 1.0 {
            close(&mut cur, &mut b.pieces);
            b.pieces.push(json!({ "kind": "landing", "poly": jpoly(&sector(at(sec), at(sec + 2.0))), "z": jnum((fi + 1.0) * r) }));
            sec += 2.0;
            continue;
        }
        cur.push(tread_j(sector(at(sec), at(sec + 1.0)), (fi + 1.0) * r, fi));
        sec += 1.0;
    }
    close(&mut cur, &mut b.pieces);
    first_flight = false;
    let _ = first_flight;
    if land == 0.0
        && let Some(J::Object(p0)) = b.pieces.first_mut()
    {
        p0.insert("risers".into(), jnum(n));
    }
    let rail_l = s.is("railings", "both") || s.is("railings", "left");
    let rail_r = s.is("railings", "both") || s.is("railings", "right");
    let hz = |k: f64| -> f64 {
        if land == 0.0 || k <= land - 1.0 {
            (1.0 + k) * r
        } else if k >= land + 1.0 {
            k * r
        } else {
            land * r
        }
    };
    let edge = |rad: f64| -> J {
        let mut out = vec![];
        for j in 0..=(2 * upto(big_s)) {
            let k = j as f64 / 2.0;
            out.push(p3(ptf(rad, a0 + dir * k * da), hz(k)));
        }
        side_j(&out)
    };
    let inner = if dir > 0.0 { rail_l } else { rail_r };
    let outer = if dir > 0.0 { rail_r } else { rail_l };
    if inner {
        b.sides.push(edge(ri + ins));
    }
    if outer {
        b.sides.push(edge(ro - ins));
    }
    for k in 0..=upto(big_s) {
        b.walk.push(ptf(rw, at(k as f64)));
    }
    let mut op = arc(ri, a0, a0 + dir * sweep);
    op.extend(arc(ro, a0 + dir * sweep, a0));
    let outline = vec![ccw(op)];
    let narrow = ri * da;
    let mut checks = Map::new();
    checks.insert("riser".into(), J::Bool(r <= s.n("riserMax") + 1e-6 && lim.riser_max.is_none_or(|m| r <= m + 1e-6)));
    checks.insert("tread".into(), J::Bool(lim.tread_min.is_none_or(|m| d >= m - 1e-6)));
    checks.insert("narrow".into(), J::Bool(narrow >= SPIRAL_TREAD_MIN - 1e-6));
    checks.insert("width".into(), J::Bool(lim.width_min.is_none_or(|m| w >= m - 1e-6)));
    checks.insert(
        "rail".into(),
        J::Bool(
            s.is("railings", "none")
                || (lim.rail_min.is_none_or(|m| s.n("railHeight") >= m - 1e-6)
                    && lim.rail_max.is_none_or(|m| s.n("railHeight") <= m + 1e-6)),
        ),
    );
    let curved = json!({ "center": jp(c), "walk": jnum(rw), "inner": jnum(ri), "outer": jnum(ro), "narrow": jnum(narrow), "angle": jnum(da * 180.0 / std::f64::consts::PI), "sweep": jnum(sweep * 180.0 / std::f64::consts::PI), "dir": jnum(dir), "land": jnum(land) });
    let taken = Build { pieces: std::mem::take(&mut b.pieces), sides: std::mem::take(&mut b.sides), walk: std::mem::take(&mut b.walk) };
    finish(taken, s, vec![("curved", curved)], checks, J::Null, d, outline)
}

/// `builtSolids(L, mode, s)`: puts `solids` on every step and landing of the layout, returns the `built` description.
fn built_solids(l: &mut J, mode: &str, s: &J) -> Result<J, String> {
    let plate = num(get(s, "plate"));
    let t = if plate > 0.0 {
        plate
    } else {
        match mode {
            "folded" => 150.0,
            "cantilever" => 60.0,
            _ => 50.0,
        }
    };
    let r = num(get(l, "riser"));
    let emb = num(get(s, "embed"));
    let embed = if emb > 0.0 { emb } else { 100.0 };
    let side = if get(s, "wallSide").and_then(J::as_str) == Some("right") { -1.0 } else { 1.0 };
    // the sequence of steps and landings: (piece, tread index or None, poly, z, is landing)
    let mut seq: Vec<(usize, Option<usize>, Vec<P2>, f64, bool)> = vec![];
    for (pi, pc) in arr(get(l, "pieces")).iter().enumerate() {
        if get(pc, "kind").and_then(J::as_str) == Some("landing") {
            seq.push((pi, None, poly_of(get(pc, "poly")), num(get(pc, "z")), true));
        } else {
            for (ti, tr) in arr(get(pc, "treads")).iter().enumerate() {
                seq.push((pi, Some(ti), poly_of(get(tr, "poly")), num(get(tr, "z")), false));
            }
        }
    }
    let walk0 = arr(get(l, "walk")).first().cloned();
    let first = seq.first().ok_or("TypeError")?;
    let foot = match walk0 {
        Some(w0) => pt(Some(&w0)),
        None => mean_of(&first.2),
    };
    let sdv = num(get(s, "sdepth"));
    let sd = if sdv > 0.0 { sdv } else { STRINGER_DEPTH };
    let (tb, rb) = (TREAD_BOARD, RISER_BOARD);
    let open = truthy(get(s, "open"));
    let mut wall: Vec<J> = vec![];
    let mut all_solids: Vec<Vec<J>> = vec![];
    let sol = |poly: &[P2], z0: f64, h: f64| json!({ "poly": jpoly(poly), "z0": jnum(z0), "h": jnum(h) });
    for (i, e) in seq.iter().enumerate() {
        let prev = if i > 0 { Some(&seq[i - 1]) } else { None };
        let (a_, b_, n_) = front_edge(&e.2, prev.map(|p| p.2.as_slice()), foot).ok_or("TypeError")?;
        let mut solids: Vec<J> = vec![];
        if mode == "stringers" {
            solids.push(sol(&e.2, e.3 - tb, tb));
            let z0 = e.3 - tb - sd;
            if e.4 {
                let c = mean_of(&e.2);
                let n = e.2.len();
                for k in 0..n {
                    let (a, b) = (e.2[k], e.2[(k + 1) % n]);
                    let len = (b[0] - a[0]).hypot(b[1] - a[1]);
                    if len < 2.0 * t + 1.0 {
                        continue;
                    }
                    let (mut nx, mut ny) = (-(b[1] - a[1]) / len, (b[0] - a[0]) / len);
                    if (c[0] - a[0]) * nx + (c[1] - a[1]) * ny < 0.0 {
                        nx = -nx;
                        ny = -ny;
                    }
                    let (ux, uy) = ((b[0] - a[0]) / len, (b[1] - a[1]) / len);
                    let cut = if k % 2 == 1 { t } else { 0.0 };
                    let p = [a[0] + ux * cut, a[1] + uy * cut];
                    let q = [b[0] - ux * cut, b[1] - uy * cut];
                    solids.push(sol(&[p, q, [q[0] + nx * t, q[1] + ny * t], [p[0] + nx * t, p[1] + ny * t]], z0, sd));
                }
            } else {
                let (ex, ey) = (b_[0] - a_[0], b_[1] - a_[1]);
                let el0 = ex.hypot(ey);
                let el = if el0 != 0.0 { el0 } else { 1.0 };
                let (ux, uy) = (ex / el, ey / el);
                let dmax = e.2.iter().fold(f64::NEG_INFINITY, |m, v| js::max(m, (v[0] - a_[0]) * n_[0] + (v[1] - a_[1]) * n_[1]));
                let side_p = |a: P2, dir: f64| -> Vec<P2> {
                    let b = [a[0] + n_[0] * dmax, a[1] + n_[1] * dmax];
                    let c = [b[0] + dir * ux * t, b[1] + dir * uy * t];
                    let d = [a[0] + dir * ux * t, a[1] + dir * uy * t];
                    vec![a, b, c, d]
                };
                if el > 2.0 * t + 1.0 {
                    solids.push(sol(&side_p(a_, 1.0), z0, sd));
                    solids.push(sol(&side_p(b_, -1.0), z0, sd));
                    if !open && e.3 - tb - (e.3 - r) > 1.0 {
                        let p = [a_[0] + ux * t, a_[1] + uy * t];
                        let q = [b_[0] - ux * t, b_[1] - uy * t];
                        let dd = js::min(rb, dmax);
                        solids.push(sol(
                            &[p, q, [q[0] + n_[0] * dd, q[1] + n_[1] * dd], [p[0] + n_[0] * dd, p[1] + n_[1] * dd]],
                            e.3 - r,
                            r - tb,
                        ));
                    }
                }
            }
        } else if mode == "folded" {
            let depth = e.2.iter().fold(f64::NEG_INFINITY, |m, v| js::max(m, (v[0] - a_[0]) * n_[0] + (v[1] - a_[1]) * n_[1]));
            let tt = js::min(t, depth);
            solids.push(sol(&e.2, e.3 - t, t));
            let z0 = prev.map_or(0.0, |p| p.3 - t);
            let h = e.3 - t - z0;
            if h > 0.5 {
                solids.push(sol(&[a_, b_, [b_[0] + n_[0] * tt, b_[1] + n_[1] * tt], [a_[0] + n_[0] * tt, a_[1] + n_[1] * tt]], z0, h));
            }
        } else {
            let nl = [-n_[1] * side, n_[0] * side];
            let c = mean_of(&e.2);
            let mut at: Vec<P2> = vec![];
            let poly: Vec<P2> =
                e.2.iter()
                    .map(|v| {
                        if (v[0] - c[0]) * nl[0] + (v[1] - c[1]) * nl[1] > 1.0 {
                            at.push(*v);
                            [v[0] + nl[0] * embed, v[1] + nl[1] * embed]
                        } else {
                            *v
                        }
                    })
                    .collect();
            wall.push(if at.is_empty() { J::Null } else { jp(mean_of(&at)) });
            solids.push(sol(&poly, e.3 - t, t));
        }
        all_solids.push(solids);
    }
    if let Some(J::Array(pieces)) = l.as_object_mut().and_then(|m| m.get_mut("pieces")) {
        for (e, solids) in seq.iter().zip(all_solids) {
            let Some(pc) = pieces.get_mut(e.0) else { continue };
            let target = match e.1 {
                None => Some(pc),
                Some(ti) => pc.get_mut("treads").and_then(|t| t.get_mut(ti)),
            };
            if let Some(o) = target.and_then(J::as_object_mut) {
                o.insert("solids".into(), J::Array(solids));
            }
        }
    }
    let mut m = Map::new();
    m.insert("mode".into(), jstr(mode));
    m.insert("plate".into(), jnum(t));
    if mode == "stringers" {
        m.insert("depth".into(), jnum(sd));
        m.insert("open".into(), J::Bool(open));
    }
    m.insert("gap".into(), if mode == "cantilever" { jnum(r - t) } else { J::Null });
    m.insert("side".into(), jstr(if side > 0.0 { "left" } else { "right" }));
    m.insert("embed".into(), jnum(embed));
    m.insert("wall".into(), J::Array(wall));
    Ok(J::Object(m))
}

// ------------------------------------------------------------------------------------------------ the foot on the ground
/// `canFootOnGround(kind)`: a spiral or curved stair has no straight foot to move.
pub fn can_foot_on_ground(kind: Option<&str>) -> bool {
    kind != Some("spiral") && kind != Some("curved")
}
/// `turnTreadsOf(s)`.
pub fn turn_treads_of(s: &J) -> f64 {
    if get(s, "kind").and_then(J::as_str) == Some("u") && get(s, "uturn").and_then(J::as_str) == Some("winders") {
        6.0
    } else if get(s, "kind").and_then(J::as_str) == Some("winder") {
        3.0
    } else {
        1.0
    }
}
/// `atLevel(st)`: the stair as it would be with its bottom at the level.
pub fn at_level(st: &J) -> J {
    let mut m = st.as_object().cloned().unwrap_or_default();
    m.insert("groundFoot".into(), J::Bool(false));
    let ls = get(st, "levelStart").filter(|v| truthy(Some(v))).or_else(|| get(st, "start")).cloned();
    if let Some(v) = ls {
        m.insert("start".into(), v);
    } else {
        m.remove("start");
    }
    m.insert("baseOffset".into(), json!(0));
    m.insert("minRisers".into(), json!(0));
    m.insert("keepAfter".into(), json!(0));
    J::Object(m)
}
/// `findStairFoot(spec, topHeight, ground)`: `{ start, baseOffset, minRisers, keepAfter, footState }` or None (the stair cannot be laid
/// out). `ground(x, y)` = the ground's height from the stair's level, None outside the ground.
pub fn find_stair_foot(spec: &J, top_height: f64, ground: &dyn Fn(f64, f64) -> Option<f64>, lim: &Limits) -> Option<J> {
    let mut s = stair_defaults();
    if let Some(o) = at_level(spec).as_object() {
        for (k, v) in o {
            s.insert(k.clone(), v.clone());
        }
    }
    let sj = J::Object(s.clone());
    let mut with_h = s.clone();
    with_h.insert("height".into(), jnum(top_height));
    let lv = stair_layout(&J::Object(with_h), lim).ok()?;
    if get(&lv, "error").is_some() {
        return None;
    }
    let st = pt(s.get("start"));
    let none = json!({ "start": jp(st), "baseOffset": 0, "minRisers": 0, "keepAfter": 0, "footState": "noground" });
    let straight = get(&sj, "kind").and_then(J::as_str) == Some("straight");
    let tt = if straight { 0.0 } else { turn_treads_of(&sj) };
    let treads = num(get(&lv, "treads"));
    let before = if straight {
        treads
    } else {
        arr(get(&lv, "pieces"))
            .iter()
            .find(|pc| get(pc, "kind").and_then(J::as_str) == Some("flight"))
            .map_or(f64::NAN, |pc| arr(get(pc, "treads")).len() as f64)
    };
    let after = if straight { 0.0 } else { treads - before - tt };
    let a = (if truthy(get(&sj, "angle")) { num(get(&sj, "angle")) } else { 0.0 }) * std::f64::consts::PI / 180.0;
    let u = [a.cos(), a.sin()];
    let tread = num(get(&sj, "tread"));
    let anchor = [st[0] + u[0] * before * tread, st[1] + u[1] * before * tread];
    let least = if straight { 2.0 } else { tt + after + 2.0 };
    let riser_max = num(get(&sj, "riserMax"));
    let mut n = least;
    while n <= 400.0 {
        let b = if straight { n - 1.0 } else { n - 1.0 - tt - after };
        let start = [anchor[0] - u[0] * b * tread, anchor[1] - u[1] * b * tread];
        let Some(g) = ground(start[0], start[1]).filter(|g| g.is_finite()) else { return Some(none) };
        let mut height = top_height - g;
        if height > n * riser_max + 1e-6 {
            n += 1.0;
            continue;
        }
        let buried = n == least && height <= (least - 1.0) * riser_max + 1e-6;
        height = js::max(height, n * RISER_LEAST);
        return Some(
            json!({ "start": jp(start), "baseOffset": jnum(round((top_height - height) * 100.0) / 100.0), "minRisers": jnum(n), "keepAfter": jnum(after),
            "footState": if buried { "buried" } else { "ok" } }),
        );
    }
    Some(none)
}
/// `stairErrorKey(error, top)`.
pub fn stair_error_key(error: &str, top: Option<&str>) -> String {
    if error == "res.err.stairshort" && top == Some("rise") { "res.err.stairshort.rise".to_string() } else { error.to_string() }
}
/// `defaultArc(st)`: the `through` and `end` points of a curved stair started at `st.start`.
pub fn default_arc(st: &J) -> J {
    let a = (if truthy(get(st, "angle")) { num(get(st, "angle")) } else { 0.0 }) * std::f64::consts::PI / 180.0;
    let dir = if get(st, "turn").and_then(J::as_str) == Some("right") { -1.0 } else { 1.0 };
    let rr = 1800.0;
    let s = pt(get(st, "start"));
    let c = [s[0] - a.sin() * dir * rr, s[1] + a.cos() * dir * rr];
    let a0 = (s[1] - c[1]).atan2(s[0] - c[0]);
    let p = |k: f64| -> J {
        let ang = a0 + dir * k * std::f64::consts::PI / 3.0;
        jp([round(c[0] + rr * ang.cos()), round(c[1] + rr * ang.sin())])
    };
    json!({ "through": p(1.0), "end": p(2.0) })
}
