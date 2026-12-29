//! nurbs/extendto.js — cc-nurbs (0.16, MW.1624): move one edge of a surface BACK by a distance, or take it UP TO a surface, a plane, a
//! curve or a body. Ported from `modelcraft-v0.17.0/app/nurbs/extendto.js`: `lengthen`, `shorten`, `up_to`, `strip_up_to` and their
//! helpers (`frame`, `leave`, `grow`, `longer`, `clip_loop`, `plane_patch`, `reach_of`, `faces_of`, `shown_runs`, `crossings`,
//! `chain`, `across`, `pick`, `curve_pieces`, `solve`, `graph`, `reshape`, `dense`, `end_on`, `gap_of`, `curve_dist`, `seek`, `finish`).
//!
//! Everything works in a FRAME where the edge to move is u = 1 and both parameters run 0..1 (swap and reverse of the surface only, so
//! the front of the surface is kept when the frame is left again). A refusal is a [`Fail`] with the JS code.

use crate::js;
use crate::nurbs_basis::{self as ba, KTOL};
use crate::nurbs_construct as co;
use crate::nurbs_curve::{self as c, Curve};
use crate::nurbs_fit as fit;
use crate::nurbs_mutual as mu;
use crate::nurbs_project as pj;
use crate::nurbs_ssi as ssi;
use crate::nurbs_surface::{self as s, Surface};
use crate::nurbs_trim::{self as t, Fail, FailVar, Trim};

type P3 = [f64; 3];
type P2 = [f64; 2];
type R<T> = Result<T, Fail>;

fn cf(code: &'static str) -> Fail {
    Fail::new(code)
}
fn lerp(a: f64, b: f64, x: f64) -> f64 {
    a + (b - a) * x
}
fn sub(a: P3, b: P3) -> P3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn add(a: P3, b: P3) -> P3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn mul(a: P3, x: f64) -> P3 {
    [a[0] * x, a[1] * x, a[2] * x]
}
fn dot(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: P3, b: P3) -> P3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn len(a: P3) -> f64 {
    dot(a, a).sqrt()
}
fn dist(a: P3, b: P3) -> f64 {
    len(sub(a, b))
}
fn norm(a: P3) -> P3 {
    let l = len(a);
    if l > 1e-300 { mul(a, 1.0 / l) } else { [0.0; 3] }
}
fn vlerp(a: P3, b: P3, x: f64) -> P3 {
    add(a, mul(sub(b, a), x))
}

/// A face of a target: a surface and its trim.
#[derive(Clone, Debug)]
pub struct Face {
    pub surface: Surface,
    pub trim: Option<Trim>,
}

/// What an edge is taken up to: `{ surfaces }`, `{ plane: { o, n } }` or `{ curve }`.
#[derive(Clone, Debug, Default)]
pub struct Target {
    pub surfaces: Option<Vec<Face>>,
    pub plane: Option<(P3, P3)>,
    pub curve: Option<Curve>,
}

/// What the operations report.
#[derive(Clone, Debug, Default)]
pub struct Report {
    pub exact: Option<bool>,
    pub kind: Option<&'static str>,
    pub length: Option<f64>,
    pub joint: Option<f64>,
    pub taken: Option<f64>,
    pub moved: Option<f64>,
    pub trim_edge: Option<bool>,
    pub deviation: Option<f64>,
    /// `Some(None)`: the key is there and `null` (a curve target)
    pub gap: Option<Option<f64>>,
    /// `{ gap, angle, cls }` of the strip against the surface
    pub meets: Option<(f64, f64, &'static str)>,
}

/// `{ surface, trim, report }`.
#[derive(Clone, Debug)]
pub struct Out {
    pub surface: Surface,
    pub trim: Option<Trim>,
    pub report: Report,
}

// ------------------------------------------------------------------------------------------------ the frame

struct Frame {
    w: Surface,
    dir: char,
    flip: bool,
    ua: f64,
    ub: f64,
    va: f64,
    vb: f64,
}

impl Frame {
    fn to_frame(&self, p: P2) -> P2 {
        let mut a = (p[0] - self.ua) / (self.ub - self.ua);
        let mut b = (p[1] - self.va) / (self.vb - self.va);
        if self.dir == 'v' {
            std::mem::swap(&mut a, &mut b);
        }
        [if self.flip { 1.0 - a } else { a }, b]
    }
    fn out(&self, x: &Surface) -> R<Surface> {
        let r = if self.flip { s::reverse(x, 'u').map_err(cf)? } else { x.clone() };
        Ok(if self.dir == 'v' { s::swap(&r) } else { r })
    }
    fn out_uv(&self, p: P2) -> P2 {
        let mut a = p[0];
        let b = p[1];
        if self.flip {
            a = 1.0 - a;
        }
        if self.dir == 'v' { [b, a] } else { [a, b] }
    }
}

/// `s` with `edge` as u = 1 over 0..1, and the maps of (u, v) there and back.
fn frame(sf: &Surface, edge: &str) -> R<Frame> {
    let e = s::edge_params(sf, edge).map_err(cf)?;
    let dir = e.dir;
    let flip = edge.chars().nth(1) == Some('0');
    let (ua, ub) = s::domain_u(sf);
    let (va, vb) = s::domain_v(sf);
    let mut w = if dir == 'v' { s::swap(sf) } else { sf.clone() };
    if flip {
        w = s::reverse(&w, 'u').map_err(cf)?;
    }
    let w = s::reparam(&w, (0.0, 1.0), (0.0, 1.0));
    Ok(Frame { w, dir, flip, ua, ub, va, vb })
}

fn map_trim(trim: &Option<Trim>, f: &dyn Fn(P2) -> P2) -> Option<Trim> {
    trim.as_ref().map(|tr| Trim {
        outer: tr.outer.as_ref().map(|o| o.iter().map(|p| f(*p)).collect()),
        holes: tr.holes.iter().map(|h| h.iter().map(|p| f(*p)).collect()).collect(),
    })
}

/// The frame's surface and trim back in the surface's own directions.
fn leave(fr: &Frame, surface: &Surface, trim: &Option<Trim>) -> R<(Surface, Option<Trim>)> {
    let out = fr.out(surface)?;
    let tr = match map_trim(trim, &|p| fr.out_uv(p)) {
        Some(m) => t::clean_trim(m.outer.as_deref(), Some(&m.holes), &out)?,
        None => None,
    };
    Ok((out, tr))
}

/// The length of the middle iso-curve across the edge from u = 0 to u.
fn mid_length(w: &Surface, u: f64) -> f64 {
    c::arc_length(&s::iso_curve(w, 'v', 0.5), Some(0.0), Some(u))
}

fn on_edge(p: P2, k: f64) -> bool {
    (p[0] - k).abs() < 1e-9
}

/// The trim of a surface extended from u = k (the old edge, now inside) to u = 1: the outer loop grows with the edge it reaches.
fn grow(trim: &Option<Trim>, k: f64) -> R<Option<Trim>> {
    let Some(tr) = trim else { return Ok(None) };
    let holes: Vec<Vec<P2>> = tr.holes.iter().map(|h| h.iter().map(|p| [p[0] * k, p[1]]).collect()).collect();
    let Some(outer) = &tr.outer else { return Ok(Some(Trim { outer: None, holes })) };
    let l: Vec<P2> = outer.iter().map(|p| [p[0] * k, p[1]]).collect();
    let mut out: Vec<P2> = Vec::new();
    let mut grown = false;
    for i in 0..l.len() {
        let p = l[i];
        let q = l[(i + 1) % l.len()];
        out.push(p);
        if on_edge(p, k) && on_edge(q, k) && (p[1] - q[1]).abs() > 1e-12 {
            out.push([1.0, p[1]]);
            out.push([1.0, q[1]]);
            grown = true;
        }
    }
    if !grown {
        return Err(cf("nurbs.err.extend_trim"));
    }
    Ok(Some(Trim { outer: Some(out), holes }))
}

/// A surface in the frame with its trim, the old edge's u, and how far it was carried.
#[derive(Clone)]
struct Built {
    w: Surface,
    trim: Option<Trim>,
    k: f64,
    length: Option<f64>,
}

/// Natural extension in the frame.
fn longer(w: &Surface, trim: &Option<Trim>, length: f64) -> R<Built> {
    if !(length > 0.0) {
        return Ok(Built { w: w.clone(), trim: trim.clone(), k: 1.0, length: None });
    }
    let (surf, l1, joint) = co::extend(w, "u1", length).map_err(cf)?;
    Ok(Built { w: surf, trim: grow(trim, joint)?, k: joint, length: Some(l1) })
}

/// `lengthen(s, trim, edge, length)`: natural extension, the trim stays where it was.
pub fn lengthen(sf: &Surface, trim: &Option<Trim>, edge: &str, length: f64) -> R<Out> {
    if !(length > 0.0) {
        return Err(cf("nurbs.err.length"));
    }
    if trim.is_none() {
        let (surf, l1, joint) = co::extend(sf, edge, length).map_err(cf)?;
        return Ok(Out {
            surface: surf,
            trim: None,
            report: Report { exact: Some(true), length: Some(l1), joint: Some(joint), ..Default::default() },
        });
    }
    let fr = frame(sf, edge)?;
    let r = longer(&fr.w, &map_trim(trim, &|p| fr.to_frame(p)), length)?;
    let (surface, tr) = leave(&fr, &r.w, &r.trim)?;
    Ok(Out { surface, trim: tr, report: Report { exact: Some(true), length: r.length, joint: Some(r.k), ..Default::default() } })
}

// ------------------------------------------------------------------------------------------------ set back by a distance

/// The loop cut to u ≤ at (Sutherland–Hodgman against one straight line).
fn clip_loop(l: &[P2], at: f64) -> Vec<P2> {
    let mut out = Vec::new();
    for i in 0..l.len() {
        let p = l[i];
        let q = l[(i + 1) % l.len()];
        let pin = p[0] <= at + 1e-12;
        let qin = q[0] <= at + 1e-12;
        if pin {
            out.push(p);
        }
        if pin != qin {
            let tt = (at - p[0]) / (q[0] - p[0]);
            out.push([at, lerp(p[1], q[1], tt)]);
        }
    }
    out
}

fn mm(x: f64) -> Fail {
    Fail::with("nurbs.err.extend_used_up", vec![("mm", FailVar::Num(js::round(x * 1000.0) / 1000.0))])
}

/// `shorten(s, trim, edge, distance)`: the edge moved back by `distance` (measured along the middle iso-curve).
pub fn shorten(sf: &Surface, trim: &Option<Trim>, edge: &str, distance: f64) -> R<Out> {
    if !(distance > 0.0 && distance.is_finite()) {
        return Err(cf("nurbs.err.length"));
    }
    let fr = frame(sf, edge)?;
    let w = &fr.w;
    let total = mid_length(w, 1.0);
    if !(distance < total * (1.0 - 1e-6)) {
        return Err(mm(total));
    }
    let (mut lo, mut hi) = (0.0f64, 1.0f64);
    for _ in 0..60 {
        let m = (lo + hi) / 2.0;
        if total - mid_length(w, m) > distance {
            lo = m;
        } else {
            hi = m;
        }
    }
    let at = (lo + hi) / 2.0;
    let part = s::reparam(&s::split(w, 'u', at).map_err(cf)?.0, (0.0, 1.0), (0.0, 1.0));
    let mut tr = map_trim(trim, &|p| fr.to_frame(p));
    if let Some(tt) = &tr {
        for h in &tt.holes {
            if h.iter().any(|p| p[0] < at - 1e-9) && h.iter().any(|p| p[0] > at + 1e-9) {
                return Err(cf("nurbs.err.extend_hole"));
            }
        }
        let mut outer: Option<Vec<P2>> = None;
        if let Some(o) = &tt.outer {
            let cl = clip_loop(o, at);
            let mx = cl.iter().fold(f64::NEG_INFINITY, |a, p| js::max(a, p[0]));
            let mn = cl.iter().fold(f64::INFINITY, |a, p| js::min(a, p[0]));
            if cl.len() < 3 || mx - mn < 1e-9 {
                return Err(mm(total));
            }
            outer = Some(cl.iter().map(|p| [p[0] / at, p[1]]).collect());
        }
        let holes: Vec<Vec<P2>> = tt
            .holes
            .iter()
            .filter(|h| h.iter().all(|p| p[0] <= at + 1e-9))
            .map(|h| h.iter().map(|p| [p[0] / at, p[1]]).collect())
            .collect();
        tr = Some(Trim { outer, holes });
    }
    let (surface, tr2) = leave(&fr, &part, &tr)?;
    Ok(Out {
        surface,
        trim: tr2,
        report: Report { exact: Some(true), kind: Some("shorter"), taken: Some(total - mid_length(w, at)), ..Default::default() },
    })
}

// ------------------------------------------------------------------------------------------------ the target

/// A flat patch on the plane, large enough to stand behind anything within `reach` of `near`.
fn plane_patch(o: P3, n: P3, near: P3, reach: f64) -> R<Surface> {
    let nn = norm(n);
    if !(len(nn) > 0.5) {
        return Err(cf("nurbs.err.extend_target"));
    }
    let e1 = norm(cross(nn, if nn[0].abs() < 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] }));
    let e2 = cross(nn, e1);
    let cc = sub(near, mul(nn, dot(sub(near, o), nn)));
    let p = |a: f64, b: f64| add(cc, add(mul(e1, a * reach), mul(e2, b * reach)));
    Ok(Surface {
        deg_u: 1,
        deg_v: 1,
        knots_u: vec![0.0, 0.0, 2.0 * reach, 2.0 * reach],
        knots_v: vec![0.0, 0.0, 2.0 * reach, 2.0 * reach],
        cvs: vec![vec![p(-1.0, -1.0), p(-1.0, 1.0)], vec![p(1.0, -1.0), p(1.0, 1.0)]],
        w: None,
    })
}

fn box_of(list: &[P3]) -> (P3, P3) {
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    for q in list {
        for i in 0..3 {
            if q[i] < min[i] {
                min[i] = q[i];
            }
            if q[i] > max[i] {
                max[i] = q[i];
            }
        }
    }
    (min, max)
}

/// How far the edge may have to go: past the target's far side, with room to spare.
fn reach_of(sf: &Surface, target: &Target) -> f64 {
    let (amin, amax) = s::bbox(sf);
    let size = s::size(sf);
    let mut pts: Vec<P3> = vec![amin, amax];
    if let Some(fs) = &target.surfaces {
        for f in fs {
            let (a, b) = s::bbox(&f.surface);
            pts.push(a);
            pts.push(b);
        }
    }
    if let Some(cu) = &target.curve {
        pts.extend(cu.cvs.iter().copied());
    }
    if let Some((o, n)) = &target.plane {
        let mid = mul(add(amin, amax), 0.5);
        let nn = norm(*n);
        pts.push(sub(mid, mul(nn, dot(sub(mid, *o), nn))));
    }
    let (bmin, bmax) = box_of(&pts);
    1.5 * dist(bmin, bmax) + size
}

fn faces_of(target: &Target, sf: &Surface, reach: f64) -> R<Vec<Face>> {
    if let Some((o, n)) = &target.plane {
        let (ua, ub) = s::domain_u(sf);
        let (va, vb) = s::domain_v(sf);
        let near = s::point(sf, (ua + ub) / 2.0, (va + vb) / 2.0);
        return Ok(vec![Face { surface: plane_patch(*o, *n, near, 3.0 * reach)?, trim: None }]);
    }
    match &target.surfaces {
        Some(l) if !l.is_empty() => Ok(l.clone()),
        _ => Err(cf("nurbs.err.extend_target")),
    }
}

/// A point of a marched line: in space, in E's (u, v), and on the target face (not for a curve target).
#[derive(Clone, Debug)]
struct Q {
    p: P3,
    uv: P2,
    t: Option<P2>,
    face: usize,
    joint: bool,
}

fn mix(a: &Q, b: &Q, x: f64) -> Q {
    Q {
        p: vlerp(a.p, b.p, x),
        uv: [lerp(a.uv[0], b.uv[0], x), lerp(a.uv[1], b.uv[1], x)],
        t: match (a.t, b.t) {
            (Some(p), Some(q)) => Some([lerp(p[0], q[0], x), lerp(p[1], q[1], x)]),
            _ => None,
        },
        face: a.face,
        joint: false,
    }
}

/// The part of a marched line that the target face shows: runs of points.
fn shown_runs(line: &ssi::SCurve, face: &Face) -> Vec<Vec<Q>> {
    let mut pts: Vec<Q> = line.pts.iter().map(|q| Q { p: q.p, uv: q.a, t: Some(q.b), face: 0, joint: false }).collect();
    if line.closed {
        if let Some(f0) = pts.first().cloned() {
            pts.push(f0);
        }
    }
    let Some(trim) = &face.trim else { return vec![pts] };
    let inside = |q: &Q| -> bool {
        let tt = q.t.unwrap_or([0.0, 0.0]);
        t::contains(&face.surface, Some(trim), tt[0], tt[1])
    };
    // a face's outline may lie on the patch's own border: a point there counts as shown
    let (ua, ub) = s::domain_u(&face.surface);
    let (va, vb) = s::domain_v(&face.surface);
    let eu = 1e-7 * (ub - ua);
    let ev = 1e-7 * (vb - va);
    let shown = |q: &Q| -> bool {
        if inside(q) {
            return true;
        }
        let tt = q.t.unwrap_or([0.0, 0.0]);
        [[eu, 0.0], [-eu, 0.0], [0.0, ev], [0.0, -ev]].iter().any(|d| t::contains(&face.surface, Some(trim), tt[0] + d[0], tt[1] + d[1]))
    };
    // the point where the line leaves or enters what the face shows, between a and b (a is on the side `side`)
    let border = |a: &Q, b: &Q, side: bool| -> Q {
        let (mut lo, mut hi) = (a.clone(), b.clone());
        for _ in 0..40 {
            let m = mix(&lo, &hi, 0.5);
            if inside(&m) == side {
                lo = m;
            } else {
                hi = m;
            }
        }
        mix(&lo, &hi, 0.5)
    };
    let mut runs: Vec<Vec<Q>> = Vec::new();
    let mut run: Option<usize> = None;
    let mut last: Option<Q> = None;
    let mut was = false;
    for i in 0..pts.len() {
        // fine steps, so a short stretch across a hole or a corner of the outline is seen
        let steps: Vec<Q> =
            if i == 0 { vec![pts[0].clone()] } else { (0..8).map(|k| mix(&pts[i - 1], &pts[i], (k + 1) as f64 / 8.0)).collect() };
        for q in steps {
            let is = shown(&q);
            if is {
                if run.is_none() {
                    runs.push(Vec::new());
                    run = Some(runs.len() - 1);
                    if let Some(l) = &last {
                        if !was {
                            let b = border(l, &q, false);
                            if let Some(r) = run {
                                runs[r].push(b);
                            }
                        }
                    }
                }
                if let Some(r) = run {
                    runs[r].push(q.clone());
                }
            } else if let Some(r) = run {
                if was {
                    if let Some(l) = &last {
                        let b = border(l, &q, true);
                        runs[r].push(b);
                    }
                }
                run = None;
            }
            last = Some(q);
            was = is;
        }
    }
    runs.into_iter().filter(|r| r.len() > 1).collect()
}

struct Piece {
    pts: Vec<Q>,
    face: usize,
}

/// Every crossing piece of E with the target faces, in E's (u, v).
fn crossings(e: &Surface, faces: &[Face]) -> R<Vec<Piece>> {
    let mut pieces = Vec::new();
    for (j, face) in faces.iter().enumerate() {
        let chord = ssi::CHORD_REL * js::max(s::size(e), js::min(s::size(&face.surface), 4.0 * s::size(e)));
        let found = ssi::intersect(e, &face.surface, Some(chord), None).map_err(|_| cf("nurbs.err.extend_touch"))?;
        for line in &found.curves {
            for run in shown_runs(line, face) {
                pieces.push(Piece { pts: run, face: j });
            }
        }
    }
    Ok(pieces)
}

/// Pieces that meet end to end (neighbouring faces of a body) joined into chains.
fn chain(pieces: Vec<Piece>, tol: f64) -> Vec<Vec<Q>> {
    let mut left: Vec<Vec<Q>> = pieces
        .into_iter()
        .map(|p| {
            let f = p.face;
            p.pts.into_iter().map(|q| Q { face: f, ..q }).collect()
        })
        .collect();
    let mut chains = Vec::new();
    while !left.is_empty() {
        let mut pts = left.remove(0);
        let mut grew = true;
        while grew {
            grew = false;
            let head = pts[0].p;
            let tail = pts[pts.len() - 1].p;
            if dist(head, tail) <= tol && pts.len() > 2 {
                break;
            }
            let mut i = 0;
            while i < left.len() && !grew {
                let o = left[i].clone();
                let a = o[0].p;
                let b = o[o.len() - 1].p;
                if dist(tail, a) <= tol || dist(tail, b) <= tol {
                    let n = pts.len();
                    pts[n - 1].joint = true;
                } else if dist(head, a) <= tol || dist(head, b) <= tol {
                    pts[0].joint = true;
                }
                let rev: Vec<Q> = o.iter().rev().cloned().collect();
                if dist(tail, a) <= tol {
                    pts.extend(o[1..].iter().cloned());
                } else if dist(tail, b) <= tol {
                    pts.extend(rev[1..].iter().cloned());
                } else if dist(head, b) <= tol {
                    let mut n: Vec<Q> = o[..o.len() - 1].to_vec();
                    n.extend(pts.iter().cloned());
                    pts = n;
                } else if dist(head, a) <= tol {
                    let mut n: Vec<Q> = rev[..rev.len() - 1].to_vec();
                    n.extend(pts.iter().cloned());
                    pts = n;
                } else {
                    i += 1;
                    continue;
                }
                left.remove(i);
                grew = true;
                i += 1;
            }
        }
        chains.push(pts);
    }
    chains
}

/// An end this near v = 0 or 1 has reached the side edge.
const SIDE: f64 = 2e-4;

/// The chain's stretch from one side edge to the other (ordered v = 0 → 1), or `None`.
fn across(pts: &[Q]) -> Option<Vec<Q>> {
    let lo = |q: &Q| q.uv[1] <= SIDE;
    let hi = |q: &Q| q.uv[1] >= 1.0 - SIDE;
    let mut best: Option<Vec<Q>> = None;
    let list: Vec<Q> = if dist(pts[0].p, pts[pts.len() - 1].p) < 1e-9 {
        let mut l = pts.to_vec();
        l.extend(pts[1..].iter().cloned());
        l
    } else {
        pts.to_vec()
    };
    for i in 0..list.len() {
        if !lo(&list[i]) && !hi(&list[i]) {
            continue;
        }
        let li = lo(&list[i]);
        for j in i + 1..list.len() {
            if (li && lo(&list[j])) || (hi(&list[i]) && hi(&list[j])) {
                break;
            }
            let want = if li { hi(&list[j]) } else { lo(&list[j]) };
            if want {
                let part: Vec<Q> = list[i..=j].to_vec();
                if best.as_ref().is_none_or(|b| part.len() < b.len()) {
                    best = Some(if li { part } else { part.into_iter().rev().collect() });
                }
                break;
            }
        }
        if best.is_some() {
            break;
        }
    }
    let mut out = best?;
    let n = out.len();
    out[0].uv[1] = 0.0;
    out[n - 1].uv[1] = 1.0;
    Some(out)
}

enum Pick {
    Path(Vec<Q>),
    Partly(bool),
}

/// The path that takes the edge: of those reaching both side edges, the one nearest the old edge u = k.
fn pick(chains: &[Vec<Q>], k: f64) -> Pick {
    let paths: Vec<Vec<Q>> = chains.iter().filter_map(|c| across(c)).collect();
    if paths.is_empty() {
        return Pick::Partly(!chains.is_empty());
    }
    let far = |p: &Vec<Q>| p.iter().fold(0.0, |a, q| a + (q.uv[0] - k).abs()) / p.len() as f64;
    let usable: Vec<&Vec<Q>> = paths.iter().filter(|p| p.iter().all(|q| q.uv[0] > 1e-6)).collect();
    if usable.is_empty() {
        return Pick::Partly(true);
    }
    let mut best = usable[0];
    for b in &usable[1..] {
        if far(b) < far(best) {
            best = b;
        }
    }
    Pick::Path(best.clone())
}

fn curve_pieces(e: &Surface, curve: &Curve) -> R<Vec<Piece>> {
    let r = pj::pull_curve(curve, e, None, &pj::ProjectOpts { tol: 0.001, ..Default::default() })?;
    Ok(r.pieces
        .iter()
        .map(|p| Piece {
            face: 0,
            pts: p.uv.iter().map(|uv| Q { uv: *uv, p: s::point(e, uv[0], uv[1]), t: None, face: 0, joint: false }).collect(),
        })
        .collect())
}

// ------------------------------------------------------------------------------------------------ the new edge

/// E(a, b) on a target face, b held: Newton on E(a, b) − T(s, t) = 0. `None` when it does not settle.
fn solve(e: &Surface, tg: &Surface, a0: f64, b: f64, st: P2) -> Option<f64> {
    let (mut a, mut ss, mut tt) = (a0, st[0], st[1]);
    let du = s::domain_u(tg);
    let dv = s::domain_v(tg);
    let size = s::size(e);
    let cl = |x: f64, d: (f64, f64)| js::min(d.1, js::max(d.0, x));
    for _ in 0..30 {
        let p = s::derivs(e, a, b, 1);
        let q = s::derivs(tg, ss, tt, 1);
        let r = sub(q[0][0], p[0][0]);
        if len(r) < 1e-11 * size {
            return Some(a);
        }
        let c1 = p[1][0];
        let c2 = mul(q[1][0], -1.0);
        let c3 = mul(q[0][1], -1.0);
        let det = dot(c1, cross(c2, c3));
        if !(det.abs() > 1e-14 * len(c1) * len(c2) * len(c3)) {
            return None;
        }
        a = js::min(1.0, js::max(0.0, a + dot(r, cross(c2, c3)) / det));
        ss = cl(ss + dot(c1, cross(r, c3)) / det, du);
        tt = cl(tt + dot(c1, cross(c2, r)) / det, dv);
    }
    if dist(s::point(e, a, b), s::point(tg, ss, tt)) < 1e-7 * size { Some(a) } else { None }
}

/// u of the path at b, as a function.
struct Graph {
    pts: Vec<Q>,
    corners: Vec<f64>,
}

impl Graph {
    fn eval(&self, e: &Surface, faces: Option<&[Face]>, b: f64) -> f64 {
        let pts = &self.pts;
        let (mut i, mut j) = (0usize, pts.len() - 1);
        while j - i > 1 {
            let m = (i + j) >> 1;
            if pts[m].uv[1] <= b {
                i = m;
            } else {
                j = m;
            }
        }
        let aq = &pts[i];
        let bq = &pts[j];
        let x = js::min(1.0, js::max(0.0, (b - aq.uv[1]) / (bq.uv[1] - aq.uv[1])));
        let a = lerp(aq.uv[0], bq.uv[0], x);
        if let (Some(fs), Some(at), Some(bt)) = (faces, aq.t, bq.t) {
            // between two faces (at a joint) the point that is not the joint says which face this stretch is on
            let from: &Q = if aq.face == bq.face {
                aq
            } else if aq.joint {
                bq
            } else if bq.joint {
                aq
            } else if x < 0.5 {
                aq
            } else {
                bq
            };
            let st = if aq.face == bq.face { [lerp(at[0], bt[0], x), lerp(at[1], bt[1], x)] } else { from.t.unwrap_or([0.0, 0.0]) };
            if let Some(face) = fs.get(from.face) {
                if let Some(got) = solve(e, &face.surface, a, b, st) {
                    if (got - a).abs() < 0.02 {
                        return got;
                    }
                }
            }
        }
        a
    }
}

/// `graph(E, path, faces)`: `None` when the path turns back in b (it is then only good as a trim edge).
fn graph(path: &[Q]) -> Option<Graph> {
    let mut pts: Vec<Q> = vec![path[0].clone()];
    for q in &path[1..] {
        let last = pts[pts.len() - 1].uv[1];
        if q.uv[1] < last - 1e-7 {
            return None;
        }
        if q.uv[1] > last + 1e-9 {
            pts.push(q.clone());
        } else if q.uv[1] >= 1.0 || q.joint {
            let n = pts.len();
            pts[n - 1] = if q.joint { Q { uv: [q.uv[0], last], ..q.clone() } } else { q.clone() };
        }
    }
    if pts.len() < 2 {
        return None;
    }
    pts[0] = Q { uv: [pts[0].uv[0], 0.0], ..pts[0].clone() };
    // where the path goes over from one face to the next: a corner the new edge must keep
    let corners: Vec<f64> = pts.iter().filter(|q| q.joint).map(|q| q.uv[1]).filter(|c| *c > 1e-6 && *c < 1.0 - 1e-6).collect();
    Some(Graph { pts, corners })
}

/// The surface E(s · f(b), b) as a B-spline within tol (exact split where f does not change): (surface, deviation).
fn reshape(e: &Surface, f: &dyn Fn(f64) -> f64, corners: &[f64], tol: f64) -> R<Option<(Surface, f64)>> {
    let samples: Vec<f64> = (0..65).map(|i| f(i as f64 / 64.0)).collect();
    let lo = samples.iter().fold(f64::INFINITY, |a, x| js::min(a, *x));
    let hi = samples.iter().fold(f64::NEG_INFINITY, |a, x| js::max(a, *x));
    let size = s::size(e);
    if hi - lo < 1e-9 && corners.is_empty() {
        let u = (lo + hi) / 2.0;
        let surf = if u > 1.0 - 1e-12 { e.clone() } else { s::reparam(&s::split(e, 'u', u).map_err(cf)?.0, (0.0, 1.0), (0.0, 1.0)) };
        return Ok(Some((surf, 0.0)));
    }
    let mut cs: Vec<f64> = Vec::new();
    for (i, c) in corners.iter().enumerate() {
        if i == 0 || c - corners[i - 1] > 1e-6 {
            cs.push(*c);
        }
    }
    let dk = ba::distinct_knots(&e.knots_v, KTOL);
    let inner: Vec<f64> = if dk.len() >= 2 { dk[1..dk.len() - 1].iter().map(|k| k.0).collect() } else { Vec::new() };
    let mut set: Vec<f64> = vec![0.0];
    set.extend(&cs);
    set.extend(&inner);
    set.push(1.0);
    let mut uniq: Vec<f64> = Vec::new();
    for x in set {
        if !uniq.contains(&x) {
            uniq.push(x);
        }
    }
    uniq.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let breaks: Vec<f64> = uniq.iter().enumerate().filter(|(i, x)| *i == 0 || **x - uniq[i - 1] > 1e-6).map(|(_, x)| *x).collect();
    let one_span = ba::distinct_knots(&e.knots_u, KTOL).len() == 2;
    let p = if one_span { e.deg_u } else { e.deg_u.max(3) };
    let q = e.deg_v.max(3);
    let clamped = |deg: usize, stops: &[f64], m: usize, full: usize| -> Vec<f64> {
        let mut k0: Vec<f64> = vec![stops[0]; deg + 1];
        for i in 0..stops.len() - 1 {
            for j in 1..m {
                k0.push(lerp(stops[i], stops[i + 1], j as f64 / m as f64));
            }
            if i + 2 < stops.len() {
                for _ in 0..full {
                    k0.push(stops[i + 1]);
                }
            }
        }
        for _ in 0..=deg {
            k0.push(stops[stops.len() - 1]);
        }
        k0
    };
    let params = |stops: &[f64], m: usize, per: usize| -> Vec<f64> {
        let mut out = Vec::new();
        for i in 0..stops.len() - 1 {
            for j in 0..m * per {
                out.push(lerp(stops[i], stops[i + 1], j as f64 / (m * per) as f64));
            }
        }
        out.push(stops[stops.len() - 1]);
        out
    };
    let at = |ss: f64, b: f64| s::point(e, js::min(1.0, ss * f(b)), b);
    let mut best: Option<(Surface, f64)> = None;
    let (mut nu, mut nv) = (if one_span { 1usize } else { 4 }, 1usize);
    while nv <= 32 && nu <= 32 {
        let tu = params(&[0.0, 1.0], nu, p + 3);
        let tv = params(&breaks, nv, q + 3);
        let grid: Vec<Vec<P3>> = tu.iter().map(|u| tv.iter().map(|v| at(*u, *v)).collect()).collect();
        let out = fit::fit_surface_grid(&grid, &tu, &tv, p, q, &clamped(p, &[0.0, 1.0], nu, 1), &clamped(q, &breaks, nv, q)).map_err(cf)?;
        let mut dev = 0.0f64;
        let mut i = 0;
        while i + 1 < tu.len() {
            for j in 0..tv.len() - 1 {
                let u = (tu[i] + tu[i + 1]) / 2.0;
                let v = (tv[j] + tv[j + 1]) / 2.0;
                dev = js::max(dev, dist(s::point(&out, u, v), at(u, v)));
            }
            i += 2;
        }
        for j in 0..tv.len() - 1 {
            let v = (tv[j] + tv[j + 1]) / 2.0;
            dev = js::max(dev, dist(s::point(&out, 1.0, v), at(1.0, v)));
        }
        if best.as_ref().is_none_or(|b| dev < b.1) {
            best = Some((out, dev));
        }
        if dev <= tol {
            break;
        }
        nu *= 2;
        nv *= 2;
    }
    Ok(best.filter(|b| b.1 <= js::max(tol, 1e-9 * size)))
}

/// Loop points with the straight stretches subdivided, so a curved change of parameters bends them as it should.
fn dense(l: &[P2]) -> Vec<P2> {
    let mut out = Vec::new();
    for (i, p) in l.iter().enumerate() {
        let q = l[(i + 1) % l.len()];
        for x in [0.0, 0.25, 0.5, 0.75] {
            out.push([lerp(p[0], q[0], x), lerp(p[1], q[1], x)]);
        }
    }
    out
}

struct Ended {
    surface: Surface,
    trim: Option<Trim>,
    deviation: f64,
    trim_edge: bool,
    f: Option<Graph>,
    gap: Option<f64>,
    u_mid: f64,
}

/// E (with its trim) ended on the path: a true four-sided edge where it can be, else a trim edge.
fn end_on(e: &Surface, trim: &Option<Trim>, path: &[Q], faces: Option<&[Face]>, tol: f64) -> R<Ended> {
    let g = graph(path);
    let fe = |b: f64| g.as_ref().map_or(0.0, |g| g.eval(e, faces, b));
    if let Some(gr) = &g {
        if !trim.as_ref().is_some_and(|tr| tr.outer.is_some()) {
            if let Some((surface, deviation)) = reshape(e, &fe, &gr.corners, tol)? {
                let mut holes: Vec<Vec<P2>> = Vec::new();
                if let Some(tr) = trim {
                    for h in &tr.holes {
                        let past: Vec<f64> = h.iter().map(|p| p[0] - fe(p[1])).collect();
                        if past.iter().all(|d| *d > 0.0) {
                            continue;
                        }
                        if past.iter().any(|d| *d >= -1e-9) {
                            return Err(cf("nurbs.err.extend_hole"));
                        }
                        holes.push(dense(h).iter().map(|p| [js::min(1.0, p[0] / fe(p[1])), p[1]]).collect());
                    }
                }
                let exact = deviation == 0.0 && !holes.is_empty();
                if exact {
                    let u = fe(0.5);
                    if let Some(tr) = trim {
                        holes = tr
                            .holes
                            .iter()
                            .filter(|h| h.iter().all(|p| p[0] < u))
                            .map(|h| h.iter().map(|p| [p[0] / u, p[1]]).collect())
                            .collect();
                    }
                }
                let tr = if holes.is_empty() { None } else { Some(Trim { outer: None, holes }) };
                return Ok(Ended { surface, trim: tr, deviation, trim_edge: false, f: g, gap: None, u_mid: 0.0 });
            }
        }
    }
    // a trim edge: the line in E's own parameters, and the side of it away from the old edge
    let mut line: Vec<P2> = path.iter().map(|q| q.uv).collect();
    if g.is_some() {
        line = (0..257).map(|i| [fe(i as f64 / 256.0), i as f64 / 256.0]).collect();
    }
    let u_min = line.iter().fold(f64::INFINITY, |a, p| js::min(a, p[0]));
    let mut keep: Option<P2> = None;
    for a in [0.02, 0.2, 0.5, 0.8, 0.98] {
        for b in [0.5, 0.11, 0.89, 0.31, 0.71] {
            if keep.is_none() && t::contains(e, trim.as_ref(), a * u_min, b) {
                keep = Some([a * u_min, b]);
            }
        }
    }
    let Some(keep) = keep else { return Err(cf("nurbs.err.extend_trim")) };
    let tr = mu::cut_along(e, trim.as_ref(), &line, keep, 1e-4)?;
    Ok(Ended { surface: e.clone(), trim: tr, deviation: 0.0, trim_edge: true, f: g, gap: None, u_mid: 0.0 })
}

fn curve_dist(curve: &Curve, p: P3) -> f64 {
    let (a, b) = c::domain(curve);
    let mut best = a;
    let mut d = f64::INFINITY;
    for i in 0..=400 {
        let tt = lerp(a, b, i as f64 / 400.0);
        let x = dist(c::point(curve, tt), p);
        if x < d {
            d = x;
            best = tt;
        }
    }
    let mut h = (b - a) / 400.0;
    for _ in 0..40 {
        for tt in [best - h, best + h] {
            if tt >= a && tt <= b {
                let x = dist(c::point(curve, tt), p);
                if x < d {
                    d = x;
                    best = tt;
                }
            }
        }
        h /= 2.0;
    }
    d
}

/// How far the new edge is from the target (greatest over 41 points).
fn gap_of(e: &Surface, f: Option<&Graph>, path: &[Q], target: &Target, faces: Option<&[Face]>) -> f64 {
    let mut gap = 0.0f64;
    let pts: Vec<P3> = match f {
        Some(g) => (0..41)
            .map(|i| {
                let b = i as f64 / 40.0;
                s::point(e, g.eval(e, faces, b), b)
            })
            .collect(),
        None => path.iter().map(|q| s::point(e, q.uv[0], q.uv[1])).collect(),
    };
    for p in pts {
        let mut d = f64::INFINITY;
        if let Some(cu) = &target.curve {
            d = curve_dist(cu, p);
        } else if let Some(fs) = faces {
            for face in fs {
                d = js::min(d, s::closest_point(&face.surface, p, None).3);
            }
        }
        gap = js::max(gap, d);
    }
    gap
}

/// Grow E until the target crosses it from side edge to side edge, then end it there.
fn seek(
    build: &mut dyn FnMut(f64) -> R<Built>,
    base: f64,
    target: &Target,
    faces: Option<&[Face]>,
    reach: f64,
    first: bool,
) -> R<(Built, Vec<Q>)> {
    let mut tries: Vec<f64> = if first { vec![0.0] } else { Vec::new() };
    let mut l = base;
    while l < reach * 1.001 {
        tries.push(l);
        l *= 2.0;
    }
    if tries.last().is_some_and(|x| *x < reach) {
        tries.push(reach);
    }
    let mut partly = false;
    for l in tries {
        let e = match build(l) {
            Ok(e) => e,
            Err(err) => {
                if err.code == "nurbs.err.extend_trim" {
                    return Err(err);
                }
                if l > 0.0 && partly {
                    break;
                }
                return Err(err);
            }
        };
        let pieces = match (&target.curve, faces) {
            (Some(cu), _) => curve_pieces(&e.w, cu)?,
            (None, Some(fs)) => crossings(&e.w, fs)?,
            (None, None) => Vec::new(),
        };
        let chains = chain(pieces, 2e-4 * js::max(1.0, s::size(&e.w)));
        match pick(&chains, e.k) {
            Pick::Path(p) => return Ok((e, p)),
            Pick::Partly(x) => partly = partly || x,
        }
    }
    if partly {
        return Err(cf("nurbs.err.extend_narrow"));
    }
    Err(Fail::with("nurbs.err.extend_no_hit", vec![("mm", FailVar::Num(js::round(reach)))]))
}

fn finish(e: &Built, path: &[Q], target: &Target, faces: Option<&[Face]>, tol: f64) -> R<Ended> {
    let fs = if target.curve.is_some() { None } else { faces };
    let mut r = end_on(&e.w, &e.trim, path, fs, tol)?;
    r.gap = if target.curve.is_some() { None } else { Some(gap_of(&e.w, r.f.as_ref(), path, target, faces)) };
    r.u_mid = match &r.f {
        Some(g) => g.eval(&e.w, fs, 0.5),
        None => {
            let mut best = &path[0];
            for q in &path[1..] {
                if (q.uv[1] - 0.5).abs() < (best.uv[1] - 0.5).abs() {
                    best = q;
                }
            }
            best.uv[0]
        }
    };
    Ok(r)
}

fn size_tol(tol: f64) -> f64 {
    if tol > 0.0 { tol } else { 0.01 }
}

/// `upTo(s, trim, edge, target, { tol })`: the surface itself carried on or set back to the target.
pub fn up_to(sf: &Surface, trim: &Option<Trim>, edge: &str, target: &Target, tol: f64) -> R<Out> {
    let fr = frame(sf, edge)?;
    let w = fr.w.clone();
    let tt = map_trim(trim, &|p| fr.to_frame(p));
    let reach = reach_of(&w, target);
    let faces = if target.curve.is_some() { None } else { Some(faces_of(target, &w, reach)?) };
    let total = mid_length(&w, 1.0);
    let mut build = |l: f64| longer(&w, &tt, l);
    let (e, path) = seek(&mut build, js::max(total / 4.0, 1e-3), target, faces.as_deref(), reach, true)?;
    let r = finish(&e, &path, target, faces.as_deref(), size_tol(tol))?;
    let moved = mid_length(&e.w, r.u_mid) - total;
    let (surface, tr) = leave(&fr, &r.surface, &r.trim)?;
    Ok(Out {
        surface,
        trim: tr,
        report: Report {
            kind: Some("upTo"),
            moved: Some(moved),
            trim_edge: Some(r.trim_edge),
            deviation: Some(r.deviation),
            gap: Some(r.gap),
            ..Default::default()
        },
    })
}

/// `stripUpTo(s, edge, target, { angle, tol })`: a new strip from the edge to the target.
pub fn strip_up_to(sf: &Surface, edge: &str, target: &Target, angle: f64, tol: f64) -> R<Out> {
    let want = size_tol(tol);
    s::edge_params(sf, edge).map_err(cf)?;
    let len_e = c::arc_length(&s::edge_curve(sf, edge).map_err(cf)?, None, None);
    let reach = reach_of(sf, target);
    let faces = if target.curve.is_some() { None } else { Some(faces_of(target, sf, reach)?) };
    // the strip: its edge v0 lies on the surface's edge, so the edge to move is v1
    let mut strip: Option<(Surface, co::StraightReport)> = None;
    let mut fr: Option<Frame> = None;
    let mut build = |l: f64| -> R<Built> {
        let o = co::StraightOpts { length: l, angle, tol: want, ..Default::default() };
        let st = co::extend_straight(sf, edge, &o).map_err(cf)?;
        let f = frame(&st.0, "v1")?;
        let b = Built { w: f.w.clone(), trim: None, k: 1.0, length: None };
        strip = Some(st);
        fr = Some(f);
        Ok(b)
    };
    let (e, path) = seek(&mut build, js::max(len_e / 8.0, 1.0), target, faces.as_deref(), reach, false)?;
    let r = finish(&e, &path, target, faces.as_deref(), want)?;
    let (Some(fr), Some(strip)) = (fr, strip) else { return Err(cf("nurbs.err.extend_opt")) };
    let (surface, tr) = leave(&fr, &r.surface, &r.trim)?;
    Ok(Out {
        surface,
        trim: tr,
        report: Report {
            kind: Some("upToStrip"),
            moved: Some(mid_length(&e.w, r.u_mid)),
            trim_edge: Some(r.trim_edge),
            deviation: Some(js::max(r.deviation, strip.1.fit_error)),
            gap: Some(r.gap),
            meets: Some((strip.1.gap, strip.1.meet_angle, strip.1.cls)),
            ..Default::default()
        },
    })
}
