//! nurbs/mutual.js — TRIM two surfaces against each other along the line where they cross (ssi), keeping on each the side that was
//! clicked: `trim_by_surface`, `cut_along` / `cut_path` (cut ONE surface along a path in its own parameters), and `trim_sheets` (either
//! side a sheet of several joined surfaces: every face of one sheet is intersected with every face of the other, the pieces are chained
//! into whole lines, each face is split into regions along its stretches of the line, and the kept region spreads over the shared
//! edges). Ported from `modelcraft-v0.17.0/app/nurbs/mutual.js`.

use crate::js;
use crate::nurbs_curve::{self as c, Curve};
use crate::nurbs_sheet::{self as sh, Piece as SPieceRef, SheetItem, SheetOpts, SheetOut};
use crate::nurbs_ssi::{self as x, Pt, Wrap};
use crate::nurbs_surface::{self as s, Surface};
use crate::nurbs_trim::{self as tr, Fail, FailVar, TessOpts, Trim};

type P2 = [f64; 2];
type P3 = [f64; 3];

/// The most a straight line is carried on past each end, as a share of its length.
pub const CARRY: f64 = 0.25;
/// "On a loop", as a share of the patch's parameter range.
const ON: f64 = 1e-7;

fn dist3(a: P3, b: P3) -> f64 {
    let mut t = 0.0;
    for i in 0..3 {
        let d = a[i] - b[i];
        t += d * d;
    }
    t.sqrt()
}
fn fail_n(code: &'static str, n: f64) -> Fail {
    Fail::with(code, vec![("n", FailVar::Num(n))])
}
fn point(sf: &Surface, uv: P2) -> P3 {
    s::point(sf, uv[0], uv[1])
}

/// A marched point of the crossing line: space point, parameters on each surface and unit tangent.
#[derive(Clone, Debug)]
struct MPt {
    p: P3,
    a: P2,
    b: P2,
    t: P3,
}
impl MPt {
    fn uv(&self, key: usize) -> P2 {
        if key == 0 { self.a } else { self.b }
    }
    fn set(&mut self, key: usize, v: P2) {
        if key == 0 {
            self.a = v;
        } else {
            self.b = v;
        }
    }
}
fn from_pt(q: &Pt) -> MPt {
    MPt { p: q.p, a: q.a, b: q.b, t: q.t }
}
fn to_pt(q: &MPt) -> Pt {
    Pt::new(q.p, q.a, q.b, q.t)
}

fn in_poly(l: &[P2], px: f64, py: f64) -> bool {
    let mut inside = false;
    let n = l.len();
    if n == 0 {
        return false;
    }
    let mut j = n - 1;
    for i in 0..n {
        let (a, b) = (l[i], l[j]);
        if (a[1] > py) != (b[1] > py) && px < (b[0] - a[0]) * (py - a[1]) / (b[1] - a[1]) + a[0] {
            inside = !inside;
        }
        j = i;
    }
    inside
}
/// Parameters of the crossing of p→q with r→s (t along p→q, u along r→s), or `None`.
fn cross_at(p: P2, q: P2, r: P2, sg: P2) -> Option<(f64, f64)> {
    let d = (q[0] - p[0]) * (sg[1] - r[1]) - (q[1] - p[1]) * (sg[0] - r[0]);
    if d == 0.0 {
        return None;
    }
    let t = ((r[0] - p[0]) * (sg[1] - r[1]) - (r[1] - p[1]) * (sg[0] - r[0])) / d;
    let u = ((r[0] - p[0]) * (q[1] - p[1]) - (r[1] - p[1]) * (q[0] - p[0])) / d;
    if t >= 0.0 && t <= 1.0 && u >= 0.0 && u <= 1.0 { Some((t, u)) } else { None }
}

/// What is known about one surface of the pair (`key`: 0 = 'a', 1 = 'b': which parameters of a marched point are its own).
struct Patch {
    s: Surface,
    trim: Option<Trim>,
    key: usize,
    n: f64,
    w: Wrap,
    ua: f64,
    ub: f64,
    va: f64,
    vb: f64,
    du: f64,
    dv: f64,
    outer: Vec<P2>,
    rect_outer: bool,
    holes: Vec<Vec<P2>>,
}
fn patch(surface: &Surface, trim: Option<&Trim>, key: usize, n: f64) -> Patch {
    let (ua, ub) = s::domain_u(surface);
    let (va, vb) = s::domain_v(surface);
    let rect = vec![[ua, va], [ub, va], [ub, vb], [ua, vb]];
    let outer_t = trim.and_then(|t| t.outer.clone());
    Patch {
        s: surface.clone(),
        trim: trim.cloned(),
        key,
        n,
        w: x::wrap(surface),
        ua,
        ub,
        va,
        vb,
        du: ub - ua,
        dv: vb - va,
        rect_outer: outer_t.is_none(),
        outer: outer_t.unwrap_or(rect),
        holes: trim.map(|t| t.holes.clone()).unwrap_or_default(),
    }
}

/// Distance in the unit square of the patch from p to the segment r→s, with the place along it.
fn near_seg(pa: &Patch, p: P2, r: P2, sg: P2) -> (f64, f64) {
    let (xx, yy) = ((p[0] - r[0]) / pa.du, (p[1] - r[1]) / pa.dv);
    let (ex, ey) = ((sg[0] - r[0]) / pa.du, (sg[1] - r[1]) / pa.dv);
    let l = ex * ex + ey * ey;
    let t = if l > 0.0 { js::min(1.0, js::max(0.0, (xx * ex + yy * ey) / l)) } else { 0.0 };
    (js::hypot2(xx - t * ex, yy - t * ey), t)
}
/// `(d, i, t)`: the nearest place on a loop.
fn loop_dist(pa: &Patch, l: &[P2], p: P2) -> (f64, usize, f64) {
    let mut best = (f64::INFINITY, 0usize, 0.0);
    for i in 0..l.len() {
        let h = near_seg(pa, p, l[i], l[(i + 1) % l.len()]);
        if h.0 < best.0 {
            best = (h.0, i, h.1);
        }
    }
    best
}
fn shown(pa: &Patch, p: P2) -> bool {
    loop_dist(pa, &pa.outer, p).0 <= ON
        || (in_poly(&pa.outer, p[0], p[1]) && !pa.holes.iter().any(|h| loop_dist(pa, h, p).0 > ON && in_poly(h, p[0], p[1])))
}

/// A marched point's parameters on a closed direction, moved by whole turns so the line starts inside the range.
fn bring_in(pa: &Patch, pts: &mut [MPt]) -> Result<(), Fail> {
    let k = pa.key;
    let mut shift = [0.0f64; 2];
    for d in 0..2 {
        let closed = if d == 1 { pa.w.cv } else { pa.w.cu };
        if !closed {
            continue;
        }
        let (lo, span) = if d == 1 { (pa.va, pa.dv) } else { (pa.ua, pa.du) };
        let (mut mn, mut mx) = (f64::INFINITY, f64::NEG_INFINITY);
        for q in pts.iter() {
            mn = js::min(mn, q.uv(k)[d]);
            mx = js::max(mx, q.uv(k)[d]);
        }
        let by = -span * ((mn - lo) / span + 1e-9).floor();
        if mx + by > lo + span * (1.0 + 1e-9) {
            return Err(fail_n("nurbs.err.trim_seam", pa.n));
        }
        shift[d] = by;
    }
    if js::truthy(shift[0]) || js::truthy(shift[1]) {
        for q in pts.iter_mut() {
            let u = q.uv(k);
            q.set(k, [u[0] + shift[0], u[1] + shift[1]]);
        }
    }
    Ok(())
}

fn mid(a: &MPt, b: &MPt, t: f64) -> MPt {
    let l2 = |p: P2, q: P2| [p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t];
    let p = [a.p[0] + (b.p[0] - a.p[0]) * t, a.p[1] + (b.p[1] - a.p[1]) * t, a.p[2] + (b.p[2] - a.p[2]) * t];
    let l = [a.t[0] + (b.t[0] - a.t[0]) * t, a.t[1] + (b.t[1] - a.t[1]) * t, a.t[2] + (b.t[2] - a.t[2]) * t];
    let len = (l[0] * l[0] + l[1] * l[1] + l[2] * l[2]).sqrt();
    let tt = if len > 1e-300 { [l[0] * (1.0 / len), l[1] * (1.0 / len), l[2] * (1.0 / len)] } else { [0.0; 3] };
    MPt { a: l2(a.a, b.a), b: l2(a.b, b.b), p, t: tt }
}

type Run = (Vec<MPt>, bool);

/// The line cut to what both surfaces show: `[(pts, closed)]` (usually the line itself).
fn clip(line_pts: &[MPt], line_closed: bool, patches: &[&Patch]) -> Vec<Run> {
    let mut pts: Vec<MPt> = line_pts.to_vec();
    if line_closed {
        pts.push(pts[0].clone());
    }
    if !patches.iter().any(|p| p.trim.is_some()) {
        let n = if line_closed { pts.len() - 1 } else { pts.len() };
        return vec![(pts[..n].to_vec(), line_closed)];
    }
    let mut fine = vec![pts[0].clone()];
    for i in 0..pts.len() - 1 {
        let (a, b) = (&pts[i], &pts[i + 1]);
        let mut cuts: Vec<f64> = Vec::new();
        for pa in patches {
            let Some(t) = &pa.trim else { continue };
            let mut loops: Vec<&Vec<P2>> = Vec::new();
            if let Some(o) = &t.outer {
                loops.push(o);
            }
            loops.extend(t.holes.iter());
            for l in loops {
                for j in 0..l.len() {
                    if let Some((tt, _)) = cross_at(a.uv(pa.key), b.uv(pa.key), l[j], l[(j + 1) % l.len()]) {
                        if tt > 1e-9 && tt < 1.0 - 1e-9 {
                            cuts.push(tt);
                        }
                    }
                }
            }
        }
        js::sort_by(&mut cuts, |p, q| p - q);
        for t in cuts {
            fine.push(mid(a, b, t));
        }
        fine.push(b.clone());
    }
    let mut keep: Vec<bool> = Vec::new();
    for i in 0..fine.len() - 1 {
        let m = mid(&fine[i], &fine[i + 1], 0.5);
        keep.push(patches.iter().all(|pa| shown(pa, m.uv(pa.key))));
    }
    if keep.iter().all(|k| *k) {
        let n = if line_closed { fine.len() - 1 } else { fine.len() };
        return vec![(fine[..n].to_vec(), line_closed)];
    }
    let mut out: Vec<Vec<MPt>> = Vec::new();
    let mut run = false;
    for (i, k) in keep.iter().enumerate() {
        if !k {
            run = false;
            continue;
        }
        if !run {
            out.push(vec![fine[i].clone()]);
            run = true;
        }
        if let Some(r) = out.last_mut() {
            r.push(fine[i + 1].clone());
        }
    }
    // a closed line that was cut: the piece running over its first point is one piece
    if line_closed && out.len() > 1 && keep[0] && keep[keep.len() - 1] {
        if let Some(mut last) = out.pop() {
            last.extend(out[0].iter().skip(1).cloned());
            out[0] = last;
        }
    }
    out.into_iter().map(|p| (p, false)).collect()
}

#[derive(PartialEq)]
enum Border {
    Hole,
    Outer,
}
/// Where p sits on the border of P's shown region.
fn border_of(pa: &Patch, p: P2) -> Option<Border> {
    if pa.holes.iter().any(|h| loop_dist(pa, h, p).0 <= ON) {
        Some(Border::Hole)
    } else if loop_dist(pa, &pa.outer, p).0 <= ON {
        Some(Border::Outer)
    } else {
        None
    }
}

/// A straight stretch past an end inside P, to the first point of the shown region's border.
fn reach(pa: &Patch, from: P2, dir: P2) -> Option<P2> {
    let hy = js::hypot2(dir[0], dir[1]);
    let far = 4.0 * js::hypot2(pa.du, pa.dv) / if js::truthy(hy) { hy } else { 1.0 };
    let to = [from[0] + dir[0] * far, from[1] + dir[1] * far];
    let mut best: Option<(f64, bool, P2)> = None;
    let mut loops: Vec<&Vec<P2>> = vec![&pa.outer];
    loops.extend(pa.holes.iter());
    for (k, l) in loops.iter().enumerate() {
        for j in 0..l.len() {
            if let Some((t, _)) = cross_at(from, to, l[j], l[(j + 1) % l.len()]) {
                if t > 0.0 && best.is_none_or(|b| t < b.0) {
                    best = Some((t, k > 0, [from[0] + (to[0] - from[0]) * t, from[1] + (to[1] - from[1]) * t]));
                }
            }
        }
    }
    best.and_then(|b| if b.1 { None } else { Some(b.2) })
}

struct On {
    path: Vec<P2>,
    closed: bool,
    carried: f64,
}

/// The line in P's own parameters, as an open path whose ends are on the border (or a closed one). Refuses otherwise.
fn path_on(pa: &Patch, piece: &Run) -> Result<On, Fail> {
    let mut path: Vec<P2> = piece.0.iter().map(|q| q.uv(pa.key)).collect();
    if piece.1 {
        return Ok(On { path, closed: true, carried: 0.0 });
    }
    let ends = [path[0], path[path.len() - 1]];
    let at = [border_of(pa, ends[0]), border_of(pa, ends[1])];
    if at.iter().any(|b| *b == Some(Border::Hole)) {
        return Err(fail_n("nurbs.err.trim_crosses_hole", pa.n));
    }
    let mut carried = 0.0;
    if at.iter().all(|b| b.is_some()) {
        return Ok(On { path, closed: false, carried });
    }
    // the ends inside: carried straight on when the line is straight in these parameters and the gap is short
    let (a, b) = (ends[0], ends[1]);
    let len = js::hypot2((b[0] - a[0]) / pa.du, (b[1] - a[1]) / pa.dv);
    if !(len > ON) || path.iter().any(|p| near_seg(pa, *p, a, b).0 > 1e-6 * len) {
        return Err(fail_n("nurbs.err.trim_not_across", pa.n));
    }
    let size3 = |p: P2, q: P2| dist3(point(&pa.s, p), point(&pa.s, q));
    let line3 = size3(a, b);
    for e in 0..2 {
        if at[e].is_some() {
            continue;
        }
        let d = if e == 1 { [b[0] - a[0], b[1] - a[1]] } else { [a[0] - b[0], a[1] - b[1]] };
        let p = reach(pa, ends[e], d).ok_or_else(|| fail_n("nurbs.err.trim_not_across", pa.n))?;
        let gap = size3(ends[e], p);
        if !(gap <= CARRY * line3 * (1.0 + 1e-9)) {
            return Err(fail_n("nurbs.err.trim_not_across", pa.n));
        }
        carried = js::max(carried, gap);
        if e == 1 {
            path.push(p);
        } else {
            path.insert(0, p);
        }
    }
    Ok(On { path, closed: false, carried })
}

/// The line thinned by chord error (Douglas–Peucker, in millimetres through the surface's own stretch), never by plain skipping.
fn thin(pa: &Patch, path: &[P2], closed: bool, tol: f64, max: i64) -> Vec<P2> {
    let c0 = s::derivs(&pa.s, (pa.ua + pa.ub) / 2.0, (pa.va + pa.vb) / 2.0, 1);
    let l3 = |v: P3| (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    let or = |a: f64, b: f64| if js::truthy(a) { a } else { b };
    let size = s::size(&pa.s);
    let lu = or(l3(c0[1][0]), size / pa.du);
    let lv = or(l3(c0[0][1]), size / pa.dv);
    let q: Vec<P2> = path.iter().map(|p| [p[0] * lu, p[1] * lv]).collect();
    let dist = |p: P2, a: P2, b: P2| -> f64 {
        let (ex, ey) = (b[0] - a[0], b[1] - a[1]);
        let l = ex * ex + ey * ey;
        let t = if l > 0.0 { js::min(1.0, js::max(0.0, ((p[0] - a[0]) * ex + (p[1] - a[1]) * ey) / l)) } else { 0.0 };
        js::hypot2(p[0] - a[0] - t * ex, p[1] - a[1] - t * ey)
    };
    let n = path.len();
    let mut eps = tol;
    let mut last: Vec<P2> = path.to_vec();
    for _ in 0..2000 {
        let mut keep = vec![false; n];
        keep[0] = true;
        keep[n - 1] = true;
        let marks: Vec<usize> = if closed { vec![0, n / 3, (2 * n) / 3, n - 1] } else { vec![0, n - 1] };
        for m in &marks {
            keep[*m] = true;
        }
        let mut stack: Vec<(usize, usize)> = (1..marks.len()).map(|i| (marks[i - 1], marks[i])).collect();
        while let Some((i, j)) = stack.pop() {
            let (mut worst, mut at) = (0.0, None);
            for k in i + 1..j {
                let d = dist(q[k], q[i], q[j]);
                if d > worst {
                    worst = d;
                    at = Some(k);
                }
            }
            if worst > eps {
                if let Some(at) = at {
                    keep[at] = true;
                    stack.push((i, at));
                    stack.push((at, j));
                }
            }
        }
        let out: Vec<P2> = path.iter().enumerate().filter(|(i, _)| keep[*i]).map(|(_, p)| *p).collect();
        if out.len() as i64 <= max {
            return out;
        }
        last = out;
        eps *= 2.0;
    }
    last
}

fn clamp2(pa: &Patch, p: P2) -> P2 {
    [js::min(pa.ub, js::max(pa.ua, p[0])), js::min(pa.vb, js::max(pa.va, p[1]))]
}

/// The border walked from the path's end back to its start, one way round (`dir` 1 or −1).
fn walk(b: &[P2], e0s: f64, e1s: f64, dir: f64) -> Vec<P2> {
    let n = b.len() as f64;
    let mut out = Vec::new();
    let gap = if dir > 0.0 { (((e0s - e1s) % n) + n) % n } else { (((e1s - e0s) % n) + n) % n };
    let mut k = if dir > 0.0 { e1s.floor() + 1.0 } else { e1s.ceil() - 1.0 };
    let mut i = 0.0;
    while i <= n {
        let d = dir * (k - e1s);
        if !(d < gap) {
            break;
        }
        let idx = (((k % n) + n) % n) as usize;
        if let Some(p) = b.get(idx) {
            out.push(*p);
        }
        i += 1.0;
        k += dir;
    }
    out
}

fn add_loops(pa: &Patch, outer: Option<&[P2]>, holes: &[Vec<P2>]) -> Result<Option<Trim>, Fail> {
    let mut t: Option<Trim> = None;
    let r: Result<(), Fail> = (|| {
        if let Some(o) = outer {
            t = Some(tr::add_loop(&pa.s, t.as_ref(), o, false)?);
        }
        for h in holes {
            t = Some(tr::add_loop(&pa.s, t.as_ref(), h, true)?);
        }
        Ok(())
    })();
    if let Err(e) = r {
        return Err(match e.code {
            "nurbs.err.trim_self" | "nurbs.err.trim_outside" => {
                fail_n(if pa.holes.is_empty() { "nurbs.err.trim_not_across" } else { "nurbs.err.trim_crosses_hole" }, pa.n)
            }
            "nurbs.err.trim_loop" => fail_n("nurbs.err.trim_pick_off", pa.n),
            _ => e,
        });
    }
    Ok(t)
}
fn clean(pa: &Patch, t: Option<Trim>) -> Result<Option<Trim>, Fail> {
    match t {
        None => Ok(None),
        Some(t) => tr::clean_trim(t.outer.as_deref(), Some(&t.holes), &pa.s),
    }
}

/// The new trim of P: the line, and the side of it that holds `pick`.
fn cut(pa: &Patch, on: &On, pick: P2, tol: f64) -> Result<Option<Trim>, Fail> {
    let max = tr::MAX_LOOP_POINTS as i64 - if on.closed { 0 } else { pa.outer.len() as i64 + 2 };
    let path = thin(pa, &on.path, on.closed, tol, max);
    if !shown(pa, pick) {
        return Err(fail_n("nurbs.err.trim_pick_off", pa.n));
    }
    let (next_outer, next_holes): (Option<Vec<P2>>, Vec<Vec<P2>>);
    if on.closed {
        let l: Vec<P2> = path.iter().map(|p| clamp2(pa, *p)).collect();
        if in_poly(&l, pick[0], pick[1]) {
            next_holes = pa.holes.iter().filter(|h| in_poly(&l, h[0][0], h[0][1])).cloned().collect();
            next_outer = Some(l);
        } else {
            let mut hs: Vec<Vec<P2>> = pa.holes.iter().filter(|h| !in_poly(&l, h[0][0], h[0][1])).cloned().collect();
            hs.push(l);
            next_holes = hs;
            next_outer = pa.trim.as_ref().and_then(|t| t.outer.clone());
        }
    } else {
        let b = &pa.outer;
        let n = b.len();
        let place = |p: P2| -> (f64, P2) {
            let h = loop_dist(pa, b, p);
            (h.1 as f64 + h.2, [b[h.1][0] + (b[(h.1 + 1) % n][0] - b[h.1][0]) * h.2, b[h.1][1] + (b[(h.1 + 1) % n][1] - b[h.1][1]) * h.2])
        };
        let e0 = place(path[0]);
        let e1 = place(path[path.len() - 1]);
        let mut line = vec![e0.1];
        line.extend(path[1..path.len() - 1].iter().map(|p| clamp2(pa, *p)));
        line.push(e1.1);
        let side = [1.0, -1.0]
            .iter()
            .map(|dir| {
                let mut l = line.clone();
                l.extend(walk(b, e0.0, e1.0, *dir));
                l
            })
            .find(|l| in_poly(l, pick[0], pick[1]));
        let Some(side) = side else { return Err(fail_n("nurbs.err.trim_pick_off", pa.n)) };
        next_holes = pa.holes.iter().filter(|h| h.iter().all(|p| in_poly(&side, p[0], p[1]))).cloned().collect();
        next_outer = Some(side);
    }
    // one pass through addLoop, so the result is checked as every other trim is (no loop crossing itself or another)
    let t = add_loops(pa, next_outer.as_deref(), &next_holes)?;
    let t = clean(pa, t)?;
    if !tr::contains(&pa.s, t.as_ref(), pick[0], pick[1]) {
        return Err(fail_n("nurbs.err.trim_pick_off", pa.n));
    }
    Ok(t)
}

fn long3(pts: &[MPt]) -> f64 {
    let mut n = 0.0;
    for i in 1..pts.len() {
        n += dist3(pts[i].p, pts[i - 1].p);
    }
    n
}

/// `cutAlong(surface, trim, path, keep, tol = 0.001)`: cut ONE surface along an open path given in its own (u, v), keeping the side of
/// `keep`. The path is first cut to what the surface shows; its ends must then be on the border.
pub fn cut_along(surface: &Surface, trim: Option<&Trim>, path: &[P2], keep: P2, tol: f64) -> Result<Option<Trim>, Fail> {
    let pa = patch(surface, trim, 0, 1.0);
    let pts: Vec<MPt> = path.iter().map(|q| MPt { p: point(surface, *q), a: *q, b: *q, t: [1.0, 0.0, 0.0] }).collect();
    let pieces: Vec<Run> =
        if pts.is_empty() { Vec::new() } else { clip(&pts, false, &[&pa]).into_iter().filter(|c| c.0.len() > 1).collect() };
    if pieces.is_empty() {
        return Err(Fail::new("nurbs.err.trim_no_crossing"));
    }
    let mut best = &pieces[0];
    for b in &pieces[1..] {
        if long3(&b.0) > long3(&best.0) {
            best = b;
        }
    }
    cut(&pa, &path_on(&pa, best)?, keep, tol)
}

/// `cutPath(surface, trim, path, closed, keep, tol = 0.001)`: cut ONE surface along a path in its own (u, v) whose ends are on the border
/// (or a closed loop), keeping the side of `keep`.
pub fn cut_path(surface: &Surface, trim: Option<&Trim>, path: &[P2], closed: bool, keep: P2, tol: f64) -> Result<Option<Trim>, Fail> {
    cut(&patch(surface, trim, 0, 1.0), &On { path: path.to_vec(), closed, carried: 0.0 }, keep, tol)
}

fn why_of(e: &crate::nurbs_analytic::Refuse) -> Fail {
    Fail::new(match e.why.as_str() {
        "tangent" => "nurbs.err.trim_tangent",
        "ssi_long" => "nurbs.err.trim_long",
        _ => "nurbs.err.trim_close",
    })
}

fn area_of(sf: &Surface, t: Option<&Trim>) -> f64 {
    tr::area(sf, t, &TessOpts { tol: 0.005, hair: 1e-10, ..TessOpts::default() })
}

/// The report of a trim.
#[derive(Clone, Debug)]
pub struct Report {
    pub length: f64,
    pub dev: f64,
    pub points: usize,
    pub carried: f64,
    pub area_a: f64,
    pub area_b: f64,
}
/// What `trimBySurface` gives back.
#[derive(Clone, Debug)]
pub struct Mutual {
    pub trim_a: Option<Trim>,
    pub trim_b: Option<Trim>,
    pub curve: Curve,
    pub closed: bool,
    pub report: Report,
}

/// `trimBySurface(sa, trimA, sb, trimB, { keepA, keepB, tol })`.
pub fn trim_by_surface(
    sa: &Surface,
    trim_a: Option<&Trim>,
    sb: &Surface,
    trim_b: Option<&Trim>,
    keep_a: Option<P2>,
    keep_b: Option<P2>,
    tol: f64,
) -> Result<Mutual, Fail> {
    let Some(keep_a) = keep_a else { return Err(fail_n("nurbs.err.trim_pick_off", 1.0)) };
    let t = if tol > 0.0 { tol } else { 0.01 };
    let pa = patch(sa, trim_a, 0, 1.0);
    let pb = patch(sb, trim_b, 1, 2.0);
    let chord = js::min(x::CHORD_REL * js::max(pa.w.size, pb.w.size), t * 0.1);
    let found = x::intersect(sa, sb, Some(chord), None).map_err(|e| why_of(&e))?;
    if found.curves.is_empty() {
        return Err(Fail::new("nurbs.err.trim_no_crossing"));
    }
    let mut pieces: Vec<Run> = Vec::new();
    for line in &found.curves {
        let mut pts: Vec<MPt> = line.pts.iter().map(from_pt).collect();
        bring_in(&pa, &mut pts)?;
        if keep_b.is_some() || pb.trim.is_some() {
            bring_in(&pb, &mut pts)?;
        }
        pieces.extend(clip(&pts, line.closed, &[&pa, &pb]).into_iter().filter(|c| c.0.len() > 1));
    }
    if pieces.is_empty() {
        return Err(Fail::new("nurbs.err.trim_no_crossing"));
    }
    let mut cuts: Vec<(&Patch, P2)> = vec![(&pa, keep_a)];
    if let Some(kb) = keep_b {
        cuts.push((&pb, kb));
    }
    if pieces.len() > 1 {
        // a line that ends on a hole is the clearer answer than "several lines"
        for (p, _) in &cuts {
            for c in &pieces {
                if !c.1
                    && [&c.0[0], &c.0[c.0.len() - 1]].iter().any(|q| !p.holes.is_empty() && border_of(p, q.uv(p.key)) == Some(Border::Hole))
                {
                    return Err(fail_n("nurbs.err.trim_crosses_hole", p.n));
                }
            }
        }
        if keep_b.is_some() {
            return Err(fail_n("nurbs.err.trim_many_lines", pieces.len() as f64));
        }
        let at = point(sa, keep_a);
        let far = |c: &Run| c.0.iter().fold(f64::INFINITY, |m, q| js::min(m, dist3(q.p, at)));
        let mut bi = 0;
        for i in 1..pieces.len() {
            if far(&pieces[i]) < far(&pieces[bi]) {
                bi = i;
            }
        }
        pieces = vec![pieces.swap_remove(bi)];
    }
    let piece = &pieces[0];
    // both worked out before anything is returned: a refusal leaves both as they were
    let ons: Vec<On> = cuts.iter().map(|(p, _)| path_on(p, piece)).collect::<Result<_, _>>()?;
    let trims: Vec<Option<Trim>> =
        cuts.iter().enumerate().map(|(i, (p, pick))| cut(p, &ons[i], *pick, t * 0.05)).collect::<Result<_, _>>()?;
    let spts: Vec<Pt> = piece.0.iter().map(to_pt).collect();
    let f = x::fit(&pa.w, &pb.w, &spts, js::min(t, 0.001), piece.1, 2000);
    let out_a = trims[0].clone();
    let out_b = if keep_b.is_some() { trims[1].clone() } else { trim_b.cloned() };
    let carried = ons.iter().fold(0.0, |m, o| js::max(m, o.carried));
    Ok(Mutual {
        report: Report {
            length: c::arc_length(&f.curve, None, None),
            dev: f.dev,
            points: piece.0.len(),
            carried,
            area_a: area_of(sa, out_a.as_ref()),
            area_b: area_of(sb, out_b.as_ref()),
        },
        trim_a: out_a,
        trim_b: out_b,
        curve: f.curve,
        closed: piece.1,
    })
}

// ------------------------------------------------------------------------------------------------ sheets of several surfaces

struct Side<'a> {
    items: &'a [SheetItem],
    key: usize,
    n: f64,
    info: SheetOut,
    faces: Vec<Patch>,
}
fn sheet_side(items: &[SheetItem], key: usize, n: f64, tol: f64) -> Result<Side<'_>, Fail> {
    let info = sh::sheet_of(items, &SheetOpts { tol, ..SheetOpts::default() })?;
    Ok(Side { items, key, n, info, faces: items.iter().map(|it| patch(&it.surface, it.trim.as_ref(), key, n)).collect() })
}
struct Bx {
    lo: P3,
    hi: P3,
}
fn box_of(sf: &Surface) -> Bx {
    let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for row in &sf.cvs {
        for p in row {
            for k in 0..3 {
                lo[k] = js::min(lo[k], p[k]);
                hi[k] = js::max(hi[k], p[k]);
            }
        }
    }
    Bx { lo, hi }
}
fn apart(a: &Bx, b: &Bx, tol: f64) -> bool {
    (0..3).any(|k| a.lo[k] > b.hi[k] + tol || b.lo[k] > a.hi[k] + tol)
}
fn name_of(side: &Side, i: usize) -> String {
    let it = &side.items[i];
    if !it.name.is_empty() {
        it.name.clone()
    } else if !it.id.is_empty() {
        it.id.clone()
    } else {
        (i + 1).to_string()
    }
}
fn uv_lerp(l: &[P2], h: (f64, usize, f64)) -> P2 {
    let (a, b) = (l[h.1], l[(h.1 + 1) % l.len()]);
    [a[0] + (b[0] - a[0]) * h.2, a[1] + (b[1] - a[1]) * h.2]
}
fn at3(pa: &Patch, uv: P2) -> P3 {
    point(&pa.s, uv)
}

struct OnBorder {
    uv: P2,
    d: f64,
    hole: bool,
}
/// The nearest place on the face's shown border.
fn on_border(pa: &Patch, uv: P2) -> OnBorder {
    let mut best: Option<OnBorder> = None;
    let mut loops: Vec<&Vec<P2>> = vec![&pa.outer];
    loops.extend(pa.holes.iter());
    for (k, l) in loops.iter().enumerate() {
        let h = loop_dist(pa, l, uv);
        let q = uv_lerp(l, h);
        let d = dist3(at3(pa, q), at3(pa, uv));
        if best.as_ref().is_none_or(|b| d < b.d) {
            best = Some(OnBorder { uv: q, d, hole: k > 0 });
        }
    }
    best.unwrap_or(OnBorder { uv, d: f64::INFINITY, hole: false })
}

/// Is the point (on face i's border) on the sheet's free boundary?
fn on_free(side: &Side, i: usize, uv: P2, tol: f64) -> bool {
    let pa = &side.faces[i];
    let it = &side.items[i];
    let p = at3(pa, uv);
    side.info.runs.iter().any(|r| {
        if r.face != i {
            return false;
        }
        let mut ts = vec![r.t0];
        if matches!(r.piece, SPieceRef::Loop { .. }) {
            let mut k = r.t0.floor() + 1.0;
            while k < r.t1 {
                ts.push(k);
                k += 1.0;
            }
        }
        ts.push(r.t1);
        let q: Vec<P2> = ts.iter().map(|t| sh::piece_uv(it, &r.piece, *t)).collect();
        for k in 0..q.len() - 1 {
            let h = near_seg(pa, uv, q[k], q[k + 1]);
            if dist3(at3(pa, [q[k][0] + (q[k + 1][0] - q[k][0]) * h.1, q[k][1] + (q[k + 1][1] - q[k][1]) * h.1]), p) <= tol {
                return true;
            }
        }
        false
    })
}

/// A join of one sheet that lies ON the other for part of its way would give pieces twice or not at all: refused by name.
fn along_joins(side: &Side, other: &Side, tol: f64) -> Result<(), Fail> {
    let boxes: Vec<Bx> = other.items.iter().map(|it| box_of(&it.surface)).collect();
    for e in &side.info.shared {
        let it = &side.items[e.a];
        let mut run = 0usize;
        let mut from: P3 = [0.0; 3];
        let mut uv0: Vec<Option<P2>> = vec![None; other.faces.len()];
        for k in 0..=48 {
            let uvk = sh::piece_uv(it, &e.piece, e.t0 + (e.t1 - e.t0) * f64::from(k) / 48.0);
            let p = point(&it.surface, uvk);
            let mut on = false;
            for (j, pa) in other.faces.iter().enumerate() {
                if apart(&Bx { lo: p, hi: p }, &boxes[j], tol) {
                    continue;
                }
                let (u, v, _, d) = s::closest_point(&pa.s, p, uv0[j].map(|a| (a[0], a[1])));
                uv0[j] = Some([u, v]);
                if d <= tol && shown(pa, [u, v]) {
                    on = true;
                    break;
                }
            }
            if !on {
                run = 0;
                continue;
            }
            if run == 0 {
                from = p;
            }
            run += 1;
            if run >= 3 && dist3(from, p) > 4.0 * tol {
                return Err(Fail::with(
                    "nurbs.err.trim_along_join",
                    vec![("a", FailVar::Text(name_of(side, e.a))), ("b", FailVar::Text(name_of(side, e.b)))],
                ));
            }
        }
    }
    Ok(())
}

struct SPiece {
    pts: Vec<MPt>,
    closed: bool,
    i: usize,
    j: usize,
}
struct Chain {
    list: Vec<(usize, bool)>,
    closed: bool,
}
struct Node {
    p: P3,
    ends: Vec<(usize, usize)>,
}

/// Pieces joined end to end. Three ends at one place = the line branches.
fn chains(pieces: &[SPiece], join: f64) -> Result<Vec<Chain>, Fail> {
    let mut nodes: Vec<Node> = Vec::new();
    let mut node_of: Vec<[usize; 2]> = vec![[0, 0]; pieces.len()];
    let mut out: Vec<Chain> = Vec::new();
    let mut used = vec![false; pieces.len()];
    for (ci, c) in pieces.iter().enumerate() {
        if c.closed {
            out.push(Chain { list: vec![(ci, false)], closed: true });
            used[ci] = true;
            continue;
        }
        let at = |p: P3, nodes: &mut Vec<Node>| -> usize {
            if let Some(i) = nodes.iter().position(|n| dist3(n.p, p) <= join) {
                return i;
            }
            nodes.push(Node { p, ends: Vec::new() });
            nodes.len() - 1
        };
        let a = at(c.pts[0].p, &mut nodes);
        let b = at(c.pts[c.pts.len() - 1].p, &mut nodes);
        node_of[ci] = [a, b];
        nodes[a].ends.push((ci, 0));
        nodes[b].ends.push((ci, 1));
    }
    if nodes.iter().any(|n| n.ends.len() > 2) {
        return Err(Fail::new("nurbs.err.trim_branches"));
    }
    let walk = |c0: usize, e0: usize, used: &mut Vec<bool>| -> Chain {
        let (mut c, mut e) = (c0, e0);
        let mut list = Vec::new();
        let start = node_of[c][e];
        loop {
            used[c] = true;
            list.push((c, e == 1));
            let n = node_of[c][1 - e];
            if n == start {
                return Chain { list, closed: true };
            }
            match nodes[n].ends.iter().find(|x| !used[x.0]) {
                None => return Chain { list, closed: false },
                Some(next) => {
                    c = next.0;
                    e = next.1;
                }
            }
        }
    };
    for n in &nodes {
        if n.ends.len() == 1 && !used[n.ends[0].0] {
            let ch = walk(n.ends[0].0, n.ends[0].1, &mut used);
            out.push(ch);
        }
    }
    for ci in 0..pieces.len() {
        if !used[ci] {
            let ch = walk(ci, 0, &mut used);
            out.push(ch);
        }
    }
    Ok(out)
}

struct FPath {
    face: usize,
    path: Vec<P2>,
    closed: bool,
}

/// The chain's stretches on each face of `side`, as open paths ending on the face's border (or one closed path).
fn face_paths(side: &Side, other: &Side, pieces: &[SPiece], chain: &Chain, join: f64) -> Result<(Vec<FPath>, f64), Fail> {
    let key = side.key;
    let face = |c: &SPiece| if key == 0 { c.i } else { c.j };
    struct Part {
        piece: usize,
        f: usize,
        pts: Vec<MPt>,
    }
    let mut parts: Vec<Part> = chain
        .list
        .iter()
        .map(|(pi, back)| {
            let p = &pieces[*pi];
            Part { piece: *pi, f: face(p), pts: if *back { p.pts.iter().rev().cloned().collect() } else { p.pts.clone() } }
        })
        .collect();
    if chain.list.len() == 1 && pieces[chain.list[0].0].closed {
        return Ok((vec![FPath { face: parts[0].f, path: parts[0].pts.iter().map(|q| q.uv(key)).collect(), closed: true }], 0.0));
    }
    if chain.closed {
        // start where the line enters a face, so a face's stretch is not cut in two
        let n = parts.len();
        if let Some(k) = (0..n).find(|i| parts[*i].f != parts[(i + n - 1) % n].f) {
            if k > 0 {
                parts.rotate_left(k);
            }
        }
    }
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for (qi, q) in parts.iter().enumerate() {
        match groups.last_mut() {
            Some(g) if parts[g[0]].f == q.f => g.push(qi),
            _ => groups.push(vec![qi]),
        }
    }
    let total: f64 = chain.list.iter().fold(0.0, |n, x| n + long3(&pieces[x.0].pts));
    let mut carried = 0.0;
    let mut paths: Vec<FPath> = Vec::new();
    for (gi, g) in groups.iter().enumerate() {
        let i = parts[g[0]].f;
        let pa = &side.faces[i];
        let mut path: Vec<P2> = Vec::new();
        for qi in g {
            let skip = if path.is_empty() { 0 } else { 1 };
            for pt in parts[*qi].pts.iter().skip(skip) {
                path.push(pt.uv(key));
            }
        }
        for k in 1..path.len() {
            if (pa.w.cu && (path[k][0] - path[k - 1][0]).abs() > pa.du / 2.0)
                || (pa.w.cv && (path[k][1] - path[k - 1][1]).abs() > pa.dv / 2.0)
            {
                return Err(fail_n("nurbs.err.trim_seam", side.n));
            }
        }
        if chain.closed && groups.len() == 1 {
            paths.push(FPath { face: i, path, closed: true });
            continue;
        }
        for e in 0..2 {
            let end = if e == 1 { path.len() - 1 } else { 0 };
            let b = on_border(pa, path[end]);
            let chain_end = !chain.closed && if e == 1 { gi == groups.len() - 1 } else { gi == 0 };
            if b.d <= join {
                if b.hole {
                    return Err(fail_n("nurbs.err.trim_crosses_hole", side.n));
                }
                if chain_end && !on_free(side, i, b.uv, join) {
                    return Err(fail_n("nurbs.err.trim_not_across", side.n));
                }
                path[end] = b.uv;
                continue;
            }
            if !chain_end {
                return Err(fail_n("nurbs.err.trim_not_across", side.n));
            }
            // the line ends inside this face: only where the other sheet itself ends (never at one of its joins) is it carried straight on
            let part = &parts[if e == 1 { g[g.len() - 1] } else { g[0] }];
            let last = if e == 1 { &part.pts[part.pts.len() - 1] } else { &part.pts[0] };
            let c = &pieces[part.piece];
            let oi = if key == 0 { c.j } else { c.i };
            let ok = on_border(&other.faces[oi], last.uv(other.key));
            if ok.d <= join && !on_free(other, oi, ok.uv, join) {
                return Err(fail_n("nurbs.err.trim_not_across", side.n));
            }
            let leg: Vec<P2> = part.pts.iter().map(|q| q.uv(key)).collect();
            let a = if e == 1 { leg[0] } else { leg[leg.len() - 1] };
            let z = if e == 1 { leg[leg.len() - 1] } else { leg[0] };
            let len = js::hypot2((z[0] - a[0]) / pa.du, (z[1] - a[1]) / pa.dv);
            if !(len > ON) || leg.iter().any(|p| near_seg(pa, *p, a, z).0 > 1e-6 * js::max(len, 0.01)) {
                return Err(fail_n("nurbs.err.trim_not_across", side.n));
            }
            let to = reach(pa, path[end], [z[0] - a[0], z[1] - a[1]]);
            let Some(to) = to.filter(|t| on_free(side, i, *t, join)) else { return Err(fail_n("nurbs.err.trim_not_across", side.n)) };
            let gap = dist3(at3(pa, path[end]), at3(pa, to));
            if !(gap <= CARRY * total * (1.0 + 1e-9)) {
                return Err(fail_n("nurbs.err.trim_not_across", side.n));
            }
            carried = js::max(carried, gap);
            if e == 1 {
                path.push(to);
            } else {
                path.insert(0, to);
            }
        }
        paths.push(FPath { face: i, path, closed: false });
    }
    Ok((paths, carried))
}

#[derive(Clone)]
struct Region {
    outer: Vec<P2>,
    rect_outer: bool,
    holes: Vec<Vec<P2>>,
    cut: bool,
}

/// A region cut along a path: the two regions.
fn split(pa: &Patch, r: &Region, path: &[P2], closed: bool) -> Result<[Region; 2], Fail> {
    if closed {
        let l: Vec<P2> = path.iter().map(|p| clamp2(pa, *p)).collect();
        let in_l = |h: &Vec<P2>| in_poly(&l, h[0][0], h[0][1]);
        let mut hs: Vec<Vec<P2>> = r.holes.iter().filter(|h| !in_l(h)).cloned().collect();
        hs.push(l.clone());
        return Ok([
            Region { holes: r.holes.iter().filter(|h| in_l(h)).cloned().collect(), outer: l, rect_outer: false, cut: false },
            Region { outer: r.outer.clone(), rect_outer: r.rect_outer, holes: hs, cut: false },
        ]);
    }
    let b = &r.outer;
    let n = b.len();
    let place = |p: P2| -> Result<(f64, P2), Fail> {
        let h = loop_dist(pa, b, p);
        if h.0 > 1e-5 {
            return Err(Fail::new("nurbs.err.trim_branches"));
        }
        Ok((h.1 as f64 + h.2, uv_lerp(b, h)))
    };
    let e0 = place(path[0])?;
    let e1 = place(path[path.len() - 1])?;
    let mut line = vec![e0.1];
    line.extend(path[1..path.len() - 1].iter().map(|p| clamp2(pa, *p)));
    line.push(e1.1);
    let _ = n;
    let mk = |dir: f64| -> Region {
        let mut outer = line.clone();
        outer.extend(walk(b, e0.0, e1.0, dir));
        let holes = r.holes.iter().filter(|h| h.iter().all(|p| in_poly(&outer, p[0], p[1]))).cloned().collect();
        Region { outer, rect_outer: false, holes, cut: false }
    };
    Ok([mk(1.0), mk(-1.0)])
}
fn holds(r: &Region, p: P2) -> bool {
    in_poly(&r.outer, p[0], p[1]) && !r.holes.iter().any(|h| in_poly(h, p[0], p[1]))
}

/// A region as a trim of its surface, checked as every other trim is.
fn trim_of(pa: &Patch, r: &Region, n: f64) -> Result<Option<Trim>, Fail> {
    let mut p2 = Patch { ..clone_patch(pa) };
    p2.n = n;
    let t = add_loops(&p2, if r.rect_outer { None } else { Some(&r.outer) }, &r.holes)?;
    clean(pa, t)
}
fn clone_patch(pa: &Patch) -> Patch {
    Patch {
        s: pa.s.clone(),
        trim: pa.trim.clone(),
        key: pa.key,
        n: pa.n,
        w: pa.w.clone(),
        ua: pa.ua,
        ub: pa.ub,
        va: pa.va,
        vb: pa.vb,
        du: pa.du,
        dv: pa.dv,
        outer: pa.outer.clone(),
        rect_outer: pa.rect_outer,
        holes: pa.holes.clone(),
    }
}

fn root(up: &mut [usize], mut i: usize) -> usize {
    while up[i] != i {
        up[i] = up[up[i]];
        i = up[i];
    }
    i
}

/// The face and the point of a sheet the user clicked.
#[derive(Clone, Debug)]
pub struct Pick {
    pub face: usize,
    pub uv: Option<P2>,
}

/// What stays of one face: its trims (a face with none is wholly dropped); `same` when the face is as it was.
#[derive(Clone, Debug)]
pub struct FaceOut {
    pub face: usize,
    pub trims: Vec<Option<Trim>>,
    pub same: bool,
}

/// One sheet cut along its face paths: per face the trims of what stays on the picked side.
fn cut_sheet(side: &Side, paths: &[FPath], pick: &Pick, tol: f64, join: f64) -> Result<Vec<FaceOut>, Fail> {
    let mut regions: Vec<Vec<Region>> = side
        .faces
        .iter()
        .map(|p| vec![Region { outer: p.outer.clone(), rect_outer: p.rect_outer, holes: p.holes.clone(), cut: false }])
        .collect();
    let thinned: Vec<FPath> = paths
        .iter()
        .map(|q| {
            let pa = &side.faces[q.face];
            let max = js::max(16.0, tr::MAX_LOOP_POINTS as f64 - if q.closed { 0.0 } else { pa.outer.len() as f64 + 2.0 }) as i64;
            FPath { face: q.face, path: thin(pa, &q.path, q.closed, tol, max), closed: q.closed }
        })
        .collect();
    for q in &thinned {
        let pa = &side.faces[q.face];
        let l = &q.path;
        let m = (l.len() - 1) / 2;
        let (a, b) = (l[m], l.get(m + 1).copied().unwrap_or(l[m]));
        let mid_p = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
        let list = &regions[q.face];
        let k = if q.closed {
            list.iter().position(|r| holds(r, l[0]))
        } else {
            list.iter().position(|r| holds(r, mid_p) && [l[0], l[l.len() - 1]].iter().all(|p| loop_dist(pa, &r.outer, *p).0 <= 1e-5))
        };
        let Some(k) = k else { return Err(Fail::new("nurbs.err.trim_branches")) };
        let parts = split(pa, &list[k], l, q.closed)?;
        let list = &mut regions[q.face];
        list.splice(k..k + 1, parts.into_iter().map(|r| Region { cut: true, ..r }));
    }
    // join the regions over the shared edges
    let mut start: Vec<usize> = Vec::new();
    let mut total = 0;
    for list in &regions {
        start.push(total);
        total += list.len();
    }
    let mut up: Vec<usize> = (0..total).collect();
    let region_at = |f: usize, uv: P2| -> usize {
        let list = &regions[f];
        if list.len() == 1 {
            return start[f];
        }
        let (mut best, mut d) = (0, f64::INFINITY);
        for (k, r) in list.iter().enumerate() {
            let mut loops: Vec<&Vec<P2>> = vec![&r.outer];
            loops.extend(r.holes.iter());
            for l in loops {
                let h = loop_dist(&side.faces[f], l, uv);
                if h.0 < d {
                    d = h.0;
                    best = k;
                }
            }
        }
        start[f] + best
    };
    let mut crossings: Vec<P3> = Vec::new();
    for q in &thinned {
        if !q.closed {
            for p in [q.path[0], q.path[q.path.len() - 1]] {
                crossings.push(at3(&side.faces[q.face], p));
            }
        }
    }
    for e in &side.info.shared {
        let it = &side.items[e.a];
        let pa = &side.faces[e.b];
        let at = |t: f64| point(&it.surface, sh::piece_uv(it, &e.piece, t));
        let mut cuts = vec![e.t0, e.t1];
        for c in &crossings {
            // where the line meets this edge, as the edge's own parameter
            let (mut best, mut d, mut h) = (e.t0, f64::INFINITY, (e.t1 - e.t0) / 64.0);
            for k in 0..=64 {
                let xx = dist3(at(e.t0 + h * f64::from(k)), *c);
                if xx < d {
                    d = xx;
                    best = e.t0 + h * f64::from(k);
                }
            }
            for _ in 0..30 {
                for t in [best - h / 2.0, best + h / 2.0] {
                    if t < e.t0 || t > e.t1 {
                        continue;
                    }
                    let xx = dist3(at(t), *c);
                    if xx < d {
                        d = xx;
                        best = t;
                    }
                }
                h /= 2.0;
            }
            if d <= join {
                cuts.push(best);
            }
        }
        js::sort_by(&mut cuts, |p, q| p - q);
        for k in 0..cuts.len() - 1 {
            if dist3(at(cuts[k]), at(cuts[k + 1])) <= join && dist3(at(cuts[k]), at((cuts[k] + cuts[k + 1]) / 2.0)) <= join {
                continue;
            }
            let t = (cuts[k] + cuts[k + 1]) / 2.0;
            let uv = sh::piece_uv(it, &e.piece, t);
            let (ru, rv, _, rd) = s::closest_point(&pa.s, at(t), None);
            if rd > join {
                continue;
            }
            let i = region_at(e.a, uv);
            let j = region_at(e.b, [ru, rv]);
            let (ri, rj) = (root(&mut up, i), root(&mut up, j));
            up[ri] = rj;
        }
    }
    let p0 = &side.faces[pick.face];
    let pick_uv = match pick.uv {
        Some(uv) if shown(p0, uv) => uv,
        _ => return Err(fail_n("nurbs.err.trim_pick_off", side.n)),
    };
    let Some(k0) = regions[pick.face].iter().position(|r| holds(r, pick_uv)) else { return Err(fail_n("nurbs.err.trim_pick_off", side.n)) };
    let kept = root(&mut up, start[pick.face] + k0);
    // the line must really part what is kept from what is dropped
    for q in &thinned {
        let pa = &side.faces[q.face];
        let l = &q.path;
        let m = (l.len() - 1) / 2;
        let (a, b) = (l[m], l[(m + 1) % l.len()]);
        let (dx, dy) = ((b[0] - a[0]) / pa.du, (b[1] - a[1]) / pa.dv);
        let hy = js::hypot2(dx, dy);
        let ll = if js::truthy(hy) { hy } else { 1.0 };
        let mut sides = [false; 2];
        for (si, sg) in [1.0, -1.0].iter().enumerate() {
            let p = [(a[0] + b[0]) / 2.0 - sg * (dy / ll) * 2e-6 * pa.du, (a[1] + b[1]) / 2.0 + sg * (dx / ll) * 2e-6 * pa.dv];
            sides[si] = match regions[q.face].iter().position(|r| holds(r, p)) {
                Some(k) => root(&mut up, start[q.face] + k) == kept,
                None => false,
            };
        }
        if sides[0] && sides[1] {
            return Err(fail_n("nurbs.err.trim_not_across", side.n));
        }
    }
    let mut out = Vec::new();
    for (f, list) in regions.iter().enumerate() {
        let stay: Vec<&Region> = list.iter().enumerate().filter(|(k, _)| root(&mut up, start[f] + *k) == kept).map(|(_, r)| r).collect();
        if stay.len() == 1 && !stay[0].cut {
            out.push(FaceOut { face: f, trims: vec![side.items[f].trim.clone()], same: true });
        } else {
            let mut trims = Vec::new();
            for r in stay {
                trims.push(trim_of(&side.faces[f], r, side.n)?);
            }
            out.push(FaceOut { face: f, trims, same: false });
        }
    }
    Ok(out)
}

/// What `trimSheets` gives back.
#[derive(Clone, Debug)]
pub struct Sheets {
    pub a: Vec<FaceOut>,
    pub b: Option<Vec<FaceOut>>,
    pub curve: Curve,
    pub closed: bool,
    pub report: Report,
}

/// `trimSheets(facesA, facesB, { pickA, pickB, tol, joinA, joinB })`.
pub fn trim_sheets(
    faces_a: &[SheetItem],
    faces_b: &[SheetItem],
    pick_a: Option<&Pick>,
    pick_b: Option<&Pick>,
    tol: f64,
    join_a: f64,
    join_b: f64,
) -> Result<Sheets, Fail> {
    let Some(pick_a) = pick_a else { return Err(fail_n("nurbs.err.trim_pick_off", 1.0)) };
    let t = if tol > 0.0 { tol } else { 0.01 };
    let near = js::max(0.05, t);
    let join = js::max(js::max(0.05, t * 5.0), js::max(join_a * 1.01, join_b * 1.01));
    let sa = sheet_side(faces_a, 0, 1.0, js::max(near, join_a))?;
    let sb = sheet_side(faces_b, 1, 2.0, js::max(near, join_b))?;
    along_joins(&sa, &sb, t)?;
    along_joins(&sb, &sa, t)?;
    let boxes_b: Vec<Bx> = faces_b.iter().map(|it| box_of(&it.surface)).collect();
    let mut pieces: Vec<SPiece> = Vec::new();
    for (i, fa) in faces_a.iter().enumerate() {
        for (j, fb) in faces_b.iter().enumerate() {
            let ba = box_of(&fa.surface);
            let bb = &boxes_b[j];
            if apart(&ba, bb, join) {
                continue;
            }
            // two faces that only meet in one plane of space, each reaching away from it, can touch there but not cross
            if (0..3).any(|k| {
                ba.hi[k] - ba.lo[k] > join
                    && bb.hi[k] - bb.lo[k] > join
                    && js::min(ba.hi[k], bb.hi[k]) - js::max(ba.lo[k], bb.lo[k]) <= join
            }) {
                continue;
            }
            let (pa, pb) = (&sa.faces[i], &sb.faces[j]);
            let chord = js::min(x::CHORD_REL * js::max(pa.w.size, pb.w.size), t * 0.1);
            let found = x::intersect(&fa.surface, &fb.surface, Some(chord), None).map_err(|e| why_of(&e))?;
            for line in &found.curves {
                let mut pts: Vec<MPt> = line.pts.iter().map(from_pt).collect();
                bring_in(pa, &mut pts)?;
                if pick_b.is_some() || pb.trim.is_some() {
                    bring_in(pb, &mut pts)?;
                }
                for (cp, cc) in clip(&pts, line.closed, &[pa, pb]) {
                    if cp.len() > 1 && long3(&cp) > join {
                        pieces.push(SPiece { pts: cp, closed: cc, i, j });
                    }
                }
            }
        }
    }
    if pieces.is_empty() {
        return Err(Fail::new("nurbs.err.trim_no_crossing"));
    }
    let mut lines = chains(&pieces, join)?;
    let cuts: Vec<(&Side, &Side, &Pick)> = match pick_b {
        Some(pb) => vec![(&sa, &sb, pick_a), (&sb, &sa, pb)],
        None => vec![(&sa, &sb, pick_a)],
    };
    if lines.len() > 1 {
        for (side, _, _) in &cuts {
            for c in &pieces {
                let pa = &side.faces[if side.key == 0 { c.i } else { c.j }];
                if !c.closed
                    && !pa.holes.is_empty()
                    && [&c.pts[0], &c.pts[c.pts.len() - 1]].iter().any(|q| {
                        let b = on_border(pa, q.uv(side.key));
                        b.hole && b.d <= join
                    })
                {
                    return Err(fail_n("nurbs.err.trim_crosses_hole", side.n));
                }
            }
        }
        if pick_b.is_some() {
            return Err(fail_n("nurbs.err.trim_many_lines", lines.len() as f64));
        }
        let Some(uv) = pick_a.uv else { return Err(fail_n("nurbs.err.trim_pick_off", 1.0)) };
        let at = at3(&sa.faces[pick_a.face], uv);
        let far = |l: &Chain| l.list.iter().fold(f64::INFINITY, |m, x| pieces[x.0].pts.iter().fold(m, |m2, q| js::min(m2, dist3(q.p, at))));
        let mut bi = 0;
        for i in 1..lines.len() {
            if far(&lines[i]) < far(&lines[bi]) {
                bi = i;
            }
        }
        lines = vec![lines.swap_remove(bi)];
    }
    let line = &lines[0];
    // everything is worked out before anything is returned: a refusal leaves every surface as it was
    let mut worked: Vec<(f64, Vec<FaceOut>)> = Vec::new();
    for (side, other, pick) in &cuts {
        let (paths, carried) = face_paths(side, other, &pieces, line, join)?;
        worked.push((carried, cut_sheet(side, &paths, pick, t * 0.05, join)?));
    }
    let (mut dev, mut points) = (0.0, 0usize);
    let mut curves: Vec<Curve> = Vec::new();
    for (pi, _) in &line.list {
        let piece = &pieces[*pi];
        let spts: Vec<Pt> = piece.pts.iter().map(to_pt).collect();
        let f = x::fit(&sa.faces[piece.i].w, &sb.faces[piece.j].w, &spts, js::min(t, 0.001), piece.closed, 2000);
        dev = js::max(dev, f.dev);
        points += piece.pts.len();
        curves.push(f.curve);
    }
    let curve = if curves.len() > 1 { c::join(&curves, join).map_err(Fail::new)? } else { curves.swap_remove(0) };
    let area_side = |side: &Side, faces: &[FaceOut]| -> f64 {
        faces.iter().fold(0.0, |n, f| n + f.trims.iter().fold(0.0, |m, t0| m + area_of(&side.faces[f.face].s, t0.as_ref())))
    };
    let carried = worked.iter().fold(0.0, |m, w| js::max(m, w.0));
    let area_a = area_side(&sa, &worked[0].1);
    let area_b = if pick_b.is_some() {
        area_side(&sb, &worked[1].1)
    } else {
        let whole: Vec<FaceOut> =
            faces_b.iter().enumerate().map(|(f, it)| FaceOut { face: f, trims: vec![it.trim.clone()], same: true }).collect();
        area_side(&sb, &whole)
    };
    let mut it = worked.into_iter();
    let a = it.next().map(|w| w.1).unwrap_or_default();
    let b = it.next().map(|w| w.1);
    Ok(Sheets {
        a,
        b,
        curve: curve.clone(),
        closed: line.closed,
        report: Report { length: c::arc_length(&curve, None, None), dev, points, carried, area_a, area_b },
    })
}
