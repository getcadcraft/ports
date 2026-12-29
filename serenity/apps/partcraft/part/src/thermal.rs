//! thermal.js — heat conduction, steady and transient, on a finite-element mesh, and the element routines that thermal
//! stress and linear buckling share (DOM-free). Units inside: mm, W, J, s, K (temperatures in °C; radiation works in
//! kelvin); study input is SI and converted with [`SI`].
//!
//! Ported: the voxel hexahedron (`hexFor`: conductivity, capacity, heat load, gradient, thermal load, stress points,
//! geometric stiffness, face mass / load), `bubbleThermal`, `stressCorrection`, `voxelMesh` (on a [`Grid`] the caller
//! built; `voxelize` itself is voxel.js and is not in the tree), the CSR algebra (`csrPattern`, `csrMul`, `ic0`,
//! `csrPcg`), `solveHeat`, `heatFlux`, `thermalLoadVector`, `heatBCs`, `heatSummary`, `thermalMaterial` (on a material
//! already read: `readMaterial` is materials.js), `heatOnMesh` / `heatOnGrid`. fea.js's `elasticD`, `solveSmall` and
//! `hexElement` are here too, because the element routines stand on them. Not ported: `solveThermalStudy` (needs
//! env/env.js `applyEnv` and voxel.js `voxelize`).

use crate::i18n::{F, t};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::OnceLock;

/// Stefan–Boltzmann, W/(mm²·K⁴).
pub const SIGMA_SB: f64 = 5.670_374_419e-14;
pub const KELVIN: f64 = 273.15;
/// SI input → solver units.
pub struct Si {
    pub k: f64,
    pub flux: f64,
    pub h: f64,
    pub generation: f64,
    pub rc: f64,
}
pub const SI: Si = Si { k: 1e-3, flux: 1e-6, h: 1e-6, generation: 1e-9, rc: 1e-9 };
pub const HEAT_BC_TYPES: [&str; 5] = ["temperature", "flux", "power", "convection", "radiation"];

const XI: [f64; 8] = [-1.0, 1.0, 1.0, -1.0, -1.0, 1.0, 1.0, -1.0];
const ETA: [f64; 8] = [-1.0, -1.0, 1.0, 1.0, -1.0, -1.0, 1.0, 1.0];
const ZETA: [f64; 8] = [-1.0, -1.0, -1.0, -1.0, 1.0, 1.0, 1.0, 1.0];

pub type FR<T> = Result<T, String>;

// ------------------------------------------------------------------------------------------- fea.js helpers

/// Isotropic D (6×6, engineering shear strains) for E = 1 (fea.js `elasticD`).
pub fn elastic_d(nu: f64) -> Vec<f64> {
    let l = nu / ((1.0 + nu) * (1.0 - 2.0 * nu));
    let m = 1.0 / (2.0 * (1.0 + nu));
    let mut d = vec![0.0; 36];
    for i in 0..3 {
        for j in 0..3 {
            d[i * 6 + j] = l + if i == j { 2.0 * m } else { 0.0 };
        }
    }
    for i in 3..6 {
        d[i * 6 + i] = m;
    }
    d
}

fn b_rows(dn: &[[f64; 3]], nf: usize) -> Vec<f64> {
    let mut b = vec![0.0; 6 * nf * 3];
    let c = nf * 3;
    for (a, &[dx, dy, dz]) in dn.iter().enumerate().take(nf) {
        b[3 * a] = dx;
        b[c + 3 * a + 1] = dy;
        b[2 * c + 3 * a + 2] = dz;
        b[3 * c + 3 * a] = dy;
        b[3 * c + 3 * a + 1] = dx;
        b[4 * c + 3 * a + 1] = dz;
        b[4 * c + 3 * a + 2] = dy;
        b[5 * c + 3 * a] = dz;
        b[5 * c + 3 * a + 2] = dx;
    }
    b
}
fn dn_c(x: f64, y: f64, z: f64) -> Vec<[f64; 3]> {
    (0..8)
        .map(|a| {
            [
                2.0 * XI[a] * (1.0 + ETA[a] * y) * (1.0 + ZETA[a] * z) / 8.0,
                2.0 * ETA[a] * (1.0 + XI[a] * x) * (1.0 + ZETA[a] * z) / 8.0,
                2.0 * ZETA[a] * (1.0 + XI[a] * x) * (1.0 + ETA[a] * y) / 8.0,
            ]
        })
        .collect()
}
fn dn_i(x: f64, y: f64, z: f64) -> Vec<[f64; 3]> {
    vec![[-4.0 * x, 0.0, 0.0], [0.0, -4.0 * y, 0.0], [0.0, 0.0, -4.0 * z]]
}
/// C (r×c) += w·Aᵀ D B with A (6×ra), B (6×cb).
fn at_db(a: &[f64], ra: usize, d: &[f64], b: &[f64], cb: usize, w: f64, out: &mut [f64]) {
    let mut db = vec![0.0; 6 * cb];
    for i in 0..6 {
        for k in 0..6 {
            let dd = d[i * 6 + k];
            if dd != 0.0 && !dd.is_nan() {
                for j in 0..cb {
                    db[i * cb + j] += dd * b[k * cb + j];
                }
            }
        }
    }
    for i in 0..ra {
        for k in 0..6 {
            let av = a[k * ra + i];
            if av != 0.0 && !av.is_nan() {
                for j in 0..cb {
                    out[i * cb + j] += w * av * db[k * cb + j];
                }
            }
        }
    }
}

/// Dense solve of A X = B (A n×n, B n×m), Gaussian elimination with partial pivoting (fea.js `solveSmall`).
pub fn solve_small(a: &[f64], n: usize, b: &[f64], m: usize) -> FR<Vec<f64>> {
    let mut a = a.to_vec();
    let mut b = b.to_vec();
    for c in 0..n {
        let mut p = c;
        for r in (c + 1)..n {
            if a[r * n + c].abs() > a[p * n + c].abs() {
                p = r;
            }
        }
        if a[p * n + c].abs() < 1e-300 {
            return Err("singular matrix".to_string());
        }
        if p != c {
            for k in 0..n {
                a.swap(c * n + k, p * n + k);
            }
            for k in 0..m {
                b.swap(c * m + k, p * m + k);
            }
        }
        for r in (c + 1)..n {
            let f = a[r * n + c] / a[c * n + c];
            if f == 0.0 || f.is_nan() {
                continue;
            }
            for k in c..n {
                a[r * n + k] -= f * a[c * n + k];
            }
            for k in 0..m {
                b[r * m + k] -= f * b[c * m + k];
            }
        }
    }
    for c in (0..n).rev() {
        for k in 0..m {
            let mut s = b[c * m + k];
            for j in (c + 1)..n {
                s -= a[c * n + j] * b[j * m + k];
            }
            b[c * m + k] = s / a[c * n + c];
        }
    }
    Ok(b)
}

/// The unit-cube element with E = 1 (fea.js `hexElement`): `ke` 24×24, `s` the stress operators (9 points × 6 × 24).
#[derive(Debug)]
pub struct HexEl {
    pub ke: Vec<f64>,
    pub s: Vec<f64>,
}
thread_local! {
    static HEX_CACHE: RefCell<HashMap<(u64, bool), Rc<HexEl>>> = RefCell::new(HashMap::new());
    static BUB_CACHE: RefCell<HashMap<u64, Rc<Bubble>>> = RefCell::new(HashMap::new());
}
/// `hexElement(nu, type)`: `incompatible` is type 'h8i'.
pub fn hex_element(nu: f64, incompatible: bool) -> FR<Rc<HexEl>> {
    let key = (nu.to_bits(), incompatible);
    if let Some(h) = HEX_CACHE.with(|c| c.borrow().get(&key).cloned()) {
        return Ok(h);
    }
    let d = elastic_d(nu);
    let g = 1.0 / 3.0_f64.sqrt();
    let detw = 1.0 / 8.0;
    let mut kcc = vec![0.0; 576];
    let mut kci = vec![0.0; 24 * 9];
    let mut kii = vec![0.0; 81];
    for &x in &[-g, g] {
        for &y in &[-g, g] {
            for &z in &[-g, g] {
                let bc = b_rows(&dn_c(x, y, z), 8);
                at_db(&bc, 24, &d, &bc, 24, detw, &mut kcc);
                if incompatible {
                    let bi = b_rows(&dn_i(x, y, z), 3);
                    at_db(&bc, 24, &d, &bi, 9, detw, &mut kci);
                    at_db(&bi, 9, &d, &bi, 9, detw, &mut kii);
                }
            }
        }
    }
    let mut ke = kcc.clone();
    let mut amat: Option<Vec<f64>> = None;
    if incompatible {
        let mut kic = vec![0.0; 9 * 24];
        for i in 0..24 {
            for j in 0..9 {
                kic[j * 24 + i] = kci[i * 9 + j];
            }
        }
        let a: Vec<f64> = solve_small(&kii, 9, &kic, 24)?.into_iter().map(|v| -v).collect();
        ke = vec![0.0; 576];
        for i in 0..24 {
            for j in 0..24 {
                let mut s = kcc[i * 24 + j];
                for k in 0..9 {
                    s += kci[i * 9 + k] * a[k * 24 + j];
                }
                ke[i * 24 + j] = s;
            }
        }
        for i in 0..24 {
            for j in 0..i {
                let m = (ke[i * 24 + j] + ke[j * 24 + i]) / 2.0;
                ke[i * 24 + j] = m;
                ke[j * 24 + i] = m;
            }
        }
        amat = Some(a);
    }
    let mut s_out = vec![0.0; 9 * 144];
    let mut pts: Vec<[f64; 3]> = (0..8).map(|a| [XI[a], ETA[a], ZETA[a]]).collect();
    pts.push([0.0, 0.0, 0.0]);
    for (p, &[x, y, z]) in pts.iter().enumerate() {
        let mut b = b_rows(&dn_c(x, y, z), 8);
        if let Some(a) = &amat {
            let bi = b_rows(&dn_i(x, y, z), 3);
            for r in 0..6 {
                for j in 0..24 {
                    let mut s = 0.0;
                    for k in 0..9 {
                        s += bi[r * 9 + k] * a[k * 24 + j];
                    }
                    b[r * 24 + j] += s;
                }
            }
        }
        for r in 0..6 {
            for j in 0..24 {
                let mut s = 0.0;
                for k in 0..6 {
                    s += d[r * 6 + k] * b[k * 24 + j];
                }
                s_out[p * 144 + r * 24 + j] = s;
            }
        }
    }
    let out = Rc::new(HexEl { ke, s: s_out });
    HEX_CACHE.with(|c| c.borrow_mut().insert(key, out.clone()));
    Ok(out)
}

// ------------------------------------------------------------------------------------------- the voxel hexahedron

fn shape(x: f64, y: f64, z: f64) -> [f64; 8] {
    let mut o = [0.0; 8];
    for a in 0..8 {
        o[a] = (1.0 + XI[a] * x) * (1.0 + ETA[a] * y) * (1.0 + ZETA[a] * z) / 8.0;
    }
    o
}
/// Gradients for a unit cube (h = 1: ∂/∂x = 2 ∂/∂ξ) → [8][3] (thermal.js `grads`).
pub fn grads(x: f64, y: f64, z: f64) -> [[f64; 3]; 8] {
    let mut o = [[0.0; 3]; 8];
    for a in 0..8 {
        o[a] = [
            XI[a] * (1.0 + ETA[a] * y) * (1.0 + ZETA[a] * z) / 4.0,
            ETA[a] * (1.0 + XI[a] * x) * (1.0 + ZETA[a] * z) / 4.0,
            ZETA[a] * (1.0 + XI[a] * x) * (1.0 + ETA[a] * y) / 4.0,
        ];
    }
    o
}

struct Unit {
    gpts: Vec<[f64; 3]>,
    gn: Vec<[f64; 8]>,
    gg: Vec<[[f64; 3]; 8]>,
    g0: [[f64; 3]; 8],
    k: Vec<f64>,
    m: Vec<f64>,
    th: Vec<f64>,
}
fn unit() -> &'static Unit {
    static U: OnceLock<Unit> = OnceLock::new();
    U.get_or_init(|| {
        let gq = 1.0 / 3.0_f64.sqrt();
        let mut gpts = Vec::new();
        for &z in &[-gq, gq] {
            for &y in &[-gq, gq] {
                for &x in &[-gq, gq] {
                    gpts.push([x, y, z]);
                }
            }
        }
        let gn: Vec<[f64; 8]> = gpts.iter().map(|p| shape(p[0], p[1], p[2])).collect();
        let gg: Vec<[[f64; 3]; 8]> = gpts.iter().map(|p| grads(p[0], p[1], p[2])).collect();
        let g0 = grads(0.0, 0.0, 0.0);
        let mut k = vec![0.0; 64];
        let mut m = vec![0.0; 64];
        let mut th = vec![0.0; 24 * 8];
        for g in 0..8 {
            for a in 0..8 {
                for b in 0..8 {
                    k[a * 8 + b] += (gg[g][a][0] * gg[g][b][0] + gg[g][a][1] * gg[g][b][1] + gg[g][a][2] * gg[g][b][2]) / 8.0;
                    m[a * 8 + b] += gn[g][a] * gn[g][b] / 8.0;
                    for i in 0..3 {
                        th[(3 * a + i) * 8 + b] += gg[g][a][i] * gn[g][b] / 8.0;
                    }
                }
            }
        }
        Unit { gpts, gn, gg, g0, k, m, th }
    })
}

/// The h8i bubble modes' share of a thermal load (thermal.js `bubbleThermal`): `th` (24×8), `gauss` (8·6·8), `points` (9·6·8).
#[derive(Debug)]
pub struct Bubble {
    pub th: Vec<f64>,
    pub gauss: Vec<f64>,
    pub points: Vec<f64>,
}
pub fn bubble_thermal(nu: f64) -> FR<Rc<Bubble>> {
    let key = nu.to_bits();
    if let Some(b) = BUB_CACHE.with(|c| c.borrow().get(&key).cloned()) {
        return Ok(b);
    }
    let u = unit();
    let d = elastic_d(nu);
    let c2 = 1.0 / (1.0 - 2.0 * nu);
    let mut kii = vec![0.0; 81];
    let mut kic = vec![0.0; 9 * 24];
    let mut fi = vec![0.0; 9 * 8];
    for (g, &[x, y, z]) in u.gpts.iter().enumerate() {
        let bi = b_rows(&dn_i(x, y, z), 3);
        let bc = b_rows(&u.gg[g], 8);
        let mut dbi = vec![0.0; 54];
        let mut dbc = vec![0.0; 144];
        for r in 0..6 {
            for k in 0..6 {
                let dd = d[r * 6 + k];
                if dd == 0.0 || dd.is_nan() {
                    continue;
                }
                for j in 0..9 {
                    dbi[r * 9 + j] += dd * bi[k * 9 + j];
                }
                for j in 0..24 {
                    dbc[r * 24 + j] += dd * bc[k * 24 + j];
                }
            }
        }
        for i in 0..9 {
            for r in 0..6 {
                let b = bi[r * 9 + i];
                if b == 0.0 || b.is_nan() {
                    continue;
                }
                for j in 0..9 {
                    kii[i * 9 + j] += b * dbi[r * 9 + j] / 8.0;
                }
                for j in 0..24 {
                    kic[i * 24 + j] += b * dbc[r * 24 + j] / 8.0;
                }
            }
            let m = (bi[i] + bi[9 + i] + bi[18 + i]) * c2;
            for b in 0..8 {
                fi[i * 8 + b] += m * u.gn[g][b] / 8.0;
            }
        }
    }
    let a: Vec<f64> = solve_small(&kii, 9, &kic, 24)?.into_iter().map(|v| -v).collect();
    let gi = solve_small(&kii, 9, &fi, 8)?;
    let mut th = vec![0.0; 24 * 8];
    for r in 0..24 {
        for b in 0..8 {
            let mut tt = u.th[r * 8 + b] * c2;
            for i in 0..9 {
                tt += a[i * 24 + r] * fi[i * 8 + b];
            }
            th[r * 8 + b] = tt;
        }
    }
    let at = |pts: &[[f64; 3]]| -> Vec<f64> {
        let mut out = vec![0.0; pts.len() * 48];
        for (p, &[x, y, z]) in pts.iter().enumerate() {
            let bi = b_rows(&dn_i(x, y, z), 3);
            for r in 0..6 {
                for b in 0..8 {
                    let mut tt = 0.0;
                    for k in 0..6 {
                        let dd = d[r * 6 + k];
                        if dd != 0.0 && !dd.is_nan() {
                            for j in 0..9 {
                                tt += dd * bi[k * 9 + j] * gi[j * 8 + b];
                            }
                        }
                    }
                    out[p * 48 + r * 8 + b] = tt;
                }
            }
        }
        out
    };
    let mut corner: Vec<[f64; 3]> = (0..8).map(|a| [XI[a], ETA[a], ZETA[a]]).collect();
    corner.push([0.0, 0.0, 0.0]);
    let out = Rc::new(Bubble { th, gauss: at(&u.gpts), points: at(&corner) });
    BUB_CACHE.with(|c| c.borrow_mut().insert(key, out.clone()));
    Ok(out)
}

/// For fea.js postprocess `thermal.corr`: the h8i bubble modes' thermal stress per unit E·α at the 8 corners and the
/// centre (9·6·8), or `None` for any other type.
pub fn stress_correction(kind: &str, nu: f64) -> FR<Option<Vec<f64>>> {
    if kind == "h8i" { Ok(Some(bubble_thermal(nu)?.points.clone())) } else { Ok(None) }
}

fn truthy_or(a: f64, b: f64) -> f64 {
    if a != 0.0 && !a.is_nan() { a } else { b }
}
fn side(x: &[f64]) -> f64 {
    truthy_or((x[3] - x[0]).abs(), truthy_or((x[7] - x[1]).abs(), (x[14] - x[2]).abs()))
}
/// ∫NaNb dA on a square of area 36 (corners in cyclic order).
const QUAD_M: [f64; 16] = [4.0, 2.0, 1.0, 2.0, 2.0, 4.0, 2.0, 1.0, 1.0, 2.0, 4.0, 2.0, 2.0, 1.0, 2.0, 4.0];

/// Planar quad: half the cross product of its diagonals (thermal.js `quadArea`).
pub fn quad_area(xf: &[f64]) -> f64 {
    let d1 = [xf[6] - xf[0], xf[7] - xf[1], xf[8] - xf[2]];
    let d2 = [xf[9] - xf[3], xf[10] - xf[4], xf[11] - xf[5]];
    crate::js::hypot3(d1[1] * d2[2] - d1[2] * d2[1], d1[2] * d2[0] - d1[0] * d2[2], d1[0] * d2[1] - d1[1] * d2[0]) / 2.0
}

/// The thermal stress terms of a stress evaluation (`th` of `stressPoints`).
pub struct ThermalTerm<'a> {
    pub alpha: f64,
    pub dt: &'a [f64],
}

/// One voxel hexahedron element type: `h8` or `h8i` (thermal.js `hexFor`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hex {
    pub h8i: bool,
}
pub const NPE: usize = 8;
pub const NIP: usize = 8;
/// `ELEMENTS[type]`.
pub fn element(kind: &str) -> Option<Hex> {
    match kind {
        "h8" => Some(Hex { h8i: false }),
        "h8i" => Some(Hex { h8i: true }),
        _ => None,
    }
}
/// `hexFor(type)`.
pub fn hex_for(kind: &str) -> Hex {
    Hex { h8i: kind == "h8i" }
}
impl Hex {
    pub fn type_name(&self) -> &'static str {
        if self.h8i { "h8i" } else { "h8" }
    }
    pub fn conductivity(&self, x: &[f64], k: f64, out: &mut [f64]) {
        let s = k * side(x);
        let u = unit();
        for i in 0..64 {
            out[i] = s * u.k[i];
        }
    }
    pub fn capacity(&self, x: &[f64], rc: f64, out: &mut [f64], lumped: bool) {
        let h = side(x);
        let v = rc * h * h * h;
        if lumped {
            for o in out.iter_mut().take(8) {
                *o = v / 8.0;
            }
        } else {
            let u = unit();
            for i in 0..64 {
                out[i] = v * u.m[i];
            }
        }
    }
    pub fn heat_load(&self, x: &[f64], q: f64, out: &mut [f64]) {
        let h = side(x);
        for o in out.iter_mut().take(8) {
            *o = q * h * h * h / 8.0;
        }
    }
    pub fn gradient(&self, x: &[f64], te: &[f64], out: &mut [f64]) {
        let h = side(x);
        out[0] = 0.0;
        out[1] = 0.0;
        out[2] = 0.0;
        let u = unit();
        for a in 0..8 {
            for i in 0..3 {
                out[i] += u.g0[a][i] * te[a] / h;
            }
        }
    }
    pub fn thermal_load(&self, x: &[f64], e: f64, nu: f64, alpha: f64, dt: &[f64], out: &mut [f64]) -> FR<()> {
        let h = side(x);
        let s = e * alpha * h * h / if self.h8i { 1.0 } else { 1.0 - 2.0 * nu };
        let bub;
        let m: &[f64] = if self.h8i {
            bub = bubble_thermal(nu)?;
            &bub.th
        } else {
            &unit().th
        };
        for r in 0..24 {
            let mut tt = 0.0;
            for b in 0..8 {
                tt += m[r * 8 + b] * dt[b];
            }
            out[r] = s * tt;
        }
        Ok(())
    }
    pub fn stress_points(&self, x: &[f64], e: f64, nu: f64, ue: &[f64], out: &mut [f64], th: Option<&ThermalTerm>) -> FR<()> {
        let h = side(x);
        let he = hex_element(nu, self.h8i)?;
        let u = unit();
        let mut sc = [0.0; 48];
        let f = e / h;
        for c in 0..8 {
            for r in 0..6 {
                let mut tt = 0.0;
                let b = c * 144 + r * 24;
                for j in 0..24 {
                    tt += he.s[b + j] * ue[j];
                }
                sc[c * 6 + r] = f * tt;
            }
        }
        for g in 0..8 {
            for r in 0..6 {
                let mut tt = 0.0;
                for c in 0..8 {
                    tt += u.gn[g][c] * sc[c * 6 + r];
                }
                out[g * 6 + r] = tt;
            }
            if let Some(th) = th {
                let mut dtg = 0.0;
                for c in 0..8 {
                    dtg += u.gn[g][c] * th.dt[c];
                }
                let st = e * th.alpha * dtg / (1.0 - 2.0 * nu);
                out[g * 6] -= st;
                out[g * 6 + 1] -= st;
                out[g * 6 + 2] -= st;
                if self.h8i {
                    let bub = bubble_thermal(nu)?;
                    for r in 0..6 {
                        let mut tt = 0.0;
                        for b in 0..8 {
                            tt += bub.gauss[g * 48 + r * 8 + b] * th.dt[b];
                        }
                        out[g * 6 + r] += e * th.alpha * tt;
                    }
                }
            }
        }
        Ok(())
    }
    pub fn geometric_stiffness(&self, x: &[f64], sig: &[f64], out: &mut [f64]) {
        let h = side(x);
        for o in out.iter_mut().take(64) {
            *o = 0.0;
        }
        let u = unit();
        for g in 0..8 {
            let s = &sig[6 * g..6 * g + 6];
            let m = [s[0], s[3], s[5], s[3], s[1], s[4], s[5], s[4], s[2]];
            let gg = &u.gg[g];
            for a in 0..8 {
                let t0 = m[0] * gg[a][0] + m[3] * gg[a][1] + m[6] * gg[a][2];
                let t1 = m[1] * gg[a][0] + m[4] * gg[a][1] + m[7] * gg[a][2];
                let t2 = m[2] * gg[a][0] + m[5] * gg[a][1] + m[8] * gg[a][2];
                for b in 0..8 {
                    out[a * 8 + b] += (t0 * gg[b][0] + t1 * gg[b][1] + t2 * gg[b][2]) * h / 8.0;
                }
            }
        }
    }
    /// `face.mass(Xf, out)` (16 entries).
    pub fn face_mass(&self, xf: &[f64], out: &mut [f64]) {
        let a = quad_area(xf);
        for i in 0..16 {
            out[i] = a * QUAD_M[i] / 36.0;
        }
    }
    /// `face.load(Xf, out)` (4 entries).
    pub fn face_load(&self, xf: &[f64], out: &mut [f64]) {
        let a = quad_area(xf) / 4.0;
        for o in out.iter_mut().take(4) {
            *o = a;
        }
    }
}

/// The element of a [`Mesh`]: the voxel hexahedron or the quadratic tetrahedron (tet-elements.js `TET10`, in
/// [`crate::tet_elements`]). The methods are thermal.js's ELEMENT INTERFACE.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Elem {
    Hex(Hex),
    Tet10,
}
impl From<Hex> for Elem {
    fn from(h: Hex) -> Elem {
        Elem::Hex(h)
    }
}
impl Elem {
    pub fn type_name(&self) -> &'static str {
        match self {
            Elem::Hex(h) => h.type_name(),
            Elem::Tet10 => "tet10",
        }
    }
    /// nodes per element
    pub fn npe(&self) -> usize {
        match self {
            Elem::Hex(_) => NPE,
            Elem::Tet10 => 10,
        }
    }
    /// integration points for stresses and the geometric stiffness
    pub fn nip(&self) -> usize {
        match self {
            Elem::Hex(_) => NIP,
            Elem::Tet10 => 4,
        }
    }
    pub fn conductivity(&self, x: &[f64], k: f64, out: &mut [f64]) {
        match self {
            Elem::Hex(h) => h.conductivity(x, k, out),
            Elem::Tet10 => crate::tet_elements::Tet10.conductivity(x, k, out),
        }
    }
    pub fn capacity(&self, x: &[f64], rc: f64, out: &mut [f64], lumped: bool) {
        match self {
            Elem::Hex(h) => h.capacity(x, rc, out, lumped),
            Elem::Tet10 => crate::tet_elements::Tet10.capacity(x, rc, out, lumped),
        }
    }
    pub fn heat_load(&self, x: &[f64], q: f64, out: &mut [f64]) {
        match self {
            Elem::Hex(h) => h.heat_load(x, q, out),
            Elem::Tet10 => crate::tet_elements::Tet10.heat_load(x, q, out),
        }
    }
    pub fn gradient(&self, x: &[f64], te: &[f64], out: &mut [f64]) {
        match self {
            Elem::Hex(h) => h.gradient(x, te, out),
            Elem::Tet10 => crate::tet_elements::Tet10.gradient(x, te, out),
        }
    }
    pub fn thermal_load(&self, x: &[f64], e: f64, nu: f64, alpha: f64, dt: &[f64], out: &mut [f64]) -> FR<()> {
        match self {
            Elem::Hex(h) => h.thermal_load(x, e, nu, alpha, dt, out),
            Elem::Tet10 => {
                crate::tet_elements::Tet10.thermal_load(x, e, nu, alpha, dt, out);
                Ok(())
            }
        }
    }
    pub fn stress_points(&self, x: &[f64], e: f64, nu: f64, ue: &[f64], out: &mut [f64], th: Option<&ThermalTerm>) -> FR<()> {
        match self {
            Elem::Hex(h) => h.stress_points(x, e, nu, ue, out, th),
            Elem::Tet10 => {
                crate::tet_elements::Tet10.stress_points(x, e, nu, ue, out, th);
                Ok(())
            }
        }
    }
    pub fn geometric_stiffness(&self, x: &[f64], sig: &[f64], out: &mut [f64]) {
        match self {
            Elem::Hex(h) => h.geometric_stiffness(x, sig, out),
            Elem::Tet10 => crate::tet_elements::Tet10.geometric_stiffness(x, sig, out),
        }
    }
    pub fn face_mass(&self, xf: &[f64], out: &mut [f64]) {
        match self {
            Elem::Hex(h) => h.face_mass(xf, out),
            Elem::Tet10 => crate::tet_elements::Tet10.face_mass(xf, out),
        }
    }
    pub fn face_load(&self, xf: &[f64], out: &mut [f64]) {
        match self {
            Elem::Hex(h) => h.face_load(xf, out),
            Elem::Tet10 => crate::tet_elements::Tet10.face_load(xf, out),
        }
    }
}

// ------------------------------------------------------------------------------------------- the voxel mesh adapter

/// The voxel surface map of a grid (`grid.surf`): quads (4 node ids each), the surface nodes and the faces of each.
#[derive(Clone, Debug, Default)]
pub struct Surf {
    pub quads: Vec<usize>,
    pub nodes: Vec<usize>,
    pub faces: Vec<Vec<f64>>,
}
/// A voxel.js grid.
#[derive(Clone, Debug)]
pub struct Grid {
    pub nx: usize,
    pub ny: usize,
    pub nz: usize,
    pub h: f64,
    pub origin: [f64; 3],
    pub solid: Vec<u8>,
    pub surf: Option<Surf>,
}
/// voxel.js `cornerOffsets`.
pub fn corner_offsets(g: &Grid) -> [usize; 8] {
    let nx = g.nx + 1;
    let nxy = nx * (g.ny + 1);
    [0, 1, 1 + nx, nx, nxy, nxy + 1, nxy + 1 + nx, nxy + nx]
}
/// voxel.js `elemNode0`.
pub fn elem_node0(g: &Grid, e: usize) -> usize {
    let i = e % g.nx;
    let j = (e / g.nx) % g.ny;
    let k = e / (g.nx * g.ny);
    i + (g.nx + 1) * (j + (g.ny + 1) * k)
}
/// voxel.js `activeNodes`.
pub fn active_nodes(g: &Grid, solid_at: &dyn Fn(usize) -> bool) -> Vec<u8> {
    let mut a = vec![0u8; (g.nx + 1) * (g.ny + 1) * (g.nz + 1)];
    let off = corner_offsets(g);
    for k in 0..g.nz {
        for j in 0..g.ny {
            for i in 0..g.nx {
                if !solid_at(i + g.nx * (j + g.ny * k)) {
                    continue;
                }
                let n0 = i + (g.nx + 1) * (j + (g.ny + 1) * k);
                for o in off {
                    a[n0 + o] = 1;
                }
            }
        }
    }
    a
}

/// The facets of a mesh: `npf` nodes each, the node ids, one area per facet.
#[derive(Clone, Debug)]
pub struct Facets {
    pub npf: usize,
    pub nodes: Vec<usize>,
    pub area: Vec<f64>,
}
/// The MESH INTERFACE for the voxel mesh.
#[derive(Clone, Debug)]
pub struct Mesh {
    pub element: Elem,
    pub elems: Vec<usize>,
    pub nn: usize,
    pub xyz: Vec<f64>,
    pub active: Vec<u8>,
    pub ne: usize,
    pub npe: usize,
    pub conn: Vec<usize>,
    pub volume: f64,
    pub facets: Facets,
    surf: Option<Surf>,
    /// the B-rep face of each facet (a tet mesh's `bface`); None for the voxel mesh, whose facets come from `surf`
    bface: Option<Vec<i32>>,
}
/// `voxelMesh(grid, { type, isSolid })` — `solid_at` None = `grid.solid[e] === 1`.
pub fn voxel_mesh(grid: &Grid, kind: &str, solid_at: Option<&dyn Fn(usize) -> bool>) -> Mesh {
    let def = |e: usize| grid.solid.get(e).copied() == Some(1);
    let solid: &dyn Fn(usize) -> bool = match solid_at {
        Some(f) => f,
        None => &def,
    };
    let ids: Vec<usize> = (0..grid.solid.len()).filter(|&e| solid(e)).collect();
    let off = corner_offsets(grid);
    let ne = ids.len();
    let mut conn = vec![0usize; ne * 8];
    for (m, &e) in ids.iter().enumerate() {
        let n0 = elem_node0(grid, e);
        for c in 0..8 {
            conn[m * 8 + c] = n0 + off[c];
        }
    }
    let nn = (grid.nx + 1) * (grid.ny + 1) * (grid.nz + 1);
    let mut xyz = vec![0.0; 3 * nn];
    let nx = grid.nx + 1;
    let nxy = nx * (grid.ny + 1);
    for n in 0..nn {
        let i = n % nx;
        let j = (n / nx) % (grid.ny + 1);
        let k = n / nxy;
        xyz[3 * n] = grid.origin[0] + i as f64 * grid.h;
        xyz[3 * n + 1] = grid.origin[1] + j as f64 * grid.h;
        xyz[3 * n + 2] = grid.origin[2] + k as f64 * grid.h;
    }
    let active = active_nodes(grid, solid);
    let quads = grid.surf.as_ref().map(|s| s.quads.clone()).unwrap_or_default();
    let nq = quads.len() / 4;
    Mesh {
        element: Elem::Hex(hex_for(kind)),
        elems: ids,
        nn,
        xyz,
        active,
        ne,
        npe: 8,
        conn,
        volume: ne as f64 * grid.h.powi(3),
        facets: Facets { npf: 4, nodes: quads, area: vec![grid.h * grid.h; nq] },
        surf: grid.surf.clone(),
        bface: None,
    }
}
impl Mesh {
    /// Facets whose four corners all lie on the faces (the rule voxel.js `faceNodes` uses).
    pub fn facets_on(&self, face_idx: &[f64]) -> Vec<usize> {
        if let Some(bf) = &self.bface {
            return (0..bf.len()).filter(|&f| face_idx.contains(&f64::from(bf[f]))).collect();
        }
        let Some(surf) = &self.surf else { return Vec::new() };
        let mut on = vec![false; self.nn];
        for (m, &n) in surf.nodes.iter().enumerate() {
            if surf.faces.get(m).is_some_and(|fs| fs.iter().any(|f| face_idx.contains(f))) {
                if let Some(o) = on.get_mut(n) {
                    *o = true;
                }
            }
        }
        let q = &self.facets.nodes;
        (0..q.len() / 4).filter(|&k| (0..4).all(|c| on.get(q[4 * k + c]).copied().unwrap_or(false))).collect()
    }
    pub fn elem_x(&self, e: usize, x: &mut [f64]) {
        for c in 0..self.npe {
            let n = self.conn[self.npe * e + c];
            x[3 * c] = self.xyz[3 * n];
            x[3 * c + 1] = self.xyz[3 * n + 1];
            x[3 * c + 2] = self.xyz[3 * n + 2];
        }
    }
}

impl Mesh {
    /// A mesh of another element type (tet-elements.js `tetMeshAdapter`): every node active, the facets' B-rep faces in `bface`.
    #[allow(clippy::too_many_arguments)]
    pub fn custom(element: Elem, xyz: Vec<f64>, ne: usize, conn: Vec<usize>, volume: f64, facets: Facets, bface: Vec<i32>) -> Mesh {
        let nn = xyz.len() / 3;
        Mesh {
            element,
            elems: Vec::new(),
            nn,
            xyz,
            active: vec![1; nn],
            ne,
            npe: element.npe(),
            conn,
            volume,
            facets,
            surf: None,
            bface: Some(bface),
        }
    }
}

/// `facetX(mesh, f, Xf)`.
pub fn facet_x(mesh: &Mesh, f: usize, xf: &mut [f64]) {
    let p = mesh.facets.npf;
    for c in 0..p {
        let n = mesh.facets.nodes[p * f + c];
        xf[3 * c] = mesh.xyz[3 * n];
        xf[3 * c + 1] = mesh.xyz[3 * n + 1];
        xf[3 * c + 2] = mesh.xyz[3 * n + 2];
    }
}
/// `facetsArea(mesh, facets)`.
pub fn facets_area(mesh: &Mesh, facets: &[usize]) -> f64 {
    let mut xf = vec![0.0; 3 * mesh.facets.npf];
    let mut l = vec![0.0; mesh.facets.npf];
    let mut a = 0.0;
    for &f in facets {
        facet_x(mesh, f, &mut xf);
        mesh.element.face_load(&xf, &mut l);
        for v in &l {
            a += v;
        }
    }
    a
}

// ------------------------------------------------------------------------------------------- sparse algebra

/// CSR pattern of the free nodes.
#[derive(Clone, Debug)]
pub struct Csr {
    pub n: usize,
    pub row_ptr: Vec<usize>,
    pub cols: Vec<usize>,
    pub node_of: Vec<usize>,
}
/// `csrPattern(mesh, free, nfree)` (free[n] ≥ 0 = a free node's row).
pub fn csr_pattern(mesh: &Mesh, free: &[i32], nfree: usize) -> Csr {
    let (nn, ne, npe) = (mesh.nn, mesh.ne, mesh.npe);
    let conn = &mesh.conn;
    let mut cnt = vec![0usize; nn + 1];
    for i in 0..ne * npe {
        cnt[conn[i] + 1] += 1;
    }
    for n in 0..nn {
        cnt[n + 1] += cnt[n];
    }
    let mut of_n = vec![0usize; ne * npe];
    let mut fill: Vec<usize> = cnt[..nn].to_vec();
    for e in 0..ne {
        for a in 0..npe {
            let c = conn[e * npe + a];
            of_n[fill[c]] = e;
            fill[c] += 1;
        }
    }
    let mut row_ptr = vec![0usize; nfree + 1];
    let mut mark = vec![-1i64; nfree];
    let mut rows: Vec<Vec<usize>> = Vec::with_capacity(nfree);
    let mut nnz = 0;
    let mut node_of = vec![0usize; nfree];
    for n in 0..nn {
        if free[n] >= 0 {
            node_of[free[n] as usize] = n;
        }
    }
    for r in 0..nfree {
        let n = node_of[r];
        let mut list = Vec::new();
        for k in cnt[n]..cnt[n + 1] {
            let e = of_n[k];
            for b in 0..npe {
                let c = free[conn[e * npe + b]];
                if c >= 0 && mark[c as usize] != r as i64 {
                    mark[c as usize] = r as i64;
                    list.push(c as usize);
                }
            }
        }
        list.sort_unstable();
        nnz += list.len();
        row_ptr[r + 1] = nnz;
        rows.push(list);
    }
    let mut cols = vec![0usize; nnz];
    for (r, l) in rows.iter().enumerate() {
        cols[row_ptr[r]..row_ptr[r] + l.len()].copy_from_slice(l);
    }
    Csr { n: nfree, row_ptr, cols, node_of }
}
/// Position of (r, c) in the pattern, or −1.
pub fn csr_pos(p: &Csr, r: usize, c: usize) -> i64 {
    let mut lo = p.row_ptr[r] as i64;
    let mut hi = p.row_ptr[r + 1] as i64 - 1;
    while lo <= hi {
        let m = (lo + hi) >> 1;
        let v = p.cols[m as usize];
        if v == c {
            return m;
        }
        if v < c {
            lo = m + 1;
        } else {
            hi = m - 1;
        }
    }
    -1
}
/// y = A x.
pub fn csr_mul(p: &Csr, val: &[f64], x: &[f64], y: &mut [f64]) {
    for r in 0..p.n {
        let mut s = 0.0;
        for k in p.row_ptr[r]..p.row_ptr[r + 1] {
            s += val[k] * x[p.cols[k]];
        }
        y[r] = s;
    }
}

/// Incomplete Cholesky IC(0) preconditioner (`shift` is `f64::INFINITY` for the Jacobi last resort).
pub struct Ic0 {
    pub shift: f64,
    l: Vec<f64>,
    diag: Vec<usize>,
    inv: Vec<f64>,
    jacobi: bool,
}
pub fn ic0(p: &Csr, val: &[f64]) -> Ic0 {
    let n = p.n;
    let diag: Vec<usize> = (0..n).map(|r| csr_pos(p, r, r).max(0) as usize).collect();
    let mut shift = 0.0;
    for _attempt in 0..8 {
        let mut l = vec![0.0; val.len()];
        let mut ok = true;
        let mut i = 0;
        while i < n && ok {
            let mut pp = p.row_ptr[i];
            while pp <= diag[i] {
                let j = p.cols[pp];
                let mut s = val[pp] * if j == i { 1.0 + shift } else { 1.0 };
                let mut a = p.row_ptr[i];
                let mut b = p.row_ptr[j];
                while a < pp && b < diag[j] {
                    let (ca, cb) = (p.cols[a], p.cols[b]);
                    if ca == cb {
                        s -= l[a] * l[b];
                        a += 1;
                        b += 1;
                    } else if ca < cb {
                        a += 1;
                    } else {
                        b += 1;
                    }
                }
                if j == i {
                    if !(s > 0.0) {
                        ok = false;
                        break;
                    }
                    l[pp] = s.sqrt();
                } else {
                    l[pp] = s / l[diag[j]];
                }
                pp += 1;
            }
            i += 1;
        }
        if ok {
            return Ic0 { shift, l, diag, inv: Vec::new(), jacobi: false };
        }
        shift = if shift != 0.0 { shift * 4.0 } else { 1e-3 };
    }
    let inv: Vec<f64> = diag.iter().map(|&d| 1.0 / val[d]).collect();
    Ic0 { shift: f64::INFINITY, l: Vec::new(), diag, inv, jacobi: true }
}
impl Ic0 {
    /// z = M⁻¹ r.
    pub fn apply(&self, p: &Csr, r: &[f64], z: &mut [f64]) {
        let n = p.n;
        if self.jacobi {
            for i in 0..n {
                z[i] = r[i] * self.inv[i];
            }
            return;
        }
        let mut y = vec![0.0; n];
        for i in 0..n {
            let mut s = r[i];
            for pp in p.row_ptr[i]..self.diag[i] {
                s -= self.l[pp] * y[p.cols[pp]];
            }
            y[i] = s / self.l[self.diag[i]];
        }
        z[..n].copy_from_slice(&y);
        for i in (0..n).rev() {
            z[i] /= self.l[self.diag[i]];
            let zi = z[i];
            for pp in p.row_ptr[i]..self.diag[i] {
                z[p.cols[pp]] -= self.l[pp] * zi;
            }
        }
    }
}

/// PCG options (`csrPcg`'s third argument).
pub struct PcgOpts<'a> {
    pub x0: Option<&'a [f64]>,
    pub tol: f64,
    pub max_iter: usize,
    pub prec: Option<&'a Ic0>,
    pub cancelled: Option<&'a dyn Fn() -> bool>,
}
impl Default for PcgOpts<'_> {
    fn default() -> Self {
        PcgOpts { x0: None, tol: 1e-10, max_iter: 0, prec: None, cancelled: None }
    }
}
pub struct Pcg {
    pub x: Vec<f64>,
    pub iterations: usize,
    pub residual: f64,
    pub converged: bool,
}
/// PCG on CSR.
pub fn csr_pcg(p: &Csr, val: &[f64], b: &[f64], o: &PcgOpts) -> FR<Pcg> {
    let n = p.n;
    let own;
    let m: &Ic0 = match o.prec {
        Some(m) => m,
        None => {
            own = ic0(p, val);
            &own
        }
    };
    let mut x = match o.x0 {
        Some(x0) => x0.to_vec(),
        None => vec![0.0; n],
    };
    let mut r = vec![0.0; n];
    let mut z = vec![0.0; n];
    let mut q = vec![0.0; n];
    let mut bn = 0.0;
    for i in 0..n {
        bn += b[i] * b[i];
    }
    bn = bn.sqrt();
    if bn == 0.0 {
        return Ok(Pcg { x: vec![0.0; n], iterations: 0, residual: 0.0, converged: true });
    }
    csr_mul(p, val, &x, &mut q);
    for i in 0..n {
        r[i] = b[i] - q[i];
    }
    m.apply(p, &r, &mut z);
    let mut pv = z.clone();
    let mut rz = 0.0;
    for i in 0..n {
        rz += r[i] * z[i];
    }
    let cap = if o.max_iter != 0 { o.max_iter } else { 1000usize.max(10 * ((n as f64).cbrt().round() as usize) * 10) };
    let mut it = 0;
    let mut res = 1.0;
    while it < cap {
        let mut rn = 0.0;
        for i in 0..n {
            rn += r[i] * r[i];
        }
        res = rn.sqrt() / bn;
        if res < o.tol {
            break;
        }
        if let Some(c) = o.cancelled {
            if it & 31 == 0 && c() {
                return Err("Canceled".to_string());
            }
        }
        csr_mul(p, val, &pv, &mut q);
        let mut pq = 0.0;
        for i in 0..n {
            pq += pv[i] * q[i];
        }
        if !(pq > 0.0) {
            break;
        }
        let a = rz / pq;
        for i in 0..n {
            x[i] += a * pv[i];
            r[i] -= a * q[i];
        }
        m.apply(p, &r, &mut z);
        let mut rz2 = 0.0;
        for i in 0..n {
            rz2 += r[i] * z[i];
        }
        let beta = rz2 / rz;
        rz = rz2;
        for i in 0..n {
            pv[i] = z[i] + beta * pv[i];
        }
        it += 1;
    }
    Ok(Pcg { x, iterations: it, residual: res, converged: res < o.tol })
}

// ------------------------------------------------------------------------------------------- the heat problem

/// One boundary condition (`bc`): unset values are `None` (JS `undefined`, so arithmetic on them is NaN).
#[derive(Clone, Debug)]
pub struct Bc {
    pub kind: String,
    pub facets: Vec<usize>,
    pub t: Option<f64>,
    pub q: Option<f64>,
    pub p: Option<f64>,
    pub h: Option<f64>,
    pub tamb: Option<f64>,
    pub eps: Option<f64>,
    /// true area ÷ mesh area; 0 / NaN count as 1 (`bc.scale || 1`)
    pub scale: f64,
    pub mesh_area: f64,
    pub area: f64,
}
impl Bc {
    pub fn new(kind: &str, facets: Vec<usize>) -> Bc {
        Bc {
            kind: kind.to_string(),
            facets,
            t: None,
            q: None,
            p: None,
            h: None,
            tamb: None,
            eps: None,
            scale: 1.0,
            mesh_area: f64::NAN,
            area: f64::NAN,
        }
    }
    fn s(&self) -> f64 {
        truthy_or(self.scale, 1.0)
    }
}
fn nz(v: Option<f64>) -> f64 {
    v.unwrap_or(f64::NAN)
}
/// Transient settings.
#[derive(Clone, Copy, Debug)]
pub struct Transient {
    pub t0: f64,
    pub t: f64,
    pub steps: f64,
    pub theta: f64,
}
/// `solveHeat`'s options.
pub struct HeatOpts<'a> {
    pub k: f64,
    pub rc: f64,
    pub generation: f64,
    pub bcs: &'a [Bc],
    pub transient: Option<Transient>,
    /// max stored transient frames (default 51)
    pub frames: usize,
    pub frame_steps: Option<Vec<f64>>,
    pub tol: f64,
    pub cancelled: Option<&'a dyn Fn() -> bool>,
}
impl<'a> HeatOpts<'a> {
    pub fn new(k: f64, bcs: &'a [Bc]) -> Self {
        HeatOpts { k, rc: f64::NAN, generation: 0.0, bcs, transient: None, frames: 51, frame_steps: None, tol: 1e-10, cancelled: None }
    }
}
#[derive(Clone, Debug)]
pub struct RadInfo {
    pub iterations: f64,
    pub converged: bool,
    pub change: Option<f64>,
    pub linearised: Option<&'static str>,
}
#[derive(Clone, Debug)]
pub struct Balance {
    pub items: Vec<f64>,
    pub generation: f64,
    pub stored: f64,
    pub inflow: f64,
    pub outflow: f64,
    pub imbalance: f64,
}
#[derive(Clone, Debug)]
pub struct HeatResult {
    pub t: Vec<f64>,
    pub iterations: usize,
    pub residual: f64,
    pub converged: bool,
    pub radiation: Option<RadInfo>,
    pub balance: Balance,
    pub frames: Vec<Vec<f64>>,
    pub times: Vec<f64>,
    pub fixed_nodes: Vec<usize>,
    pub nfree: usize,
}

struct Hc<'a> {
    mesh: &'a Mesh,
    p: &'a Csr,
    free: &'a [i32],
    tfix: &'a [f64],
}
/// A facet matrix h·M (+ h·T∞·load) into values / rhs.
fn add_facet(c: &Hc, val: &mut [f64], rhs: &mut [f64], f: usize, hh: f64, tamb: f64) {
    let mesh = c.mesh;
    let npf = mesh.facets.npf;
    let mut xf = vec![0.0; 3 * npf];
    let mut mf = vec![0.0; npf * npf];
    let mut lf = vec![0.0; npf];
    facet_x(mesh, f, &mut xf);
    mesh.element.face_mass(&xf, &mut mf);
    mesh.element.face_load(&xf, &mut lf);
    for a in 0..npf {
        let na = mesh.facets.nodes[npf * f + a];
        let ra = c.free[na];
        if ra < 0 {
            continue;
        }
        let ra = ra as usize;
        rhs[ra] += hh * tamb * lf[a];
        for b in 0..npf {
            let nb = mesh.facets.nodes[npf * f + b];
            let cb = c.free[nb];
            if cb >= 0 {
                let ps = csr_pos(c.p, ra, cb as usize);
                if ps >= 0 {
                    val[ps as usize] += hh * mf[a * npf + b];
                }
            } else {
                rhs[ra] -= hh * mf[a * npf + b] * c.tfix[nb];
            }
        }
    }
}

/// `solveHeat(mesh, opts)`: steady or transient conduction on a mesh, solver units. `on_progress(fraction, text)` is
/// called as the JS calls it.
pub fn solve_heat(mesh: &Mesh, opts: &HeatOpts, mut on_progress: Option<&mut dyn FnMut(f64, &str)>) -> FR<HeatResult> {
    let (k, gen_w, bcs, tol) = (opts.k, opts.generation, opts.bcs, opts.tol);
    let cancelled = opts.cancelled;
    let (nn, ne, npe) = (mesh.nn, mesh.ne, mesh.npe);
    let el = mesh.element;
    let active = &mesh.active;
    let npf = mesh.facets.npf;
    let mut tsum = vec![0.0; nn];
    let mut tcnt = vec![0u16; nn];
    let mut fix_owner = vec![-1i64; nn];
    for (i, bc) in bcs.iter().enumerate() {
        if bc.kind != "temperature" {
            continue;
        }
        let mut seen: Vec<usize> = Vec::new();
        for &f in &bc.facets {
            for c in 0..npf {
                seen.push(mesh.facets.nodes[npf * f + c]);
            }
        }
        seen.sort_unstable();
        seen.dedup();
        for n in seen {
            tsum[n] += nz(bc.t);
            tcnt[n] = tcnt[n].wrapping_add(1);
            fix_owner[n] = i as i64;
        }
    }
    let mut free = vec![-1i32; nn];
    let mut nfree = 0usize;
    let mut tfix = vec![0.0; nn];
    for n in 0..nn {
        if active[n] == 0 {
            continue;
        }
        if tcnt[n] != 0 {
            tfix[n] = tsum[n] / f64::from(tcnt[n]);
        } else {
            free[n] = nfree as i32;
            nfree += 1;
        }
    }
    let fixed_nodes: Vec<usize> = (0..nn).filter(|&n| active[n] != 0 && tcnt[n] != 0).collect();
    let steady = opts.transient.is_none();
    let has_sink = bcs.iter().any(|b| b.kind == "temperature" || b.kind == "convection" || b.kind == "radiation");
    if steady && !has_sink {
        return Err(t("study.thermal.problem.no_sink", &[]));
    }
    if let Some(p) = on_progress.as_deref_mut() {
        p(0.0, "Assembling");
    }
    let pat = csr_pattern(mesh, &free, nfree);
    let mut kv = vec![0.0; pat.cols.len()];
    let mut f_base = vec![0.0; nfree];
    let mut x = vec![0.0; 3 * npe];
    let mut ke = vec![0.0; npe * npe];
    let mut fe = vec![0.0; npe];
    let mut xf = vec![0.0; 3 * npf];
    let mut lf = vec![0.0; npf];
    let mut cl = vec![0.0; nn];
    let mut gen_n = vec![0.0; nn];
    let genb = gen_w != 0.0 && !gen_w.is_nan();
    for e in 0..ne {
        mesh.elem_x(e, &mut x);
        el.conductivity(&x, k, &mut ke);
        if genb {
            el.heat_load(&x, gen_w, &mut fe);
        }
        if opts.transient.is_some() {
            let mut ce = vec![0.0; npe];
            el.capacity(&x, opts.rc, &mut ce, true);
            for a in 0..npe {
                cl[mesh.conn[e * npe + a]] += ce[a];
            }
        }
        for a in 0..npe {
            let na = mesh.conn[e * npe + a];
            let ra = free[na];
            if genb {
                gen_n[na] += fe[a];
            }
            if ra < 0 {
                continue;
            }
            let ra = ra as usize;
            if genb {
                f_base[ra] += fe[a];
            }
            for b in 0..npe {
                let nb = mesh.conn[e * npe + b];
                let cb = free[nb];
                if cb >= 0 {
                    let ps = csr_pos(&pat, ra, cb as usize);
                    if ps >= 0 {
                        kv[ps as usize] += ke[a * npe + b];
                    }
                } else {
                    f_base[ra] -= ke[a * npe + b] * tfix[nb];
                }
            }
        }
    }
    let mut item_load: Vec<Option<Vec<f64>>> = vec![None; bcs.len()];
    for (i, bc) in bcs.iter().enumerate() {
        let s = bc.s();
        if bc.kind == "flux" || bc.kind == "power" {
            let mut v = vec![0.0; nn];
            let mut area = 0.0;
            for &f in &bc.facets {
                facet_x(mesh, f, &mut xf);
                el.face_load(&xf, &mut lf);
                for c in 0..npf {
                    area += lf[c];
                }
            }
            let q = if bc.kind == "flux" {
                nz(bc.q) * s
            } else if area > 0.0 {
                nz(bc.p) / area
            } else {
                0.0
            };
            for &f in &bc.facets {
                facet_x(mesh, f, &mut xf);
                el.face_load(&xf, &mut lf);
                for c in 0..npf {
                    v[mesh.facets.nodes[npf * f + c]] += q * lf[c];
                }
            }
            for n in 0..nn {
                if v[n] != 0.0 && free[n] >= 0 {
                    f_base[free[n] as usize] += v[n];
                }
            }
            item_load[i] = Some(v);
        }
    }
    {
        let c = Hc { mesh, p: &pat, free: &free, tfix: &tfix };
        for bc in bcs {
            if bc.kind == "convection" {
                for &f in &bc.facets {
                    add_facet(&c, &mut kv, &mut f_base, f, nz(bc.h) * bc.s(), nz(bc.tamb));
                }
            }
        }
    }
    let rad: Vec<usize> = (0..bcs.len()).filter(|&i| bcs[i].kind == "radiation").collect();
    let mut hr: Vec<Vec<f64>> = rad.iter().map(|&i| vec![0.0; bcs[i].facets.len()]).collect();
    let facet_mean_t = |tt: &[f64], f: usize| -> f64 {
        let mut s = 0.0;
        for c in 0..npf {
            s += tt[mesh.facets.nodes[npf * f + c]];
        }
        s / npf as f64
    };
    let update_hr = |hr: &mut Vec<Vec<f64>>, tt: &[f64]| {
        for (j, &i) in rad.iter().enumerate() {
            let bc = &bcs[i];
            let ta = nz(bc.tamb) + KELVIN;
            for (m, &f) in bc.facets.iter().enumerate() {
                let tf = facet_mean_t(tt, f) + KELVIN;
                hr[j][m] = nz(bc.eps) * SIGMA_SB * (tf * tf + ta * ta) * (tf + ta) * bc.s();
            }
        }
    };
    let with_rad = |hr: &Vec<Vec<f64>>, val: &mut [f64], rhs: &mut [f64]| {
        let c = Hc { mesh, p: &pat, free: &free, tfix: &tfix };
        for (j, &i) in rad.iter().enumerate() {
            let bc = &bcs[i];
            for (m, &f) in bc.facets.iter().enumerate() {
                add_facet(&c, val, rhs, f, hr[j][m], nz(bc.tamb));
            }
        }
    };
    let full = |xv: &[f64]| -> Vec<f64> {
        let mut tt = vec![f64::NAN; nn];
        for n in 0..nn {
            if active[n] != 0 {
                tt[n] = if free[n] >= 0 { xv[free[n] as usize] } else { tfix[n] };
            }
        }
        tt
    };
    let guess = if !fixed_nodes.is_empty() {
        fixed_nodes.iter().fold(0.0, |s, &n| s + tfix[n]) / fixed_nodes.len() as f64
    } else {
        bcs.iter().find(|b| b.tamb.is_some()).map_or(20.0, |b| nz(b.tamb))
    };
    let mut tvec: Vec<f64>;
    let mut iterations = 0usize;
    let mut residual = 0.0;
    let mut converged = true;
    let mut rad_info: Option<RadInfo> = None;
    let mut frames: Vec<Vec<f64>> = Vec::new();
    let mut times: Vec<f64> = Vec::new();
    // the fluxes of the balance need the hr of the temperatures last used
    if steady {
        if !rad.is_empty() {
            let mut xs: Option<Vec<f64>> = None;
            let mut tcur = full(&vec![guess; nfree]);
            let mut it = 0usize;
            let mut change = f64::INFINITY;
            while it < 60 && change > 1e-6 {
                update_hr(&mut hr, &tcur);
                let mut val = kv.clone();
                let mut rhs = f_base.clone();
                with_rad(&hr, &mut val, &mut rhs);
                let sol = csr_pcg(&pat, &val, &rhs, &PcgOpts { x0: xs.as_deref(), tol, max_iter: 0, prec: None, cancelled })?;
                iterations += sol.iterations;
                residual = sol.residual;
                converged = converged && sol.converged;
                let tn = full(&sol.x);
                change = 0.0;
                for n in 0..nn {
                    if active[n] != 0 {
                        change = crate::js::max(change, (tn[n] - tcur[n]).abs());
                    }
                }
                tcur = tn;
                xs = Some(sol.x);
                if let Some(p) = on_progress.as_deref_mut() {
                    p(0.95_f64.min((it + 1) as f64 / 15.0), &format!("Radiation: pass {}, change {} K", it + 1, to_exponential1(change)));
                }
                it += 1;
            }
            rad_info = Some(RadInfo { iterations: it as f64, converged: change <= 1e-6, change: Some(change), linearised: None });
            update_hr(&mut hr, &tcur);
            tvec = tcur;
        } else {
            if let Some(p) = on_progress.as_deref_mut() {
                p(0.1, "Solving");
            }
            let sol = csr_pcg(&pat, &kv, &f_base, &PcgOpts { x0: None, tol, max_iter: 0, prec: None, cancelled })?;
            iterations = sol.iterations;
            residual = sol.residual;
            converged = sol.converged;
            tvec = full(&sol.x);
        }
        let balance = balance_of(mesh, k, bcs, &item_load, &hr, &rad, &gen_n, &fixed_nodes, &fix_owner, &tvec, None);
        return Ok(HeatResult {
            t: tvec,
            iterations,
            residual,
            converged,
            radiation: rad_info,
            balance,
            frames,
            times,
            fixed_nodes,
            nfree,
        });
    }
    let Some(tr) = opts.transient else { return Err(String::new()) };
    let (t0, tt, steps, theta) = (tr.t0, tr.t, tr.steps, tr.theta);
    let dt = tt / steps;
    let max_frames = if opts.frames == 0 { 51 } else { opts.frames };
    let every = 1.0_f64.max((steps / (max_frames as f64 - 1.0)).ceil());
    let want: Option<&Vec<f64>> = opts.frame_steps.as_ref();
    let keep = |s: f64| match want {
        Some(w) => w.contains(&s),
        None => s % every == 0.0 || s == steps,
    };
    let last = match want {
        Some(w) => steps.min(w.iter().fold(0.0_f64, |m, &v| if v > m || v.is_nan() { v } else { m })),
        None => steps,
    };
    let mut xs = vec![t0; nfree];
    tvec = full(&xs);
    if want.is_none_or(|w| w.contains(&0.0)) {
        frames.push(tvec.clone());
        times.push(0.0);
    }
    let mut prev_t = tvec.clone();
    let mut a_mat: Option<Vec<f64>> = None;
    let mut ka: Vec<f64> = Vec::new();
    let mut prec: Option<Ic0> = None;
    let mut c_diag = vec![0.0; nfree];
    for n in 0..nn {
        if free[n] >= 0 {
            c_diag[free[n] as usize] = cl[n];
        }
    }
    let diag_pos: Vec<usize> = (0..nfree).map(|r| csr_pos(&pat, r, r).max(0) as usize).collect();
    let mut tmp = vec![0.0; nfree];
    if !rad.is_empty() {
        rad_info = Some(RadInfo { iterations: steps, converged: true, change: None, linearised: Some("about the previous step") });
    }
    let mut fa = f_base.clone();
    let mut s = 1.0;
    while s <= last {
        if let Some(c) = cancelled {
            if c() {
                return Err("Canceled".to_string());
            }
        }
        if a_mat.is_none() || !rad.is_empty() {
            ka = kv.clone();
            fa = f_base.clone();
            if !rad.is_empty() {
                update_hr(&mut hr, &tvec);
                with_rad(&hr, &mut ka, &mut fa);
            }
            let mut am = vec![0.0; ka.len()];
            for i in 0..ka.len() {
                am[i] = theta * ka[i];
            }
            for r in 0..nfree {
                am[diag_pos[r]] += c_diag[r] / dt;
            }
            prec = Some(ic0(&pat, &am));
            a_mat = Some(am);
        }
        let am = a_mat.as_ref().map_or(&[][..], |v| &v[..]);
        csr_mul(&pat, &ka, &xs, &mut tmp);
        let mut rhs = vec![0.0; nfree];
        for r in 0..nfree {
            rhs[r] = c_diag[r] / dt * xs[r] - (1.0 - theta) * tmp[r] + fa[r];
        }
        let sol = csr_pcg(&pat, am, &rhs, &PcgOpts { x0: Some(&xs), tol, max_iter: 0, prec: prec.as_ref(), cancelled })?;
        iterations += sol.iterations;
        residual = crate::js::max(residual, sol.residual);
        converged = converged && sol.converged;
        prev_t = tvec;
        xs = sol.x;
        tvec = full(&xs);
        if keep(s) {
            frames.push(tvec.clone());
            times.push(s * dt);
        }
        if let Some(p) = on_progress.as_deref_mut() {
            p(s / last, &format!("Time step {} of {}", crate::js::num_str(s), crate::js::num_str(last)));
        }
        s += 1.0;
    }
    let mut tth = vec![0.0; nn];
    for n in 0..nn {
        tth[n] = theta * tvec[n] + (1.0 - theta) * prev_t[n];
    }
    let mut stored = vec![0.0; nn];
    for n in 0..nn {
        if active[n] != 0 && free[n] >= 0 {
            stored[n] = cl[n] * (tvec[n] - prev_t[n]) / dt;
        }
    }
    if !rad.is_empty() {
        update_hr(&mut hr, &prev_t);
    }
    let balance = balance_of(mesh, k, bcs, &item_load, &hr, &rad, &gen_n, &fixed_nodes, &fix_owner, &tth, Some(&stored));
    Ok(HeatResult { t: tvec, iterations, residual, converged, radiation: rad_info, balance, frames, times, fixed_nodes, nfree })
}

/// Heat into the part per boundary condition (W), generation, storage, and what is left over.
fn balance_of(
    mesh: &Mesh,
    k: f64,
    bcs: &[Bc],
    item_load: &[Option<Vec<f64>>],
    hr: &[Vec<f64>],
    rad: &[usize],
    gen_n: &[f64],
    fixed_nodes: &[usize],
    fix_owner: &[i64],
    tb: &[f64],
    stored: Option<&[f64]>,
) -> Balance {
    let (nn, ne, npe) = (mesh.nn, mesh.ne, mesh.npe);
    let npf = mesh.facets.npf;
    let el = mesh.element;
    let mut items = vec![0.0; bcs.len()];
    let mut kt = vec![0.0; nn];
    let mut into = vec![0.0; nn];
    let mut x = vec![0.0; 3 * npe];
    let mut ke = vec![0.0; npe * npe];
    for e in 0..ne {
        mesh.elem_x(e, &mut x);
        el.conductivity(&x, k, &mut ke);
        for a in 0..npe {
            let mut s = 0.0;
            for b in 0..npe {
                s += ke[a * npe + b] * tb[mesh.conn[e * npe + b]];
            }
            kt[mesh.conn[e * npe + a]] += s;
        }
    }
    let mut qgen = 0.0;
    for n in 0..nn {
        qgen += gen_n[n];
        into[n] += gen_n[n];
    }
    let facet_in = |f: usize, hh: f64, tamb: f64, i: usize, into: &mut Vec<f64>, items: &mut Vec<f64>| {
        let mut xf = vec![0.0; 3 * npf];
        let mut mf = vec![0.0; npf * npf];
        let mut lf = vec![0.0; npf];
        facet_x(mesh, f, &mut xf);
        el.face_mass(&xf, &mut mf);
        el.face_load(&xf, &mut lf);
        for a in 0..npf {
            let na = mesh.facets.nodes[npf * f + a];
            let mut q = hh * tamb * lf[a];
            for b in 0..npf {
                q -= hh * mf[a * npf + b] * tb[mesh.facets.nodes[npf * f + b]];
            }
            into[na] += q;
            items[i] += q;
        }
    };
    for (i, bc) in bcs.iter().enumerate() {
        if let Some(il) = &item_load[i] {
            for n in 0..nn {
                if il[n] != 0.0 {
                    into[n] += il[n];
                    items[i] += il[n];
                }
            }
        } else if bc.kind == "convection" {
            for &f in &bc.facets {
                facet_in(f, nz(bc.h) * bc.s(), nz(bc.tamb), i, &mut into, &mut items);
            }
        }
    }
    for (j, &i) in rad.iter().enumerate() {
        for (m, &f) in bcs[i].facets.iter().enumerate() {
            facet_in(f, hr[j][m], nz(bcs[i].tamb), i, &mut into, &mut items);
        }
    }
    for &n in fixed_nodes {
        if fix_owner[n] >= 0 {
            items[fix_owner[n] as usize] += kt[n] - into[n];
        }
    }
    let mut st = 0.0;
    if let Some(s) = stored {
        for n in 0..nn {
            st += s[n];
        }
    }
    let mut inflow = crate::js::max(0.0, qgen);
    let mut outflow = crate::js::max(0.0, -qgen);
    for &q in &items {
        if q > 0.0 {
            inflow += q;
        } else {
            outflow -= q;
        }
    }
    Balance { items, generation: qgen, stored: st, inflow, outflow, imbalance: inflow - outflow - st }
}

/// `Number.prototype.toExponential(1)`.
pub fn to_exponential1(x: f64) -> String {
    if x.is_nan() {
        return "NaN".to_string();
    }
    if x.is_infinite() {
        return if x > 0.0 { "Infinity".to_string() } else { "-Infinity".to_string() };
    }
    let s = format!("{x:.1e}");
    match s.split_once('e') {
        Some((m, e)) if !e.starts_with('-') => format!("{m}e+{e}"),
        _ => s,
    }
}

/// Element-centre heat flux q = −k∇T (W/mm²) and its nodal average (3 per node; NaN off the mesh).
#[derive(Clone, Debug)]
pub struct Flux {
    pub elem: Vec<f64>,
    pub node: Vec<f64>,
    pub max: f64,
    pub max_elem: i64,
}
pub fn heat_flux(mesh: &Mesh, tt: &[f64], k: f64) -> Flux {
    let (ne, npe, nn) = (mesh.ne, mesh.npe, mesh.nn);
    let el = mesh.element;
    let mut x = vec![0.0; 3 * npe];
    let mut te = vec![0.0; npe];
    let mut g = [0.0; 3];
    let mut elem = vec![0.0; 3 * ne];
    let mut node = vec![0.0; 3 * nn];
    let mut cnt = vec![0u16; nn];
    let mut max = 0.0;
    let mut max_at = -1i64;
    for e in 0..ne {
        mesh.elem_x(e, &mut x);
        for a in 0..npe {
            te[a] = tt[mesh.conn[e * npe + a]];
        }
        el.gradient(&x, &te, &mut g);
        for i in 0..3 {
            elem[3 * e + i] = -k * g[i];
        }
        let m = crate::js::hypot3(elem[3 * e], elem[3 * e + 1], elem[3 * e + 2]);
        if m > max {
            max = m;
            max_at = e as i64;
        }
        for a in 0..npe {
            let n = mesh.conn[e * npe + a];
            for i in 0..3 {
                node[3 * n + i] += elem[3 * e + i];
            }
            cnt[n] = cnt[n].wrapping_add(1);
        }
    }
    for n in 0..nn {
        for i in 0..3 {
            node[3 * n + i] = if cnt[n] != 0 { node[3 * n + i] / f64::from(cnt[n]) } else { f64::NAN };
        }
    }
    Flux { elem, node, max, max_elem: max_at }
}

/// The structural load of a temperature rise: f (3 per node) = Σ ∫ Bᵀ D ε_th dV. `dt`: nodal rise over the stress-free
/// temperature (nn); `scale`: optional per-element modulus factor.
pub fn thermal_load_vector(mesh: &Mesh, e_mod: f64, nu: f64, alpha: f64, dt: &[f64], scale: Option<&[f64]>) -> FR<Vec<f64>> {
    let (ne, npe, nn) = (mesh.ne, mesh.npe, mesh.nn);
    let el = mesh.element;
    let mut f = vec![0.0; 3 * nn];
    let mut x = vec![0.0; 3 * npe];
    let mut te = vec![0.0; npe];
    let mut fe = vec![0.0; 3 * npe];
    for e in 0..ne {
        mesh.elem_x(e, &mut x);
        for a in 0..npe {
            te[a] = dt[mesh.conn[e * npe + a]];
        }
        el.thermal_load(&x, e_mod * scale.map_or(1.0, |s| s[e]), nu, alpha, &te, &mut fe)?;
        for a in 0..npe {
            let n = mesh.conn[e * npe + a];
            f[3 * n] += fe[3 * a];
            f[3 * n + 1] += fe[3 * a + 1];
            f[3 * n + 2] += fe[3 * a + 2];
        }
    }
    Ok(f)
}

/// One heat condition of a job (face indices, SI values).
#[derive(Clone, Debug)]
pub struct HeatItem {
    pub kind: String,
    pub faces: Vec<f64>,
    pub t: Option<f64>,
    pub q: Option<f64>,
    pub p: Option<f64>,
    pub h: Option<f64>,
    pub tamb: Option<f64>,
    pub eps: Option<f64>,
}
/// A heat bc list from a job → solver bcs on this mesh. `exact_area`: regen face areas (scale = true ÷ mesh area).
pub fn heat_bcs(mesh: &Mesh, heat: &[HeatItem], exact_area: Option<&[f64]>) -> FR<Vec<Bc>> {
    let mut out = Vec::new();
    for it in heat {
        let facets = mesh.facets_on(&it.faces);
        if facets.is_empty() {
            return Err(t(&format!("study.thermal.bc_no_faces.{}", it.kind), &[]));
        }
        let a = facets_area(mesh, &facets);
        let at = match exact_area {
            Some(ea) => it.faces.iter().fold(0.0, |s, &fi| {
                let v = if fi >= 0.0 && fi.fract() == 0.0 { ea.get(fi as usize).copied().unwrap_or(0.0) } else { 0.0 };
                s + truthy_or(v, 0.0)
            }),
            None => 0.0,
        };
        let scale = if at > 0.0 && a > 0.0 { at / a } else { 1.0 };
        let mut bc = Bc::new(&it.kind, facets);
        bc.scale = scale;
        bc.mesh_area = a;
        bc.area = truthy_or(at, a);
        match it.kind.as_str() {
            "temperature" => bc.t = Some(nz(it.t)),
            "flux" => bc.q = Some(nz(it.q) * SI.flux),
            "power" => bc.p = Some(nz(it.p)),
            "convection" => {
                bc.h = Some(nz(it.h) * SI.h);
                bc.tamb = Some(nz(it.tamb));
            }
            "radiation" => {
                bc.eps = Some(nz(it.eps));
                bc.tamb = Some(nz(it.tamb));
            }
            _ => {}
        }
        out.push(bc);
    }
    Ok(out)
}

/// A point value of a summary: the value and where.
#[derive(Clone, Debug)]
pub struct Spot {
    pub value: f64,
    pub at: Option<[f64; 3]>,
}
#[derive(Clone, Debug)]
pub struct HeatSummary {
    pub min_t: Spot,
    pub max_t: Spot,
    pub max_flux: f64,
}
/// A solved temperature field's summary: min / max with where, the flux maximum (W/m²).
pub fn heat_summary(mesh: &Mesh, tt: &[f64], flux: Option<&Flux>) -> HeatSummary {
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    let mut lo_n = -1i64;
    let mut hi_n = -1i64;
    for n in 0..mesh.nn {
        if mesh.active[n] == 0 {
            continue;
        }
        if tt[n] < lo {
            lo = tt[n];
            lo_n = n as i64;
        }
        if tt[n] > hi {
            hi = tt[n];
            hi_n = n as i64;
        }
    }
    let at =
        |n: i64| if n >= 0 { Some([mesh.xyz[3 * n as usize], mesh.xyz[3 * n as usize + 1], mesh.xyz[3 * n as usize + 2]]) } else { None };
    HeatSummary {
        min_t: Spot { value: lo, at: at(lo_n) },
        max_t: Spot { value: hi, at: at(hi_n) },
        max_flux: flux.map_or(0.0, |f| f.max / SI.flux),
    }
}

/// The thermal values of a material already read (`readMaterial` is materials.js, not in the tree).
#[derive(Clone, Debug)]
pub struct Material {
    pub density: f64,
    pub k: Option<f64>,
    pub cp: Option<f64>,
    pub alpha: Option<f64>,
}
/// The material's thermal values in solver units, or the error naming what is missing → (k, rc).
pub fn thermal_material(mat: &Material, transient: bool, expansion: bool) -> FR<(f64, f64)> {
    let mut miss: Vec<String> = Vec::new();
    if !(mat.k.unwrap_or(f64::NAN) > 0.0) {
        miss.push(t("study.thermal.mat.k", &[]));
    }
    if transient && !(mat.cp.unwrap_or(f64::NAN) > 0.0) {
        miss.push(t("study.thermal.mat.cp", &[]));
    }
    if expansion && !(mat.alpha.unwrap_or(f64::NAN) >= 0.0) {
        miss.push(t("study.thermal.mat.alpha", &[]));
    }
    if !miss.is_empty() {
        let mut it = miss.into_iter();
        let mut what = it.next().unwrap_or_default();
        for b in it {
            what = t("study.thermal.mat.or", &[("a", F::S(what)), ("b", F::S(b))]);
        }
        return Err(t("study.thermal.mat.missing", &[("what", F::S(what))]));
    }
    let k = mat.k.unwrap_or(f64::NAN) * SI.k;
    let cp = mat.cp.unwrap_or(f64::NAN);
    Ok((k, if cp > 0.0 { mat.density * cp * SI.rc } else { 0.0 }))
}

/// A thermal job (the fields `heatOnMesh` reads).
#[derive(Clone, Debug)]
pub struct HeatJob {
    pub material: Material,
    /// `job.faces[i].area` (None = no `job.faces`)
    pub face_areas: Option<Vec<f64>>,
    pub heat: Vec<HeatItem>,
    pub generation: f64,
    pub transient: Option<Transient>,
    pub elem: String,
}
pub struct HeatOnMesh {
    pub k: f64,
    pub bcs: Vec<Bc>,
    pub res: HeatResult,
    pub flux: Flux,
    pub summary: HeatSummary,
}
/// `heatOnMesh(job, mesh, { steadyOnly, frameSteps })`.
pub fn heat_on_mesh(
    job: &HeatJob,
    mesh: &Mesh,
    steady_only: bool,
    frame_steps: Option<Vec<f64>>,
    cancelled: Option<&dyn Fn() -> bool>,
    on_progress: Option<&mut dyn FnMut(f64, &str)>,
) -> FR<HeatOnMesh> {
    let tr = if !steady_only { job.transient } else { None };
    let (k, rc) = thermal_material(&job.material, tr.is_some(), false)?;
    let bcs = heat_bcs(mesh, &job.heat, job.face_areas.as_deref())?;
    let mut o = HeatOpts::new(k, &bcs);
    o.rc = rc;
    o.generation = job.generation * SI.generation;
    o.transient = tr;
    o.frame_steps = frame_steps;
    o.cancelled = cancelled;
    let res = solve_heat(mesh, &o, on_progress)?;
    if !res.converged {
        return Err(t(
            "study.thermal.solve.not_converged",
            &[("residual", F::S(to_exponential1(res.residual))), ("n", F::from(res.iterations))],
        ));
    }
    if let Some(r) = &res.radiation {
        if !r.converged && r.change.is_some() {
            return Err(t(
                "study.thermal.solve.radiation_unsettled",
                &[("change", F::S(to_exponential1(r.change.unwrap_or(f64::NAN)))), ("n", F::N(r.iterations))],
            ));
        }
    }
    let flux = heat_flux(mesh, &res.t, k);
    let summary = heat_summary(mesh, &res.t, Some(&flux));
    Ok(HeatOnMesh { k, bcs, res, flux, summary })
}
/// `heatOnGrid(job, grid, ...)`: the mesh is `voxelMesh(grid, { type: job.elem || 'h8i' })`.
pub fn heat_on_grid(
    job: &HeatJob,
    grid: &Grid,
    steady_only: bool,
    frame_steps: Option<Vec<f64>>,
    cancelled: Option<&dyn Fn() -> bool>,
    on_progress: Option<&mut dyn FnMut(f64, &str)>,
) -> FR<(Mesh, HeatOnMesh)> {
    let kind = if job.elem.is_empty() { "h8i" } else { job.elem.as_str() };
    let mesh = voxel_mesh(grid, kind, None);
    let r = heat_on_mesh(job, &mesh, steady_only, frame_steps, cancelled, on_progress)?;
    Ok((mesh, r))
}
