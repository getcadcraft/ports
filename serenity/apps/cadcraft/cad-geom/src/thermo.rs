//! process/thermo.js (CadCraft 0.17.0): the property package. One type, [`Thermo`], for a list of components and a model: `pr` | `srk`
//! (cubic equation of state for both phases, with a kij matrix), `ideal` (Raoult's law with Antoine vapour pressures, ideal gas), `nrtl` |
//! `wilson` | `uniquac` (gamma-phi: activity-coefficient liquid, ideal-gas vapour, optional Henry's-law solutes). Flashes: PT (vapour-liquid, with a
//! stability test for the EOS models), PH, PS, PVF, liquid-liquid for the activity models, and bubble and dew points at a given T or P. Units are
//! SI (T K, P Pa, energies J/mol). Enthalpy has the elements-at-298.15-K reference; entropy is relative (ideal gas, 298.15 K, 1 bar = 0).
//!
//! Where it differs from the JavaScript: a JavaScript `throw` is an `Err(ThermoError)`; an activity model needs its parameters when the package
//! is made (the JavaScript fails at the first flash); the outside pure-fluid backend (`registerPureFluidBackend`) is the argument of
//! [`Thermo::pure_props`] instead of a module variable; the flash results are typed structs (`V` is `vfrac`, `v` is `vol`).
#![allow(clippy::arithmetic_side_effects, clippy::indexing_slicing, clippy::needless_range_loop)]

use std::collections::HashMap;

use crate::thermo_activity::{Params, gamma_fn};
use crate::thermo_data::{Component, P0, R, T0, component, normalise};
use crate::thermo_eos::{Cubic, Kind, Roots};

/// What the JavaScript throws.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThermoError(pub String);
impl std::fmt::Display for ThermoError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for ThermoError {}
type Res<T> = Result<T, ThermoError>;
fn err<T>(s: impl Into<String>) -> Res<T> {
    Err(ThermoError(s.into()))
}

/// `Math.max` (NaN when either is NaN)
fn jmax(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else if a > b {
        a
    } else {
        b
    }
}
fn jmin(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else if a < b {
        a
    } else {
        b
    }
}
fn sum(a: &[f64]) -> f64 {
    let mut s = 0.0;
    for v in a {
        s += v;
    }
    s
}
fn normed(a: &[f64]) -> Vec<f64> {
    let s = sum(a);
    if s > 0.0 { a.iter().map(|v| v / s).collect() } else { a.to_vec() }
}
fn max_abs(a: &[f64], b: &[f64]) -> f64 {
    let mut m = 0.0;
    for i in 0..a.len() {
        m = jmax(m, (a[i] - b.get(i).copied().unwrap_or(f64::NAN)).abs());
    }
    m
}
fn first(z: &[f64]) -> f64 {
    z.first().copied().unwrap_or(f64::NAN)
}
fn last(z: &[f64]) -> f64 {
    z.last().copied().unwrap_or(f64::NAN)
}

/// A component to ask for: a built-in id, or the person's own.
#[derive(Clone, Debug)]
pub enum CompSpec {
    Id(String),
    Own(Box<Component>),
}
/// A Henry's-law solute: `H298bar` and `dlnHdInvT`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HenrySpec {
    pub h298_bar: f64,
    pub dln_h_d_inv_t: f64,
}
/// `new Thermo(opts)`
#[derive(Clone, Debug, Default)]
pub struct Opts {
    pub components: Vec<CompSpec>,
    /// default 'pr'
    pub model: Option<String>,
    pub kij: Option<Vec<Vec<f64>>>,
    pub params: Option<Params>,
    pub henry: HashMap<String, HenrySpec>,
}

/// One phase of a result.
#[derive(Clone, Debug, PartialEq)]
pub struct Phase {
    /// 'vapor' | 'liquid' | 'liquid2'
    pub kind: &'static str,
    pub frac: f64,
    pub x: Vec<f64>,
    pub h: f64,
    pub s: f64,
    pub v: f64,
    pub z: Option<f64>,
}
/// A flash result: `{ T, P, z, V, phases, H, S, v, state }` (`iter` when it came from successive substitution).
#[derive(Clone, Debug, PartialEq)]
pub struct Flash {
    pub t: f64,
    pub p: f64,
    pub z: Vec<f64>,
    /// the vapour fraction (JavaScript `V`)
    pub vfrac: f64,
    pub phases: Vec<Phase>,
    pub h: f64,
    pub s: f64,
    /// molar volume (JavaScript `v`)
    pub vol: f64,
    /// 'liquid' | 'vapor' | 'two-phase' | 'liquid-liquid'
    pub state: &'static str,
    pub iter: Option<usize>,
}
/// One phase's enthalpy, entropy, volume and compressibility.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PhaseProps {
    pub h: f64,
    pub s: f64,
    pub v: f64,
    pub z: f64,
    pub liquid_like: bool,
}
/// A bubble or dew point.
#[derive(Clone, Debug, PartialEq)]
pub struct Sat {
    pub t: f64,
    pub p: f64,
    pub x: Vec<f64>,
    pub y: Vec<f64>,
    pub kind: &'static str,
    pub stable: bool,
}
/// `stability(T, P, z)`
#[derive(Clone, Debug, PartialEq)]
pub enum Stability {
    Stable { root: f64 },
    Unstable { trial: Vec<f64>, kind: char },
}
/// The outside engine of `registerPureFluidBackend`.
pub trait PureBackend {
    fn name(&self) -> String;
    fn supports(&self, id: &str) -> bool;
    /// `(H, S, phase)`
    fn props(&self, id: &str, t: f64, p: f64) -> (f64, f64, String);
}
/// `pureProps(id, T, P)`
#[derive(Clone, Debug, PartialEq)]
pub struct PureProps {
    pub h: f64,
    pub s: f64,
    pub phase: String,
    pub source: String,
}
/// Options of `flashPH` / `flashPS`: the bracket of the temperature search.
#[derive(Clone, Copy, Debug, Default)]
pub struct TRange {
    pub tmin: Option<f64>,
    pub tmax: Option<f64>,
}

struct Ss {
    v: f64,
    x: Vec<f64>,
    y: Vec<f64>,
    iter: usize,
    trivial: bool,
}
#[derive(Default)]
struct St {
    x: Option<Vec<f64>>,
    y: Option<Vec<f64>>,
    trivial: bool,
}
struct Run {
    x: Vec<f64>,
    y: Vec<f64>,
    trivial: bool,
    r: f64,
}

/// The property package.
#[derive(Clone, Debug)]
pub struct Thermo {
    pub ids: Vec<String>,
    pub c: Vec<Component>,
    pub n: usize,
    pub model: String,
    pub params: Option<Params>,
    pub henry_data: HashMap<String, HenrySpec>,
    pub eos: Option<Cubic>,
    pub tol_ss: f64,
}

impl Thermo {
    pub fn new(opts: &Opts) -> Res<Thermo> {
        let (mut ids, mut c) = (Vec::new(), Vec::new());
        for spec in &opts.components {
            let raw = match spec {
                CompSpec::Id(id) => component(id).ok_or_else(|| ThermoError(format!("unknown component {id}")))?,
                CompSpec::Own(r) => (**r).clone(),
            };
            ids.push(raw.id.clone());
            // `raw.antoineSI || raw.Pc < 1e4 ? raw : normalise(raw)`, then a Pc below 1e4 is normalised again from the raw one
            let pushed = if raw.antoine_si.is_some() || raw.pc < 1e4 { raw.clone() } else { normalise(&raw) };
            c.push(if pushed.pc < 1e4 { normalise(&raw) } else { pushed });
        }
        let model = opts.model.clone().unwrap_or_else(|| "pr".into());
        let eos_kind = Kind::parse(&model);
        let eos = eos_kind.map(|k| Cubic::new(&c, k, opts.kij.as_deref()));
        if eos.is_none() && model != "ideal" && gamma_fn(&model).is_none() {
            return err(format!("unknown model {model}"));
        }
        if gamma_fn(&model).is_some() {
            let n = c.len();
            match &opts.params {
                None => return err(format!("the {model} model needs its parameters")),
                Some(p) if model == "uniquac" && (p.r.len() < n || p.q.len() < n) => {
                    return err("uniquac needs r and q for every component");
                }
                Some(_) => {}
            }
        }
        Ok(Thermo { ids, n: c.len(), c, model, params: opts.params.clone(), henry_data: opts.henry.clone(), eos, tol_ss: 1e-13 })
    }
    pub fn index(&self, id: &str) -> Res<usize> {
        self.ids.iter().position(|i| i == id).map_or_else(|| err(format!("component not in this package: {id}")), Ok)
    }
    /// kg/mol of each component
    pub fn mw(&self) -> Vec<f64> {
        self.c.iter().map(|c| c.mw_kg).collect()
    }
    pub fn mw_mix(&self, z: &[f64]) -> f64 {
        let mut s = 0.0;
        for i in 0..self.n {
            s += z[i] * self.c[i].mw_kg;
        }
        s
    }

    // ---- ideal-gas part
    pub fn cp_ig(&self, i: usize, t: f64) -> f64 {
        let k = self.c[i].cp;
        R * (k[0] + k[1] * t + k[2] * t * t + k[3] / (t * t))
    }
    pub fn h_ig(&self, i: usize, t: f64) -> f64 {
        let k = self.c[i].cp;
        self.c[i].hf
            + R * (k[0] * (t - T0) + k[1] / 2.0 * (t * t - T0 * T0) + k[2] / 3.0 * (t.powf(3.0) - T0.powf(3.0))
                - k[3] * (1.0 / t - 1.0 / T0))
    }
    pub fn s_ig(&self, i: usize, t: f64) -> f64 {
        let k = self.c[i].cp;
        R * (k[0] * (t / T0).ln() + k[1] * (t - T0) + k[2] / 2.0 * (t * t - T0 * T0) - k[3] / 2.0 * (1.0 / (t * t) - 1.0 / (T0 * T0)))
    }
    /// Ideal-gas mixture heat capacity J/(mol K).
    pub fn cp_ig_mix(&self, z: &[f64], t: f64) -> f64 {
        let mut s = 0.0;
        for i in 0..self.n {
            s += z[i] * self.cp_ig(i, t);
        }
        s
    }
    pub fn psat_ideal(&self, i: usize, t: f64) -> f64 {
        let c = &self.c[i];
        match c.antoine_si {
            Some([a, b, cc]) => (a - b / (t + cc)).exp(),
            None => c.pc * (5.373 * (1.0 + c.omega) * (1.0 - c.tc / t)).exp(),
        }
    }
    /// Heat of vaporisation J/mol at T: Watson scaling from the value at Tb (Chen's estimate when Tb or the value is missing).
    pub fn d_hvap(&self, i: usize, t: f64) -> f64 {
        let c = &self.c[i];
        if t >= c.tc {
            return 0.0;
        }
        let tb = c.tb.filter(|v| *v != 0.0).unwrap_or(0.65 * c.tc);
        let tbr = tb / c.tc;
        let h = c
            .dhvap_tb
            .filter(|v| *v != 0.0)
            .unwrap_or_else(|| R * c.tc * tbr * (3.978 * tbr - 3.958 + 1.555 * (c.pc / 1e5).ln()) / (1.07 - tbr));
        h * ((1.0 - t / c.tc) / (1.0 - tbr)).powf(0.38)
    }
    /// Saturated liquid molar volume m3/mol, Rackett with the Yamada-Gunn Zra.
    pub fn v_liq(&self, i: usize, t: f64) -> f64 {
        let c = &self.c[i];
        let zra = 0.29056 - 0.08775 * c.omega;
        let tr = jmin(t / c.tc, 1.0);
        R * c.tc / c.pc * zra.powf(1.0 + (1.0 - tr).powf(2.0 / 7.0))
    }

    // ---- phase properties
    /// Henry-law solutes: H in Pa at T.
    pub fn henry_at(&self, i: usize, t: f64) -> Option<f64> {
        self.henry_data.get(&self.ids[i]).map(|h| h.h298_bar * 1e5 * (h.dln_h_d_inv_t * (1.0 / t - 1.0 / T0)).exp())
    }
    pub fn ln_gamma(&self, x: &[f64], t: f64) -> Vec<f64> {
        if self.model == "ideal" || self.eos.is_some() {
            return vec![0.0; x.len()];
        }
        match (gamma_fn(&self.model), &self.params) {
            (Some(f), Some(p)) => f(x, t, p),
            _ => vec![f64::NAN; x.len()],
        }
    }
    /// Enthalpy, entropy, volume of one phase (`kind` 'V' | 'L'). EOS phases take the root of that type (or the only root).
    pub fn phase(&self, t: f64, p: f64, x: &[f64], kind: char) -> Res<PhaseProps> {
        let n = self.n;
        let (mut h, mut s) = (0.0, 0.0);
        if let Some(eos) = &self.eos {
            let r = eos.roots(t, p, x);
            if r.z.is_empty() {
                return err("no EOS root");
            }
            let z = if kind == 'L' { r.z[0] } else { r.z[r.z.len() - 1] };
            let d = eos.departure(t, p, x, z, Some(&r));
            for i in 0..n {
                h += x[i] * self.h_ig(i, t);
                s += x[i] * self.s_ig(i, t);
                if x[i] > 0.0 {
                    s -= R * x[i] * x[i].ln();
                }
            }
            h += d.h;
            s += d.s - R * (p / P0).ln();
            return Ok(PhaseProps { h, s, v: z * R * t / p, z, liquid_like: eos.liquid_like(z, r.beta) });
        }
        for i in 0..n {
            h += x[i] * self.h_ig(i, t);
            s += x[i] * self.s_ig(i, t);
            if x[i] > 0.0 {
                s -= R * x[i] * x[i].ln();
            }
        }
        if kind == 'V' {
            s -= R * (p / P0).ln();
            return Ok(PhaseProps { h, s, v: R * t / p, z: 1.0, liquid_like: false });
        }
        let mut vol = 0.0;
        for i in 0..n {
            h -= x[i] * self.d_hvap(i, t);
            s -= x[i] * (self.d_hvap(i, t) / t + R * (self.psat_ideal(i, t) / P0).ln());
            vol += x[i] * self.v_liq(i, t);
        }
        if self.model != "ideal" {
            let lg = self.ln_gamma(x, t);
            let dt = 1e-3 * t;
            let a = self.ln_gamma(x, t + dt);
            let b = self.ln_gamma(x, t - dt);
            let (mut he, mut ge) = (0.0, 0.0);
            for i in 0..n {
                he += -R * t * t * x[i] * (a[i] - b[i]) / (2.0 * dt);
                ge += R * t * x[i] * lg[i];
            }
            h += he;
            s += (he - ge) / t;
        }
        Ok(PhaseProps { h, s, v: vol, z: p * vol / (R * t), liquid_like: true })
    }
    /// Pure-fluid reference properties: the backend if it knows the fluid, else the EOS package value.
    pub fn pure_props(&self, id: &str, t: f64, p: f64, backend: Option<&dyn PureBackend>) -> Res<PureProps> {
        if let Some(b) = backend.filter(|b| b.supports(id)) {
            let (h, s, phase) = b.props(id, t, p);
            return Ok(PureProps { h, s, phase, source: b.name() });
        }
        let model = if self.eos.is_some() { self.model.clone() } else { "pr".into() };
        let th = Thermo::new(&Opts { components: vec![CompSpec::Id(id.into())], model: Some(model), ..Opts::default() })?;
        let f = th.flash_pt(t, p, &[1.0], false)?;
        Ok(PureProps { h: f.h, s: f.s, phase: f.phases[0].kind.into(), source: "cubic EOS".into() })
    }

    // ---- K-values
    pub fn wilson_k(&self, t: f64, p: f64) -> Vec<f64> {
        self.c.iter().map(|c| (c.pc / p) * (5.373 * (1.0 + c.omega) * (1.0 - c.tc / t)).exp()).collect()
    }
    /// ln K of liquid `x` against vapour `y`, and `trivial` (+-1 when the roots say "this is a single dense/dilute fluid").
    pub fn ln_k(&self, t: f64, p: f64, x: &[f64], y: &[f64]) -> (Vec<f64>, i32) {
        let n = self.n;
        if let Some(eos) = &self.eos {
            let rl = eos.roots(t, p, x);
            let rv = eos.roots(t, p, y);
            let zl = first(&rl.z);
            let zv = last(&rv.z);
            let ll = eos.lnphi(t, p, x, zl, Some(&rl));
            let lv = eos.lnphi(t, p, y, zv, Some(&rv));
            let out: Vec<f64> = (0..n).map(|i| ll[i] - lv[i]).collect();
            let mut trivial = 0;
            if rv.z.len() == 1 && eos.liquid_like(zv, rv.beta) {
                trivial = -1;
            } else if rl.z.len() == 1 && !eos.liquid_like(zl, rl.beta) {
                trivial = 1;
            }
            return (out, trivial);
        }
        let lg = self.ln_gamma(x, t);
        let out = (0..n)
            .map(|i| match self.henry_at(i, t) {
                Some(h) => (h / p).ln(),
                None => lg[i] + (self.psat_ideal(i, t) / p).ln(),
            })
            .collect();
        (out, 0)
    }

    // ---- Rachford-Rice
    /// Vapour fraction in [0, 1] for feed `z` and K; with the state 'two' | 'liquid' | 'vapor'.
    pub fn rachford_rice(&self, z: &[f64], k: &[f64]) -> (f64, &'static str) {
        let n = z.len();
        let (mut s1, mut s2) = (0.0, 0.0);
        for i in 0..n {
            s1 += z[i] * k[i];
            s2 += z[i] / k[i];
        }
        if s1 <= 1.0 {
            return (0.0, "liquid");
        }
        if s2 <= 1.0 {
            return (1.0, "vapor");
        }
        let f = |v: f64| {
            let mut s = 0.0;
            for i in 0..n {
                s += z[i] * (k[i] - 1.0) / (1.0 + v * (k[i] - 1.0));
            }
            s
        };
        let (mut lo, mut hi, mut v) = (0.0, 1.0, 0.5);
        for _ in 0..300 {
            let fv = f(v);
            if fv > 0.0 {
                lo = v;
            } else {
                hi = v;
            }
            if fv.abs() < 1e-15 || hi - lo < 1e-16 {
                break;
            }
            let mut d = 0.0;
            for i in 0..n {
                let a = k[i] - 1.0;
                d -= z[i] * a * a / (1.0 + v * a).powi(2);
            }
            let vn = v - fv / d;
            v = if vn > lo && vn < hi { vn } else { 0.5 * (lo + hi) };
        }
        (v, "two")
    }

    // ---- stability (Michelsen) for the EOS models
    pub fn stability(&self, t: f64, p: f64, z: &[f64]) -> Res<Stability> {
        let Some(e) = &self.eos else { return err("stability needs an equation of state") };
        let n = self.n;
        let r = e.roots(t, p, z);
        let mut best = first(&r.z);
        let mut bg = f64::INFINITY;
        for zz in &r.z {
            let g = e.gibbs(t, p, z, *zz, &r);
            if g < bg {
                bg = g;
                best = *zz;
            }
        }
        let lz = e.lnphi(t, p, z, best, Some(&r));
        let d: Vec<f64> = (0..n).map(|i| if z[i] > 0.0 { z[i].ln() + lz[i] } else { f64::NEG_INFINITY }).collect();
        let k = self.wilson_k(t, p);
        for kind in ['V', 'L'] {
            let mut yv: Vec<f64> = (0..n).map(|i| if kind == 'V' { z[i] * k[i] } else { z[i] / k[i] }).collect();
            let mut conv = false;
            for _ in 0..500 {
                let y = normed(&yv);
                let ry = e.roots(t, p, &y);
                let zy = if kind == 'V' { last(&ry.z) } else { first(&ry.z) };
                let ly = e.lnphi(t, p, &y, zy, Some(&ry));
                let yn: Vec<f64> = (0..n).map(|i| if z[i] > 0.0 { (d[i] - ly[i]).exp() } else { 0.0 }).collect();
                let mut er = 0.0;
                for i in 0..n {
                    er = jmax(er, ((yn[i] + 1e-300) / (yv[i] + 1e-300)).ln().abs());
                }
                yv = yn;
                if er < 1e-10 {
                    conv = true;
                    break;
                }
            }
            let s = sum(&yv);
            let yy = normed(&yv);
            if max_abs(&yy, z) < 1e-4 && conv {
                continue;
            }
            if s > 1.0 + 1e-8 {
                return Ok(Stability::Unstable { trial: yy, kind });
            }
        }
        Ok(Stability::Stable { root: best })
    }

    // ---- flashes
    /// Successive substitution VLE from initial K.
    fn ss(&self, t: f64, p: f64, z: &[f64], mut k: Vec<f64>) -> Ss {
        let n = self.n;
        let (mut v, mut x, mut y) = (0.5, z.to_vec(), z.to_vec());
        let mut it = 0;
        while it < 2000 {
            let (vv, state) = self.rachford_rice(z, &k);
            v = vv;
            x = normed(&(0..n).map(|i| z[i] / (1.0 + v * (k[i] - 1.0))).collect::<Vec<_>>());
            y = normed(&(0..n).map(|i| k[i] * x[i]).collect::<Vec<_>>());
            if state == "liquid" {
                x = z.to_vec();
                y = normed(&(0..n).map(|i| k[i] * z[i]).collect::<Vec<_>>());
            }
            if state == "vapor" {
                y = z.to_vec();
                x = normed(&(0..n).map(|i| z[i] / k[i]).collect::<Vec<_>>());
            }
            let (ln_k, _) = self.ln_k(t, p, &x, &y);
            let mut er = 0.0;
            let mut kn = vec![0.0; n];
            for i in 0..n {
                kn[i] = ln_k[i].exp();
                er = jmax(er, (ln_k[i] - k[i].ln()).abs());
            }
            k = kn;
            if er < self.tol_ss {
                break;
            }
            it += 1;
        }
        let mut tr = 0.0;
        for ki in &k {
            tr = jmax(tr, ki.ln().abs());
        }
        Ss { v, x, y, iter: it, trivial: tr < 1e-6 }
    }
    fn single(&self, t: f64, p: f64, z: &[f64], kind: char) -> Res<Flash> {
        let ph = self.phase(t, p, z, kind)?;
        let name = if kind == 'V' { "vapor" } else { "liquid" };
        Ok(Flash {
            t,
            p,
            z: z.to_vec(),
            vfrac: if kind == 'V' { 1.0 } else { 0.0 },
            phases: vec![Phase { kind: name, frac: 1.0, x: z.to_vec(), h: ph.h, s: ph.s, v: ph.v, z: Some(ph.z) }],
            h: ph.h,
            s: ph.s,
            vol: ph.v,
            state: name,
            iter: None,
        })
    }
    #[allow(clippy::too_many_arguments)]
    fn assemble(&self, t: f64, p: f64, z: &[f64], v: f64, x: &[f64], y: &[f64], iter: Option<usize>) -> Res<Flash> {
        let pv = self.phase(t, p, y, 'V')?;
        let pl = self.phase(t, p, x, 'L')?;
        Ok(Flash {
            t,
            p,
            z: z.to_vec(),
            vfrac: v,
            phases: vec![
                Phase { kind: "vapor", frac: v, x: y.to_vec(), h: pv.h, s: pv.s, v: pv.v, z: Some(pv.z) },
                Phase { kind: "liquid", frac: 1.0 - v, x: x.to_vec(), h: pl.h, s: pl.s, v: pl.v, z: Some(pl.z) },
            ],
            h: v * pv.h + (1.0 - v) * pl.h,
            s: v * pv.s + (1.0 - v) * pl.s,
            vol: v * pv.v + (1.0 - v) * pl.v,
            state: "two-phase",
            iter,
        })
    }
    /// PT flash (`lle`: two liquids, for the activity models).
    pub fn flash_pt(&self, t: f64, p: f64, z: &[f64], lle: bool) -> Res<Flash> {
        let z = normed(z);
        if lle {
            return self.flash_ll(t, p, &z);
        }
        if self.n == 1 {
            if let Some(eos) = &self.eos {
                let ps = eos.psat(0, t, None);
                if ps.is_none_or(|ps| p > ps * (1.0 + 1e-9)) {
                    let r = eos.roots(t, p, &z);
                    let liq = r.z.len() > 1 || eos.liquid_like(first(&r.z), r.beta);
                    return self.single(t, p, &z, if liq { 'L' } else { 'V' });
                }
                if ps.is_some_and(|ps| p < ps * (1.0 - 1e-9)) {
                    return self.single(t, p, &z, 'V');
                }
                return self.assemble(t, p, &z, 0.5, &[1.0], &[1.0], None);
            }
            let ps = self.psat_ideal(0, t);
            return self.single(t, p, &z, if p > ps { 'L' } else { 'V' });
        }
        if let Some(eos) = &self.eos {
            let st = self.stability(t, p, &z)?;
            let (trial, kind) = match &st {
                Stability::Stable { root } => {
                    let r = eos.roots(t, p, &z);
                    return self.single(t, p, &z, if eos.liquid_like(*root, r.beta) { 'L' } else { 'V' });
                }
                Stability::Unstable { trial, kind } => (trial, *kind),
            };
            let mut k = self.wilson_k(t, p);
            let mut res = self.ss(t, p, &z, k);
            if res.trivial {
                k = if kind == 'V' {
                    (0..self.n).map(|i| trial[i] / z[i]).collect()
                } else {
                    (0..self.n).map(|i| z[i] / trial[i]).collect()
                };
                res = self.ss(t, p, &z, k);
            }
            if res.trivial {
                // `st.root` of an unstable feed is undefined: liquidLike(undefined, beta) is false, so a vapour
                return self.single(t, p, &z, 'V');
            }
            return self.finish(t, p, &z, &res);
        }
        let k0: Vec<f64> = (0..self.n).map(|i| self.henry_at(i, t).map_or_else(|| self.psat_ideal(i, t) / p, |h| h / p)).collect();
        let res = self.ss(t, p, &z, k0);
        self.finish(t, p, &z, &res)
    }
    fn finish(&self, t: f64, p: f64, z: &[f64], res: &Ss) -> Res<Flash> {
        if res.v <= 0.0 {
            return self.single(t, p, z, 'L');
        }
        if res.v >= 1.0 {
            return self.single(t, p, z, 'V');
        }
        self.assemble(t, p, z, res.v, &res.x, &res.y, Some(res.iter))
    }
    /// Liquid-liquid split (activity models). Phase 'liquid' = the one richer in the first seed key, 'liquid2' the other.
    pub fn flash_ll(&self, t: f64, p: f64, z: &[f64]) -> Res<Flash> {
        if self.eos.is_some() || self.model == "ideal" {
            return err("liquid\u{2013}liquid flash needs an activity model");
        }
        let z = normed(z);
        let n = self.n;
        let lz = self.ln_gamma(&z, t);
        let mut best: Option<(Vec<f64>, f64)> = None;
        let mut trials: Vec<(Vec<f64>, f64)> = Vec::new();
        for k in 0..n {
            let mut w: Vec<f64> = (0..n).map(|i| if i == k { 0.9 } else { 0.1 / (n as f64 - 1.0) }).collect();
            for _ in 0..500 {
                let lw = self.ln_gamma(&w, t);
                let yy: Vec<f64> = (0..n).map(|i| (z[i].ln() + lz[i] - lw[i]).exp()).collect();
                let wn = normed(&yy);
                let e = max_abs(&wn, &w);
                w = wn;
                if e < 1e-12 {
                    break;
                }
            }
            let lw = self.ln_gamma(&w, t);
            let mut tpd = 0.0;
            for i in 0..n {
                if w[i] > 0.0 {
                    tpd += w[i] * (w[i].ln() + lw[i] - z[i].ln() - lz[i]);
                }
            }
            if max_abs(&w, &z) > 1e-4 {
                trials.push((w.clone(), tpd));
                if best.as_ref().is_none_or(|b| tpd < b.1) {
                    best = Some((w, tpd));
                }
            }
        }
        let Some((bw, btpd)) = best else { return self.single(t, p, &z, 'L') };
        if btpd > -1e-9 {
            return self.single(t, p, &z, 'L');
        }
        let mut other = z.clone();
        let mut dmax = 0.0;
        for (w, _) in &trials {
            let d = max_abs(w, &bw);
            if d > dmax && d > 1e-3 {
                dmax = d;
                other = w.clone();
            }
        }
        let mut k: Vec<f64> = (0..n).map(|i| bw[i] / other[i]).collect();
        let mut v = 0.5;
        let mut x1 = bw.clone();
        let mut x2 = z.clone();
        for _ in 0..3000 {
            let f = |vv: f64| {
                let mut s = 0.0;
                for i in 0..n {
                    s += z[i] * (k[i] - 1.0) / (1.0 + vv * (k[i] - 1.0));
                }
                s
            };
            let (mut lo, mut hi) = (0.0, 1.0);
            if f(0.0) <= 0.0 {
                v = 0.0;
                break;
            }
            if f(1.0) >= 0.0 {
                v = 1.0;
                break;
            }
            for _ in 0..200 {
                v = 0.5 * (lo + hi);
                if f(v) > 0.0 {
                    lo = v;
                } else {
                    hi = v;
                }
            }
            x2 = normed(&(0..n).map(|i| z[i] / (1.0 + v * (k[i] - 1.0))).collect::<Vec<_>>());
            x1 = normed(&(0..n).map(|i| k[i] * x2[i]).collect::<Vec<_>>());
            let g1 = self.ln_gamma(&x1, t);
            let g2 = self.ln_gamma(&x2, t);
            let mut er = 0.0;
            let mut kn = k.clone();
            for i in 0..n {
                let kk = (g2[i] - g1[i]).exp();
                er = jmax(er, (kk / k[i]).ln().abs());
                kn[i] = kk;
            }
            k = kn;
            if er < 1e-12 {
                break;
            }
        }
        if v <= 1e-12 || v >= 1.0 - 1e-12 || max_abs(&x1, &x2) < 1e-6 {
            return self.single(t, p, &z, 'L');
        }
        let p1 = self.phase(t, p, &x1, 'L')?;
        let p2 = self.phase(t, p, &x2, 'L')?;
        Ok(Flash {
            t,
            p,
            z,
            vfrac: 0.0,
            phases: vec![
                Phase { kind: "liquid", frac: v, x: x1, h: p1.h, s: p1.s, v: p1.v, z: None },
                Phase { kind: "liquid2", frac: 1.0 - v, x: x2, h: p2.h, s: p2.s, v: p2.v, z: None },
            ],
            h: v * p1.h + (1.0 - v) * p2.h,
            s: v * p1.s + (1.0 - v) * p2.s,
            vol: v * p1.v + (1.0 - v) * p2.v,
            state: "liquid-liquid",
            iter: None,
        })
    }

    // ---- saturation
    fn sat_residual(&self, kind: &str, t: f64, p: f64, z: &[f64], st: &mut St) -> f64 {
        let seeded = if kind == "bubble" { st.y.is_some() } else { st.x.is_some() };
        let warm = if seeded && !st.trivial { Some(self.sat_run(kind, t, p, z, Some(st))) } else { None };
        let pick = match warm {
            Some(w) if !w.trivial => w,
            _ => self.sat_run(kind, t, p, z, None),
        };
        st.x = Some(pick.x);
        st.y = Some(pick.y);
        st.trivial = pick.trivial;
        pick.r
    }
    fn sat_run(&self, kind: &str, t: f64, p: f64, z: &[f64], seed: Option<&St>) -> Run {
        let bubble = kind == "bubble";
        let wk = |inv: bool| -> Vec<f64> {
            normed(&self.wilson_k(t, p).iter().enumerate().map(|(i, k)| if inv { z[i] / k } else { k * z[i] }).collect::<Vec<_>>())
        };
        let (mut x, mut y);
        if bubble {
            x = z.to_vec();
            y = seed.and_then(|s| s.y.clone()).unwrap_or_else(|| wk(false));
        } else {
            y = z.to_vec();
            x = seed.and_then(|s| s.x.clone()).unwrap_or_else(|| wk(true));
        }
        let (mut s, mut tr) = (0.0, 0);
        for _ in 0..300 {
            let (ln_k, trivial) = self.ln_k(t, p, &x, &y);
            tr = trivial;
            let k: Vec<f64> = ln_k.iter().map(|v| v.exp()).collect();
            if bubble {
                let tt: Vec<f64> = (0..z.len()).map(|i| k[i] * z[i]).collect();
                s = sum(&tt);
                let yn = normed(&tt);
                let e = max_abs(&yn, &y);
                y = yn;
                if e < 1e-13 {
                    break;
                }
            } else {
                let tt: Vec<f64> = (0..z.len()).map(|i| z[i] / k[i]).collect();
                s = sum(&tt);
                let xn = normed(&tt);
                let e = max_abs(&xn, &x);
                x = xn;
                if e < 1e-13 {
                    break;
                }
            }
        }
        if tr != 0 {
            return Run { x, y, trivial: true, r: f64::from(tr) };
        }
        if max_abs(if bubble { &y } else { &x }, z) < 1e-7 {
            return Run { x, y, trivial: true, r: if bubble { -1.0 } else { 1.0 } };
        }
        Run { x, y, trivial: false, r: if bubble { s - 1.0 } else { 1.0 - s } }
    }
    /// EOS check of a saturation point by the stability condition (Michelsen's tangent-plane test).
    fn sat_stable(&self, kind: &str, is_t: bool, t: f64, p: f64, z: &[f64]) -> Res<bool> {
        if self.eos.is_none() || self.n < 2 {
            return Ok(true);
        }
        let d = 2e-3;
        let liq_side_t = kind == "bubble";
        let one = if is_t {
            [if liq_side_t { t * (1.0 - d) } else { t * (1.0 + d) }, p]
        } else {
            [t, if liq_side_t { p * (1.0 + d) } else { p * (1.0 - d) }]
        };
        let two = if is_t {
            [if liq_side_t { t * (1.0 + d) } else { t * (1.0 - d) }, p]
        } else {
            [t, if liq_side_t { p * (1.0 - d) } else { p * (1.0 + d) }]
        };
        let a = matches!(self.stability(one[0], one[1], z)?, Stability::Stable { .. });
        let b = matches!(self.stability(two[0], two[1], z)?, Stability::Stable { .. });
        Ok(a && !b)
    }
    /// Bubble or dew point. `kind` 'bubble' | 'dew'; `fixed` 'T' (`value` K, returns P) or 'P' (`value` Pa, returns T).
    pub fn saturation(&self, kind: &'static str, fixed: &str, value: f64, z: &[f64], guess: Option<f64>) -> Res<Option<Sat>> {
        let z = normed(z);
        let is_t = fixed == "P";
        let sgn = if is_t { 1.0 } else { -1.0 };
        let mut st = St::default();
        let kind_s = kind;
        let res = |v: f64, st: &mut St| -> (f64, f64, f64) {
            let (t, p) = if is_t { (v, value) } else { (value, v) };
            (self.sat_residual(kind_s, t, p, &z, st), t, p)
        };
        let refine = |lo: f64, hi: f64, st: &mut St| -> Res<Sat> {
            let (mut lo, mut hi) = (lo, hi);
            if lo > hi {
                std::mem::swap(&mut lo, &mut hi);
            }
            res(lo, st);
            let (mut a, mut b) = (lo, hi);
            for _ in 0..200 {
                let m = (a * b).sqrt();
                let sm = res(m, st).0 * sgn;
                if sm < 0.0 {
                    a = m;
                } else {
                    b = m;
                }
                if b / a - 1.0 < 1e-13 {
                    break;
                }
            }
            let (_, qt, qp) = res((a * b).sqrt(), st);
            Ok(Sat {
                t: qt,
                p: qp,
                x: st.x.clone().unwrap_or_default(),
                y: st.y.clone().unwrap_or_default(),
                kind,
                stable: self.sat_stable(kind, is_t, qt, qp, &z)?,
            })
        };
        if let Some(g) = guess.filter(|g| *g != 0.0) {
            let (mut lo, mut hi): (Option<f64>, Option<f64>) = (None, None);
            let mut grid = Vec::new();
            for k in 0..40 {
                grid.push(g * 1.08_f64.powi(k));
                grid.push(g / 1.08_f64.powi(k + 1));
            }
            for v in grid {
                let q = res(v, &mut st).0 * sgn;
                if q < 0.0 {
                    if lo.is_none_or(|l| (v / g).ln().abs() < (l / g).ln().abs()) {
                        lo = Some(v);
                    }
                } else if hi.is_none_or(|h| (v / g).ln().abs() < (h / g).ln().abs()) {
                    hi = Some(v);
                }
                if lo.is_some_and(|l| l != 0.0) && hi.is_some_and(|h| h != 0.0) {
                    break;
                }
            }
            if let (Some(l), Some(h)) = (lo, hi) {
                let r = refine(l, h, &mut st)?;
                if r.stable {
                    return Ok(Some(r));
                }
            }
            st = St::default();
        }
        let mut grid = Vec::new();
        {
            let (a, b, f) = if is_t { (30.0, 2500.0, 1.04) } else { (1.0, 1e10, 1.12) };
            let mut v = a;
            while v < b {
                grid.push(v);
                v *= f;
            }
        }
        let mut prev: Option<f64> = None;
        let mut firstc: Option<Sat> = None;
        for i in 0..grid.len() {
            let q = res(grid[i], &mut st).0 * sgn;
            if prev.is_some_and(|pv| pv < 0.0) && q >= 0.0 {
                let keep = (st.x.clone(), st.y.clone(), st.trivial);
                let r = refine(grid[i - 1], grid[i], &mut st)?;
                if r.stable {
                    return Ok(Some(r));
                }
                if firstc.is_none() {
                    firstc = Some(r);
                }
                st.x = keep.0;
                st.y = keep.1;
                st.trivial = keep.2;
            }
            prev = Some(q);
        }
        Ok(firstc)
    }
    pub fn bubble_t(&self, z: &[f64], p: f64, guess: Option<f64>) -> Res<Option<Sat>> {
        self.saturation("bubble", "P", p, z, guess)
    }
    pub fn dew_t(&self, z: &[f64], p: f64, guess: Option<f64>) -> Res<Option<Sat>> {
        self.saturation("dew", "P", p, z, guess)
    }
    pub fn bubble_p(&self, z: &[f64], t: f64, guess: Option<f64>) -> Res<Option<Sat>> {
        self.saturation("bubble", "T", t, z, guess)
    }
    pub fn dew_p(&self, z: &[f64], t: f64, guess: Option<f64>) -> Res<Option<Sat>> {
        self.saturation("dew", "T", t, z, guess)
    }

    // ---- PH, PS
    fn solve_t(&self, p: f64, z: &[f64], target: f64, prop: char, t0g: Option<f64>, o: TRange) -> Res<Option<f64>> {
        let tmin = o.tmin.filter(|v| *v != 0.0).unwrap_or(20.0);
        let tmax = o.tmax.filter(|v| *v != 0.0).unwrap_or(3500.0);
        let f = |t: f64| -> Res<f64> {
            let fl = self.flash_pt(t, p, z, false)?;
            Ok((if prop == 'H' { fl.h } else { fl.s }) - target)
        };
        let (mut a, mut b) = (tmin, tmax);
        let g = match t0g {
            Some(g) if g > a && g < b => g,
            _ => 300.0,
        };
        let (mut fa, mut fb) = (f64::NAN, f64::NAN);
        let mut got = false;
        for step in [5.0, 25.0, 100.0, 400.0, 1500.0] {
            let lo = jmax(tmin, g - step);
            let hi = jmin(tmax, g + step);
            let (flo, fhi) = (f(lo)?, f(hi)?);
            if flo <= 0.0 && fhi >= 0.0 {
                a = lo;
                b = hi;
                fa = flo;
                fb = fhi;
                got = true;
                break;
            }
            if step == 1500.0 {
                a = tmin;
                b = tmax;
                fa = f(a)?;
                fb = f(b)?;
                got = true;
            }
        }
        let _ = got;
        if fa > 0.0 || fb < 0.0 {
            return Ok(None);
        }
        for _ in 0..200 {
            let m = 0.5 * (a + b);
            let fm = f(m)?;
            if fm == 0.0 {
                a = m;
                b = m;
                break;
            }
            let mut t = a - fa * (b - a) / (fb - fa);
            if !(t > a && t < b) {
                t = m;
            }
            let ft = f(t)?;
            if ft < 0.0 {
                a = t;
                fa = ft;
            } else {
                b = t;
                fb = ft;
            }
            if b - a < 1e-10 || ft.abs() < 1e-9 * (target.abs() + 1.0) {
                a = t;
                b = t;
                break;
            }
        }
        Ok(Some(0.5 * (a + b)))
    }
    fn dome(&self, p: f64, ts: f64, vf: f64) -> Res<Flash> {
        let l = self.phase(ts, p, &[1.0], 'L')?;
        let v = self.phase(ts, p, &[1.0], 'V')?;
        Ok(Flash {
            t: ts,
            p,
            z: vec![1.0],
            vfrac: vf,
            phases: vec![
                Phase { kind: "vapor", frac: vf, x: vec![1.0], h: v.h, s: v.s, v: v.v, z: Some(v.z) },
                Phase { kind: "liquid", frac: 1.0 - vf, x: vec![1.0], h: l.h, s: l.s, v: l.v, z: Some(l.z) },
            ],
            h: vf * v.h + (1.0 - vf) * l.h,
            s: vf * v.s + (1.0 - vf) * l.s,
            vol: vf * v.v + (1.0 - vf) * l.v,
            state: if vf <= 0.0 {
                "liquid"
            } else if vf >= 1.0 {
                "vapor"
            } else {
                "two-phase"
            },
            iter: None,
        })
    }
    /// A pure component inside its two-phase dome has one temperature for many enthalpies: handle it as a lever rule.
    fn pure_dome(&self, p: f64, prop: char, value: f64) -> Res<Option<Flash>> {
        let Some(ts) = self.pure_tsat(p) else { return Ok(None) };
        let l = self.phase(ts, p, &[1.0], 'L')?;
        let v = self.phase(ts, p, &[1.0], 'V')?;
        let (a, b) = if prop == 'H' { (l.h, v.h) } else { (l.s, v.s) };
        if !(value > a && value < b) {
            return Ok(None);
        }
        let vf = (value - a) / (b - a);
        Ok(Some(self.dome(p, ts, vf)?))
    }
    pub fn flash_ph(&self, p: f64, h: f64, z: &[f64], guess_t: Option<f64>, o: TRange) -> Res<Option<Flash>> {
        let z = normed(z);
        if self.n == 1
            && let Some(d) = self.pure_dome(p, 'H', h)?
        {
            return Ok(Some(d));
        }
        match self.solve_t(p, &z, h, 'H', guess_t.or(Some(300.0)), o)? {
            None => Ok(None),
            Some(t) => Ok(Some(self.flash_pt(t, p, &z, false)?)),
        }
    }
    pub fn flash_ps(&self, p: f64, s: f64, z: &[f64], guess_t: Option<f64>, o: TRange) -> Res<Option<Flash>> {
        let z = normed(z);
        if self.n == 1
            && let Some(d) = self.pure_dome(p, 'S', s)?
        {
            return Ok(Some(d));
        }
        match self.solve_t(p, &z, s, 'S', guess_t.or(Some(300.0)), o)? {
            None => Ok(None),
            Some(t) => Ok(Some(self.flash_pt(t, p, &z, false)?)),
        }
    }
    fn pure_tsat(&self, p: f64) -> Option<f64> {
        let f = |t: f64| match &self.eos {
            Some(e) => e.psat(0, t, None).unwrap_or(f64::NAN),
            None => self.psat_ideal(0, t),
        };
        let (mut lo, mut hi) = (20.0, self.c[0].tc - 1e-6);
        if f(hi) < p || f(lo) > p {
            return None;
        }
        for _ in 0..200 {
            let m = 0.5 * (lo + hi);
            if f(m) < p {
                lo = m;
            } else {
                hi = m;
            }
            if hi - lo < 1e-11 {
                break;
            }
        }
        Some(0.5 * (lo + hi))
    }
    /// Flash with a vapour fraction specified (0 = bubble, 1 = dew) at P.
    pub fn flash_pvf(&self, p: f64, vf: f64, z: &[f64]) -> Res<Option<Flash>> {
        let z = normed(z);
        if self.n == 1
            && let Some(ts) = self.pure_tsat(p)
        {
            return Ok(Some(self.dome(p, ts, jmax(0.0, jmin(1.0, vf)))?));
        }
        let (Some(b), Some(d)) = (self.bubble_t(&z, p, None)?, self.dew_t(&z, p, None)?) else { return Ok(None) };
        if vf <= 0.0 {
            return Ok(Some(self.flash_pt(b.t, p, &z, false)?));
        }
        if vf >= 1.0 {
            return Ok(Some(self.flash_pt(d.t, p, &z, false)?));
        }
        let (mut lo, mut hi) = (b.t, d.t);
        for _ in 0..100 {
            let m = 0.5 * (lo + hi);
            let f = self.flash_pt(m, p, &z, false)?;
            if f.vfrac < vf {
                lo = m;
            } else {
                hi = m;
            }
            if hi - lo < 1e-9 {
                break;
            }
        }
        Ok(Some(self.flash_pt(0.5 * (lo + hi), p, &z, false)?))
    }
}

/// The `Roots` type is part of the interface of the equation of state: re-exported so a caller can ask for the roots of the package.
pub type EosRoots = Roots;
