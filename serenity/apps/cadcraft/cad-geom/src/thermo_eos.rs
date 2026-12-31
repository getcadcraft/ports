//! process/eos.js (CadCraft 0.17.0): cubic equations of state, Peng-Robinson (1976, with the 1978 extension for omega > 0.49) and
//! Soave-Redlich-Kwong (1972), in the generic form of Smith/Van Ness/Abbott eq. 3.41. Fugacity coefficients, enthalpy and entropy departures
//! are the standard closed forms. Pure arithmetic; the result is the JavaScript's to the last digits the Newton polish leaves.
#![allow(clippy::arithmetic_side_effects, clippy::indexing_slicing, clippy::needless_range_loop)]

use crate::thermo_data::{Component, R};

/// 'pr' | 'srk'
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Pr,
    Srk,
}
impl Kind {
    pub fn parse(s: &str) -> Option<Kind> {
        match s {
            "pr" => Some(Kind::Pr),
            "srk" => Some(Kind::Srk),
            _ => None,
        }
    }
    fn sigma(self) -> f64 {
        match self {
            Kind::Pr => 1.0 + std::f64::consts::SQRT_2,
            Kind::Srk => 1.0,
        }
    }
    fn eps(self) -> f64 {
        match self {
            Kind::Pr => 1.0 - std::f64::consts::SQRT_2,
            Kind::Srk => 0.0,
        }
    }
    fn oa(self) -> f64 {
        if self == Kind::Pr { 0.45724 } else { 0.42748 }
    }
    fn ob(self) -> f64 {
        if self == Kind::Pr { 0.07780 } else { 0.08664 }
    }
    fn zc(self) -> f64 {
        if self == Kind::Pr { 0.3074 } else { 1.0 / 3.0 }
    }
    fn kappa(self, w: f64) -> f64 {
        match self {
            Kind::Pr if w <= 0.49 => 0.37464 + 1.54226 * w - 0.26992 * w * w,
            Kind::Pr => 0.379642 + 1.48503 * w - 0.164423 * w * w + 0.016666 * w * w * w,
            Kind::Srk => 0.480 + 1.574 * w - 0.176 * w * w,
        }
    }
}

/// `cubicRoots(c2, c1, c0)`: real roots of z^3 + c2 z^2 + c1 z + c0 = 0, ascending, each polished by three Newton steps.
pub fn cubic_roots(c2: f64, c1: f64, c0: f64) -> Vec<f64> {
    let p = c1 - c2 * c2 / 3.0;
    let q = 2.0 * c2 * c2 * c2 / 27.0 - c2 * c1 / 3.0 + c0;
    let sh = -c2 / 3.0;
    let disc = q * q / 4.0 + p * p * p / 27.0;
    let mut roots: Vec<f64>;
    if disc > 1e-30 {
        let s = disc.sqrt();
        let u = (-q / 2.0 + s).cbrt();
        let v = (-q / 2.0 - s).cbrt();
        roots = vec![u + v + sh];
    } else if p == 0.0 && q == 0.0 {
        roots = vec![sh];
    } else {
        let m = 2.0 * (-p / 3.0).sqrt();
        let arg = (-1.0_f64).max(1.0_f64.min((3.0 * q) / (p * m)));
        let th = arg.acos() / 3.0;
        let pi = std::f64::consts::PI;
        roots = vec![m * th.cos() + sh, m * (th - 2.0 * pi / 3.0).cos() + sh, m * (th - 4.0 * pi / 3.0).cos() + sh];
        roots.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        if disc > -1e-30 && (roots[0] - roots[1]).abs() < 1e-9 {
            roots = vec![roots[0], roots[2]];
        }
    }
    let f = |z: f64| ((z + c2) * z + c1) * z + c0;
    let d = |z: f64| (3.0 * z + 2.0 * c2) * z + c1;
    let mut out: Vec<f64> = roots
        .into_iter()
        .map(|mut z| {
            for _ in 0..3 {
                let dd = d(z);
                if dd == 0.0 {
                    break;
                }
                let zn = z - f(z) / dd;
                if !zn.is_finite() {
                    break;
                }
                z = zn;
            }
            z
        })
        .collect();
    out.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    out
}

/// The mixture terms at T for a composition.
#[derive(Clone, Debug)]
pub struct Mix {
    pub a: f64,
    pub da: f64,
    pub b: f64,
    pub aij: Vec<Vec<f64>>,
}
/// `roots(T, P, y)`: the physical compressibility roots (above beta), ascending, and what they came from.
#[derive(Clone, Debug)]
pub struct Roots {
    pub z: Vec<f64>,
    pub beta: f64,
    pub a: f64,
    pub mx: Mix,
}
/// Enthalpy and entropy departures.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Departure {
    pub h: f64,
    pub s: f64,
}

/// A cubic EOS for a list of (SI) components.
#[derive(Clone, Debug)]
pub struct Cubic {
    pub kind: Kind,
    pub comps: Vec<Component>,
    pub n: usize,
    pub kij: Vec<Vec<f64>>,
    ac: Vec<f64>,
    b: Vec<f64>,
    kap: Vec<f64>,
}
impl Cubic {
    /// `new Cubic(comps, model, kij)`: `kij` a symmetric matrix or None.
    pub fn new(comps: &[Component], kind: Kind, kij: Option<&[Vec<f64>]>) -> Cubic {
        let n = comps.len();
        let kij = kij.map_or_else(|| vec![vec![0.0; n]; n], <[Vec<f64>]>::to_vec);
        Cubic {
            kind,
            comps: comps.to_vec(),
            n,
            kij,
            ac: comps.iter().map(|c| kind.oa() * R * R * c.tc * c.tc / c.pc).collect(),
            b: comps.iter().map(|c| kind.ob() * R * c.tc / c.pc).collect(),
            kap: comps.iter().map(|c| kind.kappa(c.omega)).collect(),
        }
    }
    fn k(&self, i: usize, j: usize) -> f64 {
        self.kij.get(i).and_then(|r| r.get(j)).copied().unwrap_or(f64::NAN)
    }
    /// pure-component a_i(T), da_i/dT
    fn pure(&self, t: f64) -> (Vec<f64>, Vec<f64>) {
        let (mut a, mut da) = (Vec::new(), Vec::new());
        for i in 0..self.n {
            let c = &self.comps[i];
            let sq = 1.0 + self.kap[i] * (1.0 - (t / c.tc).sqrt());
            a.push(self.ac[i] * sq * sq);
            da.push(-self.ac[i] * self.kap[i] * sq / (t * c.tc).sqrt());
        }
        (a, da)
    }
    pub fn mix(&self, t: f64, y: &[f64]) -> Mix {
        let (a, da) = self.pure(t);
        let n = self.n;
        let (mut am, mut dam, mut bm) = (0.0, 0.0, 0.0);
        let mut aij = vec![vec![0.0; n]; n];
        for i in 0..n {
            bm += y[i] * self.b[i];
            for j in 0..n {
                let s = (a[i] * a[j]).sqrt();
                let k = 1.0 - self.k(i, j);
                aij[i][j] = s * k;
                am += y[i] * y[j] * s * k;
                if s > 0.0 {
                    dam += y[i] * y[j] * k * 0.5 * s * (da[i] / a[i] + da[j] / a[j]);
                }
            }
        }
        Mix { a: am, da: dam, b: bm, aij }
    }
    pub fn roots(&self, t: f64, p: f64, y: &[f64]) -> Roots {
        let mx = self.mix(t, y);
        let beta = mx.b * p / (R * t);
        let a = mx.a * p / (R * t * R * t);
        let (eps, sigma) = (self.kind.eps(), self.kind.sigma());
        let (u, w) = (eps + sigma, eps * sigma);
        let c2 = u * beta - 1.0 - beta;
        let c1 = w * beta * beta - (1.0 + beta) * u * beta + a;
        let c0 = -(1.0 + beta) * w * beta * beta - a * beta;
        let z = cubic_roots(c2, c1, c0).into_iter().filter(|z| *z > beta * (1.0 + 1e-12)).collect();
        Roots { z, beta, a, mx }
    }
    /// ln of the fugacity coefficients of every component for root `zz`.
    pub fn lnphi(&self, t: f64, p: f64, y: &[f64], zz: f64, r: Option<&Roots>) -> Vec<f64> {
        let own;
        let r = match r {
            Some(r) => r,
            None => {
                own = self.roots(t, p, y);
                &own
            }
        };
        let (beta, mx) = (r.beta, &r.mx);
        let (s, e) = (self.kind.sigma(), self.kind.eps());
        let i_ = ((zz + s * beta) / (zz + e * beta)).ln() / (s - e);
        let qv = mx.a / (mx.b * R * t);
        (0..self.n)
            .map(|i| {
                let mut sum = 0.0;
                for j in 0..self.n {
                    sum += y[j] * mx.aij[i][j];
                }
                self.b[i] / mx.b * (zz - 1.0) - (zz - beta).ln() - qv * (2.0 * sum / mx.a - self.b[i] / mx.b) * i_
            })
            .collect()
    }
    /// departures at (T, P) for root `zz`: H - Hig, S - Sig at the same T and P.
    pub fn departure(&self, t: f64, p: f64, y: &[f64], zz: f64, r: Option<&Roots>) -> Departure {
        let own;
        let r = match r {
            Some(r) => r,
            None => {
                own = self.roots(t, p, y);
                &own
            }
        };
        let (beta, mx) = (r.beta, &r.mx);
        let (s, e) = (self.kind.sigma(), self.kind.eps());
        let i_ = ((zz + s * beta) / (zz + e * beta)).ln() / (s - e);
        Departure { h: R * t * (zz - 1.0) + (t * mx.da - mx.a) / mx.b * i_, s: R * (zz - beta).ln() + mx.da / mx.b * i_ }
    }
    /// Is root `zz` liquid-like? Density above the critical-density line b/v = Omega_b/Z_c of the model.
    pub fn liquid_like(&self, zz: f64, beta: f64) -> bool {
        beta / zz > self.kind.ob() / self.kind.zc()
    }
    /// Gibbs-energy proxy sum y ln(phi y) for picking the stable root of one composition.
    pub fn gibbs(&self, t: f64, p: f64, y: &[f64], zz: f64, r: &Roots) -> f64 {
        let lp = self.lnphi(t, p, y, zz, Some(r));
        let mut g = 0.0;
        for i in 0..self.n {
            if y[i] > 0.0 {
                g += y[i] * (y[i].ln() + lp[i]);
            }
        }
        g
    }
    /// Pure-component vapour pressure at T (Pa) from equal fugacity of the two roots (`i` = component index), or None above Tc.
    pub fn psat(&self, i: usize, t: f64, guess: Option<f64>) -> Option<f64> {
        let c = &self.comps[i];
        if t >= c.tc {
            return None;
        }
        let sub = Cubic::new(std::slice::from_ref(c), self.kind, None);
        let y = [1.0];
        let mut p = guess.filter(|g| *g != 0.0).unwrap_or_else(|| c.pc * (5.373 * (1.0 + c.omega) * (1.0 - c.tc / t)).exp());
        for _ in 0..100 {
            let r = sub.roots(t, p, &y);
            if r.z.len() < 2 {
                p *= if !r.z.is_empty() && sub.liquid_like(r.z[0], r.beta) { 0.9 } else { 1.1 };
                continue;
            }
            let (zl, zv) = (r.z[0], r.z[r.z.len() - 1]);
            let lf = sub.lnphi(t, p, &y, zl, Some(&r))[0];
            let vf = sub.lnphi(t, p, &y, zv, Some(&r))[0];
            let d = lf - vf;
            if d.abs() < 1e-12 {
                return Some(p);
            }
            p *= d.exp();
        }
        Some(p)
    }
}
