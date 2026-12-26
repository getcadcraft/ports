//! near-mc.js: Find nearby (0.16 MW.1196). Every object at one level of the model that lies within a distance of a
//! chosen object, nearest first. The distance is the least gap between the SURFACES (triangle sets), in metres; the
//! boxes of the objects are only the first filter. `triDist` is Ericson's closest points of two triangles.

use std::collections::HashMap;

use crate::bvh::BoxTree;
use crate::model::Model;
use crate::vec::det3;
use crate::{Error, Res};

const TOUCH: f64 = 1e-6;
type P3 = [f64; 3];

fn sub(a: P3, b: P3) -> P3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn dot(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: P3, b: P3) -> P3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn at(a: &[f64], k: usize) -> P3 {
    [a[k * 3], a[k * 3 + 1], a[k * 3 + 2]]
}

/// `closestOnTri(p, a, b, c)`: the closest point of triangle abc to p (Ericson).
pub fn closest_on_tri(p: P3, a: P3, b: P3, c: P3) -> P3 {
    let (ab, ac, ap) = (sub(b, a), sub(c, a), sub(p, a));
    let (d1, d2) = (dot(ab, ap), dot(ac, ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return a;
    }
    let bp = sub(p, b);
    let (d3, d4) = (dot(ab, bp), dot(ac, bp));
    if d3 >= 0.0 && d4 <= d3 {
        return b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let v = d1 / (d1 - d3);
        return [a[0] + ab[0] * v, a[1] + ab[1] * v, a[2] + ab[2] * v];
    }
    let cp = sub(p, c);
    let (d5, d6) = (dot(ab, cp), dot(ac, cp));
    if d6 >= 0.0 && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let w = d2 / (d2 - d6);
        return [a[0] + ac[0] * w, a[1] + ac[1] * w, a[2] + ac[2] * w];
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && d4 - d3 >= 0.0 && d5 - d6 >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return [b[0] + (c[0] - b[0]) * w, b[1] + (c[1] - b[1]) * w, b[2] + (c[2] - b[2]) * w];
    }
    let den = 1.0 / (va + vb + vc);
    let (v, w) = (vb * den, vc * den);
    [a[0] + ab[0] * v + ac[0] * w, a[1] + ab[1] * v + ac[1] * w, a[2] + ab[2] * v + ac[2] * w]
}

/// `closestSegSeg(p1, q1, p2, q2)`: the closest points of two segments (Ericson).
pub fn closest_seg_seg(p1: P3, q1: P3, p2: P3, q2: P3) -> (P3, P3) {
    let (d1, d2, r) = (sub(q1, p1), sub(q2, p2), sub(p1, p2));
    let (a, e, f) = (dot(d1, d1), dot(d2, d2), dot(d2, r));
    let clamp = |x: f64| {
        if x < 0.0 {
            0.0
        } else if x > 1.0 {
            1.0
        } else {
            x
        }
    };
    let (s, t);
    if a <= 1e-24 && e <= 1e-24 {
        s = 0.0;
        t = 0.0;
    } else if a <= 1e-24 {
        s = 0.0;
        t = clamp(f / e);
    } else {
        let c = dot(d1, r);
        if e <= 1e-24 {
            t = 0.0;
            s = clamp(-c / a);
        } else {
            let (b, den) = (dot(d1, d2), a * e - dot(d1, d2) * dot(d1, d2));
            let mut ss = if den > 1e-24 * a * e { clamp((b * f - c * e) / den) } else { 0.0 };
            let mut tt = (b * ss + f) / e;
            if tt < 0.0 {
                tt = 0.0;
                ss = clamp(-c / a);
            } else if tt > 1.0 {
                tt = 1.0;
                ss = clamp((b - c) / a);
            }
            s = ss;
            t = tt;
        }
    }
    ([p1[0] + d1[0] * s, p1[1] + d1[1] * s, p1[2] + d1[2] * s], [p2[0] + d2[0] * t, p2[1] + d2[1] * t, p2[2] + d2[2] * t])
}

/// `segTri(p, q, a, b, c)`: where the segment pq crosses triangle abc, or None.
pub fn seg_tri(p: P3, q: P3, a: P3, b: P3, c: P3) -> Option<P3> {
    let (d, e1, e2) = (sub(q, p), sub(b, a), sub(c, a));
    let h = cross(d, e2);
    let det = dot(e1, h);
    if det.abs() < 1e-30 {
        return None;
    }
    let f = 1.0 / det;
    let s = sub(p, a);
    let u = f * dot(s, h);
    if !(-1e-12..=1.0 + 1e-12).contains(&u) {
        return None;
    }
    let qv = cross(s, e1);
    let v = f * dot(d, qv);
    if v < -1e-12 || u + v > 1.0 + 1e-12 {
        return None;
    }
    let tt = f * dot(e2, qv);
    if !(-1e-12..=1.0 + 1e-12).contains(&tt) {
        return None;
    }
    Some([p[0] + d[0] * tt, p[1] + d[1] * tt, p[2] + d[2] * tt])
}

fn d2of(a: P3, b: P3) -> f64 {
    (a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)
}

/// What `triDist` gives: the distance, a point on each triangle, and whether they cross.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TriDist {
    pub d: f64,
    pub pa: P3,
    pub pb: P3,
    pub hit: bool,
}

/// `triDist(A, B)`: the least distance between two triangles (each 9 numbers).
pub fn tri_dist(a9: &[f64], b9: &[f64]) -> TriDist {
    let a = [at(a9, 0), at(a9, 1), at(a9, 2)];
    let b = [at(b9, 0), at(b9, 1), at(b9, 2)];
    for i in 0..3 {
        let x = seg_tri(a[i], a[(i + 1) % 3], b[0], b[1], b[2]).or_else(|| seg_tri(b[i], b[(i + 1) % 3], a[0], a[1], a[2]));
        if let Some(x) = x {
            return TriDist { d: 0.0, pa: x, pb: x, hit: true };
        }
    }
    let (mut best, mut pa, mut pb) = (f64::INFINITY, [f64::NAN; 3], [f64::NAN; 3]);
    let mut take = |x: P3, y: P3| {
        let k = d2of(x, y);
        if k < best {
            best = k;
            pa = x;
            pb = y;
        }
    };
    for i in 0..3 {
        take(a[i], closest_on_tri(a[i], b[0], b[1], b[2]));
        let c = closest_on_tri(b[i], a[0], a[1], a[2]);
        take(c, b[i]);
        for j in 0..3 {
            let (x, y) = closest_seg_seg(a[i], a[(i + 1) % 3], b[j], b[(j + 1) % 3]);
            take(x, y);
        }
    }
    TriDist { d: best.sqrt(), pa, pb, hit: false }
}

/// One placement's world triangles (9 numbers each) and box.
struct Obj {
    tris: Vec<f64>,
    min: P3,
    max: P3,
    tree: Option<BoxTree>,
}

fn collect(model: &Model, level: &[f64]) -> Res<(Vec<f64>, Vec<(f64, Option<String>, String)>, HashMap<u64, Obj>, usize)> {
    let ctx = model.context(level).ok_or(Error::Type)?;
    let def = model.defs.get(&ctx.def).ok_or(Error::Type)?;
    let hidden: Vec<f64> = def.insts.iter().filter(|(_, i)| i.hidden).map(|(id, _)| id).collect();
    let insts: Vec<(f64, Option<String>, String)> = def.insts.iter().map(|(id, i)| (id, i.name.clone(), i.def.clone())).collect();
    let n = level.len();
    let mut order: Vec<f64> = Vec::new();
    let mut lists: HashMap<u64, Vec<f64>> = HashMap::new();
    model.walk("root", &crate::vec::IDENT, &mut |d, wm, path, _| {
        if path.len() <= n || level.iter().enumerate().any(|(k, p)| path[k] != *p) {
            return true;
        }
        let key = path[n];
        if hidden.contains(&key) {
            return true;
        }
        let mirror = det3(wm) < 0.0;
        let p = |q: P3| -> P3 {
            [
                wm[0] * q[0] + wm[4] * q[1] + wm[8] * q[2] + wm[12],
                wm[1] * q[0] + wm[5] * q[1] + wm[9] * q[2] + wm[13],
                wm[2] * q[0] + wm[6] * q[1] + wm[10] * q[2] + wm[14],
            ]
        };
        let mut put = |corners: [P3; 3]| {
            let l = lists.entry(key.to_bits()).or_insert_with(|| {
                order.push(key);
                Vec::new()
            });
            for c in corners {
                l.extend_from_slice(&c);
            }
        };
        if let Some(mesh) = &d.mesh {
            let t = mesh.triangulate(false);
            for k in (0..t.tri.len()).step_by(3) {
                let v = |h: i32| p(mesh.pos(mesh.half_edge_vertex(h)));
                let seq = if mirror { [t.tri[k], t.tri[k + 2], t.tri[k + 1]] } else { [t.tri[k], t.tri[k + 1], t.tri[k + 2]] };
                put([v(seq[0]), v(seq[1]), v(seq[2])]);
            }
        } else {
            for (_, f) in d.faces.iter() {
                for t in crate::def::face_tris(d, f) {
                    let mut l = [d.v(t[0]), d.v(t[1]), d.v(t[2])];
                    if mirror {
                        l.reverse();
                    }
                    put([p(l[0]), p(l[1]), p(l[2])]);
                }
            }
        }
        true
    });
    let mut objs: HashMap<u64, Obj> = HashMap::new();
    for key in &order {
        let Some(tris) = lists.remove(&key.to_bits()) else { continue };
        let (mut min, mut max) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        for i in (0..tris.len()).step_by(3) {
            for k in 0..3 {
                let v = tris[i + k];
                if v < min[k] {
                    min[k] = v;
                }
                if v > max[k] {
                    max[k] = v;
                }
            }
        }
        objs.insert(key.to_bits(), Obj { tris, min, max, tree: None });
    }
    Ok((hidden, insts, objs, n))
}

fn box_gap(p: &Obj, q: &Obj) -> f64 {
    let mut s = 0.0;
    for k in 0..3 {
        let g = crate::js::max(crate::js::max(p.min[k] - q.max[k], q.min[k] - p.max[k]), 0.0);
        s += g * g;
    }
    s.sqrt()
}

fn tree_of(o: &mut Obj) -> &BoxTree {
    let tris = &o.tris;
    o.tree.get_or_insert_with(|| {
        let n = tris.len() / 9;
        let mut b = vec![0.0; n * 6];
        for i in 0..n {
            for k in 0..3 {
                let v = [tris[i * 9 + k], tris[i * 9 + 3 + k], tris[i * 9 + 6 + k]];
                b[i * 6 + k] = crate::js::min(crate::js::min(v[0], v[1]), v[2]);
                b[i * 6 + 3 + k] = crate::js::max(crate::js::max(v[0], v[1]), v[2]);
            }
        }
        BoxTree::new(&b)
    })
}

/// `objDist(P, Q, limit)`: the least distance between two objects' surfaces, looked for only up to `limit` (None when
/// it is over).
fn obj_dist(p: &mut Obj, q: &mut Obj, limit: f64) -> Option<TriDist> {
    let swap = p.tris.len() > q.tris.len();
    let (s, l): (&Obj, &mut Obj) = if swap { (&*q, p) } else { (&*p, q) };
    let n = s.tris.len() / 9;
    let mut best = limit + 1e-12;
    let mut found: Option<TriDist> = None;
    let ltris = l.tris.clone();
    let tree = tree_of(l);
    let mut i = 0;
    while i < n && best > 0.0 {
        let t = &s.tris[i * 9..i * 9 + 9];
        let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        for v in 0..3 {
            for k in 0..3 {
                let x = t[v * 3 + k];
                if x < lo[k] {
                    lo[k] = x;
                }
                if x > hi[k] {
                    hi[k] = x;
                }
            }
        }
        let g = if best == f64::INFINITY { 0.0 } else { best };
        tree.box_query([lo[0] - g, lo[1] - g, lo[2] - g], [hi[0] + g, hi[1] + g, hi[2] + g], |j| {
            let j = j as usize;
            let r = tri_dist(t, &ltris[j * 9..j * 9 + 9]);
            if r.d <= best {
                best = r.d;
                found = Some(r);
            }
            best <= 0.0
        });
        i += 1;
    }
    found.map(|f| if swap { TriDist { d: f.d, pa: f.pb, pb: f.pa, hit: f.hit } } else { f })
}

/// One row of `nearObjects`.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub id: f64,
    pub name: String,
    pub distance: f64,
    pub point_a: P3,
    pub point_b: P3,
    pub touching: bool,
}
/// What `nearObjects` gives.
#[derive(Clone, Debug, PartialEq)]
pub struct Near {
    pub rows: Vec<Row>,
    pub checked: f64,
    pub skipped: f64,
    pub found: bool,
}

fn utf16_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    a.encode_utf16().cmp(b.encode_utf16())
}

/// `nearObjects(model, id, distance, {level})`: every other object at the level within `distance` of object `id`.
pub fn near_objects(model: &Model, id: f64, distance: f64, level: &[f64]) -> Res<Near> {
    let (_hidden, insts, mut objs, _n) = collect(model, level)?;
    let mut rows: Vec<Row> = Vec::new();
    let (mut checked, mut skipped) = (0.0, 0.0);
    let me_key = id.to_bits();
    let has_me = objs.contains_key(&me_key);
    for (iid, name, def) in &insts {
        if *iid == id {
            continue;
        }
        if !objs.contains_key(&iid.to_bits()) {
            skipped += 1.0;
            continue;
        }
        checked += 1.0;
        if !has_me {
            continue;
        }
        let (Some(mut me), Some(mut o)) = (objs.remove(&me_key), objs.remove(&iid.to_bits())) else { continue };
        let gap = box_gap(&me, &o);
        let r = if gap > distance { None } else { obj_dist(&mut me, &mut o, distance) };
        objs.insert(me_key, me);
        objs.insert(iid.to_bits(), o);
        let Some(r) = r else { continue };
        if r.d > distance {
            continue;
        }
        let touching = r.hit || r.d < TOUCH;
        let nm = name
            .clone()
            .filter(|n| !n.is_empty())
            .or_else(|| model.defs.get(def).map(|d| d.name.clone()).filter(|n| !n.is_empty()))
            .unwrap_or_default();
        rows.push(Row { id: *iid, name: nm, distance: if touching { 0.0 } else { r.d }, point_a: r.pa, point_b: r.pb, touching });
    }
    rows.sort_by(|a, b| {
        let d = a.distance - b.distance;
        if d != 0.0 && !d.is_nan() {
            return d.partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal);
        }
        utf16_cmp(&a.name, &b.name)
    });
    Ok(Near { rows, checked, skipped, found: has_me })
}
