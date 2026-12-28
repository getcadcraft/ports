//! nurbs/match.js — cc-nurbs (0.8 SU.747b): making curves and surfaces meet with G0, G1, G2 (and G3 for surfaces), and blends
//! between them. Ported from `modelcraft-v0.17.0/app/nurbs/match.js` (shipped unchanged by ModelCraft and PartCraft):
//! `match_curve`, `blend_curve` (+ the low-order `blend_curve_low`), `target_frame`, `match_surface`, `blend_surface`.
//! Every result carries the continuity it reached, measured by `nurbs_continuity` on the exact geometry.

use crate::nurbs_basis as ba;
use crate::nurbs_construct as k_;
use crate::nurbs_continuity::{self as g, CurveJoin, CurveJoinHigh, Tol};
use crate::nurbs_curve::{self as c, Curve};
use crate::nurbs_fit as f;
use crate::nurbs_surface::{self as s, Surface};
use crate::nurbs_trim::Fail;
use crate::nurbs_vec as v;

type P3 = [f64; 3];

/// G3/G4 blends: the bulge is kept within these (a long reach makes a high degree curve wiggle).
pub const BLEND_HI_BULGE: (f64, f64) = (0.4, 1.6);

fn add(a: P3, b: P3) -> P3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn sub(a: P3, b: P3) -> P3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn mul(a: P3, x: f64) -> P3 {
    [a[0] * x, a[1] * x, a[2] * x]
}
fn dot(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn len(a: P3) -> f64 {
    dot(a, a).sqrt()
}
fn dist(a: P3, b: P3) -> f64 {
    v::dist(&a, &b)
}
fn norm(a: P3) -> P3 {
    let r = v::norm(&a);
    [r[0], r[1], r[2]]
}
fn e(code: &'static str) -> Fail {
    Fail::new(code)
}
/// JS `x || 1`.
fn or1(x: f64) -> f64 {
    if x == 0.0 || x.is_nan() { 1.0 } else { x }
}

fn level(cn: &str) -> Result<usize, Fail> {
    match cn {
        "G0" => Ok(0),
        "G1" => Ok(1),
        "G2" => Ok(2),
        _ => Err(e("nurbs.err.continuity")),
    }
}
fn level_s(cn: &str) -> Result<usize, Fail> {
    match cn {
        "G3" => Ok(3),
        _ => level(cn),
    }
}
fn level_hi(cn: &str) -> Result<usize, Fail> {
    match cn {
        "G3" => Ok(3),
        "G4" => Ok(4),
        _ => level(cn),
    }
}

// ------------------------------------------------------------------------------------------------ curve ends

struct EndFrame {
    p: P3,
    out: P3,
    kv: P3,
}

fn end_frame(cv: &Curve, end: &str) -> EndFrame {
    let (a, b) = c::domain(cv);
    let u = if end == "start" { a } else { b };
    let d = c::derivs(cv, u, 1);
    let t = norm(d[1]);
    EndFrame { p: d[0], out: if end == "end" { t } else { mul(t, -1.0) }, kv: c::curvature_vector(cv, u) }
}

fn start_coefs(u: &[f64], p: usize) -> (f64, f64, f64) {
    (p as f64 / (u[p + 1] - u[1]), p as f64 / (u[p + 2] - u[2]), if p > 1 { (p as f64 - 1.0) / (u[p + 1] - u[2]) } else { 0.0 })
}

fn widest_mid(knots: &[f64]) -> f64 {
    let ks = ba::distinct_knots(knots, ba::KTOL);
    let mut best = (0.0f64, 0.5f64);
    for i in 1..ks.len() {
        let wd = ks[i].0 - ks[i - 1].0;
        if wd > best.0 {
            best = (wd, (ks[i].0 + ks[i - 1].0) / 2.0);
        }
    }
    best.1
}

/// What `matchCurve` reports: the join measured, the continuity asked for and the polynomial refit of a rational curve.
#[derive(Clone, Debug)]
pub struct CurveMatch {
    pub curve: Curve,
    pub join: CurveJoin,
    pub want: String,
    pub refit: Option<f64>,
}

/// `matchCurve(c, end, target, targetEnd, { continuity })`: moves only the first 1-3 control points at that end.
pub fn match_curve(cv: &Curve, end: &str, target: &Curve, target_end: &str, continuity: &str) -> Result<CurveMatch, Fail> {
    let k = level(continuity)?;
    let r01 = c::reparam(cv, 0.0, 1.0);
    let mut w = if end == "start" { r01 } else { c::reverse(&r01) };
    let mut note: Option<f64> = None;
    if w.w.is_some() {
        let (q, dev) = k_::polynomial(&w, 1e-7).map_err(e)?;
        w = q;
        note = Some(dev);
    }
    if w.deg < k {
        w = c::elevate(&w, k - w.deg).map_err(e)?;
    }
    while w.cvs.len() < 2 * (k + 1) {
        let u = widest_mid(&w.knots);
        w = c::insert_knot(&w, u, 1).map_err(e)?;
    }
    let t = end_frame(target, target_end);
    let u = w.knots.clone();
    let p = w.deg;
    let (a1, b1, c2) = start_coefs(&u, p);
    let mut pp: Vec<P3> = w.cvs.clone();
    let d0 = c::derivs(&w, 0.0, 2);
    pp[0] = t.p;
    if k >= 1 {
        let speed = or1(len(d0[1]));
        pp[1] = add(pp[0], mul(t.out, speed / a1));
        if k >= 2 && p >= 2 {
            let tang = mul(t.out, dot(d0[2], t.out));
            let d2 = add(tang, mul(t.kv, speed * speed));
            let q0 = mul(sub(pp[1], pp[0]), a1);
            let q1 = add(q0, mul(d2, 1.0 / c2));
            pp[2] = add(pp[1], mul(q1, 1.0 / b1));
        }
    }
    let mut out = Curve { deg: p, knots: u, cvs: pp, w: None };
    if end == "end" {
        out = c::reverse(&out);
    }
    let join = g::curve_join(target, target_end, &out, end, &g::TOL);
    Ok(CurveMatch { curve: out, join, want: continuity.to_string(), refit: note })
}

/// A join measured by `blendCurve`: the plain measure, or the one with the G3/G4 columns.
#[derive(Clone, Debug)]
pub enum Joined {
    Low(CurveJoin),
    High(CurveJoinHigh),
}

/// What `blendCurve` returns.
#[derive(Clone, Debug)]
pub struct CurveBlend {
    pub curve: Curve,
    pub start: Joined,
    pub end: Joined,
    /// The continuity asked for at each end.
    pub want_ends: [String; 2],
    /// The reach actually used at each end, as a share of the chord (G3/G4 only).
    pub bulge_clamped: Option<[f64; 2]>,
}

/// `blendCurve(a, endA, b, endB, { continuity, bulge })`: `continuity` is one name or one per end.
pub fn blend_curve(a: &Curve, end_a: &str, b: &Curve, end_b: &str, continuity: [&str; 2], bulge: [f64; 2]) -> Result<CurveBlend, Fail> {
    let kk = [level_hi(continuity[0])?, level_hi(continuity[1])?];
    if kk[0] == kk[1] && kk[0] <= 2 {
        return blend_curve_low(a, end_a, b, end_b, continuity[0], bulge);
    }
    let fa = end_frame(a, end_a);
    let fb = end_frame(b, end_b);
    let chord = dist(fa.p, fb.p);
    if chord < 1e-12 {
        return Err(e("nurbs.err.blend_ends"));
    }
    let hi = kk[0] >= 3 || kk[1] >= 3;
    let cl = |x: f64| if hi { f64::min(BLEND_HI_BULGE.1, f64::max(BLEND_HI_BULGE.0, x)) } else { x };
    let sig = [chord * cl(bulge[0]), chord * cl(bulge[1])];
    let n = kk[0] + kk[1] + 1;
    let mut fact = vec![1.0f64];
    for j in 1..=n {
        fact.push(fact[j - 1] * j as f64);
    }
    let fill = |cv: &Curve, en: &str, k: usize, at: usize| -> Vec<P3> {
        let sg = if en == "end" { 1.0 } else { -1.0 };
        let r = g::arc_derivs(cv, en, k.max(1), Some(sg));
        let mut dif = vec![r[0]];
        for j in 1..=k {
            dif.push(mul(r[j], fact[n - j] / fact[n] * sig[at].powf(j as f64)));
        }
        let mut pts: Vec<P3> = Vec::new();
        for j in 0..=k {
            let mut q = dif[j];
            for i in 0..j {
                let cf = fact[j] / (fact[i] * fact[j - i]) * (if (j - i) & 1 == 1 { -1.0 } else { 1.0 });
                q = sub(q, mul(pts[i], cf));
            }
            pts.push(q);
        }
        pts
    };
    let pa = fill(a, end_a, kk[0], 0);
    let pb = fill(b, end_b, kk[1], 1);
    let mut cvs: Vec<P3> = vec![[0.0; 3]; n + 1];
    for (i, q) in pa.iter().enumerate() {
        cvs[i] = *q;
    }
    for (i, q) in pb.iter().enumerate() {
        cvs[n - i] = *q;
    }
    let mut knots = vec![0.0; n + 1];
    knots.extend(vec![1.0; n + 1]);
    let curve = Curve { deg: n, knots, cvs, w: None };
    let meas = |x: &Curve, ea: &str, y: &Curve, eb: &str| -> Joined {
        if hi { Joined::High(g::curve_join_high(x, ea, y, eb, &g::TOL)) } else { Joined::Low(g::curve_join(x, ea, y, eb, &g::TOL)) }
    };
    let start = meas(a, end_a, &curve, "start");
    let end = meas(&curve, "end", b, end_b);
    Ok(CurveBlend {
        curve,
        start,
        end,
        want_ends: [continuity[0].to_string(), continuity[1].to_string()],
        bulge_clamped: if hi { Some([sig[0] / chord, sig[1] / chord]) } else { None },
    })
}

fn blend_curve_low(a: &Curve, end_a: &str, b: &Curve, end_b: &str, continuity: &str, bulge: [f64; 2]) -> Result<CurveBlend, Fail> {
    let k = level(continuity)?;
    let fa = end_frame(a, end_a);
    let fb = end_frame(b, end_b);
    let chord = dist(fa.p, fb.p);
    if chord < 1e-12 {
        return Err(e("nurbs.err.blend_ends"));
    }
    let (al, be) = (chord * bulge[0], chord * bulge[1]);
    let arrive = mul(fb.out, -1.0);
    let cvs: Vec<P3> = if k == 0 {
        vec![fa.p, fb.p]
    } else if k == 1 {
        vec![fa.p, add(fa.p, mul(fa.out, al / 3.0)), sub(fb.p, mul(arrive, be / 3.0)), fb.p]
    } else {
        let p1 = add(fa.p, mul(fa.out, al / 5.0));
        let p2 = add(sub(mul(p1, 2.0), fa.p), mul(fa.kv, al * al / 20.0));
        let p4 = sub(fb.p, mul(arrive, be / 5.0));
        let p3 = add(sub(mul(p4, 2.0), fb.p), mul(fb.kv, be * be / 20.0));
        vec![fa.p, p1, p2, p3, p4, fb.p]
    };
    let deg = cvs.len() - 1;
    let mut knots = vec![0.0; deg + 1];
    knots.extend(vec![1.0; deg + 1]);
    let curve = Curve { deg, knots, cvs, w: None };
    let start = Joined::Low(g::curve_join(a, end_a, &curve, "start", &g::TOL));
    let end = Joined::Low(g::curve_join(&curve, "end", b, end_b, &g::TOL));
    Ok(CurveBlend { curve, start, end, want_ends: [continuity.to_string(), continuity.to_string()], bulge_clamped: None })
}

// ------------------------------------------------------------------------------------------------ surfaces

fn to_u0(sf: &Surface, edge: &str) -> Result<Surface, Fail> {
    let b = edge.as_bytes();
    let mut w = sf.clone();
    if b[0] == b'v' {
        w = s::swap(&w);
    }
    if b[1] == b'1' {
        w = s::reverse(&w, 'u').map_err(e)?;
    }
    Ok(s::reparam(&w, (0.0, 1.0), (0.0, 1.0)))
}

fn from_u0(w: &Surface, edge: &str, orig: &Surface) -> Result<Surface, Fail> {
    let b = edge.as_bytes();
    let mut o = w.clone();
    if b[1] == b'1' {
        o = s::reverse(&o, 'u').map_err(e)?;
    }
    if b[0] == b'v' {
        o = s::swap(&o);
    }
    Ok(s::reparam(&o, s::domain_u(orig), s::domain_v(orig)))
}

/// The frame of a target surface's edge near a point (`targetFrame`): the point on the edge, the direction away from the
/// target (in its tangent plane, across the edge), the target normal and its normal curvature in that direction.
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    pub p: P3,
    pub d: P3,
    pub n: P3,
    pub k: f64,
    pub u: f64,
}

/// `targetFrame(target, tEdge, tCurve, p)`.
pub fn target_frame(target: &Surface, t_edge: &str, t_curve: &Curve, p: P3) -> Result<Frame, Fail> {
    let (u, point, _) = c::closest_param(t_curve, p, None);
    let uv = s::edge_uv(target, t_edge, u).map_err(e)?;
    let n = s::normal(target, uv.0, uv.1);
    let te = c::derivs(t_curve, u, 1)[1];
    let mut d = norm(v::cross(n, if len(te) > 1e-300 { te } else { v::perp(n) }));
    let ep = s::edge_params(target, t_edge).map_err(e)?;
    let dd = s::derivs(target, uv.0, uv.1, 1);
    let inward = mul(if ep.dir == 'u' { dd[1][0] } else { dd[0][1] }, f64::from(ep.inward));
    if dot(d, inward) > 0.0 {
        d = mul(d, -1.0);
    }
    Ok(Frame { p: point, d, n, k: s::normal_curvature(target, uv.0, uv.1, d), u })
}

/// What `matchSurface` reports.
#[derive(Clone, Debug)]
pub struct SurfaceMatchReport {
    pub want: String,
    pub measured: &'static str,
    pub gap: f64,
    pub angle: f64,
    pub dk: f64,
    pub rel: f64,
    pub dk3: f64,
    pub rel3: f64,
    pub refinements: usize,
    pub cvs: (usize, usize),
    pub refit: f64,
    pub tol: Tol,
}

/// The result of `matchSurface`.
#[derive(Clone, Debug)]
pub struct SurfaceMatch {
    pub surface: Surface,
    pub report: SurfaceMatchReport,
}

/// The options of [`match_surface`].
#[derive(Clone, Debug)]
pub struct MatchOpts {
    pub continuity: String,
    pub tol: Tol,
    pub max_refine: usize,
    pub samples: usize,
    pub keep_ends: bool,
    /// MW.1713: where (0..1 across from the edge) the surface must stay as it is, a loft's nearest section.
    pub keep: Option<f64>,
}
impl Default for MatchOpts {
    fn default() -> Self {
        MatchOpts { continuity: "G1".into(), tol: g::TOL, max_refine: 6, samples: 33, keep_ends: false, keep: None }
    }
}

fn pt4(p: P3) -> [f64; 4] {
    [p[0], p[1], p[2], 1.0]
}

/// `matchSurface(s, edge, target, targetEdge, opts)`: the surface changed along `edge` until it meets the target's edge with the
/// continuity asked for (G3 also sets a fourth row from the normal sections).
pub fn match_surface(sf: &Surface, edge: &str, target: &Surface, target_edge: &str, o: &MatchOpts) -> Result<SurfaceMatch, Fail> {
    let k = level_s(&o.continuity)?;
    let tol = o.tol;
    let samples = o.samples;
    let mut w = to_u0(sf, edge)?;
    let mut refit = 0.0;
    if w.w.is_some() {
        let ww = w.clone();
        let (r, dev) = f::fit_surface_to(
            &|u, vv| s::point(&ww, u, vv),
            usize::max(3, w.deg_u),
            usize::max(3, w.deg_v),
            tol.g0 / 10.0,
            60,
            4,
            Some((w.cvs.len(), w.cvs[0].len())),
        )
        .map_err(e)?;
        w = r;
        refit = dev;
    }
    if w.deg_u < usize::max(k, 1) {
        w = s::elevate(&w, 'u', usize::max(k, 1) - w.deg_u).map_err(e)?;
    }
    if let Some(keep) = o.keep.filter(|x| *x > 0.0) {
        let n = k + 1;
        for i in 1..=n {
            let x = f64::min(keep, 1.0) * i as f64 / (if i == n && keep >= 1.0 { (n + 1) as f64 } else { n as f64 });
            if !w.knots_u.iter().any(|q| (q - x).abs() < 1e-9) {
                w = s::insert_knot(&w, 'u', x, 1).map_err(e)?;
            }
        }
    }
    while w.cvs.len() < 2 * (k + 1) + 1 {
        let ks = ba::distinct_knots(&w.knots_u, ba::KTOL);
        w = s::insert_knot(&w, 'u', (ks[0].0 + ks[1].0) / 2.0, 1).map_err(e)?;
    }
    let tc = s::edge_curve(target, target_edge).map_err(e)?;
    let tc_poly: Option<Curve> = if tc.w.is_some() { None } else { Some(c::reparam(&tc, 0.0, 1.0)) };
    let our_edge = s::edge_curve(&w, "u0").map_err(e)?;
    let (os, oe) = c::ends_of(&our_edge);
    let (ts, te) = c::ends_of(&tc);
    let forward = dist(os, ts) + dist(oe, te) <= dist(os, te) + dist(oe, ts);
    if let Some(tp) = &tc_poly {
        let tk = if forward { tp.clone() } else { c::reverse(tp) };
        if w.deg_v < tk.deg {
            w = s::elevate(&w, 'v', tk.deg - w.deg_v).map_err(e)?;
        }
        let tk2 = if tk.deg < w.deg_v { c::elevate(&tk, w.deg_v - tk.deg).map_err(e)? } else { tk };
        for x in ba::distinct_knots(&tk2.knots, ba::KTOL) {
            if x.0 > 0.0 && x.0 < 1.0 {
                let have = ba::multiplicity(&w.knots_v, x.0, 1e-12);
                if x.1 > have {
                    w = s::insert_knot(&w, 'v', x.0, x.1 - have).map_err(e)?;
                }
            }
        }
    }
    while w.cvs[0].len() < 8 {
        let u = widest_mid(&w.knots_v);
        w = s::insert_knot(&w, 'v', u, 1).map_err(e)?;
    }
    let mut best: Option<SurfaceMatch> = None;
    for round in 0..=o.max_refine {
        let u = w.knots_u.clone();
        let p = w.deg_u;
        let (a1, b1, c2) = start_coefs(&u, p);
        let m = usize::max(samples, w.cvs[0].len() * 4);
        let tv: Vec<f64> = (0..=m).map(|i| i as f64 / m as f64).collect();
        let tparam = |x: f64| if forward { x } else { 1.0 - x };
        let (mut r0, mut r1, mut r2): (Vec<P3>, Vec<P3>, Vec<P3>) = (Vec::new(), Vec::new(), Vec::new());
        let mut frames: Vec<Frame> = Vec::new();
        for vv in &tv {
            let dd = s::derivs(&w, 0.0, *vv, 2);
            let at = match &tc_poly {
                Some(tp) => c::point(tp, tparam(*vv)),
                None => {
                    let (d0, d1) = c::domain(&tc);
                    c::point(&tc, d0 + (d1 - d0) * tparam(*vv))
                }
            };
            let fr = target_frame(target, target_edge, &tc, at)?;
            r0.push(fr.p);
            frames.push(fr);
            if k >= 1 {
                let speed = or1(len(dd[1][0]));
                let d1 = mul(fr.d, speed);
                r1.push(add(fr.p, mul(d1, 1.0 / a1)));
                if k >= 2 {
                    let tang = sub(dd[2][0], mul(fr.n, dot(dd[2][0], fr.n)));
                    let d2 = add(tang, mul(fr.n, fr.k * speed * speed));
                    let q0 = d1;
                    let q1 = add(q0, mul(d2, 1.0 / c2));
                    r2.push(add(add(fr.p, mul(d1, 1.0 / a1)), mul(q1, 1.0 / b1)));
                }
            }
        }
        if o.keep_ends {
            for (mm, q) in [&mut r0, &mut r1, &mut r2].into_iter().take(k + 1).enumerate() {
                if let (Some(first), Some(last)) = (w.cvs[mm].first().copied(), w.cvs[mm].last().copied()) {
                    if !q.is_empty() {
                        q[0] = first;
                        let l = q.len() - 1;
                        q[l] = last;
                    }
                }
            }
        }
        let fit_row = |q: &[P3]| -> Result<Vec<P3>, Fail> { Ok(f::fit_fixed_knots(q, &tv, w.deg_v, &w.knots_v, true).map_err(e)?.cvs) };
        let mut cvs: Vec<Vec<P3>> = w.cvs.clone();
        cvs[0] = fit_row(&r0)?;
        if k >= 1 {
            cvs[1] = fit_row(&r1)?;
        }
        if k >= 2 {
            cvs[2] = fit_row(&r2)?;
        }
        if k >= 3 {
            let span = ba::find_span(w.cvs.len() - 1, p, 0.0, &u);
            let nn = ba::ders_basis_funs(span, 0.0, p, 3, &u)[3].clone();
            let cur = Surface { cvs: cvs.clone(), w: None, ..w.clone() };
            let rows: Vec<Curve> =
                cvs.iter().take(4).map(|r| Curve { deg: w.deg_v, knots: w.knots_v.clone(), cvs: r.clone(), w: None }).collect();
            let mut r3: Vec<P3> = Vec::new();
            for (i, vv) in tv.iter().enumerate() {
                let fr = frames[i];
                let uv = s::edge_uv(target, target_edge, fr.u).map_err(e)?;
                let want = g::normal_section(target, uv.0, uv.1, fr.n, fr.d);
                let got = g::normal_section(&cur, 0.0, *vv, fr.n, fr.d);
                let at: Vec<P3> = rows.iter().map(|cv| c::point(cv, *vv)).collect();
                let mut d3 = [0usize, 1, 2, 3].iter().fold([0.0; 3], |o2, j| add(o2, mul(at[*j], nn[*j])));
                if let (Some(wn), Some(gt)) = (want, got) {
                    if gt.du.abs() > 1e-12 {
                        d3 = add(d3, mul(fr.n, (wn.dk - gt.dk) / gt.du.powi(3)));
                    }
                }
                let rem = [0usize, 1, 2].iter().fold(d3, |o2, j| sub(o2, mul(at[*j], nn[*j])));
                r3.push(mul(rem, 1.0 / nn[3]));
            }
            if o.keep_ends {
                if let (Some(first), Some(last)) = (w.cvs[3].first().copied(), w.cvs[3].last().copied()) {
                    r3[0] = first;
                    let l = r3.len() - 1;
                    r3[l] = last;
                }
            }
            cvs[3] = fit_row(&r3)?;
        }
        let cand = Surface { cvs, w: None, ..w.clone() };
        let back = from_u0(&cand, edge, sf)?;
        let mm = g::surface_edge(&back, edge, target, target_edge, samples, &tol).map_err(e)?;
        let flags = [mm.gap <= tol.g0, mm.angle <= tol.g1, mm.dk.max <= tol.g2 || mm.rel <= tol.g2rel, mm.g3];
        let good = flags.iter().take(k + 1).all(|x| *x);
        let res = SurfaceMatch {
            surface: back,
            report: SurfaceMatchReport {
                want: o.continuity.clone(),
                measured: if k >= 3 { mm.level } else { mm.cls },
                gap: mm.gap,
                angle: mm.angle,
                dk: mm.dk.max,
                rel: mm.rel,
                dk3: mm.dk3.max,
                rel3: mm.rel3,
                refinements: round,
                cvs: (cand.cvs.len(), cand.cvs[0].len()),
                refit,
                tol,
            },
        };
        if good {
            return Ok(res);
        }
        best = Some(res);
        let ks = ba::distinct_knots(&w.knots_v, ba::KTOL);
        for i in 0..ks.len().saturating_sub(1) {
            w = s::insert_knot(&w, 'v', (ks[i].0 + ks[i + 1].0) / 2.0, 1).map_err(e)?;
        }
    }
    best.ok_or_else(|| e("nurbs.err.continuity"))
}

/// How one side of a blend surface ended up.
#[derive(Clone, Debug)]
pub struct BlendSide {
    pub measured: &'static str,
    pub gap: f64,
    pub angle: f64,
    pub dk: f64,
}

/// The result of `blendSurface`.
#[derive(Clone, Debug)]
pub struct SurfaceBlend {
    pub surface: Surface,
    pub want: String,
    pub sections: usize,
    pub a: BlendSide,
    pub b: BlendSide,
    pub tol: Tol,
}

/// The options of [`blend_surface`].
#[derive(Clone, Debug)]
pub struct BlendOpts {
    pub continuity: String,
    pub bulge: [f64; 2],
    pub tol: Tol,
    pub max_sections: usize,
}
impl Default for BlendOpts {
    fn default() -> Self {
        BlendOpts { continuity: "G1".into(), bulge: [1.0, 1.0], tol: g::TOL, max_sections: 129 }
    }
}

/// `blendSurface(sA, edgeA, sB, edgeB, opts)`: a surface between two edges, Bezier cross-sections skinned along them.
pub fn blend_surface(sa: &Surface, edge_a: &str, sb: &Surface, edge_b: &str, o: &BlendOpts) -> Result<SurfaceBlend, Fail> {
    let k = level(&o.continuity)?;
    let tol = o.tol;
    let ca = s::edge_curve(sa, edge_a).map_err(e)?;
    let cb = s::edge_curve(sb, edge_b).map_err(e)?;
    let (a0, a1) = c::domain(&ca);
    let (b0, b1) = c::domain(&cb);
    let (ea_s, ea_e) = c::ends_of(&ca);
    let (eb_s, eb_e) = c::ends_of(&cb);
    let forward = dist(ea_s, eb_s) + dist(ea_e, eb_e) <= dist(ea_s, eb_e) + dist(ea_e, eb_s);
    let section = |t: f64| -> Result<Vec<P3>, Fail> {
        let pa = c::point(&ca, a0 + (a1 - a0) * t);
        let pb = c::point(&cb, b0 + (b1 - b0) * (if forward { t } else { 1.0 - t }));
        let fa = target_frame(sa, edge_a, &ca, pa)?;
        let fb = target_frame(sb, edge_b, &cb, pb)?;
        let chord = dist(fa.p, fb.p);
        if chord < 1e-12 {
            return Err(e("nurbs.err.blend_ends"));
        }
        let (al, be) = (chord * o.bulge[0], chord * o.bulge[1]);
        if k == 0 {
            return Ok(vec![fa.p, fb.p]);
        }
        if k == 1 {
            return Ok(vec![fa.p, add(fa.p, mul(fa.d, al / 3.0)), add(fb.p, mul(fb.d, be / 3.0)), fb.p]);
        }
        let p1 = add(fa.p, mul(fa.d, al / 5.0));
        let p2 = add(sub(mul(p1, 2.0), fa.p), mul(fa.n, fa.k * al * al / 20.0));
        let p4 = add(fb.p, mul(fb.d, be / 5.0));
        let p3 = add(sub(mul(p4, 2.0), fb.p), mul(fb.n, fb.k * be * be / 20.0));
        Ok(vec![fa.p, p1, p2, p3, p4, fb.p])
    };
    let deg = if k == 0 {
        1
    } else if k == 1 {
        3
    } else {
        5
    };
    let mut n = 8usize;
    loop {
        let ts: Vec<f64> = (0..=n).map(|i| i as f64 / n as f64).collect();
        let secs: Vec<Vec<P3>> = ts.iter().map(|t| section(*t)).collect::<Result<_, _>>()?;
        let lists: Vec<Vec<[f64; 4]>> = (0..secs[0].len()).map(|i| secs.iter().map(|sc| pt4(sc[i])).collect()).collect();
        let r = f::interpolate_many(&lists, &ts, 3, None, None).map_err(e)?;
        let mut kn = vec![0.0; deg + 1];
        kn.extend(vec![1.0; deg + 1]);
        let surface = Surface {
            deg_u: deg,
            deg_v: r.deg,
            knots_u: kn,
            knots_v: r.knots.clone(),
            cvs: r.rows.iter().map(|row| row.iter().map(|q| [q[0], q[1], q[2]]).collect()).collect(),
            w: None,
        };
        let ma = g::surface_edge(&surface, "u0", sa, edge_a, 33, &tol).map_err(e)?;
        let mb = g::surface_edge(&surface, "u1", sb, edge_b, 33, &tol).map_err(e)?;
        let okk = |m: &g::SurfaceEdge| {
            [m.gap <= tol.g0, m.angle <= tol.g1, m.dk.max <= tol.g2 || m.rel <= tol.g2rel].iter().take(k + 1).all(|x| *x)
        };
        let done = (okk(&ma) && okk(&mb)) || n + 1 >= o.max_sections;
        let out = SurfaceBlend {
            surface,
            want: o.continuity.clone(),
            sections: n + 1,
            a: BlendSide { measured: ma.cls, gap: ma.gap, angle: ma.angle, dk: ma.dk.max },
            b: BlendSide { measured: mb.cls, gap: mb.gap, angle: mb.angle, dk: mb.dk.max },
            tol,
        };
        if done {
            return Ok(out);
        }
        n = usize::min(o.max_sections - 1, n * 2);
    }
}
