//! nurbs/continuity.js — cc-nurbs (0.8 SU.747b): G0 / G1 / G2 (and G3, MW.1713) measured as numbers on the exact curves
//! and surfaces, never on a mesh. Ported from `modelcraft-v0.17.0/app/nurbs/continuity.js` (shipped unchanged by ModelCraft
//! and PartCraft): `classify`, `curve_join`, `arc_derivs`, `curve_join_high`, `normal_section`, `surface_edge`,
//! `shared_edges`, `patch_report` and `problems` (the shared Problems shape as JSON, with the English `text` the JS
//! writes next to the `msg` key).

use serde_json::{Value, json};

use crate::js;
use crate::nurbs_curve::{self as c, Curve};
use crate::nurbs_surface::{self as s, Surface};
use crate::nurbs_vec as v;

type P3 = [f64; 3];

/// The surface edge names, `surface.js` `EDGES`.
pub const EDGES: [&str; 4] = ["u0", "u1", "v0", "v1"];
const DEG: f64 = 180.0 / std::f64::consts::PI;

/// The tolerances of a measurement (`TOL`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tol {
    pub g0: f64,
    pub g1: f64,
    pub g2: f64,
    pub g2rel: f64,
    pub g3: f64,
    pub g3abs: f64,
}
/// The default tolerances: G0 0.01 mm, G1 0.1 degrees, G2 0.001 1/mm or 1 %.
pub const TOL: Tol = Tol { g0: 0.01, g1: 0.1, g2: 0.001, g2rel: 0.01, g3: 0.01, g3abs: 1e-5 };

/// The rank of a class name (`RANK`).
pub fn rank(cls: &str) -> i32 {
    match cls {
        "none" => 0,
        "G0" => 1,
        "G1" => 2,
        "G2" => 3,
        "G3" => 4,
        "G4" => 5,
        _ => 0,
    }
}

fn sub3(a: P3, b: P3) -> P3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn add3(a: P3, b: P3) -> P3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn mul3(a: P3, x: f64) -> P3 {
    [a[0] * x, a[1] * x, a[2] * x]
}
fn dot3(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn len3(a: P3) -> f64 {
    v::len(&a)
}
fn dist3(a: P3, b: P3) -> f64 {
    v::dist(&a, &b)
}
fn norm3(a: P3) -> P3 {
    let r = v::norm(&a);
    [r[0], r[1], r[2]]
}
fn ang3(a: P3, b: P3) -> f64 {
    v::angle(&a, &b)
}

/// `classify({ gap, angle, dk, rel }, tol)`: 'G2' | 'G1' | 'G0' | 'none'.
pub fn classify(gap: f64, angle: f64, dk: f64, rel: f64, tol: &Tol) -> &'static str {
    if !(gap <= tol.g0) {
        return "none";
    }
    if !(angle <= tol.g1) {
        return "G0";
    }
    if !(dk <= tol.g2 || rel <= tol.g2rel) {
        return "G1";
    }
    "G2"
}

// ------------------------------------------------------------------------------------------------ curves

/// What `curveJoin` measures.
#[derive(Clone, Debug)]
pub struct CurveJoin {
    pub gap: f64,
    pub angle: f64,
    pub dk: f64,
    pub rel: f64,
    pub k_a: f64,
    pub k_b: f64,
    pub cls: &'static str,
    pub tol: Tol,
}

struct EndInfo {
    p: P3,
    kv: P3,
    d1: P3,
}
fn end_info(cv: &Curve, end: &str) -> EndInfo {
    let (a, b) = c::domain(cv);
    let u = if end == "start" { a } else { b };
    let d = c::derivs(cv, u, 2);
    EndInfo { p: d[0], kv: c::curvature_vector(cv, u), d1: d[1] }
}

/// `curveJoin(a, endA, b, endB, tol)`: ends are 'start' | 'end'.
pub fn curve_join(a: &Curve, end_a: &str, b: &Curve, end_b: &str, tol: &Tol) -> CurveJoin {
    let ea = end_info(a, end_a);
    let eb = end_info(b, end_b);
    let ta = mul3(ea.d1, if end_a == "end" { 1.0 } else { -1.0 });
    let tb = mul3(eb.d1, if end_b == "start" { 1.0 } else { -1.0 });
    let gap = dist3(ea.p, eb.p);
    let angle = ang3(ta, tb) * DEG;
    let dk = dist3(ea.kv, eb.kv);
    let big = js::max(len3(ea.kv), len3(eb.kv));
    let rel = if big > 1e-300 { dk / big } else { 0.0 };
    CurveJoin { gap, angle, dk, rel, k_a: len3(ea.kv), k_b: len3(eb.kv), cls: classify(gap, angle, dk, rel, tol), tol: *tol }
}

fn mul_s(x: &[f64], y: &[f64], m: usize) -> Vec<f64> {
    let mut o = vec![0.0; m + 1];
    for i in 0..=m {
        let mut j = 0;
        while i + j <= m {
            o[i + j] += x[i] * y[j];
            j += 1;
        }
    }
    o
}

/// `arcDerivs(c, end, m, sg)`: arc-length derivatives r_1..r_m of curve `c` at one end, in the direction of travel through the
/// junction (`sg` +1 forward, -1 backward; `None` = +1 at the end, -1 at the start). Returns [C, r1, ..., rm].
pub fn arc_derivs(cv: &Curve, end: &str, m: usize, sg: Option<f64>) -> Vec<P3> {
    let sg = sg.unwrap_or(if end == "end" { 1.0 } else { -1.0 });
    let (a, b) = c::domain(cv);
    let u = if end == "start" { a } else { b };
    let d = c::derivs(cv, u, m);
    let mut fact = vec![1.0];
    for j in 1..=m + 1 {
        fact.push(fact[j - 1] * j as f64);
    }
    let ct: Vec<P3> = d.iter().enumerate().map(|(j, x)| mul3(*x, sg.powi(j as i32) / fact[j])).collect();
    let dc: Vec<P3> = (0..m).map(|j| mul3(ct[j + 1], (j + 1) as f64)).collect();
    let mut w = Vec::new();
    for j in 0..m {
        let mut x = 0.0;
        for i in 0..=j {
            x += dot3(dc[i], dc[j - i]);
        }
        w.push(x);
    }
    let mut vv = vec![w[0].sqrt()];
    for j in 1..m {
        let mut x = w[j];
        for i in 1..j {
            x -= vv[i] * vv[j - i];
        }
        vv.push(x / (2.0 * vv[0]));
    }
    let mut sc = vec![0.0];
    for j in 0..m {
        sc.push(vv[j] / (j + 1) as f64);
    }
    let mut h = vec![0.0; m + 1];
    h[1] = 1.0 / sc[1];
    for _ in 0..m + 1 {
        let mut nh = vec![0.0; m + 1];
        nh[1] = 1.0 / sc[1];
        let mut pw = h.clone();
        for j in 2..=m {
            pw = mul_s(&pw, &h, m);
            for i in 0..=m {
                nh[i] -= sc[j] * pw[i] / sc[1];
            }
        }
        h = nh;
    }
    let mut out = vec![ct[0]];
    let mut acc = vec![[0.0; 3]; m + 1];
    let mut pw = vec![0.0; m + 1];
    pw[0] = 1.0;
    for j in 1..=m {
        pw = mul_s(&pw, &h, m);
        for i in 0..=m {
            acc[i] = add3(acc[i], mul3(ct[j], pw[i]));
        }
    }
    for j in 1..=m {
        out.push(mul3(acc[j], fact[j]));
    }
    out
}

/// `curveJoinHigh`: what `curveJoin` has plus the third and fourth arc-length derivatives compared across the join.
#[derive(Clone, Debug)]
pub struct CurveJoinHigh {
    pub base: CurveJoin,
    pub dk1: f64,
    pub dk2: f64,
    pub rel1: f64,
    pub rel2: f64,
    pub cls: &'static str,
}

/// `curveJoinHigh(a, endA, b, endB, tol)`.
pub fn curve_join_high(a: &Curve, end_a: &str, b: &Curve, end_b: &str, tol: &Tol) -> CurveJoinHigh {
    let base = curve_join(a, end_a, b, end_b, tol);
    let ra = arc_derivs(a, end_a, 4, Some(if end_a == "end" { 1.0 } else { -1.0 }));
    let rb = arc_derivs(b, end_b, 4, Some(if end_b == "start" { 1.0 } else { -1.0 }));
    let rel = |x: P3, y: P3| -> (f64, f64) {
        let d = dist3(x, y);
        let big = js::max(len3(x), len3(y));
        (d, if big > 1e-9 { d / big } else { d })
    };
    let q3 = rel(ra[3], rb[3]);
    let q4 = rel(ra[4], rb[4]);
    let mut cls = base.cls;
    if cls == "G2" && (q3.1 <= tol.g3 || q3.0 <= 1e-9) {
        cls = "G3";
        if q4.1 <= tol.g3 || q4.0 <= 1e-9 {
            cls = "G4";
        }
    }
    CurveJoinHigh { base, dk1: q3.0, dk2: q4.0, rel1: q3.1, rel2: q4.1, cls }
}

// ------------------------------------------------------------------------------------------------ surfaces

/// `normalSection`'s result: curvature `k`, its rate of change `dk` per mm along the direction, and `du`.
#[derive(Clone, Copy, Debug)]
pub struct NormalSection {
    pub k: f64,
    pub dk: f64,
    pub du: f64,
}

/// `normalSection(s, u, v, n, d)` (MW.1713): the normal section of `s` at (u, v) in the plane of the unit normal `n` and the unit
/// tangent direction `d`; `None` at a pole.
pub fn normal_section(sf: &Surface, u: f64, vv: f64, n: P3, d: P3) -> Option<NormalSection> {
    let dd = s::derivs(sf, u, vv, 3);
    let su = dd[1][0];
    let sv = dd[0][1];
    let m = v::cross(n, d);
    let a = dot3(su, d);
    let b = dot3(sv, d);
    let c0 = dot3(su, m);
    let e = dot3(sv, m);
    let det = a * e - b * c0;
    if !(det.abs() > 1e-12 * js::max(len3(su) * len3(sv), 1e-300)) {
        return None;
    }
    let solve = |x: f64, y: f64| -> (f64, f64) { ((x * e - b * y) / det, (a * y - x * c0) / det) };
    let (u1, v1) = solve(1.0, 0.0);
    let mix = |terms: &[(P3, f64)]| -> P3 {
        let mut o = [0.0; 3];
        for (vec, f) in terms {
            o = add3(o, mul3(*vec, *f));
        }
        o
    };
    let q = mix(&[(dd[2][0], u1 * u1), (dd[1][1], 2.0 * u1 * v1), (dd[0][2], v1 * v1)]);
    let (u2, v2) = solve(-dot3(q, d), -dot3(q, m));
    let t = mix(&[
        (dd[3][0], u1.powi(3)),
        (dd[2][1], 3.0 * u1 * u1 * v1),
        (dd[1][2], 3.0 * u1 * v1 * v1),
        (dd[0][3], v1.powi(3)),
        (dd[2][0], 3.0 * u1 * u2),
        (dd[1][1], 3.0 * (u1 * v2 + v1 * u2)),
        (dd[0][2], 3.0 * v1 * v2),
    ]);
    Some(NormalSection { k: dot3(q, n), dk: dot3(t, n), du: u1 })
}

/// One measured sample along a shared edge.
#[derive(Clone, Debug)]
pub struct EdgeRow {
    pub t: f64,
    pub uv_a: (f64, f64),
    pub uv_b: (f64, f64),
    pub at: P3,
    pub gap: f64,
    pub angle: f64,
    pub dk: f64,
    pub k_a: f64,
    pub k_b: f64,
    pub rel: f64,
    pub dk3: Option<f64>,
    pub dk_a: Option<f64>,
    pub dk_b: Option<f64>,
}

/// `{ max, mean, at }` of a measure.
#[derive(Clone, Copy, Debug, Default)]
pub struct Stat {
    pub max: f64,
    pub mean: f64,
    pub at: usize,
    pub samples: usize,
}

/// The worst row of each measure (`worstAt`).
#[derive(Clone, Copy, Debug, Default)]
pub struct WorstAt {
    pub gap: usize,
    pub angle: usize,
    pub dk: usize,
    pub dk3: usize,
}

/// What `surfaceEdge` returns.
#[derive(Clone, Debug)]
pub struct SurfaceEdge {
    pub rows: Vec<EdgeRow>,
    pub gap: f64,
    pub angle: f64,
    pub dk: Stat,
    pub rel: f64,
    pub flipped: bool,
    pub samples: usize,
    pub tol: Tol,
    pub worst_at: WorstAt,
    pub cls: &'static str,
    pub dk3: Stat,
    pub rel3: f64,
    pub g3: bool,
    pub level: &'static str,
}

fn edge_err<T>(r: Result<T, &'static str>) -> Result<T, &'static str> {
    r
}

/// `surfaceEdge(sA, edgeA, sB, edgeB, { samples = 33, tol })`: the continuity along two surface edges, measured at `samples`
/// places along A's edge. Errs with `nurbs.err.edge` for an edge name that is not one of `EDGES`.
pub fn surface_edge(
    sa: &Surface,
    edge_a: &str,
    sb: &Surface,
    edge_b: &str,
    samples: usize,
    tol: &Tol,
) -> Result<SurfaceEdge, &'static str> {
    let ea = edge_err(s::edge_params(sa, edge_a))?;
    let _eb = edge_err(s::edge_params(sb, edge_b))?;
    let cb = s::edge_curve(sb, edge_b)?;
    let ca = s::edge_curve(sa, edge_a)?;
    struct Raw {
        t: f64,
        uv_a: (f64, f64),
        uv_b: (f64, f64),
        pa: P3,
        na: P3,
        nb: P3,
        gap: f64,
        te: P3,
    }
    let mut rows: Vec<Raw> = Vec::new();
    let mut flips = 0usize;
    for k in 0..samples {
        let t = ea.a + (ea.b - ea.a) * (if samples > 1 { k as f64 / (samples - 1) as f64 } else { 0.5 });
        let uv_a = s::edge_uv(sa, edge_a, t)?;
        let pa = s::point(sa, uv_a.0, uv_a.1);
        let cp2 = c::closest_param(&cb, pa, None);
        let uv_b = s::edge_uv(sb, edge_b, cp2.0)?;
        let pb = s::point(sb, uv_b.0, uv_b.1);
        let na = s::normal(sa, uv_a.0, uv_a.1);
        let nb = s::normal(sb, uv_b.0, uv_b.1);
        if dot3(na, nb) < 0.0 {
            flips += 1;
        }
        rows.push(Raw { t, uv_a, uv_b, pa, na, nb, gap: dist3(pa, pb), te: c::derivs(&ca, t, 1)[1] });
    }
    let flipped = flips * 2 > samples;
    let (mut gap, mut ang, mut dk_max, mut dk_sum, mut rel_max) = (0.0, 0.0, 0.0, 0.0, 0.0);
    let mut at = WorstAt::default();
    let (mut dk3_max, mut dk3_sum, mut rel3, mut n3, mut g3) = (0.0, 0.0, 0.0, 0usize, true);
    let mut out: Vec<EdgeRow> = Vec::new();
    for (k, r) in rows.iter().enumerate() {
        let nb = if flipped { mul3(r.nb, -1.0) } else { r.nb };
        let angle = ang3(r.na, nb) * DEG;
        let d = norm3(v::cross(r.na, if len3(r.te) > 1e-300 { r.te } else { v::perp(r.na) }));
        let ka = s::normal_curvature(sa, r.uv_a.0, r.uv_a.1, d);
        let db = norm3(sub3(d, mul3(nb, dot3(d, nb))));
        let kb = s::normal_curvature(sb, r.uv_b.0, r.uv_b.1, db) * (if flipped { -1.0 } else { 1.0 });
        let dk = (ka - kb).abs();
        let big = js::max(ka.abs(), kb.abs());
        let rel = if big > 1e-300 { dk / big } else { 0.0 };
        if r.gap > gap {
            gap = r.gap;
            at.gap = k;
        }
        if angle > ang {
            ang = angle;
            at.angle = k;
        }
        if dk > dk_max {
            dk_max = dk;
            at.dk = k;
            rel_max = rel;
        }
        dk_sum += dk;
        let m3 = normal_section(sa, r.uv_a.0, r.uv_a.1, r.na, d);
        let o3 = normal_section(sb, r.uv_b.0, r.uv_b.1, nb, norm3(sub3(d, mul3(nb, dot3(d, nb)))));
        let (mut dk3, mut dka, mut dkb) = (None, None, None);
        if let (Some(m3), Some(o3)) = (m3, o3) {
            dka = Some(m3.dk);
            dkb = Some(o3.dk);
            let d3 = (m3.dk - o3.dk).abs();
            dk3 = Some(d3);
            let b3 = js::max(m3.dk.abs(), o3.dk.abs());
            let r3 = if b3 > 1e-300 { d3 / b3 } else { 0.0 };
            dk3_sum += d3;
            n3 += 1;
            if d3 > dk3_max {
                dk3_max = d3;
                at.dk3 = k;
            }
            if !(d3 <= tol.g3abs) {
                rel3 = js::max(rel3, r3);
                if !(r3 <= tol.g3) {
                    g3 = false;
                }
            }
        }
        out.push(EdgeRow {
            t: r.t,
            uv_a: r.uv_a,
            uv_b: r.uv_b,
            at: r.pa,
            gap: r.gap,
            angle,
            dk,
            k_a: ka,
            k_b: kb,
            rel,
            dk3,
            dk_a: dka,
            dk_b: dkb,
        });
    }
    let n = out.len().max(1) as f64;
    let cls = classify(gap, ang, dk_max, rel_max, tol);
    let g3ok = g3 && n3 > 0;
    Ok(SurfaceEdge {
        rows: out,
        gap,
        angle: ang,
        dk: Stat { max: dk_max, mean: dk_sum / n, at: at.dk, samples: 0 },
        rel: rel_max,
        flipped,
        samples,
        tol: *tol,
        worst_at: at,
        cls,
        dk3: Stat { max: dk3_max, mean: dk3_sum / (n3.max(1) as f64), at: at.dk3, samples: n3 },
        rel3,
        g3: g3ok,
        level: if cls == "G2" && g3ok { "G3" } else { cls },
    })
}

/// A pair of edges that lie on each other.
#[derive(Clone, Debug, PartialEq)]
pub struct EdgePair {
    pub a: usize,
    pub edge_a: String,
    pub b: usize,
    pub edge_b: String,
}

/// `sharedEdges(surfaces, { tol })`: the edges that lie on each other within `tol`, in either direction.
pub fn shared_edges(surfaces: &[Surface], tol: f64) -> Vec<EdgePair> {
    struct E {
        i: usize,
        e: &'static str,
        cv: Curve,
        l: f64,
    }
    let mut edges: Vec<E> = Vec::new();
    for (i, sf) in surfaces.iter().enumerate() {
        for e in EDGES {
            if let Ok(cv) = s::edge_curve(sf, e) {
                let l = c::arc_length(&cv, None, None);
                if l > tol * 10.0 {
                    edges.push(E { i, e, cv, l });
                }
            }
        }
    }
    let mut out = Vec::new();
    for x in 0..edges.len() {
        for y in x + 1..edges.len() {
            let (ea, eb) = (&edges[x], &edges[y]);
            if ea.i == eb.i || (ea.l - eb.l).abs() > js::max(tol * 10.0, 0.05 * js::max(ea.l, eb.l)) {
                continue;
            }
            let (a, b) = c::domain(&ea.cv);
            let mut okk = true;
            let mut k = 0;
            while k <= 6 && okk {
                if c::closest_param(&eb.cv, c::point(&ea.cv, a + (b - a) * k as f64 / 6.0), None).2 > tol {
                    okk = false;
                }
                k += 1;
            }
            if okk {
                out.push(EdgePair { a: ea.i, edge_a: ea.e.to_string(), b: eb.i, edge_b: eb.e.to_string() });
            }
        }
    }
    out
}

/// An edge of a patch report: the pair, the class wanted and the measure.
#[derive(Clone, Debug)]
pub struct ReportEdge {
    pub a: usize,
    pub edge_a: String,
    pub b: usize,
    pub edge_b: String,
    pub want: String,
    pub m: SurfaceEdge,
    /// The class reported (G3 only where it was asked for).
    pub cls: &'static str,
}

/// What `patchReport` returns.
#[derive(Clone, Debug)]
pub struct PatchReport {
    pub edges: Vec<ReportEdge>,
    /// Index into `edges` of the worst one.
    pub worst: Option<usize>,
    pub tol: Tol,
}

/// An edge to measure: the pair and, optionally, the class wanted.
#[derive(Clone, Debug)]
pub struct EdgeSpec {
    pub pair: EdgePair,
    pub want: Option<String>,
}

/// `patchReport(surfaces, { tol, samples, want, edges })`. `edges` = None finds the shared edges.
pub fn patch_report(
    surfaces: &[Surface],
    tol: &Tol,
    samples: usize,
    want: Option<&dyn Fn(&EdgePair) -> String>,
    edges: Option<Vec<EdgeSpec>>,
) -> Result<PatchReport, &'static str> {
    let list: Vec<EdgeSpec> = match edges {
        Some(e) => e,
        None => shared_edges(surfaces, js::max(tol.g0 * 10.0, 1e-6)).into_iter().map(|p| EdgeSpec { pair: p, want: None }).collect(),
    };
    let mut out: Vec<ReportEdge> = Vec::new();
    for p in list {
        let (sa, sb) = match (surfaces.get(p.pair.a), surfaces.get(p.pair.b)) {
            (Some(x), Some(y)) => (x, y),
            _ => return Err("nurbs.err.no_item"),
        };
        let m = surface_edge(sa, &p.pair.edge_a, sb, &p.pair.edge_b, samples, tol)?;
        let w = match (&p.want, want) {
            (Some(w), _) => w.clone(),
            (None, Some(f)) => f(&p.pair),
            (None, None) => "G0".to_string(),
        };
        let cls = if w == "G3" { m.level } else { m.cls };
        out.push(ReportEdge { a: p.pair.a, edge_a: p.pair.edge_a, b: p.pair.b, edge_b: p.pair.edge_b, want: w, m, cls });
    }
    let mut worst: Option<usize> = None;
    for (i, e) in out.iter().enumerate() {
        match worst {
            None => worst = Some(i),
            Some(w) => {
                if rank(e.cls) - rank(&e.want) < rank(out[w].cls) - rank(&out[w].want) {
                    worst = Some(i);
                }
            }
        }
    }
    Ok(PatchReport { edges: out, worst, tol: *tol })
}

fn r4(x: f64) -> f64 {
    js::str_num(&js::to_precision(x, 4))
}

/// `problems(report, { ids, source })`: Problems in the shared shape (JSON), one per edge below its wanted class, naming the first level
/// it misses. `ids` names the surfaces (the index as text when `None`); `source` defaults to `{ kind: 'check', name: 'nurbs.continuity' }`.
pub fn problems(report: &PatchReport, ids: Option<&[String]>, source: Option<Value>) -> Vec<Value> {
    let source = source.unwrap_or_else(|| json!({ "kind": "check", "name": "nurbs.continuity" }));
    let id_of = |i: usize| -> String { ids.and_then(|l| l.get(i).cloned()).unwrap_or_else(|| i.to_string()) };
    let mut out = Vec::new();
    for e in &report.edges {
        if rank(e.cls) >= rank(&e.want) {
            continue;
        }
        let tol = e.m.tol;
        let miss = match e.cls {
            "none" => "g0",
            "G0" => "g1",
            "G1" => "g2",
            _ => "g3",
        };
        let key = format!("{}.{}|{}.{}", id_of(e.a), e.edge_a, id_of(e.b), e.edge_b);
        let wi = match miss {
            "g0" => e.m.worst_at.gap,
            "g1" => e.m.worst_at.angle,
            "g2" => e.m.worst_at.dk,
            _ => e.m.worst_at.dk3,
        };
        let row = e.m.rows.get(wi);
        let got = if e.cls == "none" { "\u{2014}".to_string() } else { e.cls.to_string() };
        let mut vars = serde_json::Map::new();
        vars.insert("a".into(), json!(id_of(e.a)));
        vars.insert("b".into(), json!(id_of(e.b)));
        vars.insert("want".into(), json!(e.want));
        vars.insert("got".into(), json!(got));
        let (req, found, text);
        match miss {
            "g0" => {
                req = json!({ "op": "<=", "value": tol.g0, "unit": "mm" });
                found = json!({ "value": r4(e.m.gap), "unit": "mm" });
                vars.insert("gap".into(), json!(r4(e.m.gap)));
                text =
                    format!("Gap of {} mm along the shared edge (G0 needs {} mm or less)", js::num_str(r4(e.m.gap)), js::num_str(tol.g0));
            }
            "g1" => {
                req = json!({ "op": "<=", "value": tol.g1, "unit": "deg" });
                found = json!({ "value": r4(e.m.angle), "unit": "deg" });
                vars.insert("angle".into(), json!(r4(e.m.angle)));
                text = format!(
                    "Normals {}\u{b0} apart along the shared edge (G1 needs {}\u{b0} or less)",
                    js::num_str(r4(e.m.angle)),
                    js::num_str(tol.g1)
                );
            }
            "g3" => {
                req = json!({ "op": "<=", "value": tol.g3abs, "unit": "1/mm2" });
                found = json!({ "value": r4(e.m.dk3.max), "unit": "1/mm2" });
                vars.insert("dk".into(), json!(r4(e.m.dk3.max)));
                text = format!(
                    "The change of curvature differs by {} 1/mm\u{b2} across the shared edge (G3 needs {} 1/mm\u{b2} or {} %)",
                    js::num_str(r4(e.m.dk3.max)),
                    js::num_str(tol.g3abs),
                    js::num_str(tol.g3 * 100.0)
                );
            }
            _ => {
                req = json!({ "op": "<=", "value": tol.g2, "unit": "1/mm" });
                found = json!({ "value": r4(e.m.dk.max), "unit": "1/mm" });
                vars.insert("dk".into(), json!(r4(e.m.dk.max)));
                text = format!(
                    "Curvature differs by {} 1/mm across the shared edge (G2 needs {} 1/mm or {} %)",
                    js::num_str(r4(e.m.dk.max)),
                    js::num_str(tol.g2),
                    js::num_str(tol.g2rel * 100.0)
                );
            }
        }
        let mut p = serde_json::Map::new();
        p.insert("id".into(), json!(format!("nurbs.continuity:{miss}:{key}")));
        p.insert("code".into(), json!(format!("nurbs.cont.{miss}")));
        p.insert("severity".into(), json!("warning"));
        p.insert("msg".into(), json!({ "key": format!("nurbs.prob.{miss}"), "vars": Value::Object(vars) }));
        p.insert("text".into(), json!(text));
        p.insert("about".into(), json!([{ "kind": "surface", "id": id_of(e.a) }, { "kind": "surface", "id": id_of(e.b) }]));
        if let Some(r) = row {
            p.insert("where".into(), json!({ "space": "3d", "at": [r.at[0], r.at[1], r.at[2]] }));
        }
        p.insert("source".into(), source.clone());
        p.insert("req".into(), req);
        p.insert("found".into(), found);
        p.insert(
            "fixes".into(),
            json!([{ "id": "match", "msg": { "key": "nurbs.fix.match", "vars": { "want": e.want } }, "action": "nurbs.match",
                     "args": { "a": id_of(e.a), "edgeA": e.edge_a, "b": id_of(e.b), "edgeB": e.edge_b, "want": e.want } }]),
        );
        out.push(Value::Object(p));
    }
    out
}
