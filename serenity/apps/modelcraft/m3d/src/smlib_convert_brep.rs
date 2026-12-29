//! kernel-smlib/convert.js — the half that drives the cc-nurbs library (`N` in the JS): `cc_brep` (the kernel's solid as cc-nurbs
//! topology, every face and edge held to what cc-nurbs can read, fitted edges and free-form faces measured), `exact_measure`
//! (cc-nurbs's exact volume, area and centroid of it), `from_seam` and the two probes `cc_surfaces` / `holds_freeform`. Ported from
//! `modelcraft-v0.17.0/app/kernel-smlib/convert.js`. In this tree the library is `cc-m3d`'s own `nurbs_*` modules, so there is no
//! `N` to hand in: the calls are direct, `N.brep.check` is [`crate::nurbs_brep::check`], `N.analytic.recognise` is
//! [`crate::nurbs_analytic::recognise`] and so on, and both probes are always true.
//!
//! NOT here: `toCcNurbs`, `fromCcNurbs` and `cutAtSeams` (they build and read cc-nurbs patch sets and the kernel's cut surfaces).

use std::collections::{HashMap, HashSet};

use serde_json::Value;

use crate::nurbs_analytic::{self as a, ACurve, ASurf};
use crate::nurbs_brep::{Brep, Edge, Face, Rec, check, measurable, measure};
use crate::nurbs_curve as c;
use crate::nurbs_freeform::uv_on;
use crate::nurbs_json::clean_surface;
use crate::nurbs_ssi::wrap;
use crate::nurbs_surface::{self as s, Surface};
use crate::smlib_convert::{Refused, cc_curve, cc_surface, curve_point, seamless};
use serde_json::json;

type V3 = [f64; 3];
type Res<T> = Result<T, Refused>;

/// The analytic surfaces cc-nurbs holds, in the order of the JS (`CC_SURFACES`).
const CC_SURFACES: [&str; 4] = ["plane", "cylinder", "cone", "sphere"];
const CC_CURVES: [&str; 3] = ["line", "circle", "ellipse"];

/// `ccSurfaces(N)`: the analytic kinds the library takes (a torus too: the library has `torusBrep`).
pub fn cc_surfaces() -> Vec<&'static str> {
    let mut v = CC_SURFACES.to_vec();
    v.push("torus");
    v
}
/// `holdsFreeform(N)`: whether the library lays out free-form faces and fitted edges (it does: `freeform.trimFor`, `freeform.uvOn`,
/// `analytic.bsplineCurve`, `curve`, `surface` are all here).
pub fn holds_freeform() -> bool {
    true
}

fn refused<T>(why: &str) -> Res<T> {
    Err(Refused { why: why.to_string(), vars: json!({}) })
}
fn refused_with<T>(why: &str, vars: Value) -> Res<T> {
    Err(Refused { why: why.to_string(), vars })
}
fn num(v: &Value) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}
fn v3(v: &Value) -> V3 {
    [num(&v[0]), num(&v[1]), num(&v[2])]
}
fn sub(p: V3, q: V3) -> V3 {
    [p[0] - q[0], p[1] - q[1], p[2] - q[2]]
}
fn dot(p: V3, q: V3) -> f64 {
    p[0] * q[0] + p[1] * q[1] + p[2] * q[2]
}
fn cross(p: V3, q: V3) -> V3 {
    [p[1] * q[2] - p[2] * q[1], p[2] * q[0] - p[0] * q[2], p[0] * q[1] - p[1] * q[0]]
}
fn len(p: V3) -> f64 {
    dot(p, p).sqrt()
}
fn neg(p: V3) -> V3 {
    [-p[0], -p[1], -p[2]]
}

/// A kernel analytic surface record as the library's record.
fn analytic_rec(r: &Value, kind: &str) -> Option<ASurf> {
    let (o, x, y) = (v3(&r["o"]), v3(&r["x"]), v3(&r["y"]));
    Some(match kind {
        "plane" => ASurf::plane(o, x, y, v3(&r["n"])),
        "cylinder" => ASurf::cylinder(o, x, y, v3(&r["z"]), num(&r["r"])),
        "cone" => ASurf::cone(o, x, y, v3(&r["z"]), num(&r["a"])),
        "sphere" => ASurf::sphere(o, x, y, v3(&r["z"]), num(&r["r"])),
        "torus" => ASurf::torus(o, x, y, v3(&r["z"]), num(&r["R"]), num(&r["r"]), num(&r["pc"])),
        _ => return None,
    })
}

fn curve_rec(c: &Value) -> Option<ACurve> {
    Some(match c["kind"].as_str()? {
        "line" => ACurve::Line { p: v3(&c["p"]), d: v3(&c["d"]) },
        "circle" => ACurve::Circle { c: v3(&c["c"]), x: v3(&c["x"]), y: v3(&c["y"]), a: num(&c["a"]), b: num(&c["b"]) },
        "ellipse" => ACurve::Ellipse { c: v3(&c["c"]), x: v3(&c["x"]), y: v3(&c["y"]), a: num(&c["a"]), b: num(&c["b"]) },
        _ => return None,
    })
}

/// What [`cc_brep`] gives back.
#[derive(Clone, Debug)]
pub struct CcBrep {
    pub brep: Brep,
    /// The kernel's faces after `seamless` (what the `brep`'s faces were made from).
    pub faces: Vec<Value>,
    /// Face → its free-form cc-nurbs surface.
    pub free: Vec<(usize, Surface)>,
    /// How many edges are fitted B-splines.
    pub fitted: usize,
    /// The largest distance of a fitted edge from the surfaces of its faces.
    pub dev: f64,
    /// The largest distance of a fitted edge's end from its vertex.
    pub gap: f64,
}

/// `ccBrep(N, topo, { join, exactOnly })`: the solid as cc-nurbs topology, or a Refused. `join` is 1e-9 in the JS.
pub fn cc_brep(topo: &Value, join: f64, exact_only: bool) -> Res<CcBrep> {
    let kinds = cc_surfaces();
    let wide = !exact_only && holds_freeform();
    let faces_in = topo["faces"].as_array().cloned().unwrap_or_default();
    for f in &faces_in {
        let kind = f["s"]["kind"].as_str().unwrap_or("");
        if !kinds.contains(&kind) && !(wide && kind == "nurbs") {
            return refused(&format!("surface_{kind}"));
        }
        let out = f["out"].as_f64();
        if out != Some(1.0) && out != Some(-1.0) {
            return refused("topology");
        }
    }
    let t = seamless(topo)?;
    let vertices: Vec<V3> = t["vertices"].as_array().map(|a| a.iter().map(v3).collect()).unwrap_or_default();
    let (mut fitted, mut gap) = (0usize, 0.0f64);
    let mut edges: Vec<Edge> = Vec::new();
    for e in t["edges"].as_array().cloned().unwrap_or_default() {
        let kind = e["c"]["kind"].as_str().unwrap_or("").to_string();
        let ev: [usize; 2] = [e["v"][0].as_u64().unwrap_or(0) as usize, e["v"][1].as_u64().unwrap_or(0) as usize];
        let et: [f64; 2] = [num(&e["t"][0]), num(&e["t"][1])];
        if CC_CURVES.contains(&kind.as_str()) {
            for k in 0..2 {
                let p = curve_point(&e["c"], et[k]);
                let vtx = vertices.get(ev[k]).copied().unwrap_or([f64::NAN; 3]);
                if len(sub(p, vtx)) > join {
                    return refused_with("edge_off_vertex", json!({ "gap": len(sub(p, vtx)) }));
                }
            }
            let Some(cv) = curve_rec(&e["c"]) else { return refused("topology") };
            edges.push(Edge { c: cv, t: et, v: ev });
            continue;
        }
        if !(wide && kind == "nurbs") {
            return refused(&format!("edge_{kind}"));
        }
        let cc = cc_curve(&e["c"])?;
        let Some(curve) = crate::nurbs_brep::curve_from_json(&cc, 4096) else { return refused("edge_record") };
        let (da, db) = c::domain(&curve);
        let eps = 1e-12 * (1.0 + (db - da).abs());
        if !(et[0] >= da - eps && et[1] <= db + eps && et[1] > et[0]) {
            return refused("edge_span");
        }
        let tt = [da.max(et[0]), db.min(et[1])];
        let rec = a::bspline_curve(curve, 0.0);
        for k in 0..2 {
            let vtx = vertices.get(ev[k]).copied().unwrap_or([f64::NAN; 3]);
            let g = len(sub(a::cpoint(&rec, tt[k]), vtx));
            if g > crate::smlib_convert::FITTED_JOIN {
                return refused_with("edge_off_vertex", json!({ "gap": g, "fitted": true }));
            }
            if g > gap {
                gap = g;
            }
        }
        fitted += 1;
        edges.push(Edge { c: rec, t: tt, v: ev });
    }
    // the faces: a free-form one keeps its own surface, unless cc-nurbs recognises that surface as one of its analytic ones
    let mut free: Vec<(usize, Surface)> = Vec::new();
    let mut surfaces: Vec<Rec> = Vec::new();
    let mut faces: Vec<Face> = Vec::new();
    let tf = t["faces"].as_array().cloned().unwrap_or_default();
    for (i, f) in tf.iter().enumerate() {
        let mut out = f["out"].as_i64().unwrap_or(0) as i32;
        let kind = f["s"]["kind"].as_str().unwrap_or("");
        let mut rec: Rec;
        if kind == "nurbs" {
            let cs = cc_surface(&f["s"])?;
            let surface = match clean_surface(&cs, c::MAX_CVS) {
                Ok(x) => x,
                Err(_) => return refused("surface_record"),
            };
            let g = a::recognise(&surface);
            if let (Some(gr), Some(_)) = (&g.rec, &g.map) {
                // `out` was against the patch's own normal Su × Sv; the record has its own natural normal
                let (ua, ub) = s::domain_u(&surface);
                let (va, vb) = s::domain_v(&surface);
                let d = s::derivs(&surface, ua + (ub - ua) * 0.37, va + (vb - va) * 0.41, 1);
                if dot(cross(d[1][0], d[0][1]), a::normal_at(gr, d[0][0])) < 0.0 {
                    out = -out;
                }
                rec = Rec::Analytic(*gr);
            } else {
                free.push((i, surface));
                rec = Rec::Nurbs;
            }
        } else {
            let Some(r) = analytic_rec(&f["s"], kind) else { return refused(&format!("surface_{kind}")) };
            rec = Rec::Analytic(r);
        }
        let loops: Vec<Vec<i64>> = f["loops"]
            .as_array()
            .map(|ls| {
                ls.iter().map(|l| l.as_array().map(|x| x.iter().map(|q| q.as_i64().unwrap_or(0)).collect()).unwrap_or_default()).collect()
            })
            .unwrap_or_default();
        // cc-nurbs's cone is the ONE nappe its axis points into: the record is turned round to the nappe the face's edges lie on
        if let Rec::Analytic(r) = &mut rec {
            if r.kind.name() == "cone" && !loops.is_empty() {
                let mut h = 0.0;
                for l in &loops {
                    for ce in l {
                        let Some(e) = edges.get((ce.unsigned_abs() as usize).wrapping_sub(1)) else { continue };
                        h += dot(sub(a::cpoint(&e.c, (e.t[0] + e.t[1]) / 2.0), r.o), r.z);
                    }
                }
                if h < 0.0 {
                    r.z = neg(r.z);
                    r.y = neg(r.y);
                    out = -out;
                }
            }
        }
        surfaces.push(rec);
        faces.push(Face { s: i, out, loops });
    }
    let mut brep = Brep { surfaces, vertices, edges, faces, sig: None, tol: None };
    if !check(&brep).ok {
        return refused("topology");
    }
    // how far each fitted edge is from the surfaces of the faces it bounds: measured, and written into its record
    let mut dev = 0.0f64;
    if fitted > 0 {
        let mut users: Vec<HashSet<usize>> = brep.edges.iter().map(|_| HashSet::new()).collect();
        for (k, f) in brep.faces.iter().enumerate() {
            for l in &f.loops {
                for ce in l {
                    if let Some(u) = users.get_mut((ce.unsigned_abs() as usize).wrapping_sub(1)) {
                        u.insert(k);
                    }
                }
            }
        }
        let free_map: HashMap<usize, &Surface> = free.iter().map(|(i, sf)| (*i, sf)).collect();
        for i in 0..brep.edges.len() {
            if brep.edges[i].c.kind() != "bspline" {
                continue;
            }
            let mut d = 0.0f64;
            let mut ks: Vec<usize> = users[i].iter().copied().collect();
            ks.sort_unstable();
            for k in ks {
                let e = &brep.edges[i];
                let at = free_map.get(&k).map(|sf| uv_on(sf, &e.c, e.t[0], e.t[1]));
                for j in 0..33 {
                    let tj = e.t[0] + (e.t[1] - e.t[0]) * (j as f64 + 0.37) / 33.0;
                    let x = match &at {
                        Some(u) => u.at(tj).off,
                        None => match &brep.surfaces[k] {
                            Rec::Analytic(r) => a::sdist(r, a::cpoint(&e.c, tj)),
                            Rec::Nurbs => f64::NAN,
                        },
                    };
                    if !(x <= d) {
                        d = x;
                    }
                }
            }
            if !d.is_finite() {
                return refused("edge_off_surface");
            }
            if let ACurve::Bspline(q) = &mut brep.edges[i].c {
                q.dev = d;
            }
            if d > dev {
                dev = d;
            }
        }
    }
    Ok(CcBrep { brep, faces: tf, free, fitted, dev, gap })
}

/// Volume, area and centroid from the exact measure.
#[derive(Clone, Debug)]
pub struct Exact {
    pub volume: f64,
    pub area: f64,
    pub centroid: V3,
}

/// `exactMeasure(N, topo)`: volume, area and centroid by cc-nurbs's EXACT measure over this solid's topology; `None` when the solid
/// cannot be written as cc-nurbs topology or the measure does not give finite numbers.
pub fn exact_measure(topo: &Value) -> Option<Exact> {
    let cb = cc_brep(topo, 1e-9, true).ok()?;
    if !measurable(&cb.brep) {
        return None;
    }
    let m = measure(&cb.brep).ok()?;
    if !m.volume.is_finite() || !(m.volume > 0.0) || !m.area.is_finite() || !m.centroid.iter().all(|x| x.is_finite()) {
        return None;
    }
    // no face has a negative area: one that comes out so was written the wrong way out
    if m.face_area.iter().any(|x| !(*x >= -1e-9 * m.area.abs())) {
        return None;
    }
    Some(Exact { volume: m.volume, area: m.area, centroid: m.centroid })
}

/// `fromSeam(N, surface, brep, loop)`: a loop of a face on a patch closed in one direction, turned so that it starts at a vertex on
/// the patch's seam when it has one there.
pub fn from_seam(surface: &Surface, brep: &Brep, lp: &[i64]) -> Vec<i64> {
    let w = wrap(surface);
    if (!w.cu && !w.cv) || lp.len() < 2 {
        return lp.to_vec();
    }
    let k = if w.cu { 0 } else { 1 };
    let dom = if k == 1 { w.dv } else { w.du };
    let span = dom.1 - dom.0;
    for (i, ce) in lp.iter().enumerate() {
        let Some(e) = brep.edges.get((ce.unsigned_abs() as usize).wrapping_sub(1)) else { continue };
        let Some(p) = brep.vertices.get(if *ce > 0 { e.v[0] } else { e.v[1] }) else { continue };
        let cp = s::closest_point(surface, *p, None);
        let uv = [cp.0, cp.1];
        if (uv[k] - dom.0).abs().min((uv[k] - dom.1).abs()) <= 1e-9 * span {
            let mut out = lp[i..].to_vec();
            out.extend_from_slice(&lp[..i]);
            return out;
        }
    }
    lp.to_vec()
}
