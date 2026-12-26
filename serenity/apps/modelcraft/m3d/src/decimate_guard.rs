//! `mesh/decimate-guard.js` (0.16.0, MW.812) — keeps a thinned surface from passing through or touching itself: before
//! every collapse the guard asks whether the triangles that change would meet a triangle they did not meet before (what
//! already crossed in the mesh as it came in is not held against it; closer than a millionth of the mesh's size counts as
//! touching). Separating-axis tests between triangles and segments, a box tree over the live triangles.
//!
//! The JavaScript `decimateTris` takes `opts.guard`; the `decimate_tris` of `mesh_modifiers` has no such option (its
//! options struct is built field by field in existing tests), so `decimate_tris_ex` here is the whole algorithm with
//! `lock`, `manifold` and `guard` all available.

use crate::bvh::BoxTree;
use crate::js;
use crate::mesh_modifiers::Decimated;
use std::collections::HashSet;

/// Is there room, more than eps, between the two pieces along (x, y, z)? A: na corners in `pa`, B: nb corners in `pb`.
#[allow(clippy::too_many_arguments)]
fn apart(x: f64, y: f64, z: f64, pa: &[f64; 9], na: usize, pb: &[f64; 9], nb: usize, eps: f64) -> bool {
    let l2 = x * x + y * y + z * z;
    if !(l2 > 0.0) {
        return false;
    }
    let (mut a0, mut a1, mut b0, mut b1) = (f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY);
    let mut i = 0;
    while i < na * 3 {
        let d = pa[i] * x + pa[i + 1] * y + pa[i + 2] * z;
        if d < a0 {
            a0 = d;
        }
        if d > a1 {
            a1 = d;
        }
        i += 3;
    }
    i = 0;
    while i < nb * 3 {
        let d = pb[i] * x + pb[i + 1] * y + pb[i + 2] * z;
        if d < b0 {
            b0 = d;
        }
        if d > b1 {
            b1 = d;
        }
        i += 3;
    }
    let gap = if b0 - a1 > a0 - b1 { b0 - a1 } else { a0 - b1 };
    gap > 0.0 && gap * gap > eps * eps * l2
}

/// Do two convex pieces (a triangle, or a segment as its two ends) come within eps of each other? Separating axes.
fn overlap(pa: &[f64; 9], na: usize, pb: &[f64; 9], nb: usize, eps: f64) -> bool {
    let ea = if na == 3 { 3 } else { 1 };
    let eb = if nb == 3 { 3 } else { 1 };
    for side in 0..2 {
        let t = if side == 1 { pb } else { pa };
        if (if side == 1 { nb } else { na }) != 3 {
            continue;
        }
        let (ux, uy, uz, vx, vy, vz) = (t[3] - t[0], t[4] - t[1], t[5] - t[2], t[6] - t[0], t[7] - t[1], t[8] - t[2]);
        if apart(uy * vz - uz * vy, uz * vx - ux * vz, ux * vy - uy * vx, pa, na, pb, nb, eps) {
            return false;
        }
    }
    for i in 0..ea {
        let i1 = ((i + 1) % na) * 3;
        let (ax, ay, az) = (pa[i1] - pa[i * 3], pa[i1 + 1] - pa[i * 3 + 1], pa[i1 + 2] - pa[i * 3 + 2]);
        for j in 0..eb {
            let j1 = ((j + 1) % nb) * 3;
            let (bx, by, bz) = (pb[j1] - pb[j * 3], pb[j1 + 1] - pb[j * 3 + 1], pb[j1 + 2] - pb[j * 3 + 2]);
            if apart(ay * bz - az * by, az * bx - ax * bz, ax * by - ay * bx, pa, na, pb, nb, eps) {
                return false;
            }
        }
    }
    for side in 0..2 {
        let t = if side == 1 { pb } else { pa };
        if (if side == 1 { nb } else { na }) != 3 {
            continue;
        }
        let (ux, uy, uz, vx, vy, vz) = (t[3] - t[0], t[4] - t[1], t[5] - t[2], t[6] - t[0], t[7] - t[1], t[8] - t[2]);
        let (nx, ny, nz) = (uy * vz - uz * vy, uz * vx - ux * vz, ux * vy - uy * vx);
        for w in 0..2 {
            let (s, n, m) = if w == 1 { (pb, nb, eb) } else { (pa, na, ea) };
            for i in 0..m {
                let i1 = ((i + 1) % n) * 3;
                let (ex, ey, ez) = (s[i1] - s[i * 3], s[i1 + 1] - s[i * 3 + 1], s[i1 + 2] - s[i * 3 + 2]);
                if apart(ny * ez - nz * ey, nz * ex - nx * ez, nx * ey - ny * ex, pa, na, pb, nb, eps) {
                    return false;
                }
            }
        }
    }
    true
}

fn put(out: &mut [f64; 9], i: usize, p: &[f64], v: usize) {
    for k in 0..3 {
        out[i * 3 + k] = p.get(v * 3 + k).copied().unwrap_or(0.0);
    }
}

fn put_opt(out: &mut [f64; 9], i: usize, p: &[f64], v: Option<usize>) {
    match v {
        Some(v) => put(out, i, p, v),
        None => {
            for k in 0..3 {
                out[i * 3 + k] = f64::NAN;
            }
        }
    }
}

/// `conflict(ia, A, a0, a1, a2, ib, B, b0, b1, b2, eps)`: do two triangles meet anywhere but at what they share? `ia`/`ib`:
/// their vertex ids, `a`/`b`: flat positions, `va`/`vb`: the vertex ids to read from them.
#[allow(clippy::too_many_arguments)]
pub fn conflict(ia: [usize; 3], a: &[f64], va: [usize; 3], ib: [usize; 3], b: &[f64], vb: [usize; 3], eps: f64) -> bool {
    let (mut n, mut i0, mut j0, mut i1, mut j1) = (0, 0usize, 0usize, 0usize, 0usize);
    for i in 0..3 {
        for j in 0..3 {
            if ia[i] == ib[j] {
                if n == 0 {
                    i0 = i;
                    j0 = j;
                } else {
                    i1 = i;
                    j1 = j;
                }
                n += 1;
            }
        }
    }
    let mut pa = [0.0f64; 9];
    let mut pb = [0.0f64; 9];
    match n {
        0 => {
            for k in 0..3 {
                put(&mut pa, k, a, va[k]);
                put(&mut pb, k, b, vb[k]);
            }
            overlap(&pa, 3, &pb, 3, eps)
        }
        1 => {
            put(&mut pa, 0, a, va[(i0 + 1) % 3]);
            put(&mut pa, 1, a, va[(i0 + 2) % 3]);
            for k in 0..3 {
                put(&mut pb, k, b, vb[k]);
            }
            if overlap(&pa, 2, &pb, 3, eps) {
                return true;
            }
            put(&mut pa, 0, b, vb[(j0 + 1) % 3]);
            put(&mut pa, 1, b, vb[(j0 + 2) % 3]);
            for k in 0..3 {
                put(&mut pb, k, a, va[k]);
            }
            overlap(&pa, 2, &pb, 3, eps)
        }
        2 => {
            put(&mut pa, 0, a, va[i0]);
            put(&mut pa, 1, a, va[i1]);
            // with a repeated corner id the index can fall outside 0..3: the JavaScript reads undefined (NaN positions)
            let third = |ids: [usize; 3], x: usize, y: usize| -> Option<usize> {
                usize::try_from(3 - x as i64 - y as i64).ok().and_then(|k| ids.get(k).copied())
            };
            put_opt(&mut pa, 2, a, third(va, i0, i1));
            put_opt(&mut pb, 0, b, third(vb, j0, j1));
            let (sx, sy, sz) = (pa[0], pa[1], pa[2]);
            let (ex, ey, ez) = (pa[3] - sx, pa[4] - sy, pa[5] - sz);
            let (ux, uy, uz) = (pa[6] - sx, pa[7] - sy, pa[8] - sz);
            let (wx, wy, wz) = (pb[0] - sx, pb[1] - sy, pb[2] - sz);
            let (px, py, pz) = (ey * uz - ez * uy, ez * ux - ex * uz, ex * uy - ey * ux);
            let (qx, qy, qz) = (ey * wz - ez * wy, ez * wx - ex * wz, ex * wy - ey * wx);
            let l = js::hypot3(px, py, pz);
            l > 0.0 && (wx * px + wy * py + wz * pz).abs() <= eps * l && px * qx + py * qy + pz * qz > 0.0
        }
        _ => true,
    }
}

fn box_of(s: &[f64], v: [usize; 3]) -> [f64; 6] {
    let g = |i: usize, k: usize| s.get(i * 3 + k).copied().unwrap_or(0.0);
    let mut o = [0.0; 6];
    for k in 0..3 {
        let (a, b, c) = (g(v[0], k), g(v[1], k), g(v[2], k));
        o[k] = if a < b {
            if a < c { a } else { c }
        } else if b < c {
            b
        } else {
            c
        };
        o[3 + k] = if a > b {
            if a > c { a } else { c }
        } else if b > c {
            b
        } else {
            c
        };
    }
    o
}

/// `wallGuard(P, nt, corners, alive)`. The positions `P`, the corner function and the live flags belong to the caller
/// (which moves them as it collapses edges), so each method is given them again.
pub struct WallGuard {
    nt: usize,
    eps: f64,
    q: Vec<f64>,
    tree: BoxTree,
    up: Vec<i32>,
    leaf: Vec<i32>,
    slot: Vec<i32>,
    ids: Vec<usize>,
    built: usize,
}

type Corners<'a> = &'a dyn Fn(usize) -> [usize; 3];

#[allow(clippy::too_many_arguments)]
fn meeting(
    tree: &BoxTree,
    ids: &[usize],
    alive: &[bool],
    corners: Corners,
    p: &[f64],
    eps: f64,
    vs: [usize; 3],
    s: &[f64],
    bx: &[f64; 6],
    skip: &HashSet<usize>,
    found: &mut dyn FnMut(usize) -> bool,
) -> bool {
    tree.walk(
        |a, b| {
            a[0] <= bx[3] + eps
                && b[0] >= bx[0] - eps
                && a[1] <= bx[4] + eps
                && b[1] >= bx[1] - eps
                && a[2] <= bx[5] + eps
                && b[2] >= bx[2] - eps
        },
        |i| {
            let Some(&u) = ids.get(i as usize) else { return false };
            if !alive[u] || skip.contains(&u) {
                return false;
            }
            let w = corners(u);
            conflict(vs, s, vs, w, p, w, eps) && found(u)
        },
    )
}

impl WallGuard {
    fn build(&mut self, p: &[f64], corners: Corners, alive: &[bool]) {
        let ids: Vec<usize> = (0..self.nt).filter(|&t| alive[t]).collect();
        let mut own = vec![0.0; ids.len() * 6];
        self.slot.iter_mut().for_each(|s| *s = -1);
        for (i, &t) in ids.iter().enumerate() {
            let b = box_of(p, corners(t));
            own[i * 6..i * 6 + 6].copy_from_slice(&b);
            self.slot[t] = i as i32;
        }
        let tree = BoxTree::new(&own);
        let count = tree.node_count();
        let mut up = vec![-1i32; count];
        {
            let (_nb, kid, idx) = tree.arrays();
            for n in 0..count {
                let (a, c) = (kid[n * 2], kid[n * 2 + 1]);
                if a >= 0 {
                    up[a as usize] = n as i32;
                    up[c as usize] = n as i32;
                } else {
                    let start = (-1 - a) as usize;
                    for k in start..start + c as usize {
                        self.leaf[ids[idx[k] as usize]] = n as i32;
                    }
                }
            }
        }
        self.built = ids.len();
        self.ids = ids;
        self.up = up;
        self.tree = tree;
    }

    /// `wallGuard(P, nt, corners, alive)`.
    pub fn new(p: &[f64], nt: usize, corners: Corners, alive: &[bool]) -> WallGuard {
        let mut lo = [f64::INFINITY; 3];
        let mut hi = [f64::NEG_INFINITY; 3];
        for (i, &v) in p.iter().enumerate() {
            let k = i % 3;
            if v < lo[k] {
                lo[k] = v;
            }
            if v > hi[k] {
                hi[k] = v;
            }
        }
        let eps = 1e-6 * js::or(js::hypot3(hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]), 1.0);
        let mut g = WallGuard {
            nt,
            eps,
            q: p.to_vec(),
            tree: BoxTree::new(&[]),
            up: vec![],
            leaf: vec![0; nt],
            slot: vec![-1; nt],
            ids: vec![],
            built: 0,
        };
        g.build(p, corners, alive);
        g
    }

    /// `g.blocks(before, after, a, b, p)`: true when the collapse of `b` into `a` at place `at` must not happen. `before`: the
    /// triangles round the edge; `after`: the vertex ids of the ones that stay.
    #[allow(clippy::too_many_arguments)]
    pub fn blocks(
        &mut self,
        p: &[f64],
        corners: Corners,
        alive: &[bool],
        before: &[usize],
        after: &[[usize; 3]],
        a: usize,
        b: usize,
        at: [f64; 3],
    ) -> bool {
        for v in [a, b] {
            for k in 0..3 {
                self.q[v * 3 + k] = at[k];
            }
        }
        let ring: HashSet<usize> = before.iter().copied().collect();
        let mut old: Option<HashSet<usize>> = None;
        let mut hit = false;
        let eps = self.eps;
        let (tree, ids, q) = (&self.tree, &self.ids, &self.q);
        let mut i = 0;
        while i < after.len() && !hit {
            let v = after[i];
            let bx = box_of(q, v);
            let mut found = |u: usize| -> bool {
                if old.is_none() {
                    let mut set: HashSet<usize> = HashSet::new();
                    for &t in &ring {
                        let vv = corners(t);
                        let boxp = box_of(p, vv);
                        let _ = meeting(tree, ids, alive, corners, p, eps, vv, p, &boxp, &ring, &mut |w| {
                            set.insert(w);
                            false
                        });
                    }
                    old = Some(set);
                }
                !old.as_ref().is_some_and(|s| s.contains(&u))
            };
            hit = meeting(tree, ids, alive, corners, p, eps, v, q, &bx, &ring, &mut found);
            let mut j = i + 1;
            while j < after.len() && !hit {
                let w = after[j];
                hit = conflict(v, q, v, w, q, w, eps);
                j += 1;
            }
            i += 1;
        }
        for v in [a, b] {
            for k in 0..3 {
                self.q[v * 3 + k] = p[v * 3 + k];
            }
        }
        hit
    }

    /// `g.moved(ids, a, live)`: after a collapse `a` has moved; the boxes of its triangles again.
    pub fn moved(&mut self, p: &[f64], corners: Corners, alive: &[bool], list: &[usize], a: usize, live: usize) {
        for k in 0..3 {
            self.q[a * 3 + k] = p[a * 3 + k];
        }
        if (live as f64) < self.built as f64 / 2.0 {
            self.build(p, corners, alive);
            return;
        }
        for &t in list {
            let i = self.slot[t];
            if i < 0 {
                continue;
            }
            let b = box_of(p, corners(t));
            self.tree.set_item_box(i as usize, b);
            let mut n = self.leaf[t];
            while n >= 0 {
                self.tree.stretch_node(n as usize, b);
                n = self.up[n as usize];
            }
        }
    }
}

// --------------------------------------------------------------------------------------------- decimateTris

fn find_ro(parent: &[usize], mut v: usize) -> usize {
    while parent[v] != v {
        v = parent[v];
    }
    v
}
fn find(parent: &mut [usize], mut v: usize) -> usize {
    while parent[v] != v {
        parent[v] = parent[parent[v]];
        v = parent[v];
    }
    v
}
fn sub3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn cross3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn dot3(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn norm3(a: [f64; 3]) -> [f64; 3] {
    let l = js::hypot3(a[0], a[1], a[2]);
    if l > 0.0 { [a[0] * (1.0 / l), a[1] * (1.0 / l), a[2] * (1.0 / l)] } else { [0.0, 0.0, 0.0] }
}

/// `decimateTris(pos, tri, target, opts)` with every option: `lock` (a locked vertex never moves and is never merged into an
/// unlocked one, two locked ones are never joined), `manifold` (a collapse that would pinch a closed surface is skipped) and
/// `guard` (a collapse that would let the surface pass through or touch itself is skipped, an end of the edge is tried when
/// its middle will not do, and the edges are gone over again while any collapse still succeeds; the result can then hold
/// more than `target`).
pub fn decimate_tris_ex(pos: &[f64], tri: &[i32], target: usize, lock: Option<&[u8]>, manifold: bool, guard: bool) -> Decimated {
    let nv = pos.len() / 3;
    let nt = tri.len() / 3;
    let mut q = vec![0.0f64; nv * 10];
    let mut alive = vec![true; nt];
    let mut parent: Vec<usize> = (0..nv).collect();
    let mut p = pos.to_vec();
    fn add_q(q: &mut [f64], v: usize, a: f64, b: f64, c: f64, d: f64) {
        let o = v * 10;
        q[o] += a * a;
        q[o + 1] += a * b;
        q[o + 2] += a * c;
        q[o + 3] += a * d;
        q[o + 4] += b * b;
        q[o + 5] += b * c;
        q[o + 6] += b * d;
        q[o + 7] += c * c;
        q[o + 8] += c * d;
        q[o + 9] += d * d;
    }
    let vp = |p: &[f64], v: usize| -> [f64; 3] { [p[v * 3], p[v * 3 + 1], p[v * 3 + 2]] };
    let mut vt: Vec<Vec<usize>> = vec![vec![]; nv];
    for t in 0..nt {
        let (a, b, c) = (tri[t * 3] as usize, tri[t * 3 + 1] as usize, tri[t * 3 + 2] as usize);
        let aa = vp(&p, a);
        let n = norm3(cross3(sub3(vp(&p, b), aa), sub3(vp(&p, c), aa)));
        let d = -dot3(n, aa);
        for v in [a, b, c] {
            add_q(&mut q, v, n[0], n[1], n[2], d);
            vt[v].push(t);
        }
    }
    let mut ek: Vec<(usize, usize, usize)> = vec![];
    let mut eki: std::collections::HashMap<(usize, usize), usize> = Default::default();
    let key_of = |a: usize, b: usize| if a < b { (a, b) } else { (b, a) };
    for t in 0..nt {
        for k in 0..3 {
            let key = key_of(tri[t * 3 + k] as usize, tri[t * 3 + (k + 1) % 3] as usize);
            if let Some(&i) = eki.get(&key) {
                ek[i].2 += 1;
            } else {
                eki.insert(key, ek.len());
                ek.push((key.0, key.1, 1));
            }
        }
    }
    for t in 0..nt {
        for k in 0..3 {
            let (a, b) = (tri[t * 3 + k] as usize, tri[t * 3 + (k + 1) % 3] as usize);
            if eki.get(&key_of(a, b)).map(|&i| ek[i].2).unwrap_or(0) != 1 {
                continue;
            }
            let (aa, bb) = (vp(&p, a), vp(&p, b));
            let c = tri[t * 3 + (k + 2) % 3] as usize;
            let fnr = norm3(cross3(sub3(bb, aa), sub3(vp(&p, c), aa)));
            let n = norm3(cross3(sub3(bb, aa), fnr));
            let d = -dot3(n, aa);
            for v in [a, b] {
                for _ in 0..4 {
                    add_q(&mut q, v, n[0] * 10.0, n[1] * 10.0, n[2] * 10.0, d * 10.0);
                }
            }
        }
    }
    let cost = |q: &[f64], p: &[f64], a: usize, b: usize| -> (f64, [f64; 3]) {
        let mut o = [0.0f64; 10];
        for i in 0..10 {
            o[i] = q[a * 10 + i] + q[b * 10 + i];
        }
        let s = match lock {
            Some(l) if l[a] != 0 => Some(a),
            Some(l) if l[b] != 0 => Some(b),
            _ => None,
        };
        let (x, y, z) = match s {
            Some(s) => (p[s * 3], p[s * 3 + 1], p[s * 3 + 2]),
            None => ((p[a * 3] + p[b * 3]) / 2.0, (p[a * 3 + 1] + p[b * 3 + 1]) / 2.0, (p[a * 3 + 2] + p[b * 3 + 2]) / 2.0),
        };
        let e = o[0] * x * x
            + 2.0 * o[1] * x * y
            + 2.0 * o[2] * x * z
            + 2.0 * o[3] * x
            + o[4] * y * y
            + 2.0 * o[5] * y * z
            + 2.0 * o[6] * y
            + o[7] * z * z
            + 2.0 * o[8] * z
            + o[9];
        let tie = if guard {
            1e-9 * ((p[a * 3] - p[b * 3]).powi(2) + (p[a * 3 + 1] - p[b * 3 + 1]).powi(2) + (p[a * 3 + 2] - p[b * 3 + 2]).powi(2))
        } else {
            0.0
        };
        (js::max(0.0, e) + tie, [x, y, z])
    };
    let mut heap: Vec<(f64, usize, usize)> = vec![];
    fn push(heap: &mut Vec<(f64, usize, usize)>, e: f64, a: usize, b: usize) {
        heap.push((e, a, b));
        let mut i = heap.len() - 1;
        while i > 0 {
            let j = (i - 1) >> 1;
            if heap[j].0 <= heap[i].0 {
                break;
            }
            heap.swap(i, j);
            i = j;
        }
    }
    fn pop(heap: &mut Vec<(f64, usize, usize)>) -> (f64, usize, usize) {
        let top = heap[0];
        let last = heap.pop().unwrap_or(top);
        if !heap.is_empty() {
            heap[0] = last;
            let mut i = 0;
            loop {
                let l = 2 * i + 1;
                let r = l + 1;
                let mut m = i;
                if l < heap.len() && heap[l].0 < heap[m].0 {
                    m = l;
                }
                if r < heap.len() && heap[r].0 < heap[m].0 {
                    m = r;
                }
                if m == i {
                    break;
                }
                heap.swap(i, m);
                i = m;
            }
        }
        top
    }
    for &(a, b, _) in &ek {
        if let Some(l) = lock {
            if l[a] != 0 && l[b] != 0 {
                continue;
            }
        }
        let (e, _) = cost(&q, &p, a, b);
        push(&mut heap, e, a, b);
    }
    let mut live = nt;
    let corners_of = |parent: &[usize], t: usize| -> [usize; 3] {
        [find_ro(parent, tri[t * 3] as usize), find_ro(parent, tri[t * 3 + 1] as usize), find_ro(parent, tri[t * 3 + 2] as usize)]
    };
    let mut wall: Option<WallGuard> = if guard {
        let c = |t: usize| corners_of(&parent, t);
        Some(WallGuard::new(&p, nt, &c, &alive))
    } else {
        None
    };
    let mut done = 0usize;
    while live > target {
        if heap.is_empty() {
            // `again()`: the guard turns collapses down that a later one makes possible: go over the live edges again
            if wall.is_none() || done == 0 {
                break;
            }
            done = 0;
            let mut seen: HashSet<(usize, usize)> = HashSet::new();
            for t in 0..nt {
                if alive[t] {
                    let v = corners_of(&parent, t);
                    for k in 0..3 {
                        let (a, b) = (v[k], v[(k + 1) % 3]);
                        let key = key_of(a, b);
                        if seen.insert(key) {
                            let (e, _) = cost(&q, &p, a, b);
                            push(&mut heap, e, a, b);
                        }
                    }
                }
            }
            if heap.is_empty() {
                break;
            }
        }
        let (e0, a0, b0) = pop(&mut heap);
        let mut a = find(&mut parent, a0);
        let mut b = find(&mut parent, b0);
        let adjacent = vt[a].iter().any(|&t| {
            if !alive[t] {
                return false;
            }
            let (mut ha, mut hb) = (false, false);
            for k in 0..3 {
                let x = find_ro(&parent, tri[t * 3 + k] as usize);
                ha |= x == a;
                hb |= x == b;
            }
            ha && hb
        });
        if a == b || !adjacent {
            continue;
        }
        if let Some(l) = lock {
            if l[a] != 0 && l[b] != 0 {
                continue;
            }
            if l[b] != 0 {
                std::mem::swap(&mut a, &mut b);
            }
        }
        let (e, pt) = cost(&q, &p, a, b);
        if e > e0 * (1.0 + 1e-9) + 1e-18 {
            push(&mut heap, e, a, b);
            continue;
        }
        if manifold {
            let around = |v: usize| -> (HashSet<usize>, HashSet<usize>) {
                let (mut ts, mut ns) = (HashSet::new(), HashSet::new());
                for &t in &vt[v] {
                    if alive[t] && !ts.contains(&t) {
                        ts.insert(t);
                        for k in 0..3 {
                            let x = find_ro(&parent, tri[t * 3 + k] as usize);
                            if x != v {
                                ns.insert(x);
                            }
                        }
                    }
                }
                (ts, ns)
            };
            let (ta, na) = around(a);
            let (tb, nb) = around(b);
            let shared = ta.iter().filter(|t| tb.contains(t)).count();
            let common = na.iter().filter(|x| **x != b && nb.contains(x)).count();
            if !(common <= shared && live > 4) {
                continue;
            }
        }
        let flips = |parent: &[usize], p: &[f64], a: usize, b: usize, at: [f64; 3]| -> bool {
            for v in [a, b] {
                for &t in &vt[v] {
                    if !alive[t] {
                        continue;
                    }
                    let vs = corners_of(parent, t);
                    if vs.contains(&a) && vs.contains(&b) {
                        continue;
                    }
                    let qv: Vec<[f64; 3]> = vs.iter().map(|&x| if x == a || x == b { at } else { vp(p, x) }).collect();
                    let before: Vec<[f64; 3]> = vs.iter().map(|&x| vp(p, x)).collect();
                    if dot3(cross3(sub3(qv[1], qv[0]), sub3(qv[2], qv[0])), cross3(sub3(before[1], before[0]), sub3(before[2], before[0])))
                        <= 0.0
                    {
                        return true;
                    }
                }
            }
            false
        };
        let chosen: Option<[f64; 3]> = if let Some(w) = wall.as_mut() {
            let spots: Vec<[f64; 3]> = if lock.is_some_and(|l| l[a] != 0 || l[b] != 0) { vec![pt] } else { vec![pt, vp(&p, a), vp(&p, b)] };
            let mut pick = None;
            for x in spots {
                if flips(&parent, &p, a, b, x) {
                    continue;
                }
                // meetsWall(a, b, x)
                let mut ring: Vec<usize> = vec![];
                let mut ring_set: HashSet<usize> = HashSet::new();
                let mut after: Vec<[usize; 3]> = vec![];
                for v in [a, b] {
                    for &t in &vt[v] {
                        if !alive[t] || ring_set.contains(&t) {
                            continue;
                        }
                        ring_set.insert(t);
                        ring.push(t);
                        let vs = corners_of(&parent, t).map(|x| if x == b { a } else { x });
                        if vs[0] != vs[1] && vs[1] != vs[2] && vs[0] != vs[2] {
                            after.push(vs);
                        }
                    }
                }
                let c = |t: usize| corners_of(&parent, t);
                if !w.blocks(&p, &c, &alive, &ring, &after, a, b, x) {
                    pick = Some(x);
                    break;
                }
            }
            pick
        } else if flips(&parent, &p, a, b, pt) {
            None
        } else {
            Some(pt)
        };
        let Some(qq) = chosen else { continue };
        parent[b] = a;
        p[a * 3] = qq[0];
        p[a * 3 + 1] = qq[1];
        p[a * 3 + 2] = qq[2];
        done += 1;
        for i in 0..10 {
            q[a * 10 + i] += q[b * 10 + i];
        }
        let vb = vt[b].clone();
        vt[a].extend(vb);
        for t in vt[a].clone() {
            if !alive[t] {
                continue;
            }
            let vs = corners_of(&parent, t);
            if vs[0] == vs[1] || vs[1] == vs[2] || vs[0] == vs[2] {
                alive[t] = false;
                live -= 1;
            }
        }
        if let Some(w) = wall.as_mut() {
            vt[a].retain(|&t| alive[t]);
            let c = |t: usize| corners_of(&parent, t);
            w.moved(&p, &c, &alive, &vt[a], a, live);
        }
        let mut nb: Vec<usize> = vec![];
        for &t in &vt[a] {
            if !alive[t] {
                continue;
            }
            for k in 0..3 {
                let x = find_ro(&parent, tri[t * 3 + k] as usize);
                if x != a && !nb.contains(&x) {
                    nb.push(x);
                }
            }
        }
        for x in nb {
            let (e, _) = cost(&q, &p, a, x);
            push(&mut heap, e, a, x);
        }
    }
    let mut map = vec![-1i32; nv];
    let (mut out_p, mut out_t, mut keep, mut vsrc) = (vec![], vec![], vec![], vec![]);
    for t in 0..nt {
        if !alive[t] {
            continue;
        }
        keep.push(t as i32);
        for k in 0..3 {
            let v = find(&mut parent, tri[t * 3 + k] as usize);
            if map[v] < 0 {
                map[v] = (out_p.len() / 3) as i32;
                out_p.extend_from_slice(&[p[v * 3], p[v * 3 + 1], p[v * 3 + 2]]);
                vsrc.push(v as i32);
            }
            out_t.push(map[v]);
        }
    }
    Decimated { pos: out_p, tri: out_t, keep, vsrc }
}
