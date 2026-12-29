//! process/env/water.js (0.17.0; the same file in CadCraft, BIMCraft and CivilCraft): water and wastewater treatment unit
//! processes. The activated sludge model is the published IAWQ ASM1 (Henze, Grady, Gujer, Marais and Matsuo, 1987) as written
//! out in the BSM1 description (J. Alex et al., "Benchmark Simulation Model no. 1 (BSM1)", IWA Taskgroup / Lund University,
//! TEIE-7229, 2008): the matrix [`stoich`], the rates [`rates`], temperature law [`asm1_at_temperature`], the 10-layer Takacs
//! settler [`settler_rates`], the steady state of tanks in series [`plant_steady`], the BSM1 benchmark and its published steady
//! state [`compare_bsm1`], the small unit operations, and the site footprints and plan [`site_links`] / [`basin_plan`].
//! A drafting and study aid, not a process design approval.
//!
//! What is not here: `plantSteady(model, plant)` takes any model object of ASM1's shape in the JS (water-b-11's ASM3 and ASM2d
//! objects exist only in the JS); here the model is ASM1, so `plant.model` is not taken. `WATERTAP_ENGINE` is a licence record
//! of an engine that is held (no script is shipped) and is not ported. The words come from the module's own English table
//! (`MESSAGES`), as the JS reads them under Node; a host's language catalog is not consulted. A singular Jacobian (the JS then
//! throws a TypeError reading `null[i]`) is returned as `Err("singular")`. Numbers print as JS prints them.

#![deny(clippy::indexing_slicing)]

use serde_json::{Map, Value, json};

use crate::js::{max, min, num_to_string, pow, round_fixed, to_fixed};

/// The module's English words, as `MESSAGES` in the JS.
pub const MESSAGES: &[(&str, &str)] = &[
    ("ccproc.water.give_the_water_temperature_in", "Give the water temperature in degrees C."),
    (
        "ccproc.water.water_at_c_is_outside",
        "Water at {t} C is outside 10 to 15 C, the two temperatures the source gives the ASM1 rates at; the corrected rates are an extrapolation of that law.",
    ),
    ("ccproc.water.the_settler_needs_an_area", "The settler needs an area (m2) and a height (m)."),
    ("ccproc.water.the_settler_needs_3_or", "The settler needs 3 or more layers."),
    ("ccproc.water.the_feed_layer_counted_from", "The feed layer (counted from the bottom) must be between 2 and layers - 1."),
    ("ccproc.water.the_non_settleable_fraction_fns", "The non-settleable fraction fns must be 0 to below 1."),
    (
        "ccproc.water.this_model_has_no_solids",
        "This model has no solids conversion (model.tss), so the layered settler cannot be used with it.",
    ),
    ("ccproc.water.this_model_has_no_temperature", "This model has no temperature correction."),
    ("ccproc.water.the_settler_s_solids_balance", "The settler's solids balance does not close ({v} %)."),
    (
        "ccproc.water.the_sludge_blanket_solids_at",
        "The sludge blanket (solids at or above {blanketat} g/m3) reaches the feed layer: the clarifier is overloaded at these flows.",
    ),
    (
        "ccproc.water.clarifier_the_layer_takacs_settler",
        "Clarifier: the {l}-layer Takacs settler (SOURCES.settler); solubles pass through unchanged at steady state; the sludge blanket is the layers at or above {xt} g SS/m3.",
    ),
    (
        "ccproc.water.clarifier_captures_the_fraction_of",
        "Clarifier: captures the fraction of particulates you gave; there is no settling model in this run.",
    ),
    ("ccproc.water.compared_with_the_bsm1_report", "Compared with the BSM1 report by a session, not checked by an engineer."),
    ("ccproc.water.tank_has_no_positive_volume", "Tank {id} has no positive volume and depth, so it has no footprint."),
    ("ccproc.water.treatment_basins", "treatment basins"),
    ("ccproc.water.settling_parameter_must_be_positive", "Settling parameter {k} must be positive."),
    ("ccproc.water.model_rates_corrected", "{name} with its rates corrected to {t} C (SOURCES.temperature)."),
    (
        "ccproc.water.model_parameters_as_given",
        "{name} with the parameter set as given (BSM1 basis, about 15 C; no temperature correction).",
    ),
    ("ccproc.water.settler_layer_tss", "settler layer {n} TSS"),
    ("ccproc.water.thickening_factor", "thickening factor"),
    ("ccproc.water.thinning_factor", "thinning factor"),
    ("ccproc.water.sludge_age_biomass_d", "sludge age, biomass (d)"),
    ("ccproc.water.sludge_age_traditional_d", "sludge age, traditional (d)"),
];

/// `msg(key, fills)` of words.js without a host catalog: `{name}` is filled, `{{` and `}}` are literal braces, an unknown fill
/// stays as written, an unknown key comes back as the key.
pub fn msg(key: &str, fills: &[(&str, String)]) -> String {
    let Some((_, s)) = MESSAGES.iter().find(|(k, _)| *k == key) else { return key.to_string() };
    let cs: Vec<char> = s.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < cs.len() {
        let c = cs.get(i).copied().unwrap_or(' ');
        let n = cs.get(i + 1).copied();
        if c == '{' && n == Some('{') {
            out.push('{');
            i += 2;
        } else if c == '}' && n == Some('}') {
            out.push('}');
            i += 2;
        } else if c == '{' {
            let mut j = i + 1;
            while j < cs.len() && cs.get(j).is_some_and(|x| x.is_ascii_alphanumeric() || *x == '_') {
                j += 1;
            }
            if cs.get(j) == Some(&'}') && j > i + 1 && cs.get(i + 1).is_some_and(|x| x.is_ascii_alphabetic() || *x == '_') {
                let name: String = cs.get(i + 1..j).unwrap_or(&[]).iter().collect();
                match fills.iter().find(|(k, _)| *k == name) {
                    Some((_, v)) => out.push_str(v),
                    None => out.push_str(&format!("{{{name}}}")),
                }
                i = j + 1;
            } else {
                out.push('{');
                i += 1;
            }
        } else {
            out.push(c);
            i += 1;
        }
    }
    out
}

/// report.js `problem(code, severity, text, about, extra)` as water.js wraps it: code `water.<code>`, source `process.env`.
pub fn problem(code: &str, severity: &str, text: &str, about: &[(&str, String)]) -> Value {
    let full = format!("water.{code}");
    let ids: Vec<&str> = about.iter().map(|a| a.1.as_str()).collect();
    json!({
        "id": format!("process:{full}:{}", ids.join(",")),
        "code": full,
        "severity": severity,
        "text": text,
        "about": about.iter().map(|(k, id)| json!({"kind": k, "id": id})).collect::<Vec<_>>(),
        "source": {"kind": "engine", "name": "process.env"},
    })
}
fn plant_about() -> Vec<(&'static str, String)> {
    vec![("plant", "plant".to_string())]
}

/// numeric.js `solveLinear(A, b)`: Gaussian elimination with partial pivoting; `None` if singular.
pub fn solve_linear(a: &[Vec<f64>], b: &[f64]) -> Option<Vec<f64>> {
    let n = b.len();
    let mut m: Vec<Vec<f64>> = a
        .iter()
        .enumerate()
        .map(|(i, r)| r.iter().copied().chain(std::iter::once(b.get(i).copied().unwrap_or(f64::NAN))).collect())
        .collect();
    let at = |m: &Vec<Vec<f64>>, r: usize, c: usize| m.get(r).and_then(|x| x.get(c)).copied().unwrap_or(f64::NAN);
    for c in 0..n {
        let mut p = c;
        for r in c + 1..n {
            if at(&m, r, c).abs() > at(&m, p, c).abs() {
                p = r;
            }
        }
        if at(&m, p, c).abs() < 1e-300 {
            return None;
        }
        m.swap(c, p);
        for r in c + 1..n {
            let f = at(&m, r, c) / at(&m, c, c);
            if f != 0.0 && !f.is_nan() {
                for k in c..=n {
                    let v = at(&m, r, k) - f * at(&m, c, k);
                    if let Some(x) = m.get_mut(r).and_then(|row| row.get_mut(k)) {
                        *x = v;
                    }
                }
            }
        }
    }
    let mut x = vec![f64::NAN; n];
    for i in (0..n).rev() {
        let mut s = at(&m, i, n);
        for k in i + 1..n {
            s -= at(&m, i, k) * x.get(k).copied().unwrap_or(f64::NAN);
        }
        if let Some(c) = x.get_mut(i) {
            *c = s / at(&m, i, i);
        }
    }
    Some(x)
}

// ---------------------------------------------------------------------------------------------------------- ASM1 as data

/// The 13 components, in the JS order.
pub const COMP: [&str; 13] = ["SI", "SS", "XI", "XS", "XBH", "XBA", "XP", "SO", "SNO", "SNH", "SND", "XND", "SALK"];
/// Concentrations by component, in [`COMP`] order (g/m3).
pub type Conc = [f64; 13];
const PARTICULATE: [&str; 6] = ["XI", "XS", "XBH", "XBA", "XP", "XND"];
const SOLIDS: [&str; 5] = ["XI", "XS", "XBH", "XBA", "XP"];
const COD_SPECIES: [&str; 7] = ["SI", "SS", "XI", "XS", "XBH", "XBA", "XP"];
const I_SI: usize = 0;
const I_SS: usize = 1;
const I_XS: usize = 3;
const I_XBH: usize = 4;
const I_XBA: usize = 5;
const I_SO: usize = 7;
const I_SNO: usize = 8;
const I_SNH: usize = 9;
const I_SND: usize = 10;
const I_XND: usize = 11;
const I_SALK: usize = 12;

/// The index of a component name.
pub fn comp_index(k: &str) -> Option<usize> {
    COMP.iter().position(|c| *c == k)
}
fn is_particulate(i: usize) -> bool {
    COMP.get(i).is_some_and(|k| PARTICULATE.contains(k))
}
/// A concentration vector from `(name, value)` pairs (a missing component is 0, as `o[k] ?? 0`).
pub fn conc(pairs: &[(&str, f64)]) -> Conc {
    let mut c = [0.0; 13];
    for (k, v) in pairs {
        if let Some(i) = comp_index(k) {
            if let Some(x) = c.get_mut(i) {
                *x = *v;
            }
        }
    }
    c
}

/// The ASM1 parameter set (BSM1 Tables 2 and 3, about 15 C).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Par {
    pub ya: f64,
    pub yh: f64,
    pub fp: f64,
    pub ixb: f64,
    pub ixp: f64,
    pub muh: f64,
    pub ks: f64,
    pub koh: f64,
    pub kno: f64,
    pub bh: f64,
    pub etag: f64,
    pub etah: f64,
    pub kh: f64,
    pub kx: f64,
    pub mua: f64,
    pub knh: f64,
    pub ba: f64,
    pub koa: f64,
    pub ka: f64,
}
/// `PAR`.
pub const PAR: Par = Par {
    ya: 0.24,
    yh: 0.67,
    fp: 0.08,
    ixb: 0.08,
    ixp: 0.06,
    muh: 4.0,
    ks: 10.0,
    koh: 0.2,
    kno: 0.5,
    bh: 0.3,
    etag: 0.8,
    etah: 0.8,
    kh: 3.0,
    kx: 0.1,
    mua: 0.5,
    knh: 1.0,
    ba: 0.05,
    koa: 0.4,
    ka: 0.05,
};
impl Par {
    /// A parameter by its JS name.
    pub fn get(&self, k: &str) -> Option<f64> {
        Some(match k {
            "YA" => self.ya,
            "YH" => self.yh,
            "fP" => self.fp,
            "iXB" => self.ixb,
            "iXP" => self.ixp,
            "muH" => self.muh,
            "KS" => self.ks,
            "KOH" => self.koh,
            "KNO" => self.kno,
            "bH" => self.bh,
            "etag" => self.etag,
            "etah" => self.etah,
            "kh" => self.kh,
            "KX" => self.kx,
            "muA" => self.mua,
            "KNH" => self.knh,
            "bA" => self.ba,
            "KOA" => self.koa,
            "ka" => self.ka,
            _ => return None,
        })
    }
    /// Set a parameter by its JS name (false for a name the model does not have).
    pub fn set(&mut self, k: &str, v: f64) -> bool {
        let slot = match k {
            "YA" => &mut self.ya,
            "YH" => &mut self.yh,
            "fP" => &mut self.fp,
            "iXB" => &mut self.ixb,
            "iXP" => &mut self.ixp,
            "muH" => &mut self.muh,
            "KS" => &mut self.ks,
            "KOH" => &mut self.koh,
            "KNO" => &mut self.kno,
            "bH" => &mut self.bh,
            "etag" => &mut self.etag,
            "etah" => &mut self.etah,
            "kh" => &mut self.kh,
            "KX" => &mut self.kx,
            "muA" => &mut self.mua,
            "KNH" => &mut self.knh,
            "bA" => &mut self.ba,
            "KOA" => &mut self.koa,
            "ka" => &mut self.ka,
            _ => return false,
        };
        *slot = v;
        true
    }
}
/// Oxygen saturation default (g/m3), BSM1 page 8.
pub const SO_SAT: f64 = 8.0;

/// `STOICH(par)`: the matrix as 8 rows (processes) of 13 coefficients (BSM1 pages 6-7, r1-r13).
pub fn stoich(par: &Par) -> [[f64; 13]; 8] {
    let (ya, yh, fp, ixb, ixp) = (par.ya, par.yh, par.fp, par.ixb, par.ixp);
    let mut m = [[0.0; 13]; 8];
    let mut put = |r: usize, k: usize, v: f64| {
        if let Some(x) = m.get_mut(r).and_then(|row| row.get_mut(k)) {
            *x = v;
        }
    };
    put(0, I_SS, -1.0 / yh);
    put(0, I_XBH, 1.0);
    put(0, I_SO, -(1.0 - yh) / yh);
    put(0, I_SNH, -ixb);
    put(0, I_SALK, -ixb / 14.0);
    put(1, I_SS, -1.0 / yh);
    put(1, I_XBH, 1.0);
    put(1, I_SNO, -(1.0 - yh) / (2.86 * yh));
    put(1, I_SNH, -ixb);
    put(1, I_SALK, (1.0 - yh) / (14.0 * 2.86 * yh) - ixb / 14.0);
    put(2, I_XBA, 1.0);
    put(2, I_SNO, 1.0 / ya);
    put(2, I_SO, -(4.57 - ya) / ya);
    put(2, I_SNH, -ixb - 1.0 / ya);
    put(2, I_SALK, -ixb / 14.0 - 1.0 / (7.0 * ya));
    put(3, 6, fp);
    put(3, I_XS, 1.0 - fp);
    put(3, I_XBH, -1.0);
    put(3, I_XND, ixb - fp * ixp);
    put(4, 6, fp);
    put(4, I_XS, 1.0 - fp);
    put(4, I_XBA, -1.0);
    put(4, I_XND, ixb - fp * ixp);
    put(5, I_SNH, 1.0);
    put(5, I_SND, -1.0);
    put(5, I_SALK, 1.0 / 14.0);
    put(6, I_SS, 1.0);
    put(6, I_XS, -1.0);
    put(7, I_SND, 1.0);
    put(7, I_XND, -1.0);
    m
}
fn pos(v: f64) -> f64 {
    if v > 0.0 { v } else { 0.0 }
}
fn cv(c: &Conc, i: usize) -> f64 {
    c.get(i).copied().unwrap_or(f64::NAN)
}
/// `rates(c, par)`: the 8 process rates (g/m3/d), BSM1 pages 5-6.
pub fn rates(c: &Conc, par: &Par) -> [f64; 8] {
    let p = par;
    let (ss, so, sno, snh, snd, xs, xbh, xba, xnd) = (
        pos(cv(c, I_SS)),
        pos(cv(c, I_SO)),
        pos(cv(c, I_SNO)),
        pos(cv(c, I_SNH)),
        pos(cv(c, I_SND)),
        pos(cv(c, I_XS)),
        pos(cv(c, I_XBH)),
        pos(cv(c, I_XBA)),
        pos(cv(c, I_XND)),
    );
    let (f_s, f_o, f_an, f_no) = (ss / (p.ks + ss), so / (p.koh + so), p.koh / (p.koh + so), sno / (p.kno + sno));
    let r1 = p.muh * f_s * f_o * xbh;
    let r2 = p.muh * f_s * f_an * f_no * p.etag * xbh;
    let r3 = p.mua * snh / (p.knh + snh) * so / (p.koa + so) * xba;
    let (r4, r5, r6) = (p.bh * xbh, p.ba * xba, p.ka * snd * xbh);
    let xr = if xbh > 1e-12 { xs / xbh } else { 0.0 };
    let r7 = p.kh * (xr / (p.kx + xr)) * (f_o + p.etah * f_an * f_no) * xbh;
    let r8 = if xs > 1e-12 { r7 * xnd / xs } else { 0.0 };
    [r1, r2, r3, r4, r5, r6, r7, r8]
}
/// `derivs(c, par)`: the reaction rate of every component, g/m3/d.
pub fn derivs(c: &Conc, par: &Par) -> Conc {
    let rho = rates(c, par);
    let m = stoich(par);
    let mut out = [0.0; 13];
    for (k, o) in out.iter_mut().enumerate() {
        let mut s = 0.0;
        for (j, r) in rho.iter().enumerate() {
            s += m.get(j).and_then(|row| row.get(k)).copied().unwrap_or(f64::NAN) * r;
        }
        *o = s;
    }
    out
}

// ---------------------------------------------------------------------------------------------------------- temperature

/// `ASM1_TEMPERATURE.at10` / `.at15` / `.range`, and the law's text.
pub const TEMP_KEYS: [&str; 6] = ["muH", "muA", "bH", "bA", "kh", "ka"];
pub const TEMP_AT10: [f64; 6] = [3.00, 0.30, 0.20, 0.03, 2.50, 0.04];
pub const TEMP_AT15: [f64; 6] = [4.00, 0.50, 0.30, 0.05, 3.00, 0.05];
pub const TEMP_RANGE: [f64; 2] = [10.0, 15.0];
pub const TEMP_LAW: &str = "k(T) = k(15 C) exp( ln(k15 / k10) (T - 15) / 5 )";

/// What `asm1AtTemperature` returns.
#[derive(Debug, Clone, PartialEq)]
pub struct AtTemperature {
    pub par: Par,
    pub factors: Vec<(&'static str, f64)>,
    pub problems: Vec<Value>,
}
/// `asm1AtTemperature(par, T)`.
pub fn asm1_at_temperature(par: &Par, t: f64) -> Result<AtTemperature, String> {
    if !t.is_finite() {
        return Err(msg("ccproc.water.give_the_water_temperature_in", &[]));
    }
    let mut out = *par;
    let mut factors = Vec::new();
    for (i, k) in TEMP_KEYS.iter().enumerate() {
        let (a15, a10) = (TEMP_AT15.get(i).copied().unwrap_or(f64::NAN), TEMP_AT10.get(i).copied().unwrap_or(f64::NAN));
        let f = (libm::log(a15 / a10) * (t - 15.0) / 5.0).exp_js();
        factors.push((*k, f));
        out.set(k, par.get(k).unwrap_or(a15) * f);
    }
    let mut problems = Vec::new();
    if t < TEMP_RANGE[0] || t > TEMP_RANGE[1] {
        problems.push(problem(
            "temperature.range",
            "warning",
            &msg("ccproc.water.water_at_c_is_outside", &[("t", num_to_string(t))]),
            &plant_about(),
        ));
    }
    Ok(AtTemperature { par: out, factors, problems })
}
trait ExpJs {
    fn exp_js(self) -> f64;
}
impl ExpJs for f64 {
    fn exp_js(self) -> f64 {
        libm::exp(self)
    }
}
/// `soSatAt(T)`: oxygen saturation (g/m3) at water temperature T (C); 8.0 at 15 C.
pub fn so_sat_at(t: f64) -> Result<f64, String> {
    if !t.is_finite() {
        return Err(msg("ccproc.water.give_the_water_temperature_in", &[]));
    }
    let k = t + 273.15;
    Ok((8.0 * 6791.5 * 56.12 / 10.50237016) * libm::exp(-66.7354 + 8747.55 / k + 24.4526 * libm::log(k / 100.0)))
}

// ---------------------------------------------------------------------------------------------------------- settler

/// The Takacs parameters (`TAKACS_BSM1`): v0max = v0' (m/d), v0 (m/d), rh and rp (m3/g SS), fns (-), Xt (g SS/m3).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Takacs {
    pub v0max: f64,
    pub v0: f64,
    pub rh: f64,
    pub rp: f64,
    pub fns: f64,
    pub xt: f64,
}
pub const TAKACS_BSM1: Takacs = Takacs { v0max: 250.0, v0: 474.0, rh: 0.000576, rp: 0.00286, fns: 0.00228, xt: 3000.0 };
/// `takacsVs(X, Xmin, p)`: settling velocity (m/d) at X (g SS/m3).
pub fn takacs_vs(x: f64, xmin: f64, p: &Takacs) -> f64 {
    let d = x - xmin;
    max(0.0, min(p.v0max, p.v0 * (libm::exp(-p.rh * d) - libm::exp(-p.rp * d))))
}

/// What a person gives for the settler (`{}` is BSM1's); anything left `None` is BSM1's value (`SETTLER_BSM1`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SettlerIn {
    pub area: Option<f64>,
    pub height: Option<f64>,
    pub layers: Option<f64>,
    pub feed_layer: Option<f64>,
    pub blanket_at: Option<f64>,
    pub v0max: Option<f64>,
    pub v0: Option<f64>,
    pub rh: Option<f64>,
    pub rp: Option<f64>,
    pub fns: Option<f64>,
    pub xt: Option<f64>,
}
/// A checked settler (`settlerSpec`).
#[derive(Debug, Clone, PartialEq)]
pub struct Settler {
    pub area: f64,
    pub height: f64,
    pub layers: usize,
    pub feed_layer: usize,
    pub blanket_at: Option<f64>,
    pub params: Takacs,
}
fn settler_spec(s: &SettlerIn) -> Result<Settler, String> {
    let area = s.area.unwrap_or(1500.0);
    let height = s.height.unwrap_or(4.0);
    let layers = s.layers.unwrap_or(10.0);
    let feed = s.feed_layer.unwrap_or(6.0);
    let q = Takacs {
        v0max: s.v0max.unwrap_or(250.0),
        v0: s.v0.unwrap_or(474.0),
        rh: s.rh.unwrap_or(0.000576),
        rp: s.rp.unwrap_or(0.00286),
        fns: s.fns.unwrap_or(0.00228),
        xt: s.xt.unwrap_or(3000.0),
    };
    if !(area > 0.0 && height > 0.0) {
        return Err(msg("ccproc.water.the_settler_needs_an_area", &[]));
    }
    if !(layers == layers.trunc() && layers.is_finite() && layers >= 3.0) {
        return Err(msg("ccproc.water.the_settler_needs_3_or", &[]));
    }
    if !(feed == feed.trunc() && feed.is_finite() && feed >= 2.0 && feed <= layers - 1.0) {
        return Err(msg("ccproc.water.the_feed_layer_counted_from", &[]));
    }
    for (k, v) in [("v0max", q.v0max), ("v0", q.v0), ("rh", q.rh), ("rp", q.rp), ("Xt", q.xt)] {
        if !(v > 0.0) {
            return Err(msg("ccproc.water.settling_parameter_must_be_positive", &[("k", k.to_string())]));
        }
    }
    if !(q.fns >= 0.0 && q.fns < 1.0) {
        return Err(msg("ccproc.water.the_non_settleable_fraction_fns", &[]));
    }
    Ok(Settler { area, height, layers: layers as usize, feed_layer: feed as usize, blanket_at: s.blanket_at, params: q })
}
/// What `settlerRates` takes besides the layers: height, area, feed layer (from the bottom), flows Qf, Qe, Qu (m3/d), parameters.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SettlerFlow {
    pub height: f64,
    pub area: f64,
    pub feed_layer: usize,
    pub qf: f64,
    pub qe: f64,
    pub qu: f64,
    pub params: Takacs,
}
fn xg(v: &[f64], i: i64) -> f64 {
    if i < 0 { f64::NAN } else { v.get(i as usize).copied().unwrap_or(f64::NAN) }
}
/// `settlerRates(X, Xf, o)`: the layer balances of BSM1 pages 9-10 (X[0] is the bottom layer); dX/dt per layer (g/m3/d).
pub fn settler_rates(x: &[f64], xf: f64, o: &SettlerFlow) -> Vec<f64> {
    let l = x.len();
    let z = o.height / l as f64;
    let a = o.area;
    let f = o.feed_layer as i64 - 1;
    let p = &o.params;
    let vdn = o.qu / a;
    let vup = o.qe / a;
    let xmin = p.fns * xf;
    let js: Vec<f64> = x.iter().map(|&v| takacs_vs(v, xmin, p) * v).collect();
    let jclar = |j: i64| if xg(x, j - 1) > p.xt { min(xg(&js, j), xg(&js, j - 1)) } else { xg(&js, j) };
    let mut d = vec![0.0; l];
    for m in 0..l as i64 {
        let r = if m < f {
            vdn * (xg(x, m + 1) - xg(x, m)) + min(xg(&js, m), xg(&js, m + 1)) - (if m > 0 { min(xg(&js, m), xg(&js, m - 1)) } else { 0.0 })
        } else if m == f {
            o.qf * xf / a + jclar(f + 1) - (vup + vdn) * xg(x, m) - min(xg(&js, f), xg(&js, f - 1))
        } else if m < l as i64 - 1 {
            vup * (xg(x, m - 1) - xg(x, m)) + jclar(m + 1) - jclar(m)
        } else {
            vup * (xg(x, m - 1) - xg(x, m)) - jclar(m)
        };
        if let Some(c) = d.get_mut(m as usize) {
            *c = r / z;
        }
    }
    d
}
/// `blanketOf(X, height, threshold)`: the height (m) of the layers, counted up from the bottom without a gap, whose solids are at
/// or above `threshold`.
pub fn blanket_of(x: &[f64], height: f64, threshold: f64) -> f64 {
    let z = height / x.len() as f64;
    let mut n = 0;
    while n < x.len() && x.get(n).copied().unwrap_or(f64::NAN) >= threshold {
        n += 1;
    }
    round_fixed(n as f64 * z, 12)
}

// ---------------------------------------------------------------------------------------------------------- plant

/// `ASM1_MODEL.tss(o)`: g SS/m3, 0.75 × particulate COD.
pub fn tss(o: &Conc) -> f64 {
    let mut s = 0.0;
    for k in SOLIDS {
        s += comp_index(k).map_or(0.0, |i| cv(o, i));
    }
    0.75 * s
}
fn n_of(o: &Conc, par: &Par) -> f64 {
    cv(o, I_SNO) + cv(o, I_SNH) + cv(o, I_SND) + cv(o, I_XND) + par.ixb * (cv(o, I_XBH) + cv(o, I_XBA)) + par.ixp * cv(o, 6)
}
fn cod_of(o: &Conc) -> f64 {
    let mut s = 0.0;
    for k in COD_SPECIES {
        s += 1.0 * comp_index(k).map_or(0.0, |i| cv(o, i));
    }
    s
}

/// One tank of a plant.
#[derive(Debug, Clone, PartialEq)]
pub struct Tank {
    pub id: String,
    /// m3
    pub v: f64,
    pub aerated: bool,
    /// 1/d (`KLa`, 0 if not given)
    pub kla: f64,
    pub so_fixed: Option<f64>,
}
/// A plant for [`plant_steady`].
#[derive(Debug, Clone, Default)]
pub struct Plant {
    pub tanks: Vec<Tank>,
    pub qin: f64,
    /// m3/d, last tank back to the first (default 0)
    pub qint: Option<f64>,
    pub qr: f64,
    pub qw: f64,
    pub influent: Conc,
    /// 0..1 of every particulate the clarifier captures (the person's number) …
    pub capture: Option<f64>,
    /// … or the layered settler
    pub settler: Option<SettlerIn>,
    /// water temperature C
    pub t: Option<f64>,
    pub so_sat: Option<f64>,
    pub so_sat_from_t: bool,
    /// parameter overrides `plant.par`
    pub par: Vec<(String, f64)>,
    pub init: Option<Vec<Conc>>,
    pub settler_init: Option<Vec<f64>>,
    pub max_iter: Option<f64>,
    pub tol: Option<f64>,
}

/// `flows`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Flows {
    pub qin: f64,
    pub qint: f64,
    pub qr: f64,
    pub qw: f64,
    pub qe: f64,
    pub qu: f64,
    pub qt: f64,
}
/// One layer of the settler result.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Layer {
    pub layer: usize,
    pub top: f64,
    pub x: f64,
    pub vs: f64,
}
/// `settler` of the result.
#[derive(Debug, Clone, PartialEq)]
pub struct SettlerOut {
    pub area: f64,
    pub height: f64,
    pub layers: Vec<Layer>,
    pub feed_layer: usize,
    pub feed_tss: f64,
    pub effluent_tss: f64,
    pub underflow_tss: f64,
    pub vup: f64,
    pub vdn: f64,
    pub solids_loading: f64,
    pub blanket_height: f64,
    pub blanket_threshold: f64,
    pub solids_in: f64,
    pub solids_out: f64,
    pub solids_residual: f64,
    pub solids_rel: f64,
    pub thickening: Option<f64>,
    pub thinning: Option<f64>,
    pub params: Takacs,
}
/// `temperature` of the result.
#[derive(Debug, Clone, PartialEq)]
pub struct TemperatureOut {
    pub t: f64,
    pub factors: Vec<(&'static str, f64)>,
    pub so_sat: f64,
}
/// `balances`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Balances {
    pub cod_in: f64,
    pub cod_out: f64,
    pub cod_reaction: f64,
    pub cod_residual: f64,
    pub cod_rel: f64,
    pub n_in: f64,
    pub n_out: f64,
    pub n2_lost: f64,
    pub n_residual: f64,
    pub n_rel: f64,
    pub oxygen_used: f64,
    pub oxygen_supplied: f64,
    pub oxygen_residual: f64,
}
/// What `plantSteady` returns.
#[derive(Debug, Clone, PartialEq)]
pub struct Steady {
    pub tanks: Vec<(String, Conc)>,
    pub effluent: Conc,
    pub waste: Conc,
    pub flows: Flows,
    pub srt: f64,
    /// (biomass, reactorsOnly)
    pub sludge_age: Option<(f64, f64)>,
    pub settler: Option<SettlerOut>,
    pub temperature: Option<TemperatureOut>,
    pub volume: f64,
    pub balances: Balances,
    pub converged: bool,
    pub iterations: usize,
    pub problems: Vec<Value>,
    pub notes: Vec<String>,
}

struct Clar {
    eff: Vec<f64>,
    und: Vec<f64>,
    xf: f64,
    xe: f64,
    xu: f64,
}

/// `plantSteady(ASM1_MODEL, plant)`: steady state of tanks in series with an internal recycle and a clarifier, by integrating the
/// balances (pseudo-transient continuation, finite-difference Jacobian) until nothing moves.
pub fn plant_steady(plant: &Plant) -> Result<Steady, String> {
    const NC: usize = 13;
    let mut problems: Vec<Value> = Vec::new();
    let about = plant_about();
    let mut par = PAR;
    for (k, v) in &plant.par {
        par.set(k, *v);
    }
    let mut temperature: Option<TemperatureOut> = None;
    let mut tfactors: Vec<(&'static str, f64)> = Vec::new();
    let tanks = &plant.tanks;
    if tanks.is_empty() {
        return Err("A plant needs at least one tank.".to_string());
    }
    let (qin, qint, qr, qw) = (plant.qin, plant.qint.unwrap_or(0.0), plant.qr, plant.qw);
    if !(qin > 0.0 && qr >= 0.0 && qw >= 0.0 && qw < qin) {
        return Err("Flows: Qin > 0, Qr >= 0 and 0 <= Qw < Qin (the effluent is Qin - Qw).".to_string());
    }
    let use_settler = plant.settler.is_some();
    if !use_settler {
        let c = plant.capture.unwrap_or(f64::NAN);
        if !(c >= 0.0 && c <= 1.0) {
            return Err(
                "Give the clarifier capture of particulates (0 to 1), or a settler ({} for the BSM1 settler); no default is assumed."
                    .to_string(),
            );
        }
    }
    for t in tanks {
        if !(t.v > 0.0) {
            return Err(format!("Tank {} needs a volume.", t.id));
        }
    }
    if let Some(tw) = plant.t {
        let tc = asm1_at_temperature(&par, tw)?;
        par = tc.par;
        problems.extend(tc.problems);
        tfactors = tc.factors;
        temperature = Some(TemperatureOut { t: tw, factors: tfactors.clone(), so_sat: f64::NAN });
    }
    if plant.so_sat_from_t && plant.t.is_none() {
        return Err("soSatFromT needs the water temperature T.".to_string());
    }
    let so_sat = match plant.so_sat {
        Some(v) => v,
        None => {
            if plant.so_sat_from_t {
                so_sat_at(plant.t.unwrap_or(f64::NAN))?
            } else {
                SO_SAT
            }
        }
    };
    if let Some(t) = temperature.as_mut() {
        t.so_sat = so_sat;
    }
    let spec = match &plant.settler {
        Some(s) => Some(settler_spec(s)?),
        None => None,
    };
    let l = spec.as_ref().map_or(0, |s| s.layers);
    let infl = plant.influent;
    let (qt, qc, qe, qu, n) = (qin + qr + qint, qin + qr, qin - qw, qr + qw, tanks.len());
    let m = stoich(&par);
    let np = m.len();
    let signed = |k: usize| k == I_SALK;
    let i_ox = I_SO;
    let tss_of = |v: &[f64]| -> f64 {
        let mut c = [0.0; 13];
        for (i, x) in c.iter_mut().enumerate() {
            *x = v.get(i).copied().unwrap_or(0.0);
        }
        tss(&c)
    };
    let capture = plant.capture.unwrap_or(f64::NAN);
    let clarify = |cf: &[f64], x: Option<&[f64]>| -> Clar {
        if let (Some(_), Some(x)) = (&spec, x) {
            let xf = tss_of(cf);
            let xe = xg(x, l as i64 - 1);
            let xu = xg(x, 0);
            let re = if xf > 1e-12 { xe / xf } else { 0.0 };
            let ru = if xf > 1e-12 { xu / xf } else { 0.0 };
            return Clar {
                eff: cf.iter().enumerate().map(|(i, v)| if is_particulate(i) { v * re } else { *v }).collect(),
                und: cf.iter().enumerate().map(|(i, v)| if is_particulate(i) { v * ru } else { *v }).collect(),
                xf,
                xe,
                xu,
            };
        }
        let eff: Vec<f64> = cf.iter().enumerate().map(|(i, v)| if is_particulate(i) { (1.0 - capture) * v } else { *v }).collect();
        let und: Vec<f64> = cf
            .iter()
            .enumerate()
            .map(|(i, v)| if is_particulate(i) && qu > 0.0 { (qc * v - qe * eff.get(i).copied().unwrap_or(f64::NAN)) / qu } else { *v })
            .collect();
        Clar { eff, und, xf: f64::NAN, xe: f64::NAN, xu: f64::NAN }
    };
    let nt = n * NC;
    let to_conc = |v: &[f64]| -> Conc {
        let mut c = [0.0; 13];
        for (i, x) in c.iter_mut().enumerate() {
            *x = v.get(i).copied().unwrap_or(f64::NAN);
        }
        c
    };
    let f = |y: &[f64]| -> Vec<f64> {
        let c: Vec<&[f64]> = (0..n).map(|i| y.get(i * NC..i * NC + NC).unwrap_or(&[])).collect();
        let xs: Option<&[f64]> = if spec.is_some() { y.get(nt..) } else { None };
        let last = c.get(n - 1).copied().unwrap_or(&[]);
        let cl = clarify(last, xs);
        let und = &cl.und;
        let mut dy = vec![0.0; y.len()];
        for i in 0..n {
            let ci = c.get(i).copied().unwrap_or(&[]);
            let rho = rates(&to_conc(ci), &par);
            let Some(t) = tanks.get(i) else { continue };
            let q = qt / t.v;
            for k in 0..NC {
                let ck = ci.get(k).copied().unwrap_or(f64::NAN);
                let mut tr = if i == 0 {
                    (qin * infl.get(k).copied().unwrap_or(f64::NAN)
                        + qr * und.get(k).copied().unwrap_or(f64::NAN)
                        + qint * last.get(k).copied().unwrap_or(f64::NAN)
                        - qt * c.first().and_then(|x| x.get(k)).copied().unwrap_or(f64::NAN))
                        / t.v
                } else {
                    q * (c.get(i - 1).and_then(|x| x.get(k)).copied().unwrap_or(f64::NAN) - ck)
                };
                let mut rx = 0.0;
                for (j, r) in rho.iter().enumerate().take(np) {
                    let mv = m.get(j).and_then(|row| row.get(k)).copied().unwrap_or(0.0);
                    rx += (if mv != 0.0 && !mv.is_nan() { mv } else { 0.0 }) * r;
                }
                let mut aer = 0.0;
                if k == i_ox && t.aerated {
                    aer = t.kla * (so_sat - ck);
                }
                tr = tr + rx + aer;
                if let Some(d) = dy.get_mut(i * NC + k) {
                    *d = tr;
                    if k == i_ox && t.so_fixed.is_some() {
                        *d = 0.0;
                    }
                }
            }
        }
        if let (Some(s), Some(xs)) = (&spec, xs) {
            let d = settler_rates(
                xs,
                cl.xf,
                &SettlerFlow { height: s.height, area: s.area, feed_layer: s.feed_layer, qf: qc, qe, qu, params: s.params },
            );
            for (mm, v) in d.iter().enumerate().take(l) {
                if let Some(c) = dy.get_mut(nt + mm) {
                    *c = *v;
                }
            }
        }
        dy
    };
    // first guess
    let mut y: Vec<f64> = match &plant.init {
        Some(init) => init.iter().flat_map(|o| o.iter().copied()).collect(),
        None => {
            let mut v = Vec::new();
            for t in tanks {
                let mut o = infl;
                // seed = { XBH: 1000, XBA: 50 } added to the influent
                o[I_XBH] = infl[I_XBH] + 1000.0;
                o[I_XBA] = infl[I_XBA] + 50.0;
                if let Some(c) = o.get_mut(i_ox) {
                    *c = t.so_fixed.unwrap_or(if t.aerated { 2.0 } else { 0.0 });
                }
                v.extend(o);
            }
            v
        }
    };
    for (i, t) in tanks.iter().enumerate() {
        if let (Some(sf), Some(c)) = (t.so_fixed, y.get_mut(i * NC + i_ox)) {
            *c = sf;
        }
    }
    if let Some(s) = &spec {
        let xf0 = tss_of(y.get((n - 1) * NC..n * NC).unwrap_or(&[]));
        for mm in 0..l {
            let v = match &plant.settler_init {
                Some(init) => init.get(mm).copied().unwrap_or(f64::NAN),
                None => {
                    if mm < s.feed_layer - 1 {
                        2.0 * xf0
                    } else if mm == s.feed_layer - 1 {
                        xf0
                    } else {
                        0.01 * xf0
                    }
                }
            };
            y.push(v);
        }
    }
    let nn = y.len();
    let scale = |v: f64| v.abs() + 1.0;
    let resid = |yy: &[f64]| -> f64 {
        let d = f(yy);
        let mut mx = 0.0;
        for i in 0..nn {
            mx = max(mx, d.get(i).copied().unwrap_or(f64::NAN).abs() / scale(yy.get(i).copied().unwrap_or(f64::NAN)));
        }
        mx
    };
    let free = |i: usize| i < nt && signed(i % NC);
    let max_iter = plant.max_iter.unwrap_or(4000.0);
    let tol = plant.tol.unwrap_or(1e-7);
    let (mut conv, mut h, mut it, mut r_best, mut stall) = (false, 1e-5f64, 0usize, f64::INFINITY, 0i32);
    while (it as f64) < max_iter {
        let fv = f(&y);
        let mut jm = vec![vec![0.0; nn]; nn];
        for j in 0..nn {
            let yj = y.get(j).copied().unwrap_or(f64::NAN);
            let e = 1e-6 * max(1.0, yj.abs());
            let mut yp = y.clone();
            if let Some(c) = yp.get_mut(j) {
                *c += e;
            }
            let fp = f(&yp);
            if j < nt {
                for i in 0..nn {
                    if let Some(c) = jm.get_mut(i).and_then(|row| row.get_mut(j)) {
                        *c = (fp.get(i).copied().unwrap_or(f64::NAN) - fv.get(i).copied().unwrap_or(f64::NAN)) / e;
                    }
                }
                continue;
            }
            let mut ym = y.clone();
            if let Some(c) = ym.get_mut(j) {
                *c -= e;
            }
            let fm = f(&ym);
            for i in 0..nn {
                if let Some(c) = jm.get_mut(i).and_then(|row| row.get_mut(j)) {
                    *c = (fp.get(i).copied().unwrap_or(f64::NAN) - fm.get(i).copied().unwrap_or(f64::NAN)) / (2.0 * e);
                }
            }
        }
        let a: Vec<Vec<f64>> = jm
            .iter()
            .enumerate()
            .map(|(i, row)| row.iter().enumerate().map(|(j, v)| (if i == j { 1.0 / h } else { 0.0 }) - v).collect())
            .collect();
        let Some(dy) = solve_linear(&a, &fv) else { return Err("singular".to_string()) };
        let mut ch = 0.0;
        for i in 0..nn {
            ch = max(ch, dy.get(i).copied().unwrap_or(f64::NAN).abs() / scale(y.get(i).copied().unwrap_or(f64::NAN)));
        }
        if ch > 0.2 && h > 1e-9 {
            h /= 2.0;
            it += 1;
            continue;
        }
        y =
            y.iter()
                .enumerate()
                .map(|(i, v)| {
                    if free(i) { v + dy.get(i).copied().unwrap_or(f64::NAN) } else { max(0.0, v + dy.get(i).copied().unwrap_or(f64::NAN)) }
                })
                .collect();
        it += 1;
        let r1 = resid(&y);
        if r1 < tol {
            conv = true;
            break;
        }
        if ch < 0.05 {
            h = min(h * 2.0, 1e9);
        }
        if r1 < 0.999 * r_best {
            r_best = r1;
            stall = 0;
        } else {
            stall += 1;
            if stall >= 30 {
                h = max(h / 1000.0, 1e-6);
                stall = 0;
                r_best = r1;
            }
        }
    }
    let cs: Vec<Conc> = (0..n).map(|i| to_conc(y.get(i * NC..i * NC + NC).unwrap_or(&[]))).collect();
    let xs: Option<Vec<f64>> = if spec.is_some() { Some(y.get(nt..).unwrap_or(&[]).to_vec()) } else { None };
    let cl = clarify(y.get((n - 1) * NC..n * NC).unwrap_or(&[]), xs.as_deref());
    let effluent = to_conc(&cl.eff);
    let waste = to_conc(&cl.und);
    // balances from the reaction rates and the transported flows, independently of the integration
    let (mut react_cod, mut oxygen_used, mut n2, mut supplied) = (0.0, 0.0, 0.0, 0.0);
    for (i, t) in tanks.iter().enumerate() {
        let ci = cs.get(i).copied().unwrap_or([f64::NAN; 13]);
        let rho = rates(&ci, &par);
        for (j, r) in rho.iter().enumerate().take(np) {
            let mut s = 0.0;
            for k in COD_SPECIES {
                let ki = comp_index(k).unwrap_or(0);
                let mv = m.get(j).and_then(|row| row.get(ki)).copied().unwrap_or(0.0);
                s += (if mv != 0.0 && !mv.is_nan() { mv } else { 0.0 }) * 1.0;
            }
            react_cod += t.v * r * s;
            let mo = m.get(j).and_then(|row| row.get(i_ox)).copied().unwrap_or(0.0);
            oxygen_used += t.v * r * -(if mo != 0.0 && !mo.is_nan() { mo } else { 0.0 });
        }
        n2 += t.v * (rho[1] * (1.0 - par.yh) / (2.86 * par.yh));
        if t.aerated {
            supplied += t.v * t.kla * (so_sat - cv(&ci, i_ox));
        }
    }
    let cod_in = qin * cod_of(&infl);
    let cod_out = qe * cod_of(&effluent) + qw * cod_of(&waste);
    let n_in = qin * n_of(&infl, &par);
    let n_out = qe * n_of(&effluent, &par) + qw * n_of(&waste, &par);
    let cod_res = cod_in - cod_out + react_cod;
    let n_res = n_in - n_out - n2;
    let balances = Balances {
        cod_in,
        cod_out,
        cod_reaction: react_cod,
        cod_residual: cod_res,
        cod_rel: cod_res / (cod_in.abs() + 1e-12),
        n_in,
        n_out,
        n2_lost: n2,
        n_residual: n_res,
        n_rel: n_res / (n_in.abs() + 1e-12),
        oxygen_used,
        oxygen_supplied: supplied,
        oxygen_residual: supplied - oxygen_used,
    };
    let solids = |o: &Conc| -> f64 {
        let mut s = 0.0;
        for k in SOLIDS {
            s += comp_index(k).map_or(0.0, |i| cv(o, i));
        }
        s
    };
    let mut inv = 0.0;
    for (i, ci) in cs.iter().enumerate() {
        inv += tanks.get(i).map_or(f64::NAN, |t| t.v) * solids(ci);
    }
    let leaving = qw * solids(&waste) + qe * solids(&effluent);
    let srt = if leaving > 0.0 { inv / leaving } else { f64::INFINITY };
    let mut settler_out: Option<SettlerOut> = None;
    let mut sludge_age: Option<(f64, f64)> = None;
    if let (Some(s), Some(x)) = (&spec, &xs) {
        let z = s.height / l as f64;
        let last = cs.get(n - 1).copied().unwrap_or([f64::NAN; 13]);
        let xf = cl.xf;
        let blanket_at = s.blanket_at.unwrap_or(s.params.xt);
        let solids_in = qc * xf;
        let solids_out = qe * cl.xe + qu * cl.xu;
        let layers: Vec<Layer> = x
            .iter()
            .enumerate()
            .map(|(mm, &xv)| Layer {
                layer: mm + 1,
                top: round_fixed((mm as f64 + 1.0) * z, 12),
                x: xv,
                vs: takacs_vs(xv, s.params.fns * xf, &s.params),
            })
            .collect();
        let blanket_height = blanket_of(x, s.height, blanket_at);
        let so = SettlerOut {
            area: s.area,
            height: s.height,
            layers,
            feed_layer: s.feed_layer,
            feed_tss: xf,
            effluent_tss: cl.xe,
            underflow_tss: cl.xu,
            vup: qe / s.area,
            vdn: qu / s.area,
            solids_loading: solids_in / s.area,
            blanket_height,
            blanket_threshold: blanket_at,
            solids_in,
            solids_out,
            solids_residual: solids_in - solids_out,
            solids_rel: (solids_in - solids_out) / (solids_in.abs() + 1e-12),
            thickening: if xf > 0.0 { Some(cl.xu / xf) } else { None },
            thinning: if xf > 0.0 { Some(cl.xe / xf) } else { None },
            params: s.params,
        };
        if xf > 1e-12 {
            let bio = |o: &Conc| cv(o, I_XBH) + cv(o, I_XBA);
            let mut txa = 0.0;
            for (i, ci) in cs.iter().enumerate() {
                txa += tanks.get(i).map_or(f64::NAN, |t| t.v) * bio(ci);
            }
            let mut txs = 0.0;
            for xv in x {
                txs += bio(&last) * (xv / xf) * z * s.area;
            }
            let lost = bio(&effluent) * qe + bio(&waste) * qw;
            sludge_age = Some((if lost > 0.0 { (txa + txs) / lost } else { f64::INFINITY }, srt));
        }
        if conv && so.solids_rel.abs() > 1e-6 {
            problems.push(problem(
                "settler.balance",
                "error",
                &msg("ccproc.water.the_settler_s_solids_balance", &[("v", to_fixed(so.solids_rel * 100.0, 4))]),
                &about,
            ));
        }
        if so.blanket_height >= s.feed_layer as f64 * z - 1e-9 {
            problems.push(problem(
                "settler.blanket",
                "warning",
                &msg("ccproc.water.the_sludge_blanket_solids_at", &[("blanketat", num_to_string(blanket_at))]),
                &about,
            ));
        }
        settler_out = Some(so);
    }
    if !conv {
        problems.push(problem("notsteady", "warning", &format!("The plant had not settled after {it} Newton steps (the largest relative rate was above {}); the numbers are the last state, not a steady state.", num_to_string(tol)), &about));
    }
    if conv && balances.cod_rel.abs() > 1e-3 {
        problems.push(problem(
            "balance.cod",
            "error",
            &format!("COD balance does not close ({} %).", to_fixed(balances.cod_rel * 100.0, 3)),
            &about,
        ));
    }
    if conv && balances.n_rel.abs() > 1e-3 {
        problems.push(problem(
            "balance.n",
            "error",
            &format!("Nitrogen balance does not close ({} %).", to_fixed(balances.n_rel * 100.0, 3)),
            &about,
        ));
    }
    let mut mn = f64::INFINITY;
    for ci in &cs {
        mn = min(mn, cv(ci, I_XBA));
    }
    if mn < 1e-3 {
        problems.push(problem(
            "washout",
            "warning",
            "Autotrophs have washed out of at least one tank: the sludge age is too short to nitrify.",
            &about,
        ));
    }
    let notes = vec![
        match &temperature {
            Some(t) => msg("ccproc.water.model_rates_corrected", &[("name", "ASM1".to_string()), ("t", num_to_string(t.t))]),
            None => msg("ccproc.water.model_parameters_as_given", &[("name", "ASM1".to_string())]),
        },
        match &spec {
            Some(s) => msg(
                "ccproc.water.clarifier_the_layer_takacs_settler",
                &[("l", l.to_string()), ("xt", num_to_string(s.blanket_at.unwrap_or(s.params.xt)))],
            ),
            None => msg("ccproc.water.clarifier_captures_the_fraction_of", &[]),
        },
        msg("ccproc.water.compared_with_the_bsm1_report", &[]),
    ];
    let _ = (tfactors, I_SI);
    let volume = tanks.iter().fold(0.0, |s, t| s + t.v);
    Ok(Steady {
        tanks: tanks.iter().enumerate().map(|(i, t)| (t.id.clone(), cs.get(i).copied().unwrap_or([f64::NAN; 13]))).collect(),
        effluent,
        waste,
        flows: Flows { qin, qint, qr, qw, qe, qu, qt },
        srt,
        sludge_age,
        settler: settler_out,
        temperature,
        volume,
        balances,
        converged: conv,
        iterations: it,
        problems,
        notes,
    })
}
/// `activatedSludge(plant)`: the ASM1 plant (CH.20); same input and result as [`plant_steady`].
pub fn activated_sludge(plant: &Plant) -> Result<Steady, String> {
    plant_steady(plant)
}

// ---------------------------------------------------------------------------------------------------------- BSM1 benchmark

/// `bsm1Plant()`: a fresh copy of the BSM1 open-loop plant (Table 5 influent, KLa 240 /d in units 3-4, Qa 55,338 m3/d, KLa(5) 84 /d, Qr = Q0, Qw 385).
pub fn bsm1_plant() -> Plant {
    let tank = |id: &str, v: f64, aerated: bool, kla: f64| Tank { id: id.to_string(), v, aerated, kla, so_fixed: None };
    Plant {
        tanks: vec![
            tank("R1", 1000.0, false, 0.0),
            tank("R2", 1000.0, false, 0.0),
            tank("R3", 1333.0, true, 240.0),
            tank("R4", 1333.0, true, 240.0),
            tank("R5", 1333.0, true, 84.0),
        ],
        qin: 18446.0,
        qint: Some(55338.0),
        qr: 18446.0,
        qw: 385.0,
        influent: conc(&[
            ("SI", 30.0),
            ("SS", 69.5),
            ("XI", 51.2),
            ("XS", 202.32),
            ("XBH", 28.17),
            ("XBA", 0.0),
            ("XP", 0.0),
            ("SO", 0.0),
            ("SNO", 0.0),
            ("SNH", 31.56),
            ("SND", 6.95),
            ("XND", 10.59),
            ("SALK", 7.0),
        ]),
        settler: Some(SettlerIn::default()),
        ..Plant::default()
    }
}

/// One published BSM1 steady-state column (Appendix 4): the 13 components and TSS.
#[derive(Debug, Clone, Copy)]
pub struct Published {
    pub c: Conc,
    pub tss: f64,
}
/// `BSM1_PUBLISHED.R1 … R5`, `underflow`, `effluent`.
pub fn bsm1_published(name: &str) -> Option<Published> {
    let (c, tss) = match name {
        "R1" => {
            ([30.0, 2.8082, 1149.1183, 82.1349, 2551.7631, 148.3886, 448.8459, 0.0042984, 5.3699, 7.9179, 1.2166, 5.2849, 4.9277], 3285.188)
        }
        "R2" => (
            [30.0, 1.4588, 1149.1182, 76.3862, 2553.3824, 148.3083, 449.5167, 6.3132e-05, 3.6619, 8.3445, 0.88207, 5.0291, 5.0802],
            3282.5339,
        ),
        "R3" => {
            ([30.0, 1.1495, 1149.1182, 64.8549, 2557.1288, 148.9404, 450.4123, 1.7184, 6.5408, 5.548, 0.82889, 4.3924, 4.6748], 3277.841)
        }
        "R4" => ([30.0, 0.99532, 1149.1182, 55.694, 2559.18, 149.5262, 451.3087, 2.4289, 9.299, 2.9674, 0.76679, 3.879, 4.2935], 3273.6203),
        "R5" => (
            [30.0, 0.88949, 1149.1182, 49.3056, 2559.341, 149.7963, 452.2051, 0.49094, 10.4152, 1.7334, 0.68828, 3.5272, 4.1256],
            3269.8246,
        ),
        "underflow" => (
            [30.0, 0.88949, 2247.0367, 96.4143, 5004.6489, 292.9183, 884.2618, 0.49094, 10.4152, 1.7334, 0.68828, 6.8972, 4.1256],
            6393.9599,
        ),
        "effluent" => {
            ([30.0, 0.88949, 4.3918, 0.18844, 9.7815, 0.57251, 1.7283, 0.49094, 10.4152, 1.7334, 0.68828, 0.01348, 4.1256], 12.4969)
        }
        _ => return None,
    };
    Some(Published { c, tss })
}
/// `BSM1_PUBLISHED.settlerTSS` (from the bottom), `sludgeAgeBiomass`, `sludgeAgeTraditional`, `thickening`, `thinning`.
pub const BSM1_SETTLER_TSS: [f64; 10] = [6393.9599, 356.0738, 356.0738, 356.0738, 356.0738, 356.0738, 68.9779, 29.5402, 18.1132, 12.4969];
pub const BSM1_SLUDGE_AGE_BIOMASS: f64 = 9.1436;
pub const BSM1_SLUDGE_AGE_TRADITIONAL: f64 = 7.3155;
pub const BSM1_THICKENING: f64 = 1.9554;
pub const BSM1_THINNING: f64 = 0.0038219;
/// `BSM1_TOLERANCE` (rel, abs).
pub const BSM1_TOLERANCE: (f64, f64) = (1e-3, 1e-3);

/// One row of [`compare_bsm1`].
#[derive(Debug, Clone, PartialEq)]
pub struct CompareRow {
    pub what: String,
    pub ours: f64,
    pub published: f64,
    pub deviation: f64,
    pub limit: f64,
    pub within: bool,
}
/// What `compareBsm1` returns.
#[derive(Debug, Clone, PartialEq)]
pub struct Compare {
    pub rows: Vec<CompareRow>,
    pub within: usize,
    pub total: usize,
    /// index into `rows`
    pub worst: Option<usize>,
}
/// `compareBsm1(res, tol)`: every published BSM1 value next to the run's.
pub fn compare_bsm1(res: &Steady, tol: (f64, f64)) -> Compare {
    let mut rows: Vec<CompareRow> = Vec::new();
    let mut add = |what: String, ours: f64, published: f64| {
        let deviation = (ours - published).abs();
        let limit = max(tol.0 * published.abs(), tol.1);
        rows.push(CompareRow { what, ours, published, deviation, limit, within: deviation <= limit });
    };
    for (i, (_, c)) in res.tanks.iter().enumerate() {
        let Some(p) = bsm1_published(&format!("R{}", i + 1)) else { continue };
        for (k, name) in COMP.iter().enumerate() {
            add(format!("reactor {} {name}", i + 1), cv(c, k), cv(&p.c, k));
        }
        add(format!("reactor {} TSS", i + 1), tss(c), p.tss);
    }
    for (name, o) in [("underflow", &res.waste), ("effluent", &res.effluent)] {
        let Some(p) = bsm1_published(name) else { continue };
        for (k, cn) in COMP.iter().enumerate() {
            add(format!("{name} {cn}"), cv(o, k), cv(&p.c, k));
        }
        add(format!("{name} TSS"), tss(o), p.tss);
    }
    if let Some(s) = &res.settler {
        for (m, l) in s.layers.iter().enumerate() {
            add(
                msg("ccproc.water.settler_layer_tss", &[("n", (m + 1).to_string())]),
                l.x,
                BSM1_SETTLER_TSS.get(m).copied().unwrap_or(f64::NAN),
            );
        }
        add(msg("ccproc.water.thickening_factor", &[]), s.thickening.unwrap_or(f64::NAN), BSM1_THICKENING);
        add(msg("ccproc.water.thinning_factor", &[]), s.thinning.unwrap_or(f64::NAN), BSM1_THINNING);
    }
    if let Some((b, _)) = res.sludge_age {
        add(msg("ccproc.water.sludge_age_biomass_d", &[]), b, BSM1_SLUDGE_AGE_BIOMASS);
    }
    add(msg("ccproc.water.sludge_age_traditional_d", &[]), res.srt, BSM1_SLUDGE_AGE_TRADITIONAL);
    let mut worst: Option<usize> = None;
    for (i, b) in rows.iter().enumerate() {
        match worst.and_then(|w| rows.get(w)) {
            None => worst = Some(i),
            Some(a) => {
                if b.deviation / b.limit > a.deviation / a.limit {
                    worst = Some(i);
                }
            }
        }
    }
    let within = rows.iter().filter(|r| r.within).count();
    let total = rows.len();
    Compare { rows, within, total, worst }
}

// ---------------------------------------------------------------------------------------------------------- other unit processes

/// `screenLoss({beta, w, b, v, theta = 60})`: bar-screen head loss (m) by Kirschmer.
pub fn screen_loss(beta: f64, w: f64, b: f64, v: f64, theta: f64) -> Result<f64, String> {
    if !(beta > 0.0 && w > 0.0 && b > 0.0 && v > 0.0) {
        return Err("Screen loss needs beta, bar width, clear spacing and velocity.".to_string());
    }
    Ok(beta * pow(w / b, 4.0 / 3.0) * v * v / (2.0 * 9.80665) * crate::js::JsMath::jsin(theta * std::f64::consts::PI / 180.0))
}
/// `idealClarifier({Q, A, vs})` → (overflowRate, removal).
pub fn ideal_clarifier(q: f64, a: f64, vs: f64) -> Result<(f64, f64), String> {
    if !(q > 0.0 && a > 0.0 && vs >= 0.0) {
        return Err("Clarifier needs Q, area and a settling velocity.".to_string());
    }
    let vo = q / a;
    Ok((vo, min(1.0, vs / vo)))
}
/// `filterLoss({L, v, d, eps, nu})`: laminar granular-filter head loss (m of water).
pub fn filter_loss(l: f64, v: f64, d: f64, eps: f64, nu: f64) -> Result<f64, String> {
    if !(l > 0.0 && v >= 0.0 && d > 0.0 && eps > 0.0 && eps < 1.0 && nu > 0.0) {
        return Err("Filter loss needs depth, velocity, grain size, porosity and viscosity.".to_string());
    }
    Ok(l * 180.0 * nu * pow(1.0 - eps, 2.0) * v / (9.80665 * pow(eps, 3.0) * d * d))
}
/// `chickWatson({k, n = 1, C, t})` → (surviving, log10).
pub fn chick_watson(k: f64, n: f64, c: f64, t: f64) -> Result<(f64, f64), String> {
    if !(k >= 0.0 && c >= 0.0 && t >= 0.0) {
        return Err("Disinfection needs k, a concentration and a contact time.".to_string());
    }
    let s = libm::exp(-k * pow(c, n) * t);
    Ok((s, -crate::js::log10(s)))
}
/// `ctFor({k, n = 1, C, log10})`: contact time needed for a log10 removal at concentration C.
pub fn ct_for(k: f64, n: f64, c: f64, log10: f64) -> Result<f64, String> {
    if !(k > 0.0 && c > 0.0 && log10 > 0.0) {
        return Err("Needs k, C and a log removal.".to_string());
    }
    Ok(log10 * std::f64::consts::LN_10 / (k * pow(c, n)))
}
/// `srtOf({V, X, Qw, Xw, Qe = 0, Xe = 0})`: sludge retention time (d).
pub fn srt_of(v: f64, x: f64, qw: f64, xw: f64, qe: f64, xe: f64) -> f64 {
    let out = qw * xw + qe * xe;
    if out > 0.0 { v * x / out } else { f64::INFINITY }
}
/// What `oxygenReport` returns.
#[derive(Debug, Clone, PartialEq)]
pub struct OxygenReport {
    pub used_kg_per_day: f64,
    pub supplied_kg_per_day: f64,
    pub problems: Vec<Value>,
}
/// `oxygenReport(res)`: oxygen requirement (kg/d) next to what the aerators supply, as Problems when they disagree.
pub fn oxygen_report(res: &Steady) -> OxygenReport {
    let used = res.balances.oxygen_used / 1000.0;
    let supplied = res.balances.oxygen_supplied / 1000.0;
    let mut ps = Vec::new();
    if res.converged && supplied < 0.95 * used {
        ps.push(problem(
            "oxygen",
            "warning",
            &format!("Aeration supplies {} kg O2/d but the reactions use {} kg/d.", to_fixed(supplied, 1), to_fixed(used, 1)),
            &plant_about(),
        ));
    }
    OxygenReport { used_kg_per_day: used, supplied_kg_per_day: supplied, problems: ps }
}

// ---------------------------------------------------------------------------------------------------------- site

/// Water depths for the footprints: one number, or by tank id (4 m for a tank not listed).
#[derive(Debug, Clone, PartialEq)]
pub enum Depths {
    All(f64),
    ByTank(Vec<(String, f64)>),
}
/// One row of `siteLinks`.
#[derive(Debug, Clone, PartialEq)]
pub struct SiteLink {
    pub id: String,
    pub volume: f64,
    pub depth: f64,
    pub area: f64,
    pub side: f64,
    pub aerated: bool,
}
/// The note on every `siteLinks` row.
pub const SITE_NOTE: &str = "Square footprint as a placeholder; the shape is the designer's.";
/// `siteLinks(plant, depths)`: plan footprints for the site (CivilCraft): each tank as an area from volume and water depth.
pub fn site_links(plant: &Plant, depths: &Depths) -> Vec<SiteLink> {
    plant
        .tanks
        .iter()
        .map(|t| {
            let d = match depths {
                Depths::All(d) => *d,
                Depths::ByTank(m) => m.iter().find(|(k, _)| *k == t.id).map_or(4.0, |(_, v)| *v),
            };
            let area = t.v / d;
            SiteLink { id: t.id.clone(), volume: t.v, depth: d, area, side: area.sqrt(), aerated: t.aerated }
        })
        .collect()
}
/// One basin of [`basin_plan`].
#[derive(Debug, Clone, PartialEq)]
pub struct Basin {
    pub link: SiteLink,
    pub polygon: [[f64; 2]; 4],
}
/// What `basinPlan` returns.
#[derive(Debug, Clone, PartialEq)]
pub struct BasinPlan {
    pub basins: Vec<Basin>,
    pub geojson: Value,
    pub dxf: String,
    pub problems: Vec<Value>,
}
fn f6(v: f64) -> f64 {
    round_fixed(v, 6)
}
fn jn(x: f64) -> Value {
    if x.is_finite() { serde_json::Number::from_f64(x).map_or(Value::Null, Value::Number) } else { Value::Null }
}
/// `basinPlan(plant, {depths = 4, gap = 5, origin = [0, 0]})`: the basins on a site plan, laid out west to east in one row.
/// A tank with no positive volume or depth is left out and said so.
pub fn basin_plan(plant: &Plant, depths: &Depths, gap: f64, origin: Option<[f64; 2]>) -> BasinPlan {
    let g = if gap.is_finite() && gap >= 0.0 { gap } else { 5.0 };
    let [x0, y0] = match origin {
        Some(o) if o[0].is_finite() && o[1].is_finite() => o,
        _ => [0.0, 0.0],
    };
    let mut problems = Vec::new();
    let mut basins: Vec<Basin> = Vec::new();
    let mut x = x0;
    for l in site_links(plant, depths) {
        if !(l.volume > 0.0 && l.depth > 0.0 && l.area.is_finite()) {
            problems.push(problem(
                "site.basin",
                "warning",
                &msg("ccproc.water.tank_has_no_positive_volume", &[("id", l.id.clone())]),
                &[("tank", l.id.clone())],
            ));
            continue;
        }
        let s = l.side;
        let polygon = [[x, y0], [x + s, y0], [x + s, y0 + s], [x, y0 + s]].map(|[a, b]| [f6(a), f6(b)]);
        x += s + g;
        basins.push(Basin { link: l, polygon });
    }
    let features: Vec<Value> = basins
        .iter()
        .map(|b| {
            let mut ring: Vec<Value> = b.polygon.iter().map(|p| json!([jn(p[0]), jn(p[1])])).collect();
            ring.push(json!([jn(b.polygon[0][0]), jn(b.polygon[0][1])]));
            let mut props = Map::new();
            props.insert("id".into(), Value::String(b.link.id.clone()));
            props.insert("kind".into(), Value::String("basin".into()));
            props.insert("aerated".into(), Value::Bool(b.link.aerated));
            props.insert("volume_m3".into(), jn(f6(b.link.volume)));
            props.insert("depth_m".into(), jn(f6(b.link.depth)));
            props.insert("area_m2".into(), jn(f6(b.link.area)));
            props.insert("review".into(), Value::String("not confirmed".into()));
            json!({"type": "Feature", "properties": Value::Object(props), "geometry": {"type": "Polygon", "coordinates": [Value::Array(ring)]}})
        })
        .collect();
    let geojson = json!({"type": "FeatureCollection", "name": msg("ccproc.water.treatment_basins", &[]), "features": features});
    let mut dx: Vec<String> = ["0", "SECTION", "2", "ENTITIES"].iter().map(|s| s.to_string()).collect();
    for b in &basins {
        let layer = if b.link.aerated { "WATER-AERATED" } else { "WATER-BASIN" };
        for s in ["0", "POLYLINE", "8", layer, "66", "1", "70", "1"] {
            dx.push(s.to_string());
        }
        for p in &b.polygon {
            for s in ["0", "VERTEX", "8", layer, "10", &num_to_string(p[0]), "20", &num_to_string(p[1]), "30", "0"] {
                dx.push(s.to_string());
            }
        }
        for s in ["0", "SEQEND", "8", layer] {
            dx.push(s.to_string());
        }
    }
    for s in ["0", "ENDSEC", "0", "EOF"] {
        dx.push(s.to_string());
    }
    BasinPlan { basins, geojson, dxf: dx.join("\n") + "\n", problems }
}
