//! print-warp.js: the Warp estimate (Check for 3D printing): the part built up in bands of layers from the bed, each band
//! shrinking as it sets, solved on a grid of cubes with the solver of Simulation ([`crate::fea`], [`crate::fea_mg`],
//! [`crate::thermal`]). Linear elastic, one shrink figure per material, no supports or infill. Lengths mm, stresses MPa.
//!
//! Ported: every function of the JS (`autoSize`, `settleTemperature`, `figuresOf`, `autoCell`, `meshVolume`, `joinedToBed`,
//! `bedNodesOf`, `anchors`, `constraintsFor`, `levelled`, `addStress`, `nodalVM`, `direct`, `solve`, `bedPull`,
//! `warpEstimate`, `warpSignature`, `warpSummary`, `rememberWarp`, `recallWarp`). `WarpError` is an `Err(String)` carrying
//! the JS message `warp:<code> <json>`.

use crate::fea::{self, Cancel, Constraints, Model, PcgOpts, make_constraints, make_model, pcg, preconditioner};
use crate::thermal::{self as th, Grid, corner_offsets, elem_node0, stress_correction, thermal_load_vector, voxel_mesh};
use crate::voxel::{self as vx, BBox, TriMesh, mesh_bbox, node_xyz};
use crate::{js, jv};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::collections::HashMap;

pub type FR<T> = Result<T, String>;

pub const MAX_CUBES: usize = 300_000;
pub const ROOM_T: f64 = 23.0;
pub const DEFAULT_STEPS: f64 = 12.0;
pub const MAX_STEPS: f64 = 40.0;
pub const DEFAULT_LAYER: f64 = 0.2;
pub const TARGET_CUBES: f64 = 10000.0;
pub const BED_HEAT_REACH_MM: f64 = 5.0;
pub const BED_GRIP_MPA: f64 = 2.2;
pub const PULL_PATCH_MM: f64 = 5.0;
pub const DIRECT_WORK: f64 = 6e9;
pub const DIRECT_ENTRIES: f64 = 3e7;

fn warp_error(code: &str, data: &str) -> String {
    format!("warp:{code} {data}")
}

/// `autoSize(volume, target)`: the next size in the 1, 1.25, 1.5, 2 … series whose cubes number about `target`.
pub fn auto_size(volume: f64, target: f64) -> f64 {
    let raw = (volume / target).cbrt();
    let e = raw.log10().floor();
    let b = raw / js::pow(10.0, e);
    let s = [1.0, 1.25, 1.5, 2.0, 2.5, 3.0, 4.0, 5.0, 6.0, 8.0, 10.0].iter().copied().find(|&x| x >= b - 1e-9).unwrap_or(10.0);
    js::prec_num(s * js::pow(10.0, e), 3)
}

/// The figures of a print material: E (MPa), nu, alpha (1/K), tset (°C), bed (°C).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Figures {
    pub e: f64,
    pub nu: f64,
    pub alpha: f64,
    pub tset: f64,
    pub bed: f64,
}
/// `MATERIALS`.
pub const MATERIALS: [(&str, Figures); 5] = [
    ("PLA", Figures { e: 3500.0, nu: 0.36, alpha: 68e-6, tset: 60.0, bed: 60.0 }),
    ("PETG", Figures { e: 2100.0, nu: 0.38, alpha: 68e-6, tset: 80.0, bed: 75.0 }),
    ("ABS", Figures { e: 2200.0, nu: 0.35, alpha: 90e-6, tset: 105.0, bed: 100.0 }),
    ("ASA", Figures { e: 2100.0, nu: 0.35, alpha: 95e-6, tset: 100.0, bed: 100.0 }),
    ("PC", Figures { e: 2350.0, nu: 0.37, alpha: 68e-6, tset: 147.0, bed: 110.0 }),
];
/// `FIGURE_LIMITS` in the JS key order E, nu, alpha, tset, bed.
pub const FIGURE_LIMITS: [(&str, f64, f64); 5] =
    [("E", 1.0, 100000.0), ("nu", 0.0, 0.49), ("alpha", 0.0, 1e-3), ("tset", -60.0, 450.0), ("bed", 0.0, 200.0)];

/// `settleTemperature(z, bedT, roomT)`.
pub fn settle_temperature(z: f64, bed_t: f64, room_t: f64) -> f64 {
    room_t + (bed_t - room_t) * js::exp(-js::max(0.0, z) / BED_HEAT_REACH_MM)
}

/// A material argument: a key of [`MATERIALS`] or the figures themselves (any field may be missing: `None`).
#[derive(Clone, Debug)]
pub enum MaterialSpec {
    Key(String),
    Own([Option<f64>; 5]),
}
/// `figuresOf(material, own)`: own figures, field by field, over a material's → a full set, or None.
pub fn figures_of(material: &MaterialSpec, own: Option<&[Option<f64>; 5]>) -> Option<Figures> {
    let base: [Option<f64>; 5] = match material {
        MaterialSpec::Key(k) => match MATERIALS.iter().find(|(id, _)| id == k) {
            Some((_, f)) => [Some(f.e), Some(f.nu), Some(f.alpha), Some(f.tset), Some(f.bed)],
            None => [None; 5],
        },
        MaterialSpec::Own(o) => *o,
    };
    let mut out = [0.0; 5];
    for (i, (_, lo, hi)) in FIGURE_LIMITS.iter().enumerate() {
        let o = own.and_then(|o| o[i]);
        let v = match o {
            Some(x) if x.is_finite() && x >= *lo && x <= *hi => Some(x),
            _ => base[i],
        };
        match v {
            Some(x) if x.is_finite() && x >= *lo && x <= *hi => out[i] = x,
            _ => return None,
        }
    }
    Some(Figures { e: out[0], nu: out[1], alpha: out[2], tset: out[3], bed: out[4] })
}

/// `autoCell(volume, size)`: about TARGET_CUBES cubes, a whole number of them through the height (at least 2).
pub fn auto_cell(volume: f64, size: [f64; 3]) -> f64 {
    let h0 = auto_size(volume, TARGET_CUBES);
    let hh = size[2];
    hh / js::max(2.0, js::round(hh / h0))
}

/// `meshVolume(mesh)`.
pub fn mesh_volume(mesh: &TriMesh) -> f64 {
    let p = &mesh.positions;
    let i = &mesh.indices;
    let mut v = 0.0;
    let mut t = 0;
    while t + 2 < i.len() {
        let (a, b, c) = (3 * i[t], 3 * i[t + 1], 3 * i[t + 2]);
        v += p[a] * (p[b + 1] * p[c + 2] - p[b + 2] * p[c + 1]) - p[a + 1] * (p[b] * p[c + 2] - p[b + 2] * p[c])
            + p[a + 2] * (p[b] * p[c + 1] - p[b + 1] * p[c]);
        t += 3;
    }
    v.abs() / 6.0
}

/// `joinedToBed(g, on)`: cubes of `on` joined by faces to the bed layer → (mask, parts).
pub fn joined_to_bed(g: &Grid, on: &[u8]) -> (Vec<u8>, Vec<Vec<usize>>) {
    let (nx, ny, nz) = (g.nx, g.ny, g.nz);
    let nxy = nx * ny;
    let mut mask = vec![0u8; on.len()];
    let mut parts = Vec::new();
    let mut stack: Vec<usize> = Vec::new();
    for s in 0..nxy {
        if on[s] == 0 || mask[s] != 0 {
            continue;
        }
        let mut list = Vec::new();
        mask[s] = 1;
        stack.push(s);
        while let Some(e) = stack.pop() {
            let (i, j, k) = (e % nx, (e / nx) % ny, e / nxy);
            list.push(e);
            let nb = [
                if i > 0 { Some(e - 1) } else { None },
                if i < nx - 1 { Some(e + 1) } else { None },
                if j > 0 { Some(e - nx) } else { None },
                if j < ny - 1 { Some(e + nx) } else { None },
                if k > 0 { Some(e - nxy) } else { None },
                if k < nz - 1 { Some(e + nxy) } else { None },
            ];
            for q in nb.into_iter().flatten() {
                if on[q] != 0 && mask[q] == 0 {
                    mask[q] = 1;
                    stack.push(q);
                }
            }
        }
        parts.push(list);
    }
    (mask, parts)
}

/// `bedNodesOf(g, parts)`: bed nodes of each separate piece (a node on two pieces stays with the first).
pub fn bed_nodes_of(g: &Grid, parts: &[Vec<usize>]) -> Vec<Vec<usize>> {
    let nxy = g.nx * g.ny;
    let off = corner_offsets(g);
    let mut seen = std::collections::HashSet::new();
    parts
        .iter()
        .map(|list| {
            let mut out = Vec::new();
            for &e in list {
                if e < nxy {
                    let n0 = elem_node0(g, e);
                    for c in 0..4 {
                        let n = n0 + off[c];
                        if seen.insert(n) {
                            out.push(n);
                        }
                    }
                }
            }
            out
        })
        .filter(|l: &Vec<usize>| !l.is_empty())
        .collect()
}

/// `anchors(g, nodes)`: the two points that stop a piece sliding and turning on the bed → (a, b, across).
pub fn anchors(g: &Grid, nodes: &[usize]) -> (usize, usize, [f64; 3]) {
    let at: Vec<[f64; 3]> = nodes.iter().map(|&n| node_xyz(g, n)).collect();
    let (mut cx, mut cy) = (0.0, 0.0);
    for p in &at {
        cx += p[0] / at.len() as f64;
        cy += p[1] / at.len() as f64;
    }
    let (mut a, mut best) = (0usize, f64::INFINITY);
    for (i, p) in at.iter().enumerate() {
        let d = (p[0] - cx).powi(2) + (p[1] - cy).powi(2);
        if d < best {
            best = d;
            a = i;
        }
    }
    let (mut b, mut far) = (a, -1.0);
    for (i, p) in at.iter().enumerate() {
        let d = (p[0] - at[a][0]).powi(2) + (p[1] - at[a][1]).powi(2);
        if d > far {
            far = d;
            b = i;
        }
    }
    let (dx, dy) = (at[b][0] - at[a][0], at[b][1] - at[a][1]);
    (nodes[a], nodes[b], if dx.abs() >= dy.abs() { [0.0, 1.0, 0.0] } else { [1.0, 0.0, 0.0] })
}

/// `constraintsFor(g, pieces, hold)`: hold 'flat' | 'stuck' (on the bed) or 'free' (off it).
pub fn constraints_for(g: &Grid, pieces: &[Vec<usize>], hold: &str) -> Constraints {
    let mut order: Vec<(usize, Vec<[f64; 3]>)> = Vec::new();
    let mut idx: HashMap<usize, usize> = HashMap::new();
    let (x, y, z) = ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]);
    let mut add = |n: usize, d: &[[f64; 3]]| {
        let s = *idx.entry(n).or_insert_with(|| {
            order.push((n, Vec::new()));
            order.len() - 1
        });
        order[s].1.extend_from_slice(d);
    };
    for nodes in pieces {
        if hold != "free" {
            for &n in nodes {
                if hold == "stuck" {
                    add(n, &[x, y, z]);
                } else {
                    add(n, &[z]);
                }
            }
        }
        if hold == "stuck" {
            continue;
        }
        let (a, b, across) = anchors(g, nodes);
        add(a, &[x, y]);
        add(b, &[across]);
        if hold == "free" {
            let pa = node_xyz(g, a);
            let ac = node_xyz(g, b);
            let (mut c, mut far) = (a, -1.0);
            for &n in nodes {
                let p = node_xyz(g, n);
                let d = ((p[0] - pa[0]) * (ac[1] - pa[1]) - (p[1] - pa[1]) * (ac[0] - pa[0])).abs();
                if d > far {
                    far = d;
                    c = n;
                }
            }
            add(a, &[z]);
            add(b, &[z]);
            add(c, &[z]);
        }
    }
    make_constraints(&order)
}

/// `levelled(g, u, pieces, parts)`: take the rigid movement out of u, per piece → (u, lift per node, NaN where none).
pub fn levelled(g: &Grid, u: &[f64], pieces: &[Vec<usize>], parts: &[Vec<usize>]) -> (Vec<f64>, Vec<f64>) {
    let mut out = u.to_vec();
    let off = corner_offsets(g);
    let mut lift = vec![f64::NAN; u.len() / 3];
    let mut k = 0;
    for p in 0..parts.len() {
        let Some(bed) = pieces.get(k) else { continue };
        if !parts[p].iter().any(|&e| e < g.nx * g.ny) {
            continue;
        }
        k += 1;
        let at: Vec<[f64; 3]> = bed.iter().map(|&n| node_xyz(g, n)).collect();
        let (mut cx, mut cy, mut tx, mut ty, mut tz) = (0.0, 0.0, 0.0, 0.0, 0.0);
        let bl = bed.len() as f64;
        for (i, &n) in bed.iter().enumerate() {
            cx += at[i][0] / bl;
            cy += at[i][1] / bl;
            tx += u[3 * n] / bl;
            ty += u[3 * n + 1] / bl;
            tz += u[3 * n + 2] / bl;
        }
        let (mut sxx, mut syy, mut sxy, mut sxw, mut syw, mut turn, mut rr) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
        for (i, &n) in bed.iter().enumerate() {
            let (x, y, w) = (at[i][0] - cx, at[i][1] - cy, u[3 * n + 2] - tz);
            sxx += x * x;
            syy += y * y;
            sxy += x * y;
            sxw += x * w;
            syw += y * w;
            turn += x * (u[3 * n + 1] - ty) - y * (u[3 * n] - tx);
            rr += x * x + y * y;
        }
        let det = sxx * syy - sxy * sxy;
        let bx = if det > 1e-12 { (sxw * syy - syw * sxy) / det } else { 0.0 };
        let by = if det > 1e-12 { (syw * sxx - sxw * sxy) / det } else { 0.0 };
        let wz = if rr > 0.0 { turn / rr } else { 0.0 };
        // a Set keeps insertion order; updates are independent per node, so the order cannot show
        let mut nodes = std::collections::BTreeSet::new();
        for &e in &parts[p] {
            let n0 = elem_node0(g, e);
            for o in off {
                nodes.insert(n0 + o);
            }
        }
        let z0 = g.origin[2];
        for &n in &nodes {
            let q = node_xyz(g, n);
            let (x, y, z) = (q[0] - cx, q[1] - cy, q[2] - z0);
            out[3 * n] -= tx - bx * z - wz * y;
            out[3 * n + 1] -= ty - by * z + wz * x;
            out[3 * n + 2] -= tz + bx * x + by * y;
        }
        let mut low = f64::INFINITY;
        for &n in bed {
            low = js::min(low, out[3 * n + 2]);
        }
        for &n in bed {
            out[3 * n + 2] -= 0.0;
            lift[n] = out[3 * n + 2] - low;
        }
    }
    (out, lift)
}

/// `addStress(model, du, slot, sig, strain)`: add the stress of one solved step (per cube, 8 corners × 6) into `sig` at the
/// cube's slot. `strain`: the set strain per grid element of the new cubes (None = none).
pub fn add_stress(model: &Model, alpha: f64, du: &[f64], slot: &[i32], sig: &mut [f64], strain: Option<&[f64]>) {
    let s_f = model.e / model.h;
    let nu = model.nu;
    let mut ue = [0.0; 24];
    let corr = stress_correction(&model.kind, nu).ok().flatten();
    for m in 0..model.node0.len() {
        let n0 = model.node0[m];
        let e = model.elems[m];
        let at = slot[e] as usize * 48;
        let d_t = strain.map_or(0.0, |s| s[e]);
        for c in 0..8 {
            let d = 3 * (n0 + model.off[c]);
            ue[3 * c] = du[d];
            ue[3 * c + 1] = du[d + 1];
            ue[3 * c + 2] = du[d + 2];
        }
        for p in 0..8 {
            for r in 0..6 {
                let mut s = 0.0;
                let b = p * 144 + r * 24;
                for j in 0..24 {
                    s += model.ke.s[b + j] * ue[j];
                }
                s *= s_f;
                if d_t != 0.0 {
                    if r < 3 {
                        s -= (model.e * alpha * d_t) / (1.0 - 2.0 * nu);
                    }
                    if let Some(cr) = &corr {
                        let mut t = 0.0;
                        for c in 0..8 {
                            t += cr[p * 48 + r * 8 + c];
                        }
                        s += model.e * alpha * t * d_t;
                    }
                }
                sig[at + p * 6 + r] += s;
            }
        }
    }
}

/// `nodalVM(model, slot, sig, nn)`: von Mises per grid node, averaged over the built cubes around it (NaN where nothing is built).
pub fn nodal_vm(model: &Model, slot: &[i32], sig: &[f64], nn: usize) -> Vec<f32> {
    let mut sum = vec![0f32; nn];
    let mut cnt = vec![0u16; nn];
    let mut s = [0.0; 6];
    for m in 0..model.node0.len() {
        let at = slot[model.elems[m]] as usize * 48;
        for p in 0..8 {
            for r in 0..6 {
                s[r] = sig[at + p * 6 + r];
            }
            let n = model.node0[m] + model.off[p];
            sum[n] = (f64::from(sum[n]) + fea::von_mises(&s)) as f32;
            cnt[n] = cnt[n].wrapping_add(1);
        }
    }
    for n in 0..nn {
        sum[n] = if cnt[n] != 0 { (f64::from(sum[n]) / f64::from(cnt[n])) as f32 } else { f32::NAN };
    }
    sum
}

/// What `solve` returns.
pub struct Sol {
    pub u: Vec<f64>,
    pub iterations: usize,
    pub residual: f64,
}

/// `direct(model, cons, f, cancelled, onProgress)`: a banded direct solve for a thin grid, None when the factoring would cost more
/// than DIRECT_WORK multiply-adds.
fn direct(model: &Model, cons: &Constraints, f: &[f64], cancelled: Cancel, on_progress: &mut dyn FnMut(f64)) -> FR<Option<Sol>> {
    let dim = [model.nx + 1, model.ny + 1, model.nz + 1];
    let mut order = [0usize, 1, 2];
    order.sort_by_key(|&p| dim[p]);
    let mut held = vec![0u8; 3 * model.nn];
    for m in 0..cons.nodes.len() {
        for d in &cons.dirs[m] {
            let a = if d[0].abs() > 0.5 {
                0
            } else if d[1].abs() > 0.5 {
                1
            } else {
                2
            };
            held[3 * cons.nodes[m] + a] = 1;
        }
    }
    let mut id = vec![-1i32; 3 * model.nn];
    let mut dofs: Vec<usize> = Vec::new();
    let (nx1, nxy) = (dim[0], dim[0] * dim[1]);
    let mut c = [0usize; 3];
    for c2 in 0..dim[order[2]] {
        c[order[2]] = c2;
        for c1 in 0..dim[order[1]] {
            c[order[1]] = c1;
            for c0 in 0..dim[order[0]] {
                c[order[0]] = c0;
                let n = c[0] + nx1 * c[1] + nxy * c[2];
                if model.active[n] != 0 {
                    for a in 0..3 {
                        if held[3 * n + a] == 0 {
                            id[3 * n + a] = dofs.len() as i32;
                            dofs.push(3 * n + a);
                        }
                    }
                }
            }
        }
    }
    let n = dofs.len();
    let mut first: Vec<usize> = (0..n).collect();
    let mut local = [-1i32; 24];
    let locals = |m: usize, local: &mut [i32; 24]| {
        for c in 0..8 {
            for a in 0..3 {
                local[3 * c + a] = id[3 * (model.node0[m] + model.off[c]) + a];
            }
        }
    };
    for m in 0..model.node0.len() {
        locals(m, &mut local);
        let mut lo = n as i64;
        for i in 0..24 {
            if local[i] >= 0 && i64::from(local[i]) < lo {
                lo = i64::from(local[i]);
            }
        }
        for i in 0..24 {
            if local[i] >= 0 && lo < first[local[i] as usize] as i64 {
                first[local[i] as usize] = lo as usize;
            }
        }
    }
    let (mut work, mut total) = (0.0, 0.0);
    for i in 0..n {
        let w = (i - first[i] + 1) as f64;
        total += w;
        work += (w * w) / 2.0;
    }
    if work > DIRECT_WORK || total > DIRECT_ENTRIES {
        return Ok(None);
    }
    let mut l = vec![0.0f64; total as usize];
    let mut at = vec![0i64; n];
    let mut start = 0i64;
    for i in 0..n {
        at[i] = start - first[i] as i64;
        start += (i - first[i] + 1) as i64;
    }
    for m in 0..model.node0.len() {
        locals(m, &mut local);
        for i in 0..24 {
            if local[i] >= 0 {
                for j in 0..24 {
                    if local[j] >= 0 && local[j] <= local[i] {
                        l[(at[local[i] as usize] + i64::from(local[j])) as usize] += model.k_scale * model.ke.ke[i * 24 + j];
                    }
                }
            }
        }
    }
    let mut done = 0.0;
    let mut last = std::time::Instant::now();
    for i in 0..n {
        let (fi, ai) = (first[i], at[i]);
        for j in fi..i {
            let k0 = if first[j] > fi { first[j] } else { fi };
            let len = j - k0;
            let mut s = l[(ai + j as i64) as usize];
            let (mut p, mut q) = ((ai + k0 as i64) as usize, (at[j] + k0 as i64) as usize);
            let mut k = 0;
            while k + 3 < len {
                s -= l[p] * l[q] + l[p + 1] * l[q + 1] + l[p + 2] * l[q + 2] + l[p + 3] * l[q + 3];
                k += 4;
                p += 4;
                q += 4;
            }
            while k < len {
                s -= l[p] * l[q];
                p += 1;
                q += 1;
                k += 1;
            }
            l[(ai + j as i64) as usize] = s / l[(at[j] + j as i64) as usize];
        }
        let mut d = l[(ai + i as i64) as usize];
        let (pa, pe) = ((ai + fi as i64) as usize, (ai + i as i64) as usize);
        for p in pa..pe {
            d -= l[p] * l[p];
        }
        if !(d > 0.0) {
            return Ok(None);
        }
        l[(ai + i as i64) as usize] = d.sqrt();
        let w = (i - fi + 1) as f64;
        done += (w * w) / 2.0;
        if (i & 511) == 0 {
            if cancelled.is_some_and(|c| c()) {
                return Err("Canceled".to_string());
            }
            if last.elapsed().as_millis() > 250 {
                last = std::time::Instant::now();
                on_progress(done / work);
            }
        }
    }
    let mut y = vec![0.0; n];
    for i in 0..n {
        let mut s = f[dofs[i]];
        let ai = at[i];
        for k in first[i]..i {
            s -= l[(ai + k as i64) as usize] * y[k];
        }
        y[i] = s / l[(ai + i as i64) as usize];
    }
    for i in (0..n).rev() {
        let ai = at[i];
        y[i] /= l[(ai + i as i64) as usize];
        let v = y[i];
        for k in first[i]..i {
            y[k] -= l[(ai + k as i64) as usize] * v;
        }
    }
    let mut u = vec![0.0; 3 * model.nn];
    for i in 0..n {
        u[dofs[i]] = y[i];
    }
    Ok(Some(Sol { u, iterations: 0, residual: 0.0 }))
}

/// `solve(model, cons, f, x0, onProgress, cancelled)`.
fn solve(model: &Model, cons: &Constraints, f: &[f64], x0: Option<&[f64]>, on_progress: &mut dyn FnMut(f64), cancelled: Cancel) -> FR<Sol> {
    if !f.iter().any(|&v| v != 0.0) {
        return Ok(Sol { u: vec![0.0; f.len()], iterations: 0, residual: 0.0 });
    }
    if let Some(d) = direct(model, cons, f, cancelled, on_progress)? {
        return Ok(d);
    }
    let mut prec = preconditioner(model, cons, None);
    let mut cb = |fr: f64, _w: &str| on_progress(fr);
    let sol = pcg(model, cons, f, &PcgOpts { x0, tol: 1e-6, ..Default::default() }, Some(&mut prec), Some(&mut cb), cancelled)?;
    if !sol.converged && sol.residual > 1e-3 {
        return Err(warp_error("no_converge", &format!("{{\"res\":{}}}", js::num_str(sol.residual))));
    }
    Ok(Sol { u: sol.u, iterations: sol.iterations, residual: sol.residual })
}

/// The pull of the part on the bed (`bedPull`).
#[derive(Clone, Debug)]
pub struct BedPull {
    pub nodes: Vec<usize>,
    pub pull: Vec<f32>,
    pub max_pull: f64,
    pub at: Option<[f64; 3]>,
    pub tension_share: f64,
    pub corner_pull: f64,
    pub corner_at: Option<[f64; 3]>,
    pub limit: f64,
    pub loose: bool,
}
/// `bedPull(g, mask, bedForce)`.
pub fn bed_pull(g: &Grid, mask: &[u8], bed_force: &HashMap<usize, f64>) -> BedPull {
    let h = g.h;
    let nx1 = g.nx + 1;
    let mut area: HashMap<usize, f64> = HashMap::new();
    for j in 0..g.ny {
        for i in 0..g.nx {
            if mask[i + g.nx * j] != 0 {
                for n in [i + nx1 * j, i + 1 + nx1 * j, i + 1 + nx1 * (j + 1), i + nx1 * (j + 1)] {
                    *area.entry(n).or_insert(0.0) += (h * h) / 4.0;
                }
            }
        }
    }
    let mut nodes: Vec<usize> = area.keys().copied().collect();
    nodes.sort_unstable();
    let mut pull = vec![0f32; nodes.len()];
    let (mut max_pull, mut max_at, mut total, mut tense) = (0.0, -1i64, 0.0, 0.0);
    for (m, &n) in nodes.iter().enumerate() {
        let up = -bed_force.get(&n).copied().unwrap_or(0.0);
        let a = area[&n];
        pull[m] = (up / a) as f32;
        total += a;
        if f64::from(pull[m]) > 1e-4 {
            tense += a;
        }
        if f64::from(pull[m]) > max_pull {
            max_pull = f64::from(pull[m]);
            max_at = n as i64;
        }
    }
    let r = js::max(PULL_PATCH_MM, h);
    let rr = (r / h + 1e-9).floor() as i64;
    let disc = (std::f64::consts::PI * r * r) / 4.0;
    let (mut patch, mut patch_at) = (0.0, -1i64);
    for m in 0..nodes.len() {
        if !(f64::from(pull[m]) > 0.0) {
            continue;
        }
        let n = nodes[m];
        let (i, j) = ((n % nx1) as i64, (n / nx1) as i64);
        let mut force = 0.0;
        for b in -rr..=rr {
            for a in -rr..=rr {
                if ((a * a + b * b) as f64) * h * h > r * r || i + a < 0 || i + a > g.nx as i64 || j + b < 0 || j + b > g.ny as i64 {
                    continue;
                }
                let q = (i + a) as usize + nx1 * (j + b) as usize;
                if let Some(&ar) = area.get(&q) {
                    if ar != 0.0 {
                        force += js::max(0.0, -bed_force.get(&q).copied().unwrap_or(0.0));
                    }
                }
            }
        }
        let v = force / disc;
        if v > patch {
            patch = v;
            patch_at = n as i64;
        }
    }
    BedPull {
        nodes,
        pull,
        max_pull,
        at: if max_at >= 0 { Some(node_xyz(g, max_at as usize)) } else { None },
        tension_share: if total != 0.0 { tense / total } else { 0.0 },
        corner_pull: patch,
        corner_at: if patch_at >= 0 { Some(node_xyz(g, patch_at as usize)) } else { None },
        limit: BED_GRIP_MPA,
        loose: patch > BED_GRIP_MPA,
    }
}

/// `warpEstimate`'s options.
pub struct WarpOpts<'a> {
    pub material: MaterialSpec,
    pub figures: Option<[Option<f64>; 5]>,
    pub layer: f64,
    pub room_t: f64,
    pub hold: String,
    /// (bandIndex, midHeight) → temperature drop in K
    pub shrink: Option<&'a dyn Fn(usize, f64) -> f64>,
    pub max_elements: usize,
    pub bed_t: Option<f64>,
    /// 0 = the default
    pub steps: f64,
    /// 0 = automatic
    pub cell: f64,
}
impl Default for WarpOpts<'_> {
    fn default() -> Self {
        WarpOpts {
            material: MaterialSpec::Key("PLA".into()),
            figures: None,
            layer: DEFAULT_LAYER,
            room_t: ROOM_T,
            hold: "flat".into(),
            shrink: None,
            max_elements: MAX_CUBES,
            bed_t: None,
            steps: 0.0,
            cell: 0.0,
        }
    }
}
/// A field of one band: movement per node (3 each, f32) and von Mises per node.
#[derive(Clone, Debug)]
pub struct Field {
    pub u: Vec<f32>,
    pub stress: Vec<f32>,
}
/// One band of the build.
#[derive(Clone, Debug)]
pub struct WarpStep {
    pub band: usize,
    pub z: f64,
    pub drop: f64,
    pub cubes: usize,
    pub bend: f64,
    pub bend_at: Option<[f64; 3]>,
    pub movement: f64,
    pub max_stress_on: f64,
    pub max_stress_off: f64,
    pub on: Field,
    pub off: Field,
}
/// `warpEstimate`'s result.
#[derive(Clone, Debug)]
pub struct Warp {
    pub material: String,
    pub figures: Figures,
    pub bed_t: f64,
    pub room_t: f64,
    pub hold: String,
    pub cell: f64,
    pub bands: usize,
    pub layer: f64,
    pub layers_per_band: f64,
    pub cubes: usize,
    pub nodes: usize,
    pub floating: usize,
    pub size: [f64; 3],
    pub longest: f64,
    pub bend: f64,
    pub bend_share: f64,
    pub bend_at: Option<[f64; 3]>,
    pub flatness: f64,
    pub movement: f64,
    pub max_stress_on: f64,
    pub max_stress_off: f64,
    pub max_stress_at: Option<[f64; 3]>,
    pub bed: BedPull,
    pub steps: Vec<WarpStep>,
    pub iterations: usize,
    pub grid_h: f64,
    pub grid_n: [usize; 3],
    pub grid_origin: [f64; 3],
    pub band_of: Vec<i8>,
}

/// `warpEstimate(mesh, opts, onProgress, cancelled)`.
pub fn warp_estimate(mesh: &TriMesh, o: &WarpOpts, mut on_progress: Option<&mut dyn FnMut(f64)>, cancelled: Cancel) -> FR<Warp> {
    let Some(fig) = figures_of(&o.material, o.figures.as_ref()) else {
        let m = match &o.material {
            MaterialSpec::Key(k) => k.clone(),
            MaterialSpec::Own(_) => String::new(),
        };
        return Err(warp_error("no_material", &format!("{{\"material\":{}}}", jv::stringify(&json!(m)))));
    };
    let bed_t = match o.bed_t {
        Some(b) if b.is_finite() => b,
        _ => fig.bed,
    };
    let steps = js::max(1.0, js::min(MAX_STEPS, js::round(if o.steps != 0.0 && !o.steps.is_nan() { o.steps } else { DEFAULT_STEPS })));
    if mesh.indices.is_empty() {
        return Err(warp_error("empty", "{}"));
    }
    let bx = mesh_bbox(mesh);
    let size = [bx.max[0] - bx.min[0], bx.max[1] - bx.min[1], bx.max[2] - bx.min[2]];
    if !(size[2] > 0.0) {
        return Err(warp_error("empty", "{}"));
    }
    let volume = mesh_volume(mesh);
    let h = if o.cell > 0.0 { o.cell } else { auto_cell(volume, size) };
    let (dn, _) = vx::grid_dims(&bx, h);
    let est = js::round(volume / h.powi(3));
    if est > o.max_elements as f64 || dn[0] * dn[1] * dn[2] > 8e6 {
        return Err(warp_error(
            "too_large",
            &format!(
                "{{\"n\":{},\"max\":{},\"cell\":{}}}",
                js::num_str(est),
                o.max_elements,
                js::num_str(js::prec_num(auto_cell(volume, size), 3))
            ),
        ));
    }
    let top = bx.min[2] + dn[2] * h;
    let bbox = BBox { min: bx.min, max: [bx.max[0], bx.max[1], top] };
    let vg = vx::voxelize(mesh, h, Some(&bbox), false)?;
    if vg.count == 0 {
        return Err(warp_error("no_cubes", &format!("{{\"cell\":{}}}", js::num_str(h))));
    }
    let grid = &vg.grid;
    let (nx, ny, nz) = (grid.nx, grid.ny, grid.nz);
    let nxy = nx * ny;
    let nn = (nx + 1) * (ny + 1) * (nz + 1);
    let bands = js::min(steps, nz as f64) as usize;
    let band_of_layer = |k: usize| std::cmp::min(bands - 1, (k * bands) / nz);
    let mut slot = vec![-1i32; grid.solid.len()];
    let mut ns = 0i32;
    for e in 0..grid.solid.len() {
        if grid.solid[e] != 0 {
            slot[e] = ns;
            ns += 1;
        }
    }
    let mut sig = vec![0.0; ns as usize * 48];
    let mut u = vec![0.0; 3 * nn];
    let mut bed_force: HashMap<usize, f64> = HashMap::new();
    let mut band_of = vec![-1i8; grid.solid.len()];
    let mut out: Vec<WarpStep> = Vec::new();
    let mut prev_du: Option<Vec<f64>> = None;
    let mut prev_off: Option<Vec<f64>> = None;
    let mut floating;
    let mut last_bed: Option<HashMap<usize, f64>> = None;
    let mut iterations = 0usize;
    let mut report = |i: usize, f: f64, op: &mut Option<&mut dyn FnMut(f64)>| {
        if let Some(p) = op.as_deref_mut() {
            p(js::min(0.999, (i as f64 + f) / (2.0 * bands as f64)));
        }
    };
    for band in 0..bands {
        if cancelled.is_some_and(|c| c()) {
            return Err("Canceled".to_string());
        }
        let (mut z_top, mut z_lo) = (0.0, f64::INFINITY);
        let mut on = vec![0u8; grid.solid.len()];
        for k in 0..nz {
            if band_of_layer(k) <= band {
                z_top = (k + 1) as f64 * h;
                if band_of_layer(k) == band {
                    z_lo = js::min(z_lo, k as f64 * h);
                }
                for e in k * nxy..(k + 1) * nxy {
                    on[e] = grid.solid[e];
                }
            }
        }
        let (mask, parts) = joined_to_bed(grid, &on);
        let mut built = 0usize;
        floating = 0usize;
        for e in 0..on.len() {
            if on[e] != 0 {
                if mask[e] != 0 {
                    built += 1;
                } else {
                    floating += 1;
                }
            }
        }
        if built == 0 {
            if band == bands - 1 {
                return Err(warp_error("not_on_bed", "{}"));
            }
            continue;
        }
        let mut fresh = vec![0u8; on.len()];
        let mut n_fresh = 0usize;
        for e in 0..on.len() {
            if mask[e] != 0 && band_of[e] < 0 {
                fresh[e] = 1;
                band_of[e] = band as i8;
                n_fresh += 1;
            }
        }
        let z_mid = (z_lo + z_top) / 2.0;
        let drop = js::max(
            0.0,
            match o.shrink {
                Some(s) => s(band, z_mid),
                None => fig.tset - settle_temperature(z_mid, bed_t, o.room_t),
            },
        );
        let is_solid = |e: usize| mask[e] == 1;
        let model = make_model(grid, fig.e, fig.nu, "h8i", Some(&is_solid))?;
        let pieces = bed_nodes_of(grid, &parts);
        let cons = constraints_for(grid, &pieces, &o.hold);
        let mut f = vec![0.0; 3 * nn];
        let mut strain = vec![0.0; on.len()];
        if n_fresh != 0 && drop > 0.0 {
            let fr = |e: usize| fresh[e] == 1;
            let vm = voxel_mesh(grid, "h8i", Some(&fr));
            f = thermal_load_vector(&vm, fig.e, fig.nu, fig.alpha, &vec![-drop; nn], None)?;
            for e in 0..on.len() {
                if fresh[e] != 0 {
                    strain[e] = -drop;
                }
            }
        }
        let mut x0: Option<Vec<f64>> = None;
        if let Some(pd) = &prev_du {
            let lift = js::round(nz as f64 / bands as f64) as usize * (nx + 1) * (ny + 1);
            let mut x = vec![0.0; 3 * nn];
            for n in lift..nn {
                for a in 0..3 {
                    x[3 * n + a] = pd[3 * (n - lift) + a];
                }
            }
            for n in 0..lift.min(nn) {
                for a in 0..3 {
                    x[3 * n + a] = pd[3 * n + a];
                }
            }
            x0 = Some(x);
        }
        let sol = {
            let mut cb = |p: f64| {
                if let Some(pr) = on_progress.as_deref_mut() {
                    pr(js::min(0.999, ((2 * band) as f64 + p) / (2.0 * bands as f64)));
                }
            };
            solve(&model, &cons, &f, x0.as_deref(), &mut cb, cancelled)?
        };
        let mut du = sol.u;
        iterations += sol.iterations;
        for n in 0..nn {
            if model.active[n] == 0 {
                du[3 * n] = 0.0;
                du[3 * n + 1] = 0.0;
                du[3 * n + 2] = 0.0;
            }
        }
        prev_du = Some(du.clone());
        for i in 0..u.len() {
            u[i] += du[i];
        }
        add_stress(&model, fig.alpha, &du, &slot, &mut sig, Some(&strain));
        let mut ku = vec![0.0; 3 * nn];
        model.apply_k(&du, &mut ku, None);
        for nodes in &pieces {
            for &n in nodes {
                *bed_force.entry(n).or_insert(0.0) += ku[3 * n + 2] - f[3 * n + 2];
            }
        }
        let vm_on = nodal_vm(&model, &slot, &sig, nn);
        let mut fr = vec![0.0; 3 * nn];
        for (&n, &v) in &bed_force {
            fr[3 * n + 2] = -v;
        }
        if o.hold == "stuck" {
            for nodes in &pieces {
                for &n in nodes {
                    for a in 0..2 {
                        let key = n * 2 + a;
                        let v = last_bed.as_ref().and_then(|m| m.get(&key)).copied().unwrap_or(0.0) + ku[3 * n + a] - f[3 * n + a];
                        last_bed.get_or_insert_with(HashMap::new).insert(key, v);
                        fr[3 * n + a] = -v;
                    }
                }
            }
        }
        let rel = {
            let mut cb = |p: f64| {
                if let Some(pr) = on_progress.as_deref_mut() {
                    pr(js::min(0.999, ((2 * band + 1) as f64 + p) / (2.0 * bands as f64)));
                }
            };
            solve(&model, &constraints_for(grid, &pieces, "free"), &fr, prev_off.as_deref(), &mut cb, cancelled)?
        };
        prev_off = Some(rel.u.clone());
        iterations += rel.iterations;
        let mut total = vec![0.0; 3 * nn];
        for n in 0..nn {
            if model.active[n] != 0 {
                for a in 0..3 {
                    total[3 * n + a] = u[3 * n + a] + rel.u[3 * n + a];
                }
            }
        }
        let (lev_u, lev_lift) = levelled(grid, &total, &pieces, &parts);
        let mut off_sig = sig.clone();
        add_stress(&model, fig.alpha, &rel.u, &slot, &mut off_sig, None);
        let vm_off = nodal_vm(&model, &slot, &off_sig, nn);
        let (mut bend, mut bend_at) = (0.0, -1i64);
        for nodes in &pieces {
            for &n in nodes {
                if lev_lift[n] > bend {
                    bend = lev_lift[n];
                    bend_at = n as i64;
                }
            }
        }
        let (mut mv, mut peak_on, mut peak_off) = (0.0, 0.0, 0.0);
        for n in 0..nn {
            if model.active[n] != 0 {
                mv = js::max(mv, js::hypot3(lev_u[3 * n], lev_u[3 * n + 1], lev_u[3 * n + 2]));
                peak_on = js::max(peak_on, f64::from(vm_on[n]));
                peak_off = js::max(peak_off, f64::from(vm_off[n]));
            }
        }
        out.push(WarpStep {
            band,
            z: js::min(z_top, size[2]),
            drop,
            cubes: built,
            bend,
            bend_at: if bend_at >= 0 { Some(node_xyz(grid, bend_at as usize)) } else { None },
            movement: mv,
            max_stress_on: peak_on,
            max_stress_off: peak_off,
            on: Field { u: u.iter().map(|&x| x as f32).collect(), stress: vm_on },
            off: Field { u: lev_u.iter().map(|&x| x as f32).collect(), stress: vm_off.clone() },
        });
        if band == bands - 1 {
            let pull = bed_pull(grid, &mask, &bed_force);
            let last = &out[out.len() - 1];
            let longest = js::max(js::max(size[0], size[1]), size[2]);
            let (mut max_at, mut peak) = (-1i64, 0.0);
            for n in 0..nn {
                if model.active[n] != 0 && f64::from(vm_off[n]) > peak {
                    peak = f64::from(vm_off[n]);
                    max_at = n as i64;
                }
            }
            if let Some(p) = on_progress.as_deref_mut() {
                p(1.0);
            }
            let nodes: usize = model.active.iter().map(|&a| usize::from(a)).sum();
            return Ok(Warp {
                material: match &o.material {
                    MaterialSpec::Key(k) => k.clone(),
                    MaterialSpec::Own(_) => "own".to_string(),
                },
                figures: fig,
                bed_t,
                room_t: o.room_t,
                hold: o.hold.clone(),
                cell: h,
                bands,
                layer: o.layer,
                layers_per_band: js::max(1.0, js::round(((nz as f64 / bands as f64) * h) / o.layer)),
                cubes: built,
                nodes,
                floating,
                size,
                longest,
                bend: last.bend,
                bend_share: last.bend / longest,
                bend_at: last.bend_at,
                flatness: last.bend,
                movement: last.movement,
                max_stress_on: last.max_stress_on,
                max_stress_off: last.max_stress_off,
                max_stress_at: if max_at >= 0 { Some(node_xyz(grid, max_at as usize)) } else { None },
                bed: pull,
                steps: out,
                iterations,
                grid_h: h,
                grid_n: [nx, ny, nz],
                grid_origin: grid.origin,
                band_of,
            });
        }
    }
    Err(warp_error("not_on_bed", "{}"))
}

/// `warpSignature(mesh)`: the same solid however it lies: its triangles and volume.
pub fn warp_signature(mesh: &TriMesh) -> String {
    format!("{}:{}", mesh.indices.len() / 3, js::num_str(js::round(mesh_volume(mesh))))
}
/// `warpSummary(r)`: the figures of a result, without the fields' arrays.
pub fn warp_summary(r: &Warp) -> Value {
    let at = |p: Option<[f64; 3]>| {
        p.map_or(Value::Null, |p| json!(p.iter().map(|&v| js::fmt_fixed(v, 3).parse::<f64>().unwrap_or(f64::NAN)).collect::<Vec<_>>()))
    };
    let n = |v: f64| jv::num(js::prec_num(v, 4));
    json!({
        "estimate": true, "material": r.material,
        "figures": {"E": r.figures.e, "nu": r.figures.nu, "alpha": r.figures.alpha, "tset": r.figures.tset, "bed": r.figures.bed},
        "bedT": r.bed_t, "roomT": r.room_t, "cubeMm": n(r.cell), "buildSteps": r.bands, "layersPerStep": r.layers_per_band,
        "cubes": r.cubes, "floatingCubes": r.floating, "longestMm": n(r.longest), "bendMm": n(r.bend), "bendShare": n(r.bend_share),
        "bendAt": at(r.bend_at), "cornerLoose": r.bed.loose, "cornerPullMPa": n(r.bed.corner_pull), "pullLimitMPa": r.bed.limit,
        "maxPullMPa": n(r.bed.max_pull), "maxPullAt": at(r.bed.at), "tensionShare": n(r.bed.tension_share),
        "maxStressOnBedMPa": n(r.max_stress_on), "maxStressOffBedMPa": n(r.max_stress_off), "maxStressAt": at(r.max_stress_at),
    })
}

thread_local! {
    static REMEMBERED: RefCell<Vec<(String, Value, String)>> = const { RefCell::new(Vec::new()) };
}
/// `rememberWarp(key, summary, signature)`: the last results, at most 40 (the oldest goes first).
pub fn remember_warp(key: &str, summary: Value, signature: &str) {
    REMEMBERED.with(|r| {
        let mut r = r.borrow_mut();
        if let Some(i) = r.iter().position(|(k, _, _)| k == key) {
            r[i] = (key.to_string(), summary, signature.to_string());
        } else {
            r.push((key.to_string(), summary, signature.to_string()));
        }
        if r.len() > 40 {
            r.remove(0);
        }
    });
}
/// `recallWarp(key, signature)`.
pub fn recall_warp(key: &str, signature: &str) -> Option<Value> {
    REMEMBERED.with(|r| r.borrow().iter().find(|(k, _, s)| k == key && s == signature).map(|(_, v, _)| v.clone()))
}

/// thermal-worker.js `printWarp(job)`: `warpEstimate(job.mesh, job.opts || {}, progress)`.
pub fn print_warp(mesh: &TriMesh, opts: &WarpOpts, on_progress: Option<&mut dyn FnMut(f64)>) -> FR<Warp> {
    warp_estimate(mesh, opts, on_progress, None)
}
