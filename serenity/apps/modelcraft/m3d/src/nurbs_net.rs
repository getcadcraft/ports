//! nurbs/net.js — a whole body (a triangle mesh) unfolded into flat pieces for paper, card or sheet: vertices welded and
//! coplanar triangles made one flat face; faces laid down one by one along shared edges (smooth edges before sharp ones, a
//! face that would cover another is not taken along that edge, what cannot be reached starts a new piece); each cut edge pair
//! numbered, one side of it given glue tabs; folds told mountain from valley. Ported from `modelcraft-v0.17.0/app/nurbs/net.js`:
//! `unfold_net` with `weld`, `orient`, `faces`, `curving`, `weights`, `local`, `tri_overlap`, `Sheet`, `Heap`, `spread`, `pairs`,
//! `runs`, `tab_shape`, `chain_lines`.
//!
//! Where the JavaScript compares points by identity (`s.p === t.pts[i]` when it works out which cut segments a tab covers) the
//! points here are numbered in one arena and compared by number, so the same segments are found. A mesh index past the end of
//! `positions` reads as NaN, as `undefined` does there.

use std::collections::{HashMap, HashSet};

use crate::js;
use crate::jsmath::{fd_cos, fd_sin};
use crate::nurbs_trim::{Fail, FailVar};

pub const NET_MAX_TRIS: usize = 20000;
const SMOOTH: f64 = 35.0 * std::f64::consts::PI / 180.0;
const FLAT: f64 = 3.5e-4;

type V3 = [f64; 3];
type P2 = [f64; 2];
type Tri = [P2; 3];

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn len(a: V3) -> f64 {
    js::hypot3(a[0], a[1], a[2])
}
fn unit(a: V3) -> V3 {
    let l = js::or(len(a), 1.0);
    [a[0] / l, a[1] / l, a[2] / l]
}
fn angle(a: V3, b: V3) -> f64 {
    libm::atan2(len(cross(a, b)), dot(a, b))
}
fn d2(a: P2, b: P2) -> f64 {
    js::hypot2(a[0] - b[0], a[1] - b[1])
}
fn ek(a: usize, b: usize) -> (usize, usize) {
    if a < b { (a, b) } else { (b, a) }
}
fn key_str(k: (usize, usize)) -> String {
    format!("{}-{}", k.0, k.1)
}

/// The mesh handed in: `positions` x y z per vertex, `indices` three per triangle.
#[derive(Clone, Debug, Default)]
pub struct NetMesh {
    pub positions: Vec<f64>,
    pub indices: Vec<usize>,
}

/// The options of `unfoldNet`.
#[derive(Clone, Debug)]
pub struct NetOpts {
    pub tabs: bool,
    pub tab_width: f64,
    /// 'trapezoid' | 'triangle' | 'square'.
    pub tab_shape: String,
    pub numbers: bool,
    pub bends: bool,
    /// Edge keys ("a-b") forced apart / together / whose tabs go to the other side.
    pub cut: Vec<String>,
    pub join: Vec<String>,
    pub flip: Vec<String>,
    pub gap: f64,
}
impl Default for NetOpts {
    fn default() -> Self {
        NetOpts {
            tabs: true,
            tab_width: 5.0,
            tab_shape: "trapezoid".into(),
            numbers: true,
            bends: false,
            cut: vec![],
            join: vec![],
            flip: vec![],
            gap: 8.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct NetPiece {
    pub faces: usize,
    pub facets: usize,
    pub bbox: [f64; 4],
}
#[derive(Clone, Debug, PartialEq)]
pub struct NetLine {
    pub pts: Vec<P2>,
    pub closed: bool,
}
#[derive(Clone, Debug, PartialEq)]
pub struct NetText {
    pub at: P2,
    pub h: f64,
    pub text: String,
}
#[derive(Clone, Debug, PartialEq)]
pub struct NetEdge {
    pub key: String,
    pub pair: Option<String>,
    pub a: P2,
    pub b: P2,
    /// 'fold' | 'cut' | 'open'.
    pub state: &'static str,
    /// Only a fold says it.
    pub smooth: Option<bool>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct NetStats {
    pub surfaces: usize,
    pub faces: usize,
    pub pieces: usize,
    pub folds: usize,
    pub valleys: usize,
    pub bends: usize,
    pub pairs: usize,
    pub tabs: usize,
    pub open: usize,
    pub tabs_left_out: usize,
    pub untabbed: f64,
    pub doubly: bool,
    pub stretch: f64,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Net {
    pub pieces: Vec<NetPiece>,
    pub cut: Vec<NetLine>,
    pub fold: Vec<[P2; 2]>,
    pub valley: Vec<[P2; 2]>,
    pub bend: Vec<[P2; 2]>,
    pub texts: Vec<NetText>,
    pub edges: Vec<NetEdge>,
    pub width: f64,
    pub height: f64,
    pub stats: NetStats,
}

// ---------------------------------------------------------------- the mesh

struct Welded {
    v: Vec<V3>,
    t: Vec<[usize; 3]>,
    size: f64,
}

fn pos_at(positions: &[f64], i: usize, k: usize) -> f64 {
    positions.get(i * 3 + k).copied().unwrap_or(f64::NAN)
}

fn weld(positions: &[f64], indices: &[usize]) -> Welded {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for &i in indices {
        for k in 0..3 {
            let x = pos_at(positions, i, k);
            if x < lo[k] {
                lo[k] = x;
            }
            if x > hi[k] {
                hi[k] = x;
            }
        }
    }
    let size = js::or(len(sub(hi, lo)), 1.0);
    let tol = js::max(size * 2e-6, 1e-6);
    let mut v: Vec<V3> = Vec::new();
    let mut cells: HashMap<(i64, i64, i64), Vec<usize>> = HashMap::new();
    let mut id: HashMap<usize, usize> = HashMap::new();
    let mut vid = |i: usize, v: &mut Vec<V3>| -> usize {
        if let Some(&k) = id.get(&i) {
            return k;
        }
        let p = [pos_at(positions, i, 0), pos_at(positions, i, 1), pos_at(positions, i, 2)];
        let c = [(p[0] / (tol * 4.0)).floor() as i64, (p[1] / (tol * 4.0)).floor() as i64, (p[2] / (tol * 4.0)).floor() as i64];
        let mut found: Option<usize> = None;
        'o: for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    if let Some(list) = cells.get(&(c[0] + dx, c[1] + dy, c[2] + dz)) {
                        for &j in list {
                            if len(sub(v[j], p)) <= tol {
                                found = Some(j);
                                break 'o;
                            }
                        }
                    }
                }
            }
        }
        let f = match found {
            Some(f) => f,
            None => {
                let f = v.len();
                v.push(p);
                cells.entry((c[0], c[1], c[2])).or_default().push(f);
                f
            }
        };
        id.insert(i, f);
        f
    };
    let mut t: Vec<[usize; 3]> = Vec::new();
    let mut i = 0;
    while i + 2 < indices.len() {
        let tri = [vid(indices[i], &mut v), vid(indices[i + 1], &mut v), vid(indices[i + 2], &mut v)];
        i += 3;
        if tri[0] == tri[1] || tri[1] == tri[2] || tri[0] == tri[2] {
            continue;
        }
        let n = cross(sub(v[tri[1]], v[tri[0]]), sub(v[tri[2]], v[tri[0]]));
        if len(n) < size * size * 1e-12 {
            continue;
        }
        t.push(tri);
    }
    Welded { v, t, size }
}

#[derive(Clone, Copy)]
struct Use {
    f: usize,
    a: usize,
    b: usize,
}
/// Edge → its uses, in the order the edges were first met.
struct EdgeMap {
    order: Vec<(usize, usize)>,
    uses: HashMap<(usize, usize), Vec<Use>>,
}
fn edge_map(t: &[[usize; 3]]) -> EdgeMap {
    let mut m = EdgeMap { order: Vec::new(), uses: HashMap::new() };
    for (f, tr) in t.iter().enumerate() {
        for k in 0..3 {
            let (a, b) = (tr[k], tr[(k + 1) % 3]);
            let key = ek(a, b);
            if !m.uses.contains_key(&key) {
                m.order.push(key);
            }
            m.uses.entry(key).or_default().push(Use { f, a, b });
        }
    }
    m
}

fn orient(v: &[V3], t: &mut [[usize; 3]]) {
    let e = edge_map(t);
    let mut seen = vec![false; t.len()];
    for s in 0..t.len() {
        if seen[s] {
            continue;
        }
        let mut part = vec![s];
        seen[s] = true;
        let mut closed = true;
        let mut q = 0;
        while q < part.len() {
            let f = part[q];
            q += 1;
            let tr = t[f];
            for k in 0..3 {
                let (a, b) = (tr[k], tr[(k + 1) % 3]);
                let u = &e.uses[&ek(a, b)];
                if u.len() != 2 {
                    closed = false;
                    continue;
                }
                let g = if u[0].f == f { u[1].f } else { u[0].f };
                if seen[g] {
                    continue;
                }
                let ug = t[g];
                for m in 0..3 {
                    if ug[m] == a && ug[(m + 1) % 3] == b {
                        t[g] = [ug[0], ug[2], ug[1]];
                        break;
                    }
                }
                seen[g] = true;
                part.push(g);
            }
        }
        if closed {
            let mut vol = 0.0;
            for &f in &part {
                vol += dot(v[t[f][0]], cross(v[t[f][1]], v[t[f][2]]));
            }
            if vol < 0.0 {
                for &f in &part {
                    t[f] = [t[f][0], t[f][2], t[f][1]];
                }
            }
        }
    }
}

struct Flat {
    tris: Vec<usize>,
    n: V3,
    area: f64,
    surface: usize,
}
struct NEdge {
    key: (usize, usize),
    a: usize,
    b: usize,
    f: usize,
    g: Option<usize>,
    convex: bool,
    smooth: bool,
    w: f64,
}
struct Model {
    flats: Vec<Flat>,
    edges: Vec<NEdge>,
    fid: Vec<usize>,
}

fn faces(v: &[V3], t: &[[usize; 3]], size: f64) -> Model {
    let e = edge_map(t);
    let n: Vec<V3> = t.iter().map(|tr| unit(cross(sub(v[tr[1]], v[tr[0]]), sub(v[tr[2]], v[tr[0]])))).collect();
    let mut fid: Vec<Option<usize>> = vec![None; t.len()];
    let mut flats: Vec<Flat> = Vec::new();
    for s in 0..t.len() {
        if fid[s].is_some() {
            continue;
        }
        let id = flats.len();
        let mut list = vec![s];
        let (nn0, p0) = (n[s], v[t[s][0]]);
        fid[s] = Some(id);
        let mut q = 0;
        while q < list.len() {
            let tr = t[list[q]];
            for k in 0..3 {
                let u = &e.uses[&ek(tr[k], tr[(k + 1) % 3])];
                if u.len() != 2 {
                    continue;
                }
                let g = if u[0].f == list[q] { u[1].f } else { u[0].f };
                if fid[g].is_some() || angle(nn0, n[g]) > FLAT || t[g].iter().any(|&vv| dot(sub(v[vv], p0), nn0).abs() > size * 2e-5) {
                    continue;
                }
                fid[g] = Some(id);
                list.push(g);
            }
            q += 1;
        }
        let mut area = 0.0;
        let mut nn = [0.0; 3];
        for &f in &list {
            let c = cross(sub(v[t[f][1]], v[t[f][0]]), sub(v[t[f][2]], v[t[f][0]]));
            area += len(c) / 2.0;
            for k in 0..3 {
                nn[k] += c[k];
            }
        }
        flats.push(Flat { tris: list, n: unit(nn), area, surface: 0 });
    }
    let fid: Vec<usize> = fid.into_iter().map(|x| x.unwrap_or(0)).collect();
    let mut edges: Vec<NEdge> = Vec::new();
    for key in &e.order {
        let u = &e.uses[key];
        if u.len() == 2 {
            let (f, g) = (fid[u[0].f], fid[u[1].f]);
            if f == g {
                continue;
            }
            let (a, b) = (u[0].a, u[0].b);
            let w = t[u[1].f].iter().copied().find(|&x| x != a && x != b);
            let th = angle(flats[f].n, flats[g].n);
            let convex = match w {
                Some(w) => dot(sub(v[w], v[a]), flats[f].n) < 0.0,
                None => false,
            };
            edges.push(NEdge { key: *key, a, b, f, g: Some(g), convex, smooth: th <= SMOOTH, w: 0.0 });
        } else {
            for x in u {
                edges.push(NEdge { key: *key, a: x.a, b: x.b, f: fid[x.f], g: None, convex: false, smooth: false, w: 0.0 });
            }
        }
    }
    let mut up: Vec<usize> = (0..flats.len()).collect();
    fn root(up: &mut [usize], mut i: usize) -> usize {
        while up[i] != i {
            up[i] = up[up[i]];
            i = up[i];
        }
        i
    }
    for ed in &edges {
        if let (Some(g), true) = (ed.g, ed.smooth) {
            let (rf, rg) = (root(&mut up, ed.f), root(&mut up, g));
            up[rf] = rg;
        }
    }
    for i in 0..flats.len() {
        let r = root(&mut up, i);
        flats[i].surface = r;
    }
    Model { flats, edges, fid }
}

struct Curving {
    doubly: HashSet<usize>,
    stretch: f64,
}
fn curving(v: &[V3], t: &[[usize; 3]], m: &Model) -> Curving {
    let mut rim: HashSet<usize> = HashSet::new();
    for e in &m.edges {
        if e.g.is_none() || !e.smooth {
            rim.insert(e.a);
            rim.insert(e.b);
        }
    }
    let mut sum: Vec<(usize, f64)> = Vec::new();
    let mut sum_at: HashMap<usize, usize> = HashMap::new();
    let mut normal: HashMap<(usize, usize), V3> = HashMap::new();
    let mut owner: HashMap<usize, usize> = HashMap::new();
    for (i, tr) in t.iter().enumerate() {
        let s = m.flats[m.fid[i]].surface;
        let n = cross(sub(v[tr[1]], v[tr[0]]), sub(v[tr[2]], v[tr[0]]));
        for k in 0..3 {
            let vv = tr[k];
            let a = angle(sub(v[tr[(k + 1) % 3]], v[vv]), sub(v[tr[(k + 2) % 3]], v[vv]));
            match sum_at.get(&vv) {
                Some(&x) => sum[x].1 += a,
                None => {
                    sum_at.insert(vv, sum.len());
                    sum.push((vv, 0.0 + a));
                }
            }
            owner.insert(vv, s);
            let mm = normal.entry((vv, s)).or_insert([0.0; 3]);
            *mm = [mm[0] + n[0], mm[1] + n[1], mm[2] + n[2]];
        }
    }
    let mut doubly = HashSet::new();
    for (vv, a) in &sum {
        if !rim.contains(vv) && (2.0 * std::f64::consts::PI - a).abs() > 3e-4 {
            if let Some(o) = owner.get(vv) {
                doubly.insert(*o);
            }
        }
    }
    let mut stretch = 0.0f64;
    for (i, tr) in t.iter().enumerate() {
        let s = m.flats[m.fid[i]].surface;
        for k in 0..3 {
            let (Some(a), Some(b)) = (normal.get(&(tr[k], s)), normal.get(&(tr[(k + 1) % 3], s))) else { continue };
            let h = angle(*a, *b) / 2.0;
            if h > 1e-6 && h < 1.4 {
                stretch = js::max(stretch, h / fd_sin(h) - 1.0);
            }
        }
    }
    Curving { doubly, stretch }
}

fn weights(v: &[V3], m: &mut Model, doubly: &HashSet<usize>, size: f64) {
    let mut order: Vec<usize> = Vec::new();
    let mut by_s: HashMap<usize, Vec<usize>> = HashMap::new();
    for (i, e) in m.edges.iter().enumerate() {
        if e.g.is_some() && e.smooth && doubly.contains(&m.flats[e.f].surface) {
            let s = m.flats[e.f].surface;
            if !by_s.contains_key(&s) {
                order.push(s);
            }
            by_s.entry(s).or_default().push(i);
        }
    }
    for e in &mut m.edges {
        e.w = if e.smooth { 1.0 } else { 3.0 };
    }
    for s in order {
        let list = &by_s[&s];
        let dirs: Vec<V3> = list.iter().map(|&i| unit(sub(v[m.edges[i].b], v[m.edges[i].a]))).collect();
        let mut axis = 2;
        let mut best: i64 = -1;
        for k in 0..3 {
            let n = dirs.iter().filter(|d| d[k].abs() < 0.03).count() as i64;
            if n > best {
                best = n;
                axis = k;
            }
        }
        let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
        for &i in list {
            for vv in [m.edges[i].a, m.edges[i].b] {
                lo = js::min(lo, v[vv][axis]);
                hi = js::max(hi, v[vv][axis]);
            }
        }
        let mid = (lo + hi) / 2.0;
        for (k, &i) in list.iter().enumerate() {
            let (a, b) = (m.edges[i].a, m.edges[i].b);
            m.edges[i].w =
                if dirs[k][axis].abs() < 0.03 { 1.0 } else { 2.0 + js::min(0.9, ((v[a][axis] + v[b][axis]) / 2.0 - mid).abs() / size) };
        }
    }
}

// ---------------------------------------------------------------- the flat side

/// Point arena: a laid-down vertex is compared by its number, as the JavaScript compares the arrays.
#[derive(Default)]
struct Arena(Vec<P2>);
impl Arena {
    fn add(&mut self, p: P2) -> usize {
        self.0.push(p);
        self.0.len() - 1
    }
    fn at(&self, i: usize) -> P2 {
        self.0[i]
    }
}

/// A face's vertices in its own plane: (vertex, arena number) in the order first met.
struct Local {
    list: Vec<(usize, usize)>,
    at: HashMap<usize, usize>,
}
fn local(v: &[V3], t: &[[usize; 3]], flat: &Flat, ar: &mut Arena) -> Local {
    let n = flat.n;
    let o = v[t[flat.tris[0]][0]];
    let e1 = unit(sub(v[t[flat.tris[0]][1]], o));
    let e2 = cross(n, e1);
    let mut l = Local { list: Vec::new(), at: HashMap::new() };
    for &f in &flat.tris {
        for &vv in &t[f] {
            if !l.at.contains_key(&vv) {
                let q = sub(v[vv], o);
                let id = ar.add([dot(q, e1), dot(q, e2)]);
                l.at.insert(vv, id);
                l.list.push((vv, id));
            }
        }
    }
    l
}

fn tri_overlap(p: &Tri, q: &Tri, eps: f64) -> bool {
    for t in [p, q] {
        for i in 0..3 {
            let (a, b) = (t[i], t[(i + 1) % 3]);
            let l = d2(a, b);
            if l < 1e-12 {
                continue;
            }
            let (nx, ny) = (-(b[1] - a[1]) / l, (b[0] - a[0]) / l);
            let (mut p0, mut p1, mut q0, mut q1) = (f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY);
            for vv in p {
                let s = vv[0] * nx + vv[1] * ny;
                p0 = js::min(p0, s);
                p1 = js::max(p1, s);
            }
            for vv in q {
                let s = vv[0] * nx + vv[1] * ny;
                q0 = js::min(q0, s);
                q1 = js::max(q1, s);
            }
            if p1 <= q0 + eps || q1 <= p0 + eps {
                return false;
            }
        }
    }
    true
}

struct Sheet {
    cell: f64,
    eps: f64,
    cells: HashMap<(i64, i64), Vec<Tri>>,
    big: Vec<Tri>,
}
impl Sheet {
    fn new(cell: f64, eps: f64) -> Sheet {
        Sheet { cell, eps, cells: HashMap::new(), big: Vec::new() }
    }
    fn keys(&self, t: &Tri) -> Option<Vec<(i64, i64)>> {
        let xs = [t[0][0], t[1][0], t[2][0]];
        let ys = [t[0][1], t[1][1], t[2][1]];
        let c = self.cell;
        let mn = |a: [f64; 3]| js::min(js::min(a[0], a[1]), a[2]);
        let mx = |a: [f64; 3]| js::max(js::max(a[0], a[1]), a[2]);
        let (x0, x1, y0, y1) =
            ((mn(xs) / c).floor() as i64, (mx(xs) / c).floor() as i64, (mn(ys) / c).floor() as i64, (mx(ys) / c).floor() as i64);
        if (x1 - x0 + 1) * (y1 - y0 + 1) > 200 {
            return None;
        }
        let mut out = Vec::new();
        for x in x0..=x1 {
            for y in y0..=y1 {
                out.push((x, y));
            }
        }
        Some(out)
    }
    fn hits(&self, t: &Tri) -> bool {
        let k = self.keys(t);
        let test = |u: &Tri| tri_overlap(t, u, self.eps);
        if self.big.iter().any(test) {
            return true;
        }
        match k {
            None => self.cells.values().any(|l| l.iter().any(test)),
            Some(k) => k.iter().any(|key| self.cells.get(key).is_some_and(|l| l.iter().any(test))),
        }
    }
    fn add(&mut self, t: Tri) {
        match self.keys(&t) {
            None => self.big.push(t),
            Some(k) => {
                for key in k {
                    self.cells.entry(key).or_default().push(t);
                }
            }
        }
    }
}

#[derive(Clone, Copy)]
struct Cand {
    w: f64,
    n: f64,
    e: usize,
    to: usize,
    from: usize,
}
#[derive(Default)]
struct Heap {
    a: Vec<Cand>,
}
impl Heap {
    fn less(x: &Cand, y: &Cand) -> bool {
        x.w < y.w || (x.w == y.w && x.n < y.n)
    }
    fn push(&mut self, x: Cand) {
        self.a.push(x);
        let mut i = self.a.len() - 1;
        while i > 0 {
            let p = (i - 1) >> 1;
            if !Heap::less(&self.a[i], &self.a[p]) {
                break;
            }
            self.a.swap(i, p);
            i = p;
        }
    }
    fn pop(&mut self) -> Option<Cand> {
        if self.a.is_empty() {
            return None;
        }
        let top = self.a[0];
        let last = self.a.pop()?;
        if !self.a.is_empty() {
            self.a[0] = last;
            let mut i = 0;
            loop {
                let mut m = i;
                let l = 2 * i + 1;
                let r = l + 1;
                if l < self.a.len() && Heap::less(&self.a[l], &self.a[m]) {
                    m = l;
                }
                if r < self.a.len() && Heap::less(&self.a[r], &self.a[m]) {
                    m = r;
                }
                if m == i {
                    break;
                }
                self.a.swap(i, m);
                i = m;
            }
        }
        Some(top)
    }
}

/// A face laid down: vertex → arena number, and its depth.
#[derive(Clone)]
struct Placed {
    at: HashMap<usize, usize>,
    depth: f64,
}
struct PieceR {
    members: Vec<usize>,
    sheet: Sheet,
}
struct Spread {
    at: Vec<Option<Placed>>,
    piece: Vec<usize>,
    pieces: Vec<PieceR>,
    joined: HashSet<usize>,
}

fn spread(v: &[V3], t: &[[usize; 3]], m: &Model, cut: &HashSet<String>, join: &HashSet<String>, size: f64, ar: &mut Arena) -> Spread {
    let locals: Vec<Local> = m.flats.iter().map(|f| local(v, t, f, ar)).collect();
    let mut by_face: Vec<Vec<usize>> = vec![Vec::new(); m.flats.len()];
    for (i, e) in m.edges.iter().enumerate() {
        if let Some(g) = e.g {
            if !cut.contains(&key_str(e.key)) {
                by_face[e.f].push(i);
                by_face[g].push(i);
            }
        }
    }
    let mut total = 0.0;
    let mut count = 0.0;
    for e in &m.edges {
        total += len(sub(v[e.a], v[e.b]));
        count += 1.0;
    }
    let cell = js::max(total / js::max(1.0, count) * 2.0, size / 200.0);
    let eps = size * 2e-6;
    let nf = m.flats.len();
    let mut at: Vec<Option<Placed>> = vec![None; nf];
    let mut piece: Vec<usize> = vec![usize::MAX; nf];
    let mut joined: HashSet<usize> = HashSet::new();
    let mut pieces: Vec<PieceR> = Vec::new();
    let mut order: Vec<usize> = (0..nf).collect();
    js::sort_by(&mut order, |&a, &b| js::or(m.flats[b].area - m.flats[a].area, a as f64 - b as f64));
    let mut n = 0.0f64;
    for seed in order {
        if at[seed].is_some() {
            continue;
        }
        let id = pieces.len();
        let mut sheet = Sheet::new(cell, eps);
        let mut members: Vec<usize> = Vec::new();
        let mut heap = Heap::default();
        let put = |f: usize,
                   pos: Placed,
                   at: &mut Vec<Option<Placed>>,
                   piece: &mut Vec<usize>,
                   sheet: &mut Sheet,
                   heap: &mut Heap,
                   members: &mut Vec<usize>,
                   n: &mut f64,
                   ar: &Arena| {
            for &tt in &m.flats[f].tris {
                let tri: Tri = [ar.at(pos.at[&t[tt][0]]), ar.at(pos.at[&t[tt][1]]), ar.at(pos.at[&t[tt][2]])];
                sheet.add(tri);
            }
            let depth = pos.depth;
            at[f] = Some(pos);
            piece[f] = id;
            members.push(f);
            for &ei in &by_face[f] {
                let e = &m.edges[ei];
                let g = if e.f == f { e.g.unwrap_or(f) } else { e.f };
                if at[g].is_none() {
                    let w = if join.contains(&key_str(e.key)) { 0.0 } else { e.w };
                    heap.push(Cand { w, n: (depth + 1.0) * 1e7 + *n, e: ei, from: f, to: g });
                    *n += 1.0;
                }
            }
        };
        put(seed, Placed { at: locals[seed].at.clone(), depth: 0.0 }, &mut at, &mut piece, &mut sheet, &mut heap, &mut members, &mut n, ar);
        while let Some(c) = heap.pop() {
            if at[c.to].is_some() {
                continue;
            }
            let loc = &locals[c.to];
            let Some(p) = at[c.from].clone() else { continue };
            let e = &m.edges[c.e];
            let (Some(&ia), Some(&ib), Some(&iqa), Some(&iqb)) = (p.at.get(&e.a), p.at.get(&e.b), loc.at.get(&e.a), loc.at.get(&e.b))
            else {
                continue;
            };
            let (a, b, qa, qb) = (ar.at(ia), ar.at(ib), ar.at(iqa), ar.at(iqb));
            let turn = libm::atan2(b[1] - a[1], b[0] - a[0]) - libm::atan2(qb[1] - qa[1], qb[0] - qa[0]);
            let (co, si) = (fd_cos(turn), fd_sin(turn));
            let mut pos = Placed { at: HashMap::new(), depth: 0.0 };
            for &(vv, qid) in &loc.list {
                let q = ar.at(qid);
                let (x, y) = (q[0] - qa[0], q[1] - qa[1]);
                let id2 = ar.add([a[0] + x * co - y * si, a[1] + x * si + y * co]);
                pos.at.insert(vv, id2);
            }
            let blocked = m.flats[c.to].tris.iter().any(|&tt| {
                let tri: Tri = [ar.at(pos.at[&t[tt][0]]), ar.at(pos.at[&t[tt][1]]), ar.at(pos.at[&t[tt][2]])];
                sheet.hits(&tri)
            });
            if blocked {
                continue;
            }
            pos.depth = p.depth + 1.0;
            joined.insert(c.e);
            put(c.to, pos, &mut at, &mut piece, &mut sheet, &mut heap, &mut members, &mut n, ar);
        }
        pieces.push(PieceR { members, sheet });
    }
    Spread { at, piece, pieces, joined }
}

fn pairs(v: &[V3], m: &Model, joined: &HashSet<usize>) -> Vec<Vec<usize>> {
    let cuts: Vec<usize> = (0..m.edges.len()).filter(|&i| m.edges[i].g.is_some() && !joined.contains(&i)).collect();
    let mut at_v: HashMap<usize, Vec<usize>> = HashMap::new();
    for &i in &cuts {
        for vv in [m.edges[i].a, m.edges[i].b] {
            at_v.entry(vv).or_default().push(i);
        }
    }
    let sig = |i: usize| -> (usize, usize) {
        let e = &m.edges[i];
        let (x, y) = (m.flats[e.f].surface, m.flats[e.g.unwrap_or(e.f)].surface);
        (x.min(y), x.max(y))
    };
    let next = |e: usize, vv: usize| -> Option<usize> {
        let ee = &m.edges[e];
        let u = sub(v[vv], v[if ee.a == vv { ee.b } else { ee.a }]);
        let l: Vec<usize> = at_v[&vv]
            .iter()
            .copied()
            .filter(|&o| {
                let oe = &m.edges[o];
                o != e && sig(o) == sig(e) && angle(u, sub(v[if oe.a == vv { oe.b } else { oe.a }], v[vv])) < SMOOTH
            })
            .collect();
        if l.len() == 1 { Some(l[0]) } else { None }
    };
    let mut done: HashSet<usize> = HashSet::new();
    let mut chains: Vec<Vec<usize>> = Vec::new();
    for &s in &cuts {
        if done.contains(&s) {
            continue;
        }
        let mut chain = vec![s];
        done.insert(s);
        for (start, front) in [(m.edges[s].b, false), (m.edges[s].a, true)] {
            let (mut e, mut vv) = (s, start);
            loop {
                let Some(o) = next(e, vv) else { break };
                if done.contains(&o) {
                    break;
                }
                done.insert(o);
                if front {
                    chain.insert(0, o);
                } else {
                    chain.push(o);
                }
                vv = if m.edges[o].a == vv { m.edges[o].b } else { m.edges[o].a };
                e = o;
            }
        }
        chains.push(chain);
    }
    chains
}

#[derive(Clone, Copy)]
struct Seg {
    p: usize,
    q: usize,
    piece: usize,
}
fn runs(segs: &[Seg], ar: &Arena) -> Vec<Vec<Seg>> {
    let eq = |a: usize, b: usize| d2(ar.at(a), ar.at(b)) < 1e-3;
    let mut out = Vec::new();
    let mut left: Vec<Seg> = segs.to_vec();
    while !left.is_empty() {
        let mut run = vec![left.remove(0)];
        let mut grew = true;
        while grew {
            grew = false;
            for i in 0..left.len() {
                let s = left[i];
                if s.piece != run[0].piece {
                    continue;
                }
                if eq(s.p, run[run.len() - 1].q) {
                    run.push(s);
                } else if eq(s.q, run[0].p) {
                    run.insert(0, s);
                } else {
                    continue;
                }
                left.remove(i);
                grew = true;
                break;
            }
        }
        out.push(run);
    }
    out
}

struct Tab {
    outer: Vec<P2>,
    tris: Vec<Tri>,
}
fn tab_shape(pts: &[P2], w: f64, shape: &str) -> Tab {
    let n = pts.len();
    let mut cum = vec![0.0];
    for i in 1..n {
        let prev = cum[i - 1];
        cum.push(prev + d2(pts[i - 1], pts[i]));
    }
    let l_tot = cum[n - 1];
    let w = js::min(w, l_tot * 0.6);
    let normal = |i: usize| -> P2 {
        let (a, b) = (pts[i], pts[i + 1]);
        let l = js::or(d2(a, b), 1.0);
        [(b[1] - a[1]) / l, -(b[0] - a[0]) / l]
    };
    let along = |x: f64| -> (P2, P2) {
        let mut i = 0;
        while i + 2 < n && cum[i + 1] < x {
            i += 1;
        }
        let f = (x - cum[i]) / js::or(cum[i + 1] - cum[i], 1.0);
        let (a, b) = (pts[i], pts[i + 1]);
        ([a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f], normal(i))
    };
    let off = |x: f64, d: f64| -> P2 {
        let q = along(x);
        [q.0[0] + q.1[0] * d, q.0[1] + q.1[1] * d]
    };
    let inset = if shape == "triangle" {
        l_tot / 2.0
    } else if shape == "square" {
        0.0
    } else {
        js::min(w, l_tot * 0.4)
    };
    let mut xs: Vec<f64> = cum.clone();
    xs.push(inset);
    xs.push(l_tot - inset);
    js::sort_by(&mut xs, |a, b| a - b);
    xs.dedup_by(|a, b| a == b);
    let high = |x: f64| if inset > 0.0 { w * js::min(js::min(1.0, x / inset), (l_tot - x) / inset) } else { w };
    let low: Vec<P2> = xs.iter().map(|&x| along(x).0).collect();
    let top: Vec<P2> = xs.iter().map(|&x| off(x, high(x))).collect();
    let mut outer = vec![pts[0]];
    for p in top.iter().copied().chain(std::iter::once(pts[n - 1])) {
        if d2(p, outer[outer.len() - 1]) > 1e-9 {
            outer.push(p);
        }
    }
    let area = |a: P2, b: P2, c: P2| ((b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1])).abs();
    let mut tris = Vec::new();
    for k in 0..xs.len().saturating_sub(1) {
        for t in [[low[k], top[k], top[k + 1]], [low[k], top[k + 1], low[k + 1]]] {
            if area(t[0], t[1], t[2]) > 1e-9 {
                tris.push(t);
            }
        }
    }
    Tab { outer, tris }
}

fn pkey(p: P2) -> (i64, i64) {
    (js::round(p[0] * 1e4) as i64, js::round(p[1] * 1e4) as i64)
}
fn chain_lines(segs: &[[P2; 2]]) -> Vec<NetLine> {
    let mut at: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    for (i, s) in segs.iter().enumerate() {
        for p in s {
            at.entry(pkey(*p)).or_default().push(i);
        }
    }
    let mut used = vec![false; segs.len()];
    let mut out = Vec::new();
    for i in 0..segs.len() {
        if used[i] {
            continue;
        }
        used[i] = true;
        let mut pts = vec![segs[i][0], segs[i][1]];
        for _ in 0..2 {
            loop {
                let p = pts[pts.len() - 1];
                let k = pkey(p);
                let Some(j) = at.get(&k).and_then(|l| l.iter().copied().find(|&x| !used[x])) else { break };
                used[j] = true;
                pts.push(if pkey(segs[j][0]) == k { segs[j][1] } else { segs[j][0] });
            }
            pts.reverse();
        }
        let closed = pts.len() > 3 && pkey(pts[0]) == pkey(pts[pts.len() - 1]);
        if closed {
            pts.pop();
        }
        out.push(NetLine { pts, closed });
    }
    out
}

#[derive(Default)]
struct OutPiece {
    cut: Vec<[P2; 2]>,
    fold: Vec<[P2; 2]>,
    valley: Vec<[P2; 2]>,
    bend: Vec<[P2; 2]>,
    texts: Vec<NetText>,
    edges: Vec<NetEdge>,
}

/// `unfoldNet(mesh, opts)`.
pub fn unfold_net(mesh: &NetMesh, opts: &NetOpts) -> Result<Net, Fail> {
    if mesh.indices.len() < 3 {
        return Err(Fail::new("nurbs.err.net_empty"));
    }
    if mesh.indices.len() / 3 > NET_MAX_TRIS {
        return Err(Fail::with(
            "nurbs.err.net_big",
            vec![("n", FailVar::Num(js::round(mesh.indices.len() as f64 / 3.0))), ("max", FailVar::Num(NET_MAX_TRIS as f64))],
        ));
    }
    let Welded { v, mut t, size } = weld(&mesh.positions, &mesh.indices);
    if t.is_empty() {
        return Err(Fail::new("nurbs.err.net_empty"));
    }
    orient(&v, &mut t);
    let mut m = faces(&v, &t, size);
    let cv = curving(&v, &t, &m);
    weights(&v, &mut m, &cv.doubly, size);
    let mut ar = Arena::default();
    let cut: HashSet<String> = opts.cut.iter().cloned().collect();
    let join: HashSet<String> = opts.join.iter().cloned().collect();
    let mut r = spread(&v, &t, &m, &cut, &join, size, &mut ar);
    let chains = pairs(&v, &m, &r.joined);
    let flipped: HashSet<String> = opts.flip.iter().cloned().collect();
    let surfaces: HashSet<usize> = m.flats.iter().map(|f| f.surface).collect();
    let mut stats = NetStats {
        surfaces: surfaces.len(),
        faces: m.flats.len(),
        pieces: r.pieces.len(),
        folds: 0,
        valleys: 0,
        bends: 0,
        pairs: chains.len(),
        tabs: 0,
        open: 0,
        tabs_left_out: 0,
        untabbed: 0.0,
        doubly: !cv.doubly.is_empty(),
        stretch: cv.stretch,
    };
    let mut out: Vec<OutPiece> = r.pieces.iter().map(|_| OutPiece::default()).collect();
    let side = |ei: usize, f: usize, r: &Spread| -> Option<Seg> {
        let e = &m.edges[ei];
        let pos = r.at[f].as_ref()?;
        let fwd = f == e.f;
        Some(Seg { p: *pos.at.get(if fwd { &e.a } else { &e.b })?, q: *pos.at.get(if fwd { &e.b } else { &e.a })?, piece: r.piece[f] })
    };
    for (ei, e) in m.edges.iter().enumerate() {
        match e.g {
            None => {
                let Some(s) = side(ei, e.f, &r) else { continue };
                stats.open += 1;
                let (p, q) = (ar.at(s.p), ar.at(s.q));
                out[s.piece].cut.push([p, q]);
                out[s.piece].edges.push(NetEdge { key: key_str(e.key), pair: None, a: p, b: q, state: "open", smooth: None });
            }
            Some(_) if r.joined.contains(&ei) => {
                let Some(s) = side(ei, e.f, &r) else { continue };
                let (p, q) = (ar.at(s.p), ar.at(s.q));
                let o = &mut out[s.piece];
                o.edges.push(NetEdge { key: key_str(e.key), pair: None, a: p, b: q, state: "fold", smooth: Some(e.smooth) });
                if e.smooth {
                    stats.bends += 1;
                    if opts.bends {
                        o.bend.push([p, q]);
                    }
                } else if e.convex {
                    stats.folds += 1;
                    o.fold.push([p, q]);
                } else {
                    stats.folds += 1;
                    stats.valleys += 1;
                    o.valley.push([p, q]);
                }
            }
            _ => {}
        }
    }
    let th = js::max(1.5, js::min(4.0, size / 60.0));
    for (ci, chain) in chains.iter().enumerate() {
        let num = (ci + 1).to_string();
        let mut keys: Vec<String> = chain.iter().map(|&e| key_str(m.edges[e].key)).collect();
        keys.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
        let pair_key = keys[0].clone();
        let sides: [Vec<Seg>; 2] = [
            chain.iter().filter_map(|&e| side(e, m.edges[e].f, &r)).collect(),
            chain.iter().filter_map(|&e| m.edges[e].g.and_then(|g| side(e, g, &r))).collect(),
        ];
        let mut tab_side: i64 = -1;
        let mut tabbed: HashSet<(i64, usize)> = HashSet::new();
        if opts.tabs {
            let order: [usize; 2] = if flipped.contains(&pair_key) { [1, 0] } else { [0, 1] };
            let plan = |k: usize, ar: &Arena, r: &Spread| -> (Vec<(Vec<usize>, Tab, usize)>, usize) {
                let mut list: Vec<(Vec<usize>, Tab, usize)> = Vec::new();
                let mut missing = 0usize;
                let fit = |segs: &[Seg], list: &mut Vec<(Vec<usize>, Tab, usize)>| -> bool {
                    let ids: Vec<usize> = std::iter::once(segs[0].p).chain(segs.iter().map(|s| s.q)).collect();
                    let pts: Vec<P2> = ids.iter().map(|&i| ar.at(i)).collect();
                    let sheet = &r.pieces[segs[0].piece].sheet;
                    for w in [opts.tab_width, opts.tab_width / 2.0, opts.tab_width / 4.0] {
                        let tb = tab_shape(&pts, w, &opts.tab_shape);
                        if !tb.tris.iter().any(|tr| sheet.hits(tr)) {
                            list.push((ids, tb, segs[0].piece));
                            return true;
                        }
                    }
                    false
                };
                for run in runs(&sides[k], ar) {
                    let lens: Vec<f64> = run.iter().map(|s| d2(ar.at(s.p), ar.at(s.q))).collect();
                    let l_all: f64 = lens.iter().fold(0.0, |a, b| a + b);
                    let parts =
                        if run.len() > 1 { js::max(1.0, js::min(run.len() as f64, (l_all / (opts.tab_width * 4.0)).floor())) } else { 1.0 };
                    let (mut acc, mut start) = (0.0, 0usize);
                    for i in 0..run.len() {
                        acc += lens[i];
                        if i == run.len() - 1 || (parts > 1.0 && acc >= l_all / parts - 1e-9) {
                            let segs = &run[start..=i];
                            if !fit(segs, &mut list) {
                                if segs.len() > 1 {
                                    for s in segs {
                                        if !fit(std::slice::from_ref(s), &mut list) {
                                            missing += 1;
                                        }
                                    }
                                } else {
                                    missing += 1;
                                }
                            }
                            start = i + 1;
                            acc = 0.0;
                        }
                    }
                }
                (list, missing)
            };
            let (first_list, first_missing) = plan(order[0], &ar, &r);
            let (mut chosen_k, mut chosen_list, mut chosen_missing) = (order[0], first_list, first_missing);
            if first_missing > 0 && !flipped.contains(&pair_key) {
                let (ol, om) = plan(order[1], &ar, &r);
                if om < first_missing {
                    chosen_k = order[1];
                    chosen_list = ol;
                    chosen_missing = om;
                }
            }
            stats.tabs_left_out += chosen_missing;
            tab_side = chosen_k as i64;
            let tab_runs = chosen_list;
            let whole: f64 = sides[chosen_k].iter().fold(0.0, |a, s| a + d2(ar.at(s.p), ar.at(s.q)));
            let covered: f64 = tab_runs.iter().fold(0.0, |a, (ids, _, _)| {
                a + ids.iter().enumerate().fold(0.0, |b, (i, &p)| b + if i > 0 { d2(ar.at(ids[i - 1]), ar.at(p)) } else { 0.0 })
            });
            stats.untabbed += whole - covered;
            for (ids, tb, piece) in &tab_runs {
                stats.tabs += 1;
                for i in 0..ids.len().saturating_sub(1) {
                    if let Some(ix) = sides[chosen_k].iter().position(|s| s.p == ids[i]) {
                        tabbed.insert((tab_side, ix));
                    }
                }
                for tri in &tb.tris {
                    r.pieces[*piece].sheet.add(*tri);
                }
                let o = &mut out[*piece];
                for i in 0..tb.outer.len().saturating_sub(1) {
                    if d2(tb.outer[i], tb.outer[i + 1]) > 1e-9 {
                        o.cut.push([tb.outer[i], tb.outer[i + 1]]);
                    }
                }
                for i in 0..ids.len().saturating_sub(1) {
                    o.fold.push([ar.at(ids[i]), ar.at(ids[i + 1])]);
                }
            }
        }
        for (k, list) in sides.iter().enumerate() {
            for (i, s) in list.iter().enumerate() {
                let o = &mut out[s.piece];
                let (p, q) = (ar.at(s.p), ar.at(s.q));
                if k as i64 != tab_side || !tabbed.contains(&(k as i64, i)) {
                    o.cut.push([p, q]);
                }
                o.edges.push(NetEdge {
                    key: key_str(m.edges[chain[i]].key),
                    pair: Some(pair_key.clone()),
                    a: p,
                    b: q,
                    state: "cut",
                    smooth: None,
                });
            }
            if !opts.numbers || list.is_empty() {
                continue;
            }
            let s = list[list.len() >> 1];
            let (p, q) = (ar.at(s.p), ar.at(s.q));
            let l = js::or(d2(p, q), 1.0);
            let h = js::min(th, js::max(0.8, l * 0.35));
            let (nx, ny) = (-(q[1] - p[1]) / l, (q[0] - p[0]) / l);
            out[s.piece].texts.push(NetText {
                at: [(p[0] + q[0]) / 2.0 + nx * h * 0.9, (p[1] + q[1]) / 2.0 + ny * h * 0.9],
                h,
                text: num.clone(),
            });
        }
    }
    let boxes: Vec<[f64; 4]> = out
        .iter()
        .map(|o| {
            let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
            let lines = o.cut.iter().chain(&o.fold).chain(&o.valley).chain(&o.bend).copied().chain(o.edges.iter().map(|e| [e.a, e.b]));
            for l in lines {
                for p in l {
                    x0 = js::min(x0, p[0]);
                    y0 = js::min(y0, p[1]);
                    x1 = js::max(x1, p[0]);
                    y1 = js::max(y1, p[1]);
                }
            }
            [x0, y0, x1, y1]
        })
        .collect();
    let gap = opts.gap;
    let area: f64 = boxes.iter().fold(0.0, |s, b| s + (b[2] - b[0] + gap) * (b[3] - b[1] + gap));
    let mut row_w = js::max(area.sqrt() * 1.4, f64::NEG_INFINITY);
    for b in &boxes {
        row_w = js::max(row_w, b[2] - b[0]);
    }
    let mut res = Net {
        pieces: Vec::new(),
        cut: Vec::new(),
        fold: Vec::new(),
        valley: Vec::new(),
        bend: Vec::new(),
        texts: Vec::new(),
        edges: Vec::new(),
        width: 0.0,
        height: 0.0,
        stats,
    };
    let (mut x, mut y, mut row_h) = (0.0f64, 0.0f64, 0.0f64);
    let mut order: Vec<usize> = (0..boxes.len()).collect();
    js::sort_by(&mut order, |&a, &b| js::or((boxes[b][3] - boxes[b][1]) - (boxes[a][3] - boxes[a][1]), a as f64 - b as f64));
    for i in order {
        let (b, o) = (boxes[i], &out[i]);
        let (w, h) = (b[2] - b[0], b[3] - b[1]);
        if x > 0.0 && x + w > row_w + 1e-6 {
            x = 0.0;
            y += row_h + gap;
            row_h = 0.0;
        }
        let (dx, dy) = (x - b[0], y - b[1]);
        let mv = |p: P2| -> P2 { [p[0] + dx, p[1] + dy] };
        for l in chain_lines(&o.cut) {
            res.cut.push(NetLine { pts: l.pts.iter().map(|p| mv(*p)).collect(), closed: l.closed });
        }
        for s in &o.fold {
            res.fold.push([mv(s[0]), mv(s[1])]);
        }
        for s in &o.valley {
            res.valley.push([mv(s[0]), mv(s[1])]);
        }
        for s in &o.bend {
            res.bend.push([mv(s[0]), mv(s[1])]);
        }
        for tx in &o.texts {
            res.texts.push(NetText { at: mv(tx.at), h: tx.h, text: tx.text.clone() });
        }
        for e in &o.edges {
            res.edges.push(NetEdge { a: mv(e.a), b: mv(e.b), ..e.clone() });
        }
        let surf: HashSet<usize> = r.pieces[i].members.iter().map(|&f| m.flats[f].surface).collect();
        res.pieces.push(NetPiece { faces: surf.len(), facets: r.pieces[i].members.len(), bbox: [x, y, x + w, y + h] });
        res.width = js::max(res.width, x + w);
        res.height = js::max(res.height, y + h);
        x += w + gap;
        row_h = js::max(row_h, h);
    }
    Ok(res)
}
