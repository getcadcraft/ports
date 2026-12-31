//! ifc-welds.js (BimCraft 0.17.0, CVT.2): weld markers. A weld in an IFC file is often an IfcFastener with only its line (a curve, no body), so the
//! geometry pass draws nothing for it. This makes a MARKER for each: a plain six-sided rod along the file's weld line, thick enough to see and pick,
//! sized from the stated weld size. It is NOT the bead's shape. Markers are kept apart from the model's own meshes; nothing is written into the file.
//!
//! `weld_markers` takes the model's coordination matrix as an argument and returns the one it set (`recentre`), where the JavaScript asks and tells
//! the IFC API. A weld that fails to read goes to `no_line`, as the JavaScript's `catch` does.

use std::collections::{HashMap, HashSet};

use cc_io_ifc::geo::ctx::{GR, GeoCtx, enm, numd, ref_, refs, str_};
use cc_io_ifc::geo::curve::curve_points;
use cc_io_ifc::geo::math::{I4, M4, V3, mul, scaling, translation};
use cc_io_ifc::model::{Id, IfcFile, id_key};

pub const WELD_COLOR: [f64; 4] = [0.91, 0.35, 0.05, 1.0];
const SIDES: usize = 6;
const CURVES: [&str; 13] = [
    "IFCPOLYLINE",
    "IFCINDEXEDPOLYCURVE",
    "IFCCOMPOSITECURVE",
    "IFCCOMPOSITECURVEONSURFACE",
    "IFCTRIMMEDCURVE",
    "IFCCIRCLE",
    "IFCELLIPSE",
    "IFCBSPLINECURVEWITHKNOTS",
    "IFCRATIONALBSPLINECURVEWITHKNOTS",
    "IFCSURFACECURVE",
    "IFCINTERSECTIONCURVE",
    "IFCSEAMCURVE",
    "IFCOFFSETCURVE2D",
];
const YUP: M4 = [1.0, 0.0, 0.0, 0.0, 0.0, 0.0, -1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0];

/// `markerRadius(size)`: the radius in metres for a stated weld size in metres (0 = none stated): 3/4 of the size, kept between 3 and 25 mm.
pub fn marker_radius(size: f64) -> f64 {
    if size > 0.0 { crate::js::min(0.025, crate::js::max(0.003, size * 0.75)) } else { 0.004 }
}

/// `/\bweld/i.test(s)`: "weld" at the start of a word (ASCII word characters).
fn has_weld_word(s: &str) -> bool {
    let l = s.to_ascii_lowercase();
    let b = l.as_bytes();
    let w = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
    (0..b.len()).any(|i| b[i..].starts_with(b"weld") && (i == 0 || !w(b[i - 1])))
}

fn named(g: &GeoCtx<'_>, x: Option<Id>) -> GR<bool> {
    for a in ["Name", "ObjectType", "Description", "ElementType"] {
        let v = g.a(x, a)?;
        if str_(v).is_some_and(|s| has_weld_word(&s)) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// `weldTest(g, id)`: a weld by its predefined type, its names, or its type object's.
pub fn weld_test(g: &GeoCtx<'_>, id: Id) -> GR<bool> {
    let pt = enm(g.a(Some(id), "PredefinedType")?);
    if pt == Some("WELD") {
        return Ok(true);
    }
    if pt == Some("GLUE") || pt == Some("MORTAR") {
        return Ok(false);
    }
    if named(g, Some(id))? {
        return Ok(true);
    }
    let inv = g.f.inverse("IFCRELDEFINESBYTYPE", "RelatedObjects")?;
    for rel in inv.get(&id_key(id)).map(Vec::as_slice).unwrap_or(&[]) {
        let ty = g.ra(Some(*rel), "RelatingType")?;
        if ty.is_some() && (enm(g.a(ty, "PredefinedType")?) == Some("WELD") || named(g, ty)?) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// `statedSize(g, id, cache)`: the largest weld size the file states for this weld, in file units (0 = none): both sides of "Weld Properties", or
/// Pset_FastenerWeld.
pub fn stated_size(g: &GeoCtx<'_>, id: Id, cache: &mut HashMap<u64, f64>) -> GR<f64> {
    let mut best = 0.0;
    let inv = g.f.inverse("IFCRELDEFINESBYPROPERTIES", "RelatedObjects")?;
    for rel in inv.get(&id_key(id)).map(Vec::as_slice).unwrap_or(&[]) {
        let Some(ps) = g.ra(Some(*rel), "RelatingPropertyDefinition")? else {
            continue;
        };
        let v = match cache.get(&id_key(ps)) {
            Some(v) => *v,
            None => {
                let mut v = 0.0;
                let name = str_(g.a(Some(ps), "Name")?).map(|s| s.to_ascii_lowercase()).unwrap_or_default();
                // 0: none, 1: "size above/below line", 2: z / a / s
                let want = if name == "weld properties" {
                    1
                } else if name == "pset_fastenerweld" {
                    2
                } else {
                    0
                };
                if want != 0 {
                    for p in refs(g.a(Some(ps), "HasProperties")?) {
                        let pn = str_(g.a(Some(p), "Name")?).map(|s| s.to_ascii_lowercase()).unwrap_or_default();
                        let ok = if want == 1 {
                            pn == "size above line" || pn == "size below line"
                        } else {
                            pn == "z" || pn == "a" || pn == "s"
                        };
                        if !ok {
                            continue;
                        }
                        let n = numd(g.a(Some(p), "NominalValue")?, 0.0);
                        if n > v {
                            v = n;
                        }
                    }
                }
                cache.insert(id_key(ps), v);
                v
            }
        };
        if v > best {
            best = v;
        }
    }
    Ok(best)
}

/// One of a weld's lines, in its own placement's coordinates.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub pts: Vec<V3>,
    pub m: M4,
}

/// `linesOf(g, id)`: every curve of every representation (mapped items and curve sets followed).
pub fn lines_of(g: &mut GeoCtx<'_>, id: Id) -> GR<Vec<Line>> {
    let mut out: Vec<Line> = Vec::new();
    let Some(shape) = g.ra(Some(id), "Representation")? else {
        return Ok(out);
    };
    fn item(g: &mut GeoCtx<'_>, it: Option<Id>, m: &M4, depth: u32, out: &mut Vec<Line>) -> GR<()> {
        let Some(t) = g.t(it) else {
            return Ok(());
        };
        if t.is_empty() || depth > 8 {
            return Ok(());
        }
        if t == "IFCMAPPEDITEM" {
            let src = g.ra(it, "MappingSource")?;
            let origin = g.ra(src, "MappingOrigin")?;
            let om = if g.t(origin).is_some_and(|x| x.starts_with("IFCCARTESIANTRANSFORMATIONOPERATOR")) {
                g.operator(origin)?
            } else {
                g.axis2(origin)?
            };
            let target = g.ra(it, "MappingTarget")?;
            let tm = mul(m, &mul(&g.operator(target)?, &om));
            let rep = g.ra(src, "MappedRepresentation")?;
            for x in refs(g.a(rep, "Items")?) {
                item(g, Some(x), &tm, depth + 1, out)?;
            }
        } else if t == "IFCGEOMETRICCURVESET" || t == "IFCGEOMETRICSET" {
            for x in refs(g.a(it, "Elements")?) {
                item(g, Some(x), m, depth + 1, out)?;
            }
        } else if CURVES.contains(&t) {
            let pts = curve_points(g, it, 0)?;
            if pts.len() > 1 {
                out.push(Line { pts, m: *m });
            }
        }
        Ok(())
    }
    for rep in refs(g.a(Some(shape), "Representations")?) {
        for it in refs(g.a(Some(rep), "Items")?) {
            item(g, Some(it), &I4, 0, &mut out)?;
        }
    }
    Ok(out)
}

fn apply3(m: &M4, p: &V3) -> V3 {
    let (x, y, z) = (p[0], p[1], p[2]);
    [m[0] * x + m[4] * y + m[8] * z + m[12], m[1] * x + m[5] * y + m[9] * z + m[13], m[2] * x + m[6] * y + m[10] * z + m[14]]
}

/// The arrays of one batch (a storey's markers).
#[derive(Clone, Debug, Default)]
pub struct Arrays {
    pub pos: Vec<f64>,
    pub nrm: Vec<f64>,
    pub idx: Vec<u32>,
}

/// `rod(b, a, c, r, key)`: one straight piece of a marker: a six-sided rod from a to c appended to the batch arrays. Its ends are left open.
pub fn rod(b: &mut Arrays, a: &V3, c: &V3, r: f64) {
    let (mut dx, mut dy, mut dz) = (c[0] - a[0], c[1] - a[1], c[2] - a[2]);
    let len = crate::js::hypot3(dx, dy, dz);
    if !(len > 1e-5) {
        return;
    }
    dx /= len;
    dy /= len;
    dz /= len; // the unit direction
    // two unit vectors square to the line
    let flat = dy.abs() < 0.9;
    let (mut ux, mut uy, mut uz) = (if flat { -dz } else { 0.0 }, if flat { 0.0 } else { dz }, if flat { dx } else { -dy });
    let ul = crate::js::hypot3(ux, uy, uz);
    ux /= ul;
    uy /= ul;
    uz /= ul;
    let (vx, vy, vz) = (dy * uz - dz * uy, dz * ux - dx * uz, dx * uy - dy * ux);
    let mut ring: Vec<V3> = Vec::new();
    for i in 0..SIDES {
        let t = i as f64 * 2.0 * std::f64::consts::PI / SIDES as f64;
        let (co, si) = (t.cos(), t.sin());
        ring.push([ux * co + vx * si, uy * co + vy * si, uz * co + vz * si]);
    }
    let base = (b.pos.len() / 3) as u32;
    for end in [a, c] {
        for n in &ring {
            b.pos.extend([end[0] + n[0] * r, end[1] + n[1] * r, end[2] + n[2] * r]);
            b.nrm.extend([n[0], n[1], n[2]]);
        }
    }
    let s = SIDES as u32;
    for i in 0..s {
        let j = (i + 1) % s;
        b.idx.extend([base + i, base + j, base + s + j, base + i, base + s + j, base + s + i]);
    }
}

/// `isWeld(api, mid, id)`.
pub fn is_weld(g: &GeoCtx<'_>, id: Id) -> GR<bool> {
    Ok(g.t(Some(id)) == Some("IFCFASTENER") && weld_test(g, id)?)
}

/// `weldJoins(api, mid, id)`: the expressIDs of the parts the file says this weld joins (IfcRelConnectsWithRealizingElements).
pub fn weld_joins(g: &GeoCtx<'_>, id: Id) -> GR<Vec<Id>> {
    let mut out: Vec<Id> = Vec::new();
    let inv = g.f.inverse("IFCRELCONNECTSWITHREALIZINGELEMENTS", "RealizingElements")?;
    for rel in inv.get(&id_key(id)).map(Vec::as_slice).unwrap_or(&[]) {
        for a in ["RelatingElement", "RelatedElement"] {
            if let Some(x) = ref_(g.a(Some(*rel), a)?) {
                if !out.contains(&x) {
                    out.push(x);
                }
            }
        }
    }
    Ok(out)
}

/// A batch of weld markers for one storey (the viewer's batch shape).
#[derive(Clone, Debug, Default)]
pub struct Batch {
    pub storey: f64,
    pub positions: Vec<f32>,
    pub normals: Vec<f32>,
    pub indices: Vec<u32>,
    pub tri_ids: Vec<u32>,
    pub ids: Vec<u32>,
    pub t0: Vec<u32>,
    pub tn: Vec<u32>,
    pub v0: Vec<u32>,
    pub vn: Vec<u32>,
    /// the weld lines themselves, segment pairs
    pub line_positions: Vec<f32>,
    pub line_ids: Vec<u32>,
    pub s0: Vec<u32>,
    pub sn: Vec<u32>,
}

/// What `weldMarkers` gives.
#[derive(Clone, Debug, Default)]
pub struct Markers {
    pub batches: Vec<Batch>,
    pub ids: Vec<Id>,
    pub no_line: Vec<Id>,
}

/// The options of `weldMarkers`.
pub struct Opts<'a> {
    pub key_base: f64,
    /// expressIDs that already have a mesh (a weld with a body of its own is left as the file has it)
    pub drawn: &'a HashSet<u64>,
    /// storey number of an element (`storeyOf`), by `id_key`
    pub storey_of: &'a HashMap<u64, f64>,
    pub recentre: bool,
    /// the model's coordination matrix (`api.GetCoordinationMatrix(mid)`) when the first weld asks for it
    pub coordination: M4,
}

#[derive(Default)]
struct Work {
    storey: f64,
    a: Arrays,
    ids: Vec<u32>,
    t0: Vec<u32>,
    tn: Vec<u32>,
    v0: Vec<u32>,
    vn: Vec<u32>,
    tri_ids: Vec<u32>,
    line: Vec<f64>,
    s0: Vec<u32>,
    sn: Vec<u32>,
    lids: Vec<u32>,
}

/// `weldMarkers(api, mid, { keyBase, drawn, storeyOf, recentre })`: `(markers, the coordination matrix set by recentre, if any)`.
pub fn weld_markers(g: &mut GeoCtx<'_>, o: &Opts<'_>) -> (Markers, Option<M4>) {
    let mut out = Markers::default();
    let fasteners = g.f.of_type("IFCFASTENER", false);
    let mut set_coord: Option<M4> = None;
    if fasteners.is_empty() {
        return (out, None);
    }
    let mut sizes: HashMap<u64, f64> = HashMap::new();
    let mut order: Vec<f64> = Vec::new();
    let mut by_storey: HashMap<u64, Work> = HashMap::new();
    let mut c: Option<M4> = None;
    let to_yup = |g: &GeoCtx<'_>, m: &M4| mul(&YUP, &mul(&scaling(g.length_unit, g.length_unit, g.length_unit), m));
    for id in fasteners {
        if o.drawn.contains(&id_key(id)) {
            continue;
        }
        let r: GR<()> = (|| {
            if !weld_test(g, id)? {
                return Ok(());
            }
            let lines = lines_of(g, id)?;
            if lines.is_empty() {
                out.no_line.push(id);
                return Ok(());
            }
            let placement = g.ra(Some(id), "ObjectPlacement")?;
            let world = g.placement(placement, 0)?;
            if c.is_none() {
                // a file with nothing but welds has no mesh to centre on: centre on its first weld
                if o.recentre {
                    let p = apply3(&to_yup(g, &mul(&world, &lines[0].m)), &lines[0].pts[0]);
                    set_coord = Some(translation(-p[0], -p[1], -p[2]));
                }
                c = Some(set_coord.unwrap_or(o.coordination));
            }
            let cm = c.unwrap_or(I4);
            let r = marker_radius(stated_size(g, id, &mut sizes)? * g.length_unit);
            let storey = o.storey_of.get(&id_key(id)).copied().unwrap_or(-1.0);
            let sk = id_key(storey);
            if !by_storey.contains_key(&sk) {
                order.push(storey);
                by_storey.insert(sk, Work { storey, ..Work::default() });
            }
            let Some(b) = by_storey.get_mut(&sk) else {
                return Ok(());
            };
            let key = o.key_base + id;
            let (tri, vert, seg) = (b.a.idx.len() / 3, b.a.pos.len() / 3, b.line.len() / 6);
            for l in &lines {
                let mm = mul(&cm, &to_yup(g, &mul(&world, &l.m)));
                let pts: Vec<V3> = l.pts.iter().map(|p| apply3(&mm, p)).collect();
                for i in 0..pts.len().saturating_sub(1) {
                    let (a, cc) = (pts[i], pts[i + 1]);
                    if !(crate::js::hypot3(cc[0] - a[0], cc[1] - a[1], cc[2] - a[2]) > 1e-5) {
                        continue;
                    }
                    rod(&mut b.a, &a, &cc, r);
                    b.line.extend([a[0], a[1], a[2], cc[0], cc[1], cc[2]]);
                }
            }
            let tn = b.a.idx.len() / 3 - tri;
            if tn == 0 {
                out.no_line.push(id);
                return Ok(());
            }
            let k = key as u32;
            b.ids.push(k);
            b.t0.push(tri as u32);
            b.tn.push(tn as u32);
            b.v0.push(vert as u32);
            b.vn.push((b.a.pos.len() / 3 - vert) as u32);
            for _ in 0..tn {
                b.tri_ids.push(k);
            }
            b.lids.push(k);
            b.s0.push(seg as u32);
            b.sn.push((b.line.len() / 6 - seg) as u32);
            out.ids.push(id);
            Ok(())
        })();
        if r.is_err() {
            out.no_line.push(id);
        }
    }
    for st in order {
        if let Some(w) = by_storey.remove(&id_key(st)) {
            if w.ids.is_empty() {
                continue;
            }
            out.batches.push(Batch {
                storey: w.storey,
                positions: w.a.pos.iter().map(|x| *x as f32).collect(),
                normals: w.a.nrm.iter().map(|x| *x as f32).collect(),
                indices: w.a.idx,
                tri_ids: w.tri_ids,
                ids: w.ids,
                t0: w.t0,
                tn: w.tn,
                v0: w.v0,
                vn: w.vn,
                line_positions: w.line.iter().map(|x| *x as f32).collect(),
                line_ids: w.lids,
                s0: w.s0,
                sn: w.sn,
            });
        }
    }
    (out, set_coord)
}

/// A file opened for the functions above (what the tests and a caller start from).
pub fn open_ctx<'a>(f: &'a IfcFile<'a>) -> GR<GeoCtx<'a>> {
    GeoCtx::new(f)
}
