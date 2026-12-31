//! kernel.js (0.17.0) — the bodies and faces of other part files, the named faces of the body as it stands, and the
//! pieces of the rebuild that read them (0.16 MW.1451 / MW.1508 / MW.1810):
//!
//! - `ctx.apart` / `ctx.refs` / `ctx.shown()` / `ctx.namesNow()` / `ctx.edgesNow()` ([`Ctx::shown_mesh`], [`Ctx::names_now`],
//!   [`Ctx::edges_now`]; the JS keeps them in the closure of `build`);
//! - `linkedBodies`, `linkedRefs`, `linkAt`, `placeLinks`, `curvedTarget`, `upToCurved`, `meshEdge3d`, `faceBodies`,
//!   `namesOfBody`, and part-refs.js `appendRefs` (the part of it the build needs: the reference bodies' faces and curves
//!   added to the built model).
//!
//! The records of faces and edges stay JSON here (as the JS objects are): `meshfaces::FaceRec` has no `linkedOpen`.
//!
//! Spec gap: placeLinks of a layout link moves sketches, planes, axes and points in the part itself (`PL.moveLayout(ctx.part,
//! ...)`); `Ctx::part` is shared, so the move is recorded in [`Ctx::layout_moves`] and `regenerate` builds the part
//! again with the moves applied (what the JS has done to its part by then), see [`crate::kernel::regenerate`].

use crate::import_place::{self as ip, Place};
use crate::kernel::{
    Cand, Ctx, FR, H, Out, mesh_and_tools, resolve_plane, surf_cone, surf_cylinder, surf_other, surf_plane, surf_sphere, surf_torus, tk,
};
use crate::meshfaces as mf;
use crate::part_free::FREE_TYPES;
use crate::part_place::{self as pp, Built};
use crate::vec::{self as v, V3};
use crate::{js, jv};
use cc_manifold::Manifold;
use serde_json::Value;
use std::collections::HashMap;

/// A solid of a linked body: no later step joins or cuts it (`ctx.apart` entries `{ m, oid, surfs, faceHint, body }`).
#[derive(Clone)]
pub struct Apart {
    pub m: H,
    pub oid: i32,
    pub surfs: Value,
    pub face_hint: usize,
    pub body: String,
}

/// What `ctx.namesNow()` returns: the mesh of the body as it stands (every triangle's `triFace`) with its named faces and edges.
pub struct NamesNow {
    pub mesh: crate::faces::Mesh,
    pub faces: Vec<Value>,
    pub edges: Vec<Value>,
}

fn p3(x: Option<&Value>) -> V3 {
    let a = jv::arr(x);
    let g = |i: usize| jv::as_num(a.get(i)).unwrap_or(f64::NAN);
    [g(0), g(1), g(2)]
}

/// `sideBySide(list)` of kernel.js: several solids as one mesh for reading only, each keeping its runs and face numbers (not
/// `Manifold.compose`, which drops triangles where two solids lie on each other).
pub fn side_by_side_mesh(list: &[&Manifold]) -> Option<cc_manifold::Mesh> {
    let meshes: Vec<cc_manifold::Mesh> = list.iter().map(|m| m.get_mesh()).collect();
    let np = meshes.first()?.num_prop;
    let npu = usize::try_from(np).unwrap_or(3).max(1);
    let mut out = cc_manifold::Mesh::new(np, Vec::new(), Vec::new());
    for g in &meshes {
        let v0 = u32::try_from(out.vert_properties.len() / npu).unwrap_or(0);
        let t0 = u32::try_from(out.tri_verts.len()).unwrap_or(0);
        out.vert_properties.extend_from_slice(&g.vert_properties);
        out.tri_verts.extend(g.tri_verts.iter().map(|x| x + v0));
        for i in 0..g.tri_verts.len() / 3 {
            out.face_id.push(g.face_id.get(i).copied().unwrap_or(0));
        }
        for r in 0..g.run_original_id.len() {
            out.run_index.push(g.run_index.get(r).copied().unwrap_or(0) + t0);
            out.run_original_id.push(g.run_original_id[r]);
        }
    }
    out.run_index.push(u32::try_from(out.tri_verts.len()).unwrap_or(0));
    Some(out)
}

impl Ctx<'_> {
    /// `ctx.hasBody()`.
    pub fn has_body(&self) -> bool {
        self.body.is_some()
    }

    /// `ctx.shown()`'s mesh: the body, or the body and the linked bodies side by side.
    pub fn shown_mesh(&self) -> Option<cc_manifold::Mesh> {
        if self.apart.is_empty() {
            return self.body.as_ref().map(|b| b.get_mesh());
        }
        let mut list: Vec<&Manifold> = Vec::new();
        if let Some(b) = self.body.as_ref() {
            list.push(b.as_ref());
        }
        list.extend(self.apart.iter().map(|x| x.m.as_ref()));
        side_by_side_mesh(&list)
    }

    /// `ctx.shown().boundingBox()`.
    pub fn shown_box(&self) -> Option<(V3, V3)> {
        let mut boxes: Vec<(V3, V3)> = Vec::new();
        if let Some(b) = self.body.as_ref() {
            boxes.push(b.bounding_box());
        }
        boxes.extend(self.apart.iter().map(|x| x.m.bounding_box()));
        if boxes.is_empty() {
            return None;
        }
        if self.apart.is_empty() {
            return boxes.first().copied();
        }
        let min = [0, 1, 2].map(|k| boxes.iter().fold(f64::INFINITY, |m, b| js::min(m, b.0[k])));
        let max = [0, 1, 2].map(|k| boxes.iter().fold(f64::NEG_INFINITY, |m, b| js::max(m, b.1[k])));
        Some((min, max))
    }

    /// `ctx.shown().decompose().length`.
    pub fn shown_pieces(&self) -> usize {
        let mut n = 0;
        if let Some(b) = self.body.as_ref() {
            n += b.decompose().len();
        }
        n + self.apart.iter().map(|x| x.m.decompose().len()).sum::<usize>()
    }

    /// `ctx.namesNow()`: the named faces and edges of the body as it stands (an extrude up to the next face, or up to a
    /// vertex of an edge, reads them) with the reference bodies of linked faces and curves added; None with nothing built.
    pub fn names_now(&self) -> Option<NamesNow> {
        let gm = self.shown_mesh();
        if gm.is_none() && self.refs.is_empty() {
            return None;
        }
        let mut model = Model::default();
        if let Some(gm) = &gm {
            let (m, nf) = names_of_body(self, gm);
            let nj = nf.to_json();
            model.has_mesh = true;
            model.positions = m.positions;
            model.indices = m.indices;
            model.tri_face = nf.tri_face.clone();
            model.faces = jv::arr(nj.get("faces")).to_vec();
            model.edges = jv::arr(nj.get("edges")).to_vec();
        }
        if !self.refs.is_empty() {
            model = append_refs(&model, &self.refs).ok()?;
        }
        let mesh = crate::faces::Mesh { positions: model.positions, indices: model.indices, tri_face: Some(model.tri_face) };
        Some(NamesNow { mesh, faces: model.faces, edges: model.edges })
    }

    /// `ctx.edgesNow()`.
    pub fn edges_now(&self) -> Option<Vec<Value>> {
        self.names_now().map(|n| n.edges)
    }
}

/// `namesOfBody(gm, mesh, toolSurfs, faceHints, segments, styleOf, order)`: the named faces and edges of a manifold mesh, each
/// triangle matched to a surface of the tool that made it. → the mesh as meshfaces reads it and its names.
pub fn names_of_body(ctx: &Ctx, gm: &cc_manifold::Mesh) -> (crate::faces::Mesh, mf::Named) {
    let (m, tri_tool, lists, _) = mesh_and_tools(gm, &ctx.tool_surfs);
    let ord = crate::lineage::order_of(ctx.part);
    let tri_hint = crate::kernel::face_hints_of(gm, &ctx.face_hints);
    let named = mf::named_faces_hinted(&m, &tri_tool, &lists, ctx.resolution_or64(), Some(&ord), tri_hint.as_deref());
    (m, named)
}

// ---------------------------------------------------------------- part-refs.js appendRefs

/// A built model as `appendRefs` takes and gives it: `{ mesh, faces, edges, faceBody, bodies }`.
#[derive(Clone, Debug, Default)]
pub struct Model {
    /// `mesh` was there (a part with nothing but a reference body has none).
    pub has_mesh: bool,
    pub positions: Vec<f64>,
    pub indices: Vec<u32>,
    pub tri_face: Vec<i32>,
    pub tri_feature: Vec<i32>,
    pub feat_ids: Vec<String>,
    pub tri_style: Option<Vec<i32>>,
    pub edge_segs: Vec<f64>,
    pub seg_edge: Vec<usize>,
    /// Whether `mesh.edgeSegs` / `mesh.segEdge` were there.
    pub has_segs: bool,
    pub faces: Vec<Value>,
    pub edges: Vec<Value>,
    pub face_body: Option<Vec<Value>>,
    pub bodies: Vec<Value>,
}

fn poly_length(pts: &[V3]) -> f64 {
    let mut s = 0.0;
    for i in 1..pts.len() {
        s += v::len(v::sub(pts[i], pts[i - 1]));
    }
    s
}

/// `faceRecordOf(id, f, mesh)`: a face of a reference body as a face record of a build.
fn face_record_of(id: &str, f: &Value, positions: &[f64], indices: &[u32]) -> Value {
    let vertex = |i: u32| -> V3 {
        let b = (i as usize) * 3;
        [
            positions.get(b).copied().unwrap_or(f64::NAN),
            positions.get(b + 1).copied().unwrap_or(f64::NAN),
            positions.get(b + 2).copied().unwrap_or(f64::NAN),
        ]
    };
    let (mut area, mut at, mut n) = (0.0, [0.0; 3], [0.0; 3]);
    for t in indices.chunks_exact(3) {
        let (a, b, c) = (vertex(t[0]), vertex(t[1]), vertex(t[2]));
        let x = v::cross(v::sub(b, a), v::sub(c, a));
        let s = v::len(x) / 2.0;
        area += s;
        n = v::add(n, x);
        at = v::add(at, v::mul(v::add(v::add(a, b), c), s / 3.0));
    }
    at = if area > 0.0 { v::mul(at, 1.0 / area) } else { vertex(0) };
    let s = f.get("s").filter(|s| jv::truthy(Some(s)));
    let sty = s.map(|s| jv::s(s, "type")).unwrap_or("");
    let nn = js::string_of(f.get("n"));
    let name = if sty == "plane" { format!("{id}.flat:{nn}") } else { format!("{id}.surf:{nn}") };
    let ty = if s.is_none() || FREE_TYPES.contains(&sty) { "other" } else { sty };
    let mut rec = jv::obj(vec![
        ("name", name.into()),
        ("type", ty.into()),
        ("area", jv::num(area)),
        ("at", jv::pt3(at)),
        ("linkedOpen", true.into()),
    ]);
    let Some(s) = s else { return rec };
    match sty {
        "plane" => {
            let sn = p3(s.get("n"));
            jv::set(&mut rec, "n", jv::pt3(v::mul(sn, if v::dot(n, sn) < 0.0 { -1.0 } else { 1.0 })));
            jv::set(&mut rec, "o", jv::pt3(p3(s.get("o"))));
        }
        "cylinder" => {
            jv::set(&mut rec, "axis", jv::obj(vec![("o", jv::pt3(p3(s.get("o")))), ("d", jv::pt3(p3(s.get("d"))))]));
            jv::set(&mut rec, "r", s.get("r").cloned().unwrap_or(Value::Null));
        }
        "cone" => {
            jv::set(&mut rec, "axis", jv::obj(vec![("o", jv::pt3(p3(s.get("o")))), ("d", jv::pt3(p3(s.get("d"))))]));
            jv::set(
                &mut rec,
                "surf",
                jv::obj(vec![
                    ("type", "cone".into()),
                    ("o", jv::pt3(p3(s.get("o")))),
                    ("d", jv::pt3(p3(s.get("d")))),
                    ("r0", jv::num(0.0)),
                    ("k", s.get("k").cloned().unwrap_or(Value::Null)),
                ]),
            );
        }
        _ => {
            if jv::truthy(s.get("d")) && !FREE_TYPES.contains(&sty) {
                jv::set(&mut rec, "axis", jv::obj(vec![("o", jv::pt3(p3(s.get("c")))), ("d", jv::pt3(p3(s.get("d"))))]));
            }
            jv::set(&mut rec, "surf", s.clone());
        }
    }
    rec
}

/// `appendRefs(model, steps)`: the built part with the faces and curves of the reference bodies added. Nothing given is changed.
pub fn append_refs(model: &Model, steps: &[Value]) -> Result<Model, crate::mesh_import::MeshError> {
    let nt0 = model.indices.len() / 3;
    let mut out = model.clone();
    if out.tri_face.len() != nt0 {
        out.tri_face = vec![-1; nt0];
    }
    if out.tri_feature.len() != nt0 {
        out.tri_feature = vec![-1; nt0];
    }
    let mut face_body: Vec<Value> = model.face_body.clone().unwrap_or_else(|| vec![Value::Null; model.faces.len()]);
    let mut segs = if model.has_segs { model.edge_segs.clone() } else { Vec::new() };
    let mut seg_edge = if model.has_segs { model.seg_edge.clone() } else { Vec::new() };
    for f in steps {
        let id = js::string_of(f.get("id"));
        let body = crate::bodies_rows::solid_id(f, 0);
        out.feat_ids.push(id.clone());
        let k = i32::try_from(out.feat_ids.len() - 1).unwrap_or(-1);
        let lref = f.get("lref").unwrap_or(&Value::Null);
        let mut names: HashMap<String, String> = HashMap::new();
        for face in jv::arr(lref.get("faces")) {
            let m = crate::mesh_import::decode_mesh(face.get("mesh").unwrap_or(&Value::Null))?;
            let v0 = u32::try_from(out.positions.len() / 3).unwrap_or(0);
            let fi = i32::try_from(out.faces.len()).unwrap_or(-1);
            out.positions.extend_from_slice(&m.positions);
            out.indices.extend(m.indices.iter().map(|x| x + v0));
            for _ in 0..m.indices.len() / 3 {
                out.tri_face.push(fi);
                out.tri_feature.push(k);
            }
            let rec = face_record_of(&id, face, &m.positions, &m.indices);
            names.insert(js::string_of(face.get("n")), js::string_of(rec.get("name")));
            out.faces.push(rec);
            face_body.push(body.clone().into());
        }
        for c in jv::arr(lref.get("curves")) {
            let own = c.get("of").is_none() || c["of"].is_null();
            let pair: [Option<String>; 2] = if own {
                let nm = format!("{id}.curve:{}", js::string_of(c.get("n")));
                [Some(nm.clone()), Some(nm)]
            } else {
                [
                    names.get(&js::string_of(c.get("of"))).cloned(),
                    Some(format!("{id}.loop{}:{}", js::string_of(c.get("of")), js::string_of(c.get("tag")))),
                ]
            };
            // `[...names].sort()`: undefined sorts last
            let mut sorted: Vec<Option<String>> = pair.to_vec();
            sorted.sort_by(|a, b| match (a, b) {
                (Some(a), Some(b)) => a.encode_utf16().cmp(b.encode_utf16()),
                (Some(_), None) => std::cmp::Ordering::Less,
                (None, Some(_)) => std::cmp::Ordering::Greater,
                (None, None) => std::cmp::Ordering::Equal,
            });
            let i = out.edges.len();
            let pts: Vec<V3> = jv::arr(c.get("pts")).iter().map(|p| p3(Some(p))).collect();
            let fj: Vec<Value> = sorted.iter().map(|x| x.clone().map_or(Value::Null, Value::from)).collect();
            let key = sorted.iter().map(|x| x.clone().unwrap_or_default()).collect::<Vec<_>>().join("|");
            let ty = js::str_of(c.get("type"));
            let mut e = jv::obj(vec![
                ("faces", Value::Array(fj)),
                ("key", key.into()),
                ("at", jv::pt3(p3(c.get("at")))),
                ("a", jv::pt3(p3(c.get("a")))),
                ("b", jv::pt3(p3(c.get("b")))),
                ("len", jv::num(poly_length(&pts))),
                ("type", c.get("type").cloned().unwrap_or(Value::Null)),
            ]);
            if let Some(ci) = c.get("circ").filter(|x| jv::truthy(Some(x))) {
                jv::set(&mut e, "circ", ci.clone());
            }
            if ty == "curve" {
                jv::set(&mut e, "pts", Value::Array(pts.iter().map(|p| jv::pt3(*p)).collect()));
            }
            jv::set(&mut e, "linkedOpen", true.into());
            out.edges.push(e);
            for kk in 1..pts.len() {
                segs.extend_from_slice(&pts[kk - 1]);
                segs.extend_from_slice(&pts[kk]);
                seg_edge.push(i);
            }
        }
        out.bodies.push(jv::obj(vec![("id", body.into()), ("volume", jv::num(0.0)), ("colour", Value::Null)]));
    }
    out.has_mesh = true;
    out.has_segs = true;
    out.edge_segs = segs;
    out.seg_edge = seg_edge;
    out.face_body = Some(face_body);
    if let Some(ts) = model.tri_style.as_ref() {
        let nt = out.indices.len() / 3;
        out.tri_style = Some((0..nt).map(|t| if t < ts.len() { ts[t] } else { -1 }).collect());
    }
    Ok(out)
}

// ---------------------------------------------------------------- places

/// `linkAt(place, ctx)`: where a link's place puts it now → (place, lost). A point or plane that cannot be found leaves it where it was
/// last built (`place.built`, here `built`: what the exact builder, or `placeLinks` of this build, already worked out).
pub fn link_at(place: &Value, ctx: &Ctx, built: Option<(Place, bool)>) -> (Place, bool) {
    if !jv::truthy(place.get("onto")) {
        return (pp::basic_place(Some(place)), false);
    }
    let onto = &place["onto"];
    let got: Result<Built, String> = (|| {
        let mut b = Built::default();
        if let Some(pl) = onto.get("plane").filter(|x| jv::truthy(Some(x))) {
            let fr = resolve_plane(pl, ctx)?;
            b.plane = Some((fr.o, fr.n));
        }
        if let Some(pt) = onto.get("point").filter(|x| jv::truthy(Some(x))) {
            b.point = Some(crate::kernel::resolve_point(pt, ctx)?);
        }
        Ok(b)
    })();
    match got {
        Ok(b) => (pp::place_from(Some(place), &b), false),
        Err(_) => {
            let built = built.or_else(|| {
                let b = place.get("built").filter(|x| jv::truthy(Some(x)))?;
                Some((Place::from_json(b)?, jv::truthy(place.get("builtLost"))))
            });
            match built {
                Some(b) => b,
                None => (pp::last_of(Some(place)), true),
            }
        }
    }
}

/// `placeLinks(f, ctx)`: before a step of a link with a point or plane is built, its place is worked out (`ctx.placed` reports it) and the
/// linked sketches, planes, axes and points are moved there, once per link. → words when the point or plane is lost, else None.
pub fn place_links(f: &Value, ctx: &mut Ctx) -> Option<String> {
    let lost_words = || tk("mw1810.lost");
    let id = js::string_of(f.get("id"));
    let place = f.get("partLink").and_then(|p| p.get("place"));
    if jv::is_str(f.get("type"), "import")
        && (jv::truthy(f.get("lk")) || jv::truthy(f.get("lref")))
        && place.is_some_and(|p| jv::truthy(p.get("onto")))
        && let Some(place) = place
    {
        let built = ctx.built_places.get(&id).copied();
        let got = link_at(place, ctx, built);
        ctx.placed.set(&id, jv::obj(vec![("last", got.0.to_json()), ("lost", got.1.into())]));
        ctx.built_places.insert(id, got);
        return if got.1 { Some(lost_words()) } else { None };
    }
    let linked = f.get("linked").filter(|l| jv::truthy(Some(l)))?;
    let lid = js::string_of(Some(linked));
    let link = jv::arr(ctx.part.get("layoutLinks")).iter().find(|l| jv::is_str(l.get("id"), &lid))?;
    let lplace = link.get("partLink").and_then(|p| p.get("place")).filter(|p| jv::truthy(p.get("onto")))?;
    if let Some(p) = ctx.placed.get(&lid) {
        return if jv::truthy(p.get("lost")) { Some(lost_words()) } else { None };
    }
    let got = link_at(lplace, ctx, None);
    let was = pp::last_of(Some(lplace));
    if !got.1 && !pp::same_place(Some(&got.0), Some(&was)) {
        ctx.layout_moves.push((lid.clone(), pp::between(Some(&was), &got.0)));
    }
    let last = if got.1 { was } else { got.0 };
    ctx.placed.set(&lid, jv::obj(vec![("last", last.to_json()), ("lost", got.1.into())]));
    if got.1 { Some(lost_words()) } else { None }
}

// ---------------------------------------------------------------- linked bodies

/// `solidsOf(f, src, vp, ctx, op)`: the solids of the file as bodies (regen.bodies): id, name, colour, volume as imported, box.
pub fn solids_of(f: &Value, indices: &[u32], vp: &[f32], ctx: &Ctx, op: &str) -> Vec<Value> {
    let mut solids: Vec<Value> = Vec::new();
    let sols = jv::arr(f.get("solids"));
    if op != "add" || sols.is_empty() {
        return solids;
    }
    let file_colours = ctx.part.get("fileColours") != Some(&Value::Bool(false));
    let g = |i: usize| f64::from(vp.get(i).copied().unwrap_or(f32::NAN));
    let ix = |i: usize| (indices.get(i).copied().unwrap_or(0) as usize) * 3;
    let mut ti = 0usize;
    for (k, sd) in sols.iter().enumerate() {
        let tris = jv::as_num(sd.get("tris")).unwrap_or(0.0).max(0.0) as usize;
        let o = ix(ti * 3);
        let mut vol = 0.0;
        for e in ti..ti + tris {
            let (a, b, c) = (ix(e * 3), ix(e * 3 + 1), ix(e * 3 + 2));
            let (ax, ay, az) = (g(a) - g(o), g(a + 1) - g(o + 1), g(a + 2) - g(o + 2));
            let (bx, by, bz) = (g(b) - g(o), g(b + 1) - g(o + 1), g(b + 2) - g(o + 2));
            let (cx, cy, cz) = (g(c) - g(o), g(c + 1) - g(o + 1), g(c + 2) - g(o + 2));
            vol += (ax * (by * cz - bz * cy) - ay * (bx * cz - bz * cx) + az * (bx * cy - by * cx)) / 6.0;
        }
        let mut bx = [f64::INFINITY, f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
        for e in ti * 3..(ti + tris) * 3 {
            for c in 0..3 {
                let vv = g(ix(e) + c);
                if vv < bx[c] {
                    bx[c] = vv;
                }
                if vv > bx[c + 3] {
                    bx[c + 3] = vv;
                }
            }
        }
        ti += tris;
        let colour =
            if file_colours { sd.get("colour").filter(|c| jv::truthy(Some(c))).cloned().unwrap_or(Value::Null) } else { Value::Null };
        solids.push(jv::obj(vec![
            ("id", crate::bodies_rows::solid_id(f, k).into()),
            ("name", sd.get("name").filter(|n| jv::truthy(Some(n))).cloned().unwrap_or_else(|| "".into())),
            ("colour", colour),
            ("volume", jv::num(vol.abs())),
            ("box", jv::nums(&bx)),
        ]));
    }
    solids
}

fn g3(q: &Value, k: &str) -> V3 {
    p3(q.get(k))
}

/// `linkedBodies(f, ctx)` (0.16 MW.1451): the bodies linked from another part file. Each is a solid of its own that no later step joins or
/// cuts (it goes to `ctx.apart`, not to the body). Its faces are named from the step's stored numbers (`f7.flat:<n>`, `f7.surf:<n>`).
pub fn linked_bodies(f: &Value, ctx: &mut Ctx) -> FR<Out> {
    let mut src = crate::mesh_import::mesh_of(f.get("mesh").unwrap_or(&Value::Null)).map_err(|_| tk("kernel.mesh.import_bad"))?;
    let id = js::string_of(f.get("id"));
    // MW.1810: the kept mesh is the other file's own; the place moves it as the step is built. Surface and body numbers stay.
    let at = f.get("partLink").and_then(|p| p.get("place")).filter(|p| jv::truthy(Some(p))).map(|pl| {
        let built = ctx.built_places.get(&id).copied();
        link_at(pl, ctx, built).0
    });
    let mut flats: Vec<(V3, V3)> = src.planes.iter().map(|p| (p.n, p.o)).collect();
    if let Some(at) = at.filter(|a| !ip::is_zero(Some(a))) {
        let mut p32: Vec<f32> = src.positions.iter().map(|x| *x as f32).collect();
        ip::move_positions(&mut p32, Some(&at));
        src.positions = p32.iter().map(|x| f64::from(*x)).collect();
        if let Some((surfs, _)) = src.round.as_mut() {
            for q in surfs.iter_mut() {
                *q = pp::move_surface(q, &at);
            }
        }
        flats = flats.iter().map(|(n, o)| (ip::direction(Some(&at), *n), ip::point(Some(&at), *o))).collect();
    }
    let c = src.round.as_ref().map_or(0, |(s, _)| s.len());
    let k_planes = flats.len();
    let lk = f.get("lk").unwrap_or(&Value::Null);
    let keys = jv::arr(lk.get("keys"));
    let mut surfs: Vec<Value> = Vec::new();
    let mut cands: Vec<Cand> = Vec::new();
    if let Some((rs, _)) = src.round.as_ref() {
        for (j, q) in rs.iter().enumerate() {
            let n = js::string_of(keys.get(j));
            let ty = jv::s(q, "type");
            if ty == "plane" {
                let (qn, qo) = (g3(q, "n"), g3(q, "o"));
                let mut s = surf_plane(&format!("{id}.flat:{n}"), qn, qo);
                jv::set(&mut s, "noSpread", true.into());
                surfs.push(s);
                cands.push(Cand { face: "flat".into(), entity: Some(n), frame: v::frame_for(qn, qo) });
                continue;
            }
            let nm = format!("{id}.surf:{n}");
            if FREE_TYPES.contains(&ty) {
                let mut s = surf_other(&nm);
                jv::set(&mut s, "free", q.clone());
                jv::set(&mut s, "noSpread", true.into());
                surfs.push(s);
                continue;
            }
            let mut sf = match ty {
                "cylinder" => surf_cylinder(&nm, g3(q, "o"), g3(q, "d"), jv::n(q, "r")),
                "cone" => surf_cone(&nm, g3(q, "o"), g3(q, "d"), jv::n(q, "k")),
                "sphere" => surf_sphere(&nm, g3(q, "c"), jv::n(q, "r")),
                _ => surf_torus(&nm, g3(q, "c"), g3(q, "d"), jv::n(q, "R"), jv::n(q, "r")),
            };
            jv::set(&mut sf, "noSpread", true.into());
            surfs.push(sf);
        }
    }
    // a body that was triangles already has no surfaces: its flat faces are named as found (these numbers may move on an Update)
    for (k, (pn, po)) in flats.iter().enumerate() {
        let mut s = surf_plane(&format!("{id}.flat:{}", 1_000_000_000 + k), *pn, *po);
        jv::set(&mut s, "noSpread", true.into());
        surfs.push(s);
    }
    ctx.candidates.set(&id, cands);
    let surfs_v = Value::Array(surfs);
    let mut apart: Vec<Apart> = Vec::new();
    let mut ti = 0usize;
    let ids = jv::arr(lk.get("ids"));
    for (k, sd) in jv::arr(f.get("solids")).iter().enumerate() {
        let n_tris = jv::as_num(sd.get("tris")).unwrap_or(0.0).max(0.0) as usize;
        let mut at_map: HashMap<u32, u32> = HashMap::new();
        let mut pos: Vec<f32> = Vec::new();
        let mut tris: Vec<u32> = Vec::with_capacity(n_tris * 3);
        let mut fid: Vec<u32> = Vec::with_capacity(n_tris);
        for _ in 0..n_tris {
            for cc in 0..3 {
                let vtx = src.indices.get(ti * 3 + cc).copied().unwrap_or(0);
                let n = *at_map.entry(vtx).or_insert_with(|| {
                    let n = u32::try_from(pos.len() / 3).unwrap_or(0);
                    for kk in 0..3 {
                        pos.push(src.positions.get(vtx as usize * 3 + kk).copied().unwrap_or(f64::NAN) as f32);
                    }
                    n
                });
                tris.push(n);
            }
            let j = src.round.as_ref().and_then(|(_, ts)| ts.get(ti)).copied().unwrap_or(-1);
            let tp = src.tri_plane.get(ti).copied().unwrap_or(-1);
            fid.push(if j >= 0 { j as u32 } else { (c + if tp >= 0 { tp as usize } else { k_planes + ti }) as u32 });
            ti += 1;
        }
        let mut mesh = cc_manifold::Mesh::new(3, pos, tris);
        mesh.face_id = fid;
        mesh.run_index = vec![0, u32::try_from(n_tris * 3).unwrap_or(0)];
        let m = match Manifold::from_mesh(&mesh) {
            Ok(m) => ctx.t(m),
            Err(_) => return Err(tk("kernel.mesh.import_not_solid")),
        };
        if m.status() != cc_manifold::Status::NoError || m.is_empty() {
            return Err(tk("kernel.mesh.import_not_solid"));
        }
        let oid = m.get_mesh().run_original_id.first().map_or(-1, |&x| x.cast_signed());
        let body = crate::bodies_rows::solid_id(f, jv::as_num(ids.get(k)).unwrap_or(0.0).max(0.0) as usize);
        apart.push(Apart { m, oid, surfs: surfs_v.clone(), face_hint: c + k_planes, body });
    }
    let vp: Vec<f32> = src.positions.iter().map(|x| *x as f32).collect();
    let mut solids = solids_of(f, &src.indices, &vp, ctx, "add");
    for (s, a) in solids.iter_mut().zip(apart.iter()) {
        jv::set(s, "id", a.body.clone().into());
    }
    Ok(Out { solids: Some(Value::Array(solids)), apart, ..Out::default() })
}

/// `linkedRefs(f, ctx)` (0.16 MW.1508): a reference body of linked faces and curves is not a solid: it is added to the named faces and
/// edges and to the built mesh (`appendRefs`). Its flat faces can take a sketch.
pub fn linked_refs(f: &Value, ctx: &mut Ctx) -> FR<Out> {
    let id = js::string_of(f.get("id"));
    let mut f = f.clone();
    let place = f.get("partLink").and_then(|p| p.get("place")).filter(|p| jv::truthy(Some(p))).cloned();
    if let Some(pl) = place {
        let built = ctx.built_places.get(&id).copied();
        let at = link_at(&pl, ctx, built).0;
        let moved = pp::move_lref(f.get("lref").unwrap_or(&Value::Null), &at).map_err(|_| tk("kernel.mesh.import_bad"))?;
        jv::set(&mut f, "lref", moved);
    }
    let mut cands: Vec<Cand> = Vec::new();
    for face in jv::arr(f["lref"].get("faces")) {
        if let Some(s) = face.get("s").filter(|s| jv::is_str(s.get("type"), "plane")) {
            cands.push(Cand {
                face: "flat".into(),
                entity: Some(js::string_of(face.get("n"))),
                frame: v::frame_for(g3(s, "n"), g3(s, "o")),
            });
        }
    }
    ctx.candidates.set(&id, cands);
    ctx.refs.push(f.clone());
    let lost = jv::arr(f["lref"].get("lost"));
    if lost.is_empty() {
        return Ok(Out::default());
    }
    let names = lost.iter().map(|x| js::string_of(Some(x))).collect::<Vec<_>>().join(", ");
    Ok(Out { warning: Some(crate::i18n::t("mw1508.lost", &[("names", crate::i18n::F::S(names))])), ..Out::default() })
}

// ---------------------------------------------------------------- curved targets

/// The triangles of a curved face of a linked body named as an extrude's Up to face (`curvedTarget`).
pub struct CurvedTarget {
    pub tris: Vec<[V3; 3]>,
    pub points: Vec<V3>,
}

/// `curvedTarget(ref, ctx)` (0.16 MW.1508): the triangles of a curved face of a linked body, or None (a flat face or another step's: the
/// usual plane rule).
pub fn curved_target(r: Option<&Value>, ctx: &Ctx) -> FR<Option<CurvedTarget>> {
    let Some(r) = r.filter(|r| jv::is_str(r.get("kind"), "face") && jv::is_str(r.get("face"), "named")) else { return Ok(None) };
    let owner = ctx.features().iter().find(|g| jv::strict_eq(g.get("id"), r.get("feature")));
    let Some(owner) = owner.filter(|o| jv::is_str(o.get("type"), "import") && (jv::truthy(o.get("lk")) || jv::truthy(o.get("lref"))))
    else {
        return Ok(None);
    };
    let Some(names) = ctx.names_now() else {
        return Err(crate::i18n::t("model.kernel.face_gone_from", &[("name", crate::i18n::F::S(js::str_of(owner.get("name"))))]));
    };
    let at = r.get("at").filter(|a| jv::truthy(Some(a))).map(|a| p3(Some(a)));
    let dist = |f: &Value| at.map_or(0.0, |a| v::len(v::sub(p3(f.get("at")), a)));
    let want = r.get("name");
    let mut best: Option<(usize, f64)> = None;
    for (i, f) in names.faces.iter().enumerate() {
        if !jv::strict_eq(f.get("name"), want) {
            continue;
        }
        let d = dist(f);
        // sort((a, b) => at(a) - at(b))[0]: the first of the smallest (a NaN compares as equal)
        if best.is_none_or(|(_, bd)| d < bd) {
            best = Some((i, d));
        }
    }
    let Some((fi, _)) = best else {
        return Err(crate::i18n::t("model.kernel.face_gone_from", &[("name", crate::i18n::F::S(js::str_of(owner.get("name"))))]));
    };
    if jv::is_str(names.faces[fi].get("type"), "plane") {
        return Ok(None);
    }
    let m = &names.mesh;
    let tf = m.tri_face.as_deref().unwrap_or(&[]);
    let pt = |vtx: u32| -> V3 {
        let b = vtx as usize * 3;
        [
            m.positions.get(b).copied().unwrap_or(f64::NAN),
            m.positions.get(b + 1).copied().unwrap_or(f64::NAN),
            m.positions.get(b + 2).copied().unwrap_or(f64::NAN),
        ]
    };
    let mut tris: Vec<[V3; 3]> = Vec::new();
    for (i, &t) in tf.iter().enumerate() {
        if usize::try_from(t).ok() == Some(fi) {
            let g = |k: usize| pt(m.indices.get(i * 3 + k).copied().unwrap_or(0));
            tris.push([g(0), g(1), g(2)]);
        }
    }
    if tris.is_empty() || tris.len() > 20000 {
        return Err(tk("mw1508.upto_large"));
    }
    let points = tris.iter().flatten().copied().collect();
    Ok(Some(CurvedTarget { tris, points }))
}

/// `upToCurved(ctx, tool, target, frame, u, w, h)`: the tool up to that face: the long prism less everything beyond the face, keeping what
/// still stands on the sketch.
pub fn up_to_curved(ctx: &mut Ctx, tool: &H, target: &CurvedTarget, frame: &v::Frame, u: V3, w: V3, h: f64) -> FR<H> {
    let reach = 4.0 * h + 10.0;
    let mut hulls: Vec<Manifold> = Vec::new();
    let mut kept: Vec<H> = Vec::new();
    for tri in &target.tris {
        let mut pts: Vec<[f64; 3]> = tri.to_vec();
        pts.extend(tri.iter().map(|p| v::add(*p, v::mul(w, reach))));
        let x = Manifold::hull_points(&pts);
        if !x.is_empty() && x.volume() > 1e-9 {
            hulls.push(x);
        }
    }
    for x in &hulls {
        kept.push(ctx.t(x.clone()));
    }
    if hulls.is_empty() {
        return Err(tk("mw1508.upto_misses"));
    }
    let beyond = ctx.t(Manifold::union(&hulls));
    let cut = ctx.t(tool.subtract(&beyond));
    let first = target.points.first().copied().unwrap_or([f64::NAN; 3]);
    let top = v::dot(v::sub(first, frame.o), u);
    let mut max = top;
    for p in &target.points {
        max = js::max(max, v::dot(v::sub(*p, frame.o), u));
    }
    let mut keep: Vec<H> = Vec::new();
    for piece in cut.decompose() {
        let piece = ctx.t(piece);
        let g = piece.get_mesh();
        let np = usize::try_from(g.num_prop).unwrap_or(3).max(1);
        let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
        let mut i = 0;
        while i + 2 < g.vert_properties.len() {
            let p = [f64::from(g.vert_properties[i]), f64::from(g.vert_properties[i + 1]), f64::from(g.vert_properties[i + 2])];
            let d = v::dot(v::sub(p, frame.o), u);
            lo = js::min(lo, d);
            hi = js::max(hi, d);
            i += np;
        }
        if lo > 1e-4 || !(piece.volume() > 1e-6) {
            continue;
        }
        if hi > max + 0.005 {
            return Err(tk("mw1508.upto_misses"));
        }
        keep.push(piece);
    }
    if keep.is_empty() {
        return Err(tk("mw1508.upto_misses"));
    }
    if keep.len() == 1 {
        return Ok(Rc::clone(&keep[0]));
    }
    let list: Vec<Manifold> = keep.iter().map(|k| k.as_ref().clone()).collect();
    Ok(ctx.t(Manifold::union(&list)))
}

use std::rc::Rc;

/// `meshEdge3d(ref, ctx)` (MW.1469): on the mesh kernel, the edge between the two named faces nearest the stored point.
pub fn mesh_edge3d(r: &Value, ctx: &Ctx) -> FR<Value> {
    let edges = if ctx.has_body() || !ctx.refs.is_empty() { ctx.edges_now() } else { None };
    let Some(edges) = edges else { return Err(tk("model.brep_design.edge_gone_no_body")) };
    let fa = jv::arr(r.get("faces"));
    let (a, b) = (fa.first(), fa.get(1));
    let at = p3(r.get("at"));
    let d = |e: &Value| v::len(v::sub(p3(e.get("at")), at));
    let mut hit: Option<&Value> = None;
    for e in &edges {
        let ef = jv::arr(e.get("faces"));
        let (e0, e1) = (ef.first(), ef.get(1));
        if !((jv::strict_eq(e0, a) && jv::strict_eq(e1, b)) || (jv::strict_eq(e0, b) && jv::strict_eq(e1, a))) {
            continue;
        }
        if hit.is_none_or(|h| d(e) < d(h)) {
            hit = Some(e);
        }
    }
    match hit {
        Some(e) => Ok(e.clone()),
        None => Err(crate::i18n::t(
            "model.brep_design.edge_gone",
            &[("a", crate::i18n::F::S(js::string_of(a))), ("b", crate::i18n::F::S(js::string_of(b)))],
        )),
    }
}

// ---------------------------------------------------------------- bodies of faces

/// `faceBodies(part, mesh, nFaces, apart, runs, ids, out)` (MW.1451): the body of every face, and the bodies themselves: the linked ones by
/// their runs, the part's own as separate shells. `out` gets `{ id, volume, colour }` for each.
pub fn face_bodies(
    part: &Value,
    model: &Model,
    n_faces: usize,
    apart: &[Apart],
    runs: &[u32],
    ids: &[u32],
    out: &mut Vec<Value>,
) -> Vec<Value> {
    let nt = model.indices.len() / 3;
    let mut tri_body: Vec<Option<String>> = vec![None; nt];
    let by_oid: HashMap<i32, &str> = apart.iter().map(|x| (x.oid, x.body.as_str())).collect();
    for r in 0..runs.len().saturating_sub(1) {
        let id = ids.get(r).map_or(-1, |&x| x.cast_signed());
        if let Some(body) = by_oid.get(&id) {
            for i in (runs[r] / 3) as usize..(runs[r + 1] / 3) as usize {
                if let Some(slot) = tri_body.get_mut(i) {
                    *slot = Some((*body).to_string());
                }
            }
        }
    }
    let rest: Vec<usize> = (0..nt).filter(|i| tri_body[*i].is_none()).collect();
    if !rest.is_empty() {
        let pick = |a: &[i32]| -> Vec<i32> { rest.iter().map(|&i| a.get(i).copied().unwrap_or(-1)).collect() };
        let indices: Vec<u32> =
            rest.iter().flat_map(|&i| [model.indices[i * 3], model.indices[i * 3 + 1], model.indices[i * 3 + 2]]).collect();
        let mut mine = jv::obj(vec![
            ("positions", jv::nums(&model.positions)),
            ("indices", Value::Array(indices.iter().map(|&x| Value::from(x)).collect())),
            ("triFace", Value::Array(pick(&model.tri_face).iter().map(|&x| Value::from(x)).collect())),
            ("triFeature", Value::Array(pick(&model.tri_feature).iter().map(|&x| Value::from(x)).collect())),
            ("featIds", jv::strs(&model.feat_ids)),
        ]);
        if let Some(ts) = &model.tri_style {
            jv::set(&mut mine, "triStyle", Value::Array(pick(ts).iter().map(|&x| Value::from(x)).collect()));
        }
        let regen = jv::obj(vec![("mesh", mine)]);
        for body in crate::body_export::list_bodies(part, Some(&regen)) {
            for &i in &body.tris {
                if let Some(&orig) = rest.get(i)
                    && let Some(slot) = tri_body.get_mut(orig)
                {
                    *slot = Some(body.id.clone());
                }
            }
            out.push(jv::obj(vec![("id", body.id.clone().into()), ("volume", jv::num(body.volume.abs())), ("colour", Value::Null)]));
        }
    }
    for x in apart {
        out.push(jv::obj(vec![("id", x.body.clone().into()), ("volume", jv::num(x.m.volume().abs())), ("colour", Value::Null)]));
    }
    let mut face_body: Vec<Value> = vec![Value::Null; n_faces];
    for i in 0..nt {
        let tf = model.tri_face.get(i).copied().unwrap_or(-1);
        if tf >= 0
            && let (Some(slot), Some(b)) = (face_body.get_mut(tf as usize), tri_body[i].as_ref())
        {
            *slot = b.clone().into();
        }
    }
    face_body
}

// ---------------------------------------------------------------- directions and points that read the body

/// `isTakenKind(dir)` (extrude-dir.js): a direction normal to a face, or through two points.
pub fn is_taken_kind(dir: Option<&Value>) -> bool {
    dir.is_some_and(|d| jv::is_str(d.get("kind"), "normal") || jv::is_str(d.get("kind"), "points"))
}

/// `namesOfDirRef(dir)`: the names of the faces a picked reference stands on.
pub fn names_of_dir_ref(dir: &Value) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut edge_of = |p: Option<&Value>| {
        if let Some(p) = p.filter(|p| jv::is_str(p.get("kind"), "vertex"))
            && let Some(fs) = p.get("edge").and_then(|e| e.get("faces")).and_then(Value::as_array)
        {
            out.extend(fs.iter().filter_map(|x| x.as_str().map(str::to_string)));
        }
    };
    if jv::is_str(dir.get("kind"), "points") {
        edge_of(dir.get("a"));
        edge_of(dir.get("b"));
    }
    let mut v: Vec<String> = Vec::new();
    if jv::is_str(dir.get("kind"), "normal")
        && let Some(n) = dir.get("face").and_then(|f| f.get("name")).and_then(Value::as_str)
    {
        v.push(n.to_string());
    }
    v.extend(out);
    v
}

/// `chasing(dir, ownId, order)`: a picked face or corner that this extrude makes, or a later step makes, would chase itself → the first such name.
pub fn chasing(dir: &Value, own_id: &str, order: &[String]) -> Option<String> {
    let own: i64 = order.iter().position(|x| x == own_id).map_or(-1, |i| i as i64);
    for n in names_of_dir_ref(dir) {
        for id in crate::topo_refs::features_of(&n) {
            match order.iter().position(|x| *x == id) {
                None => return Some(n),
                Some(i) if i as i64 >= own => return Some(n),
                _ => {}
            }
        }
    }
    None
}

/// What `takenDir` answers: the direction, or a catalog key with its fills.
pub enum Taken {
    Dir(V3),
    Why(&'static str, Option<(&'static str, String)>),
}

/// What the build lends `takenDir` (`io`): a face's normal (None = gone, `Err(())` = curved) and a point's place.
pub struct TakenIo<'a> {
    pub face_normal: &'a dyn Fn(&Value) -> Option<Result<V3, ()>>,
    pub point_of: &'a dyn Fn(&Value) -> FR<V3>,
}

/// `takenDir(dir, ownId, order, io)` (extrude-dir.js): the world direction of a normal / points direction.
pub fn taken_dir(dir: &Value, own_id: &str, order: &[String], io: &TakenIo) -> FR<Taken> {
    if let Some(c) = chasing(dir, own_id, order) {
        return Ok(Taken::Why("model.extrude_dir.chases", Some(("name", c))));
    }
    let kind = jv::s(dir, "kind");
    if kind == "normal" && !jv::truthy(dir.get("face")) {
        return Ok(Taken::Why("model.extrude_dir.face_pick", None));
    }
    if kind == "points" && (!jv::truthy(dir.get("a")) || !jv::truthy(dir.get("b"))) {
        return Ok(Taken::Why("model.extrude_dir.points_pick", None));
    }
    if kind == "normal" {
        let face = dir.get("face").unwrap_or(&Value::Null);
        let name = js::str_of(face.get("name"));
        return Ok(match (io.face_normal)(face) {
            Some(Err(())) => Taken::Why("model.extrude_dir.face_curved", Some(("name", name))),
            None => Taken::Why("model.extrude_dir.face_gone", Some(("name", name))),
            Some(Ok(n)) => Taken::Dir(v::norm(n)),
        });
    }
    let a = (io.point_of)(dir.get("a").unwrap_or(&Value::Null))?;
    let b = (io.point_of)(dir.get("b").unwrap_or(&Value::Null))?;
    let d = v::sub(b, a);
    let sc = js::max(1.0, js::max(v::len(a), v::len(b)));
    if !(v::len(d) > 1e-9 * sc) {
        return Ok(Taken::Why("model.extrude_dir.points_same", None));
    }
    Ok(Taken::Dir(d))
}

/// `extrudeDirOf(f, ctx)` (0.16 MW.1191): the world direction of an extrude / cut: a line, an axis, the normal of a named flat face, or the
/// line through two points.
pub fn extrude_dir_of(f: &Value, ctx: &Ctx) -> FR<V3> {
    let dir = f.get("dir");
    if !is_taken_kind(dir) {
        return Ok(crate::kernel::resolve_dir(dir.unwrap_or(&Value::Null), ctx)?.1);
    }
    let names = ctx.names_now();
    let tbl = names.as_ref().map(|n| {
        crate::topo_refs::tables(Some(&jv::obj(vec![("faces", Value::Array(n.faces.clone())), ("edges", Value::Array(n.edges.clone()))])))
    });
    let face_normal = |r: &Value| -> Option<Result<V3, ()>> {
        let tbl = tbl.as_ref()?;
        let rec = crate::topo_refs::find("face", tbl, r);
        if rec.is_null() {
            return None;
        }
        // the table keeps a face's type and normal (`rec.n` only for a flat one)
        if !jv::is_str(rec.get("type"), "plane") || !jv::truthy(rec.get("n")) {
            return Some(Err(()));
        }
        Some(Ok(p3(rec.get("n"))))
    };
    let order: Vec<String> = ctx.features().iter().map(|g| js::str_of(g.get("id"))).collect();
    let point_of = |p: &Value| crate::kernel::resolve_point(p, ctx);
    let io = TakenIo { face_normal: &face_normal, point_of: &point_of };
    match taken_dir(dir.unwrap_or(&Value::Null), &js::str_of(f.get("id")), &order, &io)? {
        Taken::Dir(d) => Ok(d),
        Taken::Why(k, None) => Err(tk(k)),
        Taken::Why(k, Some((var, val))) => Err(crate::i18n::t(k, &[(var, crate::i18n::F::S(val))])),
    }
}

/// `pointOf(ref, ctx)` for a `vertex` reference (MW.1): a vertex of the body is found again as the end of the edge between its two named
/// faces, the end nearest the stored point.
pub fn vertex_point(r: &Value, ctx: &Ctx) -> FR<V3> {
    let edges = if ctx.has_body() || !ctx.refs.is_empty() { ctx.edges_now() } else { None };
    let Some(edges) = edges else { return Err(tk("model.brep_design.edge_gone_no_body")) };
    let edge = r.get("edge").unwrap_or(&Value::Null);
    let fa = jv::arr(edge.get("faces"));
    let (a, b) = (fa.first(), fa.get(1));
    let at = edge.get("at").filter(|x| jv::truthy(Some(x))).map(|x| p3(Some(x)));
    let mut best: Option<&Value> = None;
    let mut bd = f64::INFINITY;
    for e in &edges {
        let ef = jv::arr(e.get("faces"));
        let (e0, e1) = (ef.first(), ef.get(1));
        if !((jv::strict_eq(e0, a) && jv::strict_eq(e1, b)) || (jv::strict_eq(e0, b) && jv::strict_eq(e1, a))) {
            continue;
        }
        let d = at.map_or(0.0, |at| v::len(v::sub(p3(e.get("at")), at)));
        if crate::topo_refs::edge_score_of(edge, e) != 0.0 && d < bd {
            bd = d;
            best = Some(e);
        }
    }
    let Some(best) = best else {
        return Err(crate::i18n::t(
            "model.brep_design.edge_gone",
            &[("a", crate::i18n::F::S(js::string_of(a))), ("b", crate::i18n::F::S(js::string_of(b)))],
        ));
    };
    let p = p3(r.get("p"));
    let (ea, eb) = (p3(best.get("a")), p3(best.get("b")));
    Ok(if v::len(v::sub(ea, p)) <= v::len(v::sub(eb, p)) { ea } else { eb })
}

/// `roundPlane(ref, ctx)` (MW.1526): a sketch placed on a cylinder or a cone: the tangent frame at the flat view's origin, with the wrap
/// (sketch-round.js). The round face is measured on the mesh kernel's body (`meshRound`).
pub fn round_plane(r: &Value, ctx: &Ctx) -> FR<v::Frame> {
    let fid = js::str_of(r.get("feature"));
    let owner = ctx.feature(&fid);
    let ok = ctx.results.get(&fid).is_some_and(|x| jv::is_str(x.get("status"), "ok"));
    if !ok {
        return Err(match owner {
            Some(o) => crate::i18n::t("model.kernel.face_gone_not_built", &[("name", crate::i18n::F::S(js::str_of(o.get("name"))))]),
            None => tk("model.kernel.face_gone_deleted"),
        });
    }
    let face = r.get("face").unwrap_or(&Value::Null);
    let Some(geom) = mesh_round(ctx, face) else {
        return Err(crate::i18n::t(
            "round.err.face_gone",
            &[("name", crate::i18n::F::S(owner.map(|o| js::str_of(o.get("name"))).unwrap_or_default()))],
        ));
    };
    let rf = crate::sketch_round::round_frame(&geom, r, &js::str_of(face.get("name")));
    Ok(v::Frame { o: rf.o, x: rf.x, y: rf.y, n: rf.n })
}

/// `meshRound(ctx, ref)` (MW.1526): the round face a reference means on the mesh kernel's body, measured; None when it is not there.
pub fn mesh_round(ctx: &Ctx, r: &Value) -> Option<crate::sketch_round::Measured> {
    if !ctx.has_body() {
        return None;
    }
    let saved = (*ctx.last_named.borrow()).clone();
    let bf = crate::kernel::body_faces(ctx);
    *ctx.last_named.borrow_mut() = saved;
    let bf = bf?;
    let faces = bf.named.to_json();
    let fl = jv::arr(faces.get("faces"));
    let fi = crate::cam_model::find_face(fl, r)?;
    let tris: Vec<usize> =
        bf.named.tri_face.iter().enumerate().filter(|(_, f)| usize::try_from(**f).ok() == Some(fi)).map(|(i, _)| i).collect();
    let (pos, idx) = (&bf.mesh.positions, &bf.mesh.indices);
    let vert = |ti: usize, k: usize| -> V3 {
        let vtx = idx.get(ti * 3 + k).copied().unwrap_or(0) as usize * 3;
        [
            pos.get(vtx).copied().unwrap_or(f64::NAN),
            pos.get(vtx + 1).copied().unwrap_or(f64::NAN),
            pos.get(vtx + 2).copied().unwrap_or(f64::NAN),
        ]
    };
    crate::sketch_round::measure_round(fl.get(fi)?, &tris, &vert)
}
