//! powerline/units.js + powerline/sag.js (0.17.0): sag and tension of an overhead conductor, SI throughout (m, N, kg,
//! Pa, degrees C). A design aid: the method is the usual one (catenary per span, change of state on the ruling span);
//! the load cases and limits are the user's. No DOM.
//!
//! units.js: [`G`], [`N_PER_DAN`], [`N_PER_LBF`], [`FT`], [`unit_m`], [`force_unit`], [`to_force`], [`from_force`],
//! [`fin`], [`round`]. sag.js: [`conductor_load`], [`ruling_span`], [`change_of_state`], [`catenary`], [`h_for_t`],
//! [`solve_section`], [`stringing_table`], [`unbalanced_ice`] and the two helpers [`ea`] and `alpha`.

use serde_json::Value;

use crate::js::{self, hypot, max, min, pow};

pub const G: f64 = 9.80665;
pub const N_PER_DAN: f64 = 10.0;
pub const N_PER_LBF: f64 = 4.4482216152605;
pub const FT: f64 = 0.3048;

/// `unitM(units)` (powerline/units.js): metres per project unit (note: the foot here is the international one).
pub fn unit_m(units: &str) -> f64 {
    if units == "m" { 1.0 } else { FT }
}
/// `forceUnit(units)`: `daN` (metric projects) or `lbf`.
pub fn force_unit(units: &str) -> &'static str {
    if units == "m" { "daN" } else { "lbf" }
}
/// `toForce(N, units)`: newtons in the project's force unit.
pub fn to_force(n: f64, units: &str) -> f64 {
    n / if units == "m" { N_PER_DAN } else { N_PER_LBF }
}
/// `fromForce(v, units)`: the project's force unit in newtons.
pub fn from_force(v: f64, units: &str) -> f64 {
    v * if units == "m" { N_PER_DAN } else { N_PER_LBF }
}
/// `fin(v)` over a JSON value: a finite number.
pub fn fin(v: Option<&Value>) -> Option<f64> {
    js::fin(v)
}
/// `round(v, d)` (units.js): `Math.round(v * 10^d) / 10^d`.
pub fn round(v: f64, d: i32) -> f64 {
    let p = pow(10.0, f64::from(d));
    js::round(v * p) / p
}

fn sq(x: f64) -> f64 {
    x * x
}

/// A library conductor: the fields sag.js reads (a missing one is 0, as `x || 0`).
#[derive(Clone, Debug, Default)]
pub struct Conductor {
    pub diameter_mm: f64,
    pub mass_kg_m: f64,
    pub area_mm2: f64,
    pub e_gpa: f64,
    pub alpha_e6: f64,
    pub rts_n: f64,
}
impl Conductor {
    /// Reads the fields from a JSON object (a missing, non-numeric or NaN field = 0).
    pub fn from_json(v: &Value) -> Conductor {
        let g = |k: &str| match v.get(k) {
            Some(Value::Number(n)) => n.as_f64().filter(|x| !x.is_nan()).unwrap_or(0.0),
            _ => 0.0,
        };
        Conductor {
            diameter_mm: g("diameter_mm"),
            mass_kg_m: g("mass_kg_m"),
            area_mm2: g("area_mm2"),
            e_gpa: g("e_GPa"),
            alpha_e6: g("alpha_e6"),
            rts_n: g("rts_N"),
        }
    }
}

/// A load case: `{ id, temp, wind_Pa, ice_mm, iceDensity, windIce }`.
#[derive(Clone, Debug, Default)]
pub struct LoadCase {
    pub id: String,
    pub temp: f64,
    pub wind_pa: f64,
    pub ice_mm: f64,
    pub ice_density: Option<f64>,
    /// `windIce === false` turns wind on the iced diameter off
    pub wind_ice: Option<bool>,
}
impl LoadCase {
    pub fn from_json(v: &Value) -> LoadCase {
        let g = |k: &str| match v.get(k) {
            Some(Value::Number(n)) => n.as_f64().filter(|x| !x.is_nan()).unwrap_or(0.0),
            _ => 0.0,
        };
        LoadCase {
            id: js::string_or_empty(v.get("id")),
            temp: g("temp"),
            wind_pa: g("wind_Pa"),
            ice_mm: g("ice_mm"),
            ice_density: v.get("iceDensity").and_then(Value::as_f64),
            wind_ice: v.get("windIce").and_then(Value::as_bool),
        }
    }
}

/// The load per metre: vertical (weight and ice), horizontal (wind), resultant, the ice's weight, the diameter wind acts on.
#[derive(Clone, Copy, Debug)]
pub struct Load {
    pub wv: f64,
    pub wh: f64,
    pub w: f64,
    pub ice_n: f64,
    pub d_wind: f64,
}
/// `conductorLoad(c, lc)`; `lc` None = `undefined` (still air, no ice).
pub fn conductor_load(c: &Conductor, lc: Option<&LoadCase>) -> Load {
    let d = c.diameter_mm / 1000.0;
    let t = max(0.0, lc.map_or(0.0, |l| l.ice_mm) / 1000.0);
    let rho_i = match lc.and_then(|l| l.ice_density) {
        Some(r) if r > 0.0 => r,
        _ => 900.0,
    };
    let ice_area = std::f64::consts::PI * (sq(d / 2.0 + t) - sq(d / 2.0));
    let ice_n = ice_area * rho_i * G;
    let wv = c.mass_kg_m * G + ice_n;
    let d_wind = d + if lc.and_then(|l| l.wind_ice) == Some(false) { 0.0 } else { 2.0 * t };
    let wh = max(0.0, lc.map_or(0.0, |l| l.wind_pa)) * d_wind;
    Load { wv, wh, w: hypot(wv, wh), ice_n, d_wind }
}

/// A span: horizontal length and the height of the right end above the left.
#[derive(Clone, Copy, Debug, Default)]
pub struct Span {
    pub l: f64,
    pub dz: f64,
}

/// `rulingSpan(spans)`: the root of the sum of cubes over the sum of lengths.
pub fn ruling_span(spans: &[Span]) -> f64 {
    let (mut s3, mut s1) = (0.0, 0.0);
    for s in spans {
        let l = s.l.abs();
        s3 += l * l * l;
        s1 += l;
    }
    if s1 > 0.0 { (s3 / s1).sqrt() } else { 0.0 }
}

/// `EA(c)`: axial stiffness in newtons.
pub fn ea(c: &Conductor) -> f64 {
    c.e_gpa * 1e9 * c.area_mm2 * 1e-6
}
fn alpha(c: &Conductor) -> f64 {
    c.alpha_e6 * 1e-6
}

/// A state of the conductor: horizontal tension, load per metre, temperature.
#[derive(Clone, Copy, Debug)]
pub struct State {
    pub h: f64,
    pub w: f64,
    pub temp: f64,
}

/// `changeOfState(c, L, from, to)`: the horizontal tension H in state `to` = `(w, temp)` from state `from`, on the
/// ruling span `l` (NaN when the conductor, the tension or the span is not positive).
pub fn change_of_state(c: &Conductor, l: f64, from: &State, to_w: f64, to_temp: f64) -> f64 {
    let (e_a, al) = (ea(c), alpha(c));
    if !(e_a > 0.0) || !(from.h > 0.0) || !(l > 0.0) {
        return f64::NAN;
    }
    let k = e_a * (sq(from.w * l) / (24.0 * sq(from.h)) + al * (to_temp - from.temp)) - from.h;
    let m = e_a * sq(to_w * l) / 24.0;
    let f = |h: f64| h * h * h + k * h * h - m;
    let mut h = max(from.h, 1.0);
    for _ in 0..100 {
        let fx = f(h);
        let d = 3.0 * h * h + 2.0 * k * h;
        if !(d > 0.0) {
            h *= 2.0;
            continue;
        }
        let n = h - fx / d;
        if !(n > 0.0) {
            h /= 2.0;
            continue;
        }
        if (n - h).abs() < 1e-9 * max(1.0, h) {
            return n;
        }
        h = n;
    }
    // bisection fallback
    let (mut lo, mut hi) = (1e-6, max(1.0, from.h));
    let mut guard = 0;
    while f(hi) < 0.0 {
        hi *= 2.0;
        guard += 1;
        if guard > 2000 {
            break;
        }
    }
    for _ in 0..200 {
        let mid = (lo + hi) / 2.0;
        if f(mid) > 0.0 {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    (lo + hi) / 2.0
}

/// A span's catenary.
#[derive(Clone, Copy, Debug)]
pub struct Catenary {
    pub l: f64,
    pub dz: f64,
    pub a: f64,
    pub x0: f64,
    pub y0: f64,
    pub x_low: f64,
    pub sag: f64,
    pub length: f64,
    pub t_left: f64,
    pub t_right: f64,
}
impl Catenary {
    /// `yAt(x)`: height above the left attachment at `x` from the left end.
    pub fn y_at(&self, x: f64) -> f64 {
        self.y0 + self.a * (((x - self.x0) / self.a).cosh() - 1.0)
    }
    pub fn to_json(&self) -> Value {
        crate::jo! { "L" => self.l, "dz" => self.dz, "a" => self.a, "x0" => self.x0, "y0" => self.y0, "xLow" => self.x_low, "sag" => self.sag,
        "length" => self.length, "Tleft" => self.t_left, "Tright" => self.t_right }
    }
}
/// `catenary(span, H, w)`: y measured up from the left attachment; sag = the largest vertical distance from the chord.
pub fn catenary(span: &Span, h: f64, w: f64) -> Catenary {
    let (l, dz) = (span.l.abs(), if span.dz.is_nan() { 0.0 } else { span.dz });
    let a = h / w;
    let x0 = l / 2.0 - a * (dz / (2.0 * a * (l / (2.0 * a)).sinh())).asinh();
    let y0 = -a * ((x0 / a).cosh() - 1.0);
    let y_at = |x: f64| y0 + a * (((x - x0) / a).cosh() - 1.0);
    let xs = x0 + a * (dz / l).asinh();
    let xm = min(l, max(0.0, xs));
    let sag = (dz * xm / l) - y_at(xm);
    let length = a * (((l - x0) / a).sinh() + (x0 / a).sinh());
    let t_left = h * (x0 / a).cosh();
    let t_right = h * ((l - x0) / a).cosh();
    Catenary { l, dz, a, x0, y0, x_low: x0, sag, length, t_left, t_right }
}

/// `hForT(T, w, Lr)`: the horizontal tension that gives the largest support tension `t` in the ruling span (level).
pub fn h_for_t(t: f64, w: f64, lr: f64) -> f64 {
    if !(t > 0.0) {
        return f64::NAN;
    }
    let (mut lo, mut hi) = (1e-6, t);
    for _ in 0..200 {
        let m = (lo + hi) / 2.0;
        if m * (lr / (2.0 * (m / w))).cosh() > t {
            hi = m;
        } else {
            lo = m;
        }
    }
    lo
}

/// A limit: `kind` 'H' (horizontal tension) or 'T' (largest support tension); `fixed`, `n` or `pct` of the strength.
#[derive(Clone, Debug, Default)]
pub struct Limit {
    pub case_id: String,
    pub kind: Option<String>,
    pub pct: Option<f64>,
    pub n: Option<f64>,
    pub fixed: Option<f64>,
}
impl Limit {
    pub fn from_json(v: &Value) -> Limit {
        let o = |k: &str| v.get(k).and_then(Value::as_f64);
        Limit {
            case_id: js::string_or_empty(v.get("caseId")),
            kind: v.get("kind").and_then(Value::as_str).map(str::to_string),
            pct: o("pct"),
            n: o("N"),
            fixed: o("fixed"),
        }
    }
    fn is_fixed(&self) -> bool {
        self.fixed.is_some_and(|f| f > 0.0)
    }
    fn is_t(&self) -> bool {
        self.kind.as_deref() == Some("T")
    }
    /// `lim.N > 0 ? lim.N : lim.pct / 100 * rts` (0 when the limit has no pct)
    fn force(&self, rts: f64) -> f64 {
        match self.n {
            Some(n) if n > 0.0 => n,
            _ => self.pct.map_or(f64::NAN, |p| p / 100.0 * rts),
        }
    }
}

/// One load case solved.
#[derive(Clone, Debug)]
pub struct CaseResult {
    pub id: String,
    pub h: f64,
    pub w: f64,
    pub wv: f64,
    pub wh: f64,
    pub ice_n: f64,
    pub spans: Vec<Catenary>,
    pub t_max: f64,
    pub pct_rts: Option<f64>,
}
/// A limit checked.
#[derive(Clone, Debug)]
pub struct Check {
    pub case_id: String,
    pub kind: String,
    pub limit: f64,
    pub value: f64,
    pub ok: bool,
}
/// The result of [`solve_section`].
#[derive(Clone, Debug)]
pub struct Section {
    pub ok: bool,
    pub lr: Option<f64>,
    pub governing: Option<String>,
    /// `{ caseId, H, w, temp }`
    pub reference: Option<(String, f64, f64, f64)>,
    pub cases: Vec<CaseResult>,
    pub checks: Vec<Check>,
    pub notes: Vec<Value>,
}
impl Section {
    pub fn case(&self, id: &str) -> Option<&CaseResult> {
        self.cases.iter().find(|c| c.id == id)
    }
    pub fn to_json(&self) -> Value {
        let mut cases = serde_json::Map::new();
        for c in &self.cases {
            cases.insert(
                c.id.clone(),
                crate::jo! { "H" => c.h, "w" => c.w, "wv" => c.wv, "wh" => c.wh, "iceN" => c.ice_n, "spans" => Value::Array(c.spans.iter().map(Catenary::to_json).collect()),
                    "Tmax" => c.t_max, "pctRts" => c.pct_rts },
            );
        }
        let mut o = crate::js::Obj::new().set("ok", self.ok);
        o = o.opt("Lr", self.lr).opt("governing", self.governing.clone());
        if let Some(r) = &self.reference {
            o = o.set("ref", crate::jo! { "caseId" => r.0, "H" => r.1, "w" => r.2, "temp" => r.3 });
        }
        o = o.set("cases", Value::Object(cases));
        if self.ok {
            o = o.set(
                "checks",
                Value::Array(self.checks.iter().map(|c| crate::jo! { "caseId" => c.case_id, "kind" => c.kind, "limit" => c.limit, "value" => c.value, "ok" => c.ok }).collect()),
            );
        }
        o.set("notes", Value::Array(self.notes.clone())).done()
    }
}

struct Cand {
    lim: Limit,
    lc: usize,
    hfirst: f64,
}

/// `solveSection(c, spans, cases, limits)`: the sag state of a section. The reference is the most restrictive limit:
/// every limit is turned into H in the first case, the smallest wins; a T limit is then tightened until the real
/// spans hold it.
pub fn solve_section(c: &Conductor, spans: &[Span], cases: &[LoadCase], limits: &[Limit]) -> Section {
    let mut notes: Vec<Value> = Vec::new();
    let ok = !spans.is_empty() && spans.iter().all(|s| s.l > 0.0) && !cases.is_empty() && ea(c) > 0.0 && c.mass_kg_m > 0.0;
    if !ok {
        return Section {
            ok: false,
            lr: None,
            governing: None,
            reference: None,
            cases: vec![],
            checks: vec![],
            notes: vec![crate::jo! { "why" => "input" }],
        };
    }
    let lr = ruling_span(spans);
    let loads: Vec<Load> = cases.iter().map(|lc| conductor_load(c, Some(lc))).collect();
    let idx_of = |id: &str| cases.iter().position(|x| x.id == id);
    let first = 0usize;
    let to_first =
        |h: f64, lc: usize| change_of_state(c, lr, &State { h, w: loads[lc].w, temp: cases[lc].temp }, loads[first].w, cases[first].temp);
    let mut cands: Vec<Cand> = Vec::new();
    for lim in limits {
        let Some(lc) = idx_of(&lim.case_id) else {
            notes.push(crate::jo! { "why" => "case", "caseId" => lim.case_id });
            continue;
        };
        let w = loads[lc].w;
        let h = if lim.is_fixed() {
            lim.fixed.unwrap_or(f64::NAN)
        } else {
            let nn = match lim.n {
                Some(n) if n > 0.0 => n,
                _ => match lim.pct {
                    Some(p) if p > 0.0 => p / 100.0 * c.rts_n,
                    _ => 0.0,
                },
            };
            if !(nn > 0.0) {
                notes.push(crate::jo! { "why" => "limit", "caseId" => cases[lc].id });
                continue;
            }
            if lim.is_t() { h_for_t(nn, w, lr) } else { nn }
        };
        cands.push(Cand { lim: lim.clone(), lc, hfirst: to_first(h, lc) });
    }
    if cands.is_empty() {
        notes.push(crate::jo! { "why" => "nolimit" });
        return Section { ok: false, lr: Some(lr), governing: None, reference: None, cases: vec![], checks: vec![], notes };
    }
    let fixed = cands.iter().position(|x| x.lim.is_fixed());
    let mut gov = match fixed {
        Some(i) => i,
        None => {
            let mut m = 0;
            for (i, x) in cands.iter().enumerate().skip(1) {
                if x.hfirst < cands[m].hfirst {
                    m = i;
                }
            }
            m
        }
    };
    let build = |hfirst: f64| -> Vec<CaseResult> {
        let mut out = Vec::new();
        for (i, lc) in cases.iter().enumerate() {
            let l0 = loads[i];
            let h = if i == first {
                hfirst
            } else {
                change_of_state(c, lr, &State { h: hfirst, w: loads[first].w, temp: cases[first].temp }, l0.w, lc.temp)
            };
            let sp: Vec<Catenary> = spans.iter().map(|s| catenary(s, h, l0.w)).collect();
            let mut t_max = f64::NEG_INFINITY;
            for x in &sp {
                t_max = max(t_max, max(x.t_left, x.t_right));
            }
            out.push(CaseResult {
                id: lc.id.clone(),
                h,
                w: l0.w,
                wv: l0.wv,
                wh: l0.wh,
                ice_n: l0.ice_n,
                spans: sp,
                t_max,
                pct_rts: if c.rts_n > 0.0 { Some((100.0 * t_max) / c.rts_n) } else { None },
            });
        }
        out
    };
    let mut res = build(cands[gov].hfirst);
    // a T limit is about the worst support of the real spans: scale down until every T limit holds (a few passes)
    if fixed.is_none() {
        for _ in 0..20 {
            let mut worst = 1.0;
            for (i, x) in cands.iter().enumerate() {
                if !x.lim.is_t() {
                    continue;
                }
                let nn = match x.lim.n {
                    Some(n) if n > 0.0 => n,
                    _ => x.lim.pct.map_or(f64::NAN, |p| p / 100.0 * c.rts_n),
                };
                let r = res[x.lc].t_max / nn;
                if r > worst + 1e-9 {
                    worst = r;
                    gov = i;
                }
            }
            if worst <= 1.0 + 1e-9 {
                break;
            }
            res = build(res[first].h / worst);
        }
    }
    let mut checks = Vec::new();
    for x in &cands {
        let r = &res[x.lc];
        let n = if x.lim.is_fixed() { x.lim.fixed.unwrap_or(f64::NAN) } else { x.lim.force(c.rts_n) };
        let v = if x.lim.is_t() { r.t_max } else { r.h };
        checks.push(Check {
            case_id: cases[x.lc].id.clone(),
            kind: x.lim.kind.clone().filter(|k| !k.is_empty()).unwrap_or_else(|| "H".into()),
            limit: n,
            value: v,
            ok: x.lim.is_fixed() || v <= n * (1.0 + 1e-6),
        });
    }
    let reference = Some((cases[first].id.clone(), res[first].h, loads[first].w, cases[first].temp));
    Section { ok: true, lr: Some(lr), governing: Some(cases[cands[gov].lc].id.clone()), reference, cases: res, checks, notes }
}

/// A stringing table row: temperature, tension, largest support tension, conductor length and each span.
#[derive(Clone, Debug)]
pub struct StringRow {
    pub temp: f64,
    pub h: f64,
    pub t_max: f64,
    pub length: f64,
    /// (L, dz, sag, length, Tleft, Tright)
    pub spans: Vec<(f64, f64, f64, f64, f64, f64)>,
}
impl StringRow {
    pub fn to_json(&self) -> Value {
        crate::jo! { "temp" => self.temp, "H" => self.h, "Tmax" => self.t_max, "length" => self.length,
        "spans" => Value::Array(self.spans.iter().map(|s| crate::jo! { "L" => s.0, "dz" => s.1, "sag" => s.2, "length" => s.3, "Tleft" => s.4, "Tright" => s.5 }).collect()) }
    }
}
/// `stringingTable(c, spans, ref, temps)`: still air, no ice, from the reference state.
pub fn stringing_table(c: &Conductor, spans: &[Span], reference: &State, temps: &[f64]) -> Vec<StringRow> {
    let lr = ruling_span(spans);
    let w = conductor_load(c, None).w;
    temps
        .iter()
        .map(|&temp| {
            let h = change_of_state(c, lr, reference, w, temp);
            let sp: Vec<Catenary> = spans.iter().map(|s| catenary(s, h, w)).collect();
            let mut t_max = f64::NEG_INFINITY;
            let mut length = 0.0;
            for x in &sp {
                t_max = max(t_max, max(x.t_left, x.t_right));
                length += x.length;
            }
            StringRow { temp, h, t_max, length, spans: sp.iter().map(|x| (x.l, x.dz, x.sag, x.length, x.t_left, x.t_right)).collect() }
        })
        .collect()
}

/// `unbalancedIce(c, spans, ref, iceCase, bareCase)`: `(support index, dT)` at each support between spans when one
/// side is iced and the other bare (each span on its own, conservative).
pub fn unbalanced_ice(
    c: &Conductor,
    spans: &[Span],
    reference: &State,
    ice_case: &LoadCase,
    bare_case: Option<&LoadCase>,
) -> Vec<(usize, f64)> {
    let wi = conductor_load(c, Some(ice_case)).w;
    let default_bare = LoadCase { temp: ice_case.temp, ..LoadCase::default() };
    let bare = bare_case.unwrap_or(&default_bare);
    let wb = conductor_load(c, Some(bare)).w;
    let bare_temp = bare_case.unwrap_or(ice_case).temp;
    let per: Vec<(f64, f64)> = spans
        .iter()
        .map(|s| (change_of_state(c, s.l.abs(), reference, wi, ice_case.temp), change_of_state(c, s.l.abs(), reference, wb, bare_temp)))
        .collect();
    let mut out = Vec::new();
    for i in 1..spans.len() {
        let (a, b) = (per[i - 1], per[i]);
        out.push((i, max((a.0 - b.1).abs(), (b.0 - a.1).abs())));
    }
    out
}
