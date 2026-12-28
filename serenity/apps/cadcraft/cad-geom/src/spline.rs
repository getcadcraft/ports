//! spline.js (CadCraft 0.17.0) and dwg/spline-fit.js: the SPLINE object: clamped or periodic B-splines (rational when the
//! weights are not all 1), the fit-point form, evaluation (de Boor), the polyline form, and the edits SPLINEDIT makes.
//!
//! A spline is a JSON object `{ type: 'spline', degree, closed, periodic?, ctrl: [{x, y}], knots, weights?, fit?, st?, et?, ... }`
//! (the entity model has no typed spline, so every function here takes and returns the object: [`Obj`]; every other key the
//! object carries rides along, as `{ ...e }` keeps it in the JS). Where the JS would throw on a malformed object the Rust
//! returns the object unchanged (or an empty result, or NaN), as the neighbouring modules do.
//!
//! The per-object point cache of `points` / `sampled` is not kept (pure functions, recomputed).

use cc_cad::entity::{Obj, num, pt};
use cc_cad::js;
use cc_geom::P2;
use serde_json::Value;

const EPS: f64 = 1e-12;
const MAX_POINTS: f64 = 4000.0;
/// spline-fit.js MAX_FIT: the most fit points the solver takes.
pub const MAX_FIT: usize = 50000;
const WIDTH: usize = 8;

fn g(v: &[f64], i: usize) -> f64 {
    v.get(i).copied().unwrap_or(f64::NAN)
}
fn gp(v: &[P2], i: usize) -> P2 {
    v.get(i).copied().unwrap_or(P2::new(f64::NAN, f64::NAN))
}
fn dist(a: P2, b: P2) -> f64 {
    js::hypot(a.x - b.x, a.y - b.y)
}
fn unit(v: P2) -> Option<P2> {
    let l = js::hypot(v.x, v.y);
    if l > EPS { Some(P2::new(v.x / l, v.y / l)) } else { None }
}

/// A point `{x, y}` of JSON, both finite numbers.
fn finite_pt(v: &Value) -> Option<P2> {
    let o = v.as_object()?;
    let x = o.get("x")?.as_f64()?;
    let y = o.get("y")?.as_f64()?;
    if x.is_finite() && y.is_finite() { Some(P2::new(x, y)) } else { None }
}
/// `clean(pts)`: the points with finite x and y (a non-array is empty).
fn clean_value(v: Option<&Value>) -> Vec<P2> {
    v.and_then(Value::as_array).map(|a| a.iter().filter_map(finite_pt).collect()).unwrap_or_default()
}
fn clean(pts: &[P2]) -> Vec<P2> {
    pts.iter().filter(|p| p.x.is_finite() && p.y.is_finite()).copied().collect()
}
fn pts_value(p: &[P2]) -> Value {
    Value::Array(p.iter().map(|q| pt(*q)).collect())
}
fn nums_value(p: &[f64]) -> Value {
    Value::Array(p.iter().map(|q| num(*q)).collect())
}

/// A spline object read once: what the evaluators need.
struct Sp {
    degree: usize,
    ctrl: Vec<P2>,
    knots: Vec<f64>,
    weights: Option<Vec<f64>>,
}
fn raw_pts(e: &Obj, k: &str) -> Option<Vec<P2>> {
    let a = e.get(k)?.as_array()?;
    Some(a.iter().map(|v| v.as_object().map_or(P2::new(f64::NAN, f64::NAN), |o| P2::new(o.get("x").and_then(Value::as_f64).unwrap_or(f64::NAN), o.get("y").and_then(Value::as_f64).unwrap_or(f64::NAN)))).collect())
}
fn raw_nums(e: &Obj, k: &str) -> Option<Vec<f64>> {
    Some(e.get(k)?.as_array()?.iter().map(|v| v.as_f64().unwrap_or(f64::NAN)).collect())
}
fn degree_of(e: &Obj) -> Option<usize> {
    let d = e.get("degree")?.as_f64()?;
    if d.fract() == 0.0 && (1.0..=1e6).contains(&d) {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        return Some(d as usize);
    }
    None
}
fn sp_of(e: &Obj) -> Option<Sp> {
    Some(Sp { degree: degree_of(e)?, ctrl: raw_pts(e, "ctrl")?, knots: raw_nums(e, "knots")?, weights: raw_nums(e, "weights") })
}

/// `valid(e)`: a spline whose degree, control points, knots and weights agree.
pub fn valid(e: &Obj) -> bool {
    let Some(s) = sp_of(e) else { return false };
    if e.get("weights").is_some_and(|w| js::truthy(Some(w)) && !w.is_array()) {
        return false;
    }
    s.ctrl.len() > s.degree
        && s.knots.len() == s.ctrl.len() + s.degree + 1
        && s.ctrl.iter().all(|p| p.x.is_finite() && p.y.is_finite())
        && s.knots.iter().all(|k| k.is_finite())
        && s.weights.as_ref().is_none_or(|w| w.len() == s.ctrl.len() && w.iter().all(|x| x.is_finite() && *x > 0.0))
}

/// `clampedKnots(n, p)`: p + 1 zeros, 1 … n − p − 1, p + 1 of n − p.
pub fn clamped_knots(n: usize, p: usize) -> Vec<f64> {
    let mut k = vec![0.0; p + 1];
    let mut i = 1usize;
    while i + p < n {
        k.push(i as f64);
        i += 1;
    }
    let top = if n >= p { (n - p) as f64 } else { -((p - n) as f64) };
    for _ in 0..=p {
        k.push(top);
    }
    k
}

fn spline_obj(degree: usize, closed: bool) -> Obj {
    let mut o = Obj::new();
    o.insert("type".into(), "spline".into());
    o.insert("degree".into(), Value::from(degree as u64));
    o.insert("closed".into(), Value::Bool(closed));
    o
}

/// `cvSpline(ctrl, { degree, closed, weights })`: a spline with a control polygon (closed: the polygon wraps, periodic, uniform
/// knots), or None when there are too few points. `degree` is clamped to 1…5 (0 or NaN: 3).
pub fn cv_spline(ctrl: &[P2], degree: f64, closed: bool, weights: Option<&[f64]>) -> Option<Obj> {
    let c = clean(ctrl);
    let d = js::int32(degree);
    let p = js::max(1.0, js::min(5.0, if d == 0.0 { 3.0 } else { d })) as usize;
    let w: Option<Vec<f64>> = weights.filter(|w| w.len() == c.len() && w.iter().all(|x| x.is_finite() && *x > 0.0) && w.iter().any(|x| (x - 1.0).abs() > 1e-12)).map(<[f64]>::to_vec);
    if c.len() < p + 1 || (closed && c.len() < 3) {
        return None;
    }
    let mut o = spline_obj(p, closed);
    if !closed {
        o.insert("ctrl".into(), pts_value(&c));
        o.insert("knots".into(), nums_value(&clamped_knots(c.len(), p)));
        if let Some(w) = w {
            o.insert("weights".into(), nums_value(&w));
        }
        return Some(o);
    }
    let mut wrap = c.clone();
    wrap.extend(c.iter().take(p).copied());
    let knots: Vec<f64> = (0..wrap.len() + p + 1).map(|i| i as f64).collect();
    o.insert("periodic".into(), Value::Bool(true));
    o.insert("ctrl".into(), pts_value(&wrap));
    o.insert("knots".into(), nums_value(&knots));
    if let Some(mut w) = w {
        let head: Vec<f64> = w.iter().take(p).copied().collect();
        w.extend(head);
        o.insert("weights".into(), nums_value(&w));
    }
    Some(o)
}

/// dwg/spline-fit.js `fitSplineControl`: the knots and control points of a clamped cubic through `fit` (chord-length
/// parameters; `knot_param` 1 = square root of the chord, 2 = uniform), the end derivatives given by the unit tangents `t0` /
/// `t1` (a zero or absent one: a natural end). `fit` points are (x, y, z). None when it cannot.
pub fn fit_spline_control(fit: &[[f64; 3]], degree: f64, t0: Option<[f64; 3]>, t1: Option<[f64; 3]>, knot_param: f64) -> Option<(Vec<f64>, Vec<[f64; 3]>)> {
    let n = fit.len();
    let p = js::or(Some(degree), 3.0);
    if p != 3.0 || n < 2 || n > MAX_FIT {
        return None;
    }
    let pt3 = |i: usize| fit.get(i).copied().unwrap_or([f64::NAN; 3]);
    let mut u = vec![0.0];
    for i in 1..n {
        let (a, b) = (pt3(i - 1), pt3(i));
        let mut d = (b[0] - a[0]).hypot3(b[1] - a[1], b[2] - a[2]);
        if knot_param == 1.0 {
            d = d.sqrt();
        } else if knot_param == 2.0 {
            d = 1.0;
        }
        u.push(g(&u, i - 1) + d);
    }
    let l = g(&u, n - 1);
    if !(l > 0.0) {
        return None;
    }
    let mut knots = vec![0.0; 4];
    knots.extend(u.iter().take(n - 1).skip(1).copied());
    knots.extend([l; 4]);
    let m = n + 2;
    let mut span = 3usize;
    let mut basis = |t: f64| -> (usize, [f64; 4]) {
        while span < m - 1 && t >= g(&knots, span + 1) {
            span += 1;
        }
        let mut nn = [1.0, 0.0, 0.0, 0.0];
        let mut left = [0.0f64; 4];
        let mut right = [0.0f64; 4];
        for j in 1..=3usize {
            left[j] = t - g(&knots, span + 1 - j);
            right[j] = g(&knots, span + j) - t;
            let mut saved = 0.0;
            for r in 0..j {
                let tmp = nn[r] / (right[r + 1] + left[j - r]);
                nn[r] = saved + right[r + 1] * tmp;
                saved = left[j - r] * tmp;
            }
            nn[j] = saved;
        }
        (span, nn)
    };
    struct Row {
        at: usize,
        v: [f64; WIDTH],
    }
    let mut a: Vec<Row> = (0..m).map(|r| Row { at: r.saturating_sub(2), v: [0.0; WIDTH] }).collect();
    let get = |a: &[Row], r: usize, c: usize| -> f64 {
        match a.get(r) {
            Some(x) if c >= x.at && c - x.at < WIDTH => x.v.get(c - x.at).copied().unwrap_or(0.0),
            _ => 0.0,
        }
    };
    fn set(a: &mut [Row], r: usize, c: usize, val: f64) {
        if let Some(x) = a.get_mut(r)
            && c >= x.at
            && let Some(s) = x.v.get_mut(c - x.at)
        {
            *s = val;
        }
    }
    fn from(a: &mut [Row], r: usize, c: usize) {
        if let Some(x) = a.get_mut(r)
            && c > x.at
        {
            let d = c - x.at;
            if d >= WIDTH {
                x.v = [0.0; WIDTH];
            } else {
                x.v.copy_within(d.., 0);
                for s in x.v.iter_mut().skip(WIDTH - d) {
                    *s = 0.0;
                }
            }
            x.at = c;
        }
    }
    let mut b = vec![[0.0f64; 3]; m];
    let has = |t: Option<[f64; 3]>| t.is_some_and(|t| js::truthy(Some(&num(t[0]))) || js::truthy(Some(&num(t[1]))) || js::truthy(Some(&num(t[2]))));
    let set_b = |b: &mut Vec<[f64; 3]>, r: usize, v: [f64; 3]| {
        if let Some(s) = b.get_mut(r) {
            *s = v;
        }
    };
    set(&mut a, 0, 0, 1.0);
    set_b(&mut b, 0, pt3(0));
    let (u4, u5) = (g(&knots, 4), g(&knots, 5));
    if let (true, Some(t0)) = (has(t0), t0) {
        set(&mut a, 1, 0, -1.0);
        set(&mut a, 1, 1, 1.0);
        set_b(&mut b, 1, [t0[0] * u4 / 3.0, t0[1] * u4 / 3.0, t0[2] * u4 / 3.0]);
    } else {
        let d = u5 - g(&knots, 1);
        let d = if d == 0.0 || d.is_nan() { u5 } else { d };
        set(&mut a, 1, 0, 1.0 / u4);
        set(&mut a, 1, 1, -1.0 / u4 - 1.0 / d);
        set(&mut a, 1, 2, 1.0 / d);
    }
    for k in 1..n.saturating_sub(1) {
        let (sp, nn) = basis(g(&u, k));
        for (j, nj) in nn.iter().enumerate() {
            if *nj != 0.0 && !nj.is_nan() {
                set(&mut a, k + 1, (sp + j).wrapping_sub(3), *nj);
            }
        }
        set_b(&mut b, k + 1, pt3(k));
    }
    let ua = g(&knots, m - 1);
    let ub = g(&knots, m - 2);
    let (e1, e2) = (l - ua, l - ub);
    if let (true, Some(t1)) = (has(t1), t1) {
        set(&mut a, m - 2, m - 2, -1.0);
        set(&mut a, m - 2, m - 1, 1.0);
        set_b(&mut b, m - 2, [t1[0] * e1 / 3.0, t1[1] * e1 / 3.0, t1[2] * e1 / 3.0]);
    } else {
        set(&mut a, m - 2, m - 1, 1.0 / e1);
        set(&mut a, m - 2, m - 2, -1.0 / e1 - 1.0 / e2);
        set(&mut a, m - 2, m - 3, 1.0 / e2);
    }
    set(&mut a, m - 1, m - 1, 1.0);
    set_b(&mut b, m - 1, pt3(n - 1));
    for c in 0..m {
        let mut piv = c;
        for r in c + 1..m.min(c + 5) {
            if get(&a, r, c).abs() > get(&a, piv, c).abs() {
                piv = r;
            }
        }
        let pv = get(&a, piv, c);
        if pv == 0.0 || pv.is_nan() {
            return None;
        }
        if piv != c {
            a.swap(piv, c);
            b.swap(piv, c);
        }
        from(&mut a, c, c);
        for r in c + 1..m.min(c + 5) {
            let f = get(&a, r, c) / get(&a, c, c);
            if f == 0.0 || f.is_nan() {
                continue;
            }
            from(&mut a, r, c);
            for k in c..m.min(c + 6) {
                let v = get(&a, r, k) - f * get(&a, c, k);
                set(&mut a, r, k, v);
            }
            let bc = b.get(c).copied().unwrap_or([f64::NAN; 3]);
            if let Some(br) = b.get_mut(r) {
                for k in 0..3 {
                    if let (Some(x), Some(y)) = (br.get_mut(k), bc.get(k)) {
                        *x -= f * *y;
                    }
                }
            }
        }
    }
    let mut pp: Vec<[f64; 3]> = vec![[f64::NAN; 3]; m];
    for r in (0..m).rev() {
        let mut v = b.get(r).copied().unwrap_or([f64::NAN; 3]);
        for k in r + 1..m.min(r + 6) {
            let ak = get(&a, r, k);
            if ak != 0.0 && !ak.is_nan() {
                let pk = pp.get(k).copied().unwrap_or([f64::NAN; 3]);
                for q in 0..3 {
                    if let (Some(x), Some(y)) = (v.get_mut(q), pk.get(q)) {
                        *x -= ak * *y;
                    }
                }
            }
        }
        let d = get(&a, r, r);
        if let Some(s) = pp.get_mut(r) {
            *s = [v[0] / d, v[1] / d, v[2] / d];
        }
    }
    Some((knots, pp))
}

trait Hypot3 {
    fn hypot3(self, b: f64, c: f64) -> f64;
}
impl Hypot3 for f64 {
    /// V8's three-argument `Math.hypot`: the compensated sum of the squares scaled by the largest.
    fn hypot3(self, b: f64, c: f64) -> f64 {
        let v = [self.abs(), b.abs(), c.abs()];
        if v.iter().any(|x| x.is_infinite()) {
            return f64::INFINITY;
        }
        if v.iter().any(|x| x.is_nan()) {
            return f64::NAN;
        }
        let max = v.iter().fold(0.0f64, |m, x| if *x > m { *x } else { m });
        if max == 0.0 {
            return 0.0;
        }
        let (mut sum, mut comp) = (0.0f64, 0.0f64);
        for x in v {
            let n = x / max;
            let summand = n * n - comp;
            let pre = sum + summand;
            comp = (pre - sum) - summand;
            sum = pre;
        }
        sum.sqrt() * max
    }
}

fn dedup_close(pts: Vec<P2>) -> Vec<P2> {
    let mut out: Vec<P2> = Vec::with_capacity(pts.len());
    for (i, p) in pts.iter().enumerate() {
        if i == 0 || dist(*p, gp(&pts, i - 1)) > 1e-9 {
            out.push(*p);
        }
    }
    out
}

/// `fitSpline(fit, { closed, st, et, degree })`: a spline through fit points (a clamped cubic with chord-length parameters, the
/// one a DWG's fit-point spline means). `st` / `et`: the end tangents.
pub fn fit_spline(fit: &[P2], closed: bool, st: Option<P2>, et: Option<P2>, degree: f64) -> Option<Obj> {
    let mut pts = dedup_close(clean(fit));
    if closed && pts.len() > 2 && dist(gp(&pts, 0), gp(&pts, pts.len() - 1)) <= 1e-9 {
        pts.pop();
    }
    if pts.len() < 2 {
        return None;
    }
    if pts.len() == 2 {
        let (a, b) = (gp(&pts, 0), gp(&pts, 1));
        let ctrl = [a, P2::new(a.x + (b.x - a.x) / 3.0, a.y + (b.y - a.y) / 3.0), P2::new(a.x + 2.0 * (b.x - a.x) / 3.0, a.y + 2.0 * (b.y - a.y) / 3.0), b];
        let mut o = spline_obj(3, false);
        o.insert("fit".into(), pts_value(&pts));
        o.insert("ctrl".into(), pts_value(&ctrl));
        o.insert("knots".into(), nums_value(&clamped_knots(4, 3)));
        return Some(o);
    }
    let us = unit(st.unwrap_or(P2::new(0.0, 0.0)));
    let ue = unit(et.unwrap_or(P2::new(0.0, 0.0)));
    let (st, et) = (us, ue);
    let mut q: Vec<[f64; 3]> = pts.iter().map(|p| [p.x, p.y, 0.0]).collect();
    let mut t0 = st.map(|s| [s.x, s.y, 0.0]);
    let mut t1 = et.map(|s| [s.x, s.y, 0.0]);
    if closed {
        let a = gp(&pts, pts.len() - 1);
        let b = gp(&pts, 0);
        let c = gp(&pts, 1);
        let dir = unit(P2::new(c.x - a.x, c.y - a.y)).unwrap_or(P2::new(1.0, 0.0));
        q.push([b.x, b.y, 0.0]);
        t0 = Some([dir.x, dir.y, 0.0]);
        t1 = Some([dir.x, dir.y, 0.0]);
    }
    let (knots, control) = fit_spline_control(&q, degree, t0, t1, 0.0)?;
    let mut o = spline_obj(3, closed);
    o.insert("fit".into(), pts_value(&pts));
    o.insert("ctrl".into(), Value::Array(control.iter().map(|c| pt(P2::new(c[0], c[1]))).collect()));
    o.insert("knots".into(), nums_value(&knots));
    if let (Some(s), false) = (st, closed) {
        o.insert("st".into(), pt(s));
    }
    if let (Some(s), false) = (et, closed) {
        o.insert("et".into(), pt(s));
    }
    Some(o)
}

/// `domain(e)`: the parameter range that is drawn, `[knots[p], knots[n]]`.
pub fn domain(e: &Obj) -> (f64, f64) {
    match sp_of(e) {
        Some(s) => (g(&s.knots, s.degree), g(&s.knots, s.ctrl.len())),
        None => (f64::NAN, f64::NAN),
    }
}

fn point_at_sp(s: &Sp, u: f64) -> P2 {
    let (p, n) = (s.degree, s.ctrl.len());
    let (lo, hi) = (g(&s.knots, p), g(&s.knots, n));
    let mut u = u;
    if u <= lo {
        u = lo;
    }
    if u >= hi {
        u = hi - 1e-12 * js::max(1.0, (hi - lo).abs());
    }
    let mut span = p;
    while span + 1 < n && u >= g(&s.knots, span + 1) {
        span += 1;
    }
    let mut d: Vec<[f64; 3]> = Vec::with_capacity(p + 1);
    for j in 0..=p {
        let q = gp(&s.ctrl, (span + j).wrapping_sub(p));
        let wt = s.weights.as_ref().map_or(1.0, |w| g(w, (span + j).wrapping_sub(p)));
        d.push([q.x * wt, q.y * wt, wt]);
    }
    for r in 1..=p {
        for j in (r..=p).rev() {
            let i = (span + j).wrapping_sub(p);
            let den = g(&s.knots, i + p + 1 - r) - g(&s.knots, i);
            let a = if den == 0.0 { 0.0 } else { (u - g(&s.knots, i)) / den };
            let (d0, d1) = (d.get(j - 1).copied().unwrap_or([f64::NAN; 3]), d.get(j).copied().unwrap_or([f64::NAN; 3]));
            if let Some(t) = d.get_mut(j) {
                *t = [(1.0 - a) * d0[0] + a * d1[0], (1.0 - a) * d0[1] + a * d1[1], (1.0 - a) * d0[2] + a * d1[2]];
            }
        }
    }
    let l = d.get(p).copied().unwrap_or([f64::NAN; 3]);
    P2::new(l[0] / l[2], l[1] / l[2])
}

/// `pointAt(e, u)`: the curve at parameter u (de Boor; rational when the weights are not all 1). NaN for a malformed spline.
pub fn point_at(e: &Obj, u: f64) -> P2 {
    match sp_of(e) {
        Some(s) if s.ctrl.len() > s.degree => point_at_sp(&s, u),
        _ => P2::new(f64::NAN, f64::NAN),
    }
}

fn spans_sp(s: &Sp) -> Vec<(f64, f64)> {
    let mut out = Vec::new();
    for i in s.degree..s.ctrl.len() {
        if g(&s.knots, i + 1) - g(&s.knots, i) > EPS {
            out.push((g(&s.knots, i), g(&s.knots, i + 1)));
        }
    }
    out
}

/// `points(e, { tol })` with the parameter each point was taken at (`sampled`): each span in as many pieces as keep it within
/// `tol` of the true curve (`tol` 0: 4e-4 of the control polygon's size).
pub fn sampled_tol(e: &Obj, tol: f64) -> (Vec<P2>, Vec<f64>) {
    let key = if tol > 0.0 { tol } else { 0.0 };
    let (mut pts, mut us) = (Vec::new(), Vec::new());
    if !valid(e) {
        return (pts, us);
    }
    let Some(s) = sp_of(e) else { return (pts, us) };
    let sp = spans_sp(&s);
    let w = js::max_of(s.ctrl.iter().map(|q| q.x)) - js::min_of(s.ctrl.iter().map(|q| q.x));
    let h = js::max_of(s.ctrl.iter().map(|q| q.y)) - js::min_of(s.ctrl.iter().map(|q| q.y));
    let size = js::max(js::max(w, h), 1e-9);
    let eps = if key != 0.0 { key } else { size * 4e-4 };
    let mut budget = MAX_POINTS;
    let deg = s.degree as f64;
    for (si, (a, b)) in sp.iter().enumerate() {
        let i0 = (s.ctrl.len() - 1).min(s.degree + si);
        let mut poly = 0.0;
        let mut j = i0.saturating_sub(s.degree);
        while j < (s.ctrl.len() - 1).min(i0) {
            poly += dist(gp(&s.ctrl, j), gp(&s.ctrl, j + 1));
            j += 1;
        }
        let rest = js::max(1.0, (sp.len() - si) as f64);
        let n = js::max(4.0 * js::max(1.0, deg - 1.0), js::min((budget / rest).floor(), (poly / eps).sqrt().ceil()));
        let mut i = if si == 0 { 0.0 } else { 1.0 };
        while i <= n {
            let u = a + (b - a) * (i / n);
            pts.push(point_at_sp(&s, u));
            us.push(u);
            i += 1.0;
        }
        budget -= n;
    }
    if let Some(l) = pts.last_mut() {
        *l = point_at_sp(&s, g(&s.knots, s.ctrl.len()));
    }
    (pts, us)
}
/// `points(e, { tol })`.
pub fn points(e: &Obj, tol: f64) -> Vec<P2> {
    sampled_tol(e, tol).0
}
/// `sampled(e)`: `points(e)` with the parameter each one was taken at.
pub fn sampled(e: &Obj) -> (Vec<P2>, Vec<f64>) {
    sampled_tol(e, 0.0)
}

/// `splineEnds(e)`: `{ start, end }` the points at the ends of the domain.
pub fn spline_ends(e: &Obj) -> (P2, P2) {
    let (a, b) = domain(e);
    (point_at(e, a), point_at(e, b))
}

/// `polyline(e, precision)`: points for a polyline, `precision` (1…99, default 10) segments in each knot span.
pub fn polyline(e: &Obj, precision: f64) -> Vec<P2> {
    let pr = js::int32(precision);
    let n = js::max(1.0, js::min(99.0, if pr == 0.0 { 10.0 } else { pr }));
    let Some(s) = sp_of(e) else { return Vec::new() };
    let mut out = Vec::new();
    for (si, (a, b)) in spans_sp(&s).iter().enumerate() {
        let mut i = if si == 0 { 0.0 } else { 1.0 };
        while i <= n {
            out.push(point_at_sp(&s, a + (b - a) * (i / n)));
            i += 1.0;
        }
    }
    if let Some(l) = out.last_mut() {
        *l = point_at_sp(&s, g(&s.knots, s.ctrl.len()));
    }
    let closed = js::truthy(e.get("closed"));
    if closed && out.len() > 2 && dist(gp(&out, 0), gp(&out, out.len() - 1)) < 1e-9 {
        out.pop();
    }
    out
}

fn opt_pt(e: &Obj, k: &str) -> Option<P2> {
    e.get(k).filter(|v| js::truthy(Some(v))).and_then(|v| v.as_object()).map(|o| P2::new(o.get("x").and_then(Value::as_f64).unwrap_or(f64::NAN), o.get("y").and_then(Value::as_f64).unwrap_or(f64::NAN)))
}

/// `rebuild(e)`: `e` with ctrl / knots worked out again from its fit points.
pub fn rebuild(e: &Obj) -> Obj {
    let Some(fit) = e.get("fit").filter(|v| js::truthy(Some(v))) else { return e.clone() };
    let fitp = clean_value(Some(fit));
    let degree = e.get("degree").and_then(Value::as_f64).unwrap_or(3.0);
    let Some(n) = fit_spline(&fitp, js::truthy(e.get("closed")), opt_pt(e, "st"), opt_pt(e, "et"), degree) else { return e.clone() };
    let mut o = e.clone();
    for k in ["ctrl", "knots", "fit", "degree", "closed"] {
        if let Some(v) = n.get(k) {
            o.insert(k.into(), v.clone());
        }
    }
    o
}

fn fit_list(e: &Obj) -> Option<Vec<Value>> {
    e.get("fit").filter(|v| js::truthy(Some(v))).and_then(Value::as_array).cloned()
}

/// `editFit(e, i, pt)`: fit point i moved.
pub fn edit_fit(e: &Obj, i: f64, to: P2) -> Obj {
    let Some(f) = fit_list(e) else { return e.clone() };
    if !(i >= 0.0 && i < f.len() as f64) {
        return e.clone();
    }
    let f: Vec<Value> = f.iter().enumerate().map(|(j, p)| if j as f64 == i { pt(to) } else { p.clone() }).collect();
    let mut o = e.clone();
    o.insert("fit".into(), Value::Array(f));
    rebuild(&o)
}

/// `addFit(e, pt, at)`: a fit point inserted at position `at` (None: the end).
pub fn add_fit(e: &Obj, to: P2, at: Option<f64>) -> Obj {
    let Some(mut f) = fit_list(e) else { return e.clone() };
    let at = at.unwrap_or(f.len() as f64);
    let at = js::max(0.0, js::min(f.len() as f64, at));
    let idx = if at.is_nan() { 0 } else { at as usize };
    f.insert(idx.min(f.len()), pt(to));
    let mut o = e.clone();
    o.insert("fit".into(), Value::Array(f));
    rebuild(&o)
}

/// `deleteFit(e, i)`: fit point i dropped (never below two).
pub fn delete_fit(e: &Obj, i: f64) -> Obj {
    let Some(f) = fit_list(e) else { return e.clone() };
    if f.len() <= 2 || i < 0.0 || i >= f.len() as f64 {
        return e.clone();
    }
    let f: Vec<Value> = f.iter().enumerate().filter(|(j, _)| *j as f64 != i).map(|(_, p)| p.clone()).collect();
    let mut o = e.clone();
    o.insert("fit".into(), Value::Array(f));
    rebuild(&o)
}

fn drop_fit(e: &Obj) -> Obj {
    let mut o = e.clone();
    for k in ["fit", "st", "et"] {
        o.shift_remove(k);
    }
    o
}

/// `moveCtrl(e, i, pt)`: control point i moved (the spline is then edited by its control points: its fit points are dropped).
pub fn move_ctrl(e: &Obj, i: f64, to: P2) -> Obj {
    let Some(s) = sp_of(e) else { return e.clone() };
    if !(i >= 0.0 && i < s.ctrl.len() as f64) {
        return e.clone();
    }
    let idx = i as usize;
    let mut ctrl: Vec<Value> = s.ctrl.iter().enumerate().map(|(j, p)| if j == idx { pt(to) } else { pt(*p) }).collect();
    if js::truthy(e.get("periodic")) {
        let n = s.ctrl.len() as f64 - s.degree as f64;
        let set = |ctrl: &mut Vec<Value>, k: f64| {
            if k >= 0.0 && k < ctrl.len() as f64 {
                if let Some(c) = ctrl.get_mut(k as usize) {
                    *c = pt(to);
                }
            }
        };
        if i < s.degree as f64 {
            set(&mut ctrl, n + i);
        } else if i >= n {
            set(&mut ctrl, i - n);
        }
    }
    let mut o = drop_fit(e);
    o.insert("ctrl".into(), Value::Array(ctrl));
    o
}

/// `setWeight(e, i, w)`: control point i given weight w (> 0); all 1 again: no weights.
pub fn set_weight(e: &Obj, i: f64, w: f64) -> Obj {
    let Some(s) = sp_of(e) else { return e.clone() };
    if !(w > 0.0) || !(i >= 0.0 && i < s.ctrl.len() as f64) {
        return e.clone();
    }
    let mut weights = s.weights.clone().unwrap_or_else(|| vec![1.0; s.ctrl.len()]);
    let mut put = |k: f64, v: f64| {
        if k >= 0.0 && k < weights.len() as f64 {
            if let Some(c) = weights.get_mut(k as usize) {
                *c = v;
            }
        }
    };
    put(i, w);
    if js::truthy(e.get("periodic")) {
        let n = s.ctrl.len() as f64 - s.degree as f64;
        if i < s.degree as f64 {
            put(n + i, w);
        } else if i >= n {
            put(i - n, w);
        }
    }
    let mut o = drop_fit(e);
    if weights.iter().all(|x| (x - 1.0).abs() < 1e-12) {
        o.shift_remove("weights");
    } else {
        o.insert("weights".into(), nums_value(&weights));
    }
    o
}

/// `reverse(e)`: the same curve the other way round.
pub fn reverse(e: &Obj) -> Obj {
    let Some(s) = sp_of(e) else { return e.clone() };
    let hi = g(&s.knots, s.knots.len().wrapping_sub(1)) + g(&s.knots, 0);
    let knots: Vec<f64> = s.knots.iter().map(|x| hi - x).rev().collect();
    let mut o = e.clone();
    let ctrl: Vec<P2> = s.ctrl.iter().rev().copied().collect();
    o.insert("ctrl".into(), pts_value(&ctrl));
    o.insert("knots".into(), nums_value(&knots));
    if let Some(w) = &s.weights {
        let w: Vec<f64> = w.iter().rev().copied().collect();
        o.insert("weights".into(), nums_value(&w));
    }
    if let Some(f) = fit_list(e) {
        let f: Vec<Value> = f.into_iter().rev().collect();
        o.insert("fit".into(), Value::Array(f));
        let (st, et) = (opt_pt(e, "st"), opt_pt(e, "et"));
        if st.is_some() || et.is_some() {
            match et {
                Some(t) => o.insert("st".into(), pt(P2::new(-t.x, -t.y))),
                None => o.shift_remove("st"),
            };
            match st {
                Some(t) => o.insert("et".into(), pt(P2::new(-t.x, -t.y))),
                None => o.shift_remove("et"),
            };
        }
    }
    o
}

/// `toFit(e, n)`: n fit points sampled on the curve (a spline given by control points becomes a fit-point one).
pub fn to_fit(e: &Obj, n: f64) -> Option<Obj> {
    let (a, b) = domain(e);
    let m = js::max(3.0, n);
    let closed = js::truthy(e.get("closed"));
    let mut pts = Vec::new();
    let mut i = 0.0;
    while i < m {
        pts.push(point_at(e, a + (b - a) * (if closed { i / m } else { i / (m - 1.0) })));
        i += 1.0;
    }
    fit_spline(&pts, closed, None, None, 3.0)
}

fn base_ctrl(e: &Obj, s: &Sp) -> (Vec<P2>, Option<Vec<f64>>) {
    let keep = if js::truthy(e.get("periodic")) { s.ctrl.len().saturating_sub(s.degree) } else { s.ctrl.len() };
    let base: Vec<P2> = s.ctrl.iter().take(keep).copied().collect();
    let w = s.weights.as_ref().map(|w| w.iter().take(base.len()).copied().collect());
    (base, w)
}

/// `setClosed(e, on)`: close or open a spline. Closing a fit spline joins its end to its start smoothly; a control one becomes periodic.
pub fn set_closed(e: &Obj, on: bool) -> Obj {
    if js::truthy(e.get("closed")) == on {
        return e.clone();
    }
    if let Some(f) = fit_list(e) {
        let degree = e.get("degree").and_then(Value::as_f64).unwrap_or(3.0);
        return fit_spline(&clean_value(Some(&Value::Array(f))), on, None, None, degree).unwrap_or_else(|| e.clone());
    }
    let Some(s) = sp_of(e) else { return e.clone() };
    let (base, w) = base_ctrl(e, &s);
    cv_spline(&base, s.degree as f64, on, w.as_deref()).unwrap_or_else(|| e.clone())
}

/// `insertKnot(e, u, { ends })`: the same curve with one more control point at parameter u (Boehm); fit data is dropped.
pub fn insert_knot(e: &Obj, u: f64, ends: bool) -> Obj {
    let Some(s) = sp_of(e) else { return e.clone() };
    let (p, n) = (s.degree, s.ctrl.len());
    let (lo, hi) = (g(&s.knots, p), g(&s.knots, n));
    if !(u > lo + EPS && u < hi - EPS) && !(ends && u >= lo && u <= hi) {
        return e.clone();
    }
    let mut sp = p;
    while sp + 1 < n && u >= g(&s.knots, sp + 1) {
        sp += 1;
    }
    let w: Vec<f64> = s.weights.clone().unwrap_or_else(|| vec![1.0; n]);
    let hom = |i: usize| -> [f64; 3] {
        let c = gp(&s.ctrl, i);
        let wi = g(&w, i);
        [c.x * wi, c.y * wi, wi]
    };
    let mut q: Vec<[f64; 3]> = Vec::with_capacity(n + 1);
    for i in 0..=n {
        if i + p <= sp {
            q.push(hom(i));
            continue;
        }
        if i > sp {
            q.push(hom(i - 1));
            continue;
        }
        let den = g(&s.knots, i + p) - g(&s.knots, i);
        let a = if den == 0.0 { 0.0 } else { (u - g(&s.knots, i)) / den };
        let (aa, bb) = (hom(i - 1), hom(i));
        q.push([(1.0 - a) * aa[0] + a * bb[0], (1.0 - a) * aa[1] + a * bb[1], (1.0 - a) * aa[2] + a * bb[2]]);
    }
    let mut knots: Vec<f64> = s.knots.iter().take(sp + 1).copied().collect();
    knots.push(u);
    knots.extend(s.knots.iter().skip(sp + 1).copied());
    let ctrl: Vec<P2> = q.iter().map(|c| P2::new(c[0] / c[2], c[1] / c[2])).collect();
    let rational = q.iter().any(|c| (c[2] - 1.0).abs() > 1e-12);
    let mut o = drop_fit(e);
    o.insert("ctrl".into(), pts_value(&ctrl));
    o.insert("knots".into(), nums_value(&knots));
    if rational {
        o.insert("weights".into(), nums_value(&q.iter().map(|c| c[2]).collect::<Vec<_>>()));
    } else {
        o.shift_remove("weights");
    }
    o
}

/// `fromPolylinePts(pts, closed)`: a fit spline through a polyline's vertices.
pub fn from_polyline_pts(pts: &[P2], closed: bool) -> Option<Obj> {
    fit_spline(pts, closed, None, None, 3.0)
}

/// `toModel(e)`: a fingerprint-friendly copy: degree, closed, periodic, ctrl, knots, weights (or null), fit (or null).
pub fn to_model(e: &Obj) -> Obj {
    let mut o = Obj::new();
    o.insert("degree".into(), e.get("degree").cloned().unwrap_or(Value::Null));
    o.insert("closed".into(), Value::Bool(js::truthy(e.get("closed"))));
    o.insert("periodic".into(), Value::Bool(js::truthy(e.get("periodic"))));
    o.insert("ctrl".into(), e.get("ctrl").cloned().unwrap_or(Value::Null));
    o.insert("knots".into(), e.get("knots").cloned().unwrap_or(Value::Null));
    o.insert("weights".into(), e.get("weights").filter(|v| js::truthy(Some(v))).cloned().unwrap_or(Value::Null));
    o.insert("fit".into(), e.get("fit").filter(|v| js::truthy(Some(v))).cloned().unwrap_or(Value::Null));
    o
}

/// `fromFile(d)`: a spline as a file holds it (`d` = { degree, closed, periodic, ctrl, weights, knots, fit, st, et }) → a spline
/// object, or None. Control points + knots win when they agree; else the fit points make the curve; else a lone control polygon.
pub fn from_file(d: &Obj) -> Option<Obj> {
    let dg = js::int32(d.get("degree").map_or(f64::NAN, |v| js::to_number(v)));
    let p = js::max(1.0, js::min(5.0, if dg == 0.0 { 3.0 } else { dg })) as usize;
    let ctrl = clean_value(d.get("ctrl"));
    let fit = clean_value(d.get("fit"));
    let nz = |k: &str| -> Option<P2> {
        let v = d.get(k)?.as_object()?;
        let (x, y) = (v.get("x")?.as_f64()?, v.get("y")?.as_f64()?);
        if x.is_finite() && y.is_finite() && (x.abs() > EPS || y.abs() > EPS) { Some(P2::new(x, y)) } else { None }
    };
    let (st, et) = (nz("st"), nz("et"));
    let closed = js::truthy(d.get("closed"));
    let knots: Option<Vec<f64>> = d.get("knots").and_then(Value::as_array).and_then(|a| a.iter().map(|v| v.as_f64().filter(|x| x.is_finite())).collect());
    if let Some(k) = knots.as_ref().filter(|k| ctrl.len() > p && k.len() == ctrl.len() + p + 1) {
        let w: Option<Vec<f64>> = d
            .get("weights")
            .and_then(Value::as_array)
            .filter(|a| a.len() == ctrl.len())
            .and_then(|a| a.iter().map(|v| v.as_f64().filter(|x| x.is_finite() && *x > 0.0)).collect::<Option<Vec<f64>>>())
            .filter(|w| w.iter().any(|x| (x - 1.0).abs() > 1e-12));
        let mut e = spline_obj(p, closed);
        if js::truthy(d.get("periodic")) {
            e.insert("periodic".into(), Value::Bool(true));
        }
        e.insert("ctrl".into(), pts_value(&ctrl));
        e.insert("knots".into(), nums_value(k));
        if let Some(w) = w {
            e.insert("weights".into(), nums_value(&w));
        }
        if fit.len() >= 2 {
            e.insert("fit".into(), pts_value(&fit));
            if let Some(s) = st {
                e.insert("st".into(), pt(s));
            }
            if let Some(s) = et {
                e.insert("et".into(), pt(s));
            }
        }
        if valid(&e) {
            let (a, b) = domain(&e);
            if b > a {
                return Some(e);
            }
        }
    }
    if fit.len() >= 2 {
        return fit_spline(&fit, closed, st, et, p as f64);
    }
    if ctrl.len() >= 2 {
        let deg = (p as f64).min((ctrl.len() - 1) as f64);
        return cv_spline(&ctrl, deg, closed && ctrl.len() > p + 1, None);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamped() {
        assert_eq!(clamped_knots(4, 3), vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0]);
    }
}
