//! nurbs/to3dm.js — a Surfaces patch set as the plain objects a 3dm writer takes: curves and untrimmed surfaces as they are, a trimmed
//! surface as a one-face B-rep with its holes, a solid as one B-rep whose faces share edges where their boundaries meet point for point.
//! Each object carries its layer, its own colour and hidden state; a solid takes the look of its first face that shows. Ported from
//! `modelcraft-v0.17.0/app/nurbs/to3dm.js`: `to3dm` and its helpers (`brep_of`, `face_loops`, `flat_map`, `nearest`, `on_closed`,
//! `look_of`, `layers_of`, `curve_out`, `surf_out`, `line2`, `line3`). The result is JSON (`serde_json::Value`), as the JS objects are.

use std::collections::HashMap;

use serde_json::{Map, Value, json};

use crate::js;
use crate::nurbs_brep::Item as TrimItem;
use crate::nurbs_curve::{self as c, Curve, MAX_CVS, MAX_DEG};
use crate::nurbs_doc::{self as d, Doc, Item};
use crate::nurbs_solid as so;
use crate::nurbs_surface::{self as s, Surface};
use crate::nurbs_trim::Fail;
use crate::nurbs_vec as v;

type P3 = [f64; 3];

/// A curve record as write3dm takes it: a B-spline of any dimension (3-D edges, 2-D (u, v) curves) or a line.
#[derive(Clone, Debug)]
enum Cv {
    Nurbs { deg: usize, knots: Vec<f64>, cvs: Vec<Vec<f64>>, w: Option<Vec<f64>> },
    Line { a: Vec<f64>, b: Vec<f64>, t: [f64; 2], dim2: bool },
}
impl Cv {
    fn val(&self) -> Value {
        match self {
            Cv::Nurbs { deg, knots, cvs, w } => json!({ "kind": "nurbs", "deg": deg, "knots": knots, "cvs": cvs, "w": w }),
            Cv::Line { a, b, t, dim2 } => {
                let mut m = Map::new();
                m.insert("kind".into(), json!("line"));
                m.insert("a".into(), json!(a));
                m.insert("b".into(), json!(b));
                m.insert("t".into(), json!(t));
                if *dim2 {
                    m.insert("dim".into(), json!(2));
                }
                Value::Object(m)
            }
        }
    }
    fn reversed(&self) -> Cv {
        match self {
            Cv::Line { a, b, t, dim2 } => Cv::Line { a: b.clone(), b: a.clone(), t: *t, dim2: *dim2 },
            Cv::Nurbs { deg, knots, cvs, w } => {
                let (a, b) = (knots.first().copied().unwrap_or(f64::NAN), knots.last().copied().unwrap_or(f64::NAN));
                Cv::Nurbs {
                    deg: *deg,
                    knots: knots.iter().map(|k| a + b - k).rev().collect(),
                    cvs: cvs.iter().rev().cloned().collect(),
                    w: w.as_ref().map(|w| w.iter().rev().copied().collect()),
                }
            }
        }
    }
}

fn curve_out(cu: &Curve) -> Cv {
    Cv::Nurbs { deg: cu.deg, knots: cu.knots.clone(), cvs: cu.cvs.iter().map(|p| p.to_vec()).collect(), w: cu.w.clone() }
}
fn surf_out(sf: &Surface) -> Value {
    json!({ "kind": "nurbs", "degU": sf.deg_u, "degV": sf.deg_v, "knotsU": sf.knots_u, "knotsV": sf.knots_v, "cvs": sf.cvs, "w": sf.w })
}
fn line2(a: [f64; 2], b: [f64; 2]) -> Cv {
    Cv::Line { a: a.to_vec(), b: b.to_vec(), t: [0.0, 1.0], dim2: true }
}
fn line3(a: P3, b: P3) -> Cv {
    Cv::Line { a: a.to_vec(), b: b.to_vec(), t: [0.0, js::max(1e-9, v::dist(&a, &b))], dim2: false }
}
fn polyline(pts: &[Vec<f64>]) -> Cv {
    let mut knots = vec![0.0];
    knots.extend((0..pts.len()).map(|i| i as f64));
    knots.push(pts.len() as f64 - 1.0);
    Cv::Nurbs { deg: 1, knots, cvs: pts.to_vec(), w: None }
}

struct Part {
    uv: Cv,
    uv_a: [f64; 2],
    from: P3,
    to: P3,
    mid: P3,
    curve: Option<Cv>,
    iso: i64,
}
struct FLoop {
    outer: bool,
    parts: Vec<Part>,
}

/// The boundary of one face as runs of points: the patch's own sides (exact curves) and each trim polygon segment.
fn face_loops(sf: &Surface, trim: Option<&crate::nurbs_trim::Trim>) -> Vec<FLoop> {
    let (ua, ub) = s::domain_u(sf);
    let (va, vb) = s::domain_v(sf);
    let at = |p: [f64; 2]| s::point(sf, p[0], p[1]);
    let seg = |p: [f64; 2], q: [f64; 2]| Part {
        uv: line2(p, q),
        uv_a: p,
        from: at(p),
        to: at(q),
        mid: at([(p[0] + q[0]) / 2.0, (p[1] + q[1]) / 2.0]),
        curve: None,
        iso: 0,
    };
    let mut loops: Vec<FLoop> = Vec::new();
    let ring = |l: &[[f64; 2]]| -> Vec<Part> { l.iter().enumerate().map(|(i, p)| seg(*p, l[(i + 1) % l.len()])).collect() };
    match trim.and_then(|t| t.outer.as_ref()) {
        Some(o) => loops.push(FLoop { outer: true, parts: ring(o) }),
        None => {
            let side = |p: [f64; 2], q: [f64; 2], dir: char, t: f64, back: bool, iso: i64| {
                let cv = curve_out(&s::iso_curve(sf, dir, t));
                Part {
                    uv: line2(p, q),
                    uv_a: p,
                    from: at(p),
                    to: at(q),
                    mid: at([(p[0] + q[0]) / 2.0, (p[1] + q[1]) / 2.0]),
                    curve: Some(if back { cv.reversed() } else { cv }),
                    iso,
                }
            };
            loops.push(FLoop {
                outer: true,
                parts: vec![
                    side([ua, va], [ub, va], 'v', va, false, 4),
                    side([ub, va], [ub, vb], 'u', ub, false, 5),
                    side([ub, vb], [ua, vb], 'v', vb, true, 6),
                    side([ua, vb], [ua, va], 'u', ua, true, 3),
                ],
            });
        }
    }
    if let Some(t) = trim {
        for h in &t.holes {
            loops.push(FLoop { outer: false, parts: ring(h) });
        }
    }
    loops
}

/// A flat four-point patch: (u, v) is then an affine map of space, so a curve in the plane has an exact (u, v) curve.
fn flat_map(sf: &Surface, eps: f64) -> Option<impl Fn(P3) -> Vec<f64>> {
    if sf.deg_u != 1 || sf.deg_v != 1 || sf.cvs.len() != 2 || sf.cvs[0].len() != 2 || sf.cvs[1].len() != 2 {
        return None;
    }
    if let Some(w) = &sf.w {
        let w00 = w[0][0];
        if w.iter().flatten().any(|x| *x != w00) {
            return None;
        }
    }
    let (o, b, a, dd) = (sf.cvs[0][0], sf.cvs[0][1], sf.cvs[1][0], sf.cvs[1][1]);
    let x = v::sub(&a, &o);
    let y = v::sub(&b, &o);
    if v::dist(&v::add(&a, &y), &dd) > eps {
        return None;
    }
    let (xx, xy, yy) = (v::dot(&x, &x), v::dot(&x, &y), v::dot(&y, &y));
    let det = xx * yy - xy * xy;
    if !(det > 0.0) {
        return None;
    }
    let (ua, ub) = s::domain_u(sf);
    let (va, vb) = s::domain_v(sf);
    Some(move |p: P3| {
        let q = v::sub(&p, &o);
        let (qx, qy) = (v::dot(&q, &x), v::dot(&q, &y));
        vec![ua + (ub - ua) * (qx * yy - qy * xy) / det, va + (vb - va) * (qy * xx - qx * xy) / det]
    })
}

/// The nearest parameter of p on the curve: dense samples, then a ternary search between the best one's neighbours.
fn nearest(cu: &Curve, p: P3) -> (f64, f64) {
    let (a, b) = c::domain(cu);
    let n = 64 * 1usize.max(cu.cvs.len().saturating_sub(cu.deg));
    let h = (b - a) / n as f64;
    let d = |u: f64| v::dist(&c::point(cu, u), &p);
    let (mut best, mut bd) = (a, d(a));
    for i in 1..=n {
        let u = if i == n { b } else { a + h * i as f64 };
        let x = d(u);
        if x < bd {
            best = u;
            bd = x;
        }
    }
    let (mut lo, mut hi) = (js::max(a, best - h), js::min(b, best + h));
    for _ in 0..60 {
        let m = lo + (hi - lo) / 3.0;
        let q = hi - (hi - lo) / 3.0;
        if d(m) < d(q) {
            hi = q;
        } else {
            lo = m;
        }
    }
    let u = (lo + hi) / 2.0;
    let x = d(u);
    if x < bd { (u, x) } else { (best, bd) }
}

struct Rim {
    nurbs: Curve,
    start: P3,
    mid: P3,
    curve: Cv,
    edge: Option<usize>,
}

/// A trim polygon that runs once round a closed edge curve of the body is that one edge: (rim index, its (u, v) curve, reversed).
fn on_closed(sf: &Surface, part: &FLoop, rims: &[Rim], eps: f64) -> Option<(usize, Cv, bool)> {
    let pts: Vec<P3> = part.parts.iter().map(|p| p.from).collect();
    for (ri, rim) in rims.iter().enumerate() {
        let cu = &rim.nurbs;
        let (a, b) = c::domain(cu);
        let Some(k) = pts.iter().position(|p| v::dist(p, &rim.start) <= eps * 10.0) else { continue };
        if pts.iter().any(|p| nearest(cu, *p).1 > eps * 100.0) {
            continue;
        }
        let next = nearest(cu, pts[(k + 1) % pts.len()]).0;
        let rev = next - a > (b - a) / 2.0;
        let uv = if let Some(map) = flat_map(sf, eps * 100.0) {
            let h = Cv::Nurbs { deg: cu.deg, knots: cu.knots.clone(), cvs: cu.cvs.iter().map(|p| map(*p)).collect(), w: cu.w.clone() };
            if rev { h.reversed() } else { h }
        } else {
            let lp: Vec<Vec<f64>> = part.parts.iter().map(|p| p.uv_a.to_vec()).collect();
            let mut ring: Vec<Vec<f64>> = lp[k..].to_vec();
            ring.extend_from_slice(&lp[..k]);
            ring.push(lp[k].clone());
            polyline(&ring)
        };
        return Some((ri, uv, rev));
    }
    None
}

struct Edge {
    curve: Cv,
    vi: [usize; 2],
    tol: f64,
    uses: u32,
}
struct Trm {
    curve: Cv,
    edge: i64,
    vertices: [usize; 2],
    rev: bool,
    iso: i64,
    tol: f64,
}
struct OutLoop {
    outer: bool,
    trims: Vec<Trm>,
}
struct OutFace {
    surface: usize,
    rev: bool,
    loops: Vec<OutLoop>,
}

struct Counts {
    holes: usize,
    open_edges: usize,
}

struct Face<'a> {
    surface: &'a Surface,
    trim: Option<&'a crate::nurbs_trim::Trim>,
    rev: bool,
}

fn cell_key(c0: &[f64; 3]) -> String {
    format!("{},{},{}", js::num_str(c0[0]), js::num_str(c0[1]), js::num_str(c0[2]))
}

/// Faces to `{ vertices, edges, surfaces, faces }` for write3dm; faces that meet point for point share their edges.
fn brep_of(faces: &[Face], eps: f64, rep: &mut Counts) -> Result<Value, Fail> {
    let mut vertices: Vec<(P3, f64)> = Vec::new();
    let mut grid: HashMap<String, Vec<usize>> = HashMap::new();
    let cell = |p: &P3| -> [f64; 3] { [(p[0] / (eps * 4.0)).floor(), (p[1] / (eps * 4.0)).floor(), (p[2] / (eps * 4.0)).floor()] };
    let mut vertex = |p: P3| -> usize {
        let cl = cell(&p);
        for i in -1..=1 {
            for j in -1..=1 {
                for k in -1..=1 {
                    let key = cell_key(&[cl[0] + f64::from(i), cl[1] + f64::from(j), cl[2] + f64::from(k)]);
                    if let Some(ids) = grid.get(&key) {
                        for id in ids {
                            if v::dist(&vertices[*id].0, &p) <= eps {
                                return *id;
                            }
                        }
                    }
                }
            }
        }
        vertices.push((p, eps));
        let id = vertices.len() - 1;
        grid.entry(cell_key(&cl)).or_default().push(id);
        id
    };
    let mut edges: Vec<Edge> = Vec::new();
    let mut by_ends: HashMap<String, usize> = HashMap::new();
    let mut surfaces: Vec<Value> = Vec::new();
    let mut out: Vec<OutFace> = Vec::new();
    let all: Vec<Vec<FLoop>> = faces.iter().map(|f| face_loops(f.surface, f.trim)).collect();
    // the closed sides of whole patches: exact circles and the like a neighbour's polygon may run along
    let mut rims: Vec<Rim> = Vec::new();
    for loops in &all {
        for l in loops {
            for part in &l.parts {
                let Some(Cv::Nurbs { deg, knots, cvs, w }) = &part.curve else { continue };
                if v::dist(&part.from, &part.to) > eps || v::dist(&part.mid, &part.from) <= eps * 10.0 {
                    continue;
                }
                let pts: Vec<P3> = cvs.iter().map(|p| [p[0], p[1], p[2]]).collect();
                let nurbs = c::clean_curve(*deg as i64, knots, &pts, w.as_deref(), MAX_CVS, MAX_DEG).map_err(Fail::new)?;
                rims.push(Rim {
                    nurbs,
                    start: part.from,
                    mid: part.mid,
                    curve: part.curve.clone().unwrap_or_else(|| line3(part.from, part.to)),
                    edge: None,
                });
            }
        }
    }
    for (fi, f) in faces.iter().enumerate() {
        surfaces.push(surf_out(f.surface));
        let si = surfaces.len() - 1;
        let mut loops_out: Vec<OutLoop> = Vec::new();
        for l in &all[fi] {
            let mut trims: Vec<Trm> = Vec::new();
            let whole = if l.parts.len() > 8 && l.parts[0].curve.is_none() { on_closed(f.surface, l, &rims, eps) } else { None };
            if let Some((ri, uv, rev)) = whole {
                if rims[ri].edge.is_none() {
                    let (start, mid) = (rims[ri].start, rims[ri].mid);
                    let a = vertex(start);
                    let m = vertex(mid);
                    let key = format!("{a}:{a}:{m}");
                    let e = match by_ends.get(&key) {
                        Some(e) => *e,
                        None => {
                            edges.push(Edge { curve: rims[ri].curve.clone(), vi: [a, a], tol: eps, uses: 0 });
                            let e = edges.len() - 1;
                            by_ends.insert(key, e);
                            e
                        }
                    };
                    rims[ri].edge = Some(e);
                }
                let e = rims[ri].edge.unwrap_or(0);
                let vtx = edges[e].vi[0];
                edges[e].uses += 1;
                if !l.outer {
                    rep.holes += 1;
                }
                loops_out.push(OutLoop {
                    outer: l.outer,
                    trims: vec![Trm { curve: uv, edge: e as i64, vertices: [vtx, vtx], rev, iso: 0, tol: eps }],
                });
                continue;
            }
            // a lone face's polygon loop has no neighbour to share with: one closed edge, not one per segment
            if faces.len() == 1 && l.parts.len() > 2 && l.parts[0].curve.is_none() {
                let mut pts: Vec<Vec<f64>> = l.parts.iter().map(|p| p.from.to_vec()).collect();
                pts.push(l.parts[0].from.to_vec());
                let mut uv: Vec<Vec<f64>> = l.parts.iter().map(|p| p.uv_a.to_vec()).collect();
                uv.push(l.parts[0].uv_a.to_vec());
                let vtx = vertex(l.parts[0].from);
                let mut tol = eps;
                for p in &l.parts {
                    let m = v::lerp(&p.from, &p.to, 0.5);
                    tol = js::max(tol, v::dist(&p.mid, &m) * 1.5);
                }
                edges.push(Edge { curve: polyline(&pts), vi: [vtx, vtx], tol, uses: 1 });
                let e = edges.len() - 1;
                if !l.outer {
                    rep.holes += 1;
                }
                loops_out.push(OutLoop {
                    outer: l.outer,
                    trims: vec![Trm { curve: polyline(&uv), edge: e as i64, vertices: [vtx, vtx], rev: false, iso: 0, tol }],
                });
                continue;
            }
            for part in &l.parts {
                let (a, b, m) = (vertex(part.from), vertex(part.to), vertex(part.mid));
                if a == b && m == a {
                    // a side that is one point (a pole)
                    trims.push(Trm { curve: part.uv.clone(), edge: -1, vertices: [a, a], rev: false, iso: part.iso, tol: eps });
                    continue;
                }
                let key = format!("{}:{m}", if a < b { format!("{a}:{b}") } else { format!("{b}:{a}") });
                let mut e = by_ends.get(&key).copied();
                // an edge takes two trims; a third face at the same place starts an edge of its own
                if e.is_none_or(|e| edges[e].uses > 1) {
                    let curve = part.curve.clone().unwrap_or_else(|| line3(part.from, part.to));
                    let dev = if part.curve.is_some() { 0.0 } else { v::dist(&part.mid, &v::lerp(&part.from, &part.to, 0.5)) };
                    edges.push(Edge { curve, vi: [a, b], tol: js::max(eps, dev * 1.5), uses: 0 });
                    let ne = edges.len() - 1;
                    by_ends.insert(key, ne);
                    e = Some(ne);
                }
                let e = e.unwrap_or(0);
                edges[e].uses += 1;
                let rev = if a == b { false } else { edges[e].vi[0] != a };
                trims.push(Trm {
                    curve: part.uv.clone(),
                    edge: e as i64,
                    vertices: [a, b],
                    rev,
                    iso: part.iso,
                    tol: js::max(eps, edges[e].tol),
                });
            }
            if !l.outer {
                rep.holes += 1;
            }
            loops_out.push(OutLoop { outer: l.outer, trims });
        }
        out.push(OutFace { surface: si, rev: f.rev, loops: loops_out });
    }
    rep.open_edges += edges.iter().filter(|e| e.uses == 1).count();
    // only the vertices an edge or a pole uses (the midpoints looked up to tell edges apart are not vertices)
    let mut used: Vec<usize> = Vec::new(); // new index -> old index
    let mut index: HashMap<usize, usize> = HashMap::new();
    let mut keep = |old: usize| -> usize {
        *index.entry(old).or_insert_with(|| {
            used.push(old);
            used.len() - 1
        })
    };
    for e in &mut edges {
        e.vi = [keep(e.vi[0]), keep(e.vi[1])];
    }
    for f in &mut out {
        for l in &mut f.loops {
            for t in &mut l.trims {
                t.vertices = [keep(t.vertices[0]), keep(t.vertices[1])];
            }
        }
    }
    let kept: Vec<Value> = used.iter().map(|o| json!({ "p": vertices[*o].0, "tol": vertices[*o].1 })).collect();
    let edges_j: Vec<Value> = edges.iter().map(|e| json!({ "curve": e.curve.val(), "vi": e.vi, "tol": e.tol })).collect();
    let faces_j: Vec<Value> = out
        .iter()
        .map(|f| {
            let loops: Vec<Value> = f
                .loops
                .iter()
                .map(|l| {
                    let trims: Vec<Value> = l
                        .trims
                        .iter()
                        .map(|t| json!({ "curve": t.curve.val(), "edge": t.edge, "vertices": t.vertices, "rev": t.rev, "iso": t.iso, "tol": t.tol }))
                        .collect();
                    json!({ "outer": l.outer, "trims": trims })
                })
                .collect();
            json!({ "surface": f.surface, "rev": f.rev, "loops": loops })
        })
        .collect();
    Ok(json!({ "vertices": kept, "edges": edges_j, "surfaces": surfaces, "faces": faces_j }))
}

fn rgb(col: &str) -> Value {
    let part = |i: usize| -> f64 { col.get(i..i + 2).and_then(|h| u8::from_str_radix(h, 16).ok()).map_or(f64::NAN, f64::from) };
    json!([part(1), part(3), part(5)])
}

/// An object's layer, own colour and hidden state from the faces (or the one item) it is made of.
fn look_of(doc: &Doc, its: &[&Item]) -> Map<String, Value> {
    let off = |it: &Item| d::layer_hidden(doc, it.layer);
    let shown = its.iter().find(|it| !d::item_hidden(doc, it));
    let a = shown.or_else(|| its.iter().find(|it| off(it))).or_else(|| its.first()).copied();
    let mut m = Map::new();
    let Some(a) = a else { return m };
    // none shows: a layer that is off says so by itself; otherwise the object is written hidden
    let hidden = shown.is_none() && (!off(a) || its.iter().all(|it| it.hidden));
    if let Some(l) = a.layer {
        m.insert("layer".into(), json!(l));
    }
    if let Some(col) = &a.color {
        m.insert("color".into(), rgb(col));
    }
    if hidden {
        m.insert("hidden".into(), json!(true));
    }
    m
}

/// The layer table for the file; objects on no layer get one that is shown.
fn layers_of(doc: &Doc, objects: &mut [Value]) -> Vec<Value> {
    let mut layers: Vec<Value> = doc
        .layers
        .iter()
        .map(|l| {
            let mut m = Map::new();
            m.insert("name".into(), json!(l.name));
            if let Some(c) = &l.color {
                m.insert("color".into(), rgb(c));
            }
            if let Some(p) = l.parent {
                m.insert("parent".into(), json!(p));
            }
            if l.hidden {
                m.insert("hidden".into(), json!(true));
            }
            Value::Object(m)
        })
        .collect();
    let has_layer = |o: &Value| o.get("layer").is_some();
    if !layers.is_empty() && objects.iter().any(|o| !has_layer(o)) {
        let mut name = "Default".to_string();
        let mut n = 2;
        while doc.layers.iter().any(|l| l.parent.is_none() && l.name == name) {
            name = format!("Default ({n})");
            n += 1;
        }
        layers.push(json!({ "name": name }));
        let at = layers.len() - 1;
        for o in objects.iter_mut().filter(|o| !has_layer(o)) {
            if let Some(m) = o.as_object_mut() {
                m.insert("layer".into(), json!(at));
            }
        }
    }
    layers
}

fn put(mut m: Map<String, Value>, extra: Map<String, Value>) -> Value {
    m.extend(extra);
    Value::Object(m)
}

/// `to3dm(doc)` → `{ objects, layers, report: { surfaces, curves, breps, holes, solids, openEdges }, userText }`.
pub fn to3dm(doc: &Doc) -> Result<Value, Fail> {
    let mut rep = Counts { holes: 0, open_edges: 0 };
    let (mut surfaces_n, mut curves_n, mut breps_n, mut solids_n) = (0usize, 0usize, 0usize, 0usize);
    let mut objects: Vec<Value> = Vec::new();
    let mut in_solid: std::collections::HashSet<&str> = std::collections::HashSet::new();
    let eps_of = |faces: &[&Item]| -> f64 {
        let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        for f in faces {
            if let Some(sf) = f.surface() {
                for row in &sf.cvs {
                    for p in row {
                        for k in 0..3 {
                            lo[k] = js::min(lo[k], p[k]);
                            hi[k] = js::max(hi[k], p[k]);
                        }
                    }
                }
            }
        }
        js::max(1e-7, v::dist(&lo, &hi) * 1e-7)
    };
    let user_text = |it: &Item| if it.user_text.is_empty() { None } else { Some(d::user_text_json(&it.user_text)) };
    for b in so::solids(doc) {
        let faces: Vec<&Item> =
            b.faces.iter().filter_map(|id| doc.items.iter().rev().find(|i| i.id == *id)).filter(|it| it.is_surface()).collect();
        if faces.is_empty() {
            continue;
        }
        let flipped: Vec<bool> = (|| {
            let its = so::faces_of(doc, &b.id).ok()?;
            let sf: Vec<so::SewFace> = its
                .iter()
                .filter_map(|i| {
                    i.surface().map(|s0| so::SewFace {
                        item: TrimItem { surface: s0.clone(), trim: i.trim.clone() },
                        id: i.id.clone(),
                        open_at: None,
                    })
                })
                .collect();
            let sw = so::sew(&sf, &so::SewOpts { tol: so::TOL, weld: None, gap: None, brep: so::topology_of(doc, &b.id) }).ok()?;
            Some(sw.flipped)
        })()
        .unwrap_or_default();
        for id in &b.faces {
            in_solid.insert(id.as_str());
        }
        let eps = js::max(eps_of(&faces), 1e-4);
        let fs: Vec<Face> = faces
            .iter()
            .enumerate()
            .filter_map(|(i, it)| {
                it.surface().map(|sf| Face { surface: sf, trim: it.trim.as_ref(), rev: flipped.get(i).copied().unwrap_or(false) })
            })
            .collect();
        let brep = brep_of(&fs, eps, &mut rep)?;
        let mut m = Map::new();
        m.insert("type".into(), json!("brep"));
        m.insert("name".into(), json!(if b.name.is_empty() { &b.id } else { &b.name }));
        m.insert("brep".into(), brep);
        let mut o = put(m, look_of(doc, &faces));
        if let Some(t) = faces.iter().find_map(|it| user_text(it)) {
            if let Some(mm) = o.as_object_mut() {
                mm.insert("userText".into(), t);
            }
        }
        objects.push(o);
        solids_n += 1;
        breps_n += 1;
    }
    for it in &doc.items {
        if in_solid.contains(it.id.as_str()) {
            continue;
        }
        let name = if it.name.is_empty() { &it.id } else { &it.name };
        let mut made: Option<Value> = None;
        if let Some(cu) = it.curve() {
            let mut m = Map::new();
            m.insert("type".into(), json!("curve"));
            m.insert("name".into(), json!(name));
            m.insert("curve".into(), curve_out(cu).val());
            made = Some(put(m, look_of(doc, &[it])));
            curves_n += 1;
        } else if let Some(sf) = it.surface() {
            let mut m = Map::new();
            m.insert("name".into(), json!(name));
            if it.trim.is_none() {
                m.insert("type".into(), json!("surface"));
                m.insert("surface".into(), surf_out(sf));
                made = Some(put(m, look_of(doc, &[it])));
                surfaces_n += 1;
            } else {
                let f = [Face { surface: sf, trim: it.trim.as_ref(), rev: false }];
                m.insert("type".into(), json!("brep"));
                m.insert("brep".into(), brep_of(&f, eps_of(&[it]), &mut rep)?);
                made = Some(put(m, look_of(doc, &[it])));
                breps_n += 1;
            }
        }
        if let Some(mut o) = made {
            if let (Some(t), Some(mm)) = (user_text(it), o.as_object_mut()) {
                mm.insert("userText".into(), t);
            }
            objects.push(o);
        }
    }
    let layers = layers_of(doc, &mut objects);
    Ok(json!({
        "objects": objects,
        "layers": layers,
        "report": { "surfaces": surfaces_n, "curves": curves_n, "breps": breps_n, "holes": rep.holes, "solids": solids_n, "openEdges": rep.open_edges },
        "userText": d::user_text_json(&doc.user_text),
    }))
}
