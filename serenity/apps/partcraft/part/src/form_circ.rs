//! form.js (0.17.0), circular symmetry (MW.1428): the cage repeats in `count` sectors round an axis. The cage is stored whole;
//! every edit is made on all the images of what is picked, then checked to be the same in every sector (`keepCircular`).

use crate::form_cage::*;
use crate::form_edit::*;
use crate::form_sym::*;
use crate::i18n::F;
use crate::js;
use crate::vec as V;
use crate::vec::V3;
use std::collections::{HashMap, HashSet};

/// `wrapAngle(a)`: into (-pi, pi].
pub fn wrap_angle(a: f64) -> f64 {
    a - TAU * ((a + core::f64::consts::PI) / TAU).floor()
}
/// `sectorAngle(sym)`.
pub fn sector_angle(sym: &Circ) -> f64 {
    TAU / sym.count as f64
}
/// `keptAngle(sym)`: one sector, half a sector when each is mirrored.
pub fn kept_angle(sym: &Circ) -> f64 {
    sector_angle(sym) / if sym.mirror { 2.0 } else { 1.0 }
}

/// The frame of the axis: origin o, unit axis a, u = where the first sector starts, w = a x u.
#[derive(Clone, Copy, Debug)]
pub struct AxisFrame {
    pub o: V3,
    pub a: V3,
    pub u: V3,
    pub w: V3,
}
/// `axisFrame(sym)`.
pub fn axis_frame(sym: &Circ) -> AxisFrame {
    let a = V::norm(sym.axis);
    let u = V::norm(V::sub(sym.start, V::mul(a, V::dot(sym.start, a))));
    AxisFrame { o: sym.origin, a, u, w: V::cross(a, u) }
}
/// A point's angle from the start direction, distance from the axis, height along it.
#[derive(Clone, Copy, Debug)]
pub struct Polar {
    pub angle: f64,
    pub r: f64,
    pub z: f64,
}
/// `polar(fr, p)`.
pub fn polar(fr: &AxisFrame, p: V3) -> Polar {
    let d = V::sub(p, fr.o);
    let (x, y) = (V::dot(d, fr.u), V::dot(d, fr.w));
    Polar { angle: js::atan2(y, x), r: js::hypot2(x, y), z: V::dot(d, fr.a) }
}
/// `fromPolar(fr, angle, r, z)`.
pub fn from_polar(fr: &AxisFrame, angle: f64, r: f64, z: f64) -> V3 {
    V::add(fr.o, V::add(V::mul(fr.a, z), V::add(V::mul(fr.u, r * js::cos(angle)), V::mul(fr.w, r * js::sin(angle)))))
}

/// A move of a circular symmetry: a turn, or a turn with a mirror (faces turn over).
#[derive(Clone, Copy, Debug)]
pub struct SectorMove {
    pub flip: bool,
    pub identity: bool,
    c: f64,
    s: f64,
    fr: AxisFrame,
}
impl SectorMove {
    /// `dir(v)`.
    pub fn dir(&self, v: V3) -> V3 {
        if self.identity {
            return v;
        }
        let fr = &self.fr;
        let (h, x, y) = (V::dot(v, fr.a), V::dot(v, fr.u), V::dot(v, fr.w));
        let (c, s) = (self.c, self.s);
        let xx = if self.flip { c * x + s * y } else { c * x - s * y };
        let yy = if self.flip { s * x - c * y } else { s * x + c * y };
        [0, 1, 2].map(|i| h * fr.a[i] + xx * fr.u[i] + yy * fr.w[i])
    }
    /// `point(p)`.
    pub fn point(&self, p: V3) -> V3 {
        if self.identity { p } else { V::add(self.fr.o, self.dir(V::sub(p, self.fr.o))) }
    }
}
/// `sectorMoves(sym)`: the identity first.
pub fn sector_moves(sym: &Circ) -> Vec<SectorMove> {
    let fr = axis_frame(sym);
    let al = sector_angle(sym);
    let mut out = Vec::new();
    for flip in if sym.mirror { vec![false, true] } else { vec![false] } {
        for k in 0..sym.count {
            let turn = k as f64 * al + if flip { al } else { 0.0 };
            out.push(SectorMove { flip, identity: !flip && k == 0, c: js::cos(turn), s: js::sin(turn), fr });
        }
    }
    out
}

/// `vertexAt(verts, tol)`: a finder of the vertex lying at a point.
#[derive(Clone, Debug)]
pub struct VertexAt {
    size: f64,
    grid: HashMap<(i64, i64, i64), Vec<usize>>,
}
impl VertexAt {
    pub fn new(verts: &[V3], tol: f64) -> VertexAt {
        let mut f = VertexAt { size: tol * 10.0, grid: HashMap::new() };
        for i in 0..verts.len() {
            f.add(verts, i);
        }
        f
    }
    fn cell(&self, p: V3) -> (i64, i64, i64) {
        let c = |x: f64| js::round(x / self.size) as i64;
        (c(p[0]), c(p[1]), c(p[2]))
    }
    pub fn add(&mut self, verts: &[V3], i: usize) {
        let k = self.cell(verts[i]);
        self.grid.entry(k).or_default().push(i);
    }
    /// `find(q)`: the vertex within `tol` of q (-1 none).
    pub fn find(&self, verts: &[V3], tol: f64, q: V3) -> i64 {
        let c = self.cell(q);
        for dx in -1..=1i64 {
            for dy in -1..=1i64 {
                for dz in -1..=1i64 {
                    if let Some(l) = self.grid.get(&(c.0 + dx, c.1 + dy, c.2 + dz)) {
                        for &j in l {
                            if V::len(V::sub(verts[j], q)) <= tol {
                                return j as i64;
                            }
                        }
                    }
                }
            }
        }
        -1
    }
}

/// The image table of a circular cage and what the edits need from it.
pub struct Circular<'a> {
    pub form: &'a Form,
    pub sym: Circ,
    pub moves: Vec<SectorMove>,
    pub perm: Vec<Vec<i64>>,
    pub pol: Vec<Polar>,
    pub fr: AxisFrame,
    face_at: HashMap<Vec<usize>, usize>,
    size: f64,
    al: f64,
}
/// `circular(form)`; `None` when the cage has no circular symmetry.
pub fn circular(form: &Form) -> Option<Circular<'_>> {
    let Some(Sym::Circular(sym)) = &form.sym else { return None };
    let moves = sector_moves(sym);
    let fr = axis_frame(sym);
    let al = kept_angle(sym);
    let size = size_of(form);
    let tol = 1e-6 * size;
    let find = VertexAt::new(&form.verts, tol);
    let perm: Vec<Vec<i64>> = moves
        .iter()
        .map(|g| {
            form.verts
                .iter()
                .enumerate()
                .map(|(v, p)| if g.identity { v as i64 } else { find.find(&form.verts, tol, g.point(*p)) })
                .collect()
        })
        .collect();
    let pol = form.verts.iter().map(|p| polar(&fr, *p)).collect();
    let face_at = form.faces.iter().enumerate().map(|(i, f)| (face_set_key(f), i)).collect();
    Some(Circular { form, sym: sym.clone(), moves, perm, pol, fr, face_at, size, al })
}
fn uniq<T: Copy + Eq + std::hash::Hash>(it: impl IntoIterator<Item = T>) -> Vec<T> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for x in it {
        if seen.insert(x) {
            out.push(x);
        }
    }
    out
}
impl Circular<'_> {
    fn off_axis(&self, v: usize) -> bool {
        self.pol[v].r > 1e-6 * self.size
    }
    /// `orbit(v)`.
    pub fn orbit(&self, v: usize) -> Vec<usize> {
        uniq(self.perm.iter().map(|q| q[v]).filter(|w| *w >= 0).map(|w| w as usize))
    }
    /// `verts(ids)`.
    pub fn verts(&self, ids: &[usize]) -> Vec<usize> {
        uniq(ids.iter().flat_map(|&v| self.perm.iter().filter_map(move |q| if q[v] >= 0 { Some(q[v] as usize) } else { None })))
    }
    /// `edges(keys)`.
    pub fn edges(&self, keys: &[EKey]) -> Vec<EKey> {
        uniq(keys.iter().flat_map(|&(a, b)| {
            self.perm.iter().filter_map(move |q| if q[a] >= 0 && q[b] >= 0 { Some(ek(q[a] as usize, q[b] as usize)) } else { None })
        }))
    }
    /// `faces(ids)`.
    pub fn faces(&self, ids: &[usize]) -> Vec<usize> {
        let mut out = Vec::new();
        let mut seen = HashSet::new();
        for &fi in ids {
            let Some(f) = self.form.faces.get(fi) else { continue };
            for q in &self.perm {
                let img: Option<Vec<usize>> = f.iter().map(|&v| if q[v] >= 0 { Some(q[v] as usize) } else { None }).collect();
                if let Some(i) = img.and_then(|g| self.face_at.get(&face_set_key(&g)).copied()) {
                    if seen.insert(i) {
                        out.push(i);
                    }
                }
            }
        }
        out
    }
    /// `expand(sel)`.
    pub fn expand(&self, sel: &Sel) -> Sel {
        Sel { verts: self.verts(&sel.verts), edges: self.edges(&sel.edges), faces: self.faces(&sel.faces) }
    }
    /// `sources(ids)`: for every vertex the image of it that stands for them all.
    pub fn sources(&self, ids: &[usize]) -> Vec<usize> {
        let picked: HashSet<usize> = ids.iter().copied().collect();
        let lead = ids.iter().copied().find(|&v| self.off_axis(v));
        let at = match lead {
            Some(l) => self.pol[l].angle,
            None => self.al / 2.0,
        };
        let n = self.form.verts.len();
        let mut src: Vec<usize> = (0..n).collect();
        let mut seen = vec![false; n];
        let rank = |v: usize| (if picked.contains(&v) { 0.0 } else { 10.0 }) + wrap_angle(self.pol[v].angle - at).abs();
        for v in 0..n {
            if seen[v] {
                continue;
            }
            let all = self.orbit(v);
            let mut best = v;
            for &w in &all {
                if rank(w) < rank(best) - 1e-9 {
                    best = w;
                }
            }
            for &w in &all {
                seen[w] = true;
                src[w] = best;
            }
        }
        src
    }
    /// `settle(v, p)`: p laid onto what the moves that keep v in place keep.
    pub fn settle(&self, v: usize, p: V3) -> V3 {
        let stay: Vec<V3> = self.moves.iter().enumerate().filter(|(i, _)| self.perm[*i][v] == v as i64).map(|(_, g)| g.point(p)).collect();
        if stay.len() < 2 { p } else { avg(&stay) }
    }
    /// `vectors(keys, vec)`: a direction for each end of the picked edges and their images.
    pub fn vectors(&self, keys: &[EKey], vec: V3) -> HashMap<usize, V3> {
        let mut order: Vec<usize> = Vec::new();
        let mut sum: HashMap<usize, Vec<V3>> = HashMap::new();
        let mut done: HashSet<(i64, i64)> = HashSet::new();
        for &(a, b) in keys {
            for (i, q) in self.perm.iter().enumerate() {
                let key = if q[a] < q[b] { (q[a], q[b]) } else { (q[b], q[a]) };
                if !done.insert(key) {
                    continue;
                }
                let d = self.moves[i].dir(vec);
                for v in [q[a], q[b]] {
                    if v < 0 {
                        continue;
                    }
                    let v = v as usize;
                    if !sum.contains_key(&v) {
                        order.push(v);
                    }
                    sum.entry(v).or_default().push(d);
                }
            }
        }
        order.into_iter().map(|v| (v, avg(&sum[&v]))).collect()
    }
}

/// `keepCircular(f)`: the cage an edit gave, if it is still the same in every sector; else refused.
pub fn keep_circular(f: Form) -> R<Form> {
    if f.faces.is_empty() {
        return Ok(f);
    }
    let Some(c) = circular(&f) else { return Ok(f) };
    if c.perm.iter().any(|q| q.iter().any(|&w| w < 0)) {
        return fail("form.err.circ_edit", &[]);
    }
    let face_at: HashMap<Vec<usize>, usize> = f.faces.iter().enumerate().map(|(i, g)| (face_set_key(g), i)).collect();
    let cyc = |g: &[usize]| -> Vec<usize> {
        let mn = g.iter().copied().min().unwrap_or(0);
        let k = g.iter().position(|&x| x == mn).unwrap_or(0);
        let mut v = g[k..].to_vec();
        v.extend_from_slice(&g[..k]);
        v
    };
    let w_map: HashMap<EKey, f64> = f.creases.iter().map(|&(a, b, w)| (ek(a, b), w)).collect();
    let c_set: HashSet<usize> = f.corners.iter().copied().collect();
    let h = weight_map(&f);
    for (i, mv) in c.moves.iter().enumerate() {
        if mv.identity {
            continue;
        }
        let q = &c.perm[i];
        for (fi, g) in f.faces.iter().enumerate() {
            let mut img: Vec<usize> = g.iter().map(|&v| q[v] as usize).collect();
            let j = face_at.get(&face_set_key(&img)).copied();
            if j == Some(fi) {
                return fail("form.err.circ_span", &[]);
            }
            let Some(j) = j else { return fail("form.err.circ_edit", &[]) };
            if mv.flip {
                img.reverse();
            }
            if cyc(&f.faces[j]) != cyc(&img) {
                return fail("form.err.circ_edit", &[]);
            }
        }
        for &(a, b, w) in &f.creases {
            if w_map.get(&ek(q[a] as usize, q[b] as usize)) != Some(&w) {
                return fail("form.err.circ_edit", &[]);
            }
        }
        for &v in &f.corners {
            if !c_set.contains(&(q[v] as usize)) {
                return fail("form.err.circ_edit", &[]);
            }
        }
        for &(v, w) in &f.weights {
            if (h.get(&(q[v] as usize)).copied().unwrap_or(1.0) - w).abs() > 1e-9 * w {
                return fail("form.err.circ_edit", &[]);
            }
        }
    }
    drop(c);
    Ok(f)
}

/// `transformCircular(form, ids, M4, soft)`.
pub fn transform_circular(form: &Form, ids: &[usize], m4: &crate::vec::M4, soft: f64) -> R<Form> {
    let Some(c) = circular(form) else { return Ok(form.cloned()) };
    let mut f = form.cloned();
    let src = c.sources(ids);
    let mut wt: Vec<(usize, f64)> = Vec::new();
    let mut have: HashSet<usize> = HashSet::new();
    for &v in ids {
        if have.insert(src[v]) {
            wt.push((src[v], 1.0));
        }
    }
    if soft > 0.0 {
        let s: Vec<V3> = c.verts(ids).iter().map(|&v| form.verts[v]).collect();
        for (v, p) in form.verts.iter().enumerate() {
            if have.contains(&src[v]) {
                continue;
            }
            let mut d = f64::INFINITY;
            for q in &s {
                d = d.min(V::len(V::sub(*p, *q)));
            }
            let x = falloff(d, soft);
            if x > 0.0 {
                have.insert(src[v]);
                wt.push((src[v], x));
            }
        }
    }
    for (v, x) in wt {
        let p = form.verts[v];
        let r = c.settle(v, lerp(p, V::apply_mat(m4, p), x));
        for (i, g) in c.moves.iter().enumerate() {
            let w = c.perm[i][v];
            if w >= 0 {
                f.verts[w as usize] = g.point(r);
            }
        }
    }
    Ok(f)
}

/// `onEveryImage(form, key, t, op)`: an edge operation done on the picked edge and on every image of it.
pub fn on_every_image(form: &Form, key: EKey, t: f64, op: fn(&Form, EKey, f64) -> R<Form>) -> R<Form> {
    let Some(c) = circular(form) else { return Ok(form.cloned()) };
    let (a, b) = key;
    if a >= form.verts.len() || b >= form.verts.len() {
        return fail("form.err.edge_gone", &[]);
    }
    let mut out = stamp(Form { sym: None, ..form.cloned() });
    let mut done: HashSet<(i64, i64)> = HashSet::new();
    for q in &c.perm {
        let (aa, bb) = (q[a.min(b)], q[a.max(b)]);
        let k = if aa < bb { (aa, bb) } else { (bb, aa) };
        if !done.insert(k) {
            continue;
        }
        if aa < 0 || bb < 0 {
            continue;
        }
        let kk = ek(aa as usize, bb as usize);
        if topo(&mesh_of(&out)).e(kk).is_some() {
            out = op(&out, kk, if aa < bb { t } else { 1.0 - t })?;
        }
    }
    keep_circular(stamp(Form { sym: form.sym.clone(), ..out }))
}

/// `fillCircular(form, key)`.
pub fn fill_circular(form: &Form, key: EKey) -> R<Form> {
    let Some(c) = circular(form) else { return Ok(form.cloned()) };
    let mut f = form.cloned();
    for k in c.edges(&[key]) {
        let ok = matches!(topo(&mesh_of(&f)).e(k), Some(e) if e.f.len() == 1);
        if !ok {
            continue;
        }
        let lp = boundary_loop(&f, k)?;
        if lp.len() > 64 {
            return fail("form.err.hole_big", &[]);
        }
        f.faces.push(lp);
    }
    keep_circular(checked(f)?)
}

/// `bridgeCircular(form, A, B, segments)`.
pub fn bridge_circular(form: &Form, a: &Pick, b: &Pick, segments: f64) -> R<Form> {
    let Some(c) = circular(form) else { return Ok(form.cloned()) };
    let verts_of = |x: &Pick, q: &Vec<i64>| -> R<Vec<i64>> {
        match x {
            Pick::Face(fi) => match form.faces.get(*fi) {
                Some(f) => Ok(f.iter().map(|&v| q[v]).collect()),
                None => fail("form.err.bridge_gone", &[]),
            },
            Pick::Edge(k) => Ok(vec![q[k.0], q[k.1]]),
        }
    };
    fn fsk(v: &[i64]) -> Vec<i64> {
        let mut s = v.to_vec();
        s.sort_unstable();
        s
    }
    let mut out = stamp(Form { sym: None, ..form.cloned() });
    let mut done: HashSet<(Vec<i64>, Vec<i64>)> = HashSet::new();
    for q in &c.perm {
        let va = verts_of(a, q)?;
        let vb = verts_of(b, q)?;
        let (ka, kb) = (fsk(&va), fsk(&vb));
        let pair = if ka <= kb { (ka, kb) } else { (kb, ka) };
        if !done.insert(pair) {
            continue;
        }
        let at = |x: &Pick, ids: &[i64], out: &Form| -> R<Pick> {
            match x {
                Pick::Edge(_) => Ok(Pick::Edge(ek(ids[0].max(0) as usize, ids[1].max(0) as usize))),
                Pick::Face(_) => {
                    let want = fsk(ids);
                    match out.faces.iter().position(|g| fsk(&g.iter().map(|&v| v as i64).collect::<Vec<_>>()) == want) {
                        Some(i) => Ok(Pick::Face(i)),
                        None => fail("form.err.circ_edit", &[]),
                    }
                }
            }
        };
        let x = at(a, &va, &out)?;
        let y = at(b, &vb, &out)?;
        if let Pick::Edge(k) = &x {
            let open = matches!(topo(&mesh_of(&out)).e(*k), Some(e) if e.f.len() == 1);
            if !open {
                continue;
            }
        }
        let before = out.verts.clone();
        out = bridge(&out, &x, &y, segments)?;
        let size = size_of(form);
        if before.iter().enumerate().any(|(v, p)| out.verts.get(v).is_none_or(|q| V::len(V::sub(*p, *q)) > 1e-9 * size)) {
            return fail("form.err.circ_edit", &[]);
        }
    }
    keep_circular(stamp(Form { sym: form.sym.clone(), ..out }))
}

/// `weldCircular(form, ids)`.
pub fn weld_circular(form: &Form, ids: &[usize]) -> R<Form> {
    let Some(c) = circular(form) else { return Ok(form.cloned()) };
    let picked: Vec<usize> = uniq(ids.iter().copied()).into_iter().filter(|&v| v < form.verts.len()).collect();
    if picked.len() < 2 {
        return fail("form.err.pick_weld", &[]);
    }
    if c.perm.iter().any(|q| q.iter().any(|&w| w < 0)) {
        return fail("form.err.circ_edit", &[]);
    }
    let n = form.verts.len();
    let mut up: Vec<usize> = (0..n).collect();
    fn root(up: &mut [usize], v: usize) -> usize {
        let mut r = v;
        while up[r] != r {
            r = up[r];
        }
        let mut x = v;
        while up[x] != r {
            let nx = up[x];
            up[x] = r;
            x = nx;
        }
        r
    }
    for q in &c.perm {
        for &v in &picked[1..] {
            let a = root(&mut up, q[v] as usize);
            let b = root(&mut up, q[picked[0]] as usize);
            up[a] = b;
        }
    }
    let mut order: Vec<usize> = Vec::new();
    let mut groups: HashMap<usize, Vec<usize>> = HashMap::new();
    for v in 0..n {
        let r = root(&mut up, v);
        if !groups.contains_key(&r) {
            order.push(r);
        }
        groups.entry(r).or_default().push(v);
    }
    let mut f = form.cloned();
    let mut to: Vec<usize> = (0..n).collect();
    let wm = weight_map(form);
    let mut welded: Vec<(usize, f64)> = form.weights.clone();
    for r in order {
        let g = &groups[&r];
        if g.len() > 1 {
            let mid = avg(&g.iter().map(|&v| form.verts[v]).collect::<Vec<_>>());
            for &v in g {
                to[v] = g[0];
            }
            f.verts[g[0]] = mid;
            welded.push((g[0], mean_weight(&wm, g)));
        }
    }
    if !welded.is_empty() {
        f.weights = welded;
    }
    f.faces = f
        .faces
        .iter()
        .map(|g| {
            let h: Vec<usize> = g.iter().map(|&v| to[v]).collect();
            h.iter().enumerate().filter(|(k, v)| **v != h[(k + 1) % h.len()]).map(|(_, v)| *v).collect::<Vec<_>>()
        })
        .filter(|g| g.len() >= 3)
        .collect();
    f.creases = f.creases.iter().map(|&(a, b, w)| (to[a], to[b], w)).filter(|c| c.0 != c.1).collect();
    f.corners = f.corners.iter().map(|&v| to[v]).collect();
    keep_circular(checked(compact(f))?)
}

/// A point of a face to add: a cage vertex or a position.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FacePt {
    Vert(usize),
    At(V3),
}
/// `addFaceCircular(form, pts, tol)`.
pub fn add_face_circular(form: &Form, pts: &[FacePt], tol: f64) -> R<Form> {
    let Some(Sym::Circular(sym)) = &form.sym else { return Ok(form.cloned()) };
    let moves = sector_moves(sym);
    let mut p0: Vec<V3> = Vec::new();
    for p in pts {
        match p {
            FacePt::Vert(i) => match form.verts.get(*i) {
                Some(q) => p0.push(*q),
                None => return fail("form.err.face_point_gone", &[]),
            },
            FacePt::At(q) => p0.push(*q),
        }
    }
    let mut out = stamp(Form { sym: None, ..form.cloned() });
    let mut done: HashSet<String> = HashSet::new();
    for g in &moves {
        let mut img: Vec<V3> = p0.iter().map(|p| g.point(*p)).collect();
        if g.flip {
            img.reverse();
        }
        let mut keys: Vec<String> =
            img.iter().map(|p| p.iter().map(|x| js::num_str(js::round(x / (10.0 * tol)))).collect::<Vec<_>>().join(" ")).collect();
        keys.sort();
        let key = keys.join("|");
        if !done.insert(key) {
            continue;
        }
        let pts2: Vec<FacePt> = img.into_iter().map(FacePt::At).collect();
        out = add_face(&out, &pts2, tol.max(1e-9 * size_of(&out)))?;
    }
    keep_circular(stamp(Form { sym: form.sym.clone(), ..out }))
}

/// `copyRound(kept, sym)`: the kept faces and all their images, welded where they meet.
pub fn copy_round(kept: &Form, sym: &Circ) -> R<Form> {
    let moves = sector_moves(sym);
    let tol = 1e-6 * size_of(kept);
    let mut verts: Vec<V3> = Vec::new();
    let mut faces: Vec<Vec<usize>> = Vec::new();
    let mut creases: Vec<(usize, usize, f64)> = Vec::new();
    let mut corners: Vec<usize> = Vec::new();
    let mut weights: Vec<(usize, f64)> = Vec::new();
    let mut find = VertexAt::new(&verts, tol);
    let mut seen: HashSet<Vec<usize>> = HashSet::new();
    for g in &moves {
        let mut map: HashMap<usize, usize> = HashMap::new();
        for f in &kept.faces {
            let mut img: Vec<usize> = Vec::with_capacity(f.len());
            for &v in f {
                if let Some(&i) = map.get(&v) {
                    img.push(i);
                    continue;
                }
                let p = g.point(kept.verts[v]);
                let mut i = find.find(&verts, tol, p);
                if i < 0 {
                    i = verts.len() as i64;
                    verts.push(p);
                    find.add(&verts, i as usize);
                    if verts.len() > MAX_VERTS {
                        return fail("form.file.max_verts", &[("n", F::from(MAX_VERTS))]);
                    }
                }
                map.insert(v, i as usize);
                img.push(i as usize);
            }
            if g.flip {
                img.reverse();
            }
            if !seen.insert(face_set_key(&img)) {
                continue;
            }
            faces.push(img);
            if faces.len() > MAX_FACES {
                return fail("form.file.max_faces", &[("n", F::from(MAX_FACES))]);
            }
        }
        for &(a, b, w) in &kept.creases {
            if let (Some(&x), Some(&y)) = (map.get(&a), map.get(&b)) {
                creases.push((x, y, w));
            }
        }
        for v in &kept.corners {
            if let Some(&x) = map.get(v) {
                if !corners.contains(&x) {
                    corners.push(x);
                }
            }
        }
        for &(v, w) in &kept.weights {
            if let Some(&x) = map.get(&v) {
                match weights.iter_mut().find(|e| e.0 == x) {
                    Some(e) => e.1 = w,
                    None => weights.push((x, w)),
                }
            }
        }
    }
    let edges = face_edges(&faces);
    let creases: Vec<_> = dedupe_creases(&creases).into_iter().filter(|c| edges.contains(&ek(c.0, c.1))).collect();
    Ok(stamp(Form { version: 1, verts, faces, creases, corners, sym: Some(Sym::Circular(sym.clone())), weights }))
}

/// `openFaces(form)`: the faces that have an edge no other face shares.
pub fn open_faces(form: &Form) -> HashSet<usize> {
    let t = topo(&mesh_of(form));
    t.edges.iter().filter(|e| e.f.len() == 1).map(|e| e.f[0]).collect()
}

/// `startFor(form, origin, a)`: where the first sector starts when nothing is said.
pub fn start_for(form: &Form, origin: V3, a: V3) -> V3 {
    let u = V::frame_for(a, origin).x;
    let fr = AxisFrame { o: origin, a, u, w: V::cross(a, u) };
    let mut best: Option<f64> = None;
    for p in &form.verts {
        let q = polar(&fr, *p);
        if q.r <= 1e-6 * size_of(form) {
            continue;
        }
        let t = if q.angle < -1e-9 { q.angle + TAU } else { q.angle };
        if best.is_none_or(|b| t < b) {
            best = Some(t);
        }
    }
    let t = match best {
        Some(b) if b != 0.0 => b,
        _ => 0.0,
    };
    V::norm(V::add(V::mul(fr.u, js::cos(t)), V::mul(fr.w, js::sin(t))))
}

/// What `setSymmetryCircular` and `circularSym` take.
#[derive(Clone, Debug)]
pub struct CircOpts {
    pub origin: V3,
    pub axis: V3,
    pub count: f64,
    pub mirror: bool,
    pub start: Option<V3>,
    pub reff: Option<String>,
}
/// `circularSym(form, opts)`.
pub fn circular_sym(form: &Form, o: &CircOpts) -> R<Circ> {
    if !in_range(&o.origin) || !in_range(&o.axis) || !(V::len(o.axis) > 1e-9) {
        return fail("form.err.circ_axis", &[]);
    }
    if !js::is_integer(o.count) || o.count < 2.0 || o.count > MAX_SECTORS as f64 {
        return fail("form.err.circ_count", &[("max", F::from(MAX_SECTORS))]);
    }
    let a = V::norm(o.axis);
    let mut u = o.start.map(|s| V::sub(s, V::mul(a, V::dot(s, a))));
    if u.is_none_or(|u| !(V::len(u) > 1e-9)) {
        u = Some(start_for(form, o.origin, a));
    }
    let u = u.unwrap_or([1.0, 0.0, 0.0]);
    Ok(Circ { origin: o.origin, axis: a, start: V::norm(u), count: o.count as usize, mirror: o.mirror, reff: o.reff.clone() })
}

fn is_circ_edit_error(e: &str) -> bool {
    e == msg("form.err.nonmanifold")
        || e == msg("form.err.flip")
        || e == msg("form.err.degenerate")
        || e == msg("form.err.circ_edit")
        || e == msg("form.err.circ_span")
}

/// `setSymmetryCircular(form, opts)`: make a cage the same in `count` sectors round the axis through `origin`.
pub fn set_symmetry_circular(form: &Form, opts: &CircOpts) -> R<Form> {
    if !form.indices_ok() {
        return fail("form.file.face", &[]);
    }
    let sym = circular_sym(form, opts)?;
    let fr = axis_frame(&sym);
    let beta = kept_angle(&sym);
    let size = size_of(form);
    let tol = 1e-6 * size;
    let nfaces = form.faces.len();
    let cut_r = (|| -> R<Form> {
        let mut cut = cut_at_plane(form, &Plane { o: sym.origin, n: fr.w, axis: -1 }, 1.0, true)?;
        if beta < core::f64::consts::PI - 1e-9 {
            let n = V::sub(V::mul(fr.w, js::cos(beta)), V::mul(fr.u, js::sin(beta)));
            cut = cut_at_plane(&cut, &Plane { o: sym.origin, n, axis: -1 }, -1.0, true)?;
        }
        Ok(cut)
    })();
    let cut = match cut_r {
        Err(e) if e == msg("form.err.sym_empty") => return fail("form.err.circ_empty", &[("n", F::from(nfaces))]),
        r => r?,
    };
    if cut.faces.is_empty() {
        return fail("form.err.circ_empty", &[("n", F::from(nfaces))]);
    }
    let mut kept = compact(cut);
    let mut splits = Splits::new();
    for f in kept.faces.clone() {
        for (k, &v) in f.iter().enumerate() {
            let w = f[(k + 1) % f.len()];
            let p = polar(&fr, kept.verts[v]);
            let q = polar(&fr, kept.verts[w]);
            if p.r <= tol || q.r <= tol || splits.has(ek(v, w)) {
                continue;
            }
            if (wrap_angle(p.angle - q.angle).abs() - core::f64::consts::PI).abs() > 1e-7 {
                continue;
            }
            splits.set(ek(v, w), Split { a: v, t: p.r / (p.r + q.r), id: 0 });
        }
    }
    if !splits.items.is_empty() {
        split_edges(&mut kept, &mut splits);
        insert_split_points(&mut kept, &splits, &HashSet::new());
    }
    #[derive(Clone, Copy, PartialEq)]
    enum B {
        None,
        Axis,
        Near,
        Far,
    }
    let mut border: Vec<B> = Vec::with_capacity(kept.verts.len());
    for v in 0..kept.verts.len() {
        let q = polar(&fr, kept.verts[v]);
        if q.r <= tol {
            kept.verts[v] = from_polar(&fr, 0.0, 0.0, q.z);
            border.push(B::Axis);
        } else if wrap_angle(q.angle).abs() * q.r <= tol {
            kept.verts[v] = from_polar(&fr, 0.0, q.r, q.z);
            border.push(B::Near);
        } else if wrap_angle(q.angle - beta).abs() * q.r <= tol {
            kept.verts[v] = from_polar(&fr, beta, q.r, q.z);
            border.push(B::Far);
        } else {
            border.push(B::None);
        }
    }
    if !sym.mirror {
        let near: Vec<usize> = (0..border.len()).filter(|&v| border[v] == B::Near).collect();
        let far: Vec<usize> = (0..border.len()).filter(|&v| border[v] == B::Far).collect();
        let on_side = |name: B| kept.faces.iter().filter(|f| f.iter().any(|&v| border[v] == name)).count();
        let mismatch = || -> R<Form> { fail("form.err.circ_open", &[("n", F::from(on_side(B::Near) + on_side(B::Far)))]) };
        if near.len() != far.len() {
            return mismatch();
        }
        let mut pairs: Vec<(f64, usize, usize)> = Vec::new();
        for &a in &near {
            for &b in &far {
                let (p, q) = (polar(&fr, kept.verts[a]), polar(&fr, kept.verts[b]));
                pairs.push((js::hypot2(p.r - q.r, p.z - q.z), a, b));
            }
        }
        pairs.sort_by(|x, y| x.0.partial_cmp(&y.0).unwrap_or(core::cmp::Ordering::Equal));
        let mut twin: Vec<(usize, usize)> = Vec::new();
        let mut twin_of: HashMap<usize, usize> = HashMap::new();
        let mut used: HashSet<usize> = HashSet::new();
        for &(_, a, b) in &pairs {
            if !twin_of.contains_key(&b) && !used.contains(&a) {
                twin_of.insert(b, a);
                twin.push((b, a));
                used.insert(a);
            }
        }
        let e_set = face_edges(&kept.faces);
        let on_near = |v: usize| border[v] == B::Near || border[v] == B::Axis;
        let on_far = |v: usize| border[v] == B::Far || border[v] == B::Axis;
        let back: HashMap<usize, usize> = twin.iter().map(|&(b, a)| (a, b)).collect();
        for &(x, y) in &e_set {
            let both_axis = border[x] == B::Axis && border[y] == B::Axis;
            if on_far(x)
                && on_far(y)
                && !both_axis
                && !e_set.contains(&ek(twin_of.get(&x).copied().unwrap_or(x), twin_of.get(&y).copied().unwrap_or(y)))
            {
                return mismatch();
            }
            if on_near(x)
                && on_near(y)
                && !both_axis
                && !e_set.contains(&ek(back.get(&x).copied().unwrap_or(x), back.get(&y).copied().unwrap_or(y)))
            {
                return mismatch();
            }
        }
        for &(b, a) in &twin {
            let p = polar(&fr, kept.verts[a]);
            kept.verts[b] = from_polar(&fr, beta, p.r, p.z);
        }
    }
    let out = match copy_round(&kept, &sym).and_then(checked).and_then(keep_circular) {
        Err(e) if is_circ_edit_error(&e) => return fail("form.err.circ_open", &[("n", F::from(kept.faces.len()))]),
        r => r?,
    };
    if open_faces(form).is_empty() {
        let open = open_faces(&out).len();
        if open > 0 {
            return fail("form.err.circ_open", &[("n", F::from(open))]);
        }
    }
    Ok(out)
}

/// `setSectors(form, count)`: a circular cage with another number of sectors.
pub fn set_sectors(form: &Form, count: f64) -> R<Form> {
    if !form.indices_ok() {
        return fail("form.file.face", &[]);
    }
    let Some(Sym::Circular(fs)) = &form.sym else { return fail("form.err.circ_axis", &[]) };
    let o = CircOpts { origin: fs.origin, axis: fs.axis, count, mirror: fs.mirror, start: Some(fs.start), reff: fs.reff.clone() };
    let sym = circular_sym(form, &o)?;
    if count == fs.count as f64 {
        return Ok(form.clone());
    }
    let Some(c) = circular(form) else { return Ok(form.clone()) };
    let fr = c.fr;
    let was = kept_angle(fs);
    let now = kept_angle(&sym);
    let off = |f: &Vec<usize>| wrap_angle(polar(&fr, avg(&f.iter().map(|&v| form.verts[v]).collect::<Vec<_>>())).angle - was / 2.0).abs();
    let offs: Vec<f64> = form.faces.iter().map(off).collect();
    let mut order: Vec<usize> = (0..form.faces.len()).collect();
    order.sort_by(|&i, &j| offs[i].partial_cmp(&offs[j]).unwrap_or(core::cmp::Ordering::Equal).then(i.cmp(&j)));
    let mut taken: HashSet<usize> = HashSet::new();
    let mut reps: Vec<Vec<usize>> = Vec::new();
    for i in order {
        if taken.contains(&i) {
            continue;
        }
        for q in &c.perm {
            let img: Vec<usize> = form.faces[i].iter().map(|&v| q[v].max(0) as usize).collect();
            if let Some(&j) = c.face_at.get(&face_set_key(&img)) {
                taken.insert(j);
            }
        }
        reps.push(form.faces[i].clone());
    }
    let size = size_of(form);
    let verts: Vec<V3> = form
        .verts
        .iter()
        .map(|p| {
            let q = polar(&fr, *p);
            if q.r <= 1e-6 * size { *p } else { from_polar(&fr, (wrap_angle(q.angle - was / 2.0) + was / 2.0) * now / was, q.r, q.z) }
        })
        .collect();
    drop(c);
    keep_circular(checked(copy_round(&compact(Form { verts, faces: reps, sym: None, ..form.cloned() }), &sym)?)?)
}

/// `followAxis(form, line)`: the reference axis of a circular cage moved to the line `(o, d)`: the whole cage turns and shifts
/// with it. The same cage when the line did not move, `None` when it now leaves the range.
pub fn follow_axis(form: &Form, lo: V3, ld: V3) -> Option<Form> {
    let Some(Sym::Circular(sym)) = &form.sym else { return Some(form.clone()) };
    if sym.reff.is_none() {
        return Some(form.clone());
    }
    let a0 = V::norm(sym.axis);
    let o0 = sym.origin;
    let mut a1 = V::norm(ld);
    if V::dot(a1, a0) < 0.0 {
        a1 = V::mul(a1, -1.0);
    }
    let off = V::sub(lo, o0);
    let across = V::sub(off, V::mul(a1, V::dot(off, a1)));
    let cross = V::cross(a0, a1);
    let sin = V::len(cross);
    if sin < 1e-9 && V::len(across) < 1e-6 * size_of(form) {
        return Some(form.clone());
    }
    let r = if sin > 1e-9 {
        Some(V::rotation_about([0.0; 3], V::mul(cross, 1.0 / sin), js::atan2(sin, V::dot(a0, a1)) * 180.0 / core::f64::consts::PI))
    } else {
        None
    };
    let turn = |v: V3| match &r {
        Some(m) => V::apply_mat(m, v),
        None => v,
    };
    let o1 = V::add(o0, across);
    let mut f = form.cloned();
    f.verts = form.verts.iter().map(|p| V::add(o1, turn(V::sub(*p, o0)))).collect();
    if !f.verts.iter().all(in_range) || !in_range(&o1) {
        return None;
    }
    f.sym = Some(Sym::Circular(Circ { origin: o1, axis: a1, start: turn(sym.start), ..sym.clone() }));
    Some(f)
}

/// `sameLine(a, b, tol)`: are two polylines the same line (either way round)?
pub fn same_line(a: &[V3], b: &[V3], tol: f64) -> bool {
    if a.len() != b.len() {
        return false;
    }
    b.iter().all(|p| a.iter().any(|q| V::len(V::sub(*p, *q)) <= tol))
}
