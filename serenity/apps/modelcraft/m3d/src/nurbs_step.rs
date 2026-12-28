//! nurbs/step.js — cc-nurbs: STEP for exactly what the surface kernel makes. Ported from
//! `modelcraft-v0.17.0/app/nurbs/step.js` (shipped unchanged by ModelCraft and PartCraft).
//!
//! `shell_of` is the topology of a solid's faces for a closed shell: every face's bounds followed on the surface, oriented
//! counter-clockwise about the outward normal (`nurbs_solid::sew` says which way out is), cut into edges where the face on the
//! other side changes, each edge found once on each of its two faces and made ONE edge curve shared by both, between shared
//! vertices. `nurbs_solid::derive_topology` uses it to give a solid its exact topology (`nurbs_brep::from_shell`).

use std::collections::{HashMap, HashSet};

use crate::nurbs_brep::{Item, OrientedEdge, Shell, ShellEdge, ShellFace};
use crate::nurbs_solid::{self as so, SewFace, SewOpts};
use crate::nurbs_surface::{self as s};
use crate::nurbs_trim as t;

type P3 = [f64; 3];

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
fn dist(a: P3, b: P3) -> f64 {
    let d = sub(a, b);
    (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
}
fn lerp(a: P3, b: P3, t: f64) -> P3 {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

/// What a shell found by [`shell_of`] counts.
#[derive(Clone, Debug, PartialEq)]
pub struct ShellStats {
    pub faces: usize,
    pub edges: usize,
    pub vertices: usize,
    pub loops: usize,
    pub euler: i64,
}

/// The shell and its counts.
#[derive(Clone, Debug)]
pub struct ShellOut {
    pub shell: Shell,
    pub stats: ShellStats,
}

struct Lp {
    f: usize,
    k: usize,
    p: Vec<P3>,
}

#[derive(Clone, Copy)]
struct Partner {
    lj: usize,
    j: usize,
}

#[derive(Clone, Copy)]
struct Run {
    li: usize,
    from: usize,
    count: usize,
    closed: bool,
}

fn seg_dist(p: P3, a: P3, b: P3) -> f64 {
    let d = sub(b, a);
    let l2 = dot(d, d);
    let t = if l2 > 0.0 { f64::min(1.0, f64::max(0.0, dot(sub(p, a), d) / l2)) } else { 0.0 };
    dist(p, add(a, mul(d, t)))
}

fn floor_key(q: P3, h: f64) -> (i64, i64, i64) {
    (f64::floor(q[0] / h) as i64, f64::floor(q[1] / h) as i64, f64::floor(q[2] / h) as i64)
}

/// `shellOf(items, { tol })`: `Err(why)` where the JS returns `{ fail: why }` (or throws a coded error: the code).
pub fn shell_of(items: &[Item], tol: f64) -> Result<ShellOut, String> {
    let faces_in: Vec<SewFace> = items.iter().enumerate().map(|(k, it)| SewFace { item: it.clone(), id: format!("f{k}"), open_at: None }).collect();
    let sw = so::sew(&faces_in, &SewOpts { tol, ..Default::default() }).map_err(|e| e.code.to_string())?;
    if !sw.closed {
        return Err("open".to_string());
    }
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for i in (0..sw.positions.len()).step_by(3) {
        for k in 0..3 {
            lo[k] = f64::min(lo[k], sw.positions[i + k]);
            hi[k] = f64::max(hi[k], sw.positions[i + k]);
        }
    }
    let size = f64::max(1e-9, dist(lo, hi));
    let g_tol = f64::max(2.0 * tol, 1e-6 * size);
    let cap = size / 64.0;
    let vtx = |v: usize| -> P3 { [sw.positions[v * 3], sw.positions[v * 3 + 1], sw.positions[v * 3 + 2]] };
    // which way each face's Su x Sv points: out (sense true) or in
    let sense: Vec<bool> = items
        .iter()
        .enumerate()
        .map(|(f, it)| {
            let mut acc = 0.0;
            for tr in 0..sw.triangles {
                if sw.tri_face[tr] as usize != f {
                    continue;
                }
                let p: Vec<P3> = (0..3).map(|j| vtx(sw.tris[tr * 3 + j] as usize)).collect();
                let g = cross(sub(p[1], p[0]), sub(p[2], p[0]));
                let cu = &sw.corner_uv;
                let u = (cu[tr * 6] + cu[tr * 6 + 2] + cu[tr * 6 + 4]) / 3.0;
                let v = (cu[tr * 6 + 1] + cu[tr * 6 + 3] + cu[tr * 6 + 5]) / 3.0;
                acc += dot(g, s::normal(&it.surface, u, v));
            }
            acc >= 0.0
        })
        .collect();
    let mut loops: Vec<Lp> = Vec::new();
    // the corners of the untrimmed faces
    let mut corners: Vec<P3> = Vec::new();
    for it in items {
        if it.trim.as_ref().is_some_and(|tr| tr.outer.is_some()) {
            continue;
        }
        let (ua, ub) = s::domain_u(&it.surface);
        let (va, vb) = s::domain_v(&it.surface);
        for u in [ua, ub] {
            for v in [va, vb] {
                corners.push(s::point(&it.surface, u, v));
            }
        }
    }
    let on_seg = |sf: &s::Surface, a: [f64; 2], b: [f64; 2], pa: P3, pb: P3| -> Vec<f64> {
        let d = sub(pb, pa);
        let l2 = dot(d, d);
        let mut at = Vec::new();
        if !(l2 > 0.0) {
            return at;
        }
        for c in &corners {
            let tt = dot(sub(*c, pa), d) / l2;
            if tt > 1e-6 && tt < 1.0 - 1e-6 && dist(*c, s::point(sf, a[0] + (b[0] - a[0]) * tt, a[1] + (b[1] - a[1]) * tt)) <= f64::max(1e-6 * size, 1e-4) {
                at.push(tt);
            }
        }
        at
    };
    for (f, it) in items.iter().enumerate() {
        let sf = &it.surface;
        let (ua, ub) = s::domain_u(sf);
        let (va, vb) = s::domain_v(sf);
        let mut l0: Vec<Vec<[f64; 2]>> = vec![match it.trim.as_ref().and_then(|tr| tr.outer.clone()) {
            Some(o) => o,
            None => vec![[ua, va], [ub, va], [ub, vb], [ua, vb]],
        }];
        if let Some(tr) = &it.trim {
            l0.extend(tr.holes.iter().cloned());
        }
        for (k, l) in l0.iter().enumerate() {
            let lo_: Vec<[f64; 2]> = if sense[f] { l.clone() } else { l.iter().rev().cloned().collect() };
            let mut dense: Vec<[f64; 2]> = Vec::new();
            for i in 0..lo_.len() {
                let a = lo_[i];
                let b = lo_[(i + 1) % lo_.len()];
                let pa = s::point(sf, a[0], a[1]);
                let pb = s::point(sf, b[0], b[1]);
                let n = f64::min(4096.0, f64::max(1.0, f64::ceil(dist(pa, pb) / cap))) as usize;
                let mut ts: Vec<f64> = (0..n).map(|j| j as f64 / n as f64).collect();
                let extra: Vec<f64> = on_seg(sf, a, b, pa, pb).into_iter().filter(|t| !ts.iter().any(|x| (x - t).abs() < 1e-6)).collect();
                if !extra.is_empty() {
                    ts.extend(extra);
                    ts.sort_by(|x, y| x.partial_cmp(y).unwrap_or(std::cmp::Ordering::Equal));
                }
                for tt in ts {
                    dense.push([a[0] + (b[0] - a[0]) * tt, a[1] + (b[1] - a[1]) * tt]);
                }
            }
            let on = t::on_surface(sf, &dense, f64::min(1e-3, tol / 20.0), 512);
            let mut p: Vec<P3> = Vec::new();
            for q in &on {
                if p.is_empty() || dist(p[p.len() - 1], q.p) > 1e-9 * size {
                    p.push(q.p);
                }
            }
            while p.len() > 1 && dist(p[0], p[p.len() - 1]) <= 1e-9 * size {
                p.pop();
            }
            if p.len() >= 2 {
                loops.push(Lp { f, k, p });
            }
        }
    }
    // every step's middle: the nearest step of another bound
    let h = f64::max(cap, g_tol);
    let mut grid: HashMap<(i64, i64, i64), Vec<(usize, usize)>> = HashMap::new();
    for (li, lp) in loops.iter().enumerate() {
        for (i, a) in lp.p.iter().enumerate() {
            let b = lp.p[(i + 1) % lp.p.len()];
            let n = (f64::ceil(dist(*a, b) / h) + 1.0) as usize;
            let mut seen: HashSet<(i64, i64, i64)> = HashSet::new();
            for j in 0..=n {
                let q = lerp(*a, b, j as f64 / n as f64);
                let c = floor_key(q, h);
                for dx in -1..=1 {
                    for dy in -1..=1 {
                        for dz in -1..=1 {
                            let key = (c.0 + dx, c.1 + dy, c.2 + dz);
                            if !seen.insert(key) {
                                continue;
                            }
                            grid.entry(key).or_default().push((li, i));
                        }
                    }
                }
            }
        }
    }
    let mut partner: Vec<Vec<Option<(Partner, f64)>>> = Vec::new();
    for (li, lp) in loops.iter().enumerate() {
        let mut row = Vec::with_capacity(lp.p.len());
        for (i, a) in lp.p.iter().enumerate() {
            let b = lp.p[(i + 1) % lp.p.len()];
            let m = lerp(*a, b, 0.5);
            let c = floor_key(m, h);
            let mut best: Option<(Partner, f64)> = None;
            let dir = sub(b, *a);
            if let Some(list) = grid.get(&c) {
                for &(lj, j) in list {
                    if lj == li && j == i {
                        continue;
                    }
                    let q = &loops[lj].p;
                    let qa = q[j];
                    let qb = q[(j + 1) % q.len()];
                    if dot(dir, sub(qb, qa)) >= 0.0 {
                        continue;
                    }
                    let d = seg_dist(m, qa, qb);
                    if d <= g_tol && best.is_none_or(|(_, bd)| d < bd) {
                        best = Some((Partner { lj, j }, d));
                    }
                }
            }
            row.push(best);
        }
        partner.push(row);
    }
    if partner.iter().any(|l| l.iter().any(|x| x.is_none())) {
        return Err("unpaired".to_string());
    }
    let part = |li: usize, i: usize| -> Partner { partner[li][i].map(|x| x.0).unwrap_or(Partner { lj: 0, j: 0 }) };
    let touch = |a: Partner, b: Partner, reach: f64| -> bool {
        if a.lj != b.lj {
            return false;
        }
        if a.j == b.j {
            return true;
        }
        let q = &loops[a.lj].p;
        let n = q.len();
        let (a0, a1, b0, b1) = (q[a.j], q[(a.j + 1) % n], q[b.j], q[(b.j + 1) % n]);
        f64::min(f64::min(seg_dist(a0, b0, b1), seg_dist(a1, b0, b1)), f64::min(seg_dist(b0, a0, a1), seg_dist(b1, a0, a1))) <= reach + g_tol
    };
    let mut runs: Vec<Run> = Vec::new();
    let mut run_of: Vec<Vec<i64>> = loops.iter().map(|lp| vec![-1; lp.p.len()]).collect();
    for (li, lp) in loops.iter().enumerate() {
        let n = lp.p.len();
        let step = |i: usize| dist(lp.p[i], lp.p[(i + 1) % n]);
        let brk = |i: usize| -> bool {
            let a = part(li, (i + n - 1) % n);
            let b = part(li, i);
            !touch(a, b, step((i + n - 1) % n) + step(i)) || (a.lj == li && a.j == i)
        };
        let start = (0..n).find(|&i| brk(i));
        let Some(start) = start else {
            runs.push(Run { li, from: 0, count: n, closed: true });
            let id = runs.len() as i64 - 1;
            for x in run_of[li].iter_mut() {
                *x = id;
            }
            continue;
        };
        let mut cur: Option<usize> = None;
        for k in 0..n {
            let i = (start + k) % n;
            if k == 0 || brk(i) {
                runs.push(Run { li, from: i, count: 0, closed: false });
                cur = Some(runs.len() - 1);
            }
            if let Some(c) = cur {
                runs[c].count += 1;
                run_of[li][i] = c as i64;
            }
        }
    }
    let run_pts = |r: &Run| -> Vec<P3> {
        let lp = &loops[r.li];
        let n = lp.p.len();
        let mut out = Vec::new();
        for k in 0..=r.count {
            if r.closed && k == r.count {
                break;
            }
            out.push(lp.p[(r.from + k) % n]);
        }
        out
    };
    // pairs: the partner run of a run's middle step must name this run back
    let mut mate: Vec<i64> = Vec::with_capacity(runs.len());
    for (ri, r) in runs.iter().enumerate() {
        let mid = (r.from + r.count / 2) % loops[r.li].p.len();
        let p = part(r.li, mid);
        let rj = run_of[p.lj][p.j];
        if rj < 0 {
            mate.push(-1);
            continue;
        }
        let r2 = runs[rj as usize];
        let mid2 = (r2.from + r2.count / 2) % loops[r2.li].p.len();
        let p2 = part(r2.li, mid2);
        mate.push(if run_of[p2.lj][p2.j] == ri as i64 && rj != ri as i64 { rj } else { -1 });
    }
    if mate.iter().any(|m| *m < 0) {
        return Err("unmatched".to_string());
    }
    // vertices: run ends, one per point (within the sewing gap)
    let mut verts: Vec<P3> = Vec::new();
    let v_of = |p: P3, verts: &mut Vec<P3>| -> usize {
        match verts.iter().position(|q| dist(*q, p) <= g_tol) {
            Some(i) => i,
            None => {
                verts.push(p);
                verts.len() - 1
            }
        }
    };
    let mut ends: Vec<(usize, usize)> = Vec::with_capacity(runs.len());
    for r in &runs {
        let pts = run_pts(r);
        let a = v_of(pts[0], &mut verts);
        if r.closed {
            ends.push((a, a));
        } else {
            let lp = &loops[r.li];
            let b = v_of(lp.p[(r.from + r.count) % lp.p.len()], &mut verts);
            ends.push((a, b));
        }
    }
    let mut edges: Vec<ShellEdge> = Vec::new();
    let mut used: Vec<Option<Vec<OrientedEdge>>> = vec![None; runs.len()];
    for ri in 0..runs.len() {
        if used[ri].is_some() {
            continue;
        }
        let rj = mate[ri] as usize;
        let (a_run, b_run) = (runs[ri], runs[rj]);
        let mut pick: i64 = -1;
        if a_run.closed != b_run.closed {
            let (op, cl) = if a_run.closed { (rj, ri) } else { (ri, rj) };
            if ends[op].0 != ends[op].1 {
                return Err("closed_mismatch".to_string());
            }
            ends[cl] = (ends[op].0, ends[op].0);
            runs[cl].closed = false;
            pick = op as i64;
        } else if !a_run.closed && !(ends[ri].0 == ends[rj].1 && ends[ri].1 == ends[rj].0) {
            return Err("orientation".to_string());
        }
        if pick < 0 {
            let off = |r: &Run, other: &Run| -> f64 {
                let sf = &items[loops[other.li].f].surface;
                let mut m = 0.0f64;
                let mut uv0: Option<(f64, f64)> = None;
                for p in run_pts(r) {
                    let q = s::closest_point(sf, p, uv0);
                    uv0 = Some((q.0, q.1));
                    m = f64::max(m, q.3);
                }
                m
            };
            pick = if off(&a_run, &b_run) <= off(&b_run, &a_run) { ri as i64 } else { rj as i64 };
        }
        let pick = pick as usize;
        let other = if pick == ri { rj } else { ri };
        let r = runs[pick];
        let mut pts = run_pts(&r);
        if !r.closed {
            let lp = &loops[r.li];
            pts.push(lp.p[(r.from + r.count) % lp.p.len()]);
        } else {
            pts.push(pts[0]);
        }
        edges.push(ShellEdge { pts, v0: ends[pick].0, v1: if r.closed { ends[pick].0 } else { ends[pick].1 } });
        used[pick] = Some(vec![OrientedEdge { e: edges.len() - 1, fwd: true }]);
        used[other] = Some(vec![OrientedEdge { e: edges.len() - 1, fwd: false }]);
    }
    // a closed edge (one vertex, a whole circle) is cut in two at its middle point
    let mut split: HashMap<usize, usize> = HashMap::new();
    let snapshot = edges.clone();
    for (ei, e) in snapshot.iter().enumerate() {
        if e.v0 != e.v1 || e.pts.len() < 3 {
            continue;
        }
        let mid = (e.pts.len() - 1) / 2;
        verts.push(e.pts[mid]);
        let vm = verts.len() - 1;
        let second = ShellEdge { pts: e.pts[mid..].to_vec(), v0: vm, v1: e.v1 };
        edges[ei] = ShellEdge { pts: e.pts[..=mid].to_vec(), v0: e.v0, v1: vm };
        edges.push(second);
        split.insert(ei, edges.len() - 1);
    }
    for u in used.iter_mut() {
        let Some(list) = u.as_mut() else { continue };
        if list.len() != 1 {
            continue;
        }
        let one = list[0];
        let Some(&e2) = split.get(&one.e) else { continue };
        *list = if one.fwd { vec![OrientedEdge { e: one.e, fwd: true }, OrientedEdge { e: e2, fwd: true }] } else { vec![OrientedEdge { e: e2, fwd: false }, OrientedEdge { e: one.e, fwd: false }] };
    }
    // only the vertices an edge uses
    let mut keep: Vec<usize> = edges.iter().flat_map(|e| [e.v0, e.v1]).collect::<HashSet<_>>().into_iter().collect();
    keep.sort_unstable();
    let remap: HashMap<usize, usize> = keep.iter().enumerate().map(|(i, v)| (*v, i)).collect();
    for e in edges.iter_mut() {
        e.v0 = remap.get(&e.v0).copied().unwrap_or(0);
        e.v1 = remap.get(&e.v1).copied().unwrap_or(0);
    }
    let verts_used: Vec<P3> = keep.iter().map(|v| verts[*v]).collect();
    let mut face_loops: Vec<Vec<Option<Vec<OrientedEdge>>>> = vec![Vec::new(); items.len()];
    for (li, lp) in loops.iter().enumerate() {
        let mut l: Vec<OrientedEdge> = Vec::new();
        for (ri, r) in runs.iter().enumerate() {
            if r.li == li {
                if let Some(u) = &used[ri] {
                    l.extend(u.iter().copied());
                }
            }
        }
        let fl = &mut face_loops[lp.f];
        while fl.len() <= lp.k {
            fl.push(None);
        }
        fl[lp.k] = Some(l);
    }
    // check: every edge used exactly twice, once each way
    let mut cnt = vec![[0usize; 2]; edges.len()];
    let faces: Vec<ShellFace> = items
        .iter()
        .enumerate()
        .map(|(f, it)| ShellFace { item: it.clone(), loops: face_loops[f].iter().flatten().cloned().collect(), sense: sense[f] })
        .collect();
    for f in &faces {
        for l in &f.loops {
            for oe in l {
                cnt[oe.e][if oe.fwd { 0 } else { 1 }] += 1;
            }
        }
    }
    if cnt.iter().any(|[a, b]| *a != 1 || *b != 1) {
        return Err("uses".to_string());
    }
    let n_loops: usize = faces.iter().map(|f| f.loops.len()).sum();
    let stats = ShellStats {
        faces: faces.len(),
        edges: edges.len(),
        vertices: verts_used.len(),
        loops: n_loops,
        euler: verts_used.len() as i64 - edges.len() as i64 + faces.len() as i64 - (n_loops as i64 - faces.len() as i64),
    };
    Ok(ShellOut { shell: Shell { faces, edges, verts: verts_used }, stats })
}
