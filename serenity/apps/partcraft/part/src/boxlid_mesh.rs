//! boxlid-mesh.js (0.17.0) — the mesh kernel's Box and lid feature: the parts that stand alone. `rrect` (a rounded rectangle),
//! `ringSolid` (a closed ring swept round a rounded rectangle) and `faceRing` (the outline loops of one flat face, which Lip and
//! groove reads rims with too). `installBoxlidMesh` (the feature builders) stands on boxlid-cells.js, boxlid-closures.js,
//! boxlid-screw.js, boxlid-caps.js, boxlid-lids-mesh.js, boxlid-lids.js and boxlid.js, none of which is in the Rust tree.

use crate::faces::Mesh;
use crate::meshfaces::{FaceRec, Named};
use crate::vec::{self as v, V3};
use cc_manifold::Manifold;
use std::collections::HashMap;

fn area(p: &[[f64; 2]]) -> f64 {
    let mut s = 0.0;
    for i in 0..p.len() {
        let a = p[i];
        let b = p[(i + 1) % p.len()];
        s += a[0] * b[1] - b[0] * a[1];
    }
    s / 2.0
}
/// `ccw(p)`: the outline counter-clockwise.
pub fn ccw(p: &[[f64; 2]]) -> Vec<[f64; 2]> {
    if area(p) < 0.0 { p.iter().rev().copied().collect() } else { p.to_vec() }
}

/// A rounded rectangle centred on (cx, cy), corner radius r (0 = square), `n` facets per corner.
pub fn rrect(l: f64, w: f64, r: f64, n: f64, cx: f64, cy: f64) -> Vec<[f64; 2]> {
    let x = l / 2.0;
    let y = w / 2.0;
    if !(r > 1e-9) {
        return vec![[cx - x, cy - y], [cx + x, cy - y], [cx + x, cy + y], [cx - x, cy + y]];
    }
    let corners = [
        [x - r, y - r, 0.0],
        [-x + r, y - r, std::f64::consts::PI / 2.0],
        [-x + r, -y + r, std::f64::consts::PI],
        [x - r, -y + r, 1.5 * std::f64::consts::PI],
    ];
    let mut p = Vec::new();
    for [ox, oy, a0] in corners {
        let mut i = 0.0;
        while i <= n {
            let a = a0 + (std::f64::consts::PI / 2.0) * i / n;
            p.push([cx + ox + r * crate::js::cos(a), cy + oy + r * crate::js::sin(a)]);
            i += 1.0;
        }
    }
    p
}

/// A closed ring swept round a rounded rectangle L x W (corner radius r, `n` facets per corner). `profile` is a closed polygon of
/// [d, z]: d is the offset from the outline (+ outward), z the height. Every profile corner becomes one loop of the same count of
/// points. `Err` carries manifold's refusal of a mesh that is no solid (the JS throws).
pub fn ring_solid(l: f64, w: f64, r: f64, n: f64, profile: &[[f64; 2]]) -> Result<Manifold, String> {
    let loop_at = |d: f64| -> Vec<[f64; 2]> {
        if !(r > 1e-9) {
            return rrect(l + 2.0 * d, w + 2.0 * d, 0.0, n, 0.0, 0.0);
        }
        rrect(l + 2.0 * d, w + 2.0 * d, crate::js::max(r + d, 1e-4), n, 0.0, 0.0)
    };
    let loops: Vec<Vec<[f64; 2]>> = profile.iter().map(|p| loop_at(p[0])).collect();
    let k = profile.len();
    let m = loops.first().map_or(0, Vec::len);
    let mut pos = vec![0f32; k * m * 3];
    for (kk, lp) in loops.iter().enumerate() {
        for (i, q) in lp.iter().enumerate() {
            let at = (kk * m + i) * 3;
            if at + 2 < pos.len() {
                pos[at] = q[0] as f32;
                pos[at + 1] = q[1] as f32;
                pos[at + 2] = profile[kk][1] as f32;
            }
        }
    }
    let mut tri = vec![0u32; k * m * 6];
    let mut t0 = 0;
    for kk in 0..k {
        for i in 0..m {
            let a = kk * m + i;
            let b = kk * m + (i + 1) % m;
            let c = ((kk + 1) % k) * m + (i + 1) % m;
            let d = ((kk + 1) % k) * m + i;
            for (o, vv) in [a, b, c, a, c, d].iter().enumerate() {
                tri[t0 + o] = *vv as u32;
            }
            t0 += 6;
        }
    }
    let build =
        |tri: &[u32]| Manifold::from_mesh(&cc_manifold::Mesh::new(3, pos.clone(), tri.to_vec())).map_err(|s| s.as_str().to_string());
    let solid = build(&tri)?;
    if solid.volume() < 0.0 {
        let mut t2 = tri.clone();
        for i in (0..t2.len()).step_by(3) {
            t2.swap(i + 1, i + 2);
        }
        return build(&t2);
    }
    Ok(solid)
}

/// What `faceRing` answers: the outline loops (2D, in the face's own axes, biggest first), the normal, the axes X, Y
/// (X × Y = n) and the origin.
#[derive(Clone, Debug)]
pub struct FaceRing {
    pub loops: Vec<Vec<[f64; 2]>>,
    pub n: V3,
    pub x: V3,
    pub y: V3,
    pub o: V3,
}

/// `faceRing(B, fc)` with B's mesh as slices (`tri_face` = B.triFace): the outline loops of one flat face. A face the kernel
/// split into pieces (same name, same plane) is read as one. None when the face has no normal or origin.
pub fn face_ring_of(positions: &[f64], indices: &[u32], tri_face: &[i32], faces: &[FaceRec], fc: &FaceRec) -> Option<FaceRing> {
    let n = fc.n?;
    let fo = fc.o?;
    let x = v::norm(if n[0].abs() < 0.9 { v::cross(n, [1.0, 0.0, 0.0]) } else { v::cross(n, [0.0, 1.0, 0.0]) });
    let y = v::cross(n, x);
    let mut mine: Vec<i64> = Vec::new();
    for (i, q) in faces.iter().enumerate() {
        if q.name == fc.name && q.ty == "plane" {
            if let (Some(qn), Some(qo)) = (q.n, q.o) {
                if v::dot(qn, n) > 0.9999 && v::dot(v::sub(qo, fo), n).abs() < 1e-4 {
                    mine.push(i as i64);
                }
            }
        }
    }
    // an edge walked once each way is inside the face; what is left over is its outline (net count per direction)
    let mut net_ix: HashMap<(u32, u32), usize> = HashMap::new();
    let mut net: Vec<((u32, u32), i64)> = Vec::new();
    for ti in 0..indices.len() / 3 {
        let tf = tri_face.get(ti).copied().map(i64::from);
        if !tf.is_some_and(|f| mine.contains(&f)) {
            continue;
        }
        for k in 0..3 {
            let u = indices[ti * 3 + k];
            let vv = indices[ti * 3 + (k + 1) % 3];
            let key = if u < vv { (u, vv) } else { (vv, u) };
            let d = if u < vv { 1 } else { -1 };
            match net_ix.get(&key) {
                Some(&at) => net[at].1 += d,
                None => {
                    net_ix.insert(key, net.len());
                    net.push((key, d));
                }
            }
        }
    }
    // every edge is kept, and a walk that comes back to a point closes a loop
    let mut next_ix: HashMap<u32, usize> = HashMap::new();
    let mut next: Vec<(u32, Vec<u32>)> = Vec::new();
    for ((p, q), c) in &net {
        if *c == 0 {
            continue;
        }
        let (u, vv) = if *c > 0 { (*p, *q) } else { (*q, *p) };
        match next_ix.get(&u) {
            Some(&at) => next[at].1.push(vv),
            None => {
                next_ix.insert(u, next.len());
                next.push((u, vec![vv]));
            }
        }
    }
    let pt = |i: u32| -> V3 {
        let b = i as usize * 3;
        [
            positions.get(b).copied().unwrap_or(f64::NAN),
            positions.get(b + 1).copied().unwrap_or(f64::NAN),
            positions.get(b + 2).copied().unwrap_or(f64::NAN),
        ]
    };
    let flat = |i: u32| -> [f64; 2] {
        let w = v::sub(pt(i), fo);
        [v::dot(w, x), v::dot(w, y)]
    };
    let mut loops: Vec<Vec<[f64; 2]>> = Vec::new();
    let starts: Vec<u32> = next.iter().map(|(k, _)| *k).collect();
    for st in starts {
        let mut path: Vec<u32> = vec![st];
        let mut seen: HashMap<u32, usize> = HashMap::new();
        seen.insert(st, 0);
        let mut cur = st;
        while let Some(&at) = next_ix.get(&cur) {
            let Some(vv) = next[at].1.pop() else { break };
            cur = vv;
            if let Some(&s) = seen.get(&cur) {
                let cycle: Vec<u32> = path.split_off(s + 1);
                for q in &cycle {
                    seen.remove(q);
                }
                if cycle.len() >= 2 {
                    let mut pts = vec![cur];
                    pts.extend(cycle);
                    loops.push(pts.into_iter().map(flat).collect());
                }
            } else {
                seen.insert(cur, path.len());
                path.push(cur);
            }
        }
    }
    // slivers with no area (zero-width triangles a shell can leave in a rim) are not openings
    let big = loops.iter().fold(0.0_f64, |m, l| crate::js::max(m, area(l).abs()));
    let mut real: Vec<Vec<[f64; 2]>> = loops.into_iter().filter(|l| area(l).abs() > 1e-6 * big).collect();
    real.sort_by(|a, b| (area(b).abs() - area(a).abs()).partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal));
    Some(FaceRing { loops: real, n, x, y, o: fo })
}

/// `faceRing(B, fc)` on the kernel's body faces (`kernel::body_faces`); `fc` is an index into `B.faces`.
pub fn face_ring(mesh: &Mesh, named: &Named, fc: usize) -> Option<FaceRing> {
    face_ring_of(&mesh.positions, &mesh.indices, &named.tri_face, &named.faces, named.faces.get(fc)?)
}
