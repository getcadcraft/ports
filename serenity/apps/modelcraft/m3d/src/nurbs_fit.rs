//! nurbs/fit.js — cc-nurbs (0.8 SU.747b): curves through or near points (Piegl & Tiller § 9.2 chords/averaging/A9.1 and
//! § 9.4.1 least squares with the ends fixed). This first part ports params, averagedKnots, interpolate, fitFixedKnots,
//! approximate, deviation and rebuild; interpolateMany, fitSurfaceGrid/To, fitTo, rebuildToTolerance and
//! curveFromPolyline are open.

use crate::js;
use crate::nurbs_basis::{basis_funs, clamped_uniform, ders_basis_funs, find_span};
use crate::nurbs_curve::{Curve, clean_curve};
use crate::nurbs_vec as v;

/// `params(Q, kind)`: parameters by chord length ('chord'), centripetal (sqrt length) or 'uniform', 0…1.
pub fn params(q: &[[f64; 3]], kind: &str) -> Vec<f64> {
    let n = q.len();
    if n < 2 {
        return vec![0.0];
    }
    let mut d = vec![0.0];
    for i in 1..n {
        let l = v::dist(&q[i], &q[i - 1]);
        let step = if kind == "uniform" {
            1.0
        } else if kind == "centripetal" {
            l.sqrt()
        } else {
            l
        };
        d.push(d[i - 1] + step);
    }
    let total = d[n - 1];
    if !(total > 0.0) {
        return (0..n).map(|i| i as f64 / (n - 1) as f64).collect();
    }
    d.iter().map(|x| x / total).collect()
}

/// `averagedKnots(t, p, count)`: clamped knots for `count` control points from the parameters (eq. 9.8 / A9.1).
pub fn averaged_knots(t: &[f64], p: usize, count: usize) -> Vec<f64> {
    let mut u = vec![0.0; p + 1];
    let inner = count.saturating_sub(p + 1);
    if t.len() == count {
        for j in 1..=inner {
            let mut s = 0.0;
            for i in j..j + p {
                s += t.get(i).copied().unwrap_or(0.0);
            }
            u.push(s / p as f64);
        }
    } else {
        let d = t.len() as f64 / (count - p) as f64;
        for j in 1..=inner {
            let fi = (j as f64 * d).floor();
            let i = fi as usize;
            let a = j as f64 * d - fi;
            let lo = t.get(i.saturating_sub(1)).copied().unwrap_or(0.0);
            let hi = t.get(i).copied().unwrap_or(0.0);
            u.push((1.0 - a) * lo + a * hi);
        }
    }
    u.extend(vec![1.0; p + 1]);
    u
}

fn row_at(p: usize, u: &[f64], n: usize, x: f64, der: usize) -> Vec<f64> {
    let mut row = vec![0.0; n + 1];
    let k = find_span(n, p, x, u);
    let nb = if der > 0 { ders_basis_funs(k, x, p, der, u).get(der).cloned().unwrap_or_default() } else { basis_funs(k, x, p, u) };
    for j in 0..=p {
        if let Some(r) = row.get_mut(k - p + j) {
            *r = nb.get(j).copied().unwrap_or(0.0);
        }
    }
    row
}

/// `interpolate(Q, p, {kind, params, d0, d1})`: a curve through every point (end derivatives add one row each).
pub fn interpolate(
    q: &[[f64; 3]],
    p: usize,
    kind: &str,
    params_in: Option<&[f64]>,
    d0: Option<[f64; 3]>,
    d1: Option<[f64; 3]>,
) -> Result<Curve, &'static str> {
    let m = q.len();
    if m < 2 {
        return Err("nurbs.err.cv_count");
    }
    let t: Vec<f64> = match params_in {
        Some(t) => t.to_vec(),
        None => params(q, kind),
    };
    let count = m + usize::from(d0.is_some()) + usize::from(d1.is_some());
    let deg = p.min(count - 1);
    let mut tk: Vec<f64> = Vec::new();
    if d0.is_some() {
        tk.push(t[0]);
    }
    tk.extend_from_slice(&t);
    if d1.is_some() {
        tk.push(t[m - 1]);
    }
    let u = averaged_knots(&tk, deg, count);
    let n = count - 1;
    let mut a: Vec<Vec<f64>> = Vec::new();
    let mut b: Vec<Vec<f64>> = Vec::new();
    for (i, pt) in q.iter().enumerate() {
        a.push(row_at(deg, &u, n, t[i], 0));
        b.push(vec![pt[0], pt[1], pt[2]]);
        if i == 0
            && let Some(d) = d0
        {
            a.push(row_at(deg, &u, n, t[0], 1));
            b.push(vec![d[0], d[1], d[2]]);
        }
        if i == m - 1
            && let Some(d) = d1
        {
            a.push(row_at(deg, &u, n, t[m - 1], 1));
            b.push(vec![d[0], d[1], d[2]]);
        }
    }
    let pmat = v::solve(&a, &b).ok_or("nurbs.err.fit_singular")?;
    let cvs: Vec<[f64; 3]> = pmat.iter().map(|r| [r[0], r[1], r.get(2).copied().unwrap_or(0.0)]).collect();
    clean_curve(deg as i64, &u, &cvs, None, crate::nurbs_curve::MAX_CVS, crate::nurbs_curve::MAX_DEG)
}

/// `fitFixedKnots(Q, t, p, U, {fixEnds})`: least squares with the given knots (ends fixed by default).
pub fn fit_fixed_knots(q: &[[f64; 3]], t: &[f64], p: usize, u: &[f64], fix_ends: bool) -> Result<Curve, &'static str> {
    let n = u.len() as i64 - p as i64 - 2;
    if n < 0 {
        return Err("nurbs.err.fit_singular");
    }
    let n = n as usize;
    let m = q.len().saturating_sub(1);
    let mut pts: Vec<Option<[f64; 3]>> = vec![None; n + 1];
    if fix_ends {
        pts[0] = Some(q[0]);
        pts[n] = Some(q[m]);
    }
    let lo = if fix_ends { 1 } else { 0 };
    let hi = if fix_ends { n.saturating_sub(1) } else { n };
    let k = hi as i64 - lo as i64 + 1;
    if k <= 0 {
        let cvs: Vec<[f64; 3]> = (0..=n).map(|i| pts[i].unwrap_or_else(|| q[(i * m / n.max(1)).min(m)])).collect();
        return clean_curve(p as i64, u, &cvs, None, crate::nurbs_curve::MAX_CVS, crate::nurbs_curve::MAX_DEG);
    }
    let k = k as usize;
    let mut ntn = vec![vec![0.0_f64; k]; k];
    let mut ntr = vec![[0.0_f64; 3]; k];
    for i in 0..=m {
        if fix_ends && (i == 0 || i == m) {
            continue;
        }
        let row = row_at(p, u, n, t[i], 0);
        let mut r = q[i];
        if fix_ends {
            let p0 = pts[0].unwrap_or([0.0; 3]);
            let pn = pts[n].unwrap_or([0.0; 3]);
            let c0 = row[0];
            let cn = row[n];
            r = [r[0] - p0[0] * c0 - pn[0] * cn, r[1] - p0[1] * c0 - pn[1] * cn, r[2] - p0[2] * c0 - pn[2] * cn];
        }
        for a in lo..=hi {
            let ra = row[a];
            if ra == 0.0 {
                continue;
            }
            for b in lo..=hi {
                let rb = row[b];
                if rb != 0.0 {
                    ntn[a - lo][b - lo] += ra * rb;
                }
            }
            for d in 0..3 {
                ntr[a - lo][d] += ra * r[d];
            }
        }
    }
    for a in 0..k {
        if ntn[a][a] < 1e-12 {
            ntn[a][a] += 2e-6;
            if a > 0 {
                ntn[a][a - 1] -= 1e-6;
            }
            if a + 1 < k {
                ntn[a][a + 1] -= 1e-6;
            }
        }
    }
    let ntrv: Vec<Vec<f64>> = ntr.iter().map(|r| r.to_vec()).collect();
    let x = v::solve(&ntn, &ntrv).ok_or("nurbs.err.fit_singular")?;
    for a in lo..=hi {
        let r = &x[a - lo];
        pts[a] = Some([r[0], r[1], r.get(2).copied().unwrap_or(0.0)]);
    }
    let cvs: Vec<[f64; 3]> = (0..=n).map(|i| pts[i].unwrap_or_else(|| q[(i * m / n.max(1)).min(m)])).collect();
    clean_curve(p as i64, u, &cvs, None, crate::nurbs_curve::MAX_CVS, crate::nurbs_curve::MAX_DEG)
}

/// `approximate(Q, p, count, {kind, params, knots})`: least squares with `count` control points, ends on the ends.
pub fn approximate(
    q: &[[f64; 3]],
    p: usize,
    count: usize,
    kind: &str,
    params_in: Option<&[f64]>,
    knots: Option<&[f64]>,
) -> Result<Curve, &'static str> {
    if count > q.len() {
        return Err("nurbs.err.cv_count");
    }
    let deg = p.min(count.saturating_sub(1));
    let t: Vec<f64> = match params_in {
        Some(t) => t.to_vec(),
        None => params(q, kind),
    };
    let u = match knots {
        Some(u) => u.to_vec(),
        None => averaged_knots(&t, deg, count),
    };
    fit_fixed_knots(q, &t, deg, &u, true)
}

pub struct FitDeviation {
    pub max: f64,
    pub mean: f64,
    pub at: usize,
}

/// `deviation(c, Q)`: closest-point distance of each point to the curve.
pub fn deviation(c: &Curve, q: &[[f64; 3]]) -> FitDeviation {
    let mut max = 0.0;
    let mut sum = 0.0;
    let mut at = 0;
    for (i, pt) in q.iter().enumerate() {
        let d = crate::nurbs_curve::closest_param(c, *pt, None).2;
        sum += d;
        if d > max {
            max = d;
            at = i;
        }
    }
    FitDeviation { max, mean: if q.is_empty() { 0.0 } else { sum / q.len() as f64 }, at }
}

/// `rebuild(c, count, p, {samples})`: the same shape sampled and least-squares fitted on clamped uniform knots.
pub fn rebuild(c: &Curve, count: usize, p: usize, samples: Option<usize>) -> Result<(Curve, FitDeviation), &'static str> {
    let (a, b) = crate::nurbs_curve::domain(c);
    let s = samples.unwrap_or(0).max(count * 4).max(32);
    let mut q = Vec::new();
    let mut t = Vec::new();
    for i in 0..=s {
        let u = a + (b - a) * i as f64 / s as f64;
        q.push(crate::nurbs_curve::point(c, u));
        t.push(i as f64 / s as f64);
    }
    let deg = p.min(count.saturating_sub(1));
    let knots = clamped_uniform(count, deg, 0.0, 1.0);
    let out = approximate(&q, deg, count, "chord", Some(&t), Some(&knots))?;
    let mut mm = Vec::with_capacity(s);
    for i in 0..s {
        mm.push(crate::nurbs_curve::point(c, a + (b - a) * (i as f64 + 0.5) / s as f64));
    }
    let dev = deviation(&out, &mm);
    Ok((out, dev))
}

/// `interpolateMany(lists, t, p, {d0, d1})`: one interpolation matrix for many homogeneous point lists (the columns
/// of a net); `rows[k]` are list k's control points.
pub struct InterpMany {
    pub deg: usize,
    pub knots: Vec<f64>,
    pub rows: Vec<Vec<[f64; 4]>>,
}

/// The options of [`interpolate_many_opts`]: derivative rows (one homogeneous row per list) at the ends (`d0`, `d1`; `dd0`, `dd1`
/// the second derivatives where the first is also given, MW.1662) and at inner points (`di`, MW.1775: index of the point and a
/// first-derivative row per list, ascending by index).
#[derive(Clone, Copy, Default)]
pub struct ManyOpts<'a> {
    pub d0: Option<&'a [[f64; 4]]>,
    pub d1: Option<&'a [[f64; 4]]>,
    pub dd0: Option<&'a [[f64; 4]]>,
    pub dd1: Option<&'a [[f64; 4]]>,
    pub di: Option<&'a [(usize, Vec<[f64; 4]>)]>,
}

pub fn interpolate_many(
    lists: &[Vec<[f64; 4]>],
    t: &[f64],
    p: usize,
    d0: Option<&[[f64; 4]]>,
    d1: Option<&[[f64; 4]]>,
) -> Result<InterpMany, &'static str> {
    interpolate_many_opts(lists, t, p, &ManyOpts { d0, d1, ..ManyOpts::default() })
}

fn flat_rows(rows: &[[f64; 4]]) -> Vec<f64> {
    rows.iter().flat_map(|q| q.iter().copied()).collect()
}

/// `interpolateMany(lists, t, p, { d0, d1, dd0, dd1, di })` (0.17).
pub fn interpolate_many_opts(lists: &[Vec<[f64; 4]>], t: &[f64], p: usize, o: &ManyOpts) -> Result<InterpMany, &'static str> {
    let m = t.len();
    if lists.is_empty() || m == 0 {
        return Err("nurbs.err.cv_count");
    }
    if let Some(di) = o.di.filter(|d| !d.is_empty()) {
        let base = interpolate_many_opts(lists, t, p, &ManyOpts { di: None, ..*o })?;
        let at: Vec<usize> = di.iter().map(|e| e.0).filter(|&i| i > 0 && i + 1 < t.len()).collect();
        return with_derivatives(lists, t, &base, &at, di, false);
    }
    let e0 = usize::from(o.d0.is_some()) + usize::from(o.d0.is_some() && o.dd0.is_some());
    let e1 = usize::from(o.d1.is_some()) + usize::from(o.d1.is_some() && o.dd1.is_some());
    let count = m + e0 + e1;
    let deg = p.min(count.saturating_sub(1));
    let mut tk: Vec<f64> = Vec::new();
    tk.extend(std::iter::repeat_n(t[0], e0));
    tk.extend_from_slice(t);
    tk.extend(std::iter::repeat_n(t[m - 1], e1));
    let u = averaged_knots(&tk, deg, count);
    let n = count - 1;
    let mut a: Vec<Vec<f64>> = Vec::new();
    let mut b: Vec<Vec<f64>> = Vec::new();
    for i in 0..m {
        a.push(row_at(deg, &u, n, t[i], 0));
        let mut row = Vec::new();
        for l in lists {
            row.extend_from_slice(l.get(i).ok_or("nurbs.err.cv_count")?);
        }
        b.push(row);
        if i == 0
            && let Some(d) = o.d0
        {
            a.push(row_at(deg, &u, n, t[0], 1));
            b.push(flat_rows(d));
            if let Some(dd) = o.dd0 {
                a.push(row_at(deg, &u, n, t[0], 2));
                b.push(flat_rows(dd));
            }
        }
        if i == m - 1
            && let Some(d) = o.d1
        {
            a.push(row_at(deg, &u, n, t[m - 1], 1));
            b.push(flat_rows(d));
            if let Some(dd) = o.dd1 {
                a.push(row_at(deg, &u, n, t[m - 1], 2));
                b.push(flat_rows(dd));
            }
        }
    }
    let x = v::solve(&a, &b).ok_or("nurbs.err.fit_singular")?;
    Ok(InterpMany { deg, knots: u, rows: split_rows(&x, lists.len()) })
}

fn split_rows(x: &[Vec<f64>], lists: usize) -> Vec<Vec<[f64; 4]>> {
    (0..lists)
        .map(|k| {
            x.iter()
                .map(|r| {
                    let b = k * 4;
                    let g = |i: usize| r.get(b + i).copied().unwrap_or(0.0);
                    [g(0), g(1), g(2), g(3)]
                })
                .collect()
        })
        .collect()
}

/// `interpolateClosed(lists, t, p, { di })` (MW.1662): a closed (periodic) spline of odd degree through every point of every list,
/// smooth (C of degree - 1) where it closes. `t` = one parameter per point and the one at which the first point comes round again.
/// The periodic control points are solved for, then the same curve is written with a clamped knot vector.
pub fn interpolate_closed(
    lists: &[Vec<[f64; 4]>],
    t: &[f64],
    p: usize,
    di: Option<&[(usize, Vec<[f64; 4]>)]>,
) -> Result<InterpMany, &'static str> {
    if let Some(di) = di.filter(|d| !d.is_empty()) {
        let base = interpolate_closed(lists, t, 3, None)?;
        let at: Vec<usize> = di.iter().map(|e| e.0).filter(|&i| i + 1 < t.len()).collect();
        return with_derivatives(lists, t, &base, &at, di, true);
    }
    if t.len() < 4 || lists.is_empty() {
        return Err("nurbs.err.cv_count");
    }
    let m = t.len() - 1;
    let tt = t[m] - t[0];
    if p == 0 {
        return Err("nurbs.err.degree");
    }
    let deg = if p % 2 == 1 { p } else { p - 1 };
    let knot = |i: i64| -> f64 {
        let mi = m as i64;
        t[(((i % mi) + mi) % mi) as usize] + (i as f64 / mi as f64).floor() * tt
    };
    let e: Vec<f64> = (0..m + 2 * deg + 1).map(|i| knot(i as i64 - deg as i64)).collect();
    // the periodic curve has m + deg control points, the last deg repeating the first
    let fold = |u: f64| -> Vec<f64> {
        let span = find_span(m + deg - 1, deg, u, &e);
        let nb = basis_funs(span, u, deg, &e);
        let mut row = vec![0.0; m];
        for j in 0..=deg {
            if let Some(r) = row.get_mut((span + j).wrapping_sub(deg) % m) {
                *r += nb.get(j).copied().unwrap_or(0.0);
            }
        }
        row
    };
    let mut a: Vec<Vec<f64>> = Vec::new();
    let mut b: Vec<Vec<f64>> = Vec::new();
    for i in 0..m {
        a.push(fold(t[i]));
        let mut row = Vec::new();
        for l in lists {
            row.extend_from_slice(l.get(i).ok_or("nurbs.err.cv_count")?);
        }
        b.push(row);
    }
    let x = v::solve(&a, &b).ok_or("nurbs.err.fit_singular")?;
    let mut uk: Vec<f64> = Vec::new();
    uk.extend(std::iter::repeat_n(t[0], deg + 1));
    uk.extend_from_slice(&t[1..m]);
    uk.extend(std::iter::repeat_n(t[m], deg + 1));
    let count = m + deg;
    let mut c2: Vec<Vec<f64>> = Vec::new();
    let mut d: Vec<Vec<f64>> = Vec::new();
    for i in 0..count {
        let mut g = 0.0;
        for k in 1..=deg {
            g += uk[i + k];
        }
        g /= deg as f64;
        c2.push(row_at(deg, &uk, count - 1, g, 0));
        let f = fold(g);
        let w = x.first().map_or(0, |r| r.len());
        d.push((0..w).map(|c| f.iter().enumerate().fold(0.0, |s, (j, vv)| s + vv * x[j][c])).collect());
    }
    let y = v::solve(&c2, &d).ok_or("nurbs.err.fit_singular")?;
    Ok(InterpMany { deg, knots: uk, rows: split_rows(&y, lists.len()) })
}

/// `withDerivatives` (MW.1775): the spline `base` changed so that it has the given first derivative at some of its points: at
/// each such point the difference is added as delta * h * (y - 6y^3 + 8y^4 - 3y^5) over the interval to either neighbour (mirrored
/// before). It is nothing at the neighbours, with no slope and no second derivative there, so every point is still met, the curve
/// stays C2 and nothing beyond the neighbours moves. The result has degree 5 and is exact.
fn with_derivatives(
    lists: &[Vec<[f64; 4]>],
    t: &[f64],
    base: &InterpMany,
    at: &[usize],
    di: &[(usize, Vec<[f64; 4]>)],
    closed: bool,
) -> Result<InterpMany, &'static str> {
    if at.is_empty() {
        return Ok(InterpMany { deg: base.deg, knots: base.knots.clone(), rows: base.rows.clone() });
    }
    let m = if closed { t.len() - 1 } else { t.len() };
    let dd = 5usize;
    let width = lists.len() * 4;
    let n0 = base.rows.first().map_or(0, |r| r.len()).wrapping_sub(1);
    let p0: Vec<Vec<f64>> =
        (0..base.rows.first().map_or(0, |r| r.len())).map(|i| base.rows.iter().flat_map(|r| r[i].to_vec()).collect()).collect();
    let eval_base = |u: f64, der: usize| -> Vec<f64> {
        let row = row_at(base.deg, &base.knots, n0, u, der);
        (0..width).map(|c| row.iter().enumerate().fold(0.0, |s, (i, vv)| if *vv != 0.0 { s + vv * p0[i][c] } else { s })).collect()
    };
    struct Bump {
        from: f64,
        to: f64,
        delta: Vec<f64>,
        sign: f64,
    }
    let mut bumps: Vec<Bump> = Vec::new();
    for &i in at {
        let rows = &di.iter().find(|e| e.0 == i).ok_or("nurbs.err.cv_count")?.1;
        let want = flat_rows(rows);
        let have = eval_base(t[i], 1);
        let delta: Vec<f64> = want.iter().zip(&have).map(|(x, h)| x - h).collect();
        let next = if closed && i == m - 1 { m } else { i + 1 };
        let prev = if closed && i == 0 { m - 1 } else { i.wrapping_sub(1) };
        let (tn, tp) = (*t.get(next).ok_or("nurbs.err.cv_count")?, *t.get(prev).ok_or("nurbs.err.cv_count")?);
        bumps.push(Bump { from: t[i], to: tn, delta: delta.clone(), sign: 1.0 });
        bumps.push(Bump { from: if closed && i == 0 { t[m] } else { t[i] }, to: tp, delta, sign: -1.0 });
    }
    let lo = base.knots[0];
    let hi = base.knots[base.knots.len() - 1];
    let mut mult: Vec<(f64, usize)> = Vec::new();
    for &k in &base.knots {
        if k > lo && k < hi {
            match mult.iter_mut().find(|e| e.0 == k) {
                Some(e) => e.1 += 1,
                None => mult.push((k, 1)),
            }
        }
    }
    for e in mult.iter_mut() {
        e.1 = e.1 + dd - base.deg;
    }
    for b in &bumps {
        for k in [b.from, b.to] {
            if k > lo + 1e-12 && k < hi - 1e-12 {
                match mult.iter_mut().find(|h| (h.0 - k).abs() < 1e-12) {
                    Some(e) => e.1 = e.1.max(dd - 2),
                    None => mult.push((k, dd - 2)),
                }
            }
        }
    }
    let mut uk: Vec<f64> = vec![lo; dd + 1];
    let mut sorted = mult.clone();
    sorted.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    for (k, c) in sorted {
        for _ in 0..dd.min(c) {
            uk.push(k);
        }
    }
    uk.extend(std::iter::repeat_n(hi, dd + 1));
    let count = uk.len() - dd - 1;
    let mut a: Vec<Vec<f64>> = Vec::new();
    let mut b: Vec<Vec<f64>> = Vec::new();
    for g in 0..count {
        let mut u = 0.0;
        for k in 1..=dd {
            u += uk[g + k];
        }
        let u = js::min(hi, js::max(lo, u / dd as f64));
        a.push(row_at(dd, &uk, count - 1, u, 0));
        let mut value = eval_base(u, 0);
        for bp in &bumps {
            let h = (bp.to - bp.from).abs();
            let y = (u - bp.from) / (bp.to - bp.from);
            if y <= 0.0 || y >= 1.0 {
                continue;
            }
            let f = bp.sign * h * y * (1.0 + y * y * (-6.0 + y * (8.0 - 3.0 * y)));
            for c in 0..width {
                value[c] += f * bp.delta[c];
            }
        }
        b.push(value);
    }
    let x = v::solve(&a, &b).ok_or("nurbs.err.fit_singular")?;
    Ok(InterpMany { deg: dd, knots: uk, rows: split_rows(&x, lists.len()) })
}

fn lsq_many(lists: &[Vec<[f64; 4]>], t: &[f64], p: usize, u: &[f64]) -> Result<Vec<Vec<[f64; 4]>>, &'static str> {
    let n = u.len() as i64 - p as i64 - 2;
    if n < 0 {
        return Err("nurbs.err.fit_singular");
    }
    let n = n as usize;
    let m = t.len().saturating_sub(1);
    if n == 1 {
        // both ends fixed: the two control points are the first and last points
        return Ok(lists.iter().map(|l| vec![l[0], l[m]]).collect());
    }
    if n == m {
        let a: Vec<Vec<f64>> = t.iter().map(|&x| row_at(p, u, n, x, 0)).collect();
        let mut b: Vec<Vec<f64>> = Vec::new();
        for i in 0..t.len() {
            let mut row = Vec::new();
            for l in lists {
                row.extend_from_slice(&l[i]);
            }
            b.push(row);
        }
        let x = v::solve(&a, &b).ok_or("nurbs.err.fit_singular")?;
        return Ok((0..lists.len())
            .map(|k| {
                x.iter()
                    .map(|r| {
                        let b = k * 4;
                        [r[b], r[b + 1], r[b + 2], r[b + 3]]
                    })
                    .collect()
            })
            .collect());
    }
    let k = n.saturating_sub(1);
    let rows: Vec<Vec<f64>> = (1..m).map(|i| row_at(p, u, n, t[i], 0)).collect();
    let mut ntn = vec![vec![0.0_f64; k]; k];
    for a in 0..k {
        for b in 0..k {
            let mut s = 0.0;
            for r in &rows {
                s += r.get(a + 1).copied().unwrap_or(0.0) * r.get(b + 1).copied().unwrap_or(0.0);
            }
            ntn[a][b] = s;
        }
        if ntn[a][a] < 1e-12 {
            ntn[a][a] = 1e-12;
        }
    }
    let dim = 4;
    let mut rhs = vec![vec![0.0_f64; lists.len() * dim]; k];
    for (ii, r) in rows.iter().enumerate() {
        let i = ii + 1;
        for (li, l) in lists.iter().enumerate() {
            for d in 0..dim {
                let rv = l[i][d] - r.first().copied().unwrap_or(0.0) * l[0][d] - r.get(n).copied().unwrap_or(0.0) * l[m][d];
                for a in 0..k {
                    if let Some(&ra) = r.get(a + 1) {
                        rhs[a][li * dim + d] += ra * rv;
                    }
                }
            }
        }
    }
    let x = v::solve(&ntn, &rhs).ok_or("nurbs.err.fit_singular")?;
    Ok((0..lists.len())
        .map(|li| {
            let mut out = Vec::new();
            out.push(lists[li][0]);
            for r in &x {
                let b = li * dim;
                out.push([r[b], r[b + 1], r[b + 2], r[b + 3]]);
            }
            out.push(lists[li][m]);
            out
        })
        .collect())
}

/// `fitSurfaceGrid(Q, tu, tv, du, dv, Ku, Kv)`: tensor least squares over a grid of points (rows along v, then columns
/// along u), corners on the grid's corners.
pub fn fit_surface_grid(
    q: &[Vec<[f64; 3]>],
    tu: &[f64],
    tv: &[f64],
    du: usize,
    dv: usize,
    ku: &[f64],
    kv: &[f64],
) -> Result<crate::nurbs_surface::Surface, &'static str> {
    let lists_v: Vec<Vec<[f64; 4]>> = q.iter().map(|row| row.iter().map(|p| [p[0], p[1], p[2], 1.0]).collect()).collect();
    let rows_v = lsq_many(&lists_v, tv, dv, kv)?;
    let nvc = rows_v[0].len();
    let cols: Vec<Vec<[f64; 4]>> = (0..nvc).map(|j| rows_v.iter().map(|r| r[j]).collect()).collect();
    let cols_u = lsq_many(&cols, tu, du, ku)?;
    let nuc = cols_u[0].len();
    let cvs: Vec<Vec<[f64; 3]>> = (0..nuc)
        .map(|i| {
            (0..nvc)
                .map(|j| {
                    let p = cols_u[j][i];
                    [p[0], p[1], p[2]]
                })
                .collect()
        })
        .collect();
    Ok(crate::nurbs_surface::Surface { deg_u: du, deg_v: dv, knots_u: ku.to_vec(), knots_v: kv.to_vec(), cvs, w: None })
}

/// `fitSurfaceTo(f, du, dv, tol, {maxCvs, samples, start})`: fit f(u, v) on [0, 1]², refining the control counts until
/// the sampled deviation is within tol.
pub fn fit_surface_to(
    f: &dyn Fn(f64, f64) -> [f64; 3],
    du: usize,
    dv: usize,
    tol: f64,
    max_cvs: usize,
    samples: usize,
    start: Option<(usize, usize)>,
) -> Result<(crate::nurbs_surface::Surface, f64), &'static str> {
    let (mut nu, mut nv) = match start {
        Some((a, b)) => (a.max(du + 1), b.max(dv + 1)),
        None => (du + 1, dv + 1),
    };
    loop {
        let su = (nu * samples).max(12);
        let sv = (nv * samples).max(12);
        let tu: Vec<f64> = (0..=su).map(|i| i as f64 / su as f64).collect();
        let tv: Vec<f64> = (0..=sv).map(|j| j as f64 / sv as f64).collect();
        let q: Vec<Vec<[f64; 3]>> = tu.iter().map(|&u| tv.iter().map(|&v| f(u, v)).collect()).collect();
        let s = fit_surface_grid(&q, &tu, &tv, du, dv, &clamped_uniform(nu, du, 0.0, 1.0), &clamped_uniform(nv, dv, 0.0, 1.0))?;
        let eval = |u: f64, v: f64| crate::nurbs_surface::point(&s, u, v);
        let mut max_u = 0.0_f64;
        let mut max_v = 0.0_f64;
        for i in 0..su {
            for j in (0..=sv).step_by((sv >> 3).max(1)) {
                let u = (i as f64 + 0.5) / su as f64;
                let d = v::dist(&eval(u, tv[j]), &f(u, tv[j]));
                if d > max_u {
                    max_u = d;
                }
            }
        }
        for j in 0..sv {
            for i in (0..=su).step_by((su >> 3).max(1)) {
                let v = (j as f64 + 0.5) / sv as f64;
                let d = v::dist(&eval(tu[i], v), &f(tu[i], v));
                if d > max_v {
                    max_v = d;
                }
            }
        }
        let mut mid = 0.0_f64;
        for i in (0..su).step_by((su >> 3).max(1)) {
            for j in (0..sv).step_by((sv >> 3).max(1)) {
                let u = (i as f64 + 0.5) / su as f64;
                let v = (j as f64 + 0.5) / sv as f64;
                let d = v::dist(&eval(u, v), &f(u, v));
                if d > mid {
                    mid = d;
                }
            }
        }
        let dev = max_u.max(max_v).max(mid);
        if dev <= tol || (nu >= max_cvs && nv >= max_cvs) {
            return Ok((s, dev));
        }
        let (nu0, nv0) = (nu, nv);
        if max_u >= max_v * 0.5 && nu < max_cvs {
            nu = max_cvs.min((nu as f64 * 1.5).ceil() as usize + 1);
        }
        if max_v >= max_u * 0.5 && nv < max_cvs {
            nv = max_cvs.min((nv as f64 * 1.5).ceil() as usize + 1);
        }
        if nu == nu0 && nv == nv0 {
            if nu < max_cvs {
                nu = max_cvs.min((nu as f64 * 1.5).ceil() as usize + 1);
            } else {
                nv = max_cvs.min((nv as f64 * 1.5).ceil() as usize + 1);
            }
        }
    }
}

/// `fitTo(f, p, tol, {maxCvs, samples, start})`: fit f(t) on [0, 1], refining the control count until the sampled
/// deviation is within tol.
pub fn fit_to(
    f: &dyn Fn(f64) -> [f64; 3],
    p: usize,
    tol: f64,
    max_cvs: usize,
    samples: usize,
    start: Option<usize>,
) -> Result<(Curve, f64), &'static str> {
    let mut count = (p + 1).max(start.unwrap_or(p + 1));
    loop {
        let s = (count * samples).max(24);
        let t: Vec<f64> = (0..=s).map(|i| i as f64 / s as f64).collect();
        let q: Vec<[f64; 3]> = t.iter().map(|&x| f(x)).collect();
        let c = fit_fixed_knots(&q, &t, p, &clamped_uniform(count, p, 0.0, 1.0), true)?;
        let mut max = 0.0_f64;
        for i in 0..s {
            let x = (i as f64 + 0.5) / s as f64;
            let d = v::dist(&crate::nurbs_curve::point(&c, x), &f(x));
            if d > max {
                max = d;
            }
        }
        if max <= tol || count >= max_cvs {
            return Ok((c, max));
        }
        count = max_cvs.min((count as f64 * 1.5).ceil() as usize + 1);
    }
}

/// Interior parameters where the curve turns a corner (the tangent jumps by more than `angle` radians).
pub fn corners(c: &Curve, angle: f64) -> Vec<f64> {
    let (a, b) = crate::nurbs_curve::domain(c);
    let mut vals: Vec<f64> = c.knots.iter().copied().filter(|u| *u > a && *u < b).collect();
    vals.sort_by(|x, y| x.partial_cmp(y).unwrap_or(core::cmp::Ordering::Equal));
    vals.dedup_by(|x, y| x == y);
    let mut out = Vec::new();
    for u in vals {
        let count = c.knots.iter().filter(|k| **k == u).count();
        if count < c.deg {
            continue;
        }
        let Ok((l, r)) = crate::nurbs_curve::split(c, u) else { continue };
        let (la, lb) = crate::nurbs_curve::domain(&l);
        let (ra, _) = crate::nurbs_curve::domain(&r);
        let d0 = crate::nurbs_curve::derivs(&l, lb, 1);
        let d1 = crate::nurbs_curve::derivs(&r, ra, 1);
        let (v0, v1) = (d0[1], d1[1]);
        let n = v::len(&v0) * v::len(&v1);
        if n > 0.0 {
            let ang = v::len(&v::cross(v0, v1)).atan2(v::dot(&v0, &v1));
            if ang > angle {
                out.push(u);
            }
            let _ = la;
        }
    }
    out.sort_by(|x, y| x.partial_cmp(y).unwrap_or(core::cmp::Ordering::Equal));
    out
}

/// Do the points run along the straight segment from the first to the last (within tol, never turning back)? → the
/// furthest, or None.
fn straightness(q: &[[f64; 3]], tol: f64) -> Option<f64> {
    let a = q[0];
    let b = q[q.len() - 1];
    let d = v::sub(&b, &a);
    let l = v::len(&d);
    if !(l > tol) {
        return None;
    }
    let e = v::mul(&d, 1.0 / l);
    let mut max = 0.0_f64;
    let mut last = -tol;
    for pt in q {
        let v = v::sub(pt, &a);
        let s = v::dot(&v, &e);
        let off = v::len(&v::sub(&v, &v::mul(&e, s)));
        if off > tol || s < last - tol || s > l + tol {
            return None;
        }
        last = last.max(s);
        max = max.max(off);
    }
    Some(max)
}

/// `curveFromPolyline(points, tol, {corner})`: a line, or a smooth curve through the points' run, split at corners;
/// each smooth run is interpolated at degree 3 and then thinned by rebuildToTolerance at 0.9·tol (the JS route).
pub fn curve_from_polyline(points: &[[f64; 3]], tol: f64, corner: f64) -> Result<(Curve, f64), &'static str> {
    let mut q: Vec<[f64; 3]> = Vec::new();
    for p in points {
        if q.last().map_or(true, |last| v::dist(p, last) > 1e-9) {
            q.push(*p);
        }
    }
    if q.len() < 2 {
        return Err("nurbs.err.cv_count");
    }
    let turn = |a: [f64; 3], b: [f64; 3], c: [f64; 3]| -> f64 {
        let x = v::sub(&b, &a);
        let y = v::sub(&c, &b);
        v::len(&v::cross([x[0], x[1], x[2]], [y[0], y[1], y[2]])).atan2(v::dot(&x, &y))
    };
    let closed = q.len() > 3 && v::dist(&q[0], &q[q.len() - 1]) <= tol / 10.0_f64.max(1e-9);
    if closed {
        let ring: Vec<[f64; 3]> = q[..q.len() - 1].to_vec();
        let n = ring.len();
        let at = (0..n).find(|&i| {
            let prev = ring[(i + n - 1) % n];
            let next = ring[(i + 1) % n];
            turn(prev, ring[i], next) > corner
        });
        if let Some(at) = at
            && at > 0
        {
            let mut turned: Vec<[f64; 3]> = ring[at..].to_vec();
            turned.extend_from_slice(&ring[..at]);
            let first = turned[0];
            turned.push(first);
            q = turned;
        }
    }
    let mut pieces: Vec<Vec<[f64; 3]>> = vec![vec![q[0]]];
    for i in 1..q.len() {
        if let Some(last) = pieces.last_mut() {
            last.push(q[i]);
        }
        if i + 1 < q.len() && turn(q[i - 1], q[i], q[i + 1]) > corner {
            pieces.push(vec![q[i]]);
        }
    }
    let mut max_dev = 0.0_f64;
    let mut done: Vec<Curve> = Vec::new();
    for p in &pieces {
        if p.len() == 2 {
            done.push(crate::nurbs_curve::line(p[0], p[p.len() - 1]));
            continue;
        }
        if let Some(d) = straightness(p, tol) {
            max_dev = max_dev.max(d);
            done.push(crate::nurbs_curve::line(p[0], p[p.len() - 1]));
            continue;
        }
        let smooth_seam = closed && pieces.len() == 1;
        let t = params(p, "chord");
        let n = p.len() - 1;
        let seam = if smooth_seam {
            let a = v::sub(&p[1], &p[n - 1]);
            let denom = t[1] + 1.0 - t[n - 1];
            let s = v::mul(&a, 1.0 / denom);
            Some([s[0], s[1], s[2]])
        } else {
            None
        };
        let through = interpolate(p, 3, "chord", Some(&t), seam, seam)?;
        let r = rebuild_to_tolerance(&through, tol * 0.9, 3, through.cvs.len())?;
        let c = match r {
            Some(q) => q.curve,
            None => through,
        };
        let dev = deviation(&c, p);
        max_dev = max_dev.max(dev.max);
        done.push(c);
    }
    let curve = if done.len() > 1 { crate::nurbs_curve::join(&done, tol.max(1e-6))? } else { done.remove(0) };
    Ok((curve, max_dev))
}

fn far_between(c: &Curve, d: &Curve, s: usize, limit: f64) -> f64 {
    let (a, b) = crate::nurbs_curve::domain(c);
    let fwd = |t: f64| -> f64 {
        let q = crate::nurbs_curve::point(c, a + (b - a) * t);
        let same = v::dist(&crate::nurbs_curve::point(d, t), &q);
        if same <= limit / 4.0 { same } else { same.min(crate::nurbs_curve::closest_param(d, q, Some(t)).2) }
    };
    let back = |t: f64| -> f64 {
        let q = crate::nurbs_curve::point(d, t);
        let u = a + (b - a) * t;
        let same = v::dist(&crate::nurbs_curve::point(c, u), &q);
        if same <= limit / 4.0 { same } else { same.min(crate::nurbs_curve::closest_param(c, q, Some(u)).2) }
    };
    let mut max = 0.0_f64;
    for f in [&fwd as &dyn Fn(f64) -> f64, &back] {
        let mut vals: Vec<f64> = Vec::with_capacity(s + 1);
        for i in 0..=s {
            let x = f(i as f64 / s as f64);
            vals.push(x);
            if x > limit {
                return x;
            }
            if x > max {
                max = x;
            }
        }
        let mut worst: Vec<(f64, usize)> = vals.iter().enumerate().map(|(i, x)| (*x, i)).collect();
        worst.sort_by(|p, q| q.0.partial_cmp(&p.0).unwrap_or(core::cmp::Ordering::Equal));
        for &(_, i) in worst.iter().take(3) {
            let mut lo = 0.0_f64.max((i as f64 - 1.0) / s as f64);
            let mut hi = 1.0_f64.min((i as f64 + 1.0) / s as f64);
            for _ in 0..24 {
                let m1 = hi - 0.6180339887498949 * (hi - lo);
                let m2 = lo + 0.6180339887498949 * (hi - lo);
                let f1 = f(m1);
                let f2 = f(m2);
                if f1 > max {
                    max = f1;
                }
                if f2 > max {
                    max = f2;
                }
                if f1 > f2 {
                    hi = m2;
                } else {
                    lo = m1;
                }
            }
            if max > limit {
                return max;
            }
        }
    }
    max
}

struct SmoothFit {
    curve: Curve,
    max_deviation: f64,
}

fn rebuild_smooth(c: &Curve, tol: f64, degree: usize, max_points: usize) -> Option<SmoothFit> {
    let (a, b) = crate::nurbs_curve::domain(c);
    let w = b - a;
    let mut uniq: Vec<f64> = c.knots.clone();
    uniq.sort_by(|x, y| x.partial_cmp(y).unwrap_or(core::cmp::Ordering::Equal));
    uniq.dedup();
    let spans = uniq.len().saturating_sub(1);
    let s = 4000usize.min(240usize.max(16 * spans));
    let q: Vec<[f64; 3]> = (0..=s).map(|i| crate::nurbs_curve::point(c, a + w * i as f64 / s as f64)).collect();
    let d0v = crate::nurbs_curve::derivs(c, a, 1)[1];
    let d1v = crate::nurbs_curve::derivs(c, b, 1)[1];
    let d0 = v::mul(&d0v, w);
    let d1 = v::mul(&d1v, w);
    let have = c.cvs.len();
    let chord = v::sub(&q[s], &q[0]);
    let along_chord = |d: &[f64]| -> bool {
        let cr = v::cross([d[0], d[1], d[2]], [chord[0], chord[1], chord[2]]);
        v::len(&cr) <= 1e-9 * v::len(d) * v::len(&chord)
    };
    if have > 2 && along_chord(&d0) && along_chord(&d1) {
        if let Some(sd) = straightness(&q, tol) {
            return Some(SmoothFit { curve: crate::nurbs_curve::line(q[0], q[s]), max_deviation: sd });
        }
    }
    let p = degree.clamp(1, 9);
    let min = if p == 1 { 2 } else { (p + 1).max(4) };
    let top = max_points.min(have.saturating_sub(1));
    let mut bend = Vec::with_capacity(s + 1);
    for i in 0..=s {
        let d = crate::nurbs_curve::derivs(c, a + w * i as f64 / s as f64, 2);
        let l = v::len(&d[2]) * w * w;
        bend.push(l.powf(1.0 / p.max(2) as f64));
    }
    let mean = {
        let m = bend.iter().sum::<f64>() / bend.len() as f64;
        if m == 0.0 { 1.0 } else { m }
    };
    let mut cum = vec![0.0; s + 1];
    for i in 1..=s {
        cum[i] = cum[i - 1] + (bend[i] + bend[i - 1]) / 2.0 + mean * 0.5;
    }
    let bent_knots = |n: usize| -> Vec<f64> {
        let mut u = vec![0.0; p + 1];
        let parts = n.saturating_sub(p);
        let mut i = 1usize;
        for j in 1..parts {
            let goal = cum[s] * j as f64 / parts as f64;
            while i < s && cum[i] < goal {
                i += 1;
            }
            let den = (cum[i] - cum[i - 1]).max(1e-300);
            u.push((i as f64 - 1.0 + (goal - cum[i - 1]) / den) / s as f64);
        }
        u.extend(vec![1.0; p + 1]);
        u
    };
    let unit = |d: &[f64]| -> Option<[f64; 3]> {
        let l = v::len(d);
        if l > 1e-12 {
            let qv = v::mul(d, 1.0 / l);
            Some([qv[0], qv[1], qv[2]])
        } else {
            None
        }
    };
    let t0 = unit(&d0);
    let t1 = unit(&d1);
    let fit_with = |n: usize, u: &[f64]| -> Option<Curve> {
        let m = s.max(n * 8);
        let mut pts: Vec<Option<[f64; 3]>> = vec![None; n];
        pts[0] = Some(q[0]);
        pts[n - 1] = Some(q[s]);
        let held = p > 1;
        let lo = if held { 2usize } else { 1 };
        let hi_i = if held { n as i64 - 3 } else { n as i64 - 2 };
        let k = if hi_i >= lo as i64 { (hi_i - lo as i64 + 1) as usize } else { 0 };
        let mut mat = vec![vec![0.0_f64; k]; k];
        let mut rr = vec![[0.0_f64; 3]; k];
        let mut bb = vec![[0.0_f64; 2]; k];
        let mut gmat = [[0.0_f64; 2]; 2];
        let mut g = [[0.0_f64; 3]; 2];
        for i in 1..m {
            let t = i as f64 / m as f64;
            let row = row_at(p, u, n - 1, t, 0);
            let qp = if m == s { q[i] } else { crate::nurbs_curve::point(c, a + w * t) };
            let e0 = if held { row.get(1).copied().unwrap_or(0.0) } else { 0.0 };
            let e1 = if held { row.get(n - 2).copied().unwrap_or(0.0) } else { 0.0 };
            let at0 = row.first().copied().unwrap_or(0.0) + e0;
            let at1 = row.get(n - 1).copied().unwrap_or(0.0) + e1;
            let p0 = pts[0].unwrap_or([0.0; 3]);
            let pn = pts[n - 1].unwrap_or([0.0; 3]);
            let mut rv = [0.0; 3];
            for d in 0..3 {
                rv[d] = qp[d] - at0 * p0[d] - at1 * pn[d];
            }
            gmat[0][0] += e0 * e0;
            gmat[0][1] += e0 * e1;
            gmat[1][0] += e0 * e1;
            gmat[1][1] += e1 * e1;
            for d in 0..3 {
                g[0][d] += e0 * rv[d];
                g[1][d] += e1 * rv[d];
            }
            if k > 0 {
                for x in lo..=lo + k - 1 {
                    let rx = row.get(x).copied().unwrap_or(0.0);
                    if rx == 0.0 {
                        continue;
                    }
                    for y in lo..=lo + k - 1 {
                        let ry = row.get(y).copied().unwrap_or(0.0);
                        if ry != 0.0 {
                            mat[x - lo][y - lo] += rx * ry;
                        }
                    }
                    for d in 0..3 {
                        rr[x - lo][d] += rx * rv[d];
                    }
                    bb[x - lo][0] += rx * e0;
                    bb[x - lo][1] += rx * e1;
                }
            }
        }
        for x in 0..k {
            if mat[x][x] < 1e-12 {
                mat[x][x] += 1e-9;
            }
        }
        let z: Vec<[f64; 5]> = if k > 0 {
            let bmat: Vec<Vec<f64>> = (0..k).map(|i| vec![rr[i][0], rr[i][1], rr[i][2], bb[i][0], bb[i][1]]).collect();
            let sol = v::solve(&mat, &bmat)?;
            sol.iter().map(|r| [r[0], r[1], r[2], r[3], r[4]]).collect()
        } else {
            Vec::new()
        };
        let along = [t0, t1.map(|t| [-t[0], -t[1], -t[2]])];
        let mut h = [0.0_f64; 2];
        if held {
            let mut amat = [[0.0_f64; 2]; 2];
            let mut f = [0.0_f64; 2];
            for j in 0..2 {
                let Some(aj) = along[j] else { continue };
                for d in 0..3 {
                    let zsum: f64 = (0..k).map(|i| bb[i][j] * z[i][d]).sum();
                    f[j] += aj[d] * (g[j][d] - zsum);
                }
                for l in 0..2 {
                    let Some(al) = along[l] else { continue };
                    let zsum: f64 = (0..k).map(|i| bb[i][j] * z[i][3 + l]).sum();
                    amat[j][l] = v::dot(&aj, &al) * (gmat[j][l] - zsum);
                }
            }
            for j in 0..2 {
                if !(amat[j][j].abs() > 1e-12) {
                    amat[j] = if j == 0 { [1.0, 0.0] } else { [0.0, 1.0] };
                    f[j] = 0.0;
                }
            }
            let det = amat[0][0] * amat[1][1] - amat[0][1] * amat[1][0];
            if det.abs() > 1e-14 {
                h = [(f[0] * amat[1][1] - f[1] * amat[0][1]) / det, (amat[0][0] * f[1] - amat[1][0] * f[0]) / det];
            }
            if t0.is_some() && !(h[0] > 0.0) {
                h[0] = v::len(&d0) * u[p + 1] / p as f64;
            }
            if t1.is_some() && !(h[1] > 0.0) {
                h[1] = v::len(&d1) * (1.0 - u[n - 1]) / p as f64;
            }
            let p0 = pts[0].unwrap_or([0.0; 3]);
            let pn = pts[n - 1].unwrap_or([0.0; 3]);
            pts[1] = Some(match t0 {
                Some(t) => [p0[0] + t[0] * h[0], p0[1] + t[1] * h[0], p0[2] + t[2] * h[0]],
                None => p0,
            });
            pts[n - 2] = Some(match t1 {
                Some(t) => [pn[0] - t[0] * h[1], pn[1] - t[1] * h[1], pn[2] - t[2] * h[1]],
                None => pn,
            });
        }
        for i in 0..k {
            let mut qv = [0.0; 3];
            for d in 0..3 {
                let mut val = z[i][d];
                if let Some(t) = t0 {
                    val -= z[i][3] * t[d] * h[0];
                }
                if let Some(t) = t1 {
                    val += z[i][4] * t[d] * h[1];
                }
                qv[d] = val;
            }
            pts[lo + i] = Some(qv);
        }
        let cvs: Vec<[f64; 3]> = pts.into_iter().map(|p| p.unwrap_or([0.0; 3])).collect();
        clean_curve(p as i64, u, &cvs, None, crate::nurbs_curve::MAX_CVS, crate::nurbs_curve::MAX_DEG).ok()
    };
    let attempt = |n: usize| -> Option<SmoothFit> {
        let mut best: Option<SmoothFit> = None;
        for u in [clamped_uniform(n, p, 0.0, 1.0), bent_knots(n)] {
            if let Some(d) = fit_with(n, &u) {
                let far = far_between(c, &d, s.min(240usize.max(8 * n)), tol);
                if far <= tol && best.as_ref().is_none_or(|b| far < b.max_deviation) {
                    best = Some(SmoothFit { curve: d, max_deviation: far });
                }
            }
        }
        best
    };
    // removing spare knots answers exactly when the curve was only refined
    let mut thin = c.clone();
    let mut again = true;
    while again && thin.cvs.len() > thin.deg + 1 {
        again = false;
        let mut interior: Vec<f64> = Vec::new();
        for &u in thin.knots.iter().skip(thin.deg + 1).take(thin.cvs.len()) {
            if !interior.iter().any(|x| *x == u) {
                interior.push(u);
            }
        }
        for u in interior {
            let r = crate::nurbs_curve::remove_knot(&thin, u, 1, tol.min(1e-7));
            if r.removed > 0 {
                thin = r.curve;
                again = true;
            }
        }
    }
    let mut found: Option<SmoothFit> = None;
    if thin.cvs.len() < have && thin.deg == p {
        let d = crate::nurbs_curve::reparam(&thin, 0.0, 1.0);
        let same = |x: [f64; 3], y: Option<[f64; 3]>| -> bool {
            match y {
                None => true,
                Some(y) => {
                    let l = v::len(&x);
                    l > 0.0 && {
                        let nx = [x[0] / l, x[1] / l, x[2] / l];
                        v::dist(&nx, &y) <= 1e-6
                    }
                }
            }
        };
        let kept = same(crate::nurbs_curve::derivs(&d, 0.0, 1)[1], t0) && same(crate::nurbs_curve::derivs(&d, 1.0, 1)[1], t1);
        let far = if kept { far_between(c, &d, s, tol) } else { f64::INFINITY };
        if far <= tol && d.cvs.len() <= max_points {
            found = Some(SmoothFit { curve: d, max_deviation: far });
        }
    }
    let limit = match &found {
        Some(f) => top.min(f.curve.cvs.len().saturating_sub(1)),
        None => top,
    };
    let mut failed = min as i64 - 1;
    let mut n = min;
    while n <= limit {
        let hit = attempt(n);
        if hit.is_none() {
            failed = n as i64;
            let next = if n < 40 || n == limit { n + 1 } else { limit.min((n as f64 * 1.12).ceil() as usize) };
            if next <= n {
                break;
            }
            n = next;
            continue;
        }
        let mut m = (failed + 1) as usize;
        while m < n {
            if let Some(e) = attempt(m) {
                return Some(e);
            }
            m += 1;
        }
        return hit;
    }
    found
}

pub struct RebuildTol {
    pub curve: Curve,
    pub points: usize,
    pub max_deviation: f64,
}

/// `rebuildToTolerance(c, tol, {degree, maxPoints})`: the fewest control points within tol, ends and end tangents kept,
/// corners kept; None when nothing with fewer points than the original does it.
pub fn rebuild_to_tolerance(c: &Curve, tol: f64, degree: usize, max_points: usize) -> Result<Option<RebuildTol>, &'static str> {
    if !(tol > 0.0) {
        return Err("nurbs.err.rebuild_tol");
    }
    let cuts = corners(c, 1e-3);
    if cuts.is_empty() {
        return Ok(rebuild_smooth(c, tol, degree, max_points).map(|r| RebuildTol {
            points: r.curve.cvs.len(),
            curve: r.curve,
            max_deviation: r.max_deviation,
        }));
    }
    let mut pieces: Vec<Curve> = Vec::new();
    let mut rest = c.clone();
    for u in cuts {
        let (l, r) = crate::nurbs_curve::split(&rest, u)?;
        pieces.push(l);
        rest = r;
    }
    pieces.push(rest);
    let mut done_curves: Vec<Curve> = Vec::new();
    let mut max_dev = 0.0_f64;
    for x in pieces {
        match rebuild_smooth(&x, tol, degree, max_points) {
            Some(r) => {
                if r.max_deviation > max_dev {
                    max_dev = r.max_deviation;
                }
                done_curves.push(r.curve);
            }
            None => done_curves.push(x),
        }
    }
    let curve = crate::nurbs_curve::join(&done_curves, tol)?;
    if curve.cvs.len() >= c.cvs.len() || curve.cvs.len() > max_points {
        return Ok(None);
    }
    Ok(Some(RebuildTol { points: curve.cvs.len(), curve, max_deviation: max_dev }))
}

// ------------------------------------------------------------------------------------------------ 0.15 MW.739: round the sharp corners

fn pv(a: [f64; 3], b: [f64; 3], f: impl Fn(f64, f64) -> f64) -> [f64; 3] {
    [f(a[0], b[0]), f(a[1], b[1]), f(a[2], b[2])]
}

/// A quintic Bezier that leaves `a` and arrives at `b` with their positions, directions and curvature (handles of length `s`).
fn corner_blend(a: &Curve, ua: f64, b: &Curve, ub: f64, s: f64) -> Curve {
    use crate::nurbs_curve as c;
    let (p0, p5) = (c::point(a, ua), c::point(b, ub));
    let (t0, t1) = (v::norm(&c::derivs(a, ua, 1)[1]), v::norm(&c::derivs(b, ub, 1)[1]));
    let k0 = c::curvature_vector(a, ua).map(|x| x * s * s);
    let k1 = c::curvature_vector(b, ub).map(|x| x * s * s);
    let p1 = pv(p0, [t0[0], t0[1], t0[2]], |x, t| x + t * (s / 5.0));
    let p4 = pv(p5, [t1[0], t1[1], t1[2]], |x, t| x - t * (s / 5.0));
    let p2 = pv(k0.map(|x| x * (1.0 / 20.0)), pv(p1.map(|x| x * 2.0), p0, |x, y| x - y), |x, y| x + y);
    let p3 = pv(k1.map(|x| x * (1.0 / 20.0)), pv(p4.map(|x| x * 2.0), p5, |x, y| x - y), |x, y| x + y);
    Curve { deg: 5, knots: vec![0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0], cvs: vec![p0, p1, p2, p3, p4, p5], w: None }
}

/// How far the blend and the two cut-off ends it replaces are apart, both ways (the corner itself included).
fn blend_gap(tail: &Curve, head: &Curve, blend: &Curve, samples: usize) -> f64 {
    use crate::nurbs_curve as c;
    let mut max = 0.0f64;
    let near = |cv: &Curve, p: [f64; 3]| c::closest_param(cv, p, None).2;
    for i in 0..=samples {
        let t = i as f64 / samples as f64;
        let (b0, b1) = c::domain(blend);
        let q = c::point(blend, b0 + (b1 - b0) * t);
        max = max.max(near(tail, q).min(near(head, q)));
        for cv in [tail, head] {
            let (a, b) = c::domain(cv);
            max = max.max(near(blend, c::point(cv, a + (b - a) * t)));
        }
    }
    max
}

/// What [`round_corners`] returns.
#[derive(Clone, Debug)]
pub struct Rounded {
    pub curve: Curve,
    pub rounded: usize,
    pub kept: usize,
    pub max_deviation: f64,
}

/// `roundCorners(c, tol)`: round every sharp corner of a joined curve so that no place moves more than `tol`: each corner is cut
/// back on both sides and a blend that keeps direction and curvature takes its place. A corner that folds back on itself stays
/// sharp.
pub fn round_corners(cv: &Curve, tol: f64) -> Result<Rounded, crate::nurbs_trim::Fail> {
    use crate::nurbs_curve as c;
    use crate::nurbs_trim::{Fail, FailVar};
    if !(tol > 0.0) {
        return Err(Fail::with("nurbs.err.smooth_tol", vec![("tol", FailVar::Num(tol))]));
    }
    let bad = |_: &'static str| Fail::new("nurbs.err.smooth_tol");
    let cuts = corners(cv, 1e-3);
    let mut pieces: Vec<Curve> = Vec::new();
    let mut rest = cv.clone();
    for u in cuts {
        let (l, r) = c::split(&rest, u).map_err(bad)?;
        pieces.push(l);
        rest = r;
    }
    pieces.push(rest);
    let n = pieces.len();
    let ends = c::ends_of(cv);
    let turn_at = |a: &Curve, b: &Curve| -> f64 {
        let d0 = v::norm(&c::derivs(a, c::domain(a).1, 1)[1]);
        let d1 = v::norm(&c::derivs(b, c::domain(b).0, 1)[1]);
        v::len(&v::cross([d0[0], d0[1], d0[2]], [d1[0], d1[1], d1[2]])).atan2(v::dot(&d0, &d1))
    };
    let seam = v::dist(&ends.0, &ends.1) <= 1e-6 && turn_at(&pieces[n - 1], &pieces[0]) > 1e-3;
    let mut joints: Vec<(usize, usize)> = (0..n.saturating_sub(1)).map(|i| (i, i + 1)).collect();
    if seam {
        joints.push((n - 1, 0));
    }
    let l: Vec<f64> = pieces.iter().map(|p| c::arc_length(p, None, None)).collect();
    let mut count = vec![0usize; n];
    for (i, j) in &joints {
        count[*i] += 1;
        count[*j] += 1;
    }
    let mut cut = vec![(0.0f64, 0.0f64); n]; // (from, to): length taken off each end
    let mut blends: Vec<Option<Curve>> = Vec::new();
    let (mut kept, mut max_dev, mut rounded) = (0usize, 0.0f64, 0usize);
    for (i, j) in &joints {
        let (i, j) = (*i, *j);
        let (a, b) = (&pieces[i], &pieces[j]);
        if turn_at(a, b) > std::f64::consts::PI * 17.0 / 18.0 {
            kept += 1;
            blends.push(None);
            continue;
        }
        let room = |k: usize| l[k] * if count[k] > 1 { 0.495 } else { 0.9 };
        let most = room(i).min(room(j));
        let make = |d: f64| -> Result<(Curve, Curve, Curve), Fail> {
            let ua = c::param_at_length(a, l[i] - d);
            let ub = c::param_at_length(b, d);
            let curve = corner_blend(a, ua, b, ub, 2.0 * d);
            let tail = c::split(a, ua).map_err(bad)?.1;
            let head = c::split(b, ub).map_err(bad)?.0;
            Ok((curve, tail, head))
        };
        let mut d = most;
        let mut got = make(d)?;
        let mut gap = blend_gap(&got.1, &got.2, &got.0, 24);
        if gap > tol {
            let (mut lo, mut hi) = (0.0f64, most);
            for _ in 0..28 {
                let mid = (lo + hi) / 2.0;
                let t = make(mid)?;
                if blend_gap(&t.1, &t.2, &t.0, 24) > tol * 0.999 {
                    hi = mid;
                } else {
                    lo = mid;
                }
            }
            d = if lo != 0.0 { lo } else { most * 1e-6 };
            got = make(d)?;
        }
        gap = blend_gap(&got.1, &got.2, &got.0, 96);
        max_dev = max_dev.max(gap);
        cut[i].1 = d;
        cut[j].0 = d;
        blends.push(Some(got.0));
        rounded += 1;
    }
    if rounded == 0 {
        return Ok(Rounded { curve: cv.clone(), rounded: 0, kept, max_deviation: 0.0 });
    }
    let mut trimmed: Vec<Curve> = Vec::new();
    for (k, p) in pieces.iter().enumerate() {
        let mut q = p.clone();
        if cut[k].1 > 0.0 {
            q = c::split(&q, c::param_at_length(&q, l[k] - cut[k].1)).map_err(bad)?.0;
        }
        if cut[k].0 > 0.0 {
            q = c::split(&q, c::param_at_length(&q, cut[k].0)).map_err(bad)?.1;
        }
        trimmed.push(q);
    }
    let mut list: Vec<Curve> = Vec::new();
    for (k, t) in trimmed.into_iter().enumerate() {
        list.push(t);
        if let Some(at) = joints.iter().position(|(i, _)| *i == k) {
            if let Some(Some(b)) = blends.get(at) {
                list.push(b.clone());
            }
        }
    }
    let curve = c::join(&list, 1e-6).map_err(bad)?;
    Ok(Rounded { curve, rounded, kept, max_deviation: max_dev })
}
