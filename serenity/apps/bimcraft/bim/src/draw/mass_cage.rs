//! mass-cage.js (BimCraft 0.17.0): the freeform form of a building mass. No IFC, plain numbers (mm; x y world, z from the mass's
//! base). A freeform mass is a closed cage of flat faces (anticlockwise seen from outside), sharp edges, pinned corners and a
//! number of Catmull-Clark smoothing rounds.

use std::collections::{HashMap, HashSet};

use serde_json::{Value as J, json};

use crate::api::{JsErr, R, type_err};
use crate::draw::m;
use crate::js::{num_str, sign_ord, str_num};

pub const MAX_LEVEL: u32 = 3;
pub const MAX_LIMIT_FACES: f64 = 200000.0;
/// mm: a face whose points lie this near one plane is flat
const FLAT: f64 = 0.5;

pub type V3 = [f64; 3];

/// `refuse(key)`: the error carries the key
pub fn refuse<T>(key: &str) -> R<T> {
    Err(JsErr(key.to_string()))
}
pub fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
pub fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
pub fn mul(a: V3, s: f64) -> V3 {
    [a[0] * s, a[1] * s, a[2] * s]
}
pub fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
pub fn len(a: V3) -> f64 {
    m::hypot3(a[0], a[1], a[2])
}
/// `len(a) || 1`: a zero or NaN length counts as 1
fn or1(l: f64) -> f64 {
    if l == 0.0 || l.is_nan() { 1.0 } else { l }
}
pub fn unit(a: V3) -> V3 {
    let l = or1(len(a));
    [a[0] / l, a[1] / l, a[2] / l]
}
pub fn avg(list: &[V3]) -> V3 {
    let mut s = [0.0; 3];
    for p in list {
        s[0] += p[0];
        s[1] += p[1];
        s[2] += p[2];
    }
    mul(s, 1.0 / list.len() as f64)
}
/// `ek(a, b)`: the key of an edge, smaller index first
pub fn ek(a: usize, b: usize) -> (usize, usize) {
    if a < b { (a, b) } else { (b, a) }
}

/// A polyhedron: points and faces (lists of point indices).
#[derive(Clone, Debug, PartialEq)]
pub struct Mesh {
    pub v: Vec<V3>,
    pub f: Vec<Vec<usize>>,
}
/// `cage = { v, f, crease, corner, level, grounded }`; crease and corner are kept as read (a stored index may be anything).
#[derive(Clone, Debug, PartialEq)]
pub struct Cage {
    pub v: Vec<V3>,
    pub f: Vec<Vec<usize>>,
    pub crease: Vec<[f64; 2]>,
    pub corner: Vec<f64>,
    pub level: u32,
    pub grounded: bool,
}
impl Cage {
    pub fn mesh(&self) -> Mesh {
        Mesh { v: self.v.clone(), f: self.f.clone() }
    }
}

fn pt(mesh: &Mesh, i: usize) -> V3 {
    mesh.v.get(i).copied().unwrap_or([f64::NAN; 3])
}
fn face_pts(mesh: &Mesh, f: &[usize]) -> Vec<V3> {
    f.iter().map(|i| pt(mesh, *i)).collect()
}

/// Newell: the area vector of a polygon (length = twice the area), right for concave and slightly bent faces.
pub fn area_vector(p: &[V3]) -> V3 {
    let mut n = [0.0; 3];
    for i in 0..p.len() {
        let a = sub(p[i], p[0]);
        let b = sub(p[(i + 1) % p.len()], p[0]);
        let c = cross(a, b);
        n[0] += c[0];
        n[1] += c[1];
        n[2] += c[2];
    }
    n
}
pub fn face_normal_of(mesh: &Mesh, fi: usize) -> V3 {
    unit(area_vector(&mesh.f.get(fi).map(|f| face_pts(mesh, f)).unwrap_or_default()))
}
pub fn face_area(mesh: &Mesh, fi: usize) -> f64 {
    len(area_vector(&mesh.f.get(fi).map(|f| face_pts(mesh, f)).unwrap_or_default())) / 2.0
}
pub fn is_flat(p: &[V3], tol: f64) -> bool {
    if p.len() < 4 {
        return true;
    }
    let n = unit(area_vector(p));
    let c = avg(p);
    p.iter().all(|q| dot(sub(*q, c), n).abs() <= tol)
}
/// `cloneCage(c)`
pub fn clone_cage(c: &Cage) -> Cage {
    c.clone()
}

/// One edge: its ends (a < b), the faces that use it and the direction each runs it.
#[derive(Clone, Debug)]
pub struct Edge {
    pub key: (usize, usize),
    pub a: usize,
    pub b: usize,
    pub faces: Vec<usize>,
    pub dirs: Vec<i32>,
}
/// Face indices per edge key in the order the edges first appear (a JS `Map`).
pub fn edge_map(f: &[Vec<usize>]) -> Vec<Edge> {
    let mut at: HashMap<(usize, usize), usize> = HashMap::new();
    let mut out: Vec<Edge> = Vec::new();
    for (fi, face) in f.iter().enumerate() {
        for (k, a) in face.iter().enumerate() {
            let b = face[(k + 1) % face.len()];
            let key = ek(*a, b);
            let idx = *at.entry(key).or_insert_with(|| {
                out.push(Edge { key, a: (*a).min(b), b: (*a).max(b), faces: Vec::new(), dirs: Vec::new() });
                out.len() - 1
            });
            out[idx].faces.push(fi);
            out[idx].dirs.push(if *a < b { 1 } else { -1 });
        }
    }
    out
}
/// `closedProblem(mesh)`: "" when every edge has exactly two faces running opposite ways, else what is wrong
pub fn closed_problem(mesh: &Mesh) -> &'static str {
    if mesh.f.len() < 4 {
        return "few";
    }
    for f in &mesh.f {
        let uniq: HashSet<&usize> = f.iter().collect();
        if f.len() < 3 || uniq.len() != f.len() || f.iter().any(|i| *i >= mesh.v.len()) {
            return "face";
        }
    }
    for e in edge_map(&mesh.f) {
        if e.faces.len() != 2 || e.dirs[0] + e.dirs[1] != 0 {
            return "edge";
        }
    }
    ""
}

// ---------------------------------------------------------------- triangles, volume, slices
/// Ear cutting in the plane of the face; a fan when the outline is too odd for ears.
fn ears(p: &[V3]) -> Vec<Vec<usize>> {
    if p.len() == 3 {
        return vec![vec![0, 1, 2]];
    }
    let n = unit(area_vector(p));
    let mut idx: Vec<usize> = (0..p.len()).collect();
    let mut out: Vec<Vec<usize>> = Vec::new();
    let side = |a: V3, b: V3, q: V3| dot(cross(sub(b, a), sub(q, a)), n);
    let mut guard = 0;
    while idx.len() > 3 && guard < 2000 {
        guard += 1;
        let mut cut: Option<usize> = None;
        for k in 0..idx.len() {
            let i = idx[(k + idx.len() - 1) % idx.len()];
            let j = idx[k];
            let l = idx[(k + 1) % idx.len()];
            if side(p[i], p[j], p[l]) <= 1e-6 {
                continue;
            }
            if idx.iter().any(|&mm| {
                mm != i
                    && mm != j
                    && mm != l
                    && side(p[i], p[j], p[mm]) >= -1e-6
                    && side(p[j], p[l], p[mm]) >= -1e-6
                    && side(p[l], p[i], p[mm]) >= -1e-6
            }) {
                continue;
            }
            out.push(vec![i, j, l]);
            cut = Some(k);
            break;
        }
        match cut {
            Some(k) => {
                idx.remove(k);
            }
            None => break,
        }
    }
    for k in 1..idx.len().saturating_sub(1) {
        out.push(vec![idx[0], idx[k], idx[k + 1]]);
    }
    out
}
/// The triangles (or the polygon itself when flat) a face is made of, as index lists into the face.
pub fn face_parts(p: &[V3], keep_flat: bool) -> Vec<Vec<usize>> {
    if is_flat(p, FLAT) {
        return if keep_flat { vec![(0..p.len()).collect()] } else { ears(p) };
    }
    if p.len() == 4 {
        return if len(sub(p[0], p[2])) <= len(sub(p[1], p[3])) {
            vec![vec![0, 1, 2], vec![0, 2, 3]]
        } else {
            vec![vec![0, 1, 3], vec![1, 2, 3]]
        };
    }
    ears(p)
}
pub type Tri = [V3; 3];
pub fn tris_of(mesh: &Mesh) -> Vec<Tri> {
    let mut out = Vec::new();
    for f in &mesh.f {
        let p = face_pts(mesh, f);
        for t in face_parts(&p, false) {
            out.push([p[t[0]], p[t[1]], p[t[2]]]);
        }
    }
    out
}
/// `flatFaces(mesh)`: polygons that are all flat (a faceted BREP)
pub fn flat_faces(mesh: &Mesh) -> Vec<Vec<V3>> {
    let mut out = Vec::new();
    for f in &mesh.f {
        let p = face_pts(mesh, f);
        for t in face_parts(&p, true) {
            out.push(t.iter().map(|k| p[*k]).collect());
        }
    }
    out
}
pub fn volume_of(tris: &[Tri]) -> f64 {
    if tris.is_empty() {
        return 0.0;
    }
    let o = tris[0][0];
    tris.iter().fold(0.0, |s, t| s + dot(sub(t[0], o), cross(sub(t[1], o), sub(t[2], o)))) / 6.0
}

/// What a slice gives: the area (holes taken off) and the loops (outer anticlockwise, holes clockwise).
#[derive(Clone, Debug, PartialEq)]
pub struct Slice {
    pub area: f64,
    pub loops: Vec<Vec<[f64; 2]>>,
}
fn key2(p: [f64; 2]) -> String {
    format!("{},{}", num_str(m::round(p[0] * 100.0)), num_str(m::round(p[1] * 100.0)))
}
/// `sliceAt(mesh, z)`
pub fn slice_at(mesh: &Mesh, z: f64) -> Slice {
    slice_tris(&tris_of(mesh), z)
}
/// `sliceAt(mesh, z, tris)`
pub fn slice_tris(tris: &[Tri], z: f64) -> Slice {
    // a point exactly on the plane counts as above it, so every triangle gives no segment or one
    let mut segs: Vec<([f64; 2], [f64; 2])> = Vec::new();
    for t in tris {
        let up: Vec<bool> = t.iter().map(|p| p[2] >= z).collect();
        if up[0] == up[1] && up[1] == up[2] {
            continue;
        }
        let mut from: Option<[f64; 2]> = None;
        let mut to: Option<[f64; 2]> = None;
        for i in 0..3 {
            let a = t[i];
            let b = t[(i + 1) % 3];
            if up[i] == up[(i + 1) % 3] {
                continue;
            }
            let (lo, hi) = if a[2] < b[2] { (a, b) } else { (b, a) };
            let s = (z - lo[2]) / (hi[2] - lo[2]);
            let p = [lo[0] + (hi[0] - lo[0]) * s, lo[1] + (hi[1] - lo[1]) * s];
            if up[i] {
                from = Some(p);
            } else {
                to = Some(p);
            }
        }
        if let (Some(f), Some(t2)) = (from, to) {
            segs.push((f, t2));
        }
    }
    if segs.is_empty() {
        return Slice { area: 0.0, loops: Vec::new() };
    }
    let o = segs[0].0;
    let area = segs.iter().fold(0.0, |s, (a, b)| s + (a[0] - o[0]) * (b[1] - o[1]) - (b[0] - o[0]) * (a[1] - o[1])) / 2.0;
    let mut from: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, s) in segs.iter().enumerate() {
        from.entry(key2(s.0)).or_default().push(i);
    }
    let mut used: HashSet<usize> = HashSet::new();
    let mut loops = Vec::new();
    for i in 0..segs.len() {
        if used.contains(&i) {
            continue;
        }
        let mut lp: Vec<[f64; 2]> = Vec::new();
        let mut j = Some(i);
        while let Some(jj) = j {
            if used.contains(&jj) {
                break;
            }
            used.insert(jj);
            lp.push(segs[jj].0);
            j = from.get(&key2(segs[jj].1)).and_then(|l| l.iter().copied().find(|x| !used.contains(x)));
        }
        let clean = straight(&lp);
        if clean.len() >= 3 {
            loops.push(clean);
        }
    }
    Slice { area: area.abs(), loops }
}
/// Drop repeated points and points on a straight run.
pub fn straight(p: &[[f64; 2]]) -> Vec<[f64; 2]> {
    let n = p.len();
    let q: Vec<[f64; 2]> = p
        .iter()
        .enumerate()
        .filter(|(i, a)| m::hypot(a[0] - p[(i + 1) % n][0], a[1] - p[(i + 1) % n][1]) > 0.05)
        .map(|(_, a)| *a)
        .collect();
    let k = q.len();
    q.iter()
        .enumerate()
        .filter(|(i, pp)| {
            let a = q[(i + k - 1) % k];
            let b = q[(i + 1) % k];
            let l = or1_2(m::hypot(b[0] - a[0], b[1] - a[1]));
            ((pp[0] - a[0]) * (b[1] - a[1]) - (pp[1] - a[1]) * (b[0] - a[0])).abs() / l > 0.05
        })
        .map(|(_, a)| *a)
        .collect()
}
fn or1_2(l: f64) -> f64 {
    or1(l)
}
pub fn ring_area2(p: &[[f64; 2]]) -> f64 {
    if p.is_empty() {
        return 0.0;
    }
    let n = p.len();
    p.iter().enumerate().fold(0.0, |s, (i, a)| {
        let b = p[(i + 1) % n];
        s + (a[0] - p[0][0]) * (b[1] - p[0][1]) - (b[0] - p[0][0]) * (a[1] - p[0][1])
    }) / 2.0
}
pub fn z_range(mesh: &Mesh) -> (f64, f64) {
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    for p in &mesh.v {
        if p[2] < lo {
            lo = p[2];
        }
        if p[2] > hi {
            hi = p[2];
        }
    }
    (lo, hi)
}

/// The figures `measureCage` gives.
#[derive(Clone, Debug, PartialEq)]
pub struct Measure {
    pub footprint_m2: f64,
    pub gross_m2: f64,
    pub volume_m3: f64,
    pub floors: f64,
    pub envelope_m2: f64,
    pub floor_areas_m2: Vec<f64>,
    pub height: f64,
    pub base: f64,
}
/// `measureCage(cage, floorHeight)`
pub fn measure_cage(cage: &Cage, floor_height: f64) -> R<Measure> {
    let mm = limit_of_cage(cage)?;
    let tris = tris_of(&mm);
    let (lo, hi) = z_range(&mm);
    let floors = m::max(1.0, m::round((hi - lo) / floor_height));
    let mut floor_areas = Vec::new();
    let mut k = 0.0;
    while k < floors {
        floor_areas.push(slice_tris(&tris, m::min(lo + (k + 0.5) * floor_height, hi - 0.01)).area / 1e6);
        k += 1.0;
    }
    let mut env = 0.0;
    for t in &tris {
        let n = cross(sub(t[1], t[0]), sub(t[2], t[0]));
        let a = len(n) / 2.0;
        if a > 0.0 && n[2].abs() / (2.0 * a) < 0.999 {
            env += a;
        }
    }
    Ok(Measure {
        footprint_m2: slice_tris(&tris, lo + 0.01).area / 1e6,
        gross_m2: floor_areas.iter().fold(0.0, |a, b| a + b),
        volume_m3: volume_of(&tris) / 1e9,
        floors,
        envelope_m2: env / 1e6,
        floor_areas_m2: floor_areas,
        height: hi - lo,
        base: lo,
    })
}

// ---------------------------------------------------------------- smoothing
fn idx_of(x: f64, n: usize) -> Option<usize> {
    if x.is_finite() && x >= 0.0 && x.fract() == 0.0 && x < n as f64 { Some(x as usize) } else { None }
}

/// One Catmull-Clark round with sharp edges and pinned corners.
fn round1(
    v: &[V3],
    f: &[Vec<usize>],
    sharp: &HashSet<(usize, usize)>,
    pin: &HashSet<usize>,
) -> R<(Vec<V3>, Vec<Vec<usize>>, HashSet<(usize, usize)>, HashSet<usize>)> {
    let e_list = edge_map(f);
    let get = |i: usize| -> R<V3> { v.get(i).copied().ok_or_else(|| type_err("point")) };
    let mut fp: Vec<V3> = Vec::new();
    for loop_ in f {
        let pts: R<Vec<V3>> = loop_.iter().map(|i| get(*i)).collect();
        fp.push(avg(&pts?));
    }
    let mut vf: Vec<Vec<usize>> = vec![Vec::new(); v.len()];
    let mut ve: Vec<Vec<usize>> = vec![Vec::new(); v.len()];
    for (fi, loop_) in f.iter().enumerate() {
        for i in loop_ {
            vf.get_mut(*i).ok_or_else(|| type_err("face"))?.push(fi);
        }
    }
    for (ei, e) in e_list.iter().enumerate() {
        ve.get_mut(e.a).ok_or_else(|| type_err("edge"))?.push(ei);
        ve.get_mut(e.b).ok_or_else(|| type_err("edge"))?.push(ei);
    }
    let mut p_out: Vec<V3> = Vec::new();
    for (i, p) in v.iter().enumerate() {
        let n = ve[i].len();
        if n == 0 || pin.contains(&i) {
            p_out.push(*p);
            continue;
        }
        let hard: Vec<usize> = ve[i].iter().copied().filter(|e| sharp.contains(&e_list[*e].key)).collect();
        if hard.len() >= 3 {
            p_out.push(*p);
        } else if hard.len() == 2 {
            let o: Vec<V3> = hard.iter().map(|e| v[if e_list[*e].a == i { e_list[*e].b } else { e_list[*e].a }]).collect();
            p_out.push(add(mul(*p, 6.0 / 8.0), mul(add(o[0], o[1]), 1.0 / 8.0)));
        } else {
            let q = avg(&vf[i].iter().map(|fi| fp[*fi]).collect::<Vec<_>>());
            let r = avg(&ve[i].iter().map(|e| mul(add(v[e_list[*e].a], v[e_list[*e].b]), 0.5)).collect::<Vec<_>>());
            p_out.push(mul(add(add(q, mul(r, 2.0)), mul(*p, n as f64 - 3.0)), 1.0 / n as f64));
        }
    }
    let mut e_idx: HashMap<(usize, usize), usize> = HashMap::new();
    let mut new_crease: HashSet<(usize, usize)> = HashSet::new();
    for e in &e_list {
        let hard = sharp.contains(&e.key);
        let id = p_out.len();
        if hard {
            p_out.push(mul(add(v[e.a], v[e.b]), 0.5));
        } else {
            let f0 = *e.faces.first().ok_or_else(|| type_err("face"))?;
            let f1 = *e.faces.get(1).ok_or_else(|| type_err("face"))?;
            p_out.push(avg(&[v[e.a], v[e.b], fp[f0], fp[f1]]));
        }
        e_idx.insert(e.key, id);
        if hard {
            new_crease.insert(ek(e.a, id));
            new_crease.insert(ek(id, e.b));
        }
    }
    let f_base = p_out.len();
    p_out.extend(fp.iter().copied());
    let mut nf: Vec<Vec<usize>> = Vec::new();
    for (fi, loop_) in f.iter().enumerate() {
        for (k, i) in loop_.iter().enumerate() {
            let next = loop_[(k + 1) % loop_.len()];
            let prev = loop_[(k + loop_.len() - 1) % loop_.len()];
            nf.push(vec![*i, e_idx[&ek(*i, next)], f_base + fi, e_idx[&ek(prev, *i)]]);
        }
    }
    Ok((p_out, nf, new_crease, pin.clone()))
}
/// `limitFaceCount(cage, level)`
pub fn limit_face_count(cage: &Cage, level: u32) -> f64 {
    let total: usize = cage.f.iter().map(Vec::len).sum();
    if level > 0 { total as f64 * 4f64.powi(level as i32 - 1) } else { cage.f.len() as f64 }
}
/// `limitOfCage(cage)`: the shape that counts (level rounds of Catmull-Clark with sharp edges)
pub fn limit_of_cage(cage: &Cage) -> R<Mesh> {
    let n = cage.v.len();
    let mut sharp: HashSet<(usize, usize)> =
        cage.crease.iter().filter_map(|e| Some(ek(idx_of(e[0], usize::MAX)?, idx_of(e[1], usize::MAX)?))).collect();
    let mut pin: HashSet<usize> = cage.corner.iter().filter_map(|c| idx_of(*c, usize::MAX)).collect();
    let (mut v, mut f) = (cage.v.clone(), cage.f.clone());
    let _ = n;
    for _ in 0..cage.level {
        let (nv, nf, ns, np) = round1(&v, &f, &sharp, &pin)?;
        v = nv;
        f = nf;
        sharp = ns;
        pin = np;
    }
    Ok(Mesh { v, f })
}

// ---------------------------------------------------------------- is it a solid
/// Does the segment p-q pass through the inside of triangle t (touching does not count)?
pub fn pierces(p: V3, q: V3, t: &Tri) -> bool {
    let [a, b, c] = *t;
    let n = cross(sub(b, a), sub(c, a));
    let l = len(n);
    if l < 1.0 {
        return false;
    }
    let u = mul(n, 1.0 / l);
    let dp = dot(sub(p, a), u);
    let dq = dot(sub(q, a), u);
    if !((dp > FLAT && dq < -FLAT) || (dp < -FLAT && dq > FLAT)) {
        return false;
    }
    let x = add(p, mul(sub(q, p), dp / (dp - dq)));
    let inside = |s: V3, e: V3| dot(cross(sub(e, s), sub(x, s)), u) / or1(len(sub(e, s))) > FLAT;
    inside(a, b) && inside(b, c) && inside(c, a)
}
pub fn crosses_itself(mesh: &Mesh) -> bool {
    if mesh.f.len() > 1500 {
        return false;
    }
    let mut tris: Vec<Tri> = Vec::new();
    let mut own: Vec<HashSet<usize>> = Vec::new();
    for f in &mesh.f {
        let p = face_pts(mesh, f);
        for t in face_parts(&p, false) {
            tris.push([p[t[0]], p[t[1]], p[t[2]]]);
            own.push(t.iter().map(|k| f[*k]).collect());
        }
    }
    let bx: Vec<[[f64; 2]; 3]> = tris
        .iter()
        .map(|t| {
            let mut o = [[0.0; 2]; 3];
            for (k, slot) in o.iter_mut().enumerate() {
                *slot = [m::min(m::min(t[0][k], t[1][k]), t[2][k]), m::max(m::max(t[0][k], t[1][k]), t[2][k])];
            }
            o
        })
        .collect();
    for e in edge_map(&mesh.f) {
        let (p, q) = (pt(mesh, e.a), pt(mesh, e.b));
        for i in 0..tris.len() {
            if own[i].contains(&e.a) || own[i].contains(&e.b) {
                continue;
            }
            if (0..3).any(|k| m::max(p[k], q[k]) < bx[i][k][0] || m::min(p[k], q[k]) > bx[i][k][1]) {
                continue;
            }
            if pierces(p, q, &tris[i]) {
                return true;
            }
        }
    }
    false
}
/// `checkCage(cage)`: refuses (`model.err.massfree.*`) an open, empty or self-crossing cage
pub fn check_cage(cage: &Cage) -> R<()> {
    if cage.v.iter().any(|p| !p.iter().all(|x| x.is_finite())) {
        return refuse("model.err.massfree.open");
    }
    let mesh = cage.mesh();
    if !closed_problem(&mesh).is_empty() {
        return refuse("model.err.massfree.open");
    }
    if (0..cage.f.len()).any(|i| face_area(&mesh, i) < 100.0) {
        return refuse("model.err.massfree.collapse");
    }
    if !(volume_of(&tris_of(&mesh)) > 1e6) {
        return refuse("model.err.massfree.cross");
    }
    if crosses_itself(&mesh) {
        return refuse("model.err.massfree.cross");
    }
    Ok(())
}

/// `Number(x)` of a JSON value
fn number_of(x: &J) -> f64 {
    match x {
        J::Null => 0.0,
        J::Bool(b) => f64::from(u8::from(*b)),
        J::Number(n) => n.as_f64().unwrap_or(f64::NAN),
        J::String(s) => str_num(s),
        J::Array(a) => match a.len() {
            0 => 0.0,
            1 => number_of(&a[0]),
            _ => f64::NAN,
        },
        J::Object(_) => f64::NAN,
    }
}
/// `x || default` for a JS number: 0 and NaN fall back
fn or_zero(x: f64) -> f64 {
    if x == 0.0 || x.is_nan() { 0.0 } else { x }
}
/// `readCage(raw)`: the stored JSON → a cage, or `None`
pub fn read_cage(raw: &J) -> Option<Cage> {
    let list = |x: &J| -> Option<Vec<J>> { x.as_array().cloned() };
    let vv = list(&raw["v"])?;
    let mut v: Vec<V3> = Vec::new();
    for p in &vv {
        let a = list(p)?;
        let nums: Vec<f64> = a.iter().map(number_of).collect();
        if nums.len() != 3 || !nums.iter().all(|x| x.is_finite()) {
            return None;
        }
        v.push([nums[0], nums[1], nums[2]]);
    }
    let ff = list(&raw["f"])?;
    let mut f_raw: Vec<Vec<f64>> = Vec::new();
    for fx in &ff {
        f_raw.push(list(fx)?.iter().map(number_of).collect());
    }
    let crease_j =
        if raw["crease"].as_bool() == Some(false) || raw["crease"].is_null() || raw["crease"] == J::from(0) || raw["crease"] == J::from("")
        {
            Vec::new()
        } else {
            list(&raw["crease"])?
        };
    let mut crease = Vec::new();
    for e in &crease_j {
        if e.is_null() {
            return None;
        }
        let g = |k: usize| e.get(k).map_or(f64::NAN, number_of);
        crease.push([g(0), g(1)]);
    }
    let corner: Vec<f64> = if raw["corner"].is_null() { Vec::new() } else { list(&raw["corner"])?.iter().map(number_of).collect() };
    let level = m::max(0.0, m::min(MAX_LEVEL as f64, m::round(or_zero(number_of(&raw["level"])))));
    let grounded = match &raw["grounded"] {
        J::Null => false,
        J::Bool(b) => *b,
        J::Number(n) => n.as_f64().is_some_and(|x| x != 0.0 && !x.is_nan()),
        J::String(s) => !s.is_empty(),
        _ => true,
    };
    // an index that is not a whole number inside the points can only be a bad face
    let mut f: Vec<Vec<usize>> = Vec::new();
    for fr in &f_raw {
        let mut one = Vec::new();
        for x in fr {
            one.push(idx_of(*x, v.len())?);
        }
        f.push(one);
    }
    let mut c = Cage { v, f, crease, corner, level: level as u32, grounded };
    if !closed_problem(&c.mesh()).is_empty() {
        return None;
    }
    if limit_face_count(&c, c.level) > MAX_LIMIT_FACES {
        c.level = 0;
    }
    Some(c)
}
/// `cageJSON(c)`: for storage, points to 0.1 mm
pub fn cage_json(c: &Cage) -> J {
    json!({
        "v": c.v.iter().map(|p| p.iter().map(|x| m::round(x * 10.0) / 10.0).collect::<Vec<_>>()).collect::<Vec<_>>(),
        "f": c.f,
        "crease": c.crease,
        "corner": c.corner,
        "level": c.level,
        "grounded": c.grounded,
    })
}

// ---------------------------------------------------------------- from prisms
fn in_poly(x: f64, y: f64, p: &[[f64; 2]]) -> bool {
    let mut c = false;
    let mut j = p.len().wrapping_sub(1);
    for i in 0..p.len() {
        let a = p[i];
        let b = p[j];
        if (a[1] > y) != (b[1] > y) && x < a[0] + (b[0] - a[0]) * (y - a[1]) / (b[1] - a[1]) {
            c = !c;
        }
        j = i;
    }
    c
}
fn root(comp: &mut [usize], i: usize) -> usize {
    let mut r = i;
    while comp[r] != r {
        r = comp[r];
    }
    let mut k = i;
    while comp[k] != r {
        let next = comp[k];
        comp[k] = r;
        k = next;
    }
    r
}
/// The plan cells the outlines of all bodies cut each other into: simple anticlockwise rings of point indices (no holes).
pub fn plan_cells(rings: &[Vec<[f64; 2]>]) -> (Vec<[f64; 2]>, Vec<Vec<usize>>) {
    let mut pts: Vec<[f64; 2]> = Vec::new();
    fn at(pts: &mut Vec<[f64; 2]>, p: [f64; 2]) -> usize {
        match pts.iter().position(|q| m::hypot(q[0] - p[0], q[1] - p[1]) < 1.0) {
            Some(i) => i,
            None => {
                pts.push([p[0], p[1]]);
                pts.len() - 1
            }
        }
    }
    let mut segs: Vec<(usize, usize)> = Vec::new();
    for p in rings {
        for (i, a) in p.iter().enumerate() {
            let s = at(&mut pts, *a);
            let e = at(&mut pts, p[(i + 1) % p.len()]);
            segs.push((s, e));
        }
    }
    for i in 0..segs.len() {
        for j in i + 1..segs.len() {
            let (a, b, c, d) = (pts[segs[i].0], pts[segs[i].1], pts[segs[j].0], pts[segs[j].1]);
            let k = (b[0] - a[0]) * (d[1] - c[1]) - (b[1] - a[1]) * (d[0] - c[0]);
            if k.abs() < 1e-6 {
                continue;
            }
            let s = ((c[0] - a[0]) * (d[1] - c[1]) - (c[1] - a[1]) * (d[0] - c[0])) / k;
            let u = ((c[0] - a[0]) * (b[1] - a[1]) - (c[1] - a[1]) * (b[0] - a[0])) / k;
            if s > 1e-9 && s < 1.0 - 1e-9 && u > 1e-9 && u < 1.0 - 1e-9 {
                at(&mut pts, [a[0] + (b[0] - a[0]) * s, a[1] + (b[1] - a[1]) * s]);
            }
        }
    }
    let mut edges: Vec<(usize, usize)> = Vec::new();
    let mut edge_set: HashSet<(usize, usize)> = HashSet::new();
    let mut add_edge = |e: (usize, usize), edges: &mut Vec<(usize, usize)>| {
        if edge_set.insert(e) {
            edges.push(e);
        }
    };
    for (i0, i1) in &segs {
        let (a, b) = (pts[*i0], pts[*i1]);
        let d = [b[0] - a[0], b[1] - a[1]];
        let l2 = d[0] * d[0] + d[1] * d[1];
        let mut on: Vec<(usize, f64)> = pts
            .iter()
            .enumerate()
            .map(|(i, p)| {
                (i, ((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / l2, ((p[0] - a[0]) * d[1] - (p[1] - a[1]) * d[0]).abs() / l2.sqrt())
            })
            .filter(|(_, s, off)| *off < 1.0 && *s > -1e-9 && *s < 1.0 + 1e-9)
            .map(|(i, s, _)| (i, s))
            .collect();
        on.sort_by(|x, y| sign_ord(x.1 - y.1));
        for k in 0..on.len().saturating_sub(1) {
            if on[k].0 != on[k + 1].0 {
                add_edge(ek(on[k].0, on[k + 1].0), &mut edges);
            }
        }
    }
    // an outline standing inside a cell without touching its rim leaves a hole: cut the hole open with two straight cuts
    let touches = |pts: &[[f64; 2]], s: (usize, usize), t: (usize, usize)| -> bool {
        let (a, b, c, d) = (pts[s.0], pts[s.1], pts[t.0], pts[t.1]);
        let o = |p: [f64; 2], q: [f64; 2], r: [f64; 2]| m::sign((q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0]));
        if [s.0, s.1].iter().any(|i| *i == t.0 || *i == t.1) {
            return false;
        }
        o(a, b, c) != o(a, b, d) && o(c, d, a) != o(c, d, b)
    };
    for _ in 0..40 {
        let mut comp: Vec<usize> = (0..pts.len()).collect();
        for (a, b) in &edges {
            let rb = root(&mut comp, *b);
            let ra = root(&mut comp, *a);
            comp[ra] = rb;
        }
        let mut used: Vec<usize> = Vec::new();
        let mut seen_u: HashSet<usize> = HashSet::new();
        for (a, b) in &edges {
            for x in [*a, *b] {
                if seen_u.insert(x) {
                    used.push(x);
                }
            }
        }
        let mut islands: Vec<usize> = Vec::new();
        for u in &used {
            let r = root(&mut comp, *u);
            if !islands.contains(&r) {
                islands.push(r);
            }
        }
        if islands.len() < 2 {
            break;
        }
        let mut best = used[0];
        for i in &used {
            if pts[*i][0] < pts[best][0] {
                best = *i;
            }
        }
        let main = root(&mut comp, best);
        let isle = match islands.iter().find(|r| **r != main) {
            Some(r) => *r,
            None => break,
        };
        let inner: Vec<usize> = used.iter().copied().filter(|i| root(&mut comp, *i) == isle).collect();
        let outer: Vec<usize> = used.iter().copied().filter(|i| root(&mut comp, *i) == main).collect();
        let mut cand: Vec<(f64, usize, usize)> = Vec::new();
        for i in &inner {
            for o in &outer {
                cand.push((m::hypot(pts[*i][0] - pts[*o][0], pts[*i][1] - pts[*o][1]), *i, *o));
            }
        }
        cand.sort_by(|a, b| sign_ord(a.0 - b.0));
        let mut cut: Vec<(usize, usize)> = Vec::new();
        for (_, i, o) in &cand {
            if cut.len() == 2 || cut.iter().any(|(x, y)| x == i || y == o) {
                continue;
            }
            if edges.iter().chain(cut.iter()).any(|s| touches(&pts, (*i, *o), *s)) {
                continue;
            }
            cut.push((*i, *o));
        }
        if cut.is_empty() {
            break;
        }
        for (a, b) in cut {
            add_edge(ek(a, b), &mut edges);
        }
    }
    // trace the faces
    let mut out: Vec<Vec<usize>> = vec![Vec::new(); pts.len()];
    for (a, b) in &edges {
        out[*a].push(*b);
        out[*b].push(*a);
    }
    for (i, list) in out.iter_mut().enumerate() {
        list.sort_by(|p, q| {
            sign_ord(m::atan2(pts[*p][1] - pts[i][1], pts[*p][0] - pts[i][0]) - m::atan2(pts[*q][1] - pts[i][1], pts[*q][0] - pts[i][0]))
        });
    }
    let mut seen: HashSet<(usize, usize)> = HashSet::new();
    let mut cells: Vec<Vec<usize>> = Vec::new();
    for (ka, kb) in &edges {
        for (a0, b0) in [(*ka, *kb), (*kb, *ka)] {
            if seen.contains(&(a0, b0)) {
                continue;
            }
            let mut ring = Vec::new();
            let (mut a, mut b) = (a0, b0);
            while !seen.contains(&(a, b)) {
                seen.insert((a, b));
                ring.push(a);
                let l = &out[b];
                if l.is_empty() {
                    break;
                }
                let k = l.iter().position(|x| *x == a).map_or(-1isize, |k| k as isize);
                let c = l[((k + l.len() as isize - 1).max(0) as usize) % l.len()];
                a = b;
                b = c;
            }
            let area = ring_area2(&ring.iter().map(|i| pts[*i]).collect::<Vec<_>>());
            if area > 1.0 {
                cells.push(ring);
            }
        }
    }
    (pts, cells)
}

fn join_two(a: &[usize], b: &[usize]) -> Option<Vec<usize>> {
    let in_b: HashSet<(usize, usize)> = b.iter().enumerate().map(|(k, x)| (*x, b[(k + 1) % b.len()])).collect();
    let shared: Vec<bool> = a.iter().enumerate().map(|(k, x)| in_b.contains(&(a[(k + 1) % a.len()], *x))).collect();
    let n = shared.iter().filter(|s| **s).count();
    if n == 0 || n == a.len() {
        return None;
    }
    let starts: Vec<usize> = (0..a.len()).filter(|k| shared[*k] && !shared[(k + a.len() - 1) % a.len()]).collect();
    if starts.len() != 1 {
        return None;
    }
    let s = starts[0];
    let first = a[s];
    let last = a[(s + n) % a.len()];
    let mut part_a = Vec::new();
    let mut k = (s + n) % a.len();
    for _ in 0..=a.len() {
        part_a.push(a[k]);
        if a[k] == first {
            break;
        }
        k = (k + 1) % a.len();
    }
    let mut part_b = Vec::new();
    let mut k = b.iter().position(|x| *x == first).map_or(0, |p| (p + 1) % b.len());
    let mut guard = 0;
    while b[k] != last {
        part_b.push(b[k]);
        k = (k + 1) % b.len();
        guard += 1;
        if guard > b.len() {
            return None;
        }
    }
    let mut out = part_a;
    out.extend(part_b);
    let uniq: HashSet<&usize> = out.iter().collect();
    if uniq.len() == out.len() { Some(out) } else { None }
}
/// Drop points no face uses, keeping crease and corner indices right.
pub fn compact(c: &Cage) -> Cage {
    let mut map: HashMap<usize, usize> = HashMap::new();
    let mut v: Vec<V3> = Vec::new();
    let f: Vec<Vec<usize>> =
        c.f.iter()
            .map(|loop_| {
                loop_
                    .iter()
                    .map(|i| {
                        *map.entry(*i).or_insert_with(|| {
                            v.push(pt(&c.mesh(), *i));
                            v.len() - 1
                        })
                    })
                    .collect()
            })
            .collect();
    let mapped = |x: f64| idx_of(x, usize::MAX).and_then(|i| map.get(&i).copied());
    Cage {
        v,
        f,
        crease: c.crease.iter().filter_map(|e| Some([mapped(e[0])? as f64, mapped(e[1])? as f64])).collect(),
        corner: c.corner.iter().filter_map(|i| mapped(*i).map(|x| x as f64)).collect(),
        level: c.level,
        grounded: c.grounded,
    }
}
/// `joinFaces(mesh)`: join flat faces that lie in one plane and share one run of edges, then drop points left in the middle of a straight edge
pub fn join_faces(mesh: &Cage) -> Cage {
    let mut faces: Vec<Vec<usize>> = mesh.f.clone();
    let m0 = mesh.mesh();
    let norm = |f: &[usize]| unit(area_vector(&face_pts(&m0, f)));
    let mut changed = true;
    while changed {
        changed = false;
        let mut i = 0;
        while i < faces.len() {
            let mut j = i + 1;
            while j < faces.len() {
                let na = norm(&faces[i]);
                let nb = norm(&faces[j]);
                if dot(na, nb) < 0.99999 || dot(sub(pt(&m0, faces[j][0]), pt(&m0, faces[i][0])), na).abs() > FLAT {
                    j += 1;
                    continue;
                }
                if let Some(got) = join_two(&faces[i], &faces[j]) {
                    faces[i] = got;
                    faces.remove(j);
                    j = i;
                    changed = true;
                }
                j += 1;
            }
            i += 1;
        }
    }
    // a point only two faces use, in the middle of a straight line
    let mut changed = true;
    while changed {
        changed = false;
        let mut order: Vec<usize> = Vec::new();
        let mut uses: HashMap<usize, Vec<usize>> = HashMap::new();
        for (fi, f) in faces.iter().enumerate() {
            for i in f {
                if !uses.contains_key(i) {
                    order.push(*i);
                }
                uses.entry(*i).or_default().push(fi);
            }
        }
        for i in order {
            let list = &uses[&i];
            if list.len() != 2 || list.iter().any(|fi| faces[*fi].len() < 4) {
                continue;
            }
            let f = &faces[list[0]];
            let k = f.iter().position(|x| *x == i).unwrap_or(0);
            let a = pt(&m0, f[(k + f.len() - 1) % f.len()]);
            let b = pt(&m0, f[(k + 1) % f.len()]);
            if len(cross(sub(pt(&m0, i), a), sub(b, a))) / or1(len(sub(b, a))) > FLAT {
                continue;
            }
            for fi in list.clone() {
                faces[fi].retain(|x| *x != i);
            }
            changed = true;
            break;
        }
    }
    compact(&Cage { f: faces, ..mesh.clone() })
}

/// One body of a solid: its outline, the height of its base and its height.
#[derive(Clone, Debug)]
pub struct Body {
    pub pts: Vec<[f64; 2]>,
    pub z0: f64,
    pub h: f64,
}
/// What `cageOfSolid` takes: a stored cage or bodies (a single prism is one body).
#[derive(Clone, Debug)]
pub enum Solid {
    Cage(Cage),
    Bodies(Vec<Body>),
}
/// `cageOfSolid(solid)`: a prism or bodies → a cage; touching blocks are joined into one
pub fn cage_of_solid(solid: &Solid) -> R<Cage> {
    let bodies_in = match solid {
        Solid::Cage(c) => return Ok(clone_cage(c)),
        Solid::Bodies(b) => b,
    };
    let bodies: Vec<Body> = bodies_in
        .iter()
        .map(|b| {
            let mut pts = b.pts.clone();
            if ring_area2(&pts) < 0.0 {
                pts.reverse();
            }
            Body { pts, z0: or_zero(b.z0), h: b.h }
        })
        .collect();
    let mut v: Vec<V3> = Vec::new();
    let mut f: Vec<Vec<usize>> = Vec::new();
    fn at(v: &mut Vec<V3>, x: f64, y: f64, z: f64) -> usize {
        match v.iter().position(|q| (q[0] - x).abs() < 1.0 && (q[1] - y).abs() < 1.0 && (q[2] - z).abs() < 1.0) {
            Some(i) => i,
            None => {
                v.push([x, y, z]);
                v.len() - 1
            }
        }
    }
    if bodies.len() == 1 {
        let b = &bodies[0];
        let n = b.pts.len();
        let lo: Vec<usize> = b.pts.iter().map(|q| at(&mut v, q[0], q[1], b.z0)).collect();
        let hi: Vec<usize> = b.pts.iter().map(|q| at(&mut v, q[0], q[1], b.z0 + b.h)).collect();
        f.push(lo.iter().rev().copied().collect());
        f.push(hi.clone());
        for i in 0..n {
            f.push(vec![lo[i], lo[(i + 1) % n], hi[(i + 1) % n], hi[i]]);
        }
        let c = Cage { v, f, crease: Vec::new(), corner: Vec::new(), level: 0, grounded: false };
        check_cage(&c)?;
        return Ok(c);
    }
    let rings: Vec<Vec<[f64; 2]>> = bodies.iter().map(|b| b.pts.clone()).collect();
    let (pts, cells) = plan_cells(&rings);
    let mut zs: Vec<f64> = Vec::new();
    for b in &bodies {
        for z in [b.z0, b.z0 + b.h] {
            let r = m::round(z * 10.0) / 10.0;
            if !zs.iter().any(|x| *x == r || (x.is_nan() && r.is_nan())) {
                zs.push(r);
            }
        }
    }
    zs.sort_by(|a, b| sign_ord(a - b));
    let mut inside: Vec<Vec<bool>> = Vec::new();
    for ring in &cells {
        // a point surely inside the cell: just left of its longest edge
        let mut best = 0.0;
        let mut p: Option<[f64; 2]> = None;
        for (k, i) in ring.iter().enumerate() {
            let a = pts[*i];
            let b = pts[ring[(k + 1) % ring.len()]];
            let l = m::hypot(b[0] - a[0], b[1] - a[1]);
            if l > best {
                best = l;
                p = Some([(a[0] + b[0]) / 2.0 - (b[1] - a[1]) / l * 0.5, (a[1] + b[1]) / 2.0 + (b[0] - a[0]) / l * 0.5]);
            }
        }
        let p = p.ok_or_else(|| type_err("point"))?;
        inside.push(bodies.iter().map(|b| in_poly(p[0], p[1], &b.pts)).collect());
    }
    let full = |c: usize, k: isize| -> bool {
        if k < 0 || k as usize >= zs.len().saturating_sub(1) {
            return false;
        }
        let k = k as usize;
        let mid = (zs[k] + zs[k + 1]) / 2.0;
        bodies.iter().enumerate().any(|(j, b)| inside[c][j] && b.z0 < mid && b.z0 + b.h > mid)
    };
    let mut owner: HashMap<(usize, usize), usize> = HashMap::new();
    for (c, ring) in cells.iter().enumerate() {
        for (k, a) in ring.iter().enumerate() {
            owner.insert((*a, ring[(k + 1) % ring.len()]), c);
        }
    }
    for (c, ring) in cells.iter().enumerate() {
        for k in 0..zs.len() {
            let below = full(c, k as isize - 1);
            let above = full(c, k as isize);
            if below && !above {
                let r: Vec<usize> = ring.iter().map(|i| at(&mut v, pts[*i][0], pts[*i][1], zs[k])).collect();
                f.push(r);
            }
            if !below && above {
                let mut r: Vec<usize> = ring.iter().map(|i| at(&mut v, pts[*i][0], pts[*i][1], zs[k])).collect();
                r.reverse();
                f.push(r);
            }
        }
        for (e, a) in ring.iter().enumerate() {
            let b = ring[(e + 1) % ring.len()];
            let other = owner.get(&(b, *a)).copied();
            for k in 0..zs.len().saturating_sub(1) {
                if !full(c, k as isize) || other.is_some_and(|o| full(o, k as isize)) {
                    continue;
                }
                let q = vec![
                    at(&mut v, pts[*a][0], pts[*a][1], zs[k]),
                    at(&mut v, pts[b][0], pts[b][1], zs[k]),
                    at(&mut v, pts[b][0], pts[b][1], zs[k + 1]),
                    at(&mut v, pts[*a][0], pts[*a][1], zs[k + 1]),
                ];
                f.push(q);
            }
        }
    }
    let joined = join_faces(&Cage { v, f, crease: Vec::new(), corner: Vec::new(), level: 0, grounded: false });
    check_cage(&joined)?;
    Ok(joined)
}
