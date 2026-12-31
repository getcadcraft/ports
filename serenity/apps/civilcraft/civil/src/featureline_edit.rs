//! featureline-edit.js (0.12 SU.2115): trim, extend, break, join and reverse for feature lines. Lines and arcs are met exactly
//! (line × line, line × circle, circle × circle). A feature is the JS object (`{id?, pts: [{x, y, z, b?, ep?}], closed, …}`, a
//! JSON [`Value`]) so every key a line carries (`shared`, `link`, a tag) travels the way the JS spread carries it; [`trim_feature`],
//! [`extend_feature`] and [`join_features`] take references and compare them by address where the JS compares by identity.
//!
//! The vertex helpers the JS takes from featureline.js (`segments`, `stations`, `insertVertex`, `nearestOnFeature`) are written here
//! on the same objects (the Rust [`crate::featureline::Feature`] keeps bulges apart and has no `ep` mark).

use crate::js::JsHypot;
use crate::featureline::{Arc, arc_of, ok_bulge, point_on_seg};
use crate::featureline_arc::arc_frac as arc_frac_a;
use crate::geo::P3;
use crate::js::{self, max, min, sign};
use serde_json::{Map, Value, json};

const EPS: f64 = 1e-9;
const LEN: f64 = 1e-6;
const TAU: f64 = std::f64::consts::PI * 2.0;
const MAX_VERTICES: usize = 10000;

fn nf(v: &Value, k: &str) -> f64 {
    match v.get(k) {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(f64::NAN),
        _ => f64::NAN,
    }
}
fn p3(v: &Value) -> P3 {
    P3 { x: nf(v, "x"), y: nf(v, "y"), z: nf(v, "z") }
}
fn bulge(v: &Value) -> f64 {
    ok_bulge(v.get("b").and_then(Value::as_f64))
}
fn pts_of(f: &Value) -> &[Value] {
    js::arr(f.get("pts"))
}
fn dist(a: &Value, b: &Value) -> f64 {
    (nf(b, "x") - nf(a, "x")).hypot2(nf(b, "y") - nf(a, "y"))
}
fn closed(f: &Value) -> bool {
    js::truthy(f.get("closed"))
}
fn with_pts(f: &Value, pts: Vec<Value>) -> Value {
    let mut o = f.clone();
    o["pts"] = Value::Array(pts);
    o
}
/// `own(f, pts, extra)`: `f` without `shared` and `link`, with `extra` merged and the new `pts`.
fn own(f: &Value, pts: Vec<Value>, extra: &[(&str, Value)]) -> Value {
    let mut m: Map<String, Value> = f.as_object().cloned().unwrap_or_default();
    m.remove("shared");
    m.remove("link");
    for (k, v) in extra {
        m.insert((*k).to_string(), v.clone());
    }
    m.insert("pts".into(), Value::Array(pts));
    Value::Object(m)
}
fn bare(p: &Value) -> Value {
    let mut q = p.clone();
    if let Some(m) = q.as_object_mut() {
        m.remove("b");
    }
    q
}
fn set(p: &Value, k: &str, v: Value) -> Value {
    let mut q = p.clone();
    q[k] = v;
    q
}

/// A segment of a feature line (featureline.js `segments`).
#[derive(Clone, Copy, Debug)]
pub struct Sg {
    pub i: usize,
    pub j: usize,
    pub len: f64,
    pub chord: f64,
    pub dz: f64,
    pub grade: Option<f64>,
    pub arc: Option<Arc>,
}
/// `segments(f)`.
pub fn segments(f: &Value) -> Vec<Sg> {
    let pts = pts_of(f);
    let n = pts.len();
    let m = if closed(f) { n } else { n.saturating_sub(1) };
    (0..m)
        .map(|i| {
            let j = (i + 1) % n;
            let (a, b) = (&pts[i], &pts[j]);
            let chord = dist(a, b);
            let arc = arc_of(p3(a), p3(b), bulge(a));
            let len = arc.map_or(chord, |x| x.l);
            let dz = nf(b, "z") - nf(a, "z");
            Sg { i, j, len, chord, dz, grade: if len > 1e-12 { Some(dz / len) } else { None }, arc }
        })
        .collect()
}
/// `stations(f)`.
pub fn stations(f: &Value) -> Vec<f64> {
    let mut out = vec![0.0];
    for s in segments(f) {
        let last = out.last().copied().unwrap_or(0.0);
        out.push(last + s.len);
    }
    out
}
/// `insertVertex(f, i, u)`: a vertex put on segment `i` at fraction `u`; `None` when refused (the JS returns `f` itself).
pub fn insert_vertex(f: &Value, i: usize, u: f64) -> Option<Value> {
    let pts = pts_of(f);
    let n = pts.len();
    let m = if closed(f) { n } else { n.saturating_sub(1) };
    if i >= m || !(u > 1e-9) || !(u < 1.0 - 1e-9) || n >= MAX_VERTICES {
        return None;
    }
    let (a, b) = (&pts[i], &pts[(i + 1) % n]);
    let arc = arc_of(p3(a), p3(b), bulge(a));
    if !(dist(a, b) > 1e-12) {
        return None;
    }
    let at = point_on_seg(p3(a), p3(b), bulge(a), u);
    let mut q = json!({ "x": at.x, "y": at.y, "z": nf(a, "z") + (nf(b, "z") - nf(a, "z")) * u });
    let mut first = a.clone();
    if let Some(ar) = arc {
        first["b"] = json!((ar.sweep * u / 4.0).tan());
        q["b"] = json!((ar.sweep * (1.0 - u) / 4.0).tan());
    }
    let mut out: Vec<Value> = pts.to_vec();
    out[i] = first;
    out.insert(i + 1, q);
    Some(with_pts(f, out))
}
/// The place on the line closest to a point (`nearestOnFeature`).
#[derive(Clone, Copy, Debug)]
pub struct Near {
    pub i: usize,
    pub u: f64,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub d: f64,
}
/// `nearestOnFeature(f, x, y)`.
pub fn nearest_on_feature(f: &Value, x: f64, y: f64) -> Option<Near> {
    let pts = pts_of(f);
    let mut best: Option<Near> = None;
    for s in segments(f) {
        if !(s.len > 1e-12) {
            continue;
        }
        let (a, b) = (&pts[s.i], &pts[s.j]);
        let u = match &s.arc {
            Some(ar) => arc_frac_a(ar, (y - ar.cy).atan2(x - ar.cx)).unwrap_or_else(|| {
                if (x - nf(a, "x")).hypot2(y - nf(a, "y")) <= (x - nf(b, "x")).hypot2(y - nf(b, "y")) { 0.0 } else { 1.0 }
            }),
            None => max(
                0.0,
                min(
                    1.0,
                    ((x - nf(a, "x")) * (nf(b, "x") - nf(a, "x")) + (y - nf(a, "y")) * (nf(b, "y") - nf(a, "y"))) / (s.chord * s.chord),
                ),
            ),
        };
        let p = point_on_seg(p3(a), p3(b), bulge(a), u);
        let d = (p.x - x).hypot2(p.y - y);
        if best.is_none_or(|bb| d < bb.d) {
            best = Some(Near { i: s.i, u, x: p.x, y: p.y, z: nf(a, "z") + s.dz * u, d });
        }
    }
    best
}

/// How far round an arc (0…1) the point (x, y) of its circle lies, or `None` when it is off the arc.
fn arc_frac(a: &Arc, x: f64, y: f64) -> Option<f64> {
    let mut sw = (((y - a.cy).atan2(x - a.cx) - a.a0) * sign(a.sweep)) % TAU;
    if sw < 0.0 {
        sw += TAU;
    }
    let s = a.sweep.abs();
    if sw > s + 1e-9 {
        if TAU - sw < 1e-9 {
            sw = 0.0;
        } else {
            return None;
        }
    }
    Some(min(1.0, sw / s))
}
/// A line (through `p`, direction `d`, any length) against a circle: the parameters t along `d`.
fn line_circle(p: (f64, f64), d: (f64, f64), c: (f64, f64), r: f64) -> Vec<f64> {
    let (fx, fy) = (p.0 - c.0, p.1 - c.1);
    let a = d.0 * d.0 + d.1 * d.1;
    let b = 2.0 * (fx * d.0 + fy * d.1);
    let q = fx * fx + fy * fy - r * r;
    let mut disc = b * b - 4.0 * a * q;
    if a < 1e-24 {
        return Vec::new();
    }
    if disc < 0.0 {
        if disc > -1e-9 * max(1.0, b * b) {
            disc = 0.0;
        } else {
            return Vec::new();
        }
    }
    let sq = disc.sqrt();
    if disc == 0.0 { vec![-b / (2.0 * a)] } else { vec![(-b - sq) / (2.0 * a), (-b + sq) / (2.0 * a)] }
}
/// Two circles: their crossing points.
fn circle_circle(c0: (f64, f64), r0: f64, c1: (f64, f64), r1: f64) -> Vec<(f64, f64)> {
    let (dx, dy) = (c1.0 - c0.0, c1.1 - c0.1);
    let d = dx.hypot2(dy);
    if d < 1e-12 || d > r0 + r1 + 1e-9 || d < (r0 - r1).abs() - 1e-9 {
        return Vec::new();
    }
    let along = (r0 * r0 - r1 * r1 + d * d) / (2.0 * d);
    let h = max(0.0, r0 * r0 - along * along).sqrt();
    let (mx, my) = (c0.0 + (along * dx) / d, c0.1 + (along * dy) / d);
    let ss: &[f64] = if h < 1e-9 { &[0.0] } else { &[-1.0, 1.0] };
    ss.iter().map(|s| (mx - (s * h * dy) / d, my + (s * h * dx) / d)).collect()
}

/// A segment with its end points: `{ a, b, arc, len, dz, i }`.
#[derive(Clone, Copy, Debug)]
struct Seg {
    a: P3,
    b: P3,
    arc: Option<Arc>,
    len: f64,
    dz: f64,
    i: usize,
    grade: Option<f64>,
}
fn segs_of(f: &Value) -> Vec<Seg> {
    let pts = pts_of(f);
    segments(f)
        .into_iter()
        .filter(|s| s.len > LEN)
        .map(|s| Seg { a: p3(&pts[s.i]), b: p3(&pts[s.j]), arc: s.arc, len: s.len, dz: s.dz, i: s.i, grade: s.grade })
        .collect()
}
/// Where two segments meet: `(u, v, x, y)` with the fractions along each by length.
fn meet(s: &Seg, t: &Seg) -> Vec<(f64, f64, f64, f64)> {
    let mut out = Vec::new();
    let inside = |w: f64| (-EPS..=1.0 + EPS).contains(&w);
    let cl = |w: f64| min(1.0, max(0.0, w));
    match (&s.arc, &t.arc) {
        (None, None) => {
            let (dx, dy, ex, ey) = (s.b.x - s.a.x, s.b.y - s.a.y, t.b.x - t.a.x, t.b.y - t.a.y);
            let den = dx * ey - dy * ex;
            if den.abs() < 1e-15 {
                return out;
            }
            let (wx, wy) = (t.a.x - s.a.x, t.a.y - s.a.y);
            let (u, v) = ((wx * ey - wy * ex) / den, (wx * dy - wy * dx) / den);
            if inside(u) && inside(v) {
                out.push((cl(u), cl(v), s.a.x + cl(u) * dx, s.a.y + cl(u) * dy));
            }
        }
        (Some(sa), Some(ta)) => {
            for p in circle_circle((sa.cx, sa.cy), sa.r, (ta.cx, ta.cy), ta.r) {
                if let (Some(u), Some(v)) = (arc_frac(sa, p.0, p.1), arc_frac(ta, p.0, p.1)) {
                    out.push((u, v, p.0, p.1));
                }
            }
        }
        _ => {
            let s_is_arc = s.arc.is_some();
            let (l, a) = if s_is_arc { (t, s.arc) } else { (s, t.arc) };
            let Some(a) = a else { return out };
            let d = (l.b.x - l.a.x, l.b.y - l.a.y);
            for w in line_circle((l.a.x, l.a.y), d, (a.cx, a.cy), a.r) {
                if !inside(w) {
                    continue;
                }
                let (x, y) = (l.a.x + cl(w) * d.0, l.a.y + cl(w) * d.1);
                if let Some(q) = arc_frac(&a, x, y) {
                    out.push(if s_is_arc { (q, cl(w), x, y) } else { (cl(w), q, x, y) });
                }
            }
        }
    }
    out
}

/// A place two lines cross: station along `f`, the segment, the fraction along it, the point, `f`'s elevation there and `g`'s.
#[derive(Clone, Copy, Debug)]
pub struct Crossing {
    pub s: f64,
    pub i: usize,
    pub u: f64,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub zg: f64,
}
impl Crossing {
    pub fn to_value(&self) -> Value {
        json!({ "s": self.s, "i": self.i, "u": self.u, "x": self.x, "y": self.y, "z": self.z, "zg": self.zg })
    }
}
/// `crossings(f, g)`: every place line `g` crosses or touches line `f`, in order along `f`.
pub fn crossings(f: &Value, g: &Value) -> Vec<Crossing> {
    if pts_of(f).is_empty() || pts_of(g).is_empty() {
        return Vec::new();
    }
    let st = stations(f);
    let gs = segs_of(g);
    let mut out: Vec<Crossing> = Vec::new();
    for s in segs_of(f) {
        for t in &gs {
            for (u, v, x, y) in meet(&s, t) {
                out.push(Crossing { s: st[s.i] + u * s.len, i: s.i, u, x, y, z: s.a.z + s.dz * u, zg: t.a.z + t.dz * v });
            }
        }
    }
    js::sort_by(&mut out, |p, q| p.s - q.s);
    let keep: Vec<Crossing> = out.iter().enumerate().filter(|(k, c)| *k == 0 || c.s - out[k - 1].s > LEN).map(|(_, c)| *c).collect();
    keep
}

/// `reverseFeature(f)`: the same line run the other way (arcs keep their shape).
pub fn reverse_feature(f: &Value) -> Value {
    let p = pts_of(f);
    let n = p.len();
    if n < 2 {
        return f.clone();
    }
    let idx: Vec<usize> =
        if closed(f) { std::iter::once(0).chain((0..n - 1).map(|k| n - 1 - k)).collect() } else { (0..n).map(|k| n - 1 - k).collect() };
    let pts: Vec<Value> = idx
        .iter()
        .enumerate()
        .map(|(k, &v)| {
            let mut q = bare(&p[v]);
            let from = if closed(f) {
                Some(idx[(k + 1) % n])
            } else if k < n - 1 {
                Some(idx[k + 1])
            } else {
                None
            };
            let b = from.map_or(0.0, |fr| bulge(&p[fr]));
            if b != 0.0 {
                q["b"] = json!(-b);
            }
            q
        })
        .collect();
    with_pts(f, pts)
}

/// A vertex at station `s` (a new one put on the line, or the vertex already there): `(feature, index)`.
fn vertex_at(f: &Value, s: f64) -> Option<(Value, usize)> {
    let st = stations(f);
    let sg = segments(f);
    if !(s >= -LEN) || !(s <= st[st.len() - 1] + LEN) {
        return None;
    }
    for i in 0..sg.len() {
        if s > st[i + 1] + LEN && i < sg.len() - 1 {
            continue;
        }
        let w = s - st[i];
        if w < LEN {
            return Some((f.clone(), sg[i].i));
        }
        if sg[i].len - w < LEN {
            return Some((f.clone(), sg[i].j));
        }
        let g = insert_vertex(f, i, w / sg[i].len)?;
        return Some((g, i + 1));
    }
    None
}
/// The stretch of an OPEN line from station `s0` to `s1`.
pub fn sub_line(f: &Value, s0: f64, s1: f64) -> Option<Vec<Value>> {
    let hi = vertex_at(f, s1)?;
    let lo = vertex_at(&hi.0, s0)?;
    let v1 = hi.1 as i64 + (pts_of(&lo.0).len() as i64 - pts_of(&hi.0).len() as i64);
    if v1 - (lo.1 as i64) < 1 {
        return None;
    }
    let all = pts_of(&lo.0);
    let a = lo.1;
    let b = usize::try_from(v1 + 1).ok()?.min(all.len());
    let mut pts: Vec<Value> = all.get(a..b)?.to_vec();
    if let Some(last) = pts.last_mut() {
        *last = bare(last);
    }
    Some(pts)
}
/// A CLOSED line opened at station `s`: it starts and ends there.
fn open_at(f: &Value, s: f64) -> Option<Vec<Value>> {
    let (g, v) = vertex_at(f, s)?;
    let p = pts_of(&g);
    let n = p.len();
    let mut pts: Vec<Value> = (0..n).map(|k| p[(v + k) % n].clone()).collect();
    let end = bare(&pts[0]);
    pts.push(end);
    Some(pts)
}

/// `breakFeature(f, s)`: an open line in two at station `s`; a closed line opened there; `None` when it cannot be.
pub fn break_feature(f: &Value, s: f64) -> Option<Vec<Value>> {
    let st = stations(f);
    let l = st[st.len() - 1];
    if closed(f) {
        let pts = open_at(f, ((s % l) + l) % l)?;
        let mut o = with_pts(f, pts);
        o["closed"] = json!(false);
        return Some(vec![o]);
    }
    if !(s > LEN) || !(s < l - LEN) {
        return None;
    }
    let (a, b) = (sub_line(f, 0.0, s)?, sub_line(f, s, l)?);
    Some(vec![with_pts(f, a), own(f, b, &[("id", Value::Null)])])
}

/// `trimFeature(f, cutter, pick)` → `{parts, problem}`: the stretch of `f` under `pick` between the places `cutter` crosses `f` is taken away.
pub fn trim_feature(f: Option<&Value>, cutter: Option<&Value>, pick: (f64, f64)) -> Value {
    let (Some(f), Some(cutter)) = (f, cutter) else { return json!({ "parts": [], "problem": "same" }) };
    if std::ptr::eq(f, cutter) {
        return json!({ "parts": [], "problem": "same" });
    }
    let x = crossings(f, cutter);
    let h = nearest_on_feature(f, pick.0, pick.1);
    let st = stations(f);
    let l = st[st.len() - 1];
    let Some(h) = h.filter(|_| !x.is_empty()) else { return json!({ "parts": [], "problem": "none" }) };
    let s = st[h.i] + h.u * segments(f)[h.i].len;
    if closed(f) {
        if x.len() < 2 {
            return json!({ "parts": [], "problem": "none" });
        }
        let j = x.iter().position(|c| c.s > s).unwrap_or(0);
        let (to, from) = (x[(j + x.len() - 1) % x.len()].s, x[j].s);
        let Some(open) = open_at(f, from) else { return json!({ "parts": [], "problem": "short" }) };
        let mut g = with_pts(f, open);
        g["closed"] = json!(false);
        let keep = (((to - from) % l) + l) % l;
        return match sub_line(&g, 0.0, keep) {
            Some(pts) => {
                let mut o = with_pts(f, pts);
                o["closed"] = json!(false);
                json!({ "parts": [o], "problem": null })
            }
            None => json!({ "parts": [], "problem": "short" }),
        };
    }
    let before: Vec<&Crossing> = x.iter().filter(|c| c.s <= s).collect();
    let after: Vec<&Crossing> = x.iter().filter(|c| c.s > s).collect();
    let mut parts: Vec<Vec<Value>> = Vec::new();
    if let Some(b) = before.last() {
        if let Some(pts) = (b.s > LEN).then(|| sub_line(f, 0.0, b.s)).flatten() {
            parts.push(pts);
        }
    }
    if let Some(a) = after.first() {
        if let Some(pts) = (a.s < l - LEN).then(|| sub_line(f, a.s, l)).flatten() {
            parts.push(pts);
        }
    }
    if parts.is_empty() {
        return json!({ "parts": [], "problem": "short" });
    }
    let out: Vec<Value> =
        parts.into_iter().enumerate().map(|(k, pts)| if k > 0 { own(f, pts, &[("id", Value::Null)]) } else { with_pts(f, pts) }).collect();
    json!({ "parts": out, "problem": null })
}

#[derive(Clone, Copy)]
struct Best {
    by: f64,
    x: f64,
    y: f64,
    turn: f64,
}

/// `extendFeature(f, boundary, pick)` → `{f, problem, by}`: the end of `f` nearer `pick` is carried on (straight on, or an arc round
/// its own circle) until it meets `boundary`; the elevation carries on at the end's grade.
pub fn extend_feature(f: Option<&Value>, boundary: Option<&Value>, pick: (f64, f64)) -> Value {
    let (Some(f), Some(boundary)) = (f, boundary) else { return json!({ "f": null, "problem": "same" }) };
    if std::ptr::eq(f, boundary) {
        return json!({ "f": null, "problem": "same" });
    }
    if closed(f) {
        return json!({ "f": null, "problem": "closed" });
    }
    let fp = pts_of(f);
    let n = fp.len();
    let pk = json!({ "x": pick.0, "y": pick.1 });
    let at_start = n > 0 && dist(&pk, &fp[0]) < dist(&pk, &fp[n - 1]);
    let g = if at_start { reverse_feature(f) } else { f.clone() };
    let p = pts_of(&g);
    let sg = segments(&g);
    let Some(last) = sg.last().filter(|l| l.len > LEN) else { return json!({ "f": null, "problem": "short" }) };
    let (e, a0) = (&p[n - 1], &p[n - 2]);
    let b = segs_of(boundary);
    let mut best: Option<Best> = None;
    let finish = |pts: Vec<Value>, by: f64| -> Value {
        let out = with_pts(&g, pts);
        json!({ "f": if at_start { reverse_feature(&out) } else { out }, "problem": null, "by": by })
    };
    let (ex, ey, ez) = (nf(e, "x"), nf(e, "y"), nf(e, "z"));
    let grade = last.grade.filter(|v| *v != 0.0 && !v.is_nan()).unwrap_or(0.0);
    if last.arc.is_none() {
        let d = ((ex - nf(a0, "x")) / last.len, (ey - nf(a0, "y")) / last.len);
        for t in &b {
            let mut hits: Vec<f64> = Vec::new();
            match &t.arc {
                None => {
                    let (tx, ty) = (t.b.x - t.a.x, t.b.y - t.a.y);
                    let den = d.0 * ty - d.1 * tx;
                    if den.abs() < 1e-15 {
                        continue;
                    }
                    let (wx, wy) = (t.a.x - ex, t.a.y - ey);
                    let (tt, v) = ((wx * ty - wy * tx) / den, (wx * d.1 - wy * d.0) / den);
                    if (-EPS..=1.0 + EPS).contains(&v) {
                        hits.push(tt);
                    }
                }
                Some(ta) => {
                    for tt in line_circle((ex, ey), d, (ta.cx, ta.cy), ta.r) {
                        if arc_frac(ta, ex + tt * d.0, ey + tt * d.1).is_some() {
                            hits.push(tt);
                        }
                    }
                }
            }
            for tt in hits {
                if tt > LEN && best.is_none_or(|bb| tt < bb.by) {
                    best = Some(Best { by: tt, x: ex + tt * d.0, y: ey + tt * d.1, turn: 0.0 });
                }
            }
        }
        let Some(best) = best else { return json!({ "f": null, "problem": "none" }) };
        let mut pts: Vec<Value> = p.to_vec();
        let mut q = set(&pts[n - 1], "x", json!(best.x));
        q["y"] = json!(best.y);
        q["z"] = json!(ez + grade * best.by);
        pts[n - 1] = q;
        return finish(pts, best.by);
    }
    let Some(a) = last.arc else { return json!({ "f": null, "problem": "none" }) };
    let sgn = sign(a.sweep);
    let room = TAU - a.sweep.abs() - 1e-6;
    let end_ang = a.a0 + a.sweep;
    for t in &b {
        let cand: Vec<(f64, f64)> = match &t.arc {
            Some(ta) => {
                circle_circle((a.cx, a.cy), a.r, (ta.cx, ta.cy), ta.r).into_iter().filter(|p| arc_frac(ta, p.0, p.1).is_some()).collect()
            }
            None => line_circle((t.a.x, t.a.y), (t.b.x - t.a.x, t.b.y - t.a.y), (a.cx, a.cy), a.r)
                .into_iter()
                .filter(|w| (-EPS..=1.0 + EPS).contains(w))
                .map(|w| (t.a.x + w * (t.b.x - t.a.x), t.a.y + w * (t.b.y - t.a.y)))
                .collect(),
        };
        for pnt in cand {
            let mut turn = (((pnt.1 - a.cy).atan2(pnt.0 - a.cx) - end_ang) * sgn) % TAU;
            if turn < 0.0 {
                turn += TAU;
            }
            if turn * a.r > LEN && turn < room && best.is_none_or(|bb| turn < bb.turn) {
                best = Some(Best { turn, x: pnt.0, y: pnt.1, by: turn * a.r });
            }
        }
    }
    let Some(best) = best else { return json!({ "f": null, "problem": "none" }) };
    let mut pts: Vec<Value> = p.to_vec();
    pts[n - 2] = set(&pts[n - 2], "b", json!(((a.sweep + sgn * best.turn) / 4.0).tan()));
    let mut q = set(&pts[n - 1], "x", json!(best.x));
    q["y"] = json!(best.y);
    q["z"] = json!(ez + grade * best.by);
    pts[n - 1] = q;
    finish(pts, best.by)
}

/// `joinFeatures(f, g, tol)` → `{f, gap, dz, problem}`: two open lines made one (the nearest pair of ends joined, `g` reversed when
/// needed); ends within `tol` become one vertex, else a straight segment bridges the gap.
pub fn join_features(f: Option<&Value>, g: Option<&Value>, tol: f64) -> Value {
    let (Some(f), Some(g)) = (f, g) else { return json!({ "f": null, "problem": "same" }) };
    let same_id = f.get("id").is_some_and(|i| js::truthy(Some(i))) && f.get("id") == g.get("id");
    if std::ptr::eq(f, g) || same_id {
        return json!({ "f": null, "problem": "same" });
    }
    if closed(f) || closed(g) {
        return json!({ "f": null, "problem": "closed" });
    }
    let (fp, gp) = (pts_of(f), pts_of(g));
    if fp.is_empty() || gp.is_empty() {
        return json!({ "f": null, "problem": "short" });
    }
    let (f0, f1, g0, g1) = (&fp[0], &fp[fp.len() - 1], &gp[0], &gp[gp.len() - 1]);
    let mut opts = [(dist(f1, g0), false, false), (dist(f1, g1), false, true), (dist(f0, g0), true, false), (dist(f0, g1), true, true)];
    js::sort_by(&mut opts, |a, b| a.0 - b.0);
    let o = opts[0];
    let a_f = if o.1 { reverse_feature(f) } else { f.clone() };
    let b_f = if o.2 { reverse_feature(g) } else { g.clone() };
    let mut a: Vec<Value> = pts_of(&a_f).to_vec();
    let mut b: Vec<Value> = pts_of(&b_f).to_vec();
    if a.is_empty() || b.is_empty() {
        return json!({ "f": null, "problem": "short" });
    }
    let la = a.len() - 1;
    let dz = nf(&b[0], "z") - nf(&a[la], "z");
    if o.0 <= tol {
        if b[0].get("b").is_some_and(|v| js::truthy(Some(v))) {
            a[la]["b"] = b[0]["b"].clone();
        }
        b.remove(0);
    }
    if a.len() + b.len() < 2 {
        return json!({ "f": null, "problem": "short" });
    }
    a.extend(b);
    let mut out = with_pts(f, a);
    out["closed"] = json!(false);
    json!({ "f": out, "gap": o.0, "dz": dz, "problem": null })
}

/// `flattenElevations(f, {to, from, upTo})`: the vertices from `from` to `up_to` set to one height: `to` a number or `"first"`,
/// `"lowest"`, `"highest"`. The same line (a clone) when nothing changes.
pub fn flatten_elevations(f: &Value, to: &Value, from: Option<f64>, up_to: Option<f64>) -> Value {
    let p = pts_of(f);
    let n = p.len();
    let (from, up_to) = (from.unwrap_or(0.0), up_to.unwrap_or(n as f64 - 1.0));
    if !js::is_integer(from) || !js::is_integer(up_to) {
        return f.clone();
    }
    let i = max(0.0, min(from, up_to));
    let j = min(n as f64 - 1.0, max(from, up_to));
    let (iu, ju) = (i as usize, j as usize);
    let zs: Vec<f64> = if i <= j { p[iu..=ju.min(n.saturating_sub(1))].iter().map(|q| nf(q, "z")).collect() } else { Vec::new() };
    if zs.is_empty() {
        return f.clone();
    }
    let z = match to.as_str() {
        Some("first") => zs[0],
        Some("lowest") => zs.iter().copied().fold(f64::INFINITY, min),
        Some("highest") => zs.iter().copied().fold(f64::NEG_INFINITY, max),
        _ => match to {
            Value::Number(x) => x.as_f64().unwrap_or(f64::NAN),
            _ => f64::NAN,
        },
    };
    if !z.is_finite() || z.abs() >= 1e6 || zs.iter().all(|v| *v == z) {
        return f.clone();
    }
    let pts: Vec<Value> = p.iter().enumerate().map(|(k, q)| if k >= iu && k <= ju { set(q, "z", json!(z)) } else { q.clone() }).collect();
    with_pts(f, pts)
}

/// `addElevationPoint(f, station)` → `{f, v, problem}`: a vertex on the line at the height it has there, marked `ep`.
pub fn add_elevation_point(f: &Value, station: f64) -> Value {
    let st = stations(f);
    let l = st[st.len() - 1];
    if !(station > LEN) || !(station < l - LEN) {
        return json!({ "f": null, "v": -1, "problem": "range" });
    }
    if st.iter().any(|s| (s - station).abs() <= LEN) {
        return json!({ "f": null, "v": -1, "problem": "vertex" });
    }
    let sg = segments(f);
    let mut i = 0;
    while i + 1 < sg.len() && station > st[i + 1] {
        i += 1;
    }
    let Some(g) = insert_vertex(f, i, (station - st[i]) / sg[i].len) else { return json!({ "f": null, "v": -1, "problem": "full" }) };
    let mut pts: Vec<Value> = pts_of(&g).to_vec();
    pts[i + 1] = set(&pts[i + 1], "ep", json!(true));
    json!({ "f": with_pts(&g, pts), "v": i + 1, "problem": null })
}
