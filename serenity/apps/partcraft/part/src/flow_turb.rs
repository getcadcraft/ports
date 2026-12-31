//! flow-turb.js — turbulence for flow.js (DOM-free): steady RANS with the Spalart–Allmaras one-equation model ("SA-noft2", trip term
//! off, with the negative-S̃ limiter of Allmaras, Johnson & Spalart 2012 note (c)) solved by finite volumes on the same voxel cells as
//! the lattice Boltzmann flow, coupled through the eddy viscosity. Walls: every fluid cell with a wall link is a wall-function cell
//! (Spalding's law, a slip velocity on its wall links). EXPERIMENTAL, as in the JS (flow-study.js `TURB_WARNING`).
//!
//! Ported: `SA`, `WALL_LAW`, `YPLUS_RANGE`, `STABILIZER`, `spalding`, `dSpalding`, `frictionVelocity`, `fv1`, `attachSA`
//! ([`attach_sa`]), `wallDistance`, `minmod`, `grad`, `uPlus`, `updateSlab`, `swap`, `wallStats`, `wallForceCorrection`. The JS
//! hangs the model on the state (`S.turb`) and `flow.js step` calls it; the Rust `State` has no such field, so [`step_turb`] is the
//! step of flow.js with the model's calls in the JS's places (kernel, `updateSlab`, then `endStep` with the model's `swap` first). The worker-pool hook
//! (flow-par.js) is not part of this.

use crate::flow::{CX, CY, CZ, K_BOUZIDI, K_VEL, K_WALL, OPP, Q, Slab, State, W, end_step, step_slab};
use crate::js;

/// The model's constants.
pub struct SaConst {
    pub cb1: f64,
    pub sigma: f64,
    pub cb2: f64,
    pub kappa: f64,
    pub cw2: f64,
    pub cw3: f64,
    pub cv1: f64,
    pub cv2: f64,
    pub cv3: f64,
    pub cw1: f64,
}
/// `SA` (`cw1 = cb1 / kappa² + (1 + cb2) / sigma`).
pub fn sa_const() -> SaConst {
    let (cb1, sigma, cb2, kappa) = (0.1355, 2.0 / 3.0, 0.622, 0.41);
    SaConst {
        cb1,
        sigma,
        cb2,
        kappa,
        cw2: 0.3,
        cw3: 2.0,
        cv1: 7.1,
        cv2: 0.7,
        cv3: 0.9,
        cw1: cb1 / js::pow(kappa, 2.0) + (1.0 + cb2) / sigma,
    }
}
/// `WALL_LAW`: κ and B of the law of the wall.
pub const KAPPA: f64 = 0.41;
pub const WALL_B: f64 = 5.0;
/// The range of first-cell y⁺ this solver was checked over (channel, pipe and step tests); outside it the UI warns.
pub const YPLUS_RANGE: [f64; 2] = [1.0, 400.0];
/// The Smagorinsky constant of the lattice's stabilizer (flow.js `collideEddy`).
pub const STABILIZER: f64 = 0.17;

fn ekb() -> f64 {
    js::exp(-KAPPA * WALL_B)
}

/// `spalding(up)`: Spalding's law: y⁺ from u⁺.
pub fn spalding(up: f64) -> f64 {
    let k = KAPPA * up;
    up + ekb() * (js::exp(k) - 1.0 - k - k * k / 2.0 - k * k * k / 6.0)
}
/// `dSpalding(up)`: its derivative.
pub fn d_spalding(up: f64) -> f64 {
    let k = KAPPA * up;
    1.0 + ekb() * KAPPA * (js::exp(k) - 1.0 - k - k * k / 2.0)
}

/// `frictionVelocity(U, y, nu, guess)`: friction velocity from the wall-parallel speed U at distance y (Spalding's law; monotone,
/// Newton with a bisection guard).
pub fn friction_velocity(u: f64, y: f64, nu: f64, guess: f64) -> f64 {
    if !(u > 0.0) || !(y > 0.0) {
        return 0.0;
    }
    let tl = js::sqrt(u * nu / y);
    let mut lo = tl * (1.0 - 1e-12);
    let mut hi = 2.0 * js::max(u, tl);
    let mut t = if guess > lo && guess < hi { guess } else { js::max(tl, u / 20.0) };
    for _ in 0..60 {
        let up = u / t;
        let f = spalding(up) - y * t / nu;
        if js::abs(f) < 1e-10 * (1.0 + y * t / nu) {
            return t;
        }
        if f > 0.0 {
            lo = t;
        } else {
            hi = t;
        }
        let df = d_spalding(up) * (-u / (t * t)) - y / nu;
        let mut tn = t - f / df;
        if !(tn > lo && tn < hi) {
            tn = 0.5 * (lo + hi);
        }
        if js::abs(tn - t) < 1e-13 * t {
            return tn;
        }
        t = tn;
    }
    t
}

/// `fv1(chi)`.
pub fn fv1(chi: f64) -> f64 {
    let c3 = chi * chi * chi;
    c3 / (c3 + js::pow(sa_const().cv1, 3.0))
}

/// `uPlus(yp)`: Spalding's law inverted: u⁺ from y⁺ (Newton; monotone).
pub fn u_plus(yp: f64) -> f64 {
    if !(yp > 0.0) {
        return 0.0;
    }
    let mut u = js::min(yp, js::ln(1.0 + KAPPA * yp) / KAPPA + 7.8);
    for _ in 0..50 {
        let f = spalding(u) - yp;
        let du = f / d_spalding(u);
        u = js::max(0.5 * u, u - du);
        if js::abs(du) < 1e-12 * (1.0 + u) {
            break;
        }
    }
    u
}

/// `minmod(a, b)`.
pub fn minmod(a: f64, b: f64) -> f64 {
    if a * b <= 0.0 {
        0.0
    } else if js::abs(a) < js::abs(b) {
        a
    } else {
        b
    }
}
/// `grad(a, n, p, m)`: ∂a along an axis at cell n from its neighbours p (+) and m (−): central where both are fluid, one-sided at open
/// boundaries.
pub fn grad(a: &[f64], n: usize, p: i32, m: i32) -> f64 {
    let at = |i: i32| a.get(usize::try_from(i).unwrap_or(usize::MAX)).copied().unwrap_or(f64::NAN);
    if p >= 0 && m >= 0 {
        0.5 * (at(p) - at(m))
    } else if p >= 0 {
        at(p) - a.get(n).copied().unwrap_or(f64::NAN)
    } else if m >= 0 {
        a.get(n).copied().unwrap_or(f64::NAN) - at(m)
    } else {
        0.0
    }
}

/// The wall-function cells: their normals, distances, links and reference points.
#[derive(Clone, Debug, Default)]
pub struct Wall {
    pub cell: Vec<i32>,
    /// the wall normal into the wall, three per cell
    pub n: Vec<f64>,
    pub d: Vec<f64>,
    pub part: Vec<u8>,
    pub utau: Vec<f64>,
    pub yplus: Vec<f64>,
    pub us: Vec<f64>,
    pub uw: Vec<f64>,
    pub start: Vec<i32>,
    pub lin: Vec<i32>,
    pub c: Vec<i8>,
    pub fac: Vec<f64>,
    pub ref_idx: Vec<i32>,
    pub ref_w: Vec<f64>,
}

/// The options of `attachSA`.
#[derive(Clone, Debug)]
pub struct SaOpts {
    /// molecular viscosity, lattice units
    pub nu: f64,
    /// ν̃ at inflows; SA's free-stream value 3ν by default
    pub nu_in: Option<f64>,
    /// initial ν̃ (default `nu_in`)
    pub nt0: Option<f64>,
    /// model update interval in steps (2)
    pub every: usize,
    /// per-cell ν̃ for cells next to an inflow (overrides `nu_in`)
    pub inflow: Option<Vec<f64>>,
    /// under-relaxation of the wall slip (0.2)
    pub relax: f64,
    pub feedback: bool,
    pub reference: bool,
}
impl SaOpts {
    pub fn new(nu: f64) -> SaOpts {
        SaOpts { nu, nu_in: None, nt0: None, every: 2, inflow: None, relax: 0.2, feedback: true, reference: false }
    }
}

/// The model object (`S.turb`).
#[derive(Clone, Debug)]
pub struct Sa {
    pub nu: f64,
    pub nu_in: f64,
    pub every: usize,
    pub relax: f64,
    /// face neighbours: ≥ 0 a fluid cell, −1 wall, −2 inflow (ν̃ = nuIn), −3 zero gradient (outlet, slip)
    pub nb6: Vec<i32>,
    pub wall_of: Vec<i32>,
    pub wall: Wall,
    pub dist: Vec<f64>,
    pub dt: f64,
    pub inflow: Option<Vec<f64>>,
    pub nt: Vec<f64>,
    pub nt_new: Vec<f64>,
    pub updates: usize,
    pub feedback: bool,
    pub reference: bool,
}

/// `attachSA(S, opts)`: attach the SA model to a state made with `eddy: true`. Sets the state's eddy viscosity, `nueff` and (with
/// feedback) the wall slots and stresses. Errors with the JS's text when the state has no eddy viscosity.
pub fn attach_sa(s: &mut State, o: &SaOpts) -> Result<Sa, String> {
    if s.nut.is_none() {
        return Err("The flow state has no eddy viscosity (make it with eddy: true).".to_string());
    }
    let nu = o.nu;
    let nu_in = o.nu_in.unwrap_or(3.0 * nu);
    let nf = s.lat.nf;
    let g = nf * Q;
    let l = &s.lat.links;
    let nbo = &s.lat.nbo;
    // face neighbours
    let mut nb6 = vec![0i32; nf * 6];
    for n in 0..nf {
        for q in 1..=6 {
            let e = nbo[n * Q + OPP[q]] as i64;
            let v = if e < g as i64 {
                (e / Q as i64) as i32
            } else {
                let kd = l.kind[(e - g as i64) as usize];
                if kd == K_WALL || kd == K_BOUZIDI {
                    -1
                } else if kd == K_VEL {
                    -2
                } else {
                    -3
                }
            };
            nb6[n * 6 + q - 1] = v;
        }
    }
    // wall-function cells: wall normal (into the wall), wall distance, and the reference point one cell further out
    let mut lin_index = vec![-1i32; l.n];
    for (m, k) in s.lin.k.iter().enumerate() {
        lin_index[*k as usize] = m as i32;
    }
    let mut wall_of = vec![-1i32; nf];
    let (mut wc, mut wn, mut wd, mut wpart): (Vec<i32>, Vec<f64>, Vec<f64>, Vec<u8>) = (vec![], vec![], vec![], vec![]);
    let mut ws: Vec<i32> = vec![0];
    let (mut wl_lin, mut wl_c, mut wl_fac): (Vec<i32>, Vec<i8>, Vec<f64>) = (vec![], vec![], vec![]);
    for n in 0..nf {
        let (mut mx, mut my, mut mz) = (0.0f64, 0.0f64, 0.0f64);
        let mut part = 0u8;
        let mut ks: Vec<usize> = vec![];
        let mut ns: Vec<Option<[f64; 3]>> = vec![];
        for q in 1..Q {
            let e = nbo[n * Q + q] as i64;
            if e < g as i64 {
                continue;
            }
            let k = (e - g as i64) as usize;
            let kd = l.kind[k];
            if kd != K_WALL && kd != K_BOUZIDI {
                continue;
            }
            // the surface normal where the link meets the wall (into the solid), else the link direction −c_q
            let cl = js::hypot3(f64::from(CX[q]), f64::from(CY[q]), f64::from(CZ[q]));
            let nn: [f64; 3] = if l.wn.len() >= 3 * (k + 1) {
                [f64::from(l.wn[3 * k]), f64::from(l.wn[3 * k + 1]), f64::from(l.wn[3 * k + 2])]
            } else {
                [f64::NAN; 3]
            };
            let known = nn[0].is_finite();
            ks.push(k);
            ns.push(if known { Some(nn) } else { None });
            if l.force[k] != 0 {
                part = 1;
            }
            let (a, b, c) =
                if known { (nn[0], nn[1], nn[2]) } else { (-f64::from(CX[q]) / cl, -f64::from(CY[q]) / cl, -f64::from(CZ[q]) / cl) };
            mx += W[q] * a;
            my += W[q] * b;
            mz += W[q] * c;
        }
        if ks.is_empty() {
            continue;
        }
        let ml = js::hypot3(mx, my, mz);
        let m = if ml > 1e-12 { [mx / ml, my / ml, mz / ml] } else { [0.0, 0.0, 0.0] };
        let ns: Vec<[f64; 3]> = ns.into_iter().map(|v| v.unwrap_or(m)).collect();
        let (mut sw, mut sd, mut dmin) = (0.0f64, 0.0f64, f64::INFINITY);
        for (i, &k) in ks.iter().enumerate() {
            let q = l.dir[k] as usize;
            let nn = ns[i];
            let wdk = l.wd.get(k).copied().filter(|v| v.is_finite());
            let qt = match wdk {
                Some(v) => v,
                None if l.kind[k] == K_BOUZIDI => l.a[k],
                None => 0.5,
            };
            let cn = -(f64::from(CX[q]) * nn[0] + f64::from(CY[q]) * nn[1] + f64::from(CZ[q]) * nn[2]); // c_o . n, c_o = −c_q towards the wall
            let dk = qt * cn; // node-to-wall distance along the normal by this link
            if cn > 0.3 {
                sw += W[q] * cn;
                sd += W[q] * cn * dk;
            }
            if dk > 0.0 {
                dmin = js::min(dmin, dk);
            }
            let li = lin_index[k];
            if li < 0 {
                continue;
            }
            // the moving-wall term of this link per unit wall velocity: Ladd's 6 w_i (Bouzidi's q ≥ ½ form divides it by 2q)
            wl_lin.push(li);
            wl_c.extend([CX[q] as i8, CY[q] as i8, CZ[q] as i8]);
            wl_fac.push(6.0 * W[q] * if l.kind[k] == K_BOUZIDI && l.a[k] >= 0.5 { 1.0 / (2.0 * l.a[k]) } else { 1.0 });
        }
        wall_of[n] = wc.len() as i32;
        wc.push(n as i32);
        wn.extend(m);
        wd.push(js::max(
            0.05,
            if sw > 0.0 {
                sd / sw
            } else if dmin.is_finite() {
                dmin
            } else {
                0.5
            },
        ));
        wpart.push(part);
        ws.push(wl_lin.len() as i32);
    }
    let nw = wc.len();
    let mut wall = Wall {
        cell: wc,
        n: wn,
        d: wd,
        part: wpart,
        utau: vec![0.0; nw],
        yplus: vec![0.0; nw],
        us: vec![0.0; nw],
        uw: vec![0.0; 3 * nw],
        start: ws,
        lin: wl_lin,
        c: wl_c,
        fac: wl_fac,
        ref_idx: vec![-1; 8 * nw],
        ref_w: vec![0.0; 8 * nw],
    };
    // reference point x + 1·(−m): trilinear over the fluid cells around it (renormalised; periodic sides wrap)
    let per = s.lat.periodic;
    let dims = [s.lat.nx as i64, s.lat.ny as i64, s.lat.nz as i64];
    for w in 0..nw {
        let c = wall.cell[w] as i64;
        let ijk = [c % dims[0], (c / dims[0]) % dims[1], c / (dims[0] * dims[1])];
        let p: Vec<f64> = (0..3).map(|a| ijk[a] as f64 - wall.n[3 * w + a]).collect();
        let b0: Vec<f64> = p.iter().map(|v| v.floor()).collect();
        let fr: Vec<f64> = (0..3).map(|a| p[a] - b0[a]).collect();
        let mut wsum = 0.0;
        let mut o = 8 * w;
        for cn in 0..8usize {
            let mut id = [0i64; 3];
            for a in 0..3 {
                let mut v = b0[a] as i64 + ((cn >> a) & 1) as i64;
                if per[a] {
                    v = ((v % dims[a]) + dims[a]) % dims[a];
                }
                id[a] = v;
            }
            if (0..3).any(|a| id[a] < 0 || id[a] >= dims[a]) {
                continue;
            }
            let fi = s.lat.index[(id[0] + dims[0] * (id[1] + dims[1] * id[2])) as usize];
            if fi < 0 {
                continue;
            }
            let wt = (0..3).fold(1.0, |acc, a| acc * if (cn >> a) & 1 == 1 { fr[a] } else { 1.0 - fr[a] });
            if wt <= 1e-12 {
                continue;
            }
            wall.ref_idx[o] = fi;
            wall.ref_w[o] = wt;
            wsum += wt;
            o += 1;
        }
        for k in 8 * w..o {
            wall.ref_w[k] /= wsum;
        }
        if o == 8 * w {
            // nothing around: the cell itself
            wall.ref_idx[o] = c as i32;
            wall.ref_w[o] = 1.0;
        }
    }
    let dist = wall_distance(s, &wall);
    let start = o.nt0.unwrap_or(nu_in);
    let nt = vec![start; nf];
    let sa = Sa {
        nu,
        nu_in,
        every: o.every,
        relax: o.relax,
        nb6,
        wall_of: wall_of.clone(),
        wall,
        dist,
        dt: o.every as f64,
        inflow: o.inflow.clone(),
        nt: nt.clone(),
        nt_new: nt,
        updates: 0,
        feedback: o.feedback,
        reference: o.reference,
    };
    let nut: Vec<f64> = (0..nf).map(|n| sa.nt[n] * fv1(sa.nt[n] / nu)).collect();
    if s.nueff.is_none() {
        s.nueff = Some(nut.clone());
    }
    s.nut = Some(nut);
    if o.feedback {
        s.wall_slot = Some(wall_of);
        s.wall_stress = Some(vec![0.0; 6 * nw]);
    }
    Ok(sa)
}

/// `wallDistance(lat, wall)`: wall distance for every fluid cell: nearest wall point propagated over the lattice links (Dijkstra on the
/// true distance).
fn wall_distance(s: &State, wall: &Wall) -> Vec<f64> {
    let nf = s.lat.nf;
    let g = (nf * Q) as i64;
    let nbo = &s.lat.nbo;
    let nw = wall.cell.len();
    let mut dist = vec![1e30f64; nf];
    if nw == 0 {
        return dist;
    }
    let (mut vx, mut vy, mut vz) = (vec![0.0f64; nf], vec![0.0f64; nf], vec![0.0f64; nf]);
    // binary heap of (distance, cell)
    let mut hk: Vec<f64> = Vec::new();
    let mut hv: Vec<i32> = Vec::new();
    let mut hn = 0usize;
    let push = |hk: &mut Vec<f64>, hv: &mut Vec<i32>, hn: &mut usize, k: f64, v: i32| {
        if *hn == hk.len() {
            hk.push(0.0);
            hv.push(0);
        }
        let mut i = *hn;
        *hn += 1;
        while i > 0 {
            let p = (i - 1) >> 1;
            if hk[p] <= k {
                break;
            }
            hk[i] = hk[p];
            hv[i] = hv[p];
            i = p;
        }
        hk[i] = k;
        hv[i] = v;
    };
    let pop = |hk: &mut Vec<f64>, hv: &mut Vec<i32>, hn: &mut usize| -> i32 {
        let v = hv[0];
        *hn -= 1;
        let (k, vl) = (hk[*hn], hv[*hn]);
        let mut i = 0usize;
        loop {
            let mut c = 2 * i + 1;
            if c >= *hn {
                break;
            }
            if c + 1 < *hn && hk[c + 1] < hk[c] {
                c += 1;
            }
            if hk[c] >= k {
                break;
            }
            hk[i] = hk[c];
            hv[i] = hv[c];
            i = c;
        }
        hk[i] = k;
        hv[i] = vl;
        v
    };
    for w in 0..nw {
        let n = wall.cell[w] as usize;
        let d = wall.d[w];
        dist[n] = d;
        vx[n] = d * wall.n[3 * w];
        vy[n] = d * wall.n[3 * w + 1];
        vz[n] = d * wall.n[3 * w + 2];
        push(&mut hk, &mut hv, &mut hn, d, n as i32);
    }
    let mut done = vec![false; nf];
    while hn > 0 {
        let n = pop(&mut hk, &mut hv, &mut hn) as usize;
        if done[n] {
            continue;
        }
        done[n] = true;
        for q in 1..Q {
            let e = nbo[n * Q + OPP[q]] as i64; // neighbour m = n + c_q
            if e >= g {
                continue;
            }
            let m = (e / Q as i64) as usize;
            if done[m] {
                continue;
            }
            let (ax, ay, az) = (vx[n] - f64::from(CX[q]), vy[n] - f64::from(CY[q]), vz[n] - f64::from(CZ[q]));
            let d = js::hypot3(ax, ay, az);
            if d < dist[m] - 1e-12 {
                dist[m] = d;
                vx[m] = ax;
                vy[m] = ay;
                vz[m] = az;
                push(&mut hk, &mut hv, &mut hn, d, m as i32);
            }
        }
    }
    dist
}

fn at(a: &[f64], i: i32) -> f64 {
    a.get(usize::try_from(i).unwrap_or(usize::MAX)).copied().unwrap_or(f64::NAN)
}

/// `updateSlab(T, S, sl)`: the model on a slab of cells, every `every` lattice steps: the wall-function cells (u_τ, ν̃ = κu_τy, the
/// slip terms of their wall links), then the SA equation in the other cells (new ν̃ into `nt_new`, ν_t into the state's `nut`).
pub fn update_slab(t: &mut Sa, s: &mut State, sl: &Slab) {
    let c = sa_const();
    let (cb1, sigma, cb2, kappa, cw1, cw2, cw3, cv1, cv2, cv3) = (c.cb1, c.sigma, c.cb2, c.kappa, c.cw1, c.cw2, c.cw3, c.cv1, c.cv2, c.cv3);
    let k2 = kappa * kappa;
    let cw36 = js::pow(cw3, 6.0);
    let cv13 = js::pow(cv1, 3.0);
    let isg = 1.0 / sigma;
    let do_sa = s.step % t.every == 0;
    let nu0 = (s.tau - 0.5) / 3.0;
    if !do_sa {
        return;
    }
    let nu = t.nu;
    let dt = t.dt;
    let nut_slot = s.nut.take();
    let Some(mut nut) = nut_slot else { return };
    let mut la = std::mem::take(&mut s.lin.a);
    // the face value of a neighbour: a fluid cell's, the inflow's (per-cell profile or nuIn), else the cell's own
    let val = |nt: &[f64], inflow: &Option<Vec<f64>>, nu_in: f64, j: i32, own: f64, cell: usize| -> f64 {
        if j >= 0 {
            at(nt, j)
        } else if j == -2 {
            match inflow {
                Some(v) => v.get(cell).copied().unwrap_or(f64::NAN),
                None => nu_in,
            }
        } else {
            own
        }
    };
    for n in sl.n0..sl.n1 {
        let w = t.wall_of[n];
        if w >= 0 {
            let w = w as usize;
            // wall function: u_τ from Spalding's law at the cell's true wall distance, ν̃ = κu_τy, and the slip velocity on its
            // wall links that makes the lattice's wall stress (ν + ν_t)(U − u_s)/y equal τ_w = ρu_τ²
            let (mx, my, mz, y) = (t.wall.n[3 * w], t.wall.n[3 * w + 1], t.wall.n[3 * w + 2], t.wall.d[w]);
            let (u0, u1, u2) = (s.ux[n], s.uy[n], s.uz[n]);
            let un = u0 * mx + u1 * my + u2 * mz;
            let (t0, t1, t2) = (u0 - un * mx, u1 - un * my, u2 - un * mz);
            let uu = js::hypot3(t0, t1, t2);
            // u_τ from the wall law at the reference point one cell further out, or at the cell itself
            let ut = if t.reference {
                let (mut r0, mut r1, mut r2) = (0.0, 0.0, 0.0);
                for k in 8 * w..8 * w + 8 {
                    let ci = t.wall.ref_idx[k];
                    if ci < 0 {
                        break;
                    }
                    let wt = t.wall.ref_w[k];
                    let ci = ci as usize;
                    r0 += wt * s.ux[ci];
                    r1 += wt * s.uy[ci];
                    r2 += wt * s.uz[ci];
                }
                let rn = r0 * mx + r1 * my + r2 * mz;
                let ur = js::hypot3(r0 - rn * mx, r1 - rn * my, r2 - rn * mz);
                friction_velocity(ur, y + 1.0, nu, t.wall.utau[w])
            } else {
                friction_velocity(uu, y, nu, t.wall.utau[w])
            };
            t.wall.utau[w] = ut;
            t.wall.yplus[w] = y * ut / nu;
            let v = kappa * ut * y;
            let chi = v / nu;
            let c3 = chi * chi * chi;
            let nt1 = v * c3 / (c3 + cv13);
            t.nt_new[n] = v;
            nut[n] = nt1;
            // the cell's viscosity as the lattice used it (the stabilizer may have raised it above ν_t)
            let ne = match &s.nueff {
                Some(e) => js::max(nt1, e[n]),
                None => nt1,
            };
            let mut us;
            if t.feedback && uu > 1e-300 {
                // feedback: move the slip until the cell's own shear stress (from Π^neq) is τ_w — whatever the staircase does
                let (e0, e1, e2) = (t0 / uu, t1 / uu, t2 / uu);
                let o = 6 * w;
                let st = s.wall_stress.as_deref().unwrap_or(&[]);
                let g = |i: usize| st.get(i).copied().unwrap_or(f64::NAN);
                let snt = mx * (g(o) * e0 + g(o + 3) * e1 + g(o + 4) * e2)
                    + my * (g(o + 3) * e0 + g(o + 1) * e1 + g(o + 5) * e2)
                    + mz * (g(o + 4) * e0 + g(o + 5) * e1 + g(o + 2) * e2);
                us = t.wall.us[w] - (snt + s.rho[n] * ut * ut) * y / (nu0 + ne);
            } else if uu > 0.0 {
                us = uu - ut * ut * y / (nu0 + ne);
            } else {
                us = 0.0;
            }
            us = js::min(uu, js::max(0.0, us));
            // under-relaxed: the slip follows the cell's speed with a lag, which keeps the coupling from ringing at staircase cells
            us = t.wall.us[w] + t.relax * (us - t.wall.us[w]);
            t.wall.us[w] = us;
            let sc = if uu > 1e-300 { us / uu } else { 0.0 };
            t.wall.uw[3 * w] = sc * t0;
            t.wall.uw[3 * w + 1] = sc * t1;
            t.wall.uw[3 * w + 2] = sc * t2;
            for m in t.wall.start[w] as usize..t.wall.start[w + 1] as usize {
                let ci = |k: usize| f64::from(t.wall.c[3 * m + k]);
                la[t.wall.lin[m] as usize] = t.wall.fac[m] * sc * (ci(0) * t0 + ci(1) * t1 + ci(2) * t2);
            }
            continue;
        }
        let b = n * 6;
        let v = t.nt[n];
        let nb = |i: usize| t.nb6[b + i];
        let (xp, xm, yp, ym, zp, zm) = (nb(0), nb(1), nb(2), nb(3), nb(4), nb(5));
        // vorticity magnitude
        let wx = grad(&s.uz, n, yp, ym) - grad(&s.uy, n, zp, zm);
        let wy = grad(&s.ux, n, zp, zm) - grad(&s.uz, n, xp, xm);
        let wz = grad(&s.uy, n, xp, xm) - grad(&s.ux, n, yp, ym);
        let om = js::hypot3(wx, wy, wz);
        // advection (MUSCL, minmod) and diffusion over the three axes
        let (mut adv, mut dif, mut gsq) = (0.0f64, 0.0f64, 0.0f64);
        for a in 0..3usize {
            let (p, m) = (t.nb6[b + 2 * a], t.nb6[b + 2 * a + 1]);
            let ua: &[f64] = match a {
                0 => &s.ux,
                1 => &s.uy,
                _ => &s.uz,
            };
            let vp = val(&t.nt, &t.inflow, t.nu_in, p, v, n);
            let vm = val(&t.nt, &t.inflow, t.nu_in, m, v, n);
            let upp = if p >= 0 { val(&t.nt, &t.inflow, t.nu_in, t.nb6[6 * p as usize + 2 * a], vp, p as usize) } else { vp };
            let vmm = if m >= 0 { val(&t.nt, &t.inflow, t.nu_in, t.nb6[6 * m as usize + 2 * a + 1], vm, m as usize) } else { vm };
            let uc = ua[n];
            let ur = if p >= 0 { 0.5 * (uc + at(ua, p)) } else { uc };
            let ul = if m >= 0 { 0.5 * (uc + at(ua, m)) } else { uc };
            let fr = if ur > 0.0 { v + 0.5 * minmod(v - vm, vp - v) } else { vp - 0.5 * minmod(vp - v, upp - vp) };
            let fl = if ul > 0.0 { vm + 0.5 * minmod(vm - vmm, v - vm) } else { v - 0.5 * minmod(v - vm, vp - v) };
            adv += ur * (fr - v) - ul * (fl - v);
            // zero-gradient sides carry no diffusive flux; the inflow side is a Dirichlet value half a cell out (taken at one)
            let dr = if p == -3 { 0.0 } else { (nu + 0.5 * (v + vp)) * (vp - v) };
            let dl = if m == -3 { 0.0 } else { (nu + 0.5 * (v + vm)) * (v - vm) };
            dif += dr - dl;
            let gg = 0.5 * (vp - vm);
            gsq += gg * gg;
        }
        let d = t.dist[n];
        let d2 = d * d;
        let chi = v / nu;
        let c3 = chi * chi * chi;
        let f1 = c3 / (c3 + cv13);
        let f2 = 1.0 - chi / (1.0 + chi * f1);
        let sb = v * f2 / (k2 * d2);
        let st = if sb >= -cv2 * om { om + sb } else { om + om * (cv2 * cv2 * om + cv3 * sb) / ((cv3 - 2.0 * cv2) * om - sb) };
        let mut r = if st > 1e-30 { v / (st * k2 * d2) } else { 10.0 };
        if r > 10.0 {
            r = 10.0;
        }
        let gr = r + cw2 * (js::pow(r, 6.0) - r);
        let fw = gr * js::pow((1.0 + cw36) / (js::pow(gr, 6.0) + cw36), 1.0 / 6.0);
        let rhs = cb1 * st * v - adv + isg * (dif + cb2 * gsq);
        let mut vn = (v + dt * rhs) / (1.0 + dt * cw1 * fw * v / d2);
        if !(vn > 0.0) {
            vn = 0.0;
        }
        t.nt_new[n] = vn;
        let cn = vn / nu;
        let cn3 = cn * cn * cn;
        nut[n] = vn * cn3 / (cn3 + cv13);
    }
    s.lin.a = std::mem::take(&mut la);
    s.nut = Some(nut);
}

/// `swap(T, S)`: after every slab's update: ν̃ ← new, and the next pseudo-time step from the advection and diffusion limits.
pub fn swap(t: &mut Sa, s: &State) {
    if s.step % t.every != 0 {
        return;
    }
    std::mem::swap(&mut t.nt, &mut t.nt_new);
    t.updates += 1;
    if t.updates % 20 == 1 {
        let (mut vmax, mut umax) = (0.0f64, 0.0f64);
        for n in 0..t.nt.len() {
            if t.nt[n] > vmax {
                vmax = t.nt[n];
            }
            let sp = js::abs(s.ux[n]) + js::abs(s.uy[n]) + js::abs(s.uz[n]);
            if sp > umax {
                umax = sp;
            }
        }
        t.dt = js::max(0.05, js::min(js::min(t.every as f64, 0.5 / js::max(umax, 1e-9)), 0.8 * sa_const().sigma / (6.0 * (t.nu + vmax))));
    }
}

/// `step(S)` of flow.js with the model attached: the kernel over every cell, the model's update, then `endStep` (the model's swap, then
/// the swap of populations and the count).
pub fn step_turb(s: &mut State, t: &mut Sa) {
    let sl = s.whole;
    step_slab(s, &sl);
    update_slab(t, s, &sl);
    swap(t, s);
    end_step(s);
}

/// What `wallStats` answers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WallStats {
    pub cells: usize,
    pub min: f64,
    pub max: f64,
    pub mean: f64,
    pub p05: f64,
    pub p50: f64,
    pub p95: f64,
    pub below: f64,
    pub above: f64,
}

/// `wallStats(T)`: first-cell y⁺ over the wall-function cells (min, max, mean, 5th/50th/95th percentiles) and the share of cells below
/// / above `YPLUS_RANGE`; None when there are no wall cells.
pub fn wall_stats(t: &Sa) -> Option<WallStats> {
    let n = t.wall.cell.len();
    if n == 0 {
        return None;
    }
    let mut y = t.wall.yplus.clone();
    y.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let (mut sum, mut lo, mut hi) = (0.0, 0usize, 0usize);
    for v in &y {
        sum += v;
        if *v < YPLUS_RANGE[0] {
            lo += 1;
        } else if *v > YPLUS_RANGE[1] {
            hi += 1;
        }
    }
    let pct = |p: f64| y[(n - 1).min((p * n as f64).floor() as usize)];
    Some(WallStats {
        cells: n,
        min: y[0],
        max: y[n - 1],
        mean: sum / n as f64,
        p05: pct(0.05),
        p50: pct(0.5),
        p95: pct(0.95),
        below: lo as f64 / n as f64,
        above: hi as f64 / n as f64,
    })
}

/// `wallForceCorrection(T, S)`: the correction that makes the momentum-exchange force Galilean invariant on wall links that carry a
/// slip velocity u_w (Wen et al. 2014). Lattice force per step; add to `boundaryStats`' force.
pub fn wall_force_correction(t: &Sa, s: &State) -> [f64; 3] {
    let w2 = &t.wall;
    let g = s.lat.nf * Q;
    let mut f = [0.0f64; 3];
    for w in 0..w2.cell.len() {
        if w2.part[w] == 0 {
            continue;
        }
        let mut d = 0.0;
        for m in w2.start[w] as usize..w2.start[w + 1] as usize {
            let li = w2.lin[m] as usize;
            d += s.src[g + s.lin.k[li] as usize] - s.src[s.lin.o1[li] as usize];
        }
        f[0] += w2.uw[3 * w] * d;
        f[1] += w2.uw[3 * w + 1] * d;
        f[2] += w2.uw[3 * w + 2] * d;
    }
    f
}
