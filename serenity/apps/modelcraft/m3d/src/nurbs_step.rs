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
    let faces_in: Vec<SewFace> =
        items.iter().enumerate().map(|(k, it)| SewFace { item: it.clone(), id: format!("f{k}"), open_at: None }).collect();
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
            if tt > 1e-6
                && tt < 1.0 - 1e-6
                && dist(*c, s::point(sf, a[0] + (b[0] - a[0]) * tt, a[1] + (b[1] - a[1]) * tt)) <= f64::max(1e-6 * size, 1e-4)
            {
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
        f64::min(f64::min(seg_dist(a0, b0, b1), seg_dist(a1, b0, b1)), f64::min(seg_dist(b0, a0, a1), seg_dist(b1, a0, a1)))
            <= reach + g_tol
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
        *list = if one.fwd {
            vec![OrientedEdge { e: one.e, fwd: true }, OrientedEdge { e: e2, fwd: true }]
        } else {
            vec![OrientedEdge { e: e2, fwd: false }, OrientedEdge { e: one.e, fwd: false }]
        };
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

// ------------------------------------------------------------------------------------------------ writing

use crate::js;
use crate::nurbs_analytic::{self as an, ACurve, Refuse, SurfKind};
use crate::nurbs_basis as ba;
use crate::nurbs_brep::{self as br, Brep, Rec};
use crate::nurbs_curve::{self as cu, Curve};
use crate::nurbs_doc::{self as dc, Doc};
use crate::nurbs_trim::Fail;

/// Largest file `readStep` takes.
pub const MAX_BYTES: usize = 200 * 1024 * 1024;
/// Largest number of entities `readStep` takes.
pub const MAX_ENTITIES: usize = 4_000_000;
/// How a void's shell is used in a BREP_WITH_VOIDS: its faces are written with their normals pointing out of the material.
pub const VOID_SENSE: &str = ".T.";

/// `real(x)`: a number as STEP writes it (`1.`, `2.5E-07`); `nurbs.err.step_number` when it is not finite.
pub fn real(x: f64) -> Result<String, Fail> {
    if !x.is_finite() {
        return Err(Fail::new("nurbs.err.step_number"));
    }
    let x = if x == 0.0 { 0.0 } else { x };
    let mut s = js::num_str(x).to_uppercase();
    if !s.contains('.') {
        s = if s.contains('E') { s.replacen('E', ".E", 1) } else { format!("{s}.") };
    }
    Ok(s)
}

/// `str(x)`: a STEP string literal (quotes doubled, backslash doubled, anything outside printable ASCII as `\X2\...\X0\`).
pub fn str_lit(x: &str) -> String {
    let mut o = String::new();
    for ch in x.chars() {
        let c = ch as u32;
        if ch == '\'' {
            o.push_str("''");
        } else if ch == '\\' {
            o.push_str("\\\\");
        } else if (32..127).contains(&c) {
            o.push(ch);
        } else if c < 0x10000 {
            o.push_str(&format!("\\X2\\{c:04X}\\X0\\"));
        } else {
            o.push_str(&format!("\\X4\\{c:08X}\\X0\\"));
        }
    }
    format!("'{o}'")
}

/// `knotLists(U)`: distinct knots and their multiplicities.
pub fn knot_lists(u: &[f64]) -> (Vec<usize>, Vec<f64>) {
    let ks = ba::distinct_knots(u, ba::KTOL);
    (ks.iter().map(|k| k.1).collect(), ks.iter().map(|k| k.0).collect())
}

/// One shell of a solid for `brepPlan`: its faces, whether it is a void and the shell that holds it.
#[derive(Clone, Debug)]
pub struct PlanShell {
    pub faces: Vec<usize>,
    pub void: bool,
    pub host: i64,
    pub volume: f64,
}

/// What writing a solid from its topology needs (`brepPlan`).
#[derive(Clone, Debug)]
pub struct BrepPlan {
    pub shells: Vec<PlanShell>,
    /// The B-spline fitted to each ssi edge.
    pub fits: Vec<Option<Curve>>,
    pub fitted: usize,
    pub fit_dev: f64,
}

/// `brepPlan(brep)`: the shells (faces joined through edges), which are voids and which outer shell holds each, and the
/// B-spline fitted to every ssi edge. `Refuse` when it cannot be told.
pub fn brep_plan(brep: &Brep) -> Result<BrepPlan, Refuse> {
    let n = brep.faces.len();
    let mut par: Vec<usize> = (0..n).collect();
    fn find(par: &mut [usize], mut a: usize) -> usize {
        while par[a] != a {
            par[a] = par[par[a]];
            a = par[a];
        }
        a
    }
    let mut first: HashMap<usize, usize> = HashMap::new();
    for (k, f) in brep.faces.iter().enumerate() {
        for l in &f.loops {
            for ce in l {
                let e = br::ce_edge(*ce);
                if let Some(&k0) = first.get(&e) {
                    let (a, b) = (find(&mut par, k), find(&mut par, k0));
                    par[a] = b;
                } else {
                    first.insert(e, k);
                }
            }
        }
    }
    let mut by: Vec<(usize, Vec<usize>)> = Vec::new();
    for k in 0..n {
        let r = find(&mut par, k);
        match by.iter_mut().find(|(x, _)| *x == r) {
            Some(e) => e.1.push(k),
            None => by.push((r, vec![k])),
        }
    }
    let mut shells: Vec<PlanShell> = by.into_iter().map(|(_, faces)| PlanShell { faces, void: false, host: -1, volume: 0.0 }).collect();
    if shells.len() > 1 {
        let mut boxes: Vec<([f64; 3], [f64; 3], f64)> = Vec::new();
        for sh in shells.iter_mut() {
            let part = Brep { faces: sh.faces.iter().map(|k| brep.faces[*k].clone()).collect(), ..brep.clone() };
            sh.volume = br::measure(&part)?.volume;
            sh.void = sh.volume < 0.0;
            let edges: Vec<br::Edge> = sh
                .faces
                .iter()
                .flat_map(|k| brep.faces[*k].loops.iter().flatten().map(|ce| brep.edges[br::ce_edge(*ce)].clone()))
                .collect();
            boxes.push(br::bbox_of(&Brep { vertices: Vec::new(), edges, ..part }));
        }
        let outer: Vec<usize> = shells.iter().enumerate().filter(|(_, s)| !s.void).map(|(i, _)| i).collect();
        if outer.is_empty() {
            return Err(Refuse { why: "topology".into(), vars: vec![("at".into(), "shells".into())] });
        }
        let inside = |a: &([f64; 3], [f64; 3], f64), b: &([f64; 3], [f64; 3], f64)| {
            (0..3).all(|k| a.0[k] >= b.0[k] - 1e-9 * b.2 && a.1[k] <= b.1[k] + 1e-9 * b.2)
        };
        for si in 0..shells.len() {
            if !shells[si].void {
                continue;
            }
            let mut hosts: Vec<usize> = outer.iter().copied().filter(|i| inside(&boxes[si], &boxes[*i])).collect();
            hosts.sort_by(|x, y| shells[*x].volume.partial_cmp(&shells[*y].volume).unwrap_or(std::cmp::Ordering::Equal));
            let Some(h) = hosts.first() else { return Err(Refuse { why: "topology".into(), vars: vec![("at".into(), "void".into())] }) };
            shells[si].host = *h as i64;
        }
    }
    let mut fits: Vec<Option<Curve>> = vec![None; brep.edges.len()];
    let mut fitted = 0;
    let mut fit_dev = 0.0f64;
    for (i, e) in brep.edges.iter().enumerate() {
        if !matches!(e.c, ACurve::Ssi(_)) {
            continue;
        }
        let (c, d) = an::fit_ssi(&e.c, e.t[0], e.t[1], an::FIT_TOL).map_err(|w| Refuse { why: w.to_string(), vars: Vec::new() })?;
        fits[i] = Some(c);
        fitted += 1;
        fit_dev = js::max(fit_dev, d);
    }
    Ok(BrepPlan { shells, fits, fitted, fit_dev })
}

/// What was written for one solid (`writeStepReport`'s `solids`).
#[derive(Clone, Debug, Default)]
pub struct SolidWritten {
    pub id: String,
    pub name: String,
    pub closed: bool,
    /// `exact`, `fitted` or `polyline`.
    pub curves: Option<&'static str>,
    pub why: Option<String>,
    pub faces: usize,
    pub edges: usize,
    pub vertices: usize,
    pub loops: usize,
    pub euler: i64,
    pub shells: Option<usize>,
    pub voids: Option<usize>,
    pub fitted: Option<usize>,
    pub fit_dev: Option<f64>,
    pub fitted_edges: Option<usize>,
}

/// A stitched sheet written.
#[derive(Clone, Debug)]
pub struct SheetWritten {
    pub id: String,
    pub name: String,
    pub closed: bool,
    pub faces: usize,
}

/// `writeStepReport`'s result.
#[derive(Clone, Debug, Default)]
pub struct StepReport {
    pub text: String,
    pub solids: Vec<SolidWritten>,
    pub sheets: Vec<SheetWritten>,
}

/// The options of [`write_step`].
#[derive(Clone, Debug)]
pub struct WriteOpts {
    pub name: String,
    pub author: String,
    pub org: String,
    /// The time stamp (`2026-01-02T03:04:05`...); the clock's when `None`.
    pub time: Option<String>,
    pub tol: f64,
}
impl Default for WriteOpts {
    fn default() -> Self {
        WriteOpts { name: "nurbs".into(), author: String::new(), org: String::new(), time: None, tol: so::TOL }
    }
}

struct W {
    lines: Vec<String>,
    next: usize,
    err: Option<Fail>,
}

impl W {
    fn add(&mut self, body: String) -> usize {
        let id = self.next;
        self.next += 1;
        self.lines.push(format!("#{id}={body};"));
        id
    }
    fn real(&mut self, x: f64) -> String {
        match real(x) {
            Ok(s) => s,
            Err(e) => {
                if self.err.is_none() {
                    self.err = Some(e);
                }
                "0.".to_string()
            }
        }
    }
    fn reals(&mut self, a: &[f64]) -> Vec<String> {
        a.iter().map(|x| self.real(*x)).collect()
    }
    fn pt(&mut self, p: P3) -> usize {
        let r = self.reals(&p);
        self.add(format!("CARTESIAN_POINT('',({}))", r.join(",")))
    }
    fn dir(&mut self, v: P3) -> usize {
        let r = self.reals(&v);
        self.add(format!("DIRECTION('',({}))", r.join(",")))
    }
    fn ax2(&mut self, o: P3, z: P3, x: P3) -> usize {
        let (po, pz, px) = (self.pt(o), self.dir(z), self.dir(x));
        self.add(format!("AXIS2_PLACEMENT_3D('',#{po},#{pz},#{px})"))
    }
    fn bs_curve(&mut self, c: &Curve, nm: &str) -> usize {
        let ids: Vec<usize> = c.cvs.iter().map(|p| self.pt(*p)).collect();
        let (mults, knots) = knot_lists(&c.knots);
        let refs = format!("({})", ids.iter().map(|i| format!("#{i}")).collect::<Vec<_>>().join(","));
        let mult_s = format!("({})", mults.iter().map(|m| m.to_string()).collect::<Vec<_>>().join(","));
        let knot_s = format!("({})", self.reals(&knots).join(","));
        match &c.w {
            None => self.add(format!(
                "B_SPLINE_CURVE_WITH_KNOTS({},{},{},.UNSPECIFIED.,.F.,.F.,{},{},.UNSPECIFIED.)",
                str_lit(nm),
                c.deg,
                refs,
                mult_s,
                knot_s
            )),
            Some(w) => {
                let ws = format!("({})", self.reals(w).join(","));
                self.add(format!(
                    "(BOUNDED_CURVE()B_SPLINE_CURVE({},{},.UNSPECIFIED.,.F.,.F.)B_SPLINE_CURVE_WITH_KNOTS({},{},.UNSPECIFIED.)CURVE()GEOMETRIC_REPRESENTATION_ITEM()RATIONAL_B_SPLINE_CURVE({})REPRESENTATION_ITEM({}))",
                    c.deg,
                    refs,
                    mult_s,
                    knot_s,
                    ws,
                    str_lit(nm)
                ))
            }
        }
    }
    fn bs_surface(&mut self, sf: &s::Surface, nm: &str) -> usize {
        let ids: Vec<Vec<usize>> = sf.cvs.iter().map(|row| row.iter().map(|p| self.pt(*p)).collect()).collect();
        let (mu, ku) = knot_lists(&sf.knots_u);
        let (mv, kv) = knot_lists(&sf.knots_v);
        let net = format!(
            "({})",
            ids.iter()
                .map(|row| format!("({})", row.iter().map(|i| format!("#{i}")).collect::<Vec<_>>().join(",")))
                .collect::<Vec<_>>()
                .join(",")
        );
        let ml = |m: &[usize]| format!("({})", m.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(","));
        let kl = |this: &mut W, k: &[f64]| format!("({})", this.reals(k).join(","));
        let kn = format!("{},{},{},{},.UNSPECIFIED.", ml(&mu), ml(&mv), kl(self, &ku), kl(self, &kv));
        match &sf.w {
            None => self.add(format!(
                "B_SPLINE_SURFACE_WITH_KNOTS({},{},{},{},.UNSPECIFIED.,.F.,.F.,.F.,{})",
                str_lit(nm),
                sf.deg_u,
                sf.deg_v,
                net,
                kn
            )),
            Some(w) => {
                let wl = format!("({})", w.iter().map(|r| format!("({})", self.reals(r).join(","))).collect::<Vec<_>>().join(","));
                self.add(format!(
                    "(BOUNDED_SURFACE()B_SPLINE_SURFACE({},{},{},.UNSPECIFIED.,.F.,.F.,.F.)B_SPLINE_SURFACE_WITH_KNOTS({})GEOMETRIC_REPRESENTATION_ITEM()RATIONAL_B_SPLINE_SURFACE({})REPRESENTATION_ITEM({})SURFACE())",
                    sf.deg_u,
                    sf.deg_v,
                    net,
                    kn,
                    wl,
                    str_lit(nm)
                ))
            }
        }
    }
    /// The faces of a closed set with every edge and vertex shared between them (`sharedFaces`).
    fn shared_faces(&mut self, sh: &Shell, names: &[(String, String)]) -> Vec<usize> {
        let vids: Vec<usize> = sh
            .verts
            .iter()
            .map(|p| {
                let pi = self.pt(*p);
                self.add(format!("VERTEX_POINT('',#{pi})"))
            })
            .collect();
        let eids: Vec<usize> = sh
            .edges
            .iter()
            .map(|e| {
                let pts: Vec<String> = e.pts.iter().map(|p| format!("#{}", self.pt(*p))).collect();
                let pl = self.add(format!("POLYLINE('',({}))", pts.join(",")));
                self.add(format!("EDGE_CURVE('',#{},#{},#{},.T.)", vids[e.v0], vids[e.v1], pl))
            })
            .collect();
        let mut out = Vec::new();
        for (fi, f) in sh.faces.iter().enumerate() {
            let mut bounds: Vec<usize> = Vec::new();
            for (k, l) in f.loops.iter().enumerate() {
                let oes: Vec<String> = l
                    .iter()
                    .map(|oe| {
                        format!("#{}", self.add(format!("ORIENTED_EDGE('',*,*,#{},{})", eids[oe.e], if oe.fwd { ".T." } else { ".F." })))
                    })
                    .collect();
                let lp = self.add(format!("EDGE_LOOP('',({}))", oes.join(",")));
                bounds.push(self.add(format!("{}('',#{},.T.)", if k == 0 { "FACE_OUTER_BOUND" } else { "FACE_BOUND" }, lp)));
            }
            let (nm, id) = names.get(fi).cloned().unwrap_or_default();
            let sid = self.bs_surface(&f.item.surface, &id);
            let bl = bounds.iter().map(|x| format!("#{x}")).collect::<Vec<_>>().join(",");
            out.push(self.add(format!("ADVANCED_FACE({},({}),#{},{})", str_lit(&nm), bl, sid, if f.sense { ".T." } else { ".F." })));
        }
        out
    }
}

fn cross_(a: P3, b: P3) -> P3 {
    cross(a, b)
}

fn iso_time() -> String {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) as i64;
    let (days, rem) = (secs.div_euclid(86400), secs.rem_euclid(86400));
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}", rem / 3600, rem % 3600 / 60, rem % 60)
}

/// JS `a || b` for names.
fn name_or<'a>(a: &'a str, b: &'a str) -> &'a str {
    if a.is_empty() { b } else { a }
}

/// `writeStep(doc, opts)`: the patch set as an AP242 file (millimetres): each solid one MANIFOLD_SOLID_BREP (from its exact
/// topology when it has it, else from the faces sewn by [`shell_of`]), sheets one shell each, other surfaces an open shell
/// each, curves a geometric curve set. Returns the text with what was written for each solid and sheet.
/// (A typed `Doc` is already clean, so the JS `cleanDoc(doc, STEP_CAPS)` pass is not repeated.)
pub fn write_step(doc: &Doc, o: &WriteOpts) -> Result<StepReport, Fail> {
    let mut w = W { lines: Vec::new(), next: 1, err: None };
    let mut report = StepReport::default();
    let name = o.name.as_str();
    let ctx_app = w.add("APPLICATION_CONTEXT('managed model based 3d engineering')".into());
    w.add(format!("APPLICATION_PROTOCOL_DEFINITION('international standard','ap242_managed_model_based_3d_engineering',2014,#{ctx_app})"));
    let pctx = w.add(format!("PRODUCT_CONTEXT('',#{ctx_app},'mechanical')"));
    let prod = w.add(format!("PRODUCT({},{},'',(#{pctx}))", str_lit(name), str_lit(name)));
    let pdf = w.add(format!("PRODUCT_DEFINITION_FORMATION('','',#{prod})"));
    let pdc = w.add(format!("PRODUCT_DEFINITION_CONTEXT('part definition',#{ctx_app},'design')"));
    let pd = w.add(format!("PRODUCT_DEFINITION('design','',#{pdf},#{pdc})"));
    let pds = w.add(format!("PRODUCT_DEFINITION_SHAPE('','',#{pd})"));
    let u_len = w.add("(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.))".into());
    let u_ang = w.add("(NAMED_UNIT(*)PLANE_ANGLE_UNIT()SI_UNIT($,.RADIAN.))".into());
    let u_sol = w.add("(NAMED_UNIT(*)SI_UNIT($,.STERADIAN.)SOLID_ANGLE_UNIT())".into());
    let unc = w.add(format!("UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE(1.E-06),#{u_len},'distance_accuracy_value','')"));
    let ctx = w.add(format!("(GEOMETRIC_REPRESENTATION_CONTEXT(3)GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT((#{unc}))GLOBAL_UNIT_ASSIGNED_CONTEXT((#{u_len},#{u_ang},#{u_sol}))REPRESENTATION_CONTEXT('',''))"));
    let org = w.pt([0.0; 3]);
    let ax = w.add(format!("AXIS2_PLACEMENT_3D('',#{org},$,$)"));

    let mut shells: Vec<usize> = Vec::new();
    let mut breps: Vec<usize> = Vec::new();
    let mut in_solid: HashSet<String> = HashSet::new();
    let doc_item = |id: &str| dc::item(doc, id);
    for b in so::solids(doc) {
        let its: Vec<&dc::Item> = b.faces.iter().filter_map(|f| doc_item(f)).collect();
        let br_its: Vec<br::Item> =
            its.iter().filter_map(|i| i.surface().map(|sf| br::Item { surface: sf.clone(), trim: i.trim.clone() })).collect();
        let topo: Option<&Brep> = b.brep.as_ref().filter(|t| {
            its.len() == t.faces.len()
                && br_its.len() == its.len()
                && br::check(t).ok
                && t.sig.as_ref().is_some_and(|sg| br_its.iter().enumerate().all(|(k, it)| sg.get(k) == Some(&br::sig_of(it))))
        });
        if let Some(topo) = topo {
            if let Ok(plan) = brep_plan(topo) {
                write_brep(&mut w, topo, &plan, &its, b, &mut breps);
                for f in &b.faces {
                    in_solid.insert(f.clone());
                }
                let chk = br::check(topo);
                let nb = topo.edges.iter().filter(|e| matches!(e.c, ACurve::Bspline(_))).count();
                report.solids.push(SolidWritten {
                    id: b.id.clone(),
                    name: b.name.clone(),
                    closed: true,
                    curves: Some(if nb > 0 { "fitted" } else { "exact" }),
                    faces: chk.f,
                    edges: chk.e,
                    vertices: chk.v,
                    loops: chk.l,
                    euler: chk.euler,
                    shells: Some(chk.shells),
                    voids: Some(plan.shells.iter().filter(|x| x.void).count()),
                    fitted: Some(plan.fitted),
                    fit_dev: Some(plan.fit_dev),
                    fitted_edges: Some(nb),
                    ..Default::default()
                });
                continue;
            }
        }
        let sh = shell_of(&br_its, o.tol);
        match sh {
            Err(why) => {
                report.solids.push(SolidWritten {
                    id: b.id.clone(),
                    name: b.name.clone(),
                    closed: false,
                    why: Some(why),
                    ..Default::default()
                });
            }
            Ok(out) => {
                let names: Vec<(String, String)> = its.iter().map(|i| (name_or(&i.name, &i.id).to_string(), i.id.clone())).collect();
                let fids = w.shared_faces(&out.shell, &names);
                let shell = w.add(format!("CLOSED_SHELL('',({}))", fids.iter().map(|x| format!("#{x}")).collect::<Vec<_>>().join(",")));
                breps.push(w.add(format!("MANIFOLD_SOLID_BREP({},#{shell})", str_lit(name_or(&b.name, &b.id)))));
                for f in &b.faces {
                    in_solid.insert(f.clone());
                }
                report.solids.push(SolidWritten {
                    id: b.id.clone(),
                    name: b.name.clone(),
                    closed: true,
                    curves: Some("polyline"),
                    faces: out.stats.faces,
                    edges: out.stats.edges,
                    vertices: out.stats.vertices,
                    loops: out.stats.loops,
                    euler: out.stats.euler,
                    ..Default::default()
                });
            }
        }
    }
    // a stitched sheet is ONE shell of the shell-based surface model
    let mut in_sheet: HashSet<String> = HashSet::new();
    for h in so::shells(doc) {
        let its: Vec<&dc::Item> = h.faces.iter().filter_map(|f| doc_item(f)).collect();
        let br_its: Vec<br::Item> =
            its.iter().filter_map(|i| i.surface().map(|sf| br::Item { surface: sf.clone(), trim: i.trim.clone() })).collect();
        let sh = if h.closed { shell_of(&br_its, h.tol.filter(|t| *t != 0.0).unwrap_or(o.tol)).ok() } else { None };
        let fids: Vec<usize> = match &sh {
            Some(out) => {
                let names: Vec<(String, String)> = its.iter().map(|i| (name_or(&i.name, &i.id).to_string(), i.id.clone())).collect();
                w.shared_faces(&out.shell, &names)
            }
            None => its.iter().map(|i| own_face(&mut w, i)).collect(),
        };
        shells.push(w.add(format!(
            "{}({},({}))",
            if h.closed { "CLOSED_SHELL" } else { "OPEN_SHELL" },
            str_lit(name_or(&h.name, &h.id)),
            fids.iter().map(|x| format!("#{x}")).collect::<Vec<_>>().join(",")
        )));
        for f in &h.faces {
            in_sheet.insert(f.clone());
        }
        report.sheets.push(SheetWritten { id: h.id.clone(), name: h.name.clone(), closed: h.closed, faces: fids.len() });
    }
    for it in dc::surfaces(doc) {
        if in_solid.contains(&it.id) || in_sheet.contains(&it.id) {
            continue;
        }
        let face = own_face(&mut w, it);
        shells.push(w.add(format!("OPEN_SHELL('',(#{face}))")));
    }
    let mut reps: Vec<usize> = Vec::new();
    if !breps.is_empty() {
        reps.push(w.add(format!(
            "ADVANCED_BREP_SHAPE_REPRESENTATION({},(#{ax},{}),#{ctx})",
            str_lit(name),
            breps.iter().map(|i| format!("#{i}")).collect::<Vec<_>>().join(",")
        )));
    }
    if !shells.is_empty() {
        let sbsm =
            w.add(format!("SHELL_BASED_SURFACE_MODEL('',({}))", shells.iter().map(|i| format!("#{i}")).collect::<Vec<_>>().join(",")));
        reps.push(w.add(format!("MANIFOLD_SURFACE_SHAPE_REPRESENTATION({},(#{ax},#{sbsm}),#{ctx})", str_lit(name))));
    }
    let cs = dc::curves(doc);
    if !cs.is_empty() {
        let ids: Vec<String> = cs.iter().filter_map(|it| it.curve().map(|c| format!("#{}", w.bs_curve(c, &it.id)))).collect();
        let set = w.add(format!("GEOMETRIC_CURVE_SET('',({}))", ids.join(",")));
        reps.push(w.add(format!("GEOMETRICALLY_BOUNDED_WIREFRAME_SHAPE_REPRESENTATION({},(#{ax},#{set}),#{ctx})", str_lit(name))));
    }
    if reps.is_empty() {
        reps.push(w.add(format!("SHAPE_REPRESENTATION({},(#{ax}),#{ctx})", str_lit(name))));
    }
    w.add(format!("SHAPE_DEFINITION_REPRESENTATION(#{pds},#{})", reps[0]));
    for r in &reps[1..] {
        w.add(format!("SHAPE_REPRESENTATION_RELATIONSHIP('','',#{},#{r})", reps[0]));
    }
    if let Some(e) = w.err {
        return Err(e);
    }
    let stamp: String = o.time.clone().unwrap_or_else(iso_time).chars().take(19).collect();
    let mut out: Vec<String> = vec![
        "ISO-10303-21;".into(),
        "HEADER;".into(),
        "FILE_DESCRIPTION(('CadCraft NURBS patch set (cc-nurbs)'),'2;1');".into(),
        format!(
            "FILE_NAME({},{},({}),({}),'CadCraft cc-nurbs','CadCraft','');",
            str_lit(name),
            str_lit(&stamp),
            str_lit(&o.author),
            str_lit(&o.org)
        ),
        "FILE_SCHEMA(('AP242_MANAGED_MODEL_BASED_3D_ENGINEERING_MIM_LF { 1 0 10303 442 1 1 4 }'));".into(),
        "ENDSEC;".into(),
        "DATA;".into(),
    ];
    out.extend(w.lines);
    out.push("ENDSEC;".into());
    out.push("END-ISO-10303-21;".into());
    out.push(String::new());
    report.text = out.join("\n");
    Ok(report)
}

fn own_face(w: &mut W, it: &dc::Item) -> usize {
    let Some(sf) = it.surface() else { return 0 };
    let size = s::size(sf);
    let (ua, ub) = s::domain_u(sf);
    let (va, vb) = s::domain_v(sf);
    let corner = |k: &str| -> P3 {
        match k {
            "00" => s::point(sf, ua, va),
            "10" => s::point(sf, ub, va),
            "11" => s::point(sf, ub, vb),
            _ => s::point(sf, ua, vb),
        }
    };
    let mut vtx: HashMap<&str, usize> = HashMap::new();
    let mut v_of = |w: &mut W, k: &'static str| -> usize {
        if let Some(v) = vtx.get(k) {
            return *v;
        }
        let pi = w.pt(corner(k));
        let v = w.add(format!("VERTEX_POINT('',#{pi})"));
        vtx.insert(k, v);
        v
    };
    let loop_def: [(&str, &'static str, &'static str, bool); 4] =
        [("v0", "00", "10", true), ("u1", "10", "11", true), ("v1", "01", "11", false), ("u0", "00", "01", false)];
    let mut oes: Vec<usize> = Vec::new();
    for (edge, a, b, same) in loop_def {
        let Ok(ec) = s::edge_curve(sf, edge) else { continue };
        if cu::arc_length(&ec, None, None) <= 1e-9 * size {
            continue;
        }
        let (va_, vb_) = (v_of(w, a), v_of(w, b));
        let cid = w.bs_curve(&ec, "");
        let e = w.add(format!("EDGE_CURVE('',#{va_},#{vb_},#{cid},.T.)"));
        oes.push(w.add(format!("ORIENTED_EDGE('',*,*,#{e},{})", if same { ".T." } else { ".F." })));
    }
    let trim_bound = |w: &mut W, l: &[[f64; 2]], outer: bool| -> usize {
        let mut p3: Vec<P3> = Vec::new();
        for q in t::on_surface(sf, l, 1e-3, 512) {
            if p3.is_empty() || dist(p3[p3.len() - 1], q.p) > 1e-9 * size {
                p3.push(q.p);
            }
        }
        if p3.len() > 1 && dist(p3[0], p3[p3.len() - 1]) <= 1e-9 * size {
            p3.pop();
        }
        let mut closed = p3.clone();
        if let Some(f) = p3.first() {
            closed.push(*f);
        }
        let line =
            cu::polyline(&closed).unwrap_or(Curve { deg: 1, knots: vec![0.0, 0.0, 1.0, 1.0], cvs: vec![[0.0; 3], [0.0; 3]], w: None });
        let pi = w.pt(p3.first().copied().unwrap_or([0.0; 3]));
        let v = w.add(format!("VERTEX_POINT('',#{pi})"));
        let cid = w.bs_curve(&line, "");
        let e = w.add(format!("EDGE_CURVE('',#{v},#{v},#{cid},.T.)"));
        let oe = w.add(format!("ORIENTED_EDGE('',*,*,#{e},.T.)"));
        let lp = w.add(format!("EDGE_LOOP('',(#{oe}))"));
        w.add(format!("{}('',#{lp},.T.)", if outer { "FACE_OUTER_BOUND" } else { "FACE_BOUND" }))
    };
    let mut bounds: Vec<usize> = Vec::new();
    if let Some(o) = it.trim.as_ref().and_then(|tr| tr.outer.as_ref()) {
        bounds.push(trim_bound(w, o, true));
    } else {
        let lp = w.add(format!("EDGE_LOOP('',({}))", oes.iter().map(|i| format!("#{i}")).collect::<Vec<_>>().join(",")));
        bounds.push(w.add(format!("FACE_OUTER_BOUND('',#{lp},.T.)")));
    }
    if let Some(tr) = &it.trim {
        for h in &tr.holes {
            bounds.push(trim_bound(w, h, false));
        }
    }
    let sid = w.bs_surface(sf, &it.id);
    w.add(format!(
        "ADVANCED_FACE({},({}),#{sid},.T.)",
        str_lit(name_or(&it.name, &it.id)),
        bounds.iter().map(|b| format!("#{b}")).collect::<Vec<_>>().join(",")
    ))
}

fn write_brep(w: &mut W, topo: &Brep, plan: &BrepPlan, its: &[&dc::Item], b: &crate::nurbs_doc::SolidRec, breps: &mut Vec<usize>) {
    let vids: Vec<usize> = topo
        .vertices
        .iter()
        .map(|p| {
            let pi = w.pt(*p);
            w.add(format!("VERTEX_POINT('',#{pi})"))
        })
        .collect();
    let eids: Vec<usize> = topo
        .edges
        .iter()
        .enumerate()
        .map(|(i, e)| {
            let g = match &e.c {
                ACurve::Line { d, .. } => {
                    let p = w.pt(an::cpoint(&e.c, e.t[0]));
                    let dd = w.dir(*d);
                    let vec_ = w.add(format!("VECTOR('',#{dd},1.)"));
                    w.add(format!("LINE('',#{p},#{vec_})"))
                }
                ACurve::Circle { c, x, y, a, .. } => {
                    let ax = w.ax2(*c, cross_(*x, *y), *x);
                    let r = w.real(*a);
                    w.add(format!("CIRCLE('',#{ax},{r})"))
                }
                ACurve::Ellipse { c, x, y, a, b } => {
                    if a >= b {
                        let ax = w.ax2(*c, cross_(*x, *y), *x);
                        let (ra, rb) = (w.real(*a), w.real(*b));
                        w.add(format!("ELLIPSE('',#{ax},{ra},{rb})"))
                    } else {
                        let ax = w.ax2(*c, cross_(*x, *y), *y);
                        let (ra, rb) = (w.real(*b), w.real(*a));
                        w.add(format!("ELLIPSE('',#{ax},{ra},{rb})"))
                    }
                }
                _ => {
                    let cv = plan.fits.get(i).cloned().flatten().or_else(|| an::to_nurbs(&e.c, e.t[0], e.t[1]).ok());
                    match cv {
                        Some(c) => w.bs_curve(&c, ""),
                        None => 0,
                    }
                }
            };
            w.add(format!("EDGE_CURVE('',#{},#{},#{g},.T.)", vids[e.v[0]], vids[e.v[1]]))
        })
        .collect();
    let oe = |w: &mut W, e: usize, fwd: bool| w.add(format!("ORIENTED_EDGE('',*,*,#{e},{})", if fwd { ".T." } else { ".F." }));
    let mut fids: Vec<usize> = Vec::new();
    for (k, f) in topo.faces.iter().enumerate() {
        let it = its[k];
        let rec = &topo.surfaces[f.s];
        let sid = match rec {
            Rec::Analytic(r) => match r.kind {
                SurfKind::Plane => {
                    let ax = w.ax2(r.o, r.n, r.x);
                    w.add(format!("PLANE('',#{ax})"))
                }
                SurfKind::Cylinder => {
                    let ax = w.ax2(r.o, r.z, r.x);
                    let rr = w.real(r.r);
                    w.add(format!("CYLINDRICAL_SURFACE('',#{ax},{rr})"))
                }
                SurfKind::Cone => {
                    let mut h = 0.0f64;
                    for l in &f.loops {
                        for ce in l {
                            let e = &topo.edges[br::ce_edge(*ce)];
                            for tt in [e.t[0], (e.t[0] + e.t[1]) / 2.0] {
                                h = js::max(h, dot(sub(an::cpoint(&e.c, tt), r.o), r.z));
                            }
                        }
                    }
                    if !(h > 0.0) {
                        h = 1.0;
                    }
                    let ax = w.ax2(add(r.o, mul(r.z, h)), r.z, r.x);
                    let (r1, r2) = (w.real(h * r.a.tan()), w.real(r.a));
                    w.add(format!("CONICAL_SURFACE('',#{ax},{r1},{r2})"))
                }
                SurfKind::Sphere => {
                    let ax = w.ax2(r.o, r.z, r.x);
                    let rr = w.real(r.r);
                    w.add(format!("SPHERICAL_SURFACE('',#{ax},{rr})"))
                }
                SurfKind::Torus => {
                    let ax = w.ax2(r.o, r.z, r.x);
                    let (r1, r2) = (w.real(r.big_r), w.real(r.r));
                    w.add(format!("TOROIDAL_SURFACE('',#{ax},{r1},{r2})"))
                }
            },
            Rec::Nurbs => match it.surface() {
                Some(sf) => w.bs_surface(sf, &it.id),
                None => 0,
            },
        };
        let bounds: Vec<usize> = if !f.loops.is_empty() {
            let ext: Vec<f64> = f
                .loops
                .iter()
                .map(|l| {
                    let mut bx = [f64::INFINITY, f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
                    for ce in l {
                        let e = &topo.edges[br::ce_edge(*ce)];
                        let q = an::cbox(&e.c, e.t[0], e.t[1]);
                        for j in 0..3 {
                            bx[j] = f64::min(bx[j], q[j]);
                            bx[j + 3] = f64::max(bx[j + 3], q[j + 3]);
                        }
                    }
                    dist([bx[0], bx[1], bx[2]], [bx[3], bx[4], bx[5]])
                })
                .collect();
            let mut outer = 0;
            let mut best = f64::NEG_INFINITY;
            for (i, x) in ext.iter().enumerate() {
                if *x > best {
                    best = *x;
                    outer = i;
                }
            }
            f.loops
                .iter()
                .enumerate()
                .map(|(li, l)| {
                    let oes: Vec<String> = l.iter().map(|ce| format!("#{}", oe(w, eids[br::ce_edge(*ce)], br::ce_fwd(*ce)))).collect();
                    let lp = w.add(format!("EDGE_LOOP('',({}))", oes.join(",")));
                    w.add(format!("{}('',#{lp},.T.)", if li == outer { "FACE_OUTER_BOUND" } else { "FACE_BOUND" }))
                })
                .collect()
        } else if let Rec::Analytic(r) = rec.clone() {
            if r.kind == SurfKind::Torus {
                let pi = w.pt(an::at(&r, 0.0, 0.0));
                let vx = w.add(format!("VERTEX_POINT('',#{pi})"));
                let ax1 = w.ax2(r.o, r.z, r.x);
                let r1 = w.real(r.big_r + r.r);
                let c1 = w.add(format!("CIRCLE('',#{ax1},{r1})"));
                let ea = w.add(format!("EDGE_CURVE('',#{vx},#{vx},#{c1},.T.)"));
                let ax2 = w.ax2(add(r.o, mul(r.x, r.big_r)), mul(r.y, -1.0), r.x);
                let r2 = w.real(r.r);
                let c2 = w.add(format!("CIRCLE('',#{ax2},{r2})"));
                let eb = w.add(format!("EDGE_CURVE('',#{vx},#{vx},#{c2},.T.)"));
                let list = [oe(w, ea, true), oe(w, eb, true), oe(w, ea, false), oe(w, eb, false)];
                let lp = w.add(format!("EDGE_LOOP('',({}))", list.iter().map(|i| format!("#{i}")).collect::<Vec<_>>().join(",")));
                vec![w.add(format!("FACE_OUTER_BOUND('',#{lp},.T.)"))]
            } else {
                let pi = w.pt(an::at(&r, 0.0, std::f64::consts::PI / 2.0));
                let vp = w.add(format!("VERTEX_POINT('',#{pi})"));
                let vl = w.add(format!("VERTEX_LOOP('',#{vp})"));
                vec![w.add(format!("FACE_BOUND('',#{vl},.T.)"))]
            }
        } else {
            Vec::new()
        };
        fids.push(w.add(format!(
            "ADVANCED_FACE({},({}),#{sid},{})",
            str_lit(name_or(&it.name, &it.id)),
            bounds.iter().map(|x| format!("#{x}")).collect::<Vec<_>>().join(","),
            if f.out > 0 { ".T." } else { ".F." }
        )));
    }
    let shell_ids: Vec<usize> = plan
        .shells
        .iter()
        .map(|sh| w.add(format!("CLOSED_SHELL('',({}))", sh.faces.iter().map(|k| format!("#{}", fids[*k])).collect::<Vec<_>>().join(","))))
        .collect();
    for (si, sh) in plan.shells.iter().enumerate() {
        if sh.void {
            continue;
        }
        let voids: Vec<usize> = plan.shells.iter().enumerate().filter(|(_, x)| x.void && x.host == si as i64).map(|(j, _)| j).collect();
        let id = if !voids.is_empty() {
            let list: Vec<String> = voids
                .iter()
                .map(|j| format!("#{}", w.add(format!("ORIENTED_CLOSED_SHELL('',*,#{},{})", shell_ids[*j], VOID_SENSE))))
                .collect();
            w.add(format!("BREP_WITH_VOIDS({},#{},({}))", str_lit(name_or(&b.name, &b.id)), shell_ids[si], list.join(",")))
        } else {
            w.add(format!("MANIFOLD_SOLID_BREP({},#{})", str_lit(name_or(&b.name, &b.id)), shell_ids[si]))
        };
        breps.push(id);
    }
}
