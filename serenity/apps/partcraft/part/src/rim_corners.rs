//! rim-corners.js: where two rounded edges of one rim meet (MW.1668; DOM-free).
//!
//! At a corner that points out of the face (an outside corner) the two edge cuts, each as long as its edge, overlap and make a mitre by
//! themselves. At a corner that points into the face (an inside corner) each stops at the corner point and leaves a square of the rim
//! sharp. Two ways to finish it: mitred (both cuts carry on past the corner and only what BOTH would take is taken) and swept (the round's
//! section turns about the upright line where the two walls meet).
//!
//! An [`End`] is `{ key, P, d, convex, reach, faces, ext }`; the kernel's keeper `T` of the JS is the identity here (solids are values).
//! A pair names its two ends and faces by index.

use crate::hw_lib::extrude;
use crate::js;
use crate::vec::{self as v, V3};
use cc_manifold::{CrossSection, FillRule, Manifold};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

/// A 2D point of a section.
pub type P2 = [f64; 2];

/// A face of an end: `{ name, n, u (into the face, square to the edge), square, poly: [[w, z]], touch }`.
#[derive(Clone, Debug)]
pub struct Face {
    pub name: String,
    pub n: V3,
    pub u: V3,
    pub square: bool,
    pub poly: Vec<P2>,
    pub touch: Vec<P2>,
}

/// `ext(len, loop, face)`: the section `loop` carried `len` past P.
pub type Ext = Rc<dyn Fn(f64, &[P2], &Face) -> Manifold>;

/// An end of a rounded edge.
#[derive(Clone)]
pub struct End {
    pub key: String,
    pub p: V3,
    pub d: V3,
    pub convex: bool,
    pub reach: f64,
    pub faces: Vec<Face>,
    /// The radius of a plain round.
    pub r: f64,
    /// A plain circular round (not kept, not two-sized).
    pub plain: bool,
    /// The edge's length.
    pub len: f64,
    /// The round's own points across the edge, from one face to the other.
    pub arc: Vec<V3>,
    pub ext: Option<Ext>,
}

/// A corner of two ends on a shared face: `a`, `b` are indices into the ends, `fa`, `fb` into their faces.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pair {
    pub a: usize,
    pub b: usize,
    pub fa: usize,
    pub fb: usize,
    pub inside: bool,
}

fn max_len_p(ends: &[End]) -> f64 {
    ends.iter().fold(1.0, |m, e| js::max(m, v::len(e.p)))
}
/// The indices of the ends at `ends[i]`'s point.
fn at_point(ends: &[End], i: usize, tol: f64) -> Vec<usize> {
    let Some(a) = ends.get(i) else { return Vec::new() };
    (0..ends.len()).filter(|&j| ends.get(j).is_some_and(|e| v::len(v::sub(e.p, a.p)) <= tol)).collect()
}

/// `cornerPairs(ends)`: pairs of ends that meet at a corner of a shared flat face, in a fixed order.
pub fn corner_pairs(ends: &[End]) -> Vec<Pair> {
    let tol = 1e-6 * max_len_p(ends);
    let mut out: Vec<Pair> = Vec::new();
    let mut seen: HashSet<usize> = HashSet::new();
    for i in 0..ends.len() {
        if seen.contains(&i) {
            continue;
        }
        let here = at_point(ends, i, tol);
        seen.extend(here.iter().copied());
        if here.len() != 2 {
            continue;
        }
        let (Some(a), Some(&jb)) = (ends.get(i), here.get(1)) else { continue };
        let Some(b) = ends.get(jb) else { continue };
        if a.key == b.key || a.convex != b.convex || js::abs(v::dot(a.d, b.d)) > 1.0 - 1e-7 {
            continue;
        }
        for (ia, fa) in a.faces.iter().enumerate() {
            let Some(ib) = b.faces.iter().position(|f| f.name == fa.name && v::dot(f.n, fa.n) > 1.0 - 1e-6) else { continue };
            let Some(fb) = b.faces.get(ib) else { continue };
            let (s, q) = (v::dot(fa.u, b.d), v::dot(fb.u, a.d));
            if s > 1e-6 && q > 1e-6 {
                out.push(Pair { a: i, b: jb, fa: ia, fb: ib, inside: false });
            } else if s < -1e-6 && q < -1e-6 {
                out.push(Pair { a: i, b: jb, fa: ia, fb: ib, inside: true });
            } else {
                continue;
            }
            break;
        }
    }
    let key = |p: &Pair| ends.get(p.a).map_or([0.0; 3], |e| e.p);
    out.sort_by(|x, y| {
        let (px, py) = (key(x), key(y));
        let d = [px[2] - py[2], px[1] - py[1], px[0] - py[0]].into_iter().find(|d| *d != 0.0 && !d.is_nan()).unwrap_or(0.0);
        d.partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal)
    });
    out
}

/// An edge of `cornersByOutline`: `{ a, b, at, type, of }`, the faces by index into the face rows.
#[derive(Clone, Debug)]
pub struct OutlineEdge {
    pub a: V3,
    pub b: V3,
    pub at: Option<V3>,
    pub kind: String,
    pub of: Vec<Option<usize>>,
}
/// A face row of `cornersByOutline`: `{ type, n }`.
#[derive(Clone, Debug)]
pub struct FaceRow {
    pub kind: String,
    pub n: V3,
}

/// `leaving(e, p, q)`: the unit tangent of an edge from its end `p` into it: the chord of a line, the circle's tangent for an arc.
fn leaving(e: &OutlineEdge, p: V3, q: V3) -> V3 {
    let chord = v::norm(v::sub(q, p));
    let Some(at) = e.at.filter(|_| e.kind != "line") else { return chord };
    let (u, w) = (v::sub(at, p), v::sub(q, p));
    let n = v::cross(u, w);
    let nn = v::dot(n, n);
    if !(nn > 1e-18 * v::dot(u, u) * v::dot(w, w)) {
        return chord;
    }
    let c = v::mul(v::add(v::mul(v::cross(w, n), v::dot(u, u)), v::mul(v::cross(n, u), v::dot(w, w))), 1.0 / (2.0 * nn));
    let mut t = v::norm(v::cross(n, c));
    if v::dot(t, v::sub(at, p)) < 0.0 {
        t = v::mul(t, -1.0);
    }
    t
}

/// `cornersByOutline(edges, picked)` → `(inside, outside)`: how many of the picked edges' meetings are inside corners and outside
/// corners, told from the faces' outlines alone. `picked` are indices into `edges`.
pub fn corners_by_outline(edges: &[OutlineEdge], rows: &[FaceRow], picked: &[usize]) -> (f64, f64) {
    let (mut inside, mut outside) = (0.0, 0.0);
    let same = |p: V3, q: V3| v::len(v::sub(p, q)) <= 1e-6 * js::max(1.0, v::len(p));
    let mut seen: Vec<V3> = Vec::new();
    for &ei in picked {
        let Some(e) = edges.get(ei) else { continue };
        for p in [e.a, e.b] {
            if same(e.a, e.b) || seen.iter().any(|&q| same(q, p)) {
                continue;
            }
            seen.push(p);
            let here: Vec<&OutlineEdge> =
                picked.iter().filter_map(|&i| edges.get(i)).filter(|x| !same(x.a, x.b) && (same(x.a, p) || same(x.b, p))).collect();
            let [h0, h1] = here.as_slice() else { continue };
            let face =
                h0.of.iter().flatten().find(|&&f| rows.get(f).is_some_and(|r| r.kind == "plane") && h1.of.contains(&Some(f))).copied();
            let Some(face) = face else { continue };
            let Some(row) = rows.get(face) else { continue };
            let (d1, d2) =
                (leaving(h0, p, if same(h0.a, p) { h0.b } else { h0.a }), leaving(h1, p, if same(h1.a, p) { h1.b } else { h1.a }));
            if js::abs(v::dot(d1, d2)) > 1.0 - 1e-6 {
                continue;
            }
            let step = 1e-4 * js::min(v::len(v::sub(h0.b, h0.a)), v::len(v::sub(h1.b, h1.a)));
            let at = v::add(p, v::mul(v::norm(v::add(d1, d2)), step));
            let (x, y) = (d1, v::norm(v::cross(row.n, d1)));
            let tilt = v::norm(v::add(x, v::mul(y, 0.4142)));
            let side = v::norm(v::cross(row.n, tilt));
            let uv = |q: V3| [v::dot(v::sub(q, at), tilt), v::dot(v::sub(q, at), side)];
            let mut odd = false;
            for ed in edges.iter().filter(|ed| ed.of.contains(&Some(face)) && ed.of.first() != ed.of.get(1) && !same(ed.a, ed.b)) {
                let pts: Vec<V3> = match ed.at {
                    Some(m) if ed.kind != "line" => vec![ed.a, m, ed.b],
                    _ => vec![ed.a, ed.b],
                };
                for w in pts.windows(2) {
                    let (s, t) = (uv(w[0]), uv(w[1]));
                    if (s[1] > 0.0) != (t[1] > 0.0) && s[0] + (t[0] - s[0]) * -s[1] / (t[1] - s[1]) > 0.0 {
                        odd = !odd;
                    }
                }
            }
            if odd {
                outside += 1.0;
            } else {
                inside += 1.0;
            }
        }
    }
    (inside, outside)
}

fn ccw(mut lp: Vec<P2>) -> Vec<P2> {
    let mut area = 0.0;
    for i in 0..lp.len() {
        if let (Some(p), Some(q)) = (lp.get(i), lp.get((i + 1) % lp.len())) {
            area += p[0] * q[1] - q[0] * p[1];
        }
    }
    if area < 0.0 {
        lp.reverse();
    }
    lp
}

/// `widened(face, len)`: the section carried on past the corner: past the wall's line it takes the full depth.
fn widened(face: &Face, len: f64) -> Vec<P2> {
    let mut pts = face.touch.clone();
    if let (Some(f), Some(l)) = (pts.first(), pts.last())
        && js::abs(f[1]) > js::abs(l[1])
    {
        pts.reverse();
    }
    let deep = pts.last().map_or(f64::NAN, |p| p[1]);
    let up = -js::sign(deep) * 0.01 * js::abs(deep);
    let first = pts.first().map_or(f64::NAN, |p| p[0]);
    let mut lp = vec![[-len, up], [first, up]];
    lp.extend(pts);
    lp.push([-len, deep]);
    ccw(lp)
}

/// `mitrePiece(pair, T)`: the solid that finishes one inside corner as a mitre: what both carried-on cuts hold. None when an end has no `ext`.
pub fn mitre_piece(pair: &Pair, ends: &[End]) -> Option<Manifold> {
    let (a, b) = (ends.get(pair.a)?, ends.get(pair.b)?);
    let (fa, fb) = (a.faces.get(pair.fa)?, b.faces.get(pair.fb)?);
    let c = js::max(-1.0, js::min(1.0, v::dot(a.d, b.d)));
    let sin = js::sqrt(1.0 - c * c);
    let reach = [fa, fb].iter().flat_map(|f| f.poly.iter().map(|p| p[0])).fold(f64::NEG_INFINITY, js::max);
    let len = reach * (1.0 + c) / sin * 1.02 + 1e-3 * reach;
    let (ea, eb) = (a.ext.as_ref()?, b.ext.as_ref()?);
    Some(ea(len, &widened(fa, len), fa).intersect(&eb(len, &widened(fb, len), fb)))
}

/// `lineExt(M, T, P, d)`: a straight piece's end as `ext`: the section in the frame (face.u, face.n) at P, run len back past P (and a
/// hair into the piece).
pub fn line_ext(p: V3, d: V3) -> Ext {
    Rc::new(move |len: f64, lp: &[P2], face: &Face| {
        let (n, u) = (face.n, face.u);
        let z = v::cross(u, n);
        let over = 1e-3 * face.touch.iter().map(|q| js::abs(q[1])).filter(|x| *x > 1e-9).fold(len, js::min);
        let start = v::add(p, v::mul(d, if v::dot(z, d) > 0.0 { -len } else { over }));
        let cs = CrossSection::new(&[lp.to_vec()], FillRule::Positive);
        extrude(&cs, len + over).transform_mat4(&v::basis_matrix(u, n, z, start))
    })
}

/// A corner where three rounded edges meet: `{ P, c (the ball's centre), r, convex, ends: [3 indices], normals, along }`.
#[derive(Clone, Debug)]
pub struct BallCorner {
    pub p: V3,
    pub c: V3,
    pub r: f64,
    pub convex: bool,
    pub ends: [usize; 3],
    pub normals: [V3; 3],
    pub along: [f64; 3],
}

/// `ballCorners(ends)` (s-3329): the corners where THREE rounded edges meet, each pair on a flat face they share.
pub fn ball_corners(ends: &[End]) -> Vec<BallCorner> {
    let tol = 1e-6 * max_len_p(ends);
    let mut out: Vec<BallCorner> = Vec::new();
    let mut seen: HashSet<usize> = HashSet::new();
    'ends: for i in 0..ends.len() {
        if seen.contains(&i) {
            continue;
        }
        let here = at_point(ends, i, tol);
        seen.extend(here.iter().copied());
        if here.len() != 3 {
            continue;
        }
        let Some(a) = ends.get(i) else { continue };
        let three: Vec<&End> = here.iter().filter_map(|&j| ends.get(j)).collect();
        let r = a.r;
        let keys: HashSet<&str> = three.iter().map(|e| e.key.as_str()).collect();
        if keys.len() != 3 || !three.iter().all(|e| e.plain && e.convex == a.convex && js::abs(e.r - r) <= 1e-9 * r) {
            continue;
        }
        let mut normals: Vec<V3> = Vec::new();
        for e in &three {
            for f in &e.faces {
                if !normals.iter().any(|&n| v::dot(n, f.n) > 1.0 - 1e-9) {
                    normals.push(f.n);
                }
            }
        }
        if normals.len() != 3 {
            continue;
        }
        for p in 0..3 {
            for q in (p + 1)..3 {
                let (Some(tp), Some(tq)) = (three.get(p), three.get(q)) else { continue 'ends };
                if tp.faces.iter().filter(|f| tq.faces.iter().any(|g| v::dot(f.n, g.n) > 1.0 - 1e-9)).count() != 1 {
                    continue 'ends;
                }
            }
        }
        let (n0, n1, n2) = (normals[0], normals[1], normals[2]);
        let det = v::dot(n0, v::cross(n1, n2));
        let s = if a.convex { -1.0 } else { 1.0 };
        if js::abs(det) < 1e-9 {
            continue;
        }
        let k = s * r / det;
        let c = v::add(a.p, v::mul(v::add(v::add(v::cross(n1, n2), v::cross(n2, n0)), v::cross(n0, n1)), k));
        let along: Vec<f64> = three.iter().map(|e| v::dot(v::sub(c, e.p), e.d)).collect();
        if !three.iter().zip(&along).all(|(e, &al)| al > 1e-9 * r && al <= e.len * (1.0 + 1e-9)) {
            continue;
        }
        out.push(BallCorner {
            p: a.p,
            c,
            r,
            convex: a.convex,
            ends: [here[0], here[1], here[2]],
            normals: [n0, n1, n2],
            along: [along[0], along[1], along[2]],
        });
    }
    let mut room: HashMap<&str, f64> = HashMap::new();
    for k in &out {
        for (q, &ei) in k.ends.iter().enumerate() {
            if let Some(e) = ends.get(ei) {
                *room.entry(e.key.as_str()).or_insert(0.0) += k.along[q];
            }
        }
    }
    out.into_iter()
        .filter(|k| {
            k.ends.iter().all(|&ei| ends.get(ei).is_some_and(|e| room.get(e.key.as_str()).copied().unwrap_or(0.0) <= e.len * (1.0 + 1e-9)))
        })
        .collect()
}

/// `ballSpent(corners)`: the edges (by key) whose two balls leave no length for the edge's own round.
pub fn ball_spent(corners: &[BallCorner], ends: &[End]) -> HashSet<String> {
    let mut room: Vec<(String, f64, f64)> = Vec::new();
    for k in corners {
        for (q, &ei) in k.ends.iter().enumerate() {
            let Some(e) = ends.get(ei) else { continue };
            match room.iter_mut().find(|r| r.0 == e.key) {
                Some(r) => {
                    r.1 += k.along[q];
                    r.2 = e.len;
                }
                None => room.push((e.key.clone(), k.along[q], e.len)),
            }
        }
    }
    room.into_iter().filter(|r| r.1 >= r.2 * (1.0 - 1e-9)).map(|r| r.0).collect()
}

/// A piece of `ballPieces`: `{ piece, convex, c, r, at }`.
pub struct BallPiece {
    pub piece: Manifold,
    pub convex: bool,
    pub c: V3,
    pub r: f64,
    pub at: Vec<V3>,
}

/// `ballPieces(corners, M, T)`: what the three edge cuts must still give up at such corners: at each, the block between the corner
/// point and the three planes square to the edges at the ball's centre, less the ball.
pub fn ball_pieces(corners: &[BallCorner], ends: &[End]) -> Vec<BallPiece> {
    struct Group {
        c: V3,
        r: f64,
        convex: bool,
        list: Vec<usize>,
    }
    let spent = ball_spent(corners, ends);
    let mut groups: Vec<Group> = Vec::new();
    for (ki, k) in corners.iter().enumerate() {
        match groups.iter_mut().find(|g| g.convex == k.convex && js::abs(g.r - k.r) <= 1e-9 * k.r && v::len(v::sub(g.c, k.c)) <= 1e-7 * k.r)
        {
            Some(g) => g.list.push(ki),
            None => groups.push(Group { c: k.c, r: k.r, convex: k.convex, list: vec![ki] }),
        }
    }
    let mut out = Vec::new();
    for g in &groups {
        let (c, r) = (g.c, g.r);
        let s = if g.convex { -1.0 } else { 1.0 };
        let eps = 0.01 * r;
        let mut blocks: Vec<Manifold> = Vec::new();
        let mut on: Vec<V3> = Vec::new();
        for &ki in &g.list {
            let Some(k) = corners.get(ki) else { continue };
            let es: Vec<&End> = k.ends.iter().filter_map(|&ei| ends.get(ei)).collect();
            if es.len() != 3 {
                continue;
            }
            // the six planes n·p ≤ h: the faces (pushed a little past) and the ends
            let mut planes: Vec<(V3, f64)> = k.normals.iter().map(|&n| (v::mul(n, -s), v::dot(v::mul(n, -s), k.p) + eps)).collect();
            planes.extend(es.iter().map(|e| (e.d, v::dot(e.d, c))));
            let mut pts: Vec<V3> = Vec::new();
            for i in 0..6 {
                for j in (i + 1)..6 {
                    for l in (j + 1)..6 {
                        let (Some(a), Some(b), Some(d)) = (planes.get(i), planes.get(j), planes.get(l)) else { continue };
                        let det = v::dot(a.0, v::cross(b.0, d.0));
                        if js::abs(det) < 1e-9 {
                            continue;
                        }
                        let p = v::mul(
                            v::add(
                                v::add(v::mul(v::cross(b.0, d.0), a.1), v::mul(v::cross(d.0, a.0), b.1)),
                                v::mul(v::cross(a.0, b.0), d.1),
                            ),
                            1.0 / det,
                        );
                        if planes.iter().all(|q| v::dot(q.0, p) <= q.1 + 1e-7 * r) {
                            pts.push(p);
                        }
                    }
                }
            }
            if pts.len() < 4 {
                continue;
            }
            blocks.push(Manifold::hull_points(&pts));
            let rim: Vec<Vec<V3>> =
                es.iter().map(|e| e.arc.iter().map(|&p| v::add(p, v::mul(e.d, v::dot(v::sub(c, p), e.d)))).collect()).collect();
            for a in &rim {
                on.extend(a.iter().copied());
            }
            for (q, e) in es.iter().enumerate() {
                if spent.contains(&e.key) {
                    continue;
                }
                let step = v::mul(e.d, 2e-3 * r);
                on.push(v::add(c, step));
                if let Some(rq) = rim.get(q) {
                    on.extend(rq.iter().map(|&p| v::add(p, step)));
                }
            }
            let t: Vec<V3> = k.normals.iter().map(|&n| v::mul(n, -s)).collect();
            let m = rim.iter().map(|a| js::f(a.len()) - 1.0).fold(3.0, js::max);
            let mut i = 1.0;
            while i < m {
                let mut j = 1.0;
                while i + j < m {
                    let w = v::add(v::add(v::mul(t[0], i), v::mul(t[1], j)), v::mul(t[2], m - i - j));
                    on.push(v::add(c, v::mul(v::norm(w), r)));
                    j += 1.0;
                }
                i += 1.0;
            }
        }
        if blocks.is_empty() {
            continue;
        }
        let block = if blocks.len() == 1 { blocks.swap_remove(0) } else { Manifold::union(&blocks) };
        let mut cloud = vec![c];
        cloud.extend(on);
        let piece = block.subtract(&Manifold::hull_points(&cloud));
        out.push(BallPiece { piece, convex: g.convex, c, r, at: g.list.iter().filter_map(|&ki| corners.get(ki).map(|k| k.p)).collect() });
    }
    out
}

/// `sweptProblem(pair)`: why a sweep cannot be made at this corner: "square" (a wall leans) | "same" (the two sections differ) | None.
pub fn swept_problem(pair: &Pair, ends: &[End]) -> Option<&'static str> {
    let (fa, fb) = (ends.get(pair.a)?.faces.get(pair.fa)?, ends.get(pair.b)?.faces.get(pair.fb)?);
    if !fa.square || !fb.square {
        return Some("square");
    }
    let bx = |poly: &[P2]| {
        [
            poly.iter().map(|p| p[0]).fold(f64::NEG_INFINITY, js::max),
            poly.iter().map(|p| p[1]).fold(f64::INFINITY, js::min),
            poly.iter().map(|p| p[1]).fold(f64::NEG_INFINITY, js::max),
        ]
    };
    let (x, y) = (bx(&fa.poly), bx(&fb.poly));
    let tol = 1e-6 * x.iter().map(|a| js::abs(*a)).fold(f64::NEG_INFINITY, js::max);
    let tips = |f: &Face| -> Option<[P2; 2]> {
        let (a, b) = (*f.touch.first()?, *f.touch.last()?);
        let mut t = [a, b];
        t.sort_by(|p, q| p[0].partial_cmp(&q[0]).unwrap_or(std::cmp::Ordering::Equal));
        Some(t)
    };
    let (ta, tb) = (tips(fa)?, tips(fb)?);
    let same = x.iter().zip(&y).all(|(a, b)| js::abs(a - b) <= tol)
        && ta.iter().zip(&tb).all(|(p, q)| p.iter().zip(q).all(|(a, b)| js::abs(a - b) <= tol));
    if same { None } else { Some("same") }
}

/// `sweptPiece(pair, M, T, segments)`: the swept corner: its solid and its face's points `(piece, touch)`. The section of the first
/// edge turns about the corner line.
pub fn swept_piece(pair: &Pair, ends: &[End], segments: i32) -> Option<(Manifold, Vec<P2>)> {
    let a = ends.get(pair.a)?;
    let (fa, fb) = (a.faces.get(pair.fa)?, ends.get(pair.b)?.faces.get(pair.fb)?);
    let n = fa.n;
    let from = if v::dot(v::cross(fa.u, fb.u), n) > 0.0 { fa } else { fb };
    let deg = js::acos(js::max(-1.0, js::min(1.0, v::dot(fa.u, fb.u)))) * 180.0 / std::f64::consts::PI;
    let lp = ccw(from.poly.iter().map(|&[w, z]| [js::max(0.0, w), z]).collect());
    let cs = CrossSection::new(&[lp], FillRule::Positive);
    let solid = Manifold::revolve(&cs.to_polygons(), segments, deg).transform_mat4(&v::basis_matrix(from.u, v::cross(n, from.u), n, a.p));
    Some((solid, from.touch.clone()))
}
