//! kernel-smlib/convert.js — the two crossings themselves: [`to_cc_nurbs`] (the kernel's solid as a cadcraft-nurbs patch set holding one
//! solid with its `brep` topology), [`from_cc_nurbs`] (the other way, as the plain data the module imports, with what was fitted or cut
//! on the way) and `cutAtSeams` (a spline edge that crosses the seam the module will choose for a closed face is cut there). Ported from
//! `modelcraft-v0.17.0/app/kernel-smlib/convert.js`. As in `smlib_convert_brep`, the cc-nurbs library (`N` in the JS) is this crate's
//! own `nurbs_*` modules, so nothing is handed in. The plain data is JSON (`{ vertices, edges: [{ c, t, v }], faces: [{ name, aka?, s,
//! out, loops }], handover }`), as everywhere in `smlib_convert`.
//!
//! Differences from the JS, all in what a thrown error is: an error the cc-nurbs side raises that is not a `why` or a `code` string
//! (a JS bug or a RangeError) cannot occur here; `cleanDoc`'s failure (`Fail`) is reported as `Refused(code without "nurbs.err.")`.

use std::collections::HashMap;

use serde_json::{Value, json};

use crate::nurbs_analytic::{self as an, ACurve};
use crate::nurbs_brep::{self as br, Brep, Item as BItem, Rec};
use crate::nurbs_curve::{self as c, Curve};
use crate::nurbs_doc::{self as nd, Doc, Geom, Item as DocItem, SolidRec};
use crate::nurbs_freeform as ff;
use crate::nurbs_solid as sol;
use crate::smlib_convert::{Refused, curve_point, sm_curve, sm_surface};
use crate::smlib_convert_brep::{cc_brep, from_seam};

type V3 = [f64; 3];
type Res<T> = Result<T, Refused>;

fn refused<T>(why: &str) -> Res<T> {
    Err(Refused { why: why.to_string(), vars: json!({}) })
}
fn refused_with<T>(why: &str, vars: Value) -> Res<T> {
    Err(Refused { why: why.to_string(), vars })
}
fn code_of(code: &str) -> Refused {
    Refused { why: code.strip_prefix("nurbs.err.").unwrap_or(code).to_string(), vars: json!({}) }
}
fn why_of(r: an::Refuse) -> Refused {
    Refused { why: r.why, vars: json!({}) }
}
fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn len(a: V3) -> f64 {
    dot(a, a).sqrt()
}
fn unit(a: V3) -> V3 {
    let l = len(a);
    [a[0] / l, a[1] / l, a[2] / l]
}
fn v3(v: &Value) -> V3 {
    [0, 1, 2].map(|i| v[i].as_f64().unwrap_or(f64::NAN))
}
fn curve_value(cv: &Curve) -> Value {
    json!({ "deg": cv.deg, "knots": cv.knots, "cvs": cv.cvs, "w": cv.w })
}
fn surface_value(s: &crate::nurbs_surface::Surface) -> Value {
    json!({ "degU": s.deg_u, "degV": s.deg_v, "knotsU": s.knots_u, "knotsV": s.knots_v, "cvs": s.cvs, "w": s.w })
}

// ------------------------------------------------------------------------------------------------ kernel → cc-nurbs

/// What `toCcNurbs` measured of a solid with a fitted edge or a free-form face (cc-nurbs's own measure).
#[derive(Clone, Debug)]
pub struct Measured {
    pub volume: f64,
    pub area: f64,
    pub method: &'static str,
    pub fitted: usize,
    pub dev: f64,
}
/// What `toCcNurbs` gives back: the patch set, and for a solid with a fitted edge or a free-form face what was fitted and measured.
#[derive(Clone, Debug)]
pub struct ToCc {
    pub doc: Doc,
    /// `{ edges, dev, gap }`.
    pub fitted: Option<(usize, f64, f64)>,
    pub free_faces: usize,
    pub measured: Option<Measured>,
}

/// `toCcNurbs(N, topo, { name, tol })`: a cadcraft-nurbs patch set holding one solid with its `brep` topology; `Refused` when the solid
/// cannot be written that way (see the JS header for the reasons).
pub fn to_cc_nurbs(topo: &Value, name: &str, tol: Option<f64>) -> Res<ToCc> {
    let cb = cc_brep(topo, 1e-9, false)?;
    let mut brep = cb.brep.clone();
    let t_faces = &cb.faces;
    let mixed = !cb.free.is_empty() || cb.fitted > 0;
    let chord = match tol {
        Some(t) if t > 0.0 => t,
        _ => sol::TOL,
    };
    // a free-form face is laid out on its own patch (cc-nurbs's toFaces lays out the analytic ones)
    let mut reuse: Option<HashMap<usize, BItem>> = None;
    if !cb.free.is_empty() {
        let mut m = HashMap::new();
        for (i, surface) in &cb.free {
            let loops: Vec<Vec<i64>> = brep.faces[*i].loops.iter().map(|l| from_seam(surface, &brep, l)).collect();
            brep.faces[*i].loops = loops.clone();
            let lps: Vec<Vec<ff::LoopEdge>> = loops
                .iter()
                .map(|l| {
                    l.iter()
                        .map(|ce| {
                            let e = &brep.edges[br::ce_edge(*ce)];
                            ff::LoopEdge { c: e.c.clone(), t: e.t, fwd: *ce > 0 }
                        })
                        .collect()
                })
                .collect();
            let (s2, trim) = ff::trim_for(surface, &lps, f64::from(brep.faces[*i].out), chord).map_err(why_of)?;
            m.insert(*i, BItem { surface: s2, trim });
        }
        reuse = Some(m);
    }
    let laid = br::to_faces(&brep, chord, reuse.as_ref()).map_err(why_of)?;
    let face_name = |i: usize| t_faces.get(i).and_then(|f| f["name"].as_str()).unwrap_or("").to_string();
    let face_aka = |i: usize| -> Vec<String> {
        t_faces
            .get(i)
            .and_then(|f| f["aka"].as_array())
            .map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect())
            .unwrap_or_default()
    };
    let (made, id): (Doc, String);
    if mixed {
        // As cc-nurbs's own Booleans finish a result that carries topology: the items, the topology with their fingerprints, and the
        // display check: the faces' polygon trims joined BY THE TOPOLOGY into one closed mesh; a solid that could not be drawn is refused.
        let mut items: Vec<DocItem> = Vec::new();
        for (i, it) in laid.items.iter().enumerate() {
            let mut d = DocItem::new(&format!("s{}", i + 1), &face_name(i), Geom::Surface(it.surface.clone()));
            d.trim = it.trim.clone();
            d.aka = face_aka(i);
            items.push(d);
        }
        let bitems: Vec<BItem> =
            items.iter().filter_map(|d| d.surface().map(|s| BItem { surface: s.clone(), trim: d.trim.clone() })).collect();
        let with_topology = Brep { tol: Some(chord), ..br::with_sig(&laid.brep, &bitems) };
        let sew_faces: Vec<sol::SewFace> =
            items.iter().zip(&bitems).map(|(d, b)| sol::SewFace { item: b.clone(), id: d.id.clone(), open_at: None }).collect();
        let sewn = sol::sew(&sew_faces, &sol::SewOpts { tol: chord, weld: None, gap: None, brep: Some(&with_topology) });
        match sewn {
            Ok(s) if s.closed => {}
            Ok(s) => return refused_with("display_open", json!({ "openEdges": s.open_edges, "nonManifold": s.non_manifold })),
            Err(_) => return refused_with("display_open", json!({})),
        }
        let mut d = nd::new_doc();
        let ids: Vec<String> = items.iter().map(|i| i.id.clone()).collect();
        d.items = items;
        d.solids = Some(vec![SolidRec {
            id: "b1".into(),
            name: name.to_string(),
            faces: ids,
            brep_json: Some(br::brep_to_json(&with_topology)),
            brep: Some(with_topology),
        }]);
        made = d;
        id = "b1".into();
    } else {
        let list: Vec<sol::NewFace> = laid
            .items
            .iter()
            .enumerate()
            .map(|(i, it)| sol::NewFace { surface: it.surface.clone(), trim: it.trim.clone(), name: Some(face_name(i)), aka: face_aka(i) })
            .collect();
        let (doc, sid, _rep) =
            sol::add_faces(&nd::new_doc(), &list, name, chord, &sol::AddFacesOpts::default()).map_err(|f| code_of(f.code))?;
        let its = sol::faces_of(&doc, &sid).map_err(|f| code_of(f.code))?;
        let bitems: Vec<BItem> =
            its.iter().filter_map(|d| d.surface().map(|s| BItem { surface: s.clone(), trim: d.trim.clone() })).collect();
        let with_topology = br::with_sig(&laid.brep, &bitems);
        let solids: Vec<SolidRec> = sol::solids(&doc)
            .iter()
            .map(|b| {
                if b.id == sid {
                    SolidRec { brep_json: Some(br::brep_to_json(&with_topology)), brep: Some(with_topology.clone()), ..b.clone() }
                } else {
                    b.clone()
                }
            })
            .collect();
        made = sol::with_solids(&doc, solids);
        id = sid;
    }
    // through cc-nurbs's own untrusted-input check: the topology is kept only when it is the topology of exactly these faces
    let doc = nd::clean_doc(&nd::to_json(&made), &nd::CAPS).map_err(|f| code_of(f.code))?;
    if let Some(why) = sol::exact_why(&doc, &id) {
        let allowed = mixed && (why == "surface_other" || why == "edge_fitted") && sol::topology_of(&doc, &id).is_some();
        if !allowed {
            return refused(why);
        }
    }
    if !mixed {
        return Ok(ToCc { doc, fitted: None, free_faces: 0, measured: None });
    }
    // and cc-nurbs must be able to MEASURE it from that topology
    let m = sol::measure_any(&doc, &id);
    let Some(m) = m.filter(|m| m.volume.is_finite() && m.volume > 0.0) else { return refused("measure") };
    Ok(ToCc {
        doc,
        fitted: Some((cb.fitted, cb.dev, cb.gap)),
        free_faces: cb.free.len(),
        measured: Some(Measured { volume: m.volume, area: m.area, method: m.method, fitted: m.fitted, dev: m.dev }),
    })
}

// ------------------------------------------------------------------------------------------------ cc-nurbs → kernel

/// What was fitted or cut on the way (`handover`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Handover {
    pub fitted: usize,
    pub fit_dev: f64,
    pub spline_edges: usize,
    pub free_faces: usize,
    pub cuts: usize,
    pub reframed: usize,
}

/// A face's frame to offer the kernel (`opts.frames`): the sphere face `face` written on the axis `z`, its first loop turned `turn`
/// co-edges on (see `sphere_frames`).
#[derive(Clone, Debug)]
pub struct Frame {
    pub face: usize,
    pub z: V3,
    pub turn: usize,
}

/// What [`from_cc_nurbs`] gives back.
#[derive(Clone, Debug)]
pub struct Plain {
    pub vertices: Vec<V3>,
    pub edges: Vec<Value>,
    pub faces: Vec<Value>,
    pub handover: Handover,
}
impl Plain {
    /// The JS object.
    pub fn to_json(&self) -> Value {
        json!({
            "vertices": self.vertices, "edges": self.edges, "faces": self.faces,
            "handover": { "fitted": self.handover.fitted, "fitDev": self.handover.fit_dev, "splineEdges": self.handover.spline_edges,
                "freeFaces": self.handover.free_faces, "cuts": self.handover.cuts, "reframed": self.handover.reframed },
        })
    }
}

/// `fromCcNurbs(N, { doc }, { frames })`: the plain data the module imports; `Refused('no_solid' | 'no_topology' | 'edge_<kind>' |
/// 'surface_<kind>' | 'edge_fit' | …)`. A solid with no `brep` (made by addSolid, thicken, a fillet tool, an import or a mesh-path Boolean)
/// has nothing exact to hand over.
pub fn from_cc_nurbs(doc: &Doc, frames: &[Frame]) -> Res<Plain> {
    let Some(solid) = doc.solids.as_ref().and_then(|s| s.first()) else { return refused("no_solid") };
    let Some(brep) = &solid.brep else { return refused("no_topology") };
    let items: Vec<Option<&DocItem>> = solid.faces.iter().map(|fid| doc.items.iter().find(|i| i.id == *fid)).collect();
    let raw: Vec<String> = items
        .iter()
        .enumerate()
        .map(|(k, it)| it.map(|i| i.name.clone()).filter(|n| !n.is_empty()).unwrap_or_else(|| format!("f{k}")))
        .collect();
    let mut seen: HashMap<&str, usize> = HashMap::new();
    for n in &raw {
        *seen.entry(n.as_str()).or_insert(0) += 1;
    }
    // cc-nurbs gives every face of a primitive the solid's name: a name shared by several faces gets the face's number
    let names: Vec<String> = raw
        .iter()
        .enumerate()
        .map(|(k, n)| if seen.get(n.as_str()).copied().unwrap_or(0) > 1 { format!("{n}.f{k}") } else { n.clone() })
        .collect();
    let mut handover = Handover::default();
    let json = br::brep_to_json(brep);
    let mut curves: Vec<Option<Curve>> = Vec::new();
    let mut edges: Vec<Value> = Vec::new();
    for (ei, e) in brep.edges.iter().enumerate() {
        let rec = json["edges"][ei]["c"].clone();
        curves.push(None);
        let curve: Curve = match &e.c {
            ACurve::Line { .. } | ACurve::Circle { .. } | ACurve::Ellipse { .. } => {
                edges.push(json!({ "c": rec, "t": e.t, "v": e.v }));
                continue;
            }
            ACurve::Ssi(_) => {
                // a formula curve: the module has no such record. Fitted within FIT_TOL (1e-6 mm) of the formula, measured
                let fit = an::fit_ssi(&e.c, e.t[0], e.t[1], an::FIT_TOL);
                match fit {
                    Ok((cv, dev)) if dev <= an::FIT_TOL => {
                        handover.fitted += 1;
                        if dev > handover.fit_dev {
                            handover.fit_dev = dev;
                        }
                        cv
                    }
                    Ok((_, dev)) => return refused_with("edge_fit", json!({ "dev": dev })),
                    Err(code) => return Err(code_of(code)),
                }
            }
            ACurve::Bspline(sp) => {
                // the piece of the curve the edge uses, as a curve of its own (the module takes a spline edge whole)
                let mut cv = c::clean_curve(sp.curve.deg as i64, &sp.curve.knots, &sp.curve.cvs, sp.curve.w.as_deref(), 4096, c::MAX_DEG)
                    .map_err(code_of)?;
                let (a, b) = c::domain(&cv);
                let eps = 1e-12 * (1.0 + (b - a).abs());
                if e.t[0] < a - eps || e.t[1] > b + eps {
                    return refused("edge_span");
                }
                if e.t[0] > a + eps || e.t[1] < b - eps {
                    cv = c::segment(&cv, e.t[0], e.t[1]).map_err(code_of)?;
                }
                if sp.fitted {
                    handover.spline_edges += 1;
                }
                cv
            }
        };
        let dom = c::domain(&curve);
        edges.push(json!({ "c": sm_curve(&curve_value(&curve)), "t": [dom.0, dom.1], "v": e.v }));
        if let Some(slot) = curves.last_mut() {
            *slot = Some(curve);
        }
    }
    let mut faces: Vec<Value> = Vec::new();
    for (k, f) in brep.faces.iter().enumerate() {
        let mut rec = json["surfaces"][f.s].clone();
        if matches!(brep.surfaces.get(f.s), Some(Rec::Nurbs)) {
            let Some(s) = items.get(k).copied().flatten().and_then(|i| i.surface()) else { return refused("surface_nurbs") };
            rec = sm_surface(&surface_value(s));
            handover.free_faces += 1;
        }
        let mut o = json!({ "name": names[k], "s": rec, "out": f.out, "loops": f.loops });
        if let Some(it) = items.get(k).copied().flatten() {
            if !it.aka.is_empty() {
                o["aka"] = json!(it.aka);
            }
        }
        faces.push(o);
    }
    let mut vertices: Vec<V3> = brep.vertices.clone();
    for fr in frames {
        let Some(f) = faces.get_mut(fr.face) else { continue };
        if f["s"]["kind"].as_str() != Some("sphere") {
            continue;
        }
        let z = unit(fr.z);
        let x = unit(cross(if z[2].abs() < 0.9 { [0.0, 0.0, 1.0] } else { [1.0, 0.0, 0.0] }, z));
        let y = cross(z, x);
        f["s"]["x"] = json!(x);
        f["s"]["y"] = json!(y);
        f["s"]["z"] = json!(z);
        if fr.turn > 0 {
            if let Some(first) = f["loops"].as_array_mut().and_then(|l| l.first_mut()) {
                if let Some(l) = first.as_array_mut().filter(|l| !l.is_empty()) {
                    let q = fr.turn % l.len();
                    l.rotate_left(q);
                }
            }
        }
        handover.reframed += 1;
    }
    if curves.iter().any(Option::is_some) {
        cut_at_seams(&mut vertices, &mut edges, &mut faces, &mut curves, &mut handover);
    }
    Ok(Plain { vertices, edges, faces, handover })
}

const TURNED: [&str; 4] = ["cylinder", "cone", "sphere", "torus"];

fn loops_of(f: &Value) -> Vec<Vec<i64>> {
    f["loops"]
        .as_array()
        .map(|ls| ls.iter().map(|l| l.as_array().map(|a| a.iter().filter_map(Value::as_i64).collect()).unwrap_or_default()).collect())
        .unwrap_or_default()
}
fn edge_of(ce: i64) -> usize {
    ce.unsigned_abs() as usize - 1
}

/// `cutAtSeams`: the module (bind_import.cpp) builds a closed surface with its seam through the START OF THE FACE'S FIRST CURVE (the
/// half-plane through the record's axis on that point's side; the record's own x when that point is on the axis) and cuts every line and
/// conic that crosses it; a spline edge it takes whole. Here the same seam is worked out for every such face that has a spline edge, and
/// each spline edge is cut where it crosses: a vertex is added and the edge becomes two (knot insertion: the same curve). When the face
/// has a line or conic to start from, its loops are turned so that one comes first. Changes the vertices, edges, faces and curves in place.
fn cut_at_seams(
    vertices: &mut Vec<V3>,
    edges: &mut Vec<Value>,
    faces: &mut [Value],
    curves: &mut Vec<Option<Curve>>,
    handover: &mut Handover,
) {
    // the size the module measures "on the axis" against: the box of every edge's samples (ends and 16 steps; a spline's control points)
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    let mut put = |p: V3| {
        for k in 0..3 {
            if p[k] < lo[k] {
                lo[k] = p[k];
            }
            if p[k] > hi[k] {
                hi[k] = p[k];
            }
        }
    };
    for (i, e) in edges.iter().enumerate() {
        if let Some(cv) = &curves[i] {
            for p in &cv.cvs {
                put(*p);
            }
            continue;
        }
        let n = if e["c"]["kind"].as_str() == Some("line") { 1 } else { 16 };
        let t = [e["t"][0].as_f64().unwrap_or(0.0), e["t"][1].as_f64().unwrap_or(0.0)];
        for k in 0..=n {
            put(curve_point(&e["c"], t[0] + (t[1] - t[0]) * f64::from(k) / f64::from(n)));
        }
    }
    let size = if len(sub(hi, lo)) > 0.0 { len(sub(hi, lo)) } else { 1.0 };
    let et = |edges: &[Value], i: usize| [edges[i]["t"][0].as_f64().unwrap_or(0.0), edges[i]["t"][1].as_f64().unwrap_or(0.0)];
    let at = |edges: &[Value], curves: &[Option<Curve>], i: usize, t: f64| match &curves[i] {
        Some(cv) => c::point(cv, t),
        None => curve_point(&edges[i]["c"], t),
    };
    let start_of = |edges: &[Value], curves: &[Option<Curve>], ce: i64| {
        let i = edge_of(ce);
        let t = et(edges, i);
        at(edges, curves, i, if ce > 0 { t[0] } else { t[1] })
    };
    let mut cuts: Vec<Vec<f64>> = vec![Vec::new(); edges.len()];
    for f in faces.iter_mut() {
        let kind = f["s"]["kind"].as_str().unwrap_or("").to_string();
        let mut loops = loops_of(f);
        if !TURNED.contains(&kind.as_str()) || loops.is_empty() || !loops.iter().any(|l| l.iter().any(|ce| curves[edge_of(*ce)].is_some()))
        {
            continue;
        }
        let o = v3(&f["s"]["o"]);
        let x = unit(v3(&f["s"]["x"]));
        let y = unit(v3(&f["s"]["y"]));
        let z = cross(x, y);
        let radial = |p: V3| {
            let q = sub(p, o);
            let h = dot(q, z);
            [q[0] - h * z[0], q[1] - h * z[1], q[2] - h * z[2]]
        };
        if curves[edge_of(loops[0][0])].is_some() {
            let mut found: Option<(usize, usize)> = None;
            for (li, l) in loops.iter().enumerate() {
                for (k, ce) in l.iter().enumerate() {
                    if found.is_none() && curves[edge_of(*ce)].is_none() && len(radial(start_of(edges, curves, *ce))) > 1e-9 * size {
                        found = Some((li, k));
                    }
                }
            }
            if let Some((li, k)) = found {
                let mut l = loops[li].clone();
                l.rotate_left(k);
                let mut out = vec![l];
                out.extend(loops.iter().enumerate().filter(|(i, _)| *i != li).map(|(_, l)| l.clone()));
                loops = out;
                f["loops"] = json!(loops);
            }
        }
        let rad = radial(start_of(edges, curves, loops[0][0]));
        let (mut sx, mut sy) = (x, y);
        if len(rad) > 1e-9 * size {
            sx = unit(rad);
            sy = cross(z, sx);
        }
        for l in &loops {
            for ce in l {
                let i = edge_of(*ce);
                let Some(cv) = curves[i].clone() else { continue };
                let [t0, t1] = et(edges, i);
                let eps = 1e-9 * (t1 - t0);
                let w = |t: f64| dot(sub(c::point(&cv, t), o), sy);
                let u = |t: f64| dot(sub(c::point(&cv, t), o), sx);
                // every knot span in steps short enough that the curve cannot leave and return across the half-plane unseen
                let mut ks: Vec<f64> = cv.knots.iter().copied().filter(|k| *k > t0 && *k < t1).collect();
                ks.sort_by(f64::total_cmp);
                ks.dedup();
                let mut stops = vec![t0];
                stops.extend(ks);
                stops.push(t1);
                let (mut ta, mut wa) = (t0, w(t0));
                for q in 0..stops.len() - 1 {
                    for j in 1..=8 {
                        let tb = if j == 8 { stops[q + 1] } else { stops[q] + (stops[q + 1] - stops[q]) * f64::from(j) / 8.0 };
                        let wb = w(tb);
                        if (wa < 0.0 && wb > 0.0) || (wa > 0.0 && wb < 0.0) {
                            let (mut a, mut b, mut wl) = (ta, tb, wa);
                            for _ in 0..80 {
                                let m = (a + b) / 2.0;
                                let wm = w(m);
                                if (wl < 0.0) == (wm < 0.0) {
                                    a = m;
                                    wl = wm;
                                } else {
                                    b = m;
                                }
                            }
                            let t = (a + b) / 2.0;
                            if u(t) > 0.0 && t > t0 + eps && t < t1 - eps {
                                cuts[i].push(t);
                            }
                        } else if wb == 0.0 && tb < t1 && u(tb) > 0.0 {
                            cuts[i].push(tb);
                        }
                        ta = tb;
                        wa = wb;
                    }
                }
            }
        }
    }
    if cuts.iter().all(Vec::is_empty) {
        return;
    }
    let mut pieces: Vec<Vec<usize>> = vec![Vec::new(); edges.len()];
    let mut out: Vec<Value> = Vec::new();
    let mut out_curves: Vec<Option<Curve>> = Vec::new();
    for i in 0..edges.len() {
        let e = edges[i].clone();
        let t = et(edges, i);
        let span = t[1] - t[0];
        let mut cs = cuts[i].clone();
        cs.sort_by(f64::total_cmp);
        let mut ts: Vec<f64> = Vec::new();
        for (k, x) in cs.iter().enumerate() {
            if k == 0 || *x - cs[k - 1] > 1e-9 * span {
                ts.push(*x);
            }
        }
        let Some(whole) = curves[i].clone().filter(|_| !ts.is_empty()) else {
            pieces[i] = vec![out.len()];
            out.push(e);
            out_curves.push(curves[i].clone());
            continue;
        };
        let mut cur = whole.clone();
        let mut va = e["v"][0].as_u64().unwrap_or(0) as usize;
        let mut ids: Vec<usize> = Vec::new();
        for tt in ts {
            let Ok((left, right)) = c::split(&cur, tt) else { continue };
            let vn = vertices.len();
            vertices.push(c::point(&whole, tt));
            ids.push(out.len());
            let d = c::domain(&left);
            out.push(json!({ "c": sm_curve(&curve_value(&left)), "t": [d.0, d.1], "v": [va, vn] }));
            out_curves.push(Some(left));
            cur = right;
            va = vn;
            handover.cuts += 1;
        }
        ids.push(out.len());
        let d = c::domain(&cur);
        out.push(json!({ "c": sm_curve(&curve_value(&cur)), "t": [d.0, d.1], "v": [va, e["v"][1].as_u64().unwrap_or(0)] }));
        out_curves.push(Some(cur));
        pieces[i] = ids;
    }
    for f in faces.iter_mut() {
        let loops: Vec<Vec<i64>> = loops_of(f)
            .iter()
            .map(|l| {
                l.iter()
                    .flat_map(|ce| {
                        let ids = &pieces[edge_of(*ce)];
                        if *ce > 0 {
                            ids.iter().map(|k| *k as i64 + 1).collect::<Vec<_>>()
                        } else {
                            ids.iter().rev().map(|k| -(*k as i64 + 1)).collect()
                        }
                    })
                    .collect()
            })
            .collect();
        f["loops"] = json!(loops);
    }
    *edges = out;
    *curves = out_curves;
}
