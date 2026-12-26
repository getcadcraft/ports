//! anim/weights.js — how much each bone moves each vertex (0.7 AN.2): one vertex layer `weight.<bone id>` per bone on the
//! mesh (0…1). Automatic weights ('heat': each bone heats the vertices nearest to it and the heat spreads over the mesh's
//! edges, after Baran and Popović 2007, without their visibility test; 'envelope': 1 / distance⁴ between the nearest
//! bones), the weight brush's dab, and the glTF-style packed `joints` / `weights` layers read in.
//!
//! Weights are `f32` in the JS (`Float32Array`); results here are `f64` values that are exactly the `f32` ones.
//! Spec gap: the JS caches the vertex graph for the brush per mesh version; the graph is built once per dab here.

use crate::anim_rig::Rig;
use crate::anim_shapes::f32r;
use crate::jsmath::JsMath;
use crate::mesh_ws::{AttrType, Domain, Mesh};

pub fn layer(id: &str) -> String {
    format!("weight.{id}")
}

/// The mesh's vertex graph (CSR): `start`, `nbr`, `wt` (1 / length²) and `deg` (the sum of `wt`).
pub struct Graph {
    pub start: Vec<usize>,
    pub nbr: Vec<usize>,
    pub wt: Vec<f64>,
    pub deg: Vec<f64>,
}

pub fn graph(mesh: &Mesh) -> Graph {
    let n = mesh.nv;
    let mut cnt = vec![0usize; n + 1];
    let mut seen = std::collections::HashSet::new();
    let mut edges: Vec<(usize, usize)> = Vec::new();
    for h in 0..mesh.nh {
        let hi = h as i32;
        if mesh.he_dead(hi) {
            continue;
        }
        let a = mesh.half_edge_vertex(hi);
        let b = mesh.half_edge_next_v(hi);
        if a == b || a < 0 || b < 0 || mesh.vert_dead(a) || mesh.vert_dead(b) {
            continue;
        }
        let (a, b) = (a as usize, b as usize);
        let k = if a < b { a * n + b } else { b * n + a };
        if !seen.insert(k) {
            continue;
        }
        edges.push((a, b));
        cnt[a + 1] += 1;
        cnt[b + 1] += 1;
    }
    for i in 0..n {
        cnt[i + 1] += cnt[i];
    }
    let mut nbr = vec![0usize; cnt[n]];
    let mut wt = vec![0f64; cnt[n]];
    let mut fill: Vec<usize> = cnt[..n].to_vec();
    let mut deg = vec![0f64; n];
    for (a, b) in edges {
        let (pa, pb) = (mesh.pos(a as i32), mesh.pos(b as i32));
        let (dx, dy, dz) = (pa[0] - pb[0], pa[1] - pb[1], pa[2] - pb[2]);
        let w = 1.0 / (dx * dx + dy * dy + dz * dz).max(1e-12);
        nbr[fill[a]] = b;
        wt[fill[a]] = w;
        fill[a] += 1;
        nbr[fill[b]] = a;
        wt[fill[b]] = w;
        fill[b] += 1;
        deg[a] += w;
        deg[b] += w;
    }
    Graph { start: cnt, nbr, wt, deg }
}

pub fn seg_dist(p: [f64; 3], a: [f64; 3], b: [f64; 3]) -> f64 {
    let (abx, aby, abz) = (b[0] - a[0], b[1] - a[1], b[2] - a[2]);
    let l = abx * abx + aby * aby + abz * abz;
    let mut k = if l > 0.0 { ((p[0] - a[0]) * abx + (p[1] - a[1]) * aby + (p[2] - a[2]) * abz) / l } else { 0.0 };
    k = if k < 0.0 {
        0.0
    } else if k > 1.0 {
        1.0
    } else {
        k
    };
    let (x, y, z) = (a[0] + abx * k - p[0], a[1] + aby * k - p[1], a[2] + abz * k - p[2]);
    (x * x + y * y + z * z).sqrt()
}

/// Weights per bone id, in the rig's bone order (values are exactly `f32`s).
pub type WeightMap = Vec<(String, Vec<f64>)>;

fn dead(mesh: &Mesh, v: usize) -> bool {
    mesh.vert_dead(v as i32)
}

/// `autoWeights(mesh, rig, {mode, iterations})`: `mode` "heat" (default in the JS) or "envelope", `iterations` 200 by default.
pub fn auto_weights(mesh: &Mesh, rig: &Rig, mode: &str, iterations: usize) -> WeightMap {
    let n = mesh.nv;
    let bones: Vec<&crate::anim_rig::Bone> = rig.bones.iter().filter(|b| b.deform).collect();
    let nb = bones.len();
    let mut out: WeightMap = Vec::new();
    for b in &rig.bones {
        match out.iter_mut().find(|(k, _)| *k == b.id) {
            Some(e) => e.1 = vec![0.0; n],
            None => out.push((b.id.clone(), vec![0.0; n])),
        }
    }
    if nb == 0 || n == 0 {
        return out;
    }
    let mut d = vec![0f64; n * nb];
    let mut near = vec![0f64; n];
    for v in 0..n {
        if dead(mesh, v) {
            continue;
        }
        let pt = mesh.pos(v as i32);
        let mut m = f64::INFINITY;
        for b in 0..nb {
            let x = seg_dist(pt, bones[b].head, bones[b].tail);
            d[v * nb + b] = x;
            if x < m {
                m = x;
            }
        }
        near[v] = m;
    }
    let mut w: Vec<Vec<f64>> = vec![vec![0f64; n]; nb];
    if mode == "envelope" {
        for v in 0..n {
            if dead(mesh, v) {
                continue;
            }
            let mut s = 0.0;
            for b in 0..nb {
                let dd = d[v * nb + b];
                if dd <= near[v] * 2.0 + 1e-9 {
                    let x = 1.0 / dd.max(1e-6).jpow(4.0);
                    w[b][v] = x;
                    s += x;
                }
            }
            if s > 0.0 {
                for b in 0..nb {
                    w[b][v] /= s;
                }
            }
        }
    } else {
        let g = graph(mesh);
        let h: Vec<f64> = (0..n).map(|v| if dead(mesh, v) { 0.0 } else { 1.0 / (near[v] * near[v]).max(1e-12) }).collect();
        for b in 0..nb {
            let mut p = vec![0f64; n];
            for v in 0..n {
                if !dead(mesh, v) && d[v * nb + b] <= near[v] * 1.0001 + 1e-12 {
                    p[v] = 1.0;
                    w[b][v] = 1.0;
                }
            }
            for _ in 0..iterations {
                let mut change = 0.0f64;
                for v in 0..n {
                    if dead(mesh, v) {
                        continue;
                    }
                    let mut s = h[v] * p[v];
                    for e in g.start[v]..g.start[v + 1] {
                        s += g.wt[e] * w[b][g.nbr[e]];
                    }
                    let x = s / (g.deg[v] + h[v]);
                    change = crate::js::max(change, (x - w[b][v]).abs());
                    w[b][v] = x;
                }
                if change < 1e-5 {
                    break;
                }
            }
        }
        for v in 0..n {
            let mut s = 0.0;
            for b in 0..nb {
                s += w[b][v];
            }
            if s > 0.0 {
                for b in 0..nb {
                    w[b][v] /= s;
                }
            }
        }
    }
    for v in 0..n {
        let mut s = 0.0;
        for b in 0..nb {
            if w[b][v] < 0.01 {
                w[b][v] = 0.0;
            }
            s += w[b][v];
        }
        if s > 0.0 {
            for b in 0..nb {
                w[b][v] /= s;
            }
        }
    }
    for (i, b) in bones.iter().enumerate() {
        if let Some(e) = out.iter_mut().find(|(k, _)| *k == b.id) {
            e.1 = w[i].iter().map(|x| f32r(*x)).collect();
        }
    }
    out
}

/// The layers (made when missing).
pub fn write_weights(mesh: &mut Mesh, rig: &Rig, map: &WeightMap) -> Result<(), &'static str> {
    for b in &rig.bones {
        let Some((_, w)) = map.iter().find(|(k, _)| *k == b.id) else { continue };
        let name = layer(&b.id);
        if !mesh.has_attr(&name) {
            mesh.add_attr(&name, Domain::Vertex, 1, AttrType::F32, 0.0)?;
        }
        for v in 0..mesh.nv {
            if !dead(mesh, v) {
                let x = w.get(v).copied().unwrap_or(0.0);
                mesh.set_attr(&name, v as i32, &[f32r(if x.is_nan() { 0.0 } else { x })])?;
            }
        }
    }
    Ok(())
}

#[derive(Clone, Debug)]
pub struct Dab {
    pub p: [f64; 3],
    pub r: f64,
    pub strength: f64,
    /// "add" | "subtract" | "smooth" | "set"
    pub mode: String,
    pub value: f64,
    pub normalise: bool,
}
impl Dab {
    pub fn new(p: [f64; 3], r: f64) -> Dab {
        Dab { p, r, strength: 0.5, mode: "add".into(), value: 1.0, normalise: true }
    }
}

/// One dab of the weight brush on bone `bone` (its layer made when missing) → how many vertices changed.
pub fn paint_dab(mesh: &mut Mesh, bone: &str, o: &Dab, rig: Option<&Rig>) -> Result<usize, &'static str> {
    let name = layer(bone);
    if !mesh.has_attr(&name) {
        mesh.add_attr(&name, Domain::Vertex, 1, AttrType::F32, 0.0)?;
    }
    let r2 = o.r * o.r;
    let others: Vec<String> = match (o.normalise, rig) {
        (true, Some(rig)) => {
            rig.bones.iter().filter(|b| b.id != bone && b.deform && mesh.has_attr(&layer(&b.id))).map(|b| layer(&b.id)).collect()
        }
        _ => Vec::new(),
    };
    let mut g: Option<Graph> = None;
    let mut n = 0usize;
    let at = |m: &Mesh, nm: &str, v: usize| m.attr_array(nm).and_then(|a| a.get(v).copied()).unwrap_or(0.0);
    for v in 0..mesh.nv {
        if dead(mesh, v) {
            continue;
        }
        let p = mesh.pos(v as i32);
        let (dx, dy, dz) = (p[0] - o.p[0], p[1] - o.p[1], p[2] - o.p[2]);
        let d2 = dx * dx + dy * dy + dz * dz;
        if d2 > r2 {
            continue;
        }
        let f = (1.0 - d2 / r2).jpow(2.0) * o.strength;
        let w0 = at(mesh, &name, v);
        let mut w = w0;
        match o.mode.as_str() {
            "add" => w = w0 + f * (1.0 - w0),
            "subtract" => w = w0 - f * w0,
            "set" => w = w0 + f * (o.value - w0),
            "smooth" => {
                if g.is_none() {
                    g = Some(graph(mesh));
                }
                if let Some(gr) = &g {
                    let (mut s, mut k) = (0.0, 0.0);
                    for e in gr.start[v]..gr.start[v + 1] {
                        s += at(mesh, &name, gr.nbr[e]);
                        k += 1.0;
                    }
                    if k != 0.0 {
                        w = w0 + f * (s / k - w0);
                    }
                }
            }
            _ => {}
        }
        w = crate::js::min(1.0, crate::js::max(0.0, w));
        if w == w0 {
            continue;
        }
        mesh.set_attr(&name, v as i32, &[f32r(w)])?;
        n += 1;
        if !others.is_empty() {
            let mut so = 0.0;
            for oth in &others {
                so += at(mesh, oth, v);
            }
            if so > 1e-9 {
                let k = (1.0 - w).max(0.0) / so;
                for oth in &others {
                    let x = at(mesh, oth, v) * k;
                    mesh.set_attr(oth, v as i32, &[f32r(x)])?;
                }
            }
        }
    }
    Ok(n)
}

/// glTF-style packed layers (`joints` i32 × k, `weights` f32 × k) → one `weight.<bone>` layer per rig bone (joint n = bone n).
pub fn from_joints(mesh: &mut Mesh, rig: &Rig) -> Result<bool, &'static str> {
    let (Some(j), Some(wt)) = (mesh.attr_array("joints").map(|a| a.to_vec()), mesh.attr_array("weights").map(|a| a.to_vec())) else {
        return Ok(false);
    };
    let (Some(ij), Some(iw)) = (mesh.attr_info("joints"), mesh.attr_info("weights")) else { return Ok(false) };
    let (kj, kw) = (ij.size, iw.size);
    let k = kj.min(kw);
    let mut map: WeightMap = Vec::new();
    for b in &rig.bones {
        match map.iter_mut().find(|(id, _)| *id == b.id) {
            Some(e) => e.1 = vec![0.0; mesh.nv],
            None => map.push((b.id.clone(), vec![0.0; mesh.nv])),
        }
    }
    for v in 0..mesh.nv {
        for q in 0..k {
            let jj = j.get(v * kj + q).copied().unwrap_or(f64::NAN);
            let w = wt.get(v * kw + q).copied().unwrap_or(f64::NAN);
            let bone = if jj >= 0.0 && jj.fract() == 0.0 { rig.bones.get(jj as usize) } else { None };
            if let Some(b) = bone {
                if w > 0.0 {
                    if let Some((_, arr)) = map.iter_mut().find(|(id, _)| *id == b.id) {
                        arr[v] = f32r(arr[v] + w);
                    }
                }
            }
        }
    }
    write_weights(mesh, rig, &map)?;
    Ok(true)
}
