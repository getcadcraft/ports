//! boundarycut-cmd.js (CadCraft 0.17.0): BOUNDARYCUT on the 3D tab: what happens to each selected solid, mesh and face sheet when the
//! boundary is pushed along the view direction through it ([`plan_3d`]), and the changes to the model that carry it out ([`run_3d`]).
//! The prompts and the lines the command says are the `ui` track; the geometry is cc-cad-geom's `boundarycut` / `boundarycut_faces`.
//!
//! Not here: the `cut` of a closed solid (`cutSolid`: the boundary's prism through it by INTERSECT / SUBTRACT, which also answers the
//! volume left; `run_3d` asks the caller's closure) and the read-only objects of other programs (`planKept` / `runKept`: they stand on
//! the drawing's `solids` list and the ACIS reader, neither of which the Rust drawing has).

#![allow(clippy::arithmetic_side_effects, clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_possible_wrap)]

type PairKey = ([u64; 3], [u64; 3]);
use cc_cad_geom::boundarycut::{Boundary, V3, across_view, clip_tris_by_prism, prism_relation, ring_of};
use cc_cad_geom::boundarycut_faces::{Cut, Face, cut_faces};
use cc_m3d::Model;
use cc_m3d::def::{Def, face_tris};
use cc_m3d::js;
use cc_m3d::mesh_def::mesh_geometry;
use cc_m3d::meshin::{PolyIn, mesh_def_in};
use cc_m3d::model::place;
use cc_m3d::solids::solid_info;
use cc_m3d::vec::{M4, P3, apply, det3, ident, mmul};
use serde_json::Value;
use std::borrow::Cow;

use crate::cmd::solid3d::bool3d::solid_triangles;

/// `ground(p, d)`: on a turned 3D view a picked point stands for its whole line of sight, taken along it down to the ground plane.
pub fn ground(p: V3, d: Option<V3>) -> (f64, f64) {
    match d {
        Some(d) if d[2].abs() >= 0.05 => (p[0] - d[0] * p[2] / d[2], p[1] - d[1] * p[2] / d[2]),
        _ => (p[0], p[1]),
    }
}
/// A face frame in space: origin and the three unit axes (`ucs-face.js` frames).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub o: V3,
    pub x: V3,
    pub y: V3,
    pub z: V3,
}
/// `frameToWorld(f, [u, v, w])`
pub fn frame_to_world(f: &Frame, uvw: V3) -> V3 {
    let g = |k: usize| {
        f.o.get(k).copied().unwrap_or(f64::NAN)
            + (f.x.get(k).copied().unwrap_or(f64::NAN) * uvw[0]
                + (f.y.get(k).copied().unwrap_or(f64::NAN) * uvw[1] + f.z.get(k).copied().unwrap_or(f64::NAN) * uvw[2]))
    };
    [g(0), g(1), g(2)]
}
/// `worldPoint(c, p, on3d)`: a picked point in world drawing units; with a face frame (the 3D tab with the UCS on a face, which
/// answers in the face's own coordinates) it is taken out of the frame.
pub fn world_point(frame: Option<&Frame>, p: V3) -> V3 {
    match frame {
        None => p,
        Some(f) => frame_to_world(f, [p[0], p[1], 0.0]),
    }
}

/// An edge of an open group, in world coordinates, with its soft flag.
pub type SoftEdge = (V3, V3, bool);

/// What a definition shows: a mesh definition holds its geometry in a half-edge mesh, its faces are those it gives (`MeshDef.faces`).
fn shown(def: &Def) -> Cow<'_, Def> {
    match def.mesh.as_ref().and_then(|m| mesh_geometry(m).ok()) {
        Some(d) => Cow::Owned(d),
        None => Cow::Borrowed(def),
    }
}
/// The triangles of a root placement of a mesh definition (`solidTriangles`, which only sees push/pull faces in the shared helper).
fn mesh_triangles(def: &Def, m: &M4) -> Vec<[P3; 3]> {
    let d = shown(def);
    let mut out = Vec::new();
    cc_m3d::def::with_plain_face_tris(|| {
        for f in d.faces.values() {
            for t in face_tris(&d, f) {
                out.push([apply(m, d.v(t[0])), apply(m, d.v(t[1])), apply(m, d.v(t[2]))]);
            }
        }
    });
    out
}

fn depth_ok(depth: u32) -> bool {
    depth <= 32
}
/// `sheetFaces(m3, iid)`: an open group's faces (nested groups too) in world coordinates, with the edges' soft flags.
pub fn sheet_faces(m3: &Model, iid: f64) -> Option<(Vec<Face>, Vec<SoftEdge>)> {
    let (mut faces, mut soft) = (Vec::new(), Vec::new());
    fn visit(m3: &Model, def: Option<&Def>, m: &M4, depth: u32, faces: &mut Vec<Face>, soft: &mut Vec<SoftEdge>) {
        let Some(def) = def else { return };
        if !depth_ok(depth) {
            return;
        }
        let def = &*shown(def);
        let p = |v: f64| apply(m, def.verts.get(v).copied().unwrap_or([f64::NAN; 3]));
        let mirror = det3(m) < 0.0;
        for f in def.faces.values() {
            let loops: Vec<Vec<V3>> = f
                .loops
                .iter()
                .map(|l| if mirror { l.iter().rev().map(|v| p(*v)).collect() } else { l.iter().map(|v| p(*v)).collect() })
                .collect();
            faces.push(Face { loops, color: f.color.as_ref().filter(|c| !c.is_empty()).map(|c| Value::String(c.clone())) });
        }
        for e in def.edges.values() {
            soft.push((p(e.a), p(e.b), e.soft));
        }
        for s in def.insts.values() {
            visit(m3, m3.def(&s.def), &mmul(m, &s.m), depth.saturating_add(1), faces, soft);
        }
    }
    let inst = m3.root()?.insts.get(iid)?;
    visit(m3, m3.def(&inst.def), &inst.m, 0, &mut faces, &mut soft);
    Some((faces, soft))
}

/// `closedTree(m3, def, solidInfo, depth)`: the group and every group placed in it are closed solids (or hold no faces).
pub fn closed_tree(m3: &Model, def: &Def, depth: u32) -> bool {
    let def = &*shown(def);
    depth < 32
        && (def.faces.is_empty() || solid_info(def).closed)
        && def.insts.values().all(|s| m3.def(&s.def).is_none_or(|sub| closed_tree(m3, sub, depth.saturating_add(1))))
}

/// What happens to a selected solid, mesh or face sheet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Keep,
    Drop,
    Cut,
    Clip,
    Sheet,
    None,
    Locked,
}
/// One job of [`plan_3d`].
#[derive(Clone, Debug)]
pub struct Job {
    pub iid: f64,
    pub act: Act,
    /// the cut of a face sheet's faces (act `Sheet` / `Keep` / `Drop` of a sheet)
    pub r: Option<Cut>,
    pub soft: Vec<SoftEdge>,
    pub name: String,
    pub tris: Vec<[P3; 3]>,
    pub mesh: bool,
}
/// What [`plan_3d`] answers: the jobs and the boundary's ring in metres.
#[derive(Clone, Debug)]
pub struct Plan3d {
    pub jobs: Vec<Job>,
    pub ring: Vec<V3>,
}

/// `plan3d(c, iids, B, d, keep)`: Err when the boundary is seen edge-on along `d` (`bcut.3d.edgeon`). `k` is metres per drawing unit
/// (`m3.k`); `is_locked(iid)` says a placement is locked (the Rust model keeps no such flag).
pub fn plan_3d(
    m3: &Model,
    k: f64,
    iids: &[f64],
    b: &Boundary,
    d: V3,
    keep: &str,
    is_locked: &dyn Fn(f64) -> bool,
) -> Result<Plan3d, &'static str> {
    let ring: Vec<V3> = ring_of(b, 96.0).iter().map(|p| [p.x * k, p.y * k, 0.0]).collect();
    if across_view(&ring, d).is_none() {
        return Err("edgeon");
    }
    let mut jobs = Vec::new();
    let blank =
        |iid: f64, act: Act, name: &str| Job { iid, act, r: None, soft: Vec::new(), name: name.to_string(), tris: Vec::new(), mesh: false };
    for &iid in iids {
        let Some(inst) = m3.root().and_then(|r| r.insts.get(iid)) else { continue };
        let Some(def0) = m3.def(&inst.def) else { continue };
        let def = &*shown(def0);
        if is_locked(iid) {
            jobs.push(blank(iid, Act::Locked, ""));
            continue;
        }
        let closed = if !def.insts.is_empty() { true } else { !def.faces.is_empty() && solid_info(def).closed };
        let mesh = def0.kind == "mesh" && !def.faces.is_empty();
        let tris = if def0.mesh.is_some() { mesh_triangles(def0, &inst.m) } else { solid_triangles(m3, iid) };
        if tris.is_empty() {
            jobs.push(blank(iid, Act::None, ""));
            continue;
        }
        let open = if !def.insts.is_empty() { !closed_tree(m3, def, 0) } else { !closed };
        if !mesh && open {
            let (faces, soft) = sheet_faces(m3, iid).unwrap_or_default();
            let r = cut_faces(&faces, &ring, d, keep);
            let act = if r.faces.is_empty() {
                Act::Drop
            } else if r.clipped > 0 || r.removed > 0 {
                Act::Sheet
            } else {
                Act::Keep
            };
            jobs.push(Job { iid, act, r: Some(r), soft, name: def0.name.clone(), tris: Vec::new(), mesh: false });
            continue;
        }
        let rel = prism_relation(&tris, &ring, d);
        let act = if rel != "cross" {
            if rel == keep { Act::Keep } else { Act::Drop }
        } else if closed {
            Act::Cut
        } else {
            Act::Clip
        };
        jobs.push(Job { iid, act, r: None, soft: Vec::new(), name: def0.name.clone(), tris, mesh });
    }
    Ok(Plan3d { jobs, ring })
}

fn poly_of(f: &Face) -> PolyIn {
    PolyIn { loops: f.loops.clone(), color: f.color.as_ref().and_then(Value::as_str).filter(|c| !c.is_empty()).map(str::to_string) }
}
fn grid_key(p: &V3) -> [f64; 3] {
    [js::round(p[0] * 1e5) + 0.0, js::round(p[1] * 1e5) + 0.0, js::round(p[2] * 1e5) + 0.0]
}
fn pair_key(a: &V3, b: &V3) -> ([u64; 3], [u64; 3]) {
    let bits = |p: &V3| {
        let g = grid_key(p);
        [g[0].to_bits(), g[1].to_bits(), g[2].to_bits()]
    };
    let (x, y) = (bits(a), bits(b));
    if x <= y { (x, y) } else { (y, x) }
}
/// `placeSheet(M3, m, faces, name, soft)`: a face group of world faces placed in the model (inside `model.change`); edges that were
/// there keep their look. → the instance id
pub fn place_sheet(m: &mut Model, faces: &[Face], name: &str, soft: &[SoftEdge]) -> Option<f64> {
    let polys: Vec<PolyIn> = faces.iter().map(poly_of).collect();
    let id = mesh_def_in(m, &polys, Some(name), "group", &[]);
    let was: Vec<(PairKey, bool)> = soft.iter().map(|(a, b, s)| (pair_key(a, b), *s)).collect();
    if let Some(def) = m.def_mut(&id) {
        let ends: Vec<(f64, V3, V3)> = def
            .edges
            .iter()
            .map(|(k, e)| (k, def.verts.get(e.a).copied().unwrap_or([f64::NAN; 3]), def.verts.get(e.b).copied().unwrap_or([f64::NAN; 3])))
            .collect();
        for (k, a, b) in ends {
            // a Map keeps the last value for a key given twice
            let s = was.iter().rev().find(|(key, _)| *key == pair_key(&a, &b)).map(|(_, s)| *s);
            if let (Some(s), Some(e)) = (s, def.edges.get_mut(k)) {
                e.soft = s;
            }
        }
    }
    let root = m.root_mut()?;
    Some(place(root, &id, &ident()))
}

/// What `run_3d` did, as the command counts it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Count {
    pub solids: usize,
    pub mesh: usize,
    pub gone3d: usize,
    pub locked: usize,
    pub nothing: usize,
    pub sheets: usize,
    pub face_cut: usize,
    pub face_gone: usize,
    pub failed: Vec<String>,
}
/// How the caller's boolean (`cutSolid`) went.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cutted {
    Cut,
    Gone,
    Failed,
}

/// `replace(m, old, id, iid)`: the new instance takes the old one's own settings and the old one goes.
fn replace(m: &mut Model, old: &cc_m3d::def::Inst, id: f64, iid: f64) {
    if let Some(root) = m.root_mut() {
        if let Some(n) = root.insts.get_mut(id) {
            let (def, mx) = (n.def.clone(), n.m);
            *n = old.clone();
            n.def = def;
            n.m = mx;
        }
        root.insts.delete(iid);
    }
}
fn drop_inst(m3: &mut Model, iid: f64) {
    let _ = m3.change("BOUNDARYCUT", |m| {
        if let Some(r) = m.root_mut() {
            r.insts.delete(iid);
        }
        Ok(())
    });
}
/// `cutSolid(c, lib, ring, d, keep, iid, count)`: the boundary's prism through one solid (INTERSECT / SUBTRACT) → what became of
/// it. `volume` gets the new solid's volume added (`count.volume`); `tv` gives the catalog's words (the booleans' refusals are
/// told from the text they carry, as the JavaScript does). The new solid takes the old one's own settings.
pub fn cut_solid(
    m3: &mut Model,
    ring: &[V3],
    d: V3,
    keep: &str,
    iid: f64,
    volume: &mut f64,
    tv: &dyn Fn(&str, &[(&str, String)]) -> String,
) -> Cutted {
    use crate::cmd::solid3d::bool3d::boolean_solids_full;
    let Some(first) = ring.first().copied() else { return Cutted::Failed };
    let mut size = 0.0;
    let far = |p: P3, size: f64| js::max(size, js::hypot3(p[0] - first[0], p[1] - first[1], p[2] - first[2]));
    for p in ring {
        size = far(*p, size);
    }
    for t in solid_triangles(m3, iid) {
        for p in t {
            size = far(p, size);
        }
    }
    let Some(faces) = cc_cad_geom::boundarycut::prism_polys(ring, d, size * 2.0 + 0.01) else { return Cutted::Failed };
    let Some(old) = m3.root().and_then(|r| r.insts.get(iid)).cloned() else { return Cutted::Failed };
    let polys: Vec<PolyIn> = faces.into_iter().map(PolyIn::outline).collect();
    let made = m3.change("BOUNDARYCUT", |m| {
        let uname = m.unique_name("Cut");
        let def = mesh_def_in(m, &polys, Some(&uname), "group", &[]);
        let Some(root) = m.root_mut() else { return Err(cc_m3d::Error::Type) };
        Ok(place(root, &def, &ident()))
    });
    let Ok(prism) = made else { return Cutted::Failed };
    let r = if keep == "in" {
        boolean_solids_full(m3, "intersect", &[iid, prism], &[], tv)
    } else {
        boolean_solids_full(m3, "subtract", &[iid], &[prism], tv)
    };
    match r {
        Ok(r) => {
            let _ = m3.change("BOUNDARYCUT", |m| {
                if let Some(root) = m.root_mut()
                    && let Some(n) = root.insts.get_mut(r.iid)
                {
                    let (def, mx) = (n.def.clone(), n.m);
                    *n = old.clone();
                    n.def = def;
                    n.m = mx;
                }
                Ok(())
            });
            *volume += r.volume;
            Cutted::Cut
        }
        Err(msg) => {
            drop_inst(m3, prism);
            if msg == tv("cmd.bool.empty", &[]) || msg == tv("cmd.bool.empty.intersect", &[]) {
                drop_inst(m3, iid);
                return Cutted::Gone;
            }
            Cutted::Failed
        }
    }
}

/// `run3d(c, lib, plan, d, keep, count)`: the jobs carried out, each change one step of the model. `cut_solid(model, job)` is the caller's
/// boolean for an act `Cut` (`cutSolid`).
pub fn run_3d(m3: &mut Model, plan: &Plan3d, d: V3, keep: &str, count: &mut Count, cut_solid: &mut dyn FnMut(&mut Model, &Job) -> Cutted) {
    let clip = |m3: &mut Model, j: &Job, count: &mut Count| {
        let tris = clip_tris_by_prism(&j.tris, &plan.ring, d, keep);
        if tris.is_empty() {
            drop_inst(m3, j.iid);
            count.gone3d += 1;
            return;
        }
        let polys: Vec<PolyIn> = tris.iter().map(|t| PolyIn::outline(t.to_vec())).collect();
        let _ = m3.change("BOUNDARYCUT", |m| {
            let Some(old) = m.root().and_then(|r| r.insts.get(j.iid)).cloned() else { return Err(cc_m3d::Error::Type) };
            let uname = m.unique_name(&j.name);
            let tmp = mesh_def_in(m, &polys, Some(&uname), "group", &[]);
            let mesh = match m.def(&tmp) {
                Some(def) => cc_m3d::mesh_def::mesh_from_geometry(def, None)?.mesh,
                None => return Err(cc_m3d::Error::Type),
            };
            let md = m.new_mesh_def(mesh, Some(&j.name));
            m.defs.delete(&tmp);
            let id = match m.root_mut() {
                Some(root) => place(root, &md, &ident()),
                None => return Err(cc_m3d::Error::Type),
            };
            replace(m, &old, id, j.iid);
            Ok(())
        });
        count.mesh += 1;
    };
    for j in &plan.jobs {
        match j.act {
            Act::Keep => {}
            Act::Locked => count.locked += 1,
            Act::None => count.nothing += 1,
            Act::Drop => {
                drop_inst(m3, j.iid);
                count.gone3d += 1;
            }
            Act::Clip => clip(m3, j, count),
            Act::Sheet => {
                let Some(r) = &j.r else { continue };
                let _ = m3.change("BOUNDARYCUT", |m| {
                    let Some(old) = m.root().and_then(|r| r.insts.get(j.iid)).cloned() else { return Err(cc_m3d::Error::Type) };
                    let Some(id) = place_sheet(m, &r.faces, &j.name, &j.soft) else { return Err(cc_m3d::Error::Type) };
                    replace(m, &old, id, j.iid);
                    Ok(())
                });
                count.sheets += 1;
                count.face_cut += r.clipped;
                count.face_gone += r.removed;
            }
            Act::Cut => match cut_solid(m3, j) {
                Cutted::Cut => count.solids += 1,
                Cutted::Gone => count.gone3d += 1,
                Cutted::Failed if j.mesh => clip(m3, j, count),
                Cutted::Failed => count.failed.push(j.name.clone()),
            },
        }
    }
}
