//! TWEEN's model (CadCraft 0.17.0): `tween.js` (drawing objects to curves and back) over `nurbs/tween.js` (the engine of the shared
//! cc-nurbs library: N curves in between two curves). The curve arithmetic is cc-m3d's port of nurbs/curve.js, fit.js and vec.js.
//!
//! Errors are the JavaScript's codes (`'type'`, `'degree'`, `nurbs.err.*`), words the command puts into its own sentences.
//! Where the JavaScript lets an exception out of `curveOf` (an arc it cannot build), [`tween_objects`] answers `'type'`.

use cc_cad::entity::{Entity, Geo, Obj, num, pt};
use cc_cad::js;
use cc_cad_geom::jsmath::JsMath;
use cc_cad_geom::spline::valid;
use cc_geom::P2;
use cc_m3d::nurbs_curve::{self as c, Curve, MAX_CVS, MAX_DEG};
use cc_m3d::nurbs_fit as f;
use cc_m3d::nurbs_vec as v;
use serde_json::Value;

const TAU: f64 = core::f64::consts::TAU;
pub const MAX_COUNT: usize = 500;
const KNOT_TOL: f64 = 1e-9;

fn p3(p: P2) -> [f64; 3] {
    [p.x, p.y, 0.0]
}
fn at(a: &[f64], i: usize) -> f64 {
    a.get(i).copied().unwrap_or(f64::NAN)
}
fn v3(a: Vec<f64>) -> [f64; 3] {
    [at(&a, 0), at(&a, 1), at(&a, 2)]
}
fn size_of(cv: &Curve) -> f64 {
    let (lo, hi) = c::bbox(cv);
    v::dist(&lo, &hi)
}

// ---------------------------------------------------------------------------------------------------------------------
// nurbs/tween.js

/// Knots with their multiplicity, interior ones only, on [0, 1].
fn interior(cv: &Curve) -> Vec<(f64, usize)> {
    let mut out: Vec<(f64, usize)> = Vec::new();
    let (lo, hi) = (at(&cv.knots, cv.deg), at(&cv.knots, cv.cvs.len()));
    for i in cv.deg.saturating_add(1)..cv.cvs.len() {
        let u = at(&cv.knots, i);
        if u <= lo + KNOT_TOL || u >= hi - KNOT_TOL {
            continue;
        }
        match out.last_mut() {
            Some(last) if (last.0 - u).abs() <= KNOT_TOL => last.1 = last.1.saturating_add(1),
            _ => out.push((u, 1)),
        }
    }
    out
}

/// `compatible(a, b)`: same degree, same knots, domain [0, 1].
pub fn compatible(a: &Curve, b: &Curve) -> Result<(Curve, Curve), &'static str> {
    let (mut a, mut b) = (c::reparam(a, 0.0, 1.0), c::reparam(b, 0.0, 1.0));
    let p = a.deg.max(b.deg);
    if a.deg < p {
        a = c::elevate(&a, p.saturating_sub(a.deg))?;
    }
    if b.deg < p {
        b = c::elevate(&b, p.saturating_sub(b.deg))?;
    }
    let (ka, kb) = (interior(&a), interior(&b));
    // the union of the interior knots, each with the larger multiplicity
    let mut all: Vec<(f64, usize)> = Vec::new();
    for k in ka.iter().chain(kb.iter()) {
        match all.iter_mut().find(|x| (x.0 - k.0).abs() <= KNOT_TOL) {
            Some(hit) => hit.1 = hit.1.max(k.1),
            None => all.push(*k),
        }
    }
    let bring = |mut cv: Curve, own: &[(f64, usize)]| -> Result<Curve, &'static str> {
        for k in &all {
            let have = own.iter().find(|x| (x.0 - k.0).abs() <= KNOT_TOL).map_or(0, |x| x.1);
            let need = k.1.saturating_sub(have);
            if need > 0 {
                cv = c::insert_knot(&cv, k.0, need)?;
            }
        }
        Ok(cv)
    };
    a = bring(a, &ka)?;
    b = bring(b, &kb)?;
    if a.knots.len() != b.knots.len() || a.cvs.len() != b.cvs.len() {
        return Err("nurbs.err.tween_compat");
    }
    // rounding of the group's knots: one knot vector for both
    let worst = a.knots.iter().zip(&b.knots).fold(0.0_f64, |w, (x, y)| w.max((x - y).abs()));
    if worst > 1e-7 {
        return Err("nurbs.err.tween_compat");
    }
    b.knots = a.knots.clone();
    Ok((a, b))
}

/// `blend(a, b, t)`: a and b compatible.
pub fn blend(a: &Curve, b: &Curve, t: f64) -> Curve {
    let rational = a.w.is_some() || b.w.is_some();
    let cvs: Vec<[f64; 3]> =
        a.cvs.iter().enumerate().map(|(i, p)| v3(v::comb(p, 1.0 - t, b.cvs.get(i).unwrap_or(&[f64::NAN; 3]), t))).collect();
    let wt = |cv: &Curve, i: usize| cv.w.as_ref().map_or(1.0, |w| at(w, i));
    let w = rational.then(|| (0..a.cvs.len()).map(|i| (1.0 - t) * wt(a, i) + t * wt(b, i)).collect());
    Curve { deg: a.deg, knots: a.knots.clone(), cvs, w }
}

/// `alignDirection(a, b)`: b turned round when its far end is the nearer one to a's start. → (b, reversed)
pub fn align_direction(a: &Curve, b: &Curve) -> (Curve, bool) {
    let (sa, ea) = c::ends_of(a);
    let (sb, eb) = c::ends_of(b);
    let same = v::dist(&sa, &sb) + v::dist(&ea, &eb);
    let flip = v::dist(&sa, &eb) + v::dist(&ea, &sb);
    if flip < same - 1e-12 { (c::reverse(b), true) } else { (b.clone(), false) }
}

/// `lengthMap(c)`: s in [0, 1] to the parameter at that fraction of the arc length (a table of 1024 equal parameter steps, then Newton).
pub fn length_map(cv: &Curve) -> impl Fn(f64) -> f64 + '_ {
    let (a, b) = c::domain(cv);
    const N: usize = 1024;
    let us: Vec<f64> = (0..=N).map(|i| a + (b - a) * i as f64 / N as f64).collect();
    let mut cum = vec![0.0_f64];
    for i in 0..N {
        let last = cum.last().copied().unwrap_or(0.0);
        cum.push(last + c::arc_length(cv, Some(at(&us, i)), Some(at(&us, i.saturating_add(1)))));
    }
    let total = cum.last().copied().unwrap_or(0.0);
    move |s: f64| {
        if !(total > 0.0) {
            return a + (b - a) * s;
        }
        if s <= 0.0 {
            return a;
        }
        if s >= 1.0 {
            return b;
        }
        let want = s * total;
        let (mut lo, mut hi) = (0usize, N);
        while hi.saturating_sub(lo) > 1 {
            let m = lo.saturating_add(hi) >> 1;
            if at(&cum, m) <= want {
                lo = m;
            } else {
                hi = m;
            }
        }
        let (ul, uh, cl, ch) = (at(&us, lo), at(&us, hi), at(&cum, lo), at(&cum, hi));
        let mut u = ul + (uh - ul) * if ch > cl { (want - cl) / (ch - cl) } else { 0.0 };
        for _ in 0..3 {
            let fx = cl + c::arc_length(cv, Some(ul), Some(u)) - want;
            let d1 = c::derivs(cv, u, 1).get(1).copied().unwrap_or([f64::NAN; 3]);
            let sp = v::len(&d1);
            if fx.abs() < 1e-13 * total || !(sp > 1e-300) {
                break;
            }
            let un = u - fx / sp;
            u = uh.min(ul.max(un));
        }
        u
    }
}

/// What `tween(a, b, count, opts)` returns.
#[derive(Clone, Debug)]
pub struct Tweened {
    pub curves: Vec<Curve>,
    pub reversed: bool,
    pub deviation: f64,
    pub match_: String,
    pub tol: f64,
}
/// `tween`'s options (`{ match = 'param', refit = false, tol = 0, align = true }`).
#[derive(Clone, Debug)]
pub struct TweenOpts {
    pub match_: String,
    pub refit: bool,
    pub tol: f64,
    pub align: bool,
}
impl Default for TweenOpts {
    fn default() -> Self {
        Self { match_: "param".into(), refit: false, tol: 0.0, align: true }
    }
}

fn clean(cv: &Curve) -> Result<Curve, &'static str> {
    let deg = i64::try_from(cv.deg).unwrap_or(i64::MAX);
    c::clean_curve(deg, &cv.knots, &cv.cvs, cv.w.as_deref(), MAX_CVS, MAX_DEG)
}

/// `tween(a, b, count, { match, refit, tol, align })`: `count` curves at t = i / (count + 1), i = 1 … count.
pub fn tween(a: &Curve, b: &Curve, count: f64, o: &TweenOpts) -> Result<Tweened, &'static str> {
    if !(count.fract() == 0.0 && (1.0..=MAX_COUNT as f64).contains(&count)) {
        return Err("nurbs.err.tween_count");
    }
    let Some(count) = (1..=MAX_COUNT).find(|i| *i as f64 == count) else { return Err("nurbs.err.tween_count") };
    if o.match_ != "param" && o.match_ != "length" {
        return Err("nurbs.err.tween_match");
    }
    let a = clean(a)?;
    let mut b = clean(b)?;
    let mut reversed = false;
    if o.align {
        (b, reversed) = align_direction(&a, &b);
    }
    let size = size_of(&a).max(size_of(&b)).max(1e-9);
    let eps = if o.tol > 0.0 { o.tol } else { 1e-4 * size };
    let ts: Vec<f64> = (1..=count).map(|i| i as f64 / count.saturating_add(1) as f64).collect();
    let mut curves = Vec::new();
    let mut deviation = 0.0_f64;
    if o.match_ == "param" {
        let (ca, cb) = compatible(&a, &b)?;
        for t in &ts {
            let mut cv = blend(&ca, &cb, *t);
            if o.refit {
                let src = cv.clone();
                let (fit, dev) =
                    f::fit_to(&|s| c::point(&src, s), cv.deg, eps, cv.cvs.len().saturating_sub(1), 6, Some(cv.deg.saturating_add(1)))?;
                if fit.cvs.len() < cv.cvs.len() && dev <= eps {
                    deviation = deviation.max(dev);
                    cv = fit;
                }
            }
            curves.push(cv);
        }
    } else {
        let (ma, mb) = (length_map(&a), length_map(&b));
        let ((da0, da1), (db0, db1)) = (c::domain(&a), c::domain(&b));
        let pa = |s: f64| c::point(&a, da1.min(da0.max(ma(s))));
        let pb = |s: f64| c::point(&b, db1.min(db0.max(mb(s))));
        let p = a.deg.max(b.deg);
        for t in &ts {
            let start = p.saturating_add(1).max(a.cvs.len().max(b.cvs.len()));
            let (fit, dev) = f::fit_to(&|s| v3(v::comb(&pa(s), 1.0 - t, &pb(s), *t)), p, eps, 400, 6, Some(start))?;
            deviation = deviation.max(dev);
            curves.push(fit);
        }
    }
    Ok(Tweened { curves, reversed, deviation, match_: o.match_.clone(), tol: eps })
}

// ---------------------------------------------------------------------------------------------------------------------
// tween.js

fn binom(m: usize, i: usize) -> f64 {
    let mut r = 1.0;
    for j in 1..=i {
        r = r * (m as f64 - j as f64 + 1.0) / j as f64;
    }
    r
}

/// The spline read once: degree, control points, knots, weights.
struct Sp {
    degree: usize,
    ctrl: Vec<P2>,
    knots: Vec<f64>,
    weights: Option<Vec<f64>>,
}
fn sp_of(e: &Obj) -> Option<Sp> {
    let degree: usize = e.get("degree")?.as_f64().filter(|d| d.fract() == 0.0 && (1.0..=1e6).contains(d))?.to_string().parse().ok()?;
    let ctrl = e
        .get("ctrl")?
        .as_array()?
        .iter()
        .map(|q| P2::new(q.get("x").and_then(Value::as_f64).unwrap_or(f64::NAN), q.get("y").and_then(Value::as_f64).unwrap_or(f64::NAN)))
        .collect();
    let knots = e.get("knots")?.as_array()?.iter().map(|k| k.as_f64().unwrap_or(f64::NAN)).collect();
    let weights = e.get("weights").and_then(Value::as_array).map(|w| w.iter().map(|k| k.as_f64().unwrap_or(f64::NAN)).collect());
    Some(Sp { degree, ctrl, knots, weights })
}

/// A polynomial piece of the (rational) spline on [a, b]: the homogeneous control points of its Bezier form, from p + 1 samples.
fn bezier_piece(s: &Sp, a: f64, b: f64) -> Option<Vec<[f64; 4]>> {
    let (p, n) = (s.degree, s.ctrl.len());
    let h_at = |u: f64| -> [f64; 3] {
        // de Boor on the homogeneous control points
        let mut sp = p;
        while sp < n.saturating_sub(1) && u >= at(&s.knots, sp.saturating_add(1)) {
            sp = sp.saturating_add(1);
        }
        let mut d: Vec<[f64; 3]> = (0..=p)
            .map(|j| {
                let i = sp.saturating_sub(p).saturating_add(j);
                let q = s.ctrl.get(i).copied().unwrap_or(P2::new(f64::NAN, f64::NAN));
                let wt = s.weights.as_ref().map_or(1.0, |w| at(w, i));
                [q.x * wt, q.y * wt, wt]
            })
            .collect();
        for r in 1..=p {
            for j in (r..=p).rev() {
                let i = sp.saturating_sub(p).saturating_add(j);
                let top = i.saturating_add(p).saturating_add(1).saturating_sub(r);
                let den = at(&s.knots, top) - at(&s.knots, i);
                let al = if den == 0.0 { 0.0 } else { (u - at(&s.knots, i)) / den };
                let prev = d.get(j.saturating_sub(1)).copied().unwrap_or([f64::NAN; 3]);
                let cur = d.get(j).copied().unwrap_or([f64::NAN; 3]);
                if let Some(slot) = d.get_mut(j) {
                    *slot = [(1.0 - al) * prev[0] + al * cur[0], (1.0 - al) * prev[1] + al * cur[1], (1.0 - al) * prev[2] + al * cur[2]];
                }
            }
        }
        d.get(p).copied().unwrap_or([f64::NAN; 3])
    };
    let ts: Vec<f64> = (0..=p).map(|j| j as f64 / p as f64).collect();
    let am: Vec<Vec<f64>> = ts
        .iter()
        .map(|t| {
            (0..=p)
                .map(|i| {
                    binom(p, i)
                        * t.powi(i32::try_from(i).unwrap_or(i32::MAX))
                        * (1.0 - t).powi(i32::try_from(p.saturating_sub(i)).unwrap_or(i32::MAX))
                })
                .collect()
        })
        .collect();
    // the last sample is the end of the piece: use the limit from inside the span
    let h: Vec<Vec<f64>> = ts.iter().map(|t| h_at((b - 1e-13 * (b - a)).min(a + (b - a) * t)).to_vec()).collect();
    let x = v::solve(&am, &h)?;
    Some(x.iter().map(|r| [at(r, 0), at(r, 1), 0.0, at(r, 2)]).collect())
}

/// A periodic (closed control polygon) spline as one clamped curve: the Bezier pieces of its knot spans put end to end on the spline's
/// own parameter, then the break knots removed again.
fn clamp_periodic(s: &Sp) -> Option<Curve> {
    let (p, n) = (s.degree, s.ctrl.len());
    let mut brk: Vec<f64> = Vec::new();
    let mut pw: Vec<[f64; 4]> = Vec::new();
    for i in p..n {
        let (k0, k1) = (at(&s.knots, i), at(&s.knots, i.saturating_add(1)));
        if !(k1 - k0 > 1e-12) {
            continue;
        }
        let pc = bezier_piece(s, k0, k1)?;
        if brk.is_empty() {
            brk.push(k0);
            pw.extend(pc);
        } else {
            pw.extend(pc.into_iter().skip(1));
        }
        brk.push(k1);
    }
    let first = *brk.first()?;
    let last = *brk.last()?;
    let mut knots = vec![first; p.saturating_add(1)];
    for u in brk.iter().skip(1).take(brk.len().saturating_sub(2)) {
        for _ in 0..p {
            knots.push(*u);
        }
    }
    knots.extend(vec![last; p.saturating_add(1)]);
    let mut cv = c::from_h(p, &knots, &pw);
    let size = size_of(&cv).max(1e-9);
    for u in brk.iter().skip(1).take(brk.len().saturating_sub(2)) {
        // a knot that cannot be removed stays: a kink stays a kink
        cv = c::remove_knot(&cv, *u, p.saturating_sub(1), 1e-10 * size).curve;
    }
    Some(cv)
}

fn bulge_arc(a: P2, b: P2, bulge: f64) -> Result<Option<Curve>, &'static str> {
    let (cx, cy) = (b.x - a.x, b.y - a.y);
    let l = js::hypot(cx, cy);
    if l < 1e-12 {
        return Ok(None);
    }
    if bulge.abs() < 1e-12 {
        return Ok(Some(c::line(p3(a), p3(b))));
    }
    let th = 4.0 * bulge.jatan();
    let r = (l / (2.0 * (th / 2.0).jsin())).abs();
    let off = (l / 2.0) / (th / 2.0).jtan();
    let ctr = [(a.x + b.x) / 2.0 - (cy / l) * off, (a.y + b.y) / 2.0 + (cx / l) * off, 0.0];
    let a0 = (a.y - ctr[1]).jatan2(a.x - ctr[0]);
    c::arc(ctr, [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], r, a0, a0 + th).map(Some)
}

/// `curveOf(e)`: a cc-nurbs curve for a line, arc, circle, polyline (with arcs) or spline, else None.
pub fn curve_of(e: &Entity) -> Result<Option<Curve>, &'static str> {
    match &e.geo {
        Geo::Line(l) => Ok((js::hypot(l.x2 - l.x1, l.y2 - l.y1) > 1e-12).then(|| c::line([l.x1, l.y1, 0.0], [l.x2, l.y2, 0.0]))),
        Geo::Arc(a) => {
            let mut a1 = a.a1;
            if !a1.is_finite() || !a.a0.is_finite() {
                // the JavaScript's loop would not end
                return Ok(None);
            }
            while a1 <= a.a0 {
                a1 += TAU;
            }
            c::arc([a.cx, a.cy, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], a.r, a.a0, a1).map(Some)
        }
        Geo::Circle(k) => {
            if k.r > 0.0 {
                c::circle([k.cx, k.cy, 0.0], [0.0, 0.0, 1.0], k.r).map(Some)
            } else {
                Ok(None)
            }
        }
        Geo::Poly(pl) => {
            let n = pl.pts.len();
            let mut segs: Vec<Curve> = Vec::new();
            let upto = n.saturating_add(usize::from(pl.is_closed()));
            for i in 0..upto.saturating_sub(1) {
                let (Some(a), Some(b)) = (pl.pts.get(i), pl.pts.get(i.saturating_add(1).checked_rem(n).unwrap_or(0))) else { continue };
                let bulge = a.b.filter(|x| *x != 0.0 && !x.is_nan()).unwrap_or(0.0);
                if let Some(s) = bulge_arc(a.p(), b.p(), bulge)? {
                    segs.push(s);
                }
            }
            match segs.len() {
                0 => Ok(None),
                1 => Ok(segs.pop()),
                _ => {
                    let m = pl.pts.iter().fold(f64::NEG_INFINITY, |m, q| js::max(m, q.x.abs() + q.y.abs()));
                    c::join(&segs, 1e-7 * (1.0 + m)).map(Some)
                }
            }
        }
        _ => {
            let o = e.to_obj();
            if o.get("type").and_then(Value::as_str) != Some("spline") || !valid(&o) {
                return Ok(None);
            }
            let Some(s) = sp_of(&o) else { return Ok(None) };
            if js::truthy(o.get("periodic")) {
                return Ok(clamp_periodic(&s));
            }
            Ok(Some(Curve { deg: s.degree, knots: s.knots.clone(), cvs: s.ctrl.iter().map(|q| p3(*q)).collect(), w: s.weights.clone() }))
        }
    }
}

/// `splineOf(c)`: a cc-nurbs curve in the drawing plane as `{ type: 'spline', degree, closed: false, ctrl, knots, weights? }`, or None above degree 5.
pub fn spline_of(cv: &Curve) -> Option<Obj> {
    if cv.deg > 5 || cv.deg < 1 {
        return None;
    }
    let mut o = Obj::new();
    o.insert("type".into(), "spline".into());
    o.insert("degree".into(), Value::from(u64::try_from(cv.deg).unwrap_or(u64::MAX)));
    o.insert("closed".into(), Value::Bool(false));
    o.insert("ctrl".into(), Value::Array(cv.cvs.iter().map(|q| pt(P2::new(at(q, 0), at(q, 1)))).collect()));
    o.insert("knots".into(), Value::Array(cv.knots.iter().map(|k| num(*k)).collect()));
    if let Some(w) = cv.w.as_ref().filter(|w| w.iter().any(|x| (x - 1.0).abs() > 1e-12)) {
        o.insert("weights".into(), Value::Array(w.iter().map(|k| num(*k)).collect()));
    }
    valid(&o).then_some(o)
}

/// What `tweenObjects` returns on success.
#[derive(Clone, Debug)]
pub struct TweenSplines {
    pub splines: Vec<Obj>,
    pub reversed: bool,
    pub deviation: f64,
    pub match_: String,
    pub tol: f64,
}
/// `tweenObjects(a, b, count, { match, refit, tol })`: the splines between two objects, or the error word.
pub fn tween_objects(a: &Entity, b: &Entity, count: f64, o: &TweenOpts) -> Result<TweenSplines, &'static str> {
    let (ca, cb) = match (curve_of(a), curve_of(b)) {
        (Ok(Some(x)), Ok(Some(y))) => (x, y),
        _ => return Err("type"),
    };
    let r = tween(&ca, &cb, count, &TweenOpts { align: true, ..o.clone() })?;
    let splines: Vec<Obj> = r.curves.iter().filter_map(spline_of).collect();
    if splines.len() != r.curves.len() {
        return Err("degree");
    }
    Ok(TweenSplines { splines, reversed: r.reversed, deviation: r.deviation, match_: r.match_, tol: r.tol })
}
