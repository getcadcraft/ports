//! flow-domain.js (0.17.0): the fluid space of a part as lattice cells (DOM-free), for flow.rs.
//!
//! Internal flow: the part is voxelized (voxel.rs) in its box grown by two cells; every opening picked as an inlet or outlet is closed as a
//! lid (a flat face with holes: the cells just behind its plane over the holes become boundary cells) or a cap (any other face: the links that
//! cross it carry the condition). External flow: a box round the part with one layer of boundary cells (inflow, outflow, slip). Every link
//! from a fluid cell into a solid cell is cut against the triangles for the wall distance and the B-rep face it crosses.
//!
//! Differences: a triangle index that points past `positions`, or a `tri_face` shorter than the triangles, is an `Err` (the JS goes on with
//! NaN); `Spec::faces` is a list indexed by face number.

use crate::flow::{CX, CY, CZ, Q};
use crate::i18n::t;
use crate::js;
use crate::jv;
use crate::thermal::Grid;
use crate::voxel::{BBox, TriMesh, mesh_bbox, triangle_hash, voxelize};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

type V3 = [f64; 3];

fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
/// `unit3`: the vector over its length (a zero vector stays zero; the JS divides by `|v| || 1`).
fn unit(a: V3) -> V3 {
    let l = js::hypot3(a[0], a[1], a[2]);
    let l = if l == 0.0 || l.is_nan() { 1.0 } else { l };
    [a[0] / l, a[1] / l, a[2] / l]
}

fn check_mesh(m: &TriMesh) -> Result<(), String> {
    let nv = m.positions.len() / 3;
    if m.indices.len() % 3 != 0 || m.indices.iter().any(|i| *i >= nv) {
        return Err("The triangle indices do not fit the positions.".into());
    }
    if m.tri_face.as_ref().is_some_and(|f| f.len() < m.indices.len() / 3) {
        return Err("The face list is shorter than the triangles.".into());
    }
    Ok(())
}
fn face_of(m: &TriMesh, t: usize) -> f64 {
    m.tri_face.as_ref().and_then(|f| f.get(t)).copied().unwrap_or(0.0)
}
fn pt(m: &TriMesh, i: usize) -> V3 {
    [m.positions[3 * i], m.positions[3 * i + 1], m.positions[3 * i + 2]]
}
fn tri(m: &TriMesh, t: usize) -> [usize; 3] {
    [m.indices[3 * t], m.indices[3 * t + 1], m.indices[3 * t + 2]]
}

/// What `faceNormal` answers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FaceNormal {
    pub n: V3,
    pub flat: f64,
    pub area: f64,
}
impl FaceNormal {
    pub fn to_json(&self) -> Value {
        json!({"n": jv::pt3(self.n), "flat": jv::num(self.flat), "area": jv::num(self.area)})
    }
}

/// `faceNormal(mesh, fi)`: area-weighted outward normal and area of a face from the mesh's triangles.
pub fn face_normal(mesh: &TriMesh, fi: f64) -> Result<FaceNormal, String> {
    check_mesh(mesh)?;
    let mut s = [0.0; 3];
    let mut area = 0.0;
    for t in 0..mesh.indices.len() / 3 {
        if face_of(mesh, t) != fi {
            continue;
        }
        let [a, b, c] = tri(mesh, t);
        let (pa, pb, pc) = (pt(mesh, a), pt(mesh, b), pt(mesh, c));
        let n = cross(sub(pb, pa), sub(pc, pa));
        s[0] += n[0];
        s[1] += n[1];
        s[2] += n[2];
        area += js::hypot3(n[0], n[1], n[2]) / 2.0;
    }
    let l = js::hypot3(s[0], s[1], s[2]);
    Ok(FaceNormal {
        n: if l > 0.0 { [s[0] / l, s[1] / l, s[2] / l] } else { [0.0, 0.0, 1.0] },
        flat: if area > 0.0 { l / 2.0 / area } else { 0.0 },
        area,
    })
}

/// `faceHoleArea(mesh, fi, n)` → (holes, loops): the area of the holes of a flat face (mm²).
pub fn face_hole_area(mesh: &TriMesh, fi: f64, n: V3) -> Result<(f64, usize), String> {
    check_mesh(mesh)?;
    // edge counts in first-seen order (the JS Map)
    let mut order: Vec<(usize, usize)> = Vec::new();
    let mut cnt: HashMap<(usize, usize), usize> = HashMap::new();
    for t in 0..mesh.indices.len() / 3 {
        if face_of(mesh, t) != fi {
            continue;
        }
        let tr = tri(mesh, t);
        for k in 0..3 {
            let key = (tr[k], tr[(k + 1) % 3]);
            let e = cnt.entry(key).or_insert(0);
            if *e == 0 {
                order.push(key);
            }
            *e += 1;
        }
    }
    let mut next: Vec<(usize, usize)> = Vec::new(); // insertion-ordered map a → b
    let mut next_at: HashMap<usize, usize> = HashMap::new();
    for &(a, b) in &order {
        if !cnt.contains_key(&(b, a)) {
            match next_at.get(&a) {
                Some(&i) => next[i].1 = b,
                None => {
                    next_at.insert(a, next.len());
                    next.push((a, b));
                }
            }
        }
    }
    let (mut holes, mut loops) = (0.0, 0usize);
    let mut seen: HashSet<usize> = HashSet::new();
    for &(a0, _) in &next {
        if seen.contains(&a0) {
            continue;
        }
        let (mut a, mut area, mut guard) = (a0, 0.0, 0u64);
        loop {
            seen.insert(a);
            let Some(&i) = next_at.get(&a) else { break };
            let b = next[i].1;
            area += dot(cross(pt(mesh, a), pt(mesh, b)), n) / 2.0;
            a = b;
            guard += 1;
            if a == a0 || guard >= 1_000_000 {
                break;
            }
        }
        loops += 1;
        if area < 0.0 {
            holes -= area;
        }
    }
    Ok((holes, loops))
}

/// What `lidCells` answers.
#[derive(Clone, Debug, PartialEq)]
pub struct Lid {
    pub cells: Vec<usize>,
    pub holes: usize,
    pub area: f64,
}

/// `lidCells(grid, solid, mesh, fi, n, o)`: the cells just behind a flat face's plane over its holes; None when the face has no hole.
pub fn lid_cells(grid: &Grid, solid: &[u8], mesh: &TriMesh, fi: f64, n: V3, o: V3) -> Result<Option<Lid>, String> {
    check_mesh(mesh)?;
    let (h, nx, ny, nz, origin) = (grid.h, grid.nx, grid.ny, grid.nz, grid.origin);
    let rf = if js::abs(n[0]) < 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] };
    let u = unit(cross(n, rf));
    let v = cross(n, u);
    let mut tris: Vec<[[f64; 2]; 3]> = Vec::new();
    let (mut umin, mut umax, mut vmin, mut vmax) = (f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY);
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for t in 0..mesh.indices.len() / 3 {
        if face_of(mesh, t) != fi {
            continue;
        }
        let mut pts = [[0.0; 2]; 3];
        for (k, slot) in pts.iter_mut().enumerate() {
            let p = pt(mesh, mesh.indices[3 * t + k]);
            for c in 0..3 {
                lo[c] = js::min(lo[c], p[c]);
                hi[c] = js::max(hi[c], p[c]);
            }
            let d = sub(p, o);
            *slot = [dot(d, u), dot(d, v)];
        }
        for [a, b] in pts {
            umin = js::min(umin, a);
            umax = js::max(umax, a);
            vmin = js::min(vmin, b);
            vmax = js::max(vmax, b);
        }
        tris.push(pts);
    }
    if tris.is_empty() {
        return Ok(None);
    }
    let ps = h / 2.0;
    let wf = ((umax - umin) / ps).ceil() + 5.0;
    let hf = ((vmax - vmin) / ps).ceil() + 5.0;
    if !(wf * hf <= 16e6) {
        return Ok(None);
    }
    let (w, hh) = (wf as usize, hf as usize);
    let (u0, v0) = (umin - 2.0 * ps, vmin - 2.0 * ps);
    let mut cov = vec![0u8; w * hh];
    let mark = |cov: &mut Vec<u8>, a: f64, b: f64| {
        let i = ((a - u0) / ps).floor();
        let j = ((b - v0) / ps).floor();
        if i >= 0.0 && j >= 0.0 && i < wf && j < hf {
            cov[(i as usize) + w * (j as usize)] = 1;
        }
    };
    for [a, b, c] in &tris {
        // pixel centres inside the triangle, and its edges sampled finely (conservative: thin rims stay closed)
        let fl = |x: f64| ((x - u0) / ps).floor();
        let i0 = js::max(0.0, fl(js::min(js::min(a[0], b[0]), c[0])));
        let i1 = js::min(w as f64 - 1.0, fl(js::max(js::max(a[0], b[0]), c[0])));
        let fv = |x: f64| ((x - v0) / ps).floor();
        let j0 = js::max(0.0, fv(js::min(js::min(a[1], b[1]), c[1])));
        let j1 = js::min(hh as f64 - 1.0, fv(js::max(js::max(a[1], b[1]), c[1])));
        let d = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
        if js::abs(d) > 1e-18 {
            let mut j = j0;
            while j <= j1 {
                let mut i = i0;
                while i <= i1 {
                    let x = u0 + (i + 0.5) * ps;
                    let y = v0 + (j + 0.5) * ps;
                    let w1 = ((b[0] - x) * (c[1] - y) - (b[1] - y) * (c[0] - x)) / d;
                    let w2 = ((c[0] - x) * (a[1] - y) - (c[1] - y) * (a[0] - x)) / d;
                    let w3 = 1.0 - w1 - w2;
                    if w1 >= -1e-9 && w2 >= -1e-9 && w3 >= -1e-9 {
                        cov[(i as usize) + w * (j as usize)] = 1;
                    }
                    i += 1.0;
                }
                j += 1.0;
            }
        }
        for (p, q) in [(a, b), (b, c), (c, a)] {
            let l = js::hypot2(q[0] - p[0], q[1] - p[1]);
            let k = js::max(1.0, (l / (ps / 3.0)).ceil());
            let mut s = 0.0;
            while s <= k {
                mark(&mut cov, p[0] + (q[0] - p[0]) * s / k, p[1] + (q[1] - p[1]) * s / k);
                s += 1.0;
            }
        }
    }
    // flood the uncovered pixels from the border: what it cannot reach is a hole
    let mut out = vec![0u8; w * hh];
    let mut stack: Vec<usize> = Vec::new();
    let push = |i: usize, cov: &[u8], out: &mut Vec<u8>, stack: &mut Vec<usize>| {
        if cov[i] == 0 && out[i] == 0 {
            out[i] = 1;
            stack.push(i);
        }
    };
    for i in 0..w {
        push(i, &cov, &mut out, &mut stack);
        push(i + w * (hh - 1), &cov, &mut out, &mut stack);
    }
    for j in 0..hh {
        push(w * j, &cov, &mut out, &mut stack);
        push(w - 1 + w * j, &cov, &mut out, &mut stack);
    }
    while let Some(p) = stack.pop() {
        let i = p % w;
        let j = (p - i) / w;
        if i > 0 {
            push(p - 1, &cov, &mut out, &mut stack);
        }
        if i < w - 1 {
            push(p + 1, &cov, &mut out, &mut stack);
        }
        if j > 0 {
            push(p - w, &cov, &mut out, &mut stack);
        }
        if j < hh - 1 {
            push(p + w, &cov, &mut out, &mut stack);
        }
    }
    let holes = (0..w * hh).filter(|p| cov[*p] == 0 && out[*p] == 0).count();
    if holes == 0 {
        return Ok(None);
    }
    // cells behind the plane (signed distance in (−T, 0], T the L1 thickness) over the face or its holes
    let tt = h * (js::abs(n[0]) + js::abs(n[1]) + js::abs(n[2]));
    let dims = [nx, ny, nz];
    let mut bx = [[0usize; 2]; 3];
    for c in 0..3 {
        let a = js::max(0.0, ((lo[c] - tt - h - origin[c]) / h).floor());
        let b = js::min(dims[c] as f64 - 1.0, ((hi[c] + tt + h - origin[c]) / h).floor());
        bx[c] = [a as usize, if b < 0.0 { 0 } else { b as usize }];
        if b < 0.0 {
            // an empty range: the loops below must not run
            bx[c] = [1, 0];
        }
    }
    let mut cells = Vec::new();
    for k in bx[2][0]..=bx[2][1] {
        for j in bx[1][0]..=bx[1][1] {
            for i in bx[0][0]..=bx[0][1] {
                let e = i + nx * (j + ny * k);
                if e >= solid.len() || solid[e] != 0 {
                    continue;
                }
                let c = [origin[0] + (i as f64 + 0.5) * h, origin[1] + (j as f64 + 0.5) * h, origin[2] + (k as f64 + 0.5) * h];
                let d = sub(c, o);
                let s = dot(d, n);
                if !(s > -tt - 1e-9 * h && s <= 1e-9 * h) {
                    continue;
                }
                let pi = ((dot(d, u) - u0) / ps).floor();
                let pj = ((dot(d, v) - v0) / ps).floor();
                if pi < 0.0 || pj < 0.0 || pi >= wf || pj >= hf || out[(pi as usize) + w * (pj as usize)] != 0 {
                    continue;
                }
                cells.push(e);
            }
        }
    }
    Ok(Some(Lid { cells, holes, area: holes as f64 * ps * ps }))
}

/// A hit of a segment on the mesh.
struct Hit {
    t: f64,
    face: f64,
    n: V3,
}

fn first_hit(mesh: &TriMesh, hash: &crate::voxel::TriHash, p: V3, d: V3) -> Option<Hit> {
    let mid = [p[0] + d[0] / 2.0, p[1] + d[1] / 2.0, p[2] + d[2] / 2.0];
    let mut best: Option<Hit> = None;
    for &t in hash.near(mid) {
        let [a, b, c] = tri(mesh, t);
        let (pa, pb, pc) = (pt(mesh, a), pt(mesh, b), pt(mesh, c));
        let e1 = sub(pb, pa);
        let e2 = sub(pc, pa);
        let pv = cross(d, e2);
        let det = dot(e1, pv);
        if js::abs(det) < 1e-20 {
            continue;
        }
        let inv = 1.0 / det;
        let tv = sub(p, pa);
        let uu = dot(tv, pv) * inv;
        if uu < -1e-9 || uu > 1.0 + 1e-9 {
            continue;
        }
        let qv = cross(tv, e1);
        let vv = dot(d, qv) * inv;
        if vv < -1e-9 || uu + vv > 1.0 + 1e-9 {
            continue;
        }
        let s = dot(e2, qv) * inv;
        if s < -1e-9 || s > 1.0 + 1e-9 {
            continue;
        }
        if best.as_ref().is_none_or(|b| s < b.t) {
            let nn = cross(e1, e2);
            let l = js::hypot3(nn[0], nn[1], nn[2]);
            let l = if l == 0.0 || l.is_nan() { 1.0 } else { l };
            let sg = if dot(nn, d) >= 0.0 { 1.0 / l } else { -1.0 / l };
            best = Some(Hit { t: js::max(0.0, js::min(1.0, s)), face: face_of(mesh, t), n: [nn[0] * sg, nn[1] * sg, nn[2] * sg] });
        }
    }
    best
}

/// One opening: `{ role: 'inlet' | 'outlet', faces: [face index] }`.
#[derive(Clone, Debug)]
pub struct Opening {
    pub role: String,
    pub faces: Vec<f64>,
}
/// What the spec says of one B-rep face: `{ type, n?, o?, area? }`.
#[derive(Clone, Debug, Default)]
pub struct FaceSpec {
    pub kind: String,
    pub n: Option<V3>,
    pub o: Option<V3>,
    pub area: Option<f64>,
}
/// The flow domain spec.
#[derive(Clone, Debug)]
pub struct Spec {
    pub external: bool,
    pub h: f64,
    pub openings: Vec<Opening>,
    /// external: (up, down, side) mm.
    pub box_: (f64, f64, f64),
    pub dir: V3,
    pub interpolated: bool,
    /// `spec.faces[fi]`.
    pub faces: Vec<Option<FaceSpec>>,
}

/// A boundary group of the domain.
#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub kind: String,
    pub name: Option<String>,
    pub axis: Option<usize>,
    pub opening: Option<usize>,
    pub face: Option<f64>,
    pub dir: Option<V3>,
    pub lid: Option<bool>,
    pub area: Option<f64>,
}
impl Group {
    fn plain(kind: &str) -> Group {
        Group { kind: kind.into(), name: None, axis: None, opening: None, face: None, dir: None, lid: None, area: None }
    }
    pub fn to_json(&self) -> Value {
        let mut o = serde_json::Map::new();
        o.insert("type".into(), self.kind.as_str().into());
        if let Some(n) = &self.name {
            o.insert("name".into(), n.as_str().into());
        }
        if let Some(a) = self.axis {
            o.insert("axis".into(), jv::unum(a));
        }
        if let Some(a) = self.opening {
            o.insert("opening".into(), jv::unum(a));
        }
        if let Some(f) = self.face {
            o.insert("face".into(), jv::num(f));
        }
        if let Some(d) = self.dir {
            o.insert("dir".into(), jv::pt3(d));
        }
        if let Some(l) = self.lid {
            o.insert("lid".into(), l.into());
        }
        if let Some(a) = self.area {
            o.insert("area".into(), jv::num(a));
        }
        Value::Object(o)
    }
}

/// The counts of the domain.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Counts {
    pub lid_cells: usize,
    pub cavities: Option<usize>,
    pub dropped: Option<usize>,
    pub no_outlet: Option<usize>,
    pub no_inlet: Option<usize>,
    pub fluid: usize,
}
impl Counts {
    pub fn to_json(&self) -> Value {
        let mut o = serde_json::Map::new();
        o.insert("lidCells".into(), jv::unum(self.lid_cells));
        for (k, v) in [("cavities", self.cavities), ("dropped", self.dropped), ("noOutlet", self.no_outlet), ("noInlet", self.no_inlet)] {
            if let Some(v) = v {
                o.insert(k.into(), jv::unum(v));
            }
        }
        o.insert("fluid".into(), jv::unum(self.fluid));
        Value::Object(o)
    }
}

/// One cut link: the group it belongs to, the distance fraction used (`q`), the true one (`d`) and the surface normal into the solid.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WallLink {
    pub g: usize,
    pub q: f64,
    pub d: f64,
    pub n: Option<V3>,
}

/// What `flowDomain` answers.
#[derive(Clone, Debug)]
pub struct Domain {
    pub nx: usize,
    pub ny: usize,
    pub nz: usize,
    pub h: f64,
    pub origin: V3,
    pub kind: Vec<i32>,
    pub groups: Vec<Option<Group>>,
    pub opening_groups: Vec<Vec<usize>>,
    pub face_mode: Vec<Vec<&'static str>>,
    pub counts: Counts,
    pub problems: Vec<String>,
    pub solid: Vec<u8>,
    wall: HashMap<usize, WallLink>,
}
impl Domain {
    /// `wallGroup(cell, q)`.
    pub fn wall_group(&self, cell: usize, q: usize) -> Option<&WallLink> {
        self.wall.get(&(cell * Q + q))
    }
    /// `wallLinks`.
    pub fn wall_links(&self) -> usize {
        self.wall.len()
    }
}

/// `centroidOf(mesh, fi)`.
fn centroid_of(mesh: &TriMesh, fi: f64) -> V3 {
    let mut s = [0.0; 3];
    let mut n = 0usize;
    for t in 0..mesh.indices.len() / 3 {
        if face_of(mesh, t) == fi {
            for k in 0..3 {
                let p = pt(mesh, mesh.indices[3 * t + k]);
                s[0] += p[0];
                s[1] += p[1];
                s[2] += p[2];
                n += 1;
            }
        }
    }
    if n > 0 { [s[0] / n as f64, s[1] / n as f64, s[2] / n as f64] } else { [0.0; 3] }
}

fn face_spec(spec: &Spec, fi: f64) -> Option<&FaceSpec> {
    if fi >= 0.0 && js::is_integer(fi) { spec.faces.get(fi as usize).and_then(Option::as_ref) } else { None }
}

/// `flowDomain(mesh, spec)`. `Err` is the JS's thrown message.
pub fn flow_domain(mesh: &TriMesh, spec: &Spec) -> Result<Domain, String> {
    check_mesh(mesh)?;
    let h = spec.h;
    let mut problems: Vec<String> = Vec::new();
    let bb = mesh_bbox(mesh);
    let bx: BBox = if spec.external {
        let d = spec.dir;
        let ax = (0..3).fold(0usize, |m, a| if js::abs(d[a]) > js::abs(d[m]) { a } else { m });
        let sg = if d[ax] > 0.0 {
            1.0
        } else if d[ax] < 0.0 {
            -1.0
        } else {
            1.0
        };
        let pad = |v: f64| js::max(1.0, (v / h - 1e-9).ceil()) * h;
        let (up, down, side) = spec.box_;
        let mut lo = [0.0; 3];
        let mut hi = [0.0; 3];
        for a in 0..3 {
            lo[a] = bb.min[a] - pad(if a == ax { if sg > 0.0 { up } else { down } } else { side });
            hi[a] = bb.max[a] + pad(if a == ax { if sg > 0.0 { down } else { up } } else { side });
        }
        // one more layer outside the box for the boundary cells
        BBox { min: [lo[0] - h, lo[1] - h, lo[2] - h], max: [hi[0] + h, hi[1] + h, hi[2] + h] }
    } else {
        BBox {
            min: [bb.min[0] - 2.0 * h, bb.min[1] - 2.0 * h, bb.min[2] - 2.0 * h],
            max: [bb.max[0] + 2.0 * h, bb.max[1] + 2.0 * h, bb.max[2] + 2.0 * h],
        }
    };
    let vox = voxelize(mesh, h, Some(&bx), false)?;
    let g = &vox.grid;
    let (nx, ny, nz, origin) = (g.nx, g.ny, g.nz, g.origin);
    let ncell = nx * ny * nz;
    let nxy = nx * ny;
    if ncell as f64 > 40e6 {
        return Err(t("study.flow.err.domain_too_large", &[]));
    }
    let mut kind: Vec<i32> = (0..ncell).map(|e| if g.solid[e] != 0 { -1 } else { 0 }).collect();
    let mut groups: Vec<Option<Group>> = vec![None];
    let mut opening_groups: Vec<Vec<usize>> = Vec::new();
    let mut face_mode: Vec<Vec<&'static str>> = Vec::new();
    let mut face_group: Vec<(f64, usize)> = Vec::new();
    let mut counts = Counts::default();
    let ijk_of = |e: usize| -> (usize, usize, usize) {
        let i = e % nx;
        let j = ((e - i) / nx) % ny;
        (i, j, (e - i - nx * j) / nxy)
    };
    fn flood(
        kind: &mut [i32],
        dims: (usize, usize, usize),
        seed: &dyn Fn(&[i32], usize) -> bool,
        passable: &dyn Fn(&[i32], usize) -> bool,
        label: i32,
    ) {
        let (nx, ny, nz) = dims;
        let nxy = nx * ny;
        let ncell = nx * ny * nz;
        let mut stack: Vec<usize> = Vec::new();
        for e in 0..ncell {
            if seed(kind, e) && passable(kind, e) {
                kind[e] = label;
                stack.push(e);
            }
        }
        while let Some(e) = stack.pop() {
            let i = e % nx;
            let j = ((e - i) / nx) % ny;
            let k = (e - i - nx * j) / nxy;
            let mut go = |kind: &mut [i32], t: usize| {
                if passable(kind, t) {
                    kind[t] = label;
                    stack.push(t);
                }
            };
            if i > 0 {
                go(kind, e - 1);
            }
            if i < nx - 1 {
                go(kind, e + 1);
            }
            if j > 0 {
                go(kind, e - nx);
            }
            if j < ny - 1 {
                go(kind, e + nx);
            }
            if k > 0 {
                go(kind, e - nxy);
            }
            if k < nz - 1 {
                go(kind, e + nxy);
            }
        }
    }
    let dims = (nx, ny, nz);
    if spec.external {
        let d = spec.dir;
        groups.push(Some(Group { name: Some("inflow".into()), ..Group::plain("velocity") }));
        groups.push(Some(Group { name: Some("outflow".into()), ..Group::plain("pressure") }));
        for a in 0..3 {
            groups.push(Some(Group { axis: Some(a), ..Group::plain("slip") }));
        }
        let eps = 1e-6;
        for k in 0..nz {
            for j in 0..ny {
                for i in 0..nx {
                    let ijk = [i, j, k];
                    let dm = [nx, ny, nz];
                    let (mut g_in, mut g_out, mut slip) = (false, false, -1i32);
                    for a in 0..3 {
                        let side = if ijk[a] == 0 {
                            -1.0
                        } else if ijk[a] == dm[a] - 1 {
                            1.0
                        } else {
                            0.0
                        };
                        if side == 0.0 {
                            continue;
                        }
                        let un = side * d[a];
                        if un < -eps {
                            g_in = true;
                        } else if un > eps {
                            g_out = true;
                        } else if slip < 0 {
                            slip = a as i32;
                        }
                    }
                    if !g_in && !g_out && slip < 0 {
                        continue;
                    }
                    kind[i + nx * (j + ny * k)] = if g_in {
                        1
                    } else if g_out {
                        2
                    } else {
                        3 + slip
                    };
                }
            }
        }
        // fluid: cells reachable from the boundary layer
        let mark = -3;
        let seeds = move |kd: &[i32], e: usize| -> bool {
            if kd[e] != 0 {
                return false;
            }
            let i = e % nx;
            let j = ((e - i) / nx) % ny;
            let k = (e - i - nx * j) / nxy;
            i == 1 || j == 1 || k == 1 || i + 2 == nx || j + 2 == ny || k + 2 == nz
        };
        flood(&mut kind, dims, &seeds, &|kd, e| kd[e] == 0, mark);
        for v in kind.iter_mut() {
            *v = if *v == mark {
                0
            } else if *v == 0 {
                -1
            } else {
                *v
            };
        }
    } else {
        // lids and caps, one group per opening face
        for (oi, op) in spec.openings.iter().enumerate() {
            let mut gs: Vec<usize> = Vec::new();
            let mut modes: Vec<&'static str> = Vec::new();
            for &fi in &op.faces {
                let fnorm = face_normal(mesh, fi)?;
                let f = face_spec(spec, fi);
                let mut lid: Option<Lid> = None;
                match f {
                    Some(fs) if fs.kind == "plane" && fs.n.is_some() && fs.o.is_some() => {
                        if let (Some(n), Some(o)) = (fs.n, fs.o) {
                            lid = lid_cells(g, &g.solid, mesh, fi, n, o)?;
                        }
                    }
                    _ => {
                        if fnorm.flat > 0.999 && fnorm.area > 0.0 {
                            lid = lid_cells(g, &g.solid, mesh, fi, fnorm.n, centroid_of(mesh, fi))?;
                        }
                    }
                }
                let gi = groups.len();
                let gtype = if op.role == "inlet" { "velocity" } else { "pressure" };
                match lid.filter(|l| !l.cells.is_empty()) {
                    Some(l) => {
                        let nrm = f.and_then(|x| x.n).unwrap_or(fnorm.n);
                        let ha = face_hole_area(mesh, fi, nrm)?.0;
                        groups.push(Some(Group {
                            opening: Some(oi),
                            face: Some(fi),
                            dir: Some([-nrm[0], -nrm[1], -nrm[2]]),
                            lid: Some(true),
                            area: Some(if ha > 0.0 { ha } else { l.area }),
                            ..Group::plain(gtype)
                        }));
                        for &e in &l.cells {
                            kind[e] = gi as i32;
                        }
                        counts.lid_cells += l.cells.len();
                        modes.push("lid");
                    }
                    None => {
                        let area = match f.and_then(|x| x.area) {
                            Some(a) if jv::truthy(Some(&jv::num(a))) => a,
                            _ => fnorm.area,
                        };
                        groups.push(Some(Group {
                            opening: Some(oi),
                            face: Some(fi),
                            dir: Some(fnorm.n),
                            lid: Some(false),
                            area: Some(area),
                            ..Group::plain(gtype)
                        }));
                        match face_group.iter_mut().find(|(f, _)| *f == fi) {
                            Some(slot) => slot.1 = gi,
                            None => face_group.push((fi, gi)),
                        }
                        modes.push("cap");
                        if fnorm.flat < 0.98 {
                            problems.push("curved".into());
                        }
                    }
                }
                gs.push(gi);
            }
            opening_groups.push(gs);
            face_mode.push(modes);
        }
        // the outside: flood from the grid's border through empty cells
        let border = move |_: &[i32], e: usize| -> bool {
            let i = e % nx;
            let j = ((e - i) / nx) % ny;
            let k = (e - i - nx * j) / nxy;
            i == 0 || j == 0 || k == 0 || i == nx - 1 || j == ny - 1 || k == nz - 1
        };
        flood(&mut kind, dims, &border, &|kd, e| kd[e] == 0, -2);
    }
    // wall links: cut each fluid → solid link against the mesh (q, face)
    let hash = triangle_hash(mesh, 2.0 * h, 1.5 * h);
    let mut wall: HashMap<usize, WallLink> = HashMap::new();
    for e in 0..ncell {
        if kind[e] != 0 {
            continue;
        }
        let (i, j, k) = ijk_of(e);
        let p = [origin[0] + (i as f64 + 0.5) * h, origin[1] + (j as f64 + 0.5) * h, origin[2] + (k as f64 + 0.5) * h];
        for q in 1..Q {
            let (ii, jj, kk) = (i as i64 + i64::from(CX[q]), j as i64 + i64::from(CY[q]), k as i64 + i64::from(CZ[q]));
            if ii < 0 || jj < 0 || kk < 0 || ii >= nx as i64 || jj >= ny as i64 || kk >= nz as i64 {
                continue;
            }
            let tcell = ii as usize + nx * (jj as usize + ny * kk as usize);
            if kind[tcell] >= 0 {
                continue;
            }
            let hit = first_hit(mesh, &hash, p, [f64::from(CX[q]) * h, f64::from(CY[q]) * h, f64::from(CZ[q]) * h]);
            let gi = hit.as_ref().and_then(|ht| face_group.iter().find(|(f, _)| *f == ht.face)).map_or(0, |(_, g)| *g);
            // q: where the link meets the wall (½ for bounce-back walls); d and n are kept for the turbulence wall model either way
            if gi != 0 || hit.is_some() {
                wall.insert(
                    e * Q + q,
                    WallLink {
                        g: gi,
                        q: match &hit {
                            Some(ht) if spec.interpolated => ht.t,
                            _ => 0.5,
                        },
                        d: hit.as_ref().map_or(0.5, |ht| ht.t),
                        n: hit.as_ref().map(|ht| ht.n),
                    },
                );
            }
        }
    }
    // internal: keep only cavities that touch an opening
    if !spec.external {
        let mut comp = vec![-1i64; ncell];
        let mut touches: Vec<Vec<String>> = Vec::new();
        let mut nc: i64 = 0;
        for e0 in 0..ncell {
            if kind[e0] != 0 || comp[e0] >= 0 {
                continue;
            }
            let mut roles: Vec<String> = Vec::new();
            let mut stack = vec![e0];
            comp[e0] = nc;
            while let Some(e) = stack.pop() {
                let (i, j, k) = ijk_of(e);
                for q in 1..Q {
                    let (ii, jj, kk) = (i as i64 + i64::from(CX[q]), j as i64 + i64::from(CY[q]), k as i64 + i64::from(CZ[q]));
                    if ii < 0 || jj < 0 || kk < 0 || ii >= nx as i64 || jj >= ny as i64 || kk >= nz as i64 {
                        continue;
                    }
                    let tcell = ii as usize + nx * (jj as usize + ny * kk as usize);
                    let kt = kind[tcell];
                    if kt >= 1 {
                        if let Some(Some(gr)) = groups.get(kt as usize)
                            && !roles.contains(&gr.kind)
                        {
                            roles.push(gr.kind.clone());
                        }
                    } else if kt < 0 {
                        if let Some(w) = wall.get(&(e * Q + q))
                            && w.g != 0
                            && let Some(Some(gr)) = groups.get(w.g)
                            && !roles.contains(&gr.kind)
                        {
                            roles.push(gr.kind.clone());
                        }
                    } else if q <= 6 && comp[tcell] < 0 {
                        comp[tcell] = nc;
                        stack.push(tcell);
                    }
                }
            }
            touches.push(roles);
            nc += 1;
        }
        let (mut dropped, mut no_outlet, mut no_inlet) = (0usize, 0usize, 0usize);
        for e in 0..ncell {
            if kind[e] != 0 {
                continue;
            }
            if touches[comp[e] as usize].is_empty() {
                kind[e] = -1;
            }
        }
        for r in &touches {
            if r.is_empty() {
                dropped += 1;
            } else {
                if !r.iter().any(|x| x == "pressure") {
                    no_outlet += 1;
                }
                if !r.iter().any(|x| x == "velocity") {
                    no_inlet += 1;
                }
            }
        }
        counts.cavities = Some(nc as usize);
        counts.dropped = Some(dropped);
        counts.no_outlet = Some(no_outlet);
        counts.no_inlet = Some(no_inlet);
    }
    counts.fluid = kind.iter().filter(|v| **v == 0).count();
    wall.retain(|key, _| kind[key / Q] == 0);
    Ok(Domain { nx, ny, nz, h, origin, kind, groups, opening_groups, face_mode, counts, problems, solid: g.solid.clone(), wall })
}

/// `frontalArea(mesh, dir, res)`: the area of a mesh seen along `dir` (projected triangles rasterized on a res × res grid), mm².
pub fn frontal_area(mesh: &TriMesh, dir: V3, res: f64) -> Result<f64, String> {
    check_mesh(mesh)?;
    let d = unit(dir);
    let rf = if js::abs(d[0]) < 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] };
    let u = unit(cross(d, rf));
    let v = cross(d, u);
    let nv = mesh.positions.len() / 3;
    let mut uu = vec![0.0; nv];
    let mut vv = vec![0.0; nv];
    let (mut u0, mut u1, mut v0, mut v1) = (f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY);
    for i in 0..nv {
        let p = pt(mesh, i);
        uu[i] = dot(p, u);
        vv[i] = dot(p, v);
        u0 = js::min(u0, uu[i]);
        u1 = js::max(u1, uu[i]);
        v0 = js::min(v0, vv[i]);
        v1 = js::max(v1, vv[i]);
    }
    let ps0 = js::max(u1 - u0, v1 - v0) / res;
    let ps = if ps0 == 0.0 || ps0.is_nan() { 1.0 } else { ps0 };
    let wf = ((u1 - u0) / ps).ceil() + 1.0;
    let hf = ((v1 - v0) / ps).ceil() + 1.0;
    if !(wf * hf <= 64e6) {
        return Err("The raster is too large.".into());
    }
    let (w, hh) = (wf as usize, hf as usize);
    let mut cov = vec![0u8; w * hh];
    for t in 0..mesh.indices.len() / 3 {
        let [a, b, c] = tri(mesh, t);
        let (pa, pb, pc) = ([uu[a], vv[a]], [uu[b], vv[b]], [uu[c], vv[c]]);
        let det = (pb[0] - pa[0]) * (pc[1] - pa[1]) - (pb[1] - pa[1]) * (pc[0] - pa[0]);
        if js::abs(det) < 1e-18 {
            continue;
        }
        let i0 = js::max(0.0, ((js::min(js::min(pa[0], pb[0]), pc[0]) - u0) / ps).floor());
        let i1 = js::min(w as f64 - 1.0, ((js::max(js::max(pa[0], pb[0]), pc[0]) - u0) / ps).floor());
        let j0 = js::max(0.0, ((js::min(js::min(pa[1], pb[1]), pc[1]) - v0) / ps).floor());
        let j1 = js::min(hh as f64 - 1.0, ((js::max(js::max(pa[1], pb[1]), pc[1]) - v0) / ps).floor());
        let mut j = j0;
        while j <= j1 {
            let mut i = i0;
            while i <= i1 {
                let x = u0 + (i + 0.5) * ps;
                let y = v0 + (j + 0.5) * ps;
                let w1 = ((pb[0] - x) * (pc[1] - y) - (pb[1] - y) * (pc[0] - x)) / det;
                let w2 = ((pc[0] - x) * (pa[1] - y) - (pc[1] - y) * (pa[0] - x)) / det;
                if w1 >= 0.0 && w2 >= 0.0 && w1 + w2 <= 1.0 {
                    cov[(i as usize) + w * (j as usize)] = 1;
                }
                i += 1.0;
            }
            j += 1.0;
        }
    }
    let n = cov.iter().filter(|c| **c != 0).count();
    Ok(n as f64 * ps * ps)
}
