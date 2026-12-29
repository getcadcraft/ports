//! nurbs/solid.js, the mesh-Boolean half — cc-nurbs (0.9 SU.747c, 0.12 KRN.1). Ported from
//! `modelcraft-v0.17.0/app/nurbs/solid.js`: `boolean(M, doc, a, b, op, opts)` (the exact path, then the surface path, then the
//! mesh path through the host's engine), `engineMesh`, `inPoly`/`simplify`/`shoelace` (the loop helpers of the mesh path) and
//! `volumeInBounds` (already in `nurbs_solid`).
//!
//! The JS is handed the mesh-Boolean engine `M` (manifold-3d) by the host and never imports it. Here the host hands in a
//! [`MeshEngine`]: `cc-m3d` is layer 1 and may not depend on `cc-manifold` (layer 1), so the engine itself is implemented
//! where both are visible (`cc-io-m3d`, `ManifoldEngine`). The trait carries exactly what the JS does with `M`: build both
//! input meshes (refused as `nurbs.err.bool_input` when the engine does not take them), take the Boolean, say whether it is empty,
//! and hand back its mesh.
//!
//! Surface identity: the JS keeps "this face's surface" by object identity (`FALL[f].surface === tg.s`); here a surface is the
//! same surface when it is equal by value.

use std::collections::{HashMap, HashSet};

use crate::js;
use crate::nurbs_doc::{Doc, Geom, Item as DocItem, SolidRec};
use crate::nurbs_solid as so;
use crate::nurbs_solid::{BoolOpts, ExactBool, ExactBoolReport, SewFace, SewOpts, SurfaceBool, SurfaceBoolReport, TopologyReport};
use crate::nurbs_surface::{self as s, Surface};
use crate::nurbs_trim::{self as t, Fail, FailVar};

type P3 = [f64; 3];

/// What the engine is handed: a mesh with `num_prop` 5 (x, y, z, u, v), the merge lists and one face id per triangle.
#[derive(Clone, Debug, Default)]
pub struct EngineMesh {
    pub num_prop: u32,
    pub vert_properties: Vec<f32>,
    pub tri_verts: Vec<u32>,
    pub merge_from: Vec<u32>,
    pub merge_to: Vec<u32>,
    pub face_id: Vec<u32>,
}

/// The engine's answer: its result mesh (`getMesh()`), or why there is none.
#[derive(Clone, Debug)]
pub enum EngineOut {
    /// The first input was refused (the constructor threw, or its status was not `NoError`).
    BadA,
    /// The second input was refused.
    BadB,
    /// The result is empty.
    Empty,
    Mesh(EngineResult),
}

/// A result mesh (`out.numProp`, `vertProperties`, `triVerts`, `faceID`, `mergeFromVert`, `mergeToVert`).
#[derive(Clone, Debug, Default)]
pub struct EngineResult {
    pub num_prop: u32,
    pub vert_properties: Vec<f32>,
    pub tri_verts: Vec<u32>,
    pub face_id: Vec<u32>,
    pub merge_from: Vec<u32>,
    pub merge_to: Vec<u32>,
}

/// The host's mesh-Boolean engine (`M.Manifold` / `M.Mesh` of the JS).
pub trait MeshEngine {
    /// `op` is `union`, `subtract` or `intersect`: `a op b`.
    fn boolean(&self, a: &EngineMesh, b: &EngineMesh, op: &str) -> EngineOut;
}

/// A line along which a fillet face is tangent to another face (`tangent` of `boolean()`): the fillet face's surface, the face it
/// runs into, and the end (`u` or `v` direction, domain start `0` or end `1`) where they meet.
#[derive(Clone, Debug)]
pub struct Tangent {
    pub s: Surface,
    pub with: Surface,
    pub dir: char,
    pub end: u8,
}

/// The options of `boolean()` (defaults as the JS).
#[derive(Clone, Debug)]
pub struct BooleanOpts {
    pub tol: f64,
    pub keep: bool,
    pub name: String,
    pub tangent: Vec<Tangent>,
    pub method: Option<String>,
    pub verify: bool,
    pub topology: bool,
    pub edge_tol: Option<f64>,
}
impl Default for BooleanOpts {
    fn default() -> Self {
        BooleanOpts {
            tol: so::TOL,
            keep: false,
            name: String::new(),
            tangent: Vec::new(),
            method: None,
            verify: true,
            topology: true,
            edge_tol: None,
        }
    }
}

/// The report of the mesh path.
#[derive(Clone, Debug)]
pub struct MeshBoolReport {
    pub op: String,
    pub tol: f64,
    pub deviation: f64,
    pub residual: f64,
    pub meeting: usize,
    pub faces: usize,
    pub triangles: usize,
    pub volume: f64,
    pub area: Option<f64>,
    pub slivers: usize,
    pub tangent_fixed: usize,
    pub closed_again: bool,
    pub open_again: Option<usize>,
    pub volume_again: Option<f64>,
    pub size: f64,
    pub why: String,
    pub surface_why: Option<String>,
    pub topology: Option<TopologyReport>,
}

/// The report of whichever path made the result.
#[derive(Clone, Debug)]
pub enum BoolReport {
    Exact(Box<ExactBoolReport>),
    Surface(Box<SurfaceBoolReport>),
    Mesh(Box<MeshBoolReport>),
}
impl BoolReport {
    /// `report.volume`.
    pub fn volume(&self) -> f64 {
        match self {
            BoolReport::Exact(r) => r.volume,
            BoolReport::Surface(r) => r.volume,
            BoolReport::Mesh(r) => r.volume,
        }
    }
    /// `report.method`.
    pub fn method(&self) -> &'static str {
        match self {
            BoolReport::Exact(_) => "exact",
            BoolReport::Surface(_) => "surface",
            BoolReport::Mesh(_) => "mesh",
        }
    }
}

/// What `boolean()` returns: the new document, the result solid's id and the report.
#[derive(Clone, Debug)]
pub struct BoolRes {
    pub doc: Doc,
    pub id: String,
    pub report: BoolReport,
}

fn vtext(x: &str) -> FailVar {
    FailVar::Text(x.to_string())
}
fn nm_of(name: &str, id: &str) -> String {
    if name.is_empty() { id.to_string() } else { name.to_string() }
}

/// A map that iterates in insertion order (a JS `Map`).
struct OrdMap<K: std::hash::Hash + Eq + Clone, V> {
    idx: HashMap<K, usize>,
    items: Vec<(K, V)>,
}
impl<K: std::hash::Hash + Eq + Clone, V> OrdMap<K, V> {
    fn new() -> Self {
        OrdMap { idx: HashMap::new(), items: Vec::new() }
    }
    fn get(&self, k: &K) -> Option<&V> {
        self.idx.get(k).and_then(|i| self.items.get(*i)).map(|e| &e.1)
    }
    fn get_mut(&mut self, k: &K) -> Option<&mut V> {
        match self.idx.get(k).copied() {
            Some(i) => self.items.get_mut(i).map(|e| &mut e.1),
            None => None,
        }
    }
    fn set(&mut self, k: K, v: V) {
        match self.idx.get(&k).copied() {
            Some(i) => {
                if let Some(e) = self.items.get_mut(i) {
                    e.1 = v;
                }
            }
            None => {
                self.idx.insert(k.clone(), self.items.len());
                self.items.push((k, v));
            }
        }
    }
    fn keys(&self) -> Vec<K> {
        self.items.iter().map(|e| e.0.clone()).collect()
    }
}

fn bbox_of(p: &[f64]) -> (P3, P3, f64) {
    let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for ch in p.as_chunks::<3>().0.iter() {
        for k in 0..3 {
            lo[k] = js::min(lo[k], ch[k]);
            hi[k] = js::max(hi[k], ch[k]);
        }
    }
    (lo, hi, js::max(1e-9, js::hypot3(hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2])))
}

fn dist3(a: P3, b: P3) -> f64 {
    crate::nurbs_vec::dist(&a, &b)
}

/// A sewn solid as the engine's mesh (`engineMesh`): `numProp` 5 (x, y, z near the common middle, u, v); one property vertex per
/// position, face and (u, v); the merge lists say which property vertices are one point; `faceID` = the face's number across both
/// inputs.
pub fn engine_mesh(sw: &so::Sew, face_base: u32, mid: P3) -> EngineMesh {
    let mut key_of: HashMap<(u32, u32, u64, u64), u32> = HashMap::new();
    let mut props: Vec<f32> = Vec::new();
    let mut first: HashMap<u32, u32> = HashMap::new();
    let (mut m_from, mut m_to) = (Vec::new(), Vec::new());
    let mut tv = vec![0u32; sw.tris.len()];
    let mut fid = vec![0u32; sw.triangles];
    for tt in 0..sw.triangles {
        let f = sw.tri_face.get(tt).copied().unwrap_or(0);
        if let Some(x) = fid.get_mut(tt) {
            *x = face_base + f;
        }
        for j in 0..3 {
            let v = sw.tris.get(tt * 3 + j).copied().unwrap_or(0);
            let u = sw.corner_uv.get(tt * 6 + j * 2).copied().unwrap_or(0.0);
            let w = sw.corner_uv.get(tt * 6 + j * 2 + 1).copied().unwrap_or(0.0);
            let nz = |x: f64| if x == 0.0 { 0u64 } else { x.to_bits() };
            let k = (v, f, nz(u), nz(w));
            let pv = match key_of.get(&k) {
                Some(p) => *p,
                None => {
                    let pv = (props.len() / 5) as u32;
                    key_of.insert(k, pv);
                    let vi = v as usize;
                    for c in 0..3 {
                        props.push((sw.positions.get(vi * 3 + c).copied().unwrap_or(0.0) - mid[c]) as f32);
                    }
                    props.push(u as f32);
                    props.push(w as f32);
                    match first.get(&v) {
                        None => {
                            first.insert(v, pv);
                        }
                        Some(f0) => {
                            m_from.push(pv);
                            m_to.push(*f0);
                        }
                    }
                    pv
                }
            };
            if let Some(x) = tv.get_mut(tt * 3 + j) {
                *x = pv;
            }
        }
    }
    EngineMesh { num_prop: 5, vert_properties: props, tri_verts: tv, merge_from: m_from, merge_to: m_to, face_id: fid }
}

/// `inPoly(L, x, y)`: even-odd point in polygon.
fn in_poly(l: &[[f64; 2]], x: f64, y: f64) -> bool {
    t::in_poly(l, x, y)
}

fn shoelace(l: &[[f64; 2]]) -> f64 {
    t::shoelace(l)
}

/// `simplify(s, L, tol)`: fewer loop points: points closer than a quarter of the tolerance are one; straight runs merged; then, while
/// too many, the points whose removal moves the loop least go first.
fn simplify(sf: &Surface, l: Vec<[f64; 2]>, tol: f64) -> Result<Vec<[f64; 2]>, Fail> {
    let near = |p: [f64; 2], q: [f64; 2]| dist3(s::point(sf, p[0], p[1]), s::point(sf, q[0], q[1])) <= tol / 4.0;
    let mut l = l;
    {
        let mut out: Vec<[f64; 2]> = Vec::new();
        for p in &l {
            if out.is_empty() || !near(*p, out[out.len() - 1]) {
                out.push(*p);
            }
        }
        while out.len() > 3 && near(out[0], out[out.len() - 1]) {
            out.pop();
        }
        if out.len() >= 3 {
            l = out;
        }
    }
    let n = l.len();
    let mut r: Vec<[f64; 2]> = l
        .iter()
        .enumerate()
        .filter(|(i, p)| {
            let a = l[(i + n - 1) % n];
            let b = l[(i + 1) % n];
            let cr = (p[0] - a[0]) * (b[1] - a[1]) - (p[1] - a[1]) * (b[0] - a[0]);
            cr.abs() > 1e-14
        })
        .map(|(_, p)| *p)
        .collect();
    if r.len() < 3 {
        r = l.clone();
    }
    let mut guard = 0;
    while r.len() > t::MAX_LOOP_POINTS && guard < 64 {
        guard += 1;
        let m = r.len();
        let keep: Vec<[f64; 2]> = r
            .iter()
            .enumerate()
            .filter(|(i, p)| {
                if i % 2 == 0 {
                    return true;
                }
                let a = r[i - 1];
                let b = r[(i + 1) % m];
                let mid = s::point(sf, (a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0);
                dist3(mid, s::point(sf, p[0], p[1])) > tol / 4.0
            })
            .map(|(_, p)| *p)
            .collect();
        if keep.len() == r.len() {
            break;
        }
        r = keep;
    }
    if r.len() > t::MAX_LOOP_POINTS {
        return Err(Fail::with("nurbs.err.bool_detail", vec![("max", FailVar::Num(t::MAX_LOOP_POINTS as f64))]));
    }
    Ok(r)
}

fn sew_faces(items: &[&DocItem]) -> Vec<SewFace> {
    items
        .iter()
        .filter_map(|i| {
            i.surface().map(|sf| SewFace {
                item: crate::nurbs_brep::Item { surface: sf.clone(), trim: i.trim.clone() },
                id: i.id.clone(),
                open_at: None,
            })
        })
        .collect()
}

fn no_solid(id: &str) -> Fail {
    Fail::with("nurbs.err.no_solid", vec![("id", vtext(id))])
}

type Key = (u32, i64, i64);

/// `boolean(M, doc, a, b, op, opts)`: the Boolean of two solids of the patch set, the first path that takes it: the exact path, the
/// surface path (free-form faces), then the mesh path through `engine`.
pub fn boolean(engine: Option<&dyn MeshEngine>, doc: &Doc, a: &str, b: &str, op: &str, o: &BooleanOpts) -> Result<BoolRes, Fail> {
    let tol = o.tol;
    if !["union", "subtract", "intersect"].contains(&op) {
        return Err(Fail::new("nurbs.err.bool_op"));
    }
    if a == b {
        return Err(Fail::new("nurbs.err.bool_same"));
    }
    let sa_rec = so::solid(doc, a).ok_or_else(|| no_solid(a))?;
    let sb_rec = so::solid(doc, b).ok_or_else(|| no_solid(b))?;
    let mut why = "forced".to_string();
    let mut surface_why: Option<String> = None;
    let method = o.method.as_deref();
    if method != Some("mesh") {
        let bo = BoolOpts { tol, keep: o.keep, name: o.name.clone(), verify: o.verify, edge_tol: o.edge_tol, exact_why: None };
        let x = if method == Some("surface") {
            ExactBool::Why { why: "forced_surface".into(), vars: vec![] }
        } else {
            so::exact_boolean(doc, a, b, op, &bo)?
        };
        match x {
            ExactBool::Done { doc, id, report } => return Ok(BoolRes { doc, id, report: BoolReport::Exact(report) }),
            ExactBool::Why { why: w, .. } => why = w,
        }
        if so::SURFACE_WHY.contains(&why.as_str()) || method == Some("surface") {
            let bo = BoolOpts { exact_why: Some(why.clone()), ..bo };
            match so::surface_boolean(doc, a, b, op, &bo)? {
                SurfaceBool::Done { doc, id, report } => return Ok(BoolRes { doc, id, report: BoolReport::Surface(report) }),
                SurfaceBool::Why { why: w, .. } => surface_why = Some(w),
            }
        }
    }
    let Some(engine) = engine else {
        let mut vars = vec![("why", vtext(&why))];
        if let Some(sw) = &surface_why {
            vars.push(("surfaceWhy", vtext(sw)));
        }
        return Err(Fail::with("nurbs.err.bool_engine", vars));
    };
    let fa = so::faces_of(doc, a)?;
    let fb = so::faces_of(doc, b)?;
    let fall: Vec<&DocItem> = fa.iter().chain(fb.iter()).copied().collect();
    let mut sa = so::sew(&sew_faces(&fa), &SewOpts { tol, ..SewOpts::default() })?;
    let mut sb = so::sew(&sew_faces(&fb), &SewOpts { tol, ..SewOpts::default() })?;
    if !sa.closed && so::exact_why(doc, a).is_none() {
        sa = so::sew(&sew_faces(&fa), &SewOpts { tol, brep: sa_rec.brep.as_ref(), ..SewOpts::default() })?;
    }
    if !sb.closed && so::exact_why(doc, b).is_none() {
        sb = so::sew(&sew_faces(&fb), &SewOpts { tol, brep: sb_rec.brep.as_ref(), ..SewOpts::default() })?;
    }
    so::must_close(&sa, &nm_of(&sa_rec.name, &sa_rec.id))?;
    so::must_close(&sb, &nm_of(&sb_rec.name, &sb_rec.id))?;
    let (alo, ahi, asize) = bbox_of(&sa.positions);
    let (blo, bhi, bsize) = bbox_of(&sb.positions);
    let mid: P3 = [0, 1, 2].map(|k| (js::min(alo[k], blo[k]) + js::max(ahi[k], bhi[k])) / 2.0);
    let size = js::max(asize, bsize);

    let ma = engine_mesh(&sa, 0, mid);
    let mb = engine_mesh(&sb, fa.len() as u32, mid);
    let out = match engine.boolean(&ma, &mb, op) {
        EngineOut::BadA => return Err(Fail::with("nurbs.err.bool_input", vec![("name", vtext(&nm_of(&sa_rec.name, &sa_rec.id)))])),
        EngineOut::BadB => return Err(Fail::with("nurbs.err.bool_input", vec![("name", vtext(&nm_of(&sb_rec.name, &sb_rec.id)))])),
        EngineOut::Empty => return Err(Fail::with("nurbs.err.bool_empty", vec![("op", vtext(op))])),
        EngineOut::Mesh(m) => m,
    };
    mesh_result(doc, a, b, op, o, &fall, sa_rec, &sa, &sb, &out, mid, size, &why, surface_why)
}

#[allow(clippy::too_many_arguments)]
fn mesh_result(
    doc: &Doc,
    a: &str,
    b: &str,
    op: &str,
    o: &BooleanOpts,
    fall: &[&DocItem],
    a_rec: &SolidRec,
    sa: &so::Sew,
    sb: &so::Sew,
    out: &EngineResult,
    mid: P3,
    size_all: f64,
    why: &str,
    surface_why: Option<String>,
) -> Result<BoolRes, Fail> {
    let tol = o.tol;
    let np = out.num_prop as usize;
    let vp = &out.vert_properties;
    let tv = &out.tri_verts;
    let fid = &out.face_id;
    let nt = tv.len() / 3;
    let npv = vp.len().checked_div(np).unwrap_or(0);
    if nt == 0 {
        return Err(Fail::with("nurbs.err.bool_empty", vec![("op", vtext(op))]));
    }
    let g = |pv: u32, k: usize| -> f64 { vp.get(pv as usize * np + k).copied().unwrap_or(0.0) as f64 };
    let mut canon: Vec<u32> = (0..npv as u32).collect();
    for (f, t2) in out.merge_from.iter().zip(out.merge_to.iter()) {
        if let Some(c) = canon.get_mut(*f as usize) {
            *c = *t2;
        }
    }
    let canon_of = |pv: u32| canon.get(pv as usize).copied().unwrap_or(pv);
    let fid_of = |tt: usize| -> u32 { if fid.is_empty() { 0 } else { fid.get(tt).copied().unwrap_or(0) } };
    let side =
        |x: f64, x0: f64, lo: f64, hi: f64| -> f64 { if (x - x0).abs() > (hi - lo) / 2.0 { x + js::sign(x0 - x) * (hi - lo) } else { x } };
    // canonical point -> face -> property vertices
    let mut at: OrdMap<u32, OrdMap<u32, Vec<u32>>> = OrdMap::new();
    for tt in 0..nt {
        let f = fid_of(tt);
        for j in 0..3 {
            let pv = tv.get(tt * 3 + j).copied().unwrap_or(0);
            let c = canon_of(pv);
            if at.get(&c).is_none() {
                at.set(c, OrdMap::new());
            }
            if let Some(m) = at.get_mut(&c) {
                if m.get(&f).is_none() {
                    m.set(f, Vec::new());
                }
                if let Some(l) = m.get_mut(&f) {
                    if !l.contains(&pv) {
                        l.push(pv);
                    }
                }
            }
        }
    }
    let nall = fall.len() as u32;
    let surf = |f: u32| -> Option<&Surface> { fall.get(f as usize).and_then(|i| i.surface()) };
    let mut refined: HashMap<u32, [f64; 2]> = HashMap::new();
    let (mut deviation, mut residual, mut meeting, mut tangent_fixed) = (0.0f64, 0.0f64, 0usize, 0usize);
    for (c, m) in &at.items {
        let p0: P3 = [g(*c, 0) + mid[0], g(*c, 1) + mid[1], g(*c, 2) + mid[2]];
        let fs: Vec<u32> = m.keys().into_iter().filter(|f| *f < nall).collect();
        let mut uv: HashMap<u32, [f64; 2]> = HashMap::new();
        for f in &fs {
            if let Some(pv) = m.get(f).and_then(|l| l.first()) {
                uv.insert(*f, [g(*pv, 3), g(*pv, 4)]);
            }
        }
        let mut p = p0;
        let mut qs: Vec<P3> = Vec::new();
        let iters = if fs.len() > 1 { 24 } else { 1 };
        for _ in 0..iters {
            qs.clear();
            for f in &fs {
                let Some(sf) = surf(*f) else { continue };
                let u0 = uv.get(f).copied();
                let (u, v, pt, _) = s::closest_point(sf, p, u0.map(|x| (x[0], x[1])));
                uv.insert(*f, [u, v]);
                qs.push(pt);
            }
            let n = qs.len() as f64;
            let pn: P3 = [0, 1, 2].map(|k| qs.iter().fold(0.0, |x, q| x + q[k]) / n);
            let moved = dist3(pn, p);
            p = pn;
            if moved < 1e-10 * size_all {
                break;
            }
        }
        for tg in &o.tangent {
            let fi = fs.iter().copied().find(|f| surf(*f).is_some_and(|x| *x == tg.s));
            let fj = fs.iter().copied().find(|f| surf(*f).is_some_and(|x| *x == tg.with));
            let (Some(fi), Some(_)) = (fi, fj) else { continue };
            let (ua, ub) = if tg.dir == 'u' { s::domain_u(&tg.s) } else { s::domain_v(&tg.s) };
            let at_ = if tg.end == 0 { ua } else { ub };
            let cur = uv.get(&fi).copied().unwrap_or([0.0, 0.0]);
            let nu = if tg.dir == 'u' { [at_, cur[1]] } else { [cur[0], at_] };
            uv.insert(fi, nu);
            p = s::point(&tg.s, nu[0], nu[1]);
            qs.clear();
            for f in &fs {
                if *f == fi {
                    qs.push(p);
                    continue;
                }
                let Some(sf) = surf(*f) else { continue };
                let u0 = uv.get(f).copied();
                let (u, v, pt, _) = s::closest_point(sf, p, u0.map(|x| (x[0], x[1])));
                uv.insert(*f, [u, v]);
                qs.push(pt);
            }
            tangent_fixed += 1;
            break;
        }
        if fs.len() > 1 {
            meeting += 1;
            for q in &qs {
                residual = js::max(residual, dist3(p, *q));
            }
        }
        deviation = js::max(deviation, dist3(p, p0));
        for f in &fs {
            let Some(sf) = surf(*f) else { continue };
            let (ua, ub) = s::domain_u(sf);
            let (va, vb) = s::domain_v(sf);
            let [u, v] = uv.get(f).copied().unwrap_or([0.0, 0.0]);
            let here = s::point(sf, u, v);
            let tiny = 1e-9 * size_all;
            for pv in m.get(f).map(|l| l.as_slice()).unwrap_or(&[]) {
                let (pu, pvv) = (g(*pv, 3), g(*pv, 4));
                let mut ru = side(u, pu, ua, ub);
                let mut rv = side(v, pvv, va, vb);
                let cu = js::min(ub, js::max(ua, pu));
                let cv = js::min(vb, js::max(va, pvv));
                if dist3(s::point(sf, cu, rv), here) < tiny {
                    ru = cu;
                }
                if dist3(s::point(sf, ru, cv), here) < tiny {
                    rv = cv;
                }
                refined.insert(*pv, [ru, rv]);
            }
        }
    }
    // triangles by face
    let mut by_face: OrdMap<u32, Vec<usize>> = OrdMap::new();
    for tt in 0..nt {
        let f = fid_of(tt);
        if f >= nall {
            return Err(Fail::with("nurbs.err.bool_input", vec![("name", vtext(""))]));
        }
        if by_face.get(&f).is_none() {
            by_face.set(f, Vec::new());
        }
        if let Some(l) = by_face.get_mut(&f) {
            l.push(tt);
        }
    }
    let mut used: HashSet<String> = doc.items.iter().map(|i| i.id.clone()).chain(so::solids(doc).iter().map(|x| x.id.clone())).collect();
    let mut new_items: Vec<DocItem> = Vec::new();
    let mut slivers = 0usize;
    let mut faces_sorted: Vec<(u32, Vec<usize>)> = by_face.items.iter().map(|e| (e.0, e.1.clone())).collect();
    faces_sorted.sort_by_key(|e| e.0);
    for (f, list) in faces_sorted {
        let Some(src) = fall.get(f as usize) else { continue };
        let Some(sf) = src.surface() else { continue };
        let (ua, ub) = s::domain_u(sf);
        let (va, vb) = s::domain_v(sf);
        let (du, dv) = (ub - ua, vb - va);
        let uv_of =
            |tt: usize, j: usize| -> [f64; 2] { refined.get(&tv.get(tt * 3 + j).copied().unwrap_or(0)).copied().unwrap_or([0.0, 0.0]) };
        let mut signed = 0.0f64;
        let mut dir: HashMap<(u32, u32), (usize, usize)> = HashMap::new();
        for &tt in &list {
            let p = [uv_of(tt, 0), uv_of(tt, 1), uv_of(tt, 2)];
            signed += (p[1][0] - p[0][0]) * (p[2][1] - p[0][1]) - (p[1][1] - p[0][1]) * (p[2][0] - p[0][0]);
            for j in 0..3 {
                let e0 = canon_of(tv.get(tt * 3 + j).copied().unwrap_or(0));
                let e1 = canon_of(tv.get(tt * 3 + (j + 1) % 3).copied().unwrap_or(0));
                dir.insert((e0, e1), (tt, j));
            }
        }
        let qk = |pv: u32| -> Key {
            let q = refined.get(&pv).copied().unwrap_or([0.0, 0.0]);
            (canon_of(pv), js::round((q[0] - ua) / du * 1e5) as i64, js::round((q[1] - va) / dv * 1e5) as i64)
        };
        let mut next: OrdMap<Key, Vec<Key>> = OrdMap::new();
        let mut node: HashMap<Key, [f64; 2]> = HashMap::new();
        for &tt in &list {
            for j in 0..3 {
                let p0 = tv.get(tt * 3 + j).copied().unwrap_or(0);
                let p1 = tv.get(tt * 3 + (j + 1) % 3).copied().unwrap_or(0);
                let tw = dir.get(&(canon_of(p1), canon_of(p0))).copied();
                let mut boundary = tw.is_none();
                if let Some((tt2, j2)) = tw {
                    let x0 = uv_of(tt, j);
                    let y0 = uv_of(tt2, (j2 + 1) % 3);
                    if (x0[0] - y0[0]).abs() > du * 0.25 || (x0[1] - y0[1]).abs() > dv * 0.25 {
                        boundary = true;
                    }
                }
                if !boundary {
                    continue;
                }
                let (k0, k1) = (qk(p0), qk(p1));
                if k0 == k1 {
                    continue;
                }
                node.insert(k0, refined.get(&p0).copied().unwrap_or([0.0, 0.0]));
                node.insert(k1, refined.get(&p1).copied().unwrap_or([0.0, 0.0]));
                if next.get(&k0).is_none() {
                    next.set(k0, Vec::new());
                }
                if let Some(l) = next.get_mut(&k0) {
                    l.push(k1);
                }
            }
        }
        let mut same_at: OrdMap<u32, Vec<Key>> = OrdMap::new();
        for k in next.keys() {
            if same_at.get(&k.0).is_none() {
                same_at.set(k.0, Vec::new());
            }
            if let Some(l) = same_at.get_mut(&k.0) {
                l.push(k);
            }
        }
        let mut loops: Vec<Vec<[f64; 2]>> = Vec::new();
        let mut broken = 0usize;
        for start in next.keys() {
            while next.get(&start).is_some_and(|l| !l.is_empty()) {
                let mut lp: Vec<Key> = vec![start];
                let mut cur = start;
                let mut closed = false;
                let mut guard = 0usize;
                while guard < 1_000_000 {
                    guard += 1;
                    if next.get(&cur).is_none_or(|l| l.is_empty()) {
                        let alt = same_at
                            .get(&cur.0)
                            .and_then(|l| l.iter().copied().find(|k| *k != cur && next.get(k).is_some_and(|x| !x.is_empty())));
                        let Some(alt) = alt else { break };
                        if alt == start {
                            closed = true;
                            break;
                        }
                        lp.push(alt);
                        cur = alt;
                    }
                    let to = match next.get_mut(&cur).and_then(|l| l.pop()) {
                        Some(x) => x,
                        None => break,
                    };
                    if to == start {
                        closed = true;
                        break;
                    }
                    lp.push(to);
                    cur = to;
                }
                if closed && lp.len() >= 3 {
                    loops.push(lp.iter().map(|k| node.get(k).copied().unwrap_or([0.0, 0.0])).collect());
                } else {
                    broken += 1;
                }
            }
        }
        if broken > 0 {
            return Err(Fail::with("nurbs.err.bool_trim", vec![("name", vtext(&nm_of(&src.name, &src.id))), ("why", vtext("open"))]));
        }
        let sign = if signed >= 0.0 { 1.0 } else { -1.0 };
        let width = |l: &[[f64; 2]]| -> f64 {
            let p3: Vec<P3> = l.iter().map(|q| s::point(sf, q[0], q[1])).collect();
            let mut per = 0.0;
            for i in 0..p3.len() {
                per += dist3(p3[i], p3[(i + 1) % p3.len()]);
            }
            let n = l.len() as f64;
            let cu = l.iter().fold(0.0, |x, q| x + q[0]) / n;
            let cv = l.iter().fold(0.0, |x, q| x + q[1]) / n;
            let d = s::derivs(sf, cu, cv, 1);
            let cr = crate::nurbs_vec::cross(d[1][0], d[0][1]);
            2.0 * shoelace(l).abs() * crate::nurbs_vec::len(&cr) / js::max(per, 1e-300)
        };
        let mut fixed: Vec<Vec<[f64; 2]>> = Vec::new();
        let mut simp: Vec<Vec<[f64; 2]>> = Vec::new();
        for l in loops {
            let l = if sign > 0.0 { l } else { l.into_iter().rev().collect() };
            simp.push(simplify(sf, l, tol)?);
        }
        for l in simp {
            if !(shoelace(&l).abs() > 1e-12 * du * dv) {
                continue;
            }
            if width(&l) >= tol / 2.0 {
                fixed.push(l);
            } else {
                slivers += 1;
            }
        }
        let mut outers: Vec<Vec<[f64; 2]>> = fixed.iter().filter(|l| shoelace(l) > 0.0).cloned().collect();
        js::sort_by(&mut outers, |x, y| shoelace(y) - shoelace(x));
        let holes: Vec<Vec<[f64; 2]>> = fixed.iter().filter(|l| shoelace(l) < 0.0).cloned().collect();
        let mut groups: Vec<(Option<Vec<[f64; 2]>>, Vec<Vec<[f64; 2]>>)> = outers.into_iter().map(|x| (Some(x), Vec::new())).collect();
        let mut loose: Vec<Vec<[f64; 2]>> = Vec::new();
        for h in holes {
            let mut best: Option<usize> = None;
            for (gi, gr) in groups.iter().enumerate() {
                if gr.0.as_ref().is_some_and(|o| in_poly(o, h[0][0], h[0][1])) {
                    let better = match best {
                        None => true,
                        Some(bi) => shoelace(gr.0.as_deref().unwrap_or(&[])) < shoelace(groups[bi].0.as_deref().unwrap_or(&[])),
                    };
                    if better {
                        best = Some(gi);
                    }
                }
            }
            match best {
                Some(gi) => groups[gi].1.push(h),
                None => loose.push(h),
            }
        }
        if fixed.is_empty() {
            continue;
        }
        if groups.is_empty() && !loose.is_empty() {
            groups.push((None, loose));
        }
        for (go, gh) in groups {
            let mut go = go;
            let mut tr: Option<t::Trim> = None;
            if go.as_ref().is_some_and(|x| t::whole_patch(sf, x)) {
                go = None;
            }
            if go.is_some() || !gh.is_empty() {
                let bad =
                    |e: Fail| Fail::with("nurbs.err.bool_trim", vec![("name", vtext(&nm_of(&src.name, &src.id))), ("why", vtext(e.code))]);
                if let Some(x) = &go {
                    tr = Some(t::add_loop(sf, None, x, false).map_err(bad)?);
                }
                for h in &gh {
                    tr = Some(t::add_loop(sf, tr.as_ref(), h, true).map_err(bad)?);
                }
            }
            let id = so::next_item_id(doc, &mut used);
            let mut it = DocItem::new(&id, &src.name, Geom::Surface(sf.clone()));
            let (layer, color) = so::look_from(doc, Some(src));
            it.layer = layer;
            it.color = color;
            it.trim = tr;
            new_items.push(it);
        }
    }
    if new_items.is_empty() {
        return Err(Fail::with("nurbs.err.bool_empty", vec![("op", vtext(op))]));
    }
    let mut d = doc.clone();
    if !o.keep {
        d = so::remove_solid(&so::remove_solid(&d, a, true)?, b, true)?;
    }
    let sid = {
        let mut n = so::solids(&d).len() + 1;
        while used.contains(&format!("b{n}")) {
            n += 1;
        }
        used.insert(format!("b{n}"));
        format!("b{n}")
    };
    let nm = so::clean_name(&serde_json::json!(if o.name.is_empty() { a_rec.name.as_str() } else { o.name.as_str() }));
    d.items.extend(new_items.iter().cloned());
    let mut list: Vec<SolidRec> = so::solids(&d).to_vec();
    list.push(SolidRec {
        id: sid.clone(),
        name: nm.clone(),
        faces: new_items.iter().map(|i| i.id.clone()).collect(),
        brep: None,
        brep_json: None,
    });
    d = so::with_solids(&d, list);

    let mut v_engine = 0.0f64;
    for tt in 0..nt {
        let p: Vec<P3> = (0..3)
            .map(|j| {
                let i = tv.get(tt * 3 + j).copied().unwrap_or(0);
                [g(i, 0), g(i, 1), g(i, 2)]
            })
            .collect();
        let cr = crate::nurbs_vec::cross(p[1], p[2]);
        v_engine += (p[0][0] * cr[0] + p[0][1] * cr[1] + p[0][2] * cr[2]) / 6.0;
    }
    let refs: Vec<&DocItem> = new_items.iter().collect();
    let again = so::sew(&sew_faces(&refs), &SewOpts { tol, ..SewOpts::default() }).ok();
    let closes = again.as_ref().is_some_and(|x| x.closed);
    if !closes && surface_why.as_deref() == Some("tangent") {
        return Err(Fail::with("nurbs.err.bool_trim", vec![("name", vtext(&nm)), ("why", vtext("open"))]));
    }
    if let Some(ag) = again.as_ref().filter(|x| x.closed) {
        if !so::volume_in_bounds(op, sa.volume, sb.volume, ag.volume, tol * (sa.area + sb.area + ag.area)) {
            return Err(Fail::with("nurbs.err.bool_trim", vec![("name", vtext(&nm)), ("why", vtext("volume"))]));
        }
    }
    let mut report = MeshBoolReport {
        op: op.to_string(),
        tol,
        deviation,
        residual,
        meeting,
        faces: new_items.len(),
        triangles: nt,
        volume: v_engine,
        area: again.as_ref().map(|x| x.area),
        slivers,
        tangent_fixed,
        closed_again: closes,
        open_again: again.as_ref().map(|x| x.open_edges + x.non_manifold),
        volume_again: again.as_ref().map(|x| x.volume),
        size: size_all,
        why: why.to_string(),
        surface_why,
        topology: None,
    };
    if o.topology && closes {
        let (d2, rep) = so::derive_topology(&d, &sid, tol)?;
        d = d2;
        report.topology = Some(rep);
    }
    Ok(BoolRes { doc: d, id: sid, report: BoolReport::Mesh(Box::new(report)) })
}
