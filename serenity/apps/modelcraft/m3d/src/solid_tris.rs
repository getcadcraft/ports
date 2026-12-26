//! solids.js (the triangle helpers under the solid operations): bodies of a triangle soup (`shells`), point in a
//! closed body, the outer bodies, six times the signed volume, smooth-surface numbers (`smoothIds`), "no volume"
//! (`nothing`) and `softenSmooth` for a mesh definition. The manifold calls (`toManifold`, `trisOf`, `solidOp`) are
//! in `cc-io-m3d`.

use crate::def::Def;
use crate::js::round;
use crate::vec::P3;
use std::collections::HashMap;

pub type Tri = [P3; 3];
type Key = (i64, i64, i64);

/// The 1e-7 weld key of a point (`weld(p)`).
fn weld(p: &P3) -> Key {
    (round(p[0] * 1e7) as i64, round(p[1] * 1e7) as i64, round(p[2] * 1e7) as i64)
}
fn pair<T: Ord>(a: T, b: T) -> (T, T) {
    if a < b { (a, b) } else { (b, a) }
}

fn find(up: &mut [usize], mut i: usize) -> usize {
    while up[i] != i {
        let g = up[up[i]];
        up[i] = g;
        i = up[i];
    }
    i
}

/// Triangles → one list per body (triangles that share an edge belong together), bodies in order of their first triangle.
pub fn shells(tris: &[Tri]) -> Vec<Vec<Tri>> {
    let mut up: Vec<usize> = (0..tris.len()).collect();
    let mut edge: HashMap<(Key, Key), usize> = HashMap::new();
    for (i, tri) in tris.iter().enumerate() {
        let k = [weld(&tri[0]), weld(&tri[1]), weld(&tri[2])];
        for j in 0..3 {
            let (a, b) = (k[j], k[(j + 1) % 3]);
            if a == b {
                continue;
            }
            match edge.get(&pair(a, b)) {
                None => {
                    edge.insert(pair(a, b), i);
                }
                Some(&other) => {
                    let (fi, fo) = (find(&mut up, i), find(&mut up, other));
                    up[fi] = fo;
                }
            }
        }
    }
    let mut order: Vec<usize> = Vec::new();
    let mut at: HashMap<usize, usize> = HashMap::new();
    let mut out: Vec<Vec<Tri>> = Vec::new();
    for (i, tri) in tris.iter().enumerate() {
        let r = find(&mut up, i);
        let n = *at.entry(r).or_insert_with(|| {
            order.push(r);
            out.push(Vec::new());
            out.len() - 1
        });
        out[n].push(*tri);
    }
    out
}

/// Is `p` inside the closed body? A ray in a direction no drawn face is likely to hold: odd crossings = inside.
pub fn inside_body(p: P3, body: &[Tri]) -> bool {
    let d = [0.5718, 0.4673, 0.6742];
    let mut n = 0;
    for [a, b, c] in body {
        let e1 = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let e2 = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
        let h = [d[1] * e2[2] - d[2] * e2[1], d[2] * e2[0] - d[0] * e2[2], d[0] * e2[1] - d[1] * e2[0]];
        let det = e1[0] * h[0] + e1[1] * h[1] + e1[2] * h[2];
        if det == 0.0 {
            continue;
        }
        let s = [p[0] - a[0], p[1] - a[1], p[2] - a[2]];
        let u = (s[0] * h[0] + s[1] * h[1] + s[2] * h[2]) / det;
        if !(0.0..=1.0).contains(&u) {
            continue;
        }
        let q = [s[1] * e1[2] - s[2] * e1[1], s[2] * e1[0] - s[0] * e1[2], s[0] * e1[1] - s[1] * e1[0]];
        let v = (d[0] * q[0] + d[1] * q[1] + d[2] * q[2]) / det;
        if v < 0.0 || u + v > 1.0 {
            continue;
        }
        if (e2[0] * q[0] + e2[1] * q[1] + e2[2] * q[2]) / det > 0.0 {
            n += 1;
        }
    }
    n % 2 == 1
}

struct Info {
    lo: P3,
    hi: P3,
    samples: Vec<P3>,
}

/// The bodies that do not lie inside another one (up to 64 corners of each are tried, so bodies that only overlap stay).
pub fn outer_bodies(bodies: &[Vec<Tri>]) -> Vec<Vec<Tri>> {
    if bodies.len() < 2 {
        return bodies.to_vec();
    }
    let info: Vec<Info> = bodies
        .iter()
        .map(|body| {
            let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
            let mut idx: HashMap<Key, usize> = HashMap::new();
            let mut pts: Vec<P3> = Vec::new();
            for tri in body {
                for p in tri {
                    match idx.get(&weld(p)) {
                        Some(&i) => pts[i] = *p,
                        None => {
                            idx.insert(weld(p), pts.len());
                            pts.push(*p);
                        }
                    }
                    for k in 0..3 {
                        lo[k] = lo[k].min(p[k]);
                        hi[k] = hi[k].max(p[k]);
                    }
                }
            }
            let step = ((pts.len() as f64 / 64.0).ceil() as usize).max(1);
            Info { lo, hi, samples: pts.iter().enumerate().filter(|(i, _)| i % step == 0).map(|(_, p)| *p).collect() }
        })
        .collect();
    let within = |i: usize, j: usize| {
        (0..3).all(|k| info[i].lo[k] >= info[j].lo[k] - 1e-7 && info[i].hi[k] <= info[j].hi[k] + 1e-7)
            && info[i].samples.iter().all(|p| inside_body(*p, &bodies[j]))
    };
    (0..bodies.len())
        .filter(|&i| !(0..bodies.len()).any(|j| j != i && within(i, j) && !(j > i && within(j, i))))
        .map(|i| bodies[i].clone())
        .collect()
}

/// Six times the signed volume of a closed body, taken about its first corner.
pub fn volume6(body: &[Tri]) -> f64 {
    let Some(first) = body.first() else { return 0.0 };
    let o = first[0];
    let mut v = 0.0;
    for tri in body {
        let s = |p: &P3| [p[0] - o[0], p[1] - o[1], p[2] - o[2]];
        let (a, b, c) = (s(&tri[0]), s(&tri[1]), s(&tri[2]));
        v += a[0] * (b[1] * c[2] - b[2] * c[1]) + a[1] * (b[2] * c[0] - b[0] * c[2]) + a[2] * (b[0] * c[1] - b[1] * c[0]);
    }
    v
}

/// A piece with no volume to speak of (under 1e-15 m³: the skin two solids only touch along).
pub fn nothing(polys: &[Tri]) -> bool {
    volume6(polys).abs() / 6.0 < 1e-15
}

/// 0.15 MW.629: which triangles of one solid are one smooth surface (a bend under 25° at a shared edge). → (ids, next).
pub fn smooth_ids(tris: &[Tri], base: f64) -> (Vec<f64>, f64) {
    let mut up: Vec<usize> = (0..tris.len()).collect();
    let nrm: Vec<P3> = tris
        .iter()
        .map(|[a, b, c]| {
            let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
            let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
            let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
            let l = crate::js::hypot3(n[0], n[1], n[2]);
            let l = if l == 0.0 { 1.0 } else { l };
            [n[0] / l, n[1] / l, n[2] / l]
        })
        .collect();
    let cos = (25.0 * std::f64::consts::PI / 180.0).cos();
    let mut edge: HashMap<(Key, Key), Vec<usize>> = HashMap::new();
    let mut order: Vec<(Key, Key)> = Vec::new();
    for (i, tri) in tris.iter().enumerate() {
        let k = [weld(&tri[0]), weld(&tri[1]), weld(&tri[2])];
        for j in 0..3 {
            let (a, b) = (k[j], k[(j + 1) % 3]);
            if a == b {
                continue;
            }
            let e = pair(a, b);
            if !edge.contains_key(&e) {
                order.push(e);
            }
            edge.entry(e).or_default().push(i);
        }
    }
    for e in &order {
        let list = &edge[e];
        if list.len() != 2 {
            continue;
        }
        let (p, q) = (list[0], list[1]);
        if nrm[p][0] * nrm[q][0] + nrm[p][1] * nrm[q][1] + nrm[p][2] * nrm[q][2] > cos {
            let (fp, fq) = (find(&mut up, p), find(&mut up, q));
            up[fp] = fq;
        }
    }
    let mut num: HashMap<usize, f64> = HashMap::new();
    let mut ids = Vec::with_capacity(tris.len());
    for i in 0..tris.len() {
        let r = find(&mut up, i);
        let n = num.len() as f64;
        ids.push(*num.entry(r).or_insert(base + n));
    }
    (ids, base + num.len() as f64)
}

/// Edges between two triangles of one smooth input surface turn soft (0.15 MW.629); edges where different surfaces
/// meet stay as they were. → the edges to merge (every soft edge when `ids` is `None`).
pub fn soften_smooth(nd: &mut Def, polys: &[Tri], ids: Option<&[f64]>) -> Vec<f64> {
    let Some(ids) = ids else { return nd.edges.iter().filter(|(_, e)| e.soft).map(|(id, _)| id).collect() };
    let at = |p: &P3| (round(p[0] * 1e5) as i64, round(p[1] * 1e5) as i64, round(p[2] * 1e5) as i64);
    let sorted = |mut v: Vec<Key>| {
        v.sort();
        v
    };
    let mut by_tri: HashMap<Vec<Key>, f64> = HashMap::new();
    for (i, tri) in polys.iter().enumerate() {
        by_tri.insert(sorted(tri.iter().map(at).collect()), ids[i]);
    }
    let mut of: HashMap<u64, f64> = HashMap::new();
    for (fid, f) in nd.faces.iter() {
        if f.loops.len() != 1 || f.loops[0].len() != 3 {
            continue;
        }
        let pts: Option<Vec<Key>> = f.loops[0].iter().map(|v| nd.verts.get(*v).map(at)).collect();
        if let Some(id) = pts.and_then(|p| by_tri.get(&sorted(p))) {
            of.insert(fid.to_bits(), *id);
        }
    }
    let ekey = |a: f64, b: f64| if a < b { (a.to_bits(), b.to_bits()) } else { (b.to_bits(), a.to_bits()) };
    let mut ef: HashMap<(u64, u64), Vec<f64>> = HashMap::new();
    for (fid, f) in nd.faces.iter() {
        let Some(l) = f.loops.first() else { continue };
        for i in 0..l.len() {
            ef.entry(ekey(l[i], l[(i + 1) % l.len()])).or_default().push(fid);
        }
    }
    let mut plane: HashMap<u64, (P3, f64)> = HashMap::new();
    let mut flat: HashMap<u64, bool> = HashMap::new();
    for (i, [a, b, c]) in polys.iter().enumerate() {
        let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
        let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
        let l = crate::js::hypot3(n[0], n[1], n[2]);
        if l == 0.0 || l.is_nan() {
            continue;
        }
        let nn = [n[0] / l, n[1] / l, n[2] / l];
        let d = nn[0] * a[0] + nn[1] * a[1] + nn[2] * a[2];
        let key = ids[i].to_bits();
        match plane.get(&key) {
            None => {
                plane.insert(key, (nn, d));
                flat.insert(key, true);
            }
            Some((qn, qd)) => {
                if nn[0] * qn[0] + nn[1] * qn[1] + nn[2] * qn[2] < 1.0 - 1e-9 || (d - qd).abs() > 1e-6 {
                    flat.insert(key, false);
                }
            }
        }
    }
    let curved = |f: f64| of.get(&f.to_bits()).is_some_and(|id| flat.get(&id.to_bits()) == Some(&false));
    let mut merge = Vec::new();
    for (eid, e) in nd.edges.iter_mut() {
        let fs = ef.get(&ekey(e.a, e.b)).cloned().unwrap_or_default();
        if fs.len() != 2 {
            continue;
        }
        let (o0, o1) = (of.get(&fs[0].to_bits()), of.get(&fs[1].to_bits()));
        if o0.is_some() && o0 == o1 {
            e.soft = true;
            if o0.is_some_and(|id| flat.get(&id.to_bits()) == Some(&true)) {
                merge.push(eid);
            }
        } else if e.soft && !curved(fs[0]) && !curved(fs[1]) {
            merge.push(eid);
        }
    }
    merge
}
