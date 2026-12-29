//! m3d/section-layers.js (0.16 MW.1442): a build-up of layers on a solid, each drawn with its own material where a section
//! cuts it. 64-bit. The data (build-ups, assignments, their cleaning), the reference surface of a placed solid, the depth
//! ranges of a build-up, and the split of a cut cap into one region per layer.
//!
//! The model of this tree has no `buildUps` list, no `buildUp` on a definition or placement and no section styles: they
//! live in [`LayerData`] here (the caller keeps one next to its model), and [`placement_layers`] reads them from it.
//! A face id, vertex id or edge pair is an f64 as in `cc_m3d`; a vertex missing from a definition reads as NaN where the
//! JavaScript would throw.

use cc_m3d::def::Def;
use cc_m3d::earcut::earcut;
use cc_m3d::js;
use cc_m3d::model::Model;
use cc_m3d::vec::{M4, P3};
use serde_json::Value;
use std::collections::{HashMap, HashSet};

use crate::view_cut::{CutPoly, Plane, cut_polys, vkey};

pub const LAYERS_MIN: usize = 2;
pub const LAYERS_MAX: usize = 12;
pub const BUILDUPS_MAX: usize = 200;
pub const NAME_MAX: usize = 60;
pub const THICK_MIN: f64 = 1e-5;
pub const THICK_MAX: f64 = 1000.0;

/// A triangle of three points.
pub type Tri = [P3; 3];

fn dot(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn sub(a: P3, b: P3) -> P3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn cross(a: P3, b: P3) -> P3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn len(a: P3) -> f64 {
    js::hypot3(a[0], a[1], a[2])
}
fn unit(a: P3) -> P3 {
    let l = len(a);
    let l = if l == 0.0 || l.is_nan() { 1.0 } else { l };
    [a[0] / l, a[1] / l, a[2] / l]
}
fn is_pt(p: &Value) -> Option<P3> {
    let a = p.as_array()?;
    if a.len() != 3 {
        return None;
    }
    let mut out = [0.0; 3];
    for (i, x) in a.iter().enumerate() {
        let v = x.as_f64()?;
        if !v.is_finite() || v.abs() >= 1e9 {
            return None;
        }
        out[i] = v;
    }
    Some(out)
}
/// The `text()` of the module: control characters removed, trimmed, at most NAME_MAX UTF-16 units; non-text gives "".
fn text(v: &Value) -> String {
    match v.as_str() {
        Some(s) => {
            let t: String = s.chars().filter(|c| !((*c as u32) < 0x20 || *c == '\u{7f}')).collect();
            js::slice16(js::trim(&t), NAME_MAX)
        }
        None => String::new(),
    }
}
fn text_str(s: &str) -> String {
    text(&Value::String(s.to_string()))
}

// ---------------------------------------------------------------------------
// data

#[derive(Clone, Debug, PartialEq)]
pub enum Thick {
    /// What is left of the solid after the others.
    Rest,
    M(f64),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Layer {
    /// `mat:<id>` or none (the solid's own material)
    pub material: Option<String>,
    pub thickness: Thick,
    pub name: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct BuildUp {
    pub name: String,
    pub layers: Vec<Layer>,
}

/// Where a build-up is measured from: a point and unit normal of a face, in the definition's coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct From3 {
    pub p: P3,
    pub n: P3,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Assign {
    pub name: String,
    pub from: Option<From3>,
    pub flip: bool,
}

fn mat_ok(s: &str) -> bool {
    let rest = match s.strip_prefix("mat:") {
        Some(r) => r,
        None => return false,
    };
    let b = rest.as_bytes();
    if b.is_empty() || b.len() > 40 {
        return false;
    }
    let first = b[0].is_ascii_lowercase() || b[0].is_ascii_digit();
    first && b[1..].iter().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'-')
}

/// `cleanLayers(list)`: one list of layers from anywhere (untrusted), or None when it is not a usable build-up.
pub fn clean_layers(list: &Value) -> Option<Vec<Layer>> {
    let arr = list.as_array()?;
    let mut out = Vec::new();
    let mut rest = false;
    for l in arr.iter().take(LAYERS_MAX) {
        let obj = match l.as_object() {
            Some(o) => o,
            None => continue,
        };
        let th = obj.get("thickness");
        let thickness = match th {
            Some(Value::String(s)) if s == "rest" => {
                if rest {
                    continue;
                }
                rest = true;
                Thick::Rest
            }
            Some(Value::Number(n)) => match n.as_f64() {
                Some(x) if x.is_finite() && (THICK_MIN..=THICK_MAX).contains(&x) => Thick::M(x),
                _ => continue,
            },
            _ => continue,
        };
        let name = obj.get("name").map(text).unwrap_or_default();
        let material = match obj.get("material") {
            Some(Value::String(s)) if mat_ok(s) => Some(s.clone()),
            _ => None,
        };
        out.push(Layer { material, thickness, name: if name.is_empty() { None } else { Some(name) } });
    }
    if out.len() >= LAYERS_MIN { Some(out) } else { None }
}

/// `cleanBuildUps(list)`
pub fn clean_build_ups(list: &Value) -> Vec<BuildUp> {
    let mut out: Vec<BuildUp> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    if let Some(a) = list.as_array() {
        for b in a.iter().take(BUILDUPS_MAX) {
            let name = text(b.get("name").unwrap_or(&Value::Null));
            let layers =
                if !name.is_empty() && !seen.contains(&name) { clean_layers(b.get("layers").unwrap_or(&Value::Null)) } else { None };
            if let Some(layers) = layers {
                seen.insert(name.clone());
                out.push(BuildUp { name, layers });
            }
        }
    }
    out
}

/// `cleanAssign(a)`: the assignment a placement or a definition carries (untrusted), or None.
pub fn clean_assign(a: &Value) -> Option<Assign> {
    let obj = a.as_object()?;
    let name = text(obj.get("name").unwrap_or(&Value::Null));
    if name.is_empty() {
        return None;
    }
    let from = obj.get("from").and_then(|f| {
        let p = is_pt(f.get("p")?)?;
        let n = is_pt(f.get("n")?)?;
        if len(n) > 1e-9 { Some(From3 { p, n: unit(n) }) } else { None }
    });
    Some(Assign { name, from, flip: obj.get("flip") == Some(&Value::Bool(true)) })
}

fn p3_json(p: P3) -> Value {
    Value::Array(p.iter().map(|x| serde_json::Number::from_f64(*x).map(Value::Number).unwrap_or(Value::Null)).collect())
}

/// `writeAssign(a)`
pub fn write_assign(a: &Assign) -> Value {
    let mut m = serde_json::Map::new();
    m.insert("name".into(), Value::String(a.name.clone()));
    if let Some(f) = &a.from {
        let mut fm = serde_json::Map::new();
        fm.insert("p".into(), p3_json(f.p));
        fm.insert("n".into(), p3_json(f.n));
        m.insert("from".into(), Value::Object(fm));
    }
    if a.flip {
        m.insert("flip".into(), Value::Bool(true));
    }
    Value::Object(m)
}

/// `writeBuildUps(list)`
pub fn write_build_ups(list: &[BuildUp]) -> Value {
    Value::Array(
        list.iter()
            .map(|b| {
                let mut m = serde_json::Map::new();
                m.insert("name".into(), Value::String(b.name.clone()));
                let layers = b
                    .layers
                    .iter()
                    .map(|l| {
                        let mut lm = serde_json::Map::new();
                        if let Some(mt) = &l.material {
                            lm.insert("material".into(), Value::String(mt.clone()));
                        }
                        lm.insert(
                            "thickness".into(),
                            match &l.thickness {
                                Thick::Rest => Value::String("rest".into()),
                                Thick::M(x) => serde_json::Number::from_f64(*x).map(Value::Number).unwrap_or(Value::Null),
                            },
                        );
                        if let Some(n) = &l.name {
                            if !n.is_empty() {
                                lm.insert("name".into(), Value::String(n.clone()));
                            }
                        }
                        Value::Object(lm)
                    })
                    .collect();
                m.insert("layers".into(), Value::Array(layers));
                Value::Object(m)
            })
            .collect(),
    )
}

/// `buildUpByName(model, name)`
pub fn build_up_by_name<'a>(build_ups: &'a [BuildUp], name: &str) -> Option<&'a BuildUp> {
    build_ups.iter().find(|b| b.name == name)
}
/// `assignOf(def, inst)`: what applies to a placement: its own assignment, else its definition's.
pub fn assign_of<'a>(def: Option<&'a Assign>, inst: Option<&'a Assign>) -> Option<&'a Assign> {
    inst.or(def)
}

/// `freeName(model, base)`
pub fn free_name(build_ups: &[BuildUp], base: &str) -> String {
    let have: HashSet<&str> = build_ups.iter().map(|b| b.name.as_str()).collect();
    let t = text_str(base);
    let base_name = if t.is_empty() { "Build-up".to_string() } else { t };
    let mut name = base_name.clone();
    let mut n = 2;
    while have.contains(name.as_str()) {
        name = format!("{} {}", js::slice16(&base_name, NAME_MAX - 5), n);
        n += 1;
    }
    name
}

/// `addBuildUp(model, name, layers)`: a new named build-up. Returns its index, or None when the list is full or the
/// layers are not usable.
pub fn add_build_up(build_ups: &mut Vec<BuildUp>, name: &str, layers: &Value) -> Option<usize> {
    let clean = clean_layers(layers)?;
    if build_ups.len() >= BUILDUPS_MAX {
        return None;
    }
    let b = BuildUp { name: free_name(build_ups, name), layers: clean };
    build_ups.push(b);
    Some(build_ups.len() - 1)
}

/// `setLayers(model, name, layers)`: new layers for a named build-up.
pub fn set_layers(build_ups: &mut [BuildUp], name: &str, layers: &Value) -> bool {
    let clean = clean_layers(layers);
    match (build_ups.iter_mut().find(|b| b.name == name), clean) {
        (Some(b), Some(c)) => {
            b.layers = c;
            true
        }
        _ => false,
    }
}

/// The assignments of a model: of each definition, and of each placement (def id, placement id).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LayerData {
    pub build_ups: Vec<BuildUp>,
    pub def_assign: HashMap<String, Assign>,
    pub inst_assign: HashMap<(String, u64), Assign>,
    /// the section style a placement names (secStyle)
    pub inst_style: HashMap<(String, u64), i64>,
    /// the section style a tag names, by tag name
    pub tag_style: HashMap<String, i64>,
    pub styles: Vec<SectionStyle>,
}

/// A section style as far as the layers read it: its id, its fill (None: no fill) and Show layers.
#[derive(Clone, Debug, PartialEq)]
pub struct SectionStyle {
    pub id: i64,
    pub fill: Option<String>,
    pub layers: bool,
}

/// `renameBuildUp(model, from, to)`: rename, and point every object that used the old name at the new one.
pub fn rename_build_up(data: &mut LayerData, from: &str, to: &str) -> bool {
    let name = text_str(to);
    if build_up_by_name(&data.build_ups, from).is_none()
        || name.is_empty()
        || name == from
        || build_up_by_name(&data.build_ups, &name).is_some()
    {
        return false;
    }
    for b in data.build_ups.iter_mut() {
        if b.name == from {
            b.name = name.clone();
            break;
        }
    }
    for a in data.def_assign.values_mut() {
        if a.name == from {
            a.name = name.clone();
        }
    }
    for a in data.inst_assign.values_mut() {
        if a.name == from {
            a.name = name.clone();
        }
    }
    true
}

/// The placement `placement_layers` finds: its definition, the placement, what its layers come from, its style.
#[derive(Debug)]
pub struct Placed<'a> {
    pub def: &'a Def,
    pub inst_id: f64,
    pub assign: Option<&'a Assign>,
    pub style: Option<&'a SectionStyle>,
}

/// `placementLayers(model, path)`: the placement at `path` (placement ids from the root) and what its layers come from, or
/// None when the path is gone. `assign` is None when it has no build-up, or when its section style has Show layers off (or
/// draws no fill).
pub fn placement_layers<'a>(model: &'a Model, data: &'a LayerData, path: &[f64]) -> Option<Placed<'a>> {
    let mut def_id: String = String::new();
    let mut def: Option<&Def> = model.root();
    if let Some(r) = def {
        def_id = r.id.clone();
    }
    let mut inst: Option<(String, f64)> = None;
    let mut own: Option<i64> = None;
    let mut tag: Option<i64> = None;
    for iid in path {
        let d = def?;
        let i = d.insts.get(*iid)?;
        inst = Some((d.id.clone(), *iid));
        if let Some(s) = data.inst_style.get(&(d.id.clone(), iid.to_bits())) {
            own = Some(*s);
        }
        if let Some(t) = &i.tag {
            if let Some(sid) = data.tag_style.get(t) {
                if style_by_id(data, *sid).is_some() {
                    tag = Some(*sid);
                }
            }
        }
        def = model.def(&i.def);
        def_id = i.def.clone();
    }
    let def = def?;
    let (pdef, pid) = inst?;
    let style = own.and_then(|s| style_by_id(data, s)).or_else(|| tag.and_then(|s| style_by_id(data, s)));
    let hide = match style {
        Some(s) => !s.layers || s.fill.is_none(),
        None => false,
    };
    let assign = if hide { None } else { data.inst_assign.get(&(pdef, pid.to_bits())).or_else(|| data.def_assign.get(&def_id)) };
    Some(Placed { def, inst_id: pid, assign, style })
}

fn style_by_id(data: &LayerData, id: i64) -> Option<&SectionStyle> {
    if id == 0 { None } else { data.styles.iter().find(|s| s.id == id) }
}

// ---------------------------------------------------------------------------
// the solid and its reference surface (world coordinates)

fn apply(m: &M4, p: P3) -> P3 {
    [
        m[0] * p[0] + m[4] * p[1] + m[8] * p[2] + m[12],
        m[1] * p[0] + m[5] * p[1] + m[9] * p[2] + m[13],
        m[2] * p[0] + m[6] * p[1] + m[10] * p[2] + m[14],
    ]
}
fn det3(m: &M4) -> f64 {
    m[0] * (m[5] * m[10] - m[9] * m[6]) - m[4] * (m[1] * m[10] - m[9] * m[2]) + m[8] * (m[1] * m[6] - m[5] * m[2])
}

fn newell(pts: &[P3]) -> P3 {
    let (mut x, mut y, mut z) = (0.0, 0.0, 0.0);
    for i in 0..pts.len() {
        let a = pts[i];
        let b = pts[(i + 1) % pts.len()];
        x += (a[1] - b[1]) * (a[2] + b[2]);
        y += (a[2] - b[2]) * (a[0] + b[0]);
        z += (a[0] - b[0]) * (a[1] + b[1]);
    }
    [x, y, z]
}

fn vert(def: &Def, v: f64) -> P3 {
    def.verts.get(v).copied().unwrap_or([f64::NAN; 3])
}

/// The triangles of a face with holes as indices into the flat list of all loops' points, facing as the outer loop does.
fn face_tri_idx(loops: &[Vec<P3>]) -> (Vec<P3>, Vec<[usize; 3]>) {
    let pts: Vec<P3> = loops.iter().flatten().copied().collect();
    let first = match loops.first() {
        Some(l) => l,
        None => return (pts, Vec::new()),
    };
    let n = newell(first);
    let a = [n[0].abs(), n[1].abs(), n[2].abs()];
    let (u, v) = if a[0] >= a[1] && a[0] >= a[2] {
        (1, 2)
    } else if a[1] >= a[2] {
        (0, 2)
    } else {
        (0, 1)
    };
    let mut flat = Vec::with_capacity(pts.len() * 2);
    let mut holes = Vec::new();
    let mut at = 0;
    for (i, l) in loops.iter().enumerate() {
        if i > 0 {
            holes.push(at);
        }
        for p in l {
            flat.push(p[u]);
            flat.push(p[v]);
            at += 1;
        }
    }
    let idx = earcut(&flat, &holes);
    let mut out = Vec::new();
    let mut k = 0;
    while k + 2 < idx.len() {
        let mut t = [idx[k], idx[k + 1], idx[k + 2]];
        if t.iter().all(|i| *i < pts.len()) {
            let (p0, p1, p2) = (pts[t[0]], pts[t[1]], pts[t[2]]);
            if dot(cross(sub(p1, p0), sub(p2, p0)), n) < 0.0 {
                t.reverse();
            }
        }
        out.push(t);
        k += 3;
    }
    (pts, out)
}

/// `faceTriangles(loops)`
pub fn face_triangles(loops: &[Vec<P3>]) -> Vec<Tri> {
    let (pts, idx) = face_tri_idx(loops);
    idx.iter().filter(|t| t.iter().all(|i| *i < pts.len())).map(|t| [pts[t[0]], pts[t[1]], pts[t[2]]]).collect()
}

fn ekey(a: f64, b: f64) -> (u64, u64) {
    if a < b { (a.to_bits(), b.to_bits()) } else { (b.to_bits(), a.to_bits()) }
}

/// `isSolid(def)`: is the definition's own geometry a closed solid (every edge between two faces)?
pub fn is_solid(def: &Def) -> bool {
    if def.faces.is_empty() {
        return false;
    }
    let mut n: HashMap<(u64, u64), u32> = HashMap::new();
    for f in def.faces.values() {
        for l in &f.loops {
            for i in 0..l.len() {
                *n.entry(ekey(l[i], l[(i + 1) % l.len()])).or_insert(0) += 1;
            }
        }
    }
    n.values().all(|c| *c == 2)
}

/// A placed solid's outward triangles and the sign that turns a face's loop normal outward.
#[derive(Clone, Debug)]
pub struct WorldTris {
    pub tris: Vec<Tri>,
    pub sign: f64,
}

fn signed_volume(tris: &[Tri]) -> f64 {
    if tris.is_empty() {
        return 0.0;
    }
    let o = tris[0][0];
    let mut v = 0.0;
    for t in tris {
        v += dot(sub(t[0], o), cross(sub(t[1], o), sub(t[2], o)));
    }
    v / 6.0
}

/// `worldTris(def, wm)`: the outward triangles of a definition placed by the 4x4 matrix wm.
pub fn world_tris(def: &Def, wm: &M4) -> WorldTris {
    let at = |v: f64| apply(wm, vert(def, v));
    let mirrored = det3(wm) < 0.0;
    let mut tris: Vec<Tri> = Vec::new();
    for f in def.faces.values() {
        let loops: Vec<Vec<P3>> = f.loops.iter().map(|l| l.iter().map(|v| at(*v)).collect()).collect();
        for t in face_triangles(&loops) {
            tris.push(if mirrored { [t[0], t[2], t[1]] } else { t });
        }
    }
    let mut sign = if mirrored { -1.0 } else { 1.0 };
    if signed_volume(&tris) < 0.0 {
        sign = -sign;
        for t in tris.iter_mut() {
            t.reverse();
        }
    }
    WorldTris { tris, sign }
}

/// `findFace(def, from)`: the face of the definition that `from` lies on, or None when it is gone.
pub fn find_face(def: &Def, from: Option<&From3>) -> Option<f64> {
    let from = from?;
    let mut best: Option<f64> = None;
    let mut best_score = f64::NEG_INFINITY;
    for (fid, f) in def.faces.iter() {
        let l0 = match f.loops.first() {
            Some(l) => l,
            None => continue,
        };
        let pts: Vec<P3> = l0.iter().map(|v| vert(def, *v)).collect();
        if pts.len() < 2 {
            continue;
        }
        let nw = newell(&pts);
        let area = len(nw) / 2.0;
        if !(area > 0.0) {
            continue;
        }
        let n = unit(nw);
        let c = dot(n, from.n).abs();
        if c < 0.999 {
            continue;
        }
        let tol = 1e-6 + 1e-7 * len(from.p);
        if dot(n, sub(from.p, pts[0])).abs() > tol {
            continue;
        }
        let ex = unit(sub(pts[1], pts[0]));
        let ey = cross(n, ex);
        let to2 = |p: P3| [dot(sub(p, pts[0]), ex), dot(sub(p, pts[0]), ey)];
        let q = to2(from.p);
        let mut inside = false;
        let mut near = f64::INFINITY;
        let mut j = pts.len() - 1;
        for i in 0..pts.len() {
            let a = to2(pts[i]);
            let b = to2(pts[j]);
            if (a[1] > q[1]) != (b[1] > q[1]) && q[0] < a[0] + ((q[1] - a[1]) / (b[1] - a[1])) * (b[0] - a[0]) {
                inside = !inside;
            }
            let dx = b[0] - a[0];
            let dy = b[1] - a[1];
            let dd = dx * dx + dy * dy;
            let dd = if dd == 0.0 { 1.0 } else { dd };
            let s = js::max(0.0, js::min(1.0, ((q[0] - a[0]) * dx + (q[1] - a[1]) * dy) / dd));
            near = js::min(near, js::hypot2(q[0] - a[0] - dx * s, q[1] - a[1] - dy * s));
            j = i;
        }
        let score = if inside { 1e9 + area } else { -near };
        if score > best_score {
            best = Some(fid);
            best_score = score;
        }
    }
    best
}

fn loop_key(a: f64, b: f64) -> (u64, u64) {
    ekey(a, b)
}
fn face_keys(f: &cc_m3d::def::Face) -> Vec<(u64, u64)> {
    let mut out = Vec::new();
    for l in &f.loops {
        for i in 0..l.len() {
            out.push(loop_key(l[i], l[(i + 1) % l.len()]));
        }
    }
    out
}

/// `surfaceFaces(def, fid)`: the faces joined to fid across soft edges: the whole surface of a curved wall; a flat face alone.
pub fn surface_faces(def: &Def, fid: f64) -> Vec<f64> {
    let mut soft: HashSet<(u64, u64)> = HashSet::new();
    for e in def.edges.values() {
        if e.soft {
            soft.insert(ekey(e.a, e.b));
        }
    }
    let mut by_edge: HashMap<(u64, u64), Vec<f64>> = HashMap::new();
    if !soft.is_empty() {
        for (id, f) in def.faces.iter() {
            for k in face_keys(f) {
                if soft.contains(&k) {
                    by_edge.entry(k).or_default().push(id);
                }
            }
        }
    }
    let mut seen: Vec<f64> = vec![fid];
    let mut seen_set: HashSet<u64> = HashSet::new();
    seen_set.insert(fid.to_bits());
    let mut todo = vec![fid];
    while let Some(cur) = todo.pop() {
        let f = match def.faces.get(cur) {
            Some(f) => f,
            None => continue,
        };
        for k in face_keys(f) {
            if let Some(list) = by_edge.get(&k) {
                for g in list {
                    if seen_set.insert(g.to_bits()) {
                        seen.push(*g);
                        todo.push(*g);
                    }
                }
            }
        }
    }
    seen
}

fn face_pts(def: &Def, f: &cc_m3d::def::Face) -> Vec<P3> {
    f.loops.first().map(|l| l.iter().map(|v| vert(def, *v)).collect()).unwrap_or_default()
}

/// `pointOn(def, f)`: a point inside a face (the middle of its largest triangle), for a reference.
pub fn point_on(def: &Def, f: &cc_m3d::def::Face) -> P3 {
    let loops: Vec<Vec<P3>> = f.loops.iter().map(|l| l.iter().map(|v| vert(def, *v)).collect()).collect();
    let mut best: Option<Tri> = None;
    let mut area = -1.0;
    for t in face_triangles(&loops) {
        let a = len(cross(sub(t[1], t[0]), sub(t[2], t[0])));
        if a > area {
            area = a;
            best = Some(t);
        }
    }
    match best {
        Some(b) => [(b[0][0] + b[1][0] + b[2][0]) / 3.0, (b[0][1] + b[1][1] + b[2][1]) / 3.0, (b[0][2] + b[1][2] + b[2][2]) / 3.0],
        None => f.loops.first().and_then(|l| l.first()).map(|v| vert(def, *v)).unwrap_or([f64::NAN; 3]),
    }
}

/// `defaultFrom(def)`: the largest surface of the solid (a curved wall counts whole): where a new build-up is measured from
/// until a face is picked.
pub fn default_from(def: &Def) -> Option<From3> {
    let mut best: Option<f64> = None;
    let mut area = 0.0;
    let mut seen: HashSet<u64> = HashSet::new();
    for fid in def.faces.keys() {
        if seen.contains(&fid.to_bits()) {
            continue;
        }
        let mut sum = 0.0;
        let mut big: Option<f64> = None;
        let mut most = 0.0;
        for id in surface_faces(def, fid) {
            seen.insert(id.to_bits());
            let f = match def.faces.get(id) {
                Some(f) => f,
                None => continue,
            };
            let a = len(newell(&face_pts(def, f)));
            sum += a;
            if a > most {
                most = a;
                big = Some(id);
            }
        }
        if sum > area + 1e-12 {
            area = sum;
            best = big;
        }
    }
    let f = def.faces.get(best?)?;
    Some(From3 { p: point_on(def, f), n: unit(newell(&face_pts(def, f))) })
}

/// A ray: origin and direction.
#[derive(Clone, Copy, Debug)]
pub struct Ray {
    pub o: P3,
    pub d: P3,
}

/// `hitFace(def, wm, ray, keep)`: the face of a placed definition that a ray (world) meets first, leaving out points `keep`
/// refuses. → the point and normal in the definition's coordinates, or None when the ray misses it.
pub fn hit_face(def: &Def, wm: &M4, ray: &Ray, keep: Option<&dyn Fn(P3) -> bool>) -> Option<From3> {
    let mut best: Option<From3> = None;
    let mut near = f64::INFINITY;
    for f in def.faces.values() {
        let local: Vec<Vec<P3>> = f.loops.iter().map(|l| l.iter().map(|v| vert(def, *v)).collect()).collect();
        for t in face_triangles(&local) {
            let (a, b, c) = (apply(wm, t[0]), apply(wm, t[1]), apply(wm, t[2]));
            let ab = sub(b, a);
            let ac = sub(c, a);
            let pv = cross(ray.d, ac);
            let det = dot(ab, pv);
            if det.abs() < 1e-14 {
                continue;
            }
            let tv = sub(ray.o, a);
            let u = dot(tv, pv) / det;
            let qv = cross(tv, ab);
            let v = dot(ray.d, qv) / det;
            let s = dot(ac, qv) / det;
            if u < -1e-9 || v < -1e-9 || u + v > 1.0 + 1e-9 || !(s > 0.0) || s >= near {
                continue;
            }
            if let Some(k) = keep {
                if !k([ray.o[0] + ray.d[0] * s, ray.o[1] + ray.d[1] * s, ray.o[2] + ray.d[2] * s]) {
                    continue;
                }
            }
            near = s;
            let p = [
                t[0][0] * (1.0 - u - v) + t[1][0] * u + t[2][0] * v,
                t[0][1] * (1.0 - u - v) + t[1][1] * u + t[2][1] * v,
                t[0][2] * (1.0 - u - v) + t[1][2] * u + t[2][2] * v,
            ];
            let n = local.first().map(|l| unit(newell(l))).unwrap_or([f64::NAN; 3]);
            best = Some(From3 { p, n });
        }
    }
    best
}

/// A triangle of the curved reference surface: its corners and the outward normal at each.
#[derive(Clone, Debug, PartialEq)]
pub struct RefTri {
    pub v: Tri,
    pub n: Tri,
}

/// The reference surface of a placed solid: a flat one (point, normal) or triangles, and the deepest point of the solid.
#[derive(Clone, Debug, PartialEq)]
pub struct RefSurface {
    pub flat: Option<From3>,
    pub tris: Vec<RefTri>,
    pub total: f64,
}

/// `refSurface(def, wm, from)`: None when the face cannot be found.
pub fn ref_surface(def: &Def, wm: &M4, from: Option<&From3>) -> Option<RefSurface> {
    let fid = find_face(def, from)?;
    let solid = world_tris(def, wm);
    let at = |v: f64| apply(wm, vert(def, v));
    let ids = surface_faces(def, fid);
    let face_n = |id: f64| -> P3 {
        let pts: Vec<P3> =
            def.faces.get(id).map(|f| f.loops.first().map(|l| l.iter().map(|v| at(*v)).collect()).unwrap_or_default()).unwrap_or_default();
        let n = unit(newell(&pts));
        if solid.sign < 0.0 { [-n[0], -n[1], -n[2]] } else { n }
    };
    let normals: HashMap<u64, P3> = ids.iter().map(|id| (id.to_bits(), face_n(*id))).collect();
    let n0 = *normals.get(&fid.to_bits())?;
    let f0 = def.faces.get(fid)?;
    let p0 = at(*f0.loops.first()?.first()?);
    let flat = ids.iter().all(|id| {
        let n = match normals.get(&id.to_bits()) {
            Some(n) => *n,
            None => return false,
        };
        dot(n, n0) > 1.0 - 1e-10
            && def
                .faces
                .get(*id)
                .and_then(|f| f.loops.first())
                .map(|l| l.iter().all(|v| dot(n0, sub(at(*v), p0)).abs() < 1e-7))
                .unwrap_or(false)
    });
    let mut rf = RefSurface { flat: if flat { Some(From3 { p: p0, n: n0 }) } else { None }, tris: Vec::new(), total: 0.0 };
    if !flat {
        let mut sum: HashMap<u64, P3> = HashMap::new();
        let mut count: HashMap<u64, u32> = HashMap::new();
        for id in &ids {
            let l = match def.faces.get(*id).and_then(|f| f.loops.first()) {
                Some(l) => l,
                None => continue,
            };
            let n = normals.get(&id.to_bits()).copied().unwrap_or([f64::NAN; 3]);
            for i in 0..l.len() {
                let v = l[i];
                let a = unit(sub(at(l[(i + 1) % l.len()]), at(v)));
                let b = unit(sub(at(l[(i + l.len() - 1) % l.len()]), at(v)));
                let w = dot(a, b).clamp(-1.0, 1.0).acos();
                let s = sum.entry(v.to_bits()).or_insert([0.0; 3]);
                for k in 0..3 {
                    s[k] += n[k] * w;
                }
                *count.entry(v.to_bits()).or_insert(0) += 1;
            }
        }
        for id in &ids {
            let f = match def.faces.get(*id) {
                Some(f) => f,
                None => continue,
            };
            let l = match f.loops.first() {
                Some(l) => l,
                None => continue,
            };
            let nf = normals.get(&id.to_bits()).copied().unwrap_or([f64::NAN; 3]);
            let mut own: HashMap<u64, P3> = HashMap::new();
            for v in f.loops.iter().flatten() {
                own.insert(v.to_bits(), sum.get(&v.to_bits()).map(|s| unit(*s)).unwrap_or(nf));
            }
            for i in 0..l.len() {
                if count.get(&l[i].to_bits()).copied() != Some(1) {
                    continue;
                }
                let mut w: Option<P3> = None;
                let mut far = -1.0;
                for o in [l[(i + 1) % l.len()], l[(i + l.len() - 1) % l.len()]] {
                    if count.get(&o.to_bits()).copied().unwrap_or(0) < 2 {
                        continue;
                    }
                    let so = match sum.get(&o.to_bits()) {
                        Some(s) => unit(*s),
                        None => continue,
                    };
                    let d = 1.0 - dot(so, nf);
                    if d > far {
                        far = d;
                        w = Some(so);
                    }
                }
                if let Some(w) = w {
                    let c = 2.0 * dot(w, nf);
                    own.insert(l[i].to_bits(), unit([c * nf[0] - w[0], c * nf[1] - w[1], c * nf[2] - w[2]]));
                }
            }
            let loops_w: Vec<Vec<P3>> = f.loops.iter().map(|lp| lp.iter().map(|v| at(*v)).collect()).collect();
            let vids: Vec<f64> = f.loops.iter().flatten().copied().collect();
            let (_, idx) = face_tri_idx(&loops_w);
            for t in idx {
                if t.iter().any(|i| *i >= vids.len()) {
                    continue;
                }
                let nn = |k: usize| own.get(&vids[t[k]].to_bits()).copied().unwrap_or([f64::NAN; 3]);
                let pw = |k: usize| at(vids[t[k]]);
                rf.tris.push(RefTri { v: [pw(0), pw(1), pw(2)], n: [nn(0), nn(1), nn(2)] });
            }
        }
    }
    let mut done: HashSet<String> = HashSet::new();
    let flat_tris: Vec<P3> = solid.tris.iter().flatten().copied().collect();
    rf.total = deepest(&rf, &mut done, &flat_tris, 0.0);
    if !flat {
        let mut diag = 0.0;
        for k in 0..3 {
            let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
            for t in &solid.tris {
                for p in t {
                    lo = js::min(lo, p[k]);
                    hi = js::max(hi, p[k]);
                }
            }
            diag += (hi - lo) * (hi - lo);
        }
        let mut cand: Vec<P3> = Vec::new();
        for f in def.faces.values() {
            let l: Vec<P3> = f.loops.first().map(|l| l.iter().map(|v| at(*v)).collect()).unwrap_or_default();
            let c = [0, 1, 2].map(|k| l.iter().fold(0.0, |a, p| a + p[k]) / l.len() as f64);
            let loops_w: Vec<Vec<P3>> = f.loops.iter().map(|lp| lp.iter().map(|v| at(*v)).collect()).collect();
            if face_triangles(&loops_w).iter().any(|t| len(sub(c, nearest(c, t[0], t[1], t[2]).1)) < 1e-9) {
                cand.push(c);
            }
        }
        for t in refine(&solid.tris, js::max(diag.sqrt() / 16.0, 0.001)) {
            cand.extend_from_slice(&t);
        }
        let inner = deepest(&rf, &mut done, &cand, rf.total);
        if inner > rf.total * 1.25 + 1e-9 {
            rf.total = inner;
        }
    }
    Some(rf)
}

fn deepest(rf: &RefSurface, done: &mut HashSet<String>, pts: &[P3], from: f64) -> f64 {
    let mut d = from;
    for p in pts {
        if done.insert(vkey(*p)) {
            d = js::max(d, depth_at(rf, *p));
        }
    }
    d
}

/// Barycentric weights of the point of triangle abc nearest to p, and that point.
pub fn nearest(p: P3, a: P3, b: P3, c: P3) -> ([f64; 3], P3) {
    let ab = sub(b, a);
    let ac = sub(c, a);
    let ap = sub(p, a);
    let d1 = dot(ab, ap);
    let d2 = dot(ac, ap);
    let out = |u: f64, v: f64, w: f64| {
        ([u, v, w], [a[0] * u + b[0] * v + c[0] * w, a[1] * u + b[1] * v + c[1] * w, a[2] * u + b[2] * v + c[2] * w])
    };
    if d1 <= 0.0 && d2 <= 0.0 {
        return out(1.0, 0.0, 0.0);
    }
    let bp = sub(p, b);
    let d3 = dot(ab, bp);
    let d4 = dot(ac, bp);
    if d3 >= 0.0 && d4 <= d3 {
        return out(0.0, 1.0, 0.0);
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let v = d1 / (d1 - d3);
        return out(1.0 - v, v, 0.0);
    }
    let cp = sub(p, c);
    let d5 = dot(ab, cp);
    let d6 = dot(ac, cp);
    if d6 >= 0.0 && d5 <= d6 {
        return out(0.0, 0.0, 1.0);
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let w = d2 / (d2 - d6);
        return out(1.0 - w, 0.0, w);
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && d4 - d3 >= 0.0 && d5 - d6 >= 0.0 {
        let w = (d4 - d3) / (d4 - d3 + (d5 - d6));
        return out(0.0, 1.0 - w, w);
    }
    let den = va + vb + vc;
    out(va / den, vb / den, vc / den)
}

/// `depthAt(ref, q)`: the depth of q below the reference surface (positive inward). NaN with no surface at all.
pub fn depth_at(rf: &RefSurface, q: P3) -> f64 {
    if let Some(f) = &rf.flat {
        return dot(sub(f.p, q), f.n);
    }
    let mut best: Option<([f64; 3], P3)> = None;
    let mut tri: Option<&RefTri> = None;
    let mut bd = f64::INFINITY;
    for t in &rf.tris {
        let h = nearest(q, t.v[0], t.v[1], t.v[2]);
        let d = len(sub(q, h.1));
        if d < bd {
            bd = d;
            best = Some(h);
            tri = Some(t);
        }
    }
    let (w, x, tri) = match (best, tri) {
        (Some(b), Some(t)) => (b.0, b.1, t),
        _ => return f64::NAN,
    };
    let mut s = x;
    let mut nn = [0.0; 3];
    for i in 0..3 {
        let n = tri.n[i];
        let off = dot(sub(x, tri.v[i]), n);
        for k in 0..3 {
            s[k] -= 0.5 * w[i] * off * n[k];
            nn[k] += w[i] * n[k];
        }
    }
    dot(sub(s, q), unit(nn))
}

// ---------------------------------------------------------------------------
// the layers and the bands

/// One depth range of a build-up.
#[derive(Clone, Debug, PartialEq)]
pub struct Interval {
    pub d0: f64,
    pub d1: f64,
    pub material: Option<String>,
    pub name: String,
    /// index of the layer, -1 = what is left over
    pub layer: i64,
    pub thickness: f64,
}

/// `intervals(buildUp, total, flip)`: the depth ranges of a build-up on a solid `total` deep.
pub fn intervals(build_up: &BuildUp, total: f64, flip: bool) -> Vec<Interval> {
    let mut l: Vec<(usize, &Layer)> = build_up.layers.iter().enumerate().collect();
    if flip {
        l.reverse();
    }
    let r = l.iter().position(|(_, x)| x.thickness == Thick::Rest);
    let mut out: Vec<Interval> = Vec::new();
    let mut at = 0.0;
    let th = |x: &Layer| match x.thickness {
        Thick::M(t) => t,
        Thick::Rest => 0.0,
    };
    let mut push = |out: &mut Vec<Interval>, layer: Option<(usize, &Layer)>, d0: f64, d1: f64| {
        out.push(Interval {
            d0,
            d1,
            material: layer.and_then(|(_, x)| x.material.clone()),
            name: layer.and_then(|(_, x)| x.name.clone()).unwrap_or_default(),
            layer: layer.map(|(i, _)| i as i64).unwrap_or(-1),
            thickness: 0.0,
        });
    };
    match r {
        None => {
            for x in &l {
                push(&mut out, Some(*x), at, at + th(x.1));
                at += th(x.1);
            }
            if at < total - 1e-9 {
                push(&mut out, None, at, total);
            }
        }
        Some(r) => {
            for x in &l[..r] {
                push(&mut out, Some(*x), at, at + th(x.1));
                at += th(x.1);
            }
            let after: f64 = l[r + 1..].iter().map(|x| th(x.1)).fold(0.0, |s, v| s + v);
            let mut back = js::max(at, total - after);
            push(&mut out, Some(l[r]), at, back);
            for x in &l[r + 1..] {
                push(&mut out, Some(*x), back, back + th(x.1));
                back += th(x.1);
            }
        }
    }
    let mut live: Vec<Interval> = out.into_iter().filter(|i| js::min(i.d1, total) - i.d0 > 1e-9).collect();
    for i in live.iter_mut() {
        i.thickness = js::min(i.d1, total) - i.d0;
    }
    if let Some(f) = live.first_mut() {
        f.d0 = f64::NEG_INFINITY;
    }
    if let Some(l) = live.last_mut() {
        l.d1 = f64::INFINITY;
    }
    live
}

fn mid(a: P3, b: P3) -> P3 {
    [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0, (a[2] + b[2]) / 2.0]
}

/// `refine(tris, L)`: split triangles until no edge is longer than L; an edge is split by its own length, so neighbours
/// stay joined.
pub fn refine(tris: &[Tri], l: f64) -> Vec<Tri> {
    let mut out: Vec<Tri> = Vec::new();
    let mut todo: Vec<Tri> = tris.to_vec();
    let l2 = l * l;
    let long = |a: P3, b: P3| (a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2) > l2;
    while let Some(t) = todo.pop() {
        let s = [long(t[0], t[1]), long(t[1], t[2]), long(t[2], t[0])];
        let n = s.iter().filter(|x| **x).count();
        if n == 0 || out.len() + todo.len() > 60000 {
            out.push(t);
            continue;
        }
        if n == 3 {
            let (a, b, c) = (t[0], t[1], t[2]);
            let (ab, bc, ca) = (mid(a, b), mid(b, c), mid(c, a));
            todo.push([a, ab, ca]);
            todo.push([ab, b, bc]);
            todo.push([ca, bc, c]);
            todo.push([ab, bc, ca]);
        } else {
            let r = if n == 1 { s.iter().position(|x| *x).unwrap_or(0) } else { (s.iter().position(|x| !*x).unwrap_or(0) + 1) % 3 };
            let (a, b, c) = (t[r], t[(r + 1) % 3], t[(r + 2) % 3]);
            let ab = mid(a, b);
            if n == 1 {
                todo.push([a, ab, c]);
                todo.push([ab, b, c]);
            } else {
                let bc = mid(b, c);
                todo.push([ab, b, bc]);
                todo.push([a, ab, bc]);
                todo.push([a, bc, c]);
            }
        }
    }
    out
}

/// A corner with its depth.
#[derive(Clone, Copy, Debug)]
pub struct DepthPt {
    pub p: P3,
    pub d: f64,
}

/// `clipDepth(poly, at, sign)`: keep the part of a polygon with sign*(d - at) >= 0.
pub fn clip_depth(poly: &[DepthPt], at: f64, sign: f64) -> Vec<DepthPt> {
    let mut out = Vec::new();
    for i in 0..poly.len() {
        let a = poly[i];
        let b = poly[(i + 1) % poly.len()];
        let sa = sign * (a.d - at);
        let sb = sign * (b.d - at);
        if sa >= 0.0 {
            out.push(a);
        }
        if (sa > 0.0 && sb < 0.0) || (sa < 0.0 && sb > 0.0) {
            let (x, y) = if vkey(a.p) < vkey(b.p) { (a, b) } else { (b, a) };
            let t = (at - x.d) / (y.d - x.d);
            out.push(DepthPt {
                p: [x.p[0] + (y.p[0] - x.p[0]) * t, x.p[1] + (y.p[1] - x.p[1]) * t, x.p[2] + (y.p[2] - x.p[2]) * t],
                d: at,
            });
        }
    }
    out
}

/// `polysArea(polys, n)`: the area of flat polygons that share the unit normal n.
pub fn polys_area(polys: &[Vec<P3>], n: P3) -> f64 {
    polys.iter().fold(0.0, |s, p| s + dot(newell(p), n) / 2.0)
}

/// One depth range's polygons of a cap (`iv` indexes the interval list).
#[derive(Clone, Debug, PartialEq)]
pub struct Band {
    pub iv: usize,
    pub polys: Vec<Vec<P3>>,
}

/// What `split_cap` makes: the bands and the lines where one band meets the next (ax,ay,az,bx,by,bz, ...).
#[derive(Clone, Debug, PartialEq)]
pub struct Split {
    pub bands: Vec<Band>,
    pub lines: Vec<f64>,
}

/// `splitCap(tris, ref, ivs, n)`: a flat cap (triangles facing n) split by the depth ranges.
pub fn split_cap(tris: &[Tri], rf: &RefSurface, ivs: &[Interval], n: P3) -> Split {
    let mut work: Vec<Tri> = tris.to_vec();
    if rf.flat.is_none() {
        let mut area = 0.0;
        for t in tris {
            area += len(cross(sub(t[1], t[0]), sub(t[2], t[0]))) / 2.0;
        }
        let mut thin = f64::INFINITY;
        for i in ivs {
            thin = js::min(thin, if i.d0.is_finite() && i.d1.is_finite() { i.d1 - i.d0 } else { f64::INFINITY });
        }
        let lim = js::min(0.08, if thin.is_finite() { js::max(thin, 0.02) * 2.0 } else { 0.08 });
        work = refine(tris, js::max(lim, (area / 4000.0).sqrt()));
    }
    let mut bands: Vec<Band> = (0..ivs.len()).map(|iv| Band { iv, polys: Vec::new() }).collect();
    let mut lines: Vec<f64> = Vec::new();
    let mut memo: HashMap<String, f64> = HashMap::new();
    for t in &work {
        let pp: Vec<DepthPt> = t
            .iter()
            .map(|p| {
                let k = vkey(*p);
                let d = *memo.entry(k).or_insert_with(|| depth_at(rf, *p));
                DepthPt { p: *p, d }
            })
            .collect();
        let lo = js::min(js::min(pp[0].d, pp[1].d), pp[2].d);
        let hi = js::max(js::max(pp[0].d, pp[1].d), pp[2].d);
        for b in bands.iter_mut() {
            let iv = &ivs[b.iv];
            if iv.d0 > hi || iv.d1 < lo {
                continue;
            }
            let mut poly = pp.clone();
            if iv.d0.is_finite() && lo < iv.d0 {
                poly = clip_depth(&poly, iv.d0, 1.0);
            }
            if iv.d1.is_finite() && hi > iv.d1 {
                poly = clip_depth(&poly, iv.d1, -1.0);
            }
            if poly.len() < 3 {
                continue;
            }
            let pts: Vec<P3> = poly.iter().map(|q| q.p).collect();
            if !(dot(newell(&pts), n).abs() > 1e-12) {
                continue;
            }
            b.polys.push(pts);
            if iv.d1.is_finite() {
                for i in 0..poly.len() {
                    let a = poly[i];
                    let c = poly[(i + 1) % poly.len()];
                    if (a.d - iv.d1).abs() < 1e-9 && (c.d - iv.d1).abs() < 1e-9 && vkey(a.p) != vkey(c.p) {
                        lines.extend_from_slice(&a.p);
                        lines.extend_from_slice(&c.p);
                    }
                }
            }
        }
    }
    bands.retain(|b| !b.polys.is_empty());
    Split { bands, lines }
}

/// `outline(polys)`: the boundary loops of polygons that share edges (holes run the other way): the closed outline of a band.
pub fn outline(polys: &[Vec<P3>]) -> Vec<Vec<P3>> {
    // insertion-ordered maps, as the JS Maps are
    let mut dir_idx: HashMap<String, usize> = HashMap::new();
    let mut dir: Vec<(String, String, u32)> = Vec::new();
    let mut at: HashMap<String, P3> = HashMap::new();
    for p in polys {
        for k in 0..p.len() {
            let a = p[k];
            let b = p[(k + 1) % p.len()];
            let (ka, kb) = (vkey(a), vkey(b));
            if ka == kb {
                continue;
            }
            at.insert(ka.clone(), a);
            at.insert(kb.clone(), b);
            let key = format!("{}>{}", ka, kb);
            match dir_idx.get(&key) {
                Some(i) => dir[*i].2 += 1,
                None => {
                    dir_idx.insert(key, dir.len());
                    dir.push((ka, kb, 1));
                }
            }
        }
    }
    let count = |a: &str, b: &str| dir_idx.get(&format!("{}>{}", a, b)).map(|i| dir[*i].2).unwrap_or(0);
    let mut out_idx: HashMap<String, usize> = HashMap::new();
    let mut out: Vec<(String, Vec<String>)> = Vec::new();
    for (a, b, c) in &dir {
        let net = *c as i64 - count(b, a) as i64;
        for _ in 0..net.max(0) {
            let i = match out_idx.get(a) {
                Some(i) => *i,
                None => {
                    out_idx.insert(a.clone(), out.len());
                    out.push((a.clone(), Vec::new()));
                    out.len() - 1
                }
            };
            out[i].1.push(b.clone());
        }
    }
    let mut loops: Vec<Vec<P3>> = Vec::new();
    for si in 0..out.len() {
        let start = out[si].0.clone();
        while !out[si].1.is_empty() {
            let mut lp: Vec<P3> = Vec::new();
            if let Some(p) = at.get(&start) {
                lp.push(*p);
            }
            let mut cur = match out[si].1.pop() {
                Some(c) => c,
                None => break,
            };
            let mut guard = 0;
            while cur != start && guard < 200000 {
                guard += 1;
                if let Some(p) = at.get(&cur) {
                    lp.push(*p);
                }
                let ni = match out_idx.get(&cur) {
                    Some(i) => *i,
                    None => break,
                };
                match out[ni].1.pop() {
                    Some(c) => cur = c,
                    None => break,
                }
            }
            if lp.len() >= 3 {
                loops.push(lp);
            }
        }
    }
    loops
}

/// Everything a placed solid with a build-up needs.
#[derive(Clone, Debug)]
pub enum Layered {
    /// names no known build-up, or is no solid
    None,
    /// the face it is measured from is gone (the object then shows one fill)
    Lost,
    Info(Box<LayerInfo>),
}

#[derive(Clone, Debug)]
pub struct LayerInfo {
    pub build_up: BuildUp,
    pub rf: RefSurface,
    pub ivs: Vec<Interval>,
    pub tris: Vec<Tri>,
}

/// `layered(model, def, wm, assign)`
pub fn layered(build_ups: &[BuildUp], def: &Def, wm: &M4, assign: Option<&Assign>) -> Layered {
    let a = match assign {
        Some(a) => a,
        None => return Layered::None,
    };
    let b = match build_up_by_name(build_ups, &a.name) {
        Some(b) => b,
        None => return Layered::None,
    };
    if !is_solid(def) {
        return Layered::None;
    }
    let rf = match ref_surface(def, wm, a.from.as_ref()) {
        Some(r) => r,
        None => return Layered::Lost,
    };
    let ivs = intervals(b, rf.total, a.flip);
    Layered::Info(Box::new(LayerInfo { build_up: b.clone(), rf, ivs, tris: world_tris(def, wm).tris }))
}

/// A cap of a layered solid cut by one plane, split into bands.
#[derive(Clone, Debug, PartialEq)]
pub struct CapBands {
    pub plane: usize,
    pub n: P3,
    pub bands: Vec<Band>,
    pub lines: Vec<f64>,
}

/// `capBands(info, planes)`: the caps of a layered solid cut by planes (kept: n·q <= d), split into bands.
pub fn cap_bands(info: &LayerInfo, planes: &[Plane]) -> Vec<CapBands> {
    let input: Vec<CutPoly> = info.tris.iter().map(|t| CutPoly::new(0.0, t.to_vec(), None)).collect();
    let polys = cut_polys(&input, planes);
    let mut order: Vec<usize> = Vec::new();
    let mut by: HashMap<usize, Vec<Tri>> = HashMap::new();
    for p in polys {
        if let Some(c) = p.cap {
            if !by.contains_key(&c) {
                order.push(c);
            }
            if p.pts.len() >= 3 {
                by.entry(c).or_default().push([p.pts[0], p.pts[1], p.pts[2]]);
            } else {
                by.entry(c).or_default();
            }
        }
    }
    let mut out = Vec::new();
    for c in order {
        if let (Some(tris), Some(pl)) = (by.get(&c), planes.get(c)) {
            let s = split_cap(tris, &info.rf, &info.ivs, pl.n);
            out.push(CapBands { plane: c, n: pl.n, bands: s.bands, lines: s.lines });
        }
    }
    out
}

/// `volumeOfPolys(polys, o)`
pub fn volume_of_polys(polys: &[CutPoly], o: P3) -> f64 {
    let mut v = 0.0;
    for p in polys {
        for i in 1..p.pts.len().saturating_sub(1) {
            v += dot(sub(p.pts[0], o), cross(sub(p.pts[i], o), sub(p.pts[i + 1], o)));
        }
    }
    v / 6.0
}

/// The volume of each depth range.
#[derive(Clone, Debug, PartialEq)]
pub struct Volumes {
    pub vols: Vec<f64>,
    pub total: f64,
    pub about: bool,
}

/// `volumes(info)`: flat reference: the solid clipped by the two planes (exact); curved: the band areas of level slices
/// added up (two Gauss points between the heights of the corners).
pub fn volumes(info: &LayerInfo) -> Volumes {
    let solid: Vec<CutPoly> = info.tris.iter().map(|t| CutPoly::new(0.0, t.to_vec(), None)).collect();
    let o = info.tris.first().map(|t| t[0]).unwrap_or([f64::NAN; 3]);
    let total = volume_of_polys(&solid, o);
    let vols: Vec<f64>;
    if let Some(fl) = &info.rf.flat {
        let (p, n) = (fl.p, fl.n);
        let c = dot(p, n);
        vols = info
            .ivs
            .iter()
            .map(|iv| {
                let mut planes = Vec::new();
                if iv.d0.is_finite() {
                    planes.push(Plane { n, d: c - iv.d0 });
                }
                if iv.d1.is_finite() {
                    planes.push(Plane { n: [-n[0], -n[1], -n[2]], d: iv.d1 - c });
                }
                volume_of_polys(&cut_polys(&solid, &planes), o)
            })
            .collect();
    } else {
        let mut zs: Vec<f64> = Vec::new();
        for t in &info.tris {
            for q in t {
                let z = js::round(q[2] * 1e7) / 1e7;
                if !zs.contains(&z) {
                    zs.push(z);
                }
            }
        }
        zs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(core::cmp::Ordering::Equal));
        if let (Some(lo), Some(hi)) = (zs.first().copied(), zs.last().copied()) {
            if zs.len() > 9 {
                zs = (0..9).map(|i| lo + ((hi - lo) * i as f64) / 8.0).collect();
            }
        }
        let mut v = vec![0.0; info.ivs.len()];
        for i in 0..zs.len().saturating_sub(1) {
            let h = zs[i + 1] - zs[i];
            for g in [0.5 - 3f64.sqrt() / 6.0, 0.5 + 3f64.sqrt() / 6.0] {
                for cap in cap_bands(info, &[Plane { n: [0.0, 0.0, 1.0], d: zs[i] + h * g }]) {
                    for b in &cap.bands {
                        v[b.iv] += polys_area(&b.polys, cap.n) * (h / 2.0);
                    }
                }
            }
        }
        vols = v;
    }
    let sum = vols.iter().fold(0.0, |a, b| a + b);
    Volumes { vols, total, about: info.rf.flat.is_none() || (sum - total).abs() > 0.001 * total.abs() }
}
