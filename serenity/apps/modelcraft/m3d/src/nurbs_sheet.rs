//! nurbs/sheet.js — cc-nurbs (MW.1643): an open SHEET of several surfaces that meet edge to edge, found from the surfaces
//! alone. Ported from `modelcraft-v0.17.0/app/nurbs/sheet.js` (shipped unchanged by ModelCraft and PartCraft): `piece_uv`,
//! `sheet_of`, `joined_to`, `boundary_gap`, `is_open_at`, `open_stretches`, `open_edges`, `mark_open`, `edge_groups`.
//! The JS items `{ surface, trim, name, id, openAt }` are [`SheetItem`]; `NurbsError` is [`Fail`].

use std::collections::HashSet;

use crate::nurbs_curve::{self as c, Curve};
use crate::nurbs_doc::ShellRec;
use crate::nurbs_surface::{self as s, Surface};
use crate::nurbs_trim::{Fail, FailVar, Trim};
use crate::nurbs_vec as v;

type P3 = [f64; 3];

const DEG: f64 = 180.0 / std::f64::consts::PI;
const SAMPLES: usize = 96;
const EDGES: [&str; 4] = ["u0", "u1", "v0", "v1"];

/// A face given to the sheet functions.
#[derive(Clone, Debug)]
pub struct SheetItem {
    pub surface: Surface,
    pub trim: Option<Trim>,
    pub name: String,
    pub id: String,
    /// `openAt`: for the neighbouring face `id`, a polyline along the edge held open.
    pub open_at: Option<Vec<(String, Vec<P3>)>>,
}

impl SheetItem {
    pub fn new(surface: Surface, trim: Option<Trim>, name: &str, id: &str) -> SheetItem {
        SheetItem { surface, trim, name: name.to_string(), id: id.to_string(), open_at: None }
    }
}

/// A boundary piece: a patch edge, or a trim loop (0 = outer) with its (u, v) points.
#[derive(Clone, Debug, PartialEq)]
pub enum Piece {
    Edge(&'static str),
    Loop { k: usize, pts: Vec<[f64; 2]> },
}

/// A neighbour of a face.
#[derive(Clone, Debug, PartialEq)]
pub struct Neighbour {
    pub face: usize,
    pub angle: f64,
    pub sense: i32,
}

/// An edge two faces share, as a stretch of `a`'s boundary piece.
#[derive(Clone, Debug, PartialEq)]
pub struct Shared {
    pub a: usize,
    pub b: usize,
    pub piece: Piece,
    pub t0: f64,
    pub t1: f64,
    pub whole: bool,
    pub angle: f64,
    pub sense: i32,
}

/// A stretch of the FREE boundary of the sheet.
#[derive(Clone, Debug, PartialEq)]
pub struct Run {
    pub face: usize,
    pub piece: Piece,
    pub t0: f64,
    pub t1: f64,
    pub whole: bool,
}

/// The result of [`sheet_of`].
#[derive(Clone, Debug)]
pub struct SheetOut {
    /// Per face: the normal times this agrees with the first face's (`None` when `orient` was off).
    pub flip: Option<Vec<i32>>,
    pub neighbours: Vec<Vec<Neighbour>>,
    pub shared: Vec<Shared>,
    pub runs: Vec<Run>,
    pub angle: f64,
    pub connected: bool,
}

/// The options of [`sheet_of`].
#[derive(Clone, Copy, Debug)]
pub struct SheetOpts {
    pub tol: f64,
    pub orient: bool,
}
impl Default for SheetOpts {
    fn default() -> Self {
        SheetOpts { tol: 0.05, orient: true }
    }
}

fn sub(a: P3, b: P3) -> P3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn dist(a: P3, b: P3) -> f64 {
    v::dist(&a, &b)
}
fn dot(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn len3(a: P3) -> f64 {
    dot(a, a).sqrt()
}

fn edge_uv(sf: &Surface, e: &str, t: f64) -> [f64; 2] {
    match s::edge_uv(sf, e, t) {
        Ok((u, vv)) => [u, vv],
        Err(_) => [f64::NAN, f64::NAN],
    }
}

/// `pieceUV(item, piece, t)`.
pub fn piece_uv(it: &SheetItem, piece: &Piece, t: f64) -> [f64; 2] {
    match piece {
        Piece::Edge(e) => edge_uv(&it.surface, e, t),
        Piece::Loop { pts: l, .. } => {
            let n = l.len();
            let i = f64::min((n as f64) - 1.0, f64::max(0.0, t.floor())) as usize;
            let f = t - i as f64;
            let (a, b) = (l[i], l[(i + 1) % n]);
            [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f]
        }
    }
}

struct Pc {
    piece: Piece,
    a: f64,
    b: f64,
    poly: Vec<P3>,
    curve: Option<Curve>,
}

fn pieces_of(it: &SheetItem) -> Vec<Pc> {
    let sf = &it.surface;
    let size = s::size(sf);
    let mut out: Vec<Pc> = Vec::new();
    let outer = it.trim.as_ref().and_then(|t| t.outer.clone());
    match outer {
        None => {
            let (ua, ub) = s::domain_u(sf);
            let (va, vb) = s::domain_v(sf);
            let closed = |dir: char| {
                [0.0, 0.37, 0.71, 1.0].iter().all(|x| {
                    (if dir == 'u' {
                        dist(s::point(sf, ua, va + (vb - va) * x), s::point(sf, ub, va + (vb - va) * x))
                    } else {
                        dist(s::point(sf, ua + (ub - ua) * x, va), s::point(sf, ua + (ub - ua) * x, vb))
                    }) < 1e-9 * size
                })
            };
            let (cu, cv) = (closed('u'), closed('v'));
            for e in EDGES {
                let d = e.as_bytes()[0] as char;
                if (d == 'u' && cu) || (d == 'v' && cv) {
                    continue;
                }
                let Ok(ec) = s::edge_curve(sf, e) else { continue };
                if c::arc_length(&ec, None, None) <= 1e-9 * size {
                    continue;
                }
                let Ok(p) = s::edge_params(sf, e) else { continue };
                out.push(Pc { piece: Piece::Edge(e), a: p.a, b: p.b, poly: Vec::new(), curve: None });
            }
        }
        Some(o) => {
            let n = o.len() as f64;
            out.push(Pc { piece: Piece::Loop { k: 0, pts: o }, a: 0.0, b: n, poly: Vec::new(), curve: None });
        }
    }
    if let Some(t) = &it.trim {
        for (k, h) in t.holes.iter().enumerate() {
            out.push(Pc { piece: Piece::Loop { k: k + 1, pts: h.clone() }, a: 0.0, b: h.len() as f64, poly: Vec::new(), curve: None });
        }
    }
    out
}

fn seg_dist(p: P3, a: P3, b: P3) -> f64 {
    let d = sub(b, a);
    let l2 = dot(d, d);
    let t = if l2 > 0.0 { f64::min(1.0, f64::max(0.0, dot(sub(p, a), d) / l2)) } else { 0.0 };
    dist(p, [a[0] + d[0] * t, a[1] + d[1] * t, a[2] + d[2] * t])
}

struct FaceB {
    pieces: Vec<Pc>,
    lo: P3,
    hi: P3,
}

#[derive(Clone, Copy, PartialEq)]
struct Span {
    j: i64,
    k0: usize,
    k1: usize,
}

fn name_of(items: &[SheetItem], i: usize) -> String {
    let it = &items[i];
    if !it.name.is_empty() {
        it.name.clone()
    } else if !it.id.is_empty() {
        it.id.clone()
    } else {
        (i + 1).to_string()
    }
}

/// `sheetOf(items, { tol, orient })`: the joins, free stretches and (with `orient`) the sides of a set of faces.
/// Errors: `nurbs.err.sheet_apart { name, other }`, `sheet_branch { name }`, `sheet_flip { name }`.
pub fn sheet_of(items: &[SheetItem], o: &SheetOpts) -> Result<SheetOut, Fail> {
    let tol = o.tol;
    let mut faces: Vec<FaceB> = items
        .iter()
        .map(|it| {
            let mut pieces = pieces_of(it);
            let mut lo = [f64::INFINITY; 3];
            let mut hi = [f64::NEG_INFINITY; 3];
            for pc in pieces.iter_mut() {
                let mut poly = Vec::new();
                let n = if matches!(pc.piece, Piece::Edge(_)) { 64 } else { f64::max(64.0, f64::min(4096.0, pc.b * 4.0)) as usize };
                for i in 0..=n {
                    let uv = piece_uv(it, &pc.piece, pc.a + (pc.b - pc.a) * i as f64 / n as f64);
                    let p = s::point(&it.surface, uv[0], uv[1]);
                    poly.push(p);
                    for k in 0..3 {
                        lo[k] = f64::min(lo[k], p[k]);
                        hi[k] = f64::max(hi[k], p[k]);
                    }
                }
                pc.poly = poly;
                if let Piece::Edge(e) = pc.piece {
                    pc.curve = s::edge_curve(&it.surface, e).ok();
                }
            }
            FaceB { pieces, lo, hi }
        })
        .collect();
    let on_boundary = |faces: &[FaceB], j: usize, p: P3| -> bool {
        let f = &faces[j];
        if (0..3).any(|k| p[k] < f.lo[k] - tol * 4.0 || p[k] > f.hi[k] + tol * 4.0) {
            return false;
        }
        for pc in &f.pieces {
            let mut near = f64::INFINITY;
            for i in 0..pc.poly.len().saturating_sub(1) {
                near = f64::min(near, seg_dist(p, pc.poly[i], pc.poly[i + 1]));
            }
            let Some(cv) = &pc.curve else {
                if near <= tol {
                    return true;
                }
                continue;
            };
            let n = pc.poly.len();
            let step = dist(pc.poly[0], pc.poly[1]) + dist(pc.poly[n - 2], pc.poly[n - 1]);
            if near > tol + step {
                continue;
            }
            if c::closest_param(cv, p, None).2 <= tol {
                return true;
            }
        }
        false
    };
    let mut shared: Vec<Shared> = Vec::new();
    let mut runs: Vec<Run> = Vec::new();
    for (i, it) in items.iter().enumerate() {
        for pc in &faces[i].pieces {
            let at = |t: f64| -> P3 {
                let uv = piece_uv(it, &pc.piece, t);
                s::point(&it.surface, uv[0], uv[1])
            };
            let partner = |t: f64| -> Vec<usize> {
                let p = at(t);
                (0..items.len()).filter(|j| *j != i && on_boundary(&faces, *j, p)).collect()
            };
            let is_loop = !matches!(pc.piece, Piece::Edge(_));
            let n = if is_loop { f64::max(SAMPLES as f64, f64::min(2048.0, pc.b * 2.0)) as usize } else { SAMPLES };
            let ts: Vec<f64> = (0..=n).map(|k| pc.a + (pc.b - pc.a) * k as f64 / n as f64).collect();
            let got: Vec<Vec<usize>> = ts.iter().map(|t| partner(*t)).collect();
            // -1: no partner, -2: more than one
            let mut key: Vec<i64> = got
                .iter()
                .map(|l| {
                    if l.len() == 1 {
                        l[0] as i64
                    } else if !l.is_empty() {
                        -2
                    } else {
                        -1
                    }
                })
                .collect();
            for k in 0..=n {
                if key[k] != -2 {
                    continue;
                }
                let before = if k > 0 { Some(key[k - 1]) } else { None };
                let after = key.get(k + 1).copied();
                let near: Vec<i64> = [before, after].into_iter().flatten().filter(|x| *x >= 0 && got[k].contains(&(*x as usize))).collect();
                if let Some(x) = near.first() {
                    key[k] = *x;
                } else if before == Some(-2) || after == Some(-2) {
                    return Err(Fail::with("nurbs.err.sheet_branch", vec![("name", FailVar::Text(name_of(items, i)))]));
                } else {
                    key[k] = -1;
                }
            }
            let mut spans: Vec<Span> = Vec::new();
            for (k, kv) in key.iter().enumerate() {
                match spans.last_mut() {
                    Some(l) if l.j == *kv => l.k1 = k,
                    _ => spans.push(Span { j: *kv, k0: k, k1: k }),
                }
            }
            let mut kept: Vec<Span> = spans.into_iter().filter(|s| s.j < 0 || s.k1 > s.k0).collect();
            if kept.is_empty() {
                kept.push(Span { j: -1, k0: 0, k1: n });
            }
            let mut cuts = vec![pc.a];
            for m in 0..kept.len().saturating_sub(1) {
                let (a, b) = (kept[m], kept[m + 1]);
                let known = if a.j >= 0 { a.j } else { b.j };
                let mut lo = ts[a.k1];
                let mut hi = ts[b.k0];
                let mut r = 0;
                while r < 40 && known >= 0 {
                    let mid = (lo + hi) / 2.0;
                    if partner(mid).contains(&(known as usize)) == (a.j >= 0) {
                        lo = mid;
                    } else {
                        hi = mid;
                    }
                    r += 1;
                }
                let mut cut = if a.j >= 0 { lo } else { hi };
                if known >= 0 {
                    if let Some(cv) = &pc.curve {
                        let here = at(cut);
                        let mut best = tol * 4.0;
                        let mut corner: Option<P3> = None;
                        for q in &faces[known as usize].pieces {
                            for cc in [q.poly[0], q.poly[q.poly.len() - 1]] {
                                let d = dist(cc, here);
                                if d < best {
                                    best = d;
                                    corner = Some(cc);
                                }
                            }
                        }
                        if let Some(cr) = corner {
                            let r = c::closest_param(cv, cr, None);
                            if r.2 <= tol {
                                cut = r.0;
                            }
                        }
                    }
                }
                cuts.push(cut);
            }
            cuts.push(pc.b);
            let length = |t0: f64, t1: f64| -> f64 {
                let mut l = 0.0;
                let mut q = at(t0);
                for k in 1..=8 {
                    let r = at(t0 + (t1 - t0) * k as f64 / 8.0);
                    l += dist(q, r);
                    q = r;
                }
                l
            };
            let whole = kept.len() == 1;
            let mut free: Vec<(f64, f64)> = Vec::new();
            for (m, sp) in kept.iter().enumerate() {
                let (t0, t1) = (cuts[m], cuts[m + 1]);
                if sp.j < 0 {
                    if length(t0, t1) > tol * 4.0 {
                        free.push((t0, t1));
                    }
                    continue;
                }
                let j = sp.j as usize;
                let sj = &items[j].surface;
                if it.open_at.is_some() && length(t0, t1) > tol * 4.0 && is_open_at(it, &items[j].id, at((t0 + t1) / 2.0), tol) {
                    free.push((t0, t1));
                    continue;
                }
                let mut angle = 0.0f64;
                let mut along = 0;
                let mut sum = 0i32;
                for k in 0..=16 {
                    let t = t0 + (t1 - t0) * (k as f64 + 0.5) / 17.0;
                    let uv = piece_uv(it, &pc.piece, t);
                    let p = s::point(&it.surface, uv[0], uv[1]);
                    let r = s::closest_point(sj, p, None);
                    let a = s::normal(&it.surface, uv[0], uv[1]);
                    let b = s::normal(sj, r.0, r.1);
                    if !(len3(a) > 0.5 && len3(b) > 0.5) {
                        continue;
                    }
                    let d = dot(a, b);
                    angle = f64::max(angle, f64::min(1.0, d.abs()).acos() * DEG);
                    sum += if d < 0.0 { -1 } else { 1 };
                    along += 1;
                }
                if length(t0, t1) <= tol * 4.0 {
                    continue;
                }
                shared.push(Shared {
                    a: i,
                    b: j,
                    piece: pc.piece.clone(),
                    t0,
                    t1,
                    whole,
                    angle,
                    sense: if along > 0 && sum < 0 { -1 } else { 1 },
                });
            }
            for (t0, t1) in free {
                runs.push(Run { face: i, piece: pc.piece.clone(), t0, t1, whole: whole && kept[0].j < 0 });
            }
        }
    }
    let _ = &mut faces;
    let mut neighbours: Vec<Vec<Neighbour>> = vec![Vec::new(); items.len()];
    for e in &shared {
        for (x, y) in [(e.a, e.b), (e.b, e.a)] {
            if let Some(h) = neighbours[x].iter_mut().find(|q| q.face == y) {
                h.angle = f64::max(h.angle, e.angle);
            } else {
                neighbours[x].push(Neighbour { face: y, angle: e.angle, sense: e.sense });
            }
        }
    }
    let angle = shared.iter().fold(0.0f64, |m, e| f64::max(m, e.angle));
    if !o.orient {
        return Ok(SheetOut { flip: None, neighbours, shared, runs, angle, connected: false });
    }
    let mut flip = vec![0i32; items.len()];
    flip[0] = 1;
    let mut queue = std::collections::VecDeque::from([0usize]);
    while let Some(x) = queue.pop_front() {
        for q in &neighbours[x] {
            let want = flip[x] * q.sense;
            if flip[q.face] == 0 {
                flip[q.face] = want;
                queue.push_back(q.face);
            } else if flip[q.face] != want {
                return Err(Fail::with("nurbs.err.sheet_flip", vec![("name", FailVar::Text(name_of(items, q.face)))]));
            }
        }
    }
    if let Some(lone) = flip.iter().position(|f| *f == 0) {
        return Err(Fail::with(
            "nurbs.err.sheet_apart",
            vec![("name", FailVar::Text(name_of(items, lone))), ("other", FailVar::Text(name_of(items, 0)))],
        ));
    }
    Ok(SheetOut { flip: Some(flip), neighbours, shared, runs, angle, connected: true })
}

/// The options of [`joined_to`].
#[derive(Clone, Debug)]
pub struct JoinOpts {
    pub tol: f64,
    pub skip: HashSet<usize>,
    pub groups: Vec<Vec<usize>>,
}
impl Default for JoinOpts {
    fn default() -> Self {
        JoinOpts { tol: 0.05, skip: HashSet::new(), groups: Vec::new() }
    }
}

/// `joinedTo(items, start, { tol, skip, groups })`: the items joined to `items[start]` through shared edges (start included), in
/// the order reached. A surface that only touches at a point, or crosses, is not joined.
pub fn joined_to(items: &[SheetItem], start: usize, o: &JoinOpts) -> Vec<usize> {
    let tol = o.tol;
    let boxes: Vec<(P3, P3)> = items
        .iter()
        .map(|it| {
            let mut lo = [f64::INFINITY; 3];
            let mut hi = [f64::NEG_INFINITY; 3];
            for row in &it.surface.cvs {
                for cv in row {
                    for k in 0..3 {
                        lo[k] = f64::min(lo[k], cv[k]);
                        hi[k] = f64::max(hi[k], cv[k]);
                    }
                }
            }
            (lo, hi)
        })
        .collect();
    let touch = |a: usize, b: usize| (0..3).all(|k| boxes[a].0[k] <= boxes[b].1[k] + tol && boxes[b].0[k] <= boxes[a].1[k] + tol);
    let joined = |a: usize, b: usize| -> bool {
        match sheet_of(&[items[a].clone(), items[b].clone()], &SheetOpts { tol, orient: true }) {
            Ok(_) => true,
            Err(e) => e.code != "nurbs.err.sheet_apart",
        }
    };
    let mut got = vec![start];
    let mut seen: HashSet<usize> = o.skip.iter().copied().collect();
    seen.insert(start);
    let mut q = 0;
    while q < got.len() {
        for i in 0..items.len() {
            for g in &o.groups {
                if g.contains(&got[q]) {
                    for j in g {
                        if seen.insert(*j) {
                            got.push(*j);
                        }
                    }
                }
            }
            if seen.contains(&i) || !touch(got[q], i) || !joined(got[q], i) {
                continue;
            }
            seen.insert(i);
            got.push(i);
        }
        q += 1;
    }
    got
}

/// `boundaryGap(items, i, among)`: the smallest distance found from the free boundary of `items[i]` to the boundary of any
/// other item (mm; infinity: none).
pub fn boundary_gap(items: &[SheetItem], i: usize, among: Option<&[usize]>) -> f64 {
    let polys: Vec<Vec<Vec<P3>>> = items
        .iter()
        .map(|it| {
            pieces_of(it)
                .iter()
                .map(|pc| {
                    let n = if matches!(pc.piece, Piece::Edge(_)) { 96 } else { f64::max(96.0, f64::min(4096.0, pc.b * 4.0)) as usize };
                    (0..=n)
                        .map(|k| {
                            let uv = piece_uv(it, &pc.piece, pc.a + (pc.b - pc.a) * k as f64 / n as f64);
                            s::point(&it.surface, uv[0], uv[1])
                        })
                        .collect()
                })
                .collect()
        })
        .collect();
    let mut best = f64::INFINITY;
    let mut toward = |from: &[Vec<P3>], to: &[Vec<P3>]| {
        for a in from {
            for p in a {
                for b in to {
                    for k in 0..b.len().saturating_sub(1) {
                        let d = seg_dist(*p, b[k], b[k + 1]);
                        if d < best {
                            best = d;
                        }
                    }
                }
            }
        }
    };
    for (j, other) in polys.iter().enumerate() {
        if j != i && among.is_none_or(|a| a.contains(&j)) {
            toward(&polys[i], other);
            toward(other, &polys[i]);
        }
    }
    best
}

fn poly_dist(p: P3, pts: &[P3]) -> f64 {
    let mut d = f64::INFINITY;
    for i in 0..pts.len().saturating_sub(1) {
        d = f64::min(d, seg_dist(p, pts[i], pts[i + 1]));
    }
    d
}
fn poly_len(pts: &[P3]) -> f64 {
    (0..pts.len().saturating_sub(1)).map(|i| dist(pts[i], pts[i + 1])).sum()
}

/// `isOpenAt(item, otherId, p, tol)`: does `p` lie on an edge of `item` held open against the face `other_id`?
pub fn is_open_at(item: &SheetItem, other_id: &str, p: P3, tol: f64) -> bool {
    item.open_at
        .as_ref()
        .is_some_and(|l| l.iter().any(|(id, pts)| id == other_id && poly_dist(p, pts) <= f64::max(tol * 4.0, poly_len(pts) / 200.0)))
}

/// `openStretches(a, b, { tol })`: the edges two faces share, each as a polyline along it.
pub fn open_stretches(a: &SheetItem, b: &SheetItem, tol: f64) -> Result<Vec<Vec<P3>>, Fail> {
    let bare = |it: &SheetItem| SheetItem { open_at: None, ..it.clone() };
    let sh = sheet_of(&[bare(a), bare(b)], &SheetOpts { tol, orient: false })?;
    let list: Vec<&Shared> = sh.shared.iter().filter(|e| e.a == 0).collect();
    let sample = |e: &Shared| -> Vec<P3> {
        (0..129)
            .map(|k| {
                let uv = piece_uv(a, &e.piece, e.t0 + (e.t1 - e.t0) * k as f64 / 128.0);
                s::point(&a.surface, uv[0], uv[1])
            })
            .collect()
    };
    let mut out: Vec<(&Shared, Vec<P3>)> = list.iter().map(|e| (*e, sample(e))).collect();
    let mut i: i64 = 0;
    while (i as usize) < out.len() {
        let mut j: i64 = 0;
        while (j as usize) < out.len() {
            let (iu, ju) = (i as usize, j as usize);
            let (x, y) = (&out[iu], &out[ju]);
            let skip = i == j || matches!(x.0.piece, Piece::Edge(_)) || {
                let (lx, ly) = (loop_of(&x.0.piece), loop_of(&y.0.piece));
                lx != ly
            };
            if !skip {
                let n = match (&a.trim, loop_of(&x.0.piece)) {
                    (Some(t), Some(k)) => {
                        if k > 0 {
                            t.holes.get(k - 1).map(|h| h.len()).unwrap_or(0)
                        } else {
                            t.outer.as_ref().map(|o| o.len()).unwrap_or(0)
                        }
                    }
                    _ => 0,
                };
                if n > 0 && x.0.t1 >= n as f64 - 1e-6 && y.0.t0 <= 1e-6 {
                    let mut merged = out[iu].1.clone();
                    merged.extend(out[ju].1.iter().copied());
                    out[iu].1 = merged;
                    out.remove(ju);
                    if j < i {
                        i -= 1;
                    }
                    j -= 1;
                }
            }
            j += 1;
        }
        i += 1;
    }
    Ok(out.into_iter().map(|x| x.1).collect())
}

fn loop_of(p: &Piece) -> Option<usize> {
    match p {
        Piece::Loop { k, .. } => Some(*k),
        Piece::Edge(_) => None,
    }
}

/// An opened edge of a sheet.
#[derive(Clone, Debug)]
pub struct OpenEdge {
    pub sheet: String,
    pub a: String,
    pub b: String,
    pub k: usize,
    pub pts: Vec<P3>,
}

/// `openEdges(items, shells, { tol })`: every opened edge of the sheets over `items`. A record whose faces are gone is left out.
pub fn open_edges(items: &[SheetItem], shells: &[ShellRec], tol: f64) -> Vec<OpenEdge> {
    let mut out = Vec::new();
    for h in shells {
        for (a, b, k) in &h.open {
            let (Some(x), Some(y)) = (items.iter().find(|i| &i.id == a), items.iter().find(|i| &i.id == b)) else { continue };
            let st = open_stretches(x, y, h.tol.filter(|t| *t != 0.0).unwrap_or(tol)).unwrap_or_default();
            for (n, pts) in st.into_iter().enumerate() {
                if k.is_none() || *k == Some(n as i64) {
                    out.push(OpenEdge { sheet: h.id.clone(), a: a.clone(), b: b.clone(), k: n, pts });
                }
            }
        }
    }
    out
}

/// `markOpen(items, shells, { tol, all })`: `items` with `open_at` on the faces of opened edges.
pub fn mark_open(items: &[SheetItem], shells: &[ShellRec], tol: f64, all: Option<&[SheetItem]>) -> Vec<SheetItem> {
    let open = open_edges(all.unwrap_or(items), shells, tol);
    if open.is_empty() {
        return items.to_vec();
    }
    items
        .iter()
        .map(|it| {
            let mine: Vec<(String, Vec<P3>)> = open
                .iter()
                .filter(|o| o.a == it.id || o.b == it.id)
                .map(|o| (if o.a == it.id { o.b.clone() } else { o.a.clone() }, o.pts.clone()))
                .collect();
            if mine.is_empty() { it.clone() } else { SheetItem { open_at: Some(mine), ..it.clone() } }
        })
        .collect()
}

/// `edgeGroups(items, { tol })`: the index lists of `items` that hang together through edges which are not held open.
pub fn edge_groups(items: &[SheetItem], tol: f64) -> Result<Vec<Vec<usize>>, Fail> {
    let sh = sheet_of(items, &SheetOpts { tol, orient: false })?;
    let mut seen: HashSet<usize> = HashSet::new();
    let mut out = Vec::new();
    for s0 in 0..items.len() {
        if !seen.insert(s0) {
            continue;
        }
        let mut g = vec![s0];
        let mut q = 0;
        while q < g.len() {
            for n in &sh.neighbours[g[q]] {
                if seen.insert(n.face) {
                    g.push(n.face);
                }
            }
            q += 1;
        }
        out.push(g);
    }
    Ok(out)
}
