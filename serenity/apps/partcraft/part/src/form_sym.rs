//! form.js (0.17.0), plane symmetry and the checks every edit ends with: the mirror plane of a cage, the mirror partner of a
//! vertex, the cut on the plane, `mirrorJoin`, `setSymmetry*`, `resym`, `followPlane`, `checked`, `compact`.

use crate::form_cage::*;
use crate::i18n::F;
use crate::js;
use crate::vec as V;
use crate::vec::V3;
use std::collections::{HashMap, HashSet};

/// The mirror plane of a sym: point `o`, unit normal `n`, and the axis index (0-2) of the short form, else -1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plane {
    pub o: V3,
    pub n: V3,
    pub axis: i32,
}
/// A selection `{ verts?, edges?, faces? }`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sel {
    pub verts: Vec<usize>,
    pub edges: Vec<EKey>,
    pub faces: Vec<usize>,
}

/// The index an axis name gives (`AXES[name]`); a name that is no axis reads as x (see the module note of `form_cage`).
pub fn axis_index(name: &str) -> usize {
    match name {
        "y" => 1,
        "z" => 2,
        _ => 0,
    }
}
/// `symPlane(sym)`.
pub fn sym_plane(sym: &Sym) -> Plane {
    match sym {
        Sym::Plane { origin, normal, .. } => Plane { o: *origin, n: *normal, axis: -1 },
        Sym::Axis { name, at, .. } => {
            let a = axis_index(name);
            let (mut o, mut n) = ([0.0; 3], [0.0; 3]);
            o[a] = *at;
            n[a] = 1.0;
            Plane { o, n, axis: a as i32 }
        }
        Sym::Circular(c) => Plane { o: c.origin, n: [f64::NAN; 3], axis: -1 },
    }
}
/// `planeDist(pl, p)`: signed distance of a point from the plane (along the normal).
pub fn plane_dist(pl: &Plane, p: V3) -> f64 {
    if pl.axis >= 0 { p[pl.axis as usize] - pl.o[pl.axis as usize] } else { V::dot(V::sub(p, pl.o), pl.n) }
}
/// `ontoPlane(pl, p)`: the point moved square onto the plane.
pub fn onto_plane(pl: &Plane, p: V3) -> V3 {
    if pl.axis >= 0 {
        let mut q = p;
        q[pl.axis as usize] = pl.o[pl.axis as usize];
        return q;
    }
    V::sub(p, V::mul(pl.n, plane_dist(pl, p)))
}
/// `mirrorP(sym, p)`.
pub fn mirror_p(sym: &Sym, p: V3) -> V3 {
    let pl = sym_plane(sym);
    if pl.axis >= 0 {
        let mut q = p;
        let at = match sym {
            Sym::Axis { at, .. } => *at,
            _ => 0.0,
        };
        q[pl.axis as usize] = 2.0 * at - q[pl.axis as usize];
        return q;
    }
    V::sub(p, V::mul(pl.n, 2.0 * plane_dist(&pl, p)))
}

/// `makeSym(o, n, side, ref)`.
pub fn make_sym(o: V3, n: V3, side: f64, reff: Option<&str>) -> R<Sym> {
    if !in_range(&o) || !in_range(&n) || !(V::len(n) > 1e-9) {
        return fail("form.err.sym_plane", &[]);
    }
    let mut u = V::norm(n);
    let a = u.iter().position(|x| x.abs() > 1.0 - 1e-12);
    let s = if side < 0.0 { -1.0 } else { 1.0 };
    if let (Some(a), None) = (a, reff) {
        return Ok(Sym::Axis { name: ["x", "y", "z"][a].to_string(), at: o[a] + 0.0, side: s * js::sign(u[a]) });
    }
    if let Some(a) = a {
        u = [0, 1, 2].map(|i| if i == a { js::sign(u[i]) } else { 0.0 });
    }
    Ok(Sym::Plane { origin: o, normal: u, side: s, reff: reff.map(str::to_string) })
}
/// `planeThrough(a, b, c)`: the plane through three points, `(o, n)`.
pub fn plane_through(a: V3, b: V3, c: V3) -> R<(V3, V3)> {
    let n = V::cross(V::sub(b, a), V::sub(c, a));
    if !(V::len(n) > 1e-9 * (1.0f64).max(V::len(V::sub(b, a)) * V::len(V::sub(c, a)))) {
        return fail("form.err.sym_line", &[]);
    }
    Ok((a, V::norm(n)))
}

fn cell(p: V3, size: f64) -> (i64, i64, i64) {
    let c = |x: f64| js::round(x / size) as i64;
    (c(p[0]), c(p[1]), c(p[2]))
}
/// `partners(form)`: the mirror partner of every vertex (itself on the plane, -1 when none).
pub fn partners(form: &Form) -> Vec<i64> {
    let sym = match &form.sym {
        Some(s) if !s.is_circ() => s,
        _ => return vec![-1; form.verts.len()],
    };
    let tol = 1e-6 * size_of(form);
    let mut grid: HashMap<(i64, i64, i64), Vec<usize>> = HashMap::new();
    for (i, p) in form.verts.iter().enumerate() {
        grid.entry(cell(*p, tol * 10.0)).or_default().push(i);
    }
    form.verts
        .iter()
        .map(|p| {
            let q = mirror_p(sym, *p);
            let c = cell(q, tol * 10.0);
            for dx in -1..=1i64 {
                for dy in -1..=1i64 {
                    for dz in -1..=1i64 {
                        if let Some(l) = grid.get(&(c.0 + dx, c.1 + dy, c.2 + dz)) {
                            for &j in l {
                                if V::len(V::sub(form.verts[j], q)) <= tol {
                                    return j as i64;
                                }
                            }
                        }
                    }
                }
            }
            -1
        })
        .collect()
}

/// `dedupeCreases(cs)`: one crease per edge (the last weight), in the order the edges first came.
pub fn dedupe_creases(cs: &[(usize, usize, f64)]) -> Vec<(usize, usize, f64)> {
    let mut order: Vec<EKey> = Vec::new();
    let mut m: HashMap<EKey, f64> = HashMap::new();
    for &(a, b, w) in cs {
        let k = ek(a, b);
        if !m.contains_key(&k) {
            order.push(k);
        }
        m.insert(k, w);
    }
    order.iter().map(|k| (k.0, k.1, m[k])).collect()
}
/// `faceSetKey(f)`: the face's vertices in order of number.
pub fn face_set_key(f: &[usize]) -> Vec<usize> {
    let mut v = f.to_vec();
    v.sort_unstable();
    v
}
/// `ek` pairs of the sides of the faces.
pub fn face_edges(faces: &[Vec<usize>]) -> HashSet<EKey> {
    let mut e = HashSet::new();
    for g in faces {
        for (k, &v) in g.iter().enumerate() {
            e.insert(ek(v, g[(k + 1) % g.len()]));
        }
    }
    e
}

/// `checked(f)`: refuses a cage that is not an oriented 2-manifold with boundary; returns it.
pub fn checked(f: Form) -> R<Form> {
    let mut dir: HashSet<(usize, usize)> = HashSet::new();
    let mut cnt: HashMap<EKey, usize> = HashMap::new();
    for g in &f.faces {
        if g.len() < 3 || g.iter().collect::<HashSet<_>>().len() != g.len() {
            return fail("form.err.degenerate", &[]);
        }
        for (k, &v) in g.iter().enumerate() {
            let w = g[(k + 1) % g.len()];
            if !dir.insert((v, w)) {
                return fail("form.err.flip", &[]);
            }
            *cnt.entry(ek(v, w)).or_insert(0) += 1;
        }
    }
    if cnt.values().any(|&c| c > 2) {
        return fail("form.err.nonmanifold", &[]);
    }
    Ok(f)
}

/// `compact(f)`: remove unused vertices and creases on gone edges (renumbering).
pub fn compact(f: Form) -> Form {
    let used: HashSet<usize> = f.faces.iter().flatten().copied().collect();
    let mut map: HashMap<usize, usize> = HashMap::new();
    let mut verts = Vec::new();
    for (v, p) in f.verts.iter().enumerate() {
        if used.contains(&v) {
            map.insert(v, verts.len());
            verts.push(*p);
        }
    }
    let faces: Vec<Vec<usize>> = f.faces.iter().map(|g| g.iter().map(|v| map[v]).collect()).collect();
    let edges = face_edges(&faces);
    let mapped: Vec<(usize, usize, f64)> =
        f.creases.iter().filter(|c| map.contains_key(&c.0) && map.contains_key(&c.1)).map(|c| (map[&c.0], map[&c.1], c.2)).collect();
    let creases: Vec<(usize, usize, f64)> = dedupe_creases(&mapped).into_iter().filter(|c| edges.contains(&ek(c.0, c.1))).collect();
    let mut corners: Vec<usize> = Vec::new();
    for v in &f.corners {
        if let Some(&m) = map.get(v) {
            if !corners.contains(&m) {
                corners.push(m);
            }
        }
    }
    let mut out = Form { verts, faces, creases, corners, ..f.clone() };
    if !f.weights.is_empty() {
        out.weights = f.weights.iter().filter(|(v, _)| map.contains_key(v)).map(|(v, w)| (map[v], *w)).collect();
        out = stamp(out);
    }
    out
}

/// `cutAtPlane(form, pl, side, wedge)`: cut the cage on the plane and keep the `side` half.
pub fn cut_at_plane(form: &Form, pl: &Plane, side: f64, wedge: bool) -> R<Form> {
    let tol = 1e-6 * size_of(form);
    let mut near = vec![f64::INFINITY; form.verts.len()];
    for f in &form.faces {
        for (k, &v) in f.iter().enumerate() {
            let w = f[(k + 1) % f.len()];
            let l = V::len(V::sub(form.verts[v], form.verts[w]));
            near[v] = near[v].min(l);
            near[w] = near[w].min(l);
        }
    }
    let mut verts = form.verts.clone();
    let d: Vec<f64> = form
        .verts
        .iter()
        .enumerate()
        .map(|(v, p)| {
            let x = plane_dist(pl, *p) * side;
            if x.abs() <= tol.max(if near[v].is_finite() { 0.05 * near[v] } else { 0.0 }) {
                verts[v] = onto_plane(pl, *p);
                return 0.0;
            }
            x
        })
        .collect();
    if !form.faces.iter().any(|f| f.iter().any(|&v| d[v] > 0.0)) {
        return fail("form.err.sym_empty", &[]);
    }
    if !wedge && !form.faces.iter().any(|f| f.iter().any(|&v| d[v] <= 0.0)) {
        return fail("form.err.sym_miss", &[]);
    }
    let mut cuts: HashMap<EKey, usize> = HashMap::new();
    let wm = weight_map(form);
    let mut out_w: Vec<(usize, f64)> = form.weights.clone();
    let mut cut_at = |a: usize, b: usize, verts: &mut Vec<V3>| -> usize {
        let key = ek(a, b);
        if let Some(&i) = cuts.get(&key) {
            return i;
        }
        let (i, j) = if a < b { (a, b) } else { (b, a) };
        let id = verts.len();
        cuts.insert(key, id);
        let w = mean_weight(&wm, &[i, j]);
        if w != 1.0 {
            out_w.push((id, w));
        }
        let q = onto_plane(pl, lerp(verts[i], verts[j], d[i] / (d[i] - d[j])));
        verts.push(q);
        id
    };
    let mut faces: Vec<Vec<usize>> = Vec::new();
    for f in &form.faces {
        if !f.iter().any(|&v| d[v] > 0.0) {
            continue;
        }
        if !f.iter().any(|&v| d[v] < 0.0) {
            faces.push(f.clone());
            continue;
        }
        let mut crossings = 0;
        let mut last = 0.0;
        for &v in f {
            if d[v] != 0.0 {
                last = js::sign(d[v]);
            }
        }
        for &v in f {
            if d[v] != 0.0 {
                if js::sign(d[v]) != last {
                    crossings += 1;
                }
                last = js::sign(d[v]);
            }
        }
        if crossings > 2 {
            return fail("form.err.sym_cut", &[]);
        }
        let mut out = Vec::new();
        for (k, &v) in f.iter().enumerate() {
            let w = f[(k + 1) % f.len()];
            if d[v] >= 0.0 {
                out.push(v);
            }
            if d[v] * d[w] < 0.0 {
                out.push(cut_at(v, w, &mut verts));
            }
        }
        if out.len() >= 3 && out.len() <= 64 {
            faces.push(out);
        } else if out.len() > 64 {
            return fail("form.err.sym_cut", &[]);
        }
    }
    let piece = |a: usize, b: usize| -> [usize; 2] {
        match cuts.get(&ek(a, b)) {
            Some(&c) => {
                if d[a] > 0.0 {
                    [a, c]
                } else {
                    [c, b]
                }
            }
            None => [a, b],
        }
    };
    let creases = form.creases.iter().map(|&(a, b, w)| {
        let p = piece(a, b);
        (p[0], p[1], w)
    });
    let creases: Vec<_> = creases.collect();
    Ok(Form { version: 1, verts, faces, creases, corners: form.corners.clone(), sym: None, weights: out_w })
}

/// `mirrorJoin(form, sym, keepF)`: the kept faces and their mirror image, welded on the plane.
pub fn mirror_join(form: &Form, sym: &Sym, keep_f: &[Vec<usize>]) -> R<Form> {
    let pl = sym_plane(sym);
    let tol = 1e-6 * size_of(form);
    let sd = |p: V3| plane_dist(&pl, p) * sym.side();
    let mut used: Vec<usize> = keep_f.iter().flatten().copied().collect::<HashSet<_>>().into_iter().collect();
    used.sort_unstable();
    let map: HashMap<usize, usize> = used.iter().enumerate().map(|(i, &v)| (v, i)).collect();
    let mut verts: Vec<V3> = used
        .iter()
        .map(|&v| {
            let p = form.verts[v];
            if sd(p) < tol { onto_plane(&pl, p) } else { p }
        })
        .collect();
    let n0 = verts.len();
    let mut mirror_of: Vec<usize> = Vec::with_capacity(n0);
    for i in 0..n0 {
        if plane_dist(&pl, verts[i]).abs() <= tol {
            mirror_of.push(i);
            continue;
        }
        mirror_of.push(verts.len());
        let q = mirror_p(sym, verts[i]);
        verts.push(q);
    }
    let mut faces: Vec<Vec<usize>> = keep_f.iter().map(|f| f.iter().map(|v| map[v]).collect()).collect();
    for f in keep_f.iter().map(|g| g.iter().map(|v| map[v]).collect::<Vec<_>>()) {
        let mut r: Vec<usize> = f.iter().map(|&v| mirror_of[v]).collect();
        r.reverse();
        faces.push(r);
    }
    let mut creases = Vec::new();
    for &(x, y, w) in &form.creases {
        if !map.contains_key(&x) || !map.contains_key(&y) {
            continue;
        }
        let (xx, yy) = (map[&x], map[&y]);
        creases.push((xx, yy, w));
        let (mx, my) = (mirror_of[xx], mirror_of[yy]);
        if mx != xx || my != yy {
            creases.push((mx, my, w));
        }
    }
    let mut corners: Vec<usize> = Vec::new();
    let mut add = |c: &mut Vec<usize>, v: usize| {
        if !c.contains(&v) {
            c.push(v);
        }
    };
    for v in &form.corners {
        if let Some(&x) = map.get(v) {
            add(&mut corners, x);
            if mirror_of[x] != x {
                add(&mut corners, mirror_of[x]);
            }
        }
    }
    let mut weights = Vec::new();
    for &(v, w) in &form.weights {
        if let Some(&x) = map.get(&v) {
            weights.push((x, w));
            if mirror_of[x] != x {
                weights.push((mirror_of[x], w));
            }
        }
    }
    let edges = face_edges(&faces);
    let creases: Vec<_> = dedupe_creases(&creases).into_iter().filter(|c| edges.contains(&ek(c.0, c.1))).collect();
    checked(stamp(Form { version: 1, verts, faces, creases, corners, sym: Some(sym.clone()), weights }))
}

fn is_cut_error(e: &str) -> bool {
    e == msg("form.err.nonmanifold") || e == msg("form.err.flip") || e == msg("form.err.degenerate")
}
/// `setSymmetryPlane(form, { o, n, side, ref })`: turn symmetry on about the plane through `o` with normal `n`.
pub fn set_symmetry_plane(form: &Form, o: V3, n: V3, side: f64, reff: Option<&str>) -> R<Form> {
    if !form.indices_ok() {
        return fail("form.file.face", &[]);
    }
    let sym = make_sym(o, n, side, reff)?;
    let cut = cut_at_plane(form, &sym_plane(&sym), sym.side(), false)?;
    match mirror_join(&cut, &sym, &cut.faces) {
        Err(e) if is_cut_error(&e) => fail("form.err.sym_cut", &[]),
        r => r,
    }
}
/// `setSymmetry(form, axis, at, side)`.
pub fn set_symmetry(form: &Form, axis: &str, at: f64, side: f64) -> R<Form> {
    if !matches!(axis, "x" | "y" | "z") || !at.is_finite() || at.abs() > 1e6 {
        return fail("form.err.sym_need", &[]);
    }
    let a = axis_index(axis);
    let (mut o, mut n) = ([0.0; 3], [0.0; 3]);
    o[a] = at;
    n[a] = 1.0;
    set_symmetry_plane(form, o, n, side, None)
}
/// `clearSymmetry(form)`.
pub fn clear_symmetry(form: &Form) -> Form {
    let mut f = form.cloned();
    f.sym = None;
    f.version = version_of(&f);
    f
}
/// `resym(form)`: rebuild the mirrored half from the kept half.
pub fn resym(form: Form) -> R<Form> {
    if !form.indices_ok() {
        return fail("form.file.face", &[]);
    }
    let sym = match &form.sym {
        Some(s) if !s.is_circ() => s.clone(),
        _ => return Ok(form),
    };
    let pl = sym_plane(&sym);
    let tol = 1e-6 * size_of(&form);
    let keep_f: Vec<Vec<usize>> = form
        .faces
        .iter()
        .filter(|f| plane_dist(&pl, avg(&f.iter().map(|&v| form.verts[v]).collect::<Vec<_>>())) * sym.side() > tol)
        .cloned()
        .collect();
    if keep_f.is_empty() {
        return fail("form.err.sym_empty", &[]);
    }
    mirror_join(&form, &sym, &keep_f)
}

/// `followPlane(form, plane)`: the reference plane of a symmetric cage moved to the plane `(o, n)`: the same cage when
/// nothing moved, `None` when the plane now reaches into the kept half.
pub fn follow_plane(form: &Form, po: V3, pn: V3) -> R<Option<Form>> {
    let (sym_origin, sym_normal, side, reff) = match &form.sym {
        Some(Sym::Plane { origin, normal, side, reff: Some(r) }) => (*origin, *normal, *side, r.clone()),
        _ => return Ok(Some(form.clone())),
    };
    let sym = form.sym.clone().unwrap_or(Sym::Plane { origin: sym_origin, normal: sym_normal, side, reff: Some(reff.clone()) });
    let old = sym_plane(&sym);
    let mut n1 = V::norm(pn);
    if V::dot(n1, old.n) < 0.0 {
        n1 = V::mul(n1, -1.0);
    }
    let tol = 1e-6 * size_of(form);
    if V::len(V::sub(n1, old.n)) < 1e-9 && V::dot(V::sub(po, old.o), n1).abs() < tol {
        return Ok(Some(form.clone()));
    }
    let next = Sym::Plane { origin: po, normal: n1, side, reff: Some(reff) };
    if !in_range(&po) {
        return Ok(None);
    }
    let pl = sym_plane(&next);
    let keep_f: Vec<Vec<usize>> = form
        .faces
        .iter()
        .filter(|f| plane_dist(&old, avg(&f.iter().map(|&v| form.verts[v]).collect::<Vec<_>>())) * side > tol)
        .cloned()
        .collect();
    if keep_f.is_empty() {
        return Ok(None);
    }
    let axis = V::cross(old.n, n1);
    let sin = V::len(axis);
    let mut turn: Option<crate::vec::M4> = None;
    if sin > 1e-9 {
        let u = V::mul(axis, 1.0 / sin);
        let c = V::solve_dense(&[old.n.to_vec(), n1.to_vec(), u.to_vec()], &[V::dot(old.n, old.o), V::dot(n1, pl.o), V::dot(u, old.o)]);
        if let Some(c) = c {
            turn = Some(V::rotation_about([c[0], c[1], c[2]], u, js::atan2(sin, V::dot(old.n, n1)) * 180.0 / core::f64::consts::PI));
        }
    }
    let mut verts = form.verts.clone();
    let mut seen: HashSet<usize> = HashSet::new();
    for &v in keep_f.iter().flatten() {
        if !seen.insert(v) {
            continue;
        }
        if plane_dist(&old, form.verts[v]).abs() <= tol {
            let p = match &turn {
                Some(m) => V::apply_mat(m, form.verts[v]),
                None => form.verts[v],
            };
            verts[v] = onto_plane(&pl, p);
        } else if plane_dist(&pl, form.verts[v]) * side <= tol {
            return Ok(None);
        }
        if !in_range(&verts[v]) {
            return Ok(None);
        }
    }
    let moved = Form { verts, ..form.clone() };
    Ok(mirror_join(&moved, &next, &keep_f).ok())
}

/// `toKept(form, sel)`: selection items on the mirrored side -> their kept-side partners.
pub fn to_kept(form: &Form, sel: &Sel) -> Sel {
    let sym = match &form.sym {
        Some(s) if !s.is_circ() => s,
        _ => return sel.clone(),
    };
    let pt = partners(form);
    let pl = sym_plane(sym);
    let size = size_of(form);
    let kept = |v: usize| form.verts.get(v).map(|p| plane_dist(&pl, *p) * sym.side() >= -1e-9 * size).unwrap_or(false);
    let mv = |v: usize| -> usize {
        if kept(v) {
            v
        } else {
            match pt.get(v) {
                Some(&p) if p >= 0 => p as usize,
                _ => v,
            }
        }
    };
    let fmap: HashMap<Vec<usize>, usize> = form.faces.iter().enumerate().map(|(i, f)| (face_set_key(f), i)).collect();
    Sel {
        verts: sel.verts.iter().map(|&v| mv(v)).collect(),
        edges: sel.edges.iter().map(|k| ek(mv(k.0), mv(k.1))).collect(),
        faces: sel
            .faces
            .iter()
            .map(|&fi| match form.faces.get(fi) {
                Some(f) if !f.iter().all(|&v| kept(v)) => {
                    fmap.get(&face_set_key(&f.iter().map(|&v| mv(v)).collect::<Vec<_>>())).copied().unwrap_or(fi)
                }
                _ => fi,
            })
            .collect(),
    }
}

/// `splits`: edge key -> the new vertex on it (`A` = the end the share `t` is measured from), in the order made.
#[derive(Clone, Debug, Default)]
pub struct Splits {
    pub items: Vec<(EKey, Split)>,
    idx: HashMap<EKey, usize>,
}
#[derive(Clone, Copy, Debug)]
pub struct Split {
    pub a: usize,
    pub t: f64,
    pub id: usize,
}
impl Splits {
    pub fn new() -> Splits {
        Splits::default()
    }
    pub fn has(&self, k: EKey) -> bool {
        self.idx.contains_key(&k)
    }
    pub fn get(&self, k: EKey) -> Option<&Split> {
        self.idx.get(&k).map(|&i| &self.items[i].1)
    }
    /// `Map.set` (an existing key keeps its place).
    pub fn set(&mut self, k: EKey, s: Split) {
        match self.idx.get(&k) {
            Some(&i) => self.items[i].1 = s,
            None => {
                self.idx.insert(k, self.items.len());
                self.items.push((k, s));
            }
        }
    }
}
/// `splitEdges(f, splits)`: a new vertex at A + t(B - A) on each edge (the faces gain it in `insertSplitPoints`).
pub fn split_edges(f: &mut Form, splits: &mut Splits) {
    let wm = weight_map(f);
    for i in 0..splits.items.len() {
        let (key, s) = splits.items[i];
        let (a, b) = key;
        let bb = if s.a == a { b } else { a };
        let w = mean_weight(&wm, &[a, b]);
        let id = f.verts.len();
        give_weight(f, id, w);
        let p = lerp(f.verts[s.a], f.verts[bb], s.t);
        f.verts.push(p);
        splits.items[i].1.id = id;
        if let Some(c) = f.creases.iter().find(|c| ek(c.0, c.1) == key).copied() {
            f.creases.push((a, id, c.2));
            f.creases.push((id, b, c.2));
        }
    }
    let keys: HashSet<EKey> = splits.items.iter().map(|x| x.0).collect();
    f.creases.retain(|c| !keys.contains(&ek(c.0, c.1)));
    let idx: HashMap<EKey, usize> = splits.items.iter().enumerate().map(|(i, x)| (x.0, i)).collect();
    splits.idx = idx;
}
/// `insertSplitPoints(f, splits, skip)`.
pub fn insert_split_points(f: &mut Form, splits: &Splits, skip: &HashSet<usize>) {
    f.faces = f
        .faces
        .iter()
        .enumerate()
        .map(|(fi, g)| {
            if skip.contains(&fi) {
                return g.clone();
            }
            let mut out = Vec::new();
            for (k, &v) in g.iter().enumerate() {
                out.push(v);
                if let Some(s) = splits.get(ek(v, g[(k + 1) % g.len()])) {
                    out.push(s.id);
                }
            }
            out
        })
        .collect();
}

#[allow(unused)]
fn _f(_: F) {}
