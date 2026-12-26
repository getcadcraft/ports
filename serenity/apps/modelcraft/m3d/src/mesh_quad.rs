//! `mesh/quad-remesh.js` and `mesh/quad-job.js` (0.16.0, MW.1199 lane 2) — quad remesh: a dense or triangle mesh made again
//! as mostly four-sided faces of even size whose rows follow the shape, on the old surface. A field of positions puts a grid
//! of spacing s along the crosses of `mesh_quad_field`, and the grid is read off as vertices, edges and faces (the published
//! idea of W. Jakob et al., "Instant Field-Aligned Meshes", 2015).
//!
//! `quad_remesh(mesh, opts)` → faces/quads/tris/edge/runs/notes, or the error code the JavaScript returns
//! (`count`, `empty`, `mesh`); a mesh the half-edge structure refuses is an `Err` (the JavaScript throws). Everything the
//! file holds is here under its snake_case name: `clean_quad_opts`, `pair_move`, `move_near`, `settle`, `position_field`,
//! `read_grid`, `cut_polygon`, `join_odd`, `build_faces`, `close_holes`, `join_triangles`, `quad_score`, `segment_index`,
//! `source_segments`, `one_run`, `holds_together`, `weld_coincident`, `stats`, `build_mesh`, `finish`, `quad_job`.

use std::collections::{HashMap, HashSet};
use std::time::Instant;

use serde_json::Value;

use crate::file::to_number;
use crate::js;
use crate::jsmath::JsMath;
use crate::mesh_modifiers::NearestOnTris;
use crate::mesh_quad_field::{Field, FieldOpts, Level, Seg, Work, cross_field, prepare, rng, shuffled, turn_match};
use crate::mesh_ws::{FL_SHARP, Mesh, MeshArrays};

pub const MIN_FACES: f64 = 20.0;
pub const MAX_FACES: f64 = 200000.0;

/// What a quad remesh was asked, made safe.
#[derive(Clone, Debug, PartialEq)]
pub struct QuadOpts {
    pub faces: f64,
    pub sharp: bool,
    pub edges: Vec<[usize; 2]>,
    pub guides: Vec<Seg>,
    pub seed: f64,
}

/// `cleanQuadOpts(x, mesh)`: the options made safe, or the error code (`count`, `empty`).
pub fn clean_quad_opts(x: &Value, mesh: &Mesh) -> Result<QuadOpts, &'static str> {
    let mut any = false;
    for f in 0..mesh.nf {
        if !mesh.face_dead(f as i32) {
            any = true;
            break;
        }
    }
    if !any {
        return Err("empty");
    }
    let n = to_number(x.get("faces"));
    if !n.is_finite() || n < MIN_FACES || n > MAX_FACES {
        return Err("count");
    }
    let mut edges = vec![];
    if let Some(list) = x.get("edges").and_then(|e| e.as_array()) {
        for e in list {
            if let Some(p) = e.as_array() {
                let a = p.first().and_then(|v| v.as_f64());
                let b = p.get(1).and_then(|v| v.as_f64());
                if let (Some(a), Some(b)) = (a, b)
                    && js::is_integer(a)
                    && js::is_integer(b)
                    && a >= 0.0
                    && b >= 0.0
                    && a < mesh.nv as f64
                    && b < mesh.nv as f64
                {
                    edges.push([a as usize, b as usize]);
                }
            }
        }
    }
    let mut guides = vec![];
    if let Some(list) = x.get("guides").and_then(|e| e.as_array()) {
        for g in list {
            let pt = |k: &str| -> Option<[f64; 3]> {
                let a = g.get(k)?.as_array()?;
                if a.len() != 3 {
                    return None;
                }
                let mut o = [0.0; 3];
                for i in 0..3 {
                    let v = a[i].as_f64()?;
                    if !v.is_finite() {
                        return None;
                    }
                    o[i] = v;
                }
                Some(o)
            };
            if let (Some(a), Some(b)) = (pt("a"), pt("b")) {
                guides.push(Seg { a, b });
            }
        }
    }
    let sharp = match x.get("sharp") {
        Some(Value::Bool(false)) => false,
        Some(Value::Number(v)) => v.as_f64() != Some(0.0),
        _ => true,
    };
    let seed = match x.get("seed").and_then(|s| s.as_f64()) {
        Some(s) if js::is_integer(s) => s,
        _ => 1.0,
    };
    Ok(QuadOpts { faces: js::round(n), sharp, edges, guides, seed })
}

fn g3(p: &[f64], i: usize) -> [f64; 3] {
    [p[i * 3], p[i * 3 + 1], p[i * 3 + 2]]
}
fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn hyp(a: [f64; 3]) -> f64 {
    js::hypot3(a[0], a[1], a[2])
}
fn dist(p: &[f64], a: usize, b: usize) -> f64 {
    js::hypot3(p[a * 3] - p[b * 3], p[a * 3 + 1] - p[b * 3 + 1], p[a * 3 + 2] - p[b * 3 + 2])
}
fn dkey(a: usize, b: usize) -> u64 {
    ((a as u64) << 32) | b as u64
}
fn ukey(a: usize, b: usize) -> u64 {
    if a < b { dkey(a, b) } else { dkey(b, a) }
}
fn split_key(k: u64) -> (usize, usize) {
    ((k >> 32) as usize, (k & 0xFFFF_FFFF) as usize)
}
fn num_to_usize(x: f64) -> usize {
    if x.is_finite() && x > 0.0 { x as usize } else { 0 }
}

// ---------------------------------------------------------------------------------------------------- the position field

/// `pairMove(L, o, p, s, i, j, out)`: for the work edge (i, j): the points of each one's grid nearest the point q both
/// tangent planes share; → [pix, piy, piz, pjx, pjy, pjz].
pub fn pair_move(l: &Level, o: &[f64], p: &[f64], s: f64, i: usize, j: usize) -> [f64; 6] {
    let (pos, normal) = (&l.pos, &l.normal);
    let (ni, nj) = (g3(normal, i), g3(normal, j));
    let (_, tj) = turn_match(g3(o, i), g3(o, j), nj);
    let (mx, my, mz) = ((pos[i * 3] + pos[j * 3]) / 2.0, (pos[i * 3 + 1] + pos[j * 3 + 1]) / 2.0, (pos[i * 3 + 2] + pos[j * 3 + 2]) / 2.0);
    let ci = ni[0] * (pos[i * 3] - mx) + ni[1] * (pos[i * 3 + 1] - my) + ni[2] * (pos[i * 3 + 2] - mz);
    let cj = nj[0] * (pos[j * 3] - mx) + nj[1] * (pos[j * 3 + 1] - my) + nj[2] * (pos[j * 3 + 2] - mz);
    let dd = dot(ni, nj);
    let det = 1.0 - dd * dd;
    let q = if det < 1e-6 {
        [mx + ci * ni[0], my + ci * ni[1], mz + ci * ni[2]]
    } else {
        let la = (ci - dd * cj) / det;
        let mu = (cj - dd * ci) / det;
        [mx + la * ni[0] + mu * nj[0], my + la * ni[1] + mu * nj[1], mz + la * ni[2] + mu * nj[2]]
    };
    let oi = g3(o, i);
    let o2 = [ni[1] * oi[2] - ni[2] * oi[1], ni[2] * oi[0] - ni[0] * oi[2], ni[0] * oi[1] - ni[1] * oi[0]];
    let (xx, xy, xz) = (q[0] - p[i * 3], q[1] - p[i * 3 + 1], q[2] - p[i * 3 + 2]);
    let a = js::round((xx * oi[0] + xy * oi[1] + xz * oi[2]) / s);
    let b = js::round((xx * o2[0] + xy * o2[1] + xz * o2[2]) / s);
    let mut out = [0.0; 6];
    out[0] = p[i * 3] + s * (a * oi[0] + b * o2[0]);
    out[1] = p[i * 3 + 1] + s * (a * oi[1] + b * o2[1]);
    out[2] = p[i * 3 + 2] + s * (a * oi[2] + b * o2[2]);
    let p2 = [nj[1] * tj[2] - nj[2] * tj[1], nj[2] * tj[0] - nj[0] * tj[2], nj[0] * tj[1] - nj[1] * tj[0]];
    let (xx, xy, xz) = (q[0] - p[j * 3], q[1] - p[j * 3 + 1], q[2] - p[j * 3 + 2]);
    let a = js::round((xx * tj[0] + xy * tj[1] + xz * tj[2]) / s);
    let b = js::round((xx * p2[0] + xy * p2[1] + xz * p2[2]) / s);
    out[3] = p[j * 3] + s * (a * tj[0] + b * p2[0]);
    out[4] = p[j * 3 + 1] + s * (a * tj[1] + b * p2[1]);
    out[5] = p[j * 3 + 2] + s * (a * tj[2] + b * p2[2]);
    out
}

/// `moveNear(L, o, p, s, i, j, out)`: the point of j's grid (turned to match i's) nearest to p_i.
pub fn move_near(l: &Level, o: &[f64], p: &[f64], s: f64, i: usize, j: usize) -> [f64; 3] {
    let nj = g3(&l.normal, j);
    let (_, tj) = turn_match(g3(o, i), g3(o, j), nj);
    let p2 = [nj[1] * tj[2] - nj[2] * tj[1], nj[2] * tj[0] - nj[0] * tj[2], nj[0] * tj[1] - nj[1] * tj[0]];
    let (xx, xy, xz) = (p[i * 3] - p[j * 3], p[i * 3 + 1] - p[j * 3 + 1], p[i * 3 + 2] - p[j * 3 + 2]);
    let a = js::round((xx * tj[0] + xy * tj[1] + xz * tj[2]) / s);
    let b = js::round((xx * p2[0] + xy * p2[1] + xz * p2[2]) / s);
    [p[j * 3] + s * (a * tj[0] + b * p2[0]), p[j * 3 + 1] + s * (a * tj[1] + b * p2[1]), p[j * 3 + 2] + s * (a * tj[2] + b * p2[2])]
}

/// `settle(L, o, p, s, i, fixed)`: put p_i in i's tangent plane, then move it by whole grid steps to the grid point nearest
/// v_i; `fixed`: the grid line runs through the pinned place.
pub fn settle(l: &Level, o: &[f64], p: &mut [f64], s: f64, i: usize, fixed: bool) {
    let (pos, normal) = (&l.pos, &l.normal);
    let n = g3(normal, i);
    let oo = g3(o, i);
    if fixed {
        let f = g3(&l.fix_pos, i);
        let mut a = (p[i * 3] - f[0]) * oo[0] + (p[i * 3 + 1] - f[1]) * oo[1] + (p[i * 3 + 2] - f[2]) * oo[2];
        let av = (pos[i * 3] - f[0]) * oo[0] + (pos[i * 3 + 1] - f[1]) * oo[1] + (pos[i * 3 + 2] - f[2]) * oo[2];
        a -= s * js::round((a - av) / s);
        p[i * 3] = f[0] + a * oo[0];
        p[i * 3 + 1] = f[1] + a * oo[1];
        p[i * 3 + 2] = f[2] + a * oo[2];
        return;
    }
    let (mut dx, mut dy, mut dz) = (p[i * 3] - pos[i * 3], p[i * 3 + 1] - pos[i * 3 + 1], p[i * 3 + 2] - pos[i * 3 + 2]);
    let dn = dx * n[0] + dy * n[1] + dz * n[2];
    dx -= dn * n[0];
    dy -= dn * n[1];
    dz -= dn * n[2];
    let u = cross(n, oo);
    let mut a = dx * oo[0] + dy * oo[1] + dz * oo[2];
    let mut b = dx * u[0] + dy * u[1] + dz * u[2];
    a -= s * js::round(a / s);
    b -= s * js::round(b / s);
    p[i * 3] = pos[i * 3] + a * oo[0] + b * u[0];
    p[i * 3 + 1] = pos[i * 3 + 1] + a * oo[1] + b * u[1];
    p[i * 3 + 2] = pos[i * 3 + 2] + a * oo[2] + b * u[2];
}

const PIN_WEIGHT: f64 = 3.0;

/// `positionField(levels, field, s, seed)`: the grid positions of the finest level (3 per node).
pub fn position_field(field: &mut Field, s: f64, seed: f64) -> Vec<f64> {
    let mut rand = rng(seed + 7.0);
    let nl = field.levels.len();
    let mut p: Vec<f64> = vec![];
    if field.levels[0].fix_pos.is_empty() {
        field.levels[0].fix_pos = field.levels[0].pos.clone();
    }
    for l in 1..nl {
        let nvl = field.levels[l].nv;
        let mut fp = vec![0.0_f64; nvl * 3];
        for i in 0..nvl {
            fp[i * 3..i * 3 + 3].copy_from_slice(&field.levels[l].pos[i * 3..i * 3 + 3]);
            for k in 0..2 {
                let c = field.levels[l].child[i * 2 + k];
                if c >= 0 && field.fixed[l - 1][c as usize] != 0 {
                    let c = c as usize;
                    fp[i * 3..i * 3 + 3].copy_from_slice(&field.levels[l - 1].fix_pos[c * 3..c * 3 + 3]);
                    break;
                }
            }
        }
        field.levels[l].fix_pos = fp;
    }
    for l in (0..nl).rev() {
        let lv = &field.levels[l];
        let o = &lv.o;
        let n = lv.nv;
        let fx = &field.fixed[l];
        let mut cur = vec![0.0_f64; n * 3];
        if l == nl - 1 {
            cur.copy_from_slice(&lv.pos);
            let mut done = vec![false; n];
            let mut queue: Vec<usize> = vec![];
            for i in 0..n {
                if fx[i] != 0 {
                    settle(lv, o, &mut cur, s, i, true);
                    done[i] = true;
                    queue.push(i);
                }
            }
            for start in 0..n {
                if queue.is_empty() {
                    if done[start] {
                        continue;
                    }
                    done[start] = true;
                    queue.push(start);
                }
                let mut qi = 0;
                while qi < queue.len() {
                    let i = queue[qi];
                    qi += 1;
                    for q in lv.nbr_start[i]..lv.nbr_start[i + 1] {
                        let j = lv.nbr[q];
                        if done[j] {
                            continue;
                        }
                        let out = move_near(lv, o, &cur, s, j, i);
                        cur[j * 3..j * 3 + 3].copy_from_slice(&out);
                        settle(lv, o, &mut cur, s, j, fx[j] != 0);
                        done[j] = true;
                        queue.push(j);
                    }
                }
                queue.clear();
            }
        }
        if l < nl - 1 {
            let par = &field.levels[l + 1];
            for i in 0..par.nv {
                for k in 0..2 {
                    let c = par.child[i * 2 + k];
                    if c >= 0 {
                        let c = c as usize;
                        cur[c * 3..c * 3 + 3].copy_from_slice(&p[i * 3..i * 3 + 3]);
                    }
                }
            }
        }
        for i in 0..n {
            settle(lv, o, &mut cur, s, i, fx[i] != 0);
        }
        let order = shuffled(n, &mut rand);
        let sweeps = if l == 0 { 26.0 } else { js::max(6.0, js::min(400.0, js::round(60000.0 / n as f64))) };
        for _ in 0..num_to_usize(sweeps) {
            for &i in &order {
                let (mut sx, mut sy, mut sz, mut c) = (cur[i * 3], cur[i * 3 + 1], cur[i * 3 + 2], 1.0);
                for q in lv.nbr_start[i]..lv.nbr_start[i + 1] {
                    let j = lv.nbr[q];
                    let out = move_near(lv, o, &cur, s, i, j);
                    let wt = if fx[j] != 0 { PIN_WEIGHT } else { 1.0 };
                    sx += out[0] * wt;
                    sy += out[1] * wt;
                    sz += out[2] * wt;
                    c += wt;
                }
                cur[i * 3] = sx / c;
                cur[i * 3 + 1] = sy / c;
                cur[i * 3 + 2] = sz / c;
                settle(lv, o, &mut cur, s, i, fx[i] != 0);
            }
        }
        p = cur;
    }
    p
}

// ---------------------------------------------------------------------------------------------------- reading the grid off

/// The grid read off the positions: the cluster points and normals, their count and the edges between them.
#[derive(Clone, Debug, Default)]
pub struct Grid {
    pub p: Vec<f64>,
    pub nrm: Vec<f64>,
    pub nc: usize,
    pub edges: Vec<(usize, usize)>,
}

struct Clusters {
    par: Vec<usize>,
    cw: Vec<f64>,
    cx: Vec<f64>,
    members: Vec<Vec<usize>>,
}
impl Clusters {
    fn find(&mut self, mut v: usize) -> usize {
        while self.par[v] != v {
            self.par[v] = self.par[self.par[v]];
            v = self.par[v];
        }
        v
    }
    fn centre(&self, r: usize) -> [f64; 3] {
        [self.cx[r * 3] / self.cw[r], self.cx[r * 3 + 1] / self.cw[r], self.cx[r * 3 + 2] / self.cw[r]]
    }
    /// `small` goes into `big`.
    fn merge(&mut self, small: usize, big: usize) {
        self.par[small] = big;
        self.cw[big] += self.cw[small];
        for k in 0..3 {
            self.cx[big * 3 + k] += self.cx[small * 3 + k];
        }
        let m = std::mem::take(&mut self.members[small]);
        self.members[big].extend(m);
    }
}

/// `readGrid(work, o, p, s, notes)`.
pub fn read_grid(work: &Work, o: &[f64], p: &[f64], s: f64) -> Grid {
    let l = &work.l;
    let (nv, pos, normal, area, ns, nbr) = (l.nv, &l.pos, &l.normal, &l.area, &l.nbr_start, &l.nbr);
    let mut same: Vec<(f64, usize, usize)> = vec![];
    let mut votes: Vec<usize> = vec![];
    for i in 0..nv {
        for q in ns[i]..ns[i + 1] {
            let j = nbr[q];
            if j < i {
                continue;
            }
            let (dx, dy, dz) = (p[j * 3] - p[i * 3], p[j * 3 + 1] - p[i * 3 + 1], p[j * 3 + 2] - p[i * 3 + 2]);
            let oi = g3(o, i);
            let ni = g3(normal, i);
            let o2 = cross(ni, oi);
            let a = (dx * oi[0] + dy * oi[1] + dz * oi[2]) / s;
            let b = (dx * o2[0] + dy * o2[1] + dz * o2[2]) / s;
            let (ra, rb) = (js::round(a), js::round(b));
            if js::hypot2(a - ra, b - rb) > 0.4 {
                continue;
            }
            if ra == 0.0 && rb == 0.0 {
                same.push((js::hypot3(dx, dy, dz), i, j));
            } else if ra.abs() + rb.abs() == 1.0 {
                votes.push(i);
                votes.push(j);
            }
        }
    }
    js::sort_by(&mut same, |x, y| {
        let a = x.0 - y.0;
        if js::truthy(a) {
            return a;
        }
        let b = x.1 as f64 - y.1 as f64;
        if js::truthy(b) { b } else { x.2 as f64 - y.2 as f64 }
    });
    let mut c = Clusters {
        par: (0..nv).collect(),
        cw: area.clone(),
        cx: (0..nv * 3).map(|k| pos[k] * area[k / 3]).collect(),
        members: (0..nv).map(|i| vec![i]).collect(),
    };
    let mut vl: Vec<Vec<usize>> = vec![vec![]; nv];
    let mut k = 0;
    while k + 1 < votes.len() {
        let (a, b) = (votes[k], votes[k + 1]);
        vl[a].push(b);
        vl[b].push(a);
        k += 2;
    }
    for &(_, i, j) in &same {
        let a = c.find(i);
        let b = c.find(j);
        if a == b {
            continue;
        }
        let (ca, cb) = (c.centre(a), c.centre(b));
        if hyp([ca[0] - cb[0], ca[1] - cb[1], ca[2] - cb[2]]) > 1.2 * s {
            continue;
        }
        let small = if c.members[a].len() <= c.members[b].len() { a } else { b };
        let big = if small == a { b } else { a };
        let mut join = true;
        'chk: for idx in 0..c.members[small].len() {
            let v = c.members[small][idx];
            for ui in 0..vl[v].len() {
                let u = vl[v][ui];
                if c.find(u) == big {
                    join = false;
                    break 'chk;
                }
            }
        }
        if !join {
            continue;
        }
        c.merge(small, big);
    }
    {
        let (mut tot, mut cnt) = (0.0, 0.0);
        for r in 0..nv {
            if c.find(r) == r && c.members[r].len() >= 6 {
                tot += c.members[r].len() as f64;
                cnt += 1.0;
            }
        }
        let mean = if cnt != 0.0 { tot / cnt } else { 0.0 };
        let small = js::max(3.0, 0.3 * mean);
        let mut pass = 0;
        while pass < 3 && js::truthy(mean) {
            pass += 1;
            let mut frags: Vec<usize> = vec![];
            for r in 0..nv {
                if c.find(r) == r && (c.members[r].len() as f64) < small {
                    frags.push(r);
                }
            }
            let ml: Vec<usize> = c.members.iter().map(|m| m.len()).collect();
            js::sort_by(&mut frags, |&x, &y| {
                let d = ml[x] as f64 - ml[y] as f64;
                if js::truthy(d) { d } else { x as f64 - y as f64 }
            });
            for r0 in frags {
                let r = c.find(r0);
                if c.members[r].len() as f64 >= small || c.members[r].is_empty() {
                    continue;
                }
                let f = c.centre(r);
                let mut best: i64 = -1;
                let mut bd = f64::INFINITY;
                for idx in 0..c.members[r].len() {
                    let v = c.members[r][idx];
                    for q in ns[v]..ns[v + 1] {
                        let b = c.find(nbr[q]);
                        if b == r {
                            continue;
                        }
                        let cb = c.centre(b);
                        let d =
                            hyp([cb[0] - f[0], cb[1] - f[1], cb[2] - f[2]]) * if c.members[b].len() as f64 >= small { 1.0 } else { 3.0 };
                        if d < bd {
                            bd = d;
                            best = b as i64;
                        }
                    }
                }
                if best < 0 || bd > 0.75 * s {
                    continue;
                }
                c.merge(r, best as usize);
            }
        }
    }
    for _pass in 0..4 {
        let mut pairs: HashMap<u64, f64> = HashMap::new();
        for i in 0..nv {
            for q in ns[i]..ns[i + 1] {
                let a = c.find(i);
                let b = c.find(nbr[q]);
                if a >= b {
                    continue;
                }
                let k = dkey(a, b);
                if pairs.contains_key(&k) {
                    continue;
                }
                let (ca, cb) = (c.centre(a), c.centre(b));
                pairs.insert(k, hyp([ca[0] - cb[0], ca[1] - cb[1], ca[2] - cb[2]]));
            }
        }
        let mut list: Vec<(u64, f64)> = pairs.into_iter().filter(|(_, d)| *d < 0.45 * s).collect();
        js::sort_by(&mut list, |x, y| {
            let d = x.1 - y.1;
            if js::truthy(d) { d } else { x.0 as f64 - y.0 as f64 }
        });
        let mut did = 0;
        for (k, _) in list {
            let (a0, b0) = split_key(k);
            let a = c.find(a0);
            let b = c.find(b0);
            if a == b {
                continue;
            }
            let (ca, cb) = (c.centre(a), c.centre(b));
            let d = hyp([ca[0] - cb[0], ca[1] - cb[1], ca[2] - cb[2]]);
            if d >= 0.45 * s {
                continue;
            }
            let big = if c.members[a].len() >= c.members[b].len() { a } else { b };
            let small = if big == a { b } else { a };
            c.merge(small, big);
            did += 1;
        }
        if did == 0 {
            break;
        }
    }
    // clusters → new vertices
    let mut id = vec![-1i64; nv];
    let mut pp: Vec<f64> = vec![];
    let mut nc = 0usize;
    for v in 0..nv {
        let r = c.find(v);
        if id[r] < 0 {
            id[r] = nc as i64;
            nc += 1;
            let ce = c.centre(r);
            pp.extend(ce);
        }
    }
    let cid: Vec<usize> = (0..nv).map(|v| id[c.find(v)] as usize).collect();
    {
        let mut sum = vec![0.0_f64; nc * 3];
        let mut cn = vec![0i64; nc];
        for v in 0..nv {
            let cc = cid[v];
            cn[cc] += 1;
            for k in 0..3 {
                sum[cc * 3 + k] += p[v * 3 + k];
            }
        }
        for cc in 0..nc {
            if cn[cc] != 0 {
                for k in 0..3 {
                    pp[cc * 3 + k] = sum[cc * 3 + k] / cn[cc] as f64;
                }
            }
        }
    }
    let mut nrm = vec![0.0_f64; nc * 3];
    for v in 0..nv {
        let cc = cid[v];
        for k in 0..3 {
            nrm[cc * 3 + k] += normal[v * 3 + k] * area[v];
        }
    }
    for cc in 0..nc {
        let ln = js::or(js::hypot3(nrm[cc * 3], nrm[cc * 3 + 1], nrm[cc * 3 + 2]), 1.0);
        nrm[cc * 3] /= ln;
        nrm[cc * 3 + 1] /= ln;
        nrm[cc * 3 + 2] /= ln;
    }
    let mut ev: HashMap<u64, u32> = HashMap::new();
    let mut k = 0;
    while k + 1 < votes.len() {
        let (a, b) = (cid[votes[k]], cid[votes[k + 1]]);
        k += 2;
        if a == b {
            continue;
        }
        let d = dist(&pp, a, b);
        if d < 0.5 * s || d > 1.6 * s {
            continue;
        }
        *ev.entry(ukey(a, b)).or_insert(0) += 1;
    }
    {
        let mut rep = vec![-1i64; nc];
        for v in 0..nv {
            let cc = cid[v];
            if rep[cc] < 0 || area[v] > area[rep[cc] as usize] {
                rep[cc] = v as i64;
            }
        }
        let keys: Vec<u64> = ev.keys().copied().collect();
        for k in keys {
            let (a, b) = split_key(k);
            let r = rep[a].max(0) as usize;
            let (dx, dy, dz) = (pp[b * 3] - pp[a * 3], pp[b * 3 + 1] - pp[a * 3 + 1], pp[b * 3 + 2] - pp[a * 3 + 2]);
            let oo = g3(o, r);
            let n = g3(normal, r);
            let u = cross(n, oo);
            let x = (dx * oo[0] + dy * oo[1] + dz * oo[2]).abs();
            let y = (dx * u[0] + dy * u[1] + dz * u[2]).abs();
            if js::min(x, y) > (30.0 * core::f64::consts::PI / 180.0).jtan() * js::max(x, y) {
                ev.remove(&k);
            }
        }
    }
    let mut cs: Vec<u32> = ev.values().copied().collect();
    cs.sort_unstable();
    let med = if cs.is_empty() { 0.0 } else { f64::from(cs[cs.len() / 2]) };
    let cut = js::max(1.0, 0.15 * med);
    ev.retain(|_, c| f64::from(*c) >= cut);
    let mut keys: Vec<u64> = ev.keys().copied().collect();
    keys.sort_unstable();
    let edges = keys.into_iter().map(split_key).collect();
    Grid { p: pp, nrm, nc, edges }
}

// ---------------------------------------------------------------------------------------------------- faces from the graph

/// `cutPolygon(poly, P, out, taken)`: a polygon cut into four-sided and three-sided faces by its shortest inner diagonals.
pub fn cut_polygon(poly: &[usize], p: &[f64], out: &mut Vec<Vec<usize>>, mut taken: Option<&mut HashSet<u64>>) {
    if poly.len() <= 4 {
        out.push(poly.to_vec());
        return;
    }
    let n = poly.len();
    let k = if n % 2 == 1 { 2 } else { 3 };
    let mut best: i64 = -1;
    let mut bd = f64::INFINITY;
    let mut free: i64 = -1;
    let mut fd = f64::INFINITY;
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + k) % n]);
        let dl = dist(p, a, b);
        if dl < bd {
            bd = dl;
            best = i as i64;
        }
        if let Some(t) = taken.as_deref()
            && a != b
            && !t.contains(&ukey(a, b))
            && dl < fd
        {
            fd = dl;
            free = i as i64;
        }
    }
    if free >= 0 {
        best = free;
    }
    let best = best.max(0) as usize;
    if let Some(t) = taken.as_deref_mut() {
        t.insert(ukey(poly[best], poly[(best + k) % n]));
    }
    let part1: Vec<usize> = (0..=k).map(|t| poly[(best + t) % n]).collect();
    let part2: Vec<usize> = (k..=n).map(|t| poly[(best + t) % n]).collect();
    cut_polygon(&part1, p, out, taken.as_deref_mut());
    cut_polygon(&part2, p, out, taken.as_deref_mut());
}

/// `joinOdd(polys, P)`: two odd polygons sharing an edge are one even polygon (3 + 3 → 4, 3 + 5 → 6): joined, longest
/// shared edge first.
pub fn join_odd(polys: Vec<Vec<usize>>, p: &[f64]) -> Vec<Vec<usize>> {
    let mut dir_e: HashMap<u64, usize> = HashMap::new();
    for (i, pl) in polys.iter().enumerate() {
        for k in 0..pl.len() {
            dir_e.insert(dkey(pl[k], pl[(k + 1) % pl.len()]), i);
        }
    }
    struct Cand {
        i: usize,
        j: usize,
        a: usize,
        b: usize,
        score: f64,
    }
    let mut cand: Vec<Cand> = vec![];
    for (i, pl) in polys.iter().enumerate() {
        if pl.len() % 2 == 0 || pl.len() > 7 {
            continue;
        }
        let mut mean = 0.0;
        for k in 0..pl.len() {
            mean += dist(p, pl[k], pl[(k + 1) % pl.len()]);
        }
        mean /= pl.len() as f64;
        for k in 0..pl.len() {
            let (a, b) = (pl[k], pl[(k + 1) % pl.len()]);
            let Some(&j) = dir_e.get(&dkey(b, a)) else { continue };
            if j <= i || polys[j].len() % 2 == 0 || polys[j].len() > 7 {
                continue;
            }
            cand.push(Cand { i, j, a, b, score: dist(p, a, b) / js::or(mean, 1.0) });
        }
    }
    let mut order: Vec<usize> = (0..cand.len()).collect();
    js::sort_by(&mut order, |&x, &y| {
        let (cx, cy) = (&cand[x], &cand[y]);
        let d = cy.score - cx.score;
        if js::truthy(d) {
            return d;
        }
        let e = cx.i as f64 - cy.i as f64;
        if js::truthy(e) { e } else { cx.j as f64 - cy.j as f64 }
    });
    let mut gone: HashSet<usize> = HashSet::new();
    let mut add: Vec<Vec<usize>> = vec![];
    for oi in order {
        let c = &cand[oi];
        if gone.contains(&c.i) || gone.contains(&c.j) {
            continue;
        }
        let (p1, p2) = (&polys[c.i], &polys[c.j]);
        let (Some(r1), Some(r2)) = (p1.iter().position(|&v| v == c.b), p2.iter().position(|&v| v == c.a)) else { continue };
        let mut q1: Vec<usize> = p1[r1..].to_vec();
        q1.extend_from_slice(&p1[..r1]);
        let mut q2: Vec<usize> = p2[r2..].to_vec();
        q2.extend_from_slice(&p2[..r2]);
        let mut m = q1;
        if q2.len() >= 2 {
            m.extend_from_slice(&q2[1..q2.len() - 1]);
        }
        let uniq: HashSet<usize> = m.iter().copied().collect();
        if uniq.len() != m.len() {
            continue;
        }
        gone.insert(c.i);
        gone.insert(c.j);
        add.push(m);
    }
    let mut res: Vec<Vec<usize>> = polys.into_iter().enumerate().filter(|(i, _)| !gone.contains(i)).map(|(_, pl)| pl).collect();
    res.extend(add);
    res
}

/// What `build_faces` finds: the faces, the clusters left alive and the number of holes.
#[derive(Clone, Debug, Default)]
pub struct Faces {
    pub faces: Vec<Vec<usize>>,
    pub alive: Vec<u8>,
    pub holes: usize,
}

/// `buildFaces(g, notes)`.
pub fn build_faces(g: &Grid) -> Faces {
    let (p, nrm, nc) = (&g.p, &g.nrm, g.nc);
    let mut edges = g.edges.clone();
    let mut alive = vec![1u8; nc];
    loop {
        let mut deg = vec![0i32; nc];
        for &(a, b) in &edges {
            deg[a] += 1;
            deg[b] += 1;
        }
        let mut drop = 0;
        for c in 0..nc {
            if alive[c] != 0 && deg[c] < 2 {
                alive[c] = 0;
                drop += 1;
            }
        }
        if drop == 0 {
            break;
        }
        edges.retain(|&(a, b)| alive[a] != 0 && alive[b] != 0);
    }
    let mut adj: Vec<Vec<usize>> = vec![vec![]; nc];
    for &(a, b) in &edges {
        adj[a].push(b);
        adj[b].push(a);
    }
    let ang = |c: usize, j: usize| -> f64 {
        let n = g3(nrm, c);
        let ax0 = if n[0].abs() < 0.9 { 1.0 } else { 0.0 };
        let ay0 = if ax0 != 0.0 { 0.0 } else { 1.0 };
        let (mut ux, mut uy, mut uz) = (ay0 * n[2], -ax0 * n[2], ax0 * n[1] - ay0 * n[0]);
        let ul = js::or(js::hypot3(ux, uy, uz), 1.0);
        ux /= ul;
        uy /= ul;
        uz /= ul;
        let (vx, vy, vz) = (n[1] * uz - n[2] * uy, n[2] * ux - n[0] * uz, n[0] * uy - n[1] * ux);
        let (ex, ey, ez) = (p[j * 3] - p[c * 3], p[j * 3 + 1] - p[c * 3 + 1], p[j * 3 + 2] - p[c * 3 + 2]);
        (ex * vx + ey * vy + ez * vz).jatan2(ex * ux + ey * uy + ez * uz)
    };
    let mut posn: HashMap<u64, usize> = HashMap::new();
    for c in 0..nc {
        if alive[c] == 0 {
            continue;
        }
        let mut a: Vec<(f64, usize)> = adj[c].iter().map(|&j| (ang(c, j), j)).collect();
        js::sort_by(&mut a, |x, y| x.0 - y.0);
        adj[c] = a.iter().map(|x| x.1).collect();
        for (k, &j) in adj[c].iter().enumerate() {
            posn.insert(dkey(c, j), k);
        }
    }
    let mut used: HashSet<u64> = HashSet::new();
    let mut polys: Vec<Vec<usize>> = vec![];
    let mut holes = 0;
    let turn = |a: usize, b: usize| -> Option<usize> {
        let l = &adj[b];
        let k = *posn.get(&dkey(b, a))?;
        l.get((k + l.len() - 1) % l.len()).copied()
    };
    for a in 0..nc {
        if alive[a] == 0 {
            continue;
        }
        for bi in 0..adj[a].len() {
            let b0 = adj[a][bi];
            if used.contains(&dkey(a, b0)) {
                continue;
            }
            let mut walk: Vec<usize> = vec![];
            let (mut x, mut y, mut ok) = (a, b0, false);
            for _guard in 0..10 {
                walk.push(x);
                let Some(z) = turn(x, y) else { break };
                x = y;
                y = z;
                if x == a && y == b0 {
                    ok = true;
                    break;
                }
            }
            if ok {
                let uniq: HashSet<usize> = walk.iter().copied().collect();
                if uniq.len() != walk.len() {
                    ok = false;
                }
            }
            if !ok || walk.len() < 3 || walk.len() > 8 {
                holes += 1;
                continue;
            }
            let (mut nx, mut ny, mut nz) = (0.0, 0.0, 0.0);
            for k in 0..walk.len() {
                let (u, v) = (walk[k], walk[(k + 1) % walk.len()]);
                nx += (p[u * 3 + 1] - p[v * 3 + 1]) * (p[u * 3 + 2] + p[v * 3 + 2]);
                ny += (p[u * 3 + 2] - p[v * 3 + 2]) * (p[u * 3] + p[v * 3]);
                nz += (p[u * 3] - p[v * 3]) * (p[u * 3 + 1] + p[v * 3 + 1]);
            }
            let mut dn = 0.0;
            for &c in &walk {
                dn += nx * nrm[c * 3] + ny * nrm[c * 3 + 1] + nz * nrm[c * 3 + 2];
            }
            for k in 0..walk.len() {
                used.insert(dkey(walk[k], walk[(k + 1) % walk.len()]));
            }
            if dn <= 0.0 {
                holes += 1;
                continue;
            }
            polys.push(walk);
        }
    }
    let mut faces: Vec<Vec<usize>> = vec![];
    for pl in join_odd(polys, p) {
        cut_polygon(&pl, p, &mut faces, None);
    }
    Faces { faces, alive, holes }
}

/// `closeHoles(faces, P, nv, borderNear, s, notes)`: holes not on a source border closed.
pub fn close_holes(
    mut faces: Vec<Vec<usize>>,
    p: &[f64],
    border_near: &dyn Fn(f64, f64, f64) -> f64,
    s: f64,
    notes: &mut Vec<String>,
) -> Vec<Vec<usize>> {
    let mut dir: HashSet<u64> = HashSet::new();
    for f in &faces {
        for k in 0..f.len() {
            dir.insert(dkey(f[k], f[(k + 1) % f.len()]));
        }
    }
    let mut out: HashMap<usize, Vec<usize>> = HashMap::new();
    for f in &faces {
        for k in 0..f.len() {
            let (a, b) = (f[k], f[(k + 1) % f.len()]);
            if !dir.contains(&dkey(b, a)) {
                out.entry(b).or_default().push(a);
            }
        }
    }
    let mut used_e: HashSet<u64> = HashSet::new();
    let mut loops: Vec<Vec<usize>> = vec![];
    let mut keys: Vec<(usize, usize)> = vec![];
    for (&from, list) in &out {
        for &to in list {
            keys.push((from, to));
        }
    }
    js::sort_by(&mut keys, |x, y| {
        let d = x.0 as f64 - y.0 as f64;
        if js::truthy(d) { d } else { x.1 as f64 - y.1 as f64 }
    });
    for (from, to) in keys {
        if used_e.contains(&dkey(from, to)) {
            continue;
        }
        let mut prev: HashMap<usize, usize> = HashMap::new();
        prev.insert(to, from);
        let mut frontier = vec![to];
        let mut found = to == from;
        let mut depth = 0;
        while depth < 300 && !found && !frontier.is_empty() {
            depth += 1;
            let mut next = vec![];
            for &a in &frontier {
                if let Some(list) = out.get(&a) {
                    for &c in list {
                        if used_e.contains(&dkey(a, c)) || prev.contains_key(&c) {
                            if c == from && !prev.contains_key(&c) {
                                prev.insert(c, a);
                                found = true;
                            }
                            continue;
                        }
                        prev.insert(c, a);
                        next.push(c);
                        if c == from {
                            found = true;
                            break;
                        }
                    }
                }
            }
            frontier = next;
        }
        if !found {
            continue;
        }
        let mut lp: Vec<usize> = vec![];
        let mut v = from;
        let mut broken = false;
        loop {
            lp.push(v);
            match prev.get(&v) {
                Some(&n) => v = n,
                None => {
                    broken = true;
                    break;
                }
            }
            if v == from || lp.len() >= 400 {
                break;
            }
        }
        if broken {
            continue;
        }
        lp.reverse();
        if lp.len() < 3 || v != from {
            continue;
        }
        let mut ordered = vec![from];
        ordered.extend(lp.iter().copied().filter(|&x| x != from));
        for k in 0..ordered.len() {
            used_e.insert(dkey(ordered[k], ordered[(k + 1) % ordered.len()]));
        }
        loops.push(ordered);
    }
    let mut filled = 0;
    let mut taken: HashSet<u64> = HashSet::new();
    for f in &faces {
        for k in 0..f.len() {
            taken.insert(ukey(f[k], f[(k + 1) % f.len()]));
        }
    }
    for lp in loops {
        if lp.len() > 400 {
            continue;
        }
        let on_border = lp.len() > 10 && lp.iter().all(|&v| border_near(p[v * 3], p[v * 3 + 1], p[v * 3 + 2]) < s);
        if on_border {
            continue;
        }
        let mut parts: Vec<Vec<usize>> = vec![];
        cut_polygon(&lp, p, &mut parts, Some(&mut taken));
        faces.extend(parts);
        filled += 1;
    }
    if filled != 0 {
        notes.push("filled".to_string());
    }
    faces
}

/// `quadScore(r, P)`: how square a ring of four points is (0 or below: not convex or an angle over 150 degrees).
pub fn quad_score(r: &[usize; 4], p: &[f64]) -> f64 {
    let pts: Vec<[f64; 3]> = r.iter().map(|&v| g3(p, v)).collect();
    let (mut nx, mut ny, mut nz) = (0.0, 0.0, 0.0);
    for k in 0..4 {
        let (a, b) = (pts[k], pts[(k + 1) % 4]);
        nx += (a[1] - b[1]) * (a[2] + b[2]);
        ny += (a[2] - b[2]) * (a[0] + b[0]);
        nz += (a[0] - b[0]) * (a[1] + b[1]);
    }
    let mut worst = 0.0;
    for k in 0..4 {
        let (a, b, c) = (pts[(k + 3) % 4], pts[k], pts[(k + 1) % 4]);
        let u = [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
        let v = [c[0] - b[0], c[1] - b[1], c[2] - b[2]];
        let cr = cross(u, v);
        let d = dot(u, v) / js::or(hyp(u) * hyp(v), 1.0);
        let angle = js::max(-1.0, js::min(1.0, d)).jacos();
        let turn = cr[0] * nx + cr[1] * ny + cr[2] * nz;
        if turn >= 0.0 {
            return 0.0;
        }
        worst = js::max(worst, (angle - core::f64::consts::PI / 2.0).abs());
        if angle > 150.0 * core::f64::consts::PI / 180.0 {
            return 0.0;
        }
    }
    1.0 - worst / core::f64::consts::PI + 1e-3
}

/// `joinTriangles(faces, P)`: pairs of triangles that make a good quad are joined.
pub fn join_triangles(faces: Vec<Vec<usize>>, p: &[f64]) -> Vec<Vec<usize>> {
    let mut ekm: HashMap<u64, usize> = HashMap::new();
    for (i, f) in faces.iter().enumerate() {
        if f.len() == 3 {
            for k in 0..3 {
                ekm.insert(dkey(f[k], f[(k + 1) % 3]), i);
            }
        }
    }
    struct Cand {
        i: usize,
        j: usize,
        ring: [usize; 4],
        score: f64,
    }
    let mut cand: Vec<Cand> = vec![];
    for (i, f) in faces.iter().enumerate() {
        if f.len() != 3 {
            continue;
        }
        for k in 0..3 {
            let (a, b) = (f[k], f[(k + 1) % 3]);
            let Some(&j) = ekm.get(&dkey(b, a)) else { continue };
            if j <= i {
                continue;
            }
            let g = &faces[j];
            let c = f[(k + 2) % 3];
            let mut d: i64 = -1;
            for &v in g {
                if v != a && v != b {
                    d = v as i64;
                }
            }
            if d < 0 {
                continue;
            }
            let ring = [c, a, d as usize, b];
            cand.push(Cand { i, j, ring, score: quad_score(&ring, p) });
        }
    }
    let mut order: Vec<usize> = (0..cand.len()).collect();
    js::sort_by(&mut order, |&x, &y| cand[y].score - cand[x].score);
    let mut gone: HashSet<usize> = HashSet::new();
    let mut add: Vec<Vec<usize>> = vec![];
    for oi in order {
        let c = &cand[oi];
        if c.score <= 0.0 || gone.contains(&c.i) || gone.contains(&c.j) {
            continue;
        }
        gone.insert(c.i);
        gone.insert(c.j);
        add.push(c.ring.to_vec());
    }
    let mut res: Vec<Vec<usize>> = faces.into_iter().enumerate().filter(|(i, _)| !gone.contains(i)).map(|(_, f)| f).collect();
    res.extend(add);
    res
}

// ---------------------------------------------------------------------------------------------------- geometry helpers

/// `segmentIndex(segs, cell)`: the nearest point on a set of segments, by a grid of cells.
pub struct SegIndex {
    segs: Vec<[f64; 6]>,
    cell: f64,
    grid: HashMap<(i64, i64, i64), Vec<usize>>,
}
/// `segmentIndex(segs, cell)`.
pub fn segment_index(segs: &[[f64; 6]], cell: f64) -> SegIndex {
    let mut grid: HashMap<(i64, i64, i64), Vec<usize>> = HashMap::new();
    let fl = |x: f64| (x / cell).floor() as i64;
    for (i, sg) in segs.iter().enumerate() {
        let l = js::hypot3(sg[3] - sg[0], sg[4] - sg[1], sg[5] - sg[2]);
        let n = num_to_usize(js::max(1.0, (l / (cell / 2.0)).ceil()));
        let mut seen: HashSet<(i64, i64, i64)> = HashSet::new();
        for k in 0..=n {
            let t = k as f64 / n as f64;
            let kk = (fl(sg[0] + (sg[3] - sg[0]) * t), fl(sg[1] + (sg[4] - sg[1]) * t), fl(sg[2] + (sg[5] - sg[2]) * t));
            if !seen.insert(kk) {
                continue;
            }
            grid.entry(kk).or_default().push(i);
        }
    }
    SegIndex { segs: segs.to_vec(), cell, grid }
}
impl SegIndex {
    /// `(x, y, z, reach)` → `[qx, qy, qz, d]` of the nearest segment point within `reach` cells.
    pub fn query(&self, x: f64, y: f64, z: f64, reach: i64) -> Option<[f64; 4]> {
        let fl = |v: f64| (v / self.cell).floor() as i64;
        let (cx, cy, cz) = (fl(x), fl(y), fl(z));
        let mut best: Option<[f64; 4]> = None;
        let mut bd = f64::INFINITY;
        let mut seen: HashSet<usize> = HashSet::new();
        for a in -reach..=reach {
            for b in -reach..=reach {
                for c in -reach..=reach {
                    let Some(l) = self.grid.get(&(cx + a, cy + b, cz + c)) else { continue };
                    for &i in l {
                        if !seen.insert(i) {
                            continue;
                        }
                        let sg = &self.segs[i];
                        let (ex, ey, ez) = (sg[3] - sg[0], sg[4] - sg[1], sg[5] - sg[2]);
                        let l2 = js::or(ex * ex + ey * ey + ez * ez, 1.0);
                        let t = js::max(0.0, js::min(1.0, ((x - sg[0]) * ex + (y - sg[1]) * ey + (z - sg[2]) * ez) / l2));
                        let (qx, qy, qz) = (sg[0] + ex * t, sg[1] + ey * t, sg[2] + ez * t);
                        let d = js::hypot3(x - qx, y - qy, z - qz);
                        if d < bd {
                            bd = d;
                            best = Some([qx, qy, qz, d]);
                        }
                    }
                }
            }
        }
        best
    }
}

/// The source's segments: open border edges and the sharp or creased edges.
#[derive(Clone, Debug, Default)]
pub struct SourceSegs {
    pub border: Vec<[f64; 6]>,
    pub sharp: Vec<[f64; 6]>,
}
/// `sourceSegments(work, mesh, sharp)`.
pub fn source_segments(work: &Work, mesh: &Mesh, sharp: bool) -> SourceSegs {
    let (pos, tri) = (&work.surface_pos, &work.surface_tri);
    let mut counts: HashMap<u64, u32> = HashMap::new();
    let mut order: Vec<u64> = vec![];
    for t in 0..tri.len() / 3 {
        for k in 0..3 {
            let key = ukey(tri[t * 3 + k], tri[t * 3 + (k + 1) % 3]);
            let e = counts.entry(key).or_insert_with(|| {
                order.push(key);
                0
            });
            *e += 1;
        }
    }
    let mut border = vec![];
    for key in order {
        if counts.get(&key).copied() == Some(1) {
            let (a, b) = split_key(key);
            border.push([pos[a * 3], pos[a * 3 + 1], pos[a * 3 + 2], pos[b * 3], pos[b * 3 + 1], pos[b * 3 + 2]]);
        }
    }
    let mut sh = vec![];
    if sharp {
        let cr = mesh.attr_array("crease");
        for h in 0..mesh.nh {
            let hi = h as i32;
            if mesh.he_dead(hi) || mesh.edge_of(hi) != hi || mesh.half_edge_twin(hi) < 0 {
                continue;
            }
            let creased = cr.is_some_and(|c| c.get(h).copied().unwrap_or(0.0) > 0.0);
            if !(mesh.edge_flag(hi, FL_SHARP) || creased) {
                continue;
            }
            let (a, b) = (mesh.pos(mesh.half_edge_vertex(hi)), mesh.pos(mesh.head(hi)));
            sh.push([a[0], a[1], a[2], b[0], b[1], b[2]]);
        }
    }
    SourceSegs { border, sharp: sh }
}

// ---------------------------------------------------------------------------------------------------- one run and the count loop

/// One run's faces and vertices (`{pts, faces, nv}`).
#[derive(Clone, Debug, Default)]
pub struct Run {
    pub pts: Vec<f64>,
    pub faces: Vec<Vec<usize>>,
    pub nv: usize,
}

/// What `one_run` reads (`ctx`).
pub struct RunCtx<'a> {
    pub seed: f64,
    pub near: &'a NearestOnTris,
    pub border_idx: Option<&'a SegIndex>,
    pub sharp_idx: Option<&'a SegIndex>,
}

/// `oneRun(work, field, s, ctx)`.
pub fn one_run(work: &Work, field: &mut Field, s: f64, ctx: &RunCtx, notes: &mut Vec<String>) -> Run {
    let pf = position_field(field, s, ctx.seed);
    let g = read_grid(work, &field.levels[0].o, &pf, s);
    let bf = build_faces(&g);
    let pp = g.p.clone();
    let bnear = |x: f64, y: f64, z: f64| -> f64 { ctx.border_idx.and_then(|b| b.query(x, y, z, 2)).map_or(f64::INFINITY, |r| r[3]) };
    let mut faces = close_holes(bf.faces, &pp, &bnear, s, notes);
    faces = join_triangles(faces, &pp);
    let mut re = vec![-1i64; g.nc];
    let mut pts: Vec<f64> = vec![];
    for f in &faces {
        for &v in f {
            if re[v] < 0 {
                re[v] = (pts.len() / 3) as i64;
                pts.extend_from_slice(&pp[v * 3..v * 3 + 3]);
            }
        }
    }
    let ff: Vec<Vec<usize>> = faces.iter().map(|f| f.iter().map(|&v| re[v] as usize).collect()).collect();
    let nv = pts.len() / 3;
    let mut x = pts;
    let mut nb: Vec<Vec<usize>> = vec![vec![]; nv];
    let mut nbs: Vec<HashSet<usize>> = vec![HashSet::new(); nv];
    let mut dir_e: HashSet<u64> = HashSet::new();
    for f in &ff {
        for k in 0..f.len() {
            let (a, b) = (f[k], f[(k + 1) % f.len()]);
            if nbs[a].insert(b) {
                nb[a].push(b);
            }
            if nbs[b].insert(a) {
                nb[b].push(a);
            }
            dir_e.insert(dkey(a, b));
        }
    }
    let mut is_border = vec![false; nv];
    for f in &ff {
        for k in 0..f.len() {
            let (a, b) = (f[k], f[(k + 1) % f.len()]);
            if !dir_e.contains(&dkey(b, a)) {
                is_border[a] = true;
                is_border[b] = true;
            }
        }
    }
    let mut near_sharp = vec![false; nv];
    if let Some(si) = ctx.sharp_idx {
        for v in 0..nv {
            if let Some(r) = si.query(x[v * 3], x[v * 3 + 1], x[v * 3 + 2], 1)
                && r[3] < 0.35 * s
            {
                near_sharp[v] = true;
            }
        }
    }
    let snap = |x: &mut Vec<f64>, v: usize| {
        if is_border[v]
            && let Some(bi) = ctx.border_idx
            && let Some(r) = bi.query(x[v * 3], x[v * 3 + 1], x[v * 3 + 2], 2)
            && r[3] < 0.6 * s
        {
            x[v * 3..v * 3 + 3].copy_from_slice(&r[..3]);
            return;
        }
        if near_sharp[v]
            && let Some(si) = ctx.sharp_idx
            && let Some(r) = si.query(x[v * 3], x[v * 3 + 1], x[v * 3 + 2], 1)
        {
            x[v * 3..v * 3 + 3].copy_from_slice(&r[..3]);
            return;
        }
        if let Some(r) = ctx.near.nearest([x[v * 3], x[v * 3 + 1], x[v * 3 + 2]]) {
            x[v * 3..v * 3 + 3].copy_from_slice(&r.q);
        }
    };
    let have_sharp = ctx.sharp_idx.is_some();
    for _round in 0..8 {
        let mut n = vec![0.0_f64; x.len()];
        for v in 0..nv {
            let (mut cx, mut cy, mut cz, mut c) = (0.0, 0.0, 0.0, 0.0);
            for &u in &nb[v] {
                if is_border[v] && !is_border[u] {
                    continue;
                }
                cx += x[u * 3];
                cy += x[u * 3 + 1];
                cz += x[u * 3 + 2];
                c += 1.0;
            }
            if c == 0.0 || (near_sharp[v] && have_sharp) {
                n[v * 3..v * 3 + 3].copy_from_slice(&x[v * 3..v * 3 + 3]);
                continue;
            }
            n[v * 3] = x[v * 3] * 0.5 + cx / c * 0.5;
            n[v * 3 + 1] = x[v * 3 + 1] * 0.5 + cy / c * 0.5;
            n[v * 3 + 2] = x[v * 3 + 2] * 0.5 + cz / c * 0.5;
        }
        x.copy_from_slice(&n);
        for v in 0..nv {
            snap(&mut x, v);
        }
    }
    Run { pts: x, faces: ff, nv }
}

/// `holdsTogether(faces)`: true when no directed edge is used by two faces and no face repeats a corner.
pub fn holds_together(faces: &[Vec<usize>]) -> bool {
    let mut seen: HashSet<u64> = HashSet::new();
    for f in faces {
        let uniq: HashSet<usize> = f.iter().copied().collect();
        if uniq.len() != f.len() {
            return false;
        }
        for k in 0..f.len() {
            if !seen.insert(dkey(f[k], f[(k + 1) % f.len()])) {
                return false;
            }
        }
    }
    true
}

/// `weldCoincident(pts, faces, tol)`: vertices within `tol` are one vertex; a face that then repeats a corner loses it, one
/// with fewer than three corners goes, and unused vertices are dropped.
pub fn weld_coincident(pts: Vec<f64>, faces: Vec<Vec<usize>>, tol: f64) -> (Vec<f64>, Vec<Vec<usize>>) {
    let nv = pts.len() / 3;
    let mut map = vec![0usize; nv];
    let mut cells: HashMap<(i64, i64, i64), Vec<usize>> = HashMap::new();
    let mut merged = 0;
    for v in 0..nv {
        let (x, y, z) = (pts[v * 3], pts[v * 3 + 1], pts[v * 3 + 2]);
        let (cx, cy, cz) = ((x / tol).floor() as i64, (y / tol).floor() as i64, (z / tol).floor() as i64);
        let mut at: i64 = -1;
        'o: for i in -1..=1i64 {
            for j in -1..=1i64 {
                for k in -1..=1i64 {
                    if at >= 0 {
                        break 'o;
                    }
                    if let Some(list) = cells.get(&(cx + i, cy + j, cz + k)) {
                        for &u in list {
                            if js::hypot3(pts[u * 3] - x, pts[u * 3 + 1] - y, pts[u * 3 + 2] - z) <= tol {
                                at = u as i64;
                                break;
                            }
                        }
                    }
                }
            }
        }
        if at < 0 {
            cells.entry((cx, cy, cz)).or_default().push(v);
            map[v] = v;
        } else {
            map[v] = at as usize;
            merged += 1;
        }
    }
    if merged == 0 {
        return (pts, faces);
    }
    let mut used = vec![-1i64; nv];
    let mut out: Vec<Vec<usize>> = vec![];
    let mut np: Vec<f64> = vec![];
    for f in &faces {
        let mut g: Vec<usize> = vec![];
        for &v in f {
            let u = map[v];
            if g.last() != Some(&u) {
                g.push(u);
            }
        }
        if g.len() > 1 && g[0] == g[g.len() - 1] {
            g.pop();
        }
        let uniq: HashSet<usize> = g.iter().copied().collect();
        if g.len() < 3 || uniq.len() != g.len() {
            continue;
        }
        out.push(
            g.iter()
                .map(|&u| {
                    if used[u] < 0 {
                        used[u] = (np.len() / 3) as i64;
                        np.extend_from_slice(&pts[u * 3..u * 3 + 3]);
                    }
                    used[u] as usize
                })
                .collect(),
        );
    }
    (np, out)
}

/// `stats(F)`: the number of four-sided and three-sided faces.
pub fn stats(f: &[Vec<usize>]) -> (usize, usize) {
    let (mut q, mut t) = (0, 0);
    for x in f {
        if x.len() == 4 {
            q += 1;
        } else if x.len() == 3 {
            t += 1;
        }
    }
    (q, t)
}

/// `buildMesh(pts, faces, notes)`: the half-edge mesh of the faces (the JavaScript throws when it will not join, noting `lost`).
pub fn build_mesh(pts: &[f64], faces: &[Vec<usize>], notes: &mut Vec<String>) -> Result<Mesh, &'static str> {
    let p: Vec<[f64; 3]> = pts.chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect();
    let f: Vec<Vec<i32>> = faces.iter().map(|f| f.iter().map(|&v| v as i32).collect()).collect();
    Mesh::from_lists(&p, &f).map_err(|e| {
        notes.push("lost".to_string());
        e
    })
}

/// What a quad remesh gives.
#[derive(Debug)]
pub struct QuadOut {
    pub mesh: Mesh,
    pub faces: usize,
    pub quads: usize,
    pub tris: usize,
    pub edge: f64,
    pub runs: usize,
    pub notes: Vec<String>,
    pub ms: u128,
    pub sound: bool,
    pub off: f64,
}

/// Why a quad remesh gave nothing: the codes the JavaScript returns, or a refusal it throws.
#[derive(Debug, PartialEq)]
pub enum QuadError {
    Count,
    Empty,
    Mesh,
    /// The half-edge mesh would not take the faces (`lost`).
    Failed(&'static str),
}
impl QuadError {
    /// The code (`{error}` of the JavaScript).
    pub fn code(&self) -> &'static str {
        match self {
            QuadError::Count => "count",
            QuadError::Empty => "empty",
            QuadError::Mesh => "mesh",
            QuadError::Failed(m) => m,
        }
    }
}

fn unique(notes: &[String]) -> Vec<String> {
    let mut seen: HashSet<&str> = HashSet::new();
    let mut out = vec![];
    for n in notes {
        if seen.insert(n.as_str()) {
            out.push(n.clone());
        }
    }
    out
}

struct Best {
    run: Run,
    off: f64,
    s: f64,
}

/// `finish(mesh, opts, work, field, s0, seg, notes, t0)`.
#[allow(clippy::too_many_arguments)]
pub fn finish(
    opts: &QuadOpts,
    work: &Work,
    field: &mut Field,
    s0: f64,
    seg: &SourceSegs,
    notes: &mut Vec<String>,
    t0: Instant,
) -> Result<QuadOut, QuadError> {
    let n = opts.faces;
    let ti: Vec<i32> = work.surface_tri.iter().map(|&x| x as i32).collect();
    let near = NearestOnTris::new(&work.surface_pos, &ti);
    let cell = js::max(s0, 1e-9);
    let border_idx = if seg.border.is_empty() { None } else { Some(segment_index(&seg.border, cell)) };
    let sharp_idx = if seg.sharp.is_empty() { None } else { Some(segment_index(&seg.sharp, cell)) };
    let ctx = RunCtx { seed: opts.seed, near: &near, border_idx: border_idx.as_ref(), sharp_idx: sharp_idx.as_ref() };
    let mut best: Option<Best> = None;
    let mut s = s0;
    let mut runs = 0;
    let mut sound: Option<Best> = None;
    for k in 0..8 {
        runs += 1;
        let r = one_run(work, field, s, &ctx, notes);
        let f = r.faces.len() as f64;
        let off = (f - n).abs() / n;
        let ok = holds_together(&r.faces);
        if best.as_ref().is_none_or(|b| off < b.off) {
            best = Some(Best { run: r.clone(), off, s });
        }
        if ok && sound.as_ref().is_none_or(|b| off < b.off) {
            sound = Some(Best { run: r, off, s });
        }
        if k >= 3 && sound.is_some() {
            break;
        }
        if ok && off <= 0.05 {
            break;
        }
        s *= if k < 3 { (f / n).sqrt() } else { 1.03 };
    }
    let mut best = best.ok_or(QuadError::Empty)?;
    let mut is_sound = false;
    if let Some(sd) = sound
        && sd.off - best.off <= 0.1
    {
        best = sd;
        is_sound = true;
    }
    let (pts, faces) = weld_coincident(best.run.pts, best.run.faces, 1e-3 * best.s);
    let m = build_mesh(&pts, &faces, notes).map_err(QuadError::Failed)?;
    let (q, t) = stats(&faces);
    Ok(QuadOut {
        mesh: m,
        faces: faces.len(),
        quads: q,
        tris: t,
        edge: best.s,
        runs,
        notes: unique(notes),
        ms: t0.elapsed().as_millis(),
        sound: is_sound,
        off: best.off,
    })
}

/// `quadRemesh(mesh, opts)`: the mesh made again as mostly four-sided faces of even size (see the module notes).
pub fn quad_remesh(mesh: &Mesh, raw: &Value) -> Result<QuadOut, QuadError> {
    let t0 = Instant::now();
    let opts = clean_quad_opts(raw, mesh).map_err(|e| if e == "count" { QuadError::Count } else { QuadError::Empty })?;
    let mut notes: Vec<String> = vec![];
    let n = opts.faces;
    let w0 = prepare(mesh, 0.0, n).ok_or(QuadError::Mesh)?;
    let s = (w0.surface_area / n).sqrt();
    if !(s > 0.0) {
        return Err(QuadError::Empty);
    }
    let work = prepare(mesh, s, n).ok_or(QuadError::Mesh)?;
    let mut seg = source_segments(&work, mesh, opts.sharp);
    let to_seg = |g: &[f64; 6]| Seg { a: [g[0], g[1], g[2]], b: [g[3], g[4], g[5]] };
    let sharp_edges: Vec<Seg> = if opts.sharp { seg.sharp.iter().map(to_seg).collect() } else { vec![] };
    let sel_edges: Vec<Seg> = opts.edges.iter().map(|e| Seg { a: mesh.pos(e[0] as i32), b: mesh.pos(e[1] as i32) }).collect();
    for g in &sel_edges {
        seg.sharp.push([g.a[0], g.a[1], g.a[2], g.b[0], g.b[1], g.b[2]]);
    }
    for g in &opts.guides {
        seg.sharp.push([g.a[0], g.a[1], g.a[2], g.b[0], g.b[1], g.b[2]]);
    }
    let all_edges: Vec<Seg> = sharp_edges.iter().chain(sel_edges.iter()).copied().collect();
    let mut keep: Option<QuadOut> = None;
    for attempt in 0..5 {
        let sd = opts.seed + f64::from(attempt);
        let mut field = cross_field(&work, &FieldOpts { edge: s, guides: &opts.guides, sharp_edges: &all_edges, seed: sd, pull: 1.0 });
        let mut o2 = opts.clone();
        o2.seed = sd;
        let mut nn = notes.clone();
        let r = finish(&o2, &work, &mut field, s, &seg, &mut nn, t0)?;
        let score = |x: &QuadOut| x.off + if x.sound { 0.0 } else { 0.1 };
        let done = r.sound && r.off <= 0.1;
        if keep.as_ref().is_none_or(|k| score(&r) < score(k)) {
            keep = Some(r);
        }
        if done {
            break;
        }
    }
    let mut keep = keep.ok_or(QuadError::Empty)?;
    notes.extend(keep.notes.iter().cloned());
    keep.notes = unique(&notes);
    Ok(keep)
}

/// What `quadJob` gives back (quad-job.js): a result, a cancellation or an error code.
#[derive(Debug)]
pub enum QuadJob {
    Cancelled,
    Error(&'static str),
    Done { mesh: MeshArrays, faces: usize, quads: usize, tris: usize, edge: f64, runs: usize, notes: Vec<String>, ms: u128 },
}

/// `quadRemesh(args, ctx)` of quad-job.js: the mesh as arrays in, the result as arrays out. `Err` is what the JavaScript
/// throws (a mesh that will not build).
pub fn quad_job(mesh: &MeshArrays, opts: &Value, cancelled: Option<&dyn Fn() -> bool>) -> Result<QuadJob, &'static str> {
    let m = Mesh::from_arrays(mesh)?;
    if cancelled.is_some_and(|c| c()) {
        return Ok(QuadJob::Cancelled);
    }
    let empty = Value::Object(Default::default());
    match quad_remesh(&m, if opts.is_null() { &empty } else { opts }) {
        Err(QuadError::Failed(e)) => Err(e),
        Err(e) => Ok(QuadJob::Error(e.code())),
        Ok(r) => Ok(QuadJob::Done {
            mesh: r.mesh.to_arrays(),
            faces: r.faces,
            quads: r.quads,
            tris: r.tris,
            edge: r.edge,
            runs: r.runs,
            notes: r.notes,
            ms: r.ms,
        }),
    }
}
