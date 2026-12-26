//! shapes-shelf-brick.js (0.16 MW.906, MW.907) — the maths of the brick building pieces on the Shapes shelf: the brick
//! arch (one to three rings of bricks on edge over an opening, in the x-z plane pushed through y), the piece that
//! fills its opening, and the brick capping for the top of a wall (courses of bricks laid lengthwise under one
//! course on edge). Sizes are the clamped sizes of shapes-shelf.js by their JS names (see [`crate::shelf_deck`]).
//!
//! The arch is built as cells on one grid (stations along the band by radial bands by three layers through the
//! depth); the surface is the faces between a filled and an empty cell. The capping's boxes are joined by
//! [`union_boxes`].

use std::collections::HashMap;

use crate::jsmath::JsMath;
use crate::shelf_deck::{Box6, Sizes, Surface, g, union_boxes};

pub const BRICK_PIECES: [&str; 2] = ["archpiece", "opening"];
pub const BRICK_MAX: f64 = 199.0;
const FACETS: f64 = 3.0;
const MERGE: f64 = 2e-5;
const OVER: f64 = 0.001;
const THIN: f64 = 0.6;
const THICK: f64 = 1.6;
pub const CAP_EDGE_MAX: f64 = 1500.0;
pub const CAP_STRETCH_MAX: f64 = 4000.0;
const SLIVER: f64 = 1e-9;

fn facet_max() -> f64 {
    core::f64::consts::PI / 60.0
}

/// The nearest odd whole number (halfway goes to the larger) (`nearestOdd`).
pub fn nearest_odd(x: f64) -> f64 {
    2.0 * (x / 2.0).floor() + 1.0
}

/// One ring of an arch layout.
#[derive(Clone, Debug, PartialEq)]
pub struct RingLayout {
    pub a: f64,
    pub b: f64,
    pub n: f64,
    pub joint: f64,
    pub brick: f64,
    pub edges: Vec<[f64; 2]>,
    pub capped: bool,
}

/// What `archLayout` returns.
#[derive(Clone, Debug, PartialEq)]
pub struct ArchLayout {
    pub s: f64,
    pub h: f64,
    pub ri: f64,
    pub zc: f64,
    pub phi: f64,
    pub rings: Vec<RingLayout>,
}

/// The numbers a brick arch of these (already clamped) sizes comes out with (`archLayout`).
pub fn arch_layout(p: &Sizes) -> ArchLayout {
    let s = g(p, "span") / 2.0;
    let h = g(p, "rise") * s;
    let ri = (s * s + h * h) / (2.0 * h);
    let zc = g(p, "legs") - (ri - h);
    let phi = s.jatan2(ri - h);
    let (brickl, brickt, joint_p) = (g(p, "brickl"), g(p, "brickt"), g(p, "joint"));
    let mut rings = Vec::new();
    let nrings = g(p, "rings");
    let mut k = 0.0;
    while k < nrings {
        let a = ri + k * (brickl + joint_p);
        let b = a + brickl;
        let mid = (a + b) / 2.0;
        let mut n = 3f64.max(nearest_odd((2.0 * phi * mid) / (brickt + joint_p)));
        let mut capped = false;
        if n > BRICK_MAX {
            n = BRICK_MAX;
            capped = true;
        }
        let room = 3f64.max(2.0 * ((phi * a) / joint_p / 2.0).floor() + 1.0);
        if n > room {
            n = room;
            capped = true;
        }
        let joint = (joint_p / a).min(phi / (n - 1.0));
        let brick = (2.0 * phi - (n - 1.0) * joint) / n;
        let mut edges = Vec::new();
        let mut i = 1.0;
        while i < n {
            let t = -phi + i * brick + (i - 1.0) * joint;
            edges.push([t, t + joint]);
            i += 1.0;
        }
        rings.push(RingLayout { a, b, n, joint, brick, edges, capped });
        k += 1.0;
    }
    ArchLayout { s, h, ri, zc, phi, rings }
}

/// Every grid line round the arc, from -phi to phi (`angleGrid`).
pub fn angle_grid(l: &ArchLayout) -> Vec<f64> {
    let phi = l.phi;
    let mut raw = vec![-phi, 0.0, phi];
    for q in &l.rings {
        let mut t = -phi;
        let mut i = 0.0;
        while i < q.n {
            let m = FACETS.max((q.brick / facet_max()).ceil());
            let mut f = 0.0;
            while f <= m {
                raw.push(t + (q.brick * f) / m);
                f += 1.0;
            }
            t += q.brick + q.joint;
            i += 1.0;
        }
    }
    raw.sort_by(|x, y| x.partial_cmp(y).unwrap_or(std::cmp::Ordering::Equal));
    let mut out = vec![-phi];
    for t in raw {
        let last = out.last().copied().unwrap_or(-phi);
        if t - last > MERGE && phi - t > MERGE {
            out.push(t);
        }
    }
    out.push(phi);
    out
}

/// The jamb courses under the springing: heights from 0 to legs, and which steps are bed joints (`courses`).
pub fn arch_courses(p: &Sizes) -> (Vec<f64>, Vec<bool>) {
    let legs = g(p, "legs");
    if !(legs > 1e-9) {
        return (vec![], vec![]);
    }
    let n = 1f64.max(BRICK_MAX.min(crate::js::round(legs / (g(p, "brickt") + g(p, "joint")))));
    let pitch = legs / n;
    let j = g(p, "joint").min(pitch / 2.0);
    let mut z = vec![0.0];
    let mut joint = Vec::new();
    let mut c = 0.0;
    while c < n {
        z.push((c + 1.0) * pitch - j);
        joint.push(false);
        z.push(if c + 1.0 == n { legs } else { (c + 1.0) * pitch });
        joint.push(true);
        c += 1.0;
    }
    (z, joint)
}

#[derive(Clone, Copy)]
struct Step {
    jamb: bool,
    joint: bool,
    t: f64,
}

fn arch_piece(p: &Sizes) -> Surface {
    let l = arch_layout(p);
    let (zc, phi) = (l.zc, l.phi);
    let mut radii = Vec::new();
    for q in &l.rings {
        radii.push(q.a);
        radii.push(q.b);
    }
    let nr = radii.len();
    let (sin_p, cos_p) = (phi.jsin(), 0f64.max(phi.jcos()));
    let mut stations: Vec<Vec<[f64; 2]>> = Vec::new();
    let mut step: Vec<Step> = Vec::new();
    let (jz, jj) = arch_courses(p);
    let nostep = Step { jamb: false, joint: false, t: 0.0 };
    let flat = |z: f64, side: f64| -> Vec<[f64; 2]> { radii.iter().map(|r| [side * r * sin_p, z]).collect() };
    let radial = |t: f64| -> Vec<[f64; 2]> { radii.iter().map(|r| [r * t.jsin(), zc + r * t.jcos()]).collect() };
    let angles = angle_grid(&l);
    let legs = g(p, "legs");
    let push = |pts: Vec<[f64; 2]>, kind: Step, stations: &mut Vec<Vec<[f64; 2]>>, step: &mut Vec<Step>| {
        if !stations.is_empty() {
            step.push(kind);
        }
        stations.push(pts);
    };
    if !jz.is_empty() {
        for (i, z) in jz.iter().enumerate() {
            let k = if i > 0 { Step { jamb: true, joint: jj[i - 1], t: 0.0 } } else { nostep };
            push(flat(*z, -1.0), k, &mut stations, &mut step);
        }
        if cos_p > 1e-9 {
            push(radial(-phi), Step { jamb: true, joint: false, t: 0.0 }, &mut stations, &mut step);
        } else if let Some(last) = stations.last_mut() {
            *last = radial(-phi);
        }
    } else {
        push(radial(-phi), nostep, &mut stations, &mut step);
    }
    for i in 1..angles.len() {
        push(radial(angles[i]), Step { jamb: false, joint: false, t: (angles[i - 1] + angles[i]) / 2.0 }, &mut stations, &mut step);
    }
    if !jz.is_empty() {
        if cos_p > 1e-9 {
            push(flat(legs, 1.0), Step { jamb: true, joint: false, t: 0.0 }, &mut stations, &mut step);
        } else if let Some(last) = stations.last_mut() {
            *last = flat(legs, 1.0);
        }
        let mut i = jz.len() as isize - 2;
        while i >= 0 {
            push(flat(jz[i as usize], 1.0), Step { jamb: true, joint: jj[i as usize], t: 0.0 }, &mut stations, &mut step);
            i -= 1;
        }
    }
    let d = g(p, "depth") / 2.0;
    let rake = g(p, "rake").min(g(p, "depth") / 3.0);
    let ys = [-d, -d + rake, d - rake, d];
    let ns = step.len();
    let nc = nr - 1;
    let mut brick = Vec::with_capacity(ns * nc);
    for q in &step {
        for j in 0..nc {
            let b = if j % 2 == 1 {
                false
            } else if q.jamb {
                !q.joint
            } else {
                !l.rings.get(j / 2).is_some_and(|r| r.edges.iter().any(|e| q.t > e[0] && q.t < e[1]))
            };
            brick.push(b);
        }
    }
    let full = |i: isize, j: isize, k: isize| -> bool {
        i >= 0 && (i as usize) < ns && j >= 0 && (j as usize) < nc && (0..3).contains(&k) && (k == 1 || brick[i as usize * nc + j as usize])
    };
    let mut pts: Vec<[f64; 3]> = Vec::new();
    let mut ids: HashMap<(i64, i64, i64), usize> = HashMap::new();
    let mut faces: Vec<Vec<usize>> = Vec::new();
    let mut id = |i: usize, j: usize, k: usize, pts: &mut Vec<[f64; 3]>| -> usize {
        let [x, z] = stations[i][j];
        let y = ys[k];
        let key = (crate::js::round(x * 1e9) as i64, k as i64, crate::js::round(z * 1e9) as i64);
        if let Some(v) = ids.get(&key) {
            return *v;
        }
        let v = pts.len();
        ids.insert(key, v);
        pts.push([x, y, z]);
        v
    };
    let face = |list: [usize; 4], faces: &mut Vec<Vec<usize>>| {
        let mut f: Vec<usize> = Vec::new();
        for (n, v) in list.iter().enumerate() {
            if *v != list[(n + 1) % list.len()] {
                f.push(*v);
            }
        }
        if f.len() >= 3 {
            f.reverse();
            faces.push(f);
        }
    };
    for i in 0..ns {
        for j in 0..nc {
            for k in 0..3usize {
                let (ii, jj2, kk) = (i as isize, j as isize, k as isize);
                if !full(ii, jj2, kk) {
                    continue;
                }
                let mut v = |di: usize, dj: usize, dk: usize, pts: &mut Vec<[f64; 3]>| id(i + di, j + dj, k + dk, pts);
                if !full(ii - 1, jj2, kk) {
                    let q = [v(0, 0, 0, &mut pts), v(0, 0, 1, &mut pts), v(0, 1, 1, &mut pts), v(0, 1, 0, &mut pts)];
                    face(q, &mut faces);
                }
                if !full(ii + 1, jj2, kk) {
                    let q = [v(1, 0, 0, &mut pts), v(1, 1, 0, &mut pts), v(1, 1, 1, &mut pts), v(1, 0, 1, &mut pts)];
                    face(q, &mut faces);
                }
                if !full(ii, jj2 - 1, kk) {
                    let q = [v(0, 0, 0, &mut pts), v(1, 0, 0, &mut pts), v(1, 0, 1, &mut pts), v(0, 0, 1, &mut pts)];
                    face(q, &mut faces);
                }
                if !full(ii, jj2 + 1, kk) {
                    let q = [v(0, 1, 0, &mut pts), v(0, 1, 1, &mut pts), v(1, 1, 1, &mut pts), v(1, 1, 0, &mut pts)];
                    face(q, &mut faces);
                }
                if !full(ii, jj2, kk - 1) {
                    let q = [v(0, 0, 0, &mut pts), v(0, 1, 0, &mut pts), v(1, 1, 0, &mut pts), v(1, 0, 0, &mut pts)];
                    face(q, &mut faces);
                }
                if !full(ii, jj2, kk + 1) {
                    let q = [v(0, 0, 1, &mut pts), v(1, 0, 1, &mut pts), v(1, 1, 1, &mut pts), v(0, 1, 1, &mut pts)];
                    face(q, &mut faces);
                }
            }
        }
    }
    Surface { pts, faces }
}

/// The solid that fills the opening: jambs to the ground and the arc, a little deeper than the wall (`openingPiece`).
fn opening_piece(p: &Sizes) -> Surface {
    let l = arch_layout(p);
    let (s, ri, zc) = (l.s, l.ri, l.zc);
    let mut lp: Vec<[f64; 2]> = vec![[-s, 0.0], [s, 0.0]];
    let add = |lp: &mut Vec<[f64; 2]>, x: f64, z: f64| {
        let q = lp[lp.len() - 1];
        if (q[0] - x).hypot(q[1] - z) > 1e-9 && (lp[0][0] - x).hypot(lp[0][1] - z) > 1e-9 {
            lp.push([x, z]);
        }
    };
    let legs = g(p, "legs");
    add(&mut lp, s, legs);
    let angles = angle_grid(&l);
    for i in (0..angles.len()).rev() {
        add(&mut lp, ri * angles[i].jsin(), zc + ri * angles[i].jcos());
    }
    add(&mut lp, -s, legs);
    let n = lp.len();
    let d = g(p, "depth") / 2.0 + OVER;
    let mut pts: Vec<[f64; 3]> = lp.iter().map(|q| [q[0], -d, q[1]]).collect();
    pts.extend(lp.iter().map(|q| [q[0], d, q[1]]));
    let mut faces: Vec<Vec<usize>> = vec![(0..n).collect(), (0..n).map(|i| 2 * n - 1 - i).collect()];
    for i in 0..n {
        let j = (i + 1) % n;
        faces.push(vec![i, n + i, n + j, j]);
    }
    Surface { pts, faces }
}

/// `brickArchSolid`.
pub fn brick_arch_solid(p: &Sizes) -> Surface {
    if g(p, "piece") == 1.0 { opening_piece(p) } else { arch_piece(p) }
}

/// A ring of the arch plan.
#[derive(Clone, Debug, PartialEq)]
pub struct PlanRing {
    pub bricks: f64,
    pub t_foot: f64,
    pub t_apex: f64,
}
/// `archPlan` result.
#[derive(Clone, Debug, PartialEq)]
pub struct ArchPlan {
    pub rings: Vec<PlanRing>,
    pub radius: f64,
    pub rise_len: f64,
    pub total: f64,
    pub capped: bool,
    pub uneven: Vec<f64>,
}

/// What the arch comes out with (`archPlan`); `p` is already clamped.
pub fn arch_plan(p: &Sizes) -> ArchPlan {
    let l = arch_layout(p);
    let rings: Vec<PlanRing> = l.rings.iter().map(|q| PlanRing { bricks: q.n, t_foot: q.a * q.brick, t_apex: q.b * q.brick }).collect();
    let bt = g(p, "brickt");
    let uneven = rings
        .iter()
        .enumerate()
        .filter(|(_, q)| q.t_foot < THIN * bt || q.t_apex > THICK * bt)
        .map(|(i, _)| (i + 1) as f64)
        .collect();
    ArchPlan {
        total: rings.iter().map(|q| q.bricks).sum(),
        capped: l.rings.iter().any(|q| q.capped),
        radius: l.ri,
        rise_len: l.h,
        rings,
        uneven,
    }
}

// ---- the brick capping ----

/// Across the wall: pieces of `size` with joints, from one face to the other (`across`).
pub fn across(total: f64, size: f64, joint: f64) -> Vec<[f64; 2]> {
    let mut out = Vec::new();
    let mut a = 0.0;
    while a < total - SLIVER {
        let mut b = (a + size).min(total);
        if total - b < 2.0 * joint {
            b = total;
        }
        out.push([a, b]);
        a = b + joint;
    }
    out
}

/// Along the wall: the bricks `[x0, x1]`, whole and cut counts (`along`).
#[derive(Clone, Debug, PartialEq)]
pub struct Along {
    pub at: Vec<[f64; 2]>,
    pub whole: f64,
    pub cut: f64,
}
pub fn along(length: f64, size: f64, joint: f64, shift: f64) -> Along {
    let pitch = size + joint;
    let mut at = Vec::new();
    let (mut whole, mut cut) = (0.0, 0.0);
    let mut s = shift % pitch;
    if pitch - s < SLIVER {
        s = 0.0;
    }
    let mut k = -1.0;
    while s + k * pitch < length - SLIVER {
        let a = s + k * pitch;
        let (x0, x1) = (0f64.max(a), length.min(a + size));
        k += 1.0;
        if x1 - x0 < joint - SLIVER {
            continue;
        }
        at.push([x0, x1]);
        if x1 - x0 < size - SLIVER {
            cut += 1.0;
        } else {
            whole += 1.0;
        }
    }
    Along { at, whole, cut }
}

/// One course of a capping layout.
#[derive(Clone, Debug, PartialEq)]
pub struct CapCourse {
    pub z: f64,
    pub along: Along,
}
/// The on-edge course.
#[derive(Clone, Debug, PartialEq)]
pub struct CapTop {
    pub z: f64,
    pub across: Vec<[f64; 2]>,
    pub along: Along,
}
/// `capLayout` result.
#[derive(Clone, Debug, PartialEq)]
pub struct CapLayout {
    pub length: f64,
    pub limited: bool,
    pub rows: Vec<[f64; 2]>,
    pub courses: Vec<CapCourse>,
    pub top: Option<CapTop>,
    pub height: f64,
    pub rake: f64,
}

pub fn cap_layout(p: &Sizes) -> CapLayout {
    let edge = g(p, "edge") != 0.0 || g(p, "courses") == 0.0;
    let (wall, brickw, brickh, brickl, joint) = (g(p, "wall"), g(p, "brickw"), g(p, "brickh"), g(p, "brickl"), g(p, "joint"));
    let rows = across(wall, brickw, joint);
    let pitch = brickl + joint;
    let mut length = g(p, "length");
    let ncourses = g(p, "courses");
    if edge {
        length = length.min(CAP_EDGE_MAX * (brickh + joint) - joint);
    }
    if ncourses != 0.0 {
        length = length.min(1f64.max((CAP_STRETCH_MAX / (rows.len() as f64 * ncourses)).floor() - 1.0) * pitch);
    }
    let mut courses = Vec::new();
    let mut i = 0.0;
    while i < ncourses {
        courses.push(CapCourse { z: i * (brickh + joint), along: along(length, brickl, joint, g(p, "bond") * pitch * i) });
        i += 1.0;
    }
    let top = if edge {
        Some(CapTop { z: ncourses * (brickh + joint), across: across(wall, brickl, joint), along: along(length, brickh, joint, 0.0) })
    } else {
        None
    };
    let height = match &top {
        Some(t) => t.z + brickw,
        None => ncourses * (brickh + joint) - joint,
    };
    CapLayout {
        length,
        limited: length < g(p, "length"),
        rows,
        courses,
        top,
        height,
        rake: g(p, "rake").min(wall / 3.0).min(brickh / 2.0).min(brickw / 2.0),
    }
}

/// The boxes before joining, corner at 0, 0, 0: the mortar core first (`brickCapBoxes`).
pub fn brick_cap_boxes(p: &Sizes) -> Vec<Box6> {
    let l = cap_layout(p);
    let wall = g(p, "wall");
    let mut out: Vec<Box6> = vec![[0.0, l.length, l.rake, wall - l.rake, 0.0, l.height - l.rake]];
    let brickh = g(p, "brickh");
    for c in &l.courses {
        for [y0, y1] in &l.rows {
            for [x0, x1] in &c.along.at {
                out.push([*x0, *x1, *y0, *y1, c.z, c.z + brickh]);
            }
        }
    }
    if let Some(t) = &l.top {
        for [y0, y1] in &t.across {
            for [x0, x1] in &t.along.at {
                out.push([*x0, *x1, *y0, *y1, t.z, l.height]);
            }
        }
    }
    out
}

/// `brickCapSolid`.
pub fn brick_cap_solid(p: &Sizes) -> Surface {
    let s = union_boxes(&brick_cap_boxes(p));
    let length = cap_layout(p).length;
    let wall = g(p, "wall");
    Surface { pts: s.pts.iter().map(|q| [q[0] - length / 2.0, q[1] - wall / 2.0, q[2]]).collect(), faces: s.faces }
}

/// `brickCapPlan` result.
#[derive(Clone, Debug, PartialEq)]
pub struct CapPlan {
    pub courses: Vec<(f64, f64)>,
    pub edge: (f64, f64),
    pub height: f64,
    pub length: f64,
    pub limited: bool,
    pub total: f64,
}

pub fn brick_cap_plan(p: &Sizes) -> CapPlan {
    let l = cap_layout(p);
    let rows = l.rows.len() as f64;
    let total = l.courses.iter().map(|c| c.along.at.len() as f64 * rows).sum::<f64>()
        + l.top.as_ref().map_or(0.0, |t| t.along.at.len() as f64 * t.across.len() as f64);
    CapPlan {
        courses: l.courses.iter().map(|c| (c.along.whole, c.along.cut)).collect(),
        edge: l.top.as_ref().map_or((0.0, 0.0), |t| (t.along.whole, t.along.cut)),
        height: l.height,
        length: l.length,
        limited: l.limited,
        total,
    }
}

/// `capTop` of shapes-shelf.js: the top of the capping (its height).
pub fn cap_top(p: &Sizes) -> f64 {
    cap_layout(p).height
}
