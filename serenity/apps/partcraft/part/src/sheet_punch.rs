//! sheet-punch.js — MW.1676: a solid body as the tool of a formed shape (DOM-free). The body's triangles are copied into
//! the step: `punch = { v: [x, y, z, …], i: [a, b, c, …], g: [face number per triangle], rest: face number,
//! through: [face numbers], from: null | { min, max } }`.
//!
//! The local frame stands the punch on its rest face: the face at z = 0, the punch toward +z, the long side of the
//! face's outline along x, the middle of that outline at the origin. Tools (the wall fills z = 0 … th): `cut` the punch
//! itself reaching eps below the wall; `add` the punch grown by th all round (the Minkowski sum with a ball), above the
//! wall only; a face that cuts through has that metal cut away beyond its plane.

use crate::i18n::F;
use crate::js;
use crate::jv;
use crate::sheet_form_words::form_words;
use cc_manifold::{CrossSection, FillRule, JoinType, Manifold, Mesh};
use serde_json::Value;
use std::collections::{HashMap, HashSet};

/// `PUNCH_MAX_TRIS`.
pub const PUNCH_MAX_TRIS: usize = 4000;

type V3 = [f64; 3];

fn finite(v: Option<&Value>, lo: f64, hi: f64) -> bool {
    jv::finite(v).is_some_and(|x| x >= lo && x <= hi)
}
fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn unit(a: V3) -> V3 {
    let l = js::hypot3(a[0], a[1], a[2]);
    let l = if l == 0.0 || l.is_nan() { 1.0 } else { l };
    [a[0] / l, a[1] / l, a[2] / l]
}
fn n4(v: f64) -> F {
    F::N(js::fixed_num(v, 3))
}
/// A comparator result as a JS sort reads it: a number, sign decides.
fn ord(x: f64) -> core::cmp::Ordering {
    if x > 0.0 {
        core::cmp::Ordering::Greater
    } else if x < 0.0 {
        core::cmp::Ordering::Less
    } else {
        core::cmp::Ordering::Equal
    }
}

/// A punch: the body's triangles and what the person chose on it.
#[derive(Clone, Debug, PartialEq)]
pub struct Punch {
    pub v: Vec<f64>,
    pub i: Vec<usize>,
    pub g: Vec<usize>,
    pub rest: usize,
    pub through: Vec<usize>,
    pub from: Option<([f64; 3], [f64; 3])>,
}

impl Punch {
    /// A punch read from JSON (as `punchNumbersOk` has accepted it).
    pub fn from_json(p: &Value) -> Option<Punch> {
        let nums = |k: &str| -> Vec<f64> { jv::arr(p.get(k)).iter().map(|x| jv::as_num(Some(x)).unwrap_or(f64::NAN)).collect() };
        let idx = |k: &str| -> Vec<usize> { nums(k).into_iter().map(|x| js::usize_of(js::i64_of(x))).collect() };
        if !p.is_object() {
            return None;
        }
        let tri = |a: Option<&Value>| -> [f64; 3] {
            let a = jv::arr(a);
            [0, 1, 2].map(|k| jv::as_num(a.get(k)).unwrap_or(f64::NAN))
        };
        let from = p.get("from").filter(|f| jv::truthy(Some(f))).map(|f| (tri(f.get("min")), tri(f.get("max"))));
        Some(Punch {
            v: nums("v"),
            i: idx("i"),
            g: idx("g"),
            rest: js::usize_of(js::i64_of(jv::n(p, "rest"))),
            through: idx("through"),
            from,
        })
    }
    /// The JSON the JS writes (`copyPunch`'s shape).
    pub fn to_json(&self) -> Value {
        let nums = |xs: &[f64]| Value::Array(xs.iter().map(|x| jv::num(*x)).collect());
        let idx = |xs: &[usize]| Value::Array(xs.iter().map(|x| jv::unum(*x)).collect());
        jv::obj(vec![
            ("v", nums(&self.v)),
            ("i", idx(&self.i)),
            ("g", idx(&self.g)),
            ("rest", jv::unum(self.rest)),
            ("through", idx(&self.through)),
            (
                "from",
                match &self.from {
                    Some((a, b)) => jv::obj(vec![("min", jv::nums(a)), ("max", jv::nums(b))]),
                    None => Value::Null,
                },
            ),
        ])
    }
}

/// `punchNumbersOk(p)`: true when the punch read from a file is well formed (its shape is judged at build time).
pub fn punch_numbers_ok(p: &Value) -> bool {
    if p.is_null() {
        return true;
    }
    if !p.is_object() {
        return false;
    }
    let (Some(v), Some(i), Some(g)) = (jv::as_arr(p.get("v")), jv::as_arr(p.get("i")), jv::as_arr(p.get("g"))) else { return false };
    if v.len() % 3 != 0 || i.len() % 3 != 0 || v.len() < 12 || v.len() > PUNCH_MAX_TRIS * 9 || i.len() < 12 || i.len() > PUNCH_MAX_TRIS * 3
    {
        return false;
    }
    let nv = js::f(v.len() / 3);
    if !v.iter().all(|x| finite(Some(x), -1e5, 1e5)) || !i.iter().all(|x| jv::int(Some(x)).is_some_and(|x| x >= 0.0 && x < nv)) {
        return false;
    }
    let face = |x: Option<&Value>| jv::int(x).is_some_and(|x| x >= 0.0 && x < js::f(PUNCH_MAX_TRIS));
    let Some(through) = jv::as_arr(p.get("through")) else { return false };
    if g.len() != i.len() / 3
        || !g.iter().all(|x| face(Some(x)))
        || !face(p.get("rest"))
        || through.len() > 64
        || !through.iter().all(|x| face(Some(x)))
    {
        return false;
    }
    let tri = |a: Option<&Value>| jv::as_arr(a).is_some_and(|a| a.len() == 3 && a.iter().all(|x| finite(Some(x), -1e7, 1e7)));
    match p.get("from") {
        None | Some(Value::Null) => true,
        Some(f) => jv::truthy(Some(f)) && tri(f.get("min")) && tri(f.get("max")),
    }
}

/// `copyPunch(p)`: a clean copy (only the known fields).
pub fn copy_punch(p: &Punch) -> Punch {
    p.clone()
}

/// A mesh as `capturePunch` and `meshBodies` read it: positions, indices, and the face number of each triangle.
#[derive(Clone, Debug, Default)]
pub struct BodyMesh {
    pub positions: Vec<f64>,
    pub indices: Vec<usize>,
    pub tri_face: Option<Vec<f64>>,
}

fn nt(m: &BodyMesh) -> usize {
    m.indices.len() / 3
}

fn find(root: &mut [usize], mut i: usize) -> usize {
    while root[i] != i {
        let g = root[root[i]];
        root[i] = g;
        i = root[i];
    }
    i
}

fn key_text(x: f64) -> String {
    js::num_str(x + 0.0)
}

/// `capturePunch(mesh, seed)`: one connected body out of a build's mesh: the triangles that hang together with triangle
/// `seed`. → the punch, or the refusal in words.
pub fn capture_punch(mesh: &BodyMesh, seed: usize) -> Result<Punch, String> {
    let n_tri = nt(mesh);
    let mut ids: HashMap<String, usize> = HashMap::new();
    let mut verts: Vec<[f64; 3]> = Vec::new();
    let mut key = |k: usize| -> usize {
        let q = [0, 1, 2].map(|a| js::round(mesh.positions.get(k * 3 + a).copied().unwrap_or(f64::NAN) * 1e5) / 1e5);
        let s = q.iter().map(|x| key_text(*x)).collect::<Vec<_>>().join(",");
        if let Some(n) = ids.get(&s) {
            return *n;
        }
        let n = verts.len();
        ids.insert(s, n);
        verts.push(q);
        n
    };
    let mut tris: Vec<[usize; 3]> = Vec::new();
    for t in 0..n_tri {
        tris.push([key(mesh.indices[t * 3]), key(mesh.indices[t * 3 + 1]), key(mesh.indices[t * 3 + 2])]);
    }
    let mut root: Vec<usize> = (0..verts.len()).collect();
    for [a, b, c] in &tris {
        let (fa, fb) = (find(&mut root, *a), find(&mut root, *b));
        root[fa] = fb;
        let (fb, fc) = (find(&mut root, *b), find(&mut root, *c));
        root[fb] = fc;
    }
    let first = tris.get(seed).ok_or_else(|| "capturePunch: no such triangle".to_string())?[0];
    let home = find(&mut root, first);
    let mut mine: Vec<usize> = Vec::new();
    for t in 0..n_tri {
        let a = find(&mut root, tris[t][0]);
        let distinct = tris[t][0] != tris[t][1] && tris[t][0] != tris[t][2] && tris[t][1] != tris[t][2];
        if a == home && distinct {
            mine.push(t);
        }
    }
    if mine.len() > PUNCH_MAX_TRIS {
        return Err(form_words("sheet.form.err.body_big", &[("max", F::N(js::f(PUNCH_MAX_TRIS)))]));
    }
    let mut used: HashMap<usize, usize> = HashMap::new();
    let (mut v, mut i, mut g) = (Vec::new(), Vec::new(), Vec::new());
    let mut face_no: Vec<f64> = Vec::new();
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    for t in mine {
        for k in tris[t] {
            let n = match used.get(&k) {
                Some(n) => *n,
                None => {
                    let n = used.len();
                    used.insert(k, n);
                    v.extend(verts[k]);
                    for a in 0..3 {
                        min[a] = js::min(min[a], verts[k][a]);
                        max[a] = js::max(max[a], verts[k][a]);
                    }
                    n
                }
            };
            i.push(n);
        }
        let f = mesh.tri_face.as_ref().map_or(-1.0, |tf| tf.get(t).copied().unwrap_or(f64::NAN));
        let pos = match face_no.iter().position(|x| *x == f || (x.is_nan() && f.is_nan())) {
            Some(p) => p,
            None => {
                face_no.push(f);
                face_no.len() - 1
            }
        };
        g.push(pos);
    }
    let mut punch = Punch { v, i, g, rest: 0, through: Vec::new(), from: Some((min, max)) };
    punch.rest = default_rest(&punch);
    Ok(punch)
}

fn pts(p: &Punch) -> Vec<V3> {
    (0..p.v.len() / 3).map(|k| [p.v[k * 3], p.v[k * 3 + 1], p.v[k * 3 + 2]]).collect()
}

/// A face of a punch: its number, area-weighted outward normal, whether it is flat, its area, vertices and triangles.
#[derive(Clone, Debug)]
pub struct PunchFace {
    pub g: usize,
    pub n: V3,
    pub sum: V3,
    pub flat: bool,
    pub area: f64,
    /// vertex indices in the order the JS `Set` holds them
    pub verts: Vec<usize>,
    pub tris: Vec<[usize; 3]>,
    pub o: V3,
}

/// `punchFaces(p, verts)`: the faces of a punch.
pub fn punch_faces(p: &Punch, verts: &[V3]) -> Vec<PunchFace> {
    struct Acc {
        g: usize,
        sum: V3,
        area: f64,
        verts: Vec<usize>,
        seen: HashSet<usize>,
        tris: Vec<[usize; 3]>,
    }
    let mut by: Vec<Acc> = Vec::new();
    for t in 0..p.g.len() {
        let [a, b, c] = [0, 1, 2].map(|k| p.i.get(t * 3 + k).copied().unwrap_or(0));
        let (Some(va), Some(vb), Some(vc)) = (verts.get(a), verts.get(b), verts.get(c)) else { continue };
        let x = cross(sub(*vb, *va), sub(*vc, *va));
        let area = js::hypot3(x[0], x[1], x[2]) / 2.0;
        let pos = match by.iter().position(|f| f.g == p.g[t]) {
            Some(i) => i,
            None => {
                by.push(Acc { g: p.g[t], sum: [0.0; 3], area: 0.0, verts: Vec::new(), seen: HashSet::new(), tris: Vec::new() });
                by.len() - 1
            }
        };
        let f = &mut by[pos];
        for k in 0..3 {
            f.sum[k] += x[k] / 2.0;
        }
        f.area += area;
        for q in [a, b, c] {
            if f.seen.insert(q) {
                f.verts.push(q);
            }
        }
        f.tris.push([a, b, c]);
    }
    let mut out: Vec<PunchFace> = by
        .into_iter()
        .map(|f| {
            let n = unit(f.sum);
            let o = f.verts.first().and_then(|k| verts.get(*k)).copied().unwrap_or([f64::NAN; 3]);
            let flat = f.verts.iter().all(|k| verts.get(*k).is_some_and(|q| js::abs(dot(sub(*q, o), n)) < 2e-3));
            PunchFace { g: f.g, n, sum: f.sum, flat, area: f.area, verts: f.verts, tris: f.tris, o }
        })
        .collect();
    out.sort_by_key(|a| a.g);
    out
}

/// `defaultRest(p)`: the flat face the punch would stand on: the largest flat one with all the body on one side of it.
pub fn default_rest(p: &Punch) -> usize {
    let verts = pts(p);
    let mut ok: Vec<PunchFace> =
        punch_faces(p, &verts).into_iter().filter(|f| f.flat && verts.iter().all(|q| dot(sub(*q, f.o), f.n) < 2e-3)).collect();
    ok.sort_by(|a, b| {
        let d = b.area - a.area;
        if d != 0.0 && !d.is_nan() { ord(d) } else { ord(a.n[2] - b.n[2]) }
    });
    ok.first().map_or(0, |f| f.g)
}

fn hull2(l: &[[f64; 2]]) -> Vec<[f64; 2]> {
    let mut p: Vec<[f64; 2]> = l.to_vec();
    p.sort_by(|a, b| {
        let d = a[0] - b[0];
        if d != 0.0 && !d.is_nan() { ord(d) } else { ord(a[1] - b[1]) }
    });
    let turn = |o: [f64; 2], a: [f64; 2], b: [f64; 2]| (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0]);
    let half = |list: &[[f64; 2]]| -> Vec<[f64; 2]> {
        let mut h: Vec<[f64; 2]> = Vec::new();
        for q in list {
            while h.len() > 1 && turn(h[h.len() - 2], h[h.len() - 1], *q) <= 1e-10 {
                h.pop();
            }
            h.push(*q);
        }
        h.pop();
        h
    };
    let mut out = half(&p);
    let mut rev = p.clone();
    rev.reverse();
    out.extend(half(&rev));
    out
}

/// The punch in its local frame.
#[derive(Clone, Debug)]
pub struct PunchLocal {
    pub verts: Vec<V3>,
    pub tris: Vec<[usize; 3]>,
    pub faces: Vec<PunchFace>,
    pub size: [f64; 2],
    pub height: f64,
    pub rest: usize,
    pub through: Vec<usize>,
}

/// `punchLocal(p)`: the punch in its local frame, or the refusal in words.
pub fn punch_local(p: &Punch) -> Result<PunchLocal, String> {
    let verts = pts(p);
    let faces = punch_faces(p, &verts);
    let Some(rest) = faces.iter().find(|f| f.g == p.rest) else { return Err(form_words("sheet.form.err.body_rest", &[])) };
    if !rest.flat {
        return Err(form_words("sheet.form.err.body_rest", &[]));
    }
    let z = rest.n.map(|x| -x);
    let seed = if js::abs(z[0]) < 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] };
    let sd = dot(seed, z);
    let a = unit(sub(seed, z.map(|zz| zz * sd)));
    let b = cross(z, a);
    let flat: Vec<[f64; 2]> = rest.verts.iter().map(|k| [dot(verts[*k], a), dot(verts[*k], b)]).collect();
    let h = hull2(&flat);
    let boxof = |cx: f64, cy: f64| -> [f64; 4] {
        let us: Vec<f64> = h.iter().map(|r| r[0] * cx + r[1] * cy).collect();
        let vs: Vec<f64> = h.iter().map(|r| -r[0] * cy + r[1] * cx).collect();
        [js::min_of(us.iter().copied()), js::max_of(us.iter().copied()), js::min_of(vs.iter().copied()), js::max_of(vs.iter().copied())]
    };
    let mut best: Option<(f64, f64, f64, [f64; 4])> = None;
    for k in 0..h.len() {
        let q = h[(k + 1) % h.len()];
        let l = js::hypot2(q[0] - h[k][0], q[1] - h[k][1]);
        if l < 1e-9 {
            continue;
        }
        let mut dx = (q[0] - h[k][0]) / l;
        let mut dy = (q[1] - h[k][1]) / l;
        let mut bb = boxof(dx, dy);
        if bb[1] - bb[0] < bb[3] - bb[2] - 1e-6 {
            (dx, dy) = (-dy, dx);
            bb = boxof(dx, dy);
        }
        if dx < -1e-9 || (js::abs(dx) <= 1e-9 && dy < 0.0) {
            dx = -dx;
            dy = -dy;
            bb = boxof(dx, dy);
        }
        let area = (bb[1] - bb[0]) * (bb[3] - bb[2]);
        if best.as_ref().is_none_or(|b| area < b.0 - 1e-6) {
            best = Some((area, dx, dy, bb));
        }
    }
    let Some((_, dx, dy, bb)) = best else { return Err(form_words("sheet.form.err.body_rest", &[])) };
    let x = unit([0, 1, 2].map(|k| a[k] * dx + b[k] * dy));
    let y = cross(z, x);
    let cx = (bb[0] + bb[1]) / 2.0;
    let cy = (bb[2] + bb[3]) / 2.0;
    let first = rest.verts.first().copied().unwrap_or(0);
    let z0 = dot(verts[first], z);
    let local: Vec<V3> = verts
        .iter()
        .map(|q| {
            let zz = dot(*q, z) - z0;
            [dot(*q, x) - cx, dot(*q, y) - cy, if js::abs(zz) < 2e-3 { 0.0 } else { zz }]
        })
        .collect();
    let turned = punch_faces(p, &local);
    let tris: Vec<[usize; 3]> = (0..p.g.len()).map(|t| [p.i[t * 3], p.i[t * 3 + 1], p.i[t * 3 + 2]]).collect();
    let height = js::max_of(local.iter().map(|q| q[2]));
    Ok(PunchLocal {
        verts: local,
        tris,
        faces: turned,
        size: [bb[1] - bb[0], bb[3] - bb[2]],
        height,
        rest: p.rest,
        through: p.through.clone(),
    })
}

/// `closedSolid({ verts, tris })`: one closed solid: every edge met once each way, one connected piece, a positive volume.
pub fn closed_solid(verts: &[V3], tris: &[[usize; 3]]) -> bool {
    let mut edges: HashMap<(usize, usize), usize> = HashMap::new();
    for t in tris {
        for k in 0..3 {
            *edges.entry((t[k], t[(k + 1) % 3])).or_insert(0) += 1;
        }
    }
    for ((a, b), n) in &edges {
        if *n != 1 || edges.get(&(*b, *a)) != Some(&1) {
            return false;
        }
    }
    let mut root: Vec<usize> = (0..verts.len()).collect();
    for [a, b, c] in tris {
        let (fa, fb) = (find(&mut root, *a), find(&mut root, *b));
        root[fa] = fb;
        let (fb, fc) = (find(&mut root, *b), find(&mut root, *c));
        root[fb] = fc;
    }
    let mut homes: HashSet<usize> = HashSet::new();
    for t in tris {
        homes.insert(find(&mut root, t[0]));
    }
    if homes.len() != 1 {
        return false;
    }
    let vol: f64 = tris.iter().fold(0.0, |s, [a, b, c]| s + dot(verts[*a], cross(verts[*b], verts[*c])));
    vol > 1e-9
}

/// `punchProblem(p, th)`: why the punch cannot press a sheet `th` thick, in words, or none.
pub fn punch_problem(p: &Punch, th: f64) -> Option<String> {
    let l = match punch_local(p) {
        Ok(l) => l,
        Err(e) => return Some(e),
    };
    if !closed_solid(&l.verts, &l.tris) {
        return Some(form_words("sheet.form.err.body_open", &[]));
    }
    if l.verts.iter().any(|q| q[2] < 0.0) {
        return Some(form_words("sheet.form.err.body_rest", &[]));
    }
    for [a, b, c] in &l.tris {
        let n = cross(sub(l.verts[*b], l.verts[*a]), sub(l.verts[*c], l.verts[*a]));
        let len = js::hypot3(n[0], n[1], n[2]);
        if len > 1e-9 && n[2] / len < -1e-3 && !(l.verts[*a][2] == 0.0 && l.verts[*b][2] == 0.0 && l.verts[*c][2] == 0.0) {
            return Some(form_words("sheet.form.err.body_under", &[]));
        }
    }
    let min = l.size[1];
    if min < 2.0 * th - 1e-6 {
        return Some(form_words("sheet.form.err.body_small", &[("min", n4(2.0 * th))]));
    }
    if l.height < 0.25 * th - 1e-9 {
        return Some(form_words("sheet.form.err.body_low", &[("min", n4(0.25 * th))]));
    }
    if l.height > min / 2.0 + 1e-4 {
        return Some(form_words("sheet.form.err.body_tall", &[("have", n4(l.height)), ("min", n4(min)), ("max", n4(min / 2.0))]));
    }
    for g in &l.through {
        match l.faces.iter().find(|x| x.g == *g) {
            Some(f) if f.flat && *g != l.rest => {}
            _ => return Some(form_words("sheet.form.err.body_through", &[])),
        }
    }
    None
}

/// `punchOutline(L)`: the outline of the punch seen from above (counter-clockwise), in its local frame.
pub fn punch_outline(l: &PunchLocal) -> Vec<[f64; 2]> {
    let Some(rest) = l.faces.iter().find(|f| f.g == l.rest) else { return Vec::new() };
    // `edges`: the JS Map of directed edges in insertion order; an edge met the other way round cancels
    let mut edges: Vec<(usize, usize)> = Vec::new();
    for t in &rest.tris {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            if let Some(pos) = edges.iter().position(|e| *e == (b, a)) {
                edges.remove(pos);
            } else if !edges.contains(&(a, b)) {
                edges.push((a, b));
            }
        }
    }
    // `next = new Map([...edges.values()])`: a later edge from the same vertex replaces the earlier one in place
    let mut next: Vec<(usize, usize)> = Vec::new();
    for (a, b) in &edges {
        match next.iter().position(|e| e.0 == *a) {
            Some(p) => next[p].1 = *b,
            None => next.push((*a, *b)),
        }
    }
    let area = |l: &[[f64; 2]]| -> f64 {
        js::abs(l.iter().enumerate().fold(0.0, |s, (i, q)| s + q[0] * l[(i + 1) % l.len()][1] - l[(i + 1) % l.len()][0] * q[1]))
    };
    let mut best: Vec<[f64; 2]> = Vec::new();
    let mut seen: HashSet<usize> = HashSet::new();
    for (start, _) in &next {
        let mut lp: Vec<[f64; 2]> = Vec::new();
        let mut k = Some(*start);
        while let Some(kk) = k {
            if seen.contains(&kk) {
                break;
            }
            seen.insert(kk);
            lp.push([l.verts[kk][0], l.verts[kk][1]]);
            k = next.iter().find(|e| e.0 == kk).map(|e| e.1);
        }
        if lp.len() > 2 && (best.is_empty() || area(&lp) > area(&best)) {
            best = lp;
        }
    }
    best.reverse();
    let n = best.len();
    best.iter()
        .enumerate()
        .filter(|(i, q)| {
            let a = best[(i + n - 1) % n];
            let b = best[(i + 1) % n];
            js::abs((q[0] - a[0]) * (b[1] - a[1]) - (q[1] - a[1]) * (b[0] - a[0])) > 1e-7
        })
        .map(|(_, q)| *q)
        .collect()
}

/// `punchCuts(L)`: the cut lines of the faces that cut through, as segments on the wall (local frame).
pub fn punch_cuts(l: &PunchLocal) -> Vec<[[f64; 2]; 2]> {
    let mut out = Vec::new();
    for g in &l.through {
        let Some(f) = l.faces.iter().find(|x| x.g == *g) else { continue };
        let q: Vec<[f64; 2]> = f.verts.iter().map(|k| [l.verts[*k][0], l.verts[*k][1]]).collect();
        if js::abs(f.n[2]) < 0.5 {
            let d = unit([-f.n[1], f.n[0], 0.0]);
            let s: Vec<f64> = q.iter().map(|r| r[0] * d[0] + r[1] * d[1]).collect();
            let imin = s.iter().position(|x| *x == js::min_of(s.iter().copied()));
            let imax = s.iter().position(|x| *x == js::max_of(s.iter().copied()));
            if let (Some(a), Some(b)) = (imin, imax) {
                out.push([q[a], q[b]]);
            }
        } else {
            let h = hull2(&q);
            for (i, r) in h.iter().enumerate() {
                out.push([*r, h[(i + 1) % h.len()]]);
            }
        }
    }
    out
}

/// The two tools of a punch and the outline they were made from.
#[derive(Debug)]
pub struct PunchTools {
    pub add: Manifold,
    pub cut: Manifold,
    pub loop_pts: Vec<[f64; 2]>,
}

/// `punchTools(M, T, L, th, res)`: the two tools, `add` and `cut`, in the punch's local frame on a wall 0 … th.
pub fn punch_tools(l: &PunchLocal, th: f64, res: f64) -> Result<PunchTools, String> {
    let eps = 0.25 * th;
    let n = js::max(24.0, js::min(48.0, js::round(res / 2.0)));
    let flat: Vec<f32> = l.verts.iter().flat_map(|v| v.iter().map(|x| *x as f32)).collect();
    let tri: Vec<u32> = l.tris.iter().flat_map(|t| t.iter().map(|x| *x as u32)).collect();
    let solid = Manifold::from_mesh(&Mesh::new(3, flat, tri)).map_err(|s| format!("{s:?}"))?;
    let lp = punch_outline(l);
    let foot = Manifold::extrude(&[lp.clone()], eps, 0, 0.0, [1.0, 1.0]);
    let cut = solid.add(&foot.translate([0.0, 0.0, -eps]));
    let ball = Manifold::sphere(th, js::i64_of(n) as i32);
    let hull = solid.hull();
    let grown = if hull.volume() - solid.volume() < 1e-6 * solid.volume() {
        let bm = ball.get_mesh();
        let np = bm.num_prop as usize;
        let mut bp: Vec<V3> = Vec::new();
        let mut k = 0;
        while k + 2 < bm.vert_properties.len() {
            bp.push([f64::from(bm.vert_properties[k]), f64::from(bm.vert_properties[k + 1]), f64::from(bm.vert_properties[k + 2])]);
            k += np.max(1);
        }
        let all: Vec<V3> = l.verts.iter().flat_map(|v| bp.iter().map(move |b| [v[0] + b[0], v[1] + b[1], v[2] + b[2]])).collect();
        Manifold::hull_points(&all)
    } else {
        solid.minkowski_sum(&ball)
    };
    let mut add = grown.trim_by_plane([0.0, 0.0, 1.0], th - eps);
    for g in &l.through {
        let Some(f) = l.faces.iter().find(|x| x.g == *g) else { continue };
        let nn = f.n;
        let seed = if js::abs(nn[0]) < 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] };
        let sd = dot(seed, nn);
        let a = unit(sub(seed, nn.map(|z| z * sd)));
        let b = cross(nn, a);
        let fl = hull2(&f.verts.iter().map(|k| [dot(l.verts[*k], a), dot(l.verts[*k], b)]).collect::<Vec<_>>());
        let d = dot(f.o, nn);
        let wide = CrossSection::new(&[fl], FillRule::Positive).offset(1.5 * th, JoinType::Miter, 2.0, 0);
        let mut bx: Vec<V3> = Vec::new();
        for poly in wide.to_polygons() {
            for r in poly {
                for h in [d - 1e-4, d + 2.5 * th] {
                    bx.push([0, 1, 2].map(|k| a[k] * r[0] + b[k] * r[1] + nn[k] * h));
                }
            }
        }
        add = add.subtract(&Manifold::hull_points(&bx).trim_by_plane([0.0, 0.0, 1.0], th));
    }
    Ok(PunchTools { add, cut, loop_pts: lp })
}

/// A body of a mesh: a triangle of it and its box.
#[derive(Clone, Debug)]
pub struct MeshBody {
    pub seed: usize,
    pub tris: usize,
    pub min: V3,
    pub max: V3,
}

/// `meshBodies(mesh)`: the bodies of a mesh (pieces that hang together), the largest box first.
pub fn mesh_bodies(mesh: &BodyMesh) -> Vec<MeshBody> {
    let n_tri = nt(mesh);
    let mut ids: HashMap<String, usize> = HashMap::new();
    let mut root: Vec<usize> = Vec::new();
    let mut key = |k: usize, root: &mut Vec<usize>| -> usize {
        let s = (0..3)
            .map(|a| key_text(js::round(mesh.positions.get(k * 3 + a).copied().unwrap_or(f64::NAN) * 1.0e5)))
            .collect::<Vec<_>>()
            .join(",");
        if let Some(n) = ids.get(&s) {
            return *n;
        }
        let n = root.len();
        root.push(n);
        ids.insert(s, n);
        n
    };
    let mut tris: Vec<[usize; 3]> = Vec::new();
    for t in 0..n_tri {
        let c = [key(mesh.indices[t * 3], &mut root), key(mesh.indices[t * 3 + 1], &mut root), key(mesh.indices[t * 3 + 2], &mut root)];
        tris.push(c);
        let (a, b) = (find(&mut root, c[0]), find(&mut root, c[1]));
        root[a] = b;
        let (b, cc) = (find(&mut root, c[1]), find(&mut root, c[2]));
        root[b] = cc;
    }
    let mut by: Vec<(usize, MeshBody)> = Vec::new();
    for t in 0..n_tri {
        let r = find(&mut root, tris[t][0]);
        let pos = match by.iter().position(|b| b.0 == r) {
            Some(p) => p,
            None => {
                by.push((r, MeshBody { seed: t, tris: 0, min: [f64::INFINITY; 3], max: [f64::NEG_INFINITY; 3] }));
                by.len() - 1
            }
        };
        let b = &mut by[pos].1;
        b.tris += 1;
        for k in 0..3 {
            for a in 0..3 {
                let x = mesh.positions.get(mesh.indices[t * 3 + k] * 3 + a).copied().unwrap_or(f64::NAN);
                b.min[a] = js::min(b.min[a], x);
                b.max[a] = js::max(b.max[a], x);
            }
        }
    }
    let diag = |b: &MeshBody| js::hypot3(b.max[0] - b.min[0], b.max[1] - b.min[1], b.max[2] - b.min[2]);
    let mut out: Vec<MeshBody> = by.into_iter().map(|b| b.1).collect();
    out.sort_by(|a, b| ord(diag(b) - diag(a)));
    out
}
