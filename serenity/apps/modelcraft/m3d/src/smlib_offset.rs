//! kernel-smlib/offset.js — offsets with round corners, walls (openings, a thickness per face) and thickened sheets, all made by
//! SMLib and each handed out only after it is checked against the source: every point of the result is where the definition says
//! it may be, and every point the definition puts on the boundary is there. A result that fails a check is refused. Ported from
//! `modelcraft-0.17.0/app/kernel-smlib/offset.js` (shipped unchanged by ModelCraft and PartCraft).
//!
//! The JavaScript's `createOffsetOps(K)` takes the adapter's own helpers (`call`, `entry`, `adopt`, `finish`, `drop`, `tessellate`,
//! `topoOf`, `edges`, ...); here they are the [`OffsetKernel`] trait (which includes the calls of
//! [`ProfileEngine`](crate::smlib_profile_solid::ProfileEngine)), and [`OffsetOps`] is the object `createOffsetOps` returns. Nothing
//! in this tree implements [`OffsetKernel`]: its implementation is the SMLib WebAssembly engine (see `smlib_index`). Every way
//! through an offset, every check and the order of the engine calls are ported and run against any implementation.

use std::collections::HashSet;

use serde_json::{Value, json};

use crate::js;
use crate::smlib_index::mesh_check;
use crate::smlib_offset_round::round_grown;
use crate::smlib_profile_solid::{ProfileEngine, ProfileOps};
use crate::smlib_topo::*;

/// An offset every way refuses on a model over `WORK_OVER` across is asked again of a copy scaled to about `WORK_SIZE` (mm).
pub const WORK_OVER: f64 = 150.0;
pub const WORK_SIZE: f64 = 32.0;

/// A solid the adapter holds: the engine's handle, the handle given out (`public`), its name and the names its faces answer to.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub h: Handle,
    pub public: Handle,
    pub name: String,
    pub aka: Value,
}

/// What `finish` returns: the new solid's public handle, whether it is exact, and the rest of the record.
#[derive(Clone, Debug, PartialEq)]
pub struct Finished {
    pub solid: Handle,
    pub method: String,
    pub out: Value,
}

/// A tessellation: positions (flat), triangle corner indices and the face of each triangle.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mesh {
    pub positions: Vec<f64>,
    pub indices: Vec<usize>,
    pub tri_face: Vec<usize>,
}

/// A row of `edges(solid).edges`: the edge's index and a point on it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EdgeRow {
    pub index: usize,
    pub at: V3,
}

/// The open body `sheet` makes: `'extrude'`, `'revolve'`, `'planar'` or `'sew'`.
#[derive(Clone, Debug)]
pub enum SheetSpec {
    Extrude { profile: Vec<ProfCurve>, direction: V3, distance: f64 },
    Revolve { profile: Vec<ProfCurve>, base: V3, axis: V3, angle: Option<f64> },
    Planar { profile: Vec<ProfCurve> },
    Sew { sheets: Vec<Handle> },
}

/// What `sheet` returns: `{ ok: true, engine, sheet: true, solid }`.
#[derive(Clone, Debug, PartialEq)]
pub struct SheetDone {
    pub engine: String,
    pub solid: Handle,
}

/// The helpers and engine calls `createOffsetOps(K)` uses.
pub trait OffsetKernel: ProfileEngine {
    /// `K.id`.
    fn engine_id(&self) -> String;
    /// `entry(solid)`: the adapter's record of a public handle (`krn.err.handle` when it is none).
    fn entry(&mut self, public: Handle) -> Result<Entry, KernelError>;
    /// `adopt(h, name)`.
    fn adopt(&mut self, h: Handle, name: &str) -> Entry;
    /// `entry.sheet = true`.
    fn mark_sheet(&mut self, e: &Entry);
    /// `finish(t0, h, name, opts, extra, aka)`.
    fn finish(&mut self, t0: f64, h: Handle, name: &str, opts: &Value, extra: &Value, aka: &Value) -> Result<Finished, KernelError>;
    /// `drop(entry)`.
    fn drop_entry(&mut self, e: &Entry) -> Result<(), KernelError>;
    /// `tessellate(public, { angle }).mesh`.
    fn tessellate(&mut self, public: Handle, angle: f64) -> Result<Mesh, KernelError>;
    /// `topoOf(entry)`: the topology with its areas and lengths.
    fn topo_of(&mut self, e: &Entry) -> Result<Topo, KernelError>;
    /// `edges(public).edges`.
    fn edge_rows(&mut self, public: Handle) -> Result<Vec<EdgeRow>, KernelError>;
    /// `call('stats', h).faces`.
    fn face_count(&mut self, h: Handle) -> Result<usize, KernelError>;
    /// `call('offsetBrep', h, d, sharp, tag).solid`.
    fn offset_brep(&mut self, h: Handle, d: f64, sharp: bool, tag: &str) -> Result<Handle, KernelError>;
    /// `K.has('shellBody')`.
    fn has_shell_body(&self) -> bool;
    /// `call('shellBody', h, faces).solid`.
    fn shell_body(&mut self, h: Handle, faces: &[usize]) -> Result<Handle, KernelError>;
    /// `call('importSolid', topo).solid`.
    fn import_solid(&mut self, t: &Topo) -> Result<Handle, KernelError>;
    /// `call('offsetWall', h, t, idx, by, tag).solid`.
    fn offset_wall(&mut self, h: Handle, t: f64, idx: &[usize], by: &[f64], tag: &str) -> Result<Handle, KernelError>;
    /// `call('offsetSheet', h, d, sharp, tag).solid`.
    fn offset_sheet(&mut self, h: Handle, d: f64, sharp: bool, tag: &str) -> Result<Handle, KernelError>;
    /// `call('thickenSheet', h, d, sharp, tag).solid`.
    fn thicken_sheet(&mut self, h: Handle, d: f64, sharp: bool, tag: &str) -> Result<Handle, KernelError>;
    /// `typeof K.planes === 'function'`.
    fn has_planes(&self) -> bool;
    /// `K.planes(entry, d)`: the handle, or `None` (the solid is not a convex one with flat faces).
    fn planes(&mut self, e: &Entry, d: f64) -> Result<Option<Handle>, KernelError>;
    /// `typeof K.module().scaled === 'function'`.
    fn has_scaled(&self) -> bool;
    /// `call('scaled', h, k).solid`.
    fn scaled(&mut self, h: Handle, k: f64) -> Result<Handle, KernelError>;
    /// `call('modelExtent', h).size`.
    fn model_extent(&mut self, h: Handle) -> Result<f64, KernelError>;
    /// `call('sheetExtrude', curves, dir, distance, tag).solid`.
    fn sheet_extrude(&mut self, curves: Vec<ProfCurve>, direction: V3, distance: f64, tag: &str) -> Result<Handle, KernelError>;
    /// `call('sheetRevolve', curves, base, axis, angle, tag).solid`.
    fn sheet_revolve(&mut self, curves: Vec<ProfCurve>, base: V3, axis: V3, angle: f64, tag: &str) -> Result<Handle, KernelError>;
    /// `call('sheetPlanar', curves, tag).solid`.
    fn sheet_planar(&mut self, curves: Vec<ProfCurve>, tag: &str) -> Result<Handle, KernelError>;
    /// `call('sheetSew', handles, tag).solid`.
    fn sheet_sew(&mut self, sheets: &[Handle], tag: &str) -> Result<Handle, KernelError>;
}

fn no(why: &str, more: Value) -> KernelError {
    KernelError::failed(&format!("offset_{why}"), more)
}
fn no0(why: &str) -> KernelError {
    no(why, json!({}))
}

fn is_num(x: f64) -> bool {
    x.is_finite()
}

/// At most `n` of the items, evenly.
pub fn thin<T: Clone>(list: Vec<T>, n: f64) -> Vec<T> {
    if list.len() as f64 <= n {
        return list;
    }
    let step = list.len() as f64 / n;
    (0..n as usize).filter_map(|i| list.get((i as f64 * step).floor() as usize).cloned()).collect()
}

/// A triangle's centre, its unit normal (outward on a solid) and the face it belongs to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tri {
    pub p: V3,
    pub n: V3,
    pub face: usize,
}

/// `samples(mesh, n)`: vertices of a mesh and its triangles' centres with their normals.
#[derive(Clone, Debug, Default)]
pub struct Samples {
    pub verts: Vec<V3>,
    pub tris: Vec<Tri>,
}

fn pt(p: &[f64], i: usize) -> V3 {
    let g = |k: usize| p.get(3 * i + k).copied().unwrap_or(f64::NAN);
    [g(0), g(1), g(2)]
}

pub fn samples(mesh: &Mesh, n: f64) -> Samples {
    let (pp, ii) = (&mesh.positions, &mesh.indices);
    let verts: Vec<V3> = (0..pp.len() / 3).map(|i| pt(pp, i)).collect();
    let mut tris = Vec::new();
    let mut t = 0;
    while t + 2 < ii.len() {
        let (a, b, c) = (pt(pp, ii[t]), pt(pp, ii[t + 1]), pt(pp, ii[t + 2]));
        let m = cross(sub(b, a), sub(c, a));
        let l = len(m);
        if l > 1e-12 {
            tris.push(Tri {
                p: [(a[0] + b[0] + c[0]) / 3.0, (a[1] + b[1] + c[1]) / 3.0, (a[2] + b[2] + c[2]) / 3.0],
                n: [m[0] / l, m[1] / l, m[2] / l],
                face: mesh.tri_face.get(t / 3).copied().unwrap_or(usize::MAX),
            });
        }
        t += 3;
    }
    Samples { verts: thin(verts, n), tris: thin(tris, n) }
}

/// `insideMesh(mesh, pts)`: which of the points lie inside the closed mesh (even-odd along a ray no edge of a drawing is likely to
/// lie on).
pub fn inside_mesh(mesh: &Mesh, pts: &[V3]) -> Vec<bool> {
    let (pp, ii) = (&mesh.positions, &mesh.indices);
    let d = [0.5266403, 0.6691134, 0.5243371];
    let g = |i: usize| pp.get(i).copied().unwrap_or(f64::NAN);
    pts.iter()
        .map(|o| {
            let mut hits = 0;
            let mut t = 0;
            while t + 2 < ii.len() {
                let (a, b, c) = (3 * ii[t], 3 * ii[t + 1], 3 * ii[t + 2]);
                let e1 = [g(b) - g(a), g(b + 1) - g(a + 1), g(b + 2) - g(a + 2)];
                let e2 = [g(c) - g(a), g(c + 1) - g(a + 1), g(c + 2) - g(a + 2)];
                t += 3;
                let h = cross(d, e2);
                let det = e1[0] * h[0] + e1[1] * h[1] + e1[2] * h[2];
                if det.abs() < 1e-14 {
                    continue;
                }
                let v = [o[0] - g(a), o[1] - g(a + 1), o[2] - g(a + 2)];
                let u = (v[0] * h[0] + v[1] * h[1] + v[2] * h[2]) / det;
                if u < 0.0 || u > 1.0 {
                    continue;
                }
                let q = cross(v, e1);
                let w = (d[0] * q[0] + d[1] * q[1] + d[2] * q[2]) / det;
                if w < 0.0 || u + w > 1.0 {
                    continue;
                }
                if (e2[0] * q[0] + e2[1] * q[1] + e2[2] * q[2]) / det > 0.0 {
                    hits += 1;
                }
            }
            hits % 2 == 1
        })
        .collect()
}

/// `within(mesh, long, most)`: points inside the triangles whose longest edge is over `long`: the middles of a grid of up to 8 x 8
/// pieces of each.
pub fn within(mesh: &Mesh, long: f64, most: f64) -> Vec<V3> {
    let (pp, ii) = (&mesh.positions, &mesh.indices);
    let mut out = Vec::new();
    let mut t = 0;
    while t + 2 < ii.len() {
        let (a, b, c) = (pt(pp, ii[t]), pt(pp, ii[t + 1]), pt(pp, ii[t + 2]));
        t += 3;
        let l = js::max(js::max(len(sub(b, a)), len(sub(c, b))), len(sub(a, c)));
        let n = js::min(8.0, (l / long).ceil());
        let mut i = 0.0;
        while i < n && n > 1.0 {
            let mut j = 0.0;
            while i + j < n {
                let u = (i + 1.0 / 3.0) / n;
                let v = (j + 1.0 / 3.0) / n;
                out.push([0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * u + (c[k] - a[k]) * v));
                j += 1.0;
            }
            i += 1.0;
        }
    }
    thin(out, most)
}

/// `sizeOf(verts)`: the diagonal of the box holding the points.
pub fn size_of(verts: &[V3]) -> f64 {
    let (mut lo, mut hi): (V3, V3) = ([1e300; 3], [-1e300; 3]);
    for p in verts {
        for k in 0..3 {
            lo[k] = js::min(lo[k], p[k]);
            hi[k] = js::max(hi[k], p[k]);
        }
    }
    len(sub(hi, lo))
}

/// `shellsOf(topo)`: the source's shells as sets of face indices (faces joined by a shared edge).
pub fn shells_of(topo: &Topo) -> Vec<Vec<usize>> {
    fn find(root: &mut [usize], i: usize) -> usize {
        if root[i] == i {
            return i;
        }
        let r = find(root, root[i]);
        root[i] = r;
        r
    }
    let mut root: Vec<usize> = (0..topo.faces.len()).collect();
    let mut at: std::collections::HashMap<usize, usize> = std::collections::HashMap::new();
    for (i, f) in topo.faces.iter().enumerate() {
        for l in &f.loops {
            for c in l {
                let e = (c.unsigned_abs() as usize).wrapping_sub(1);
                if let Some(other) = at.get(&e).copied() {
                    let (ri, ro) = (find(&mut root, i), find(&mut root, other));
                    root[ri] = ro;
                } else {
                    at.insert(e, i);
                }
            }
        }
    }
    let mut order: Vec<usize> = Vec::new();
    let mut groups: std::collections::HashMap<usize, Vec<usize>> = std::collections::HashMap::new();
    for i in 0..topo.faces.len() {
        let r = find(&mut root, i);
        if !groups.contains_key(&r) {
            order.push(r);
        }
        groups.entry(r).or_default().push(i);
    }
    order.iter().filter_map(|r| groups.remove(r)).collect()
}

/// `shellSolid(topo, faces, flip)`: the solid one shell of the topology bounds (turned over when it bounded a void), as the
/// topology `importSolid` takes (faces without their points, edges without their middles).
pub fn shell_solid(topo: &Topo, faces: &[usize], flip: bool) -> Topo {
    let fs: Vec<Face> = faces
        .iter()
        .filter_map(|i| topo.faces.get(*i))
        .map(|f| Face {
            name: f.name.clone(),
            s: f.s.clone(),
            out: if flip { -f.out } else { f.out },
            loops: if flip { f.loops.iter().map(|l| l.iter().rev().map(|c| -c).collect()).collect() } else { f.loops.clone() },
            at: [f64::NAN; 3],
            pole_inside: false,
            seam_at: None,
        })
        .collect();
    let mut used_e: Vec<usize> = Vec::new();
    for f in &fs {
        for c in f.loops.iter().flatten() {
            let e = (c.unsigned_abs() as usize).wrapping_sub(1);
            if !used_e.contains(&e) {
                used_e.push(e);
            }
        }
    }
    used_e.sort_unstable();
    let mut used_v: Vec<usize> = Vec::new();
    for i in &used_e {
        if let Some(e) = topo.edges.get(*i) {
            for v in e.v {
                if !used_v.contains(&v) {
                    used_v.push(v);
                }
            }
        }
    }
    used_v.sort_unstable();
    let e_at = |i: usize| used_e.iter().position(|x| *x == i).map(|k| k as i64 + 1).unwrap_or(0);
    let v_at = |i: usize| used_v.iter().position(|x| *x == i).unwrap_or(0);
    Topo {
        vertices: used_v.iter().map(|i| topo.vertices.get(*i).copied().unwrap_or([f64::NAN; 3])).collect(),
        edges: used_e
            .iter()
            .filter_map(|i| topo.edges.get(*i))
            .map(|e| Edge { c: e.c.clone(), t: e.t, v: [v_at(e.v[0]), v_at(e.v[1])], mid: None, faces: Vec::new() })
            .collect(),
        faces: fs
            .into_iter()
            .map(|f| {
                let loops = f
                    .loops
                    .iter()
                    .map(|l| l.iter().map(|c| c.signum() * e_at((c.unsigned_abs() as usize).wrapping_sub(1))).collect())
                    .collect();
                Face { loops, ..f }
            })
            .collect(),
    }
}

/// `beside(r, p)`: the distance from `p` to the whole surface a plane, sphere or cylinder record names (others: no answer).
pub fn beside(r: &Surf, p: V3) -> f64 {
    match r.kind {
        SKind::Plane => {
            let n = r.n.unwrap_or([f64::NAN; 3]);
            let l = len(n);
            ((p[0] - r.o[0]) * n[0] + (p[1] - r.o[1]) * n[1] + (p[2] - r.o[2]) * n[2]).abs() / l
        }
        SKind::Sphere => (len(sub(p, r.o)) - r.r).abs(),
        SKind::Cylinder => {
            let l = len(r.z);
            let z = [r.z[0] / l, r.z[1] / l, r.z[2] / l];
            let q = sub(p, r.o);
            let h = q[0] * z[0] + q[1] * z[1] + q[2] * z[2];
            (len([q[0] - h * z[0], q[1] - h * z[1], q[2] - h * z[2]]) - r.r).abs()
        }
        _ => f64::INFINITY,
    }
}

/// The face name's `.inner:` / `.outer:` suffix (the JavaScript's `/\.(?:inner|outer):(.*)$/`): the name of the source face.
fn twin_name(name: &str) -> Option<&str> {
    let at = [".inner:", ".outer:"].iter().filter_map(|p| name.find(p).map(|i| (i, p.len()))).min_by_key(|(i, _)| *i)?;
    let rest = &name[at.0 + at.1..];
    Some(rest.split('\n').next().unwrap_or(rest))
}

fn rim_name(name: Option<&String>) -> bool {
    name.is_some_and(|n| n.contains(".rim"))
}

fn min_of(row: &[f64]) -> f64 {
    row.iter().copied().fold(f64::INFINITY, js::min)
}

fn key(p: V3) -> (u64, u64, u64) {
    ((p[0] + 0.0).to_bits(), (p[1] + 0.0).to_bits(), (p[2] + 0.0).to_bits())
}

/// What `createOffsetOps(K)` returns: `offset`, `wall`, `thicken`, `sheet`, `checkWall`, `checked`, `exactWall`, over a kernel.
pub struct OffsetOps<'a, K: OffsetKernel> {
    pub k: &'a mut K,
}

/// `own`: the thickness of a face of its own (face index, thickness), in the order given.
pub type Own = [(usize, f64)];

impl<K: OffsetKernel> OffsetOps<'_, K> {
    pub fn new(k: &mut K) -> OffsetOps<'_, K> {
        OffsetOps { k }
    }

    fn topo_lite_of(&mut self, s: &Entry) -> Result<Topo, KernelError> {
        self.k.topology(s.h)
    }

    fn mesh_of(&mut self, s: &Entry) -> Result<Mesh, KernelError> {
        self.k.tessellate(s.public, 3.0 * std::f64::consts::PI / 180.0)
    }

    fn distances(&mut self, s: &Entry, faces: &[usize], pts: &[V3]) -> Result<Vec<Vec<f64>>, KernelError> {
        self.k.faces_distance(s.h, faces, pts)
    }

    fn all_faces(&mut self, s: &Entry) -> Result<Vec<usize>, KernelError> {
        Ok((0..self.k.face_count(s.h)?).collect())
    }

    /// `nearest(s, pts)`: each point's distance to the solid.
    fn nearest(&mut self, s: &Entry, pts: &[V3]) -> Result<Vec<f64>, KernelError> {
        let f = self.all_faces(s)?;
        Ok(self.distances(s, &f, pts)?.iter().map(|row| min_of(row)).collect())
    }

    /// The mesh's signed volume; refused when the mesh is not closed.
    fn closed(&self, mesh: &Mesh) -> Result<f64, KernelError> {
        let c = mesh_check(&mesh.positions, &mesh.indices);
        if !c.closed {
            return Err(no0("open"));
        }
        Ok(c.volume)
    }

    /// `checkOffset(src, res, d, round)`: the offset by `d` is the level set of the distance to the source on the side of `d`.
    /// Checked: the result's mesh is closed; each of its points is |d| from the source (round) or no nearer than |d| (sharp); each
    /// point |d| along the normal from the source whose distance to the source is |d| lies on the result; the volume moved the
    /// right way.
    pub fn check_offset(&mut self, src: &Entry, res: &Entry, d: f64, round: bool) -> Result<(), KernelError> {
        let a = d.abs();
        let src_mesh = self.mesh_of(src)?;
        let s = samples(&src_mesh, 400.0);
        let rm = self.mesh_of(res)?;
        let r = samples(&rm, 600.0);
        let v = self.closed(&rm)?;
        let slack = js::max(5e-4, size_of(&s.verts) * 2e-6);
        for x in self.nearest(src, &r.verts)? {
            if x < a - slack || (round && x > a + slack) {
                return Err(no("cuts", json!({ "distance": x, "want": a })));
            }
        }
        // the middles of the triangles too: a hole or a chord across missing material shows there and not at any corner
        let sag = (size_of(&s.verts) + a) * 1e-3;
        let mids: Vec<V3> = r.tris.iter().map(|t| t.p).collect();
        for x in self.nearest(src, &mids)? {
            if x < a - sag - slack || (round && x > a + sag + slack) {
                return Err(no("cuts", json!({ "distance": x, "want": a })));
            }
        }
        // and inside the large triangles (a flat face's mesh has none of its own corners there)
        let inner = within(&rm, a / 2.0, 1500.0);
        for x in self.nearest(src, &inner)? {
            if x < a - sag - slack || (round && x > a + sag + slack) {
                return Err(no("cuts", json!({ "distance": x, "want": a })));
            }
        }
        let near = slack + a * 0.01;
        let want: Vec<V3> = s.tris.iter().map(|t| [0, 1, 2].map(|k| t.p[k] + d * t.n[k])).collect();
        let off = self.nearest(src, &want)?;
        let owed: Vec<V3> =
            want.iter().enumerate().filter(|(i, _)| off.get(*i).is_some_and(|o| *o >= a - a * 0.003 - slack)).map(|(_, p)| *p).collect();
        if !owed.is_empty() {
            for x in self.nearest(res, &owed)? {
                if x > near {
                    return Err(no("missing", json!({ "distance": x })));
                }
            }
        }
        let m0 = self.mesh_of(src)?;
        let v0 = self.closed(&m0)?;
        if !(v > 0.0 && (if d > 0.0 { v > v0 } else { v < v0 })) {
            return Err(no0("empty"));
        }
        Ok(())
    }

    /// `checked(t0, make, name, opts, aka, check, extra)`: run `make`; finish and check what it made. A refused or failed result is
    /// dropped.
    #[allow(clippy::too_many_arguments)]
    pub fn checked(
        &mut self,
        t0: f64,
        make: &mut dyn FnMut(&mut Self) -> Result<Handle, KernelError>,
        name: &str,
        opts: &Value,
        aka: &Value,
        check: &mut dyn FnMut(&mut Self, &Entry) -> Result<(), KernelError>,
        extra: &Value,
    ) -> Result<Finished, KernelError> {
        let res = match make(self).and_then(|h| self.k.finish(t0, h, name, opts, extra, aka)) {
            Ok(r) => r,
            Err(e) => {
                if e.cause() == Some("not_solid") {
                    return Err(no0("empty"));
                }
                return Err(e);
            }
        };
        let checked = self.k.entry(res.solid).and_then(|en| check(self, &en));
        if let Err(e) = checked {
            if let Ok(en) = self.k.entry(res.solid) {
                // (gone already is no matter)
                let _ = self.k.drop_entry(&en);
            }
            return Err(e);
        }
        Ok(res)
    }

    /// `byShells(src, d, round, tag)`: a solid with voids offset shell by shell: the outside by `d`, each void's own solid by `-d`,
    /// then the voids cut out again. `None`: the solid has one shell.
    fn by_shells(&mut self, src: &Entry, d: f64, round: bool, tag: &str) -> Result<Option<Handle>, KernelError> {
        let topo = self.k.topo_of(src)?;
        let shells = shells_of(&topo);
        if shells.len() < 2 {
            return Ok(None);
        }
        let boxes: Vec<f64> = shells
            .iter()
            .map(|s| {
                let (mut lo, mut hi): (V3, V3) = ([1e300; 3], [-1e300; 3]);
                for i in s {
                    let p = topo.faces.get(*i).map(|f| f.at).unwrap_or([f64::NAN; 3]);
                    for k in 0..3 {
                        lo[k] = js::min(lo[k], p[k]);
                        hi[k] = js::max(hi[k], p[k]);
                    }
                }
                len(sub(hi, lo))
            })
            .collect();
        let biggest = boxes.iter().copied().fold(f64::NEG_INFINITY, js::max);
        let Some(outer) = boxes.iter().position(|b| *b == biggest) else { return Err(no0("kernel")) };
        let mut made: Vec<Handle> = Vec::new();
        let mut held: Vec<Entry> = Vec::new();
        let r = self.by_shells_inner(src, &topo, &shells, outer, d, round, tag, &mut made, &mut held);
        for h in made {
            let _ = self.k.dispose(h);
        }
        for e in held {
            let _ = self.k.drop_entry(&e);
        }
        r.map(Some)
    }

    #[allow(clippy::too_many_arguments)]
    fn by_shells_inner(
        &mut self,
        src: &Entry,
        topo: &Topo,
        shells: &[Vec<usize>],
        outer: usize,
        d: f64,
        round: bool,
        tag: &str,
        made: &mut Vec<Handle>,
        held: &mut Vec<Entry>,
    ) -> Result<Handle, KernelError> {
        let mut out = self.shell_offset(src, topo, &shells[outer], false, d, round, tag, held)?;
        for (i, sh) in shells.iter().enumerate() {
            if i != outer {
                let void = self.shell_offset(src, topo, sh, true, -d, round, tag, held)?;
                out = self.k.boolean(out, void, 1)?;
                made.push(out);
            }
        }
        if let Some(i) = made.iter().position(|h| *h == out) {
            made.remove(i);
        }
        Ok(out)
    }

    /// `offsetOf(faces, flip, by)`: each shell is a solid of its own and is offset every way a whole solid is (and checked against
    /// that shell).
    #[allow(clippy::too_many_arguments)]
    fn shell_offset(
        &mut self,
        src: &Entry,
        topo: &Topo,
        faces: &[usize],
        flip: bool,
        by: f64,
        round: bool,
        tag: &str,
        held: &mut Vec<Entry>,
    ) -> Result<Handle, KernelError> {
        // the shell copied inside the kernel where it can be (its faces keep their own surfaces); else written out and read back
        let mut h: Option<Handle> = None;
        if self.k.has_shell_body() {
            match self.k.shell_body(src.h, faces) {
                Ok(x) => h = Some(x),
                Err(e) => {
                    if !e.is_retryable() {
                        return Err(e);
                    }
                }
            }
        }
        let solid = match h {
            Some(x) => x,
            None => {
                let t = shell_solid(topo, faces, flip);
                self.k.import_solid(&t)?
            }
        };
        let part = self.k.adopt(solid, &src.name);
        held.push(part.clone());
        let res = self.offset(0.0, &part, by, if round { "round" } else { "sharp" }, tag, &json!({ "measure": false }))?;
        let got = self.k.entry(res.solid)?;
        held.push(got.clone());
        Ok(got.h)
    }

    /// `offset(t0, s, d, corners, tag, opts)`: the whole solid offset by `d`, corners `"round"` (every point within, or at least,
    /// |d|) or `"sharp"` (faces extended).
    pub fn offset(&mut self, t0: f64, s: &Entry, d: f64, corners: &str, tag: &str, opts: &Value) -> Result<Finished, KernelError> {
        if !(is_num(d) && d != 0.0) {
            return Err(KernelError::bad("distance"));
        }
        let round = corners != "sharp";
        #[derive(Clone, Copy, PartialEq)]
        enum Way {
            Kernel,
            Shells,
            Section,
            Planes,
            Filleted,
            Written,
        }
        let mut ways = vec![Way::Kernel, Way::Shells, Way::Section];
        // a convex body with flat faces, sharp or shrunk: what lies behind every one of its planes moved by d
        if (!round || d < 0.0) && self.k.has_planes() {
            ways.push(Way::Planes);
        }
        // grown with round corners: the sharp offset, then every edge it has that the source's grew into rounded by d
        if round && d > 0.0 {
            ways.push(Way::Filleted);
        }
        // a convex body grown: written from its topology, face by face, tube by tube and corner by corner
        if round && d > 0.0 {
            ways.push(Way::Written);
        }
        let extra_of = |way: &str| json!({ "offset": d, "corners": if round { "round" } else { "sharp" }, "way": way });
        let mut first: Option<KernelError> = None;
        for way in ways {
            let name = match way {
                Way::Kernel => "kernel",
                Way::Shells => "shells",
                Way::Section => "section",
                Way::Planes => "planes",
                Way::Filleted => "filleted",
                Way::Written => "written",
            };
            let mut make = |me: &mut Self| -> Result<Handle, KernelError> {
                match way {
                    Way::Kernel => me.k.offset_brep(s.h, d, !round, tag),
                    Way::Shells => me.by_shells(s, d, round, tag)?.ok_or_else(|| no0("kernel")),
                    Way::Section => {
                        let topo = me.topo_lite_of(s)?;
                        ProfileOps::new(&mut *me.k).offset(s.h, &topo, d, !round, tag)?.ok_or_else(|| no0("kernel"))
                    }
                    Way::Planes => me.k.planes(s, d)?.ok_or_else(|| no0("kernel")),
                    Way::Filleted => {
                        let sharp = me.k.offset_brep(s.h, d, true, tag)?;
                        let r = me.edges_convex(sharp).and_then(|edges| me.k.fillet(sharp, &edges, d, 1, tag));
                        me.k.dispose(sharp)?;
                        r
                    }
                    Way::Written => {
                        let topo = me.topo_lite_of(s)?;
                        let t = round_grown(&topo, d).ok_or_else(|| no0("kernel"))?;
                        me.k.import_solid(&t)
                    }
                }
            };
            let r = self.checked(t0, &mut make, &s.name, opts, &s.aka, &mut |me, r| me.check_offset(s, r, d, round), &extra_of(name));
            match r {
                Ok(x) => return Ok(x),
                Err(e) => {
                    if !e.is_retryable() {
                        return Err(e);
                    }
                    if first.is_none() {
                        first = Some(e);
                    }
                }
            }
        }
        // a model far above the sizes the kernel's tolerances are made for (scale.js): the same offset asked of a copy scaled to
        // the working size (a power of two), scaled back, and checked against the source at its own size like any other way
        let scaled_from = opts.get("scaledFrom").and_then(|x| x.as_f64()).is_some_and(|x| x != 0.0 && !x.is_nan());
        if !scaled_from && self.k.has_scaled() {
            let e = self.k.model_extent(s.h)?;
            let k = if e > WORK_OVER { 2f64.powf(js::round(libm::log2(WORK_SIZE / e))) } else { 1.0 };
            if k < 1.0 {
                let extra = json!({ "offset": d, "corners": if round { "round" } else { "sharp" }, "way": "scaled", "scale": k });
                let mut make = |me: &mut Self| -> Result<Handle, KernelError> {
                    let sh = me.k.scaled(s.h, k)?;
                    let small = me.k.adopt(sh, &s.name);
                    let mut got: Option<Entry> = None;
                    let r = (|| -> Result<Handle, KernelError> {
                        let res = me.offset(0.0, &small, d * k, corners, tag, &json!({ "measure": false, "scaledFrom": k }))?;
                        let g = me.k.entry(res.solid)?;
                        let gh = g.h;
                        got = Some(g);
                        me.k.scaled(gh, 1.0 / k)
                    })();
                    for x in [Some(small), got].into_iter().flatten() {
                        let _ = me.k.drop_entry(&x);
                    }
                    r
                };
                match self.checked(t0, &mut make, &s.name, opts, &s.aka, &mut |me, r| me.check_offset(s, r, d, round), &extra) {
                    Ok(x) => return Ok(x),
                    Err(e) => {
                        if !e.is_retryable() {
                            return Err(e);
                        }
                    }
                }
            }
        }
        Err(first.unwrap_or_else(|| no0("kernel")))
    }

    /// The edges of a solid with flat faces only (others: not tried).
    fn edges_convex(&mut self, h: Handle) -> Result<Vec<usize>, KernelError> {
        let t = self.k.topology(h)?;
        if t.faces.iter().any(|f| f.s.kind != SKind::Plane) {
            return Err(no0("kernel"));
        }
        Ok((0..t.edges.len()).collect())
    }

    /// `wall(t0, s, open, t, own, tag, opts)`: a wall as the source less its cavity (inward, `t > 0`), or the grown source less the
    /// source (outward, `t < 0`). Every face keeps a wall of `|t|` (or its own thickness, `own`); the faces in `open` are not
    /// walls. Corners sharp.
    #[allow(clippy::too_many_arguments)]
    pub fn wall(
        &mut self,
        t0: f64,
        s: &Entry,
        open: &[usize],
        t: f64,
        own: &Own,
        tag: &str,
        opts: &Value,
    ) -> Result<Finished, KernelError> {
        let faces = self.all_faces(s)?;
        let inward = t > 0.0;
        let a = t.abs();
        let kept: Vec<usize> = faces.iter().copied().filter(|i| !open.contains(i)).collect();
        let thick = |i: usize| own.iter().find(|(k, _)| *k == i).map(|(_, v)| *v).unwrap_or(a);
        if kept.is_empty() {
            return Err(KernelError::bad("open"));
        }
        #[derive(Clone, Copy)]
        enum Attempt {
            Sharp,
            Round,
            Wall(f64),
        }
        let mut attempts: Vec<Attempt> = Vec::new();
        if open.is_empty() && own.is_empty() {
            attempts.push(Attempt::Sharp);
            // where the kernel rounds nothing, its round offset is the sharp one (and it can do apexes the extended one cannot)
            attempts.push(Attempt::Round);
        }
        let deep = own.iter().map(|(_, v)| *v).fold(a, js::max);
        if !open.is_empty() || !own.is_empty() {
            let dists: Vec<f64> = if !open.is_empty() { vec![-deep, -deep * 1.5, -deep * 3.0] } else { vec![0.0] };
            for dist in dists {
                attempts.push(Attempt::Wall(if inward { dist } else { -dist }));
            }
        }
        let mut first: Option<KernelError> = None;
        let wall_extra = json!({ "wall": t, "way": "cut" });
        for att in attempts {
            let mut c: Option<Handle> = None;
            let r = (|| -> Result<Finished, KernelError> {
                let ch = match att {
                    Attempt::Sharp => self.k.offset_brep(s.h, -t, true, tag)?,
                    Attempt::Round => {
                        let r = self.k.offset_brep(s.h, -t, false, tag)?;
                        if self.k.topology(r)?.faces.iter().any(|f| f.name.starts_with(&format!("{tag}.blend"))) {
                            self.k.dispose(r)?;
                            return Err(no0("round"));
                        }
                        r
                    }
                    Attempt::Wall(dist) => {
                        let idx: Vec<usize> = own.iter().map(|(k, _)| *k).chain(open.iter().copied()).collect();
                        let by: Vec<f64> = own.iter().map(|(_, v)| *v).chain(open.iter().map(|_| dist)).collect();
                        self.k.offset_wall(s.h, -t, &idx, &by, tag)?
                    }
                };
                c = Some(ch);
                let names: Vec<String> = self.k.topology(ch)?.faces.iter().map(|f| f.name.clone()).collect();
                for (i, n) in names.iter().enumerate() {
                    self.k.set_face_name(ch, i, &format!("{tag}.{}:{n}", if inward { "inner" } else { "outer" }))?;
                }
                let mut make = |me: &mut Self| -> Result<Handle, KernelError> {
                    if inward { me.k.boolean(s.h, ch, 1) } else { me.k.boolean(ch, s.h, 1) }
                };
                self.checked(t0, &mut make, &s.name, opts, &s.aka, &mut |me, r| me.check_wall(s, r, &kept, &thick, inward, 0), &wall_extra)
            })();
            if let Some(ch) = c {
                // (gone already is no matter)
                let _ = self.k.dispose(ch);
            }
            match r {
                Ok(x) => return Ok(x),
                Err(e) => {
                    if !e.is_retryable() {
                        return Err(e);
                    }
                    if first.is_none() {
                        first = Some(e);
                    }
                }
            }
        }
        // a turned or extruded body: the wall worked in its section (the faces that cross or close up trimmed exactly)
        let mut make = |me: &mut Self| -> Result<Handle, KernelError> {
            let topo = me.topo_lite_of(s)?;
            ProfileOps::new(&mut *me.k).wall(s.h, &topo, open, &thick, inward, tag)?.ok_or_else(|| no0("kernel"))
        };
        match self.checked(
            t0,
            &mut make,
            &s.name,
            opts,
            &s.aka,
            &mut |me, r| me.check_wall(s, r, &kept, &thick, inward, 0),
            &json!({ "wall": t, "way": "section" }),
        ) {
            Ok(x) => return Ok(x),
            Err(e) => {
                if !e.is_retryable() {
                    return Err(e);
                }
                if first.is_none() {
                    first = Some(e);
                }
            }
        }
        Err(first.unwrap_or_else(|| no0("kernel")))
    }

    /// `checkWall(src, res, kept, thick, inward, seam)`: closed; every point of the result is on the source or keeps its distance
    /// from every kept face (the wall is nowhere thinner than asked); every point a face's thickness along its normal, keeping that
    /// distance from all kept faces and clear of the source's boundary, is on the result (the wall is nowhere thicker). `seam`:
    /// open edges the mesh may keep.
    #[allow(clippy::too_many_arguments)]
    pub fn check_wall(
        &mut self,
        src: &Entry,
        res: &Entry,
        kept: &[usize],
        thick: &dyn Fn(usize) -> f64,
        inward: bool,
        seam: usize,
    ) -> Result<(), KernelError> {
        let open: Vec<usize> = self.all_faces(src)?.into_iter().filter(|i| !kept.contains(i)).collect();
        let src_mesh = self.mesh_of(src)?;
        let s = samples(&src_mesh, 400.0);
        let rm = self.mesh_of(res)?;
        let r = samples(&rm, 600.0);
        let c = mesh_check(&rm.positions, &rm.indices);
        if !c.closed && !(c.open_edges <= seam && c.flipped_edges == 0) {
            return Err(no0("open"));
        }
        let v = c.volume;
        let size = size_of(&s.verts);
        let slack = js::max(1e-4, size * 2e-6);
        // an offset face of a plane, sphere or cylinder lies on that surface moved by the face's thickness, not merely near it
        {
            let names: Vec<String> = self.k.topology(res.h)?.faces.iter().map(|f| f.name.clone()).collect();
            let source = self.k.topo_of(src)?.faces;
            let twin: Vec<Option<usize>> = names
                .iter()
                .map(|name| {
                    let k = twin_name(name).and_then(|m| source.iter().position(|f| f.name == m))?;
                    if kept.contains(&k) && beside(&source[k].s, [0.0; 3]) != f64::INFINITY { Some(k) } else { None }
                })
                .collect();
            for t in 0..rm.tri_face.len() {
                let Some(k) = twin.get(rm.tri_face[t]).copied().flatten() else { continue };
                for j in 0..3 {
                    let i = rm.indices.get(3 * t + j).copied().unwrap_or(0);
                    let off = (beside(&source[k].s, pt(&rm.positions, i)) - thick(k)).abs();
                    if off > slack {
                        return Err(no("not_offset", json!({ "distance": off })));
                    }
                }
            }
        }
        // an outward wall's rim lies in the opening's surface beyond the source, nearer the walls than the thickness
        let mut rim: HashSet<(u64, u64, u64)> = HashSet::new();
        if !inward {
            let names: Vec<String> = self.k.topology(res.h)?.faces.iter().map(|f| f.name.clone()).collect();
            for k in 0..rm.tri_face.len() {
                if rim_name(names.get(rm.tri_face[k])) {
                    for j in 0..3 {
                        let vi = rm.indices.get(3 * k + j).copied().unwrap_or(0);
                        rim.insert(key(pt(&rm.positions, vi)));
                    }
                }
            }
        }
        let on_source = self.nearest(src, &r.verts)?;
        let to_kept = self.distances(src, kept, &r.verts)?;
        for (i, p) in r.verts.iter().enumerate() {
            if on_source.get(i).is_some_and(|x| *x <= slack) || rim.contains(&key(*p)) {
                continue;
            }
            let row = to_kept.get(i).map(|x| x.as_slice()).unwrap_or(&[]);
            let short =
                row.iter().enumerate().map(|(k, x)| thick(kept.get(k).copied().unwrap_or(usize::MAX)) - x).fold(f64::NEG_INFINITY, js::max);
            if short > slack {
                return Err(no("thin", json!({ "short": short })));
            }
        }
        // no more of it either: a point off the source lies within a kept face's thickness of that face's whole surface (a sharp
        // corner is at that distance of each surface it joins). Asked only where every kept surface is one that can be measured.
        let src_topo = self.k.topo_of(src)?;
        let whole: Vec<&Surf> = kept.iter().filter_map(|i| src_topo.faces.get(*i)).map(|f| &f.s).collect();
        let first_thick = kept.first().map(|k| thick(*k)).unwrap_or(f64::NAN);
        if whole.iter().all(|f| matches!(f.kind, SKind::Plane | SKind::Sphere | SKind::Cylinder)) {
            for (i, p) in r.verts.iter().enumerate() {
                if on_source.get(i).is_some_and(|x| *x <= slack) || rim.contains(&key(*p)) {
                    continue;
                }
                let over = whole.iter().enumerate().map(|(k, f)| beside(f, *p) - thick(kept[k])).fold(f64::INFINITY, js::min);
                if over > slack + first_thick * 0.01 {
                    return Err(no("thick", json!({ "over": over })));
                }
            }
        }
        // an inward wall's rim is what is left of the opened faces: a rim that lies anywhere else closes the wall short of them
        // (flat openings are left as the kernel closes them: there the opened face itself bounds the cavity)
        if inward && open.iter().any(|i| src_topo.faces.get(*i).is_some_and(|f| f.s.kind != SKind::Plane)) {
            let names: Vec<String> = self.k.topology(res.h)?.faces.iter().map(|f| f.name.clone()).collect();
            let mut mids: Vec<V3> = Vec::new();
            for k in 0..rm.tri_face.len() {
                if rim_name(names.get(rm.tri_face[k])) {
                    let g = |j: usize| pt(&rm.positions, rm.indices.get(3 * k + j).copied().unwrap_or(0));
                    mids.push([0, 1, 2].map(|c| (g(0)[c] + g(1)[c] + g(2)[c]) / 3.0));
                }
            }
            // (the opening's whole surface, past the face's own bounds: a rim may run on where a rounded edge was)
            let some = thin(mids, 300.0);
            let d = if some.is_empty() { Vec::new() } else { self.distances(src, &open, &some)? };
            for (i, p) in some.iter().enumerate() {
                let off =
                    open.iter().enumerate().map(|(k, f)| js::min(d[i][k], beside(&src_topo.faces[*f].s, *p))).fold(f64::INFINITY, js::min);
                if off > slack + size * 2e-3 {
                    return Err(no("rim", json!({ "distance": off })));
                }
            }
        }
        // the kept faces themselves still bound the result: a wall is the source with material taken from behind them (or added
        // before them), so a result without one of them is not that wall
        {
            let on = thin(s.tris.iter().filter(|t| kept.contains(&t.face)).map(|t| t.p).collect::<Vec<_>>(), 300.0);
            if !on.is_empty() {
                for x in self.nearest(res, &on)? {
                    if x > slack + size * 1e-3 {
                        return Err(no("face_lost", json!({ "distance": x })));
                    }
                }
            }
        }
        let mut want: Vec<V3> = Vec::new();
        let mut of: Vec<usize> = Vec::new();
        for t in &s.tris {
            if !kept.contains(&t.face) {
                continue;
            }
            let by = (if inward { -1.0 } else { 1.0 }) * thick(t.face);
            want.push([0, 1, 2].map(|k| t.p[k] + by * t.n[k]));
            of.push(t.face);
        }
        if !want.is_empty() {
            // a triangle's middle lies off a curved face by the mesh's sag, which on a large face with a thin wall is more than the
            // band below allows: each point is set at the thickness from its own face, along the same normal
            {
                let first = self.distances(src, kept, &want)?;
                let n: Vec<&Tri> = s.tris.iter().filter(|t| kept.contains(&t.face)).collect();
                for (i, p) in want.iter_mut().enumerate() {
                    let at = kept.iter().position(|k| *k == of[i]);
                    let got = at.and_then(|a| first.get(i).and_then(|row| row.get(a))).copied().unwrap_or(f64::NAN);
                    let off = thick(of[i]) - got;
                    let dir = if inward { -1.0 } else { 1.0 };
                    if off.abs() < 0.25 * thick(of[i]) {
                        for k in 0..3 {
                            p[k] += dir * off * n[i].n[k];
                        }
                    }
                }
            }
            let dk = self.distances(src, kept, &want)?;
            let da = self.nearest(src, &want)?;
            // an outward wall ends where it meets the openings' surfaces, which run on past their faces: near an opening nothing
            // is owed
            let near: Vec<bool> = if !inward && !open.is_empty() {
                self.distances(src, &open, &want)?.iter().enumerate().map(|(i, row)| min_of(row) <= thick(of[i]) * 1.01).collect()
            } else {
                Vec::new()
            };
            // (inward) a point beyond an opening is no part of the solid: nothing is owed there
            let within_src: Option<Vec<bool>> = if inward && !open.is_empty() { Some(inside_mesh(&src_mesh, &want)) } else { None };
            let mut owed: Vec<V3> = Vec::new();
            for (i, p) in want.iter().enumerate() {
                let at = kept.iter().position(|k| *k == of[i]);
                let row = &dk[i];
                let ok = !near.get(i).copied().unwrap_or(false)
                    && within_src.as_ref().is_none_or(|w| w[i])
                    && da[i] > slack + thick(of[i]) * 0.02
                    && row.iter().enumerate().all(|(k, x)| *x >= thick(kept[k]) * 0.997 - slack)
                    && (at.and_then(|a| row.get(a)).copied().unwrap_or(f64::NAN) - thick(of[i])).abs() < thick(of[i]) * 0.003 + slack;
                if ok {
                    owed.push(*p);
                }
            }
            if !owed.is_empty() {
                let most = kept.iter().map(|k| thick(*k)).fold(f64::NEG_INFINITY, js::max);
                for x in self.nearest(res, &owed)? {
                    if x > slack + most * 0.01 {
                        return Err(no("missing", json!({ "distance": x })));
                    }
                }
            }
        }
        if !(v > 0.0) {
            return Err(no0("empty"));
        }
        if inward {
            let m0 = self.mesh_of(src)?;
            if !(v < self.closed(&m0)? * (1.0 + 1e-6)) {
                return Err(no0("empty"));
            }
        }
        Ok(())
    }

    /// `thicken(t0, s, thickness, both, corners, tag, opts)`: a sheet (open body) made into a solid `thickness` thick: > 0 along
    /// its faces' normals, < 0 against them; `both`: half each way. `corners`: `"round"` or `"sharp"` at the creases of a sheet of
    /// several faces.
    #[allow(clippy::too_many_arguments)]
    pub fn thicken(
        &mut self,
        t0: f64,
        s: &Entry,
        thickness: f64,
        both: bool,
        corners: &str,
        tag: &str,
        opts: &Value,
    ) -> Result<Finished, KernelError> {
        if !(is_num(thickness) && thickness != 0.0) {
            return Err(KernelError::bad("thickness"));
        }
        let round = corners == "round";
        let a = thickness.abs();
        let side = if thickness > 0.0 { 1.0 } else { -1.0 };
        // a sphere offset inward to its centre or past it is nothing the kernel's offset can carry (it stops the module): there
        // only the section is asked
        let degenerate = if thickness < 0.0 {
            let topo = self.k.topo_of(s)?;
            topo.faces.iter().any(|f| f.s.kind == SKind::Sphere && f.s.r <= a * (if both { 0.5 } else { 1.0 }) * (1.0 + 1e-9))
        } else {
            false
        };
        let mut made: Option<Handle> = None;
        let r = self.thicken_inner(t0, s, thickness, both, round, tag, opts, a, side, degenerate, &mut made);
        if let Some(h) = made {
            let _ = self.k.dispose(h);
        }
        r
    }

    #[allow(clippy::too_many_arguments)]
    fn thicken_inner(
        &mut self,
        t0: f64,
        s: &Entry,
        thickness: f64,
        both: bool,
        round: bool,
        tag: &str,
        opts: &Value,
        a: f64,
        side: f64,
        degenerate: bool,
        made: &mut Option<Handle>,
    ) -> Result<Finished, KernelError> {
        let mut base = s.h;
        if both && !degenerate {
            let m = self.k.offset_sheet(s.h, -thickness / 2.0, true, tag)?;
            *made = Some(m);
            base = m;
        }
        #[derive(Clone, Copy)]
        enum Way {
            Kernel(f64),
            Filleted(f64),
            Section,
        }
        let mut ways: Vec<Way> = Vec::new();
        // (both ways) the middle step may hand back its sheet turned over: the second sign is tried and the check decides
        let signs: Vec<f64> = if degenerate {
            Vec::new()
        } else if both {
            vec![thickness, -thickness]
        } else {
            vec![thickness]
        };
        for d in signs {
            ways.push(Way::Kernel(d));
            if round {
                ways.push(Way::Filleted(d));
            }
        }
        ways.push(Way::Section);
        let mut first: Option<KernelError> = if degenerate { Some(no0("degenerate")) } else { None };
        for way in ways {
            let r = match way {
                Way::Kernel(d) => {
                    let mut make = |me: &mut Self| me.k.thicken_sheet(base, d, !round, tag);
                    self.checked(
                        t0,
                        &mut make,
                        &s.name,
                        opts,
                        &s.aka,
                        &mut |me, r| me.check_thick(s, r, a, both, side, round),
                        &json!({ "thickness": thickness, "way": "kernel" }),
                    )
                }
                Way::Filleted(d) => self.rounded(t0, s, base, d, a, tag, opts, both, side, round),
                Way::Section => {
                    let mut make = |me: &mut Self| -> Result<Handle, KernelError> {
                        let topo = me.topo_lite_of(s)?;
                        let mut normal_of = |k: &mut K, face: usize| -> Result<Option<(V3, V3)>, KernelError> {
                            let mesh = k.tessellate(s.public, 3.0 * std::f64::consts::PI / 180.0)?;
                            let hit: Vec<Tri> = samples(&mesh, 1e9).tris.into_iter().filter(|x| x.face == face).collect();
                            Ok(hit.get(hit.len() >> 1).map(|t| (t.p, t.n)))
                        };
                        ProfileOps::new(&mut *me.k)
                            .thicken(s.h, &topo, thickness, both, round, tag, &mut normal_of)?
                            .ok_or_else(|| no0("kernel"))
                    };
                    self.checked(
                        t0,
                        &mut make,
                        &s.name,
                        opts,
                        &s.aka,
                        &mut |me, r| me.check_thick(s, r, a, both, side, round),
                        &json!({ "thickness": thickness, "way": "section" }),
                    )
                }
            };
            match r {
                Ok(x) => return Ok(x),
                Err(e) => {
                    if !e.is_retryable() {
                        return Err(e);
                    }
                    if first.is_none() {
                        first = Some(e);
                    }
                }
            }
        }
        Err(first.unwrap_or_else(|| no0("kernel")))
    }

    /// `rounded(...)`: round creases made as a user makes them: the sharp wall, then the kernel's fillet of radius `t` on every
    /// edge that lies farther from the sheet than `t` (the corners where extended faces met).
    #[allow(clippy::too_many_arguments)]
    fn rounded(
        &mut self,
        t0: f64,
        sheet: &Entry,
        base: Handle,
        d: f64,
        t: f64,
        tag: &str,
        opts: &Value,
        both: bool,
        side: f64,
        round: bool,
    ) -> Result<Finished, KernelError> {
        let h = self.k.thicken_sheet(base, d, true, tag)?;
        let sharp = self.k.finish(t0, h, &sheet.name, &json!({ "measure": false }), &json!({}), &sheet.aka)?;
        let r = (|| -> Result<Finished, KernelError> {
            let rows = self.k.edge_rows(sharp.solid)?;
            let mid: Vec<V3> = rows.iter().map(|e| e.at).collect();
            let far = if mid.is_empty() { Vec::new() } else { self.nearest(sheet, &mid)? };
            let pick: Vec<usize> =
                rows.iter().enumerate().filter(|(i, _)| far.get(*i).is_some_and(|f| *f > t * (1.0 + 1e-3))).map(|(_, e)| e.index).collect();
            if pick.is_empty() {
                return Err(no0("round"));
            }
            let mut make = |me: &mut Self| -> Result<Handle, KernelError> {
                let en = me.k.entry(sharp.solid)?;
                me.k.fillet(en.h, &pick, t, 1, tag)
            };
            self.checked(
                t0,
                &mut make,
                &sheet.name,
                opts,
                &sheet.aka,
                &mut |me, r| me.check_thick(sheet, r, t, both, side, round),
                &json!({ "thickness": d, "way": "filleted" }),
            )
        })();
        if let Ok(en) = self.k.entry(sharp.solid) {
            let _ = self.k.drop_entry(&en);
        }
        r
    }

    /// `checkThick(sheet, res, t, both, side, round)`: checks of a thickened sheet: closed; no point farther from the sheet than a
    /// sharp corner can put it; every point the thickness along the sheet's normals that keeps that distance from the sheet is on
    /// the result, and so is the sheet's side.
    pub fn check_thick(&mut self, sheet: &Entry, res: &Entry, t: f64, both: bool, side: f64, round: bool) -> Result<(), KernelError> {
        let sm = self.mesh_of(sheet)?;
        let s = samples(&sm, 400.0);
        let rm = self.mesh_of(res)?;
        let r = samples(&rm, 600.0);
        let v = self.closed(&rm)?;
        let size = size_of(&s.verts);
        let slack = js::max(1e-4, size * 2e-6);
        let reach = if both { t / 2.0 } else { t };
        let most = if round { reach * (1.0 + 1e-3) } else { reach * std::f64::consts::SQRT_2 * 1.5 };
        for x in self.nearest(sheet, &r.verts)? {
            if x > most + slack {
                return Err(no("far", json!({ "distance": x })));
            }
        }
        let mut want: Vec<V3> = Vec::new();
        for tri in &s.tris {
            let bys: Vec<f64> = if both { vec![t / 2.0, -t / 2.0] } else { vec![side * t] };
            for by in bys {
                want.push([0, 1, 2].map(|k| tri.p[k] + by * tri.n[k]));
            }
        }
        let d = self.nearest(sheet, &want)?;
        let owed: Vec<V3> =
            want.iter().enumerate().filter(|(i, _)| d.get(*i).is_some_and(|x| *x >= reach * 0.98 - slack)).map(|(_, p)| *p).collect();
        if owed.is_empty() {
            return Err(no0("missing"));
        }
        for x in self.nearest(res, &owed)? {
            if x > slack + reach * 0.02 {
                return Err(no("missing", json!({ "distance": x })));
            }
        }
        if !both {
            let pts: Vec<V3> = s.tris.iter().map(|x| x.p).collect();
            let base = self.nearest(res, &pts)?;
            if base.iter().any(|x| *x > slack + t * 0.02) {
                return Err(no0("missing"));
            }
        }
        if !(v > 0.0) {
            return Err(no0("empty"));
        }
        Ok(())
    }

    fn done(&mut self, h: Handle, name: &str) -> SheetDone {
        let e = self.k.adopt(h, name);
        self.k.mark_sheet(&e);
        SheetDone { engine: self.k.engine_id(), solid: e.public }
    }

    /// `sheet(kind, a, curves, tag)`: an open body to thicken: `Extrude`, `Revolve`, `Planar` (closed loops in one plane; inner
    /// ones are holes) or `Sew` (handles of this engine's sheets). The profile goes through the engine's `curveList`.
    pub fn sheet(&mut self, spec: SheetSpec, tag: &str) -> Result<SheetDone, KernelError> {
        match spec {
            SheetSpec::Extrude { profile, direction, distance } => {
                let c = self.k.curve_list(profile, "profile")?;
                let h = self.k.sheet_extrude(c, direction, distance, tag)?;
                Ok(self.done(h, tag))
            }
            SheetSpec::Revolve { profile, base, axis, angle } => {
                let c = self.k.curve_list(profile, "profile")?;
                let h = self.k.sheet_revolve(c, base, axis, angle.unwrap_or(2.0 * std::f64::consts::PI), tag)?;
                Ok(self.done(h, tag))
            }
            SheetSpec::Planar { profile } => {
                let c = self.k.curve_list(profile, "profile")?;
                let h = self.k.sheet_planar(c, tag)?;
                Ok(self.done(h, tag))
            }
            SheetSpec::Sew { sheets } => {
                let mut hs = Vec::new();
                for x in sheets {
                    hs.push(self.k.entry(x)?.h);
                }
                let h = self.k.sheet_sew(&hs, tag)?;
                Ok(self.done(h, tag))
            }
        }
    }

    /// `exactWall(t0, s, open, t, tag, opts)`: the wall worked in its section, for a kernel shell that came out with fitted
    /// (spline) faces on a turned or extruded body: the section's faces are the true surfaces. Checked as any wall; `None` when
    /// the body is not one of the two shapes or it fails.
    pub fn exact_wall(
        &mut self,
        t0: f64,
        s: &Entry,
        open: &[usize],
        t: f64,
        tag: &str,
        opts: &Value,
    ) -> Result<Option<Finished>, KernelError> {
        let inward = t > 0.0;
        let a = t.abs();
        let kept: Vec<usize> = self.all_faces(s)?.into_iter().filter(|i| !open.contains(i)).collect();
        let thick = move |_: usize| a;
        let mut make = |me: &mut Self| -> Result<Handle, KernelError> {
            let topo = me.topo_lite_of(s)?;
            ProfileOps::new(&mut *me.k).wall(s.h, &topo, open, &thick, inward, tag)?.ok_or_else(|| no0("kernel"))
        };
        let res = match self.checked(
            t0,
            &mut make,
            &s.name,
            opts,
            &s.aka,
            &mut |me, r| me.check_wall(s, r, &kept, &thick, inward, 0),
            &json!({ "wall": t, "way": "section" }),
        ) {
            Ok(r) => r,
            Err(e) => {
                if !e.is_retryable() {
                    return Err(e);
                }
                return Ok(None);
            }
        };
        if res.method == "exact" {
            return Ok(Some(res));
        }
        let en = self.k.entry(res.solid)?;
        self.k.drop_entry(&en)?;
        Ok(None)
    }
}
