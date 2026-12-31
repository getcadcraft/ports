//! process/activity.js (CadCraft 0.17.0): liquid activity-coefficient models NRTL, UNIQUAC and Wilson, and Henry's law, for the property
//! package ([`crate::thermo::Thermo`]). Equations as published (Renon & Prausnitz 1968; Abrams & Prausnitz 1975; Wilson 1964). Parameters are
//! the person's: each matrix is `a` and `b` with `p_ij = a_ij + b_ij / T`; diagonals are ignored. Every model returns ln gamma for a mole-fraction
//! vector.
#![allow(clippy::arithmetic_side_effects, clippy::indexing_slicing, clippy::needless_range_loop)]

/// NRTL's alpha: one number, or a matrix.
#[derive(Clone, Debug, PartialEq)]
pub enum Alpha {
    /// not given: 0.3
    Default,
    One(f64),
    Matrix(Vec<Vec<f64>>),
}

/// A model's parameters: `a`, `b` (temperature form), NRTL `alpha`, UNIQUAC `z` (0 = the default 10), `r` and `q`.
#[derive(Clone, Debug, PartialEq)]
pub struct Params {
    pub a: Vec<Vec<f64>>,
    pub b: Vec<Vec<f64>>,
    pub alpha: Alpha,
    pub z: f64,
    pub r: Vec<f64>,
    pub q: Vec<f64>,
}
impl Default for Params {
    fn default() -> Self {
        Params { a: Vec::new(), b: Vec::new(), alpha: Alpha::Default, z: 0.0, r: Vec::new(), q: Vec::new() }
    }
}

fn at(m: &[Vec<f64>], i: usize, j: usize) -> f64 {
    m.get(i).and_then(|r| r.get(j)).copied().filter(|v| *v != 0.0 && !v.is_nan()).unwrap_or(0.0)
}
fn mat(p: &Params, n: usize, t: f64) -> Vec<Vec<f64>> {
    (0..n).map(|i| (0..n).map(|j| if i == j { 0.0 } else { at(&p.a, i, j) + at(&p.b, i, j) / t }).collect()).collect()
}

/// `lnGammaNRTL(x, T, par)`
pub fn ln_gamma_nrtl(x: &[f64], t: f64, par: &Params) -> Vec<f64> {
    let n = x.len();
    let tau = mat(par, n, t);
    let al = |i: usize, j: usize| match &par.alpha {
        Alpha::Matrix(m) => m.get(i).and_then(|r| r.get(j)).copied().unwrap_or(f64::NAN),
        Alpha::One(v) => *v,
        Alpha::Default => 0.3,
    };
    let g: Vec<Vec<f64>> = tau
        .iter()
        .enumerate()
        .map(|(i, row)| row.iter().enumerate().map(|(j, tt)| if i == j { 1.0 } else { (-al(i, j) * tt).exp() }).collect())
        .collect();
    let mut s = vec![0.0; n];
    let mut c = vec![0.0; n];
    for j in 0..n {
        for k in 0..n {
            s[j] += x[k] * g[k][j];
            c[j] += x[k] * tau[k][j] * g[k][j];
        }
    }
    (0..n)
        .map(|i| {
            let mut v = c[i] / s[i];
            for j in 0..n {
                v += x[j] * g[i][j] / s[j] * (tau[i][j] - c[j] / s[j]);
            }
            v
        })
        .collect()
}

/// `lnGammaWilson(x, T, par)`
pub fn ln_gamma_wilson(x: &[f64], t: f64, par: &Params) -> Vec<f64> {
    let n = x.len();
    let ln = mat(par, n, t);
    let l: Vec<Vec<f64>> =
        ln.iter().enumerate().map(|(i, row)| row.iter().enumerate().map(|(j, v)| if i == j { 1.0 } else { v.exp() }).collect()).collect();
    let mut s = vec![0.0; n];
    for i in 0..n {
        for j in 0..n {
            s[i] += x[j] * l[i][j];
        }
    }
    (0..n)
        .map(|i| {
            let mut tt = 0.0;
            for k in 0..n {
                tt += x[k] * l[k][i] / s[k];
            }
            1.0 - s[i].ln() - tt
        })
        .collect()
}

/// `lnGammaUNIQUAC(x, T, par)`; `r` and `q` must have one number per component.
pub fn ln_gamma_uniquac(x: &[f64], t: f64, par: &Params) -> Vec<f64> {
    let n = x.len();
    let ln = mat(par, n, t);
    let tau: Vec<Vec<f64>> =
        ln.iter().enumerate().map(|(i, row)| row.iter().enumerate().map(|(j, v)| if i == j { 1.0 } else { v.exp() }).collect()).collect();
    let z = if par.z != 0.0 && !par.z.is_nan() { par.z } else { 10.0 };
    let (r, q) = (&par.r, &par.q);
    let (mut sr, mut sq) = (0.0, 0.0);
    for i in 0..n {
        sr += x[i] * r[i];
        sq += x[i] * q[i];
    }
    let phi: Vec<f64> = (0..n).map(|i| x[i] * r[i] / sr).collect();
    let th: Vec<f64> = (0..n).map(|i| x[i] * q[i] / sq).collect();
    let l: Vec<f64> = (0..n).map(|i| z / 2.0 * (r[i] - q[i]) - (r[i] - 1.0)).collect();
    let mut sl = 0.0;
    for j in 0..n {
        sl += x[j] * l[j];
    }
    let mut sj = vec![0.0; n];
    for j in 0..n {
        for k in 0..n {
            sj[j] += th[k] * tau[k][j];
        }
    }
    (0..n)
        .map(|i| {
            let comb = (if x[i] > 0.0 { (phi[i] / x[i]).ln() + z / 2.0 * q[i] * (th[i] / phi[i]).ln() } else { 0.0 }) + l[i]
                - (if x[i] > 0.0 { phi[i] / x[i] } else { r[i] / sr }) * sl;
            let mut res = 0.0;
            for j in 0..n {
                res += th[j] * tau[i][j] / sj[j];
            }
            comb + q[i] * (1.0 - sj[i].ln() - res)
        })
        .collect()
}

/// A model's function: ln gamma of mole fractions at T.
pub type GammaFn = fn(&[f64], f64, &Params) -> Vec<f64>;

/// `GAMMA[model]`: the model's function, or None.
pub fn gamma_fn(model: &str) -> Option<GammaFn> {
    match model {
        "nrtl" => Some(ln_gamma_nrtl),
        "wilson" => Some(ln_gamma_wilson),
        "uniquac" => Some(ln_gamma_uniquac),
        _ => None,
    }
}

/// `lnGammaInfinity(model, T, par)`: closed-form infinite-dilution limits of a binary ('nrtl' | 'wilson'); None for another model.
pub fn ln_gamma_infinity(model: &str, t: f64, par: &Params) -> Option<[f64; 2]> {
    let m = mat(par, 2, t);
    match model {
        "nrtl" => {
            let al = match &par.alpha {
                Alpha::Matrix(a) => a.first().and_then(|r| r.get(1)).copied().unwrap_or(f64::NAN),
                Alpha::One(v) => *v,
                Alpha::Default => 0.3,
            };
            Some([m[1][0] + m[0][1] * (-al * m[0][1]).exp(), m[0][1] + m[1][0] * (-al * m[1][0]).exp()])
        }
        "wilson" => {
            let (l12, l21) = (m[0][1].exp(), m[1][0].exp());
            Some([-l12.ln() + 1.0 - l21, -l21.ln() + 1.0 - l12])
        }
        _ => None,
    }
}

/// `HENRY_WATER_298`: mole-fraction H in bar of gases in water at 25 C (approximate to about 5 %).
pub const HENRY_WATER_298: [(&str, f64); 9] = [
    ("oxygen", 4.4e4),
    ("nitrogen", 8.6e4),
    ("hydrogen", 7.1e4),
    ("methane", 4.1e4),
    ("co2", 1.67e3),
    ("co", 5.8e4),
    ("h2s", 5.5e2),
    ("ethane", 3.0e4),
    ("ethylene", 1.2e4),
];

/// `henry(H298bar, T, dlnHdInvT)`: H in Pa.
pub fn henry(h298_bar: f64, t: f64, dln_h_d_inv_t: f64) -> f64 {
    h298_bar * 1e5 * (dln_h_d_inv_t * (1.0 / t - 1.0 / 298.15)).exp()
}
