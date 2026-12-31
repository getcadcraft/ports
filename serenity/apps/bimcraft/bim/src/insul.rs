//! insul.js — single-number ratings of sound insulation and the mass law (ISO 717-1 / -2 shifting-curve method).
//! `airborne_rating`, `impact_rating`, `mass_law_r`, `critical_frequency`, `mass_law_bands`, `MATERIALS`.

use serde_json::Value as J;

use crate::js::round;
use crate::jsv::num;

pub const THIRD_OCTAVES: [f64; 16] =
    [100.0, 125.0, 160.0, 200.0, 250.0, 315.0, 400.0, 500.0, 630.0, 800.0, 1000.0, 1250.0, 1600.0, 2000.0, 2500.0, 3150.0];
pub const REF_AIRBORNE: [f64; 16] = [33.0, 36.0, 39.0, 42.0, 45.0, 48.0, 51.0, 52.0, 53.0, 54.0, 55.0, 56.0, 56.0, 56.0, 56.0, 56.0];
pub const REF_IMPACT: [f64; 16] = [62.0, 62.0, 62.0, 62.0, 62.0, 62.0, 61.0, 60.0, 59.0, 58.0, 57.0, 54.0, 51.0, 48.0, 45.0, 42.0];
pub const SPECTRUM_1: [f64; 16] =
    [-29.0, -26.0, -23.0, -21.0, -19.0, -17.0, -15.0, -13.0, -12.0, -11.0, -10.0, -9.0, -9.0, -9.0, -9.0, -9.0];
pub const SPECTRUM_2: [f64; 16] =
    [-20.0, -20.0, -18.0, -16.0, -15.0, -14.0, -13.0, -12.0, -11.0, -9.0, -8.0, -9.0, -10.0, -11.0, -13.0, -15.0];
const AT_500: usize = 7;
const ERR_SIXTEEN: &str = "sixteen third-octave values from 100 Hz to 3150 Hz are needed";
const ERR_NO_FIT: &str = "no position of the reference curve fits";

/// `clean(v)`: sixteen finite numbers (each read as `+x`), else the JavaScript's error text.
pub fn clean(v: &J) -> Result<[f64; 16], &'static str> {
    let a = v.as_array().filter(|a| a.len() == THIRD_OCTAVES.len()).ok_or(ERR_SIXTEEN)?;
    let mut out = [0.0; 16];
    for (o, x) in out.iter_mut().zip(a) {
        let n = num(Some(x));
        if !n.is_finite() {
            return Err(ERR_SIXTEEN);
        }
        *o = n;
    }
    Ok(out)
}

fn at(a: &[f64; 16], i: usize) -> f64 {
    a.get(i).copied().unwrap_or(f64::NAN)
}

/// `sumBelow(R, shift)`: the unfavourable deviations of R below the shifted airborne curve.
pub fn sum_below(r: &[f64; 16], shift: f64) -> f64 {
    r.iter().enumerate().fold(0.0, |s, (i, x)| s + f64::max(0.0, at(&REF_AIRBORNE, i) + shift - x))
}

/// `sumAbove(L, shift)`: the unfavourable deviations of L above the shifted impact curve.
pub fn sum_above(l: &[f64; 16], shift: f64) -> f64 {
    l.iter().enumerate().fold(0.0, |s, (i, x)| s + f64::max(0.0, x - (at(&REF_IMPACT, i) + shift)))
}

fn adapt(spec: &[f64; 16], r: &[f64; 16]) -> f64 {
    -10.0 * spec.iter().enumerate().fold(0.0, |s, (i, lj)| s + 10f64.powf((lj - at(r, i)) / 10.0)).log10()
}

/// `airborneRating`'s result.
#[derive(Clone, Debug, PartialEq)]
pub struct Airborne {
    pub rw: f64,
    pub c: f64,
    pub ctr: f64,
    pub shift: f64,
    pub sum_unfavourable: f64,
}

/// `|| 0`: `-0` and NaN become 0.
fn or0(x: f64) -> f64 {
    if x.is_nan() || x == 0.0 { 0.0 } else { x }
}

/// `airborneRating(R)`.
pub fn airborne_rating(rin: &J) -> Result<Airborne, &'static str> {
    let r = clean(rin)?;
    let mut shift = f64::NEG_INFINITY;
    for s in -80..=80 {
        let s = f64::from(s);
        if sum_below(&r, s) <= 32.0 {
            shift = s;
        } else if shift > f64::NEG_INFINITY {
            break;
        }
    }
    if shift == f64::NEG_INFINITY {
        return Err(ERR_NO_FIT);
    }
    let rw = at(&REF_AIRBORNE, AT_500) + shift;
    Ok(Airborne {
        rw,
        c: or0(round(adapt(&SPECTRUM_1, &r) - rw)),
        ctr: or0(round(adapt(&SPECTRUM_2, &r) - rw)),
        shift,
        sum_unfavourable: sum_below(&r, shift),
    })
}

/// `impactRating`'s result.
#[derive(Clone, Debug, PartialEq)]
pub struct Impact {
    pub lnw: f64,
    pub ci: f64,
    pub shift: f64,
    pub sum_unfavourable: f64,
}

/// `impactRating(L)`.
pub fn impact_rating(lin: &J) -> Result<Impact, &'static str> {
    let l = clean(lin)?;
    let mut shift: Option<f64> = None;
    for s in (-80..=80).rev() {
        let s = f64::from(s);
        if sum_above(&l, s) <= 32.0 {
            shift = Some(s);
        } else if shift.is_some() {
            break;
        }
    }
    let shift = shift.ok_or(ERR_NO_FIT)?;
    let lnw = at(&REF_IMPACT, AT_500) + shift;
    let sum = 10.0 * l.iter().take(15).fold(0.0, |s, x| s + 10f64.powf(x / 10.0)).log10();
    Ok(Impact { lnw, ci: round(sum - 15.0 - lnw), shift, sum_unfavourable: sum_above(&l, shift) })
}

/// `massLawR(m, f)`: `20 lg (m f) − 47` dB.
pub fn mass_law_r(m: f64, f: f64) -> f64 {
    20.0 * (m * f).log10() - 47.0
}

/// A plain panel: density kg/m³, Young's modulus Pa, Poisson ratio.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Panel {
    pub rho: f64,
    pub e: f64,
    pub nu: f64,
    pub h: f64,
}

/// `criticalFrequency({ rho, E, nu, h })` (`nu` defaults to 0.2 in the JavaScript: pass it).
pub fn critical_frequency(p: &Panel) -> f64 {
    (343.0 * 343.0) / (2.0 * std::f64::consts::PI * p.h) * ((12.0 * p.rho * (1.0 - p.nu * p.nu)) / p.e).sqrt()
}

/// `MATERIALS`: name, rho, E, nu.
pub const MATERIALS: [(&str, f64, f64, f64); 6] = [
    ("concrete", 2300.0, 25e9, 0.2),
    ("brick", 1800.0, 10e9, 0.2),
    ("gypsum", 800.0, 2.5e9, 0.3),
    ("glass", 2500.0, 70e9, 0.22),
    ("steel", 7850.0, 210e9, 0.3),
    ("timber", 500.0, 10e9, 0.3),
];

/// `massLawBands`' result: `bands` pairs a frequency with `R` (None above fc / 2).
#[derive(Clone, Debug, PartialEq)]
pub struct MassLaw {
    pub fc: f64,
    pub m: f64,
    pub bands: Vec<(f64, Option<f64>)>,
}

/// `massLawBands({ rho, E, nu, h })`.
pub fn mass_law_bands(p: &Panel) -> MassLaw {
    let fc = critical_frequency(p);
    let m = p.rho * p.h;
    MassLaw {
        fc,
        m,
        bands: [125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0]
            .iter()
            .map(|&f| (f, if f <= fc / 2.0 { Some(mass_law_r(m, f)) } else { None }))
            .collect(),
    }
}
