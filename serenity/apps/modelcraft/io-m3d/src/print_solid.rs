//! print-solid.js — the print tools' results in the model: triangles → a mesh (`meshFromTris`), a boolean on triangle
//! lists through Manifold (`booleanTris`), a solid group of faces when the kernel can hold the result (`solidFromTris`),
//! and the placements that replace what was worked on (`replaceWithMesh`, `replaceWithPart`), plus `placePieces` of
//! print-split-mc.js (a split's pieces placed where they were cut from). One undo step each.
//!
//! Spec gaps: a missing open context (`m.context(path)` is null in the JS: a TypeError) is `app.solid.gone` here;
//! `m.change(label, fn, ids)`'s third argument (the definitions the step touches) has no counterpart in `Model::change`.

use cc_m3d::Model;
use cc_m3d::def::{Def, e_remove, edge_faces, ef_get, face_plane};
use cc_m3d::edges::{heal_collinear, reface, remove_loose_verts, soften_edges};
use cc_m3d::mesh_ws::{FL_SHARP, Mesh};
use cc_m3d::omap::FxMap;
use cc_m3d::omap::IdSet;
use cc_m3d::solids::solid_info;
use cc_m3d::vec::{EPS, Plane, dot, plane_from, same_plane};
use cc_m3d::vec::{IDENT, P3};
use cc_manifold::{Manifold, Status};
use serde_json::Value;

use crate::Res;
use crate::i18n::err;
use crate::jsx::cos;
use crate::stl::f32_of;

/// Above this many triangles the result stays a mesh without trying, and above this many faces after merging it goes back to one.
pub const SOLID_MAX_TRIS: usize = 100_000;
pub const SOLID_MAX_FACES: usize = 20_000;

/// `meshFromTris(tris, {sharpDeg, weld})`: corners within `weld` metres joined, edges sharper than `sharp_deg` marked sharp.
pub fn mesh_from_tris(tris: &[[P3; 3]], sharp_deg: f64, weld: f64) -> Result<Mesh, &'static str> {
    let mut key: FxMap<String, i32> = FxMap::default();
    let mut pts: Vec<P3> = Vec::new();
    let mut faces: Vec<Vec<i32>> = Vec::new();
    let mut vid = |p: P3, pts: &mut Vec<P3>| -> i32 {
        let k = format!(
            "{},{},{}",
            cc_m3d::js::num_str(cc_m3d::js::round(p[0] / weld)),
            cc_m3d::js::num_str(cc_m3d::js::round(p[1] / weld)),
            cc_m3d::js::num_str(cc_m3d::js::round(p[2] / weld))
        );
        if let Some(i) = key.get(&k) {
            return *i;
        }
        let i = pts.len() as i32;
        key.insert(k, i);
        pts.push(p);
        i
    };
    for t in tris {
        let (a, b, c) = (vid(t[0], &mut pts), vid(t[1], &mut pts), vid(t[2], &mut pts));
        if a != b && b != c && a != c {
            faces.push(vec![a, b, c]);
        }
    }
    let mut mesh = Mesh::from_lists(&pts, &faces)?;
    let c = cos(sharp_deg * std::f64::consts::PI / 180.0);
    for h in 0..mesh.nh as i32 {
        let tw = mesh.half_edge_twin(h);
        if tw < h {
            continue;
        }
        let (n1, n2) = (mesh.face_normal(mesh.half_edge_face(h)), mesh.face_normal(mesh.half_edge_face(tw)));
        if n1[0] * n2[0] + n1[1] * n2[1] + n1[2] * n2[2] < c {
            mesh.or_half_edge_flag(h, FL_SHARP);
            mesh.or_half_edge_flag(tw, FL_SHARP);
        }
    }
    Ok(mesh)
}

/// Why `boolean_tris` stopped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoolError {
    /// a part does not close a volume (the JS `Error('open')`)
    Open,
    /// nothing is left (the JS `Error('empty')`)
    Empty,
}

/// `toManifold(M, tris, o)`: triangles → a Manifold near `o` (32-bit vertices keep their precision there).
fn to_manifold(tris: &[[P3; 3]], o: P3) -> Result<Manifold, BoolError> {
    let mut key: FxMap<String, u32> = FxMap::default();
    let mut verts: Vec<f64> = Vec::new();
    let mut idx: Vec<u32> = Vec::new();
    let mut vid = |p: P3, verts: &mut Vec<f64>| -> u32 {
        let q = [p[0] - o[0], p[1] - o[1], p[2] - o[2]];
        let k = q.iter().map(|x| cc_m3d::js::num_str(cc_m3d::js::round(x * 1e7))).collect::<Vec<_>>().join(",");
        if let Some(i) = key.get(&k) {
            return *i;
        }
        let i = (verts.len() / 3) as u32;
        key.insert(k, i);
        verts.extend_from_slice(&q);
        i
    };
    for t in tris {
        let (a, b, c) = (vid(t[0], &mut verts), vid(t[1], &mut verts), vid(t[2], &mut verts));
        if a != b && b != c && a != c {
            idx.extend_from_slice(&[a, b, c]);
        }
    }
    let mut mesh = cc_manifold::Mesh::new(3, verts.iter().map(|&x| f32_of(x)).collect(), idx);
    mesh.merge();
    let man = Manifold::from_mesh_unchecked(&mesh);
    if man.status() != Status::NoError || man.is_empty() {
        return Err(BoolError::Open);
    }
    Ok(man)
}

/// `booleanTris(M, keep, cut, op)`: triangles of union(keep) − union(cut) (`op` "subtract") or union(all) ("union").
pub fn boolean_tris(keep: &[Vec<[P3; 3]>], cut: &[Vec<[P3; 3]>], op: &str) -> Result<Vec<[P3; 3]>, BoolError> {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for ts in keep.iter().chain(cut.iter()) {
        for tri in ts {
            for p in tri {
                for k in 0..3 {
                    if p[k] < lo[k] {
                        lo[k] = p[k];
                    }
                    if p[k] > hi[k] {
                        hi[k] = p[k];
                    }
                }
            }
        }
    }
    let o = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0, (lo[2] + hi[2]) / 2.0];
    let a: Vec<Manifold> = keep.iter().map(|ts| to_manifold(ts, o)).collect::<Result<_, _>>()?;
    let b: Vec<Manifold> = cut.iter().map(|ts| to_manifold(ts, o)).collect::<Result<_, _>>()?;
    let mut r = Manifold::union(&a);
    let mut temps: Vec<Manifold> = Vec::new();
    if op == "subtract" && !b.is_empty() {
        let u = Manifold::union(&b);
        let d = r.subtract(&u);
        temps.push(u);
        temps.push(std::mem::replace(&mut r, d));
    }
    if r.is_empty() {
        return Err(BoolError::Empty);
    }
    let g = r.get_mesh();
    let np = usize::try_from(g.num_prop).unwrap_or(3);
    let pt = |i: u32| -> P3 {
        let i = usize::try_from(i).unwrap_or(usize::MAX).saturating_mul(np);
        let v = |k: usize| f64::from(g.vert_properties.get(i.saturating_add(k)).copied().unwrap_or(f32::NAN));
        [o[0] + v(0), o[1] + v(1), o[2] + v(2)]
    };
    Ok(g.tri_verts.as_chunks::<3>().0.iter().map(|&[x, y, z]| [pt(x), pt(y), pt(z)]).collect())
}

fn volume_of(tris: &[[P3; 3]]) -> f64 {
    let mut v = 0.0;
    for [a, b, c] in tris {
        v += (a[0] * (b[1] * c[2] - b[2] * c[1]) + a[1] * (b[2] * c[0] - b[0] * c[2]) + a[2] * (b[0] * c[1] - b[1] * c[0])) / 6.0;
    }
    v
}

/// `mergeCoplanar(def, eids)` of 0.16 (model.js, the kernel-print version): the edges between coplanar faces are grouped by plane,
/// all of one plane are removed and the plane is re-faced ONCE. `cc_m3d::edges::merge_coplanar` is the older one that
/// re-faces after every edge, and loses a face on a box at the origin (found by this port's tests); it is left alone.
pub fn merge_coplanar_planes(def: &mut Def, eids: &[f64]) {
    struct G {
        pl: Plane,
        eids: Vec<f64>,
        ends: Vec<f64>,
    }
    let ef = edge_faces(def);
    let mut planes: Vec<G> = Vec::new();
    for &eid in eids {
        let Some(e) = def.edges.get(eid) else { continue };
        let fs = ef_get(&ef, e.a, e.b);
        let [f1, f2] = fs else { continue };
        let (Some(fa), Some(fb)) = (def.faces.get(*f1), def.faces.get(*f2)) else { continue };
        let (p1, p2) = (face_plane(def, fa), face_plane(def, fb));
        if dot(p1.n, p2.n) < 1.0 - 1e-9 || (p1.d - p2.d).abs() > EPS {
            continue;
        }
        let pl = plane_from(p1.n, def.v(e.a));
        let (a, b) = (e.a, e.b);
        let gi = match planes.iter().position(|q| same_plane(&q.pl, &pl)) {
            Some(i) => i,
            None => {
                planes.push(G { pl, eids: Vec::new(), ends: Vec::new() });
                planes.len() - 1
            }
        };
        planes[gi].eids.push(eid);
        planes[gi].ends.push(a);
        planes[gi].ends.push(b);
    }
    for g in &planes {
        for &eid in &g.eids {
            e_remove(def, eid);
        }
        reface(def, &g.pl, &IdSet::new(), None);
    }
    if planes.is_empty() {
        return;
    }
    remove_loose_verts(def);
    let mut ends: Vec<f64> = Vec::new();
    for g in &planes {
        for &v in &g.ends {
            if !ends.iter().any(|x| x.to_bits() == v.to_bits()) {
                ends.push(v);
            }
        }
    }
    heal_collinear(def, &ends);
}

/// `solidFromTris` options (the JS defaults in [`Default`]).
#[derive(Clone, Copy, Debug)]
pub struct SolidOpts {
    pub sharp_deg: f64,
    pub max: usize,
    pub max_faces: usize,
}
impl Default for SolidOpts {
    fn default() -> Self {
        Self { sharp_deg: 30.0, max: SOLID_MAX_TRIS, max_faces: SOLID_MAX_FACES }
    }
}
/// `solidFromTris(model, tris, name, opts)` → (a new group definition of faces, not placed, or None; why: None | "size" | "open").
/// Call it inside `Model::change`.
pub fn solid_from_tris(model: &mut Model, tris: &[[P3; 3]], name: Option<&str>, o: &SolidOpts) -> (Option<String>, Option<&'static str>) {
    if tris.is_empty() || tris.len() > o.max {
        return (None, Some("size"));
    }
    let g = |x: f64| cc_m3d::js::round(x * 1e6) / 1e6;
    let polys: Vec<Value> = tris
        .iter()
        .map(|t| {
            Value::Array(t.iter().map(|p| Value::Array(vec![Value::from(g(p[0])), Value::from(g(p[1])), Value::from(g(p[2]))])).collect())
        })
        .collect();
    let id = cc_m3d::mesh::mesh_def(model, &polys, name, "group", &[]);
    let soft: Vec<f64> = model.defs.get(&id).map(|d| d.edges.iter().filter(|(_, e)| e.soft).map(|(k, _)| k).collect()).unwrap_or_default();
    let want = volume_of(tris);
    let mut why: Option<&'static str> = None;
    if let Some(d) = model.defs.get_mut(&id) {
        merge_coplanar_planes(d, &soft);
        if d.faces.len() > o.max_faces {
            why = Some("size");
        } else {
            let info = solid_info(d);
            let vol = info.volume.unwrap_or(f64::NAN);
            if !info.closed || !((vol - want).abs() <= want.abs() * 1e-4 + 1e-15) {
                why = Some("open");
            }
        }
    }
    if why.is_some() {
        model.defs.delete(&id);
        return (None, why);
    }
    if let Some(d) = model.defs.get_mut(&id) {
        let eids: Vec<f64> = d.edges.keys().collect();
        soften_edges(d, &eids, o.sharp_deg);
    }
    (Some(id), None)
}

/// What to set on a new placement.
#[derive(Clone, Debug, Default)]
pub struct Look {
    pub label: String,
    pub name: Option<String>,
    pub color: Option<String>,
    pub tag: Option<String>,
}

fn open_def(m: &Model, path: &[f64]) -> Res<String> {
    m.context(path).map(|c| c.def).ok_or_else(|| err("app.solid.gone"))
}
fn place_new(m: &mut Model, d_id: &str, def_id: &str, look: &Look) -> f64 {
    let iid = match m.defs.get_mut(d_id) {
        Some(d) => cc_m3d::model::place(d, def_id, &IDENT),
        None => f64::NAN,
    };
    if let Some(inst) = m.defs.get_mut(d_id).and_then(|d| d.insts.get_mut(iid)) {
        if let Some(c) = look.color.as_deref().filter(|c| !c.is_empty()) {
            inst.color = Some(c.to_string());
        }
        if let Some(t) = look.tag.as_deref().filter(|t| !t.is_empty()) {
            inst.tag = Some(t.to_string());
        }
    }
    iid
}

/// `replaceWithMesh(model, path, iids, mesh, {label, name, color, tag})` → the new placement's id.
pub fn replace_with_mesh(model: &mut Model, path: &[f64], iids: &[f64], mesh: Mesh, look: &Look) -> Res<f64> {
    model.change(&look.label, |m| {
        let d_id = open_def(m, path)?;
        let md = m.new_mesh_def(mesh, look.name.as_deref());
        if let Some(d) = m.defs.get_mut(&d_id) {
            for id in iids {
                d.insts.delete(*id);
            }
        }
        let iid = place_new(m, &d_id, &md, look);
        m.purge();
        Ok(iid)
    })
}

#[derive(Clone, Debug, PartialEq)]
pub struct Replaced {
    pub iid: f64,
    /// true: a group of faces; false: a mesh
    pub solid: bool,
    pub why: Option<&'static str>,
}

/// `replaceWithPart(model, path, iids, tris, {label, name, color, tag, sharpDeg, max, maxFaces})`: `replace_with_mesh`'s
/// job with a solid when the kernel can hold it.
pub fn replace_with_part(model: &mut Model, path: &[f64], iids: &[f64], tris: &[[P3; 3]], look: &Look, o: &SolidOpts) -> Res<Replaced> {
    let (mut solid, mut why) = (false, None);
    let iid = model.change(&look.label, |m| {
        let d_id = open_def(m, path)?;
        let (nd, w) = solid_from_tris(m, tris, look.name.as_deref(), o);
        why = w;
        solid = nd.is_some();
        let nd = match nd {
            Some(n) => n,
            None => {
                let mesh = mesh_from_tris(tris, o.sharp_deg, 1e-7).map_err(err_text)?;
                m.new_mesh_def(mesh, look.name.as_deref())
            }
        };
        if let Some(d) = m.defs.get_mut(&d_id) {
            for id in iids {
                d.insts.delete(*id);
            }
        }
        let iid = place_new(m, &d_id, &nd, look);
        m.purge();
        Ok(iid)
    })?;
    Ok(Replaced { iid, solid, why })
}

fn err_text(_e: &'static str) -> crate::Error {
    err("app.solid.gone")
}

/// One piece of a split (`tris` in world millimetres).
#[derive(Clone, Debug)]
pub struct Piece {
    pub tris: Vec<[P3; 3]>,
    pub name: Option<String>,
    pub number: f64,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Placed {
    pub iid: f64,
    pub number: f64,
    pub solid: bool,
    pub why: Option<&'static str>,
}

/// `placePieces(model, path, iids, pieces, {label, name, color, tag, toLocal})`: in ONE undo step the placements `iids` are
/// taken out and every piece is placed where it was cut from; `to_local` turns a world-mm point into the context's
/// metres (the JS default divides by 1000).
pub fn place_pieces(
    model: &mut Model,
    path: &[f64],
    iids: &[f64],
    pieces: &[Piece],
    look: &Look,
    to_local: &dyn Fn(P3) -> P3,
) -> Res<Vec<Placed>> {
    let base_name = look.name.clone().unwrap_or_else(|| "Piece".to_string());
    let mut out: Vec<Placed> = Vec::new();
    model.change(&look.label, |m| {
        let d_id = open_def(m, path)?;
        let mut taken: std::collections::HashSet<String> = m.defs.values().map(|x| x.name.clone()).collect();
        for p in pieces {
            let local: Vec<[P3; 3]> = p.tris.iter().map(|t| [to_local(t[0]), to_local(t[1]), to_local(t[2])]).collect();
            let base =
                p.name.clone().filter(|n| !n.is_empty()).unwrap_or_else(|| format!("{} {}", base_name, cc_m3d::js::num_str(p.number)));
            let nm = if taken.contains(&base) { m.unique_name(&base) } else { base };
            taken.insert(nm.clone());
            let (nd, why) = solid_from_tris(m, &local, Some(&nm), &SolidOpts::default());
            let solid = nd.is_some();
            let nd = match nd {
                Some(n) => n,
                None => {
                    let mesh = mesh_from_tris(&local, 30.0, 1e-7).map_err(err_text)?;
                    m.new_mesh_def(mesh, Some(&nm))
                }
            };
            let iid = place_new(m, &d_id, &nd, look);
            out.push(Placed { iid, number: p.number, solid, why });
        }
        if let Some(d) = m.defs.get_mut(&d_id) {
            for id in iids {
                d.insts.delete(*id);
            }
        }
        m.purge();
        Ok(())
    })?;
    Ok(out)
}
