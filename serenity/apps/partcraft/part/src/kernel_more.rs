//! kernel.js (0.17.0) — helpers of the mesh kernel that stand alone (no feature `ctx`): `thickPatch` (one closed solid from a
//! patch of triangles at two positions), `sweptAlong` (a solid swept along a direction) and `importFaceBody` (the body of every
//! face of an imported mesh, by the bounding boxes of its solids).

use crate::js;
use crate::vec::{self as v, V3};
use cc_manifold::{Manifold, Mesh};
use serde_json::Value;
use std::collections::HashMap;

/// `thickPatch(M, tris, outer, inner)`: one closed solid from a patch of triangles (vertex index triples) and two positions for each
/// of its vertices: the patch at `outer`, the same patch turned over at `inner`, and a wall along the patch's border. None when the
/// patch does not make a solid.
pub fn thick_patch(tris: &[[u32; 3]], outer: &dyn Fn(u32) -> V3, inner: &dyn Fn(u32) -> V3) -> Option<Manifold> {
    let mut local: HashMap<u32, u32> = HashMap::new();
    let mut pos: Vec<u32> = Vec::new();
    let mut dir: std::collections::HashSet<(u32, u32)> = std::collections::HashSet::new();
    let mut at = |i: u32, local: &mut HashMap<u32, u32>| -> u32 {
        if let Some(&k) = local.get(&i) {
            return k;
        }
        let k = local.len() as u32;
        local.insert(i, k);
        pos.push(i);
        k
    };
    let mut tv: Vec<u32> = Vec::new();
    for &[a, b, c] in tris {
        let x = at(a, &mut local);
        let y = at(b, &mut local);
        let z = at(c, &mut local);
        tv.extend_from_slice(&[x, y, z]);
        dir.insert((x, y));
        dir.insert((y, z));
        dir.insert((z, x));
    }
    let n = pos.len() as u32;
    let nt = tv.len();
    for k in (0..nt).step_by(3) {
        tv.extend_from_slice(&[tv[k + 2] + n, tv[k + 1] + n, tv[k] + n]);
    }
    for k in (0..nt).step_by(3) {
        for q in 0..3 {
            let x = tv[k + q];
            let y = tv[k + (q + 1) % 3];
            if !dir.contains(&(y, x)) {
                tv.extend_from_slice(&[y, x, x + n, y, x + n, y + n]);
            }
        }
    }
    let mut vp = vec![0f32; n as usize * 6];
    for (k, &i) in pos.iter().enumerate() {
        let o = outer(i);
        let u = inner(i);
        for c in 0..3 {
            vp[k * 3 + c] = o[c] as f32;
            vp[(n as usize + k) * 3 + c] = u[c] as f32;
        }
    }
    let m = Manifold::from_mesh(&Mesh::new(3, vp, tv)).ok()?;
    if m.is_empty() || !(m.volume() > 0.0) {
        return None;
    }
    Some(m)
}

/// `sweptAlong(ctx, solid, n, len)`: a solid swept along `n` by `len`: itself plus, for each part of its skin that faces along `n`,
/// that part pushed out by `len`. The flat parts go as one prism each.
pub fn swept_along(solid: &Manifold, n: V3, len: f64) -> Manifold {
    let g = solid.get_mesh();
    let np = g.num_prop as usize;
    let ix = &g.tri_verts;
    let nt = ix.len() / 3;
    let pt = |i: u32| -> V3 {
        let b = i as usize * np;
        [f64::from(g.vert_properties[b]), f64::from(g.vert_properties[b + 1]), f64::from(g.vert_properties[b + 2])]
    };
    let mut tri_n: Vec<Option<V3>> = vec![None; nt];
    let mut par: Vec<usize> = (0..nt).collect();
    fn find(par: &mut [usize], mut x: usize) -> usize {
        while par[x] != x {
            let pp = par[par[x]];
            par[x] = pp;
            x = pp;
        }
        x
    }
    for t in 0..nt {
        let a = pt(ix[t * 3]);
        let c = v::cross(v::sub(pt(ix[t * 3 + 1]), a), v::sub(pt(ix[t * 3 + 2]), a));
        let l = v::len(c);
        tri_n[t] = if l > 0.0 && v::dot(c, n) > 1e-9 * l { Some(v::mul(c, 1.0 / l)) } else { None };
    }
    // the half-edge map keeps the first position of a key and the last value written (a JS Map)
    let mut half_ix: HashMap<(u32, u32), usize> = HashMap::new();
    let mut half: Vec<((u32, u32), usize)> = Vec::new();
    for t in 0..nt {
        if tri_n[t].is_some() {
            for k in 0..3 {
                let key = (ix[t * 3 + k], ix[t * 3 + (k + 1) % 3]);
                match half_ix.get(&key) {
                    Some(&at) => half[at].1 = t,
                    None => {
                        half_ix.insert(key, half.len());
                        half.push((key, t));
                    }
                }
            }
        }
    }
    for &((a, b), t) in &half {
        if let Some(&oi) = half_ix.get(&(b, a)) {
            let o = half[oi].1;
            if let (Some(tn), Some(on)) = (tri_n[t], tri_n[o]) {
                if v::dot(tn, on) > 1.0 - 1e-10 {
                    let ft = find(&mut par, t);
                    let fo = find(&mut par, o);
                    par[ft] = fo;
                }
            }
        }
    }
    let mut groups: Vec<Vec<usize>> = Vec::new();
    let mut gix: HashMap<usize, usize> = HashMap::new();
    for t in 0..nt {
        if tri_n[t].is_some() {
            let r = find(&mut par, t);
            let at = *gix.entry(r).or_insert_with(|| {
                groups.push(Vec::new());
                groups.len() - 1
            });
            groups[at].push(t);
        }
    }
    let back = v::mul(n, -1e-4 * len);
    let fwd = v::mul(n, len);
    let mut pieces: Vec<Manifold> = Vec::new();
    for list in &groups {
        let tris: Vec<[u32; 3]> = list.iter().map(|&t| [ix[t * 3], ix[t * 3 + 1], ix[t * 3 + 2]]).collect();
        let o = |i: u32| v::add(pt(i), fwd);
        let u = |i: u32| v::add(pt(i), back);
        match thick_patch(&tris, &o, &u) {
            Some(m) => pieces.push(m),
            None => {
                for &t in list {
                    let mut pts: Vec<[f64; 3]> = Vec::new();
                    for k in 0..3 {
                        let p = pt(ix[t * 3 + k]);
                        pts.push(v::add(p, back));
                        pts.push(v::add(p, fwd));
                    }
                    pieces.push(Manifold::hull_points(&pts));
                }
            }
        }
    }
    if pieces.is_empty() {
        return solid.clone();
    }
    let all = Manifold::union(&pieces);
    Manifold::union(&[solid.clone(), all])
}

/// One solid of an imported mesh: its id and the box of its vertices (`s.box`; none = the solid has none).
#[derive(Clone, Debug)]
pub struct BoxSolid {
    pub id: Value,
    pub bbox: Option<[f64; 6]>,
}
/// `importFaceBody(mesh, nFaces, solids)`: the body (solid id) of every face of an imported mesh, by the bounding boxes of its
/// connected pieces; None when a piece matches no solid or a solid has no box.
pub fn import_face_body(
    positions: &[f64],
    indices: &[u32],
    tri_face: Option<&[i32]>,
    n_faces: f64,
    solids: &[BoxSolid],
) -> Option<Vec<Value>> {
    let t = tri_face?;
    if n_faces == 0.0 || n_faces.is_nan() || !solids.iter().all(|s| s.bbox.is_some()) {
        return None;
    }
    let nv = positions.len() / 3;
    let mut ids: HashMap<String, usize> = HashMap::new();
    let mut of = vec![0usize; nv];
    let mut up: Vec<usize> = Vec::new();
    for vtx in 0..nv {
        let r = |k: usize| js::num_str(js::round(positions[vtx * 3 + k] * 1e4));
        let key = format!("{},{},{}", r(0), r(1), r(2));
        let n = *ids.entry(key).or_insert_with(|| {
            let n = up.len();
            up.push(n);
            n
        });
        of[vtx] = n;
    }
    fn find(up: &mut [usize], mut x: usize) -> usize {
        while up[x] != x {
            let pp = up[up[x]];
            up[x] = pp;
            x = pp;
        }
        x
    }
    for tt in (0..indices.len()).step_by(3) {
        for k in 1..3 {
            let a = of.get(indices[tt] as usize).copied()?;
            let b = of.get(*indices.get(tt + k)? as usize).copied()?;
            let fa = find(&mut up, a);
            let fb = find(&mut up, b);
            up[fa] = fb;
        }
    }
    let mut boxes: Vec<(usize, [f64; 6])> = Vec::new();
    let mut bix: HashMap<usize, usize> = HashMap::new();
    for i in 0..indices.len() {
        let r = find(&mut up, of[indices[i] as usize]);
        let at = *bix.entry(r).or_insert_with(|| {
            boxes.push((r, [f64::INFINITY, f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY]));
            boxes.len() - 1
        });
        for c in 0..3 {
            let val = positions[indices[i] as usize * 3 + c];
            if val < boxes[at].1[c] {
                boxes[at].1[c] = val;
            }
            if val > boxes[at].1[c + 3] {
                boxes[at].1[c + 3] = val;
            }
        }
    }
    let mut owner: HashMap<usize, Value> = HashMap::new();
    for (r, b) in &boxes {
        let mx = b.iter().fold(f64::NEG_INFINITY, |m, x| js::max(m, x.abs()));
        let tol = 1e-3 + 1e-6 * mx;
        let hit = solids.iter().find(|s| s.bbox.is_some_and(|sb| sb.iter().zip(b.iter()).all(|(a, c)| (a - c).abs() <= tol)))?;
        owner.insert(*r, hit.id.clone());
    }
    let mut out: Vec<Value> = vec![Value::Null; n_faces as usize];
    for (ti, &f) in t.iter().enumerate() {
        if f >= 0 {
            let a = of.get(*indices.get(ti * 3)? as usize).copied()?;
            let r = find(&mut up, a);
            if f as usize >= out.len() {
                out.resize(f as usize + 1, Value::Null);
            }
            out[f as usize] = owner.get(&r).cloned().unwrap_or(Value::Null);
        }
    }
    Some(out)
}

use crate::i18n::{F, t};
use crate::meshfaces::FaceRec;
use crate::vec::Frame;
use cc_manifold::{CrossSection, FillRule};

/// `shellWallCheck(walls, B, open, hollow, th, ctx)`: a shell wall thinner than asked beside a flat face of the body fails in words.
/// `walls`: (index into `faces`, the wall's own thickness) pairs; `open`: indices of the faces left open; `hollow`: the cavity.
pub fn shell_wall_check(
    walls: &[(usize, f64)],
    faces: &[FaceRec],
    positions: &[f64],
    indices: &[u32],
    tri_face: &[i32],
    open: &[usize],
    hollow: &Manifold,
    th: f64,
) -> Result<(), String> {
    let hair = 1e-3 * th + 1e-6;
    for (gi, fc) in faces.iter().enumerate() {
        let Some(name) = fc.name.as_deref().filter(|n| !n.is_empty()) else { continue };
        if fc.ty != "plane" || open.contains(&gi) {
            continue;
        }
        let own = walls.iter().find(|w| w.0 == gi);
        let tg = own.map_or(th, |w| w.1) - hair;
        if !(tg > 0.0) {
            continue;
        }
        let (Some(n), Some(fo)) = (fc.n, fc.o) else { continue };
        let x = v::norm(v::cross(n, if n[0].abs() < 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] }));
        let y = v::cross(n, x);
        let mut polys: Vec<Vec<[f64; 2]>> = Vec::new();
        for ti in 0..indices.len() / 3 {
            if tri_face.get(ti).copied().map(i64::from) != Some(gi as i64) {
                continue;
            }
            let q: Vec<[f64; 2]> = (0..3)
                .map(|j| {
                    let b = indices[ti * 3 + j] as usize * 3;
                    let p = v::sub([positions[b], positions[b + 1], positions[b + 2]], fo);
                    [v::dot(p, x), v::dot(p, y)]
                })
                .collect();
            let area = (q[1][0] - q[0][0]) * (q[2][1] - q[0][1]) - (q[2][0] - q[0][0]) * (q[1][1] - q[0][1]);
            if area.abs() < 1e-12 {
                continue;
            }
            polys.push(if area > 0.0 { q } else { vec![q[0], q[2], q[1]] });
        }
        if polys.is_empty() {
            continue;
        }
        let cs = CrossSection::new(&polys, FillRule::Positive);
        let prism =
            crate::kernel::cs_extrude(&cs, tg, 0, 0.0, [1.0, 1.0]).transform_mat4(&v::basis_matrix(x, y, n, v::sub(fo, v::mul(n, tg))));
        let hit = hollow.intersect(&prism);
        if hit.volume() > 1e-4 + 1e-6 * prism.volume() {
            return Err(t("kernel.mesh.shell_wall_thins", &[("face", F::S(name.to_string()))]));
        }
    }
    Ok(())
}

pub const INSERT_WALL_MIN: f64 = 1.2;
pub const INSERT_WALL_PER_D: f64 = 0.5;
pub const INSERT_FLOOR_MIN: f64 = 1.2;
pub const INSERT_FLOOR_PER_D: f64 = 0.3;

/// `insertCheck(f, ctx, frame, sign, pts, hd, depth, disk)`: the wall around, and the floor under, a threaded-insert hole, measured
/// in the body: the warnings in words when either is short. `disk(r, x, y)` is the circle of radius r at (x, y).
pub fn insert_check(
    body: Option<&Manifold>,
    frame: &Frame,
    sign: f64,
    pts: &[[f64; 2]],
    hd: f64,
    depth: f64,
    disk: &dyn Fn(f64, f64, f64) -> CrossSection,
) -> Vec<String> {
    let Some(body) = body.filter(|b| !b.is_empty()) else { return Vec::new() };
    let m = v::frame_matrix(frame);
    let r = hd / 2.0;
    let z0 = if sign < 0.0 { -depth } else { 0.0 };
    let need_wall = js::max(INSERT_WALL_MIN, INSERT_WALL_PER_D * hd);
    let need_floor = js::max(INSERT_FLOOR_MIN, INSERT_FLOOR_PER_D * hd);
    let ext = |cs: &CrossSection, h: f64| crate::kernel::cs_extrude(cs, h, 0, 0.0, [1.0, 1.0]);
    let full = |shape: &Manifold| {
        let vol = shape.volume();
        vol > 0.0 && body.intersect(shape).volume() >= vol * 0.9995
    };
    let reach = |need: f64, make: &dyn Fn(f64) -> Manifold| -> f64 {
        if full(&make(need)) {
            return need;
        }
        let (mut lo, mut hi) = (0.0, need);
        for _ in 0..12 {
            let mid = (lo + hi) / 2.0;
            if full(&make(mid)) {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        lo
    };
    let mut wall = f64::INFINITY;
    let mut floor = f64::INFINITY;
    for p in pts {
        let (px, py) = (p[0], p[1]);
        let ring = |w: f64| -> Manifold {
            let outer = ext(&disk(r + js::max(w, 1e-4), px, py), depth).translate([0.0, 0.0, z0]);
            let inner = ext(&disk(r, px, py), depth).translate([0.0, 0.0, z0]);
            outer.subtract(&inner).transform_mat4(&m)
        };
        let col = |h: f64| -> Manifold {
            let hh = js::max(h, 1e-4);
            ext(&disk(r, px, py), hh).translate([0.0, 0.0, if sign < 0.0 { -depth - hh } else { depth }]).transform_mat4(&m)
        };
        wall = js::min(wall, reach(need_wall, &ring));
        floor = js::min(floor, reach(need_floor, &col));
    }
    let num = |x: f64| js::fixed_num(x, 2);
    let mut out = Vec::new();
    if wall < need_wall - 0.05 {
        out.push(t(
            "app.hole.insert_wall",
            &[("wall", F::N(num(wall))), ("need", F::N(num(need_wall))), ("short", F::N(num(need_wall - wall)))],
        ));
    }
    if floor < need_floor - 0.05 {
        out.push(t(
            "app.hole.insert_floor",
            &[("floor", F::N(num(floor))), ("need", F::N(num(need_floor))), ("short", F::N(num(need_floor - floor)))],
        ));
    }
    out
}
