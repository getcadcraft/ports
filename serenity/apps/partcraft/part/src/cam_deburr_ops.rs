//! cam-deburr.js (0.17.0): the parts that read the machine model (`edgeLine`, `faceReader`, `normalOn`, `intoSign`, `innerRim`,
//! `findDeburr`, `leftOut`, `chainOfEdge`) and the operation `opDeburr`: every sharp outer edge of the part found and broken by
//! a chamfer mill or a ball cutter, trimmed against the rest of the part.

use crate::cam_ctx::{Ctx, OpFn};
use crate::cam_deburr::{
    Cutter, DEBURR_MAX_POINTS, DebEdge, Place, Placed, Zone, add, chain_edges, chain_path, circle_through, clamp, closest_on_tri, cross,
    deburr_cutter, dot, join_tol, len, loop_area, mul, place_at, point_on_prim, split_path, sub, surface_guard, thin, unit,
};
use crate::cam_holder::Part;
use crate::cam_model::Model;
use crate::cam_paths::Path;
use crate::cam_tools::profile;
use crate::i18n::t;
use crate::js;
use crate::jv;
use serde_json::{Map, Value};
use std::collections::{HashMap, HashSet};

const DEG: f64 = std::f64::consts::PI / 180.0;
const TAU: f64 = 2.0 * std::f64::consts::PI;
type P3 = [f64; 3];
type R = Result<(), String>;

fn p3(v: Option<&Value>) -> P3 {
    let a = jv::arr(v);
    let g = |k: usize| a.get(k).and_then(|x| jv::as_num(Some(x))).unwrap_or(f64::NAN);
    [g(0), g(1), g(2)]
}
fn at(v: &[P3], k: usize) -> P3 {
    v.get(k).copied().unwrap_or([f64::NAN; 3])
}

/// `edgeLine(model, k, {step, tol})`: the edge's own shape in machine coordinates, points no more than `step` apart and arcs
/// within `tol` of the circle.
pub fn edge_line(model: &Model, k: usize, step: f64, tol: f64) -> Vec<P3> {
    let e = model.edges.get(k).cloned().unwrap_or(Value::Null);
    let pts = model.edge_path(k);
    let circle = match (&pts, jv::s(&e, "type") == "circle") {
        (Some(p), true) if p.len() > 2 => {
            let n = p.len();
            circle_through(p[0], p[n / 3], p[(2 * n) / 3])
        }
        _ => None,
    };
    if let (Some((c, r, n)), Some(pts)) = (circle, &pts) {
        let va = sub(pts[0], c);
        let last = pts[pts.len() - 1];
        let closed = len(sub(pts[0], last)) <= 1e-6 * js::max(1.0, r);
        let angle_of = |p: P3| {
            let v = sub(p, c);
            let a = js::atan2(dot(cross(va, v), n), dot(va, v));
            if a < -1e-9 { a + TAU } else { a }
        };
        let sweep = if closed { TAU } else { angle_of(last) };
        let da = js::min(if r > tol { 2.0 * js::acos(js::max(-1.0, 1.0 - tol / r)) } else { std::f64::consts::PI / 4.0 }, step / r);
        let count = js::max(2.0, (sweep.abs() / da).ceil());
        let w = cross(n, va);
        let cnt = if count.is_finite() && count < 1e8 { count as usize } else { 2 };
        return (0..=cnt)
            .map(|i| {
                let a = (sweep * i as f64) / count;
                add(c, add(mul(va, js::cos(a)), mul(w, js::sin(a))))
            })
            .collect();
    }
    let pts = pts.unwrap_or_else(|| vec![p3(e.get("a")), p3(e.get("b"))]);
    let mut out = vec![pts[0]];
    for i in 1..pts.len() {
        let (a, b) = (pts[i - 1], pts[i]);
        let n = js::max(1.0, (len(sub(b, a)) / step - 1e-9).ceil());
        let nn = if n.is_finite() && n < 1e8 { n as usize } else { 1 };
        for j in 1..=nn {
            out.push(add(a, mul(sub(b, a), j as f64 / n)));
        }
    }
    out
}

/// `faceReader(model)`: the triangles of every face, and the nearest ones to a point.
struct Reader<'a> {
    model: &'a Model,
    by_face: HashMap<i32, Vec<usize>>,
}
impl<'a> Reader<'a> {
    fn new(model: &'a Model) -> Self {
        let mut by_face: HashMap<i32, Vec<usize>> = HashMap::new();
        let tf = model.mesh.tri_face.as_deref().unwrap_or(&[]);
        for k in 0..model.mesh.indices.len() / 3 {
            by_face.entry(tf.get(k).copied().unwrap_or(-1)).or_default().push(k);
        }
        Reader { model, by_face }
    }
    fn vert(&self, i: usize) -> P3 {
        let p = &self.model.mesh.positions;
        [
            p.get(i * 3).copied().unwrap_or(f64::NAN),
            p.get(i * 3 + 1).copied().unwrap_or(f64::NAN),
            p.get(i * 3 + 2).copied().unwrap_or(f64::NAN),
        ]
    }
    fn tri(&self, k: usize) -> [P3; 3] {
        let ix = |j: usize| self.model.mesh.indices.get(k * 3 + j).map_or(0, |v| *v as usize);
        [self.vert(ix(0)), self.vert(ix(1)), self.vert(ix(2))]
    }
    /// The triangles of face i nearest to p (all that touch it equally).
    fn nearest(&self, i: usize, p: P3) -> Vec<[P3; 3]> {
        let (mut bd, mut out) = (f64::INFINITY, Vec::new());
        for &k in self.by_face.get(&(i as i32)).map_or(&[][..], |v| &v[..]) {
            let v = self.tri(k);
            let d = len(sub(p, closest_on_tri(p, v[0], v[1], v[2])));
            if d < bd - 1e-6 {
                bd = d;
                out = vec![v];
            } else if d <= bd + 1e-6 {
                out.push(v);
            }
        }
        out
    }
}
fn tri_normal(v: &[P3; 3]) -> P3 {
    unit(cross(sub(v[1], v[0]), sub(v[2], v[0])))
}

/// What `normalOn(model, rd, i, stations)` answers: the outward normal of a face as a function of a point on it.
enum Normal {
    Plane(P3),
    Cyl { o: P3, d: P3, sign: f64 },
    Known(Vec<(P3, P3)>),
}
struct FaceNormal {
    kind: Normal,
    bore: bool,
}
impl FaceNormal {
    fn at(&self, p: P3) -> P3 {
        match &self.kind {
            Normal::Plane(n) => *n,
            Normal::Cyl { o, d, sign } => {
                let v = sub(p, *o);
                mul(unit(sub(v, mul(*d, dot(v, *d)))), *sign)
            }
            Normal::Known(known) => {
                let (mut a, mut b, mut da, mut db) = (0usize, 1usize, f64::INFINITY, f64::INFINITY);
                for (k, (q, _)) in known.iter().enumerate() {
                    let d = len(sub(p, *q));
                    if d < da {
                        b = a;
                        db = da;
                        a = k;
                        da = d;
                    } else if d < db {
                        b = k;
                        db = d;
                    }
                }
                let na = known.get(a).map_or([f64::NAN; 3], |x| x.1);
                if !(db < f64::INFINITY) {
                    return na;
                }
                let nb = known.get(b).map_or([f64::NAN; 3], |x| x.1);
                let w = if da + db > 0.0 { db / (da + db) } else { 1.0 };
                unit(add(mul(na, w), mul(nb, 1.0 - w)))
            }
        }
    }
}

fn normal_on(model: &Model, rd: &Reader, i: usize, stations: &[P3]) -> FaceNormal {
    let f = model.faces.get(i).cloned().unwrap_or(Value::Null);
    if jv::s(&f, "type") == "plane" && jv::truthy(f.get("n")) {
        return FaceNormal { kind: Normal::Plane(unit(p3(f.get("n")))), bore: false };
    }
    let mesh_at = |p: P3| {
        let mut s = [0.0; 3];
        for v in rd.nearest(i, p) {
            s = add(s, tri_normal(&v));
        }
        unit(s)
    };
    if jv::s(&f, "type") == "cylinder" && jv::truthy(f.get("axis")) {
        let ax = &f["axis"];
        let (o, d) = (p3(ax.get("o")), unit(p3(ax.get("d"))));
        let radial = |p: P3| {
            let v = sub(p, o);
            unit(sub(v, mul(d, dot(v, d))))
        };
        let p0 = at(stations, stations.len() / 2);
        let sign = if dot(radial(p0), mesh_at(p0)) < 0.0 { -1.0 } else { 1.0 };
        return FaceNormal { kind: Normal::Cyl { o, d, sign }, bore: sign < 0.0 };
    }
    let known: Vec<(P3, P3)> = stations.iter().map(|p| (*p, mesh_at(*p))).collect();
    FaceNormal { kind: Normal::Known(known), bore: false }
}

/// `intoSign(rd, i, p, tan, n)`: +1 or -1: which of +-(n x tan) leads from the edge at p into face i. 0 when it cannot be told.
fn into_sign(rd: &Reader, i: usize, p: P3, tan: P3, n: P3) -> f64 {
    let u = cross(n, tan);
    let mut best = 0.0;
    for v in rd.nearest(i, p) {
        let c = mul(add(add(v[0], v[1]), v[2]), 1.0 / 3.0);
        let d = dot(sub(c, p), u);
        if d.abs() > f64::abs(best) {
            best = d;
        }
    }
    js::sign(best)
}

fn tangent_at(pts: &[P3], k: usize) -> P3 {
    unit(sub(at(pts, js::min((pts.len() - 1) as f64, k as f64 + 1.0) as usize), at(pts, js::max(0.0, k as f64 - 1.0) as usize)))
}

/// `innerRim(model, ia, ib, line)`: is the edge part of an inner outline (a window or pocket mouth) of one of its flat faces?
fn inner_rim(model: &Model, ia: usize, ib: usize, line: &[P3]) -> bool {
    let p = at(line, line.len() / 2);
    for i in [ia, ib] {
        let f = model.faces.get(i).cloned().unwrap_or(Value::Null);
        if !jv::truthy(f.get("n")) || p3(f.get("n"))[2].abs() < 1.0 - 1e-9 {
            continue;
        }
        let Ok((_, loops)) = model.face_loops(i as i64) else { continue };
        let (mut best, mut bd): (Option<&Vec<Value>>, f64) = (None, f64::INFINITY);
        for lp in &loops {
            for q in lp {
                for s in 0..=16 {
                    let a = point_on_prim(q, s as f64 / 16.0);
                    let d = js::hypot2(a[0] - p[0], a[1] - p[1]);
                    if d < bd {
                        bd = d;
                        best = Some(lp);
                    }
                }
            }
        }
        if let Some(b) = best {
            if loop_area(b) < 0.0 {
                return true;
            }
        }
    }
    false
}

/// What `findDeburr` answers.
pub struct Found {
    pub edges: Vec<DebEdge>,
    pub angles: Vec<f64>,
    /// vertical, under, shallow, over
    pub skipped: [usize; 4],
    pub left: usize,
}
impl Found {
    fn skipped_value(&self) -> Value {
        jv::obj(vec![
            ("vertical", jv::unum(self.skipped[0])),
            ("under", jv::unum(self.skipped[1])),
            ("shallow", jv::unum(self.skipped[2])),
            ("over", jv::unum(self.skipped[3])),
        ])
    }
}

/// The options of `findDeburr`.
pub struct FindOpts {
    pub limit: f64,
    pub holes: bool,
    pub leave: HashSet<usize>,
    pub cutter: Cutter,
    pub width: f64,
    pub step: f64,
    pub tol: f64,
}

/// `findDeburr(model, opts)`: the part's edges that get a break.
pub fn find_deburr(model: &Model, o: &FindOpts) -> Result<Found, String> {
    let rd = Reader::new(model);
    let part = Part::new(model.mesh.positions.clone(), model.mesh.indices.clone());
    let mut index: HashMap<String, usize> = HashMap::new();
    for (i, f) in model.faces.iter().enumerate() {
        index.entry(js::str_of(f.get("name"))).or_insert(i);
    }
    let mut out: Vec<DebEdge> = Vec::new();
    let mut angles = Vec::new();
    let mut skipped = [0usize; 4];
    let (mut left, mut points) = (0usize, 0.0);
    for (k, e) in model.edges.iter().enumerate() {
        let fa = jv::arr(e.get("faces"));
        let (Some(a), Some(b)) = (fa.first(), fa.get(1)) else { continue };
        if jv::strict_eq(Some(a), Some(b)) {
            continue;
        }
        let (Some(&ia), Some(&ib)) = (index.get(&js::str_of(Some(a))), index.get(&js::str_of(Some(b)))) else { continue };
        let line = edge_line(model, k, o.step, o.tol);
        if line.len() < 2 {
            continue;
        }
        let mut total = 0.0;
        for j in 1..line.len() {
            total += len(sub(line[j], line[j - 1]));
        }
        if !(total > 1e-6) {
            continue;
        }
        let n = line.len() - 1;
        let at5: Vec<usize> = [0.1, 0.3, 0.5, 0.7, 0.9].iter().map(|f| clamp(js::round(f * n as f64), 0.0, n as f64) as usize).collect();
        let cl = |j: usize| clamp(j as f64, 1.0, n as f64 - 1.0) as usize;
        let stations: Vec<P3> = at5.iter().map(|&j| if n < 2 { mul(add(line[0], line[1]), 0.5) } else { line[cl(j)] }).collect();
        let tans: Vec<P3> = at5.iter().map(|&j| tangent_at(&line, if n < 2 { j } else { cl(j) })).collect();
        let fna = normal_on(model, &rd, ia, &stations);
        let fnb = normal_on(model, &rd, ib, &stations);
        let sign_a = into_sign(&rd, ia, stations[2], tans[2], fna.at(stations[2]));
        let sign_b = into_sign(&rd, ib, stations[2], tans[2], fnb.at(stations[2]));
        if sign_a == 0.0 || sign_b == 0.0 || sign_a.is_nan() || sign_b.is_nan() {
            continue;
        }
        let mut turn_angles = Vec::new();
        let mut outer_n = 0;
        for (s, p) in stations.iter().enumerate() {
            let (na, nb) = (fna.at(*p), fnb.at(*p));
            let angle = js::acos(clamp(dot(na, nb), -1.0, 1.0)) / DEG;
            let ua = mul(unit(cross(na, tans[s])), sign_a);
            turn_angles.push(angle);
            if dot(nb, ua) < 0.0 {
                outer_n += 1;
            }
        }
        let mut sorted = turn_angles.clone();
        sorted.sort_by(|x, y| x.partial_cmp(y).unwrap_or(std::cmp::Ordering::Equal));
        let angle = sorted[2];
        if outer_n < 3 || angle < o.limit - 1e-6 {
            continue;
        }
        let hole = (fna.bore || fnb.bore) && jv::s(e, "type") == "circle";
        if !o.holes && (hole || inner_rim(model, ia, ib, &line)) {
            continue;
        }
        if o.leave.contains(&k) {
            left += 1;
            continue;
        }
        let mut atv: Vec<Option<Placed>> = Vec::new();
        let mut whys: Vec<(&'static str, usize)> = Vec::new();
        for (j, p) in line.iter().enumerate() {
            let tan = tangent_at(&line, j);
            let (na, nb) = (fna.at(*p), fnb.at(*p));
            let r = place_at(*p, tan, na, nb, mul(unit(cross(na, tan)), sign_a), mul(unit(cross(nb, tan)), sign_b), o.width, o.cutter);
            match r {
                Place::Why(w) => {
                    match whys.iter_mut().find(|x| x.0 == w) {
                        Some(x) => x.1 += 1,
                        None => whys.push((w, 1)),
                    }
                    atv.push(None);
                }
                Place::At { t: tt, l, depth } => atv.push(Some(Placed { t: tt, l, depth })),
            }
        }
        points += line.len() as f64;
        if points > DEBURR_MAX_POINTS {
            return Err(t("mfg.deburr.too_long", &[]));
        }
        if atv.iter().filter(|x| x.is_some()).count() * 2 < atv.len() {
            // Object.keys order = first seen; the sort is stable and puts the most frequent first
            let mut ks = whys.clone();
            ks.sort_by_key(|x| std::cmp::Reverse(x.1));
            if let Some((why, _)) = ks.first() {
                let slot = match *why {
                    "vertical" => 0,
                    "under" => 1,
                    _ => 2,
                };
                skipped[slot] += 1;
            }
            continue;
        }
        let covered = stations.iter().all(|p| {
            let b = unit(add(fna.at(*p), fnb.at(*p)));
            let h = js::hypot2(b[0], b[1]);
            let m = if h == 0.0 { 1.0 } else { h };
            part.part_top(p[0] + (0.02 * b[0]) / m, p[1] + (0.02 * b[1]) / m, 0.005, p[2] + 0.1, false) > p[2] + 0.1
        });
        if covered {
            skipped[3] += 1;
            continue;
        }
        out.push(DebEdge { i: k, line, at: atv });
        angles.push(angle);
    }
    Ok(Found { edges: out, angles, skipped, left })
}

/// `leftOut(model, refs)`: edge indices of the references in the "Leave out" list that are still on the part.
pub fn left_out(model: &Model, refs: &[Value]) -> HashSet<usize> {
    refs.iter().map(|r| model.edge_index(r)).filter(|k| *k >= 0).map(|k| k as usize).collect()
}

/// `chainOfEdge(model, tool, params, k)`: the chain of kept edges that edge `k` belongs to; empty when the edge gets no break.
pub fn chain_of_edge(model: &Model, tool: &Value, params: &Value, k: usize) -> Result<Vec<usize>, String> {
    let cutter = deburr_cutter(tool, params)?;
    let found = find_deburr(
        model,
        &FindOpts {
            limit: jv::n(params, "sharp"),
            holes: jv::truthy(params.get("holes")),
            leave: HashSet::new(),
            cutter,
            width: jv::n(params, "breakWidth"),
            step: 1.0,
            tol: 0.05,
        },
    )?;
    let chains = chain_edges(&found.edges, join_tol(model.tol));
    Ok(chains.iter().find(|c| c.parts.iter().any(|p| p.i == k)).map(|c| c.parts.iter().map(|p| p.i).collect()).unwrap_or_default())
}

/// `opDeburr(op, ctx, P)`.
pub fn op_deburr(op: &Value, ctx: &mut Ctx, pa: &mut Path) -> R {
    let model = ctx.model.clone();
    let tool = ctx.tool.clone();
    let sp = ctx.sp.clone();
    let p = op["params"].clone();
    let cutter = deburr_cutter(&tool, &p)?;
    let tool_d = jv::n(&tool, "d");
    let found = find_deburr(
        &model,
        &FindOpts {
            limit: jv::n(&p, "sharp"),
            holes: jv::truthy(p.get("holes")),
            leave: left_out(&model, jv::arr(op["geo"].get("edges"))),
            cutter,
            width: jv::n(&p, "breakWidth"),
            step: js::min(0.25, js::max(0.05, tool_d / 16.0)),
            tol: jv::n(&p, "tolerance"),
        },
    )?;
    let chains = chain_edges(&found.edges, join_tol(model.tol));
    if chains.is_empty() {
        return Err(t(if found.left > 0 { "mfg.deburr.all_left" } else { "mfg.deburr.none" }, &[]));
    }
    let mut zones: Vec<Zone> = Vec::new();
    let mut zone_depth: Vec<f64> = Vec::new();
    for e in &found.edges {
        let mut last: Option<Placed> = None;
        for k in 1..e.line.len() {
            let a = e.at.get(k - 1).copied().flatten().or(last);
            let b = e.at.get(k).copied().flatten().or(a);
            let Some(a) = a else { continue };
            let b = b.unwrap_or(a);
            last = Some(b);
            zones.push(Zone { a: e.line[k - 1], b: e.line[k], l: js::max(a.l, b.l) });
            zone_depth.push(js::max(a.depth, b.depth));
        }
    }
    let r = tool_d / 2.0;
    let prof = profile(&tool);
    let paths: Vec<(bool, Vec<Option<P3>>)> = chains.iter().map(|c| (c.closed, chain_path(c))).collect();
    let boxes: Vec<[f64; 4]> = paths
        .iter()
        .map(|(_, pts)| {
            let mut b = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
            for q in pts.iter().flatten() {
                b[0] = js::min(b[0], q[0]);
                b[1] = js::min(b[1], q[1]);
                b[2] = js::max(b[2], q[0]);
                b[3] = js::max(b[3], q[1]);
            }
            b
        })
        .collect();
    let near =
        |x0: f64, y0: f64, x1: f64, y1: f64| boxes.iter().any(|b| x1 >= b[0] - r && x0 <= b[2] + r && y1 >= b[1] - r && y0 <= b[3] + r);
    let guard = surface_guard(&model.mesh.positions, &model.mesh.indices, &zones, r, &near);
    let h = |rho: f64| prof.h(rho);
    let bad = |q: P3| guard.hits(q, &h);
    let tol = jv::n(&p, "tolerance");
    let (mut trimmed, mut total) = (0usize, 0.0);
    let mut pieces: Vec<(Vec<P3>, bool)> = Vec::new();
    for (closed, pts) in &paths {
        let (ps, cut) = split_path(pts, *closed, &bad, r);
        if cut {
            trimmed += 1;
        }
        for piece in ps {
            if piece.pts.len() > 1 {
                pieces.push((thin(&piece.pts, tol / 2.0), piece.closed));
            }
        }
    }
    if pieces.is_empty() {
        return Err(t("mfg.deburr.all_trimmed", &[]));
    }
    let st = ctx.model.stock.max[2];
    let lift = |z: f64| match ctx.clamp_z {
        None => z,
        Some(c) => js::max(z, c),
    };
    let clearance = lift(st + jv::n(&p, "clearance"));
    let retract = lift(js::min(st + jv::n(&p, "clearance"), st + jv::n(&p, "retract")));
    let mut rest = pieces;
    let (feed, plunge) = (jv::n(&sp, "feed"), jv::n(&sp, "plunge"));
    while !rest.is_empty() {
        let from = pa.pos.map_or([0.0, 0.0], |q| [q[0], q[1]]);
        let (mut bi, mut br, mut bd) = (0usize, 0usize, f64::INFINITY);
        for (i, (pts, closed)) in rest.iter().enumerate() {
            let n = pts.len();
            let starts: Vec<usize> = if *closed { (0..n).collect() } else { vec![0, n - 1] };
            for k in starts {
                let d = js::hypot2(pts[k][0] - from[0], pts[k][1] - from[1]);
                if d < bd - 1e-9 {
                    bd = d;
                    bi = i;
                    br = k;
                }
            }
        }
        let (mut pts, closed) = rest.remove(bi);
        if closed {
            let lp: Vec<P3> = pts[..pts.len() - 1].to_vec();
            let k = br % lp.len();
            let mut v: Vec<P3> = lp[k..].to_vec();
            v.extend_from_slice(&lp[..k]);
            v.push(lp[k]);
            pts = v;
        } else if br != 0 {
            pts.reverse();
        }
        let s = pts[0];
        if pa.pos.is_none() {
            pa.rapid(s[0], s[1], clearance);
        }
        pa.rapid_z(retract);
        pa.rapid(s[0], s[1], retract);
        pa.rapid_z(js::min(retract, js::max(s[2], ctx.stock_at(s[0], s[1], r)) + jv::n(&p, "feedHeight")));
        pa.feed_z(s[2], plunge)?;
        for k in 1..pts.len() {
            pa.feed(pts[k][0], pts[k][1], pts[k][2], feed);
            total += len(sub(pts[k], pts[k - 1]));
        }
        pa.rapid_z(retract);
    }
    pa.rapid_z(clearance);
    ctx.breaks = Some(Value::Array(
        zones
            .iter()
            .zip(&zone_depth)
            .map(|(z, d)| jv::obj(vec![("a", jv::pt3(z.a)), ("b", jv::pt3(z.b)), ("L", jv::num(z.l)), ("depth", jv::num(*d))]))
            .collect(),
    ));
    let mut info = Map::new();
    info.insert("chains".into(), jv::unum(chains.len()));
    info.insert("edges".into(), jv::unum(found.edges.len()));
    info.insert("trimmed".into(), jv::unum(trimmed));
    info.insert("skipped".into(), found.skipped_value());
    info.insert("left".into(), jv::unum(found.left));
    info.insert("length".into(), jv::num(js::fixed_num(total, 3)));
    info.insert("edgeIds".into(), Value::Array(found.edges.iter().map(|e| jv::unum(e.i)).collect()));
    ctx.info_set("deburr", Value::Object(info));
    let _ = &found.angles;
    Ok(())
}

/// `opDeburr` in the operation table.
pub fn deburr_ops() -> Vec<(&'static str, OpFn)> {
    vec![("deburr", op_deburr)]
}
