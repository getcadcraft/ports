//! telecom.js (0.17.0): towers, radio links and fibre routes. SI inside (m, km, MHz, dB, dBm). A planning aid: a link or a
//! tower is designed and signed by a competent engineer; antenna patterns, rain fade and the regulator's licence conditions
//! are not modelled.
//!
//! Published maths: free-space path loss (ITU-R P.525), the first Fresnel zone (ITU-R P.526, the usual clearance is 60 % of
//! F1), the earth bulge with the effective earth radius factor k, a link budget, a fibre loss budget, wind on antennas and a
//! tower base, Vigants-Barnett multipath outage, single knife-edge diffraction (ITU-R P.526) and a lattice tower's legs.

use cc_cad::js::hypot;

/// Metres per microsecond: wavelength(m) = 299.79 / f(MHz).
const C: f64 = 299.792_458;

/// `wavelength(fMHz)`.
pub fn wavelength(f_mhz: f64) -> f64 {
    C / f_mhz
}
/// `fspl(dKm, fMHz)`: free-space path loss in dB.
pub fn fspl(d_km: f64, f_mhz: f64) -> f64 {
    20.0 * d_km.log10() + 20.0 * f_mhz.log10() + 32.44
}
/// `fresnel(d1, d2, fGHz, n)`: the radius of the n-th Fresnel zone in metres (distances in km).
pub fn fresnel(d1: f64, d2: f64, f_ghz: f64, n: f64) -> f64 {
    17.32 * ((n * d1 * d2) / (f_ghz * (d1 + d2))).sqrt()
}
/// `earthBulge(d1, d2, k)`: metres (the standard atmosphere has k = 4/3).
pub fn earth_bulge(d1: f64, d2: f64, k: f64) -> f64 {
    (d1 * d2) / (12.74 * k)
}

/// One terrain sample: distance from A in km and height in m.
#[derive(Clone, Copy, Debug)]
pub struct Terrain {
    pub d: f64,
    pub z: f64,
}
/// One sample of a line-of-sight profile.
#[derive(Clone, Copy, Debug)]
pub struct LosSample {
    pub d: f64,
    pub line: f64,
    pub obstruction: f64,
    pub clearance: f64,
    pub f1: f64,
    pub ratio: f64,
}
/// The worst point of a profile.
#[derive(Clone, Copy, Debug)]
pub struct LosMin {
    pub d: f64,
    pub clearance: f64,
    pub ratio: f64,
    pub f1: f64,
}
#[derive(Clone, Debug)]
pub struct Los {
    pub clear: bool,
    pub min: Option<LosMin>,
    pub samples: Vec<LosSample>,
    pub length: f64,
}

/// `losProfile(terrain, { hA, hB, f, k, clutter })`: the straight line between the antenna tops against the terrain raised
/// by the earth bulge (and `clutter` metres); clearance = line - obstruction, the ratio to F1 is what a planner reads. An
/// empty terrain gives the JS's TypeError, here an empty profile that is not clear.
pub fn los_profile(terrain: &[Terrain], h_a: f64, h_b: f64, f: f64, k: f64, clutter: f64) -> Los {
    let (Some(first), Some(last)) = (terrain.first(), terrain.last()) else {
        return Los { clear: false, min: None, samples: vec![], length: f64::NAN };
    };
    let dd = last.d - first.d;
    let (z_a, z_b) = (first.z + h_a, last.z + h_b);
    let mut samples = Vec::with_capacity(terrain.len());
    let mut min: Option<LosMin> = None;
    for p in terrain {
        let d1 = p.d - first.d;
        let d2 = dd - d1;
        let line = z_a + ((z_b - z_a) * d1) / dd;
        let inside = d1 > 0.0 && d2 > 0.0;
        let obstruction = p.z + clutter + if inside { earth_bulge(d1, d2, k) } else { 0.0 };
        let clearance = line - obstruction;
        let f1 = if inside { fresnel(d1, d2, f, 1.0) } else { 0.0 };
        let ratio = if f1 > 0.0 { clearance / f1 } else { f64::INFINITY };
        samples.push(LosSample { d: p.d, line, obstruction, clearance, f1, ratio });
        if inside && min.is_none_or(|m| ratio < m.ratio) {
            min = Some(LosMin { d: p.d, clearance, ratio, f1 });
        }
    }
    let clear = min.is_some_and(|m| m.clearance >= 0.6 * m.f1);
    Los { clear, min, samples, length: dd }
}

/// Inputs of [`link_budget`].
#[derive(Clone, Copy, Debug)]
pub struct Link {
    pub pt: f64,
    pub gt: f64,
    pub gr: f64,
    pub loss_cable_a: f64,
    pub loss_cable_b: f64,
    pub d_km: f64,
    pub f_mhz: f64,
    pub other: f64,
    pub sensitivity: f64,
}
impl Default for Link {
    fn default() -> Self {
        Self { pt: 0.0, gt: 0.0, gr: 0.0, loss_cable_a: 0.0, loss_cable_b: 0.0, d_km: 1.0, f_mhz: 1000.0, other: 0.0, sensitivity: -90.0 }
    }
}
/// `linkBudget(...)`: `(fspl, pr, margin)`; received power = Pt + Gt + Gr - cable losses - FSPL - other losses, the fade margin
/// is the received power less the receiver sensitivity.
pub fn link_budget(l: &Link) -> (f64, f64, f64) {
    let loss = fspl(l.d_km, l.f_mhz);
    let pr = l.pt + l.gt + l.gr - l.loss_cable_a - l.loss_cable_b - loss - l.other;
    (loss, pr, pr - l.sensitivity)
}

/// `mastHeightFor(terrain, { hB, f, k, fraction, clutter, max, hA0 })`: the tower height at A that clears `fraction` of F1
/// everywhere (a plain search up to `max` in 0.5 m steps), else None.
pub fn mast_height_for(terrain: &[Terrain], h_b: f64, f: f64, k: f64, fraction: f64, clutter: f64, max: f64, h_a0: f64) -> Option<f64> {
    let mut h = h_a0;
    while h <= max {
        let r = los_profile(terrain, h, h_b, f, k, clutter);
        if let Some(m) = r.min {
            if m.clearance >= fraction * m.f1 {
                return Some(h);
            }
        }
        h += 0.5;
    }
    None
}

/// Inputs of [`fibre_budget`].
#[derive(Clone, Copy, Debug)]
pub struct Fibre {
    pub length_km: f64,
    pub alpha: f64,
    pub splices: f64,
    pub splice_loss: f64,
    pub connectors: f64,
    pub connector_loss: f64,
    pub margin: f64,
    pub budget: Option<f64>,
}
impl Fibre {
    /// The JS defaults: no splices, 0.1 dB a splice, 2 connectors at 0.5 dB, 3 dB margin, no budget.
    pub fn new(length_km: f64, alpha: f64) -> Self {
        Self { length_km, alpha, splices: 0.0, splice_loss: 0.1, connectors: 2.0, connector_loss: 0.5, margin: 3.0, budget: None }
    }
}
/// `fibreBudget(...)`: `(loss, headroom, maxKm)`; headroom is None without a budget, maxKm needs a budget and a positive alpha.
pub fn fibre_budget(f: &Fibre) -> (f64, Option<f64>, Option<f64>) {
    let loss = f.length_km * f.alpha + f.splices * f.splice_loss + f.connectors * f.connector_loss + f.margin;
    let headroom = f.budget.map(|b| b - loss);
    let max_km = match f.budget {
        Some(b) if f.alpha > 0.0 => Some(js_max0((b - f.connectors * f.connector_loss - f.margin - f.splices * f.splice_loss) / f.alpha)),
        _ => None,
    };
    (loss, headroom, max_km)
}
fn js_max0(x: f64) -> f64 {
    cc_cad::js::max(0.0, x)
}

/// A fibre route's totals.
#[derive(Clone, Copy, Debug)]
pub struct FibreRoute {
    pub length: f64,
    pub cable: f64,
    pub splices: f64,
    pub handholes: f64,
}
/// `fibreRoute(points, { slack, spare, spliceEvery, handholeEvery })` for a polyline in metres: length, cable to order (slack
/// and a spare loop at each end), splice and hand-hole counts. The JS defaults are 0.02, 50, 2000 and 150.
pub fn fibre_route(points: &[(f64, f64)], slack: f64, spare: f64, splice_every: f64, handhole_every: f64) -> FibreRoute {
    let mut length = 0.0;
    for w in points.windows(2) {
        length += hypot(w[1].0 - w[0].0, w[1].1 - w[0].1);
    }
    FibreRoute {
        length,
        cable: length * (1.0 + slack) + 2.0 * spare,
        splices: js_max0((length / splice_every).ceil() - 1.0),
        handholes: cc_cad::js::max(2.0, (length / handhole_every).ceil() + 1.0),
    }
}

/// An antenna: face area (m2), height (m) and drag coefficient (None = 1.2).
#[derive(Clone, Copy, Debug)]
pub struct Antenna {
    pub area: f64,
    pub h: f64,
    pub cd: Option<f64>,
}
/// `windLoad(antennas, { v, rho })`: `(q, forces, shear, moment)`; q = 1/2 rho V2, force = q Cd A at the antenna's height.
pub fn wind_load(antennas: &[Antenna], v: f64, rho: f64) -> (f64, Vec<f64>, f64, f64) {
    let q = 0.5 * rho * v * v;
    let forces: Vec<f64> = antennas.iter().map(|a| q * a.cd.unwrap_or(1.2) * a.area).collect();
    let shear = forces.iter().fold(0.0, |s, f| s + f);
    let moment = forces.iter().zip(antennas).fold(0.0, |s, (f, a)| s + f * a.h);
    (q, forces, shear, moment)
}

/// `terrainAlong(ground, A, B, n)`: a ground surface sampled along A to B at `n + 1` points into the list [`los_profile`]
/// reads (an unknown ground height reads 0).
pub fn terrain_along(ground: &dyn Fn(f64, f64) -> f64, a: (f64, f64), b: (f64, f64), n: usize) -> Vec<Terrain> {
    let l = hypot(b.0 - a.0, b.1 - a.1) / 1000.0;
    (0..=n)
        .map(|i| {
            let t = i as f64 / n as f64;
            let z = ground(a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
            Terrain { d: l * t, z: if z.is_finite() { z } else { 0.0 } }
        })
        .collect()
}

/// `TERRAIN_C`: the multipath factor of a terrain kind (water or smooth 4, average 1, mountain or dry 0.25).
pub fn terrain_c(kind: &str) -> Option<f64> {
    match kind {
        "water" | "smooth" => Some(4.0),
        "average" => Some(1.0),
        "mountain" | "dry" => Some(0.25),
        _ => None,
    }
}
/// `availability({ dKm, fGHz, fadeMargin, terrain })`: Vigants-Barnett multipath outage of an unprotected hop,
/// `(worstMonth, annual, secondsPerYear, C)`. `c` is the factor (an unknown terrain kind reads 1: the JS's `?? 1`).
pub fn availability(d_km: f64, f_ghz: f64, fade_margin: f64, c: f64) -> (f64, f64, f64, f64) {
    let core = c * f_ghz * d_km.powi(3) * 10f64.powf(-fade_margin / 10.0);
    let wm = cc_cad::js::min(1.0, 2.5e-6 * core);
    let an = cc_cad::js::min(1.0, 6e-7 * core);
    (wm, an, an * 365.25 * 86400.0, c)
}
/// `rainMargin({ dKm, k, alpha, rainRate })`: dB, the path attenuation of the rain rate R (mm/h): k R^alpha dB/km times d.
pub fn rain_margin(d_km: f64, k: f64, alpha: f64, rain_rate: f64) -> f64 {
    k * rain_rate.powf(alpha) * d_km
}

/// The wind on the tower base: shaft and antennas.
#[derive(Clone, Copy, Debug)]
pub struct TowerBase {
    pub q: f64,
    pub shaft_force: f64,
    pub shaft_moment: f64,
    pub antennas_force: f64,
    pub antennas_moment: f64,
    pub shear: f64,
    pub moment: f64,
    pub vertical: f64,
    pub fs_overturn: Option<f64>,
}
/// Inputs of [`tower_base`].
#[derive(Clone, Debug)]
pub struct Tower<'a> {
    pub height: f64,
    pub width: f64,
    pub solidity: f64,
    pub cf: f64,
    pub antennas: &'a [Antenna],
    pub v: f64,
    pub rho: f64,
    pub weight: f64,
    pub footing: f64,
}
/// `towerBase(...)`: the wind on the tower's shaft (q Cf solidity width per metre, 10 slices) plus its antennas, and the
/// overturning of a square footing (side `footing` m, the weight in kN).
pub fn tower_base(t: &Tower) -> TowerBase {
    let q = 0.5 * t.rho * t.v * t.v;
    let n = 10;
    let dz = t.height / n as f64;
    let (mut sf, mut sm) = (0.0, 0.0);
    for i in 0..n {
        let f = q * t.cf * t.solidity * t.width * dz;
        let z = (i as f64 + 0.5) * dz;
        sf += f;
        sm += f * z;
    }
    let (_, _, a_shear, a_moment) = wind_load(t.antennas, t.v, t.rho);
    let moment = sm + a_moment;
    let shear = sf + a_shear;
    let fs = if moment > 0.0 && t.footing > 0.0 && t.weight > 0.0 { Some((t.weight * 1000.0 * t.footing / 2.0) / moment) } else { None };
    TowerBase {
        q,
        shaft_force: sf,
        shaft_moment: sm,
        antennas_force: a_shear,
        antennas_moment: a_moment,
        shear,
        moment,
        vertical: t.weight,
        fs_overturn: fs,
    }
}

/// `diffractionV(h, d1, d2, lambda)`: v = h sqrt(2 (d1 + d2) / (lambda d1 d2)); h = how far the obstruction rises above the
/// straight line (m, negative when the line clears it), d1 and d2 in metres.
pub fn diffraction_v(h: f64, d1: f64, d2: f64, lambda: f64) -> f64 {
    h * ((2.0 * (d1 + d2)) / (lambda * d1 * d2)).sqrt()
}
/// `knifeEdgeLoss(v)`: single knife-edge diffraction loss, ITU-R P.526 (the closed approximation); 0 for v <= -0.78.
pub fn knife_edge_loss(v: f64) -> f64 {
    if v > -0.78 { 6.9 + 20.0 * (((v - 0.1).powi(2) + 1.0).sqrt() + v - 0.1).log10() } else { 0.0 }
}

/// A transmitter: position and antenna height above the ground.
#[derive(Clone, Copy, Debug)]
pub struct Tx {
    pub x: f64,
    pub y: f64,
    pub h: f64,
}
/// Options of [`coverage`] (the JS defaults in `Default`).
#[derive(Clone, Copy, Debug)]
pub struct CoverageOpts {
    pub f: f64,
    pub pt: f64,
    pub gt: f64,
    pub gr: f64,
    pub sensitivity: f64,
    pub rx_h: f64,
    pub radius: f64,
    pub step: f64,
    pub k: f64,
    pub clutter: f64,
    pub samples: f64,
    pub other: f64,
}
impl Default for CoverageOpts {
    fn default() -> Self {
        Self {
            f: 2.0,
            pt: 30.0,
            gt: 10.0,
            gr: 0.0,
            sensitivity: -90.0,
            rx_h: 2.0,
            radius: 5000.0,
            step: 100.0,
            k: 4.0 / 3.0,
            clutter: 0.0,
            samples: 40.0,
            other: 0.0,
        }
    }
}
/// A grid of received power (`pr` is f32 with NaN for unknown cells, row by row).
#[derive(Clone, Debug)]
pub struct Coverage {
    pub nx: usize,
    pub x0: f64,
    pub y0: f64,
    pub step: f64,
    pub pr: Vec<f32>,
    pub covered: f64,
    pub cells: usize,
}
/// `coverage(ground, tx, opts)`: the received power from a transmitter at every point of a square grid around it, over the
/// terrain (`ground(x, y)` gives m or NaN for unknown: the cell is left out). Each cell: free-space loss plus the knife-edge
/// loss of the worst obstruction on the straight path (the main-edge method).
pub fn coverage(ground: &dyn Fn(f64, f64) -> f64, tx: Tx, o: &CoverageOpts) -> Coverage {
    let lam = C / (o.f * 1000.0);
    let n = cc_cad::js::max(1.0, (o.radius / o.step).floor()) as usize;
    let nx = 2 * n + 1;
    let mut pr = vec![f32::NAN; nx * nx];
    let (x0, y0) = (tx.x - n as f64 * o.step, tx.y - n as f64 * o.step);
    let gz = ground(tx.x, tx.y);
    if !gz.is_finite() {
        return Coverage { nx, x0, y0, step: o.step, pr, covered: 0.0, cells: 0 };
    }
    let z_a = gz + tx.h;
    let (mut known, mut ok) = (0usize, 0usize);
    for j in 0..nx {
        for i in 0..nx {
            let (x, y) = (x0 + i as f64 * o.step, y0 + j as f64 * o.step);
            let d = hypot(x - tx.x, y - tx.y);
            if d > o.radius + 1e-9 {
                continue;
            }
            let z = ground(x, y);
            if !z.is_finite() {
                continue;
            }
            known += 1;
            let d_km = cc_cad::js::max(d, o.step / 4.0) / 1000.0;
            let z_b = z + o.rx_h;
            let m = cc_cad::js::max(2.0, cc_cad::js::min(o.samples, (d / o.step * 2.0).ceil())) as usize;
            let mut vmax = f64::NEG_INFINITY;
            for s in 1..m {
                let u = s as f64 / m as f64;
                let (px, py) = (tx.x + (x - tx.x) * u, tx.y + (y - tx.y) * u);
                let gp = ground(px, py);
                if !gp.is_finite() {
                    continue;
                }
                let d1 = d * u;
                let d2 = d - d1;
                let line = z_a + (z_b - z_a) * u;
                let bulge = ((d1 / 1000.0) * (d2 / 1000.0)) / (12.74 * o.k);
                let hh = gp + o.clutter + bulge - line;
                let v = diffraction_v(hh, d1, d2, lam);
                if v > vmax {
                    vmax = v;
                }
            }
            let loss = fspl(d_km, o.f * 1000.0) + if vmax > f64::NEG_INFINITY { knife_edge_loss(vmax) } else { 0.0 } + o.other;
            let p = o.pt + o.gt + o.gr - loss;
            if let Some(c) = pr.get_mut(i + nx * j) {
                *c = p as f32;
            }
            if p >= o.sensitivity {
                ok += 1;
            }
        }
    }
    Coverage { nx, x0, y0, step: o.step, pr, covered: if known > 0 { ok as f64 / known as f64 } else { 0.0 }, cells: known }
}

/// A lattice tower's leg forces.
#[derive(Clone, Copy, Debug)]
pub struct Legs {
    pub compression: f64,
    pub tension: f64,
    pub utilization: Option<f64>,
    pub pcr: Option<f64>,
    pub buckling_util: Option<f64>,
}
/// Inputs of [`tower_legs`] (the JS defaults in `new`).
#[derive(Clone, Copy, Debug)]
pub struct LegsIn {
    pub legs: u8,
    pub width: f64,
    pub moment: f64,
    pub vertical: f64,
    pub leg_capacity: f64,
    pub load_factor: f64,
    pub e: f64,
    pub i: f64,
    pub l: f64,
    pub k: f64,
}
impl LegsIn {
    pub fn new(width: f64, moment: f64) -> Self {
        Self { legs: 4, width, moment, vertical: 0.0, leg_capacity: 0.0, load_factor: 1.0, e: 200.0, i: 0.0, l: 0.0, k: 1.0 }
    }
}
/// `towerLegs(...)`: a lattice tower's legs under the wind moment and the dead weight, and each leg's buckling as a column.
/// Statics only (equal legs): a square tower (4) has the windward leg pair carrying M/(2 w) each, a triangular one (3) an
/// apex leg M/h with h = w sqrt(3)/2. Euler buckling Pcr = pi2 E I / (K L)2 with E in GPa, I in cm4, L in m. A planning aid,
/// not a code check.
pub fn tower_legs(t: &LegsIn) -> Legs {
    let (w, m, dead) = (t.width, t.moment / 1000.0, t.vertical);
    let lever = if t.legs == 3 { (w * 3f64.sqrt()) / 2.0 } else { 2.0 * w };
    let n = if t.legs == 3 { 3.0 } else { 4.0 };
    let wind = if m > 0.0 && w > 0.0 { m / lever } else { 0.0 };
    let share = dead / n;
    let compression = (wind + share) * t.load_factor;
    let tension = js_max0(wind - share) * t.load_factor;
    let pcr = if t.i > 0.0 && t.l > 0.0 {
        Some((std::f64::consts::PI.powi(2) * t.e * 1e9 * t.i * 1e-8) / (t.k * t.l).powi(2) / 1000.0)
    } else {
        None
    };
    Legs {
        compression,
        tension,
        utilization: if t.leg_capacity > 0.0 { Some(compression / t.leg_capacity) } else { None },
        pcr,
        buckling_util: pcr.filter(|p| *p != 0.0).map(|p| compression / p),
    }
}
