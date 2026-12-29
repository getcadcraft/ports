//! mesh/plane-cut.js (MW.1703) — cut a mesh through by a plane, DOM-free. The plane is `{ p, n }` in the mesh's own space; side A is where n
//! points, side B the other. `plane_status`, `plane_cut` (in place), `plane_cut_both`, `plane_section`.
//!
//! A face the plane crosses is split along it, into as many pieces as the crossing needs, so no face of the cut ones straddles the plane
//! afterwards. A point within the tolerance of the plane counts as on it. A face lying in the plane belongs to the side its normal faces away
//! from. The cut is closed with flat faces: one n-gon for a plain outline, triangles where the outline has holes in it.

use crate::earcut::earcut;
use crate::mesh_ops::new_vert;
use crate::mesh_ws::{AddFace, AttrType, CornerSource, Domain, FL_DEAD, FL_SEAM, FL_SHARP, Mesh};
use crate::vec::P3;
use std::collections::{HashMap, HashSet};

/// The cut plane: a point on it and its normal (any length).
#[derive(Clone, Copy, Debug)]
pub struct Plane {
    pub p: P3,
    pub n: P3,
}

/// `planeCut`'s result.
#[derive(Clone, Debug, PartialEq)]
pub struct CutResult {
    /// 'ok', 'touch' or 'miss'
    pub status: &'static str,
    /// 'a' or 'b'
    pub keep: &'static str,
    pub cap_faces: Vec<i32>,
    pub kept: Vec<i32>,
    pub rim: Vec<i32>,
    pub capped: usize,
    pub open: usize,
    pub removed: usize,
}

/// `planeCutBoth`'s result: `a` and `b` are None unless the status is 'ok'; `other` holds side B.
pub struct CutBoth {
    pub status: &'static str,
    pub a: Option<CutResult>,
    pub b: Option<CutResult>,
    pub other: Option<Mesh>,
}

/// `planeSection`'s result: the part a cut keeping `keep` would take away.
pub struct Section {
    pub status: &'static str,
    pub removed: Option<Mesh>,
}

fn dot(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn sub(a: P3, b: P3) -> P3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn cross(a: P3, b: P3) -> P3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn hyp(a: P3) -> f64 {
    (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt()
}
fn unit(a: P3) -> P3 {
    let l = hyp(a);
    if l > 0.0 { [a[0] / l, a[1] / l, a[2] / l] } else { [0.0, 0.0, 0.0] }
}
fn sign(x: f64) -> f64 {
    if x > 0.0 {
        1.0
    } else if x < 0.0 {
        -1.0
    } else {
        x
    }
}

/// `liveFaces(m, faces)`: the live faces of the list (each once, in order), or all of them.
fn live_faces(m: &Mesh, faces: Option<&[i32]>) -> Vec<i32> {
    match faces {
        Some(fs) => {
            let mut seen = HashSet::new();
            fs.iter().copied().filter(|&f| !m.face_dead(f) && seen.insert(f)).collect()
        }
        None => (0..m.nf as i32).filter(|&f| !m.face_dead(f)).collect(),
    }
}

/// The tolerance for "on the plane": a ten-millionth of the mesh's size.
pub fn tolerance(m: &Mesh) -> f64 {
    let size = m.bounds().map_or(0.0, |b| hyp(sub(b.max, b.min)));
    (1e-10_f64).max(size * 1e-7)
}

struct Dist {
    n: P3,
    d: Vec<f64>,
}
/// Signed distance per vertex slot, exactly 0 within the tolerance.
fn distances(m: &Mesh, plane: &Plane) -> Dist {
    let n = unit(plane.n);
    let d0 = dot(n, plane.p);
    let tol = tolerance(m);
    let d = (0..m.nv as i32)
        .map(|v| {
            let p = m.pos(v);
            let x = p[0] * n[0] + p[1] * n[1] + p[2] * n[2] - d0;
            if x.abs() <= tol { 0.0 } else { x }
        })
        .collect();
    Dist { n, d }
}

fn dist_at(d: &[f64], v: i32) -> f64 {
    usize::try_from(v).ok().and_then(|i| d.get(i)).copied().unwrap_or(0.0)
}

/// `planeStatus(mesh, plane, faces?)`: 'ok', 'touch' (nothing on one side, something on the plane) or 'miss'.
pub fn plane_status(m: &Mesh, plane: &Plane, faces: Option<&[i32]>) -> &'static str {
    let dd = distances(m, plane);
    let (mut plus, mut minus, mut on) = (false, false, false);
    for f in live_faces(m, faces) {
        for h in m.face_corners(f) {
            let x = dist_at(&dd.d, m.half_edge_vertex(h));
            if x > 0.0 {
                plus = true;
            } else if x < 0.0 {
                minus = true;
            } else {
                on = true;
            }
        }
    }
    if plus && minus {
        "ok"
    } else if on {
        "touch"
    } else {
        "miss"
    }
}

#[derive(Clone)]
enum Src {
    One(i32),
    Blend(i32, f64, i32, f64),
}
#[derive(Clone)]
struct Pt {
    v: i32,
    c: Src,
    p: P3,
    s: i32,
}

/// The pieces of one polygon cut by the plane. `pts`: a point on every crossed edge already in. N the face normal, n the plane's. None when the
/// outline cannot be paired (a face folded over itself).
fn split_polygon(pts: &[Pt], nn: P3, n: P3) -> Option<Vec<Vec<Pt>>> {
    let k = pts.len();
    if !pts.iter().any(|q| q.s > 0) || !pts.iter().any(|q| q.s < 0) {
        return Some(vec![pts.to_vec()]);
    }
    let mut along = unit(cross(n, nn));
    // a face with no area has no normal: any line in the plane will do
    if !(hyp(along) > 0.0) {
        along = unit(cross(n, if n[0].abs() < 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] }));
    }
    let u: Vec<f64> = pts.iter().map(|q| dot(q.p, along)).collect();
    // the side of each edge i → i+1; an edge lying in the plane goes with the side it bounds
    let side: Vec<i32> = (0..k)
        .map(|i| {
            let j = (i + 1) % k;
            let s = if pts[i].s != 0 { pts[i].s } else { pts[j].s };
            if s != 0 {
                s
            } else if u[j] > u[i] {
                1
            } else {
                -1
            }
        })
        .collect();
    let mut out: Vec<Vec<Pt>> = Vec::new();
    for sd in [1_i32, -1] {
        let uu = |i: usize| f64::from(sd) * u[i];
        // does a chain end at vertex i? where the side changes, and where the outline only touches the plane from this side with the face on
        // the far side of it (a notch reaching down to the line)
        let breaks = |i: usize| -> bool {
            let a = (i + k - 1) % k;
            if side[a] != side[i] {
                return true;
            }
            if pts[i].s != 0 {
                return false;
            }
            let b = (i + 1) % k;
            if pts[a].s != sd || pts[b].s != sd {
                return false;
            }
            dot(cross(sub(pts[i].p, pts[a].p), sub(pts[b].p, pts[i].p)), nn) < 0.0
        };
        let mut chains: Vec<Vec<usize>> = Vec::new();
        for i in 0..k {
            if side[i] != sd || !breaks(i) {
                continue;
            }
            let mut list = vec![i];
            let mut j = (i + 1) % k;
            for _ in 0..k {
                list.push(j);
                if side[j] != sd || breaks(j) {
                    break;
                }
                j = (j + 1) % k;
            }
            chains.push(list);
        }
        if chains.is_empty() {
            continue;
        }
        // points on the plane along the line, for the closing runs between two chains
        let mut on_line: Vec<usize> = (0..k).filter(|&i| pts[i].s == 0).collect();
        on_line.sort_by(|&a, &b| uu(a).partial_cmp(&uu(b)).unwrap_or(std::cmp::Ordering::Equal));
        let mut starts: Vec<(f64, usize)> = chains.iter().enumerate().map(|(i, c)| (uu(c[0]), i)).collect();
        starts.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        let mut used = vec![false; chains.len()];
        for c0 in 0..chains.len() {
            if used[c0] {
                continue;
            }
            let mut poly: Vec<usize> = Vec::new();
            let mut c = c0;
            for _ in 0..=chains.len() {
                used[c] = true;
                let list = &chains[c];
                let end = *list.last()?;
                poly.extend(list.iter().copied());
                let next = starts.iter().find(|(x, _)| *x > uu(end))?;
                let to = chains[next.1][0];
                for &i in &on_line {
                    if i != end && i != to && uu(i) > uu(end) && uu(i) < uu(to) {
                        poly.push(i);
                    }
                }
                if next.1 == c0 {
                    break;
                }
                if used[next.1] {
                    return None;
                }
                c = next.1;
            }
            let distinct = poly.iter().collect::<HashSet<_>>().len() == poly.len();
            if poly.len() >= 3 && distinct {
                out.push(poly.iter().map(|&i| pts[i].clone()).collect());
            } else if poly.len() >= 3 {
                return None;
            }
        }
    }
    if out.is_empty() { None } else { Some(out) }
}

struct CutEdge {
    v: i32,
    a: i32,
    b: i32,
    t: f64,
    flags: u8,
    layers: Vec<(String, Vec<f64>)>,
}

/// Split every face of `faces` the plane crosses (their neighbours only gain the new points). Returns the faces that stand for them.
fn split_faces(m: &mut Mesh, faces: &[i32], plane: &Plane) -> Result<Vec<i32>, &'static str> {
    let dd = distances(m, plane);
    let (n, d) = (dd.n, dd.d);
    let n_old = d.len();
    let side_of = |v: i32| -> i32 {
        if usize::try_from(v).is_ok_and(|i| i < n_old) {
            let x = dist_at(&d, v);
            if x > 0.0 {
                1
            } else if x < 0.0 {
                -1
            } else {
                0
            }
        } else {
            0
        }
    };
    let mut cut_ix: HashMap<i32, usize> = HashMap::new();
    let mut cut: Vec<(i32, CutEdge)> = Vec::new();
    let edge_layers: Vec<(String, usize)> =
        m.layers.iter().filter(|l| l.domain == Domain::Edge).map(|l| (l.name.clone(), l.size)).collect();
    let vert_layers: Vec<(String, usize)> = m
        .layers
        .iter()
        .filter(|l| l.domain == Domain::Vertex && l.ty == AttrType::F32 && l.name != "joints" && l.name != "weights")
        .map(|l| (l.name.clone(), l.size))
        .collect();
    for &f in faces {
        for h in m.face_corners(f) {
            let k = m.edge_of(h);
            if cut_ix.contains_key(&k) {
                continue;
            }
            let a = m.half_edge_vertex(k);
            let b = m.head(k);
            let (da, db) = (dist_at(&d, a), dist_at(&d, b));
            if !((da > 0.0 && db < 0.0) || (da < 0.0 && db > 0.0)) {
                continue;
            }
            let t = da / (da - db);
            let (pa, pb) = (m.pos(a), m.pos(b));
            let v = new_vert(m, [pa[0] + (pb[0] - pa[0]) * t, pa[1] + (pb[1] - pa[1]) * t, pa[2] + (pb[2] - pa[2]) * t], a);
            for (name, size) in &vert_layers {
                let (la, lb) = (m.get_attr(name, a as usize), m.get_attr(name, b as usize));
                let vals: Vec<f64> = (0..*size)
                    .map(|q| {
                        la.as_ref().and_then(|x| x.get(q)).copied().unwrap_or(0.0) * (1.0 - t)
                            + lb.as_ref().and_then(|x| x.get(q)).copied().unwrap_or(0.0) * t
                    })
                    .collect();
                m.set_attr(name, v, &vals)?;
            }
            let layers = edge_layers.iter().map(|(name, _)| (name.clone(), m.get_attr(name, k as usize).unwrap_or_default())).collect();
            cut_ix.insert(k, cut.len());
            cut.push((k, CutEdge { v, a, b, t, flags: m.half_edge_flag(k) & (FL_SHARP | FL_SEAM), layers }));
        }
    }
    let chosen: HashSet<i32> = faces.iter().copied().collect();
    let mut touched: Vec<i32> = Vec::new();
    let mut tset: HashSet<i32> = HashSet::new();
    for &f in faces {
        let cs = m.face_corners(f);
        let sides: Vec<i32> = cs.iter().map(|&h| side_of(m.half_edge_vertex(h))).collect();
        if sides.iter().any(|&s| s > 0) && sides.iter().any(|&s| s < 0) && tset.insert(f) {
            touched.push(f);
        }
    }
    for (k, _) in &cut {
        let f = m.half_edge_face(*k);
        if tset.insert(f) {
            touched.push(f);
        }
        let t = m.half_edge_twin(*k);
        if t >= 0 {
            let g = m.half_edge_face(t);
            if tset.insert(g) {
                touched.push(g);
            }
        }
    }
    let mut adds: Vec<AddFace> = Vec::new();
    let mut from: Vec<i32> = Vec::new();
    for &f in &touched {
        let mut pts: Vec<Pt> = Vec::new();
        for h in m.face_corners(f) {
            let v = m.half_edge_vertex(h);
            pts.push(Pt { v, c: Src::One(h), p: m.pos(v), s: side_of(v) });
            if let Some(&ci) = cut_ix.get(&m.edge_of(h)) {
                let e = &cut[ci].1;
                let t = if e.a == v { e.t } else { 1.0 - e.t };
                pts.push(Pt { v: e.v, c: Src::Blend(h, 1.0 - t, m.half_edge_next(h), t), p: m.pos(e.v), s: 0 });
            }
        }
        let polys = if chosen.contains(&f) { split_polygon(&pts, unit(m.face_normal_raw(f)), n).ok_or("cut_face")? } else { vec![pts] };
        for poly in polys {
            adds.push(AddFace {
                verts: poly.iter().map(|q| q.v).collect(),
                mat: Some(m.face_mat_index(f)),
                from: Some(f),
                corners: Some(poly.iter().map(|q| Some(corner_of(&q.c))).collect()),
            });
            from.push(f);
        }
    }
    let new_faces = if touched.is_empty() { Vec::new() } else { m.replace_faces(&touched, &adds, false)?.faces };
    // the two halves of a cut edge keep its sharp and seam marks and its edge values
    for (_, e) in &cut {
        for (a, b) in [(e.a, e.v), (e.v, e.b)] {
            let mut h = m.find_he(a, b);
            if h < 0 {
                h = m.find_he(b, a);
            }
            if h < 0 {
                continue;
            }
            if e.flags != 0 {
                m.set_edge_flag(h, e.flags, true);
            }
            for (name, vals) in &e.layers {
                if vals.iter().any(|x| *x != 0.0) {
                    m.set_attr(name, h, vals)?;
                }
            }
        }
    }
    let mut out: Vec<i32> = faces.iter().copied().filter(|f| !tset.contains(f)).collect();
    for (i, &g) in new_faces.iter().enumerate() {
        if from.get(i).is_some_and(|f| chosen.contains(f)) && !out.contains(&g) {
            out.push(g);
        }
    }
    Ok(out)
}

fn corner_of(s: &Src) -> CornerSource {
    match s {
        Src::One(h) => CornerSource::One(*h),
        Src::Blend(a, wa, b, wb) => CornerSource::Blend(vec![(*a, *wa), (*b, *wb)]),
    }
}

/// The side a face is on: 1 (A), -1 (B). A face in the plane goes with the side its normal faces away from.
fn face_side(m: &Mesh, f: i32, dd: &Dist) -> i32 {
    let mut far = 0.0_f64;
    for h in m.face_corners(f) {
        let x = dist_at(&dd.d, m.half_edge_vertex(h));
        if x.abs() > far.abs() {
            far = x;
        }
    }
    if far != 0.0 {
        return sign(far) as i32;
    }
    if dot(m.face_normal_raw(f), dd.n) > 0.0 { -1 } else { 1 }
}

/// `planeCut(m, plane, { keep, cap, faces })`: cuts in place.
pub fn plane_cut(m: &mut Mesh, plane: &Plane, keep_b: bool, cap: bool, faces: Option<&[i32]>) -> Result<CutResult, &'static str> {
    let status = plane_status(m, plane, faces);
    let keep = if keep_b { "b" } else { "a" };
    let mut res = CutResult { status, keep, cap_faces: Vec::new(), kept: Vec::new(), rim: Vec::new(), capped: 0, open: 0, removed: 0 };
    if status != "ok" {
        return Ok(res);
    }
    let live = live_faces(m, faces);
    let chosen = split_faces(m, &live, plane)?;
    let dd = distances(m, plane);
    let sd: i32 = if keep_b { -1 } else { 1 };
    let gone_list: Vec<i32> = chosen.iter().copied().filter(|&f| face_side(m, f, &dd) != sd).collect();
    let gone: HashSet<i32> = gone_list.iter().copied().collect();
    // the outline: edges in the plane of the faces that stay, whose neighbour goes
    let mut rim: Vec<i32> = Vec::new();
    let mut rim_set: HashSet<i32> = HashSet::new();
    for &f in &gone_list {
        for h in m.face_corners(f) {
            let t = m.half_edge_twin(h);
            if t >= 0
                && !gone.contains(&m.half_edge_face(t))
                && dist_at(&dd.d, m.half_edge_vertex(h)) == 0.0
                && dist_at(&dd.d, m.head(h)) == 0.0
                && rim_set.insert(t)
            {
                rim.push(t);
            }
        }
    }
    // loose points on the side that goes
    let mut loose: Vec<i32> = Vec::new();
    if faces.is_none() {
        for v in 0..m.nv as i32 {
            if !m.vert_dead(v) && m.vertex_half_edge(v) < 0 && dist_at(&dd.d, v) * f64::from(sd) < 0.0 {
                loose.push(v);
            }
        }
    }
    m.remove_faces(&gone_list, false);
    for v in loose {
        m.set_vert_flag(v, FL_DEAD, true);
    }
    if cap {
        for &h in &rim {
            m.set_edge_flag(h, FL_SHARP, true); // the rim of a closed cut is a hard edge
        }
    }
    res.removed = gone.len();
    res.kept = chosen.iter().copied().filter(|f| !gone.contains(f)).collect();
    // chain the outline: round each end point's fan to the next open edge
    let mut next: HashMap<i32, i32> = HashMap::new();
    let mut has_prev: HashSet<i32> = HashSet::new();
    for &h in &rim {
        let mut g = m.half_edge_next(h);
        let mut i = 0;
        while i < 1_000_000 && m.half_edge_twin(g) >= 0 {
            g = m.half_edge_next(m.half_edge_twin(g));
            i += 1;
        }
        if rim_set.contains(&g) {
            next.insert(h, g);
            has_prev.insert(g);
        }
    }
    let mut seen: HashSet<i32> = HashSet::new();
    let mut loops: Vec<Vec<i32>> = Vec::new();
    for &h0 in &rim {
        if has_prev.contains(&h0) {
            continue;
        }
        let mut h = Some(h0);
        while let Some(x) = h {
            if !seen.insert(x) {
                break;
            }
            h = next.get(&x).copied();
        }
        res.open += 1;
    }
    for &h0 in &rim {
        if seen.contains(&h0) {
            continue;
        }
        let mut lp = Vec::new();
        let mut h = Some(h0);
        while let Some(x) = h {
            if !seen.insert(x) {
                break;
            }
            lp.push(x);
            h = next.get(&x).copied();
        }
        loops.push(lp);
    }
    res.rim = rim.iter().map(|&h| m.edge_of(h)).collect();
    if cap && !loops.is_empty() {
        let nn = [-dd.n[0] * f64::from(sd), -dd.n[1] * f64::from(sd), -dd.n[2] * f64::from(sd)];
        cap_loops(m, &loops, nn, &mut res)?;
    }
    Ok(res)
}

struct CapPt {
    v: i32,
    c: i32,
    u: f64,
    w: f64,
}
struct CapLoop {
    pts: Vec<CapPt>,
    area: f64,
    face: i32,
    holes: Vec<usize>,
}

/// Close the outline's loops with flat faces whose normal is N (away from the part kept).
fn cap_loops(m: &mut Mesh, loops: &[Vec<i32>], nn: P3, res: &mut CutResult) -> Result<(), &'static str> {
    let ax = if nn[0].abs() < 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] };
    let x = unit(cross(ax, nn));
    let y = cross(nn, x);
    let mut info: Vec<CapLoop> = Vec::new();
    for lp in loops {
        if lp.len() < 3 {
            res.open += 1;
            continue;
        }
        // the cap runs the outline the other way: its corner at head(h) copies the corner of the face there
        let pts: Vec<CapPt> = lp
            .iter()
            .rev()
            .map(|&h| {
                let v = m.head(h);
                let p = m.pos(v);
                CapPt { v, c: m.half_edge_next(h), u: dot(p, x), w: dot(p, y) }
            })
            .collect();
        let mut area = 0.0;
        for i in 0..pts.len() {
            let (a, b) = (&pts[i], &pts[(i + 1) % pts.len()]);
            area += a.u * b.w - b.u * a.w;
        }
        info.push(CapLoop { pts, area: area / 2.0, face: m.half_edge_face(lp[0]), holes: Vec::new() });
    }
    let mut outers: Vec<usize> = (0..info.len()).filter(|&i| info[i].area > 0.0).collect();
    outers.sort_by(|&a, &b| info[a].area.partial_cmp(&info[b].area).unwrap_or(std::cmp::Ordering::Equal));
    let inside = |q: &CapPt, poly: &[CapPt]| -> bool {
        let mut c = false;
        let mut j = poly.len().wrapping_sub(1);
        for i in 0..poly.len() {
            let (a, b) = (&poly[i], &poly[j]);
            if (a.w > q.w) != (b.w > q.w) && q.u < ((b.u - a.u) * (q.w - a.w)) / (b.w - a.w) + a.u {
                c = !c;
            }
            j = i;
        }
        c
    };
    let mut tops: Vec<usize> = outers.clone();
    for l in 0..info.len() {
        if info[l].area > 0.0 {
            continue;
        }
        let found = outers.iter().copied().find(|&o| info[o].area > -info[l].area && inside(&info[l].pts[0], &info[o].pts));
        match found {
            Some(o) => info[o].holes.push(l),
            None => tops.push(l),
        }
    }
    let custom = m.attr_info("normal").is_some_and(|a| a.domain == Domain::Corner);
    let mut adds: Vec<AddFace> = Vec::new();
    for &o in &tops {
        let mat = m.face_mat_index(info[o].face);
        let from = info[o].face;
        res.capped += 1 + info[o].holes.len();
        if info[o].holes.is_empty() {
            adds.push(AddFace {
                verts: info[o].pts.iter().map(|q| q.v).collect(),
                mat: Some(mat),
                from: Some(from),
                corners: Some(info[o].pts.iter().map(|q| Some(CornerSource::One(q.c))).collect()),
            });
            continue;
        }
        for t in holed(&info, o) {
            adds.push(AddFace {
                verts: t.iter().map(|q| q.v).collect(),
                mat: Some(mat),
                from: Some(from),
                corners: Some(t.iter().map(|q| Some(CornerSource::One(q.c))).collect()),
            });
        }
    }
    if adds.is_empty() {
        return Ok(());
    }
    res.cap_faces = m.replace_faces(&[], &adds, false)?.faces;
    // custom normals on the cap look along N
    if custom {
        for &f in &res.cap_faces {
            for h in m.face_corners(f) {
                m.set_attr("normal", h, &nn)?;
            }
        }
    }
    Ok(())
}

#[derive(Clone, Copy)]
struct TriPt {
    v: i32,
    c: i32,
    u: f64,
    w: f64,
}

/// Triangles of an outline with holes, every outline point used.
fn holed(info: &[CapLoop], o: usize) -> Vec<Vec<TriPt>> {
    let mut all: Vec<TriPt> = info[o].pts.iter().map(|q| TriPt { v: q.v, c: q.c, u: q.u, w: q.w }).collect();
    let mut at: Vec<usize> = Vec::new();
    for &h in &info[o].holes {
        at.push(all.len());
        all.extend(info[h].pts.iter().map(|q| TriPt { v: q.v, c: q.c, u: q.u, w: q.w }));
    }
    let flat: Vec<f64> = all.iter().flat_map(|q| [q.u, q.w]).collect();
    let ids = earcut(&flat, &at);
    let mut tris: Vec<[usize; 3]> = Vec::new();
    let mut i = 0;
    while i + 2 < ids.len() {
        let mut t = [ids[i], ids[i + 1], ids[i + 2]];
        let (a, b, c) = (all[t[0]], all[t[1]], all[t[2]]);
        let s = (b.u - a.u) * (c.w - a.w) - (c.u - a.u) * (b.w - a.w);
        if s < 0.0 {
            t.reverse();
        }
        tris.push(t);
        i += 3;
    }
    // ear clipping leaves out a point that lies on a straight side: put it back, or the cap would not close
    let mut used: HashSet<usize> = tris.iter().flatten().copied().collect();
    for qi in 0..all.len() {
        if used.contains(&qi) {
            continue;
        }
        let q = all[qi];
        let mut best: Option<(f64, usize, usize)> = None;
        for t in &tris {
            for k in 0..3 {
                let (a, b) = (t[k], t[(k + 1) % 3]);
                let (pa, pb) = (all[a], all[b]);
                let (ex, ey) = (pb.u - pa.u, pb.w - pa.w);
                let l2 = ex * ex + ey * ey;
                if !(l2 > 0.0) {
                    continue;
                }
                let s = ((q.u - pa.u) * ex + (q.w - pa.w) * ey) / l2;
                if s <= 0.0 || s >= 1.0 {
                    continue;
                }
                let d = ((q.u - pa.u) * ey - (q.w - pa.w) * ex).abs() / l2.sqrt();
                if best.is_none_or(|b0| d < b0.0) {
                    best = Some((d, a, b));
                }
            }
        }
        let Some((_, ba, bb)) = best else { continue };
        let n = tris.len();
        for i in 0..n {
            let t = tris[i];
            for k in 0..3 {
                let (a, b, c) = (t[k], t[(k + 1) % 3], t[(k + 2) % 3]);
                if (a == ba && b == bb) || (a == bb && b == ba) {
                    tris[i] = [a, qi, c];
                    tris.push([qi, b, c]);
                    break;
                }
            }
        }
        used.insert(qi);
    }
    tris.iter().map(|t| t.iter().map(|&i| all[i]).collect()).collect()
}

/// A copy of the mesh with the faces of `faces` found again by their place in the file order.
fn copy_with(m: &Mesh, faces: Option<&[i32]>) -> Result<(Mesh, Option<Vec<i32>>), &'static str> {
    let other = Mesh::from_arrays(&m.to_arrays())?;
    let Some(fs) = faces else { return Ok((other, None)) };
    let at: HashMap<i32, usize> = live_faces(m, None).into_iter().enumerate().map(|(i, f)| (f, i)).collect();
    let live = live_faces(&other, None);
    let mapped = fs.iter().filter_map(|f| at.get(f).and_then(|&i| live.get(i)).copied()).collect();
    Ok((other, Some(mapped)))
}

/// `planeCutBoth(m, plane, { cap, faces })`: `m` keeps side A; `other` is a new mesh holding side B.
pub fn plane_cut_both(m: &mut Mesh, plane: &Plane, cap: bool, faces: Option<&[i32]>) -> Result<CutBoth, &'static str> {
    let status = plane_status(m, plane, faces);
    if status != "ok" {
        return Ok(CutBoth { status, a: None, b: None, other: None });
    }
    let (mut other, ofaces) = copy_with(m, faces)?;
    let b = plane_cut(&mut other, plane, true, cap, ofaces.as_deref())?;
    // with selected faces, side B's object holds only what side B kept of them; the rest of the mesh stays with side A
    if faces.is_some() {
        let stay: HashSet<i32> = b.kept.iter().chain(b.cap_faces.iter()).copied().collect();
        let go: Vec<i32> = live_faces(&other, None).into_iter().filter(|f| !stay.contains(f)).collect();
        other.remove_faces(&go, false);
    }
    let a = plane_cut(m, plane, false, cap, faces)?;
    Ok(CutBoth { status, a: Some(a), b: Some(b), other: Some(other) })
}

/// `planeSection(m, plane, { keep, faces })`: the part a cut keeping `keep` would take away (for a preview).
pub fn plane_section(m: &Mesh, plane: &Plane, keep_b: bool, faces: Option<&[i32]>) -> Result<Section, &'static str> {
    let status = plane_status(m, plane, faces);
    if status != "ok" {
        return Ok(Section { status, removed: None });
    }
    let (mut other, ofaces) = copy_with(m, faces)?;
    plane_cut(&mut other, plane, !keep_b, false, ofaces.as_deref())?;
    Ok(Section { status, removed: Some(other) })
}
