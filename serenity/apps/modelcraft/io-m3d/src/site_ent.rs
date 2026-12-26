//! The 0.16 additions to the DXF / DWG entity readers of `io.js`: each entity also carries its layer (group 8) and
//! handle (group 5), an INSERT keeps its attribute data, a linear or aligned DIMENSION keeps what makes it a dimension
//! of its own, and 3DSOLID / REGION / BODY keep their ACIS data. The plain 0.5 shape ([`Ent`]) is read by
//! [`crate::site`]; this module wraps it as `dxfEnt0` / `dwgEnt0` and `dxfEnt` / `dwgEnt` do, and adds `acisGroup`
//! (one ACIS body as a group), `placementPositions` (the triangles of the placements, in meters) and the drawing
//! extras (`addDrawingExtras` is NOT here: it stands on `Model.addLeader` / `addDim`, which the kernel lacks).

use cc_m3d::Model;
use cc_m3d::def::Def;
use cc_m3d::meshin::{PolyIn, mesh_def_in};
use cc_m3d::vec::P3;
use serde_json::Value;

use crate::Res;
use crate::jsx::{arr, finite, get, is_obj, to_js_string, truthy};
use crate::num::to_i32;
use crate::site::{Ent, P2, Pair, tonum, xy};
use crate::strokefont::clean_dxf_text;

/// What makes a linear or aligned dimension a dimension of its own: the two measured points, the line it sits on and
/// the angle of a rotated one (None: aligned).
#[derive(Clone, Debug, PartialEq)]
pub struct Lin {
    pub a: P2,
    pub b: P2,
    pub d: P2,
    pub ang: Option<f64>,
}

/// What an entity carries besides the plain shape.
#[derive(Clone, Debug, PartialEq)]
pub enum Extra {
    None,
    /// an INSERT: `[tag, text]` pairs of its attributes (`attrData`)
    Insert {
        attr_data: Vec<(String, String)>,
    },
    /// a DIMENSION: its block comes with the plain shape ([`Ent::Dim`]); `lin` where it can be made a dimension
    Dim {
        lin: Option<Lin>,
    },
    /// a DXF 3DSOLID / REGION / BODY: its group codes and handle (upper case) for cc-acis
    Acis {
        typ: String,
        groups: Vec<(f64, String)>,
        handle: String,
    },
    /// a DWG 3DSOLID / REGION / BODY: the reader's `acis` value (None: null)
    AcisDwg {
        typ: String,
        acis: Option<Value>,
    },
}

/// One entity: the plain shape, what it carries besides, its layer and handle.
#[derive(Clone, Debug)]
pub struct Ent16 {
    pub ent: Ent,
    pub extra: Extra,
    pub layer: Option<String>,
    pub handle: Option<String>,
}

impl Ent16 {
    fn plain(ent: Ent) -> Self {
        Self { ent, extra: Extra::None, layer: None, handle: None }
    }
}

/// `cleanDxfText(val(g, 1) ?? '')` pairs of an INSERT's ATTRIBs: `(tag, text)`, those with neither dropped.
fn dxf_attr_data(follow: Option<&[(String, Vec<Pair<'_>>)]>) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for (ty, ag) in follow.unwrap_or(&[]) {
        if ty != "ATTRIB" {
            continue;
        }
        let tag = crate::site::val(ag, 2.0).unwrap_or("").to_string();
        let text = clean_dxf_text(crate::site::val(ag, 1.0).unwrap_or(""));
        if !tag.is_empty() || !text.is_empty() {
            out.push((tag, text));
        }
    }
    out
}

/// `dxfEnt0(type, g, follow, top)`: one DXF entity as the plain shape, with what 0.16 keeps besides (no layer yet).
pub fn dxf_ent0(typ: &str, g: &[Pair<'_>], follow: Option<&[(String, Vec<Pair<'_>>)]>, top: bool) -> Res<Ent16> {
    let ent = crate::site::dxf_ent(typ, g, follow, top)?;
    let mut out = Ent16::plain(ent);
    match (&out.ent, typ) {
        (Ent::Insert { .. }, _) => out.extra = Extra::Insert { attr_data: dxf_attr_data(follow) },
        (Ent::Dim(_), _) => {
            let f = crate::site::num(g, 230.0, 1.0) < 0.0;
            let kind = to_i32(crate::site::pint(g, 70.0, "0")) & 7;
            let has = |c: f64| crate::site::val(g, c).is_some();
            let lin = if typ == "DIMENSION" && kind <= 1 && !f && has(13.0) && has(14.0) {
                Some(Lin {
                    a: [crate::site::num(g, 13.0, 0.0), crate::site::num(g, 23.0, 0.0)],
                    b: [crate::site::num(g, 14.0, 0.0), crate::site::num(g, 24.0, 0.0)],
                    d: [crate::site::num(g, 10.0, 0.0), crate::site::num(g, 20.0, 0.0)],
                    ang: if kind == 0 && has(50.0) { Some(crate::site::num(g, 50.0, 0.0) * std::f64::consts::PI / 180.0) } else { None },
                })
            } else {
                None
            };
            out.extra = Extra::Dim { lin };
        }
        (Ent::Skip(_), "3DSOLID" | "REGION" | "BODY") => {
            out.extra = Extra::Acis {
                typ: typ.to_string(),
                groups: g.iter().map(|(c, v)| (*c, (*v).to_string())).collect(),
                handle: crate::site::val(g, 5.0).unwrap_or("").to_uppercase(),
            };
        }
        _ => {}
    }
    Ok(out)
}

/// `dxfEnt(type, g, follow, top)`: [`dxf_ent0`], then the layer (group 8) and handle (group 5) when there are some.
pub fn dxf_ent(typ: &str, g: &[Pair<'_>], follow: Option<&[(String, Vec<Pair<'_>>)]>, top: bool) -> Res<Ent16> {
    let mut r = dxf_ent0(typ, g, follow, top)?;
    if !matches!(r.ent, Ent::Nothing) {
        let l = crate::site::val(g, 8.0).filter(|s| !s.is_empty());
        let h = crate::site::val(g, 5.0).filter(|s| !s.is_empty());
        r.layer = l.map(str::to_string);
        r.handle = h.map(str::to_string);
    }
    Ok(r)
}

/// `dwgEnt0(e)`: one DWG entity (cc-dwg's shape, as JSON) as the plain shape, with what 0.16 keeps besides.
pub fn dwg_ent0(e: &Value) -> Res<Ent16> {
    let ent = crate::site::dwg_ent(e)?;
    let mut out = Ent16::plain(ent);
    let ev = Some(e);
    let ty = get(ev, "type");
    let ty_s = to_js_string(ty);
    match &out.ent {
        Ent::Insert { .. } => {
            let mut attr_data = Vec::new();
            for a in arr(get(ev, "attribs")) {
                let obj = is_obj(Some(a)) && !a.is_array();
                if !obj || !(truthy(get(Some(a), "tag")) || truthy(get(Some(a), "value"))) {
                    continue;
                }
                let nn = |k: &str| match get(Some(a), k) {
                    None | Some(Value::Null) => String::new(),
                    v => to_js_string(v),
                };
                attr_data.push((nn("tag"), clean_dxf_text(&nn("value"))));
            }
            out.extra = Extra::Insert { attr_data };
        }
        Ent::Dim(_) => {
            let ext = get(ev, "extrusion");
            let f = truthy(ext) && tonum(get(ext, "z")) < -0.5;
            let (a, b, d) = (xy(get(ev, "xline1")), xy(get(ev, "xline2")), xy(get(ev, "defPoint")));
            let ok = (ty_s == "DIMENSION_LINEAR" || ty_s == "DIMENSION_ALIGNED") && !f;
            let lin = match (ok, a, b, d) {
                (true, Some(a), Some(b), Some(d)) => {
                    let ang = if ty_s == "DIMENSION_LINEAR" { finite(get(ev, "angle")) } else { None };
                    Some(Lin { a, b, d, ang })
                }
                _ => None,
            };
            out.extra = Extra::Dim { lin };
        }
        Ent::Skip(_) if matches!(ty_s.as_str(), "3DSOLID" | "REGION" | "BODY") => {
            let acis = get(ev, "acis").filter(|v| truthy(Some(v))).cloned();
            out.extra = Extra::AcisDwg { typ: ty_s, acis };
        }
        _ => {}
    }
    Ok(out)
}

/// `dwgEnt(e)`: [`dwg_ent0`], then the layer and handle when they are strings.
pub fn dwg_ent(e: &Value) -> Res<Ent16> {
    let mut r = dwg_ent0(e)?;
    if !matches!(r.ent, Ent::Nothing) && is_obj(Some(e)) {
        if let Some(Value::String(s)) = get(Some(e), "layer") {
            r.layer = Some(s.clone());
        }
        if let Some(Value::String(s)) = get(Some(e), "handle") {
            r.handle = Some(s.clone());
        }
    }
    Ok(r)
}

// ---------------------------------------------------------------------------------------------------------------
// acisGroup

/// One face of an ACIS body as cc-acis reads it: flat ones carry their loops (groups of rings; the first ring of a
/// group is its outline, the others its holes).
#[derive(Clone, Debug, Default)]
pub struct AcisFace {
    pub planar: bool,
    pub loops: Option<Vec<Vec<Vec<P3>>>>,
}

/// One body cc-acis read (positions in drawing units).
#[derive(Clone, Debug, Default)]
pub struct AcisBody {
    pub positions: Vec<f64>,
    pub triangles: Vec<usize>,
    pub face_of: Vec<usize>,
    pub faces: Vec<AcisFace>,
}

/// `p.map(x => Math.round(x * 1e5)).join(',')`.
fn vk(p: &P3) -> String {
    let mut s = String::new();
    for (i, x) in p.iter().enumerate() {
        if i > 0 {
            s.push(',');
        }
        cc_m3d::js::push_num(&mut s, cc_m3d::js::round(x * 1e5));
    }
    s
}

/// The key of an edge between two corner keys: the smaller first.
fn edge_key(a: &str, c: &str) -> String {
    if a < c { format!("{a}|{c}") } else { format!("{c}|{a}") }
}

/// `acisGroup(model, b, W, type)`: one body → its own group (its id): flat faces as one face each with their holes,
/// curved faces as their triangles with the edges inside a face soft, so only the solid's own edges show. `w` maps a
/// drawing point to meters.
pub fn acis_group(model: &mut Model, b: &AcisBody, w: &dyn Fn(P3) -> P3, typ: &str) -> Res<String> {
    let n = b.positions.len() / 3;
    let mut v: Vec<P3> = Vec::with_capacity(n);
    for i in 0..n {
        let p = w([b.positions[3 * i], b.positions[3 * i + 1], b.positions[3 * i + 2]]);
        if !p.iter().all(|x| x.is_finite() && x.abs() < 1e7) {
            return Err(crate::i18n::err("m3d.io.this_drawing_reaches_more_than_10"));
        }
        v.push(p);
    }
    let tri = &b.triangles;
    let face_of = |ti: usize| b.face_of.get(ti).copied().unwrap_or(usize::MAX);
    let corner = |i: usize| -> Res<P3> {
        tri.get(i)
            .and_then(|&k| v.get(k))
            .copied()
            .ok_or_else(|| cc_m3d::Error::Msg("Cannot read properties of undefined (reading 'every')".to_string()))
    };
    let mut polys: Vec<PolyIn> = Vec::new();
    let mut done = std::collections::HashSet::new();
    for (fi, f) in b.faces.iter().enumerate() {
        let Some(loops) = f.loops.as_ref().filter(|_| f.planar) else { continue };
        let groups: Vec<Vec<Vec<P3>>> = loops.iter().map(|g| g.iter().map(|r| r.iter().map(|p| w(*p)).collect()).collect()).collect();
        let ok = groups.iter().all(|g| {
            g.iter().all(|r| {
                let keys: std::collections::HashSet<String> = r.iter().map(vk).collect();
                r.len() >= 3 && keys.len() == r.len()
            })
        });
        if ok {
            for g in groups {
                polys.push(PolyIn { loops: g, color: None });
            }
            done.insert(fi);
        }
    }
    let mut i = 0;
    while i < tri.len() {
        if !done.contains(&face_of(i / 3)) {
            polys.push(PolyIn::outline(vec![corner(i)?, corner(i + 1)?, corner(i + 2)?]));
        }
        i += 3;
    }
    let name = model.unique_name(typ);
    let id = mesh_def_in(model, &polys, Some(&name), "group", &[]);
    // the solid's own edges: between two of its faces, or open; every other edge (inside a curved face) soft
    let mut owner: std::collections::HashMap<String, i64> = std::collections::HashMap::new();
    let mut twice: std::collections::HashMap<String, u32> = std::collections::HashMap::new();
    let mut i = 0;
    while i < tri.len() {
        let fo = face_of(i / 3) as i64;
        for j in 0..3 {
            let a = vk(&corner(i + j)?);
            let c = vk(&corner(i + (j + 1) % 3)?);
            let kk = edge_key(&a, &c);
            let s = owner.get(&kk).copied();
            owner.insert(
                kk.clone(),
                match s {
                    None => fo,
                    Some(s) if s == fo => s,
                    Some(_) => -1,
                },
            );
            *twice.entry(kk).or_insert(0) += 1;
        }
        i += 3;
    }
    let hard: std::collections::HashSet<&String> =
        owner.iter().filter(|(k, s)| **s == -1 || twice.get(*k) == Some(&1)).map(|(k, _)| k).collect();
    if let Some(d) = model.defs.get_mut(&id) {
        mark_soft(d, &owner, &hard);
    }
    Ok(id)
}

/// Sets `soft` on every edge of `d` that lies inside a curved face (a key in `owner` that is not `hard`).
fn mark_soft(d: &mut Def, owner: &std::collections::HashMap<String, i64>, hard: &std::collections::HashSet<&String>) {
    let mut soft_ids: Vec<f64> = Vec::new();
    for (eid, e) in d.edges.iter() {
        let (Some(pa), Some(pb)) = (d.verts.get(e.a), d.verts.get(e.b)) else { continue };
        let kk = edge_key(&vk(pa), &vk(pb));
        if owner.contains_key(&kk) && !hard.contains(&kk) {
            soft_ids.push(eid);
        }
    }
    for eid in soft_ids {
        if let Some(e) = d.edges.get_mut(eid) {
            e.soft = true;
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// placementPositions

/// `placementPositions(model, ids)` (MW.639): the triangles of the root-level placements `ids` (all of them when
/// `ids` is None), in METERS, as 9 numbers per triangle (the triangles `exportSTL` writes; a mirrored placement keeps
/// its faces outward). Ids are compared as text; hidden placements are left out when ids are given.
pub fn placement_positions(model: &Model, ids: Option<&[String]>) -> Vec<f32> {
    use cc_m3d::vec::{IDENT, apply, det3};
    let mut out: Vec<f32> = Vec::new();
    let mut take = |d: &Def, wm: &cc_m3d::vec::M4, pc: Option<&str>| {
        let mirror = det3(wm) < 0.0;
        for t in crate::util::def_tris(d, pc) {
            let mut ps = [apply(wm, t.p[0]), apply(wm, t.p[1]), apply(wm, t.p[2])];
            if mirror {
                ps = [ps[0], ps[2], ps[1]];
            }
            for p in ps {
                out.extend(p.iter().map(|x| *x as f32));
            }
        }
    };
    let Some(root) = model.root() else { return out };
    match ids {
        None => {
            model.walk("root", &IDENT, &mut |d, wm, _path, pc| {
                take(d, wm, pc);
                true
            });
        }
        Some(ids) => {
            let want: std::collections::HashSet<&str> = ids.iter().map(String::as_str).collect();
            for (iid, inst) in root.insts.iter() {
                if !want.contains(cc_m3d::js::num_str(iid).as_str()) || inst.hidden {
                    continue;
                }
                if model.defs.get(&inst.def).is_some() {
                    let top = crate::util::or_paint(inst.color.as_deref(), None).map(str::to_string);
                    model.walk(&inst.def, &inst.m, &mut |d, wm, _path, pc| {
                        take(d, wm, crate::util::or_paint(pc, top.as_deref()));
                        true
                    });
                }
            }
        }
    }
    out
}
