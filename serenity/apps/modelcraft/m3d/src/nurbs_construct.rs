//! nurbs/construct.js — cc-nurbs (0.8 SU.747b): exact constructions from curves. This first part ports compatible,
//! extrude, ruled, revolve (A8.1) and planarPatch; loft, frames, sweep1/sweep2, network, coons, offset, extend,
//! curveCurve, polynomial and rebuild are open.

use crate::nurbs_basis::{distinct_knots, multiplicity};
use crate::nurbs_curve::{Curve, arc, elevate, hcvs, insert_knot, reparam};
use crate::nurbs_fit as f;
use crate::nurbs_surface::{Surface, from_h_grid};
use crate::nurbs_trim::{Fail, FailVar};
use crate::nurbs_vec as v;

fn union_knots(lists: &[&[f64]]) -> Vec<(f64, usize)> {
    use std::collections::BTreeMap;
    let mut map: BTreeMap<i64, (f64, usize)> = BTreeMap::new();
    for lst in lists {
        for (u, m) in distinct_knots(lst, crate::nurbs_basis::KTOL) {
            let key = (u * 1e12).round() as i64;
            let e = map.entry(key).or_insert((key as f64 / 1e12, 0));
            if m > e.1 {
                e.1 = m;
            }
        }
    }
    map.into_values().collect()
}

/// `compatible(curves)`: bring curves to one degree, on [0, 1] and one knot vector (no curve moves).
pub fn compatible(curves: &[Curve]) -> Result<Vec<Curve>, &'static str> {
    if curves.is_empty() {
        return Ok(Vec::new());
    }
    let p = curves.iter().map(|c| c.deg).max().unwrap_or(1);
    let mut cs = Vec::new();
    for c in curves {
        let r = reparam(c, 0.0, 1.0);
        let e = elevate(&r, p - c.deg)?;
        cs.push(e);
    }
    let ls: Vec<&[f64]> = cs.iter().map(|c| c.knots.as_slice()).collect();
    let all = union_knots(&ls);
    for c in cs.iter_mut() {
        for (u, m) in &all {
            if *u <= 0.0 || *u >= 1.0 {
                continue;
            }
            let have = multiplicity(&c.knots, *u, 1e-12);
            if *m > have {
                *c = insert_knot(c, *u, *m - have)?;
            }
        }
    }
    let k = cs[0].knots.clone();
    for c in cs.iter_mut() {
        c.knots = k.clone();
    }
    Ok(cs)
}

/// `extrude(curve, dir)`: a ruled surface from the curve to its copy moved by dir.
pub fn extrude(curve: &Curve, dir: [f64; 3]) -> Surface {
    let h = hcvs(curve);
    let cvs: Vec<Vec<[f64; 4]>> =
        h.iter().map(|q| vec![*q, [q[0] + dir[0] * q[3], q[1] + dir[1] * q[3], q[2] + dir[2] * q[3], q[3]]]).collect();
    from_h_grid(curve.deg, 1, &curve.knots, &[0.0, 0.0, 1.0, 1.0], &cvs)
}

/// `ruled(a, b)`: the ruled surface between two curves.
pub fn ruled(a: &Curve, b: &Curve) -> Result<Surface, &'static str> {
    let cs = compatible(&[a.clone(), b.clone()])?;
    let (ca, cb) = (&cs[0], &cs[1]);
    let ha = hcvs(ca);
    let hb = hcvs(cb);
    let cvs: Vec<Vec<[f64; 4]>> = ha.iter().zip(&hb).map(|(q, r)| vec![*q, *r]).collect();
    Ok(from_h_grid(ca.deg, 1, &ca.knots, &[0.0, 0.0, 1.0, 1.0], &cvs))
}

/// A8.1 `revolve(profile, axisPoint, axisDir, angle)`: profile in u, the rotation in v (rational quadratic arcs).
pub fn revolve(profile: &Curve, axis_point: [f64; 3], axis_dir: [f64; 3], angle: f64) -> Result<Surface, &'static str> {
    let z = v::norm(&axis_dir);
    let zl = v::len(&z);
    if zl == 0.0 {
        return Err("nurbs.err.axis");
    }
    let zv = [z[0], z[1], z[2]];
    let h = hcvs(profile);
    let mut refdir: Option<[f64; 3]> = None;
    let mut rows: Vec<([f64; 3], Option<[f64; 3]>, f64, f64)> = Vec::new();
    for (i, p) in profile.cvs.iter().enumerate() {
        let d = v::sub(p, &axis_point);
        let proj = v::dot(&d, &zv);
        let o = v::add(&axis_point, &v::mul(&zv, proj));
        let x = v::sub(p, &o);
        let r = v::len(&x);
        if r > 1e-14 && refdir.is_none() {
            let n = v::norm(&x);
            refdir = Some([n[0], n[1], n[2]]);
        }
        let dir = if r > 1e-14 {
            let n = v::norm(&x);
            Some([n[0], n[1], n[2]])
        } else {
            None
        };
        rows.push(([o[0], o[1], o[2]], dir, r, h[i][3]));
    }
    let Some(refd) = refdir else { return Err("nurbs.err.on_axis") };
    let mut arc_knots: Vec<f64> = Vec::new();
    let mut cvs: Vec<Vec<[f64; 4]>> = Vec::new();
    for (o, xdir, r, w) in rows {
        let x = xdir.unwrap_or(refd);
        let y = v::cross(zv, x);
        let a = arc(o, x, y, r, 0.0, angle)?;
        arc_knots = a.knots.clone();
        let ah = hcvs(&a);
        cvs.push(ah.iter().map(|q| [q[0] * w, q[1] * w, q[2] * w, q[3] * w]).collect());
    }
    Ok(from_h_grid(profile.deg, 2, &profile.knots, &arc_knots, &cvs))
}

/// `planarPatch([p00, p10, p11, p01])`: a bilinear patch.
pub fn planar_patch(p00: [f64; 3], p10: [f64; 3], p11: [f64; 3], p01: [f64; 3]) -> Surface {
    Surface {
        deg_u: 1,
        deg_v: 1,
        knots_u: vec![0.0, 0.0, 1.0, 1.0],
        knots_v: vec![0.0, 0.0, 1.0, 1.0],
        cvs: vec![vec![p00, p01], vec![p10, p11]],
        w: None,
    }
}

/// § 10.3 `skinParams(H, kind)`: v parameters averaged over the control-point columns (chord or centripetal).
fn skin_params(h: &[Vec<[f64; 4]>], kind: &str) -> Vec<f64> {
    let ns = h.len();
    if ns < 2 {
        return vec![0.0];
    }
    let cols = h[0].len();
    let mut t = vec![0.0; ns];
    for j in 0..cols {
        let pts: Vec<[f64; 3]> = h
            .iter()
            .map(|row| {
                let q = row[j];
                [q[0] / q[3], q[1] / q[3], q[2] / q[3]]
            })
            .collect();
        let tj = f::params(&pts, kind);
        for k in 0..ns {
            t[k] += tj.get(k).copied().unwrap_or(0.0) / cols as f64;
        }
    }
    t[0] = 0.0;
    t[ns - 1] = 1.0;
    t
}

pub struct Loft {
    pub surface: Surface,
    pub params: Vec<f64>,
    /// 0.17 (MW.1662): the loft is a ring (periodic in the loft direction).
    pub closed: bool,
}

/// What a function-valued end derivative of a loft is given (MW.408): the made-compatible sections, their homogeneous control
/// points and the loft parameters.
pub struct LoftCtx<'a> {
    pub cs: &'a [Curve],
    pub h: &'a [Vec<[f64; 4]>],
    pub t: &'a [f64],
}

/// An end derivative of a loft: one homogeneous row per control-point column, or made from the sections.
#[derive(Clone, Copy)]
pub enum LoftRows<'a> {
    None,
    Rows(&'a [[f64; 4]]),
    With(&'a dyn Fn(&LoftCtx) -> Option<Vec<[f64; 4]>>),
}

/// The options of [`loft_opts`] (`loft(sections, { degree, params, kind, d0, d1, dd0, dd1, closed, inner })`). `inner` (MW.1775):
/// `(i, v)`: the surface runs with the derivative `v` (per unit of loft parameter) at every point of section `i`.
#[derive(Clone, Copy)]
pub struct LoftOpts<'a> {
    pub degree: usize,
    pub params: Option<&'a [f64]>,
    pub kind: &'a str,
    pub d0: LoftRows<'a>,
    pub d1: LoftRows<'a>,
    pub dd0: LoftRows<'a>,
    pub dd1: LoftRows<'a>,
    pub closed: bool,
    pub inner: Option<&'a [(usize, [f64; 3])]>,
}
impl Default for LoftOpts<'_> {
    fn default() -> Self {
        LoftOpts {
            degree: 3,
            params: None,
            kind: "chord",
            d0: LoftRows::None,
            d1: LoftRows::None,
            dd0: LoftRows::None,
            dd1: LoftRows::None,
            closed: false,
            inner: None,
        }
    }
}

/// MW.1775 `innerRows`: the first-derivative rows of every column at the inner sections, ascending by section (a later entry for the
/// same section wins). The rows are homogeneous (weight times v, weight unchanged), so they hold exactly on arcs as well.
fn inner_rows(inner: Option<&[(usize, [f64; 3])]>, h: &[Vec<[f64; 4]>]) -> Result<Option<Vec<(usize, Vec<[f64; 4]>)>>, &'static str> {
    let Some(inner) = inner.filter(|i| !i.is_empty()) else { return Ok(None) };
    let mut out: Vec<(usize, Vec<[f64; 4]>)> = Vec::new();
    for (i, vv) in inner {
        let rows: Vec<[f64; 4]> =
            h.get(*i).ok_or("nurbs.err.sections_order")?.iter().map(|q| [vv[0] * q[3], vv[1] * q[3], vv[2] * q[3], 0.0]).collect();
        match out.iter_mut().find(|e| e.0 == *i) {
            Some(e) => e.1 = rows,
            None => out.push((*i, rows)),
        }
    }
    out.sort_by_key(|e| e.0);
    Ok(Some(out))
}

/// `loft(sections, {degree, params, kind, d0, d1})`: one interpolation per control-point column, all sharing the
/// homogeneous values, so rational sections stay exact.
pub fn loft(
    sections: &[Curve],
    degree: usize,
    params_in: Option<&[f64]>,
    kind: &str,
    d0: Option<&[[f64; 4]]>,
    d1: Option<&[[f64; 4]]>,
) -> Result<Loft, &'static str> {
    fn wrap(d: Option<&[[f64; 4]]>) -> LoftRows<'_> {
        d.map_or(LoftRows::None, LoftRows::Rows)
    }
    loft_opts(sections, &LoftOpts { degree, params: params_in, kind, d0: wrap(d0), d1: wrap(d1), ..LoftOpts::default() })
}

/// `loft` with every 0.17 option: second-derivative rows at the ends (`dd0`, `dd1`), end rows made from the sections, a ring
/// (`closed`) and derivatives at inner sections (`inner`).
pub fn loft_opts(sections: &[Curve], o: &LoftOpts) -> Result<Loft, &'static str> {
    if sections.len() < 2 {
        return Err("nurbs.err.sections");
    }
    if o.closed {
        return loft_closed(sections, o);
    }
    let cs = compatible(sections)?;
    let h: Vec<Vec<[f64; 4]>> = cs.iter().map(hcvs).collect();
    let t: Vec<f64> = match o.params {
        Some(p) => p.to_vec(),
        None => skin_params(&h, o.kind),
    };
    for k in 1..t.len() {
        if !(t[k] > t[k - 1]) {
            return Err("nurbs.err.sections_order");
        }
    }
    let cols = h[0].len();
    let lists: Vec<Vec<[f64; 4]>> = (0..cols).map(|i| h.iter().map(|row| row[i]).collect()).collect();
    let ctx = LoftCtx { cs: &cs, h: &h, t: &t };
    let rows_of = |r: LoftRows| -> Option<Vec<[f64; 4]>> {
        match r {
            LoftRows::None => None,
            LoftRows::Rows(x) => Some(x.to_vec()),
            LoftRows::With(f) => f(&ctx),
        }
    };
    let (e0, e1, g0, g1) = (rows_of(o.d0), rows_of(o.d1), rows_of(o.dd0), rows_of(o.dd1));
    let di = inner_rows(o.inner, &h)?;
    let r = f::interpolate_many_opts(
        &lists,
        &t,
        o.degree,
        &f::ManyOpts { d0: e0.as_deref(), d1: e1.as_deref(), dd0: g0.as_deref(), dd1: g1.as_deref(), di: di.as_deref() },
    )?;
    let surface = from_h_grid(cs[0].deg, r.deg, &cs[0].knots, &r.knots, &r.rows);
    Ok(Loft { surface, params: t, closed: false })
}

/// MW.1662: a ring. The last section joins the first; the surface is periodic in the loft direction (degree 1: straight between
/// neighbours). `params`: one per section and the one at which the first comes round again, from 0 to 1.
fn loft_closed(sections: &[Curve], o: &LoftOpts) -> Result<Loft, &'static str> {
    if sections.len() < 3 {
        return Err("nurbs.err.sections");
    }
    let cs = compatible(sections)?;
    let h: Vec<Vec<[f64; 4]>> = cs.iter().map(hcvs).collect();
    let m = h.len();
    let t: Vec<f64> = match o.params {
        Some(p) => p.to_vec(),
        None => {
            let mut ring = h.clone();
            ring.push(h[0].clone());
            skin_params(&ring, o.kind)
        }
    };
    for k in 1..t.len() {
        if !(t[k] > t[k - 1]) {
            return Err("nurbs.err.sections_order");
        }
    }
    let cols = h[0].len();
    let lists: Vec<Vec<[f64; 4]>> = (0..cols).map(|i| h.iter().map(|row| row[i]).collect()).collect();
    let di = inner_rows(o.inner, &h)?;
    let r = f::interpolate_closed(&lists, &t, o.degree, di.as_deref())?;
    if m + 1 != t.len() {
        return Err("nurbs.err.sections_order");
    }
    let surface = from_h_grid(cs[0].deg, r.deg, &cs[0].knots, &r.knots, &r.rows);
    Ok(Loft { surface, params: t, closed: true })
}

#[derive(Clone, Copy, Debug)]
pub struct Frame {
    pub o: [f64; 3],
    pub t: [f64; 3],
    pub r: [f64; 3],
    pub s: [f64; 3],
}

/// `frames(rail, ts, {frame, up})`: rotation-minimising (double reflection) from the start's frame, or fixed.
pub fn frames(rail: &Curve, ts: &[f64], frame: &str, up: Option<[f64; 3]>) -> Vec<Frame> {
    let (a, b) = crate::nurbs_curve::domain(rail);
    let n = 64usize.max(ts.len() * 8);
    let mut all: Vec<f64> = (0..=n).map(|i| a + (b - a) * i as f64 / n as f64).collect();
    all.extend_from_slice(ts);
    all.sort_by(|x, y| x.partial_cmp(y).unwrap_or(core::cmp::Ordering::Equal));
    all.dedup_by(|x, y| (*x - *y).abs() < 1e-15);
    let t0 = crate::nurbs_curve::tangent(rail, all[0]);
    let mut r = match up {
        Some(u) => {
            let d = v::dot(&u, &t0);
            let q = v::sub(&u, &v::mul(&t0, d));
            let q = v::norm(&q);
            [q[0], q[1], q[2]]
        }
        None => [0.0; 3],
    };
    if v::len(&r) < 1e-9 {
        let kv = crate::nurbs_curve::curvature_vector(rail, all[0]);
        if v::len(&kv) > 1e-9 {
            let q = v::norm(&kv);
            r = [q[0], q[1], q[2]];
        } else {
            r = crate::nurbs_vec::perp(t0);
        }
    }
    let mut out: Vec<(f64, Frame)> = Vec::new();
    let mut x = crate::nurbs_curve::point(rail, all[0]);
    let mut t = t0;
    out.push((all[0], Frame { o: x, t, r, s: v::cross(t, r) }));
    for &u in all.iter().skip(1) {
        let x1 = crate::nurbs_curve::point(rail, u);
        let t1 = crate::nurbs_curve::tangent(rail, u);
        if frame == "fixed" {
            let d = v::dot(&r, &t1);
            let q = v::norm(&v::sub(&r, &v::mul(&t1, d)));
            r = [q[0], q[1], q[2]];
        } else {
            let v1 = v::sub(&x1, &x);
            let c1 = v::dot(&v1, &v1);
            if c1 > 1e-300 {
                let f = 2.0 / c1;
                let rl = v::sub(&r, &v::mul(&v1, f * v::dot(&v1, &r)));
                let tl = v::sub(&t, &v::mul(&v1, f * v::dot(&v1, &t)));
                let v2 = v::sub(&t1, &tl);
                let c2 = v::dot(&v2, &v2);
                r = if c2 > 1e-300 {
                    let q = v::sub(&rl, &v::mul(&v2, 2.0 / c2 * v::dot(&v2, &rl)));
                    [q[0], q[1], q[2]]
                } else {
                    [rl[0], rl[1], rl[2]]
                };
            }
            let d = v::dot(&r, &t1);
            let q = v::norm(&v::sub(&r, &v::mul(&t1, d)));
            r = [q[0], q[1], q[2]];
        }
        x = x1;
        t = t1;
        out.push((u, Frame { o: x1, t: t1, r, s: v::cross(t1, r) }));
    }
    ts.iter()
        .map(|&want| {
            out.iter()
                .min_by(|(u, _), (w, _)| (u - want).abs().partial_cmp(&(w - want).abs()).unwrap_or(core::cmp::Ordering::Equal))
                .map(|(_, f)| *f)
                .unwrap_or(out[0].1)
        })
        .collect()
}

fn place_profile(profile: &Curve, f0: &Frame, f: &Frame, scale: f64, twist: f64) -> Curve {
    let (c, sn) = (twist.cos(), twist.sin());
    let cvs: Vec<[f64; 3]> = profile
        .cvs
        .iter()
        .map(|p| {
            let d = v::sub(p, &f0.o);
            let a0 = v::dot(&d, &f0.r);
            let b0 = v::dot(&d, &f0.s);
            let z = v::dot(&d, &f0.t);
            let a = (a0 * c - b0 * sn) * scale;
            let b = (a0 * sn + b0 * c) * scale;
            let zz = z * scale;
            let q = v::add(&f.o, &v::add(&v::add(&v::mul(&f.r, a), &v::mul(&f.s, b)), &v::mul(&f.t, zz)));
            [q[0], q[1], q[2]]
        })
        .collect();
    Curve { deg: profile.deg, knots: profile.knots.clone(), cvs, w: profile.w.clone() }
}

fn sweep_by<F: Fn(&[f64]) -> Result<Vec<Curve>, &'static str>>(
    place: F,
    tol: f64,
    max_sections: usize,
    degree: usize,
) -> Result<(Surface, f64), &'static str> {
    let mut n = 4usize;
    loop {
        let ts: Vec<f64> = (0..=n).map(|i| i as f64 / n as f64).collect();
        let secs = place(&ts)?;
        let l = loft(&secs, degree, Some(&ts), "chord", None, None)?;
        let mids: Vec<f64> = (0..n).map(|i| (ts[i] + ts[i + 1]) / 2.0).collect();
        let refs = place(&mids)?;
        let mut dev = 0.0_f64;
        for (k, &vv) in mids.iter().enumerate() {
            let sec = &refs[k];
            let (a, b) = crate::nurbs_curve::domain(sec);
            for i in 0..=12 {
                let u = a + (b - a) * i as f64 / 12.0;
                let d = v::dist(&crate::nurbs_surface::point(&l.surface, (u - a) / (b - a), vv), &crate::nurbs_curve::point(sec, u));
                if d > dev {
                    dev = d;
                }
            }
        }
        if dev <= tol || n >= max_sections {
            return Ok((l.surface, dev));
        }
        n = max_sections.min(n * 2);
    }
}

/// `sweep1(profile, rail, {tol, frame, scale, twist, up, maxSections})`: the profile swept along the rail.
pub fn sweep1(
    profile: &Curve,
    rail: &Curve,
    tol: f64,
    frame: &str,
    up: Option<[f64; 3]>,
    scale: Option<&dyn Fn(f64) -> f64>,
    twist: Option<&dyn Fn(f64) -> f64>,
    max_sections: usize,
) -> Result<(Surface, f64), &'static str> {
    sweep1_to(profile, rail, tol, frame, up, scale, twist, max_sections, false)
}

/// `sweep1` with the 0.17 option `toPoint` (MW.1633): the section runs down to nothing at the rail's far end (the scale is then
/// `1 - t`, whatever `scale` is).
pub fn sweep1_to(
    profile: &Curve,
    rail: &Curve,
    tol: f64,
    frame: &str,
    up: Option<[f64; 3]>,
    scale: Option<&dyn Fn(f64) -> f64>,
    twist: Option<&dyn Fn(f64) -> f64>,
    max_sections: usize,
    to_point: bool,
) -> Result<(Surface, f64), &'static str> {
    let r = reparam(rail, 0.0, 1.0);
    let pr = reparam(profile, 0.0, 1.0);
    let down = |t: f64| 1.0 - t;
    let mut scale = scale;
    if to_point {
        let al = crate::nurbs_curve::arc_length(&r, None, None);
        if v::dist(&crate::nurbs_curve::point(&r, 0.0), &crate::nurbs_curve::point(&r, 1.0)) <= 1e-6 * (if al == 0.0 { 1.0 } else { al }) {
            return Err("nurbs.err.sweep_point_closed");
        }
        scale = Some(&down);
    }
    let f0 = frames(&r, &[0.0], frame, up)[0];
    sweep_by(
        |ts| {
            let fs = frames(&r, ts, frame, up);
            Ok(ts
                .iter()
                .enumerate()
                .map(|(k, &t)| place_profile(&pr, &f0, &fs[k], scale.map_or(1.0, |s| s(t)), twist.map_or(0.0, |w| w(t))))
                .collect())
        },
        tol,
        max_sections,
        3,
    )
}

/// `sweep2(profile, rail1, rail2, {tol, keepHeight, maxSections})`: the profile swept between two rails.
pub fn sweep2(
    profile: &Curve,
    rail1: &Curve,
    rail2: &Curve,
    tol: f64,
    keep_height: bool,
    max_sections: usize,
) -> Result<(Surface, f64), &'static str> {
    sweep2_to(profile, rail1, rail2, tol, keep_height, max_sections, false)
}

/// `sweep2` with the 0.17 option `toPoint` (MW.1633): the rails meet at their far ends and the section runs down to nothing there.
/// Without it, rails that meet at their far ends (while apart at the start) are refused (`rails_meet_end`).
pub fn sweep2_to(
    profile: &Curve,
    rail1: &Curve,
    rail2: &Curve,
    tol: f64,
    keep_height: bool,
    max_sections: usize,
    to_point: bool,
) -> Result<(Surface, f64), &'static str> {
    let cp = crate::nurbs_curve::point;
    let r1 = reparam(rail1, 0.0, 1.0);
    let r2 = reparam(rail2, 0.0, 1.0);
    let pr = reparam(profile, 0.0, 1.0);
    // MW.1633: how far apart the rails start, and whether they meet at their far ends
    let wide = v::dist(&cp(&r1, 0.0), &cp(&r2, 0.0));
    let meet = (1e-6 * wide).max(1e-9);
    let ends_meet = v::dist(&cp(&r1, 1.0), &cp(&r2, 1.0)) <= meet;
    if to_point && !ends_meet {
        return Err("nurbs.err.sweep_point_apart");
    }
    if !to_point && ends_meet && wide > meet {
        return Err("nurbs.err.rails_meet_end");
    }
    if to_point {
        let al = crate::nurbs_curve::arc_length(&r1, None, None);
        if v::dist(&cp(&r1, 0.0), &cp(&r1, 1.0)) <= 1e-6 * (if al == 0.0 { 1.0 } else { al }) {
            return Err("nurbs.err.sweep_point_closed");
        }
        let mut last: Option<Vec<f64>> = None;
        for i in 0..256 {
            let x = v::sub(&cp(&r2, i as f64 / 256.0), &cp(&r1, i as f64 / 256.0));
            if v::len(&x) <= meet || last.as_ref().is_some_and(|l| v::dot(&x, l) < 0.0 && v::len(&x) < wide * 0.05) {
                return Err("nurbs.err.rails_meet");
            }
            last = Some(x);
        }
    }
    type Fr = ([f64; 3], [f64; 3], [f64; 3], [f64; 3], f64);
    let frame_at = |t: f64| -> Result<Fr, &'static str> {
        let a = cp(&r1, t);
        let bp = cp(&r2, t);
        let x = v::sub(&bp, &a);
        let d = v::len(&x);
        if to_point && t >= 1.0 {
            let o = v::mul(&v::add(&a, &bp), 0.5);
            return Ok(([o[0], o[1], o[2]], [0.0; 3], [0.0; 3], [0.0; 3], 0.0));
        }
        if d < 1e-12 {
            return Err("nurbs.err.rails_meet");
        }
        let xx = v::mul(&x, 1.0 / d);
        let t1 = crate::nurbs_curve::tangent(&r1, t);
        let t2 = crate::nurbs_curve::tangent(&r2, t);
        let mut z = v::add(&t1, &t2);
        z = v::sub(&z, &v::mul(&xx, v::dot(&z, &xx)));
        if v::len(&z) < 1e-12 {
            z = crate::nurbs_vec::perp([xx[0], xx[1], xx[2]]).to_vec();
        }
        let q = v::norm(&z);
        let zv = [q[0], q[1], q[2]];
        let y = v::cross(zv, [xx[0], xx[1], xx[2]]);
        Ok((a, [xx[0], xx[1], xx[2]], y, zv, d))
    };
    let (g0o, g0x, g0y, g0z, g0d) = frame_at(0.0)?;
    let (e0, e1) = crate::nurbs_curve::ends_of(&pr);
    let limit = tol.max(1e-6 * g0d) * 10.0;
    let end_b = v::add(&g0o, &v::mul(&g0x, g0d));
    if v::dist(&e0, &g0o) > limit || v::dist(&e1, &end_b) > limit {
        return Err("nurbs.err.profile_off_rails");
    }
    let local: Vec<[f64; 3]> = pr
        .cvs
        .iter()
        .map(|p| {
            let d = v::sub(p, &g0o);
            [v::dot(&d, &g0x), v::dot(&d, &g0y), v::dot(&d, &g0z)]
        })
        .collect();
    sweep_by(
        |ts| {
            ts.iter()
                .map(|&t| {
                    let (go, gx, gy, gz, gd) = frame_at(t)?;
                    let s = gd / g0d;
                    let sh = if keep_height { if to_point { 1.0 - t } else { 1.0 } } else { s };
                    let cvs: Vec<[f64; 3]> = local
                        .iter()
                        .map(|&[a, b, c]| {
                            let q = v::add(&go, &v::add(&v::add(&v::mul(&gx, a * s), &v::mul(&gy, b * sh)), &v::mul(&gz, c * sh)));
                            [q[0], q[1], q[2]]
                        })
                        .collect();
                    Ok(Curve { deg: pr.deg, knots: pr.knots.clone(), cvs, w: pr.w.clone() })
                })
                .collect()
        },
        tol,
        max_sections,
        3,
    )
}

/// `polynomial(c, tol)`: a rational curve fitted by a polynomial one within tol (fitTo of its reparametrisation).
pub fn polynomial(c: &Curve, tol: f64) -> Result<(Curve, f64), &'static str> {
    if c.w.is_none() {
        return Ok((c.clone(), 0.0));
    }
    let r = reparam(c, 0.0, 1.0);
    let deg = c.deg.max(3);
    f::fit_to(&|t| crate::nurbs_curve::point(&r, t), deg, tol, 400, 6, Some(c.cvs.len() * 2))
}

fn make_same(surfs: &[Surface]) -> Result<Vec<Surface>, &'static str> {
    let du = surfs.iter().map(|s| s.deg_u).max().unwrap_or(1);
    let dv = surfs.iter().map(|s| s.deg_v).max().unwrap_or(1);
    let mut ss: Vec<Surface> = Vec::new();
    for s in surfs {
        let mut o = s.clone();
        if o.deg_u < du {
            o = crate::nurbs_surface::elevate(&o, 'u', du - o.deg_u)?;
        }
        if o.deg_v < dv {
            o = crate::nurbs_surface::elevate(&o, 'v', dv - o.deg_v)?;
        }
        ss.push(o);
    }
    for dir in ['u', 'v'] {
        let ls: Vec<&[f64]> = ss.iter().map(|s| if dir == 'u' { s.knots_u.as_slice() } else { s.knots_v.as_slice() }).collect();
        let all = union_knots(&ls);
        for i in 0..ss.len() {
            for (x, m) in &all {
                if *x <= 0.0 || *x >= 1.0 {
                    continue;
                }
                let k = if dir == 'u' { &ss[i].knots_u } else { &ss[i].knots_v };
                let have = multiplicity(k, *x, 1e-12);
                if *m > have {
                    ss[i] = crate::nurbs_surface::insert_knot(&ss[i], dir, *x, *m - have)?;
                }
            }
        }
        let kk = if dir == 'u' { ss[0].knots_u.clone() } else { ss[0].knots_v.clone() };
        for s in ss.iter_mut() {
            if dir == 'u' {
                s.knots_u = kk.clone();
            } else {
                s.knots_v = kk.clone();
            }
        }
    }
    Ok(ss)
}

fn sum_nets(a: &Surface, b: &Surface, c: &Surface) -> Surface {
    let cvs: Vec<Vec<[f64; 3]>> = a
        .cvs
        .iter()
        .enumerate()
        .map(|(i, row)| {
            row.iter()
                .enumerate()
                .map(|(j, p)| {
                    let q = b.cvs.get(i).and_then(|r| r.get(j)).copied().unwrap_or([0.0; 3]);
                    let r = c.cvs.get(i).and_then(|r| r.get(j)).copied().unwrap_or([0.0; 3]);
                    [p[0] + q[0] - r[0], p[1] + q[1] - r[1], p[2] + q[2] - r[2]]
                })
                .collect()
        })
        .collect();
    Surface { deg_u: a.deg_u, deg_v: a.deg_v, knots_u: a.knots_u.clone(), knots_v: a.knots_v.clone(), cvs, w: None }
}

#[derive(Clone, Debug)]
pub struct Coons {
    pub surface: Surface,
    pub exact: bool,
    pub deviation: f64,
    pub corner_gap: f64,
}

/// `coons(c0, c1, d0, d1, {tol})`: the bilinearly blended Coons patch of four boundary curves (a, b bottom/top, l, r
/// left/right), oriented to meet and converted to polynomial pieces.
pub fn coons_f(c0: &Curve, c1: &Curve, d0: &Curve, d1: &Curve, tol: f64) -> Result<Coons, Fail> {
    let mut a = reparam(c0, 0.0, 1.0);
    let mut b = reparam(c1, 0.0, 1.0);
    let mut l = reparam(d0, 0.0, 1.0);
    let mut r = reparam(d1, 0.0, 1.0);
    let ends = crate::nurbs_curve::ends_of;
    let near = |p: [f64; 3], q: [f64; 3]| v::dist(&p, &q);
    let (a0, a1) = ends(&a);
    let (l0, l1) = ends(&l);
    if near(a0, l0) > near(a1, l0) && near(a1, l0) < near(a0, l1) {
        a = crate::nurbs_curve::reverse(&a);
    }
    let (a0, a1) = ends(&a);
    if near(l0, a0) > near(l1, a0) {
        l = crate::nurbs_curve::reverse(&l);
    }
    let (r0, r1) = ends(&r);
    if near(r0, a1) > near(r1, a1) {
        r = crate::nurbs_curve::reverse(&r);
    }
    let (_, l1) = ends(&l);
    let (b0, b1) = ends(&b);
    if near(b0, l1) > near(b1, l1) {
        b = crate::nurbs_curve::reverse(&b);
    }
    let (a0, a1) = ends(&a);
    let (l0, l1) = ends(&l);
    let (r0, r1) = ends(&r);
    let (b0, b1) = ends(&b);
    let _ = (l0, r1);
    let (p00, p10, p01, p11) = (a0, a1, b0, b1);
    let gap = near(p00, l0).max(near(p10, r0)).max(near(p01, l1)).max(near(p11, r1));
    let size = near(p00, p11).max(near(p10, p01)).max(1e-9);
    if gap > tol.max(1e-9 * size) * 1e3 {
        return Err(Fail::with("nurbs.err.corners", vec![("gap", FailVar::Num(gap))]));
    }
    let mut dev = 0.0_f64;
    let mut poly = |c: &Curve| -> Result<Curve, Fail> {
        let (q, d) = polynomial(c, tol).map_err(Fail::new)?;
        if d > dev {
            dev = d;
        }
        Ok(q)
    };
    let a = poly(&a)?;
    let b = poly(&b)?;
    let l = poly(&l)?;
    let r = poly(&r)?;
    let ru = ruled(&a, &b).map_err(Fail::new)?;
    let rv = crate::nurbs_surface::swap(&ruled(&l, &r).map_err(Fail::new)?);
    let t = planar_patch(p00, p10, p11, p01);
    let ss = make_same(&[ru, rv, t]).map_err(Fail::new)?;
    let surface = sum_nets(&ss[0], &ss[1], &ss[2]);
    Ok(Coons { surface, exact: dev == 0.0, deviation: dev, corner_gap: gap })
}

/// `coons(c0, c1, d0, d1, {tol})` with the error as a code only (the variables of [`coons_f`] left out).
pub fn coons(c0: &Curve, c1: &Curve, d0: &Curve, d1: &Curve, tol: f64) -> Result<Coons, &'static str> {
    coons_f(c0, c1, d0, d1, tol).map_err(|e| e.code)
}

/// `offset(s, d, {tol, maxCvs})`: a new surface at distance d along the normal, fitted to tolerance.
pub fn offset(s: &Surface, d: f64, tol: f64, max_cvs: usize) -> Result<(Surface, f64), &'static str> {
    let s01 = crate::nurbs_surface::reparam(s, (0.0, 1.0), (0.0, 1.0));
    let du = s.deg_u.max(3);
    let dv = s.deg_v.max(3);
    let f = |u: f64, vv: f64| -> [f64; 3] {
        let p = crate::nurbs_surface::point(&s01, u, vv);
        let n = crate::nurbs_surface::normal(&s01, u, vv);
        [p[0] + n[0] * d, p[1] + n[1] * d, p[2] + n[2] * d]
    };
    let (surf, dev) = f::fit_surface_to(&f, du, dv, tol, max_cvs, 4, Some((s.cvs.len(), s.cvs[0].len())))?;
    Ok((surf, dev))
}

/// `rebuild(s, nu, nv, du, dv)`: resample the surface and fit it on clamped uniform knots (same parameterisation).
pub fn rebuild_surface(s: &Surface, nu: usize, nv: usize, du: usize, dv: usize) -> Result<(Surface, f64), &'static str> {
    let s01 = crate::nurbs_surface::reparam(s, (0.0, 1.0), (0.0, 1.0));
    let su = (nu * 4).max(16);
    let sv = (nv * 4).max(16);
    let tu: Vec<f64> = (0..=su).map(|i| i as f64 / su as f64).collect();
    let tv: Vec<f64> = (0..=sv).map(|j| j as f64 / sv as f64).collect();
    let q: Vec<Vec<[f64; 3]>> = tu.iter().map(|&u| tv.iter().map(|&v| crate::nurbs_surface::point(&s01, u, v)).collect()).collect();
    let du2 = du.min(nu.saturating_sub(1));
    let dv2 = dv.min(nv.saturating_sub(1));
    let ku = crate::nurbs_basis::clamped_uniform(nu, du2, 0.0, 1.0);
    let kv = crate::nurbs_basis::clamped_uniform(nv, dv2, 0.0, 1.0);
    let out = f::fit_surface_grid(&q, &tu, &tv, du2, dv2, &ku, &kv)?;
    let mut dev = 0.0_f64;
    for i in 0..su {
        for j in 0..sv {
            let u = (i as f64 + 0.5) / su as f64;
            let v = (j as f64 + 0.5) / sv as f64;
            let d = v::dist(&crate::nurbs_surface::point(&out, u, v), &crate::nurbs_surface::point(&s01, u, v));
            if d > dev {
                dev = d;
            }
        }
    }
    Ok((out, dev))
}

/// Monotone cubic (PCHIP) interpolation of (x, y) (the JS pchip).
struct Pchip {
    x: Vec<f64>,
    y: Vec<f64>,
    h: Vec<f64>,
    m: Vec<f64>,
}

impl Pchip {
    fn new(x: &[f64], y: &[f64]) -> Self {
        let n = x.len();
        let mut h = Vec::new();
        let mut dlt = Vec::new();
        for i in 0..n.saturating_sub(1) {
            let hi = x[i + 1] - x[i];
            h.push(hi);
            dlt.push((y[i + 1] - y[i]) / hi);
        }
        let mut m = vec![0.0; n];
        if n == 2 {
            m[0] = dlt[0];
            m[1] = dlt[0];
        } else if n >= 3 {
            for i in 1..n - 1 {
                if dlt[i - 1] * dlt[i] <= 0.0 {
                    m[i] = 0.0;
                } else {
                    let w1 = 2.0 * h[i] + h[i - 1];
                    let w2 = h[i] + 2.0 * h[i - 1];
                    m[i] = (w1 + w2) / (w1 / dlt[i - 1] + w2 / dlt[i]);
                }
            }
            m[0] = ((2.0 * h[0] + h[1]) * dlt[0] - h[0] * dlt[1]) / (h[0] + h[1]);
            if m[0].signum() != dlt[0].signum() {
                m[0] = 0.0;
            } else if dlt[0].signum() != dlt[1].signum() && m[0].abs() > 3.0 * dlt[0].abs() {
                m[0] = 3.0 * dlt[0];
            }
            let k = n - 1;
            m[k] = ((2.0 * h[k - 1] + h[k - 2]) * dlt[k - 1] - h[k - 1] * dlt[k - 2]) / (h[k - 1] + h[k - 2]);
            if m[k].signum() != dlt[k - 1].signum() {
                m[k] = 0.0;
            } else if dlt[k - 1].signum() != dlt[k - 2].signum() && m[k].abs() > 3.0 * dlt[k - 1].abs() {
                m[k] = 3.0 * dlt[k - 1];
            }
        }
        Pchip { x: x.to_vec(), y: y.to_vec(), h, m }
    }
    fn eval(&self, t: f64) -> f64 {
        let n = self.x.len();
        let mut i = 0;
        while i + 2 < n && t > self.x[i + 1] {
            i += 1;
        }
        let hh = self.h[i];
        let s = (t - self.x[i]) / hh;
        let s2 = s * s;
        let s3 = s2 * s;
        (2.0 * s3 - 3.0 * s2 + 1.0) * self.y[i]
            + (s3 - 2.0 * s2 + s) * hh * self.m[i]
            + (-2.0 * s3 + 3.0 * s2) * self.y[i + 1]
            + (s3 - s2) * hh * self.m[i + 1]
    }
}

fn norm01(a: &[f64]) -> Vec<f64> {
    let first = a.first().copied().unwrap_or(0.0);
    let last = a.last().copied().unwrap_or(0.0);
    let span = last - first;
    a.iter().map(|x| if span == 0.0 { 0.0 } else { (x - first) / span }).collect()
}

fn family(curves: &[Curve], own: &[Vec<f64>], common: &[f64], fit_tol: f64) -> Result<(Vec<Curve>, bool), &'static str> {
    let mut exact = true;
    let mut out = Vec::new();
    for (k, c) in curves.iter().enumerate() {
        let same = own[k].iter().enumerate().all(|(j, x)| common.get(j).is_some_and(|c| (x - c).abs() <= 1e-9));
        if same && c.w.is_none() {
            out.push(c.clone());
            continue;
        }
        exact = false;
        let r = Pchip::new(common, &own[k]);
        let (q, _) =
            f::fit_to(&|t| crate::nurbs_curve::point(c, r.eval(t)), c.deg.max(3), fit_tol, 400, 6, Some(c.cvs.len() + common.len()))?;
        out.push(q);
    }
    Ok((out, exact))
}

pub struct Network {
    pub surface: Surface,
    pub exact: bool,
    pub deviation: f64,
    pub gap: f64,
    pub profiles: usize,
    pub guides: usize,
    pub u_params: Vec<f64>,
    pub v_params: Vec<f64>,
}

/// `network(profiles, guides, {tol, fitTol})`: the transfinite Coons/Gordon surface through an ordered grid of curves,
/// fitted as a polynomial net.
pub fn network(profiles: &[Curve], guides: &[Curve], tol: f64, fit_tol: Option<f64>) -> Result<Network, &'static str> {
    if profiles.len() < 2 || guides.len() < 2 {
        return Err("nurbs.err.network_size");
    }
    let fit_tol = fit_tol.unwrap_or(tol / 10.0);
    let p0: Vec<Curve> = profiles.iter().map(|c| reparam(c, 0.0, 1.0)).collect();
    let g0: Vec<Curve> = guides.iter().map(|c| reparam(c, 0.0, 1.0)).collect();
    let order_by = |list: &[Curve], r: &Curve| -> Vec<Curve> {
        let mut v: Vec<(f64, Curve)> = list.iter().map(|c| (crate::nurbs_curve::curve_curve(r, c).s, c.clone())).collect();
        v.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(core::cmp::Ordering::Equal));
        v.into_iter().map(|(_, c)| c).collect()
    };
    let g = order_by(&g0, &p0[0]);
    let mut p = order_by(&p0, &g[0]);
    let mut g = g;
    let cross = |p: &[Curve], g: &[Curve]| -> Vec<Vec<crate::nurbs_curve::CurvePair>> {
        p.iter().map(|pp| g.iter().map(|gg| crate::nurbs_curve::curve_curve(pp, gg)).collect()).collect()
    };
    let x = cross(&p, &g);
    let mut gap = 0.0_f64;
    for row in &x {
        for q in row {
            if q.d > gap {
                gap = q.d;
            }
        }
    }
    if gap > tol {
        return Err("nurbs.err.network_gap");
    }
    for k in 0..p.len() {
        if x[k][x[k].len() - 1].s < x[k][0].s {
            p[k] = crate::nurbs_curve::reverse(&p[k]);
        }
    }
    for j in 0..g.len() {
        if x[x.len() - 1][j].t < x[0][j].t {
            g[j] = crate::nurbs_curve::reverse(&g[j]);
        }
    }
    let y = cross(&p, &g);
    let own_u: Vec<Vec<f64>> = y.iter().map(|row| row.iter().map(|q| q.s).collect()).collect();
    let own_v: Vec<Vec<f64>> = (0..g.len()).map(|j| y.iter().map(|row| row[j].t).collect()).collect();
    let ubar: Vec<f64> = (0..g.len()).map(|j| own_u.iter().map(|row| row[j]).sum::<f64>() / p.len() as f64).collect();
    let vbar: Vec<f64> = (0..p.len()).map(|k| own_v.iter().map(|row| row[k]).sum::<f64>() / g.len() as f64).collect();
    let ub = norm01(&ubar);
    let vb = norm01(&vbar);
    let trim_to = |c: &Curve, a: f64, b: f64| -> Result<Curve, &'static str> {
        let seg = crate::nurbs_curve::segment(c, a.max(0.0), b.min(1.0))?;
        Ok(reparam(&seg, 0.0, 1.0))
    };
    let mut pt = Vec::new();
    for k in 0..p.len() {
        pt.push(trim_to(&p[k], own_u[k][0], own_u[k][g.len() - 1])?);
    }
    let mut gt = Vec::new();
    for j in 0..g.len() {
        gt.push(trim_to(&g[j], own_v[j][0], own_v[j][p.len() - 1])?);
    }
    let own_u2: Vec<Vec<f64>> = own_u.iter().map(|r| norm01(r)).collect();
    let own_v2: Vec<Vec<f64>> = own_v.iter().map(|r| norm01(r)).collect();
    let (fp, exact_p) = family(&pt, &own_u2, &ub, fit_tol)?;
    let (fg, exact_g) = family(&gt, &own_v2, &vb, fit_tol)?;
    let lu = loft(&fp, p.len().saturating_sub(1).min(3), Some(&vb), "chord", None, None)?.surface;
    let lv = crate::nurbs_surface::swap(&loft(&fg, g.len().saturating_sub(1).min(3), Some(&ub), "chord", None, None)?.surface);
    let mut q: Vec<Vec<[f64; 4]>> = Vec::new();
    for j in 0..ub.len() {
        let mut row = Vec::new();
        for k in 0..vb.len() {
            let a = crate::nurbs_curve::point(&fp[k], ub[j]);
            let b = crate::nurbs_curve::point(&fg[j], vb[k]);
            row.push([(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0, (a[2] + b[2]) / 2.0, 1.0]);
        }
        q.push(row);
    }
    let dv = p.len().saturating_sub(1).min(3);
    let rows_v = f::interpolate_many(&q, &vb, dv, None, None)?;
    let nvc = rows_v.rows[0].len();
    let cols: Vec<Vec<[f64; 4]>> = (0..nvc).map(|jj| rows_v.rows.iter().map(|r| r[jj]).collect()).collect();
    let du = g.len().saturating_sub(1).min(3);
    let cols_u = f::interpolate_many(&cols, &ub, du, None, None)?;
    let nuc = cols_u.rows[0].len();
    let cvs: Vec<Vec<[f64; 3]>> = (0..nuc)
        .map(|i| {
            (0..nvc)
                .map(|j| {
                    let c = cols_u.rows[j][i];
                    [c[0], c[1], c[2]]
                })
                .collect()
        })
        .collect();
    let t = Surface { deg_u: cols_u.deg, deg_v: rows_v.deg, knots_u: cols_u.knots.clone(), knots_v: rows_v.knots.clone(), cvs, w: None };
    let ss = make_same(&[lu, lv, t])?;
    let surface = sum_nets(&ss[0], &ss[1], &ss[2]);
    let mut dev = 0.0_f64;
    for k in 0..pt.len() {
        let pc = Pchip::new(&ub, &own_u2[k]);
        for i in 0..=24 {
            let u = i as f64 / 24.0;
            let prm = if own_u2[k].is_empty() { u } else { pc.eval(u) };
            let d = v::dist(&crate::nurbs_surface::point(&surface, u, vb[k]), &crate::nurbs_curve::point(&pt[k], prm));
            if d > dev {
                dev = d;
            }
        }
    }
    for j in 0..gt.len() {
        let pc = Pchip::new(&vb, &own_v2[j]);
        for i in 0..=24 {
            let vv = i as f64 / 24.0;
            let prm = if own_v2[j].is_empty() { vv } else { pc.eval(vv) };
            let d = v::dist(&crate::nurbs_surface::point(&surface, ub[j], vv), &crate::nurbs_curve::point(&gt[j], prm));
            if d > dev {
                dev = d;
            }
        }
    }
    Ok(Network { surface, exact: exact_p && exact_g, deviation: dev, gap, profiles: p.len(), guides: g.len(), u_params: ub, v_params: vb })
}

/// `extend(s, edge, length)`: carry the surface on past an edge by `length` (de Casteljau continuation of the last knot
/// span's polynomial; exact, the joint knot left at multiplicity p). Returns the new surface and the length/joint
/// actually reached.
pub fn extend(s: &Surface, edge: &str, length: f64) -> Result<(Surface, f64, f64), &'static str> {
    extend_at(s, edge, length, 0.5)
}

/// `extend(s, edge, length, { at })` (0.17): the added length is measured along the iso-curve across the edge at `at` (a share of the
/// other direction; the middle by default).
pub fn extend_at(s: &Surface, edge: &str, length: f64, at: f64) -> Result<(Surface, f64, f64), &'static str> {
    if !(length > 0.0) {
        return Err("nurbs.err.length");
    }
    crate::nurbs_surface::edge_params(s, edge)?;
    let dir = edge.chars().next().unwrap_or('u');
    let flip = edge.chars().nth(1) == Some('0');
    let mut w = s.clone();
    if dir == 'v' {
        w = crate::nurbs_surface::swap(&w);
    }
    if flip {
        w = crate::nurbs_surface::reverse(&w, 'u')?;
    }
    w = crate::nurbs_surface::reparam(&w, (0.0, 1.0), (0.0, 1.0));
    let p = w.deg_u;
    let ks: Vec<f64> = crate::nurbs_basis::distinct_knots(&w.knots_u, crate::nurbs_basis::KTOL).into_iter().map(|(u, _)| u).collect();
    let last = if ks.len() >= 2 { ks[ks.len() - 2] } else { 0.0 };
    let piece = if last > 0.0 { crate::nurbs_surface::split(&w, 'u', last)?.1 } else { w.clone() };
    let hp = crate::nurbs_surface::hgrid(&piece);
    let vcount = hp[0].len();
    let build = |du: f64| -> (Surface, Surface) {
        let t = (1.0 + du - last) / (1.0 - last);
        let s_cut = (1.0 - last) / (1.0 + du - last);
        let mut ext_rows: Vec<Vec<[f64; 4]>> = Vec::new();
        for j in 0..vcount {
            let mut q: Vec<[f64; 4]> = hp.iter().map(|r| r[j]).collect();
            let mut left = vec![q[0]];
            for _r in 1..=p {
                let nx: Vec<[f64; 4]> = q
                    .windows(2)
                    .map(|w| {
                        let c = v::comb(&w[0], 1.0 - t, &w[1], t);
                        [c[0], c[1], c[2], c[3]]
                    })
                    .collect();
                q = nx;
                left.push(q[0]);
            }
            let mut z = left;
            let mut right = Vec::new();
            for _r in 1..=p {
                right.push(z[z.len() - 1]);
                let nx: Vec<[f64; 4]> = z
                    .windows(2)
                    .map(|w| {
                        let c = v::comb(&w[0], 1.0 - s_cut, &w[1], s_cut);
                        [c[0], c[1], c[2], c[3]]
                    })
                    .collect();
                z = nx;
            }
            right.push(z[0]);
            right.reverse();
            ext_rows.push(right);
        }
        let mut knots_u = w.knots_u[..w.knots_u.len() - 1].to_vec();
        for _ in 0..=p {
            knots_u.push(1.0 + du);
        }
        let mut net = crate::nurbs_surface::hgrid(&w);
        for i in 1..=p {
            net.push(ext_rows.iter().map(|row| row[i]).collect());
        }
        let mut knots_ext = vec![0.0; p + 1];
        knots_ext.extend(vec![1.0; p + 1]);
        let ext_pw: Vec<Vec<[f64; 4]>> = (0..p + 1).map(|i| ext_rows.iter().map(|row| row[i]).collect()).collect();
        let ext = from_h_grid(p, w.deg_v, &knots_ext, &w.knots_v, &ext_pw);
        let kn: Vec<f64> = knots_u.iter().map(|x| x / (1.0 + du)).collect();
        let out = from_h_grid(p, w.deg_v, &kn, &w.knots_v, &net);
        (out, ext)
    };
    let len_of = |du: f64| -> f64 {
        let (_, ext) = build(du);
        let c = crate::nurbs_surface::iso_curve(&ext, 'v', at);
        crate::nurbs_curve::arc_length(&c, None, None)
    };
    let d0_den = {
        let d = crate::nurbs_surface::derivs(&w, 1.0, at, 1);
        let l = v::len(&d[1][0]);
        if l == 0.0 { 1.0 } else { l }
    };
    let mut d0 = length / d0_den;
    let mut l0 = len_of(d0);
    let mut d1 = d0 * length / l0.max(1e-300);
    let mut l1 = len_of(d1);
    for _ in 0..30 {
        if (l1 - length).abs() <= 1e-10 * length {
            break;
        }
        let dn = if l1 == l0 { d1 * length / l1 } else { d1 + (length - l1) * (d1 - d0) / (l1 - l0) };
        d0 = d1;
        l0 = l1;
        d1 = if dn > 0.0 { dn } else { d1 / 2.0 };
        l1 = len_of(d1);
    }
    let (mut out, _) = build(d1);
    if flip {
        out = crate::nurbs_surface::reverse(&out, 'u')?;
    }
    if dir == 'v' {
        out = crate::nurbs_surface::swap(&out);
    }
    let joint = if flip { d1 / (1.0 + d1) } else { 1.0 / (1.0 + d1) };
    Ok((out, l1, joint))
}

// ------------------------------------------------------------------------------------------------ 0.17: a net of points, three curves, a crown

/// The options of [`from_net`].
#[derive(Clone, Debug)]
pub struct NetOpts {
    pub deg_u: i64,
    pub deg_v: i64,
    pub weights: Option<Vec<Vec<f64>>>,
    pub knots_u: Option<Vec<f64>>,
    pub knots_v: Option<Vec<f64>>,
    pub through: bool,
}
impl Default for NetOpts {
    fn default() -> Self {
        NetOpts { deg_u: 3, deg_v: 3, weights: None, knots_u: None, knots_v: None, through: false }
    }
}

/// What [`from_net`] reports.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NetReport {
    pub through: bool,
    /// How far the surface strays from the points (when it was fitted through them).
    pub deviation: Option<f64>,
}

/// `fromNet(grid, opts)` (MW.1367): a surface from `grid[i][j]` = a point, rows along u (i), places in a row along v (j). By
/// default the points are the control net (knots clamped and even unless given); `through`: the surface passes through them.
pub fn from_net(grid: &[Vec<[f64; 3]>], o: &NetOpts) -> Result<(Surface, NetReport), Fail> {
    let nu = grid.len();
    if nu < 2 {
        return Err(Fail::new("nurbs.err.net_few"));
    }
    let nv = grid[0].len();
    if nv < 2 {
        return Err(Fail::new("nurbs.err.net_few"));
    }
    for (i, row) in grid.iter().enumerate().skip(1) {
        if row.len() != nv {
            return Err(Fail::with(
                "nurbs.err.net_rows",
                vec![("row", FailVar::Num((i + 1) as f64)), ("have", FailVar::Num(row.len() as f64)), ("want", FailVar::Num(nv as f64))],
            ));
        }
    }
    if nu * nv > crate::nurbs_curve::MAX_CVS {
        return Err(Fail::with("nurbs.err.too_many", vec![("max", FailVar::Num(crate::nurbs_curve::MAX_CVS as f64))]));
    }
    if grid.iter().flatten().any(|p| !p.iter().all(|x| x.is_finite())) {
        return Err(Fail::new("nurbs.err.cv_value"));
    }
    for i in 1..nu {
        if grid[i].iter().zip(&grid[i - 1]).all(|(p, q)| v::dist(p, q) <= 1e-9) {
            return Err(Fail::with("nurbs.err.net_doubled", vec![("a", FailVar::Num(i as f64)), ("b", FailVar::Num((i + 1) as f64))]));
        }
    }
    let maxd = crate::nurbs_curve::MAX_DEG as i64;
    for d in [o.deg_u, o.deg_v] {
        if d < 1 || d > maxd {
            return Err(Fail::with("nurbs.err.degree", vec![("max", FailVar::Num(maxd as f64))]));
        }
    }
    let du = (o.deg_u as usize).min(nu - 1);
    let dv = (o.deg_v as usize).min(nv - 1);
    let clean = |s: Surface| -> Result<Surface, Fail> {
        crate::nurbs_surface::clean_surface(
            s.deg_u as i64,
            s.deg_v as i64,
            &s.knots_u,
            &s.knots_v,
            &s.cvs,
            s.w.as_deref(),
            crate::nurbs_curve::MAX_CVS,
            crate::nurbs_curve::MAX_DEG,
        )
        .map_err(Fail::new)
    };
    if !o.through {
        let s = Surface {
            deg_u: du,
            deg_v: dv,
            knots_u: o.knots_u.clone().unwrap_or_else(|| crate::nurbs_basis::clamped_uniform(nu, du, 0.0, 1.0)),
            knots_v: o.knots_v.clone().unwrap_or_else(|| crate::nurbs_basis::clamped_uniform(nv, dv, 0.0, 1.0)),
            cvs: grid.to_vec(),
            w: o.weights.clone(),
        };
        return Ok((clean(s)?, NetReport { through: false, deviation: None }));
    }
    let mut tv = vec![0.0; nv];
    for row in grid {
        for (j, t) in f::params(row, "chord").iter().enumerate() {
            tv[j] += t / nu as f64;
        }
    }
    tv[0] = 0.0;
    tv[nv - 1] = 1.0;
    for j in 1..nv {
        if !(tv[j] > tv[j - 1]) {
            return Err(Fail::with("nurbs.err.net_doubled_col", vec![("a", FailVar::Num(j as f64)), ("b", FailVar::Num((j + 1) as f64))]));
        }
    }
    let curves: Vec<Curve> =
        grid.iter().map(|row| f::interpolate(row, dv, "chord", Some(&tv), None, None).map_err(Fail::new)).collect::<Result<_, _>>()?;
    let r = loft(&curves, du, None, "chord", None, None).map_err(Fail::new)?;
    let surface = clean(crate::nurbs_surface::swap(&r.surface))?;
    let mut deviation = 0.0f64;
    for i in 0..nu {
        for j in 0..nv {
            deviation = deviation.max(v::dist(&crate::nurbs_surface::point(&surface, r.params[i], tv[j]), &grid[i][j]));
        }
    }
    Ok((surface, NetReport { through: true, deviation: Some(deviation) }))
}

/// What [`coons3`] reports besides the Coons report.
#[derive(Clone, Debug)]
pub struct Coons3 {
    pub coons: Coons,
    /// The point the degenerate edge sits at.
    pub corner: [f64; 3],
    /// The surface edge of each curve, in the order given.
    pub sides: [&'static str; 3],
}

/// `coons3(a, b, c, {tol})` (MW.1258): a triangle of curves as a four-sided patch with one side shrunk to the shared corner (a
/// degenerate edge v1). The first curve is the edge v0, the other two are u0 and u1.
pub fn coons3(a: &Curve, b: &Curve, c: &Curve, tol: f64) -> Result<Coons3, Fail> {
    use crate::nurbs_curve::ends_of;
    let ends = [ends_of(a), ends_of(b), ends_of(c)];
    let d = |p: [f64; 3], q: [f64; 3]| v::dist(&p, &q);
    let a_e = ends[0];
    let nearest = |p: [f64; 3], e: ([f64; 3], [f64; 3])| d(p, e.0).min(d(p, e.1));
    let swapped = nearest(a_e.0, ends[1]) + nearest(a_e.1, ends[2]) > nearest(a_e.0, ends[2]) + nearest(a_e.1, ends[1]);
    let (left, right) = if swapped { (c, b) } else { (b, c) };
    let far = |x: &Curve, from: [f64; 3]| {
        let e = ends_of(x);
        if d(e.0, from) < d(e.1, from) { e.1 } else { e.0 }
    };
    let pl = far(left, a_e.0);
    let pr = far(right, a_e.1);
    let size = d(a_e.0, a_e.1).max(d(pl, a_e.0)).max(1e-9);
    if d(pl, pr) > tol.max(1e-9 * size) * 1e3 {
        return Err(Fail::with("nurbs.err.corners3", vec![("gap", FailVar::Num(d(pl, pr)))]));
    }
    let apex = [(pl[0] + pr[0]) * 0.5, (pl[1] + pr[1]) * 0.5, (pl[2] + pr[2]) * 0.5];
    if d(apex, a_e.0) < 1e-9 * size || d(apex, a_e.1) < 1e-9 * size || d(a_e.0, a_e.1) < 1e-9 * size {
        return Err(Fail::with("nurbs.err.corners3", vec![("gap", FailVar::Num(0.0))]));
    }
    let point = Curve { deg: 1, knots: vec![0.0, 0.0, 1.0, 1.0], cvs: vec![apex, apex], w: None };
    let r = coons_f(a, &point, left, right, tol)?;
    Ok(Coons3 { coons: r, corner: apex, sides: if swapped { ["v0", "u1", "u0"] } else { ["v0", "u0", "u1"] } })
}

fn room_for(s: &Surface, dir: char, o0: usize, o1: usize) -> Result<Surface, Fail> {
    use crate::nurbs_surface as ns;
    let mut out = s.clone();
    let deg = |x: &Surface| if dir == 'u' { x.deg_u } else { x.deg_v };
    let n = |x: &Surface| if dir == 'u' { x.cvs.len() } else { x.cvs[0].len() };
    if deg(&out) < 3 {
        out = ns::elevate(&out, dir, 3 - deg(&out)).map_err(Fail::new)?;
    }
    while n(&out) < o0 + o1 + 5 {
        let ks = distinct_knots(if dir == 'u' { &out.knots_u } else { &out.knots_v }, crate::nurbs_basis::KTOL);
        let (mut at, mut w) = (0.5, 0.0);
        for i in 0..ks.len().saturating_sub(1) {
            if ks[i + 1].0 - ks[i].0 > w + 1e-9 {
                w = ks[i + 1].0 - ks[i].0;
                at = (ks[i].0 + ks[i + 1].0) / 2.0;
            }
        }
        out = ns::insert_knot(&out, dir, at, 1).map_err(Fail::new)?;
    }
    Ok(out)
}

/// What [`crown`] reports.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CrownReport {
    pub crown: f64,
    pub height: f64,
    pub normal: Option<[f64; 3]>,
}

/// `crown(s, h, {order})` (MW.1258): lift the middle of a surface by `h` (mm) along its normal at the middle, its edges kept;
/// `order` = the continuity to keep on the edges [v0, v1, u0, u1] (0 the edge itself, 1 also its tangent plane, 2 also its curvature).
pub fn crown(s: &Surface, h: f64, order: [i64; 4]) -> Result<(Surface, CrownReport), Fail> {
    use crate::nurbs_surface as ns;
    if !h.is_finite() {
        return Err(Fail::new("nurbs.err.crown"));
    }
    if h == 0.0 {
        return Ok((s.clone(), CrownReport { crown: 0.0, height: 0.0, normal: None }));
    }
    let o: Vec<usize> = order.iter().map(|x| (*x).clamp(0, 2) as usize).collect();
    let mut w = ns::reparam(s, (0.0, 1.0), (0.0, 1.0));
    w = room_for(&w, 'u', o[2], o[3])?;
    w = room_for(&w, 'v', o[0], o[1])?;
    let mut nn = ns::normal(&w, 0.5, 0.5);
    if !(v::len(&nn) > 0.5) {
        return Err(Fail::new("nurbs.err.crown"));
    }
    let up = if nn[2].abs() > 1e-6 {
        nn[2]
    } else if nn[1].abs() > 1e-6 {
        nn[1]
    } else {
        nn[0]
    };
    if up < 0.0 {
        nn = [-nn[0], -nn[1], -nn[2]];
    }
    let (nu, nv) = (w.cvs.len(), w.cvs[0].len());
    let greville = |u: &[f64], p: usize, i: usize| (1..=p).map(|k| u[i + k]).sum::<f64>() / p as f64;
    let bump = |u: &[f64], p: usize, n: usize, o0: usize, o1: usize| -> Vec<f64> {
        (0..n)
            .map(|i| {
                if i <= o0 || i + 1 + o1 >= n {
                    return 0.0;
                }
                let t = greville(u, p, i);
                t.powi(o0 as i32 + 1) * (1.0 - t).powi(o1 as i32 + 1)
            })
            .collect()
    };
    let bu = bump(&w.knots_u, w.deg_u, nu, o[2], o[3]);
    let bv = bump(&w.knots_v, w.deg_v, nv, o[0], o[1]);
    let moved = |amount: f64| -> Surface {
        let mut m = w.clone();
        m.cvs = w
            .cvs
            .iter()
            .enumerate()
            .map(|(i, row)| {
                row.iter()
                    .enumerate()
                    .map(|(j, p)| {
                        if bu[i] * bv[j] == 0.0 {
                            *p
                        } else {
                            let k = amount * bu[i] * bv[j];
                            [p[0] + nn[0] * k, p[1] + nn[1] * k, p[2] + nn[2] * k]
                        }
                    })
                    .collect()
            })
            .collect();
        m
    };
    let before = ns::point(&w, 0.5, 0.5);
    let d1 = ns::point(&moved(1.0), 0.5, 0.5);
    let unit = (0..3).map(|k| (d1[k] - before[k]) * nn[k]).sum::<f64>();
    if !(unit > 1e-12) {
        return Err(Fail::new("nurbs.err.crown"));
    }
    let surface = moved(h / unit);
    let a = ns::point(&surface, 0.5, 0.5);
    let height = (0..3).map(|k| (a[k] - before[k]) * nn[k]).sum::<f64>();
    Ok((surface, CrownReport { crown: h, height, normal: Some(nn) }))
}

const MEASURE_PER_SPAN: usize = 12;

/// `surfaceDistance(a, b)`: the greatest distance between two surfaces at equal parameters over [0, 1]^2: a grid with 12 points
/// in each span of the union of both knot vectors, then the best few points are climbed locally. A sampled measure, not a proof.
/// → (max, [nu, nv])
pub fn surface_distance(a: &Surface, b: &Surface) -> (f64, [usize; 2]) {
    use crate::nurbs_surface as ns;
    let lines = |x: &[f64], y: &[f64]| -> Vec<f64> {
        let mut set: Vec<f64> = x.iter().chain(y.iter()).map(|k| (k * 1e12).round() / 1e12).filter(|k| *k >= 0.0 && *k <= 1.0).collect();
        set.sort_by(|p, q| p.partial_cmp(q).unwrap_or(core::cmp::Ordering::Equal));
        set.dedup();
        let mut out = Vec::new();
        for i in 0..set.len().saturating_sub(1) {
            for k in 0..MEASURE_PER_SPAN {
                out.push(set[i] + (set[i + 1] - set[i]) * k as f64 / MEASURE_PER_SPAN as f64);
            }
        }
        out.push(1.0);
        out
    };
    let us = lines(&a.knots_u, &b.knots_u);
    let vs = lines(&a.knots_v, &b.knots_v);
    let d = |u: f64, vv: f64| v::dist(&ns::point(a, u, vv), &ns::point(b, u, vv));
    let mut max = 0.0f64;
    let mut best: Vec<(f64, usize, usize)> = Vec::new();
    for i in 0..us.len() {
        for j in 0..vs.len() {
            let x = d(us[i], vs[j]);
            if x > max {
                max = x;
            }
            if best.len() < 6 || x > best[best.len() - 1].0 {
                best.push((x, i, j));
                best.sort_by(|p, q| q.0.partial_cmp(&p.0).unwrap_or(core::cmp::Ordering::Equal));
                if best.len() > 6 {
                    best.pop();
                }
            }
        }
    }
    for (x0, i, j) in best {
        let (mut u, mut vv, mut f) = (us[i], vs[j], x0);
        let step = |xs: &[f64], k: usize| {
            let h = (xs[(k + 1).min(xs.len() - 1)] - xs[k.saturating_sub(1)]) / 2.0;
            if h == 0.0 { 0.01 } else { h }
        };
        let (mut hu, mut hv) = (step(&us, i), step(&vs, j));
        let mut it = 0;
        while it < 40 && hu.max(hv) > 1e-9 {
            let mut moved = false;
            for (du, dv) in [(hu, 0.0), (-hu, 0.0), (0.0, hv), (0.0, -hv), (hu, hv), (-hu, -hv), (hu, -hv), (-hu, hv)] {
                let uu = (u + du).clamp(0.0, 1.0);
                let v2 = (vv + dv).clamp(0.0, 1.0);
                let g = d(uu, v2);
                if g > f {
                    f = g;
                    u = uu;
                    vv = v2;
                    moved = true;
                }
            }
            if !moved {
                hu /= 2.0;
                hv /= 2.0;
            }
            it += 1;
        }
        if f > max {
            max = f;
        }
    }
    (max, [us.len(), vs.len()])
}

// ------------------------------------------------------------------------------------------------ 0.17: extendStraight

/// What [`extend_straight`] reports (`report`): the strip's edge `v0` is on the edge.
#[derive(Clone, Debug)]
pub struct StraightReport {
    pub angle: f64,
    pub length_start: f64,
    pub length_end: f64,
    pub vary: String,
    pub fit_error: f64,
    pub tol: f64,
    pub gap: f64,
    pub meet_angle: f64,
    /// `none`, `G0` or `G1`.
    pub cls: &'static str,
    pub reversed: bool,
}

/// The options of [`extend_straight`] (`{ length, lengthEnd, vary, angle, tol }`).
#[derive(Clone, Debug)]
pub struct StraightOpts {
    pub length: f64,
    /// `None`: the same as `length`.
    pub length_end: Option<f64>,
    /// `linear` or `smooth`.
    pub vary: String,
    pub angle: f64,
    pub tol: f64,
}
impl Default for StraightOpts {
    fn default() -> Self {
        StraightOpts { length: f64::NAN, length_end: None, vary: "linear".into(), angle: 0.0, tol: 0.01 }
    }
}

type P3 = [f64; 3];
fn p_add(a: P3, b: P3) -> P3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn p_sub(a: P3, b: P3) -> P3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn p_mul(a: P3, t: f64) -> P3 {
    [a[0] * t, a[1] * t, a[2] * t]
}
fn p_dot(a: P3, b: P3) -> f64 {
    let mut t = 0.0;
    t += a[0] * b[0];
    t += a[1] * b[1];
    t += a[2] * b[2];
    t
}
fn p_len(a: P3) -> f64 {
    p_dot(a, a).sqrt()
}
fn p_norm(a: P3) -> P3 {
    let l = p_len(a);
    if l > 1e-300 { p_mul(a, 1.0 / l) } else { [0.0; 3] }
}
fn p_dist(a: P3, b: P3) -> f64 {
    p_len(p_sub(a, b))
}

/// The curve on `c`'s knots and weights whose points are nearest `target(t)`, ends exact: (far curve, greatest error).
fn far_curve(c: &Curve, target: &dyn Fn(f64) -> Result<P3, &'static str>) -> Result<(Curve, f64), &'static str> {
    let p = c.deg;
    let u = &c.knots;
    let n = c.cvs.len();
    let w: Vec<f64> = c.w.clone().unwrap_or_else(|| vec![1.0; n]);
    let ks = distinct_knots(u, crate::nurbs_basis::KTOL);
    let per = (2 * p + 2).max(8);
    let mut ts: Vec<f64> = Vec::new();
    for i in 0..ks.len().saturating_sub(1) {
        for k in 0..per {
            ts.push(ks[i].0 + (ks[i + 1].0 - ks[i].0) * k as f64 / per as f64);
        }
    }
    ts.push(1.0);
    let basis = |t: f64| -> Vec<f64> {
        let k = crate::nurbs_basis::find_span(n - 1, p, t, u);
        let nb = crate::nurbs_basis::basis_funs(k, t, p, u);
        let mut row = vec![0.0; n];
        let mut sum = 0.0;
        for a in 0..=p {
            let i = (k + a).wrapping_sub(p);
            if let (Some(r), Some(wi)) = (row.get_mut(i), w.get(i)) {
                *r = nb.get(a).copied().unwrap_or(0.0) * wi;
                sum += *r;
            }
        }
        row.iter().map(|x| x / sum).collect()
    };
    let first = target(0.0)?;
    let last = target(1.0)?;
    let mut cvs: Vec<P3> = (0..n)
        .map(|i| {
            if i == 0 {
                first
            } else if i == n - 1 {
                last
            } else {
                [0.0; 3]
            }
        })
        .collect();
    let m = n.saturating_sub(2);
    if m > 0 {
        let mut a: Vec<Vec<f64>> = vec![vec![0.0; m]; m];
        let mut r: Vec<Vec<f64>> = vec![vec![0.0; 3]; m];
        for &t in &ts {
            let row = basis(t);
            let q = p_sub(target(t)?, p_add(p_mul(first, row[0]), p_mul(last, row[n - 1])));
            for aa in 0..m {
                if row[aa + 1] == 0.0 {
                    continue;
                }
                for b in 0..m {
                    a[aa][b] += row[aa + 1] * row[b + 1];
                }
                for d in 0..3 {
                    r[aa][d] += row[aa + 1] * q[d];
                }
            }
        }
        let x = v::solve(&a, &r).ok_or("nurbs.err.fit_singular")?;
        for (i, xi) in x.iter().enumerate() {
            cvs[i + 1] = [xi[0], xi[1], xi[2]];
        }
    }
    let far = Curve { deg: p, knots: u.clone(), cvs, w: c.w.clone() };
    let mut error = 0.0_f64;
    for i in 0..ts.len().saturating_sub(1) {
        for t in [ts[i], (ts[i] + ts[i + 1]) / 2.0] {
            error = js_max(error, p_dist(crate::nurbs_curve::point(&far, t), target(t)?));
        }
    }
    Ok((far, error))
}

fn js_max(a: f64, b: f64) -> f64 {
    crate::js::max(a, b)
}

/// `extendStraight(s, edge, { length, lengthEnd, vary, angle, tol })` (MW.1368): a new surface that leaves `edge` of `s` straight,
/// tangent to it (angle 0) or tilted by `angle` degrees about the edge towards the front of the surface. `length` (mm) at the start
/// of the edge; `lengthEnd` at its end, changing evenly (`linear`) or eased (`smooth`, 3f^2 - 2f^3) with the distance f along the edge.
/// The strip is the ruled surface from the edge curve to a far curve fitted to P + L*D within `tol` (on the edge curve's own knots
/// and weights, more knots when needed), its front on the same side as the first surface.
pub fn extend_straight(s: &Surface, edge: &str, o: &StraightOpts) -> Result<(Surface, StraightReport), &'static str> {
    use crate::nurbs_surface as sf;
    let l0 = o.length;
    let l1 = o.length_end.unwrap_or(l0);
    let deg = o.angle;
    let want = o.tol;
    if !(l0 > 0.0 && l1 > 0.0 && l0.is_finite() && l1.is_finite()) {
        return Err("nurbs.err.length");
    }
    if !(deg >= -90.0 && deg <= 90.0) {
        return Err("nurbs.err.extend_angle");
    }
    if !["linear", "smooth"].contains(&o.vary.as_str()) || !(want > 0.0) {
        return Err("nurbs.err.extend_opt");
    }
    let e = sf::edge_params(s, edge)?;
    let mut c = reparam(&sf::edge_curve(s, edge)?, 0.0, 1.0);
    let size = sf::size(s);
    let len = crate::nurbs_curve::arc_length(&c, None, None);
    if !(len > 1e-7 * size) {
        return Err("nurbs.err.extend_pole");
    }
    use crate::jsmath::JsMath;
    let th = deg * core::f64::consts::PI / 180.0;
    let (cos, sin) = (th.jcos(), th.jsin());
    let along = e.dir == 'u';
    struct Raw {
        uv: (f64, f64),
        p: P3,
        dc: P3,
        t: P3,
    }
    let raw = |t: f64| -> Result<Raw, &'static str> {
        let uv = sf::edge_uv(s, edge, e.a + (e.b - e.a) * t)?;
        let d = sf::derivs(s, uv.0, uv.1, 1);
        let g = |i: usize, j: usize| d.get(i).and_then(|r| r.get(j)).copied().unwrap_or([0.0; 3]);
        let dc = p_mul(if along { g(1, 0) } else { g(0, 1) }, -(e.inward as f64));
        let tt = if along { g(0, 1) } else { g(1, 0) };
        Ok(Raw { uv, p: g(0, 0), dc, t: tt })
    };
    let span = |d: (f64, f64)| d.1 - d.0;
    let tiny = 1e-9 * size / js_max(span(sf::domain_u(s)), span(sf::domain_v(s)));
    struct Fr {
        p: P3,
        t: P3,
        d: P3,
        n: P3,
    }
    let frame = |t: f64| -> Result<Fr, &'static str> {
        let mut f = raw(t)?;
        // one point where the net pinches (a corner beside a collapsed edge): read the direction just inside the edge
        for h in [1e-7, 1e-5, 1e-3] {
            if p_len(f.dc) > tiny && p_len(f.t) > tiny {
                break;
            }
            let g = raw(if t < 0.5 { t + h } else { t - h })?;
            f = Raw { p: f.p, ..g };
        }
        if !(p_len(f.dc) > tiny) {
            return Err("nurbs.err.extend_flat");
        }
        if !(p_len(f.t) > tiny) {
            return Err("nurbs.err.extend_pole");
        }
        Ok(Fr { p: f.p, t: p_norm(f.t), d: p_norm(f.dc), n: sf::normal(s, f.uv.0, f.uv.1) })
    };
    // D turned about T towards N: the part along the edge is kept, the part across it turns
    let turned = |f: &Fr| -> Result<P3, &'static str> {
        if th == 0.0 {
            return Ok(f.d);
        }
        let par = p_mul(f.t, p_dot(f.d, f.t));
        let perp = p_sub(f.d, par);
        let r = p_len(perp);
        if !(r > 1e-9) {
            return Err("nurbs.err.extend_flat");
        }
        Ok(p_add(par, p_add(p_mul(perp, cos), p_mul(f.n, r * sin))))
    };
    let cache: std::cell::RefCell<std::collections::HashMap<u64, P3>> = std::cell::RefCell::new(std::collections::HashMap::new());
    let goal = crate::js::min(want, 5e-4 * crate::js::min(l0, l1));
    const MAX: usize = 200;
    let mut best: Option<(Curve, Curve, f64)> = None;
    loop {
        let cc = c.clone();
        // how far along the edge (0..1 of its arc length) parameter t is
        let fraction = |t: f64| -> f64 {
            if t <= 0.0 {
                0.0
            } else if t >= 1.0 {
                1.0
            } else if (l1 - l0).abs() == 0.0 {
                t
            } else {
                crate::nurbs_curve::arc_length(&cc, Some(0.0), Some(t)) / len
            }
        };
        let length_at = |t: f64| -> f64 {
            if l1 == l0 {
                return l0;
            }
            let mut f = fraction(t);
            if o.vary == "smooth" {
                f = f * f * (3.0 - 2.0 * f);
            }
            l0 + (l1 - l0) * f
        };
        let target = |t: f64| -> Result<P3, &'static str> {
            if let Some(q) = cache.borrow().get(&t.to_bits()) {
                return Ok(*q);
            }
            let f = frame(t)?;
            let q = p_add(f.p, p_mul(turned(&f)?, length_at(t)));
            cache.borrow_mut().insert(t.to_bits(), q);
            Ok(q)
        };
        let (far, error) = far_curve(&c, &target)?;
        if best.as_ref().is_none_or(|b| error < b.2) {
            best = Some((c.clone(), far, error));
        }
        if error <= goal {
            break;
        }
        if c.deg < 3 {
            c = elevate(&c, 3 - c.deg)?;
            continue;
        }
        let ks = distinct_knots(&c.knots, crate::nurbs_basis::KTOL);
        if c.cvs.len() + ks.len() - 1 > MAX {
            break;
        }
        let mids: Vec<f64> = (0..ks.len() - 1).map(|i| (ks[i].0 + ks[i + 1].0) / 2.0).collect();
        c = crate::nurbs_curve::refine(&c, &mids)?;
    }
    let (best_edge, best_far, best_err) = best.ok_or("nurbs.err.extend_flat")?;
    let mut surface = ruled(&best_edge, &best_far)?;
    // the strip's normal is T x D (before any turn): point it the same way as the first surface's
    let mut side = 0.0;
    for t in [0.5, 0.25, 0.75, 0.1, 0.9] {
        let f = frame(t)?;
        side = p_dot(crate::nurbs_vec::cross(f.t, f.d), f.n);
        if side.abs() > 1e-6 {
            break;
        }
    }
    let reversed = side < 0.0;
    if reversed {
        surface = sf::reverse(&surface, 'u')?;
    }
    let m = crate::nurbs_continuity::surface_edge(s, edge, &surface, "v0", 33, &crate::nurbs_continuity::TOL)?;
    let cls = if !(m.gap <= m.tol.g0) {
        "none"
    } else if m.angle <= m.tol.g1 {
        "G1"
    } else {
        "G0"
    };
    Ok((
        surface,
        StraightReport {
            angle: deg,
            length_start: l0,
            length_end: l1,
            vary: o.vary.clone(),
            fit_error: best_err,
            tol: want,
            gap: m.gap,
            meet_angle: m.angle,
            cls,
            reversed,
        },
    ))
}
