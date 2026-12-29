//! nurbs/from3dm.js — a .3dm model as read by `dm3_read` turned into an exact Surfaces patch set: NURBS curves, trimmed NURBS
//! surfaces and solids, no triangles in between. NURBS, planes, revolutions, sums, extrusions (walls and flat caps), lines, arcs,
//! polylines and poly curves are written as NURBS with the same points as the file's, keeping each parameter range so the file's
//! (u, v) trim curves stay valid. Only the trim loops themselves are polygons in (u, v). Meshes are counted, not taken. Ported from
//! `modelcraft-v0.17.0/app/nurbs/from3dm.js`: `from3dm` with its helpers `clamp_start`, `clamp`, `full_knots`, `arc_data`,
//! `curve_data`, `surface_data`, `edge_fractions`, `face_trim`, `whole_domain`, `layer_table`, `no_color`.
//!
//! Where the JavaScript throws (a curve class it cannot read, a trim curve that cannot be read, an index that is not there) the
//! object is counted as `failed`, as the JS `try`/`catch` does. An arc turning more than 4096 pieces is refused (the JS would
//! build the pieces without a limit).

use std::collections::{HashMap, HashSet};

use cc_m3d::js;
use cc_m3d::nurbs_curve::{self as c, Curve, MAX_CVS, MAX_DEG};
use cc_m3d::nurbs_doc::{self as d, CAPS, Doc, Layer as DocLayer};
use cc_m3d::nurbs_json as nj;
use cc_m3d::nurbs_solid::{self as so, AddSolidOpts};
use cc_m3d::nurbs_surface::{self as s, Surface};
use cc_m3d::nurbs_trim::{Fail, MAX_LOOP_POINTS};
use serde_json::{Value, json};

use crate::dm3_geom as g;
use crate::dm3_objects::{Brep, BrepFace, Extrusion, Layer, Obj};
use crate::dm3_read::Model3dm;

type P3 = [f64; 3];
type P4 = [f64; 4];
type E<T> = Result<T, String>;

fn lin(t: f64, a0: f64, a1: f64, b0: f64, b1: f64) -> f64 {
    if a1 == a0 { b0 } else { b0 + (t - a0) * (b1 - b0) / (a1 - a0) }
}
const I4: [f64; 16] = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];

fn sub3(a: P3, b: P3) -> P3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn add3(a: P3, b: P3) -> P3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn mul3(a: P3, k: f64) -> P3 {
    [a[0] * k, a[1] * k, a[2] * k]
}
fn dot3(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn len3(a: P3) -> f64 {
    dot3(a, a).sqrt()
}
fn norm3(a: P3) -> P3 {
    let l = len3(a);
    if l > 1e-300 { mul3(a, 1.0 / l) } else { [0.0; 3] }
}
fn cross3(a: P3, b: P3) -> P3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn dist3(a: P3, b: P3) -> f64 {
    len3(sub3(a, b))
}
fn cart(q: P4) -> P3 {
    [q[0] / q[3], q[1] / q[3], q[2] / q[3]]
}

// ------------------------------------------------------------------------------------------- curves (homogeneous control points)

/// `clampStart(p, U, P)`: one end of a B-spline made clamped: the end knot inserted up to multiplicity p, what lies before it dropped.
fn clamp_start(p: usize, u0: &[f64], p0: &[P4]) -> E<(Vec<f64>, Vec<P4>)> {
    let a = *u0.get(p).ok_or("knots")?;
    if u0.first() == Some(&a) {
        return Ok((u0.to_vec(), p0.to_vec()));
    }
    let mut u = u0.to_vec();
    let mut pp = p0.to_vec();
    for _ in 0..(u0.len() + p0.len() + 8) {
        let mut k = p;
        while k + 1 < u.len() && u[k + 1] == a {
            k += 1;
        }
        let mut sm = 0usize;
        let mut i = k as i64;
        while i >= 0 && u.get(i as usize) == Some(&a) {
            sm += 1;
            i -= 1;
        }
        if sm >= p {
            let mut nu = vec![a];
            nu.extend_from_slice(u.get(k + 1 - p..).ok_or("knots")?);
            return Ok((nu, pp.get(k - p..).ok_or("points")?.to_vec()));
        }
        let mut q: Vec<P4> = pp.get(..k + 1 - p).ok_or("points")?.to_vec();
        for i in (k + 1 - p)..=(k - sm) {
            let al = (a - u.get(i).ok_or("knots")?) / (u.get(i + p).ok_or("knots")? - u[i]);
            let (pi, pm) = (pp.get(i).ok_or("points")?, pp.get(i - 1).ok_or("points")?);
            q.push([0, 1, 2, 3].map(|d| al * pi[d] + (1.0 - al) * pm[d]));
        }
        for i in (k - sm)..pp.len() {
            q.push(pp[i]);
        }
        u.insert(k + 1, a);
        pp = q;
    }
    Err("clamp".into())
}

fn clamp(p: usize, u: &[f64], pts: &[P4]) -> E<(Vec<f64>, Vec<P4>)> {
    let (u1, p1) = clamp_start(p, u, pts)?;
    let ur: Vec<f64> = u1.iter().rev().map(|x| -x).collect();
    let pr: Vec<P4> = p1.iter().rev().copied().collect();
    let (u2, p2) = clamp_start(p, &ur, &pr)?;
    let uo: Vec<f64> = u2
        .iter()
        .rev()
        .map(|x| {
            let y = -x;
            if y == 0.0 || y.is_nan() { 0.0 } else { y }
        })
        .collect();
    Ok((uo, p2.into_iter().rev().collect()))
}

/// `fullKnots(p, K, P)`: openNURBS knots (no end knots) → the full clamped vector and control points.
fn full_knots(p: usize, k: &[f64], pts: &[P4]) -> E<(Vec<f64>, Vec<P4>)> {
    let (f, l) = (*k.first().ok_or("knots")?, *k.last().ok_or("knots")?);
    let mut u = vec![f];
    u.extend_from_slice(k);
    u.push(l);
    clamp(p, &u, pts)
}

fn to_curve(deg: usize, knots: &[f64], pts: &[P4]) -> E<Curve> {
    let h = c::from_h(deg, knots, pts);
    c::clean_curve(h.deg as i64, &h.knots, &h.cvs, h.w.as_deref(), MAX_CVS, MAX_DEG).map_err(|e| e.to_string())
}

/// A file parameter → the NURBS parameter (`map` of the JS data records).
#[derive(Clone, Debug)]
enum TMap {
    Same,
    Arc { t0: f64, dt: f64, n: f64, th: f64 },
    Poly { t: Vec<f64>, parts: Vec<(TMap, [f64; 2], f64, f64)> },
}

impl TMap {
    fn at(&self, t: f64) -> f64 {
        match self {
            TMap::Same => t,
            TMap::Arc { t0, dt, n, th } => {
                let i = js::min(n - 1.0, js::max(0.0, ((t - t0) / dt).floor()));
                let phi = js::min(1.0, js::max(0.0, (t - (t0 + dt * i)) / dt)) * th.abs();
                let s0 = (phi / 2.0).sin();
                let s1 = ((th.abs() - phi) / 2.0).sin();
                t0 + dt * (i + s0 / (s0 + s1))
            }
            TMap::Poly { t: ts, parts } => {
                let mut i = 0usize;
                while i + 1 < parts.len() && t > ts.get(i + 1).copied().unwrap_or(f64::NAN) {
                    i += 1;
                }
                match parts.get(i) {
                    Some((m, sd, t0, t1)) => lin(m.at(lin(t, *t0, *t1, sd[0], sd[1])), sd[0], sd[1], *t0, *t1),
                    None => f64::NAN,
                }
            }
        }
    }
}

struct ArcData {
    knots: Vec<f64>,
    pts: Vec<(P3, f64)>,
    map: TMap,
}

/// `arcData(o, x, y, a0, a1, t0, t1)`: a circular arc about `o` (radial vectors x, y of length r) from angle a0 to a1, over [t0, t1].
fn arc_data(o: P3, x: P3, y: P3, a0: f64, a1: f64, t0: f64, t1: f64) -> E<ArcData> {
    let nf = js::max(1.0, ((a1 - a0).abs() / (std::f64::consts::PI / 2.0) - 1e-9).ceil());
    if !(nf <= 4096.0) {
        return Err("arc".into());
    }
    let n = nf as usize;
    let th = (a1 - a0) / nf;
    let h = (th / 2.0).cos();
    let dt = (t1 - t0) / nf;
    let at = |a: f64, k: f64| -> P3 { [0, 1, 2].map(|d| o[d] + (x[d] * a.cos() + y[d] * a.sin()) / k) };
    let mut pts: Vec<(P3, f64)> = Vec::new();
    let mut knots = vec![t0, t0, t0];
    for i in 0..n {
        let s = a0 + th * i as f64;
        if i == 0 {
            pts.push((at(s, 1.0), 1.0));
        }
        pts.push((at(s + th / 2.0, h), h));
        pts.push((at(s + th, 1.0), 1.0));
        let e = if i == n - 1 { t1 } else { t0 + dt * (i + 1) as f64 };
        knots.push(e);
        knots.push(e);
    }
    knots.push(t1);
    Ok(ArcData { knots, pts, map: TMap::Arc { t0, dt, n: nf, th } })
}

struct CurveData {
    deg: usize,
    knots: Vec<f64>,
    p: Vec<P4>,
    map: TMap,
}

fn h_of(p: P3, w: f64) -> P4 {
    [p[0] * w, p[1] * w, p[2] * w, w]
}

/// `curveData(G, c)`: a file curve as { deg, knots, P (homogeneous), map(file parameter) → NURBS parameter }.
fn curve_data(cv: &Obj) -> E<CurveData> {
    let dom = g::curve_domain(cv);
    match cv {
        Obj::NurbsCurve(n) => {
            let size = n.dim + usize::from(n.rat);
            let mut pts: Vec<P4> = Vec::new();
            for i in 0..n.n {
                let q = n.cvs.get(i * size..i * size + size).ok_or("cvs")?;
                let w = if n.rat { q[n.dim] } else { 1.0 };
                pts.push([q[0], if n.dim > 1 { q[1] } else { 0.0 }, if n.dim > 2 { q[2] } else { 0.0 }, w]);
            }
            let (knots, q) = full_knots(n.order.checked_sub(1).ok_or("order")?, &n.knots, &pts)?;
            Ok(CurveData { deg: n.order - 1, knots, p: q, map: TMap::Same })
        }
        Obj::LineCurve(l) => Ok(CurveData {
            deg: 1,
            knots: vec![dom[0], dom[0], dom[1], dom[1]],
            p: vec![[l.a[0], l.a[1], l.a[2], 1.0], [l.b[0], l.b[1], l.b[2], 1.0]],
            map: TMap::Same,
        }),
        Obj::PolylineCurve(pc) => {
            let n = pc.pts.len();
            let up = pc.t.len() == n && pc.t.iter().enumerate().all(|(i, t)| i == 0 || *t > pc.t[i - 1]);
            let t: Vec<f64> = if up {
                pc.t.clone()
            } else {
                (0..n).map(|i| lin(i as f64, 0.0, n as f64 - 1.0, dom[0], if dom[1] > dom[0] { dom[1] } else { dom[0] + 1.0 })).collect()
            };
            let (t0, tn) = (*t.first().ok_or("polyline")?, t[n - 1]);
            let mut knots = vec![t0];
            knots.extend_from_slice(&t);
            knots.push(tn);
            Ok(CurveData { deg: 1, knots, p: pc.pts.iter().map(|p| [p[0], p[1], p[2], 1.0]).collect(), map: TMap::Same })
        }
        Obj::ArcCurve(a) => {
            let r = a.radius;
            let ad = arc_data(a.plane.o, mul3(a.plane.x, r), mul3(a.plane.y, r), a.angle[0], a.angle[1], dom[0], dom[1])?;
            Ok(CurveData { deg: 2, knots: ad.knots, p: ad.pts.iter().map(|(p, w)| h_of(*p, *w)).collect(), map: ad.map })
        }
        Obj::PolyCurve(pc) => {
            struct Part {
                deg: usize,
                knots: Vec<f64>,
                p: Vec<P4>,
            }
            let mut parts: Vec<Part> = Vec::new();
            let mut maps: Vec<(TMap, [f64; 2], f64, f64)> = Vec::new();
            for (i, sg) in pc.segs.iter().enumerate() {
                let d = curve_data(sg)?;
                let sd = g::curve_domain(sg);
                let (t0, t1) = (*pc.t.get(i).ok_or("t")?, *pc.t.get(i + 1).ok_or("t")?);
                let mut knots: Vec<f64> = d.knots.iter().map(|k| lin(*k, sd[0], sd[1], t0, t1)).collect();
                let n = knots.len();
                for k in 0..=d.deg {
                    if k < n {
                        knots[k] = t0;
                        knots[n - 1 - k] = t1;
                    }
                }
                parts.push(Part { deg: d.deg, knots, p: d.p });
                maps.push((d.map, sd, t0, t1));
            }
            let deg = parts.iter().map(|p| p.deg).max().ok_or("segments")?;
            let mut knots: Option<Vec<f64>> = None;
            let mut pts: Vec<P4> = Vec::new();
            for d in &parts {
                let e = if d.deg < deg {
                    let cv = to_curve(d.deg, &d.knots, &d.p)?;
                    let el = c::elevate_with(&cv, deg - d.deg, false).map_err(|e| e.to_string())?;
                    Part { deg, knots: el.knots.clone(), p: c::hcvs(&el) }
                } else {
                    Part { deg: d.deg, knots: d.knots.clone(), p: d.p.clone() }
                };
                match knots.as_mut() {
                    None => {
                        knots = Some(e.knots[..e.knots.len().saturating_sub(1)].to_vec());
                        pts = e.p.clone();
                    }
                    Some(kn) => {
                        let k = pts.last().ok_or("points")?[3] / e.p.first().ok_or("points")?[3];
                        let from = (deg + 1).min(e.knots.len());
                        let to = e.knots.len().saturating_sub(1).max(from);
                        kn.extend_from_slice(&e.knots[from..to]);
                        pts.extend(e.p.iter().skip(1).map(|q| q.map(|v| v * k)));
                    }
                }
            }
            let mut kn = knots.ok_or("segments")?;
            kn.push(*pc.t.last().ok_or("t")?);
            Ok(CurveData { deg, knots: kn, p: pts, map: TMap::Poly { t: pc.t.clone(), parts: maps } })
        }
        other => Err(format!("curve {}", other.cls())),
    }
}

// ----------------------------------------------------------------------------------------------------------------- surfaces

/// A grid of (point, weight) as a surface (the JS `grid`).
fn grid(deg_u: usize, deg_v: usize, knots_u: Vec<f64>, knots_v: Vec<f64>, gr: &[Vec<(P3, f64)>]) -> Surface {
    Surface {
        deg_u,
        deg_v,
        knots_u,
        knots_v,
        cvs: gr.iter().map(|r| r.iter().map(|x| x.0).collect()).collect(),
        w: Some(gr.iter().map(|r| r.iter().map(|x| x.1).collect()).collect()),
    }
}

fn bilinear(ku: [f64; 2], kv: [f64; 2], corner: &dyn Fn(usize, usize) -> P3) -> Surface {
    let gr: Vec<Vec<(P3, f64)>> = (0..2).map(|i| (0..2).map(|j| (corner(i, j), 1.0)).collect()).collect();
    grid(1, 1, vec![ku[0], ku[0], ku[1], ku[1]], vec![kv[0], kv[0], kv[1], kv[1]], &gr)
}

struct SurfData {
    s: Surface,
    mu: TMap,
    mv: TMap,
}

/// `surfaceData(G, s)`: a file surface as { s: surface, mu, mv (the file's (u, v) → the surface's) }.
fn surface_data(sf: &Obj) -> E<SurfData> {
    match sf {
        Obj::NurbsSurface(n) => {
            let size = n.dim + usize::from(n.rat);
            let (nu, nv) = (n.n[0], n.n[1]);
            let (pu, pv) = (n.order[0].checked_sub(1).ok_or("order")?, n.order[1].checked_sub(1).ok_or("order")?);
            let mut rows: Vec<Vec<P4>> = Vec::new();
            for i in 0..nu {
                let mut row = Vec::new();
                for j in 0..nv {
                    let o = (i * nv + j) * size;
                    let q = n.cvs.get(o..o + size).ok_or("cvs")?;
                    row.push([q[0], q[1], if n.dim > 2 { q[2] } else { 0.0 }, if n.rat { q[n.dim] } else { 1.0 }]);
                }
                rows.push(row);
            }
            let mut kv: Vec<f64> = Vec::new();
            let mut rows2: Vec<Vec<P4>> = Vec::new();
            for r in &rows {
                let (k, q) = full_knots(pv, &n.knots[1], r)?;
                kv = k;
                rows2.push(q);
            }
            let first = rows2.first().ok_or("rows")?;
            let mut ku: Vec<f64> = Vec::new();
            let mut cols: Vec<Vec<P4>> = Vec::new();
            for j in 0..first.len() {
                let col: Vec<P4> = rows2.iter().map(|r| r[j]).collect();
                let (k, q) = full_knots(pu, &n.knots[0], &col)?;
                ku = k;
                cols.push(q);
            }
            let n0 = cols.first().ok_or("cols")?.len();
            let gr: Vec<Vec<(P3, f64)>> = (0..n0).map(|i| cols.iter().map(|cc| (cart(cc[i]), cc[i][3])).collect()).collect();
            Ok(SurfData { s: grid(pu, pv, ku, kv, &gr), mu: TMap::Same, mv: TMap::Same })
        }
        Obj::PlaneSurface(p) => {
            let s = bilinear(p.domain[0], p.domain[1], &|i, j| g::surface_at(sf, p.domain[0][i], p.domain[1][j]));
            Ok(SurfData { s, mu: TMap::Same, mv: TMap::Same })
        }
        Obj::SumSurface(m) => {
            let a = curve_data(m.curves[0].as_deref().ok_or("curve")?)?;
            let b = curve_data(m.curves[1].as_deref().ok_or("curve")?)?;
            let gr: Vec<Vec<(P3, f64)>> =
                a.p.iter().map(|p| b.p.iter().map(|q| (add3(add3(cart(*p), cart(*q)), m.base), p[3] * q[3])).collect()).collect();
            Ok(SurfData { s: grid(a.deg, b.deg, a.knots, b.knots, &gr), mu: a.map, mv: b.map })
        }
        Obj::RevSurface(r) => {
            let prof = curve_data(r.curve.as_deref().ok_or("curve")?)?;
            let (o, e) = (r.axis[0], r.axis[1]);
            let z = norm3(sub3(e, o));
            let mut ring: Option<ArcData> = None;
            let mut cols: Vec<Vec<(P3, f64)>> = Vec::new();
            for q in &prof.p {
                let p = cart(*q);
                let f = add3(o, mul3(z, dot3(sub3(p, o), z)));
                let x = sub3(p, f);
                let rg = arc_data(f, x, cross3(z, x), r.angle[0], r.angle[1], r.t[0], r.t[1])?;
                cols.push(rg.pts.iter().map(|rr| (rr.0, rr.1 * q[3])).collect());
                ring = Some(rg);
            }
            let ring = ring.ok_or("profile")?;
            let gr: Vec<Vec<(P3, f64)>> = (0..ring.pts.len()).map(|i| cols.iter().map(|cc| cc[i]).collect()).collect();
            if !r.transposed {
                Ok(SurfData { s: grid(2, prof.deg, ring.knots, prof.knots, &gr), mu: ring.map, mv: prof.map })
            } else {
                Ok(SurfData { s: grid(prof.deg, 2, prof.knots, ring.knots, &cols), mu: prof.map, mv: ring.map })
            }
        }
        other => Err(format!("surface {}", other.cls())),
    }
}

// ------------------------------------------------------------------------------------------------------------------- trims

fn shoelace(l: &[[f64; 2]]) -> f64 {
    let mut a = 0.0;
    for i in 0..l.len() {
        let p = l[i];
        let q = l[(i + 1) % l.len()];
        a += p[0] * q[1] - q[0] * p[1];
    }
    a / 2.0
}

/// `wholeDomain(s, L)`: a loop that is the patch's own edge (all round it) is no trim.
fn whole_domain(sf: &Surface, l: &[[f64; 2]]) -> bool {
    let (ua, ub) = s::domain_u(sf);
    let (va, vb) = s::domain_v(sf);
    let eu = (ub - ua) * 1e-7;
    let ev = (vb - va) * 1e-7;
    shoelace(l).abs() > 0.999999 * (ub - ua) * (vb - va)
        && l.iter().all(|p| p[0] - ua < eu || ub - p[0] < eu || p[1] - va < ev || vb - p[1] < ev)
}

fn curve_at_opt(c: &Option<Obj>) -> Option<&Obj> {
    c.as_ref()
}

fn at_idx<T>(v: &[T], i: i32) -> Option<&T> {
    if i < 0 { None } else { v.get(i as usize) }
}

/// `edgeFractions(G, b, tol3, uvTol)`: the fractions along each edge both of its trims are cut at, so neighbouring faces meet point for point.
fn edge_fractions(b: &Brep, tol3: f64, uv_tol: &dyn Fn(&crate::dm3_objects::BrepTrim) -> f64) -> Vec<Vec<f64>> {
    let mut out: Vec<Vec<f64>> = b.e.iter().map(|_| Vec::new()).collect();
    for (i, e) in b.e.iter().enumerate() {
        let cv = at_idx(&b.c3, e.c3i).and_then(curve_at_opt);
        if !g::curve_ok(cv) {
            continue;
        }
        let Some(cv) = cv else { continue };
        let [p0, p1] = e.proxy;
        let sm = g::sample_curve_with(cv, tol3, Some([p0, p1]), g::SampleOpts { max_depth: 12, min_pieces: 2 });
        for t in sm.ts {
            let x = (t - p0) / js::or(p1 - p0, 1.0);
            out[i].push(if e.rev { 1.0 - x } else { x });
        }
    }
    for t in &b.t {
        let cv = at_idx(&b.c2, t.c2i).and_then(curve_at_opt);
        if t.ei < 0 || (t.ei as usize) >= out.len() || !g::curve_ok(cv) {
            continue;
        }
        let Some(cv) = cv else { continue };
        let [q0, q1] = t.proxy;
        let sm = g::sample_curve_with(cv, uv_tol(t), Some([q0, q1]), g::SampleOpts { max_depth: 10, min_pieces: 1 });
        for x in sm.ts {
            let mut f = (x - q0) / js::or(q1 - q0, 1.0);
            if t.rev {
                f = 1.0 - f;
            }
            out[t.ei as usize].push(if t.rev3d { 1.0 - f } else { f });
        }
    }
    out.into_iter()
        .map(|mut l| {
            js::sort_by(&mut l, |a, b| a - b);
            let mut u: Vec<f64> = Vec::new();
            for x in l {
                if u.is_empty() || x - u[u.len() - 1] > 1e-6 {
                    u.push(js::min(1.0, js::max(0.0, x)));
                }
            }
            if !u.is_empty() {
                u[0] = 0.0;
                let n = u.len();
                u[n - 1] = 1.0;
            }
            u
        })
        .collect()
}

/// `faceTrim(G, b, f, sd, fr, uvTolOf)`: one face's loops in the surface's (u, v) → a trim (JSON), `Null` for the whole patch.
fn face_trim(b: &Brep, f: &BrepFace, sd: &SurfData, fr: &[Vec<f64>], uv_tol_of: &dyn Fn(&crate::dm3_objects::BrepTrim) -> f64) -> E<Value> {
    let mut outer: Vec<Vec<[f64; 2]>> = Vec::new();
    let mut holes: Vec<Vec<[f64; 2]>> = Vec::new();
    let (ua, ub) = s::domain_u(&sd.s);
    let (va, vb) = s::domain_v(&sd.s);
    let wu = (ub - ua) * 0.05;
    let wv = (vb - va) * 0.05;
    for &li in &f.li {
        let l = at_idx(&b.l, li).ok_or("loop")?;
        if l.kind != 1 && l.kind != 2 {
            continue;
        }
        let mut lp: Vec<[f64; 2]> = Vec::new();
        for &ti in &l.ti {
            let t = at_idx(&b.t, ti).ok_or("trim")?;
            let cv = at_idx(&b.c2, t.c2i).and_then(curve_at_opt);
            if !g::curve_ok(cv) {
                return Err("trim curve".into());
            }
            let cv = cv.ok_or("trim curve")?;
            let [q0, q1] = t.proxy;
            let fe = if t.ei >= 0 { fr.get(t.ei as usize).filter(|x| x.len() > 1) } else { None };
            let f01: Vec<f64> = match fe {
                Some(x) => {
                    if t.rev3d {
                        x.iter().map(|v| 1.0 - v).rev().collect()
                    } else {
                        x.clone()
                    }
                }
                None => {
                    let ts = g::sample_curve_with(cv, uv_tol_of(t), Some([q0, q1]), g::SampleOpts::default()).ts;
                    let v: Vec<f64> = ts.iter().map(|x| (x - q0) / js::or(q1 - q0, 1.0)).collect();
                    if t.rev { v.iter().map(|x| 1.0 - x).rev().collect() } else { v }
                }
            };
            for k in 0..f01.len().saturating_sub(1) {
                let p = g::curve_at(cv, if t.rev { q1 - f01[k] * (q1 - q0) } else { q0 + f01[k] * (q1 - q0) });
                let mut uv = [sd.mu.at(p[0]), sd.mv.at(p[1])];
                let e = if t.ei >= 0 { b.e.get(t.ei as usize) } else { None };
                let c3 = e.and_then(|e| at_idx(&b.c3, e.c3i)).and_then(curve_at_opt);
                if let (Some(e), Some(c3)) = (e, c3)
                    && fr.get(t.ei as usize).is_some_and(|x| x.len() > 1)
                    && g::curve_ok(Some(c3))
                {
                    let gg = if t.rev3d { 1.0 - f01[k] } else { f01[k] };
                    let [e0, e1] = e.proxy;
                    let q = g::curve_at(c3, e0 + (if e.rev { 1.0 - gg } else { gg }) * (e1 - e0));
                    let r = s::closest_point(&sd.s, q, Some((uv[0], uv[1])));
                    if (r.0 - uv[0]).abs() < wu && (r.1 - uv[1]).abs() < wv && r.3 <= dist3(s::point(&sd.s, uv[0], uv[1]), q) {
                        uv = [r.0, r.1];
                    }
                }
                lp.push(uv);
            }
        }
        let eps = 1e-12;
        let n = lp.len();
        let clean: Vec<[f64; 2]> = (0..n)
            .filter(|&i| {
                let (p, q) = (lp[i], lp[(i + n - 1) % n]);
                (p[0] - q[0]).abs() > eps || (p[1] - q[1]).abs() > eps
            })
            .map(|i| lp[i])
            .collect();
        if clean.len() >= 3 {
            let keep = if clean.len() > MAX_LOOP_POINTS {
                let step = (clean.len() as f64 / MAX_LOOP_POINTS as f64).ceil() as usize;
                clean.iter().enumerate().filter(|(i, _)| i % step == 0).map(|(_, p)| *p).collect()
            } else {
                clean
            };
            if l.kind == 1 { outer.push(keep) } else { holes.push(keep) }
        }
    }
    let o = outer.first().filter(|o| !whole_domain(&sd.s, o));
    let lj = |l: &Vec<[f64; 2]>| Value::Array(l.iter().map(|p| json!([p[0], p[1]])).collect());
    let tv = json!({ "outer": o.map(lj), "holes": holes.iter().map(lj).collect::<Vec<_>>() });
    match nj::clean_trim(&tv, &sd.s).map_err(|e| e.code.to_string())? {
        Some(t) => Ok(nj::trim_json(&t)),
        None => Ok(Value::Null),
    }
}

// ----------------------------------------------------------------------------------------------- layers and colours (MW.1742)

fn hex(c: [u8; 4]) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

/// `noColor(l, lone)`: a layer that is write3dm's black stand-in for "no color": its id's second group is 0003 (write.js). Files
/// saved before MW.1742 held one such layer, "Default", whose second group is 0001.
fn no_color(l: &Layer, lone: bool) -> bool {
    let id = l.id.clone().unwrap_or_default().to_ascii_uppercase();
    l.color[0] == 0
        && l.color[1] == 0
        && l.color[2] == 0
        && (id.starts_with("4D573934-0003-") || (lone && l.name == "Default" && id.starts_with("4D573934-0001-")))
}

struct Layers {
    layers: Vec<DocLayer>,
    at: HashMap<i32, usize>,
    by_place: bool,
    n: usize,
    none: bool,
}

impl Layers {
    fn layer_of(&self, layer: i32) -> Option<usize> {
        if self.none {
            return None;
        }
        self.at.get(&layer).copied().or((self.by_place && layer >= 0 && (layer as usize) < self.n).then_some(layer as usize))
    }
}

/// `layerTable(model)`: the file's layer table as the patch set keeps it, and where each layer index an object names lies in it.
fn layer_table(model: &Model3dm) -> Layers {
    let all = &model.layers;
    let lone = all.len() == 1;
    if lone && all[0].name == "Default" && no_color(&all[0], lone) && all[0].visible {
        return Layers { layers: Vec::new(), at: HashMap::new(), by_place: false, n: 0, none: true };
    }
    let mut at: HashMap<i32, usize> = HashMap::new();
    let mut by_id: HashMap<String, usize> = HashMap::new();
    for (i, l) in all.iter().enumerate() {
        at.entry(l.index).or_insert(i);
        if let Some(id) = &l.id {
            if !id.is_empty() {
                by_id.entry(id.clone()).or_insert(i);
            }
        }
    }
    let mut layers: Vec<DocLayer> = all
        .iter()
        .map(|l| {
            let up = l.parent.as_ref().and_then(|p| by_id.get(p)).copied();
            let parent = up.filter(|u| *u < CAPS.layers);
            DocLayer { name: l.name.clone(), color: if no_color(l, lone) { None } else { Some(hex(l.color)) }, parent, hidden: !l.visible }
        })
        .collect();
    for (i, l) in all.iter().enumerate() {
        if l.shown_by_parent == Some(false) {
            let mut doc = d::new_doc();
            doc.layers = layers.clone();
            if !d::layer_hidden(&doc, Some(i)) {
                layers[i].hidden = true;
            }
        }
    }
    let by_place = at.len() != all.len();
    Layers { layers, at, by_place, n: all.len(), none: false }
}

// ------------------------------------------------------------------------------------------------------------------- the model

/// The options of `from3dm`: `tol` (mm) and `maxSolidFaces`.
#[derive(Clone, Copy, Debug)]
pub struct From3dmOpts {
    pub tol: f64,
    pub max_solid_faces: usize,
}

impl Default for From3dmOpts {
    fn default() -> Self {
        From3dmOpts { tol: 0.01, max_solid_faces: 500 }
    }
}

/// `report` of `from3dm`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct From3dmReport {
    pub surfaces: usize,
    pub trimmed: usize,
    pub curves: usize,
    pub solids: usize,
    pub open_bodies: usize,
    pub unstitched: usize,
    pub meshes: usize,
    pub failed: usize,
    pub hidden: usize,
    pub mitered: usize,
    pub other: usize,
    pub truncated: bool,
}

#[derive(Clone, Default)]
struct Look {
    layer: Option<usize>,
    color: Option<String>,
    hidden: bool,
}

#[derive(Clone)]
struct Block {
    hidden: bool,
    color: Option<String>,
}

struct Conv<'a> {
    model: &'a Model3dm,
    lt: Layers,
    to_mm: f64,
    file_tol: f64,
    items: Vec<Value>,
    bodies: Vec<(Vec<String>, String)>,
    report: From3dmReport,
    look: Look,
    text: Option<Value>,
    cv_total: usize,
    ns: usize,
    nc: usize,
    by_id: HashMap<&'a str, &'a crate::dm3_read::ObjRec>,
}

fn place(m: &[f64; 16], to_mm: f64) -> impl Fn(P3) -> P3 {
    let m = *m;
    move |p: P3| [0, 1, 2].map(|r| (m[r * 4] * p[0] + m[r * 4 + 1] * p[1] + m[r * 4 + 2] * p[2] + m[r * 4 + 3]) * to_mm)
}

impl Conv<'_> {
    fn room(&mut self, n: usize) -> bool {
        if self.items.len() >= CAPS.items || self.cv_total + n > CAPS.cvs {
            self.report.truncated = true;
            return false;
        }
        self.cv_total += n;
        true
    }

    fn look_into(&self, m: &mut serde_json::Map<String, Value>) {
        if let Some(l) = self.look.layer {
            m.insert("layer".into(), json!(l));
        }
        if let Some(c) = &self.look.color {
            m.insert("color".into(), json!(c));
        }
        if self.look.hidden {
            m.insert("hidden".into(), json!(true));
        }
        if let Some(t) = &self.text {
            m.insert("userText".into(), t.clone());
        }
    }

    fn put_surface(&mut self, m: &[f64; 16], name: &str, sf: &Surface, trim: Option<Value>) -> E<Option<String>> {
        let at = place(m, self.to_mm);
        let cvs: Vec<Vec<P3>> = sf.cvs.iter().map(|r| r.iter().map(|p| at(*p)).collect()).collect();
        let moved = s::clean_surface(sf.deg_u as i64, sf.deg_v as i64, &sf.knots_u, &sf.knots_v, &cvs, sf.w.as_deref(), MAX_CVS, MAX_DEG)
            .map_err(|e| e.to_string())?;
        if !self.room(moved.cvs.len() * moved.cvs[0].len()) {
            return Ok(None);
        }
        self.ns += 1;
        let id = format!("s{}", self.ns);
        let mut m = serde_json::Map::new();
        m.insert("id".into(), json!(id));
        m.insert("name".into(), json!(name));
        m.insert("kind".into(), json!("surface"));
        m.insert("surface".into(), nj::surface_json(&moved));
        let has_trim = trim.as_ref().is_some_and(|t| !t.is_null());
        if let Some(t) = trim.filter(|t| !t.is_null()) {
            m.insert("trim".into(), t);
        }
        self.look_into(&mut m);
        self.items.push(Value::Object(m));
        self.report.surfaces += 1;
        if has_trim {
            self.report.trimmed += 1;
        }
        Ok(Some(id))
    }

    fn put_curve(&mut self, m: &[f64; 16], name: &str, cv: &Obj) -> E<()> {
        let at = place(m, self.to_mm);
        let dd = curve_data(cv)?;
        let raw = to_curve(dd.deg, &dd.knots, &dd.p)?;
        let cvs: Vec<P3> = raw.cvs.iter().map(|p| at(*p)).collect();
        let moved = c::clean_curve(raw.deg as i64, &raw.knots, &cvs, raw.w.as_deref(), MAX_CVS, MAX_DEG).map_err(|e| e.to_string())?;
        if !self.room(moved.cvs.len()) {
            return Ok(());
        }
        self.nc += 1;
        let mut mp = serde_json::Map::new();
        mp.insert("id".into(), json!(format!("c{}", self.nc)));
        mp.insert("name".into(), json!(name));
        mp.insert("kind".into(), json!("curve"));
        mp.insert("curve".into(), nj::curve_json(&moved));
        self.look_into(&mut mp);
        self.items.push(Value::Object(mp));
        self.report.curves += 1;
        Ok(())
    }

    fn body(&mut self, ids: Vec<String>, name: &str, closed: bool) {
        if ids.is_empty() {
            return;
        }
        if closed {
            self.bodies.push((ids, name.to_string()));
        } else if ids.len() > 1 {
            self.report.open_bodies += 1;
        }
    }

    fn brep(&mut self, m: &[f64; 16], name: &str, b: &Brep) {
        let data: Vec<Option<SurfData>> =
            b.s.iter().map(|sf| if g::surface_ok(sf.as_ref()) { sf.as_ref().and_then(|o| surface_data(o).ok()) } else { None }).collect();
        let dom2 = |si: i32| -> f64 {
            match at_idx(&data, si).and_then(|x| x.as_ref()) {
                Some(dd) => {
                    let (ku, kv) = (&dd.s.knots_u, &dd.s.knots_v);
                    js::max(ku[ku.len() - 1] - ku[0], kv[kv.len() - 1] - kv[0])
                }
                None => 1.0,
            }
        };
        let uv_tol_of = |t: &crate::dm3_objects::BrepTrim| -> f64 {
            let f = at_idx(&b.l, t.li).and_then(|l| at_idx(&b.f, l.fi));
            dom2(f.map_or(0, |f| f.si)) * 5e-4
        };
        let mut lo = [f64::INFINITY; 3];
        let mut hi = [f64::NEG_INFINITY; 3];
        for p in &b.v {
            for k in 0..3 {
                lo[k] = js::min(lo[k], p[k]);
                hi[k] = js::max(hi[k], p[k]);
            }
        }
        let size = if lo[0] <= hi[0] { js::hypot3(hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]) } else { 0.0 };
        let fr = edge_fractions(b, js::max(self.file_tol, size * 1e-4), &uv_tol_of);
        let mut ids = Vec::new();
        let mut all = !b.f.is_empty();
        for f in &b.f {
            let sd = at_idx(&data, f.si).and_then(|x| x.as_ref());
            let mut id: Option<String> = None;
            if let Some(sd) = sd {
                let tr = if !f.li.is_empty() { face_trim(b, f, sd, &fr, &uv_tol_of) } else { Ok(Value::Null) };
                if let Ok(tr) = tr {
                    id = self.put_surface(m, name, &sd.s, Some(tr)).unwrap_or(None);
                }
            }
            match id {
                Some(i) => ids.push(i),
                None => {
                    all = false;
                    self.report.failed += 1;
                }
            }
        }
        let mut uses = vec![0usize; b.e.len()];
        for t in &b.t {
            if t.ei >= 0 && (t.ei as usize) < uses.len() {
                uses[t.ei as usize] += 1;
            }
        }
        let closed = all && b.f.first().is_some_and(|f| !f.li.is_empty()) && uses.iter().all(|n| *n != 1);
        self.body(ids, name, closed);
    }

    fn extrusion(&mut self, m: &[f64; 16], name: &str, e: &Extrusion) -> E<()> {
        let profiles: Vec<&Obj> = match e.profile.as_deref() {
            Some(Obj::PolyCurve(p)) if e.count > 1 => p.segs.iter().collect(),
            Some(p) => vec![p],
            None => Vec::new(),
        };
        let tz = norm3(sub3(e.path[1], e.path[0]));
        let x = norm3(cross3(norm3(e.up), tz));
        let y = cross3(tz, x);
        if profiles.is_empty() || !profiles.iter().all(|p| g::curve_ok(Some(p))) || !(len3(x) > 0.5) {
            self.report.failed += 1;
            return Ok(());
        }
        if e.mitered {
            self.report.mitered += 1;
        }
        let ends: Vec<P3> = e.t.iter().map(|s| add3(e.path[0], mul3(sub3(e.path[1], e.path[0]), *s))).collect();
        let at = |o: P3, q: [f64; 2]| -> P3 { [0, 1, 2].map(|k| o[k] + q[0] * x[k] + q[1] * y[k]) };
        let mut ids: Vec<String> = Vec::new();
        let mut loops: Vec<Vec<[f64; 2]>> = Vec::new();
        let mut all_closed = true;
        fn pieces(cv: &Obj) -> Vec<Obj> {
            match cv {
                Obj::PolyCurve(p) => p.segs.iter().flat_map(pieces).collect(),
                Obj::PolylineCurve(p) => (1..p.pts.len())
                    .map(|i| Obj::LineCurve(crate::dm3_objects::LineCurve { a: p.pts[i - 1], b: p.pts[i], t: [0.0, 1.0], dim: 3 }))
                    .collect(),
                other => vec![other.clone()],
            }
        }
        for pc in &profiles {
            let dd = curve_data(pc)?;
            let cu = to_curve(dd.deg, &dd.knots, &dd.p)?;
            for piece in pieces(pc) {
                let d = curve_data(&piece)?;
                let gr: Vec<Vec<(P3, f64)>> =
                    d.p.iter()
                        .map(|q| {
                            let p = cart(*q);
                            ends.iter().map(|o| (at(*o, [p[0], p[1]]), q[3])).collect()
                        })
                        .collect();
                let sf = grid(d.deg, 1, d.knots.clone(), vec![0.0, 0.0, 1.0, 1.0], &gr);
                match self.put_surface(m, name, &sf, None) {
                    Ok(Some(id)) => ids.push(id),
                    _ => {
                        self.report.failed += 1;
                        all_closed = false;
                    }
                }
            }
            let pts = g::sample_curve(pc, self.file_tol, None).pts;
            let (da, db) = c::domain(&cu);
            let closed = pts.len() > 3 && dist3(c::point(&cu, da), c::point(&cu, db)) < js::max(self.file_tol, 1e-9);
            if closed {
                loops.push(pts[..pts.len() - 1].iter().map(|p| [p[0], p[1]]).collect());
            } else {
                all_closed = false;
            }
        }
        let capped = loops.len() == profiles.len() && (e.old_caps || e.cap[0] || e.cap[1]);
        if capped {
            let allp: Vec<[f64; 2]> = loops.iter().flatten().copied().collect();
            let kx =
                [allp.iter().fold(f64::INFINITY, |a, p| js::min(a, p[0])), allp.iter().fold(f64::NEG_INFINITY, |a, p| js::max(a, p[0]))];
            let ky =
                [allp.iter().fold(f64::INFINITY, |a, p| js::min(a, p[1])), allp.iter().fold(f64::NEG_INFINITY, |a, p| js::max(a, p[1]))];
            for end in 0..2 {
                if !e.cap[end] && !e.old_caps {
                    all_closed = false;
                    continue;
                }
                let o = ends[end];
                let sf = bilinear(kx, ky, &|i, j| at(o, [kx[i], ky[j]]));
                let lj = |l: &Vec<[f64; 2]>| Value::Array(l.iter().map(|p| json!([p[0], p[1]])).collect());
                let tv = json!({ "outer": loops.first().map(lj), "holes": loops.iter().skip(1).map(lj).collect::<Vec<_>>() });
                let id = match nj::clean_trim(&tv, &sf) {
                    Ok(t) => self.put_surface(m, name, &sf, Some(t.map_or(Value::Null, |t| nj::trim_json(&t)))).unwrap_or(None),
                    Err(_) => None,
                };
                match id {
                    Some(i) => ids.push(i),
                    None => {
                        self.report.failed += 1;
                        all_closed = false;
                    }
                }
            }
        }
        self.body(ids, name, capped && all_closed);
        Ok(())
    }

    fn own_color(&self, a: &crate::dm3_objects::Attrs, li: Option<usize>, block: Option<&Block>) -> Option<String> {
        match a.color_source {
            1 => Some(a.color.map_or("#000000".to_string(), hex)),
            2 => {
                let idx =
                    if a.material_source == 1 { Some(a.material) } else { li.and_then(|l| self.model.layers.get(l)).map(|l| l.material) };
                idx.and_then(|i| at_idx(&self.model.materials, i)).and_then(|m| m.as_ref()).and_then(|m| m.diffuse).map(hex)
            }
            3 => block.and_then(|b| b.color.clone()),
            _ => None,
        }
    }

    fn layer_off(&self, li: Option<usize>) -> bool {
        let mut doc = d::new_doc();
        doc.layers = self.lt.layers.clone();
        d::layer_hidden(&doc, li)
    }

    fn walk(&mut self, o: &'_ crate::dm3_read::ObjRec, m: &[f64; 16], depth: usize, label: &str, block: Option<&Block>, shown: bool) {
        let attrs = &o.attrs;
        let g_ = &o.geom;
        let li = self.lt.layer_of(attrs.layer);
        let color = self.own_color(attrs, li, block);
        let hidden = !attrs.visible || attrs.mode == 1 || block.is_some_and(|b| b.hidden);
        let name = if attrs.name.is_empty() { label.to_string() } else { attrs.name.clone() };
        if let Obj::InstanceRef { idef, xform } = g_ {
            let Some(bl) = self.model.blocks.iter().find(|b| b.id.as_deref() == Some(idef.as_str())) else {
                if shown {
                    self.report.other += 1;
                }
                return;
            };
            if depth >= 16 {
                if shown {
                    self.report.other += 1;
                }
                return;
            }
            let mut m2 = [0.0; 16];
            for i in 0..4 {
                for j in 0..4 {
                    let mut sm = 0.0;
                    for k in 0..4 {
                        sm += m[i * 4 + k] * xform.get(k * 4 + j).copied().unwrap_or(f64::NAN);
                    }
                    m2[i * 4 + j] = sm;
                }
            }
            let lcolor = li.and_then(|l| self.lt.layers.get(l)).and_then(|l| l.color.clone());
            let inner = Block { hidden: hidden || self.layer_off(li), color: color.clone().or(lcolor) };
            let bl_name = bl.name.clone();
            let objs: Vec<String> = bl.objects.clone();
            for id in objs {
                if let Some(x) = self.by_id.get(id.as_str()).copied() {
                    self.walk(x, &m2, depth + 1, if name.is_empty() { &bl_name } else { &name }, Some(&inner), shown);
                }
            }
            return;
        }
        let unseen = hidden || self.layer_off(li);
        if unseen == shown {
            return;
        }
        let past = li.is_some_and(|l| l >= CAPS.layers);
        let lcolor = li.and_then(|l| self.lt.layers.get(l)).and_then(|l| l.color.clone());
        let paint = if past { color.clone().or(lcolor) } else { color };
        if past {
            self.report.truncated = true;
        }
        self.look =
            Look { layer: if li.is_none() || past { None } else { li }, color: paint, hidden: hidden || (past && self.layer_off(li)) };
        let before = self.items.len();
        self.text = if o.user_text.is_empty() {
            None
        } else {
            Some(Value::Array(o.user_text.iter().map(|t| json!({ "key": t.key, "value": t.value, "on": t.on })).collect()))
        };
        let r: E<()> = (|| {
            if g_.unread() {
                self.report.other += 1;
                return Ok(());
            }
            match g_ {
                Obj::Brep(b) => self.brep(m, &name, b),
                Obj::Extrusion(e) => self.extrusion(m, &name, e)?,
                Obj::NurbsSurface(_) | Obj::PlaneSurface(_) | Obj::RevSurface(_) | Obj::SumSurface(_) => {
                    if !g::surface_ok(Some(g_)) {
                        self.report.failed += 1;
                    } else {
                        let sd = surface_data(g_)?;
                        self.put_surface(m, &name, &sd.s, None)?;
                    }
                }
                Obj::NurbsCurve(_) | Obj::LineCurve(_) | Obj::PolylineCurve(_) | Obj::ArcCurve(_) | Obj::PolyCurve(_) => {
                    if !g::curve_ok(Some(g_)) {
                        self.report.failed += 1;
                    } else {
                        self.put_curve(m, &name, g_)?;
                    }
                }
                Obj::Mesh(_) => self.report.meshes += 1,
                _ => self.report.other += 1,
            }
            Ok(())
        })();
        if r.is_err() && self.items.len() == before {
            self.report.failed += 1;
        }
        if unseen && self.items.len() > before {
            self.report.hidden += 1;
        }
    }
}

/// `from3dm(model, G, {tol, maxSolidFaces})` → `(doc, report)`; `Err` is a refusal of the assembled patch set (`nurbs.err.*`).
pub fn from3dm(model: &Model3dm, o: &From3dmOpts) -> Result<(Doc, From3dmReport), Fail> {
    let lt = layer_table(model);
    let to_mm = js::or(model.units.metres * 1000.0, 1.0);
    let by_id: HashMap<&str, &crate::dm3_read::ObjRec> =
        model.objects.iter().filter_map(|x| x.attrs.id.as_deref().map(|i| (i, x))).collect();
    let mut cv = Conv {
        model,
        lt,
        to_mm,
        file_tol: o.tol / to_mm,
        items: Vec::new(),
        bodies: Vec::new(),
        report: From3dmReport::default(),
        look: Look::default(),
        text: None,
        cv_total: 0,
        ns: 0,
        nc: 0,
        by_id,
    };
    let in_block: HashSet<&str> = model.blocks.iter().flat_map(|b| b.objects.iter().map(|s| s.as_str())).collect();
    for shown in [true, false] {
        for ob in &model.objects {
            if ob.attrs.mode != 3 && !ob.attrs.id.as_deref().is_some_and(|i| in_block.contains(i)) {
                cv.walk(ob, &I4, 0, "", None, shown);
            }
        }
    }
    let mut dj = d::to_json(&d::new_doc());
    dj["items"] = Value::Array(std::mem::take(&mut cv.items));
    dj["layers"] = Value::Array(
        cv.lt
            .layers
            .iter()
            .map(|l| {
                let mut m = serde_json::Map::new();
                m.insert("name".into(), json!(l.name));
                if let Some(c) = &l.color {
                    m.insert("color".into(), json!(c));
                }
                if let Some(p) = l.parent {
                    m.insert("parent".into(), json!(p));
                }
                if l.hidden {
                    m.insert("hidden".into(), json!(true));
                }
                Value::Object(m)
            })
            .collect(),
    );
    dj["userText"] = Value::Array(model.user_text.iter().map(|t| json!({ "key": t.key, "value": t.value })).collect());
    let mut doc = d::clean_doc(&dj, &CAPS)?;
    let mut report = cv.report.clone();
    for (ids, name) in &cv.bodies {
        if ids.len() > o.max_solid_faces {
            report.unstitched += 1;
            continue;
        }
        match so::add_solid(&doc, ids, &AddSolidOpts { name, tol: js::max(so::TOL, o.tol * 2.0), ..Default::default() }) {
            Ok((nd, _, _)) => {
                doc = nd;
                report.solids += 1;
            }
            Err(_) => report.unstitched += 1,
        }
    }
    Ok((doc, report))
}
