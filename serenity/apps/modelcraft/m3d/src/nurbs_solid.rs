//! nurbs/solid.js — cc-nurbs (0.9 DC.54): solids and sheets in a patch set. Ported from
//! `modelcraft-v0.17.0/app/nurbs/solid.js` (shipped unchanged by ModelCraft and PartCraft): sewing faces into one closed,
//! consistently oriented triangle mesh (`sew`, by the exact topology when a brep is given, by nearness otherwise), the
//! shell orientation (`inward`), the untrusted `solids` / `shells` readers, the sheet and solid id helpers and the
//! exactness questions on a solid. The operations that need the Boolean engines (`exact.js`, `freeform.js`, `sbool.js`,
//! `ssi.js`: `exactBoolean`, `surfaceBoolean`, `boolean`, `mesh`, `slab`, `measure`) and the primitives built on `doc.js`
//! (`box`, `cylinder`, `addSolid`, `addFaces`, `transform`, ...) are not ported: those modules are not in the Rust tree.

use std::collections::{HashMap, HashSet};

use crate::js;
use crate::nurbs_analytic::{self as an, Refuse};
use crate::nurbs_brep::{self as br, Brep, Item, Rec};
use crate::nurbs_surface as s;
use crate::nurbs_trim::{self as t, Fail, FailVar, TessOpts};
use crate::nurbs_vec as v;

type P3 = [f64; 3];

/// The default sewing tolerance (mm).
pub const TOL: f64 = 0.05;
/// The most solids (or sheets) a document keeps.
pub const MAX_SOLIDS: usize = 1000;
/// An exact result's display mesh volume may differ from the exact one by this many times area × tol.
pub const DISPLAY_VOL: f64 = 2.0;
/// The exact path's refusals that the surface path takes over by itself.
pub const SURFACE_WHY: [&str; 2] = ["surface_other", "edge_fitted"];
const LOOSE: f64 = 0.05;
const RETRY_FINER: [f64; 3] = [2.0, 4.0, 8.0];
const RETRY_TRIANGLES: usize = 60000;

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
    let mut s = 0.0;
    for i in 0..3 {
        s += a[i] * b[i];
    }
    s
}
fn cross(a: P3, b: P3) -> P3 {
    v::cross(a, b)
}
fn vlen(a: P3) -> f64 {
    dot(a, a).sqrt()
}
fn vdist(a: P3, b: P3) -> f64 {
    v::dist(&a, &b)
}
fn lerp(a: P3, b: P3, tt: f64) -> P3 {
    [a[0] + (b[0] - a[0]) * tt, a[1] + (b[1] - a[1]) * tt, a[2] + (b[2] - a[2]) * tt]
}

/// A map that iterates in insertion order (a JS `Map`).
#[derive(Clone, Debug)]
struct OrdMap<K: std::hash::Hash + Eq + Clone, V> {
    idx: HashMap<K, usize>,
    items: Vec<(K, V)>,
}
impl<K: std::hash::Hash + Eq + Clone, V> OrdMap<K, V> {
    fn new() -> Self {
        OrdMap { idx: HashMap::new(), items: Vec::new() }
    }
    fn get(&self, k: &K) -> Option<&V> {
        self.idx.get(k).map(|i| &self.items[*i].1)
    }
    fn entry_or(&mut self, k: K, mk: impl FnOnce() -> V) -> &mut V {
        let i = match self.idx.get(&k) {
            Some(i) => *i,
            None => {
                self.idx.insert(k.clone(), self.items.len());
                self.items.push((k, mk()));
                self.items.len() - 1
            }
        };
        &mut self.items[i].1
    }
    fn contains(&self, k: &K) -> bool {
        self.idx.contains_key(k)
    }
}

/// A union-find over vertex ids (`uf(n)`): `find` with path halving, `join` keeps the smaller id.
#[derive(Clone, Debug)]
pub struct Uf {
    p: Vec<usize>,
}
/// `uf(n)`.
pub fn uf(n: usize) -> Uf {
    Uf { p: (0..n).collect() }
}
impl Uf {
    pub fn find(&mut self, mut a: usize) -> usize {
        while self.p[a] != a {
            self.p[a] = self.p[self.p[a]];
            a = self.p[a];
        }
        a
    }
    pub fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.find(a), self.find(b));
        if a != b {
            self.p[a.max(b)] = a.min(b);
        }
    }
}

/// The box of a flat position list and its diagonal (at least 1e-9).
fn bbox_of(p: &[f64]) -> (P3, P3, f64) {
    let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for ch in p.chunks(3) {
        for k in 0..3 {
            if ch[k] < lo[k] {
                lo[k] = ch[k];
            }
            if ch[k] > hi[k] {
                hi[k] = ch[k];
            }
        }
    }
    (lo, hi, js::max(1e-9, js::hypot3(hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2])))
}

fn ekey(a: usize, b: usize) -> (usize, usize) {
    (a.min(b), a.max(b))
}

/// A face given to the sewing: its surface and trim, its id and the stretches of its edges held open (MW.1724).
#[derive(Clone, Debug)]
pub struct SewFace {
    pub item: Item,
    pub id: String,
    /// `openAt`: for the neighbouring face `id`, polylines along the edge held open.
    pub open_at: Option<Vec<(String, Vec<P3>)>>,
}

/// The options of [`sew`].
#[derive(Clone, Debug)]
pub struct SewOpts<'a> {
    pub tol: f64,
    pub weld: Option<f64>,
    pub gap: Option<f64>,
    pub brep: Option<&'a Brep>,
}
impl Default for SewOpts<'_> {
    fn default() -> Self {
        SewOpts { tol: TOL, weld: None, gap: None, brep: None }
    }
}

/// The sewn mesh.
#[derive(Clone, Debug)]
pub struct Sew {
    pub positions: Vec<f64>,
    pub tris: Vec<u32>,
    pub tri_face: Vec<u32>,
    pub corner_uv: Vec<f64>,
    pub flipped: Vec<bool>,
    pub closed: bool,
    pub open_edges: usize,
    pub non_manifold: usize,
    pub orientable: bool,
    pub max_gap: f64,
    pub volume: f64,
    pub area: f64,
    pub triangles: usize,
    pub tol: f64,
    pub weld: f64,
    pub gap: f64,
    /// `topology` or `nearness`.
    pub joined: &'static str,
}

struct Join {
    p: Vec<f64>,
    t3: Vec<usize>,
    tf: Vec<usize>,
    tuv: Vec<f64>,
}

#[derive(Clone, Copy, Debug)]
struct Ce {
    li: usize,
    k: usize,
    e: usize,
    fwd: bool,
}

struct PerFace {
    ces: Vec<Ce>,
    loop_len: Vec<usize>,
    cnt: HashMap<(usize, usize), usize>,
}

fn push_pt(np: &mut Vec<f64>, p: P3) -> usize {
    np.extend_from_slice(&p);
    np.len() / 3 - 1
}

/// The points to put on a boundary step of a face, a triangle's sides, and the fan that splits a triangle along them.
type Ins = Option<Vec<(usize, f64)>>;

#[allow(clippy::too_many_arguments)]
fn split_tri(ids: [usize; 3], uvs: [[f64; 2]; 3], ins: [Ins; 3], fi: usize, t3: &mut Vec<usize>, tf: &mut Vec<usize>, tuv: &mut Vec<f64>) {
    let k = ins.iter().position(|x| x.as_ref().is_some_and(|l| !l.is_empty()));
    let Some(k) = k else {
        if ids[0] == ids[1] || ids[1] == ids[2] || ids[0] == ids[2] {
            return;
        }
        t3.extend_from_slice(&ids);
        tf.push(fi);
        tuv.extend_from_slice(&[uvs[0][0], uvs[0][1], uvs[1][0], uvs[1][1], uvs[2][0], uvs[2][1]]);
        return;
    };
    let (i0, i1, i2) = (k, (k + 1) % 3, (k + 2) % 3);
    let mut chain: Vec<(usize, [f64; 2])> = vec![(ids[i0], uvs[i0])];
    if let Some(l) = &ins[k] {
        for q in l {
            chain.push((q.0, [uvs[i0][0] + (uvs[i1][0] - uvs[i0][0]) * q.1, uvs[i0][1] + (uvs[i1][1] - uvs[i0][1]) * q.1]));
        }
    }
    chain.push((ids[i1], uvs[i1]));
    for j in 0..chain.len() - 1 {
        let sides: [Ins; 3] =
            [None, if j + 2 == chain.len() { ins[i1].clone() } else { None }, if j == 0 { ins[i2].clone() } else { None }];
        split_tri([chain[j].0, chain[j + 1].0, ids[i2]], [chain[j].1, chain[j + 1].1, uvs[i2]], sides, fi, t3, tf, tuv);
    }
}

/// `topoJoin(brep, P, tri, tf, tuv, faceTris, size, tol, loose)`: the faces' triangles joined by the topology.
#[allow(clippy::too_many_arguments)]
fn topo_join(
    brep: &Brep,
    p: &[f64],
    tri: &[usize],
    tuv: &[f64],
    face_tris: &[Vec<usize>],
    size: f64,
    tol: f64,
    loose: f64,
) -> Result<Join, Refuse> {
    let tau = std::f64::consts::TAU;
    let g_t = js::max(2.0 * tol, 1e-6 * size);
    let m_t = js::min(tol / 4.0, 2e-5 * size);
    let mut np: Vec<f64> = p.to_vec();
    let nv = p.len() / 3;
    let mut canon: Vec<usize> = (0..nv).collect();
    let vid: Vec<usize> = brep.vertices.iter().map(|q| push_pt(&mut np, *q)).collect();
    let mut ept: Vec<Vec<(f64, usize)>> = vec![Vec::new(); brep.edges.len()];
    let mut where_: HashMap<usize, (Ce, f64)> = HashMap::new();
    let mut per_face: Vec<PerFace> = Vec::new();
    let pt = |i: usize| [p[i * 3], p[i * 3 + 1], p[i * 3 + 2]];
    for (fi, list) in face_tris.iter().enumerate() {
        let f = &brep.faces[fi];
        let mut ces: Vec<Ce> = Vec::new();
        let mut loop_len = Vec::new();
        for (li, lp) in f.loops.iter().enumerate() {
            loop_len.push(lp.len());
            for (k, ce) in lp.iter().enumerate() {
                ces.push(Ce { li, k, e: br::ce_edge(*ce), fwd: br::ce_fwd(*ce) });
            }
        }
        let uniq: HashSet<usize> = ces.iter().map(|c| c.e).collect();
        if uniq.len() != ces.len() {
            return Err(Refuse { why: "seam".into(), vars: vec![("at".into(), "join".into())] });
        }
        let mut cnt: HashMap<(usize, usize), usize> = HashMap::new();
        for &tt in list {
            for k in 0..3 {
                let (a, b) = (tri[tt * 3 + k], tri[tt * 3 + (k + 1) % 3]);
                *cnt.entry(ekey(a, b)).or_insert(0) += 1;
            }
        }
        struct Cand {
            j: usize,
            dist: f64,
            way: i32,
        }
        struct Step {
            a: usize,
            b: usize,
            pa: P3,
            pb: P3,
            cands: Vec<Cand>,
        }
        let mut steps: Vec<Step> = Vec::new();
        let mut bset: Vec<usize> = Vec::new();
        let mut bhas: HashSet<usize> = HashSet::new();
        let mut shorts: Vec<(usize, usize, P3, P3)> = Vec::new();
        for &tt in list {
            for k in 0..3 {
                let (a, b) = (tri[tt * 3 + k], tri[tt * 3 + (k + 1) % 3]);
                if cnt.get(&ekey(a, b)).copied() != Some(1) {
                    continue;
                }
                for x in [a, b] {
                    if bhas.insert(x) {
                        bset.push(x);
                    }
                }
                let (pa, pb) = (pt(a), pt(b));
                let d = sub(pb, pa);
                let len = vlen(d);
                if !(len > m_t) {
                    shorts.push((a, b, pa, pb));
                    continue;
                }
                let m = lerp(pa, pb, 0.5);
                let mut cands: Vec<Cand> = Vec::new();
                for (j, ce) in ces.iter().enumerate() {
                    let ed = &brep.edges[ce.e];
                    let dist = an::seg_dist(&ed.c, ed.t[0], ed.t[1], m);
                    if dist >= js::max(g_t, loose * len) {
                        continue;
                    }
                    let pr = an::in_range(&ed.c, an::cparam(&ed.c, m), ed.t[0], ed.t[1], 1e-9).unwrap_or(ed.t[0]);
                    let tg = an::cderiv(&ed.c, js::max(ed.t[0], js::min(ed.t[1], pr)));
                    let cos = dot(tg, d) / (vlen(tg) * len) * if ce.fwd { 1.0 } else { -1.0 };
                    if cos.abs() > 0.5 {
                        cands.push(Cand { j, dist, way: if cos > 0.0 { 1 } else { -1 } });
                    }
                }
                if !cands.is_empty() {
                    cands.sort_by(|x, y| cmp(x.dist - y.dist));
                    steps.push(Step { a, b, pa, pb, cands });
                }
            }
        }
        let mut vote = 0;
        for st in &steps {
            if st.cands.len() == 1 || st.cands[1].dist > 4.0 * st.cands[0].dist + m_t {
                vote += st.cands[0].way;
            }
        }
        let way = if vote >= 0 { 1 } else { -1 };
        let mut put = |vtx: usize, pp: P3, ce: Ce, where_: &mut HashMap<usize, (Ce, f64)>| {
            if where_.contains_key(&vtx) {
                return;
            }
            let ed = &brep.edges[ce.e];
            let mut tt = an::cparam(&ed.c, pp);
            let per = an::period(&ed.c);
            if per != 0.0 {
                tt += tau * ((ed.t[0] - tt) / tau).ceil();
            }
            if tt > ed.t[1] {
                let far = if per != 0.0 { per } else { f64::INFINITY };
                tt = if tt - ed.t[1] < ed.t[0] + far - tt { ed.t[1] } else { ed.t[0] };
            }
            if tt < ed.t[0] {
                tt = ed.t[0];
            }
            where_.insert(vtx, (ce, tt));
            ept[ce.e].push((tt, vtx));
        };
        for st in &steps {
            let Some(c) = st.cands.iter().find(|x| x.way == way) else { continue };
            put(st.a, st.pa, ces[c.j], &mut where_);
            put(st.b, st.pb, ces[c.j], &mut where_);
        }
        let mut moved = !shorts.is_empty();
        while moved {
            moved = false;
            for st in &shorts {
                let (wa, wb) = (where_.get(&st.0).copied(), where_.get(&st.1).copied());
                if let (Some(wa), None) = (wa, wb) {
                    put(st.1, st.3, wa.0, &mut where_);
                    moved = true;
                } else if let (None, Some(wb)) = (wa, wb) {
                    put(st.0, st.2, wb.0, &mut where_);
                    moved = true;
                }
            }
        }
        let free: Vec<usize> = bset.iter().copied().filter(|x| !where_.contains_key(x)).collect();
        let cell = m_t * 4.0;
        let mut grid: HashMap<(i64, i64, i64), Vec<usize>> = HashMap::new();
        for &vtx in &free {
            let (ix, iy, iz) =
                ((p[vtx * 3] / cell).floor() as i64, (p[vtx * 3 + 1] / cell).floor() as i64, (p[vtx * 3 + 2] / cell).floor() as i64);
            let mut hit: Option<usize> = None;
            'search: for dx in -1..=1 {
                for dy in -1..=1 {
                    for dz in -1..=1 {
                        if let Some(l) = grid.get(&(ix + dx, iy + dy, iz + dz)) {
                            for &w in l {
                                if js::hypot3(p[vtx * 3] - p[w * 3], p[vtx * 3 + 1] - p[w * 3 + 1], p[vtx * 3 + 2] - p[w * 3 + 2]) <= m_t {
                                    hit = Some(w);
                                    break 'search;
                                }
                            }
                        }
                    }
                }
            }
            match hit {
                Some(w) => canon[vtx] = w,
                None => grid.entry((ix, iy, iz)).or_default().push(vtx),
            }
        }
        per_face.push(PerFace { ces, loop_len, cnt });
    }
    // one ordered list of points per edge
    let mut elist: Vec<Vec<(f64, usize)>> = Vec::new();
    for (e, ed) in brep.edges.iter().enumerate() {
        let sc = an::cscale(&ed.c);
        let mut out: Vec<(f64, usize)> = vec![(ed.t[0], vid[ed.v[0]])];
        let end = vid[ed.v[1]];
        let mut pts = ept[e].clone();
        pts.sort_by(|a, b| cmp(a.0 - b.0));
        for (tt, vtx) in pts {
            let last = out[out.len() - 1];
            if (ed.t[1] - tt) * sc <= m_t {
                canon[vtx] = end;
                continue;
            }
            if (tt - last.0) * sc <= m_t {
                canon[vtx] = last.1;
                continue;
            }
            let id = push_pt(&mut np, an::cpoint(&ed.c, tt));
            out.push((tt, id));
            canon[vtx] = id;
        }
        out.push((ed.t[1], end));
        elist.push(out);
    }
    let (mut t3, mut tf, mut tuv_o): (Vec<usize>, Vec<usize>, Vec<f64>) = (Vec::new(), Vec::new(), Vec::new());
    for (fi, list) in face_tris.iter().enumerate() {
        let pf = &per_face[fi];
        let mut targets: Vec<Vec<(f64, usize)>> = vec![Vec::new(); pf.loop_len.len()];
        for c in &pf.ces {
            let ed = &brep.edges[c.e];
            let span = ed.t[1] - ed.t[0];
            for x in &elist[c.e] {
                let fr = if c.fwd { (x.0 - ed.t[0]) / span } else { (ed.t[1] - x.0) / span };
                if fr < 1.0 - 1e-15 {
                    targets[c.li].push((c.k as f64 + fr, x.1));
                }
            }
        }
        let s_of = |vtx: usize| -> Option<(usize, f64)> {
            let w = where_.get(&vtx)?;
            let ed = &brep.edges[w.0.e];
            let span = ed.t[1] - ed.t[0];
            Some((w.0.li, w.0.k as f64 + if w.0.fwd { (w.1 - ed.t[0]) / span } else { (ed.t[1] - w.1) / span }))
        };
        let between = |a: usize, b: usize| -> Vec<(usize, f64)> {
            let (Some(sa), Some(sb)) = (s_of(a), s_of(b)) else { return Vec::new() };
            if sa.0 != sb.0 {
                return Vec::new();
            }
            let m = pf.loop_len[sa.0] as f64;
            let mut d = sb.1 - sa.1;
            d -= m * js::round(d / m);
            let sg = if d >= 0.0 { 1.0 } else { -1.0 };
            let len = d.abs();
            let mut out: Vec<(usize, f64)> = Vec::new();
            if !(len > 0.0) {
                return out;
            }
            for x in &targets[sa.0] {
                let mut off = (x.0 - sa.1) * sg;
                off -= m * (off / m).floor();
                if off > 1e-13 && off < len - 1e-13 && x.1 != canon[a] && x.1 != canon[b] {
                    out.push((x.1, off / len));
                }
            }
            out.sort_by(|x, y| cmp(x.1 - y.1));
            out
        };
        for &tt in list {
            let raw = [tri[tt * 3], tri[tt * 3 + 1], tri[tt * 3 + 2]];
            let uvs = [0, 1, 2].map(|j| [tuv[tt * 6 + j * 2], tuv[tt * 6 + j * 2 + 1]]);
            let ins = [0, 1, 2].map(|k| {
                let (a, b) = (raw[k], raw[(k + 1) % 3]);
                if pf.cnt.get(&ekey(a, b)).copied() == Some(1) { Some(between(a, b)) } else { None }
            });
            split_tri(raw.map(|x| canon[x]), uvs, ins, fi, &mut t3, &mut tf, &mut tuv_o);
        }
    }
    // a triangle two of whose corners became one point has no area: it goes
    {
        let mut w = 0;
        let n0 = tf.len();
        for tt in 0..n0 {
            let (a, b, c) = (t3[tt * 3], t3[tt * 3 + 1], t3[tt * 3 + 2]);
            if a == b || b == c || a == c {
                continue;
            }
            if w != tt {
                t3[w * 3] = a;
                t3[w * 3 + 1] = b;
                t3[w * 3 + 2] = c;
                tf[w] = tf[tt];
                for k in 0..6 {
                    tuv_o[w * 6 + k] = tuv_o[tt * 6 + k];
                }
            }
            w += 1;
        }
        t3.truncate(w * 3);
        tf.truncate(w);
        tuv_o.truncate(w * 6);
    }
    // slivers: two faces that both keep a chord between two points of their common edge as an inner edge
    let mut on_edge: HashMap<usize, Vec<(usize, f64)>> = HashMap::new();
    for (e, l) in elist.iter().enumerate() {
        for x in l {
            on_edge.entry(x.1).or_default().push((e, x.0));
        }
    }
    let nt = tf.len();
    let mut dead = vec![false; nt];
    let mut uses: OrdMap<(usize, usize), Vec<usize>> = OrdMap::new();
    for tt in 0..nt {
        for k in 0..3 {
            let (a, b) = (t3[tt * 3 + k], t3[tt * 3 + (k + 1) % 3]);
            uses.entry_or(ekey(a, b), Vec::new).push(tt);
        }
    }
    let mut cut = 0;
    for (key, l) in uses.items.iter() {
        if l.len() != 4 {
            continue;
        }
        let mut fs: Vec<usize> = Vec::new();
        for &tt in l {
            if !fs.contains(&tf[tt]) {
                fs.push(tf[tt]);
            }
        }
        if fs.len() != 2 || l.iter().filter(|&&tt| tf[tt] == fs[0]).count() != 2 {
            continue;
        }
        let (pa, pb) = (on_edge.get(&key.0), on_edge.get(&key.1));
        let mut run: Option<(usize, f64, f64)> = None;
        if let (Some(pa), Some(pb)) = (pa, pb) {
            for x in pa {
                for y in pb {
                    if x.0 == y.0 && x.1 != y.1 && run.is_none_or(|r| (x.1 - y.1).abs() < r.2 - r.1) {
                        run = Some((x.0, x.1.min(y.1), x.1.max(y.1)));
                    }
                }
            }
        }
        let Some(run) = run else { continue };
        let in_run = |vtx: usize| on_edge.get(&vtx).is_some_and(|l| l.iter().any(|x| x.0 == run.0 && x.1 >= run.1 && x.1 <= run.2));
        let all_on = |tt: usize| in_run(t3[tt * 3]) && in_run(t3[tt * 3 + 1]) && in_run(t3[tt * 3 + 2]);
        let ears: Vec<Option<Vec<usize>>> = fs
            .iter()
            .map(|&f| {
                let start = l.iter().copied().find(|&tt| tf[tt] == f && all_on(tt) && !dead[tt])?;
                let mut ear = vec![start];
                let mut seen: HashSet<usize> = HashSet::new();
                seen.insert(start);
                let mut i = 0;
                while i < ear.len() && ear.len() <= 256 {
                    for k in 0..3 {
                        let (a, b) = (t3[ear[i] * 3 + k], t3[ear[i] * 3 + (k + 1) % 3]);
                        let k2 = ekey(a, b);
                        if k2 == *key {
                            continue;
                        }
                        for &o in uses.get(&k2).map(|x| x.as_slice()).unwrap_or(&[]) {
                            if tf[o] == f && !seen.contains(&o) {
                                if !all_on(o) {
                                    return None;
                                }
                                seen.insert(o);
                                ear.push(o);
                            }
                        }
                    }
                    i += 1;
                }
                if ear.len() <= 256 { Some(ear) } else { None }
            })
            .collect();
        if let (Some(e0), Some(e1)) = (&ears[0], &ears[1]) {
            for ear in [e0, e1] {
                for &tt in ear {
                    dead[tt] = true;
                }
            }
            cut += 1;
        }
    }
    if cut == 0 {
        return Ok(Join { p: np, t3, tf, tuv: tuv_o });
    }
    let (mut o3, mut of, mut ouv) = (Vec::new(), Vec::new(), Vec::new());
    for tt in 0..nt {
        if dead[tt] {
            continue;
        }
        o3.extend_from_slice(&t3[tt * 3..tt * 3 + 3]);
        of.push(tf[tt]);
        ouv.extend_from_slice(&tuv_o[tt * 6..tt * 6 + 6]);
    }
    Ok(Join { p: np, t3: o3, tf: of, tuv: ouv })
}

fn cmp(d: f64) -> std::cmp::Ordering {
    if d < 0.0 {
        std::cmp::Ordering::Less
    } else if d > 0.0 {
        std::cmp::Ordering::Greater
    } else {
        std::cmp::Ordering::Equal
    }
}

/// `sew(faces, { tol, weld, gap, brep })`: sew faces into one closed, consistently oriented triangle mesh (or say exactly
/// what stays open). With the solid's exact topology the faces are joined by it; when that cannot be done, or does not
/// close, by nearness as before (the result's `joined` says which).
pub fn sew(faces: &[SewFace], o: &SewOpts) -> Result<Sew, Fail> {
    if faces.is_empty() {
        return Err(Fail::new("nurbs.err.solid_none"));
    }
    let (tol, weld, gap, brep) = (o.tol, o.weld, o.gap, o.brep);
    let fits = brep.is_some_and(|b| b.faces.len() == faces.len());
    if fits {
        if let Some(by_topo) = sew_now(faces, tol, weld, gap, brep, 0.0) {
            if by_topo.closed {
                return Ok(by_topo);
            }
        }
    }
    let Some(first) = sew_now(faces, tol, weld, gap, None, 0.0) else { return Err(Fail::new("nurbs.err.solid_none")) };
    if first.closed {
        return Ok(first);
    }
    let coarse = || -> Option<Sew> {
        let r = if fits { sew_now(faces, tol, weld, gap, brep, LOOSE) } else { None };
        r.filter(|r| r.closed && r.orientable)
    };
    if first.triangles > RETRY_TRIANGLES {
        return Ok(coarse().unwrap_or(first));
    }
    for d in RETRY_FINER {
        if let Some(again) = sew_now(faces, tol / d, Some(first.weld), Some(first.gap), None, 0.0) {
            if again.closed {
                return Ok(Sew { tol, ..again });
            }
        }
    }
    Ok(coarse().unwrap_or(first))
}

/// A boundary edge of a triangle during the T-junction passes.
#[derive(Clone, Copy, Debug)]
struct OpenEdge {
    n: usize,
    t: usize,
    k: usize,
}

fn sew_now(faces: &[SewFace], tol: f64, weld: Option<f64>, gap: Option<f64>, brep: Option<&Brep>, loose: f64) -> Option<Sew> {
    let mut p: Vec<f64> = Vec::new();
    let (mut tri, mut tf, mut tuv): (Vec<usize>, Vec<usize>, Vec<f64>) = (Vec::new(), Vec::new(), Vec::new());
    let mut face_tris: Vec<Vec<usize>> = Vec::new();
    for (fi, f) in faces.iter().enumerate() {
        let tess = t::tessellate(&f.item.surface, f.item.trim.as_ref(), &TessOpts { tol, ..TessOpts::default() });
        let base = p.len() / 3;
        for q in &tess.positions {
            p.extend_from_slice(q);
        }
        let mut mine = Vec::new();
        for ch in tess.indices.chunks(3) {
            let (a, b, c) = (ch[0] as usize, ch[1] as usize, ch[2] as usize);
            mine.push(tri.len() / 3);
            tri.extend_from_slice(&[base + a, base + b, base + c]);
            tf.push(fi);
            tuv.extend_from_slice(&[tess.uvs[a][0], tess.uvs[a][1], tess.uvs[b][0], tess.uvs[b][1], tess.uvs[c][0], tess.uvs[c][1]]);
        }
        face_tris.push(mine);
    }
    let nv = p.len() / 3;
    let (blo, bhi, bsize) = bbox_of(&p);
    let w_tol = weld.unwrap_or_else(|| js::max(tol * 0.25, 1e-7 * bsize));
    let g_tol = gap.unwrap_or_else(|| js::max(tol * 2.0, 1e-6 * bsize));
    let mut max_gap = 0.0f64;
    let (mut t3, mut tfo, mut tuvo): (Vec<usize>, Vec<usize>, Vec<f64>) = (Vec::new(), Vec::new(), Vec::new());
    if let Some(bp) = brep {
        match topo_join(bp, &p, &tri, &tuv, &face_tris, bsize, tol, loose) {
            Ok(j) => {
                p = j.p;
                t3 = j.t3;
                tfo = j.tf;
                tuvo = j.tuv;
            }
            Err(_) => return None,
        }
    } else {
        let pt = |p: &[f64], i: usize| [p[i * 3], p[i * 3 + 1], p[i * 3 + 2]];
        let mut is_b = vec![false; nv];
        let mut face_edge: HashSet<(usize, usize)> = HashSet::new();
        for list in &face_tris {
            let mut cnt: OrdMap<(usize, usize), usize> = OrdMap::new();
            for &tt in list {
                for k in 0..3 {
                    let (a, b) = (tri[tt * 3 + k], tri[tt * 3 + (k + 1) % 3]);
                    *cnt.entry_or(ekey(a, b), || 0) += 1;
                }
            }
            for (key, n) in &cnt.items {
                if *n == 1 {
                    is_b[key.0] = true;
                    is_b[key.1] = true;
                    face_edge.insert(*key);
                }
            }
        }
        // 1. weld boundary vertices (a hash grid of the weld distance)
        let mut un = uf(nv);
        let cell = js::max(w_tol, 1e-12);
        let mut grid: HashMap<(i64, i64, i64), Vec<usize>> = HashMap::new();
        let dist =
            |p: &[f64], a: usize, b: usize| js::hypot3(p[a * 3] - p[b * 3], p[a * 3 + 1] - p[b * 3 + 1], p[a * 3 + 2] - p[b * 3 + 2]);
        for vtx in 0..nv {
            if !is_b[vtx] {
                continue;
            }
            let (ix, iy, iz) =
                ((p[vtx * 3] / cell).floor() as i64, (p[vtx * 3 + 1] / cell).floor() as i64, (p[vtx * 3 + 2] / cell).floor() as i64);
            for dx in -1..=1 {
                for dy in -1..=1 {
                    for dz in -1..=1 {
                        let Some(l) = grid.get(&(ix + dx, iy + dy, iz + dz)) else { continue };
                        for &w in l {
                            let d = dist(&p, vtx, w);
                            if d > w_tol {
                                continue;
                            }
                            if d > 1e-9 * bsize && face_edge.contains(&ekey(vtx, w)) {
                                continue;
                            }
                            un.join(vtx, w);
                            if d > max_gap {
                                max_gap = d;
                            }
                        }
                    }
                }
            }
            grid.entry((ix, iy, iz)).or_default().push(vtx);
        }
        for tt in 0..tf.len() {
            let (a, b, c) = (un.find(tri[tt * 3]), un.find(tri[tt * 3 + 1]), un.find(tri[tt * 3 + 2]));
            if a == b || b == c || a == c {
                continue;
            }
            t3.extend_from_slice(&[a, b, c]);
            tfo.push(tf[tt]);
            tuvo.extend_from_slice(&tuv[tt * 6..tt * 6 + 6]);
        }
        // 2. split open edges at boundary vertices of other faces lying on them (T-junctions), a few passes
        for _pass in 0..6 {
            let mut cnt: OrdMap<(usize, usize), OpenEdge> = OrdMap::new();
            for tt in 0..tfo.len() {
                for k in 0..3 {
                    let (a, b) = (t3[tt * 3 + k], t3[tt * 3 + (k + 1) % 3]);
                    let key = ekey(a, b);
                    if cnt.contains(&key) {
                        let i = cnt.idx[&key];
                        cnt.items[i].1.n += 1;
                    } else {
                        cnt.entry_or(key, || OpenEdge { n: 1, t: tt, k });
                    }
                }
            }
            let mut open: Vec<OpenEdge> = Vec::new();
            let mut bverts: Vec<usize> = Vec::new();
            let mut bseen: HashSet<usize> = HashSet::new();
            for (_, e) in &cnt.items {
                if e.n == 1 {
                    open.push(*e);
                    for x in [t3[e.t * 3 + e.k], t3[e.t * 3 + (e.k + 1) % 3]] {
                        if bseen.insert(x) {
                            bverts.push(x);
                        }
                    }
                }
            }
            if open.is_empty() {
                break;
            }
            let h = js::max(g_tol * 4.0, bsize / 512.0);
            let mut eg: HashMap<(i64, i64, i64), Vec<usize>> = HashMap::new();
            let ck = |q: P3| ((q[0] / h).floor() as i64, (q[1] / h).floor() as i64, (q[2] / h).floor() as i64);
            for (i, e) in open.iter().enumerate() {
                let (a, b) = (t3[e.t * 3 + e.k], t3[e.t * 3 + (e.k + 1) % 3]);
                let (pa, pb) = (pt(&p, a), pt(&p, b));
                let n = js::min(100000.0, (vdist(pa, pb) / h).ceil() + 1.0) as usize;
                let mut seen: HashSet<(i64, i64, i64)> = HashSet::new();
                for sx in 0..=n {
                    let q = lerp(pa, pb, sx as f64 / n as f64);
                    let c0 = ck(q);
                    for dx in -1..=1 {
                        for dy in -1..=1 {
                            for dz in -1..=1 {
                                let k = (c0.0 + dx, c0.1 + dy, c0.2 + dz);
                                if !seen.insert(k) {
                                    continue;
                                }
                                eg.entry(k).or_default().push(i);
                            }
                        }
                    }
                }
            }
            // open index → [(vertex, s, off)], in insertion order
            let mut ins: OrdMap<usize, Vec<(usize, f64, f64)>> = OrdMap::new();
            for &vtx in &bverts {
                let pp = pt(&p, vtx);
                let Some(list) = eg.get(&ck(pp)) else { continue };
                for &i in list {
                    let e = open[i];
                    let (a, b) = (t3[e.t * 3 + e.k], t3[e.t * 3 + (e.k + 1) % 3]);
                    if vtx == a || vtx == b {
                        continue;
                    }
                    let pa = pt(&p, a);
                    let d = sub(pt(&p, b), pa);
                    let l2 = dot(d, d);
                    if !(l2 > 0.0) {
                        continue;
                    }
                    let sv = dot(sub(pp, pa), d) / l2;
                    if sv <= 0.0 || sv >= 1.0 {
                        continue;
                    }
                    let off = vdist(pp, add(pa, mul(d, sv)));
                    if off > g_tol || l2.sqrt() * js::min(sv, 1.0 - sv) <= w_tol {
                        continue;
                    }
                    let l = ins.entry_or(i, Vec::new);
                    if !l.iter().any(|x| x.0 == vtx) {
                        l.push((vtx, sv, off));
                    }
                }
            }
            if ins.items.is_empty() {
                break;
            }
            let mut by_tri: HashMap<usize, (usize, usize)> = HashMap::new();
            for (i, _) in &ins.items {
                let e = open[*i];
                by_tri.entry(e.t).or_insert((e.k, *i));
            }
            let (mut nt3, mut ntf, mut nuv): (Vec<usize>, Vec<usize>, Vec<f64>) = (Vec::new(), Vec::new(), Vec::new());
            for tt in 0..tfo.len() {
                let Some(&(k, oi)) = by_tri.get(&tt) else {
                    nt3.extend_from_slice(&t3[tt * 3..tt * 3 + 3]);
                    ntf.push(tfo[tt]);
                    nuv.extend_from_slice(&tuvo[tt * 6..tt * 6 + 6]);
                    continue;
                };
                let ids = [0, 1, 2].map(|j| t3[tt * 3 + (k + j) % 3]);
                let uv = [0, 1, 2].map(|j| [tuvo[tt * 6 + ((k + j) % 3) * 2], tuvo[tt * 6 + ((k + j) % 3) * 2 + 1]]);
                let mut pts = ins.get(&oi).cloned().unwrap_or_default();
                pts.sort_by(|x, y| cmp(x.1 - y.1));
                for q in &pts {
                    if q.2 > max_gap {
                        max_gap = q.2;
                    }
                }
                let mut chain: Vec<(usize, [f64; 2])> = vec![(ids[0], uv[0])];
                for q in &pts {
                    chain.push((q.0, [uv[0][0] + (uv[1][0] - uv[0][0]) * q.1, uv[0][1] + (uv[1][1] - uv[0][1]) * q.1]));
                }
                chain.push((ids[1], uv[1]));
                for j in 0..chain.len() - 1 {
                    nt3.extend_from_slice(&[chain[j].0, chain[j + 1].0, ids[2]]);
                    ntf.push(tfo[tt]);
                    nuv.extend_from_slice(&[chain[j].1[0], chain[j].1[1], chain[j + 1].1[0], chain[j + 1].1[1], uv[2][0], uv[2][1]]);
                }
            }
            t3 = nt3;
            tfo = ntf;
            tuvo = nuv;
        }
        // 2b. two triangles on the same three points (one from each of two faces) enclose nothing: both go
        {
            let mut first: HashMap<[usize; 3], usize> = HashMap::new();
            let mut dead: HashSet<usize> = HashSet::new();
            for tt in 0..tfo.len() {
                let mut vv = [t3[tt * 3], t3[tt * 3 + 1], t3[tt * 3 + 2]];
                vv.sort();
                match first.get(&vv).copied() {
                    Some(o) if tfo[o] != tfo[tt] => {
                        dead.insert(o);
                        dead.insert(tt);
                        first.remove(&vv);
                    }
                    Some(_) => {}
                    None => {
                        first.insert(vv, tt);
                    }
                }
            }
            if !dead.is_empty() {
                let (mut nt3, mut ntf, mut nuv): (Vec<usize>, Vec<usize>, Vec<f64>) = (Vec::new(), Vec::new(), Vec::new());
                for tt in 0..tfo.len() {
                    if dead.contains(&tt) {
                        continue;
                    }
                    nt3.extend_from_slice(&t3[tt * 3..tt * 3 + 3]);
                    ntf.push(tfo[tt]);
                    nuv.extend_from_slice(&tuvo[tt * 6..tt * 6 + 6]);
                }
                t3 = nt3;
                tfo = ntf;
                tuvo = nuv;
            }
        }
    }
    // 3. closed? orientable? (faces turned as wholes so every shared edge is used once each way)
    let nt = tfo.len();
    let mut cnt: OrdMap<(usize, usize), Vec<(usize, bool)>> = OrdMap::new();
    for tt in 0..nt {
        for k in 0..3 {
            let (a, b) = (t3[tt * 3 + k], t3[tt * 3 + (k + 1) % 3]);
            cnt.entry_or(ekey(a, b), Vec::new).push((tt, a < b));
        }
    }
    let (mut open, mut non_manifold) = (0usize, 0usize);
    let nf = faces.len();
    let mut adj: Vec<Vec<(usize, bool)>> = vec![Vec::new(); nf];
    let any_open = faces.iter().any(|f| f.open_at.is_some());
    let held_open = |key: (usize, usize), f: usize, g: usize, p: &[f64]| -> bool {
        let Some(oa) = faces[f].open_at.as_ref() else { return false };
        let list: Vec<&(String, Vec<P3>)> = oa.iter().filter(|o| o.0 == faces[g].id).collect();
        if list.is_empty() {
            return false;
        }
        let (a, b) = key;
        let pp = [0, 1, 2].map(|k| (p[a * 3 + k] + p[b * 3 + k]) / 2.0);
        list.iter().any(|o| {
            let near = js::max(g_tol * 4.0, bsize / 200.0);
            for i in 0..o.1.len().saturating_sub(1) {
                let d = sub(o.1[i + 1], o.1[i]);
                let l2 = dot(d, d);
                let tt = if l2 > 0.0 { js::min(1.0, js::max(0.0, dot(sub(pp, o.1[i]), d) / l2)) } else { 0.0 };
                if vdist(pp, add(o.1[i], mul(d, tt))) <= near {
                    return true;
                }
            }
            false
        })
    };
    for (key, e) in &cnt.items {
        if e.len() == 1 {
            open += 1;
            continue;
        }
        if e.len() > 2 {
            non_manifold += 1;
            continue;
        }
        if any_open && tfo[e[0].0] != tfo[e[1].0] && held_open(*key, tfo[e[0].0], tfo[e[1].0], &p) {
            open += 2;
            continue;
        }
        let (x, y) = (e[0], e[1]);
        adj[tfo[x.0]].push((tfo[y.0], x.1 == y.1));
        adj[tfo[y.0]].push((tfo[x.0], x.1 == y.1));
    }
    let mut flip: Vec<i8> = vec![-1; nf];
    let mut orientable = true;
    if let Some(bp) = brep {
        let mut acc = vec![0.0f64; nf];
        for tt in 0..nt {
            let f = tfo[tt];
            let pp = [0, 1, 2].map(|j| {
                let i = t3[tt * 3 + j];
                [p[i * 3], p[i * 3 + 1], p[i * 3 + 2]]
            });
            let g = cross(sub(pp[1], pp[0]), sub(pp[2], pp[0]));
            let rec = &bp.surfaces[bp.faces[f].s];
            let n = match rec {
                Rec::Nurbs => s::normal(
                    &faces[f].item.surface,
                    (tuvo[tt * 6] + tuvo[tt * 6 + 2] + tuvo[tt * 6 + 4]) / 3.0,
                    (tuvo[tt * 6 + 1] + tuvo[tt * 6 + 3] + tuvo[tt * 6 + 5]) / 3.0,
                ),
                Rec::Analytic(a) => an::normal_at(a, mul(add(add(pp[0], pp[1]), pp[2]), 1.0 / 3.0)),
            };
            let d = dot(g, n) * f64::from(bp.faces[f].out);
            if d.is_finite() {
                acc[f] += d;
            }
        }
        for f in 0..nf {
            flip[f] = if acc[f] < 0.0 { 1 } else { 0 };
        }
        for (_, e) in &cnt.items {
            if e.len() == 2 && ((e[0].1 != (flip[tfo[e[0].0]] == 1)) == (e[1].1 != (flip[tfo[e[1].0]] == 1))) {
                orientable = false;
            }
        }
    } else {
        for f0 in 0..nf {
            if flip[f0] >= 0 {
                continue;
            }
            flip[f0] = 0;
            let mut q = vec![f0];
            while let Some(f) = q.pop() {
                for &(g, same) in &adj[f] {
                    let want = if same { 1 - flip[f] } else { flip[f] };
                    if flip[g] < 0 {
                        flip[g] = want;
                        q.push(g);
                    } else if flip[g] != want {
                        orientable = false;
                    }
                }
            }
        }
    }
    let mut out = vec![0u32; nt * 3];
    let mut uv_out = vec![0.0f64; nt * 6];
    let put = |tt: usize, rev: bool, out: &mut Vec<u32>, uv_out: &mut Vec<f64>| {
        let o = if rev { [0, 2, 1] } else { [0, 1, 2] };
        for j in 0..3 {
            out[tt * 3 + j] = t3[tt * 3 + o[j]] as u32;
            uv_out[tt * 6 + j * 2] = tuvo[tt * 6 + o[j] * 2];
            uv_out[tt * 6 + j * 2 + 1] = tuvo[tt * 6 + o[j] * 2 + 1];
        }
    };
    for tt in 0..nt {
        put(tt, flip[tfo[tt]] == 1, &mut out, &mut uv_out);
    }
    let c = [(blo[0] + bhi[0]) / 2.0, (blo[1] + bhi[1]) / 2.0, (blo[2] + bhi[2]) / 2.0];
    let vol = |out: &[u32], p: &[f64]| {
        let mut vv = 0.0;
        for tt in 0..nt {
            let pp = [0, 1, 2].map(|j| {
                let i = out[tt * 3 + j] as usize;
                [p[i * 3] - c[0], p[i * 3 + 1] - c[1], p[i * 3 + 2] - c[2]]
            });
            vv += dot(pp[0], cross(pp[1], pp[2])) / 6.0;
        }
        vv
    };
    let mut volume = vol(&out, &p);
    if brep.is_none() {
        let turned = if open == 0 && non_manifold == 0 && orientable { inward(&out, &tfo, &adj, &p) } else { None };
        if let Some(turned) = turned {
            for f in 0..nf {
                if turned[f] {
                    flip[f] = if flip[f] == 1 { 0 } else { 1 };
                }
            }
            for tt in 0..nt {
                put(tt, flip[tfo[tt]] == 1, &mut out, &mut uv_out);
            }
            volume = vol(&out, &p);
        } else if volume < 0.0 {
            for f in 0..nf {
                flip[f] = if flip[f] == 1 { 0 } else { 1 };
            }
            for tt in 0..nt {
                put(tt, flip[tfo[tt]] == 1, &mut out, &mut uv_out);
            }
            volume = -volume;
        }
    }
    let mut area = 0.0;
    for tt in 0..nt {
        let pp = [0, 1, 2].map(|j| {
            let i = out[tt * 3 + j] as usize;
            [p[i * 3], p[i * 3 + 1], p[i * 3 + 2]]
        });
        area += vlen(cross(sub(pp[1], pp[0]), sub(pp[2], pp[0]))) / 2.0;
    }
    Some(Sew {
        positions: p,
        tris: out,
        tri_face: tfo.iter().map(|x| *x as u32).collect(),
        corner_uv: uv_out,
        flipped: flip.iter().map(|x| *x == 1).collect(),
        closed: open == 0 && non_manifold == 0 && orientable,
        open_edges: open,
        non_manifold,
        orientable,
        max_gap,
        volume,
        area,
        triangles: nt,
        tol,
        weld: w_tol,
        gap: g_tol,
        joined: if brep.is_some() { "topology" } else { "nearness" },
    })
}

/// `inward(tris, triFace, adj, P)`: per face, whether it has to be turned over (a shell inside an odd number of the others
/// is a void and faces into itself); None for a single shell.
fn inward(tris: &[u32], tri_face: &[usize], adj: &[Vec<(usize, bool)>], p: &[f64]) -> Option<Vec<bool>> {
    let nf = adj.len();
    let mut shell_of_face = vec![-1i64; nf];
    let mut n = 0i64;
    for f0 in 0..nf {
        if shell_of_face[f0] >= 0 {
            continue;
        }
        let mut q = vec![f0];
        shell_of_face[f0] = n;
        while let Some(f) = q.pop() {
            for &(g, _) in &adj[f] {
                if shell_of_face[g] < 0 {
                    shell_of_face[g] = n;
                    q.push(g);
                }
            }
        }
        n += 1;
    }
    struct Shell {
        tris: Vec<usize>,
        lo: P3,
        hi: P3,
        volume: f64,
    }
    let mut shells: Vec<Shell> =
        (0..n).map(|_| Shell { tris: Vec::new(), lo: [f64::INFINITY; 3], hi: [f64::NEG_INFINITY; 3], volume: 0.0 }).collect();
    let at = |vtx: u32| [p[vtx as usize * 3], p[vtx as usize * 3 + 1], p[vtx as usize * 3 + 2]];
    for (tt, f) in tri_face.iter().enumerate() {
        shells[shell_of_face[*f] as usize].tris.push(tt);
    }
    let used: Vec<usize> = (0..shells.len()).filter(|i| !shells[*i].tris.is_empty()).collect();
    if used.len() < 2 {
        return None;
    }
    for &si in &used {
        let sh = &mut shells[si];
        let o = at(tris[sh.tris[0] * 3]);
        for &tt in &sh.tris.clone() {
            let pp = [0, 1, 2].map(|j| at(tris[tt * 3 + j]));
            for q in &pp {
                for k in 0..3 {
                    sh.lo[k] = js::min(sh.lo[k], q[k]);
                    sh.hi[k] = js::max(sh.hi[k], q[k]);
                }
            }
            sh.volume += dot(sub(pp[0], o), cross(sub(pp[1], o), sub(pp[2], o))) / 6.0;
        }
    }
    let dir = [0.5377, 0.6229, 0.5683];
    let holds = |sh: &Shell, pt: P3| -> bool {
        if (0..3).any(|k| pt[k] < sh.lo[k] || pt[k] > sh.hi[k]) {
            return false;
        }
        let mut hits = 0;
        for &tt in &sh.tris {
            let a = at(tris[tt * 3]);
            let e1 = sub(at(tris[tt * 3 + 1]), a);
            let e2 = sub(at(tris[tt * 3 + 2]), a);
            let h = cross(dir, e2);
            let det = dot(e1, h);
            if det.abs() < 1e-300 {
                continue;
            }
            let r = sub(pt, a);
            let u = dot(r, h) / det;
            if !(0.0..=1.0).contains(&u) {
                continue;
            }
            let q = cross(r, e1);
            let vv = dot(dir, q) / det;
            if vv >= 0.0 && u + vv <= 1.0 && dot(e2, q) / det > 0.0 {
                hits += 1;
            }
        }
        hits % 2 == 1
    };
    let turn: Vec<bool> = (0..shells.len())
        .map(|si| {
            let sh = &shells[si];
            if sh.tris.is_empty() {
                return false;
            }
            let tries: Vec<P3> = (0..5usize).map(|i| at(tris[sh.tris[i * sh.tris.len() / 5] * 3])).collect();
            let mut depth = 0;
            for &oi in &used {
                if oi == si {
                    continue;
                }
                let o = &shells[oi];
                if (0..3).all(|k| sh.lo[k] >= o.lo[k]) && (0..3).all(|k| sh.hi[k] <= o.hi[k]) && tries.iter().all(|pt| holds(o, *pt)) {
                    depth += 1;
                }
            }
            (sh.volume < 0.0) != (depth % 2 == 1)
        })
        .collect();
    Some(shell_of_face.iter().map(|i| turn[*i as usize]).collect())
}

/// The numbers of a sewn mesh (`sewReport`).
#[derive(Clone, Debug, PartialEq)]
pub struct SewReport {
    pub joined: &'static str,
    pub closed: bool,
    pub open_edges: usize,
    pub non_manifold: usize,
    pub orientable: bool,
    pub max_gap: f64,
    pub volume: f64,
    pub area: f64,
    pub triangles: usize,
    pub tol: f64,
}
/// `sewReport(sw)`.
pub fn sew_report(sw: &Sew) -> SewReport {
    SewReport {
        joined: sw.joined,
        closed: sw.closed,
        open_edges: sw.open_edges,
        non_manifold: sw.non_manifold,
        orientable: sw.orientable,
        max_gap: sw.max_gap,
        volume: sw.volume,
        area: sw.area,
        triangles: sw.triangles,
        tol: sw.tol,
    }
}
/// `round(x, d)`: to `d` decimals.
fn round_to(x: f64, d: i32) -> f64 {
    js::round(x * 10f64.powi(d)) / 10f64.powi(d)
}
/// `mustClose(sw, name)`: refuse with `nurbs.err.solid_open` when the mesh is not closed. (The JS reads `sw.gap`, the
/// weld gap the sewing used; it is the `gap` figure here.)
pub fn must_close(sw: &Sew, name: &str) -> Result<(), Fail> {
    if sw.closed {
        return Ok(());
    }
    Err(Fail::with(
        "nurbs.err.solid_open",
        vec![
            ("name", FailVar::Text(name.to_string())),
            ("edges", FailVar::Num((sw.open_edges + sw.non_manifold + if sw.orientable { 0 } else { 1 }) as f64)),
            ("gap", FailVar::Num(round_to(sw.gap, 4))),
            ("tol", FailVar::Num(sw.tol)),
        ],
    ))
}

/// `volumeInBounds(op, va, vb, v, slack)`: whether the volume `v` of the result of `op` on volumes `va` and `vb` is possible.
pub fn volume_in_bounds(op: &str, va: f64, vb: f64, vv: f64, slack: f64) -> bool {
    let sl = slack + 1e-6 * (va.abs() + vb.abs());
    let lo = match op {
        "union" => js::max(va, vb),
        "subtract" => va - vb,
        _ => 0.0,
    };
    let hi = match op {
        "union" => va + vb,
        "subtract" => va,
        _ => js::min(va, vb),
    };
    vv.is_finite() && vv >= lo - sl && vv <= hi + sl
}

/// `cleanId(x)`: an id is 1 to 64 of `A-Za-z0-9_.-`.
pub fn clean_id(x: &serde_json::Value) -> Option<String> {
    let s = x.as_str()?;
    let n = s.len();
    let ok = (1..=64).contains(&n) && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'.' || b == b'-');
    ok.then(|| s.to_string())
}

/// `cleanName(x)`: control and bidi-control characters removed, at most 200 UTF-16 units; "" for a non-string.
pub fn clean_name(x: &serde_json::Value) -> String {
    let Some(s) = x.as_str() else { return String::new() };
    let kept: String = s
        .chars()
        .filter(|c| {
            let u = *c as u32;
            !(u <= 0x1f
                || (0x7f..=0x9f).contains(&u)
                || u == 0x200e
                || u == 0x200f
                || (0x202a..=0x202e).contains(&u)
                || (0x2066..=0x2069).contains(&u))
        })
        .collect();
    let units: Vec<u16> = kept.encode_utf16().take(200).collect();
    String::from_utf16_lossy(&units)
}

/// One opened edge of a sheet: two face ids (sorted) and an optional index 0 to 63.
pub type OpenPair = (String, String, Option<i64>);

/// `cleanOpen(x, faces)` (MW.1724): a sheet's opened edges, two different faces of the sheet, each entry once.
pub fn clean_open(x: &serde_json::Value, faces: &[String]) -> Vec<OpenPair> {
    let Some(arr) = x.as_array() else { return Vec::new() };
    let mut out: OrdMap<String, OpenPair> = OrdMap::new();
    for r in arr.iter().take(5000) {
        let Some(row) = r.as_array() else { continue };
        let (Some(a), Some(b)) = (row.first().and_then(|x| x.as_str()), row.get(1).and_then(|x| x.as_str())) else { continue };
        if !faces.iter().any(|f| f == a) || !faces.iter().any(|f| f == b) || a == b {
            continue;
        }
        let (lo, hi) = if a.encode_utf16().cmp(b.encode_utf16()) == std::cmp::Ordering::Greater { (b, a) } else { (a, b) };
        let k = row.get(2).and_then(|x| x.as_f64()).filter(|k| k.fract() == 0.0 && *k >= 0.0 && *k < 64.0).map(|k| k as i64);
        let key = match k {
            Some(k) => format!("{lo}|{hi}|{k}"),
            None => format!("{lo}|{hi}"),
        };
        let pair = (lo.to_string(), hi.to_string(), k);
        if out.contains(&key) {
            let i = out.idx[&key];
            out.items[i].1 = pair;
        } else {
            out.entry_or(key, || pair);
        }
    }
    out.items.into_iter().map(|(_, p)| p).collect()
}

// ------------------------------------------------------------------------------------------------ the document's solids and sheets
//
// The part of `solid.js` that reads and writes `doc.solids` / `doc.shells` (a [`Doc`] of `nurbs_doc`): the untrusted readers,
// the lookups, the id makers and the removals.

use crate::nurbs_doc::{Doc, Item as DocItem, ShellRec, SolidRec};

/// `cleanSolids(x, items)`: untrusted `solids`: each a unique id and a list of existing surfaces, no surface in two solids. Bad
/// entries are left out; the exact topology is kept only when it is the topology of exactly these faces (`clean_brep`).
pub fn clean_solids(x: &serde_json::Value, items: &[DocItem]) -> Vec<SolidRec> {
    let Some(arr) = x.as_array() else { return Vec::new() };
    let surf: HashSet<&str> = items.iter().filter(|i| i.is_surface()).map(|i| i.id.as_str()).collect();
    let mut ids: HashSet<String> = items.iter().map(|i| i.id.clone()).collect();
    let mut taken: HashSet<String> = HashSet::new();
    let mut out = Vec::new();
    for b in arr.iter().take(MAX_SOLIDS) {
        if !b.is_object() {
            continue;
        }
        let Some(id) = clean_id(&b["id"]) else { continue };
        if ids.contains(&id) {
            continue;
        }
        let raw: Vec<&serde_json::Value> = b["faces"].as_array().map(|a| a.iter().collect()).unwrap_or_default();
        let mut faces: Vec<String> = Vec::new();
        for f in &raw {
            if let Some(f) = f.as_str().filter(|f| surf.contains(f) && !taken.contains(*f))
                && !faces.iter().any(|g| g == f)
            {
                faces.push(f.to_string());
            }
        }
        if faces.is_empty() {
            continue;
        }
        for f in &faces {
            taken.insert(f.clone());
        }
        ids.insert(id.clone());
        let mut brep = None;
        let mut brep_json = None;
        if !b["brep"].is_null() && b["faces"].is_array() && faces.len() == raw.len() {
            let its: Vec<Item> = faces
                .iter()
                .filter_map(|f| items.iter().find(|i| i.id == *f))
                .filter_map(|i| i.surface().map(|s| Item { surface: s.clone(), trim: i.trim.clone() }))
                .collect();
            brep = br::clean_brep(&b["brep"], &its);
            if brep.is_some() {
                brep_json = Some(b["brep"].clone());
            }
        }
        out.push(SolidRec { id, name: clean_name(&b["name"]), faces, brep, brep_json });
    }
    out
}

/// `cleanShells(x, items, sols)`: untrusted `shells`: a unique id and two or more existing surfaces, none in a solid or in another
/// sheet. Bad entries are left out.
pub fn clean_shells(x: &serde_json::Value, items: &[DocItem], sols: &[SolidRec]) -> Vec<ShellRec> {
    let Some(arr) = x.as_array() else { return Vec::new() };
    let surf: HashSet<&str> = items.iter().filter(|i| i.is_surface()).map(|i| i.id.as_str()).collect();
    let mut ids: HashSet<String> = items.iter().map(|i| i.id.clone()).chain(sols.iter().map(|b| b.id.clone())).collect();
    let mut taken: HashSet<String> = sols.iter().flat_map(|b| b.faces.iter().cloned()).collect();
    let mut out = Vec::new();
    for b in arr.iter().take(MAX_SOLIDS) {
        if !b.is_object() {
            continue;
        }
        let Some(id) = clean_id(&b["id"]) else { continue };
        if ids.contains(&id) {
            continue;
        }
        let mut faces: Vec<String> = Vec::new();
        if let Some(a) = b["faces"].as_array() {
            for f in a {
                if let Some(f) = f.as_str().filter(|f| surf.contains(f) && !taken.contains(*f))
                    && !faces.iter().any(|g| g == f)
                {
                    faces.push(f.to_string());
                }
            }
        }
        if faces.len() < 2 {
            continue;
        }
        for f in &faces {
            taken.insert(f.clone());
        }
        ids.insert(id.clone());
        let tol = b["tol"].as_f64().filter(|t| *t > TOL && *t <= 100.0);
        let open = clean_open(&b["open"], &faces);
        out.push(ShellRec {
            id,
            name: clean_name(&b["name"]),
            faces,
            closed: b["closed"].as_bool() == Some(true) && open.is_empty(),
            tol,
            open,
        });
    }
    out
}

/// `shells(doc)`.
pub fn shells(doc: &Doc) -> &[ShellRec] {
    doc.shells.as_deref().unwrap_or(&[])
}
/// `shell(doc, id)`.
pub fn shell<'a>(doc: &'a Doc, id: &str) -> Option<&'a ShellRec> {
    shells(doc).iter().find(|b| b.id == id)
}
/// `shellWith(doc, faceId)`: the sheet a face belongs to.
pub fn shell_with<'a>(doc: &'a Doc, face_id: &str) -> Option<&'a ShellRec> {
    shells(doc).iter().find(|b| b.faces.iter().any(|f| f == face_id))
}
/// `withShells(doc, list)`: the document with this list of sheets (the key left out when there are none).
pub fn with_shells(doc: &Doc, list: Vec<ShellRec>) -> Doc {
    Doc { shells: if list.is_empty() { None } else { Some(list) }, ..doc.clone() }
}
/// `solids(doc)`.
pub fn solids(doc: &Doc) -> &[SolidRec] {
    doc.solids.as_deref().unwrap_or(&[])
}
/// `solid(doc, id)`.
pub fn solid<'a>(doc: &'a Doc, id: &str) -> Option<&'a SolidRec> {
    solids(doc).iter().find(|b| b.id == id)
}
/// `solidOf(doc, faceId)`: the solid a face belongs to.
pub fn solid_of<'a>(doc: &'a Doc, face_id: &str) -> Option<&'a SolidRec> {
    solids(doc).iter().find(|b| b.faces.iter().any(|f| f == face_id))
}
/// `facesOf(doc, id)`: the face items of a solid (`nurbs.err.no_solid` when there is none).
pub fn faces_of<'a>(doc: &'a Doc, id: &str) -> Result<Vec<&'a DocItem>, Fail> {
    let b = solid(doc, id).ok_or_else(|| Fail::with("nurbs.err.no_solid", vec![("id", FailVar::Text(id.to_string()))]))?;
    Ok(b.faces.iter().filter_map(|f| doc.items.iter().find(|i| i.id == *f)).collect())
}
/// `withSolids(doc, list)`: the document with this list of solids (the key left out when there are none).
pub fn with_solids(doc: &Doc, list: Vec<SolidRec>) -> Doc {
    Doc { solids: if list.is_empty() { None } else { Some(list) }, ..doc.clone() }
}

pub fn used_ids(doc: &Doc) -> HashSet<String> {
    doc.items
        .iter()
        .map(|i| i.id.clone())
        .chain(solids(doc).iter().map(|b| b.id.clone()))
        .chain(shells(doc).iter().map(|b| b.id.clone()))
        .collect()
}
/// `nextShellId(doc)`: `h1`, `h2`, ... not used by an item, solid or sheet.
pub fn next_shell_id(doc: &Doc) -> String {
    let used = used_ids(doc);
    let mut n = shells(doc).len() + 1;
    while used.contains(&format!("h{n}")) {
        n += 1;
    }
    format!("h{n}")
}
/// `nextSolidId(doc)`: `b1`, `b2`, ...
pub fn next_solid_id(doc: &Doc) -> String {
    let mut n = solids(doc).len() + 1;
    let used = used_ids(doc);
    while used.contains(&format!("b{n}")) {
        n += 1;
    }
    format!("b{n}")
}
/// `nextItemId(doc, used)`: `s1`, `s2`, ... not in `used` (the id taken is added to it).
pub fn next_item_id(doc: &Doc, used: &mut HashSet<String>) -> String {
    let mut n = doc.items.len() + 1;
    while used.contains(&format!("s{n}")) {
        n += 1;
    }
    used.insert(format!("s{n}"));
    format!("s{n}")
}

fn drop_faces(d: Doc, faces: &[String]) -> Doc {
    Doc {
        items: d.items.iter().filter(|i| !faces.contains(&i.id)).cloned().collect(),
        links: d.links.iter().filter(|l| !faces.contains(&l.a) && !faces.contains(&l.b)).cloned().collect(),
        ..d
    }
}

/// `removeShell(doc, id, { faces })`: the sheet only, or with its faces.
pub fn remove_shell(doc: &Doc, id: &str, faces: bool) -> Result<Doc, Fail> {
    let b = shell(doc, id).ok_or_else(|| Fail::with("nurbs.err.no_shell", vec![("id", FailVar::Text(id.to_string()))]))?;
    let d = with_shells(doc, shells(doc).iter().filter(|x| x.id != id).cloned().collect());
    Ok(if faces { drop_faces(d, &b.faces) } else { d })
}

/// `removeSolid(doc, id, { faces })`: the group only, or with its faces.
pub fn remove_solid(doc: &Doc, id: &str, faces: bool) -> Result<Doc, Fail> {
    let b = solid(doc, id).ok_or_else(|| Fail::with("nurbs.err.no_solid", vec![("id", FailVar::Text(id.to_string()))]))?;
    let d = with_solids(doc, solids(doc).iter().filter(|x| x.id != id).cloned().collect());
    Ok(if faces { drop_faces(d, &b.faces) } else { d })
}

/// What a new face made from an item keeps of it (`lookFrom`): its layer (unless that layer is off) and colour.
pub fn look_from(doc: &Doc, it: Option<&DocItem>) -> (Option<usize>, Option<String>) {
    let Some(it) = it else { return (None, None) };
    let mut off = false;
    let mut i = it.layer;
    let mut n = 0;
    while n < 64 {
        let Some(l) = i.and_then(|k| doc.layers.get(k)) else { break };
        if l.hidden {
            off = true;
        }
        i = l.parent;
        n += 1;
    }
    if !off {
        return (it.layer, it.color.clone());
    }
    let color = it.color.clone().or_else(|| it.layer.and_then(|l| doc.layers.get(l)).and_then(|l| l.color.clone()));
    (None, color)
}

// ------------------------------------------------------------------------------------------------ solids in the patch set

fn br_items(items: &[&DocItem]) -> Vec<Item> {
    items.iter().filter_map(|i| i.surface().map(|sf| Item { surface: sf.clone(), trim: i.trim.clone() })).collect()
}

/// `exactWhy(doc, id)`: why the solid is not an exact solid, or `None` when it is (`no_solid`, `surface_other`, `no_topology`,
/// `stale_topology`, or `brep.notAnalytic`'s `surface_other` / `edge_fitted`).
pub fn exact_why(doc: &Doc, id: &str) -> Option<&'static str> {
    let Some(b) = solid(doc, id) else { return Some("no_solid") };
    let Ok(faces) = faces_of(doc, id) else { return Some("no_solid") };
    let its = br_items(&faces);
    let Some(brep) = &b.brep else {
        return Some(if its.iter().any(|i| an::recognise(&i.surface).kind.is_none()) { "surface_other" } else { "no_topology" });
    };
    let stale = match &brep.sig {
        None => true,
        Some(sig) => its.len() != brep.faces.len() || its.iter().enumerate().any(|(k, it)| sig.get(k).copied() != Some(br::sig_of(it))),
    };
    if stale {
        return Some("stale_topology");
    }
    br::not_analytic(brep)
}

/// `topologyOf(doc, id)`: the solid's topology when it still is the topology of its faces (exact or with fitted edges).
pub fn topology_of<'a>(doc: &'a Doc, id: &str) -> Option<&'a Brep> {
    let b = solid(doc, id)?;
    let brep = b.brep.as_ref()?;
    let sig = brep.sig.as_ref()?;
    let faces = faces_of(doc, id).ok()?;
    let its = br_items(&faces);
    (its.len() == brep.faces.len() && its.iter().enumerate().all(|(k, it)| sig.get(k).copied() == Some(br::sig_of(it)))).then_some(brep)
}

/// `measure(doc, id)`: exact volume, area and centroid of a solid that carries exact topology, or `None`.
pub fn measure(doc: &Doc, id: &str) -> Option<br::Measure> {
    if exact_why(doc, id).is_some() {
        return None;
    }
    br::measure(&solid(doc, id)?.brep.clone()?).ok()
}

/// What `measureAny` returns: the measures and how they were got (`exact`, `surface` or `approximate`).
#[derive(Clone, Debug)]
pub struct MeasureAny {
    pub volume: f64,
    pub area: f64,
    pub centroid: [f64; 3],
    pub face_area: Vec<f64>,
    pub method: &'static str,
    pub fitted: usize,
    pub dev: f64,
}

/// `measureAny(doc, id)`: `measure`, or for topology with fitted edges or free-form faces the numbers of `freeform::measure`;
/// `None` when the solid has no topology or cannot be measured.
pub fn measure_any(doc: &Doc, id: &str) -> Option<MeasureAny> {
    if let Some(m) = measure(doc, id) {
        return Some(MeasureAny {
            volume: m.volume,
            area: m.area,
            centroid: m.centroid,
            face_area: m.face_area,
            method: "exact",
            fitted: 0,
            dev: 0.0,
        });
    }
    let brep = topology_of(doc, id)?;
    let faces = faces_of(doc, id).ok()?;
    let m = crate::nurbs_freeform::measure(brep, &br_items(&faces)).ok()?;
    Some(MeasureAny {
        volume: m.volume,
        area: m.area,
        centroid: m.centroid,
        face_area: m.face_area,
        method: m.method,
        fitted: m.fitted,
        dev: m.dev,
    })
}

/// The most other names a face keeps (`MAX_AKA`).
pub const MAX_AKA: usize = 64;
/// `akaOf(name, sources)`: the other names a face answers to: the names (and earlier `aka`) of the faces it is made of, less its
/// own, each once. A source is `(name, aka)`; `None` entries are skipped.
pub fn aka_of(name: &str, sources: &[Option<(&str, &[String])>]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for (n0, aka) in sources.iter().flatten() {
        for n in std::iter::once(*n0).chain(aka.iter().map(|x| x.as_str())) {
            if !n.is_empty() && n != name && !out.iter().any(|o| o == n) && out.len() < MAX_AKA {
                out.push(n.to_string());
            }
        }
    }
    out
}

/// What the topology of a new solid reports (`deriveTopology`'s `report`).
#[derive(Clone, Debug, PartialEq)]
pub struct TopologyReport {
    pub ok: bool,
    pub why: Option<String>,
    pub edges: Option<usize>,
    pub exact: Option<usize>,
    pub fitted: Option<usize>,
}

/// `deriveTopology(doc, id, { tol })`: the exact topology of a solid made from faces, found by sewing the faces into a shell
/// (`nurbs_step::shell_of`) and reading edges and vertices off it (`nurbs_brep::from_shell`). The document is returned
/// unchanged, with `ok: false` and the reason, when that cannot be done.
pub fn derive_topology(doc: &Doc, id: &str, tol: f64) -> Result<(Doc, TopologyReport), Fail> {
    solid(doc, id).ok_or_else(|| Fail::with("nurbs.err.no_solid", vec![("id", FailVar::Text(id.to_string()))]))?;
    let faces = faces_of(doc, id)?;
    let its = br_items(&faces);
    let refused = |why: String| (doc.clone(), TopologyReport { ok: false, why: Some(why), edges: None, exact: None, fitted: None });
    let sh = match crate::nurbs_step::shell_of(&its, tol) {
        Ok(x) => x,
        Err(why) => return Ok(refused(why)),
    };
    let mut size = 0.0f64;
    for it in &its {
        size = js::max(size, s::size(&it.surface));
    }
    let Some(r) = br::from_shell(&sh.shell, 1e-9 * size, js::max(tol, 1e-6 * size)) else { return Ok(refused("topology".to_string())) };
    let brep = Brep { tol: Some(tol), ..br::with_sig(&r.brep, &its) };
    let json = br::brep_to_json(&brep);
    let n_edges = brep.edges.len();
    let list = solids(doc)
        .iter()
        .map(|x| if x.id == id { SolidRec { brep: Some(brep.clone()), brep_json: Some(json.clone()), ..x.clone() } } else { x.clone() })
        .collect();
    Ok((with_solids(doc, list), TopologyReport { ok: true, why: None, edges: Some(n_edges), exact: Some(r.exact), fitted: Some(r.fitted) }))
}

/// The options of a Boolean's exact or surface path.
#[derive(Clone, Debug)]
pub struct BoolOpts {
    pub tol: f64,
    pub keep: bool,
    pub name: String,
    pub verify: bool,
    pub edge_tol: Option<f64>,
    /// Why the exact path refused (the report says so).
    pub exact_why: Option<String>,
}
impl Default for BoolOpts {
    fn default() -> Self {
        BoolOpts { tol: TOL, keep: false, name: String::new(), verify: true, edge_tol: None, exact_why: None }
    }
}

/// What a Boolean's report says (`surfaceBoolean`'s `report`).
#[derive(Clone, Debug)]
pub struct SurfaceBoolReport {
    pub op: String,
    pub tol: f64,
    pub method: &'static str,
    pub exact_why: Option<String>,
    pub faces: usize,
    pub triangles: usize,
    pub volume: f64,
    pub area: f64,
    pub centroid: [f64; 3],
    pub edge_tol: f64,
    pub edge_dev: f64,
    pub fitted_edges: usize,
    pub point_tol: f64,
    pub stats: crate::nurbs_sbool::SbStats,
    pub closed_again: Option<bool>,
    pub open_again: Option<usize>,
    pub volume_again: Option<f64>,
    pub size: f64,
    pub edges: usize,
    pub vertices: usize,
    pub loops: usize,
    pub shells: usize,
    pub genus: f64,
}

/// The outcome of the surface path: the new document, or why this Boolean is not the surface path's.
#[derive(Clone, Debug)]
pub enum SurfaceBool {
    Done { doc: Doc, id: String, report: Box<SurfaceBoolReport> },
    Why { why: String, vars: Vec<(String, String)> },
}

fn why_of(r: crate::nurbs_analytic::Refuse) -> SurfaceBool {
    SurfaceBool::Why { why: r.why, vars: r.vars }
}

/// `surfaceBoolean(doc, A, B, op, o)` (0.12 KRN.1 phase 3): the surface path of `boolean()` (nurbs_sbool) -- both solids carry
/// topology and at least one face is free-form (or the caller asks for it by name). Faces exact, new edges marched.
pub fn surface_boolean(doc: &Doc, a: &str, b: &str, op: &str, o: &BoolOpts) -> Result<SurfaceBool, Fail> {
    let (Some(ta), Some(tb)) = (topology_of(doc, a), topology_of(doc, b)) else {
        return Ok(SurfaceBool::Why { why: "no_topology".into(), vars: vec![] });
    };
    let nos = |id: &str| Fail::with("nurbs.err.no_solid", vec![("id", FailVar::Text(id.to_string()))]);
    let (ra, _rb) = (solid(doc, a).ok_or_else(|| nos(a))?, solid(doc, b).ok_or_else(|| nos(b))?);
    let src = [faces_of(doc, a)?, faces_of(doc, b)?];
    let sa = crate::nurbs_sbool::Solid { brep: ta.clone(), items: br_items(&src[0]) };
    let sb = crate::nurbs_sbool::Solid { brep: tb.clone(), items: br_items(&src[1]) };
    let edge_tol = o.edge_tol.filter(|x| *x != 0.0).unwrap_or(crate::nurbs_ssi::EDGE_TOL);
    let res = match crate::nurbs_sbool::boolean(&sa, &sb, op, o.tol, edge_tol) {
        Ok(crate::nurbs_sbool::SbOut::Empty) => {
            return Err(Fail::with("nurbs.err.bool_empty", vec![("op", FailVar::Text(op.to_string()))]));
        }
        Ok(crate::nurbs_sbool::SbOut::Done(r)) => *r,
        Err(r) => return Ok(why_of(r)),
    };
    let mut used = used_ids(doc);
    let mut new_items: Vec<DocItem> = Vec::new();
    for (k, f) in res.items.iter().enumerate() {
        let from = res.from.get(k).copied();
        let srcf = from.and_then(|(sd, fc)| src.get(sd).and_then(|l| l.get(fc)).copied());
        let id = next_item_id(doc, &mut used);
        let mut it = DocItem::new(&id, srcf.map(|x| x.name.as_str()).unwrap_or(""), crate::nurbs_doc::Geom::Surface(f.surface.clone()));
        let (layer, color) = look_from(doc, srcf);
        it.layer = layer;
        it.color = color;
        it.trim = f.trim.clone();
        new_items.push(it);
    }
    let its: Vec<Item> =
        new_items.iter().filter_map(|i| i.surface().map(|sf| Item { surface: sf.clone(), trim: i.trim.clone() })).collect();
    let brep = Brep { tol: Some(o.tol), ..br::with_sig(&res.brep, &its) };
    let chk = br::check(&brep);
    let m = match crate::nurbs_freeform::measure(&brep, &its) {
        Ok(m) => m,
        Err(r) => return Ok(why_of(r)),
    };
    // an input edge that was fitted through sewn points (not marched) is still in the result, further from its faces than a
    // 'surface' result may be (measured): this Boolean is the mesh path's
    if m.method == "approximate" {
        return Ok(SurfaceBool::Why { why: "edge_sewn".into(), vars: vec![("dev".into(), js::num_str(m.dev))] });
    }
    if let (Ok(x), Ok(y)) = (crate::nurbs_freeform::measure(ta, &br_items(&src[0])), crate::nurbs_freeform::measure(tb, &br_items(&src[1])))
    {
        // fitted edges may lie edgeTol off their faces, so each volume may be off by that much over its area
        if !volume_in_bounds(op, x.volume, y.volume, m.volume, edge_tol * (x.area + y.area + m.area)) {
            return Ok(SurfaceBool::Why { why: "volume_bounds".into(), vars: vec![] });
        }
    }
    let mut again: Option<Sew> = None;
    if o.verify {
        let faces: Vec<SewFace> =
            new_items.iter().zip(&its).map(|(i, x)| SewFace { item: x.clone(), id: i.id.clone(), open_at: None }).collect();
        again = sew(&faces, &SewOpts { tol: o.tol, weld: None, gap: None, brep: Some(&brep) }).ok();
        match &again {
            Some(g) if g.closed && (g.volume - m.volume).abs() <= DISPLAY_VOL * m.area * o.tol => {}
            _ => return Ok(SurfaceBool::Why { why: "display_open".into(), vars: vec![] }),
        }
    }
    let mut d = doc.clone();
    if !o.keep {
        d = remove_solid(&remove_solid(&d, a, true)?, b, true)?;
    }
    let sid = {
        let mut n = solids(&d).len() + 1;
        while used.contains(&format!("b{n}")) {
            n += 1;
        }
        format!("b{n}")
    };
    let faces: Vec<String> = new_items.iter().map(|i| i.id.clone()).collect();
    let mut items = d.items.clone();
    items.extend(new_items);
    let name = crate::nurbs_doc::clean_name(
        &serde_json::json!(if o.name.is_empty() { ra.name.clone() } else { o.name.clone() }),
        crate::nurbs_doc::CAPS.name,
    );
    let mut list: Vec<SolidRec> = solids(&d).to_vec();
    list.push(SolidRec { id: sid.clone(), name, faces, brep: Some(brep.clone()), brep_json: Some(br::brep_to_json(&brep)) });
    let d = with_solids(&Doc { items, ..d }, list);
    let (_, _, size) = br::bbox_of(&brep);
    Ok(SurfaceBool::Done {
        doc: d,
        id: sid,
        report: Box::new(SurfaceBoolReport {
            op: op.to_string(),
            tol: o.tol,
            method: m.method,
            exact_why: o.exact_why.clone(),
            faces: res.items.len(),
            triangles: again.as_ref().map(|g| g.triangles).unwrap_or(0),
            volume: m.volume,
            area: m.area,
            centroid: m.centroid,
            edge_tol,
            edge_dev: js::max(m.dev, res.stats.dev),
            fitted_edges: m.fitted,
            point_tol: crate::nurbs_ssi::POINT_TOL,
            stats: res.stats,
            closed_again: if o.verify { Some(again.as_ref().is_some_and(|g| g.closed)) } else { None },
            open_again: again.as_ref().map(|g| g.open_edges + g.non_manifold),
            volume_again: again.as_ref().map(|g| g.volume),
            size,
            edges: chk.e,
            vertices: chk.v,
            loops: chk.l,
            shells: chk.shells,
            genus: chk.genus,
        }),
    })
}

/// The options of `addSolid`.
#[derive(Clone, Debug)]
pub struct AddSolidOpts<'a> {
    pub name: &'a str,
    pub tol: f64,
    pub weld: Option<f64>,
    pub gap: Option<f64>,
    /// Find the topology of the solid from its faces (see [`derive_topology`]).
    pub topology: bool,
    pub brep: Option<&'a Brep>,
}
impl Default for AddSolidOpts<'_> {
    fn default() -> Self {
        AddSolidOpts { name: "", tol: TOL, weld: None, gap: None, topology: true, brep: None }
    }
}
/// What `addSolid` reports: the numbers of the sewn mesh and, when asked for, the topology's.
#[derive(Clone, Debug)]
pub struct AddSolidReport {
    pub sew: SewReport,
    pub topology: Option<TopologyReport>,
}

/// `addSolid(doc, faceIds, opts)`: the surfaces made one solid (they must close). A sheet goes in whole or not at all.
pub fn add_solid(doc: &Doc, face_ids: &[String], o: &AddSolidOpts) -> Result<(Doc, String, AddSolidReport), Fail> {
    let mut ids: Vec<String> = Vec::new();
    for f in face_ids {
        if !ids.contains(f) {
            ids.push(f.clone());
        }
    }
    if ids.is_empty() {
        return Err(Fail::new("nurbs.err.solid_none"));
    }
    let mut items: Vec<&DocItem> = Vec::new();
    for id in &ids {
        match doc.items.iter().find(|i| i.id == *id) {
            Some(it) if it.is_surface() => items.push(it),
            _ => return Err(Fail::with("nurbs.err.no_item", vec![("id", FailVar::Text(id.clone()))])),
        }
    }
    for id in &ids {
        if let Some(b) = solid_of(doc, id) {
            return Err(Fail::with(
                "nurbs.err.solid_taken",
                vec![
                    ("id", FailVar::Text(id.clone())),
                    ("solid", FailVar::Text(if b.name.is_empty() { b.id.clone() } else { b.name.clone() })),
                ],
            ));
        }
    }
    // MW.1723: a sheet goes into a solid whole or not at all
    let used: Vec<&ShellRec> = shells(doc).iter().filter(|h| h.faces.iter().any(|f| ids.contains(f))).collect();
    let sheet_name = |h: &ShellRec| FailVar::Text(if h.name.is_empty() { h.id.clone() } else { h.name.clone() });
    for h in &used {
        if !h.faces.iter().all(|f| ids.contains(f)) {
            return Err(Fail::with("nurbs.err.sheet_part", vec![("sheet", sheet_name(h))]));
        }
    }
    for h in &used {
        if !h.open.is_empty() {
            return Err(Fail::with("nurbs.err.sheet_opened", vec![("sheet", sheet_name(h)), ("n", FailVar::Num(h.open.len() as f64))]));
        }
    }
    let faces: Vec<SewFace> = items
        .iter()
        .filter_map(|i| {
            i.surface().map(|sf| SewFace { item: Item { surface: sf.clone(), trim: i.trim.clone() }, id: i.id.clone(), open_at: None })
        })
        .collect();
    let sw = sew(&faces, &SewOpts { tol: o.tol, weld: o.weld, gap: o.gap, brep: o.brep })?;
    must_close(&sw, o.name)?;
    let id = next_solid_id(doc);
    let base = if used.is_empty() {
        doc.clone()
    } else {
        with_shells(doc, shells(doc).iter().filter(|h| !used.iter().any(|u| u.id == h.id)).cloned().collect())
    };
    let mut list: Vec<SolidRec> = solids(doc).to_vec();
    list.push(SolidRec { id: id.clone(), name: clean_name(&serde_json::json!(o.name)), faces: ids, brep: None, brep_json: None });
    let d = with_solids(&base, list);
    let (doc_out, topology) = if o.topology {
        let (d2, rep) = derive_topology(&d, &id, o.tol)?;
        (d2, Some(rep))
    } else {
        (d, None)
    };
    Ok((doc_out, id, AddSolidReport { sew: sew_report(&sw), topology }))
}

/// One face handed to `addFaces`.
#[derive(Clone, Debug)]
pub struct NewFace {
    pub surface: s::Surface,
    pub trim: Option<t::Trim>,
    pub name: Option<String>,
    pub aka: Vec<String>,
}
/// The options of `addFaces`.
#[derive(Clone, Debug, Default)]
pub struct AddFacesOpts<'a> {
    pub topology: bool,
    pub weld: Option<f64>,
    pub gap: Option<f64>,
    pub brep: Option<&'a Brep>,
    /// `look`: the layer and colour the new faces take.
    pub look: (Option<usize>, Option<String>),
}

/// `addFaces(doc, list, name, tol, opts)`: surfaces into the doc (fresh ids), then one solid of them.
pub fn add_faces(doc: &Doc, list: &[NewFace], name: &str, tol: f64, o: &AddFacesOpts) -> Result<(Doc, String, AddSolidReport), Fail> {
    let mut used: HashSet<String> = doc.items.iter().map(|i| i.id.clone()).chain(solids(doc).iter().map(|b| b.id.clone())).collect();
    let mut items: Vec<DocItem> = Vec::new();
    for f in list {
        let id = next_item_id(doc, &mut used);
        let nm = match &f.name {
            Some(n) if !n.is_empty() => clean_name(&serde_json::json!(n)),
            _ => clean_name(&serde_json::json!(name)),
        };
        let sf = &f.surface;
        let surface = s::clean_surface(
            sf.deg_u as i64,
            sf.deg_v as i64,
            &sf.knots_u,
            &sf.knots_v,
            &sf.cvs,
            sf.w.as_deref(),
            crate::nurbs_curve::MAX_CVS,
            crate::nurbs_curve::MAX_DEG,
        )
        .map_err(Fail::new)?;
        let mut it = DocItem::new(&id, &nm, crate::nurbs_doc::Geom::Surface(surface));
        it.layer = o.look.0;
        it.color = o.look.1.clone();
        if let Some(tr) = &f.trim {
            let sfc = it.surface().cloned();
            if let Some(sfc) = sfc {
                it.trim = t::clean_trim(tr.outer.as_deref(), Some(&tr.holes), &sfc)?;
            }
        }
        if !f.aka.is_empty() {
            let cleaned: Vec<String> = f.aka.iter().map(|n| clean_name(&serde_json::json!(n))).collect();
            let a = aka_of(&it.name, &[Some(("", &cleaned))]);
            if !a.is_empty() {
                it.aka = a;
            }
        }
        items.push(it);
    }
    let mut d = doc.clone();
    d.items.extend(items.iter().cloned());
    let ids: Vec<String> = items.iter().map(|i| i.id.clone()).collect();
    add_solid(&d, &ids, &AddSolidOpts { name, tol, weld: o.weld, gap: o.gap, topology: o.topology, brep: o.brep })
}

/// `withTopology(r, make)`: a primitive carries its exact topology from the moment it is made; the report says whether it does.
/// `make` gets the solid's surfaces and returns its topology (or `None`).
pub fn with_topology(doc: &Doc, id: &str, make: impl FnOnce(&[s::Surface]) -> Option<Brep>) -> Result<(Doc, bool), Fail> {
    let faces = faces_of(doc, id)?;
    let surfs: Vec<s::Surface> = faces.iter().filter_map(|i| i.surface().cloned()).collect();
    let its = br_items(&faces);
    let Some(b) = make(&surfs) else { return Ok((doc.clone(), false)) };
    if !br::check(&b).ok {
        return Ok((doc.clone(), false));
    }
    let brep = br::with_sig(&b, &its);
    let json = br::brep_to_json(&brep);
    let list = solids(doc)
        .iter()
        .map(|x| if x.id == id { SolidRec { brep: Some(brep.clone()), brep_json: Some(json.clone()), ..x.clone() } } else { x.clone() })
        .collect();
    Ok((with_solids(doc, list), true))
}

/// `box(doc, { corner, size, name })`: an axis-aligned box as six planar faces with its exact topology. Returns the document,
/// the solid's id and the report (`exact`: the topology was made).
pub fn box_(doc: &Doc, corner: [f64; 3], size: [f64; 3], name: &str) -> Result<(Doc, String, AddSolidReport, bool), Fail> {
    if !size.iter().all(|v| v.is_finite() && *v > 0.0) || !corner.iter().all(|v| v.is_finite()) {
        return Err(Fail::new("nurbs.err.solid_size"));
    }
    let p = |i: f64, j: f64, k: f64| [corner[0] + size[0] * i, corner[1] + size[1] * j, corner[2] + size[2] * k];
    let quads = [
        [p(0.0, 0.0, 0.0), p(0.0, 1.0, 0.0), p(1.0, 1.0, 0.0), p(1.0, 0.0, 0.0)],
        [p(0.0, 0.0, 1.0), p(1.0, 0.0, 1.0), p(1.0, 1.0, 1.0), p(0.0, 1.0, 1.0)],
        [p(0.0, 0.0, 0.0), p(1.0, 0.0, 0.0), p(1.0, 0.0, 1.0), p(0.0, 0.0, 1.0)],
        [p(0.0, 1.0, 0.0), p(0.0, 1.0, 1.0), p(1.0, 1.0, 1.0), p(1.0, 1.0, 0.0)],
        [p(0.0, 0.0, 0.0), p(0.0, 0.0, 1.0), p(0.0, 1.0, 1.0), p(0.0, 1.0, 0.0)],
        [p(1.0, 0.0, 0.0), p(1.0, 1.0, 0.0), p(1.0, 1.0, 1.0), p(1.0, 0.0, 1.0)],
    ];
    let faces: Vec<NewFace> = quads
        .iter()
        .map(|q| NewFace { surface: crate::nurbs_construct::planar_patch(q[0], q[1], q[2], q[3]), trim: None, name: None, aka: Vec::new() })
        .collect();
    let (d, id, rep) = add_faces(doc, &faces, name, TOL, &AddFacesOpts::default())?;
    let corners: Vec<Vec<[f64; 3]>> =
        faces.iter().map(|f| vec![f.surface.cvs[0][0], f.surface.cvs[1][0], f.surface.cvs[1][1], f.surface.cvs[0][1]]).collect();
    let (d2, exact) = with_topology(&d, &id, |surfs| br::box_brep(surfs, &corners, p(0.5, 0.5, 0.5)))?;
    Ok((d2, id, rep, exact))
}

/// `transform(doc, id, M, { tol })`: the solid moved by a rigid motion or a mirror (16 numbers row by row): its faces' control points
/// and its topology (the faces' patches are laid out again for a mirror, which only exact line / circle / ellipse topology allows).
pub fn transform(doc: &Doc, id: &str, m: &[f64; 16], tol: f64) -> Result<Doc, Fail> {
    use crate::nurbs_analytic::{ACurve, Spline};
    use crate::nurbs_curve::Curve;
    let bad = |why: &str| Fail::with("nurbs.err.transform", vec![("why", FailVar::Text(why.to_string()))]);
    let b = solid(doc, id).ok_or_else(|| Fail::with("nurbs.err.no_solid", vec![("id", FailVar::Text(id.to_string()))]))?;
    if !m.iter().all(|x| x.is_finite()) {
        return Err(bad("matrix"));
    }
    let r = [[m[0], m[1], m[2]], [m[4], m[5], m[6]], [m[8], m[9], m[10]]];
    let d3 = |a: [f64; 3], b2: [f64; 3]| a[0] * b2[0] + a[1] * b2[1] + a[2] * b2[2];
    for i in 0..3 {
        for j in i..3 {
            if (d3(r[i], r[j]) - if i == j { 1.0 } else { 0.0 }).abs() > 1e-12 {
                return Err(bad("matrix"));
            }
        }
    }
    let mirror = d3(r[0], v::cross(r[1], r[2])) < 0.0;
    let pp = |p: [f64; 3]| v::xform(m, p, 1.0);
    let dd = |d: [f64; 3]| v::xform(m, d, 0.0);
    let dm = |d: [f64; 3]| {
        let x = dd(d);
        if mirror { [-x[0], -x[1], -x[2]] } else { x }
    };
    let its = faces_of(doc, id)?;
    let br0 = topology_of(doc, id);
    let rec = |rc: &Rec| -> Rec {
        match rc {
            Rec::Nurbs => Rec::Nurbs,
            Rec::Analytic(a) => {
                let mut n = *a;
                n.o = pp(a.o);
                n.x = dd(a.x);
                n.y = dm(a.y);
                if a.kind == an::SurfKind::Plane {
                    n.n = dd(a.n);
                } else {
                    n.z = dd(a.z);
                }
                Rec::Analytic(n)
            }
        }
    };
    let rec_a = |a: &an::ASurf| -> an::ASurf {
        match rec(&Rec::Analytic(*a)) {
            Rec::Analytic(x) => x,
            Rec::Nurbs => *a,
        }
    };
    let curve = |c: &ACurve| -> ACurve {
        match c {
            ACurve::Line { p, d } => ACurve::Line { p: pp(*p), d: dd(*d) },
            ACurve::Circle { c: cc, x, y, a, b } => ACurve::Circle { c: pp(*cc), x: dd(*x), y: dd(*y), a: *a, b: *b },
            ACurve::Ellipse { c: cc, x, y, a, b } => ACurve::Ellipse { c: pp(*cc), x: dd(*x), y: dd(*y), a: *a, b: *b },
            ACurve::Ssi(q) => an::ssi_curve(rec_a(&q.a), rec_a(&q.b), q.sg, q.mode, q.m, q.d, q.lo, q.hi),
            ACurve::Bspline(sp) => {
                let cv = Curve { cvs: sp.curve.cvs.iter().map(|q| pp(*q)).collect(), ..sp.curve.clone() };
                let mut out = an::bspline_curve(cv, sp.dev);
                if !sp.fitted {
                    if let ACurve::Bspline(o) = &mut out {
                        let o: &mut Spline = o;
                        o.fitted = false;
                        o.dev = 0.0;
                    }
                }
                out
            }
        }
    };
    let brep: Option<Brep>;
    let items: Vec<DocItem>;
    if mirror {
        let Some(bp) = br0 else { return Err(bad("mirror")) };
        if bp.surfaces.iter().any(|r| matches!(r, Rec::Nurbs))
            || bp.edges.iter().any(|e| !matches!(e.c, ACurve::Line { .. } | ACurve::Circle { .. } | ACurve::Ellipse { .. }))
        {
            return Err(bad("mirror"));
        }
        let moved = Brep {
            surfaces: bp.surfaces.iter().map(&rec).collect(),
            vertices: bp.vertices.iter().map(|q| pp(*q)).collect(),
            edges: bp.edges.iter().map(|e| br::Edge { c: curve(&e.c), t: e.t, v: e.v }).collect(),
            faces: bp
                .faces
                .iter()
                .map(|f| br::Face { s: f.s, out: f.out, loops: f.loops.iter().map(|l| l.iter().rev().map(|ce| -*ce).collect()).collect() })
                .collect(),
            sig: None,
            tol: None,
        };
        let laid = br::to_faces(&moved, bp.tol.unwrap_or(tol), None).map_err(|_| bad("mirror"))?;
        items = its
            .iter()
            .enumerate()
            .map(|(k, it)| {
                let mut n = (*it).clone();
                n.patch = None;
                if let Some(li) = laid.items.get(k) {
                    n.geom = crate::nurbs_doc::Geom::Surface(li.surface.clone());
                    n.trim = li.trim.clone();
                }
                n
            })
            .collect();
        brep = Some(Brep { tol: Some(bp.tol.unwrap_or(tol)), ..br::with_sig(&laid.brep, &br_items_owned(&items)) });
    } else {
        items = its
            .iter()
            .map(|it| {
                let mut n = (*it).clone();
                n.patch = None;
                if let Some(sf) = it.surface() {
                    let mut sf2 = sf.clone();
                    sf2.cvs = sf.cvs.iter().map(|row| row.iter().map(|q| pp(*q)).collect()).collect();
                    n.geom = crate::nurbs_doc::Geom::Surface(sf2);
                }
                n
            })
            .collect();
        brep = br0.map(|bp| {
            let moved = Brep {
                surfaces: bp.surfaces.iter().map(&rec).collect(),
                vertices: bp.vertices.iter().map(|q| pp(*q)).collect(),
                edges: bp.edges.iter().map(|e| br::Edge { c: curve(&e.c), t: e.t, v: e.v }).collect(),
                faces: bp.faces.clone(),
                sig: None,
                tol: None,
            };
            Brep { tol: bp.tol, ..br::with_sig(&moved, &br_items_owned(&items)) }
        });
    }
    let mut d = doc.clone();
    for it in &items {
        if let Some(slot) = d.items.iter_mut().find(|x| x.id == it.id) {
            *slot = it.clone();
        }
    }
    let list = solids(doc)
        .iter()
        .map(|x| {
            if x.id != id {
                return x.clone();
            }
            let json = brep.as_ref().map(br::brep_to_json);
            SolidRec { brep: brep.clone(), brep_json: json, ..x.clone() }
        })
        .collect();
    let _ = b;
    Ok(with_solids(&d, list))
}

fn br_items_owned(items: &[DocItem]) -> Vec<Item> {
    items.iter().filter_map(|i| i.surface().map(|sf| Item { surface: sf.clone(), trim: i.trim.clone() })).collect()
}

// ------------------------------------------------------------------------------------------------ the exact path

/// What `exactBoolean`'s `report` says (the exact path: `method` is always `exact`).
#[derive(Clone, Debug)]
pub struct ExactBoolReport {
    pub op: String,
    pub tol: f64,
    pub faces: usize,
    pub triangles: usize,
    pub volume: f64,
    pub area: f64,
    pub centroid: [f64; 3],
    /// Pairs of faces that touch without crossing (the result has a wall of zero thickness there).
    pub touches: usize,
    pub closed_again: Option<bool>,
    pub open_again: Option<usize>,
    pub volume_again: Option<f64>,
    pub size: f64,
    pub edges: usize,
    pub vertices: usize,
    pub loops: usize,
    pub shells: usize,
    pub genus: f64,
}

/// The outcome of the exact path: the new document, or why this Boolean is not the exact path's.
#[derive(Clone, Debug)]
pub enum ExactBool {
    Done { doc: Doc, id: String, report: Box<ExactBoolReport> },
    Why { why: String, vars: Vec<(String, String)> },
}

/// `exactBoolean(doc, A, B, op, o)`: the exact path of `boolean()` (`nurbs_exact::boolean`): both solids are exact solids
/// (planes, cylinders, cones, spheres, tori). `Why` says why this Boolean goes to another path (a code).
pub fn exact_boolean(doc: &Doc, a: &str, b: &str, op: &str, o: &BoolOpts) -> Result<ExactBool, Fail> {
    use crate::nurbs_exact as ex;
    let why = |w: &str| ExactBool::Why { why: w.to_string(), vars: vec![] };
    if let Some(w) = exact_why(doc, a).or_else(|| exact_why(doc, b)) {
        return Ok(why(w));
    }
    let nos = |id: &str| Fail::with("nurbs.err.no_solid", vec![("id", FailVar::Text(id.to_string()))]);
    let (ra, rb) = (solid(doc, a).ok_or_else(|| nos(a))?, solid(doc, b).ok_or_else(|| nos(b))?);
    let (Some(ba), Some(bb)) = (ra.brep.as_ref(), rb.brep.as_ref()) else { return Ok(why("no_topology")) };
    let src = [faces_of(doc, a)?, faces_of(doc, b)?];
    let res = match ex::boolean(ba, bb, op) {
        Ok(ex::ExRes::Empty) => return Err(Fail::with("nurbs.err.bool_empty", vec![("op", FailVar::Text(op.to_string()))])),
        Ok(ex::ExRes::Done(r)) => *r,
        Err(r) => return Ok(ExactBool::Why { why: r.why, vars: r.vars }),
    };
    // a face of an input that the Boolean left as it was keeps its patch and its polygon trim (made at this tolerance or not at all)
    let mut reuse: HashMap<usize, Item> = HashMap::new();
    for (k, yes) in res.same.iter().enumerate() {
        let Some((sd, fc)) = res.from.get(k).copied().flatten() else { continue };
        let own_tol = if sd == 1 { bb.tol } else { ba.tol };
        if *yes && own_tol == Some(o.tol) {
            if let Some(it) =
                src.get(sd).and_then(|l| l.get(fc)).and_then(|i| i.surface().map(|sf| Item { surface: sf.clone(), trim: i.trim.clone() }))
            {
                reuse.insert(k, it);
            }
        }
    }
    let laid = match br::to_faces(&res.brep, o.tol, Some(&reuse)) {
        Ok(l) => l,
        Err(r) => return Ok(ExactBool::Why { why: r.why, vars: r.vars }),
    };
    let mut used = used_ids(doc);
    let mut new_items: Vec<DocItem> = Vec::new();
    for (k, f) in laid.items.iter().enumerate() {
        let from = res.from.get(k).copied().flatten();
        let srcf = from.and_then(|(sd, fc)| src.get(sd).and_then(|l| l.get(fc)).copied());
        let id = next_item_id(doc, &mut used);
        let mut it = DocItem::new(&id, srcf.map(|x| x.name.as_str()).unwrap_or(""), crate::nurbs_doc::Geom::Surface(f.surface.clone()));
        let (layer, color) = look_from(doc, srcf);
        it.layer = layer;
        it.color = color;
        it.trim = f.trim.clone();
        // a face that merged with others answers to their names too: `aka`, after its own name, in the order absorbed
        let mut sources: Vec<Option<&DocItem>> = vec![srcf];
        for g in res.also.get(k).into_iter().flatten() {
            sources.push(src.get(g.0).and_then(|l| l.get(g.1)).copied());
        }
        let pairs: Vec<Option<(&str, &[String])>> = sources.iter().map(|s| s.map(|i| (i.name.as_str(), i.aka.as_slice()))).collect();
        it.aka = aka_of(&it.name, &pairs);
        new_items.push(it);
    }
    let its: Vec<Item> =
        new_items.iter().filter_map(|i| i.surface().map(|sf| Item { surface: sf.clone(), trim: i.trim.clone() })).collect();
    let brep = Brep { tol: Some(o.tol), ..br::with_sig(&laid.brep, &its) };
    let (m, chk) = match br::measure(&brep) {
        Ok(m) => (m, br::check(&brep)),
        Err(r) => return Ok(ExactBool::Why { why: r.why, vars: r.vars }),
    };
    let (ma, mb) = (br::measure(ba), br::measure(bb));
    if let (Ok(ma), Ok(mb)) = (&ma, &mb) {
        if !volume_in_bounds(op, ma.volume, mb.volume, m.volume, 0.0) {
            return Ok(why("volume_bounds"));
        }
    } else if !m.volume.is_finite() {
        return Ok(why("volume_bounds"));
    }
    // the display check, as on the mesh path (verify: false skips it)
    let mut again: Option<Sew> = None;
    if o.verify {
        let faces: Vec<SewFace> =
            new_items.iter().zip(&its).map(|(i, x)| SewFace { item: x.clone(), id: i.id.clone(), open_at: None }).collect();
        again = sew(&faces, &SewOpts { tol: o.tol, weld: None, gap: None, brep: Some(&brep) }).ok();
        match &again {
            Some(g) if g.closed && (g.volume - m.volume).abs() <= DISPLAY_VOL * m.area * o.tol => {}
            _ => return Ok(why("display_open")),
        }
    }
    let mut d = doc.clone();
    if !o.keep {
        d = remove_solid(&remove_solid(&d, a, true)?, b, true)?;
    }
    let sid = {
        let mut n = solids(&d).len() + 1;
        while used.contains(&format!("b{n}")) {
            n += 1;
        }
        format!("b{n}")
    };
    let faces: Vec<String> = new_items.iter().map(|i| i.id.clone()).collect();
    let mut items = d.items.clone();
    items.extend(new_items);
    let name = crate::nurbs_doc::clean_name(
        &serde_json::json!(if o.name.is_empty() { ra.name.clone() } else { o.name.clone() }),
        crate::nurbs_doc::CAPS.name,
    );
    let mut list: Vec<SolidRec> = solids(&d).to_vec();
    list.push(SolidRec { id: sid.clone(), name, faces, brep: Some(brep.clone()), brep_json: Some(br::brep_to_json(&brep)) });
    let d = with_solids(&Doc { items, ..d }, list);
    let (_, _, size) = br::bbox_of(&brep);
    Ok(ExactBool::Done {
        doc: d,
        id: sid,
        report: Box::new(ExactBoolReport {
            op: op.to_string(),
            tol: o.tol,
            faces: res.brep.faces.len(),
            triangles: again.as_ref().map(|g| g.triangles).unwrap_or(0),
            volume: m.volume,
            area: m.area,
            centroid: m.centroid,
            touches: res.stats.touches,
            closed_again: if o.verify { Some(again.as_ref().is_some_and(|g| g.closed)) } else { None },
            open_again: again.as_ref().map(|g| g.open_edges + g.non_manifold),
            volume_again: again.as_ref().map(|g| g.volume),
            size,
            edges: chk.e,
            vertices: chk.v,
            loops: chk.l,
            shells: chk.shells,
            genus: chk.genus,
        }),
    })
}
