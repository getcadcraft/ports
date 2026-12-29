//! flow.js (0.17.0) — laminar, incompressible, isothermal, Newtonian flow on a voxel lattice (DOM-free): the lattice Boltzmann method,
//! D3Q19, two-relaxation-time collision (Ginzburg's magic Λ = 3/16) on a sparse list of fluid cells, pull streaming, link-wise
//! boundaries (halfway bounce-back, Bouzidi–Firdaouss–Lallemand interpolation with a local mass correction, moving wall, pressure by
//! anti-bounce-back, slip), momentum-exchange forces, boundary mass bookkeeping, steady-state time stepping, lattice units
//! from physical ones, and the field tracing (velocity sampling, streamlines, slices).
//!
//! The arithmetic is the JS's, term for term and in the same order, so a run is the same to rounding. What is not here: the turbulence
//! model's hook (`S.turb`, flow-turb.js) and the worker-pool hook (`S.par`, flow-par.js): they belong to those modules; `step` runs
//! the plain kernel (and `collide_eddy` when the state has an eddy viscosity).

use crate::i18n::{F, t};
use crate::js;

/// Lattice directions (D3Q19: rest, 6 faces, 12 edges; i odd ↔ i + 1 opposite).
pub const CX: [i32; 19] = [0, 1, -1, 0, 0, 0, 0, 1, -1, 1, -1, 1, -1, 1, -1, 0, 0, 0, 0];
pub const CY: [i32; 19] = [0, 0, 0, 1, -1, 0, 0, 1, -1, -1, 1, 0, 0, 0, 0, 1, -1, 1, -1];
pub const CZ: [i32; 19] = [0, 0, 0, 0, 0, 1, -1, 0, 0, 0, 0, 1, -1, -1, 1, 1, -1, -1, 1];
/// Weights: 1/3, 1/18 (6 faces), 1/36 (12 edges).
pub const W: [f64; 19] = [
    1.0 / 3.0,
    1.0 / 18.0,
    1.0 / 18.0,
    1.0 / 18.0,
    1.0 / 18.0,
    1.0 / 18.0,
    1.0 / 18.0,
    1.0 / 36.0,
    1.0 / 36.0,
    1.0 / 36.0,
    1.0 / 36.0,
    1.0 / 36.0,
    1.0 / 36.0,
    1.0 / 36.0,
    1.0 / 36.0,
    1.0 / 36.0,
    1.0 / 36.0,
    1.0 / 36.0,
    1.0 / 36.0,
];
/// The opposite direction of each.
pub const OPP: [usize; 19] = [0, 2, 1, 4, 3, 6, 5, 8, 7, 10, 9, 12, 11, 14, 13, 16, 15, 18, 17];
pub const Q: usize = 19;
pub const MAGIC: f64 = 3.0 / 16.0;
pub const AIR_T: f64 = 293.15;
pub const BULK_OMEGA: f64 = 1.0;
pub const OMEGA_MINUS: f64 = 1.8;

pub const K_WALL: u8 = 1;
pub const K_BOUZIDI: u8 = 2;
pub const K_VEL: u8 = 3;
pub const K_PRES: u8 = 4;
pub const K_SLIP: u8 = 5;

// ------------------------------------------------------------------------------------------- fluids

/// `sutherlandAir(T)`: the viscosity of air (Pa·s) at T kelvin, Sutherland's law.
pub fn sutherland_air(t_k: f64) -> f64 {
    1.716e-5 * (t_k / 273.15).powf(1.5) * (273.15 + 110.4) / (t_k + 110.4)
}

/// One of `FLUIDS`: id, the catalog key of its name, density (kg/m³) and viscosity (Pa·s).
#[derive(Debug, Clone, PartialEq)]
pub struct Fluid {
    pub id: &'static str,
    pub name_key: &'static str,
    pub density: f64,
    pub viscosity: f64,
}

/// `FLUIDS`: air (20 °C, 101.325 kPa: ideal gas density, Sutherland viscosity to four digits) and water (IAPWS).
pub fn fluids() -> Vec<Fluid> {
    vec![
        Fluid {
            id: "air",
            name_key: "study.flow.fluid.air",
            density: js::fixed_num(101325.0 / (287.05 * AIR_T), 4),
            viscosity: precision_num(sutherland_air(AIR_T), 4),
        },
        Fluid { id: "water", name_key: "study.flow.fluid.water", density: 998.21, viscosity: 1.0016e-3 },
    ]
}

/// `+x.toPrecision(p)`.
fn precision_num(x: f64, p: usize) -> f64 {
    js::str_num(&js::to_precision(x, p))
}

/// `fluidById(id)`.
pub fn fluid_by_id(id: &str) -> Option<Fluid> {
    fluids().into_iter().find(|f| f.id == id)
}

impl Fluid {
    /// The fluid's name in the catalog language (`get name()`).
    pub fn name(&self) -> String {
        t(self.name_key, &[])
    }
}

// ------------------------------------------------------------------------------------------- the lattice

/// The kind of a boundary group.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GroupType {
    Wall,
    Velocity,
    Pressure,
    Slip,
}

/// One boundary group (index ≥ 1 of `groups`): its type and what the type needs.
#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    pub ty: GroupType,
    pub u: Option<[f64; 3]>,
    pub rho: f64,
    pub axis: Option<usize>,
    pub force: bool,
}

/// What `wallGroup(cell, i)` answers for a link from a fluid cell towards a solid one: a group (`g` ≥ 1 when it names one), the wall
/// distance fraction `q`, the true distance `d`, and the surface normal `n` (into the solid).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct WallHit {
    pub g: Option<f64>,
    pub q: Option<f64>,
    pub d: Option<f64>,
    pub n: Option<[f64; 3]>,
}

/// `wallGroup(cell, i)`.
pub type WallFn<'a> = &'a dyn Fn(usize, usize) -> Option<WallHit>;
/// `profile(g, x, y, z)`.
pub type ProfileFn<'a> = &'a dyn Fn(usize, i64, i64, i64) -> Option<[f64; 3]>;

/// `dom` of `buildLattice`: the classification of the cells and the groups.
pub struct Domain<'a> {
    pub nx: usize,
    pub ny: usize,
    pub nz: usize,
    /// −1 solid/outside, 0 fluid, g ≥ 1 a boundary cell of group g.
    pub kind: Vec<i32>,
    pub periodic: [bool; 3],
    pub groups: Vec<Option<Group>>,
    pub wall_group: Option<WallFn<'a>>,
    pub profile: Option<ProfileFn<'a>>,
}

/// The boundary links, in cell order.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Links {
    pub kind: Vec<u8>,
    pub cell: Vec<i32>,
    pub dir: Vec<u8>,
    pub a: Vec<f64>,
    pub src: Vec<i32>,
    pub g: Vec<i32>,
    pub force: Vec<u8>,
    pub n: usize,
    /// Wall links: the true distance fraction (NaN: not known) …
    pub wd: Vec<f64>,
    /// … and the surface normal (three per link, NaN: not known; stored as 32-bit floats as the JS does).
    pub wn: Vec<f32>,
}

/// What `buildLattice` returns.
#[derive(Debug, Clone, PartialEq)]
pub struct Lattice {
    pub nx: usize,
    pub ny: usize,
    pub nz: usize,
    pub nf: usize,
    pub cells: Vec<i32>,
    pub index: Vec<i32>,
    pub nbo: Vec<i32>,
    pub bulk: Vec<u8>,
    pub links: Links,
    /// How many groups there are (`groups.length`).
    pub groups: usize,
    pub ncell: usize,
    pub periodic: [bool; 3],
    /// `lattice.massFix` (false = the local mass correction is off).
    pub mass_fix: bool,
}

/// `findDir(x, y, z)`: the direction with these components, −1 when there is none.
pub fn find_dir(x: i32, y: i32, z: i32) -> i32 {
    for q in 0..Q {
        if CX[q] == x && CY[q] == y && CZ[q] == z {
            return q as i32;
        }
    }
    -1
}

fn wrap(v: i64, n: i64, p: bool) -> i64 {
    if v >= 0 && v < n {
        v
    } else if p {
        (v + n) % n
    } else {
        -1
    }
}

/// `buildLattice(dom)`: the lattice from a cell classification. Errors: no fluid cell, or a boundary cell that names no group.
pub fn build_lattice(dom: &Domain) -> Result<Lattice, String> {
    let (nx, ny, nz) = (dom.nx as i64, dom.ny as i64, dom.nz as i64);
    let per = dom.periodic;
    let ncell = dom.nx * dom.ny * dom.nz;
    let mut index = vec![-1i32; ncell];
    let mut nf = 0usize;
    for c in 0..ncell {
        if dom.kind.get(c).copied() == Some(0) {
            index[c] = nf as i32;
            nf += 1;
        }
    }
    if nf == 0 {
        return Err(t("study.flow.err.no_fluid_space", &[]));
    }
    let mut cells = vec![0i32; nf];
    for c in 0..ncell {
        if index[c] >= 0 {
            cells[index[c] as usize] = c as i32;
        }
    }
    let mut nbo = vec![0i32; nf * Q];
    let mut bulk = vec![0u8; nf];
    let mut l = Links::default();
    let cell_at = |i: i64, j: i64, k: i64| if i < 0 || j < 0 || k < 0 { -1 } else { i + nx * (j + ny * k) };
    let groups_n = dom.groups.len();
    for n in 0..nf {
        let c = cells[n] as i64;
        let i0 = c % nx;
        let j0 = ((c - i0) / nx) % ny;
        let k0 = (c - i0 - nx * j0) / (nx * ny);
        let mut is_bulk = 1u8;
        nbo[n * Q] = (n * Q) as i32;
        for q in 1..Q {
            // pull: the population moving along c_q arrives from x − c_q
            let si = wrap(i0 - CX[q] as i64, nx, per[0]);
            let sj = wrap(j0 - CY[q] as i64, ny, per[1]);
            let sk = wrap(k0 - CZ[q] as i64, nz, per[2]);
            let sc = cell_at(si, sj, sk);
            let sn = if sc >= 0 { index.get(sc as usize).copied().unwrap_or(-1) } else { -1 };
            if sn >= 0 {
                nbo[n * Q + q] = sn * Q as i32 + q as i32;
                continue;
            }
            is_bulk = 0;
            let sg = if sc >= 0 { dom.kind.get(sc as usize).copied().unwrap_or(-1) } else { -1 };
            let oq = OPP[q];
            let (mut lk, mut a, mut src, mut g, mut force) = (K_WALL, 0.5, -1i32, 0i32, 1u8);
            let mut wd = f64::NAN;
            let mut wn: Option<[f64; 3]> = None;
            if sg >= 1 {
                g = sg;
                let Some(gr) = dom.groups.get(g as usize).and_then(|x| x.as_ref()) else {
                    return Err("A boundary cell names no group.".to_string());
                };
                match gr.ty {
                    GroupType::Velocity => {
                        let u = dom
                            .profile
                            .and_then(|p| p(g as usize, i0 - CX[q] as i64, j0 - CY[q] as i64, k0 - CZ[q] as i64))
                            .or(gr.u)
                            .ok_or_else(|| "Cannot read properties of undefined (reading '0')".to_string())?;
                        lk = K_VEL;
                        a = 6.0 * W[q] * (CX[q] as f64 * u[0] + CY[q] as f64 * u[1] + CZ[q] as f64 * u[2]);
                        force = 0;
                    }
                    GroupType::Pressure => {
                        lk = K_PRES;
                        a = gr.rho;
                        force = 0;
                    }
                    GroupType::Slip => {
                        lk = K_SLIP;
                        force = 0;
                        // specular: the population arriving along c_q left x − (tangential part of c_q) along c_q mirrored in the normal axis
                        let mut tv = [CX[q], CY[q], CZ[q]];
                        let mut m = tv;
                        if let Some(ax) = gr.axis.filter(|x| *x < 3) {
                            tv[ax] = 0;
                            m[ax] = -m[ax];
                        }
                        let mi = find_dir(m[0], m[1], m[2]);
                        let xi = wrap(i0 - tv[0] as i64, nx, per[0]);
                        let xj = wrap(j0 - tv[1] as i64, ny, per[1]);
                        let xk = wrap(k0 - tv[2] as i64, nz, per[2]);
                        let xc = cell_at(xi, xj, xk);
                        let xn = if xc >= 0 { index.get(xc as usize).copied().unwrap_or(-1) } else { -1 };
                        src = if xn >= 0 && mi >= 0 { xn * Q as i32 + mi } else { -1 };
                    }
                    GroupType::Wall => {
                        lk = K_WALL;
                        force = u8::from(gr.force);
                    }
                }
            } else {
                // a solid (or outside) cell: the outgoing population ō = OPP[q] travels x → x + c_ō = x − c_q and hits a wall there
                let wg = if sc >= 0 { dom.wall_group.and_then(|f| f(c as usize, oq)) } else { None };
                if sc < 0 {
                    force = 0; // off the grid (tests' channel walls): a wall, not the part
                }
                if let Some(h) = wg {
                    wd = h.d.or(h.q).unwrap_or(f64::NAN);
                    wn = h.n;
                }
                match wg {
                    Some(h) if h.g.is_some_and(|x| x >= 1.0) => {
                        g = h.g.unwrap_or(0.0) as i32;
                        let Some(gr) = dom.groups.get(g as usize).and_then(|x| x.as_ref()) else {
                            return Err("Cannot read properties of undefined (reading 'type')".to_string());
                        };
                        match gr.ty {
                            GroupType::Velocity => {
                                let u = gr.u.ok_or_else(|| "Cannot read properties of undefined (reading '0')".to_string())?;
                                lk = K_VEL;
                                a = 6.0 * W[q] * (CX[q] as f64 * u[0] + CY[q] as f64 * u[1] + CZ[q] as f64 * u[2]);
                                force = 0;
                            }
                            GroupType::Pressure => {
                                lk = K_PRES;
                                a = gr.rho;
                                force = 0;
                            }
                            _ => {
                                lk = K_WALL;
                                force = u8::from(gr.force);
                            }
                        }
                    }
                    Some(h) if h.q.is_some_and(|x| js::abs(x - 0.5) > 1e-6) => {
                        let hq = h.q.unwrap_or(0.5);
                        lk = K_BOUZIDI;
                        a = js::min(1.0, js::max(1e-3, hq));
                        // the second fluid node behind x (x + c_q) for q < ½
                        let fi = wrap(i0 + CX[q] as i64, nx, per[0]);
                        let fj = wrap(j0 + CY[q] as i64, ny, per[1]);
                        let fk = wrap(k0 + CZ[q] as i64, nz, per[2]);
                        let fc = cell_at(fi, fj, fk);
                        let fnn = if fc >= 0 { index.get(fc as usize).copied().unwrap_or(-1) } else { -1 };
                        src = if fnn >= 0 { fnn * Q as i32 + oq as i32 } else { -1 };
                        if a < 0.5 && src < 0 {
                            lk = K_WALL;
                            a = 0.5;
                        }
                    }
                    _ => {}
                }
            }
            nbo[n * Q + q] = (nf * Q + l.kind.len()) as i32;
            l.kind.push(lk);
            l.cell.push(n as i32);
            l.dir.push(q as u8);
            l.a.push(a);
            l.src.push(src);
            l.g.push(g);
            l.force.push(force);
            l.wd.push(wd);
            let w3 = wn.unwrap_or([f64::NAN; 3]);
            l.wn.extend(w3.iter().map(|v| *v as f32));
        }
        bulk[n] = is_bulk;
    }
    l.n = l.kind.len();
    Ok(Lattice {
        nx: dom.nx,
        ny: dom.ny,
        nz: dom.nz,
        nf,
        cells,
        index,
        nbo,
        bulk,
        links: l,
        groups: groups_n,
        ncell,
        periodic: per,
        mass_fix: true,
    })
}

/// `incoming(lat, k, src, ux, uy, uz)`: the population arriving at a boundary link's node, from the post-collision populations `src`
/// (and the node velocity).
pub fn incoming(lat: &Lattice, k: usize, src: &[f64], ux: &[f64], uy: &[f64], uz: &[f64]) -> f64 {
    let l = &lat.links;
    let n = l.cell[k] as usize;
    let q = l.dir[k] as usize;
    let b = n * Q;
    let o = OPP[q];
    match l.kind[k] {
        K_WALL => src[b + o],
        K_BOUZIDI => {
            let qq = l.a[k];
            let fo = src[b + o];
            if qq < 0.5 {
                2.0 * qq * fo + (1.0 - 2.0 * qq) * src[l.src[k] as usize]
            } else {
                (fo + (2.0 * qq - 1.0) * src[b + q]) / (2.0 * qq)
            }
        }
        K_VEL => src[b + o] + l.a[k],
        K_PRES => {
            let (u0, u1, u2) = (ux[n], uy[n], uz[n]);
            let cu = CX[q] as f64 * u0 + CY[q] as f64 * u1 + CZ[q] as f64 * u2;
            -src[b + o] + 2.0 * W[q] * l.a[k] * (1.0 + 4.5 * cu * cu - 1.5 * (u0 * u0 + u1 * u1 + u2 * u2))
        }
        K_SLIP => {
            if l.src[k] >= 0 {
                src[l.src[k] as usize]
            } else {
                src[b + o]
            }
        }
        _ => src[b + o],
    }
}

// ------------------------------------------------------------------------------------------- the state

/// `linearLinks(...)`'s `bz`: the links that return mass to their node's rest population.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Bz {
    pub k: Vec<i32>,
    pub cell: Vec<i32>,
    pub own: Vec<i32>,
}
/// `linearLinks(...)`'s `lin`: every boundary link but the pressure ones as f = c1·src[o1] + c2·src[o2] + a.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Lin {
    pub k: Vec<i32>,
    pub cell: Vec<i32>,
    pub o1: Vec<i32>,
    pub o2: Vec<i32>,
    pub c1: Vec<f64>,
    pub c2: Vec<f64>,
    pub a: Vec<f64>,
}
/// A slab of the cell list for the per-step kernel: cells [n0, n1) and the ranges of the link lists that belong to them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Slab {
    pub n0: usize,
    pub n1: usize,
    pub l0: usize,
    pub l1: usize,
    pub b0: usize,
    pub b1: usize,
    pub p0: usize,
    pub p1: usize,
}

/// The solver state (`S`).
#[derive(Debug, Clone)]
pub struct State {
    pub lat: Lattice,
    pub src: Vec<f64>,
    pub dst: Vec<f64>,
    pub ux: Vec<f64>,
    pub uy: Vec<f64>,
    pub uz: Vec<f64>,
    pub rho: Vec<f64>,
    pub tau: f64,
    pub tau_minus: f64,
    pub wp: f64,
    pub wm: f64,
    pub magic: f64,
    pub step: usize,
    pub smagorinsky: f64,
    pub omega_minus: f64,
    pub nueff: Option<Vec<f64>>,
    pub wall_slot: Option<Vec<i32>>,
    pub wall_stress: Option<Vec<f64>>,
    pub nut: Option<Vec<f64>>,
    pub force: Option<[f64; 3]>,
    pub bz: Bz,
    pub corr: Vec<f64>,
    pub lin: Lin,
    pub prs: Vec<i32>,
    pub prs_cell: Vec<i32>,
    pub whole: Slab,
}

/// The options of `makeState`.
#[derive(Debug, Clone)]
pub struct StateOpts {
    pub tau: f64,
    pub u0: [f64; 3],
    pub magic: f64,
    pub eddy: bool,
    pub force: Option<[f64; 3]>,
    pub smagorinsky: f64,
}
impl StateOpts {
    pub fn new(tau: f64) -> StateOpts {
        StateOpts { tau, u0: [0.0; 3], magic: MAGIC, eddy: false, force: None, smagorinsky: 0.0 }
    }
}

/// `makeState(lat, opts)`.
pub fn make_state(lat: &Lattice, o: &StateOpts) -> Result<State, String> {
    if !(o.tau > 0.5) {
        return Err("The relaxation time must be above one half.".to_string());
    }
    let nf = lat.nf;
    let total = nf * Q + lat.links.n;
    let mut a = vec![0.0; total];
    let u0 = o.u0;
    let usq = u0[0].powi(2) + u0[1].powi(2) + u0[2].powi(2);
    for n in 0..nf {
        for q in 0..Q {
            let cu = CX[q] as f64 * u0[0] + CY[q] as f64 * u0[1] + CZ[q] as f64 * u0[2];
            a[n * Q + q] = W[q] * (1.0 + 3.0 * cu + 4.5 * cu * cu - 1.5 * usq);
        }
    }
    let tm = 0.5 + o.magic / (o.tau - 0.5);
    let (bz, corr, lin, prs, prs_cell) = linear_links(lat, o.eddy);
    let mut s = State {
        lat: lat.clone(),
        src: a,
        dst: vec![0.0; total],
        ux: vec![u0[0]; nf],
        uy: vec![u0[1]; nf],
        uz: vec![u0[2]; nf],
        rho: vec![1.0; nf],
        tau: o.tau,
        tau_minus: tm,
        wp: 1.0 / o.tau,
        wm: 1.0 / tm,
        magic: o.magic,
        step: 0,
        smagorinsky: o.smagorinsky,
        omega_minus: OMEGA_MINUS,
        nueff: None,
        wall_slot: None,
        wall_stress: None,
        nut: if o.eddy { Some(vec![0.0; nf]) } else { None },
        force: o.force.filter(|f| f.iter().any(|v| *v != 0.0 && !v.is_nan())),
        bz,
        corr,
        lin,
        prs,
        prs_cell,
        whole: Slab::default(),
    };
    s.whole = slab(&s, 0, nf);
    Ok(s)
}

/// `linearLinks(lat, allWalls)`: the link lists of the tight loops.
fn linear_links(lat: &Lattice, all_walls: bool) -> (Bz, Vec<f64>, Lin, Vec<i32>, Vec<i32>) {
    let l = &lat.links;
    let mut lin = Lin::default();
    let mut prs: Vec<i32> = Vec::new();
    for i in 0..l.n {
        let b = l.cell[i] as usize * Q;
        let q = l.dir[i] as usize;
        let own = (b + OPP[q]) as i32;
        let mut push = |o1: i32, o2: i32, c1: f64, c2: f64, a: f64| {
            lin.k.push(i as i32);
            lin.o1.push(o1);
            lin.o2.push(o2);
            lin.c1.push(c1);
            lin.c2.push(c2);
            lin.a.push(a);
        };
        match l.kind[i] {
            K_PRES => prs.push(i as i32),
            K_BOUZIDI => {
                let qq = l.a[i];
                if qq < 0.5 {
                    push(own, l.src[i], 2.0 * qq, 1.0 - 2.0 * qq, 0.0);
                } else {
                    push(own, (b + q) as i32, 1.0 / (2.0 * qq), (2.0 * qq - 1.0) / (2.0 * qq), 0.0);
                }
            }
            K_VEL => push(own, own, 1.0, 0.0, l.a[i]),
            K_SLIP => push(if l.src[i] >= 0 { l.src[i] } else { own }, own, 1.0, 0.0, 0.0),
            _ => push(own, own, 1.0, 0.0, 0.0),
        }
    }
    lin.cell = lin.k.iter().map(|i| l.cell[*i as usize]).collect();
    let mut bz = Bz::default();
    if lat.mass_fix {
        for i in 0..l.n {
            if l.kind[i] == K_BOUZIDI || (all_walls && l.kind[i] == K_WALL) {
                bz.k.push(i as i32);
                bz.cell.push(l.cell[i]);
                bz.own.push(l.cell[i] * Q as i32 + OPP[l.dir[i] as usize] as i32);
            }
        }
    }
    let prs_cell = prs.iter().map(|i| l.cell[*i as usize]).collect();
    (bz, vec![0.0; lat.nf], lin, prs, prs_cell)
}

/// `lowerBound(arr, v)`: the first index whose element is not below v (the array is sorted).
pub fn lower_bound(arr: &[i32], v: i64) -> usize {
    let (mut lo, mut hi) = (0usize, arr.len());
    while lo < hi {
        let m = (lo + hi) >> 1;
        if (arr[m] as i64) < v {
            lo = m + 1;
        } else {
            hi = m;
        }
    }
    lo
}

/// `slab(S, n0, n1)`: cells [n0, n1) and the ranges of the boundary-link lists that belong to them.
pub fn slab(s: &State, n0: usize, n1: usize) -> Slab {
    Slab {
        n0,
        n1,
        l0: lower_bound(&s.lin.cell, n0 as i64),
        l1: lower_bound(&s.lin.cell, n1 as i64),
        b0: lower_bound(&s.bz.cell, n0 as i64),
        b1: lower_bound(&s.bz.cell, n1 as i64),
        p0: lower_bound(&s.prs_cell, n0 as i64),
        p1: lower_bound(&s.prs_cell, n1 as i64),
    }
}

/// `slabs(S, parts)`: the cells cut into `parts` slabs of equal count.
pub fn slabs(s: &State, parts: usize) -> Vec<Slab> {
    let nf = s.lat.nf;
    (0..parts).map(|p| slab(s, nf * p / parts, nf * (p + 1) / parts)).collect()
}

/// `step(S)`: one time step (the plain kernel, then the swap).
pub fn step(s: &mut State) {
    let sl = s.whole;
    step_slab(s, &sl);
    end_step(s);
}

/// `endStep(S)`: swap the populations and count the step.
pub fn end_step(s: &mut State) {
    std::mem::swap(&mut s.src, &mut s.dst);
    s.step += 1;
}

/// The pairs of the TRT kernel: first direction of the pair, and which velocity sum its equilibrium uses.
fn pair_speed(p: usize, u: [f64; 3]) -> f64 {
    match p {
        0 => u[0],
        1 => u[1],
        2 => u[2],
        3 => u[0] + u[1],
        4 => u[0] - u[1],
        5 => u[0] + u[2],
        6 => u[0] - u[2],
        7 => u[1] + u[2],
        _ => u[1] - u[2],
    }
}

/// The part of a step before the cells' collision: the links' arriving populations into the ghost slots, the interpolated walls' mass
/// defect, the pressure links.
fn pre_collide(s: &mut State, sl: &Slab) {
    let g = s.lat.nf * Q;
    for m in sl.l0..sl.l1 {
        let v = s.lin.c1[m] * s.src[s.lin.o1[m] as usize] + s.lin.c2[m] * s.src[s.lin.o2[m] as usize] + s.lin.a[m];
        s.src[g + s.lin.k[m] as usize] = v;
    }
    if !s.bz.k.is_empty() {
        for c in s.corr[sl.n0..sl.n1].iter_mut() {
            *c = 0.0;
        }
        for m in sl.b0..sl.b1 {
            s.corr[s.bz.cell[m] as usize] += s.src[s.bz.own[m] as usize] - s.src[g + s.bz.k[m] as usize];
        }
    }
    for m in sl.p0..sl.p1 {
        let k = s.prs[m] as usize;
        let v = incoming(&s.lat, k, &s.src, &s.ux, &s.uy, &s.uz);
        s.src[g + k] = v;
    }
}

/// `stepSlab(S, sl)`: the kernel on one slab (pull, collide with TRT, store); `collide_eddy` when the state has an eddy viscosity.
pub fn step_slab(s: &mut State, sl: &Slab) {
    pre_collide(s, sl);
    if s.nut.is_some() {
        collide_eddy(s, sl);
        return;
    }
    let (fx, fy, fz) = match s.force {
        Some(f) => (f[0], f[1], f[2]),
        None => (0.0, 0.0, 0.0),
    };
    let (wp, wm) = (s.wp, s.wm);
    for n in sl.n0..sl.n1 {
        let b = n * Q;
        let mut f = [0.0f64; 19];
        f[0] = s.src[b] + s.corr[n];
        for q in 1..Q {
            f[q] = s.src[s.lat.nbo[b + q] as usize];
        }
        let r = f[0]
            + f[1]
            + f[2]
            + f[3]
            + f[4]
            + f[5]
            + f[6]
            + f[7]
            + f[8]
            + f[9]
            + f[10]
            + f[11]
            + f[12]
            + f[13]
            + f[14]
            + f[15]
            + f[16]
            + f[17]
            + f[18];
        let ir = 1.0 / r;
        let u0 = (f[1] - f[2] + f[7] - f[8] + f[9] - f[10] + f[11] - f[12] + f[13] - f[14] + 0.5 * fx) * ir;
        let u1 = (f[3] - f[4] + f[7] - f[8] - f[9] + f[10] + f[15] - f[16] + f[17] - f[18] + 0.5 * fy) * ir;
        let u2 = (f[5] - f[6] + f[11] - f[12] - f[13] + f[14] + f[15] - f[16] - f[17] + f[18] + 0.5 * fz) * ir;
        s.rho[n] = r;
        s.ux[n] = u0;
        s.uy[n] = u1;
        s.uz[n] = u2;
        let us = 1.5 * (u0 * u0 + u1 * u1 + u2 * u2);
        s.dst[b] = f[0] - wp * (f[0] - r * (1.0 / 3.0) * (1.0 - us));
        // TRT on the 9 pairs (a, a+1): symmetric part relaxed with ω+, antisymmetric with ω−
        for p in 0..9 {
            let a = 1 + 2 * p;
            let w = if p < 3 { r / 18.0 } else { r / 36.0 };
            let c = pair_speed(p, [u0, u1, u2]);
            let ep = w * (1.0 + 4.5 * c * c - us);
            let em = w * 3.0 * c;
            let sp = wp * (0.5 * (f[a] + f[a + 1]) - ep);
            let sm = wm * (0.5 * (f[a] - f[a + 1]) - em);
            s.dst[b + a] = f[a] - sp - sm;
            s.dst[b + a + 1] = f[a + 1] - sp + sm;
        }
    }
    // body force on the antisymmetric part, (1 − ω−/2)·3 w c·F (Guo et al. 2002 in TRT form; consistent with the F/2 velocity shift)
    if s.force.is_some() {
        for n in sl.n0..sl.n1 {
            let mut q = 1;
            while q < Q {
                let g = (1.0 - 0.5 * wm) * 3.0 * W[q] * (CX[q] as f64 * fx + CY[q] as f64 * fy + CZ[q] as f64 * fz);
                s.dst[n * Q + q] += g;
                s.dst[n * Q + q + 1] -= g;
                q += 2;
            }
        }
    }
}

/// `collideEddy(S, sl)`: the collision with a per-cell eddy viscosity (turbulent runs), with the Smagorinsky stabilizer, the bulk
/// relaxation and the wall-stress output; see flow.js.
pub fn collide_eddy(s: &mut State, sl: &Slab) {
    let nu0 = (s.tau - 0.5) / 3.0;
    let mg = s.magic;
    let cs2 = 4.5 * std::f64::consts::SQRT_2 * s.smagorinsky.powi(2);
    let wm_min = s.omega_minus;
    let (fx, fy, fz) = match s.force {
        Some(f) => (f[0], f[1], f[2]),
        None => (0.0, 0.0, 0.0),
    };
    let has_force = s.force.is_some();
    let nut = s.nut.clone().unwrap_or_default();
    for n in sl.n0..sl.n1 {
        let b = n * Q;
        let mut f = [0.0f64; 19];
        f[0] = s.src[b] + s.corr[n];
        for q in 1..Q {
            f[q] = s.src[s.lat.nbo[b + q] as usize];
        }
        let r = f[0]
            + f[1]
            + f[2]
            + f[3]
            + f[4]
            + f[5]
            + f[6]
            + f[7]
            + f[8]
            + f[9]
            + f[10]
            + f[11]
            + f[12]
            + f[13]
            + f[14]
            + f[15]
            + f[16]
            + f[17]
            + f[18];
        let ir = 1.0 / r;
        let u0 = (f[1] - f[2] + f[7] - f[8] + f[9] - f[10] + f[11] - f[12] + f[13] - f[14] + 0.5 * fx) * ir;
        let u1 = (f[3] - f[4] + f[7] - f[8] - f[9] + f[10] + f[15] - f[16] + f[17] - f[18] + 0.5 * fy) * ir;
        let u2 = (f[5] - f[6] + f[11] - f[12] - f[13] + f[14] + f[15] - f[16] - f[17] + f[18] + 0.5 * fz) * ir;
        s.rho[n] = r;
        s.ux[n] = u0;
        s.uy[n] = u1;
        s.uz[n] = u2;
        let us = 1.5 * (u0 * u0 + u1 * u1 + u2 * u2);
        let (w1, w2) = (r / 18.0, r / 36.0);
        let mut c = [0.0f64; 9];
        let mut e = [0.0f64; 9];
        let mut d = [0.0f64; 9];
        for p in 0..9 {
            c[p] = pair_speed(p, [u0, u1, u2]);
            let w = if p < 3 { w1 } else { w2 };
            e[p] = w * (1.0 + 4.5 * c[p] * c[p] - us);
            d[p] = f[1 + 2 * p] + f[2 + 2 * p] - 2.0 * e[p];
        }
        let pxx = d[0] + d[3] + d[4] + d[5] + d[6];
        let pyy = d[1] + d[3] + d[4] + d[7] + d[8];
        let pzz = d[2] + d[5] + d[6] + d[7] + d[8];
        let pxy = d[3] - d[4];
        let pxz = d[5] - d[6];
        let pyz = d[7] - d[8];
        let mut tt = 0.5 + 3.0 * (nu0 + nut.get(n).copied().unwrap_or(f64::NAN));
        if cs2 != 0.0 && !cs2.is_nan() {
            let ts =
                0.25 + (0.0625 + cs2 * (pxx * pxx + pyy * pyy + pzz * pzz + 2.0 * (pxy * pxy + pxz * pxz + pyz * pyz)).sqrt() * ir).sqrt();
            if ts > tt {
                tt = ts;
            }
        }
        if let Some(nue) = s.nueff.as_mut() {
            if let Some(slot) = nue.get_mut(n) {
                *slot = (tt - 0.5) / 3.0 - nu0;
            }
        }
        // ω− = max(OMEGA_MINUS, magic): at the small τ+ of turbulent runs the magic Λ would leave the odd moments all but unrelaxed
        let wp = 1.0 / tt;
        let tm = tt - 0.5;
        let wm = js::max(wm_min, tm / (0.5 * tm + mg));
        if let (Some(wsl), Some(wst)) = (s.wall_slot.as_ref(), s.wall_stress.as_mut()) {
            let w = wsl.get(n).copied().unwrap_or(-1);
            if w >= 0 {
                let k = -(1.0 - 0.5 * wp);
                let o = 6 * w as usize;
                if wst.len() >= o + 6 {
                    wst[o] = k * pxx;
                    wst[o + 1] = k * pyy;
                    wst[o + 2] = k * pzz;
                    wst[o + 3] = k * pxy;
                    wst[o + 4] = k * pxz;
                    wst[o + 5] = k * pyz;
                }
            }
        }
        // bulk (trace) part of Π^neq relaxed at ω_b instead of ω+
        let tb = (BULK_OMEGA - wp) * 1.5 * (pxx + pyy + pzz);
        let te = tb / 36.0;
        s.dst[b] = f[0] - wp * (f[0] - r * (1.0 / 3.0) * (1.0 - us)) + tb / 3.0;
        let kf = if has_force { (1.0 - 0.5 * wm) * 3.0 } else { 0.0 };
        let fsum = [fx, fy, fz, fx + fy, fx - fy, fx + fz, fx - fz, fy + fz, fy - fz];
        for p in 0..9 {
            let a = 1 + 2 * p;
            let (w, den) = if p < 3 { (w1, 18.0) } else { (w2, 36.0) };
            let sp = wp * (0.5 * (f[a] + f[a + 1]) - e[p]);
            let sm = wm * (0.5 * (f[a] - f[a + 1]) - w * 3.0 * c[p]);
            let g = kf * fsum[p] * 1.0 / den;
            if p < 3 {
                s.dst[b + a] = f[a] - sp - sm + g;
                s.dst[b + a + 1] = f[a + 1] - sp + sm - g;
            } else {
                s.dst[b + a] = f[a] - sp - sm + g - te;
                s.dst[b + a + 1] = f[a + 1] - sp + sm - g - te;
            }
        }
    }
}

/// What `boundaryStats` returns.
#[derive(Debug, Clone, PartialEq)]
pub struct BoundaryStats {
    pub mass: Vec<f64>,
    pub links: Vec<i32>,
    pub force: [f64; 3],
}

/// `boundaryStats(S)`: per group the net mass rate into the fluid (lattice units, + = in), the number of links, and the force on the
/// wall links counted for forces (momentum exchange).
pub fn boundary_stats(s: &State) -> BoundaryStats {
    let l = &s.lat.links;
    let ng = s.lat.groups;
    let mut mass = vec![0.0; ng];
    let mut links = vec![0i32; ng];
    let mut force = [0.0f64; 3];
    for k in 0..l.n {
        let n = l.cell[k] as usize;
        let q = l.dir[k] as usize;
        let o = OPP[q];
        let fin = incoming(&s.lat, k, &s.src, &s.ux, &s.uy, &s.uz);
        let fout = s.src[n * Q + o];
        let gi = l.g[k] as usize;
        if gi < ng {
            mass[gi] += if l.kind[k] == K_BOUZIDI && s.lat.mass_fix { 0.0 } else { fin - fout };
            links[gi] += 1;
        }
        if l.force[k] != 0 {
            let sum = fin + fout;
            force[0] -= CX[q] as f64 * sum;
            force[1] -= CY[q] as f64 * sum;
            force[2] -= CZ[q] as f64 * sum;
        }
    }
    BoundaryStats { mass, links, force }
}

// ------------------------------------------------------------------------------------------- running

/// The options of `run`.
pub struct RunOpts<'a> {
    pub max_steps: usize,
    pub tol: f64,
    pub every: usize,
    pub min_steps: usize,
    /// `onCheck({step, res})` → true to stop early.
    pub on_check: Option<&'a mut dyn FnMut(usize, f64) -> bool>,
    /// `accept()` → false to keep going although res < tol.
    pub accept: Option<&'a dyn Fn() -> bool>,
    pub ramp: usize,
}
impl Default for RunOpts<'_> {
    fn default() -> Self {
        RunOpts { max_steps: 20000, tol: 1e-7, every: 100, min_steps: 0, on_check: None, accept: None, ramp: 0 }
    }
}

/// What `run` returns.
#[derive(Debug, Clone, PartialEq)]
pub struct RunResult {
    pub steps: usize,
    pub converged: bool,
    pub res: f64,
    pub history: Vec<(usize, f64)>,
    pub blew_up: bool,
}

/// `run(S, opts)`: time-step to a steady state.
pub fn run(s: &mut State, mut o: RunOpts) -> RunResult {
    let nf = s.lat.nf;
    let mut prev = vec![0.0f64; nf * 3];
    let mut hist: Vec<(usize, f64)> = Vec::new();
    let mut res;
    let mut converged = false;
    let snap = |s: &State, prev: &mut Vec<f64>| {
        for n in 0..nf {
            prev[3 * n] = s.ux[n];
            prev[3 * n + 1] = s.uy[n];
            prev[3 * n + 2] = s.uz[n];
        }
    };
    // ramp: the inflow links' speeds rise smoothly (½ − ½cos) over `ramp` steps
    let mut rl: Vec<usize> = Vec::new();
    let mut ra: Vec<f64> = Vec::new();
    if o.ramp > 0 {
        for m in 0..s.lin.k.len() {
            if s.lat.links.kind[s.lin.k[m] as usize] == K_VEL {
                rl.push(m);
                ra.push(s.lin.a[m]);
            }
        }
    }
    let ramp = o.ramp;
    let step_r = |s: &mut State| {
        if !rl.is_empty() && s.step <= ramp {
            let f = 0.5 - 0.5 * js::cos(std::f64::consts::PI * js::min(1.0, s.step as f64 / ramp as f64));
            for (i, m) in rl.iter().enumerate() {
                s.lin.a[*m] = f * ra[i];
            }
        }
        step(s);
    };
    step_r(s);
    snap(s, &mut prev);
    while s.step < o.max_steps {
        let k = o.every.min(o.max_steps - s.step);
        for _ in 0..k {
            step_r(s);
        }
        let (mut d, mut m) = (0.0f64, 0.0f64);
        for n in 0..nf {
            let (a, b, c) = (s.ux[n], s.uy[n], s.uz[n]);
            d += (a - prev[3 * n]).powi(2) + (b - prev[3 * n + 1]).powi(2) + (c - prev[3 * n + 2]).powi(2);
            m += a * a + b * b + c * c;
        }
        if !d.is_finite() || !m.is_finite() {
            return RunResult { steps: s.step, converged: false, res: f64::NAN, history: hist, blew_up: true };
        }
        res = if m > 0.0 {
            (d / m).sqrt() / k as f64
        } else if d > 0.0 {
            f64::INFINITY
        } else {
            0.0
        };
        hist.push((s.step, res));
        snap(s, &mut prev);
        if let Some(cb) = o.on_check.as_mut() {
            if cb(s.step, res) {
                return RunResult { steps: s.step, converged, res, history: hist, blew_up: false };
            }
        }
        if s.step >= o.min_steps && res < o.tol && o.accept.is_none_or(|a| a()) {
            converged = true;
            return RunResult { steps: s.step, converged, res, history: hist, blew_up: false };
        }
    }
    RunResult { steps: s.step, converged, res: hist.last().map_or(f64::INFINITY, |h| h.1), history: hist, blew_up: false }
}

// ------------------------------------------------------------------------------------------- units

/// The inputs of `scaling`.
#[derive(Debug, Clone)]
pub struct ScalingIn {
    pub dx: f64,
    pub u: f64,
    pub nu: f64,
    pub lc: f64,
    pub dc: f64,
    pub u_max: f64,
    pub nu_max: f64,
    pub drho: f64,
    pub internal: bool,
    pub turbulent: bool,
}
impl ScalingIn {
    pub fn new(dx: f64, u: f64, nu: f64) -> ScalingIn {
        ScalingIn { dx, u, nu, lc: 50.0, dc: 10.0, u_max: 0.05, nu_max: 0.5, drho: 0.03, internal: true, turbulent: false }
    }
}

/// What `scaling` returns.
#[derive(Debug, Clone, PartialEq)]
pub struct Scaling {
    pub u: f64,
    pub nu: f64,
    pub tau: f64,
    pub dt: f64,
    pub dx: f64,
    pub reg: f64,
    pub re: f64,
    pub cu: f64,
    pub est_drho: f64,
    pub ok: bool,
    pub why: String,
}

/// `scaling({...})`: lattice parameters from physical ones.
pub fn scaling(i: &ScalingIn) -> Scaling {
    let reg = i.u * i.dx / i.nu;
    let re = reg * i.dc;
    // density change budget: pipe-friction loss over the path (64/Re, or Blasius 0.316 Re^−¼ when turbulent) + a few dynamic heads
    let f =
        if i.turbulent { js::max(64.0 / js::max(re, 1e-12), 0.316 * js::pow(js::max(re, 1.0), -0.25)) } else { 64.0 / js::max(re, 1e-12) };
    let k = if i.internal { 3.0 * (f / 2.0 * i.lc / i.dc + 2.0) } else { 3.0 * 1.5 };
    let u = js::min(js::min(i.u_max, js::sqrt(i.drho / k)), if i.turbulent { f64::INFINITY } else { i.nu_max * reg });
    let nu_l = u / reg;
    let tau = 3.0 * nu_l + 0.5;
    let dt = u * i.dx / i.u;
    let mut out = Scaling { u, nu: nu_l, tau, dt, dx: i.dx, reg, re, cu: i.dx / dt, est_drho: k * u * u, ok: true, why: String::new() };
    if !i.turbulent && tau < 0.5 + 5e-4 {
        out.ok = false;
        out.why = t("study.flow.err.cells_too_large", &[("re", F::S(js::to_precision(reg, 3))), ("n", F::from((reg / 30.0).ceil()))]);
    }
    if i.turbulent && reg > 1e5 {
        out.ok = false;
        out.why = t("study.flow.err.cells_too_large_turb", &[("re", F::S(js::to_precision(reg, 3))), ("n", F::from((reg / 2e4).ceil()))]);
    }
    out
}

// ------------------------------------------------------------------------------------------- fields and tracing

/// A cell-centred field: `F {nx, ny, nz, h, origin, mask (1 fluid), vx, vy, vz}`.
#[derive(Debug, Clone)]
pub struct Field {
    pub nx: usize,
    pub ny: usize,
    pub nz: usize,
    pub h: f64,
    pub origin: [f64; 3],
    pub mask: Vec<u8>,
    pub vx: Vec<f64>,
    pub vy: Vec<f64>,
    pub vz: Vec<f64>,
}

/// `sampleVelocity(F, x, y, z, out)`: cell-centred velocity at a point (grid units), trilinear over fluid cells, 0 in solid. Fills `out`;
/// returns the sum of the weights that fell inside the grid.
pub fn sample_velocity(f: &Field, x: f64, y: f64, z: f64, out: &mut [f64; 3]) -> f64 {
    let (fx, fy, fz) = (x - 0.5, y - 0.5, z - 0.5);
    let (i, j, k) = (fx.floor(), fy.floor(), fz.floor());
    let (tx, ty, tz) = (fx - i, fy - j, fz - k);
    *out = [0.0; 3];
    let mut wsum = 0.0;
    for c in 0..8i64 {
        let ii = i + (c & 1) as f64;
        let jj = j + ((c >> 1) & 1) as f64;
        let kk = k + ((c >> 2) & 1) as f64;
        if ii < 0.0 || jj < 0.0 || kk < 0.0 || ii >= f.nx as f64 || jj >= f.ny as f64 || kk >= f.nz as f64 {
            continue;
        }
        let e = ii as usize + f.nx * (jj as usize + f.ny * kk as usize);
        let w = (if c & 1 != 0 { tx } else { 1.0 - tx })
            * (if (c >> 1) & 1 != 0 { ty } else { 1.0 - ty })
            * (if (c >> 2) & 1 != 0 { tz } else { 1.0 - tz });
        wsum += w;
        if f.mask.get(e).copied() != Some(1) {
            continue; // solid and boundary cells count as zero velocity (no-slip)
        }
        out[0] += w * f.vx[e];
        out[1] += w * f.vy[e];
        out[2] += w * f.vz[e];
    }
    wsum
}

/// `isFluidAt(F, x, y, z)`.
pub fn is_fluid_at(f: &Field, x: f64, y: f64, z: f64) -> bool {
    let (i, j, k) = (x.floor(), y.floor(), z.floor());
    i >= 0.0
        && j >= 0.0
        && k >= 0.0
        && i < f.nx as f64
        && j < f.ny as f64
        && k < f.nz as f64
        && f.mask.get(i as usize + f.nx * (j as usize + f.ny * k as usize)).copied() == Some(1)
}

/// One streamline: world xyz points and the speed at each.
#[derive(Debug, Clone, PartialEq)]
pub struct Streamline {
    pub points: Vec<f32>,
    pub speed: Vec<f32>,
}

/// `streamlines(F, seeds, {ds, maxSteps, both})`: RK2 (midpoint) with steps of `ds` cells along the flow, stopping on leaving the
/// fluid, stalling, or after `maxSteps`.
pub fn streamlines(f: &Field, seeds: &[[f64; 3]], ds: f64, max_steps: usize, both: bool) -> Vec<Streamline> {
    let mut out = Vec::new();
    let (h, o) = (f.h, f.origin);
    let mut vmax = 0.0f64;
    for e in 0..f.mask.len() {
        if f.mask[e] == 1 {
            vmax = js::max(vmax, js::hypot3(f.vx[e], f.vy[e], f.vz[e]));
        }
    }
    let stall = 1e-4 * (if vmax != 0.0 && !vmax.is_nan() { vmax } else { 1.0 });
    let trace = |p0: &[f64; 3], dir_sign: f64| -> (Vec<f64>, Vec<f64>) {
        let (mut pts, mut sp) = (Vec::new(), Vec::new());
        let (mut x, mut y, mut z) = ((p0[0] - o[0]) / h, (p0[1] - o[1]) / h, (p0[2] - o[2]) / h);
        let (mut v, mut v2) = ([0.0; 3], [0.0; 3]);
        for _ in 0..max_steps {
            if !is_fluid_at(f, x, y, z) {
                break;
            }
            sample_velocity(f, x, y, z, &mut v);
            let m = js::hypot3(v[0], v[1], v[2]);
            pts.extend([o[0] + x * h, o[1] + y * h, o[2] + z * h]);
            sp.push(m);
            if m < stall {
                break;
            }
            let a = dir_sign * ds / m;
            sample_velocity(f, x + 0.5 * a * v[0], y + 0.5 * a * v[1], z + 0.5 * a * v[2], &mut v2);
            let m2 = js::hypot3(v2[0], v2[1], v2[2]);
            if m2 < stall {
                break;
            }
            let b = dir_sign * ds / m2;
            x += b * v2[0];
            y += b * v2[1];
            z += b * v2[2];
        }
        (pts, sp)
    };
    for p in seeds {
        let (mut pts, mut sp) = trace(p, 1.0);
        if both {
            let (rpts, rsp) = trace(p, -1.0);
            let n = rsp.len();
            let (mut rp, mut rs) = (Vec::new(), Vec::new());
            for i in (1..n).rev() {
                rp.extend([rpts[3 * i], rpts[3 * i + 1], rpts[3 * i + 2]]);
                rs.push(rsp[i]);
            }
            rp.extend(pts);
            rs.extend(sp);
            pts = rp;
            sp = rs;
        }
        if sp.len() >= 2 {
            out.push(Streamline { points: pts.iter().map(|v| *v as f32).collect(), speed: sp.iter().map(|v| *v as f32).collect() });
        }
    }
    out
}

/// What `slice` returns.
#[derive(Debug, Clone, PartialEq)]
pub struct Slice {
    pub w: usize,
    pub hgt: usize,
    pub values: Vec<f32>,
    pub axes: [usize; 2],
    pub layer: usize,
    pub origin: [f64; 2],
    pub h: f64,
    pub at: f64,
}

/// `slice(F, values, axis, at)`: a slice of a cell field through the grid (NaN where not fluid).
pub fn slice(f: &Field, values: &[f64], axis: usize, at: f64) -> Slice {
    let dims = [f.nx, f.ny, f.nz];
    let a = if axis == 0 { 1 } else { 0 };
    let b = if axis == 2 { 1 } else { 2 };
    let layer = js::max(0.0, js::min(dims[axis] as f64 - 1.0, ((at - f.origin[axis]) / f.h).floor())) as usize;
    let (w, hgt) = (dims[a], dims[b]);
    let mut out = vec![0.0f32; w * hgt];
    let st = [1, f.nx, f.nx * f.ny];
    for jb in 0..hgt {
        for ia in 0..w {
            let e = layer * st[axis] + ia * st[a] + jb * st[b];
            out[ia + w * jb] = if f.mask.get(e).copied() == Some(1) { values.get(e).copied().unwrap_or(f64::NAN) as f32 } else { f32::NAN };
        }
    }
    Slice {
        w,
        hgt,
        values: out,
        axes: [a, b],
        layer,
        origin: [f.origin[a], f.origin[b]],
        h: f.h,
        at: f.origin[axis] + (layer as f64 + 0.5) * f.h,
    }
}
