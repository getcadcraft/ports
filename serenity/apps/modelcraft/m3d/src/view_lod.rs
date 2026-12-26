//! view-lod.js — levels of detail for heavy objects in the 3D view (MW.716), with no DOM: the swap rule and the job that
//! makes the simpler copies (made with `mesh_reduce`, drawn only; `view-lod-mc.js`, which holds them in the scene, needs
//! three.js and is not ported). `screenPx` needs the camera object and is in `cc-m3d-tools`' camera.
//!
//! Spec gaps: `lod_job` takes `cancelled` as a closure like the JS `ctx.cancelled`; part positions are `f64` slices that
//! hold the page's `Float32Array` values.

use std::collections::HashMap;

use crate::mesh_reduce::{ReduceInput, reduce};

pub const LOD_MIN_TRIS: f64 = 100000.0;
pub const LOD_MAX_TRIS: f64 = 1500000.0;
pub const LOD_SHARES: [f64; 2] = [0.25, 0.06];
pub const LOD_GAP: f64 = 0.12;
const MAX_COLOURS: usize = 512;

/// `LOD_QUALITIES`: the pixel widths below which level 1, 2 are used.
pub fn lod_qualities(q: &str) -> Option<[f64; 2]> {
    match q {
        "fine" => Some([350.0, 120.0]),
        "balanced" => Some([600.0, 220.0]),
        "fast" => Some([1000.0, 400.0]),
        _ => None,
    }
}

/// 0 (the full object) … `have`, with a gap either side of each limit so it does not flicker.
pub fn pick_level(current: f64, px: f64, quality: &str, have: usize) -> usize {
    let Some(t) = lod_qualities(quality) else { return 0 };
    let have = have.min(t.len());
    let cur = if current.is_nan() { 0.0 } else { current };
    let mut l = crate::js::max(0.0, crate::js::min(cur, have as f64)) as usize;
    while l < have && px < t[l] * (1.0 - LOD_GAP) {
        l += 1;
    }
    while l > 0 && px > t[l - 1] * (1.0 + LOD_GAP) {
        l -= 1;
    }
    l
}

/// One object's part: positions (3 a vertex), indices (None = every three positions), per-vertex colours, optional UVs.
#[derive(Clone, Debug, Default)]
pub struct Part {
    pub positions: Vec<f64>,
    pub indices: Option<Vec<u32>>,
    pub colors: Vec<f64>,
    pub uvs: Option<Vec<f64>>,
}

/// Unit normal and area × 2 of every triangle: four numbers each.
pub fn face_normals(p: &[f64], i: &[u32]) -> Vec<f64> {
    let mut out = vec![0f64; i.len() / 3 * 4];
    for t in 0..i.len() / 3 {
        let (a, b, c) = (i[t * 3] as usize * 3, i[t * 3 + 1] as usize * 3, i[t * 3 + 2] as usize * 3);
        let g = |k: usize| p.get(k).copied().unwrap_or(f64::NAN);
        let (ux, uy, uz) = (g(b) - g(a), g(b + 1) - g(a + 1), g(b + 2) - g(a + 2));
        let (vx, vy, vz) = (g(c) - g(a), g(c + 1) - g(a + 1), g(c + 2) - g(a + 2));
        let (x, y, z) = (uy * vz - uz * vy, uz * vx - ux * vz, ux * vy - uy * vx);
        let l = crate::js::hypot(&[x, y, z]);
        let l = if l == 0.0 || l.is_nan() { 1.0 } else { l };
        out[t * 4] = x / l;
        out[t * 4 + 1] = y / l;
        out[t * 4 + 2] = z / l;
        out[t * 4 + 3] = l;
    }
    out
}

/// mesh-reduce's input made from one part: the paint of a triangle is its (first corner's) colour index.
pub struct Reduced {
    pub positions: Vec<f64>,
    pub indices: Vec<u32>,
    pub paints: Vec<u32>,
    pub uvs: Option<Vec<f64>>,
}
pub struct Input {
    pub input: Reduced,
    pub palette: Vec<[f64; 3]>,
}

/// `inputOf(part)`; None: too many different colours (a painted object, left alone).
pub fn input_of(part: &Part) -> Option<Input> {
    let idx: Vec<u32> = match &part.indices {
        Some(i) => i.clone(),
        None => (0..(part.positions.len() / 3) as u32).collect(),
    };
    let n = idx.len();
    let mut palette: Vec<[f64; 3]> = Vec::new();
    let mut seen: HashMap<String, u32> = HashMap::new();
    let mut paints = Vec::with_capacity(n / 3);
    for t in 0..n / 3 {
        let o = idx[t * 3] as usize * 3;
        let g = |k: usize| part.colors.get(k).copied().unwrap_or(f64::NAN);
        let (r, gg, b) = (g(o), g(o + 1), g(o + 2));
        let key = format!("{},{},{}", crate::js::num_str(r), crate::js::num_str(gg), crate::js::num_str(b));
        let p = match seen.get(&key) {
            Some(p) => *p,
            None => {
                if palette.len() >= MAX_COLOURS {
                    return None;
                }
                let p = palette.len() as u32;
                seen.insert(key, p);
                palette.push([r, gg, b]);
                p
            }
        };
        paints.push(p);
    }
    let uv = part.uvs.as_ref().map(|uvs| {
        let mut uv = vec![0f64; n * 2];
        for c in 0..n {
            uv[c * 2] = uvs.get(idx[c] as usize * 2).copied().unwrap_or(f64::NAN);
            uv[c * 2 + 1] = uvs.get(idx[c] as usize * 2 + 1).copied().unwrap_or(f64::NAN);
        }
        uv
    });
    Some(Input { input: Reduced { positions: part.positions.clone(), indices: idx, paints, uvs: uv }, palette })
}

/// A reduced part as the view draws it: one vertex per corner, smooth across folds under 40 degrees.
#[derive(Clone, Debug, PartialEq)]
pub struct Drawn {
    pub positions: Vec<f32>,
    pub normals: Vec<f32>,
    pub colors: Vec<f32>,
    pub uvs: Option<Vec<f32>>,
}

fn drawn(r: &Reduced, palette: &[[f64; 3]]) -> Drawn {
    let crease_smooth = (40.0 * std::f64::consts::PI / 180.0).cos();
    let (p, i) = (&r.positions, &r.indices);
    let n = i.len();
    let nn = face_normals(p, i);
    let mut at: Vec<Vec<usize>> = vec![Vec::new(); p.len() / 3];
    for c in 0..n {
        if let Some(l) = at.get_mut(i[c] as usize) {
            l.push(c / 3);
        }
    }
    let mut pos = vec![0f32; n * 3];
    let mut nor = vec![0f32; n * 3];
    let mut col = vec![0f32; n * 3];
    for c in 0..n {
        let t = c / 3;
        let v = i[c] as usize;
        let o = c * 3;
        let f = t * 4;
        let (mut x, mut y, mut z) = (0.0, 0.0, 0.0);
        for &u in at.get(v).map(|l| l.as_slice()).unwrap_or(&[]) {
            let g = u * 4;
            if nn[f] * nn[g] + nn[f + 1] * nn[g + 1] + nn[f + 2] * nn[g + 2] < crease_smooth {
                continue;
            }
            x += nn[g] * nn[g + 3];
            y += nn[g + 1] * nn[g + 3];
            z += nn[g + 2] * nn[g + 3];
        }
        let l = crate::js::hypot(&[x, y, z]);
        let l = if l == 0.0 || l.is_nan() { 1.0 } else { l };
        let rgb = palette.get(r.paints[t] as usize).copied().unwrap_or([f64::NAN; 3]);
        for k in 0..3 {
            pos[o + k] = p.get(v * 3 + k).copied().unwrap_or(f64::NAN) as f32;
        }
        nor[o] = (x / l) as f32;
        nor[o + 1] = (y / l) as f32;
        nor[o + 2] = (z / l) as f32;
        for k in 0..3 {
            col[o + k] = rgb[k] as f32;
        }
    }
    Drawn { positions: pos, normals: nor, colors: col, uvs: r.uvs.as_ref().map(|u| u.iter().map(|x| *x as f32).collect()) }
}

/// The hard lines of a level: open edges and folds over 30 degrees (every edge when `all_edges`).
fn edges_of(parts: &[&Reduced], all_edges: bool) -> Vec<f32> {
    let crease_edge = (30.0 * std::f64::consts::PI / 180.0).cos();
    let mut ids: HashMap<String, usize> = HashMap::new();
    let mut pts: Vec<f64> = Vec::new();
    struct E {
        a: usize,
        b: usize,
        n: u32,
        nx: f64,
        ny: f64,
        nz: f64,
        fold: bool,
    }
    let mut order: Vec<(usize, usize)> = Vec::new();
    let mut es: HashMap<(usize, usize), E> = HashMap::new();
    for r in parts {
        let nn = face_normals(&r.positions, &r.indices);
        let id: Vec<usize> = (0..r.positions.len() / 3)
            .map(|v| {
                let g = |k: usize| r.positions.get(v * 3 + k).copied().unwrap_or(f64::NAN);
                let key = format!("{},{},{}", crate::js::num_str(g(0)), crate::js::num_str(g(1)), crate::js::num_str(g(2)));
                let next = ids.len();
                *ids.entry(key).or_insert_with(|| {
                    pts.extend_from_slice(&[g(0), g(1), g(2)]);
                    next
                })
            })
            .collect();
        for t in 0..r.indices.len() / 3 {
            for k in 0..3 {
                let a = id[r.indices[t * 3 + k] as usize];
                let b = id[r.indices[t * 3 + (k + 1) % 3] as usize];
                let key = if a < b { (a, b) } else { (b, a) };
                match es.get_mut(&key) {
                    None => {
                        order.push(key);
                        es.insert(key, E { a, b, n: 1, nx: nn[t * 4], ny: nn[t * 4 + 1], nz: nn[t * 4 + 2], fold: false });
                    }
                    Some(e) => {
                        e.n += 1;
                        if e.nx * nn[t * 4] + e.ny * nn[t * 4 + 1] + e.nz * nn[t * 4 + 2] < crease_edge {
                            e.fold = true;
                        }
                    }
                }
            }
        }
    }
    let mut out: Vec<f32> = Vec::new();
    for k in &order {
        let e = &es[k];
        if all_edges || e.n != 2 || e.fold {
            for m in 0..3 {
                out.push(pts[e.a * 3 + m] as f32);
            }
            for m in 0..3 {
                out.push(pts[e.b * 3 + m] as f32);
            }
        }
    }
    out
}

#[derive(Clone, Debug, PartialEq)]
pub struct Level {
    pub tris: f64,
    pub parts: Vec<Drawn>,
    pub edges: Vec<f32>,
}

/// `lodJob({parts, allEdges, edges}, ctx)` → the levels (an empty list when nothing can be made).
pub fn lod_job(parts: &[Part], all_edges: bool, edges: bool, cancelled: &dyn Fn() -> bool) -> Vec<Level> {
    let mut from: Vec<Option<Input>> = Vec::new();
    let mut full = 0.0f64;
    for p in parts {
        let n = match &p.indices {
            Some(i) => i.len(),
            None => p.positions.len() / 3,
        } as f64
            / 3.0;
        full += n;
        if n == 0.0 {
            from.push(None);
            continue;
        }
        match input_of(p) {
            Some(x) => from.push(Some(x)),
            None => return Vec::new(),
        }
    }
    let mut levels = Vec::new();
    let mut last = full;
    for share in LOD_SHARES {
        let mut made: Vec<Option<Input>> = Vec::new();
        for x in from.drain(..) {
            let Some(x) = x else {
                made.push(None);
                continue;
            };
            if cancelled() {
                made.push(Some(x));
                continue;
            }
            let n = x.input.indices.len() as f64 / 3.0;
            let paints: Vec<String> = x.input.paints.iter().map(|p| p.to_string()).collect();
            let ri = ReduceInput {
                positions: &x.input.positions,
                indices: &x.input.indices,
                paints: Some(&paints),
                uvs: x.input.uvs.as_deref(),
            };
            let target = crate::js::round(full * share * (n / last));
            match reduce(&ri, None, Some(target), true) {
                Ok(r) => {
                    let paints: Vec<u32> = r.paints.unwrap_or_default().iter().map(|s| s.parse::<u32>().unwrap_or(0)).collect();
                    made.push(Some(Input {
                        input: Reduced { positions: r.positions, indices: r.indices, paints, uvs: r.uvs },
                        palette: x.palette,
                    }));
                }
                Err(_) => made.push(Some(x)),
            }
        }
        if cancelled() {
            return Vec::new();
        }
        let tris: f64 = made.iter().map(|x| x.as_ref().map_or(0.0, |x| x.input.indices.len() as f64 / 3.0)).sum();
        if tris > last * 0.7 {
            break;
        }
        let drawn_parts = made
            .iter()
            .map(|x| match x {
                Some(x) => drawn(&x.input, &x.palette),
                None => Drawn { positions: Vec::new(), normals: Vec::new(), colors: Vec::new(), uvs: None },
            })
            .collect();
        let e = if edges {
            let rs: Vec<&Reduced> = made.iter().flatten().map(|x| &x.input).collect();
            edges_of(&rs, all_edges)
        } else {
            Vec::new()
        };
        levels.push(Level { tris, parts: drawn_parts, edges: e });
        from = made;
        last = tris;
    }
    levels
}
