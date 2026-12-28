//! nurbs/tools.js — cc-nurbs (0.8 SU.747b): the commands a host's Surfaces tools and panel call. Ported from
//! `modelcraft-v0.17.0/app/nurbs/tools.js` (shipped unchanged by ModelCraft and PartCraft): the helpers of the commands
//! that stand on the surface, curve, trim and fit modules only: moving control points (MW.772: `pole_frame`, `move_poles`,
//! `moved_net`, `max_move`), the border curves of a surface (`surface_border`, `loop_area`), the room a surface needs to be
//! bent at an edge (`room_to_match`), the trim test on an edge (`edge_trimmed`), how far two curves stay apart
//! (`farthest`), and the small option and knot helpers. The commands that read or write a patch set (`run`, `panel`, the
//! stitch, fill, patch, sweep and net commands) stand on `doc.js` and the modules under it (`solid.js`, `continuity.js`,
//! `match.js`, `sheet.js`, `mutual.js`, `ssi.js`, `nfill.js` ...), which are not in the Rust tree.

use crate::js;
use crate::nurbs_basis::greville;
use crate::nurbs_curve::{self as c, Curve};
use crate::nurbs_fit as f;
use crate::nurbs_surface::{self as s, Surface};
use crate::nurbs_trim::{self as t, Fail, FailVar, Trim};
use crate::nurbs_vec as v;

type P3 = [f64; 3];

/// The directions a control point can be moved along.
pub const POLE_DIRS: [&str; 6] = ["u", "v", "n", "x", "y", "z"];

fn add(a: P3, b: P3) -> P3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn mul(a: P3, x: f64) -> P3 {
    [a[0] * x, a[1] * x, a[2] * x]
}
fn norm(a: P3) -> P3 {
    let r = v::norm(&a);
    [r[0], r[1], r[2]]
}
fn len(a: P3) -> f64 {
    v::len(&a)
}
fn dist(a: P3, b: P3) -> f64 {
    v::dist(&a, &b)
}

/// `usePts(o)`: the options carry points to go through (and the size is not asked for by width).
pub fn use_pts(points: usize, size: Option<&str>) -> bool {
    points > 0 && (size.is_none() || size == Some("points"))
}
/// `useWidth(o)`: a width is given (and the size is not asked for by points).
pub fn use_width(width: f64, size: Option<&str>) -> bool {
    width > 0.0 && (size.is_none() || size == Some("width"))
}
/// `rankOf(w)`: the number in a continuity name (`G2` is 2): `+String(w).slice(1)`.
pub fn rank_of(w: &str) -> f64 {
    let rest: String = w.chars().skip(1).collect();
    let tr = rest.trim();
    if tr.is_empty() { 0.0 } else { tr.parse::<f64>().unwrap_or(f64::NAN) }
}
/// `round(v)`: to 1e-4.
pub fn round4(x: f64) -> f64 {
    js::round(x * 1e4) / 1e4
}
/// `at(c, f)`: the curve parameter a fraction along its domain.
pub fn at(cv: &Curve, fr: f64) -> f64 {
    let (a, b) = c::domain(cv);
    a + (b - a) * fr
}
/// `clamped(n, p)`: a clamped knot vector for `n` control points of degree `p`, uniform inside over 0..1.
pub fn clamped(n: usize, p: usize) -> Vec<f64> {
    let mut u = vec![0.0; p + 1];
    for i in 1..n.saturating_sub(p) {
        u.push(i as f64 / (n - p) as f64);
    }
    u.extend(std::iter::repeat_n(1.0, p + 1));
    u
}

/// `farthest(c, d)`: how far curve `c` stays from curve `d`, sampled.
pub fn farthest(cv: &Curve, d: &Curve) -> f64 {
    let mut m = 0.0;
    let (a, b) = c::domain(cv);
    for k in 0..=16 {
        m = js::max(m, c::closest_param(d, c::point(cv, a + (b - a) * k as f64 / 16.0), None).2);
    }
    m
}

fn code(e: &'static str) -> Fail {
    Fail::new(e)
}

/// One group of picked control points and the points that lie on them (a cone's tip): they move together.
#[derive(Clone, Debug, PartialEq)]
pub struct PoleGroup {
    pub picked: Vec<[usize; 2]>,
    pub members: Vec<[usize; 2]>,
}

fn is_int(x: f64) -> bool {
    x.is_finite() && x == x.trunc()
}

/// `poleGroups(s, poles)`: the picked poles, and with each the poles that lie on it.
pub fn pole_groups(sf: &Surface, poles: &[[f64; 2]]) -> Result<Vec<PoleGroup>, Fail> {
    let nu = sf.cvs.len();
    let nv = sf.cvs[0].len();
    if poles.is_empty() {
        return Err(code("nurbs.err.pole_none"));
    }
    let tol = 1e-9 * s::size(sf);
    // which group holds a pole already (by index into `groups`)
    let mut taken: std::collections::HashMap<(usize, usize), usize> = std::collections::HashMap::new();
    let mut groups: Vec<PoleGroup> = Vec::new();
    for p in poles {
        let (fi, fj) = (p[0], p[1]);
        if !is_int(fi) || !is_int(fj) || fi < 0.0 || fj < 0.0 || fi >= nu as f64 || fj >= nv as f64 {
            return Err(code("nurbs.err.pole_bad"));
        }
        let (i, j) = (fi as usize, fj as usize);
        if let Some(&gi) = taken.get(&(i, j)) {
            if !groups[gi].picked.iter().any(|q| q[0] == i && q[1] == j) {
                groups[gi].picked.push([i, j]);
            }
            continue;
        }
        let gi = groups.len();
        let mut g = PoleGroup { picked: vec![[i, j]], members: Vec::new() };
        for a in 0..nu {
            for b in 0..nv {
                if dist(sf.cvs[a][b], sf.cvs[i][j]) <= tol && !taken.contains_key(&(a, b)) {
                    g.members.push([a, b]);
                    taken.insert((a, b), gi);
                }
            }
        }
        groups.push(g);
    }
    Ok(groups)
}

/// `poleDir(s, i, j, dir)`: the unit direction of one pole, or None when the net has none there.
fn pole_dir(sf: &Surface, i: usize, j: usize, dir: &str) -> Option<P3> {
    match dir {
        "x" => return Some([1.0, 0.0, 0.0]),
        "y" => return Some([0.0, 1.0, 0.0]),
        "z" => return Some([0.0, 0.0, 1.0]),
        _ => {}
    }
    if dir == "n" {
        let gu = greville(&sf.knots_u, sf.deg_u, sf.cvs.len());
        let gv = greville(&sf.knots_v, sf.deg_v, sf.cvs[0].len());
        return Some(s::normal(sf, gu[i], gv[j]));
    }
    let (a, b) = if dir == "u" {
        (sf.cvs[(i + 1).min(sf.cvs.len() - 1)][j], sf.cvs[i.saturating_sub(1)][j])
    } else {
        (sf.cvs[i][(j + 1).min(sf.cvs[0].len() - 1)], sf.cvs[i][j.saturating_sub(1)])
    };
    let d = [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    if len(d) > 1e-9 * s::size(sf) { Some(norm(d)) } else { None }
}

/// `groupDir(s, g, dir)`: one direction for a group, the mean of its poles' directions.
fn group_dir(sf: &Surface, g: &PoleGroup, dir: &str) -> Option<P3> {
    let mut sum = [0.0, 0.0, 0.0];
    for m in &g.members {
        if let Some(d) = pole_dir(sf, m[0], m[1], dir) {
            sum = add(sum, d);
        }
    }
    if len(sum) > 1e-9 { Some(norm(sum)) } else { None }
}

/// Where a handle for some poles sits and which way its arrows point (None where there is no direction).
#[derive(Clone, Debug, PartialEq)]
pub struct PoleFrame {
    pub origin: P3,
    pub u: Option<P3>,
    pub v: Option<P3>,
    pub n: Option<P3>,
}

/// `poleFrame(s, poles)`.
pub fn pole_frame(sf: &Surface, poles: &[[f64; 2]]) -> Result<PoleFrame, Fail> {
    let groups = pole_groups(sf, poles)?;
    let mut origin = [0.0, 0.0, 0.0];
    for g in &groups {
        origin = add(origin, sf.cvs[g.picked[0][0]][g.picked[0][1]]);
    }
    let mut out = PoleFrame { origin: mul(origin, 1.0 / groups.len() as f64), u: None, v: None, n: None };
    for dir in ["u", "v", "n"] {
        let mut sum = [0.0, 0.0, 0.0];
        for g in &groups {
            if let Some(d) = group_dir(sf, g, dir) {
                sum = add(sum, d);
            }
        }
        let r = if len(sum) > 1e-9 { Some(norm(sum)) } else { None };
        match dir {
            "u" => out.u = r,
            "v" => out.v = r,
            _ => out.n = r,
        }
    }
    Ok(out)
}

/// The report of [`move_poles`].
#[derive(Clone, Debug, PartialEq)]
pub struct MoveReport {
    pub picked: usize,
    pub moved: usize,
    pub dir: String,
    pub distance: f64,
    /// The furthest the surface itself moved, at the same (u, v).
    pub max: f64,
}

/// `movePoles(s, poles, dir, distance)`: the picked control points moved `distance` mm along `dir`.
pub fn move_poles(sf: &Surface, poles: &[[f64; 2]], dir: &str, distance: f64) -> Result<(Surface, MoveReport), Fail> {
    let m = moved_net(sf, poles, dir, distance)?;
    let report = MoveReport {
        picked: m.groups.iter().map(|g| g.picked.len()).sum(),
        moved: m.moved.len(),
        dir: dir.to_string(),
        distance: m.distance,
        max: max_move(sf, &m.surface, &m.moved),
    };
    Ok((m.surface, report))
}

/// The result of [`moved_net`].
#[derive(Clone, Debug)]
pub struct MovedNet {
    pub surface: Surface,
    pub groups: Vec<PoleGroup>,
    pub moved: Vec<[usize; 2]>,
    pub distance: f64,
}

/// `movedNet(s, poles, dir, distance)`: the move itself, not measured.
pub fn moved_net(sf: &Surface, poles: &[[f64; 2]], dir: &str, distance: f64) -> Result<MovedNet, Fail> {
    if !POLE_DIRS.contains(&dir) {
        return Err(code("nurbs.err.pole_bad"));
    }
    if !distance.is_finite() || distance.abs() > 1e6 {
        return Err(code("nurbs.err.pole_value"));
    }
    let groups = pole_groups(sf, poles)?;
    let mut cvs = sf.cvs.clone();
    let mut moved = Vec::new();
    for g in &groups {
        let Some(u) = group_dir(sf, g, dir) else {
            return Err(Fail::with("nurbs.err.pole_dir", vec![("dir", FailVar::Text(dir.to_uppercase()))]));
        };
        for m in &g.members {
            cvs[m[0]][m[1]] = add(sf.cvs[m[0]][m[1]], mul(u, distance));
            moved.push(*m);
        }
    }
    Ok(MovedNet { surface: Surface { cvs, ..sf.clone() }, groups, moved, distance })
}

/// `maxMove(a, b, moved)`: the furthest a point of the surface moved, sampled over the part the moved poles reach, then
/// the best place searched again.
pub fn max_move(a: &Surface, b: &Surface, moved: &[[usize; 2]]) -> f64 {
    let lo_i = |k: usize| moved.iter().map(|m| m[k]).min().unwrap_or(0);
    let hi_i = |k: usize| moved.iter().map(|m| m[k]).max().unwrap_or(0);
    let (u0, u1) = (a.knots_u[lo_i(0)], a.knots_u[hi_i(0) + a.deg_u + 1]);
    let (v0, v1) = (a.knots_v[lo_i(1)], a.knots_v[hi_i(1) + a.deg_v + 1]);
    let at = |u: f64, vv: f64| dist(s::point(a, u, vv), s::point(b, u, vv));
    let places = |ks: &[f64], lo: f64, hi: f64| -> Vec<f64> {
        let mut k: Vec<f64> = vec![lo];
        k.extend(ks.iter().copied().filter(|x| *x > lo && *x < hi));
        k.push(hi);
        let mut uniq: Vec<f64> = Vec::new();
        for x in k {
            if !uniq.contains(&x) {
                uniq.push(x);
            }
        }
        let n = js::max(2.0, js::min(16.0, (96.0 / (uniq.len() as f64 - 1.0)).ceil())) as usize;
        let mut out = Vec::new();
        for i in 0..uniq.len().saturating_sub(1) {
            for q in 0..n {
                out.push(uniq[i] + (uniq[i + 1] - uniq[i]) * q as f64 / n as f64);
            }
        }
        out.push(hi);
        out
    };
    let us = places(&a.knots_u, u0, u1);
    let vs = places(&a.knots_v, v0, v1);
    let (mut best, mut bu, mut bv) = (0.0, u0, v0);
    for &u in &us {
        for &vv in &vs {
            let e = at(u, vv);
            if e > best {
                best = e;
                bu = u;
                bv = vv;
            }
        }
    }
    let (mut hu, mut hv) = ((u1 - u0) / 32.0, (v1 - v0) / 32.0);
    for _it in 0..80 {
        let mut went = false;
        for (du, dv) in [(hu, 0.0), (-hu, 0.0), (0.0, hv), (0.0, -hv)] {
            let u = js::max(u0, js::min(u1, bu + du));
            let vv = js::max(v0, js::min(v1, bv + dv));
            let e = at(u, vv);
            if e > best {
                best = e;
                bu = u;
                bv = vv;
                went = true;
            }
        }
        if !went {
            hu /= 2.0;
            hv /= 2.0;
        }
    }
    best
}

/// `loopArea(c)`: the area a closed run of points goes round (Newell: the size of its area vector).
pub fn loop_area(cv: &Curve) -> f64 {
    let p = c::tessellate(cv, 0.05, 4096).points;
    let mut n = [0.0, 0.0, 0.0];
    for i in 0..p.len() {
        n = add(n, v::cross(p[i], p[(i + 1) % p.len()]));
    }
    len(n) / 2.0
}

/// A border curve of a surface: the curve, its kind (`fit` or `side`) and, for a fit, how far it strays.
#[derive(Clone, Debug)]
pub struct BorderPiece {
    pub curve: Curve,
    pub kind: &'static str,
    pub deviation: Option<f64>,
}

/// `surfaceBorder(s, trim, { tol, holes })`: a surface's border: its trim loop fitted, else its four edges (a zero-length
/// one and the two sides of a seam are no border).
pub fn surface_border(sf: &Surface, trim: Option<&Trim>, tol: f64, holes: bool) -> Result<Vec<BorderPiece>, Fail> {
    let mut out: Vec<BorderPiece> = Vec::new();
    let lp = |l: &[[f64; 2]]| -> Result<BorderPiece, Fail> {
        let mut pts: Vec<P3> = t::on_surface(sf, l, tol / 4.0, 512).iter().map(|x| x.p).collect();
        let first = pts[0];
        pts.push(first);
        let (curve, dev) = f::curve_from_polyline(&pts, tol, std::f64::consts::PI / 6.0).map_err(code)?;
        Ok(BorderPiece { curve, kind: "fit", deviation: Some(dev) })
    };
    let outer_cut = trim.and_then(|tr| tr.outer.as_ref()).filter(|o| !t::whole_patch(sf, o));
    if let Some(o) = outer_cut {
        out.push(lp(o)?);
    } else {
        let mut e: Vec<Curve> = Vec::new();
        for name in ["u0", "u1", "v0", "v1"] {
            e.push(s::edge_curve(sf, name).map_err(code)?);
        }
        let flat: Vec<bool> = e.iter().map(|cv| c::arc_length(cv, None, None) <= tol).collect();
        let seam = |i: usize, j: usize| {
            !flat[i]
                && !flat[j]
                && [0.0, 0.25, 0.5, 0.75, 1.0].iter().all(|tt| {
                    let (a, b) = c::domain(&e[i]);
                    c::closest_param(&e[j], c::point(&e[i], a + (b - a) * tt), None).2 <= tol
                })
        };
        let drop = [seam(0, 1), seam(0, 1), seam(2, 3), seam(2, 3)];
        for (i, cv) in e.iter().enumerate() {
            if !flat[i] && !drop[i] {
                out.push(BorderPiece { curve: cv.clone(), kind: "side", deviation: None });
            }
        }
    }
    if let (true, Some(tr)) = (holes, trim) {
        for h in &tr.holes {
            out.push(lp(h)?);
        }
    }
    Ok(out)
}

/// `roomToMatch(s, level)`: the surface made ready to be bent at its rail edges: a profile direction of degree 1 or with
/// few control points is raised to a smooth degree and given knots (both exact: the shape is not changed).
pub fn room_to_match(sf: &Surface, level: f64) -> Result<Surface, Fail> {
    let mut sf = sf.clone();
    let deg = if level >= 2.0 { 5 } else { 3 };
    if sf.deg_u < deg {
        sf = s::elevate(&sf, 'u', deg - sf.deg_u).map_err(code)?;
    }
    while (sf.cvs.len() as f64) < 2.0 * level + 3.0 {
        let mut ks: Vec<f64> = Vec::new();
        for x in &sf.knots_u {
            if !ks.contains(x) {
                ks.push(*x);
            }
        }
        let (mut at, mut w) = (0.0, 0.0);
        for i in 0..ks.len().saturating_sub(1) {
            if ks[i + 1] - ks[i] > w {
                w = ks[i + 1] - ks[i];
                at = (ks[i] + ks[i + 1]) / 2.0;
            }
        }
        sf = s::insert_knot(&sf, 'u', at, 1).map_err(code)?;
    }
    Ok(sf)
}

/// `edgeTrimmed(it, edge)`: is any of this edge cut off by the surface's trim? (looked at just inside the edge)
pub fn edge_trimmed(sf: &Surface, trim: Option<&Trim>, edge: &str) -> Result<bool, Fail> {
    if trim.is_none() {
        return Ok(false);
    }
    let e = s::edge_params(sf, edge).map_err(code)?;
    let (ua, ub) = if e.dir == 'u' { s::domain_u(sf) } else { s::domain_v(sf) };
    let inside = e.fixed + f64::from(e.inward) * (ub - ua) * 1e-4;
    for k in 1..16 {
        let tt = e.a + (e.b - e.a) * k as f64 / 16.0;
        let ok = if e.dir == 'u' { t::contains(sf, trim, inside, tt) } else { t::contains(sf, trim, tt, inside) };
        if !ok {
            return Ok(true);
        }
    }
    Ok(false)
}

// ------------------------------------------------------------------------------------------------ MW.259: curves from edges
// (`arcOnCircle` and `chain` are functions of curve.js the edge helpers stand on; the Rust curve module has neither yet.)

/// A circle `{ c, n, r }` a model edge lies on.
#[derive(Clone, Copy, Debug)]
pub struct Circ {
    pub c: P3,
    pub n: P3,
    pub r: f64,
}

/// `arcOnCircle({ c, n, r }, a, at, b, closed)`: the exact arc of a model edge that lies on a circle: from `a` to `b`
/// through `at` (closed: the whole circle, started at `a`).
pub fn arc_on_circle(circ: &Circ, a: P3, at: P3, b: P3, closed: bool) -> Result<Curve, Fail> {
    use crate::jsmath::JsMath;
    let nn = norm(circ.n);
    let flat = |p: P3| {
        let vv = [p[0] - circ.c[0], p[1] - circ.c[1], p[2] - circ.c[2]];
        let d = v::dot(&vv, &nn);
        [vv[0] - nn[0] * d, vv[1] - nn[1] * d, vv[2] - nn[2] * d]
    };
    let va = flat(a);
    if !(circ.r > 0.0) || !(len(va) > 1e-9 * circ.r) {
        return Err(code("nurbs.err.arc"));
    }
    let x = norm(va);
    let mut y = v::cross(nn, x);
    if closed {
        return c::arc(circ.c, x, y, circ.r, 0.0, 2.0 * std::f64::consts::PI).map_err(code);
    }
    let angle = |p: P3, y: P3| {
        let vv = flat(p);
        let t = v::dot(&vv, &y).jatan2(v::dot(&vv, &x));
        if t < 0.0 { t + 2.0 * std::f64::consts::PI } else { t }
    };
    if angle(at, y) > angle(b, y) {
        y = mul(y, -1.0);
    }
    c::arc(circ.c, x, y, circ.r, 0.0, angle(b, y)).map_err(code)
}

/// One run of joined curves: the curve and the indices of the pieces, in order.
#[derive(Clone, Debug)]
pub struct Run {
    pub curve: Curve,
    pub members: Vec<usize>,
}

/// `chain(curves, tol)`: join whatever meets end to end, in any order and either way round; one run for each (a closed
/// run is closed); a curve that touches nothing comes back as it is.
pub fn chain(curves: &[Curve], tol: f64) -> Result<Vec<Run>, Fail> {
    let ends: Vec<(P3, P3)> = curves.iter().map(c::ends_of).collect();
    let mut used = vec![false; curves.len()];
    let mut out = Vec::new();
    let closed_at = |a: P3, b: P3| dist(a, b) <= tol;
    for first in 0..curves.len() {
        if used[first] {
            continue;
        }
        used[first] = true;
        let mut run: Vec<(usize, bool)> = vec![(first, false)];
        let (mut head, mut tail) = (ends[first].0, ends[first].1);
        for side in ["tail", "head"] {
            while !(closed_at(head, tail) && (run.len() > 1 || side == "tail")) {
                let p = if side == "tail" { tail } else { head };
                let mut hit: Option<(usize, bool)> = None;
                let mut i = 0;
                while i < curves.len() && hit.is_none() {
                    if !used[i] && !closed_at(ends[i].0, ends[i].1) {
                        if dist(p, ends[i].0) <= tol {
                            hit = Some((i, true));
                        } else if dist(p, ends[i].1) <= tol {
                            hit = Some((i, false));
                        }
                    }
                    i += 1;
                }
                let Some((hi, at_start)) = hit else { break };
                used[hi] = true;
                let far = if at_start { ends[hi].1 } else { ends[hi].0 };
                if side == "tail" {
                    run.push((hi, !at_start));
                    tail = far;
                } else {
                    run.insert(0, (hi, at_start));
                    head = far;
                }
            }
        }
        let list: Vec<Curve> = run.iter().map(|&(i, flip)| if flip { c::reverse(&curves[i]) } else { curves[i].clone() }).collect();
        let curve = if list.len() > 1 { c::join(&list, tol).map_err(code)? } else { list[0].clone() };
        out.push(Run { curve, members: run.iter().map(|x| x.0).collect() });
    }
    Ok(out)
}

/// An edge a host hands over: a line, a circular edge (with its circle) or a run of points.
#[derive(Clone, Debug)]
pub struct EdgeIn {
    /// `line`, `circle` or anything else (a polyline).
    pub kind: String,
    pub a: P3,
    pub at: P3,
    pub b: P3,
    pub circ: Option<Circ>,
    pub closed: bool,
    pub points: Vec<P3>,
}

/// One edge as a curve: its kind (`line`, `arc`, `circle` or `fit`), radius and, for a fit, how far it strays.
#[derive(Clone, Debug)]
pub struct EdgePiece {
    pub curve: Curve,
    pub kind: &'static str,
    pub radius: Option<f64>,
    pub deviation: Option<f64>,
}

/// `edgeCurveOf(e, tol)`: one edge a host handed over as a curve.
pub fn edge_curve_of(e: &EdgeIn, tol: f64) -> Result<EdgePiece, Fail> {
    if e.kind == "line" {
        return Ok(EdgePiece { curve: c::line(e.a, e.b), kind: "line", radius: None, deviation: None });
    }
    if let (true, Some(circ)) = (e.kind == "circle", e.circ.as_ref()) {
        return Ok(EdgePiece {
            curve: arc_on_circle(circ, e.a, e.at, e.b, e.closed)?,
            kind: if e.closed { "circle" } else { "arc" },
            radius: Some(circ.r),
            deviation: None,
        });
    }
    let (curve, dev) = f::curve_from_polyline(&e.points, tol, std::f64::consts::PI / 6.0).map_err(code)?;
    Ok(EdgePiece { curve, kind: "fit", radius: None, deviation: Some(dev) })
}

// ------------------------------------------------------------------------------------------------ commands on a patch set (nurbs/doc.js)

use crate::nurbs_doc::{self as dc, Doc, Geom};
use crate::nurbs_onsurface as os;
use serde_json::{Value, json};

fn no_item(id: &str) -> Fail {
    Fail::with("nurbs.err.no_item", vec![("id", FailVar::Text(id.to_string()))])
}
/// `addNew(doc, kind, g, name)`: the geometry added as a new item; the new document and its id.
pub fn add_new(doc: &Doc, geom: Geom, name: &str) -> (Doc, String) {
    dc::add(doc, geom, name, None)
}
/// `replaced(doc, id, g)`: the item's geometry replaced.
pub fn replaced(doc: &Doc, id: &str, geom: Geom) -> Result<Doc, Fail> {
    dc::replace(doc, id, geom)
}
/// `geo(doc, id, 'curve')`: the curve of an item (`nurbs.err.no_item` when there is none or it is a surface).
pub fn geo_curve<'a>(doc: &'a Doc, id: &str) -> Result<&'a Curve, Fail> {
    dc::item(doc, id).and_then(|i| i.curve()).ok_or_else(|| no_item(id))
}
/// `geo(doc, id, 'surface')`.
pub fn geo_surface<'a>(doc: &'a Doc, id: &str) -> Result<&'a Surface, Fail> {
    dc::item(doc, id).and_then(|i| i.surface()).ok_or_else(|| no_item(id))
}

/// A neighbour of a rail: a surface and one of its edges.
#[derive(Clone, Debug, PartialEq)]
pub struct RailNb {
    pub surface: String,
    pub edge: String,
}

/// `railNeighbour(doc, id, rail, given, tol)` (MW.1379): the given neighbour, or the first surface of the document with an edge
/// lying on the rail (both ways round); `None` when there is none.
pub fn rail_neighbour(doc: &Doc, id: &str, rail: &Curve, given: Option<(&str, &str)>, tol: f64) -> Result<Option<RailNb>, Fail> {
    if let Some((gs, ge)) = given {
        match dc::item(doc, gs) {
            Some(it) if it.is_surface() && gs != id => {}
            _ => return Err(no_item(gs)),
        }
        if !crate::nurbs_continuity::EDGES.contains(&ge) {
            return Err(Fail::new("nurbs.err.edge"));
        }
        return Ok(Some(RailNb { surface: gs.to_string(), edge: ge.to_string() }));
    }
    for it in dc::surfaces(doc) {
        if it.id == id {
            continue;
        }
        let Some(sf) = it.surface() else { continue };
        for e in crate::nurbs_continuity::EDGES {
            let cv = s::edge_curve(sf, e).map_err(code)?;
            if farthest(rail, &cv) <= tol && farthest(&cv, rail) <= tol {
                return Ok(Some(RailNb { surface: it.id.clone(), edge: e.to_string() }));
            }
        }
    }
    Ok(None)
}

/// A face Extend surface goes up to: a surface and its trim.
#[derive(Clone, Debug)]
pub struct ExtendFace {
    pub surface: Surface,
    pub trim: Option<Trim>,
}
/// What Extend surface is to go up to.
#[derive(Clone, Debug)]
pub enum ExtendTarget {
    Plane { o: [f64; 3], n: [f64; 3] },
    Surfaces(Vec<ExtendFace>),
    Curve(Curve),
}
/// The options `extendTarget` reads.
#[derive(Clone, Debug)]
pub struct ExtendOpts<'a> {
    /// `x`, `y`, `z` or `pick`.
    pub against: &'a str,
    /// `Number(o.planeAt)`.
    pub plane_at: f64,
    /// The surface being extended.
    pub surface: &'a str,
    /// `o.target`: an item or solid id, `{ surfaces: [{ surface, trim }] }` or `{ plane: { o, n } }`.
    pub target: &'a Value,
}

fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|x| x != 0.0 && !x.is_nan()),
        Value::String(s) => !s.is_empty(),
        _ => true,
    }
}
fn vec3_of(v: &Value) -> Option<[f64; 3]> {
    let a = v.as_array()?;
    if a.len() != 3 {
        return None;
    }
    let mut o = [0.0; 3];
    for k in 0..3 {
        let x = a[k].as_f64()?;
        if !x.is_finite() {
            return None;
        }
        o[k] = x;
    }
    Some(o)
}

/// `extendTarget(doc, o)` (MW.1624): what Extend surface is to go up to.
pub fn extend_target(doc: &Doc, o: &ExtendOpts) -> Result<ExtendTarget, Fail> {
    if o.against != "pick" {
        let i = ["x", "y", "z"].iter().position(|a| *a == o.against);
        let at = o.plane_at;
        let Some(i) = i.filter(|_| at.is_finite() && at.abs() <= 1e6) else { return Err(Fail::new("nurbs.err.extend_opt")) };
        let mut axis = [0.0; 3];
        let mut point = [0.0; 3];
        axis[i] = 1.0;
        point[i] = at;
        return Ok(ExtendTarget::Plane { o: point, n: axis });
    }
    let t = o.target;
    if let Some(ts) = t.as_str() {
        if ts == o.surface {
            return Err(Fail::new("nurbs.err.extend_self"));
        }
        let face = |i: &dc::Item| -> Option<ExtendFace> { i.surface().map(|sf| ExtendFace { surface: sf.clone(), trim: i.trim.clone() }) };
        let it = dc::item(doc, ts);
        let body = crate::nurbs_solid::solid(doc, ts).or_else(|| it.and_then(|_| crate::nurbs_solid::solid_of(doc, ts)));
        if let Some(b) = body {
            if b.faces.iter().any(|f| f == o.surface) {
                return Err(Fail::new("nurbs.err.extend_self"));
            }
            let faces = crate::nurbs_solid::faces_of(doc, &b.id)?;
            return Ok(ExtendTarget::Surfaces(faces.into_iter().filter_map(face).collect()));
        }
        if let Some(it) = it {
            if let Some(cv) = it.curve() {
                return Ok(ExtendTarget::Curve(cv.clone()));
            }
            if let Some(f) = face(it) {
                return Ok(ExtendTarget::Surfaces(vec![f]));
            }
        }
        return Err(Fail::new("nurbs.err.extend_target"));
    }
    if let Some(list) = t.get("surfaces").and_then(|x| x.as_array())
        && !list.is_empty()
        && list.len() <= 2000
    {
        let mut out = Vec::new();
        for f in list {
            let surface = crate::nurbs_json::clean_surface(&f["surface"], c::MAX_CVS)?;
            let trim = if truthy(&f["trim"]) { crate::nurbs_json::clean_trim(&f["trim"], &surface)? } else { None };
            out.push(ExtendFace { surface, trim });
        }
        return Ok(ExtendTarget::Surfaces(out));
    }
    if let Some(p) = t.get("plane")
        && let (Some(po), Some(pn)) = (vec3_of(&p["o"]), vec3_of(&p["n"]))
        && js::hypot(&pn) > 1e-9
    {
        return Ok(ExtendTarget::Plane { o: po, n: pn });
    }
    if truthy(&t["mesh"]) {
        return Err(Fail::new("nurbs.err.extend_mesh"));
    }
    Err(Fail::new("nurbs.err.extend_target"))
}

/// `closingSet(doc)`: the shown surfaces when together they close into one solid, else `None`.
pub fn closing_set(doc: &Doc) -> Option<Vec<String>> {
    let list: Vec<&dc::Item> = dc::surfaces(doc).into_iter().filter(|i| !i.hidden).collect();
    if list.len() < 2 || list.len() > 120 {
        return None;
    }
    let faces: Vec<crate::nurbs_solid::SewFace> = list
        .iter()
        .filter_map(|i| {
            i.surface().map(|sf| crate::nurbs_solid::SewFace {
                item: crate::nurbs_brep::Item { surface: sf.clone(), trim: i.trim.clone() },
                id: i.id.clone(),
                open_at: None,
            })
        })
        .collect();
    match crate::nurbs_solid::sew(&faces, &crate::nurbs_solid::SewOpts::default()) {
        Ok(sw) if sw.closed => Some(list.iter().map(|i| i.id.clone()).collect()),
        _ => None,
    }
}

/// The picked face of `onSurfaceCurve`'s `o.face`: a part face handed over by the host.
#[derive(Clone, Debug)]
pub struct HostFace {
    pub surface: Surface,
    pub trim: Option<Trim>,
    pub name: Option<String>,
}
/// The options `onSurfaceCurve` reads.
#[derive(Clone, Debug, Default)]
pub struct OnSurfaceOpts {
    pub surface: Option<String>,
    pub face: Option<HostFace>,
    /// An item made this way: it is rebuilt in place.
    pub curve: Option<String>,
    pub uv: Vec<[f64; 2]>,
    pub tol: f64,
    pub closed: bool,
    pub start_to: Option<String>,
    pub start_match: Option<String>,
    pub end_to: Option<String>,
    pub end_match: Option<String>,
    pub name: Option<String>,
}
/// `report` of `onSurfaceCurve`.
#[derive(Clone, Debug)]
pub struct OnSurfaceReport {
    pub points: usize,
    pub closed: bool,
    pub deviation: f64,
    pub tol: f64,
    pub length: f64,
    pub face: bool,
    pub joints: Vec<os::Joint>,
}

/// `onSurfaceCurve(doc, o, words)` (MW.755): a curve drawn on a surface of the set, or on a part face handed over by the host
/// (added to the set in the same step). `words`: the name template (`Curve on {surface}`).
pub fn on_surface_curve(doc: &Doc, o: &OnSurfaceOpts, words: Option<&str>) -> Result<(Doc, String, OnSurfaceReport), Fail> {
    let template = words.unwrap_or("Curve on {surface}");
    let mut out = doc.clone();
    let mut sid = o.surface.clone().filter(|x| !x.is_empty());
    let mut face = false;
    if sid.is_none()
        && let Some(f) = &o.face
    {
        let nm = f.name.clone().filter(|x| !x.is_empty()).unwrap_or_else(|| "Face".to_string());
        let (d1, id) = dc::add(&out, Geom::Surface(f.surface.clone()), &nm, None);
        out = match &f.trim {
            Some(tr) => dc::set_trim(&d1, &id, Some(&crate::nurbs_json::trim_json(tr)))?,
            None => d1,
        };
        sid = Some(id);
        face = true;
    }
    let Some(sid) = sid else {
        return Err(Fail::with("nurbs.err.need", vec![("kind", FailVar::Text("surface".to_string())), ("n", FailVar::Num(1.0))]));
    };
    let surf = geo_surface(&out, &sid)?.clone();
    let own = o.curve.as_deref();
    let end = |to: &Option<String>, cont: &Option<String>| -> Result<Option<(Curve, String, &'static str)>, Fail> {
        let Some(to) = to.as_deref().filter(|x| !x.is_empty()) else { return Ok(None) };
        let mut parts = to.split('.');
        let (id, sub) = (parts.next().unwrap_or(""), parts.next());
        if Some(id) == own || !matches!(sub, Some("start" | "end")) {
            return Err(Fail::new("nurbs.err.onsurf_match_self"));
        }
        let cv = geo_curve(&out, id)?.clone();
        let cont = match cont.as_deref() {
            Some("G0") => "G0",
            Some("G2") => "G2",
            _ => "G1",
        };
        Ok(Some((cv, sub.unwrap_or("").to_string(), cont)))
    };
    let st = end(&o.start_to, &o.start_match)?;
    let en = end(&o.end_to, &o.end_match)?;
    let sm = st.as_ref().map(|(cv, e, ct)| os::EndMatch { curve: cv, end: e, cont: ct });
    let em = en.as_ref().map(|(cv, e, ct)| os::EndMatch { curve: cv, end: e, cont: ct });
    let r = os::fit_on_surface(&surf, &o.uv, o.tol, o.closed, sm.as_ref(), em.as_ref())?;
    let existing = own.filter(|id| dc::item(&out, id).is_some_and(|i| i.is_curve()));
    let id = match existing {
        Some(id) => {
            out = replaced(&out, id, Geom::Curve(r.curve.clone()))?;
            id.to_string()
        }
        None => {
            let sname = dc::item(&out, &sid).map(|i| i.name.clone()).filter(|n| !n.is_empty()).unwrap_or_else(|| sid.clone());
            let nm = match &o.name {
                Some(n) if !n.is_empty() => n.clone(),
                _ => template.replace("{surface}", &sname),
            };
            let (d2, id) = add_new(&out, Geom::Curve(r.curve.clone()), &nm);
            out = d2;
            id
        }
    };
    let on = json!({ "surface": sid, "uv": r.uv, "closed": r.closed, "tol": o.tol, "startTo": o.start_to, "startMatch": o.start_match, "endTo": o.end_to, "endMatch": o.end_match });
    out = dc::set_on(&out, &id, &on)?;
    let report = OnSurfaceReport {
        points: r.uv.len(),
        closed: r.closed,
        deviation: r.deviation,
        tol: o.tol,
        length: r.length,
        face,
        joints: r.joints.clone(),
    };
    Ok((out, id, report))
}

/// One face a host hands over to Edge curves: whether it is flat and its edges.
#[derive(Clone, Debug)]
pub struct HostFaceEdges {
    pub flat: bool,
    pub edges: Vec<EdgeIn>,
}
/// What a host hands to `edgeCurves`: loose edges, faces and the words for the names.
#[derive(Clone, Debug, Default)]
pub struct EdgeHost {
    pub edges: Vec<EdgeIn>,
    pub faces: Vec<HostFaceEdges>,
    /// Overrides of the default words (`line`, `arc`, `circle`, `fit`, `side`, `joined`, `border`).
    pub names: Vec<(String, String)>,
}
/// The options `edgeCurves` reads.
#[derive(Clone, Debug)]
pub struct EdgeCurveOpts {
    pub tol: f64,
    pub holes: bool,
    /// Surfaces of the set whose borders are taken.
    pub surfaces: Vec<String>,
}
/// `report` of `edgeCurves`.
#[derive(Clone, Debug, PartialEq)]
pub struct EdgeReport {
    pub count: usize,
    pub closed: usize,
    pub edges: usize,
    pub radii: Vec<f64>,
    pub fitted: usize,
    pub max_deviation: f64,
    pub holes_left: usize,
}

/// `edgeCurves(doc, o, host)` (MW.259): plain curves from the borders of picked surfaces and from the edges and faces a host
/// hands over; edges that meet end to end become one curve. The new document, the ids made and the report.
pub fn edge_curves(doc: &Doc, o: &EdgeCurveOpts, host: Option<&EdgeHost>) -> Result<(Doc, Vec<String>, EdgeReport), Fail> {
    let word = |k: &str, d: &str| -> String {
        host.and_then(|h| h.names.iter().rev().find(|(n, _)| n == k).map(|(_, v)| v.clone())).unwrap_or_else(|| d.to_string())
    };
    let names = [
        ("line", word("line", "Line")),
        ("arc", word("arc", "Arc")),
        ("circle", word("circle", "Circle")),
        ("fit", word("fit", "Edge curve")),
        ("side", word("side", "Border")),
    ];
    let joined = word("joined", "Joined edges");
    let border = word("border", "Border");
    let name_of = |k: &str| names.iter().find(|(n, _)| *n == k).map(|(_, v)| v.clone()).unwrap_or_default();
    let tol = o.tol;
    let join_tol = js::max(tol, 1e-3);
    let mut made: Vec<(Curve, String)> = Vec::new();
    let mut radii: Vec<f64> = Vec::new();
    let mut fitted: Vec<f64> = Vec::new();
    let mut edges = 0usize;
    let mut left = 0usize;
    let mut note = |pieces: &[&EdgePiece]| {
        for p in pieces {
            edges += 1;
            if let Some(r) = p.radius.filter(|r| *r != 0.0) {
                let rr = round4(r);
                if !radii.contains(&rr) {
                    radii.push(rr);
                }
            }
            if p.kind == "fit" {
                fitted.push(p.deviation.unwrap_or(f64::NAN));
            }
        }
    };
    let named = |p: &EdgePiece| -> String {
        match p.radius.filter(|r| *r != 0.0) {
            Some(r) => format!("{} R{}", name_of(p.kind), js::num_str(round4(r))),
            None => name_of(p.kind),
        }
    };
    let mut loose: Vec<EdgePiece> = Vec::new();
    for e in host.map(|h| h.edges.as_slice()).unwrap_or(&[]) {
        loose.push(edge_curve_of(e, tol)?);
    }
    note(&loose.iter().collect::<Vec<_>>());
    let curves: Vec<Curve> = loose.iter().map(|p| p.curve.clone()).collect();
    for run in chain(&curves, join_tol)? {
        let nm = if run.members.len() > 1 { joined.clone() } else { named(&loose[run.members[0]]) };
        made.push((run.curve, nm));
    }
    for face in host.map(|h| h.faces.as_slice()).unwrap_or(&[]) {
        let mut pieces: Vec<EdgePiece> = Vec::new();
        for e in &face.edges {
            pieces.push(edge_curve_of(e, tol)?);
        }
        let pc: Vec<Curve> = pieces.iter().map(|p| p.curve.clone()).collect();
        let mut runs = chain(&pc, join_tol)?;
        if face.flat && !o.holes && runs.len() > 1 {
            let area: Vec<f64> = runs.iter().map(|r| loop_area(&r.curve)).collect();
            let mx = area.iter().copied().fold(f64::NEG_INFINITY, js::max);
            let big = area.iter().position(|a| *a == mx).unwrap_or(0);
            left += runs.len() - 1;
            runs = vec![runs.swap_remove(big)];
        }
        for run in runs {
            note(&run.members.iter().map(|&i| &pieces[i]).collect::<Vec<_>>());
            let nm = if run.members.len() > 1 { border.clone() } else { named(&pieces[run.members[0]]) };
            made.push((run.curve, nm));
        }
    }
    for id in &o.surfaces {
        let it = dc::item(doc, id).filter(|i| i.is_surface()).ok_or_else(|| no_item(id))?;
        let sf = it.surface().ok_or_else(|| no_item(id))?;
        let pieces = surface_border(sf, it.trim.as_ref(), tol, o.holes)?;
        for p in &pieces {
            edges += 1;
            if p.kind == "fit" {
                fitted.push(p.deviation.unwrap_or(f64::NAN));
            }
        }
        let base = if it.name.is_empty() { it.id.clone() } else { it.name.clone() };
        for (i, p) in pieces.iter().enumerate() {
            let suffix = if pieces.len() > 1 { format!(" {}", i + 1) } else { String::new() };
            made.push((p.curve.clone(), format!("{border} {base}{suffix}")));
        }
    }
    if made.is_empty() {
        return Err(Fail::new("nurbs.err.edges_none"));
    }
    let mut out = doc.clone();
    let mut ids = Vec::new();
    for (cv, nm) in &made {
        let (d2, id) = dc::add(&out, Geom::Curve(cv.clone()), nm, None);
        out = d2;
        ids.push(id);
    }
    let closed = made
        .iter()
        .filter(|(cv, _)| {
            let (a0, b0) = c::ends_of(cv);
            v::dist(&a0, &b0) <= join_tol
        })
        .count();
    let max_dev = if fitted.is_empty() { 0.0 } else { fitted.iter().copied().fold(f64::NEG_INFINITY, js::max) };
    Ok((
        out,
        ids.clone(),
        EdgeReport { count: ids.len(), closed, edges, radii, fitted: fitted.len(), max_deviation: max_dev, holes_left: left },
    ))
}

/// `joinSet(doc, ids)`: the surfaces made one solid; any solid that holds one of them is dissolved first.
pub fn join_set(doc: &Doc, ids: &[String]) -> Result<Doc, Fail> {
    let mut out = doc.clone();
    let hold: Vec<String> =
        crate::nurbs_solid::solids(&out).iter().filter(|b| b.faces.iter().any(|f| ids.contains(f))).map(|b| b.id.clone()).collect();
    for id in hold {
        out = crate::nurbs_solid::remove_solid(&out, &id, false)?;
    }
    Ok(crate::nurbs_solid::add_solid(&out, ids, &crate::nurbs_solid::AddSolidOpts::default())?.0)
}

// ------------------------------------------------------------------------------------------------ MW.1723: stitched sheets

use crate::nurbs_sheet as sh;
use crate::nurbs_solid as so;

/// The sheet-module view of a document item.
pub fn sheet_item_of(it: &dc::Item) -> Option<sh::SheetItem> {
    Some(sh::SheetItem { surface: it.surface()?.clone(), trim: it.trim.clone(), name: it.name.clone(), id: it.id.clone(), open_at: None })
}

/// `sheetGroups(doc, items)`: the index lists of `items` that are faces of one stitched sheet (`joinedTo` counts them as joined,
/// whatever the gap); across an opened edge the faces of one sheet do not count as joined (MW.1724).
pub fn sheet_groups(doc: &Doc, items: &[sh::SheetItem]) -> Result<Vec<Vec<usize>>, Fail> {
    let mut out: Vec<Vec<usize>> = Vec::new();
    for h in so::shells(doc) {
        let idx: Vec<usize> = (0..items.len()).filter(|i| h.faces.contains(&items[*i].id)).collect();
        let groups: Vec<Vec<usize>> = if h.open.is_empty() {
            vec![idx]
        } else {
            let sub: Vec<sh::SheetItem> = idx.iter().map(|i| items[*i].clone()).collect();
            sh::edge_groups(&sub, h.tol.filter(|t| *t != 0.0).unwrap_or(so::TOL))?
                .into_iter()
                .map(|g| g.into_iter().map(|k| idx[k]).collect())
                .collect()
        };
        out.extend(groups);
    }
    out.retain(|g| g.len() > 1);
    Ok(out)
}

/// What [`joins_of`] finds.
#[derive(Clone, Debug)]
pub struct Joins {
    pub joined: usize,
    pub open: usize,
    pub group: Vec<i64>,
    pub groups: usize,
    pub neighbours: Vec<Vec<sh::Neighbour>>,
}

/// `joinsOf(items, tol)`: how the surfaces join within `tol`: the count of shared edges and of free stretches, and the separate
/// groups of faces.
pub fn joins_of(items: &[sh::SheetItem], tol: f64) -> Result<Joins, Fail> {
    let an = sh::sheet_of(items, &sh::SheetOpts { tol, orient: false })?;
    let mut pairs: Vec<((usize, usize), [usize; 2])> = Vec::new();
    for e in &an.shared {
        let key = (e.a.min(e.b), e.a.max(e.b));
        let at = match pairs.iter().position(|p| p.0 == key) {
            Some(i) => i,
            None => {
                pairs.push((key, [0, 0]));
                pairs.len() - 1
            }
        };
        pairs[at].1[if e.a < e.b { 0 } else { 1 }] += 1;
    }
    let mut group = vec![-1i64; items.len()];
    let mut groups = 0usize;
    for s0 in 0..items.len() {
        if group[s0] >= 0 {
            continue;
        }
        let mut q = vec![s0];
        group[s0] = groups as i64;
        while let Some(x) = q.pop() {
            for n in &an.neighbours[x] {
                if group[n.face] < 0 {
                    group[n.face] = groups as i64;
                    q.push(n.face);
                }
            }
        }
        groups += 1;
    }
    Ok(Joins { joined: pairs.iter().map(|p| p.1[0].max(p.1[1])).sum(), open: an.runs.len(), group, groups, neighbours: an.neighbours })
}

/// `keepSheets(before, after, grew)`: after any other command a sheet keeps the faces that are still there (and the pieces a
/// face was cut into, `grew`), leaves out those that went into a solid, and says again whether it is closed when a face of it
/// changed. (The JS tells a changed face by object identity; here by equal content.)
pub fn keep_sheets(before: &Doc, after: &Doc, grew: &std::collections::HashMap<String, Vec<String>>) -> Doc {
    if so::shells(before).is_empty() {
        return after.clone();
    }
    let same_doc = format!("{:?}", before.items) == format!("{:?}", after.items)
        && before.solids.as_ref().map(|s| s.len()) == after.solids.as_ref().map(|s| s.len());
    if same_doc {
        return after.clone();
    }
    let none: Vec<String> = Vec::new();
    let mut list: Vec<dc::ShellRec> = Vec::new();
    for h in so::shells(before) {
        let faces: Vec<String> = h
            .faces
            .iter()
            .flat_map(|f| std::iter::once(f.clone()).chain(grew.get(f).unwrap_or(&none).iter().cloned()).collect::<Vec<_>>())
            .filter(|f| dc::item(after, f).is_some() && so::solid_of(after, f).is_none())
            .collect();
        if faces.len() < 2 {
            continue;
        }
        let mut closed = h.closed;
        let mut open: Vec<so::OpenPair> = Vec::new();
        for r in &h.open {
            let mut cand = vec![r.clone()];
            for s in 0..2 {
                let who = if s == 0 { &r.0 } else { &r.1 };
                for p in grew.get(who).unwrap_or(&none) {
                    let mut q = [r.0.clone(), r.1.clone()];
                    q[s] = p.clone();
                    q.sort();
                    cand.push((q[0].clone(), q[1].clone(), None));
                }
            }
            open.extend(cand.into_iter().filter(|c| faces.contains(&c.0) && faces.contains(&c.1)));
        }
        if !open.is_empty() {
            closed = false;
        } else {
            let changed = faces.len() != h.faces.len()
                || faces.iter().any(|f| format!("{:?}", dc::item(after, f)) != format!("{:?}", dc::item(before, f)));
            if changed {
                let items: Option<Vec<sh::SheetItem>> = faces.iter().map(|f| dc::item(after, f).and_then(sheet_item_of)).collect();
                closed = match items.map(|it| joins_of(&it, h.tol.filter(|t| *t != 0.0).unwrap_or(so::TOL))) {
                    Some(Ok(j)) => j.open == 0,
                    _ => false,
                };
            }
        }
        list.push(dc::ShellRec { faces, closed, open, ..h.clone() });
    }
    so::with_shells(after, list)
}

/// The options of [`unstitch`]: two faces per edge, and where each edge was clicked.
#[derive(Clone, Debug, Default)]
pub struct UnstitchOpts {
    pub faces: Vec<String>,
    pub at: Vec<Option<P3>>,
}

/// One body [`unstitch`] opened.
#[derive(Clone, Debug, PartialEq)]
pub struct UnstitchBody {
    pub id: String,
    pub name: String,
    pub faces: usize,
    pub edges: usize,
    pub runs: usize,
    pub parts: usize,
}

/// The report of [`unstitch`].
#[derive(Clone, Debug, PartialEq)]
pub struct UnstitchReport {
    pub opened: usize,
    pub bodies: Vec<UnstitchBody>,
    pub face_ids: Vec<String>,
}

fn text2(code: &'static str, a: (&'static str, &str), b: (&'static str, FailVar)) -> Fail {
    Fail::with(code, vec![(a.0, FailVar::Text(a.1.to_string())), b])
}

/// `unstitch(doc, o)` (MW.1724): open the edge between two faces of a sheet or solid.
pub fn unstitch(doc: &Doc, o: &UnstitchOpts) -> Result<(Doc, UnstitchReport), Fail> {
    let f = &o.faces;
    if f.is_empty() || f.len() % 2 == 1 {
        return Err(Fail::new("nurbs.err.unstitch_none"));
    }
    let mut out = doc.clone();
    let mut opened = 0usize;
    let mut touched: Vec<String> = Vec::new();
    for i in (0..f.len()).step_by(2) {
        let pair = [f[i].clone(), f[i + 1].clone()];
        let mut its: Vec<&dc::Item> = Vec::new();
        for id in &pair {
            match dc::item(&out, id) {
                Some(it) if it.surface().is_some() => its.push(it),
                _ => return Err(no_item(id)),
            }
        }
        let nm: Vec<String> = its.iter().map(|it| if it.name.is_empty() { it.id.clone() } else { it.name.clone() }).collect();
        // the body of each face: a solid, else a sheet
        let body_of = |id: &str| -> Option<(String, String, Vec<String>, Option<f64>, Vec<so::OpenPair>, bool)> {
            if let Some(b) = so::solid_of(&out, id) {
                return Some((b.id.clone(), b.name.clone(), b.faces.clone(), None, Vec::new(), true));
            }
            so::shell_with(&out, id).map(|h| (h.id.clone(), h.name.clone(), h.faces.clone(), h.tol, h.open.clone(), false))
        };
        let bodies = [body_of(&pair[0]), body_of(&pair[1])];
        if let Some(l) = bodies.iter().position(|b| b.is_none()) {
            return Err(Fail::with("nurbs.err.unstitch_loose", vec![("name", FailVar::Text(nm[l].clone()))]));
        }
        if pair[0] == pair[1] {
            return Err(Fail::with("nurbs.err.unstitch_one_face", vec![("name", FailVar::Text(nm[0].clone()))]));
        }
        let (Some(b0), Some(b1)) = (bodies[0].clone(), bodies[1].clone()) else { return Err(Fail::new("nurbs.err.unstitch_loose")) };
        if b0.0 != b1.0 {
            return Err(Fail::with(
                "nurbs.err.unstitch_two",
                vec![("a", FailVar::Text(nm[0].clone())), ("b", FailVar::Text(nm[1].clone()))],
            ));
        }
        let (body_id, body_name, body_faces, body_tol, body_open, is_solid) = b0;
        let mut xy = pair.clone();
        xy.sort();
        let (x, y) = (xy[0].clone(), xy[1].clone());
        let (Some(ix), Some(iy)) = (dc::item(&out, &x).and_then(sheet_item_of), dc::item(&out, &y).and_then(sheet_item_of)) else {
            return Err(no_item(&x));
        };
        let tol = if is_solid { so::TOL } else { body_tol.filter(|t| *t != 0.0).unwrap_or(so::TOL) };
        let st = sh::open_stretches(&ix, &iy, tol).unwrap_or_default();
        if st.is_empty() {
            return Err(Fail::with(
                "nurbs.err.unstitch_no_edge",
                vec![("a", FailVar::Text(nm[0].clone())), ("b", FailVar::Text(nm[1].clone()))],
            ));
        }
        let mut k: Option<i64> = None;
        if st.len() > 1 {
            let Some(Some(p)) = o.at.get(i / 2) else {
                return Err(Fail::with(
                    "nurbs.err.unstitch_which",
                    vec![("a", FailVar::Text(nm[0].clone())), ("b", FailVar::Text(nm[1].clone())), ("n", FailVar::Num(st.len() as f64))],
                ));
            };
            if !p.iter().all(|x| x.is_finite()) {
                return Err(Fail::with(
                    "nurbs.err.unstitch_which",
                    vec![("a", FailVar::Text(nm[0].clone())), ("b", FailVar::Text(nm[1].clone())), ("n", FailVar::Num(st.len() as f64))],
                ));
            }
            let d: Vec<f64> = st.iter().map(|pts| pts.iter().map(|q| dist(*q, *p)).fold(f64::INFINITY, f64::min)).collect();
            let mut best = 0usize;
            for (n, dd) in d.iter().enumerate() {
                if *dd < d[best] {
                    best = n;
                }
            }
            k = Some(best as i64);
        }
        let rec: so::OpenPair = (x.clone(), y.clone(), k);
        let had: Vec<so::OpenPair> = if is_solid { Vec::new() } else { body_open };
        if had.iter().any(|r| r.0 == x && r.1 == y && (r.2.is_none() || k.is_none() || r.2 == k)) {
            return Err(text2("nurbs.err.unstitch_already", ("a", &nm[0]), ("b", FailVar::Text(nm[1].clone()))));
        }
        let sheet_id;
        if is_solid {
            let base = so::remove_solid(&out, &body_id, false)?;
            sheet_id = so::next_shell_id(&base);
            let mut list = so::shells(&base).to_vec();
            list.push(dc::ShellRec {
                id: sheet_id.clone(),
                name: if body_name.is_empty() { body_id.clone() } else { body_name.clone() },
                faces: body_faces.clone(),
                closed: false,
                tol: None,
                open: vec![rec],
            });
            out = so::with_shells(&base, list);
        } else {
            sheet_id = body_id.clone();
            let mut open = had;
            open.push(rec);
            let list: Vec<dc::ShellRec> = so::shells(&out)
                .iter()
                .map(|h| if h.id == body_id { dc::ShellRec { closed: false, open: open.clone(), ..h.clone() } } else { h.clone() })
                .collect();
            out = so::with_shells(&out, list);
        }
        if !touched.contains(&sheet_id) {
            touched.push(sheet_id);
        }
        opened += 1;
    }
    let mut bodies: Vec<UnstitchBody> = Vec::new();
    for id in &touched {
        let Some(h) = so::shell(&out, id) else { continue };
        let items: Vec<sh::SheetItem> = h.faces.iter().filter_map(|x| dc::item(&out, x).and_then(sheet_item_of)).collect();
        let marked = sh::mark_open(&items, std::slice::from_ref(h), h.tol.filter(|t| *t != 0.0).unwrap_or(so::TOL), None);
        let j = joins_of(&marked, h.tol.filter(|t| *t != 0.0).unwrap_or(so::TOL))?;
        bodies.push(UnstitchBody {
            id: id.clone(),
            name: h.name.clone(),
            faces: h.faces.len(),
            edges: h.open.len(),
            runs: j.open,
            parts: j.groups,
        });
    }
    let face_ids = bodies.iter().flat_map(|b| so::shell(&out, &b.id).map(|h| h.faces.clone()).unwrap_or_default()).collect();
    Ok((out, UnstitchReport { opened, bodies, face_ids }))
}

// ------------------------------------------------------------------------------------------------ MW.348 / MW.1379 / MW.1538: matched edges

use crate::nurbs_continuity as gc;
use crate::nurbs_match as mt;
use std::collections::HashMap;

/// Patch with a continuity for each of its four boundary curves (picking order = v0, v1, u0, u1 of the Coons surface).
pub const COONS_EDGES: [&str; 4] = ["v0", "v1", "u0", "u1"];

/// One edge of a matched surface, as the patch and sweep tables list it.
#[derive(Clone, Debug, PartialEq)]
pub struct MatchRow {
    pub index: usize,
    pub edge: String,
    pub want: String,
    pub neighbour: Option<RailNb>,
    /// What the edge measures now (`G0` ... `G3`), when measured.
    pub got: Option<String>,
    pub gap_before: Option<f64>,
    pub gap: Option<f64>,
    pub angle: Option<f64>,
    pub dk: Option<f64>,
    pub rel: Option<f64>,
    pub note: Option<String>,
}

impl MatchRow {
    fn new(index: usize, edge: &str, want: &str) -> MatchRow {
        MatchRow {
            index,
            edge: edge.to_string(),
            want: want.to_string(),
            neighbour: None,
            got: None,
            gap_before: None,
            gap: None,
            angle: None,
            dk: None,
            rel: None,
            note: None,
        }
    }
}

fn rank_s(w: &str) -> f64 {
    w.get(1..).and_then(|x| x.trim().parse::<f64>().ok()).unwrap_or(f64::NAN)
}

fn surface_of<'a>(doc: &'a Doc, id: &str) -> Result<&'a Surface, Fail> {
    dc::item(doc, id).and_then(|i| i.surface()).ok_or_else(|| no_item(id))
}

fn code_g(e: &'static str) -> Fail {
    Fail::new(e)
}

/// `matchRows(out, id, surf, rows, corners)`: each row's edge of `surf` matched to its neighbour's edge (the one matchSurface
/// does) and kept as a link.
pub fn match_rows(out: &Doc, id: &str, surf: &Surface, rows: &[&MatchRow], corners: bool) -> Result<(Doc, Surface), Fail> {
    let mut surf = surf.clone();
    let mut done: Vec<String> = Vec::new();
    for r in rows {
        let Some(nb) = &r.neighbour else { continue };
        let across = corners && done.iter().any(|e| e.as_bytes()[0] != r.edge.as_bytes()[0]);
        let target = surface_of(out, &nb.surface)?;
        let o = mt::MatchOpts { continuity: r.want.clone(), keep_ends: across, ..mt::MatchOpts::default() };
        surf = mt::match_surface(&surf, &r.edge, target, &nb.edge, &o)?.surface;
        if !done.contains(&r.edge) {
            done.push(r.edge.clone());
        }
    }
    let mut out = out.clone();
    if !rows.is_empty() {
        out = dc::replace(&out, id, Geom::Surface(surf.clone()))?;
    }
    for r in rows {
        if let Some(nb) = &r.neighbour {
            out = dc::link(&out, id, &r.edge, &nb.surface, &nb.edge, &r.want)?;
        }
    }
    Ok((out, surf))
}

/// `measureRows(out, surf, rows)`: what each row's edge measures against its neighbour now: reached, gap, angle, curvature
/// difference, and why it is less than asked.
pub fn measure_rows(out: &Doc, surf: &Surface, rows: &mut [MatchRow]) -> Result<(), Fail> {
    for r in rows.iter_mut() {
        let Some(nb) = r.neighbour.clone() else {
            r.got = Some("G0".into());
            r.note = if r.want == "G0" { None } else { Some(r.note.clone().unwrap_or_else(|| "no_neighbour".into())) };
            continue;
        };
        let m = gc::surface_edge(surf, &r.edge, surface_of(out, &nb.surface)?, &nb.edge, 33, &gc::TOL).map_err(code_g)?;
        r.got = Some(m.cls.to_string());
        r.gap = Some(m.gap);
        r.angle = Some(m.angle);
        r.dk = Some(m.dk.max);
        r.rel = Some(m.rel);
        if rank_s(if m.cls == "none" { "G0" } else { m.cls }) < rank_s(&r.want) {
            r.note = Some("short".into());
        }
    }
    Ok(())
}

/// What [`sweep_match`] gives back.
#[derive(Clone, Debug)]
pub struct SweepMatch {
    pub doc: Doc,
    pub rails: Vec<MatchRow>,
    pub moved: f64,
}

/// `sweepMatch(doc, out, id, rails, want, given, tol)` (MW.1379): after a sweep, the edges that run along the rails (u0 = where
/// the profile starts, u1 = where it ends) are matched to the surfaces those rails lie on. `None`: nothing asked, nothing found.
pub fn sweep_match(
    out: &Doc,
    id: &str,
    rails: &[Curve],
    want: &[String],
    given: &[Option<(String, String)>],
    tol: f64,
) -> Result<Option<SweepMatch>, Fail> {
    for w in want {
        if !["G0", "G1", "G2"].contains(&w.as_str()) {
            return Err(Fail::new("nurbs.err.continuity"));
        }
    }
    let before = surface_of(out, id)?.clone();
    let reach = tol.max(gc::TOL.g0);
    let mut rows: Vec<MatchRow> = Vec::new();
    for (i, rail) in rails.iter().enumerate() {
        let mut edge = if i > 0 { "u1" } else { "u0" };
        let mut off = false;
        if rails.len() == 1 {
            let d0 = farthest(rail, &s::edge_curve(&before, "u0").map_err(code_g)?);
            let d1 = farthest(rail, &s::edge_curve(&before, "u1").map_err(code_g)?);
            if d0 > 10.0 * reach && d1 < d0 {
                edge = "u1";
            }
            off = d0.min(d1) > 10.0 * reach;
        }
        let mut r = MatchRow::new(i + 1, edge, want.get(i).map(|x| x.as_str()).unwrap_or("G0"));
        let g = given.get(i).and_then(|x| x.as_ref()).map(|(a, b)| (a.as_str(), b.as_str()));
        let Some(n) = rail_neighbour(out, id, rail, g, reach)? else {
            rows.push(r);
            continue;
        };
        if off {
            if r.want != "G0" {
                r.note = Some("off_rail".into());
            }
            rows.push(r);
            continue;
        }
        let nit = dc::item(out, &n.surface).ok_or_else(|| no_item(&n.surface))?;
        if edge_trimmed(surface_of(out, &n.surface)?, nit.trim.as_ref(), &n.edge)? {
            if r.want != "G0" {
                return Err(Fail::with("nurbs.err.sweep_edge_trimmed", vec![("n", FailVar::Num(r.index as f64))]));
            }
            rows.push(r);
            continue;
        }
        r.gap_before = Some(gc::surface_edge(&before, edge, surface_of(out, &n.surface)?, &n.edge, 33, &gc::TOL).map_err(code_g)?.gap);
        r.neighbour = Some(n);
        rows.push(r);
    }
    if !rows.iter().any(|r| r.neighbour.is_some() || r.want != "G0") {
        return Ok(None);
    }
    let asked: Vec<usize> = (0..rows.len())
        .filter(|k| rows[*k].neighbour.is_some() && (rows[*k].want != "G0" || rows[*k].gap_before.unwrap_or(0.0) > 1e-9))
        .collect();
    let level = asked.iter().map(|k| rank_s(&rows[*k].want)).fold(0.0, f64::max);
    let mut surf = if level > 0.0 { room_to_match(&before, level)? } else { before.clone() };
    let askedrows: Vec<&MatchRow> = asked.iter().map(|k| &rows[*k]).collect();
    let (mut out, ns) = match_rows(out, id, &surf, &askedrows, false)?;
    surf = ns;
    for (k, r) in rows.iter().enumerate() {
        if let (Some(nb), false) = (&r.neighbour, asked.contains(&k)) {
            out = dc::link(&out, id, &r.edge, &nb.surface, &nb.edge, &r.want)?;
        }
    }
    measure_rows(&out, &surf, &mut rows)?;
    let mut moved = 0.0f64;
    if !asked.is_empty() {
        let ((a0, a1), (b0, b1)) = (s::domain_u(&before), s::domain_v(&before));
        let ((c0, c1), (d0, d1)) = (s::domain_u(&surf), s::domain_v(&surf));
        for i in 0..=16 {
            for j in 0..=16 {
                let (x, y) = (i as f64 / 16.0, j as f64 / 16.0);
                moved = moved.max(dist(
                    s::point(&before, a0 + (a1 - a0) * x, b0 + (b1 - b0) * y),
                    s::point(&surf, c0 + (c1 - c0) * x, d0 + (d1 - d0) * y),
                ));
            }
        }
    }
    Ok(Some(SweepMatch { doc: out, rails: rows, moved }))
}

/// `patchMatch(doc, out, id, want, given, edges)` (MW.348): every edge above G0 matched to the neighbour found on it (given, or
/// the document surface edge lying on the boundary), the opposite pair first. The measured table is the result.
pub fn patch_match(
    out: &Doc,
    id: &str,
    want: &[String],
    given: &[Option<(String, String)>],
    edges: &[&str],
) -> Result<(Doc, Vec<MatchRow>), Fail> {
    let surf = surface_of(out, id)?.clone();
    let mut rows: Vec<MatchRow> =
        edges.iter().enumerate().map(|(i, e)| MatchRow::new(i + 1, e, want.get(i).map(|x| x.as_str()).unwrap_or("G0"))).collect();
    let near = |a: &Curve, b: &Curve| -> f64 {
        let mut m = 0.0f64;
        let (lo, hi) = c::domain(a);
        for k in 0..=8 {
            m = m.max(c::closest_param(b, c::point(a, lo + (hi - lo) * k as f64 / 8.0), None).2);
        }
        m
    };
    let tol = gc::TOL.g0;
    for (i, r) in rows.iter_mut().enumerate() {
        if r.want == "G0" {
            continue;
        }
        if let Some(Some((gs, ge))) = given.get(i) {
            if !gs.is_empty() && !ge.is_empty() {
                r.neighbour = Some(RailNb { surface: gs.clone(), edge: ge.clone() });
                continue;
            }
        }
        let mine = s::edge_curve(&surf, &r.edge).map_err(code_g)?;
        'items: for it in dc::surfaces(out) {
            if it.id == id {
                continue;
            }
            let Some(isf) = it.surface() else { continue };
            for e in gc::EDGES {
                let cv = s::edge_curve(isf, e).map_err(code_g)?;
                if near(&mine, &cv) <= tol && near(&cv, &mine) <= tol {
                    r.neighbour = Some(RailNb { surface: it.id.clone(), edge: e.to_string() });
                    break 'items;
                }
            }
        }
    }
    // Matching one edge moves the control points next to the corners, which the perpendicular pair shares: the second pair
    // keeps the corner control points the first pair left (matchSurface keepEnds), so the first pair stays on its neighbours.
    let usable: Vec<&MatchRow> =
        rows.iter().filter(|r| r.neighbour.as_ref().is_some_and(|n| dc::item(out, &n.surface).is_some())).collect();
    let (out2, surf2) = match_rows(out, id, &surf, &usable, true)?;
    measure_rows(&out2, &surf2, &mut rows)?;
    Ok((out2, rows))
}

/// The edge of an item a fill hole is bounded by: a curve of the document, or the edge of a surface.
#[derive(Clone, Debug)]
pub enum FillIn {
    Curve(String),
    Face { surface: String, edge: String },
}

/// The options of [`fill_build`].
#[derive(Clone, Debug, Default)]
pub struct FillBuildOpts {
    pub edges: Vec<FillIn>,
    /// Per edge `G0`, `G1` or `G2` (default `G1`).
    pub continuity: Vec<Option<String>>,
    pub height: f64,
    pub name: Option<String>,
    pub join: bool,
}

/// One outer edge of a built fill.
#[derive(Clone, Debug, PartialEq)]
pub struct FillRow {
    pub index: usize,
    pub matching: &'static str,
    pub gap: f64,
    pub angle: f64,
    pub dk: f64,
    pub rel: f64,
    pub met: bool,
    pub surface: Option<String>,
}

/// The report of [`fill_build`].
#[derive(Clone, Debug)]
pub struct FillBuilt {
    pub n: usize,
    pub edges: Vec<FillRow>,
    pub seam: crate::nurbs_nfill::SeamResult,
    pub folded: bool,
    pub met: bool,
    pub height: f64,
    pub join: Option<Vec<String>>,
    pub joined: bool,
}

/// `fillBuild(doc, o, names)` (MW.1538): the faces that fill a hole, kept as one set, linked to each other and to the neighbours,
/// then measured. `fill_name` is the host's word for a fill.
pub fn fill_build(doc: &Doc, o: &FillBuildOpts, fill_name: Option<&str>) -> Result<(Doc, Vec<String>, FillBuilt), Fail> {
    use crate::nurbs_nfill as nf;
    let mut edges: Vec<(nf::FillEdge, Option<(String, String)>, String)> = Vec::new();
    for (i, e) in o.edges.iter().enumerate() {
        let want = o.continuity.get(i).cloned().flatten().unwrap_or_else(|| "G1".into());
        let matching = match want.as_str() {
            "G0" => "position",
            "G1" => "tangent",
            "G2" => "curvature",
            _ => return Err(Fail::new("nurbs.err.continuity")),
        };
        match e {
            FillIn::Curve(id) => {
                let cv = geo_curve(doc, id)?.clone();
                edges.push((nf::FillEdge { curve: cv, neighbor: None, matching: Some("position".into()) }, None, "G0".into()));
            }
            FillIn::Face { surface, edge } => {
                let it = dc::item(doc, surface).filter(|x| x.is_surface()).ok_or_else(|| no_item(surface))?;
                if !gc::EDGES.contains(&edge.as_str()) {
                    return Err(Fail::new("nurbs.err.edge"));
                }
                let sf = it.surface().ok_or_else(|| no_item(surface))?;
                if edge_trimmed(sf, it.trim.as_ref(), edge)? {
                    return Err(Fail::with(
                        "nurbs.err.fill_trimmed",
                        vec![("name", FailVar::Text(if it.name.is_empty() { it.id.clone() } else { it.name.clone() }))],
                    ));
                }
                edges.push((
                    nf::FillEdge {
                        curve: s::edge_curve(sf, edge).map_err(code_g)?,
                        neighbor: Some(sf.clone()),
                        matching: Some(matching.into()),
                    },
                    Some((it.id.clone(), edge.clone())),
                    want,
                ));
            }
        }
    }
    let fe: Vec<nf::FillEdge> = edges.iter().map(|e| e.0.clone()).collect();
    let r = nf::fill_hole(&fe, o.height, &gc::TOL)?;
    let mut out = doc.clone();
    let mut ids: Vec<String> = Vec::new();
    let name = o.name.clone().filter(|n| !n.is_empty()).or_else(|| fill_name.map(|x| x.to_string())).unwrap_or_else(|| "Fill".into());
    for (i, sf) in r.surfaces.iter().enumerate() {
        let (d, id) = dc::add(&out, Geom::Surface(sf.clone()), &format!("{name} {}", i + 1), None);
        out = d;
        ids.push(id);
    }
    out = dc::set_fill(&out, &ids);
    let n = ids.len();
    for i in 0..n {
        out = dc::link(&out, &ids[i], "u1", &ids[(i + 1) % n], "v1", "G1")?;
    }
    for (i, k) in r.order.iter().enumerate() {
        let Some((fs, fe_)) = &edges[*k].1 else { continue };
        let want = &edges[*k].2;
        out = dc::link(&out, &ids[i], "v0", fs, fe_, want)?;
        out = dc::link(&out, &ids[(i + 1) % n], "u0", fs, fe_, want)?;
    }
    let rows: Vec<FillRow> = r
        .edges
        .iter()
        .map(|m| FillRow {
            index: m.index + 1,
            matching: m.matching,
            gap: m.gap,
            angle: m.angle,
            dk: m.dk,
            rel: m.rel,
            met: m.met,
            surface: edges[m.index].1.as_ref().map(|x| x.0.clone()),
        })
        .collect();
    let mut report = FillBuilt {
        n,
        edges: rows,
        seam: r.seams,
        folded: r.folded,
        met: r.met && !r.folded,
        height: r.height,
        join: closing_set(&out),
        joined: false,
    };
    if o.join {
        let Some(j) = report.join.clone() else { return Err(Fail::new("nurbs.err.fill_no_solid")) };
        out = join_set(&out, &j)?;
        report.joined = true;
    }
    Ok((out, ids, report))
}

/// A curve of the host to join (a line, arc or edge it hands over).
#[derive(Clone, Debug)]
pub struct JoinEdge {
    pub edge: EdgeIn,
    pub name: Option<String>,
}

/// What the host adds to [`join_curves`]: curves and edges of its own, and its words for `line`, `arc`, `circle`, `fit`.
#[derive(Clone, Debug, Default)]
pub struct JoinHost {
    pub names: HashMap<String, String>,
    pub curves: Vec<(Curve, String)>,
    pub edges: Vec<JoinEdge>,
}

/// The options of [`join_curves`].
#[derive(Clone, Debug)]
pub struct JoinOpts {
    pub curves: Vec<String>,
    pub tol: f64,
    pub smooth: bool,
    pub smooth_tol: f64,
}

/// The report of [`join_curves`].
#[derive(Clone, Debug, PartialEq)]
pub struct JoinReport {
    pub count: usize,
    pub closed: bool,
    pub fitted: f64,
    pub smooth: bool,
    pub rounded: Option<usize>,
    pub kept: Option<usize>,
    pub moved: Option<f64>,
    pub tol: Option<f64>,
}

/// `joinCurves(doc, o, host)`: the curves joined end to end into one, and, when asked, its sharp corners rounded.
pub fn join_curves(doc: &Doc, o: &JoinOpts, host: Option<&JoinHost>) -> Result<(Curve, JoinReport), Fail> {
    let mut list: Vec<(Curve, String)> = Vec::new();
    for id in &o.curves {
        let cv = geo_curve(doc, id)?.clone();
        let it = dc::item(doc, id).ok_or_else(|| no_item(id))?;
        list.push((cv, if it.name.is_empty() { id.clone() } else { it.name.clone() }));
    }
    let word = |k: &str| -> String {
        host.and_then(|h| h.names.get(k).cloned()).unwrap_or_else(|| {
            match k {
                "line" => "Line",
                "arc" => "Arc",
                "circle" => "Circle",
                _ => "Edge curve",
            }
            .to_string()
        })
    };
    let mut fitted = 0.0f64;
    if let Some(h) = host {
        for (cv, n) in &h.curves {
            list.push((cv.clone(), n.clone()));
        }
        for e in &h.edges {
            let p = edge_curve_of(&e.edge, o.tol)?;
            if p.kind == "fit" {
                fitted = fitted.max(p.deviation.unwrap_or(0.0));
            }
            list.push((p.curve, e.name.clone().filter(|n| !n.is_empty()).unwrap_or_else(|| word(p.kind))));
        }
    }
    if list.len() < 2 {
        return Err(Fail::with("nurbs.err.need", vec![("kind", FailVar::Text("curve".into())), ("n", FailVar::Num(2.0))]));
    }
    let curves: Vec<Curve> = list.iter().map(|x| x.0.clone()).collect();
    let mut curve = match c::join(&curves, o.tol) {
        Ok(j) => j,
        Err("nurbs.err.join_gap") => {
            let runs = chain(&curves, o.tol)?;
            if runs.len() > 1 {
                let ends: Vec<(usize, P3)> = curves
                    .iter()
                    .enumerate()
                    .flat_map(|(i, cv)| {
                        let x = c::ends_of(cv);
                        [(i, x.0), (i, x.1)]
                    })
                    .collect();
                for q in &ends {
                    let meet: Vec<&(usize, P3)> = ends.iter().filter(|r| dist(q.1, r.1) <= o.tol).collect();
                    if meet.len() > 2 {
                        return Err(Fail::with(
                            "nurbs.err.join_branch",
                            vec![("a", FailVar::Text(list[meet[0].0].1.clone())), ("b", FailVar::Text(list[meet[2].0].1.clone()))],
                        ));
                    }
                }
                let of = |run: &Run| -> Vec<(P3, Option<usize>)> {
                    let x = c::ends_of(&run.curve);
                    [x.0, x.1]
                        .iter()
                        .map(|p| {
                            let i = run.members.iter().copied().find(|i| {
                                let y = c::ends_of(&curves[*i]);
                                dist(y.0, *p) <= o.tol || dist(y.1, *p) <= o.tol
                            });
                            (*p, i)
                        })
                        .collect()
                };
                let mut best: Option<(f64, Option<usize>, Option<usize>)> = None;
                for k in 1..runs.len() {
                    for a in of(&runs[0]) {
                        for b in of(&runs[k]) {
                            let gap = dist(a.0, b.0);
                            if best.is_none_or(|x| gap < x.0) {
                                best = Some((gap, a.1, b.1));
                            }
                        }
                    }
                }
                let (gap, a, b) = best.unwrap_or((0.0, None, None));
                let nm = |x: Option<usize>| x.map(|i| list[i].1.clone()).unwrap_or_default();
                return Err(Fail::with(
                    "nurbs.err.join_apart",
                    vec![
                        ("a", FailVar::Text(nm(a))),
                        ("b", FailVar::Text(nm(b))),
                        ("gap", FailVar::Num(js::round(gap))),
                        ("tol", FailVar::Num(o.tol)),
                    ],
                ));
            }
            runs[0].curve.clone()
        }
        Err(e) => return Err(Fail::new(e)),
    };
    let ends = c::ends_of(&curve);
    let mut report = JoinReport {
        count: list.len(),
        closed: dist(ends.0, ends.1) <= o.tol,
        fitted,
        smooth: false,
        rounded: None,
        kept: None,
        moved: None,
        tol: None,
    };
    if o.smooth {
        let r = f::round_corners(&curve, o.smooth_tol)?;
        curve = r.curve;
        report = JoinReport {
            smooth: true,
            rounded: Some(r.rounded),
            kept: Some(r.kept),
            moved: Some(r.max_deviation),
            tol: Some(o.smooth_tol),
            ..report
        };
    }
    Ok((curve, report))
}

// ------------------------------------------------------------------------------------------------ MW.1258 patch from curves, MW.1367 net input

use crate::nurbs_construct as kc;

/// The options of [`patch_build`].
#[derive(Clone, Debug, Default)]
pub struct PatchBuildOpts {
    /// Rebuild this patch item in place from what it was made from (its curves and continuities), with the new crown.
    pub surface: Option<String>,
    pub curves: Vec<String>,
    pub continuity: Vec<Option<String>>,
    pub neighbours: Vec<Option<(String, String)>>,
    pub crown: f64,
    pub name: String,
}

/// The report of [`patch_build`].
#[derive(Clone, Debug)]
pub struct PatchBuilt {
    pub exact: bool,
    pub deviation: f64,
    pub corner_gap: f64,
    /// Three curves: the point the degenerate edge sits at, and the surface edge of each curve.
    pub corner: Option<P3>,
    pub sides: Option<Vec<String>>,
    /// The matched-edges table, when any edge was asked above G0.
    pub patch: Option<Vec<MatchRow>>,
    pub crown: Option<f64>,
    pub height: Option<f64>,
}

/// `patchBuild(doc, o, curveList)` (MW.1258): the patch from its curves (three or four), then the edges matched to their
/// neighbours, then the crown, which keeps each matched edge's tangent or curvature. The item keeps what it was made from.
pub fn patch_build(doc: &Doc, o: &PatchBuildOpts) -> Result<(Doc, String, PatchBuilt), Fail> {
    let again = match &o.surface {
        Some(id) => dc::item(doc, id),
        None => None,
    };
    let (curve_ids, want, neighbours_in, crown): (Vec<String>, Vec<String>, Vec<Option<(String, String)>>, f64);
    if o.surface.is_some() {
        let Some(p) = again.and_then(|a| a.patch.as_ref()) else { return Err(Fail::new("nurbs.err.patch_gone")) };
        if p.curves.iter().any(|c| dc::item(doc, c).is_none_or(|i| !i.is_curve())) {
            return Err(Fail::new("nurbs.err.patch_gone"));
        }
        (curve_ids, want, neighbours_in, crown) = (p.curves.clone(), p.continuity.clone(), p.neighbours.clone(), o.crown);
    } else {
        let n = if o.curves.len() >= 4 { 4 } else { 3 };
        let ids: Vec<String> = o.curves.iter().take(n).cloned().collect();
        let w: Vec<String> =
            (0..n).map(|i| o.continuity.get(i).cloned().flatten().filter(|x| !x.is_empty()).unwrap_or_else(|| "G0".into())).collect();
        (curve_ids, want, neighbours_in, crown) = (ids, w, o.neighbours.clone(), o.crown);
    }
    if !(crown.abs() <= 1e6) {
        return Err(Fail::new("nurbs.err.crown"));
    }
    let mut cs: Vec<Curve> = Vec::new();
    for id in &curve_ids {
        cs.push(geo_curve(doc, id)?.clone());
    }
    if cs.len() < 3 {
        return Err(Fail::with("nurbs.err.need", vec![("kind", FailVar::Text("curve".into())), ("n", FailVar::Num(3.0))]));
    }
    let mut report;
    let surface;
    let edges: Vec<String>;
    if cs.len() == 3 {
        let r = kc::coons3(&cs[0], &cs[1], &cs[2], 1e-6)?;
        report = PatchBuilt {
            exact: r.coons.exact,
            deviation: r.coons.deviation,
            corner_gap: r.coons.corner_gap,
            corner: Some(r.corner),
            sides: Some(r.sides.iter().map(|s| s.to_string()).collect()),
            patch: None,
            crown: None,
            height: None,
        };
        edges = r.sides.iter().map(|s| s.to_string()).collect();
        surface = r.coons.surface;
    } else {
        let r = kc::coons_f(&cs[0], &cs[1], &cs[2], &cs[3], 1e-6)?;
        report = PatchBuilt {
            exact: r.exact,
            deviation: r.deviation,
            corner_gap: r.corner_gap,
            corner: None,
            sides: None,
            patch: None,
            crown: None,
            height: None,
        };
        edges = COONS_EDGES.iter().map(|s| s.to_string()).collect();
        surface = r.surface;
    }
    let (mut out, id) = match again {
        Some(a) => (replaced(doc, &a.id, Geom::Surface(surface))?, a.id.clone()),
        None => add_new(doc, Geom::Surface(surface), &o.name),
    };
    let mut table: Option<Vec<MatchRow>> = None;
    if want.iter().any(|w| w != "G0") {
        let er: Vec<&str> = edges.iter().map(|s| s.as_str()).collect();
        let (d, rows) = patch_match(&out, &id, &want, &neighbours_in, &er)?;
        out = d;
        report.patch = Some(rows.clone());
        table = Some(rows);
    }
    if crown != 0.0 {
        let order: Vec<i64> = COONS_EDGES
            .iter()
            .map(|e| {
                table
                    .as_ref()
                    .and_then(|t| t.iter().find(|x| x.edge == *e))
                    .filter(|r| r.neighbour.is_some())
                    .map(|r| rank_s(&r.want) as i64)
                    .unwrap_or(0)
            })
            .collect();
        let (ks, kr) = kc::crown(surface_of(&out, &id)?, crown, [order[0], order[1], order[2], order[3]])?;
        out = replaced(&out, &id, Geom::Surface(ks.clone()))?;
        report.crown = Some(kr.crown);
        report.height = Some(kr.height);
        if let Some(rows) = table.as_mut() {
            for row in rows.iter_mut() {
                let Some(nb) = row.neighbour.clone() else { continue };
                let m = gc::surface_edge(&ks, &row.edge, surface_of(&out, &nb.surface)?, &nb.edge, 33, &gc::TOL).map_err(code_g)?;
                row.got = Some(m.cls.to_string());
                row.gap = Some(m.gap);
                row.angle = Some(m.angle);
                row.dk = Some(m.dk.max);
                row.rel = Some(m.rel);
                row.note = if rank_s(if m.cls == "none" { "G0" } else { m.cls }) < rank_s(&row.want) { Some("short".into()) } else { None };
            }
            report.patch = Some(rows.clone());
        }
    }
    let neighbours: Vec<Value> = (0..curve_ids.len())
        .map(|i| {
            let nb = match &table {
                Some(t) if i < t.len() => t[i].neighbour.as_ref().map(|n| (n.surface.clone(), n.edge.clone())),
                _ => neighbours_in.get(i).cloned().flatten(),
            };
            nb.map(|(s, e)| json!({ "surface": s, "edge": e })).unwrap_or(Value::Null)
        })
        .collect();
    out = dc::set_patch(&out, &id, &json!({ "curves": curve_ids, "continuity": want, "neighbours": neighbours, "crown": crown }));
    Ok((out, id, report))
}

/// What the grid Surface from a net is built from.
#[derive(Clone, Debug)]
pub struct NetInput {
    /// `table`, `flat` or `curves`.
    pub source: &'static str,
    pub grid: Vec<Vec<P3>>,
    pub weights: Option<Vec<Vec<f64>>>,
    pub turned: usize,
}

/// A flat grid on the XY plane at the origin.
#[derive(Clone, Copy, Debug)]
pub struct NetFlat {
    pub nu: f64,
    pub nv: f64,
    pub size_u: f64,
    pub size_v: f64,
}

/// A table of the net: the text (as Control net saves it) or the grid read already.
#[derive(Clone, Debug)]
pub enum NetTableIn {
    Text(String),
    Grid(crate::nurbs_analysis::NetTable),
}

/// The options of [`net_input`].
#[derive(Clone, Debug, Default)]
pub struct NetInputOpts {
    pub table: Option<NetTableIn>,
    pub flat: Option<NetFlat>,
    pub curves: Vec<String>,
}

/// `netInput(doc, o)` (MW.1367): the grid Surface from a net is built from: a table, a flat grid, or the picked curves.
pub fn net_input(doc: &Doc, o: &NetInputOpts) -> Result<NetInput, Fail> {
    if let Some(t) = &o.table {
        let t = match t {
            NetTableIn::Text(x) => crate::nurbs_analysis::read_net_table(x)?,
            NetTableIn::Grid(g) => g.clone(),
        };
        return Ok(NetInput { source: "table", grid: t.grid, weights: t.weights, turned: 0 });
    }
    if let Some(f) = &o.flat {
        let int = |x: f64| x.is_finite() && x.fract() == 0.0;
        if !int(f.nu)
            || !int(f.nv)
            || f.nu < 2.0
            || f.nv < 2.0
            || !(f.size_u > 0.0)
            || !(f.size_v > 0.0)
            || !f.size_u.is_finite()
            || !f.size_v.is_finite()
        {
            return Err(Fail::new("nurbs.err.net_flat"));
        }
        if f.nu * f.nv > c::MAX_CVS as f64 {
            return Err(Fail::with("nurbs.err.too_many", vec![("max", FailVar::Num(c::MAX_CVS as f64))]));
        }
        let (nu, nv) = (f.nu as usize, f.nv as usize);
        let grid = (0..nu)
            .map(|i| (0..nv).map(|j| [f.size_u * i as f64 / (nu - 1) as f64, f.size_v * j as f64 / (nv - 1) as f64, 0.0]).collect())
            .collect();
        return Ok(NetInput { source: "flat", grid, weights: None, turned: 0 });
    }
    let mut list: Vec<Curve> = Vec::new();
    for id in &o.curves {
        list.push(geo_curve(doc, id)?.clone());
    }
    if list.len() < 2 {
        return Err(Fail::with("nurbs.err.need", vec![("kind", FailVar::Text("curve".into())), ("n", FailVar::Num(2.0))]));
    }
    let want = list[0].cvs.len();
    for (i, cv) in list.iter().enumerate() {
        if cv.cvs.len() != want {
            return Err(Fail::with(
                "nurbs.err.net_curves",
                vec![("n", FailVar::Num((i + 1) as f64)), ("have", FailVar::Num(cv.cvs.len() as f64)), ("want", FailVar::Num(want as f64))],
            ));
        }
    }
    let mut grid: Vec<Vec<P3>> = Vec::new();
    let mut weights: Vec<Vec<f64>> = Vec::new();
    let mut turned = 0usize;
    for cv in &list {
        let mut row: Vec<P3> = cv.cvs.clone();
        let mut w: Vec<f64> = cv.w.clone().unwrap_or_else(|| vec![1.0; cv.cvs.len()]);
        if let Some(last) = grid.last() {
            let (rl, rf) = (row[row.len() - 1], row[0]);
            let (ll, lf) = (last[last.len() - 1], last[0]);
            if dist(rl, lf) + dist(rf, ll) < dist(rf, lf) + dist(rl, ll) - 1e-9 {
                row.reverse();
                w.reverse();
                turned += 1;
            }
        }
        grid.push(row);
        weights.push(w);
    }
    Ok(NetInput { source: "curves", grid, weights: if list.iter().any(|x| x.w.is_some()) { Some(weights) } else { None }, turned })
}

/// A surface already in the document that has this very net.
#[derive(Clone, Debug, PartialEq)]
pub struct NetMatch {
    pub id: String,
    pub name: String,
    pub distance: f64,
    pub evened: bool,
}

/// `netMatch(doc, grid, weights, made)`: a table carries no knots: when a surface already there has this very net, say how far
/// the new one is from it.
pub fn net_match(doc: &Doc, grid: &[Vec<P3>], weights: Option<&[Vec<f64>]>, made: &Surface) -> Option<NetMatch> {
    for it in dc::surfaces(doc) {
        let Some(sf) = it.surface() else { continue };
        if sf.cvs.len() != grid.len() || sf.cvs[0].len() != grid[0].len() {
            continue;
        }
        let same = sf.cvs.iter().enumerate().all(|(i, row)| {
            row.iter().enumerate().all(|(j, p)| {
                dist(*p, grid[i][j]) <= 1e-9
                    && (sf.w.as_ref().map(|w| w[i][j]).unwrap_or(1.0) - weights.map(|w| w[i][j]).unwrap_or(1.0)).abs() <= 1e-9
            })
        });
        if !same {
            continue;
        }
        let a = s::reparam(sf, (0.0, 1.0), (0.0, 1.0));
        let b = s::reparam(made, (0.0, 1.0), (0.0, 1.0));
        let knots = |x: &[f64], y: &[f64]| x.len() == y.len() && x.iter().zip(y).all(|(p, q)| (p - q).abs() <= 1e-9);
        return Some(NetMatch {
            id: it.id.clone(),
            name: if it.name.is_empty() { it.id.clone() } else { it.name.clone() },
            distance: kc::surface_distance(&a, &b).0,
            evened: a.deg_u != b.deg_u || a.deg_v != b.deg_v || !knots(&a.knots_u, &b.knots_u) || !knots(&a.knots_v, &b.knots_v),
        });
    }
    None
}
