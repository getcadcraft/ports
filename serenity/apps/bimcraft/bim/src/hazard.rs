//! hazard.js — hazard playback: a flood rising through the rooms, wind on the storeys, an earthquake shaking them
//! (0.8 EG.47). SI units, seconds. `flood_run`, `wall_push`, `wind_run`, `shear_building`, `building_from_k`, `uniform_for`,
//! `ground_motion`, `quake_run`, `static_sway`, and the Jacobi eigen solver under them.
//!
//! Where the JavaScript would throw (a TypeError on an opening that names no room, a RangeError on an absurd step count) the
//! functions return `Err` with a short text instead.

use std::collections::{HashMap, HashSet, VecDeque};

use crate::js::{max, sign_ord};

pub const RHO_WATER: f64 = 1000.0;
pub const RHO_AIR: f64 = 1.225;
pub const G: f64 = 9.80665;
/// The most samples a run may hold (the JavaScript runs out of memory somewhere beyond).
const MAX_SAMPLES: f64 = 20_000_000.0;

fn nf(i: usize) -> f64 {
    f64::from(u32::try_from(i).unwrap_or(u32::MAX))
}
fn at(v: &[f64], i: usize) -> f64 {
    v.get(i).copied().unwrap_or(f64::NAN)
}
fn put(v: &mut [f64], i: usize, x: f64) {
    if let Some(s) = v.get_mut(i) {
        *s = x;
    }
}
fn add_to(v: &mut [f64], i: usize, x: f64) {
    if let Some(s) = v.get_mut(i) {
        *s += x;
    }
}
fn flat(n: usize, i: usize, j: usize) -> usize {
    i.saturating_mul(n).saturating_add(j)
}
fn km(a: &[Vec<f64>], i: usize, j: usize) -> f64 {
    a.get(i).and_then(|r| r.get(j)).copied().unwrap_or(f64::NAN)
}

// ----------------------------------------------------------------------------------------------------------------- flood

/// A room: id, name, the floor's top above the datum (m), area.
#[derive(Clone, Debug, PartialEq)]
pub struct FloodRoom {
    pub id: String,
    pub name: Option<String>,
    pub floor: f64,
    pub area_m2: f64,
}

/// An opening between rooms `a` and `b` (`None` is outside); `sill` is its lowest edge above the higher floor (or the ground).
#[derive(Clone, Debug, PartialEq)]
pub struct FloodOpening {
    pub a: String,
    pub b: Option<String>,
    pub sill: f64,
}

/// One room of a flood run.
#[derive(Clone, Debug, PartialEq)]
pub struct FloodRoomOut {
    pub id: String,
    pub name: Option<String>,
    pub first_wet: Option<f64>,
    pub max_depth: f64,
    pub wet_for: f64,
    pub depth: Vec<f64>,
}

/// `floodRun`'s answer.
#[derive(Clone, Debug, PartialEq)]
pub struct FloodRun {
    pub times: Vec<f64>,
    pub level: Vec<f64>,
    pub dt: f64,
    pub rooms: Vec<FloodRoomOut>,
    pub wet_count: usize,
    pub peak: f64,
}

/// `floodRun({ rooms, openings, hydrograph, dt })`. `Err("nohydrograph")` is the JavaScript's `{ ok: false, reason }`.
pub fn flood_run(rooms: &[FloodRoom], openings: &[FloodOpening], hydrograph: &[[f64; 2]], dt: f64) -> Result<FloodRun, &'static str> {
    let mut pts: Vec<[f64; 2]> = hydrograph.to_vec();
    pts.sort_by(|x, y| sign_ord(x[0] - y[0]));
    let (Some(first), Some(last)) = (pts.first().copied(), pts.last().copied()) else { return Err("nohydrograph") };
    if pts.len() < 2 {
        return Err("nohydrograph");
    }
    let t_end = last[0];
    let n_f = (t_end / dt).floor() + 1.0;
    if !(n_f >= 0.0) || n_f > MAX_SAMPLES {
        return Err("RangeError: invalid array length");
    }
    let n = (0..).take_while(|&i| nf(i) < n_f).count();
    let times: Vec<f64> = (0..n).map(|i| nf(i) * dt).collect();
    let at_t = |t: f64| -> f64 {
        if t <= first[0] {
            return first[1];
        }
        for i in 1..pts.len() {
            let (p0, p1) = (pts.get(i - 1).copied().unwrap_or(first), pts.get(i).copied().unwrap_or(last));
            if t <= p1[0] {
                let f = (t - p0[0]) / max(1e-9, p1[0] - p0[0]);
                return p0[1] + f * (p1[1] - p0[1]);
            }
        }
        last[1]
    };
    let level: Vec<f64> = times.iter().map(|&t| at_t(t)).collect();
    let mut by_id: HashMap<&str, &FloodRoom> = HashMap::new();
    for r in rooms {
        by_id.insert(r.id.as_str(), r);
    }
    let floor_of = |id: &str| -> f64 { by_id.get(id).map_or(0.0, |r| r.floor) };
    let entry = |o: &FloodOpening| -> f64 {
        let base = match &o.b {
            None => floor_of(&o.a),
            Some(b) => max(floor_of(&o.a), floor_of(b)),
        };
        base + if o.sill.is_nan() || o.sill == 0.0 { 0.0 } else { o.sill }
    };
    let mut depth: Vec<Vec<f64>> = rooms.iter().map(|_| vec![0.0; n]).collect();
    for (i, &w) in level.iter().enumerate() {
        let mut wet: HashSet<&str> = HashSet::new();
        let mut queue: VecDeque<&str> = VecDeque::new();
        for o in openings {
            if o.b.is_none() && w > entry(o) + 1e-9 && by_id.get(o.a.as_str()).is_some_and(|r| w > r.floor) && wet.insert(o.a.as_str()) {
                queue.push_back(o.a.as_str());
            }
        }
        while let Some(cur) = queue.pop_front() {
            for o in openings {
                let Some(b) = &o.b else { continue };
                let other: &str = if o.a == cur {
                    b.as_str()
                } else if b == cur {
                    o.a.as_str()
                } else {
                    continue;
                };
                if wet.contains(other) {
                    continue;
                }
                let Some(r) = by_id.get(other) else { return Err("TypeError: opening names no room") };
                if w > entry(o) + 1e-9 && w > r.floor {
                    wet.insert(other);
                    queue.push_back(other);
                }
            }
        }
        for (k, r) in rooms.iter().enumerate() {
            if wet.contains(r.id.as_str())
                && let Some(d) = depth.get_mut(k).and_then(|d| d.get_mut(i))
            {
                *d = max(0.0, w - r.floor);
            }
        }
    }
    let out: Vec<FloodRoomOut> = rooms
        .iter()
        .zip(depth)
        .map(|(r, d)| {
            let (mut first_wet, mut mx, mut wet_for) = (None, 0.0, 0.0);
            for (i, &v) in d.iter().enumerate() {
                if v > 0.0 {
                    if first_wet.is_none() {
                        first_wet = times.get(i).copied();
                    }
                    wet_for += dt;
                }
                if v > mx {
                    mx = v;
                }
            }
            FloodRoomOut {
                id: r.id.clone(),
                name: r.name.clone(),
                first_wet,
                max_depth: crate::js::round(mx * 1000.0) / 1000.0,
                wet_for,
                depth: d,
            }
        })
        .collect();
    let wet_count = out.iter().filter(|x| x.first_wet.is_some()).count();
    let peak = level.iter().fold(f64::NEG_INFINITY, |m, &x| max(m, x));
    Ok(FloodRun { times, level, dt, rooms: out, wet_count, peak })
}

/// `wallPush(depth_m)`: the hydrostatic push on a wall, N per metre (`½ ρ g d²`).
pub fn wall_push(d: f64) -> f64 {
    let x = max(0.0, d);
    0.5 * RHO_WATER * G * (x * x)
}

// ------------------------------------------------------------------------------------------------------------------ wind

/// A storey for `windRun`: `z` the middle above the ground (m), `h` its height, `width` across the wind.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WindStorey {
    pub z: f64,
    pub h: f64,
    pub width: f64,
}

/// One storey of a wind run.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WindRow {
    pub z: f64,
    pub h: f64,
    pub v: f64,
    pub q: f64,
    pub force: f64,
    pub shear: f64,
    pub moment: f64,
}

/// `windRun`'s answer.
#[derive(Clone, Debug, PartialEq)]
pub struct WindRun {
    pub storeys: Vec<WindRow>,
    pub shear: f64,
    pub moment: f64,
    pub floors: Vec<f64>,
}

/// The defaults of `windRun`.
pub struct WindOpts {
    pub alpha: f64,
    pub gust: f64,
    pub cp_wind: f64,
    pub cp_lee: f64,
    pub rho: f64,
}

impl Default for WindOpts {
    fn default() -> Self {
        WindOpts { alpha: 0.143, gust: 1.2, cp_wind: 0.8, cp_lee: 0.5, rho: RHO_AIR }
    }
}

/// `windRun({ V10, alpha, G, cpWind, cpLee, storeys, rho })`. `Err("nowind")` is the JavaScript's `{ ok: false, reason }`.
pub fn wind_run(v10: f64, storeys: &[WindStorey], o: &WindOpts) -> Result<WindRun, &'static str> {
    if !(v10 > 0.0) || storeys.is_empty() {
        return Err("nowind");
    }
    let mut rows: Vec<WindRow> = storeys
        .iter()
        .map(|s| {
            let z = max(s.z, 5.0);
            let v = v10 * (z / 10.0).powf(o.alpha);
            let q = 0.5 * o.rho * v * v;
            WindRow { z: s.z, h: s.h, v, q, force: q * o.gust * (o.cp_wind + o.cp_lee) * s.width * s.h, shear: 0.0, moment: 0.0 }
        })
        .collect();
    let (mut shear, mut moment) = (0.0, 0.0);
    for (r, s) in rows.iter_mut().zip(storeys).rev() {
        shear += r.force;
        r.shear = shear;
        moment += r.force * s.z;
        r.moment = moment;
    }
    let floors = rows.iter().map(|r| r.force).collect();
    Ok(WindRun { storeys: rows, shear, moment, floors })
}

// ----------------------------------------------------------------------------------------------------------------- quake

/// `jacobi(A, n)`: the symmetric eigenproblem by cyclic Jacobi: eigenvalues ascending and the eigenvectors (one `Vec` each).
pub fn jacobi(a_in: &[Vec<f64>], n: usize) -> (Vec<f64>, Vec<Vec<f64>>) {
    let mut a: Vec<f64> = (0..n).flat_map(|i| (0..n).map(move |j| (i, j))).map(|(i, j)| km(a_in, i, j)).collect();
    let mut v: Vec<f64> = (0..n).flat_map(|i| (0..n).map(move |j| (i, j))).map(|(i, j)| if i == j { 1.0 } else { 0.0 }).collect();
    let g = |m: &[f64], i: usize, j: usize| at(m, flat(n, i, j));
    for _sweep in 0..100 {
        let mut off = 0.0;
        for i in 0..n {
            for j in i.saturating_add(1)..n {
                off += g(&a, i, j) * g(&a, i, j);
            }
        }
        if off < 1e-24 {
            break;
        }
        for p in 0..n {
            for q in p.saturating_add(1)..n {
                let apq = g(&a, p, q);
                if apq.abs() < 1e-300 {
                    continue;
                }
                let th = (g(&a, q, q) - g(&a, p, p)) / (2.0 * apq);
                let sg = if th.is_nan() || th == 0.0 {
                    1.0
                } else if th > 0.0 {
                    1.0
                } else {
                    -1.0
                };
                let t = sg / (th.abs() + (th * th + 1.0).sqrt());
                let c = 1.0 / (t * t + 1.0).sqrt();
                let s = t * c;
                for k in 0..n {
                    let (kp, kq) = (g(&a, k, p), g(&a, k, q));
                    put(&mut a, flat(n, k, p), c * kp - s * kq);
                    put(&mut a, flat(n, k, q), s * kp + c * kq);
                }
                for k in 0..n {
                    let (pk, qk) = (g(&a, p, k), g(&a, q, k));
                    put(&mut a, flat(n, p, k), c * pk - s * qk);
                    put(&mut a, flat(n, q, k), s * pk + c * qk);
                }
                for k in 0..n {
                    let (kp, kq) = (g(&v, k, p), g(&v, k, q));
                    put(&mut v, flat(n, k, p), c * kp - s * kq);
                    put(&mut v, flat(n, k, q), s * kp + c * kq);
                }
            }
        }
    }
    let mut idx: Vec<usize> = (0..n).collect();
    idx.sort_by(|&x, &y| sign_ord(g(&a, x, x) - g(&a, y, y)));
    let values = idx.iter().map(|&i| g(&a, i, i)).collect();
    let vectors = idx.iter().map(|&i| (0..n).map(|r| g(&v, r, i)).collect()).collect();
    (values, vectors)
}

/// One mode of a building.
#[derive(Clone, Debug, PartialEq)]
pub struct Mode {
    pub omega: f64,
    pub period: f64,
    pub shape: Vec<f64>,
    pub gamma: f64,
    pub eff_mass: f64,
}

/// A building: floor masses, storey stiffness, the stiffness matrix and its modes.
#[derive(Clone, Debug, PartialEq)]
pub struct Building {
    pub n: usize,
    pub m: Vec<f64>,
    pub k: Vec<f64>,
    pub kmat: Vec<Vec<f64>>,
    pub modes: Vec<Mode>,
    pub total_mass: f64,
    /// from a full stiffness matrix (`buildingFromK` without `k`)
    pub full: bool,
}

/// `shearBuilding({ m, k })`: floors 1…n above a fixed base. `Err("badbuilding")` is the JavaScript's `{ ok: false, reason }`.
pub fn shear_building(m: &[f64], k: &[f64]) -> Result<Building, &'static str> {
    let n = m.len();
    if n == 0 || k.len() != n || m.iter().any(|x| !(*x > 0.0)) || k.iter().any(|x| !(*x > 0.0)) {
        return Err("badbuilding");
    }
    let mut kk = vec![vec![0.0; n]; n];
    for i in 0..n {
        if let Some(c) = kk.get_mut(i).and_then(|r| r.get_mut(i)) {
            *c += at(k, i);
        }
        if i + 1 < n {
            let k1 = at(k, i + 1);
            if let Some(c) = kk.get_mut(i).and_then(|r| r.get_mut(i)) {
                *c += k1;
            }
            if let Some(c) = kk.get_mut(i).and_then(|r| r.get_mut(i + 1)) {
                *c -= k1;
            }
            if let Some(c) = kk.get_mut(i + 1).and_then(|r| r.get_mut(i)) {
                *c -= k1;
            }
        }
    }
    Ok(building_from_k(m, &kk, Some(k)))
}

/// `buildingFromK({ m, K, k })`: a building from a full stiffness matrix `K` (N/m, symmetric, floors bottom first).
pub fn building_from_k(m: &[f64], kmat: &[Vec<f64>], k: Option<&[f64]>) -> Building {
    let n = m.len();
    let s: Vec<Vec<f64>> = (0..n).map(|i| (0..n).map(|j| km(kmat, i, j) / (at(m, i) * at(m, j)).sqrt()).collect()).collect();
    let (values, vectors) = jacobi(&s, n);
    let modes: Vec<Mode> = values
        .iter()
        .zip(&vectors)
        .map(|(&l, vec)| {
            let shape: Vec<f64> = vec.iter().enumerate().map(|(i, x)| x / at(m, i).sqrt()).collect();
            let top = {
                let t = shape.last().copied().unwrap_or(f64::NAN);
                if t.is_nan() || t == 0.0 { 1.0 } else { t }
            };
            let sh: Vec<f64> = shape.iter().map(|x| x / top).collect();
            let w = max(l, 0.0).sqrt();
            let lsum = m.iter().enumerate().fold(0.0, |s, (i, mi)| s + mi * at(&sh, i));
            let mn = m.iter().enumerate().fold(0.0, |s, (i, mi)| s + mi * at(&sh, i) * at(&sh, i));
            Mode {
                omega: w,
                period: if w > 0.0 { 2.0 * std::f64::consts::PI / w } else { f64::INFINITY },
                shape: sh,
                gamma: lsum / mn,
                eff_mass: lsum * lsum / mn,
            }
        })
        .collect();
    let kvec: Vec<f64> = match k {
        Some(k) => k.to_vec(),
        None => (0..n)
            .map(|i| if i == 0 { kmat.first().map_or(0.0, |r| r.iter().fold(0.0, |s, x| s + x)) } else { -km(kmat, i, i - 1) })
            .collect(),
    };
    Building { n, m: m.to_vec(), k: kvec, kmat: kmat.to_vec(), modes, total_mass: m.iter().fold(0.0, |s, x| s + x), full: k.is_none() }
}

/// `uniformFor(m, T1)`: the storey stiffness (the same for every storey) that gives these masses the first period `T1`.
pub fn uniform_for(m: &[f64], t1: f64) -> Result<f64, &'static str> {
    let unit = shear_building(m, &vec![1.0; m.len()])?;
    let w1 = unit.modes.first().map_or(f64::NAN, |x| x.omega);
    let w = 2.0 * std::f64::consts::PI / t1;
    Ok((w * w) / (w1 * w1))
}

/// The seeded generator of `groundMotion` (mulberry32).
pub struct Mulberry {
    a: u32,
}

/// `ToUint32` of a JS number.
fn to_uint32(x: f64) -> u32 {
    if !x.is_finite() {
        return 0;
    }
    let t = x.trunc().rem_euclid(4_294_967_296.0);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let r = t as u32;
    r
}

impl Mulberry {
    /// `mulberry(seed)`.
    pub fn new(seed: f64) -> Mulberry {
        let a = to_uint32(seed);
        Mulberry { a: if a == 0 { 1 } else { a } }
    }
    /// The next number in [0, 1).
    pub fn next(&mut self) -> f64 {
        self.a = self.a.wrapping_add(0x6D2B_79F5);
        let mut t = self.a;
        t = (t ^ (t >> 15)).wrapping_mul(t | 1);
        t ^= t.wrapping_add((t ^ (t >> 7)).wrapping_mul(t | 61));
        f64::from(t ^ (t >> 14)) / 4_294_967_296.0
    }
}

fn gauss(r: &mut Mulberry) -> f64 {
    let a = r.next();
    let b = r.next();
    (-2.0 * (1.0 - a).ln()).sqrt() * (2.0 * std::f64::consts::PI * b).cos()
}

/// The options of `groundMotion`.
pub struct GroundOpts<'a> {
    /// `ricker` or anything else for filtered noise
    pub kind: &'a str,
    pub pga: f64,
    pub duration: f64,
    pub dt: f64,
    pub f: f64,
    pub seed: f64,
}

impl Default for GroundOpts<'_> {
    fn default() -> Self {
        GroundOpts { kind: "ricker", pga: 2.0, duration: 20.0, dt: 0.01, f: 1.5, seed: 1.0 }
    }
}

/// `groundMotion({ kind, pga, duration, dt, f, seed })`: a ground acceleration record (m/s²) with peak `pga`.
pub fn ground_motion(o: &GroundOpts<'_>) -> Result<Vec<f64>, &'static str> {
    let n_f = (o.duration / o.dt).floor() + 1.0;
    if !(n_f >= 0.0) || n_f > MAX_SAMPLES {
        return Err("RangeError: invalid typed array length");
    }
    let n = (0..).take_while(|&i| nf(i) < n_f).count();
    let mut a = vec![0.0; n];
    let pi = std::f64::consts::PI;
    if o.kind == "ricker" {
        let t0 = 1.5 / o.f;
        for (i, s) in a.iter_mut().enumerate() {
            let x = pi * o.f * (nf(i) * o.dt - t0);
            let e = x * x;
            *s = (1.0 - 2.0 * e) * (-e).exp();
        }
    } else {
        let mut rnd = Mulberry::new(o.seed);
        let wg = 2.0 * pi * o.f;
        let zg = 0.6;
        let w: Vec<f64> = (0..n).map(|_| gauss(&mut rnd)).collect();
        let (mut x, mut v) = (0.0, 0.0);
        for (s, wi) in a.iter_mut().zip(&w) {
            let acc = wi * wg * 2.0 - 2.0 * zg * wg * v - wg * wg * x;
            v += acc * o.dt;
            x += v * o.dt;
            *s = -(2.0 * zg * wg * v + wg * wg * x);
        }
        for (i, s) in a.iter_mut().enumerate() {
            let t = nf(i) * o.dt;
            let (rise, fall) = (o.duration * 0.15, o.duration * 0.6);
            *s *= if t < rise {
                t / rise
            } else if t < fall {
                1.0
            } else {
                max(0.0, 1.0 - (t - fall) / (o.duration - fall))
            };
        }
    }
    let pk = a.iter().fold(0.0, |p, v| max(p, v.abs()));
    if pk > 0.0 {
        for s in &mut a {
            *s *= o.pga / pk;
        }
    }
    Ok(a)
}

/// The options of `quakeRun`.
pub struct QuakeOpts {
    pub dt: f64,
    pub zeta: f64,
    pub keep: usize,
}

impl Default for QuakeOpts {
    fn default() -> Self {
        QuakeOpts { dt: 0.01, zeta: 0.05, keep: 4 }
    }
}

/// The peaks of a quake run.
#[derive(Clone, Debug, PartialEq)]
pub struct QuakePeak {
    pub drift: Vec<f64>,
    pub acc: Vec<f64>,
    pub shear: f64,
    pub top: f64,
}

/// `quakeRun`'s answer.
#[derive(Clone, Debug, PartialEq)]
pub struct QuakeRun {
    pub t: Vec<f64>,
    pub u: Vec<Vec<f64>>,
    pub dt: f64,
    pub shear: Vec<f64>,
    pub peak: QuakePeak,
}

/// `quakeRun(building, accel, { dt, zeta, keep })`: the Newmark average-acceleration time history of
/// `M u'' + C u' + K u = −M 1 ag(t)` with Rayleigh damping `zeta` at the first and second modes.
pub fn quake_run(b: &Building, accel: &[f64], o: &QuakeOpts) -> Result<QuakeRun, &'static str> {
    let n = b.n;
    let (dt, zeta) = (o.dt, o.zeta);
    let keep = o.keep.max(1);
    let w1 = b.modes.first().map_or(f64::NAN, |x| x.omega);
    let w2 = b.modes.get(std::cmp::min(1, n.saturating_sub(1))).map_or(f64::NAN, |x| x.omega);
    let (a0, a1) = if n == 1 { (2.0 * zeta * w1, 0.0) } else { (2.0 * zeta * w1 * w2 / (w1 + w2), 2.0 * zeta / (w1 + w2)) };
    let m = &b.m;
    let kmat = &b.kmat;
    let cmat: Vec<Vec<f64>> =
        (0..n).map(|i| (0..n).map(|j| a1 * km(kmat, i, j) + if i == j { a0 * at(m, i) } else { 0.0 }).collect()).collect();
    let (beta, gam) = (0.25, 0.5);
    let c1 = 1.0 / (beta * dt * dt);
    let c2 = gam / (beta * dt);
    // the effective stiffness K* = K + c1 M + c2 C, factored once
    enum Solver {
        Chol(Vec<f64>),
        Tri { diag: Vec<f64>, up: Vec<f64>, lo: Vec<f64> },
    }
    let solver = if b.full {
        let mut l = vec![0.0; n.saturating_mul(n)];
        let ks = |i: usize, j: usize| km(kmat, i, j) + c2 * km(&cmat, i, j) + if i == j { c1 * at(m, i) } else { 0.0 };
        for i in 0..n {
            for j in 0..=i {
                let mut sum = ks(i, j);
                for q in 0..j {
                    sum -= at(&l, flat(n, i, q)) * at(&l, flat(n, j, q));
                }
                if i == j {
                    put(&mut l, flat(n, i, i), max(sum, 1e-300).sqrt());
                } else {
                    let v = sum / at(&l, flat(n, j, j));
                    put(&mut l, flat(n, i, j), v);
                }
            }
        }
        Solver::Chol(l)
    } else {
        let (mut diag, mut up, mut lo) = (vec![0.0; n], vec![0.0; n], vec![0.0; n]);
        for i in 0..n {
            put(&mut diag, i, km(kmat, i, i) + c1 * at(m, i) + c2 * km(&cmat, i, i));
            if i + 1 < n {
                put(&mut up, i, km(kmat, i, i + 1) + c2 * km(&cmat, i, i + 1));
                put(&mut lo, i + 1, km(kmat, i + 1, i) + c2 * km(&cmat, i + 1, i));
            }
        }
        Solver::Tri { diag, up, lo }
    };
    let solve = |rhs: &[f64]| -> Vec<f64> {
        let mut x = vec![0.0; n];
        match &solver {
            Solver::Chol(l) => {
                let mut y = vec![0.0; n];
                for i in 0..n {
                    let mut sum = at(rhs, i);
                    for q in 0..i {
                        sum -= at(l, flat(n, i, q)) * at(&y, q);
                    }
                    put(&mut y, i, sum / at(l, flat(n, i, i)));
                }
                for i in (0..n).rev() {
                    let mut sum = at(&y, i);
                    for q in i + 1..n {
                        sum -= at(l, flat(n, q, i)) * at(&x, q);
                    }
                    put(&mut x, i, sum / at(l, flat(n, i, i)));
                }
            }
            Solver::Tri { diag, up, lo } => {
                let (mut c, mut d) = (vec![0.0; n], vec![0.0; n]);
                put(&mut c, 0, if n > 1 { at(up, 0) / at(diag, 0) } else { 0.0 });
                put(&mut d, 0, at(rhs, 0) / at(diag, 0));
                for i in 1..n {
                    let den = at(diag, i) - at(lo, i) * at(&c, i - 1);
                    put(&mut c, i, if i + 1 < n { at(up, i) / den } else { 0.0 });
                    let dv = (at(rhs, i) - at(lo, i) * at(&d, i - 1)) / den;
                    put(&mut d, i, dv);
                }
                if n > 0 {
                    put(&mut x, n - 1, at(&d, n - 1));
                    for i in (0..n.saturating_sub(1)).rev() {
                        let xv = at(&d, i) - at(&c, i) * at(&x, i + 1);
                        put(&mut x, i, xv);
                    }
                }
            }
        }
        x
    };
    let mul = |a: &[Vec<f64>], x: &[f64]| -> Vec<f64> {
        a.iter().map(|row| row.iter().enumerate().fold(0.0, |s, (j, v)| s + v * at(x, j))).collect()
    };
    let mut u = vec![0.0; n];
    let mut v = vec![0.0; n];
    let a_first = accel.first().copied().unwrap_or(f64::NAN);
    let mut acc = vec![-a_first; n];
    let steps = accel.len();
    let mut hist: Vec<Vec<f64>> = vec![Vec::new(); n];
    let mut t: Vec<f64> = Vec::new();
    let mut acc_abs = vec![0.0; n];
    let mut shear_hist: Vec<f64> = Vec::new();
    let mut peak_drift = vec![0.0; n];
    let mut peak_shear = 0.0;
    for s in 0..steps {
        let keep_it = s % keep == 0;
        let ag_s = at(accel, s);
        if keep_it {
            t.push(nf(s) * dt);
            for (i, h) in hist.iter_mut().enumerate() {
                h.push(at(&u, i));
            }
        }
        let sh = if b.full { acc.iter().enumerate().fold(0.0, |q, (i, a)| q + at(m, i) * (a + ag_s)) } else { at(&b.k, 0) * at(&u, 0) };
        peak_shear = max(peak_shear, sh.abs());
        if keep_it {
            shear_hist.push(sh);
        }
        for i in 0..n {
            let d = if i == 0 { at(&u, 0) } else { at(&u, i) - at(&u, i - 1) };
            let pd = max(at(&peak_drift, i), d.abs());
            put(&mut peak_drift, i, pd);
            let aa = max(at(&acc_abs, i), (at(&acc, i) + ag_s).abs());
            put(&mut acc_abs, i, aa);
        }
        if s == steps - 1 {
            break;
        }
        let ag = at(accel, s + 1);
        let (mut cu, mut cv) = (vec![0.0; n], vec![0.0; n]);
        for i in 0..n {
            put(&mut cu, i, c1 * at(&u, i) + (1.0 / (beta * dt)) * at(&v, i) + (1.0 / (2.0 * beta) - 1.0) * at(&acc, i));
            put(&mut cv, i, c2 * at(&u, i) + (gam / beta - 1.0) * at(&v, i) + dt * (gam / (2.0 * beta) - 1.0) * at(&acc, i));
        }
        let ccv = mul(&cmat, &cv);
        let mut rhs = vec![0.0; n];
        for i in 0..n {
            put(&mut rhs, i, -at(m, i) * ag + at(m, i) * at(&cu, i) + at(&ccv, i));
        }
        let un = solve(&rhs);
        let (mut vn, mut an) = (vec![0.0; n], vec![0.0; n]);
        for i in 0..n {
            put(&mut an, i, c1 * (at(&un, i) - at(&u, i)) - (1.0 / (beta * dt)) * at(&v, i) - (1.0 / (2.0 * beta) - 1.0) * at(&acc, i));
            put(&mut vn, i, at(&v, i) + dt * ((1.0 - gam) * at(&acc, i) + gam * at(&an, i)));
        }
        u = un;
        v = vn;
        acc = an;
    }
    let top = hist.last().map_or(f64::NEG_INFINITY, |h| h.iter().fold(f64::NEG_INFINITY, |mx, x| max(mx, x.abs())));
    Ok(QuakeRun {
        t,
        u: hist,
        dt: dt * nf(keep),
        shear: shear_hist,
        peak: QuakePeak { drift: peak_drift, acc: acc_abs, shear: peak_shear, top },
    })
}

/// `staticSway`'s answer.
#[derive(Clone, Debug, PartialEq)]
pub struct Sway {
    pub u: Vec<f64>,
    pub drift: Vec<f64>,
    pub singular: bool,
}

/// `staticSway(building, forces)`: floor displacements (m) under static forces at the floors.
pub fn static_sway(b: &Building, f: &[f64]) -> Sway {
    let n = b.n;
    // `F[i] || 0` (the full-matrix branch only)
    let fi = |i: usize| {
        let x = at(f, i);
        if x.is_nan() || x == 0.0 { 0.0 } else { x }
    };
    let mut u = vec![0.0; n];
    if b.full && !b.kmat.is_empty() {
        let w = n.saturating_add(1);
        let mut a: Vec<f64> =
            (0..n).flat_map(|i| (0..w).map(move |j| (i, j))).map(|(i, j)| if j < n { km(&b.kmat, i, j) } else { fi(i) }).collect();
        for c in 0..n {
            let mut p = c;
            for r in c + 1..n {
                if at(&a, flat(w, r, c)).abs() > at(&a, flat(w, p, c)).abs() {
                    p = r;
                }
            }
            if at(&a, flat(w, p, c)).abs() < 1e-12 {
                return Sway { u: vec![f64::NAN; n], drift: vec![f64::NAN; n], singular: true };
            }
            for k in 0..w {
                let (x, y) = (at(&a, flat(w, c, k)), at(&a, flat(w, p, k)));
                put(&mut a, flat(w, c, k), y);
                put(&mut a, flat(w, p, k), x);
            }
            for r in c + 1..n {
                let fct = at(&a, flat(w, r, c)) / at(&a, flat(w, c, c));
                if fct != 0.0 {
                    for k in c..=n {
                        let dlt = -(fct * at(&a, flat(w, c, k)));
                        add_to(&mut a, flat(w, r, k), dlt);
                    }
                }
            }
        }
        for r in (0..n).rev() {
            let mut s = at(&a, flat(w, r, n));
            for k in r + 1..n {
                s -= at(&a, flat(w, r, k)) * at(&u, k);
            }
            put(&mut u, r, s / at(&a, flat(w, r, r)));
        }
        let drift = u.iter().enumerate().map(|(i, v)| v - if i > 0 { at(&u, i - 1) } else { 0.0 }).collect();
        return Sway { u, drift, singular: false };
    }
    let mut shear = 0.0;
    let mut drift = vec![0.0; n];
    for i in (0..n).rev() {
        shear += at(f, i);
        put(&mut drift, i, shear / at(&b.k, i));
    }
    let mut s = 0.0;
    for i in 0..n {
        s += at(&drift, i);
        put(&mut u, i, s);
    }
    Sway { u, drift, singular: false }
}
