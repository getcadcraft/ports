//! form.js (0.17.0), the edits of a cage (pure: form -> new form), the fits of the smooth surface to a target (`pullTo`,
//! `interpolate`) and the cage made from a closed outline (`fromOutline`).

use crate::form_cage::*;
use crate::form_circ::*;
use crate::form_sym::*;
use crate::i18n::F;
use crate::js;
use crate::vec as V;
use crate::vec::V3;
use std::collections::{HashMap, HashSet};

/// `falloff(d, R)`: soft falloff weight at distance d for radius R: (1 - (d/R)^2)^2.
pub fn falloff(d: f64, r: f64) -> f64 {
    if d >= r { 0.0 } else { (1.0 - (d / r) * (d / r)).powi(2) }
}

/// `selVerts(form, sel)`: the vertices of a selection.
pub fn sel_verts(form: &Form, sel: &Sel) -> Vec<usize> {
    let mut s: Vec<usize> = Vec::new();
    let mut seen: HashSet<usize> = HashSet::new();
    let mut add = |v: usize, s: &mut Vec<usize>| {
        if seen.insert(v) {
            s.push(v);
        }
    };
    for &v in &sel.verts {
        if v < form.verts.len() {
            add(v, &mut s);
        }
    }
    for k in &sel.edges {
        for v in key_pair(*k) {
            if v < form.verts.len() {
                add(v, &mut s);
            }
        }
    }
    for &fi in &sel.faces {
        if let Some(f) = form.faces.get(fi) {
            for &v in f {
                add(v, &mut s);
            }
        }
    }
    s
}

fn edge_of<'a>(t: &'a Topo, k: EKey) -> R<&'a Edge> {
    match t.e(k) {
        Some(e) => Ok(e),
        None => fail("form.err.edge_gone", &[]),
    }
}
fn face_pos(g: &[usize], key: EKey) -> Option<usize> {
    (0..g.len()).find(|&i| ek(g[i], g[(i + 1) % g.len()]) == key)
}

/// `edgeLoop(form, key)`: the edge loop through an edge.
pub fn edge_loop(form: &Form, key: EKey) -> Vec<EKey> {
    let m = mesh_of(form);
    let t = topo(&m);
    let Some(e0) = t.e(key) else { return Vec::new() };
    let mut out = vec![key];
    let walk = |from: EKey, v0: usize, out: &mut Vec<EKey>| -> bool {
        let mut v = v0;
        let mut ek0 = from;
        for _ in 0..10000 {
            let Some(e) = t.e(ek0) else { return false };
            let ks = &t.ve[v];
            let mut next: Option<EKey> = None;
            if e.f.len() < 2 {
                let b: Vec<EKey> = ks.iter().copied().filter(|k| *k != ek0 && t.e(*k).is_some_and(|x| x.f.len() < 2)).collect();
                if b.len() == 1 && ks.len() <= 3 {
                    next = Some(b[0]);
                }
            } else if ks.len() == 4 {
                let faces: HashSet<usize> = e.f.iter().copied().collect();
                let c: Vec<EKey> =
                    ks.iter().copied().filter(|k| *k != ek0 && !t.e(*k).is_some_and(|x| x.f.iter().any(|fi| faces.contains(fi)))).collect();
                if c.len() == 1 {
                    next = Some(c[0]);
                }
            }
            match next {
                None => return false,
                Some(n) if n == key => return true,
                Some(n) => {
                    out.push(n);
                    let Some(ne) = t.e(n) else { return false };
                    v = other_end(ne, v);
                    ek0 = n;
                }
            }
        }
        false
    };
    if !walk(key, e0.b, &mut out) {
        walk(key, e0.a, &mut out);
    }
    uniq_keys(out)
}
fn other_end(e: &Edge, v: usize) -> usize {
    if e.a == v { e.b } else { e.a }
}
fn uniq_keys(v: Vec<EKey>) -> Vec<EKey> {
    let mut seen = HashSet::new();
    v.into_iter().filter(|k| seen.insert(*k)).collect()
}

/// One quad stepped across by `ringWalk`.
#[derive(Clone, Copy, Debug)]
pub struct RingStep {
    pub face: usize,
    pub entry: EKey,
    pub exit: EKey,
    pub a: usize,
    pub a_out: usize,
}
#[derive(Clone, Copy, Debug)]
pub struct RingEdge {
    pub key: EKey,
    pub a: usize,
}
#[derive(Clone, Debug)]
pub struct RingWalk {
    pub steps: Vec<RingStep>,
    pub edges: Vec<RingEdge>,
    pub closed: bool,
    pub sides: Vec<Vec<RingEdge>>,
}
/// `ringWalk(form, key)`: quads across an edge, both ways.
pub fn ring_walk(form: &Form, key: EKey) -> R<RingWalk> {
    if !form.indices_ok() {
        return fail("form.file.face", &[]);
    }
    let m = mesh_of(form);
    let t = topo(&m);
    let e0 = edge_of(&t, key)?;
    let mut steps = Vec::new();
    let mut edges = vec![RingEdge { key, a: e0.a }];
    let mut sides: Vec<Vec<RingEdge>> = Vec::new();
    let mut closed = false;
    let mut side = 0;
    while side < e0.f.len() && !closed {
        let mut fi = e0.f[side];
        let mut ekey = key;
        let mut a = e0.a;
        let mut seen: HashSet<usize> = HashSet::new();
        let mut mine = Vec::new();
        for _ in 0..10000 {
            let f = &form.faces[fi];
            if f.len() != 4 || seen.contains(&fi) {
                break;
            }
            seen.insert(fi);
            let Some(k) = face_pos(f, ekey) else { return fail("form.err.edge_gone", &[]) };
            let a_out = if f[k] == a { f[(k + 3) % 4] } else { f[(k + 2) % 4] };
            let okey = ek(f[(k + 2) % 4], f[(k + 3) % 4]);
            steps.push(RingStep { face: fi, entry: ekey, exit: okey, a, a_out });
            if okey == key {
                closed = true;
                break;
            }
            edges.push(RingEdge { key: okey, a: a_out });
            mine.push(RingEdge { key: okey, a: a_out });
            let oe = edge_of(&t, okey)?;
            if oe.f.len() < 2 {
                break;
            }
            fi = if oe.f[0] == fi { oe.f[1] } else { oe.f[0] };
            ekey = okey;
            a = a_out;
        }
        sides.push(mine);
        side += 1;
    }
    Ok(RingWalk { steps, edges, closed, sides })
}
/// `edgeRing(form, key)`: the edges an inserted loop would cross.
pub fn edge_ring(form: &Form, key: EKey) -> R<Vec<EKey>> {
    Ok(uniq_keys(ring_walk(form, key)?.edges.iter().map(|e| e.key).collect()))
}

// ---------------------------------------------------------------- edits

/// `transform(form, sel, M4, { soft })`: transform the selection by a 4 x 4 column-major matrix.
pub fn transform(form: &Form, sel: &Sel, m4: &crate::vec::M4, soft: f64) -> R<Form> {
    if !form.indices_ok() {
        return fail("form.file.face", &[]);
    }
    let mut f = form.cloned();
    let ids = sel_verts(form, sel);
    if ids.is_empty() {
        return Ok(f);
    }
    if is_circ(&form.sym) {
        return transform_circular(form, &ids, m4, soft);
    }
    let mut w: Vec<(usize, f64)> = Vec::new();
    let mut has: HashSet<usize> = HashSet::new();
    for &v in &ids {
        if has.insert(v) {
            w.push((v, 1.0));
        }
    }
    let pt = form.sym.as_ref().map(|_| partners(form));
    let mut src: Vec<usize> = Vec::new();
    let mut src_set: HashSet<usize> = HashSet::new();
    for &v in &ids {
        if src_set.insert(v) {
            src.push(v);
        }
    }
    if let Some(pt) = &pt {
        for &v in &ids {
            if pt[v] >= 0 && src_set.insert(pt[v] as usize) {
                src.push(pt[v] as usize);
            }
        }
    }
    if soft > 0.0 {
        let s: Vec<V3> = src.iter().map(|&v| form.verts[v]).collect();
        for (v, p) in form.verts.iter().enumerate() {
            if has.contains(&v) {
                continue;
            }
            let mut d = f64::INFINITY;
            for q in &s {
                d = d.min(V::len(V::sub(*p, *q)));
            }
            let x = falloff(d, soft);
            if x > 0.0 {
                has.insert(v);
                w.push((v, x));
            }
        }
    }
    let mut mr: Option<crate::vec::M4> = None;
    let mut side_sel = 1.0;
    let mut pl: Option<Plane> = None;
    if let (Some(sym), Some(pt)) = (&form.sym, &pt) {
        let p = sym_plane(sym);
        let r = V::reflection(p.o, p.n);
        mr = Some(V::mat_mul(&r, &V::mat_mul(m4, &r)));
        let s = ids.iter().fold(0.0, |acc, &v| acc + plane_dist(&p, form.verts[v]));
        side_sel = if s < 0.0 { -1.0 } else { 1.0 };
        for &v in &ids {
            if pt[v] >= 0 && pt[v] != v as i64 && !has.contains(&(pt[v] as usize)) {
                has.insert(pt[v] as usize);
                w.push((pt[v] as usize, 1.0));
            }
        }
        pl = Some(p);
    }
    let tol = 1e-6 * size_of(form);
    for (v, wt) in w {
        let p = form.verts[v];
        let mut m = m4;
        if let (Some(mr), Some(pl)) = (&mr, &pl) {
            let d = plane_dist(pl, p);
            if d.abs() > tol && js::sign(d) != side_sel {
                m = mr;
            }
        }
        let q = V::apply_mat(m, p);
        let mut r = lerp(p, q, wt);
        if let (Some(pt), Some(pl)) = (&pt, &pl) {
            if pt[v] == v as i64 {
                r = onto_plane(pl, r);
            }
        }
        f.verts[v] = r;
    }
    Ok(f)
}
/// `move(form, sel, d, opts)`.
pub fn move_(form: &Form, sel: &Sel, d: V3, soft: f64) -> R<Form> {
    transform(form, sel, &V::translation(d), soft)
}
/// `rotate(form, sel, center, axis, deg, opts)`.
pub fn rotate(form: &Form, sel: &Sel, center: V3, axis: V3, deg: f64, soft: f64) -> R<Form> {
    transform(form, sel, &V::rotation_about(center, V::norm(axis), deg), soft)
}
/// `scale(form, sel, center, s, opts)`; `s` is one factor or three.
pub fn scale(form: &Form, sel: &Sel, center: V3, s: [f64; 3], soft: f64) -> R<Form> {
    let k = s;
    let m = [
        k[0],
        0.0,
        0.0,
        0.0,
        0.0,
        k[1],
        0.0,
        0.0,
        0.0,
        0.0,
        k[2],
        0.0,
        center[0] * (1.0 - k[0]),
        center[1] * (1.0 - k[1]),
        center[2] * (1.0 - k[2]),
        1.0,
    ];
    transform(form, sel, &m, soft)
}
/// `selCenter(form, sel)`.
pub fn sel_center(form: &Form, sel: &Sel) -> V3 {
    avg(&sel_verts(form, sel).iter().map(|&v| form.verts[v]).collect::<Vec<_>>())
}

/// `symEdit(form, sel, fn)`: run a topology edit on the kept side, then rebuild the mirror.
pub fn sym_edit(form: &Form, sel: Sel, f: impl FnOnce(Form, Sel) -> R<Form>) -> R<Form> {
    if !form.indices_ok() {
        return fail("form.file.face", &[]);
    }
    match &form.sym {
        None => checked(stamp(f(form.cloned(), sel)?)),
        Some(Sym::Circular(_)) => {
            let Some(c) = circular(form) else { return Ok(form.cloned()) };
            let ex = c.expand(&sel);
            drop(c);
            keep_circular(checked(stamp(f(form.cloned(), ex)?))?)
        }
        Some(_) => resym(checked(stamp(f(form.cloned(), to_kept(form, &sel))?))?),
    }
}

/// `newell(pts)`.
pub fn newell(pts: &[V3]) -> V3 {
    let mut n = [0.0; 3];
    for i in 0..pts.len() {
        let (p, q) = (pts[i], pts[(i + 1) % pts.len()]);
        n[0] += (p[1] - q[1]) * (p[2] + q[2]);
        n[1] += (p[2] - q[2]) * (p[0] + q[0]);
        n[2] += (p[0] - q[0]) * (p[1] + q[1]);
    }
    n
}

/// `extrudeFaces(form, faceIds, dist)`: extrude faces as one region.
pub fn extrude_faces(form: &Form, face_ids: &[usize], dist: f64) -> R<Form> {
    sym_edit(form, Sel { faces: face_ids.to_vec(), ..Sel::default() }, |mut f, sel| {
        let mut set: Vec<usize> = Vec::new();
        for &i in &sel.faces {
            if i < f.faces.len() && !set.contains(&i) {
                set.push(i);
            }
        }
        if set.is_empty() {
            return fail("form.err.pick_extrude", &[]);
        }
        let mut nrm_order: Vec<usize> = Vec::new();
        let mut nrm: HashMap<usize, V3> = HashMap::new();
        for &fi in &set {
            let g = &f.faces[fi];
            let n = newell(&g.iter().map(|&v| f.verts[v]).collect::<Vec<_>>());
            for &v in g {
                if !nrm.contains_key(&v) {
                    nrm_order.push(v);
                }
                let cur = nrm.get(&v).copied().unwrap_or([0.0; 3]);
                nrm.insert(v, V::add(cur, n));
            }
        }
        let mut dup: HashMap<usize, usize> = HashMap::new();
        let wm = weight_map(&f);
        for &v in &nrm_order {
            let n = nrm[&v];
            let mut d = V::mul(V::norm(n), dist);
            if let Some(sym) = &f.sym {
                if !sym.is_circ() {
                    let pl = sym_plane(sym);
                    if plane_dist(&pl, f.verts[v]).abs() <= 1e-6 * size_of(&f) {
                        d = V::sub(d, V::mul(pl.n, V::dot(d, pl.n)));
                    }
                }
            }
            let id = f.verts.len();
            give_weight(&mut f, id, wm.get(&v).copied().unwrap_or(1.0));
            dup.insert(v, id);
            let p = V::add(f.verts[v], d);
            f.verts.push(p);
        }
        let mut dir_use: HashMap<EKey, usize> = HashMap::new();
        for &fi in &set {
            let g = &f.faces[fi];
            for (k, &v) in g.iter().enumerate() {
                *dir_use.entry(ek(v, g[(k + 1) % g.len()])).or_insert(0) += 1;
            }
        }
        let mut sides: Vec<Vec<usize>> = Vec::new();
        for &fi in &set {
            let g = f.faces[fi].clone();
            for (k, &v) in g.iter().enumerate() {
                let w = g[(k + 1) % g.len()];
                if dir_use.get(&ek(v, w)) == Some(&1) {
                    sides.push(vec![v, w, dup[&w], dup[&v]]);
                }
            }
            f.faces[fi] = g.iter().map(|v| dup[v]).collect();
        }
        let size = size_of(&f);
        let seam = |f: &Form, v: usize| -> bool {
            match &f.sym {
                Some(s) if !s.is_circ() => plane_dist(&sym_plane(s), f.verts[v]).abs() <= 1e-6 * size,
                _ => false,
            }
        };
        for s in sides {
            if !(seam(&f, s[0]) && seam(&f, s[1])) {
                f.faces.push(s);
            }
        }
        f.creases =
            f.creases.iter().map(|&(a, b, w)| if dir_use.contains_key(&ek(a, b)) { (dup[&a], dup[&b], w) } else { (a, b, w) }).collect();
        Ok(compact(f))
    })
}

/// `extrudeEdges(form, keys, vec)`: extrude open-boundary edges by a vector (each makes a new quad).
pub fn extrude_edges(form: &Form, keys: &[EKey], vec: V3) -> R<Form> {
    let around = match circular(form) {
        Some(c) => Some(c.vectors(keys, vec)),
        None => None,
    };
    sym_edit(form, Sel { edges: keys.to_vec(), ..Sel::default() }, |mut f, sel| {
        let t = topo(&mesh_of(&f));
        let es: Vec<Edge> = sel.edges.iter().filter_map(|k| t.e(*k).cloned()).collect();
        if es.is_empty() || es.iter().any(|e| e.f.len() != 1) {
            return fail("form.err.extrude_edges", &[]);
        }
        let mut dup: HashMap<usize, usize> = HashMap::new();
        let wm = weight_map(&f);
        let mut nv = |f: &mut Form, v: usize| -> usize {
            if let Some(&i) = dup.get(&v) {
                return i;
            }
            let id = f.verts.len();
            give_weight(f, id, wm.get(&v).copied().unwrap_or(1.0));
            dup.insert(v, id);
            let d = around.as_ref().and_then(|m| m.get(&v).copied()).unwrap_or(vec);
            let p = V::add(f.verts[v], d);
            f.verts.push(p);
            id
        };
        for e in &es {
            let g = f.faces[e.f[0]].clone();
            let Some(k) = face_pos(&g, e.key) else { return fail("form.err.edge_gone", &[]) };
            let (a, b) = (g[k], g[(k + 1) % g.len()]);
            let (na, nb) = (nv(&mut f, a), nv(&mut f, b));
            f.faces.push(vec![b, a, na, nb]);
        }
        Ok(f)
    })
}

/// `loopEnds(form, key)`: the picked edge's two ends and length.
pub fn loop_ends(form: &Form, key: EKey) -> R<(V3, V3, f64)> {
    match (form.verts.get(key.0), form.verts.get(key.1)) {
        (Some(pa), Some(pb)) => Ok((*pa, *pb, V::len(V::sub(*pb, *pa)))),
        _ => fail("form.err.edge_gone", &[]),
    }
}
/// `loopShare(form, key, { distance, percent })`: the share t (0-1) along the picked edge, from its first end.
pub fn loop_share(form: &Form, key: EKey, distance: Option<f64>, percent: Option<f64>) -> R<f64> {
    let (_, _, length) = loop_ends(form, key)?;
    let t;
    if let Some(p) = percent {
        t = p / 100.0;
    } else if let Some(d) = distance {
        if !d.is_finite() {
            return fail("form.err.loop_t", &[]);
        }
        if d >= length - 1e-9 * length.max(1.0) || d <= 0.0 {
            return fail("form.err.loop_dist", &[("len", F::N(length))]);
        }
        t = d / length;
    } else {
        t = 0.5;
    }
    if !(t > 0.0 && t < 1.0) {
        return fail("form.err.loop_t", &[]);
    }
    Ok(t)
}
/// `loopKept(form, key)`: the edge the loop is cut on (the kept side) and whether its first end is the picked edge's last.
pub fn loop_kept(form: &Form, key: EKey) -> (EKey, bool) {
    match &form.sym {
        Some(s) if !s.is_circ() => {
            let k = to_kept(form, &Sel { edges: vec![key], ..Sel::default() }).edges.first().copied().unwrap_or(key);
            if k == key {
                return (k, false);
            }
            let pa = key.0;
            let ka = k.0;
            (k, partners(form).get(pa).copied() != Some(ka as i64))
        }
        _ => (key, false),
    }
}
/// `loopPreview(form, key, t)`: where an edge loop at share t would run, `(lines, closed, t)`.
pub fn loop_preview(form: &Form, key: EKey, t: f64) -> R<(Vec<Vec<V3>>, bool, f64)> {
    if !form.indices_ok() {
        return fail("form.file.face", &[]);
    }
    if !(t > 0.0 && t < 1.0) {
        return fail("form.err.loop_t", &[]);
    }
    let (k, flip) = loop_kept(form, key);
    let tt = if flip { 1.0 - t } else { t };
    let rw = ring_walk(form, k)?;
    if rw.steps.is_empty() {
        return fail("form.err.loop_none", &[]);
    }
    let at = |e: &RingEdge| -> V3 {
        let (a, b) = e.key;
        let bb = if e.a == a { b } else { a };
        lerp(form.verts[e.a], form.verts[bb], tt)
    };
    let mut seq: Vec<RingEdge> = Vec::new();
    if let Some(s1) = rw.sides.get(1) {
        seq.extend(s1.iter().rev().copied());
    }
    seq.push(rw.edges[0]);
    if let Some(s0) = rw.sides.first() {
        seq.extend(s0.iter().copied());
    }
    let line: Vec<V3> = seq.iter().map(at).collect();
    let mut lines = vec![line.clone()];
    match &form.sym {
        Some(Sym::Circular(c)) => {
            for g in sector_moves(c).iter().skip(1) {
                let img: Vec<V3> = line.iter().map(|p| g.point(*p)).collect();
                if !lines.iter().any(|l| same_line(l, &img, 1e-6 * size_of(form))) {
                    lines.push(img);
                }
            }
        }
        Some(s) => lines.push(line.iter().map(|p| mirror_p(s, *p)).collect()),
        None => {}
    }
    Ok((lines, rw.closed, t))
}

/// `insertEdgeLoop(form, key, t)`: insert an edge loop across the ring of quads through an edge.
pub fn insert_edge_loop(form: &Form, key: EKey, t: f64) -> R<Form> {
    if !(t > 0.0 && t < 1.0) {
        return fail("form.err.loop_t", &[]);
    }
    if is_circ(&form.sym) {
        return on_every_image(form, key, t, insert_edge_loop);
    }
    let mut t = t;
    if form.sym.is_some() && loop_kept(form, key).1 {
        t = 1.0 - t;
    }
    sym_edit(form, Sel { edges: vec![key], ..Sel::default() }, |mut f, sel| {
        let Some(k0) = sel.edges.first().copied() else { return fail("form.err.edge_gone", &[]) };
        let rw = ring_walk(&f, k0)?;
        if rw.steps.is_empty() {
            return fail("form.err.loop_none", &[]);
        }
        let mut splits = Splits::new();
        for e in &rw.edges {
            splits.set(e.key, Split { a: e.a, t, id: 0 });
        }
        split_edges(&mut f, &mut splits);
        let mut done: HashSet<usize> = HashSet::new();
        let mut add: Vec<(usize, Vec<usize>, Vec<usize>)> = Vec::new();
        for st in &rw.steps {
            if !done.insert(st.face) {
                continue;
            }
            let g = &f.faces[st.face];
            let Some(k) = face_pos(g, st.entry) else { return fail("form.err.loop_none", &[]) };
            let (Some(mi), Some(mo)) = (splits.get(st.entry).map(|s| s.id), splits.get(st.exit).map(|s| s.id)) else {
                return fail("form.err.loop_none", &[]);
            };
            add.push((st.face, vec![g[k], mi, mo, g[(k + 3) % 4]], vec![mi, g[(k + 1) % 4], g[(k + 2) % 4], mo]));
        }
        let n_add = add.len();
        for (fi, q1, q2) in add {
            f.faces[fi] = q1;
            f.faces.push(q2);
        }
        let mut skip = done;
        for i in 0..n_add {
            skip.insert(f.faces.len() - n_add + i);
        }
        insert_split_points(&mut f, &splits, &skip);
        Ok(f)
    })
}

/// `insertPoint(form, key, t)`: insert a point on an edge (both faces gain a corner).
pub fn insert_point(form: &Form, key: EKey, t: f64) -> R<Form> {
    if !(t > 0.0 && t < 1.0) {
        return fail("form.err.point_t", &[]);
    }
    if is_circ(&form.sym) {
        return on_every_image(form, key, t, insert_point);
    }
    sym_edit(form, Sel { edges: vec![key], ..Sel::default() }, |mut f, sel| {
        let Some(k0) = sel.edges.first().copied() else { return fail("form.err.edge_gone", &[]) };
        if topo(&mesh_of(&f)).e(k0).is_none() {
            return fail("form.err.edge_gone", &[]);
        }
        let mut splits = Splits::new();
        splits.set(k0, Split { a: k0.0, t, id: 0 });
        split_edges(&mut f, &mut splits);
        insert_split_points(&mut f, &splits, &HashSet::new());
        Ok(f)
    })
}

/// `subdivideFaces(form, faceIds)`: split faces into quads around their centres.
pub fn subdivide_faces(form: &Form, face_ids: &[usize]) -> R<Form> {
    sym_edit(form, Sel { faces: face_ids.to_vec(), ..Sel::default() }, |mut f, sel| {
        let mut set: Vec<usize> = Vec::new();
        for &i in &sel.faces {
            if i < f.faces.len() && !set.contains(&i) {
                set.push(i);
            }
        }
        if set.is_empty() {
            return fail("form.err.pick_subdivide", &[]);
        }
        let mut splits = Splits::new();
        for &fi in &set {
            let g = &f.faces[fi];
            for (k, &v) in g.iter().enumerate() {
                let w = g[(k + 1) % g.len()];
                let key = ek(v, w);
                if !splits.has(key) {
                    splits.set(key, Split { a: v.min(w), t: 0.5, id: 0 });
                }
            }
        }
        split_edges(&mut f, &mut splits);
        let orig: Vec<(usize, Vec<usize>)> = set.iter().map(|&fi| (fi, f.faces[fi].clone())).collect();
        let skip: HashSet<usize> = set.iter().copied().collect();
        insert_split_points(&mut f, &splits, &skip);
        let wm = weight_map(&f);
        for (fi, g) in orig {
            let c = f.verts.len();
            give_weight(&mut f, c, mean_weight(&wm, &g));
            let p = avg(&g.iter().map(|&v| f.verts[v]).collect::<Vec<_>>());
            f.verts.push(p);
            let l = g.len();
            let mid = |k: usize| splits.get(ek(g[k], g[(k + 1) % l])).map(|s| s.id).unwrap_or(0);
            let quads: Vec<Vec<usize>> = g.iter().enumerate().map(|(k, &v)| vec![v, mid(k), c, mid((k + l - 1) % l)]).collect();
            f.faces[fi] = quads[0].clone();
            for q in quads.iter().skip(1) {
                f.faces.push(q.clone());
            }
        }
        Ok(f)
    })
}

/// `deleteFaces(form, faceIds)`.
pub fn delete_faces(form: &Form, face_ids: &[usize]) -> R<Form> {
    sym_edit(form, Sel { faces: face_ids.to_vec(), ..Sel::default() }, |mut f, sel| {
        let gone: HashSet<usize> = sel.faces.iter().copied().collect();
        f.faces = f.faces.iter().enumerate().filter(|(i, _)| !gone.contains(i)).map(|(_, g)| g.clone()).collect();
        Ok(compact(f))
    })
}
/// `deleteVerts(form, ids)`.
pub fn delete_verts(form: &Form, ids: &[usize]) -> R<Form> {
    sym_edit(form, Sel { verts: ids.to_vec(), ..Sel::default() }, |mut f, sel| {
        let gone: HashSet<usize> = sel.verts.iter().copied().collect();
        f.faces.retain(|g| !g.iter().any(|v| gone.contains(v)));
        Ok(compact(f))
    })
}
/// `deleteEdges(form, keys)`: an edge between two faces merges them; an open edge takes its face.
pub fn delete_edges(form: &Form, keys: &[EKey]) -> R<Form> {
    sym_edit(form, Sel { edges: keys.to_vec(), ..Sel::default() }, |mut f, sel| {
        for &key in &sel.edges {
            let t = topo(&mesh_of(&f));
            let Some(e) = t.e(key).cloned() else { continue };
            if e.f.len() < 2 {
                f.faces.remove(e.f[0]);
                continue;
            }
            let (fi, gi) = (e.f[0], e.f[1]);
            if fi == gi {
                return fail("form.err.edge_inside", &[]);
            }
            let f0 = f.faces[fi].clone();
            let g0 = f.faces[gi].clone();
            let Some(k) = face_pos(&f0, key) else { return fail("form.err.merge", &[]) };
            let (a, b) = (f0[k], f0[(k + 1) % f0.len()]);
            let mut rf: Vec<usize> = f0[k + 1..].to_vec();
            rf.extend_from_slice(&f0[..=k]);
            let Some(j) = g0.iter().position(|&x| x == a) else { return fail("form.err.merge", &[]) };
            let mut rg: Vec<usize> = g0[j..].to_vec();
            rg.extend_from_slice(&g0[..j]);
            let mut merged = rf;
            if rg.len() >= 2 {
                merged.extend_from_slice(&rg[1..rg.len() - 1]);
            }
            if rg.last() != Some(&b) || merged.iter().collect::<HashSet<_>>().len() != merged.len() {
                return fail("form.err.merge", &[]);
            }
            f.faces[fi] = merged;
            f.faces.remove(gi);
            f.creases.retain(|c| ek(c.0, c.1) != key);
        }
        Ok(compact(f))
    })
}

/// `boundaryLoop(form, key)`: an open boundary loop through a boundary edge, ordered the way a face filling it must run.
pub fn boundary_loop(form: &Form, key: EKey) -> R<Vec<usize>> {
    if !form.indices_ok() {
        return fail("form.file.face", &[]);
    }
    let t = topo(&mesh_of(form));
    let e0 = match t.e(key) {
        Some(e) if e.f.len() == 1 => e,
        _ => return fail("form.err.pick_boundary", &[]),
    };
    let mut next: HashMap<usize, usize> = HashMap::new();
    for e in &t.edges {
        if e.f.len() != 1 {
            continue;
        }
        let g = &form.faces[e.f[0]];
        let Some(k) = face_pos(g, e.key) else { continue };
        let (x, y) = (g[k], g[(k + 1) % g.len()]);
        next.entry(y).or_insert(x);
    }
    let g = &form.faces[e0.f[0]];
    let Some(k) = face_pos(g, key) else { return fail("form.err.pick_boundary", &[]) };
    let start = g[(k + 1) % g.len()];
    let mut lp = vec![start];
    let mut v = next.get(&start).copied();
    for _ in 0..100000 {
        if v == Some(start) {
            break;
        }
        match v {
            None => return fail("form.err.boundary_open", &[]),
            Some(x) if lp.contains(&x) => return fail("form.err.boundary_open", &[]),
            Some(x) => {
                lp.push(x);
                v = next.get(&x).copied();
            }
        }
    }
    Ok(lp)
}
/// `fillHole(form, key)`: fill the open boundary loop through an edge with one face.
pub fn fill_hole(form: &Form, key: EKey) -> R<Form> {
    if is_circ(&form.sym) {
        return fill_circular(form, key);
    }
    sym_edit(form, Sel { edges: vec![key], ..Sel::default() }, |mut f, sel| {
        let Some(k0) = sel.edges.first().copied() else { return fail("form.err.pick_boundary", &[]) };
        let lp = boundary_loop(&f, k0)?;
        if lp.len() > 64 {
            return fail("form.err.hole_big", &[]);
        }
        f.faces.push(lp);
        Ok(f)
    })
}

/// A face or an open loop to bridge.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pick {
    Face(usize),
    Edge(EKey),
}
/// `bridge(form, A, B, { segments })`: bridge two faces or two open loops of equal size with `segments` rows of quads.
pub fn bridge(form: &Form, a: &Pick, b: &Pick, segments: f64) -> R<Form> {
    if is_circ(&form.sym) {
        return bridge_circular(form, a, b, segments);
    }
    let mut sel = Sel::default();
    for x in [a, b] {
        match x {
            Pick::Face(i) => sel.faces.push(*i),
            Pick::Edge(k) => sel.edges.push(*k),
        }
    }
    sym_edit(form, sel, |mut f, s| {
        let (mut fi, mut ei) = (0usize, 0usize);
        let mut take = |x: &Pick| -> Option<Pick> {
            match x {
                Pick::Face(_) => {
                    fi += 1;
                    s.faces.get(fi - 1).map(|&i| Pick::Face(i))
                }
                Pick::Edge(_) => {
                    ei += 1;
                    s.edges.get(ei - 1).map(|&k| Pick::Edge(k))
                }
            }
        };
        let (Some(pa), Some(pb)) = (take(a), take(b)) else { return fail("form.err.bridge_gone", &[]) };
        let loop_of = |f: &Form, x: &Pick| -> R<Vec<usize>> {
            match x {
                Pick::Face(i) => match f.faces.get(*i) {
                    Some(g) => Ok(g.clone()),
                    None => fail("form.err.bridge_gone", &[]),
                },
                Pick::Edge(k) => boundary_loop(f, *k),
            }
        };
        let la = loop_of(&f, &pa)?;
        let lb = loop_of(&f, &pb)?;
        if la.len() != lb.len() {
            return fail("form.err.bridge_count", &[("a", F::from(la.len())), ("b", F::from(lb.len()))]);
        }
        if la.iter().any(|v| lb.contains(v)) {
            return fail("form.err.bridge_share", &[]);
        }
        let n = la.len();
        let idx = |o: usize, i: usize| (o + n - (i % n)) % n;
        let (mut best, mut bd) = (0usize, f64::INFINITY);
        for o in 0..n {
            let mut d = 0.0;
            for i in 0..n {
                let l = V::len(V::sub(f.verts[la[i]], f.verts[lb[idx(o, i)]]));
                d += l * l;
            }
            if d < bd {
                bd = d;
                best = o;
            }
        }
        let mut gone: HashSet<usize> = HashSet::new();
        for x in [&pa, &pb] {
            if let Pick::Face(i) = x {
                gone.insert(*i);
            }
        }
        f.faces = f.faces.iter().enumerate().filter(|(i, _)| !gone.contains(i)).map(|(_, g)| g.clone()).collect();
        let segs = js::round(segments).clamp(1.0, 32.0);
        let segs = if segs.is_nan() { 1 } else { segs as usize };
        let mut rows: Vec<Vec<usize>> = vec![la.clone()];
        let wm = weight_map(&f);
        for r in 1..segs {
            let mut row = Vec::new();
            for (i, &v) in la.iter().enumerate() {
                let w = lb[idx(best, i)];
                let id = f.verts.len();
                give_weight(&mut f, id, mean_weight(&wm, &[v, w]));
                let p = lerp(f.verts[v], f.verts[w], r as f64 / segs as f64);
                f.verts.push(p);
                row.push(id);
            }
            rows.push(row);
        }
        rows.push((0..n).map(|i| lb[idx(best, i)]).collect());
        for r in 0..segs {
            for i in 0..n {
                let i1 = (i + 1) % n;
                f.faces.push(vec![rows[r][i], rows[r][i1], rows[r + 1][i1], rows[r + 1][i]]);
            }
        }
        Ok(compact(f))
    })
}

/// `weld(form, ids)`: weld vertices into one at their centre (faces that collapse are dropped).
pub fn weld(form: &Form, ids: &[usize]) -> R<Form> {
    if is_circ(&form.sym) {
        return weld_circular(form, ids);
    }
    sym_edit(form, Sel { verts: ids.to_vec(), ..Sel::default() }, |mut f, sel| {
        let mut vs: Vec<usize> = Vec::new();
        for &v in &sel.verts {
            if v < f.verts.len() && !vs.contains(&v) {
                vs.push(v);
            }
        }
        if vs.len() < 2 {
            return fail("form.err.pick_weld", &[]);
        }
        let keep = vs[0];
        let mut wm = weight_map(&f);
        let mw = mean_weight(&wm, &vs);
        if !f.weights.is_empty() || mw != 1.0 {
            wm.insert(keep, mw);
            let mut l: Vec<(usize, f64)> = wm.into_iter().collect();
            l.sort_by_key(|x| x.0);
            f.weights = l;
        }
        f.verts[keep] = avg(&vs.iter().map(|&v| f.verts[v]).collect::<Vec<_>>());
        let to = |v: usize| if vs.contains(&v) { keep } else { v };
        f.faces = f
            .faces
            .iter()
            .map(|g| {
                let h: Vec<usize> = g.iter().map(|&v| to(v)).collect();
                h.iter().enumerate().filter(|(k, v)| **v != h[(k + 1) % h.len()]).map(|(_, v)| *v).collect::<Vec<_>>()
            })
            .filter(|g| g.len() >= 3)
            .collect();
        f.creases = f.creases.iter().map(|&(a, b, w)| (to(a), to(b), w)).filter(|c| c.0 != c.1).collect();
        f.corners = f.corners.iter().map(|&v| to(v)).collect();
        Ok(compact(f))
    })
}

/// `crease(form, keys, w)`: set crease weight on edges (w = SHARP: fully sharp; 0 removes).
pub fn crease(form: &Form, keys: &[EKey], w: f64) -> R<Form> {
    if !(w >= 0.0 && w <= SHARP) {
        return fail("form.err.crease_weight", &[("max", F::N(SHARP))]);
    }
    sym_edit(form, Sel { edges: keys.to_vec(), ..Sel::default() }, |mut f, sel| {
        let t = topo(&mesh_of(&f));
        let set: Vec<EKey> = uniq_keys(sel.edges.iter().copied().filter(|k| t.e(*k).is_some()).collect());
        if set.is_empty() {
            return fail("form.err.pick_crease", &[]);
        }
        let hs: HashSet<EKey> = set.iter().copied().collect();
        f.creases.retain(|c| !hs.contains(&ek(c.0, c.1)));
        if w > 0.0 {
            for k in &set {
                f.creases.push((k.0, k.1, w));
            }
        }
        Ok(f)
    })
}
/// `uncrease(form, keys)`.
pub fn uncrease(form: &Form, keys: &[EKey]) -> R<Form> {
    crease(form, keys, 0.0)
}
/// `setWeights(form, ids, w)`: set the weight of cage points (MW.1632).
pub fn set_weights(form: &Form, ids: &[usize], w: f64) -> R<Form> {
    if !ok_weight(w) {
        return fail("form.err.point_weight", &[("min", F::N(MIN_WEIGHT)), ("max", F::N(MAX_WEIGHT))]);
    }
    sym_edit(form, Sel { verts: ids.to_vec(), ..Sel::default() }, |mut f, sel| {
        let set: Vec<usize> = sel.verts.iter().copied().filter(|&v| v < f.verts.len()).collect();
        if set.is_empty() {
            return fail("form.err.pick_weight", &[]);
        }
        let mut map = weight_map(&f);
        for v in set {
            map.insert(v, w);
        }
        let mut l: Vec<(usize, f64)> = map.into_iter().collect();
        l.sort_by_key(|x| x.0);
        f.weights = l;
        Ok(f)
    })
}
/// `setCorners(form, ids, on)`: mark or clear sharp (corner) vertices.
pub fn set_corners(form: &Form, ids: &[usize], on: bool) -> R<Form> {
    sym_edit(form, Sel { verts: ids.to_vec(), ..Sel::default() }, |mut f, sel| {
        let mut s: Vec<usize> = Vec::new();
        for &c in &f.corners {
            if !s.contains(&c) {
                s.push(c);
            }
        }
        for &v in &sel.verts {
            if v < f.verts.len() {
                if on {
                    if !s.contains(&v) {
                        s.push(v);
                    }
                } else {
                    s.retain(|x| *x != v);
                }
            }
        }
        f.corners = s;
        Ok(f)
    })
}

/// `flatten(form, sel, pl)`: flatten vertices onto a plane (default: the least-squares plane through them).
pub fn flatten(form: &Form, sel: &Sel, pl: Option<(V3, V3)>) -> R<Form> {
    if !form.indices_ok() {
        return fail("form.file.face", &[]);
    }
    let ids = sel_verts(form, sel);
    if ids.len() < 3 && pl.is_none() {
        return fail("form.err.pick_flatten", &[]);
    }
    let (o, n) = match pl {
        Some((o, n)) => (o, V::norm(n)),
        None => {
            let o = avg(&ids.iter().map(|&v| form.verts[v]).collect::<Vec<_>>());
            let n = best_normal(&ids.iter().map(|&v| V::sub(form.verts[v], o)).collect::<Vec<_>>());
            (o, n)
        }
    };
    let mut f = form.cloned();
    if let Some(c) = circular(form) {
        let src = c.sources(&ids);
        let mut done: HashSet<usize> = HashSet::new();
        for &v in &ids {
            let s = src[v];
            if !done.insert(s) {
                continue;
            }
            let p = form.verts[s];
            let q = c.settle(s, V::sub(p, V::mul(n, V::dot(V::sub(p, o), n))));
            for (i, g) in c.moves.iter().enumerate() {
                let w = c.perm[i][s];
                if w >= 0 {
                    f.verts[w as usize] = g.point(q);
                }
            }
        }
        return Ok(f);
    }
    let pt = form.sym.as_ref().map(|_| partners(form));
    let mut todo: Vec<usize> = Vec::new();
    let mut seen: HashSet<usize> = HashSet::new();
    for &v in &ids {
        if seen.insert(v) {
            todo.push(v);
        }
    }
    if let Some(pt) = &pt {
        for &v in &ids {
            if pt[v] >= 0 && seen.insert(pt[v] as usize) {
                todo.push(pt[v] as usize);
            }
        }
    }
    for v in todo {
        let is_mirror = pt.is_some() && !ids.contains(&v);
        let (oo, nn) = match (&form.sym, is_mirror) {
            (Some(s), true) => {
                let at0 = match s {
                    Sym::Axis { name, side, .. } => Sym::Axis { name: name.clone(), at: 0.0, side: *side },
                    other => other.clone(),
                };
                (mirror_p(s, o), mirror_p(&at0, n))
            }
            _ => (o, n),
        };
        let p = form.verts[v];
        f.verts[v] = V::sub(p, V::mul(nn, V::dot(V::sub(p, oo), nn)));
    }
    Ok(f)
}

/// `bestNormal(pts)`: the smallest-variance direction of centred points (Jacobi eigen-solve of the 3 x 3 covariance).
pub fn best_normal(pts: &[V3]) -> V3 {
    let mut a = [[0.0f64; 3]; 3];
    for p in pts {
        for i in 0..3 {
            for j in 0..3 {
                a[i][j] += p[i] * p[j];
            }
        }
    }
    let mut vm = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    for _ in 0..50 {
        let mut off = 0.0;
        for p in 0..3 {
            for q in p + 1..3 {
                off += a[p][q].powi(2);
            }
        }
        if off < 1e-30 {
            break;
        }
        for p in 0..3 {
            for q in p + 1..3 {
                if a[p][q].abs() < 1e-300 {
                    continue;
                }
                let th = (a[q][q] - a[p][p]) / (2.0 * a[p][q]);
                let tt = js::sign(if th == 0.0 || th.is_nan() { 1.0 } else { th }) / (th.abs() + js::sqrt(th * th + 1.0));
                let c = 1.0 / js::sqrt(tt * tt + 1.0);
                let s = tt * c;
                for k in 0..3 {
                    let (akp, akq) = (a[k][p], a[k][q]);
                    a[k][p] = c * akp - s * akq;
                    a[k][q] = s * akp + c * akq;
                }
                for k in 0..3 {
                    let (apk, aqk) = (a[p][k], a[q][k]);
                    a[p][k] = c * apk - s * aqk;
                    a[q][k] = s * apk + c * aqk;
                }
                for k in 0..3 {
                    let (vkp, vkq) = (vm[k][p], vm[k][q]);
                    vm[k][p] = c * vkp - s * vkq;
                    vm[k][q] = s * vkp + c * vkq;
                }
            }
        }
    }
    let mut mi = 0;
    for i in 1..3 {
        if a[i][i] < a[mi][mi] {
            mi = i;
        }
    }
    V::norm([vm[0][mi], vm[1][mi], vm[2][mi]])
}

/// `addFace(form, pts, { tol })`: add one face through points (3+), reusing existing vertices within `tol`.
pub fn add_face(form: &Form, pts: &[FacePt], tol: f64) -> R<Form> {
    if !form.indices_ok() {
        return fail("form.file.face", &[]);
    }
    if pts.len() < 3 || pts.len() > 64 {
        return fail("form.err.face_points", &[]);
    }
    if is_circ(&form.sym) {
        return add_face_circular(form, pts, tol);
    }
    let mut f = form.cloned();
    let mut ids: Vec<usize> = Vec::new();
    for p in pts {
        match p {
            FacePt::Vert(i) => {
                if *i >= f.verts.len() {
                    return fail("form.err.face_point_gone", &[]);
                }
                ids.push(*i);
            }
            FacePt::At(q) => match f.verts.iter().position(|v| V::len(V::sub(*v, *q)) <= tol) {
                Some(i) => ids.push(i),
                None => {
                    f.verts.push(*q);
                    ids.push(f.verts.len() - 1);
                }
            },
        }
    }
    if ids.iter().collect::<HashSet<_>>().len() != ids.len() {
        return fail("form.err.face_dup", &[]);
    }
    let mut used: HashSet<(usize, usize)> = HashSet::new();
    for g in &form.faces {
        for (k, &v) in g.iter().enumerate() {
            used.insert((v, g[(k + 1) % g.len()]));
        }
    }
    if ids.iter().enumerate().any(|(k, &v)| used.contains(&(v, ids[(k + 1) % ids.len()]))) {
        ids.reverse();
    }
    f.faces.push(ids);
    checked(f)
}

// ---------------------------------------------------------------- fitting the smooth surface to a target

/// What `pullTo`'s `proj` answers: the closest point of the target, optionally its outward normal and a hint to ask with next time.
#[derive(Clone, Copy, Debug)]
pub struct Hit {
    pub p: V3,
    pub n: Option<V3>,
    pub tri: Option<f64>,
}
#[derive(Clone, Debug)]
pub struct PullOpts {
    pub verts: Option<Vec<usize>>,
    pub gap: f64,
    pub max_dist: f64,
    pub rounds: f64,
    pub tol: Option<f64>,
    pub stall: usize,
}
impl Default for PullOpts {
    fn default() -> Self {
        PullOpts { verts: None, gap: 0.0, max_dist: f64::INFINITY, rounds: 60.0, tol: None, stall: 0 }
    }
}
#[derive(Clone, Debug)]
pub struct PullResult {
    pub form: Form,
    pub moved: usize,
    pub worst: f64,
    pub skipped: usize,
    pub rounds: usize,
}
/// `at(verts)(v)`: the limit point of vertex v for the given cage points, instead of subdividing each round.
pub type LimitAt<'a> = &'a dyn Fn(&[V3], usize) -> V3;

/// `pullTo(form, proj, opts)`: move cage vertices so their limit points land on a target surface.
pub fn pull_to(form: &Form, proj: &mut dyn FnMut(V3, Option<f64>, usize) -> Hit, o: &PullOpts, at: Option<LimitAt>) -> PullResult {
    let mut f = form.cloned();
    let size = size_of(&f);
    let circ = circular(form);
    let sym = f.sym.clone();
    let plain = sym.as_ref().filter(|s| !s.is_circ());
    let pl = plain.map(sym_plane);
    let pt = plain.map(|_| partners(form));
    let mut ids: Vec<usize> = match &o.verts {
        Some(v) => v.clone(),
        None => (0..f.verts.len()).collect(),
    };
    ids.retain(|&v| v < f.verts.len());
    if let (Some(pt), Some(pl), Some(sym)) = (&pt, &pl, plain) {
        ids = ids
            .iter()
            .map(|&v| if pt[v] >= 0 && pt[v] != v as i64 && plane_dist(pl, form.verts[v]) * sym.side() < 0.0 { pt[v] as usize } else { v })
            .collect();
    }
    if let Some(c) = &circ {
        let src = c.sources(&ids);
        ids = ids.iter().map(|&v| src[v]).collect();
    }
    let mut active: Vec<usize> = Vec::new();
    {
        let mut s = HashSet::new();
        for &v in &ids {
            if s.insert(v) {
                active.push(v);
            }
        }
    }
    let mut side: HashMap<usize, V3> = HashMap::new();
    let mut last: HashMap<usize, f64> = HashMap::new();
    let mut target = |l: V3, v: usize, proj: &mut dyn FnMut(V3, Option<f64>, usize) -> Hit| -> V3 {
        let r = proj(l, last.get(&v).copied(), v);
        if let Some(t) = r.tri {
            last.insert(v, t);
        }
        if o.gap == 0.0 {
            return r.p;
        }
        let mut n = match r.n {
            Some(n) => n,
            None => {
                let d = V::sub(l, r.p);
                let was = side.get(&v).copied();
                let mut n = if V::len(d) > 1e-9 * size { V::norm(d) } else { was.unwrap_or([0.0; 3]) };
                if let Some(w) = was {
                    if V::dot(n, w) < 0.0 {
                        n = V::mul(n, -1.0);
                    }
                }
                if was.is_none() && V::len(n) != 0.0 {
                    side.insert(v, n);
                }
                n
            }
        };
        if r.n.is_some() {
            n = r.n.unwrap_or(n);
        }
        V::add(r.p, V::mul(n, o.gap))
    };
    let seam = |v: usize| pt.as_ref().is_some_and(|p| p[v] == v as i64);
    let (mut worst, mut skipped, mut before, mut over) = (0.0f64, 0usize, f64::INFINITY, 1.5);
    let mut r = 0usize;
    let mut mark = f64::INFINITY;
    loop {
        let limit: Box<dyn Fn(usize) -> V3> = match at {
            Some(a) => {
                let verts = f.verts.clone();
                Box::new(move |v| a(&verts, v))
            }
            None => {
                let m = subdivide(&mesh_of(&f), None);
                let t = topo(&m);
                Box::new(move |v| limit_point(&m, &t, v))
            }
        };
        let mut goal: Vec<(usize, V3, V3, f64)> = active
            .iter()
            .map(|&v| {
                let l = limit(v);
                let t = target(l, v, proj);
                (v, l, t, V::len(V::sub(t, l)))
            })
            .collect();
        if r == 0 {
            let far = goal.iter().filter(|g| g.3 > o.max_dist).count();
            if far > 0 {
                skipped = far;
                goal.retain(|g| g.3 <= o.max_dist);
                active = goal.iter().map(|g| g.0).collect();
            }
        }
        worst = goal.iter().fold(0.0, |a, g| js::max(a, g.3));
        let thr = if r > 0 { o.tol.unwrap_or(1e-7 * size) } else { 1e-6 * size };
        if r as f64 >= o.rounds || worst <= thr {
            break;
        }
        if o.stall > 0 && r % o.stall == 0 {
            if worst > 0.9 * mark {
                break;
            }
            mark = worst;
        }
        if worst > before {
            over = 1.0;
        }
        before = worst;
        let mut step = 0.0f64;
        for (v, l, t, _) in &goal {
            let v = *v;
            let mut p = V::add(f.verts[v], V::mul(V::sub(*t, *l), over));
            if seam(v) {
                if let Some(pl) = &pl {
                    p = onto_plane(pl, p);
                }
            }
            if let Some(c) = &circ {
                p = c.settle(v, p);
            }
            step = js::max(step, V::len(V::sub(p, f.verts[v])));
            f.verts[v] = p;
            if let (Some(pt), Some(sym)) = (&pt, plain) {
                if pt[v] >= 0 && pt[v] != v as i64 {
                    f.verts[pt[v] as usize] = mirror_p(sym, p);
                }
            }
            if let Some(c) = &circ {
                for (i, g) in c.moves.iter().enumerate() {
                    let w = c.perm[i][v];
                    if w >= 0 && w != v as i64 {
                        f.verts[w as usize] = g.point(p);
                    }
                }
            }
        }
        if step <= 1e-12 * size {
            break;
        }
        r += 1;
    }
    let mut moved = 0;
    f.verts = f
        .verts
        .iter()
        .enumerate()
        .map(|(v, p)| {
            if V::len(V::sub(*p, form.verts[v])) <= 1e-9 * size {
                form.verts[v]
            } else {
                moved += 1;
                *p
            }
        })
        .collect();
    PullResult { form: if moved > 0 { f } else { form.clone() }, moved, worst, skipped, rounds: r }
}

/// A row of `limitRows`: `(cage point, coefficient)`.
pub type Row = Vec<(usize, f64)>;
/// `roundOf(m, n)`: the faces of a subdivided mesh that touch the first n (cage) vertices, which keep their numbers.
pub fn round_of(m: &Mesh, n: usize) -> Mesh {
    let f: Vec<Vec<usize>> = m.f.iter().filter(|f| f.iter().any(|&v| v < n)).cloned().collect();
    let mut map: HashMap<usize, usize> = (0..n).map(|v| (v, v)).collect();
    for g in &f {
        for &v in g {
            if !map.contains_key(&v) {
                let i = map.len();
                map.insert(v, i);
            }
        }
    }
    let mut p = vec![[0.0; 4]; map.len()];
    for (&v, &i) in &map {
        p[i] = m.p[v];
    }
    let mut w = HashMap::new();
    for (&(a, b), &x) in &m.w {
        if let (Some(&ma), Some(&mb)) = (map.get(&a), map.get(&b)) {
            w.insert(ek(ma, mb), x);
        }
    }
    Mesh { p, f: f.iter().map(|g| g.iter().map(|v| map[v]).collect()).collect(), w, c: m.c.clone(), h: false, track: None }
}
/// `rowPoint(row, verts)`.
pub fn row_point(row: &Row, verts: &[V3]) -> V3 {
    let mut s = [0.0; 3];
    for &(u, c) in row {
        let p = verts[u];
        s[0] += c * p[0];
        s[1] += c * p[1];
        s[2] += c * p[2];
    }
    s
}
/// `limitRows(form)`: the limit point of every cage vertex as a weighted sum of cage points (`None` for a point on no face).
pub fn limit_rows(form: &Form) -> Vec<Option<Row>> {
    let n = form.verts.len();
    let mut around: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut around_set: Vec<HashSet<usize>> = vec![HashSet::new(); n];
    for f in &form.faces {
        for &v in f {
            for &u in f {
                if around_set[v].insert(u) {
                    around[v].push(u);
                }
            }
        }
    }
    let mut colour = vec![-1i64; n];
    let mut colours = 0i64;
    for u in 0..n {
        let mut used: HashSet<i64> = HashSet::new();
        for &v in &around[u] {
            for &w in &around[v] {
                if colour[w] >= 0 {
                    used.insert(colour[w]);
                }
            }
        }
        let mut c = 0;
        while used.contains(&c) {
            c += 1;
        }
        colour[u] = c;
        colours = colours.max(c + 1);
    }
    let mut levels = 1.0f64;
    for &(_, _, w) in &form.creases {
        if w < SHARP {
            levels = levels.max(w.ceil());
        }
    }
    let base = mesh_of(&Form { weights: Vec::new(), ..form.clone() });
    let mut rows: Vec<Option<Row>> =
        around.iter().map(|a| if a.is_empty() { None } else { Some(a.iter().map(|&u| (u, 0.0)).collect()) }).collect();
    let mut c0 = 0i64;
    while c0 < colours {
        let mut m = Mesh {
            p: (0..n)
                .map(|u| [0, 1, 2].map(|j| if colour[u] == c0 + j as i64 { 1.0 } else { 0.0 }))
                .map(|a| [a[0], a[1], a[2], 0.0])
                .collect(),
            f: base.f.clone(),
            w: base.w.clone(),
            c: base.c.clone(),
            h: false,
            track: None,
        };
        let mut k = 1.0;
        while k <= levels {
            m = subdivide(&m, None);
            if k < levels {
                m = round_of(&m, n);
            }
            k += 1.0;
        }
        let t = topo(&m);
        for (v, row) in rows.iter_mut().enumerate() {
            let Some(row) = row else { continue };
            let l = limit_point(&m, &t, v);
            for e in row.iter_mut() {
                let j = colour[e.0] - c0;
                if (0..3).contains(&j) {
                    e.1 = l[j as usize];
                }
            }
        }
        c0 += 3;
    }
    let wm = if form.weights.is_empty() { None } else { Some(weight_map(form)) };
    rows.into_iter()
        .map(|row| {
            let row = row?;
            let mut r: Row = row.into_iter().filter(|e| e.1 != 0.0).collect();
            if let Some(wm) = &wm {
                for e in r.iter_mut() {
                    e.1 *= wm.get(&e.0).copied().unwrap_or(1.0);
                }
                let d = r.iter().fold(0.0, |a, e| a + e.1);
                for e in r.iter_mut() {
                    e.1 /= d;
                }
            }
            Some(r)
        })
        .collect()
}

#[derive(Clone, Debug)]
pub struct LeastError {
    pub form: Form,
    pub moved: usize,
    pub error: f64,
}
type Lin = [V3; 3];
fn linear(f: &dyn Fn(V3) -> V3) -> Lin {
    let o = f([0.0; 3]);
    [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]].map(|e| V::sub(f(e), o))
}
fn by(m: &Lin, x: V3) -> V3 {
    [0, 1, 2].map(|i| m[0][i] * x[0] + m[1][i] * x[1] + m[2][i] * x[2])
}
fn tby(m: &Lin, x: V3) -> V3 {
    [0, 1, 2].map(|i| V::dot(m[i], x))
}
/// `leastError(form, rows, ids)`: the smallest change of the listed points (their mirror and circular images with them) that
/// brings their limit points nearest home.
pub fn least_error(form: &Form, rows: &[Option<Row>], ids_in: &[usize]) -> Option<LeastError> {
    let size = size_of(form);
    let circ = circular(form);
    let sym = form.sym.clone();
    let plain = sym.as_ref().filter(|s| !s.is_circ());
    let pl = plain.map(sym_plane);
    let pt = plain.map(|_| partners(form));
    let mut ids: Vec<usize> = ids_in.to_vec();
    if let (Some(pt), Some(pl), Some(s)) = (&pt, &pl, plain) {
        ids = ids
            .iter()
            .map(|&v| if pt[v] >= 0 && pt[v] != v as i64 && plane_dist(pl, form.verts[v]) * s.side() < 0.0 { pt[v] as usize } else { v })
            .collect();
    }
    if let Some(c) = &circ {
        let src = c.sources(&ids);
        ids = ids.iter().map(|&v| src[v]).collect();
    }
    {
        let mut s = HashSet::new();
        ids.retain(|v| s.insert(*v));
    }
    let mut moves: Vec<(usize, usize, Lin)> = Vec::new();
    for (k, &v) in ids.iter().enumerate() {
        let own = linear(&|p: V3| {
            if pt.as_ref().is_some_and(|q| q[v] == v as i64) {
                pl.as_ref().map(|pl| onto_plane(pl, p)).unwrap_or(p)
            } else if let Some(c) = &circ {
                c.settle(v, p)
            } else {
                p
            }
        });
        moves.push((k, v, own));
        if let (Some(pt), Some(s)) = (&pt, plain) {
            if pt[v] >= 0 && pt[v] != v as i64 {
                let m = linear(&|p| mirror_p(s, p));
                moves.push((k, pt[v] as usize, own.map(|c| by(&m, c))));
            }
        }
        if let Some(c) = &circ {
            let mut done: HashSet<usize> = HashSet::from([v]);
            for (i, g) in c.moves.iter().enumerate() {
                let w = c.perm[i][v];
                if w >= 0 && !done.contains(&(w as usize)) {
                    done.insert(w as usize);
                    let m = linear(&|p| g.point(p));
                    moves.push((k, w as usize, own.map(|cc| by(&m, cc))));
                }
            }
        }
    }
    let n = form.verts.len();
    let row = |v: usize| -> Option<&Row> { rows.get(v).and_then(|r| r.as_ref()) };
    let shift = |x: &[V3]| -> Vec<V3> {
        let mut d = vec![[0.0; 3]; n];
        for (k, v, m) in &moves {
            d[*v] = V::add(d[*v], by(m, x[*k]));
        }
        d
    };
    let jf = |x: &[V3]| -> Vec<V3> {
        let d = shift(x);
        ids.iter().map(|&v| row(v).map(|r| row_point(r, &d)).unwrap_or([f64::NAN; 3])).collect()
    };
    let jt = |y: &[V3]| -> Vec<V3> {
        let mut g = vec![[0.0; 3]; n];
        for (i, &v) in ids.iter().enumerate() {
            if let Some(r) = row(v) {
                for &(u, c) in r {
                    g[u] = V::add(g[u], V::mul(y[i], c));
                }
            }
        }
        let mut x = vec![[0.0; 3]; ids.len()];
        for (k, v, m) in &moves {
            x[*k] = V::add(x[*k], tby(m, g[*v]));
        }
        x
    };
    let dot = |a: &[V3], b: &[V3]| a.iter().enumerate().fold(0.0, |s, (i, p)| s + V::dot(*p, b[i]));
    let step = |a: &[V3], b: &[V3], k: f64| -> Vec<V3> { a.iter().enumerate().map(|(i, p)| V::add(*p, V::mul(b[i], k))).collect() };
    let mut res: Vec<V3> =
        ids.iter().map(|&v| V::sub(form.verts[v], row(v).map(|r| row_point(r, &form.verts)).unwrap_or([f64::NAN; 3]))).collect();
    let mut x: Vec<V3> = vec![[0.0; 3]; ids.len()];
    let mut s = jt(&res);
    let mut p = s.clone();
    let mut g = dot(&s, &s);
    let stop = g * 1e-24;
    let most = 3000usize.min(6 * ids.len() + 100);
    let mut it = 0;
    while it < most && g > stop && g > 0.0 {
        let q = jf(&p);
        let qq = dot(&q, &q);
        if !(qq > 0.0) {
            break;
        }
        let a = g / qq;
        x = step(&x, &p, a);
        res = step(&res, &q, -a);
        s = jt(&res);
        let g1 = dot(&s, &s);
        p = step(&s, &p, g1 / g);
        g = g1;
        it += 1;
    }
    let d = shift(&x);
    let mut f = form.cloned();
    let mut moved = 0;
    f.verts = f
        .verts
        .iter()
        .enumerate()
        .map(|(v, q)| {
            if V::len(d[v]) <= 1e-9 * size {
                return *q;
            }
            moved += 1;
            let out = V::add(*q, d[v]);
            match (&pt, &pl) {
                (Some(pt), Some(pl)) if pt[v] == v as i64 => onto_plane(pl, out),
                _ => out,
            }
        })
        .collect();
    if !f.verts.iter().all(|q| q.iter().all(|x| x.is_finite())) {
        return None;
    }
    let error = ids
        .iter()
        .fold(0.0, |a, &v| js::max(a, V::len(V::sub(form.verts[v], row(v).map(|r| row_point(r, &f.verts)).unwrap_or([f64::NAN; 3])))));
    let form_out = if moved > 0 { checked(f).ok()? } else { form.clone() };
    Some(LeastError { form: form_out, moved, error })
}

#[derive(Clone, Debug)]
pub struct Interpolated {
    pub form: Form,
    pub moved: usize,
    pub error: f64,
    pub exact: bool,
    pub rounds: usize,
}
/// `interpolate(form, { verts, tol, rounds })`: move cage points so that the smooth surface passes through where those
/// points are now.
pub fn interpolate(form: &Form, verts: Option<&[usize]>, tol: Option<f64>, rounds: f64) -> Interpolated {
    let size = size_of(form);
    let eps = tol.unwrap_or(1e-4 * size);
    let rows = limit_rows(form);
    let fixed = |v: usize| match rows.get(v).and_then(|r| r.as_ref()) {
        None => true,
        Some(r) => r.len() == 1 && r[0].0 == v,
    };
    let src: Vec<usize> = match verts {
        Some(v) => v.to_vec(),
        None => (0..form.verts.len()).collect(),
    };
    let ids: Vec<usize> = src.into_iter().filter(|&v| v < form.verts.len() && !fixed(v)).collect();
    if ids.is_empty() {
        return Interpolated { form: form.clone(), moved: 0, error: 0.0, exact: true, rounds: 0 };
    }
    let goal = form.verts.clone();
    let at = |now: &[V3], v: usize| rows.get(v).and_then(|r| r.as_ref()).map(|r| row_point(r, now)).unwrap_or([f64::NAN; 3]);
    let opts = PullOpts { verts: Some(ids.clone()), rounds, tol: Some(eps), stall: 25, ..PullOpts::default() };
    let mut proj = |_l: V3, _h: Option<f64>, v: usize| Hit { p: goal[v], n: None, tri: None };
    let r = pull_to(form, &mut proj, &opts, Some(&at));
    if r.worst <= eps {
        return Interpolated { form: r.form, moved: r.moved, error: r.worst, exact: true, rounds: r.rounds };
    }
    let best = least_error(form, &rows, &ids);
    match best {
        Some(b) if b.error < r.worst || b.moved > 0 => {
            Interpolated { exact: b.error <= eps, form: b.form, moved: b.moved, error: b.error, rounds: r.rounds }
        }
        _ => Interpolated { form: form.clone(), moved: 0, error: r.worst, exact: false, rounds: r.rounds },
    }
}

// ---------------------------------------------------------------- a cage from a closed outline (MW.1257)

fn cross2(a: [f64; 2], b: [f64; 2], c: [f64; 2]) -> f64 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}
fn angle_at(a: [f64; 2], b: [f64; 2], c: [f64; 2]) -> f64 {
    js::atan2(cross2(b, a, c).abs(), (a[0] - b[0]) * (c[0] - b[0]) + (a[1] - b[1]) * (c[1] - b[1]))
}
/// `sizeOfPts(pts)`.
pub fn size_of_pts(pts: &[V3]) -> f64 {
    pts.iter().fold(0.0, |m, p| js::max(m, V::len(V::sub(*p, pts[0]))))
}

/// `outlineCorners(pts3, deg)`: the corners of a closed polyline (indices).
pub fn outline_corners(pts3: &[V3], deg: f64) -> Vec<usize> {
    let n = pts3.len();
    let min = 1e-9 * 1.0f64.max(size_of_pts(pts3));
    let step = |i: usize, d: i64| -> V3 {
        for k in 1..n as i64 {
            let q = pts3[(((i as i64 + d * k) % n as i64 + n as i64) % n as i64) as usize];
            if V::len(V::sub(q, pts3[i])) > min {
                return q;
            }
        }
        pts3[i]
    };
    let mut out = Vec::new();
    for (i, p) in pts3.iter().enumerate() {
        if V::len(V::sub(*p, pts3[(i + n - 1) % n])) <= min {
            continue;
        }
        let u = V::sub(*p, step(i, -1));
        let v = V::sub(step(i, 1), *p);
        if js::atan2(V::len(V::cross(u, v)), V::dot(u, v)) > deg * core::f64::consts::PI / 180.0 {
            out.push(i);
        }
    }
    out
}

/// `chainLoops(lines, tol)`: join polylines end to end -> `(loops, open)`.
pub fn chain_loops(lines: &[Vec<V3>], tol: Option<f64>) -> (Vec<Vec<V3>>, bool) {
    let all: Vec<V3> = lines.iter().flatten().copied().collect();
    let eps = tol.unwrap_or(1e-6 * 1.0f64.max(if all.is_empty() { 1.0 } else { size_of_pts(&all) }));
    let same = |p: V3, q: V3| V::len(V::sub(p, q)) <= eps;
    let mut left: Vec<Vec<V3>> = lines.iter().filter(|l| l.len() >= 2).cloned().collect();
    let mut loops = Vec::new();
    let mut open = false;
    while !left.is_empty() {
        let mut lp = left.remove(0);
        while !same(lp[0], lp[lp.len() - 1]) {
            let end = lp[lp.len() - 1];
            let Some(i) = left.iter().position(|l| same(l[0], end) || same(l[l.len() - 1], end)) else { break };
            let mut l = left.remove(i);
            if !same(l[0], end) {
                l.reverse();
            }
            lp.extend_from_slice(&l[1..]);
        }
        if same(lp[0], lp[lp.len() - 1]) && lp.len() > 3 {
            lp.pop();
            loops.push(lp);
        } else {
            open = true;
        }
    }
    (loops, open)
}

/// `selfCrosses(P, eps)`: does the closed 2D polygon cross or touch itself?
fn self_crosses(p: &[[f64; 2]], eps: f64) -> bool {
    let n = p.len();
    let on = |a: [f64; 2], b: [f64; 2], q: [f64; 2]| {
        a[0].min(b[0]) - eps <= q[0] && q[0] <= a[0].max(b[0]) + eps && a[1].min(b[1]) - eps <= q[1] && q[1] <= a[1].max(b[1]) + eps
    };
    let side = |a: [f64; 2], b: [f64; 2], q: [f64; 2]| -> f64 {
        let c = cross2(a, b, q);
        let l = js::hypot2(b[0] - a[0], b[1] - a[1]);
        if c.abs() <= eps * l { 0.0 } else { js::sign(c) }
    };
    for i in 0..n {
        let (a, b, c) = (p[i], p[(i + 1) % n], p[(i + 2) % n]);
        if side(a, b, c) == 0.0 && (a[0] - b[0]) * (c[0] - b[0]) + (a[1] - b[1]) * (c[1] - b[1]) > 0.0 {
            return true;
        }
        for j in i + 2..n {
            if i == 0 && j == n - 1 {
                continue;
            }
            let (d, e) = (p[j], p[(j + 1) % n]);
            if a[0].max(b[0]) < d[0].min(e[0]) - eps
                || d[0].max(e[0]) < a[0].min(b[0]) - eps
                || a[1].max(b[1]) < d[1].min(e[1]) - eps
                || d[1].max(e[1]) < a[1].min(b[1]) - eps
            {
                continue;
            }
            let (s1, s2, s3, s4) = (side(a, b, d), side(a, b, e), side(d, e, a), side(d, e, b));
            if s1 * s2 < 0.0 && s3 * s4 < 0.0 {
                return true;
            }
            if (s1 == 0.0 && on(a, b, d)) || (s2 == 0.0 && on(a, b, e)) || (s3 == 0.0 && on(d, e, a)) || (s4 == 0.0 && on(d, e, b)) {
                return true;
            }
        }
    }
    false
}

/// `resample(P, corners, count)`: `count` points along the closed 2D polyline by arc length, the corner points kept exactly.
fn resample(p: &[[f64; 2]], corners: &[usize], count: usize) -> (Vec<[f64; 2]>, Vec<bool>) {
    let n = p.len();
    let stops: Vec<usize> = if corners.is_empty() { vec![0] } else { corners.to_vec() };
    struct Span {
        line: Vec<[f64; 2]>,
        at: Vec<f64>,
        len: f64,
        parts: usize,
    }
    let mut spans: Vec<Span> = Vec::new();
    for (k, &from) in stops.iter().enumerate() {
        let to = stops[(k + 1) % stops.len()];
        let mut line = vec![p[from]];
        let mut i = from;
        loop {
            i = (i + 1) % n;
            line.push(p[i]);
            if i == to {
                break;
            }
        }
        let mut len = 0.0;
        let at: Vec<f64> = line
            .iter()
            .enumerate()
            .map(|(q, pp)| {
                len += if q > 0 { js::hypot2(pp[0] - line[q - 1][0], pp[1] - line[q - 1][1]) } else { 0.0 };
                len
            })
            .collect();
        spans.push(Span { line, at, len, parts: 1 });
    }
    let mut left = count as i64 - spans.len() as i64;
    while left > 0 {
        let mut a = 0;
        for b in 1..spans.len() {
            if spans[b].len / spans[b].parts as f64 > spans[a].len / spans[a].parts as f64 * (1.0 + 1e-9) {
                a = b;
            }
        }
        spans[a].parts += 1;
        left -= 1;
    }
    let (mut pts, mut sharp) = (Vec::new(), Vec::new());
    for s in &spans {
        let mut q = 0usize;
        for k in 0..s.parts {
            let d = s.len * k as f64 / s.parts as f64;
            while q + 2 < s.at.len() && s.at[q + 1] < d {
                q += 1;
            }
            let u = if s.at[q + 1] > s.at[q] { (d - s.at[q]) / (s.at[q + 1] - s.at[q]) } else { 0.0 };
            pts.push(if k > 0 {
                [s.line[q][0] + (s.line[q + 1][0] - s.line[q][0]) * u, s.line[q][1] + (s.line[q + 1][1] - s.line[q][1]) * u]
            } else {
                s.line[0]
            });
            sharp.push(k == 0 && !corners.is_empty());
        }
    }
    (pts, sharp)
}

/// `faceShape(P, ids, flat)`: the worst angle from a right angle of a convex face with no angle flatter than `flat` degrees.
fn face_shape(p: &[[f64; 2]], ids: &[usize], flat: f64) -> Option<f64> {
    let mut worst = 0.0f64;
    let l = ids.len();
    for k in 0..l {
        let (a, b, c) = (p[ids[(k + l - 1) % l]], p[ids[k]], p[ids[(k + 1) % l]]);
        if cross2(a, b, c) <= 0.0 {
            return None;
        }
        let ang = angle_at(a, b, c);
        if ang > flat * core::f64::consts::PI / 180.0 {
            return None;
        }
        worst = worst.max((ang - core::f64::consts::PI / 2.0).abs());
    }
    Some(worst)
}

/// `fillPolygon(P, size)`: fill a simple counter-clockwise polygon with faces on its own points only.
fn fill_polygon(p: &[[f64; 2]], size: f64) -> R<Vec<Vec<usize>>> {
    let n = p.len();
    let eps = 1e-10 * size * size;
    let all: Vec<usize> = (0..n).collect();
    if n <= 8 && face_shape(p, &all, 165.0).is_some() {
        return Ok(vec![all]);
    }
    let mut join = vec![vec![false; n]; n];
    let inside = |q: [f64; 2]| -> bool {
        let mut c = false;
        let mut j = n - 1;
        for i in 0..n {
            if (p[i][1] > q[1]) != (p[j][1] > q[1]) && q[0] < (p[j][0] - p[i][0]) * (q[1] - p[i][1]) / (p[j][1] - p[i][1]) + p[i][0] {
                c = !c;
            }
            j = i;
        }
        c
    };
    for i in 0..n {
        for j in i + 1..n {
            if j == i + 1 || (i == 0 && j == n - 1) {
                join[i][j] = true;
                continue;
            }
            let (a, b) = (p[i], p[j]);
            let mut ok = inside([(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0]);
            let mut k = 0;
            while ok && k < n {
                let (c, d) = (p[k], p[(k + 1) % n]);
                if k != i && k != j && cross2(a, b, c).abs() <= eps && (c[0] - a[0]) * (c[0] - b[0]) + (c[1] - a[1]) * (c[1] - b[1]) <= 0.0
                {
                    ok = false;
                } else if cross2(a, b, c) * cross2(a, b, d) < 0.0 && cross2(c, d, a) * cross2(c, d, b) < 0.0 {
                    ok = false;
                }
                k += 1;
            }
            join[i][j] = ok;
        }
    }
    let mut best = vec![vec![0.0f64; n]; n];
    let mut how: Vec<Vec<Option<Vec<usize>>>> = vec![vec![None; n]; n];
    for span in 2..n {
        let (mut i, mut j) = (0usize, span);
        while j < n {
            best[i][j] = f64::INFINITY;
            if join[i][j] {
                for k in i + 1..j {
                    if !join[i][k] || !(best[i][k] < best[i][j]) {
                        continue;
                    }
                    let (a, b) = (p[i], p[k]);
                    if join[k][j] && cross2(a, b, p[j]) > eps {
                        let m = angle_at(p[j], a, b).min(angle_at(a, b, p[j])).min(angle_at(b, p[j], a));
                        let s = best[i][k] + best[k][j] + 100.0 + 1.0 - m / (core::f64::consts::PI / 3.0);
                        if s < best[i][j] {
                            best[i][j] = s;
                            how[i][j] = Some(vec![i, k, j]);
                        }
                    }
                    for l in k + 1..j {
                        if !join[k][l] || !join[l][j] || !(best[i][k] + best[k][l] + best[l][j] + 1.0 < best[i][j]) {
                            continue;
                        }
                        let Some(worst) = face_shape(p, &[i, k, l, j], 170.0) else { continue };
                        let s = best[i][k] + best[k][l] + best[l][j] + 1.0 + (worst / (core::f64::consts::PI / 2.0)).powi(2);
                        if s < best[i][j] {
                            best[i][j] = s;
                            how[i][j] = Some(vec![i, k, l, j]);
                        }
                    }
                }
            }
            i += 1;
            j += 1;
        }
    }
    let mut faces = Vec::new();
    let mut todo = vec![(0usize, n - 1)];
    while let Some((i, j)) = todo.pop() {
        if j < i + 2 {
            continue;
        }
        let Some(f) = how[i][j].clone() else { return fail("form.err.outline_cross", &[]) };
        for k in 0..f.len() - 1 {
            todo.push((f[k], f[k + 1]));
        }
        faces.push(f);
    }
    Ok(faces)
}

/// What `fromOutline` takes beside the points.
#[derive(Clone, Debug)]
pub struct OutlineOpts {
    pub height: f64,
    pub layers: f64,
    pub around: Option<f64>,
    pub closed: bool,
    pub sharp: bool,
    pub corners: Option<Vec<usize>>,
    pub normal: Option<V3>,
}
impl OutlineOpts {
    pub fn new(height: f64) -> OutlineOpts {
        OutlineOpts { height, layers: 1.0, around: None, closed: true, sharp: false, corners: None, normal: None }
    }
}
/// `fromOutline(pts3, opts)`: a cage standing on a closed outline.
pub fn from_outline(pts3: &[V3], o: &OutlineOpts) -> R<Form> {
    if pts3.len() < 3 || pts3.len() > MAX_VERTS || !pts3.iter().all(|p| p.iter().all(|x| x.is_finite())) {
        return fail("form.err.outline_few", &[]);
    }
    let size = 1e-9f64.max(size_of_pts(pts3));
    let is_corner: HashSet<usize> = o.corners.clone().unwrap_or_else(|| outline_corners(pts3, 10.0)).into_iter().collect();
    let mut pts: Vec<V3> = Vec::new();
    let mut keep: HashSet<usize> = HashSet::new();
    for (i, p) in pts3.iter().enumerate() {
        if pts.is_empty() || V::len(V::sub(*p, pts[pts.len() - 1])) > 1e-9 * size {
            pts.push(*p);
        }
        if is_corner.contains(&i) {
            keep.insert(pts.len() - 1);
        }
    }
    while pts.len() > 1 && V::len(V::sub(pts[0], pts[pts.len() - 1])) <= 1e-9 * size {
        if keep.remove(&(pts.len() - 1)) {
            keep.insert(0);
        }
        pts.pop();
    }
    if pts.len() < 3 {
        return fail("form.err.outline_few", &[]);
    }
    if !o.height.is_finite() || o.height.abs() < 1e-6 * 1.0f64.max(size) || o.height.abs() > 1e5 {
        return fail("form.err.outline_height", &[]);
    }
    let mid = avg(&pts);
    let nrm = V::norm(match o.normal {
        Some(n) => n,
        None => best_normal(&pts.iter().map(|p| V::sub(*p, mid)).collect::<Vec<_>>()),
    });
    if pts.iter().any(|p| V::dot(V::sub(*p, mid), nrm).abs() > 1e-5 * 1.0f64.max(size)) {
        return fail("form.err.outline_flat", &[]);
    }
    let frame = V::frame_for(nrm, mid);
    let mut flat: Vec<[f64; 2]> = pts.iter().map(|p| V::to_plane(&frame, *p)).collect();
    if self_crosses(&flat, 1e-9 * size) {
        return fail("form.err.outline_cross", &[]);
    }
    let mut kept: Vec<usize> = keep.into_iter().collect();
    kept.sort_unstable();
    let mut area = 0.0;
    for (i, a) in flat.iter().enumerate() {
        let b = flat[(i + 1) % flat.len()];
        area += a[0] * b[1] - a[1] * b[0];
    }
    if area.abs() <= 1e-9 * size * size {
        return fail("form.err.outline_cross", &[]);
    }
    if area < 0.0 {
        let n = flat.len();
        let mut nf = vec![flat[0]];
        nf.extend(flat[1..].iter().rev().copied());
        flat = nf;
        kept = kept.iter().map(|&i| (n - i) % n).collect();
        kept.sort_unstable();
    }
    if kept.len() > OUTLINE_MAX {
        return fail("form.err.outline_corners", &[("n", F::from(OUTLINE_MAX))]);
    }
    let want = match o.around {
        Some(a) if a.is_finite() && a > 0.0 => a,
        _ => 12.0f64.max(kept.len() as f64),
    };
    let mut count = js::round(want);
    count = 4.0f64.max(kept.len() as f64).max((OUTLINE_MAX as f64).min(count));
    let mut count = count as usize;
    count += count % 2;
    let lr = js::round(o.layers);
    let m = 1.0f64.max(64.0f64.min(if lr.is_nan() || lr == 0.0 { 1.0 } else { lr })) as usize;
    if count * (m + 1) > MAX_VERTS {
        return fail("form.file.max_verts", &[("n", F::from(MAX_VERTS))]);
    }
    let (rim_pts, rim_sharp) = resample(&flat, &kept, count);
    if self_crosses(&rim_pts, 1e-9 * size) {
        return fail("form.err.outline_coarse", &[]);
    }
    let start = if o.height < 0.0 { o.height } else { 0.0 };
    let mut verts = Vec::new();
    let mut faces: Vec<Vec<usize>> = Vec::new();
    let mut creases: Vec<(usize, usize, f64)> = Vec::new();
    for j in 0..=m {
        let up = V::mul(nrm, start + o.height.abs() * j as f64 / m as f64);
        for p in &rim_pts {
            verts.push(V::add(V::to_world(&frame, p[0], p[1]), up));
        }
    }
    let id = |i: usize, j: usize| j * count + (i % count);
    for j in 0..m {
        for i in 0..count {
            faces.push(vec![id(i, j), id(i + 1, j), id(i + 1, j + 1), id(i, j + 1)]);
        }
    }
    if o.closed {
        for f in fill_polygon(&rim_pts, size)? {
            faces.push(f.iter().rev().map(|&i| id(i, 0)).collect());
            faces.push(f.iter().map(|&i| id(i, m)).collect());
        }
    }
    if o.sharp {
        for i in 0..count {
            creases.push((id(i, 0), id(i + 1, 0), SHARP));
            creases.push((id(i, m), id(i + 1, m), SHARP));
            if rim_sharp[i] {
                for j in 0..m {
                    creases.push((id(i, j), id(i, j + 1), SHARP));
                }
            }
        }
    }
    checked(Form { verts, faces, creases: creases.iter().map(|&(a, b, w)| (a.min(b), a.max(b), w)).collect(), ..empty_form() })
}
