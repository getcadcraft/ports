//! io/step/read.js (0.17.0): cc-step, STEP AP203 / AP214 / AP242 files to triangles: units, curves and surfaces, faces by
//! `step_tess`, faceted and tessellated faces, colours (styled items), the assembly structure (representation relationships,
//! mapped items), materials and densities, CSG trees (`step_csg`) and wire edges.
//!
//! Not ported: the `curves: true` mode (loose curves for a sketch: `emit`, `emitEdge`, `piece`, `between`, `paramOf`) and the
//! `onProgress` callback (a page's progress bar): [`ReadOpts::curves`] is refused with `step.err.not_ported`.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use cc_m3d::js;
use cc_m3d::jsmath::JsMath;

use crate::step_csg::{Tree, read_trees};
use crate::step_geom::{self as g, Curve, Frame, P3, Surface, dot, len, mul, norm, sub};
use crate::step_part21::{StepIndex, V, scan_step};
use crate::step_rec::{Ent, Records, at, num};
use crate::step_tess::{FaceOpts, Loop, earcut, edge_points, face_triangles};

pub const MAX_BYTES: usize = 300 * 1024 * 1024;
pub const MAX_ENTITIES: usize = 8_000_000;
pub const MAX_TRIANGLES: usize = 8_000_000;
pub const MAX_FACES: usize = 400_000;

/// A refusal: `Error` with `code` (step.err.*) and its fills.
#[derive(Clone, Debug)]
pub struct StepReadError {
    pub code: String,
    pub vars: Vec<(String, String)>,
    /// the CSG trees of a file that has no triangles (the JavaScript hangs them on the error)
    pub trees: Vec<Tree>,
}

fn fail<T>(code: &str, vars: &[(&str, String)]) -> Result<T, StepReadError> {
    Err(StepReadError {
        code: code.to_string(),
        vars: vars.iter().map(|(k, v)| ((*k).to_string(), v.clone())).collect(),
        trees: Vec::new(),
    })
}

/// `readStep`'s options.
#[derive(Clone, Copy, Debug, Default)]
pub struct ReadOpts {
    pub tol: Option<f64>,
    pub wires: bool,
    pub curves: bool,
    pub trees_only: bool,
    pub placements_only: bool,
}

/// A colour and its opacity (1 − transparency).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Style {
    pub rgb: [f64; 3],
    pub alpha: f64,
}

/// A face's elementary surface as plain numbers, placed like the positions.
#[derive(Clone, Debug, PartialEq)]
pub enum SurfSpec {
    Plane { n: P3, o: P3 },
    Cylinder { o: P3, d: P3, r: f64 },
    Cone { o: P3, d: P3, k: f64 },
    Sphere { c: P3, r: f64 },
    Torus { c: P3, d: P3, big_r: f64, r: f64 },
}

/// One occurrence on the way down to a placed solid.
#[derive(Clone, Debug, PartialEq)]
pub struct PathStep {
    pub k: String,
    pub rep: i64,
    pub n: Option<String>,
    pub full: bool,
}

/// One placed solid.
#[derive(Clone, Debug)]
pub struct SolidOut {
    pub name: String,
    pub kind: &'static str,
    pub positions: Vec<f64>,
    pub indices: Vec<u32>,
    pub tri_face: Vec<u32>,
    pub surfs: Vec<Option<SurfSpec>>,
    pub faces: usize,
    pub face_ids: Vec<Option<i64>>,
    pub face_names: Option<Vec<String>>,
    pub failed_faces: usize,
    pub solid: i64,
    pub t: [f64; 16],
    pub path: Vec<PathStep>,
    pub colour: Option<[f64; 3]>,
    pub alpha: Option<f64>,
    pub face_colours: Option<Vec<Option<[f64; 3]>>>,
    pub own_colour: Option<[f64; 3]>,
}

/// A wire edge: points (mm), three numbers each.
#[derive(Clone, Debug)]
pub struct WireOut {
    pub points: Vec<f64>,
}

/// `{ name, density? }`.
#[derive(Clone, Debug, PartialEq)]
pub struct Material {
    pub name: String,
    pub density: Option<f64>,
}

/// The counts of a read.
#[derive(Clone, Debug, Default)]
pub struct Counts {
    pub entities: usize,
    pub solids: usize,
    pub instances: usize,
    pub faces: usize,
    pub failed_faces: usize,
    pub triangles: usize,
    pub coloured: usize,
    pub wires: Option<usize>,
}

/// Where a solid stands (`placementsOnly`).
#[derive(Clone, Debug)]
pub struct Placement {
    pub solid: i64,
    pub t: [f64; 16],
    /// `None` for a solid no representation names (the JavaScript has no `path` there)
    pub path: Option<Vec<PathStep>>,
}

/// A note: a catalog key and its fills (`n` first).
pub type Note = (String, Vec<(String, String)>);

/// What `readStep` returns.
#[derive(Clone, Debug, Default)]
pub struct ReadOut {
    pub schema: String,
    pub schema_name: String,
    pub unit_mm: f64,
    pub angle: f64,
    pub uncertainty: Option<f64>,
    pub tol: f64,
    pub size: f64,
    pub solids: Vec<SolidOut>,
    pub notes: Vec<Note>,
    pub counts: Counts,
    pub material: Option<Material>,
    pub wires: Vec<WireOut>,
    pub trees: Vec<Tree>,
    /// `placementsOnly`: the instances, and nothing else is read
    pub placements: Option<Vec<Placement>>,
}

/// `note(key, vars)`: a note once, its `n` counted up when it repeats.
#[derive(Default)]
struct Notes(Vec<Note>);

impl Notes {
    fn note(&mut self, key: &str, vars: &[(&str, String)]) {
        if let Some(n) = self.0.iter_mut().find(|n| n.0 == key) {
            let cur = n.1.iter().find(|(k, _)| k == "n").map_or(f64::NAN, |(_, v)| js::str_num(v));
            let cur = if js::truthy(cur) { cur } else { 1.0 };
            let next = js::num_str(cur + 1.0);
            if let Some(slot) = n.1.iter_mut().find(|(k, _)| k == "n") {
                slot.1 = next;
            } else {
                n.1.insert(0, ("n".to_string(), next));
            }
            return;
        }
        let mut v: Vec<(String, String)> = vec![("n".to_string(), "1".to_string())];
        for (k, x) in vars {
            if let Some(slot) = v.iter_mut().find(|(kk, _)| kk == k) {
                slot.1 = x.clone();
            } else {
                v.push(((*k).to_string(), x.clone()));
            }
        }
        self.0.push((key.to_string(), v));
    }
}

// ---------------------------------------------------------------- material and density

fn prefix_factor(name: &str) -> Option<f64> {
    Some(match name {
        "EXA" => 1e18,
        "PETA" => 1e15,
        "TERA" => 1e12,
        "GIGA" => 1e9,
        "MEGA" => 1e6,
        "KILO" => 1e3,
        "HECTO" => 1e2,
        "DECA" => 10.0,
        "DECI" => 0.1,
        "CENTI" => 0.01,
        "MILLI" => 1e-3,
        "MICRO" => 1e-6,
        "NANO" => 1e-9,
        "PICO" => 1e-12,
        "FEMTO" => 1e-15,
        "ATTO" => 1e-18,
        _ => return None,
    })
}

/// `massOrLength`: a mass or length unit as (is_mass, k) (k = the unit in kg or m), or `None`.
pub fn mass_or_length(r: &Records, id: Option<i64>, depth: usize) -> Option<(bool, f64)> {
    let e = r.get(id)?;
    if depth > 3 {
        return None;
    }
    if let Some(si) = e.part("SI_UNIT") {
        let (prefix, name) = (at(si, 0), at(si, 1));
        let f = match prefix.enum_name() {
            Some(p) => prefix_factor(p).unwrap_or(f64::NAN),
            None => 1.0,
        };
        if !js::truthy(f) || !name.truthy() {
            return None;
        }
        if name.is_enum("GRAM") {
            return Some((true, f * 1e-3));
        }
        if name.is_enum("METRE") {
            return Some((false, f));
        }
        return None;
    }
    let cb = e.part("CONVERSION_BASED_UNIT")?;
    let m = r.deref(at(cb, 1))?;
    let mwu: Option<&[V]> = if m.ty().is_empty() { m.part("MEASURE_WITH_UNIT") } else { Some(m.params()) };
    let mwu = mwu.unwrap_or(&[]);
    let value = num(at(mwu, 0));
    let base = mass_or_length(r, at(mwu, 1).as_ref(), depth + 1);
    match base {
        Some((is_mass, k)) if value > 0.0 => Some((is_mass, value * k)),
        _ => None,
    }
}

/// `densityUnit`: kg/m³ per 1 of a derived density unit (mass¹ · length⁻³), or `None`.
pub fn density_unit(r: &Records, id: Option<i64>) -> Option<f64> {
    let e = r.get(id)?;
    let du = e.part("DERIVED_UNIT")?;
    let (mut factor, mut mass, mut length) = (1.0f64, 0.0f64, 0.0f64);
    let list: &[V] = match at(du, 0) {
        V::List(l) => &l[..l.len().min(8)],
        _ => &[],
    };
    for x in list {
        let el = r.deref(x)?;
        if !el.is("DERIVED_UNIT_ELEMENT") {
            return None;
        }
        let (is_mass, k) = mass_or_length(r, el.p(0).as_ref(), 0)?;
        let exp = num(el.p(1));
        if !exp.is_finite() {
            return None;
        }
        if is_mass {
            mass += exp;
        } else {
            length += exp;
        }
        factor *= k.jpow(exp);
    }
    if mass == 1.0 && length == -3.0 && factor > 0.0 { Some(factor) } else { None }
}

#[derive(Clone, Debug, Default)]
struct Mat {
    name: String,
    density: Option<f64>,
    no_unit: bool,
}

fn text60(x: &V) -> String {
    match x {
        V::Str(s) => {
            let t: String = s.chars().filter(|&c| !(c as u32 <= 0x1f || c as u32 == 0x7f)).collect();
            js::slice16(js::trim(&t), 60)
        }
        _ => String::new(),
    }
}

fn mat_entry(out: &mut Vec<(i64, Mat)>, pd: i64) -> &mut Mat {
    let i = match out.iter().position(|(k, _)| *k == pd) {
        Some(i) => i,
        None => {
            out.push((pd, Mat::default()));
            out.len() - 1
        }
    };
    &mut out[i].1
}

/// `materialsByProduct`: the file's materials, product definition id → material, in file order.
fn materials_by_product(r: &Records, designations: &[i64], property_reps: &[i64]) -> Vec<(i64, Mat)> {
    let mut out: Vec<(i64, Mat)> = Vec::new();
    let of = |id: Option<i64>| -> Option<i64> {
        let d = r.get(id)?;
        if d.is("PRODUCT_DEFINITION_SHAPE") {
            return d.p(2).as_ref();
        }
        if d.is("PRODUCT_DEFINITION") || d.is("PRODUCT_DEFINITION_WITH_ASSOCIATED_DOCUMENTS") { id } else { None }
    };
    for &id in designations {
        let Some(e) = r.get(Some(id)) else { continue };
        let name = text60(e.p(0));
        if name.is_empty() {
            continue;
        }
        if let Some(l) = e.p(1).as_list() {
            for x in l {
                if let Some(pd) = of(x.as_ref()) {
                    mat_entry(&mut out, pd).name = name.clone();
                }
            }
        }
    }
    for &id in property_reps {
        let Some(e) = r.get(Some(id)) else { continue };
        let (Some(def), Some(rep)) = (r.deref(e.p(0)), r.deref(e.p(1))) else { continue };
        if !def.is("PROPERTY_DEFINITION") {
            continue;
        }
        let Some(items) = rep.p(1).as_list() else { continue };
        let Some(pd) = of(def.p(2).as_ref()) else { continue };
        let about = [def.p(0), def.p(1), rep.p(0)].iter().map(|x| text60(x)).collect::<Vec<_>>().join(" ");
        for x in items.iter().take(16) {
            let Some(item) = r.deref(x) else { continue };
            let first: &V = match item.part("REPRESENTATION_ITEM") {
                Some(p) => at(p, 0),
                None => item.p(0),
            };
            let label = format!("{} {}", text60(first), about);
            let measure: Option<Vec<V>> = match item.part("MEASURE_WITH_UNIT") {
                Some(p) => Some(p.to_vec()),
                None => {
                    if item.is("MEASURE_REPRESENTATION_ITEM") {
                        Some(item.params().iter().skip(1).cloned().collect())
                    } else {
                        None
                    }
                }
            };
            if let Some(measure) = measure {
                let value = num(at(&measure, 0));
                if !label.to_lowercase().contains("density") || !(value > 0.0) {
                    continue;
                }
                let k = density_unit(r, at(&measure, 1).as_ref());
                let m = mat_entry(&mut out, pd);
                match k {
                    None => {
                        if m.density.is_none() {
                            m.no_unit = true;
                        }
                    }
                    Some(k) => {
                        m.density = Some(js::str_num(&js::to_precision(value * k / 1000.0, 12)));
                        m.no_unit = false;
                    }
                }
            } else if item.is("DESCRIPTIVE_REPRESENTATION_ITEM") && label.to_lowercase().contains("material name") {
                let m = mat_entry(&mut out, pd);
                let a = text60(item.p(1));
                let name = if a.is_empty() { text60(item.p(0)) } else { a };
                if m.name.is_empty() && !name.is_empty() {
                    m.name = name;
                }
            }
        }
    }
    out
}

/// `productOfSolid`: the product definition that holds a solid.
pub fn product_of_solid(r: &Records, ix: &StepIndex, solid: i64) -> Option<i64> {
    let mut holds: HashSet<i64> = HashSet::new();
    let (mut rels, mut sdrs): (Vec<i64>, Vec<i64>) = (Vec::new(), Vec::new());
    for i in 0..ix.count {
        let t = ix.type_name(i);
        let id = i64::from(ix.ids[i]);
        if t == "SHAPE_DEFINITION_REPRESENTATION" {
            sdrs.push(id);
        } else if t == "SHAPE_REPRESENTATION_RELATIONSHIP" || t == "REPRESENTATION_RELATIONSHIP" {
            rels.push(id);
        } else if t.ends_with("SHAPE_REPRESENTATION") {
            if let Some(e) = r.get(Some(id)) {
                if let Some(items) = e.p(1).as_list() {
                    if items.iter().any(|x| x.as_ref() == Some(solid)) {
                        holds.insert(id);
                    }
                }
            }
        }
    }
    for id in rels {
        let Some(e) = r.get(Some(id)) else { continue };
        let (a, b) = (e.p(2).as_ref(), e.p(3).as_ref());
        if a.is_some_and(|a| holds.contains(&a)) {
            if let Some(b) = b {
                holds.insert(b);
            }
        } else if b.is_some_and(|b| holds.contains(&b)) {
            if let Some(a) = a {
                holds.insert(a);
            }
        }
    }
    for id in sdrs {
        let Some(e) = r.get(Some(id)) else { continue };
        if !e.p(1).as_ref().is_some_and(|x| holds.contains(&x)) {
            continue;
        }
        if let Some(pds) = r.deref(e.p(0)) {
            if pds.is("PRODUCT_DEFINITION_SHAPE") {
                return pds.p(2).as_ref();
            }
        }
    }
    None
}

/// The material pick of a file: the first solid's material (else the file's first), and how many differ.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MaterialPick {
    pub material: Option<Material>,
    pub no_unit: bool,
    pub count: usize,
}

/// `pickMaterial`.
pub fn pick_material(r: &Records, ix: &StepIndex, designations: &[i64], property_reps: &[i64], solid: Option<i64>) -> MaterialPick {
    if designations.is_empty() && property_reps.is_empty() {
        return MaterialPick::default();
    }
    let by_pd = materials_by_product(r, designations, property_reps);
    let all: Vec<&(i64, Mat)> = by_pd.iter().filter(|(_, m)| !m.name.is_empty() || m.density.is_some() || m.no_unit).collect();
    let mut keys: HashSet<String> = HashSet::new();
    for (_, m) in &all {
        keys.insert(format!("{}|{}", m.name, m.density.map_or(String::new(), js::num_str)));
    }
    let count = keys.len();
    let Some(mut m) = all.first().map(|x| &x.1) else { return MaterialPick::default() };
    if count > 1 {
        if let Some(solid) = solid {
            if let Some(pd) = product_of_solid(r, ix, solid) {
                if let Some(own) = all.iter().find(|(k, _)| *k == pd) {
                    m = &own.1;
                }
            }
        }
    }
    MaterialPick { material: Some(Material { name: m.name.clone(), density: m.density }), no_unit: m.no_unit, count }
}

fn is_solid_type(t: &str) -> bool {
    matches!(
        t,
        "MANIFOLD_SOLID_BREP"
            | "BREP_WITH_VOIDS"
            | "FACETED_BREP"
            | "SHELL_BASED_SURFACE_MODEL"
            | "TESSELLATED_SOLID"
            | "TESSELLATED_SHELL"
    )
}

/// `readStepMaterial(input)`: just the material of a STEP file.
pub fn read_step_material(bytes: &[u8]) -> MaterialPick {
    if bytes.len() > MAX_BYTES {
        return MaterialPick::default();
    }
    let Ok(ix) = scan_step(bytes) else { return MaterialPick::default() };
    if ix.count > MAX_ENTITIES {
        return MaterialPick::default();
    }
    let (mut designations, mut property_reps) = (Vec::new(), Vec::new());
    let mut solid: Option<i64> = None;
    for i in 0..ix.count {
        let t = ix.type_name(i);
        let id = i64::from(ix.ids[i]);
        if t == "MATERIAL_DESIGNATION" {
            designations.push(id);
        } else if t == "PROPERTY_DEFINITION_REPRESENTATION" {
            property_reps.push(id);
        } else if solid.is_none() && matches!(t, "MANIFOLD_SOLID_BREP" | "BREP_WITH_VOIDS" | "FACETED_BREP" | "TESSELLATED_SOLID") {
            solid = Some(id);
        }
    }
    let r = Records::new(bytes, &ix);
    pick_material(&r, &ix, &designations, &property_reps, solid)
}

/// `schemaOf(name)`: the schema family from FILE_SCHEMA.
pub fn schema_of(name: &str) -> &'static str {
    let s = name.to_uppercase();
    if s.contains("AP242") || s.contains("MANAGED_MODEL_BASED_3D_ENGINEERING") {
        return "AP242";
    }
    if s.contains("AUTOMOTIVE_DESIGN") || s.contains("AP214") {
        return "AP214";
    }
    if s.contains("CONFIG_CONTROL_DESIGN") || s.contains("AP203") || s.contains("CONFIGURATION_CONTROLLED_3D_DESIGN") {
        return "AP203";
    }
    "other"
}

// ---------------------------------------------------------------- the geometry reader

type Memo<T> = RefCell<HashMap<i64, Option<T>>>;

struct Rd<'a> {
    r: &'a Records<'a>,
    unit_mm: f64,
    angle: f64,
    points: Memo<P3>,
    dirs: Memo<P3>,
    places: Memo<Frame>,
    curves: Memo<Rc<Curve>>,
    surfaces: Memo<Rc<Surface>>,
}

fn is_int(v: &V) -> Option<f64> {
    match v {
        V::Num(x) if x.is_finite() && x.fract() == 0.0 => Some(*x),
        _ => None,
    }
}

impl Rd<'_> {
    fn once<T: Clone>(memo: &Memo<T>, id: i64, f: impl FnOnce() -> Option<T>) -> Option<T> {
        if let Some(v) = memo.borrow().get(&id) {
            return v.clone();
        }
        memo.borrow_mut().insert(id, None);
        let v = f();
        memo.borrow_mut().insert(id, v.clone());
        v
    }

    fn point(&self, id: Option<i64>) -> Option<P3> {
        let id = id?;
        Self::once(&self.points, id, || {
            let e = self.r.get(Some(id))?;
            if !e.is("CARTESIAN_POINT") {
                return None;
            }
            let c = e.p(1).as_list()?;
            if c.len() < 2 || !c.iter().all(|x| x.fin().is_some()) {
                return None;
            }
            let f = |i: usize| c.get(i).and_then(V::fin).unwrap_or(0.0);
            Some([f(0) * self.unit_mm, f(1) * self.unit_mm, f(2) * self.unit_mm])
        })
    }
    fn dir(&self, id: Option<i64>) -> Option<P3> {
        let id = id?;
        Self::once(&self.dirs, id, || {
            let e = self.r.get(Some(id))?;
            if !e.is("DIRECTION") {
                return None;
            }
            let c = e.p(1).as_list()?;
            if c.len() < 2 || !c.iter().all(|x| x.fin().is_some()) {
                return None;
            }
            let f = |i: usize| c.get(i).and_then(V::fin).unwrap_or(0.0);
            let d = [f(0), f(1), f(2)];
            if len(d) > 0.0 { Some(norm(d)) } else { None }
        })
    }
    fn dir_opt(&self, v: &V) -> Option<P3> {
        if v.truthy() { self.dir(v.as_ref()) } else { None }
    }
    fn place3(&self, id: Option<i64>) -> Option<Frame> {
        let id = id?;
        Self::once(&self.places, id, || {
            let e = self.r.get(Some(id))?;
            if e.is("AXIS2_PLACEMENT_3D") {
                let o = self.point(e.p(1).as_ref())?;
                return Some(g::frame(o, self.dir_opt(e.p(2)), self.dir_opt(e.p(3))));
            }
            if e.is("AXIS2_PLACEMENT_2D") {
                let o = self.point(e.p(1).as_ref())?;
                return Some(g::frame(o, None, self.dir_opt(e.p(2))));
            }
            None
        })
    }

    /// `knotsOf(p, n, params, kind)`: the explicit knots, or those a uniform / quasi-uniform / Bézier form implies.
    fn knots_of(p: usize, n: usize, params: &[V], kind: &str) -> Option<Vec<f64>> {
        if kind == "with_knots" {
            let (mults, knots) = (at(params, 0).as_list()?, at(params, 1).as_list()?);
            if mults.len() != knots.len() {
                return None;
            }
            let mut m: Vec<f64> = Vec::new();
            for x in mults {
                let v = is_int(x)?;
                if v < 0.0 || v > p as f64 + 1.0 {
                    return None;
                }
                m.push(v);
            }
            let mut k: Vec<f64> = Vec::new();
            for x in knots {
                k.push(x.fin()?);
            }
            return Some(g::expand_knots(&k, &m));
        }
        let m = n + p + 2;
        match kind {
            "bezier" => {
                let mut out = vec![0.0; p + 1];
                out.extend(vec![1.0; m.saturating_sub(p + 1)]);
                Some(out)
            }
            "quasi" => Some((0..m).map(|i| js::min(js::max(i as f64 - p as f64, 0.0), n as f64 - p as f64 + 1.0)).collect()),
            _ => Some((0..m).map(|i| i as f64 - p as f64).collect()),
        }
    }

    fn curve(&self, id: Option<i64>, depth: usize) -> Option<Rc<Curve>> {
        let id = id?;
        Self::once(&self.curves, id, || {
            let e = self.r.get(Some(id))?;
            if depth > 8 {
                return None;
            }
            match e.ty() {
                "LINE" => {
                    let p = self.point(e.p(1).as_ref());
                    let v = self.r.deref(e.p(2));
                    let d = match &v {
                        Some(v) if v.is("VECTOR") => self.dir(v.p(1).as_ref()),
                        _ => None,
                    };
                    Some(Rc::new(g::line(p?, d?)))
                }
                "CIRCLE" => {
                    let f = self.place3(e.p(1).as_ref());
                    let r = num(e.p(2)) * self.unit_mm;
                    match f {
                        Some(f) if r > 0.0 => Some(Rc::new(g::circle(f, r))),
                        _ => None,
                    }
                }
                "ELLIPSE" => {
                    let f = self.place3(e.p(1).as_ref());
                    let (a, b) = (num(e.p(2)) * self.unit_mm, num(e.p(3)) * self.unit_mm);
                    match f {
                        Some(f) if a > 0.0 && b > 0.0 => Some(Rc::new(g::ellipse(f, a, b))),
                        _ => None,
                    }
                }
                "POLYLINE" => {
                    let l = e.p(1).as_list().unwrap_or(&[]);
                    let pts: Vec<Option<P3>> = l.iter().map(|x| self.point(x.as_ref())).collect();
                    if pts.len() >= 2 && pts.iter().all(|p| p.is_some()) {
                        Some(Rc::new(g::polyline(pts.into_iter().flatten().collect())))
                    } else {
                        None
                    }
                }
                "TRIMMED_CURVE" | "SURFACE_CURVE" | "SEAM_CURVE" | "INTERSECTION_CURVE" | "BOUNDED_SURFACE_CURVE" => {
                    self.curve(e.p(1).as_ref(), depth + 1)
                }
                "B_SPLINE_CURVE_WITH_KNOTS" | "BEZIER_CURVE" | "UNIFORM_CURVE" | "QUASI_UNIFORM_CURVE" => {
                    let (p, list, closed) = (e.p(1), e.p(2), e.p(4));
                    let pts: Vec<Option<P3>> = list.as_list().unwrap_or(&[]).iter().map(|x| self.point(x.as_ref())).collect();
                    let pd = is_int(p)?;
                    if !(1.0..=25.0).contains(&pd) || pts.len() < 2 || !pts.iter().all(|x| x.is_some()) {
                        return None;
                    }
                    let p = pd as usize;
                    let kind = match e.ty() {
                        "B_SPLINE_CURVE_WITH_KNOTS" => "with_knots",
                        "BEZIER_CURVE" => "bezier",
                        "QUASI_UNIFORM_CURVE" => "quasi",
                        _ => "uniform",
                    };
                    let pts: Vec<P3> = pts.into_iter().flatten().collect();
                    let u = Self::knots_of(p, pts.len() - 1, e.params().get(6..).unwrap_or(&[]), kind)?;
                    g::bspline_curve(p, pts, u, None, closed.is_enum("T")).map(Rc::new)
                }
                "" => {
                    let bs = e.part("B_SPLINE_CURVE")?;
                    let (p, list, closed) = (at(bs, 0), at(bs, 1), at(bs, 3));
                    let pts: Vec<Option<P3>> = list.as_list().unwrap_or(&[]).iter().map(|x| self.point(x.as_ref())).collect();
                    let pd = is_int(p)?;
                    if !(1.0..=25.0).contains(&pd) || pts.len() < 2 || !pts.iter().all(|x| x.is_some()) {
                        return None;
                    }
                    let p = pd as usize;
                    let pts: Vec<P3> = pts.into_iter().flatten().collect();
                    let n = pts.len() - 1;
                    let u = match e.part("B_SPLINE_CURVE_WITH_KNOTS") {
                        Some(wk) => Self::knots_of(p, n, wk, "with_knots"),
                        None => {
                            let kind = if e.has("BEZIER_CURVE") {
                                "bezier"
                            } else if e.has("QUASI_UNIFORM_CURVE") {
                                "quasi"
                            } else {
                                "uniform"
                            };
                            Self::knots_of(p, n, &[], kind)
                        }
                    };
                    let w = match e.part("RATIONAL_B_SPLINE_CURVE") {
                        Some(rat) => {
                            let wv = at(rat, 0);
                            if wv.truthy() {
                                let l = wv.as_list()?;
                                if l.len() != pts.len() || !l.iter().all(|w| w.fin().is_some_and(|w| w > 0.0)) {
                                    return None;
                                }
                                Some(l.iter().filter_map(V::fin).collect::<Vec<f64>>())
                            } else {
                                None
                            }
                        }
                        None => None,
                    };
                    g::bspline_curve(p, pts, u?, w, closed.is_enum("T")).map(Rc::new)
                }
                _ => None,
            }
        })
    }

    fn surface(&self, id: Option<i64>, depth: usize) -> Option<Rc<Surface>> {
        let id = id?;
        Self::once(&self.surfaces, id, || {
            let e = self.r.get(Some(id))?;
            if depth > 6 {
                return None;
            }
            let f = || self.place3(e.p(1).as_ref());
            match e.ty() {
                "PLANE" => f().map(|f| Rc::new(g::plane(f))),
                "CYLINDRICAL_SURFACE" => {
                    let (f, r) = (f(), num(e.p(2)) * self.unit_mm);
                    match f {
                        Some(f) if r > 0.0 => Some(Rc::new(g::cylinder(f, r))),
                        _ => None,
                    }
                }
                "CONICAL_SURFACE" => {
                    let (f, r, a) = (f(), num(e.p(2)) * self.unit_mm, num(e.p(3)) * self.angle);
                    match f {
                        Some(f) if r.is_finite() && a.abs() > 0.0 && a.abs() < std::f64::consts::PI / 2.0 => {
                            Some(Rc::new(g::cone(f, r, a)))
                        }
                        _ => None,
                    }
                }
                "SPHERICAL_SURFACE" => {
                    let (f, r) = (f(), num(e.p(2)) * self.unit_mm);
                    match f {
                        Some(f) if r > 0.0 => Some(Rc::new(g::sphere(f, r))),
                        _ => None,
                    }
                }
                "TOROIDAL_SURFACE" | "DEGENERATE_TOROIDAL_SURFACE" => {
                    let (f, big, r) = (f(), num(e.p(2)) * self.unit_mm, num(e.p(3)) * self.unit_mm);
                    match f {
                        Some(f) if big > 0.0 && r > 0.0 => Some(Rc::new(g::torus(f, big, r))),
                        _ => None,
                    }
                }
                "SURFACE_OF_REVOLUTION" => {
                    let c = self.curve(e.p(1).as_ref(), 0);
                    let ax = self.r.deref(e.p(2));
                    let (c, ax) = (c?, ax?);
                    if !ax.is("AXIS1_PLACEMENT") {
                        return None;
                    }
                    let o = self.point(ax.p(1).as_ref())?;
                    let z = if ax.p(2).truthy() { self.dir(ax.p(2).as_ref())? } else { [0.0, 0.0, 1.0] };
                    Some(Rc::new(g::revolution(c, o, z)))
                }
                "SURFACE_OF_LINEAR_EXTRUSION" => {
                    let c = self.curve(e.p(1).as_ref(), 0);
                    let v = self.r.deref(e.p(2));
                    let (c, v) = (c?, v?);
                    if !v.is("VECTOR") {
                        return None;
                    }
                    let d = self.dir(v.p(1).as_ref())?;
                    let m = num(v.p(2)) * self.unit_mm;
                    if m.is_finite() { Some(Rc::new(g::extrusion(c, mul(d, m)))) } else { None }
                }
                "OFFSET_SURFACE" => {
                    let b = self.surface(e.p(1).as_ref(), depth + 1);
                    let d = num(e.p(2)) * self.unit_mm;
                    match b {
                        Some(b) if d.is_finite() => Some(Rc::new(g::offset((*b).clone(), d))),
                        _ => None,
                    }
                }
                "RECTANGULAR_TRIMMED_SURFACE" => self.surface(e.p(1).as_ref(), depth + 1),
                "B_SPLINE_SURFACE_WITH_KNOTS" | "BEZIER_SURFACE" | "UNIFORM_SURFACE" | "QUASI_UNIFORM_SURFACE" => self.bs_surface(&e, None),
                "" => {
                    let bs = e.part("B_SPLINE_SURFACE")?;
                    self.bs_surface(&e, Some(bs))
                }
                _ => None,
            }
        })
    }

    fn bs_surface(&self, e: &Ent, bs_part: Option<&[V]>) -> Option<Rc<Surface>> {
        let params: &[V] = match bs_part {
            Some(p) => p,
            None => e.params().get(1..).unwrap_or(&[]),
        };
        let (pu, pv, grid, cu, cv) = (at(params, 0), at(params, 1), at(params, 2), at(params, 4), at(params, 5));
        let (pu, pv) = (is_int(pu)?, is_int(pv)?);
        let grid = grid.as_list()?;
        if pu < 1.0 || pv < 1.0 || pu > 25.0 || pv > 25.0 || grid.len() < 2 {
            return None;
        }
        let rows: Vec<Vec<Option<P3>>> = grid
            .iter()
            .map(|row| match row {
                V::List(l) => l.iter().map(|x| self.point(x.as_ref())).collect(),
                _ => Vec::new(),
            })
            .collect();
        let w0 = rows[0].len();
        if rows.iter().any(|row| row.len() < 2 || row.len() != w0 || !row.iter().all(|x| x.is_some())) {
            return None;
        }
        let p: Vec<Vec<P3>> = rows.into_iter().map(|r| r.into_iter().flatten().collect()).collect();
        let (pu, pv) = (pu as usize, pv as usize);
        let wk: Option<Vec<V>> = match bs_part {
            Some(_) => e.part("B_SPLINE_SURFACE_WITH_KNOTS").map(|x| x.to_vec()),
            None => {
                if e.is("B_SPLINE_SURFACE_WITH_KNOTS") {
                    Some(e.params().get(8..).unwrap_or(&[]).to_vec())
                } else {
                    None
                }
            }
        };
        let (uu, uv);
        if let Some(wk) = wk {
            let (mu, mv, ku, kv) = (at(&wk, 0), at(&wk, 1), at(&wk, 2), at(&wk, 3));
            uu = Self::knots_of(pu, p.len() - 1, &[mu.clone(), ku.clone()], "with_knots");
            uv = Self::knots_of(pv, p[0].len() - 1, &[mv.clone(), kv.clone()], "with_knots");
        } else {
            let kind = if e.has("BEZIER_SURFACE") {
                "bezier"
            } else if e.has("QUASI_UNIFORM_SURFACE") {
                "quasi"
            } else {
                "uniform"
            };
            uu = Self::knots_of(pu, p.len() - 1, &[], kind);
            uv = Self::knots_of(pv, p[0].len() - 1, &[], kind);
        }
        let (uu, uv) = (uu?, uv?);
        let w = match e.part("RATIONAL_B_SPLINE_SURFACE") {
            Some(rat) => {
                let wv = at(rat, 0);
                if wv.truthy() {
                    let l = wv.as_list()?;
                    if l.len() != p.len() {
                        return None;
                    }
                    let mut w: Vec<Vec<f64>> = Vec::new();
                    for (i, row) in l.iter().enumerate() {
                        let row = row.as_list()?;
                        if row.len() != p[i].len() || !row.iter().all(|w| w.fin().is_some_and(|w| w > 0.0)) {
                            return None;
                        }
                        w.push(row.iter().filter_map(V::fin).collect());
                    }
                    Some(w)
                } else {
                    None
                }
            }
            None => None,
        };
        g::bspline_surface(pu, pv, p, uu, uv, w, cu.is_enum("T"), cv.is_enum("T")).map(Rc::new)
    }
}

// ---------------------------------------------------------------- units

struct Unit {
    length: bool,
    v: f64,
}

fn unit_of(r: &Records, id: Option<i64>, depth: usize) -> Option<Unit> {
    let e = r.get(id)?;
    if depth > 4 {
        return None;
    }
    if let Some(si) = e.part("SI_UNIT") {
        let (prefix, name) = (at(si, 0), at(si, 1));
        let f = match prefix.enum_name() {
            Some(p) => match p {
                "EXA" => 1e18,
                "PETA" => 1e15,
                "TERA" => 1e12,
                "GIGA" => 1e9,
                "MEGA" => 1e6,
                "KILO" => 1e3,
                "HECTO" => 100.0,
                "DECA" => 10.0,
                "DECI" => 0.1,
                "CENTI" => 0.01,
                "MILLI" => 1e-3,
                "MICRO" => 1e-6,
                "NANO" => 1e-9,
                "PICO" => 1e-12,
                _ => 1.0,
            },
            None => 1.0,
        };
        if name.is_enum("METRE") {
            return Some(Unit { length: true, v: f * 1000.0 });
        }
        if name.is_enum("RADIAN") {
            return Some(Unit { length: false, v: f });
        }
        return None;
    }
    if let Some(cb) = e.part("CONVERSION_BASED_UNIT") {
        let mwu = r.deref(at(cb, 1))?;
        let params: &[V] = if !mwu.ty().is_empty() { mwu.params() } else { mwu.part("MEASURE_WITH_UNIT").unwrap_or(&[]) };
        let v = num(at(params, 0));
        let b = unit_of(r, at(params, 1).as_ref(), depth + 1)?;
        if !v.is_finite() {
            return None;
        }
        return Some(Unit { length: b.length, v: v * b.v });
    }
    None
}

// ---------------------------------------------------------------- colours

fn unit01(x: f64) -> f64 {
    if x.is_finite() { x.clamp(0.0, 1.0) } else { f64::NAN }
}

fn pre_colour(n: &str) -> Option<[f64; 3]> {
    Some(match n {
        "red" => [1.0, 0.0, 0.0],
        "green" => [0.0, 1.0, 0.0],
        "blue" => [0.0, 0.0, 1.0],
        "yellow" => [1.0, 1.0, 0.0],
        "cyan" => [0.0, 1.0, 1.0],
        "magenta" => [1.0, 0.0, 1.0],
        "black" => [0.0, 0.0, 0.0],
        "white" => [1.0, 1.0, 1.0],
        _ => return None,
    })
}

fn colour_of(r: &Records, id: Option<i64>) -> Option<[f64; 3]> {
    let c = r.get(id)?;
    if c.is("COLOUR_RGB") {
        let rgb = [unit01(num(c.p(1))), unit01(num(c.p(2))), unit01(num(c.p(3)))];
        return if rgb.iter().all(|x| x.is_finite()) { Some(rgb) } else { None };
    }
    if c.is("DRAUGHTING_PRE_DEFINED_COLOUR") || c.is("PRE_DEFINED_COLOUR") {
        let n = match c.p(0) {
            V::Str(s) => js::trim(s).to_lowercase(),
            _ => String::new(),
        };
        return pre_colour(&n);
    }
    None
}

/// `styleColour(id, depth)`: the colour and opacity of a style record (any depth ≤ 8), or `None`.
fn style_colour(r: &Records, id: Option<i64>, depth: usize) -> Option<Style> {
    let s = r.get(id)?;
    if depth > 8 {
        return None;
    }
    let list = |v: &V| -> Vec<V> { v.as_list().map(|l| l.to_vec()).unwrap_or_default() };
    match s.ty() {
        "PRESENTATION_STYLE_ASSIGNMENT" | "PRESENTATION_STYLE_BY_CONTEXT" => {
            for x in list(s.p(0)) {
                if let Some(c) = style_colour(r, x.as_ref(), depth + 1) {
                    return Some(c);
                }
            }
            None
        }
        "SURFACE_STYLE_USAGE" => style_colour(r, s.p(1).as_ref(), depth + 1),
        "SURFACE_SIDE_STYLE" => {
            let mut rgb: Option<[f64; 3]> = None;
            let mut alpha = 1.0f64;
            for x in list(s.p(1)) {
                let Some(c) = style_colour(r, x.as_ref(), depth + 1) else { continue };
                if rgb.is_none() || r.deref(&x).is_some_and(|e| e.is("SURFACE_STYLE_FILL_AREA")) {
                    rgb = Some(c.rgb);
                }
                alpha = js::min(alpha, c.alpha);
            }
            rgb.map(|rgb| Style { rgb, alpha })
        }
        "SURFACE_STYLE_FILL_AREA" => style_colour(r, s.p(0).as_ref(), depth + 1),
        "FILL_AREA_STYLE" => {
            for x in list(s.p(1)) {
                if let Some(c) = style_colour(r, x.as_ref(), depth + 1) {
                    return Some(c);
                }
            }
            None
        }
        "FILL_AREA_STYLE_COLOUR" | "SURFACE_STYLE_RENDERING" => colour_of(r, s.p(1).as_ref()).map(|rgb| Style { rgb, alpha: 1.0 }),
        "SURFACE_STYLE_RENDERING_WITH_PROPERTIES" => {
            let rgb = colour_of(r, s.p(1).as_ref())?;
            let mut alpha = 1.0;
            for x in list(s.p(2)) {
                if let Some(p) = r.deref(&x) {
                    if p.is("SURFACE_STYLE_TRANSPARENT") {
                        let t = num(p.p(0));
                        if t.is_finite() {
                            alpha = js::min(1.0, js::max(0.0, 1.0 - t));
                        }
                    }
                }
            }
            Some(Style { rgb, alpha })
        }
        _ => None,
    }
}

fn unit_key(c: &Option<Style>) -> String {
    match c {
        Some(c) => c.rgb.iter().map(|v| js::num_str(js::round(v * 255.0))).collect::<Vec<_>>().join(","),
        None => String::new(),
    }
}

// ---------------------------------------------------------------- 4 x 4 matrices (column-major)

type M4 = [f64; 16];
const I4: M4 = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];

fn m4(f: &Frame) -> M4 {
    [f.x[0], f.x[1], f.x[2], 0.0, f.y[0], f.y[1], f.y[2], 0.0, f.z[0], f.z[1], f.z[2], 0.0, f.o[0], f.o[1], f.o[2], 1.0]
}
fn mm(a: &M4, b: &M4) -> M4 {
    let mut r = [0.0; 16];
    for c in 0..4 {
        for rr in 0..4 {
            for k in 0..4 {
                r[c * 4 + rr] += a[k * 4 + rr] * b[c * 4 + k];
            }
        }
    }
    r
}
fn inv(m: &M4) -> M4 {
    let rr = [m[0], m[4], m[8], m[1], m[5], m[9], m[2], m[6], m[10]];
    let t = [m[12], m[13], m[14]];
    [
        rr[0],
        rr[1],
        rr[2],
        0.0,
        rr[3],
        rr[4],
        rr[5],
        0.0,
        rr[6],
        rr[7],
        rr[8],
        0.0,
        -(rr[0] * t[0] + rr[3] * t[1] + rr[6] * t[2]),
        -(rr[1] * t[0] + rr[4] * t[1] + rr[7] * t[2]),
        -(rr[2] * t[0] + rr[5] * t[1] + rr[8] * t[2]),
        1.0,
    ]
}

/// `placeSurf(s, T)`: an elementary surface moved by a rigid motion.
pub fn place_surf(s: &SurfSpec, t: &[f64; 16]) -> Option<SurfSpec> {
    let pt = |p: P3| {
        [
            t[0] * p[0] + t[4] * p[1] + t[8] * p[2] + t[12],
            t[1] * p[0] + t[5] * p[1] + t[9] * p[2] + t[13],
            t[2] * p[0] + t[6] * p[1] + t[10] * p[2] + t[14],
        ]
    };
    let dv = |d: P3| -> Option<P3> {
        let v =
            [t[0] * d[0] + t[4] * d[1] + t[8] * d[2], t[1] * d[0] + t[5] * d[1] + t[9] * d[2], t[2] * d[0] + t[6] * d[1] + t[10] * d[2]];
        let l = js::hypot3(v[0], v[1], v[2]);
        if l > 0.0 { Some([v[0] / l, v[1] / l, v[2] / l]) } else { None }
    };
    Some(match s {
        SurfSpec::Plane { n, o } => SurfSpec::Plane { n: dv(*n)?, o: pt(*o) },
        SurfSpec::Cylinder { o, d, r } => SurfSpec::Cylinder { o: pt(*o), d: dv(*d)?, r: *r },
        SurfSpec::Cone { o, d, k } => SurfSpec::Cone { o: pt(*o), d: dv(*d)?, k: *k },
        SurfSpec::Sphere { c, r } => SurfSpec::Sphere { c: pt(*c), r: *r },
        SurfSpec::Torus { c, d, big_r, r } => SurfSpec::Torus { c: pt(*c), d: dv(*d)?, big_r: *big_r, r: *r },
    })
}

/// `exactSurf(S)`: a face's surface as plain numbers when it is an elementary one.
pub fn exact_surf(s: &Surface) -> Option<SurfSpec> {
    use crate::step_geom::SKind;
    let f = s.f?;
    match s.kind {
        SKind::Plane => Some(SurfSpec::Plane { n: f.z, o: f.o }),
        SKind::Cylinder if s.r > 0.0 => Some(SurfSpec::Cylinder { o: f.o, d: f.z, r: s.r }),
        SKind::Cone if s.big_r.is_finite() && s.k.is_finite() && s.k.abs() > 1e-12 => {
            let va = -s.big_r / s.k;
            let apex = [f.o[0] + f.z[0] * va, f.o[1] + f.z[1] * va, f.o[2] + f.z[2] * va];
            if s.k > 0.0 {
                Some(SurfSpec::Cone { o: apex, d: f.z, k: s.k })
            } else {
                Some(SurfSpec::Cone { o: apex, d: [-f.z[0], -f.z[1], -f.z[2]], k: -s.k })
            }
        }
        SKind::Sphere if s.r > 0.0 => Some(SurfSpec::Sphere { c: f.o, r: s.r }),
        SKind::Torus if s.big_r > 0.0 && s.r > 0.0 => Some(SurfSpec::Torus { c: f.o, d: f.z, big_r: s.big_r, r: s.r }),
        _ => None,
    }
}

// ---------------------------------------------------------------- the reader

struct SolidMesh {
    kind: &'static str,
    name: String,
    pos: Vec<f64>,
    idx: Vec<u32>,
    tf: Vec<u32>,
    fsurf: Vec<Option<SurfSpec>>,
    face_ids: Vec<Option<i64>>,
    face_names: Vec<String>,
    faces: usize,
    failed: usize,
    style: Option<Style>,
    fstyle: Vec<Option<Style>>,
}

struct Inst {
    id: i64,
    t: M4,
    over: Option<Style>,
    path: Option<Vec<PathStep>>,
}

#[derive(Clone)]
struct Link {
    c: i64,
    t: M4,
    k: String,
    rel: i64,
    occ: Option<(String, bool)>,
}

struct St<'a> {
    rd: Rd<'a>,
    tol: f64,
    notes: Notes,
    counts: Counts,
    style_of: HashMap<i64, Style>,
    edge_cache: HashMap<i64, Option<Vec<P3>>>,
    last_surf: Option<Rc<Surface>>,
    solid_memo: HashMap<i64, Option<Rc<SolidMesh>>>,
}

fn type_or_q(e: Option<Rc<Ent>>) -> String {
    e.map_or("?".to_string(), |x| if x.ty().is_empty() { "?".to_string() } else { x.ty().to_string() })
}

impl St<'_> {
    fn vertex_pt(&self, id: Option<i64>) -> Option<P3> {
        let v = self.rd.r.get(id)?;
        if v.is("VERTEX_POINT") { self.rd.point(v.p(1).as_ref()) } else { None }
    }

    fn edge_pts(&mut self, id: i64) -> Option<Vec<P3>> {
        if let Some(v) = self.edge_cache.get(&id) {
            return v.clone();
        }
        let e = self.rd.r.get(Some(id));
        let mut pts: Option<Vec<P3>> = None;
        if let Some(e) = e {
            if e.is("EDGE_CURVE") {
                let a = self.vertex_pt(e.p(1).as_ref());
                let b = self.vertex_pt(e.p(2).as_ref());
                let c = self.rd.curve(e.p(3).as_ref(), 0);
                let same = !e.p(4).is_enum("F");
                match (a, b, &c) {
                    (Some(a), Some(b), Some(c)) => pts = Some(edge_points(c, a, b, same, self.tol)),
                    (Some(a), Some(b), None) => pts = Some(vec![a, b]),
                    _ => {}
                }
                if a.is_some() && b.is_some() && c.is_none() {
                    let ty = type_or_q(self.rd.r.deref(e.p(3)));
                    self.notes.note("step.note.unknown_curve", &[("type", ty)]);
                }
            }
        }
        self.edge_cache.insert(id, pts.clone());
        pts
    }

    /// The points of a loop and where an edge's second use starts (−1 for none).
    fn loop_pts(&mut self, id: Option<i64>) -> Option<(Vec<P3>, i64)> {
        let l = self.rd.r.get(id)?;
        if l.is("POLY_LOOP") {
            let pts: Vec<Option<P3>> = l.p(1).as_list().unwrap_or(&[]).iter().map(|x| self.rd.point(x.as_ref())).collect();
            return if pts.len() >= 3 && pts.iter().all(|p| p.is_some()) { Some((pts.into_iter().flatten().collect(), -1)) } else { None };
        }
        if l.is("VERTEX_LOOP") || !l.is("EDGE_LOOP") {
            return None;
        }
        let mut out: Vec<P3> = Vec::new();
        let mut seen: HashSet<i64> = HashSet::new();
        let mut seam2: i64 = -1;
        for oe in l.p(1).as_list().unwrap_or(&[]) {
            let o = self.rd.r.deref(oe)?;
            if !o.is("ORIENTED_EDGE") {
                return None;
            }
            let eid = o.p(3).as_ref()?;
            let mut pts = self.edge_pts(eid)?;
            if o.p(4).is_enum("F") {
                pts.reverse();
            }
            if seen.contains(&eid) && seam2 < 0 {
                seam2 = js::max(0.0, out.len() as f64 - 1.0) as i64;
            }
            seen.insert(eid);
            for p in pts.iter().skip(if out.is_empty() { 0 } else { 1 }) {
                out.push(*p);
            }
        }
        if out.len() > 1 && len(sub(out[0], out[out.len() - 1])) <= self.tol * 1e-2 {
            out.pop();
        }
        if out.len() < 2 {
            return None;
        }
        Some((out, seam2))
    }

    /// `flatFace(loops)`: a faceted B-rep's face, each loop in the outer loop's own plane.
    fn flat_face(loops: &[Loop]) -> Option<(Vec<P3>, Vec<[usize; 3]>)> {
        if loops.is_empty() {
            return None;
        }
        let outer_i = match loops.iter().position(|l| l.outer) {
            Some(i) => i,
            None => {
                let mut a = 0usize;
                for b in 1..loops.len() {
                    a = if loops[a].pts.len() >= loops[b].pts.len() { a } else { b };
                }
                a
            }
        };
        let op = &loops[outer_i].pts;
        let mut n = [0.0f64; 3];
        for i in 0..op.len() {
            let (a, b) = (op[i], op[(i + 1) % op.len()]);
            n[0] += (a[1] - b[1]) * (a[2] + b[2]);
            n[1] += (a[2] - b[2]) * (a[0] + b[0]);
            n[2] += (a[0] - b[0]) * (a[1] + b[1]);
        }
        if !(len(n) > 0.0) {
            return None;
        }
        let f = g::frame(op[0], Some(n), None);
        let mut pos: Vec<P3> = Vec::new();
        let mut p2: Vec<[f64; 2]> = Vec::new();
        let mut ring = |l: &Loop| -> Vec<usize> {
            l.pts
                .iter()
                .map(|p| {
                    pos.push(*p);
                    let d = sub(*p, f.o);
                    p2.push([dot(d, f.x), dot(d, f.y)]);
                    p2.len() - 1
                })
                .collect()
        };
        let mut o = ring(&loops[outer_i]);
        let mut holes: Vec<Vec<usize>> = Vec::new();
        for (i, l) in loops.iter().enumerate() {
            if i != outer_i {
                holes.push(ring(l));
            }
        }
        let area = |r: &[usize]| {
            let mut s = 0.0;
            for i in 0..r.len() {
                let (a, b) = (p2[r[i]], p2[r[(i + 1) % r.len()]]);
                s += a[0] * b[1] - b[0] * a[1];
            }
            s
        };
        if area(&o) < 0.0 {
            o.reverse();
        }
        for h in holes.iter_mut() {
            if area(h) > 0.0 {
                h.reverse();
            }
        }
        let tris = earcut(&p2, &o, &holes);
        Some((pos, tris))
    }

    /// AP242 tessellated faces: TRIANGULATED_FACE(name, coordinates, pnmax, normals, geometric_link, pnindex, triangles).
    fn add_tess_face(&mut self, f: &Ent, pos: &mut Vec<f64>, idx: &mut Vec<u32>) -> bool {
        let Some(cl) = self.rd.r.deref(f.p(1)) else { return false };
        if !cl.is("COORDINATES_LIST") {
            return false;
        }
        let Some(pts) = cl.p(2).as_list() else { return false };
        if pts.len() > 4 * MAX_TRIANGLES {
            return false;
        }
        let u = self.rd.unit_mm;
        let mut p: Vec<P3> = Vec::new();
        for c in pts {
            match c {
                V::List(l) if l.len() >= 3 && l.iter().all(|x| x.fin().is_some()) => {
                    p.push([l[0].fin().unwrap_or(0.0) * u, l[1].fin().unwrap_or(0.0) * u, l[2].fin().unwrap_or(0.0) * u])
                }
                _ => return false,
            }
        }
        let pnindex: Option<&[V]> = match f.p(5) {
            V::List(l) if !l.is_empty() => Some(l),
            _ => None,
        };
        let tris: Option<&[V]> = if f.is("TRIANGULATED_FACE") { f.p(6).as_list() } else { None };
        let Some(tris) = tris else {
            self.notes.note("step.note.complex_tess", &[]);
            return false;
        };
        let base = (pos.len() / 3) as i64;
        let map = |i: &V| -> i64 {
            let V::Num(ik) = i else { return -1 };
            let k = match pnindex {
                Some(pn) => {
                    let at_i = ik - 1.0;
                    if at_i.fract() != 0.0 || at_i < 0.0 {
                        return -1;
                    }
                    match pn.get(at_i as usize) {
                        Some(V::Num(x)) => *x,
                        _ => return -1,
                    }
                }
                None => *ik,
            };
            if k.fract() == 0.0 && k >= 1.0 && k <= p.len() as f64 { k as i64 - 1 } else { -1 }
        };
        let mut used: HashMap<i64, i64> = HashMap::new();
        let mut n = 0usize;
        for t in tris {
            let V::List(t) = t else { continue };
            if t.len() != 3 {
                continue;
            }
            let mut vid = |i: &V| -> i64 {
                let k = map(i);
                if k < 0 {
                    return -1;
                }
                if let Some(&v) = used.get(&k) {
                    return v;
                }
                let v = base + used.len() as i64;
                used.insert(k, v);
                pos.extend_from_slice(&p[k as usize]);
                v
            };
            let a = vid(&t[0]);
            let b = vid(&t[1]);
            let c = vid(&t[2]);
            if a < 0 || b < 0 || c < 0 {
                continue;
            }
            idx.extend_from_slice(&[a as u32, b as u32, c as u32]);
            n += 1;
        }
        self.counts.triangles += n;
        n > 0
    }

    /// `addFace(fid, pos, idx)`: the triangles of one face appended to (pos, idx).
    fn add_face(&mut self, fid: Option<i64>, pos: &mut Vec<f64>, idx: &mut Vec<u32>) -> Result<bool, StepReadError> {
        self.last_surf = None;
        let Some(f) = self.rd.r.get(fid) else { return Ok(false) };
        self.counts.faces += 1;
        if self.counts.faces > MAX_FACES {
            return fail("step.err.too_many_faces", &[("max", MAX_FACES.to_string())]);
        }
        let is_surf = f.is("ADVANCED_FACE") || f.is("FACE_SURFACE");
        if f.is("TRIANGULATED_FACE") || f.is("COMPLEX_TRIANGULATED_FACE") {
            return Ok(self.add_tess_face(&f, pos, idx));
        }
        if !is_surf && !f.is("FACE") {
            return Ok(false);
        }
        let bounds: Vec<Rc<Ent>> = f.p(1).as_list().unwrap_or(&[]).iter().filter_map(|b| self.rd.r.deref(b)).collect();
        let mut loops: Vec<Loop> = Vec::new();
        for b in &bounds {
            let Some((mut pts, mut seam2)) = self.loop_pts(b.p(1).as_ref()) else {
                if self.rd.r.deref(b.p(1)).is_some_and(|x| x.is("VERTEX_LOOP")) {
                    continue;
                }
                return Ok(false);
            };
            if b.p(2).is_enum("F") {
                // the JavaScript's `pts.slice().reverse()` drops the array's `seam2` property: a turned loop has none
                pts.reverse();
                seam2 = -1;
            }
            loops.push(Loop { pts, outer: b.is("FACE_OUTER_BOUND"), dir: 1.0, seam2 });
        }
        let (rpos, rtris): (Vec<P3>, Vec<[usize; 3]>);
        if is_surf {
            let Some(s) = self.rd.surface(f.p(2).as_ref(), 0) else {
                let ty = type_or_q(self.rd.r.deref(f.p(2)));
                self.notes.note("step.note.unknown_surface", &[("type", ty)]);
                return Ok(false);
            };
            let same = !f.p(3).is_enum("F");
            let Some(r) = face_triangles(&s, &loops, FaceOpts { same_sense: same, tol: self.tol, ..FaceOpts::default() }) else {
                return Ok(false);
            };
            self.last_surf = Some(s);
            for n in &r.notes {
                self.notes.note(n, &[]);
            }
            rpos = r.pos;
            rtris = r.tris;
        } else {
            match Self::flat_face(&loops) {
                Some((p, t)) => {
                    rpos = p;
                    rtris = t;
                }
                None => return Ok(false),
            }
        }
        if rtris.is_empty() {
            return Ok(false);
        }
        let base = (pos.len() / 3) as u32;
        for p in &rpos {
            pos.extend_from_slice(p);
        }
        for t in &rtris {
            idx.extend_from_slice(&[base + t[0] as u32, base + t[1] as u32, base + t[2] as u32]);
        }
        self.counts.triangles += rtris.len();
        if self.counts.triangles > MAX_TRIANGLES {
            return fail("step.err.too_many_triangles", &[("max", MAX_TRIANGLES.to_string())]);
        }
        Ok(true)
    }

    fn solid_mesh(&mut self, id: i64) -> Result<Option<Rc<SolidMesh>>, StepReadError> {
        if let Some(v) = self.solid_memo.get(&id) {
            return Ok(v.clone());
        }
        self.solid_memo.insert(id, None);
        let v = self.solid_mesh_build(id)?;
        self.solid_memo.insert(id, v.clone());
        Ok(v)
    }

    /// `solidMesh(id)`: a solid item → its kind, positions, indices, faces in its representation's coordinates.
    fn solid_mesh_build(&mut self, id: i64) -> Result<Option<Rc<SolidMesh>>, StepReadError> {
        let Some(e) = self.rd.r.get(Some(id)) else { return Ok(None) };
        let r = self.rd.r;
        let mut shells: Vec<Option<i64>> = Vec::new();
        let mut kind: &'static str = "brep";
        let mut turned: HashSet<i64> = HashSet::new();
        match e.ty() {
            "MANIFOLD_SOLID_BREP" => shells = vec![e.p(1).as_ref()],
            "BREP_WITH_VOIDS" => {
                shells.push(e.p(1).as_ref());
                for v in e.p(2).as_list().unwrap_or(&[]) {
                    match r.deref(v) {
                        Some(o) if o.is("ORIENTED_CLOSED_SHELL") => {
                            if o.p(3).is_enum("F") {
                                if let Some(s) = o.p(2).as_ref() {
                                    turned.insert(s);
                                }
                            }
                            shells.push(o.p(2).as_ref());
                        }
                        _ => shells.push(v.as_ref()),
                    }
                }
            }
            "FACETED_BREP" => {
                shells = vec![e.p(1).as_ref()];
                kind = "faceted";
            }
            "SHELL_BASED_SURFACE_MODEL" => {
                shells = e.p(1).as_list().unwrap_or(&[]).iter().map(|x| x.as_ref()).collect();
                kind = "surface";
            }
            "TESSELLATED_SOLID" | "TESSELLATED_SHELL" => kind = "tessellated",
            _ => return Ok(None),
        }
        let (mut pos, mut idx, mut tf): (Vec<f64>, Vec<u32>, Vec<u32>) = (Vec::new(), Vec::new(), Vec::new());
        let mut fsurf: Vec<Option<SurfSpec>> = Vec::new();
        let (mut faces, mut failed) = (0usize, 0usize);
        let mut face_ids: Vec<Option<i64>> = Vec::new();
        let mut face_shell: Vec<Option<i64>> = Vec::new();
        if kind == "tessellated" {
            for x in e.p(1).as_list().unwrap_or(&[]) {
                face_ids.push(x.as_ref());
            }
        }
        for sid in &shells {
            let Some(s) = r.get(*sid) else { continue };
            for f in s.p(1).as_list().unwrap_or(&[]) {
                face_ids.push(f.as_ref());
                face_shell.push(*sid);
            }
        }
        for fid in face_ids.clone() {
            faces += 1;
            let t0 = idx.len();
            let ok_f = self.add_face(fid, &mut pos, &mut idx)?;
            if !ok_f {
                failed += 1;
            }
            if ok_f && face_shell.get(faces - 1).copied().flatten().is_some_and(|s| turned.contains(&s)) {
                let mut k = t0;
                while k + 2 < idx.len() {
                    idx.swap(k + 1, k + 2);
                    k += 3;
                }
            }
            fsurf.push(if ok_f { self.last_surf.as_ref().and_then(|s| exact_surf(s)) } else { None });
            for _ in t0 / 3..idx.len() / 3 {
                tf.push((faces - 1) as u32);
            }
        }
        self.counts.failed_faces += failed;
        if failed > 0 {
            self.notes.note("step.note.faces_failed", &[("n", failed.to_string())]);
        }
        let fstyle: Vec<Option<Style>> = face_ids
            .iter()
            .enumerate()
            .map(|(i, fid)| {
                fid.and_then(|f| self.style_of.get(&f).copied())
                    .or_else(|| face_shell.get(i).copied().flatten().and_then(|s| self.style_of.get(&s).copied()))
            })
            .collect();
        let face_names: Vec<String> = face_ids
            .iter()
            .map(|fid| match r.get(*fid) {
                Some(f) if f.is("ADVANCED_FACE") || f.is("FACE_SURFACE") => f.p(0).as_str().unwrap_or("").to_string(),
                _ => String::new(),
            })
            .collect();
        Ok(Some(Rc::new(SolidMesh {
            kind,
            name: e.p(0).as_str().unwrap_or("").to_string(),
            pos,
            idx,
            tf,
            fsurf,
            face_ids,
            face_names,
            faces,
            failed,
            style: self.style_of.get(&id).copied(),
            fstyle,
        })))
    }
}

struct Asm<'a> {
    r: &'a Records<'a>,
    rd: &'a Rd<'a>,
    reps: Vec<(i64, Vec<i64>)>,
    rep_idx: HashMap<i64, usize>,
    grp: HashMap<i64, i64>,
    children: HashMap<i64, Vec<Link>>,
    style_of: &'a HashMap<i64, Style>,
    ctx_styles: &'a HashMap<i64, HashMap<i64, Style>>,
    instances: Vec<Inst>,
    deep: usize,
}

impl Asm<'_> {
    fn find(&mut self, mut x: i64) -> i64 {
        loop {
            let Some(&p) = self.grp.get(&x) else { return x };
            if p == x {
                return x;
            }
            let gp = self.grp.get(&p).copied().unwrap_or(p);
            self.grp.insert(x, gp);
            x = gp;
        }
    }

    /// `visit(g, T, depth, over, path, own)`.
    fn visit(
        &mut self,
        gr: i64,
        t: &M4,
        depth: usize,
        over: Option<Style>,
        path: &[PathStep],
        own: Option<&HashMap<i64, Style>>,
    ) -> Result<(), StepReadError> {
        if depth > 32 {
            self.deep += 1;
            return Ok(());
        }
        let reps: Vec<(i64, Vec<i64>)> = self.reps.clone();
        for (rid, items) in &reps {
            if self.find(*rid) != gr {
                continue;
            }
            for &it in items {
                let Some(e) = self.r.get(Some(it)) else { continue };
                if is_solid_type(e.ty()) {
                    let o = own.and_then(|m| m.get(&it).copied()).or(over);
                    self.instances.push(Inst { id: it, t: *t, over: o, path: Some(path.to_vec()) });
                } else if e.is("MAPPED_ITEM") {
                    let map = self.r.deref(e.p(1));
                    let tgt = self.rd.place3(e.p(2).as_ref());
                    let Some(map) = map else { continue };
                    if !map.is("REPRESENTATION_MAP") {
                        continue;
                    }
                    let org = self.rd.place3(map.p(0).as_ref());
                    let Some(sub2) = map.p(1).as_ref() else { continue };
                    if !self.rep_idx.contains_key(&sub2) {
                        continue;
                    }
                    let tm = match (org, tgt) {
                        (Some(o), Some(tg)) => mm(&m4(&tg), &inv(&m4(&o))),
                        _ => I4,
                    };
                    let g2 = self.find(sub2);
                    let ov = over.or_else(|| self.style_of.get(&it).copied());
                    let mut p2 = path.to_vec();
                    p2.push(PathStep { k: format!("m{it}"), rep: g2, n: None, full: false });
                    self.visit(g2, &mm(t, &tm), depth + 1, ov, &p2, own)?;
                }
            }
        }
        let kids: Vec<Link> = self.children.get(&gr).cloned().unwrap_or_default();
        for Link { c, t: tc, k, rel, occ } in kids {
            let mut p2 = path.to_vec();
            let (n, full) = match occ {
                Some((n, f)) => (Some(n), f),
                None => (None, false),
            };
            p2.push(PathStep { k, rep: c, n, full });
            let merged: Option<HashMap<i64, Style>> = self.ctx_styles.get(&rel).map(|cs| {
                let mut m: HashMap<i64, Style> = own.cloned().unwrap_or_default();
                for (a, b) in cs {
                    m.insert(*a, *b);
                }
                m
            });
            let own2 = if merged.is_some() { merged.as_ref() } else { own };
            self.visit(c, &mm(t, &tc), depth + 1, over, &p2, own2)?;
        }
        if self.instances.len() > 100_000 {
            return fail("step.err.too_many_instances", &[]);
        }
        Ok(())
    }
}

fn is_rep_type(t: &str) -> bool {
    matches!(
        t,
        "SHAPE_REPRESENTATION"
            | "ADVANCED_BREP_SHAPE_REPRESENTATION"
            | "MANIFOLD_SURFACE_SHAPE_REPRESENTATION"
            | "FACETED_BREP_SHAPE_REPRESENTATION"
            | "GEOMETRICALLY_BOUNDED_SURFACE_SHAPE_REPRESENTATION"
            | "TESSELLATED_SHAPE_REPRESENTATION"
            | "SHAPE_REPRESENTATION_WITH_PARAMETERS"
    )
}

fn refs(v: &V) -> Vec<i64> {
    v.as_list().unwrap_or(&[]).iter().filter_map(|x| x.as_ref()).collect()
}

struct TransLink {
    r1: Option<i64>,
    r2: Option<i64>,
    op: Option<i64>,
    rel: i64,
}

/// `readStep(input, opts)`.
pub fn read_step(bytes: &[u8], opts: ReadOpts) -> Result<ReadOut, StepReadError> {
    if bytes.len() > MAX_BYTES {
        return fail("step.err.too_big", &[("mb", js::num_str(js::round(MAX_BYTES as f64 / 1_048_576.0)))]);
    }
    let ix = match scan_step(bytes) {
        Ok(ix) => ix,
        Err(e) => {
            let code = if e.0.contains("ISO-10303-21") { "step.err.not_step" } else { "step.err.bad_file" };
            return fail(code, &[("why", e.0.clone())]);
        }
    };
    if ix.count > MAX_ENTITIES {
        return fail("step.err.too_many", &[("max", MAX_ENTITIES.to_string())]);
    }
    if opts.curves {
        return fail("step.err.not_ported", &[("what", "curves".to_string())]);
    }
    let r = Records::new(bytes, &ix);
    let mut notes = Notes::default();
    if !ix.errors.is_empty() {
        notes.note("step.note.damaged", &[("n", ix.errors.len().to_string())]);
    }
    let schema_name = ix.schema.clone();
    let schema = schema_of(&schema_name);
    if schema == "other" {
        notes.note("step.note.schema", &[("schema", js::slice16(&schema_name, 80))]);
    }
    let by_type =
        |want: &[&str]| -> Vec<i64> { (0..ix.count).filter(|&i| want.contains(&ix.type_name(i))).map(|i| i64::from(ix.ids[i])).collect() };

    // ---- units (GLOBAL_UNIT_ASSIGNED_CONTEXT: a length unit and a plane-angle unit)
    let (mut unit_mm, mut angle, mut uncertainty) = (1.0f64, 1.0f64, 0.0f64);
    {
        let mut seen = 0;
        let mut i = 0;
        while i < ix.count && seen < 1 {
            let ii = i;
            i += 1;
            if !ix.type_name(ii).is_empty() {
                continue;
            }
            let Some(e) = r.get(Some(i64::from(ix.ids[ii]))) else { continue };
            let Some(gp) = e.part("GLOBAL_UNIT_ASSIGNED_CONTEXT") else { continue };
            seen += 1;
            for u in at(gp, 0).as_list().unwrap_or(&[]) {
                if let Some(un) = unit_of(&r, u.as_ref(), 0) {
                    if un.length && un.v > 0.0 {
                        unit_mm = un.v;
                    }
                    if !un.length && un.v > 0.0 {
                        angle = un.v;
                    }
                }
            }
            if let Some(gu) = e.part("GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT") {
                for u in at(gu, 0).as_list().unwrap_or(&[]) {
                    let Some(m) = r.deref(u) else { continue };
                    let p: Option<&[V]> = match m.part("UNCERTAINTY_MEASURE_WITH_UNIT") {
                        Some(p) if !p.is_empty() => Some(p),
                        _ => m.part("MEASURE_WITH_UNIT"),
                    };
                    let Some(p) = p else { continue };
                    let v = num(at(p, 0));
                    if let Some(un) = unit_of(&r, at(p, 1).as_ref(), 0) {
                        if v > 0.0 && un.length && un.v > 0.0 {
                            uncertainty = v * un.v;
                        }
                    }
                }
            }
        }
        if seen == 0 {
            notes.note("step.note.no_units", &[]);
        }
    }
    let trees = read_trees(&r, &ix, unit_mm, angle);
    if opts.trees_only {
        return Ok(ReadOut {
            schema: schema.to_string(),
            schema_name,
            unit_mm,
            angle,
            trees,
            notes: notes.0,
            counts: Counts { entities: ix.count, ..Counts::default() },
            ..ReadOut::default()
        });
    }

    let rd = Rd {
        r: &r,
        unit_mm,
        angle,
        points: RefCell::new(HashMap::new()),
        dirs: RefCell::new(HashMap::new()),
        places: RefCell::new(HashMap::new()),
        curves: RefCell::new(HashMap::new()),
        surfaces: RefCell::new(HashMap::new()),
    };

    // ---- presentation: the colour of a solid, shell, face or mapped item (ISO 10303-46 styled items)
    let mut style_of: HashMap<i64, Style> = HashMap::new();
    let (mut designations, mut property_reps, mut occ_defs): (Vec<i64>, Vec<i64>, Vec<i64>) = (Vec::new(), Vec::new(), Vec::new());
    let mut ctx_styles: HashMap<i64, HashMap<i64, Style>> = HashMap::new();
    for i in 0..ix.count {
        let t = ix.type_name(i);
        let id = i64::from(ix.ids[i]);
        match t {
            "MATERIAL_DESIGNATION" => {
                designations.push(id);
                continue;
            }
            "PROPERTY_DEFINITION_REPRESENTATION" => {
                property_reps.push(id);
                continue;
            }
            "CONTEXT_DEPENDENT_SHAPE_REPRESENTATION" => {
                occ_defs.push(id);
                continue;
            }
            "CONTEXT_DEPENDENT_OVER_RIDING_STYLED_ITEM" => {
                let Some(e) = r.get(Some(id)) else { continue };
                let mut st = None;
                for x in e.p(1).as_list().unwrap_or(&[]) {
                    st = style_colour(&r, x.as_ref(), 0);
                    if st.is_some() {
                        break;
                    }
                }
                let (Some(st), Some(item)) = (st, e.p(2).as_ref()) else { continue };
                for x in e.p(4).as_list().unwrap_or(&[]) {
                    let Some(c) = x.as_ref() else { continue };
                    ctx_styles.entry(c).or_default().insert(item, st);
                }
                continue;
            }
            _ => {}
        }
        if t != "STYLED_ITEM" && t != "OVER_RIDING_STYLED_ITEM" {
            continue;
        }
        let Some(e) = r.get(Some(id)) else { continue };
        let Some(item) = e.p(2).as_ref() else { continue };
        if style_of.contains_key(&item) && t == "STYLED_ITEM" {
            continue;
        }
        let mut st = None;
        for x in e.p(1).as_list().unwrap_or(&[]) {
            st = style_colour(&r, x.as_ref(), 0);
            if st.is_some() {
                break;
            }
        }
        if let Some(st) = st {
            style_of.insert(item, st);
        }
    }

    // ---- the model's size, from its points: the chord tolerance
    let mut size = 0.0f64;
    let tol = match opts.tol {
        Some(t) => t,
        None => {
            let (mut lo, mut hi, mut n) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3], 0usize);
            for id in by_type(&["CARTESIAN_POINT"]) {
                if let Some(e) = r.get(Some(id)) {
                    if e.p(1).as_list().is_some_and(|c| c.len() == 2) {
                        continue;
                    }
                }
                let Some(p) = rd.point(Some(id)) else { continue };
                n += 1;
                for k in 0..3 {
                    lo[k] = js::min(lo[k], p[k]);
                    hi[k] = js::max(hi[k], p[k]);
                }
            }
            size = if n > 1 { js::hypot3(hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]) } else { 100.0 };
            if !(size > 0.0) {
                size = 100.0;
            }
            js::max(size * 4e-4, 1e-4)
        }
    };

    let mut st = St {
        rd,
        tol,
        notes,
        counts: Counts { entities: ix.count, ..Counts::default() },
        style_of,
        edge_cache: HashMap::new(),
        last_surf: None,
        solid_memo: HashMap::new(),
    };

    // ---- where the solids are: representations, their links and placements (ISO 10303-43)
    let mut reps: Vec<(i64, Vec<i64>)> = Vec::new();
    let mut rep_idx: HashMap<i64, usize> = HashMap::new();
    for i in 0..ix.count {
        let t = ix.type_name(i);
        let id = i64::from(ix.ids[i]);
        if is_rep_type(t) {
            if let Some(e) = r.get(Some(id)) {
                rep_idx.insert(id, reps.len());
                reps.push((id, refs(e.p(1))));
            }
        } else if t.is_empty() {
            if let Some(e) = r.get(Some(id)) {
                if e.part_types().iter().any(|p| is_rep_type(p)) {
                    if let Some(rp) = e.part("REPRESENTATION") {
                        rep_idx.insert(id, reps.len());
                        reps.push((id, refs(at(rp, 1))));
                    }
                }
            }
        }
    }
    let grp: HashMap<i64, i64> = reps.iter().map(|(k, _)| (*k, *k)).collect();
    let mut plain_links: Vec<(Option<i64>, Option<i64>)> = Vec::new();
    let mut trans_links: Vec<TransLink> = Vec::new();
    for i in 0..ix.count {
        let t = ix.type_name(i);
        let id = i64::from(ix.ids[i]);
        if t == "SHAPE_REPRESENTATION_RELATIONSHIP" || t == "REPRESENTATION_RELATIONSHIP" {
            if let Some(e) = r.get(Some(id)) {
                plain_links.push((e.p(2).as_ref(), e.p(3).as_ref()));
            }
        } else if t.is_empty() {
            let Some(e) = r.get(Some(id)) else { continue };
            let rr = e.part("REPRESENTATION_RELATIONSHIP");
            let rt = e.part("REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION");
            match (rr, rt) {
                (Some(rr), Some(rt)) => {
                    trans_links.push(TransLink { r1: at(rr, 2).as_ref(), r2: at(rr, 3).as_ref(), op: at(rt, 0).as_ref(), rel: id })
                }
                (Some(rr), None) => plain_links.push((at(rr, 2).as_ref(), at(rr, 3).as_ref())),
                _ => {}
            }
        }
    }
    let mut asm = Asm {
        r: &r,
        rd: &st.rd,
        reps,
        rep_idx,
        grp,
        children: HashMap::new(),
        style_of: &st.style_of,
        ctx_styles: &ctx_styles,
        instances: Vec::new(),
        deep: 0,
    };
    for (a, b) in &plain_links {
        if let (Some(a), Some(b)) = (a, b) {
            if asm.rep_idx.contains_key(a) && asm.rep_idx.contains_key(b) {
                let fa = asm.find(*a);
                let fb = asm.find(*b);
                asm.grp.insert(fa, fb);
            }
        }
    }
    // the name of the occurrence each placed link stands for (NEXT_ASSEMBLY_USAGE_OCCURRENCE)
    let mut occ_name: HashMap<i64, (String, bool)> = HashMap::new();
    for &id in &occ_defs {
        let Some(e) = r.get(Some(id)) else { continue };
        let Some(pds) = r.deref(e.p(1)) else { continue };
        if !pds.is("PRODUCT_DEFINITION_SHAPE") {
            continue;
        }
        let Some(nauo) = r.deref(pds.p(2)) else { continue };
        if nauo.is("NEXT_ASSEMBLY_USAGE_OCCURRENCE") {
            if let (Some(n), Some(k)) = (nauo.p(1).as_str(), e.p(0).as_ref()) {
                occ_name.insert(k, (n.to_string(), nauo.p(2).as_str() == Some("full")));
            }
        }
    }
    let mut is_child: HashSet<i64> = HashSet::new();
    let mut link_no = 0usize;
    let mut transform_notes = 0usize;
    for tl in &trans_links {
        let (Some(r1), Some(r2)) = (tl.r1, tl.r2) else { continue };
        if !asm.rep_idx.contains_key(&r1) || !asm.rep_idx.contains_key(&r2) {
            continue;
        }
        let mut t = I4;
        match r.get(tl.op) {
            Some(idt) if idt.is("ITEM_DEFINED_TRANSFORMATION") => {
                let a1 = asm.rd.place3(idt.p(2).as_ref());
                let a2 = asm.rd.place3(idt.p(3).as_ref());
                if let (Some(a1), Some(a2)) = (a1, a2) {
                    t = mm(&m4(&a2), &inv(&m4(&a1)));
                }
            }
            _ => transform_notes += 1,
        }
        let p = asm.find(r2);
        let c = asm.find(r1);
        let l = Link { c, t, k: format!("l{link_no}"), rel: tl.rel, occ: occ_name.get(&tl.rel).cloned() };
        link_no += 1;
        asm.children.entry(p).or_default().push(l);
        is_child.insert(c);
    }
    let mut groups: Vec<i64> = Vec::new();
    {
        let keys: Vec<i64> = asm.reps.iter().map(|(k, _)| *k).collect();
        let mut seen_g: HashSet<i64> = HashSet::new();
        for k in keys {
            let gk = asm.find(k);
            if seen_g.insert(gk) {
                groups.push(gk);
            }
        }
    }
    let mut visit_err: Option<StepReadError> = None;
    for gr in groups {
        if !is_child.contains(&gr) {
            if let Err(e) = asm.visit(gr, &I4, 0, None, &[], None) {
                visit_err = Some(e);
                break;
            }
        }
    }
    let deep = asm.deep;
    let mut instances = std::mem::take(&mut asm.instances);
    drop(asm);
    if let Some(e) = visit_err {
        return Err(e);
    }
    for _ in 0..transform_notes {
        st.notes.note("step.note.transform", &[]);
    }
    for _ in 0..deep {
        st.notes.note("step.note.deep", &[]);
    }
    // solids no representation names (a file with geometry only): placed as they are
    let placed: HashSet<i64> = instances.iter().map(|x| x.id).collect();
    for id in by_type(&[
        "MANIFOLD_SOLID_BREP",
        "BREP_WITH_VOIDS",
        "FACETED_BREP",
        "SHELL_BASED_SURFACE_MODEL",
        "TESSELLATED_SOLID",
        "TESSELLATED_SHELL",
    ]) {
        if !placed.contains(&id) {
            instances.push(Inst { id, t: I4, over: None, path: None });
        }
    }
    if opts.placements_only {
        let mut seen: HashSet<String> = HashSet::new();
        let mut out = Vec::new();
        for x in &instances {
            let k = format!("{}:{}", x.id, x.t.iter().map(|v| js::to_fixed(*v, 6)).collect::<Vec<_>>().join(","));
            if seen.insert(k) {
                out.push(Placement { solid: x.id, t: x.t, path: x.path.clone() });
            }
        }
        return Ok(ReadOut { placements: Some(out), ..ReadOut::default() });
    }

    // ---- the solids
    let mut seen_key: HashSet<String> = HashSet::new();
    let mut coloured = 0usize;
    let mut solids: Vec<SolidOut> = Vec::new();
    for inst in &instances {
        let k =
            format!("{}:{}:{}", inst.id, inst.t.iter().map(|v| js::to_fixed(*v, 6)).collect::<Vec<_>>().join(","), unit_key(&inst.over));
        if !seen_key.insert(k) {
            continue;
        }
        let Some(s) = st.solid_mesh(inst.id)? else { continue };
        if s.idx.is_empty() {
            continue;
        }
        let t = &inst.t;
        let mut pos = vec![0.0f64; s.pos.len()];
        let mut i = 0;
        while i + 2 < s.pos.len() {
            let (x, y, z) = (s.pos[i], s.pos[i + 1], s.pos[i + 2]);
            pos[i] = t[0] * x + t[4] * y + t[8] * z + t[12];
            pos[i + 1] = t[1] * x + t[5] * y + t[9] * z + t[13];
            pos[i + 2] = t[2] * x + t[6] * y + t[10] * z + t[14];
            i += 3;
        }
        // colours: its own (a mapped item's over it), and per face the ones that differ from it
        let own = inst.over.or(s.style);
        let key = unit_key(&own);
        let fc: Vec<Option<[f64; 3]>> = s.fstyle.iter().map(|c| c.filter(|c| unit_key(&Some(*c)) != key).map(|c| c.rgb)).collect();
        let any_face = fc.iter().any(|c| c.is_some());
        let (mut colour, mut alpha, mut face_colours, mut own_colour) = (None, None, None, None);
        if own.is_some() || any_face {
            coloured += 1;
            if let Some(o) = own {
                colour = Some(o.rgb);
                alpha = Some(o.alpha);
            }
            if any_face {
                face_colours = Some(fc);
            }
            if inst.over.is_some() {
                if let Some(ss) = s.style {
                    own_colour = Some(ss.rgb);
                }
            }
        }
        solids.push(SolidOut {
            name: s.name.clone(),
            kind: s.kind,
            positions: pos,
            indices: s.idx.clone(),
            tri_face: s.tf.clone(),
            surfs: s.fsurf.iter().map(|x| x.as_ref().and_then(|x| place_surf(x, t))).collect(),
            faces: s.faces,
            face_ids: s.face_ids.clone(),
            face_names: if s.face_names.iter().any(|n| !n.is_empty()) { Some(s.face_names.clone()) } else { None },
            failed_faces: s.failed,
            solid: inst.id,
            t: *t,
            path: inst.path.clone().unwrap_or_default(),
            colour,
            alpha,
            face_colours,
            own_colour,
        });
    }
    st.counts.solids = solids.iter().map(|s| s.solid).collect::<HashSet<_>>().len();
    st.counts.instances = solids.len();
    st.counts.coloured = coloured;

    // ---- { wires: true }: the edges of every edge-based wireframe model as polylines in mm
    let mut wires: Vec<WireOut> = Vec::new();
    if opts.wires {
        for id in by_type(&["EDGE_BASED_WIREFRAME_MODEL"]) {
            let Some(e) = r.get(Some(id)) else { continue };
            for set in e.p(1).as_list().unwrap_or(&[]) {
                let Some(set) = r.deref(set) else { continue };
                for x in set.p(1).as_list().unwrap_or(&[]) {
                    let mut eid = x.as_ref();
                    let mut flip = false;
                    if let Some(o) = r.get(eid) {
                        if o.is("ORIENTED_EDGE") {
                            eid = o.p(3).as_ref();
                            flip = o.p(4).is_enum("F");
                        }
                    }
                    match eid.and_then(|e| st.edge_pts(e)) {
                        Some(mut p) if p.len() >= 2 && p.iter().all(|q| q.iter().all(|x| x.is_finite())) => {
                            if flip {
                                p.reverse();
                            }
                            wires.push(WireOut { points: p.iter().flatten().copied().collect() });
                        }
                        _ => {
                            st.notes.note("step.note.unknown_curve", &[("type", "EDGE_CURVE".to_string())]);
                            continue;
                        }
                    }
                    if wires.len() > MAX_FACES {
                        return fail("step.err.too_many", &[("max", MAX_FACES.to_string())]);
                    }
                }
            }
        }
        st.counts.wires = Some(wires.len());
    }
    if solids.is_empty() && wires.is_empty() {
        let code = if st.counts.faces > 0 { "step.err.no_faces_built" } else { "step.err.no_solids" };
        return Err(StepReadError { code: code.to_string(), vars: Vec::new(), trees });
    }
    let got = pick_material(&r, &ix, &designations, &property_reps, solids.first().map(|s| s.solid));
    if got.no_unit {
        st.notes.note("step.note.material_no_unit", &[]);
    }
    if got.count > 1 {
        st.notes.note("step.note.materials", &[("n", got.count.to_string())]);
    }
    Ok(ReadOut {
        schema: schema.to_string(),
        schema_name,
        unit_mm,
        angle,
        uncertainty: if js::truthy(uncertainty) { Some(uncertainty) } else { None },
        tol,
        size,
        solids,
        notes: st.notes.0,
        counts: st.counts,
        material: got.material,
        wires,
        trees,
        placements: None,
    })
}
