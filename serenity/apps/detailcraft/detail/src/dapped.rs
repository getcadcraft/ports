//! dapped.js — the dapped (notched) end of a precast concrete beam: the nib, the hanger steel and the re-entrant corner, checked
//! from ACI 318-19 formulas (MW.1413). An aid for an engineer to check, not a design.
//!
//!   `clean_dapped(c)` → end | None              a saved end with every number clamped
//!   `clean_dapped_list(list)` → [end]           [] when there is none, so a model without dapped ends saves as before
//!   `dapped_defaults(units)` → end              the starting figures, `us` or `si`
//!   `check_dapped(c)` → { checks: [6], limits: [check], figures }
//!   `dapped_drawing(c, result, words)` → { w, h, paths, texts, circles }   the end to scale (mm, y down)
//!
//! Stored figures are SI: mm, kN, MPa, mm². `units` (`us` | `si`) only says what is shown and typed. The arithmetic is done
//! once, in lb, in and psi (the units the formulas are published in here), from exact conversions, so a ratio is the same
//! whichever units are shown.
//!
//! φ = 0.75 for the nib, hanger and shear lines (Table 21.2.1, as for corbels); 0.65 for bearing. fy is taken as at most 420 MPa
//! (the 60 ksi grade) for shear friction, the hanger steel and the nib ties (Table 20.2.2.4a).

use crate::js::{atan2, cos, max, min, num_to_string, round, sin, slice16, to_number, trim};
use crate::rebar::{Bar, bar};
use serde_json::{Map, Value};

pub const PHI: f64 = 0.75;
pub const PHI_BEARING: f64 = 0.65;
pub const MM_IN: f64 = 25.4;
pub const KN_KIP: f64 = 4.448_221_615_260_5;
pub const MPA_PSI: f64 = 0.006_894_757_293_2;
pub const MM2_IN2: f64 = 645.16;
/// "60 ksi" and "420 MPa" are the same grade of bar: the limit on fy sits at 420 MPa, so neither is cut short (psi).
pub const GRADE60: f64 = 420.0 / MPA_PSI;

/// A dapped end (`cleanDapped`'s result; every length in mm, force in kN, stress in MPa).
#[derive(Clone, Debug, PartialEq)]
pub struct Dapped {
    pub id: String,
    pub name: String,
    pub units: String,
    pub bw: f64,
    pub h: f64,
    pub dn: f64,
    pub ln: f64,
    pub bl: f64,
    pub xb: f64,
    pub a: f64,
    pub ext: f64,
    pub cover: f64,
    pub vu: f64,
    pub nu: f64,
    pub fc: f64,
    pub fy: f64,
    pub lambda: f64,
    pub nib_n: f64,
    pub han_n: f64,
    pub han_legs: f64,
    pub th_n: f64,
    pub tv_n: f64,
    pub nib_bar: String,
    pub han_bar: String,
    pub th_bar: String,
    pub tv_bar: String,
    pub host: Option<(String, String)>,
}

const LENGTHS: [&str; 9] = ["bw", "h", "dn", "ln", "bl", "xb", "a", "ext", "cover"];
const DEF_US_IN: [f64; 9] = [16.0, 28.0, 16.0, 8.0, 4.0, 4.0, 8.0, 54.0, 1.5];

/// `dappedDefaults(units)`: `us` gives the US figures, anything else the SI ones.
pub fn dapped_defaults(units: Option<&str>) -> Dapped {
    let us = units == Some("us");
    let mut d = Dapped {
        id: String::new(),
        name: String::new(),
        units: if us { "us" } else { "si" }.into(),
        bw: 400.0,
        h: 700.0,
        dn: 400.0,
        ln: 200.0,
        bl: 100.0,
        xb: 100.0,
        a: 200.0,
        ext: 1350.0,
        cover: 40.0,
        vu: 450.0,
        nu: 90.0,
        fc: 35.0,
        fy: 420.0,
        lambda: 1.0,
        nib_n: 5.0,
        han_n: 6.0,
        han_legs: 2.0,
        th_n: 3.0,
        tv_n: 3.0,
        nib_bar: "#6".into(),
        han_bar: "#4".into(),
        th_bar: "#4".into(),
        tv_bar: "#4".into(),
        host: None,
    };
    if us {
        for (k, v) in LENGTHS.iter().zip(DEF_US_IN) {
            d.set(k, v * MM_IN);
        }
        d.vu = 100.0 * KN_KIP;
        d.nu = 20.0 * KN_KIP;
        d.fc = 5000.0 * MPA_PSI;
        d.fy = 60000.0 * MPA_PSI;
    }
    d
}

impl Dapped {
    fn set(&mut self, k: &str, v: f64) {
        match k {
            "bw" => self.bw = v,
            "h" => self.h = v,
            "dn" => self.dn = v,
            "ln" => self.ln = v,
            "bl" => self.bl = v,
            "xb" => self.xb = v,
            "a" => self.a = v,
            "ext" => self.ext = v,
            "cover" => self.cover = v,
            "Vu" => self.vu = v,
            "Nu" => self.nu = v,
            "fc" => self.fc = v,
            "fy" => self.fy = v,
            "lambda" => self.lambda = v,
            "nibN" => self.nib_n = v,
            "hanN" => self.han_n = v,
            "hanLegs" => self.han_legs = v,
            "thN" => self.th_n = v,
            "tvN" => self.tv_n = v,
            _ => {}
        }
    }
    fn get(&self, k: &str) -> f64 {
        match k {
            "bw" => self.bw,
            "h" => self.h,
            "dn" => self.dn,
            "ln" => self.ln,
            "bl" => self.bl,
            "xb" => self.xb,
            "a" => self.a,
            "ext" => self.ext,
            "cover" => self.cover,
            "Vu" => self.vu,
            "Nu" => self.nu,
            "fc" => self.fc,
            "fy" => self.fy,
            "lambda" => self.lambda,
            "nibN" => self.nib_n,
            "hanN" => self.han_n,
            "hanLegs" => self.han_legs,
            "thN" => self.th_n,
            "tvN" => self.tv_n,
            _ => f64::NAN,
        }
    }
    /// The end as the JS object, in `cleanDapped`'s key order.
    pub fn to_value(&self) -> Value {
        let mut m = Map::new();
        m.insert("id".into(), Value::from(self.id.clone()));
        m.insert("name".into(), Value::from(self.name.clone()));
        m.insert("units".into(), Value::from(self.units.clone()));
        for (k, _) in RANGE {
            m.insert((*k).into(), serde_json::json!(self.get(k)));
        }
        m.insert("nibBar".into(), Value::from(self.nib_bar.clone()));
        m.insert("hanBar".into(), Value::from(self.han_bar.clone()));
        m.insert("thBar".into(), Value::from(self.th_bar.clone()));
        m.insert("tvBar".into(), Value::from(self.tv_bar.clone()));
        if let Some((el, end)) = &self.host {
            m.insert("host".into(), serde_json::json!({ "el": el, "end": end }));
        }
        Value::Object(m)
    }
}

/// `MARKS[units][kind]`.
pub fn mark(units: &str, kind: &str) -> &'static str {
    match (if units == "us" { "us" } else { "si" }, kind) {
        ("si", "length") => "mm",
        ("si", "force") => "kN",
        ("si", "stress") => "MPa",
        ("si", "area") => "mm²",
        ("us", "length") => "in",
        ("us", "force") => "kip",
        ("us", "stress") => "psi",
        ("us", "area") => "in²",
        _ => "",
    }
}
fn per(kind: &str) -> f64 {
    match kind {
        "length" => MM_IN,
        "force" => KN_KIP,
        "stress" => MPA_PSI,
        "area" => MM2_IN2,
        _ => f64::NAN,
    }
}
/// `toShown(v, kind, units)`: stored (SI) → shown.
pub fn to_shown(v: f64, kind: &str, units: &str) -> f64 {
    if units == "us" { v / per(kind) } else { v }
}
/// `fromShown(v, kind, units)`: shown → stored (SI).
pub fn from_shown(v: f64, kind: &str, units: &str) -> f64 {
    if units == "us" { v * per(kind) } else { v }
}
/// `num(v, kind, units)`: the figure as words show it: "152.4" mm, "6" in.
pub fn num(v: f64, kind: &str, units: &str) -> String {
    if !v.is_finite() {
        return "∞".into();
    }
    let x = to_shown(v, kind, units);
    let dec: i32 = if units == "us" {
        if kind == "stress" {
            0
        } else if kind == "length" {
            3
        } else {
            2
        }
    } else if kind == "area" {
        0
    } else {
        1
    };
    let p = 10f64.powi(dec);
    num_to_string(round(x * p) / p)
}
/// `shown(v, kind, units)`.
pub fn shown(v: f64, kind: &str, units: &str) -> String {
    format!("{} {}", num(v, kind, units), mark(units, kind))
}

fn fin(v: Option<&Value>, lo: f64, hi: f64, d: f64) -> f64 {
    let n = v.map_or(f64::NAN, to_number);
    if n.is_finite() && n >= lo && n <= hi { n } else { d }
}
fn id_of(v: Option<&Value>, d: &str) -> String {
    match v.and_then(Value::as_str) {
        Some(s) if (1..=40).contains(&s.chars().count()) && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') => {
            s.to_string()
        }
        _ => d.to_string(),
    }
}
/// `RANGE`: the clamped figures and their limits, in the JS key order.
pub const RANGE: &[(&str, [f64; 2])] = &[
    ("bw", [50.0, 3000.0]),
    ("h", [100.0, 4000.0]),
    ("dn", [75.0, 3000.0]),
    ("ln", [50.0, 2000.0]),
    ("bl", [10.0, 1000.0]),
    ("xb", [5.0, 2000.0]),
    ("a", [0.0, 3000.0]),
    ("ext", [0.0, 10000.0]),
    ("cover", [0.0, 150.0]),
    ("Vu", [0.0, 1e5]),
    ("Nu", [0.0, 1e5]),
    ("fc", [15.0, 100.0]),
    ("fy", [200.0, 700.0]),
    ("lambda", [0.5, 1.0]),
    ("nibN", [0.0, 40.0]),
    ("hanN", [0.0, 40.0]),
    ("hanLegs", [1.0, 8.0]),
    ("thN", [0.0, 40.0]),
    ("tvN", [0.0, 40.0]),
];
const COUNTS: [&str; 5] = ["nibN", "hanN", "hanLegs", "thN", "tvN"];

/// `cleanDapHost(h)`: `{ el, end }` or None.
pub fn clean_dap_host(h: &Value) -> Option<(String, String)> {
    let o = h.as_object()?;
    let el = o.get("el")?.as_str()?;
    let end = o.get("end")?.as_str()?;
    let ok = (1..=60).contains(&el.chars().count()) && el.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.' || c == '-');
    if ok && (end == "start" || end == "end") { Some((el.to_string(), end.to_string())) } else { None }
}
/// `cleanDapped(c)`: a saved end with every number clamped, or None for anything that is not an object.
pub fn clean_dapped(c: &Value) -> Option<Dapped> {
    let m = c.as_object()?;
    let units = if m.get("units").and_then(Value::as_str) == Some("us") { "us" } else { "si" };
    let dflt = dapped_defaults(Some(units));
    let mut o = dflt.clone();
    o.id = id_of(m.get("id"), "de1");
    o.name = match m.get("name").and_then(Value::as_str) {
        Some(s) => {
            let r: String = s.chars().map(|ch| if (ch as u32) < 0x20 { ' ' } else { ch }).collect();
            let t = slice16(&trim(&r), 60);
            if t.is_empty() { "Dapped end".to_string() } else { t }
        }
        None => "Dapped end".to_string(),
    };
    for (k, [lo, hi]) in RANGE {
        o.set(k, fin(m.get(*k), *lo, *hi, dflt.get(k)));
    }
    for k in COUNTS {
        o.set(k, round(o.get(k)));
    }
    let pick = |k: &str, d: &str| match m.get(k).and_then(Value::as_str) {
        Some(s) if bar(s).is_some() => s.to_string(),
        _ => d.to_string(),
    };
    o.nib_bar = pick("nibBar", &dflt.nib_bar);
    o.han_bar = pick("hanBar", &dflt.han_bar);
    o.th_bar = pick("thBar", &dflt.th_bar);
    o.tv_bar = pick("tvBar", &dflt.tv_bar);
    let host = m.get("host").and_then(clean_dap_host);
    if host.is_none() && o.dn >= o.h {
        o.dn = max(RANGE[2].1[0], o.h - 25.0); // a placed end is measured against its beam, not the typed depth
    }
    o.host = host; // MW.1506: placed on a beam end of the model
    Some(o)
}
/// `cleanDappedList(list)`: at most 50, ids made unique by adding `x`.
pub fn clean_dapped_list(list: &Value) -> Vec<Dapped> {
    let mut out: Vec<Dapped> = Vec::new();
    let Some(a) = list.as_array() else { return out };
    for c in a.iter().take(50) {
        let Some(mut k) = clean_dapped(c) else { continue };
        while out.iter().any(|o| o.id == k.id) {
            k.id.push('x');
        }
        out.push(k);
    }
    out
}

fn div(dem: f64, cap: f64) -> f64 {
    if cap > 0.0 {
        dem / cap
    } else if dem > 0.0 {
        f64::INFINITY
    } else {
        0.0
    }
}
fn status_of(ratio: f64) -> &'static str {
    if ratio <= 1.0 + 1e-9 { "ok" } else { "fail" }
}
fn pub_of(b: &Bar, prop: char) -> Result<[f64; 3], String> {
    b.pub_.ok_or_else(|| format!("Cannot read properties of undefined (reading '{prop}')"))
}
/// `straightLength(bar, fy, fc, lambda, psiT)`: a straight bar in tension, 25.4.2.3, clear cover and spacing at least db with
/// ties (in, psi). Errs, as the JS throws, for a bar with no published figures (a BS bar).
pub fn straight_length(b: &Bar, fy: f64, fc: f64, lambda: f64, psi_t: f64) -> Result<f64, String> {
    let db = pub_of(b, 'd')?[0];
    let psi_g = if fy <= GRADE60 + 1e-6 {
        1.0
    } else if fy <= 550.0 / MPA_PSI + 1e-6 {
        1.15
    } else {
        1.3
    };
    Ok(max(12.0, fy * psi_t * psi_g * db / ((if b.num <= 6.0 { 25.0 } else { 20.0 }) * lambda * min(fc.sqrt(), 100.0))))
}
/// `hookLength(bar, fy, fc, lambda)`: a hooked bar, 25.4.3.1, with no credit for confining steel or side cover (ψr 1.6, ψo 1.25)
/// (in, psi).
pub fn hook_length(b: &Bar, fy: f64, fc: f64, lambda: f64) -> Result<f64, String> {
    let db = pub_of(b, 'd')?[0];
    let psi_c = if fc < 6000.0 { fc / 15000.0 + 0.6 } else { 1.0 };
    Ok(max(max(8.0 * db, 6.0), fy * 1.6 * 1.25 * psi_c / (55.0 * lambda * min(fc.sqrt(), 100.0)) * db.powf(1.5)))
}

/// A quantity with its kind, as `q` holds them: `[value, kind]`.
pub type Q = (f64, &'static str);
/// One check line.
#[derive(Clone, Debug)]
pub struct Check {
    pub id: &'static str,
    pub clause: &'static str,
    pub demand: f64,
    pub capacity: f64,
    pub unit: &'static str,
    pub ratio: f64,
    pub status: &'static str,
    /// `vars.formula` (checks) or `vars.ad` (the span-depth limit)
    pub formula: Option<&'static str>,
    pub ad: Option<f64>,
    pub q: Vec<(&'static str, Q)>,
}
/// `figures`.
#[derive(Clone, Debug)]
pub struct Figures {
    pub d: f64,
    pub nu: f64,
    pub raised_nu: bool,
    pub as_: f64,
    pub af: f64,
    pub an: f64,
    pub avf: f64,
    pub ah: f64,
    pub ash: f64,
    pub ld_nib: f64,
    pub ld_han: f64,
    pub xh: f64,
}
#[derive(Clone, Debug)]
pub struct Checked {
    pub checks: Vec<Check>,
    pub limits: Vec<Check>,
    pub figures: Figures,
}

fn bar_of(name: &str) -> Option<&'static Bar> {
    bar(name).or_else(|| bar("#4"))
}

/// `checkDapped(c0)`.
pub fn check_dapped(c: &Dapped) -> Result<Checked, String> {
    let (nib, han, th, tv) = (bar_of(&c.nib_bar), bar_of(&c.han_bar), bar_of(&c.th_bar), bar_of(&c.tv_bar));
    let (Some(nib), Some(han), Some(th), Some(tv)) = (nib, han, th, tv) else { return Err("no bar".into()) };
    let nib_p = pub_of(nib, 'd')?; // the JS reads the nib bar's `pub.d` first, then each bar's `pub.a` in turn
    let (han_p, th_p, tv_p) = (pub_of(han, 'a')?, pub_of(th, 'a')?, pub_of(tv, 'a')?);
    // to lb, in, psi
    let l = |v: f64| v / MM_IN;
    let f = |v: f64| v / KN_KIP * 1000.0;
    let s = |v: f64| v / MPA_PSI;
    let (bw, h, dn, ln, bl, xb, a, ext, cover) = (l(c.bw), l(c.h), l(c.dn), l(c.ln), l(c.bl), l(c.xb), l(c.a), l(c.ext), l(c.cover));
    let (vu, fc, fy, lam) = (f(c.vu), s(c.fc), s(c.fy), c.lambda);
    let nu = max(f(c.nu), 0.2 * vu);
    let d = dn - cover - nib_p[0] / 2.0;
    let fyv = min(fy, GRADE60);
    let as_ = c.nib_n * nib_p[2];
    let ash = c.han_n * c.han_legs * han_p[2];
    let ah = c.th_n * 2.0 * th_p[2];
    let av = c.tv_n * 2.0 * tv_p[2];
    // flexure and axial tension in the nib
    let af = if d > 0.0 { vu * a / (PHI * fy * d) } else { f64::INFINITY };
    let an = nu / (PHI * fy);
    let as_flex = af + an;
    // shear friction, 22.9
    let mu = 1.4 * lam;
    let avf = vu / (PHI * fyv * mu);
    let an_f = nu / (PHI * fyv);
    let as_shear = 2.0 / 3.0 * avf + an_f;
    let ac = bw * max(d, 0.0);
    let vn_max = (if lam == 1.0 { min(min(0.2 * fc, 480.0 + 0.08 * fc), 1600.0) } else { min(0.2 * fc, 800.0) }) * ac;
    let ah_req = 0.5 * max(af, 2.0 / 3.0 * avf);
    // diagonal tension at the re-entrant corner
    let ash_req = vu / (PHI * fyv);
    // diagonal tension in the nib
    let vc = 2.0 * lam * min(fc.sqrt(), 100.0) * ac;
    let phi_vn = PHI * (av * fyv + ah * fyv + vc);
    let half = max(vu / PHI - vc, 0.0) / 2.0; // lb of steel each way, at least
    // bearing, 22.8
    let bn = PHI_BEARING * 0.85 * fc * bl * bw;
    // anchorage
    let psi_t = if h - d > 12.0 { 1.3 } else { 1.0 };
    let ld_nib = straight_length(nib, fy, fc, lam, psi_t)?;
    let avail_nib = max(ext - max(d, 0.0), 0.0);
    let xh = xb + a; // the hanger steel's centroid from the beam end
    let ld_han = hook_length(han, fyv, fc, lam)?;
    let avail_han = max((h - dn) + max(xh - ln, 0.0) - cover, 0.0);

    let qa = |v: f64| -> Q { (v * MM2_IN2, "area") };
    let qf = |v: f64| -> Q { (v / 1000.0 * KN_KIP, "force") };
    let ql = |v: f64| -> Q { (v * MM_IN, "length") };
    let mk = |id: &'static str,
              clause: &'static str,
              parts: &[[f64; 2]],
              unit: &'static str,
              formula: &'static str,
              q: Vec<(&'static str, Q)>| {
        // the part with the greatest ratio is the line's demand and capacity
        let mut best = parts[0];
        for p in parts {
            if div(p[0], p[1]) > div(best[0], best[1]) {
                best = *p;
            }
        }
        let ratio = div(best[0], best[1]);
        let k = if unit == "area" {
            MM2_IN2
        } else if unit == "force" {
            KN_KIP / 1000.0
        } else {
            MM_IN
        };
        Check {
            id,
            clause,
            demand: best[0] * k,
            capacity: best[1] * k,
            unit,
            ratio,
            status: status_of(ratio),
            formula: Some(formula),
            ad: None,
            q,
        }
    };
    let mut checks = vec![
        mk(
            "nib-steel",
            "ACI 318-19 16.5.4 (nib taken as a bracket)",
            &[[as_flex, as_]],
            "area",
            "As = Vu·a / (φ·fy·d) + Nu / (φ·fy)",
            vec![("req", qa(as_flex)), ("prov", qa(as_)), ("Af", qa(af)), ("An", qa(an)), ("Nu", qf(nu)), ("d", ql(d)), ("Vu", qf(vu))],
        ),
        mk(
            "direct-shear",
            "ACI 318-19 22.9",
            &[[as_shear, as_]],
            "area",
            "Avf = Vu / (φ·fy·μ); As ≥ 2/3·Avf + An; Ah ≥ 0.5·(As − An)",
            vec![
                ("Avf", qa(avf)),
                ("As", qa(as_shear)),
                ("prov", qa(as_)),
                ("Ah", qa(ah_req)),
                ("AhProv", qa(ah)),
                ("Vu", qf(vu)),
                ("lim", qf(PHI * vn_max)),
            ],
        ),
        mk(
            "hanger",
            "Precast practice: hanger steel carries Vu; φ Table 21.2.1",
            &[[ash_req, ash]],
            "area",
            "Ash = Vu / (φ·fy)",
            vec![("req", qa(ash_req)), ("prov", qa(ash)), ("Vu", qf(vu))],
        ),
        mk(
            "nib-diagonal",
            "Precast practice; φ ACI 318-19 Table 21.2.1",
            &[[vu, phi_vn], [half, av * fyv], [half, ah * fyv]],
            "force",
            "φVn = φ·(Av·fy + Ah·fy + 2λ·√fc′·b·d) in psi units; Av·fy and Ah·fy each ≥ (Vu/φ − 2λ·√fc′·b·d) / 2",
            vec![("Vu", qf(vu)), ("cap", qf(phi_vn)), ("half", qf(half)), ("Av", qf(av * fyv)), ("Ah", qf(ah * fyv)), ("Vc", qf(vc))],
        ),
        mk("bearing", "ACI 318-19 22.8", &[[vu, bn]], "force", "φBn = 0.65 · 0.85·fc′·A1", vec![("Vu", qf(vu)), ("cap", qf(bn))]),
        mk(
            "anchorage",
            "ACI 318-19 25.4.2 (straight), 25.4.3 (hooked)",
            &[[ld_nib, avail_nib], [ld_han, avail_han]],
            "length",
            "ld = fy·ψt·ψg·db / ((25 or 20)·λ·√fc′); ldh = fy·ψr·ψo·ψc·db^1.5 / (55·λ·√fc′)",
            vec![("ld", ql(ld_nib)), ("avail", ql(avail_nib)), ("ldh", ql(ld_han)), ("availh", ql(avail_han))],
        ),
    ];
    // the direct shear line compares unlike things (a force and two areas): its figures show in the words, not as one demand and capacity
    let r_force = div(vu, PHI * vn_max);
    let r_area = div(as_shear, as_);
    let ratio = max(max(r_force, r_area), div(ah_req, ah));
    let ds = &mut checks[1];
    ds.ratio = ratio;
    ds.status = status_of(ratio);
    if ratio == r_force {
        ds.unit = "force";
        ds.demand = vu / 1000.0 * KN_KIP;
        ds.capacity = PHI * vn_max / 1000.0 * KN_KIP;
    } else if ratio == r_area {
        ds.unit = "area";
        ds.demand = as_shear * MM2_IN2;
        ds.capacity = as_ * MM2_IN2;
    } else {
        ds.unit = "area";
        ds.demand = ah_req * MM2_IN2;
        ds.capacity = ah * MM2_IN2;
    }
    let ad = if d > 0.0 { a / d } else { f64::INFINITY };
    let mut limits = vec![
        Check {
            id: "nib-depth",
            clause: "Advice of the method, not a code limit",
            demand: c.h / 2.0,
            capacity: c.dn,
            unit: "length",
            ratio: div(h / 2.0, dn),
            status: if dn >= h / 2.0 - 1e-9 { "ok" } else { "warn" },
            formula: None,
            ad: None,
            q: vec![("dn", ql(dn)), ("half", ql(h / 2.0))],
        },
        Check {
            id: "span-depth",
            clause: "ACI 318-19 16.5.1",
            demand: ad,
            capacity: 1.0,
            unit: "",
            ratio: ad,
            status: if ad <= 1.0 + 1e-9 { "ok" } else { "fail" },
            formula: None,
            ad: Some(round(ad * 100.0) / 100.0),
            q: vec![("a", ql(a)), ("d", ql(d))],
        },
    ];
    if xh < ln + cover - 1e-9 {
        limits.push(Check {
            id: "hanger-place",
            clause: "ACI 318-19 16.5.1",
            demand: (ln + cover) * MM_IN,
            capacity: xh * MM_IN,
            unit: "length",
            ratio: div(ln + cover, xh),
            status: "fail",
            formula: None,
            ad: None,
            q: vec![("at", ql(xh)), ("least", ql(ln + cover))],
        });
    }
    let figures = Figures {
        d: d * MM_IN,
        nu: nu / 1000.0 * KN_KIP,
        raised_nu: f(c.nu) < 0.2 * vu - 1e-6,
        as_: as_ * MM2_IN2,
        af: af * MM2_IN2,
        an: an * MM2_IN2,
        avf: avf * MM2_IN2,
        ah: ah_req * MM2_IN2,
        ash: ash_req * MM2_IN2,
        ld_nib: ld_nib * MM_IN,
        ld_han: ld_han * MM_IN,
        xh: xh * MM_IN,
    };
    Ok(Checked { checks, limits, figures })
}

fn r1(v: f64) -> f64 {
    round(v * 10.0) / 10.0
}
/// `{ d, k }`.
#[derive(Clone, Debug)]
pub struct DPath {
    pub k: &'static str,
    pub d: String,
}
/// `{ x, y, s, a }`.
#[derive(Clone, Debug)]
pub struct DText {
    pub x: f64,
    pub y: f64,
    pub s: String,
    pub a: &'static str,
}
#[derive(Clone, Debug)]
pub struct Drawing {
    pub w: f64,
    pub h: f64,
    pub paths: Vec<DPath>,
    pub texts: Vec<DText>,
    pub circles: Vec<Value>,
}

/// `dappedDrawing(c0, result, words)`: the end of the beam to scale: x from the beam end into the beam, y down from the top; all in
/// mm. It draws what was typed; it does not design anything. `result` is `checkDapped`'s `figures` (None = not given); `words` are
/// the given labels for `hangers`, `hties`, `vties`, `wide` and `crack`.
pub fn dapped_drawing(c: &Dapped, figures: Option<&Figures>, words: &[(&str, &str)]) -> Drawing {
    let w = |k: &str, d: &'static str| -> String { words.iter().find(|(a, _)| *a == k).map_or(d.to_string(), |(_, b)| (*b).to_string()) };
    let (w_hangers, w_hties, w_vties, w_wide, w_crack) =
        (w("hangers", "hangers"), w("hties", "level ties"), w("vties", "upright ties"), w("wide", "wide"), w("crack", "likely cracks"));
    let db_nib = bar_of(&c.nib_bar).map_or(f64::NAN, |b| b.db);
    let d = figures.map_or(c.dn - c.cover - db_nib / 2.0, |f| f.d);
    let nu = figures.map_or(max(c.nu, 0.2 * c.vu), |f| f.nu);
    let u = c.units.as_str();
    let (ox, oy) = (260.0, 200.0);
    let mut ps: Vec<DPath> = Vec::new();
    let mut ts: Vec<DText> = Vec::new();
    let xh = c.xb + c.a;
    let end = max(max(c.ln + c.ext, c.ln + c.dn), xh + 150.0) + 120.0;
    // drawn spacing of the hanger stirrups: about their centroid, and never into the nib when the centroid allows it
    let room = max(xh - c.ln - c.cover, 0.0);
    let many = min(c.han_n, 20.0) - 1.0;
    let s = if many > 0.0 && room > 0.0 { min(max(c.cover * 1.2, 45.0), 2.0 * room / many) } else { max(c.cover * 1.2, 45.0) };
    let xx = |x: f64| ox + x;
    let yy = |y: f64| oy + y;
    let path = |ps: &mut Vec<DPath>, k: &'static str, pts: &[[f64; 2]]| {
        let d = pts
            .iter()
            .enumerate()
            .map(|(i, p)| format!("{}{} {}", if i > 0 { "L" } else { "M" }, num_to_string(r1(xx(p[0]))), num_to_string(r1(yy(p[1])))))
            .collect::<Vec<_>>()
            .join(" ");
        ps.push(DPath { k, d });
    };
    let text =
        |ts: &mut Vec<DText>, x: f64, y: f64, str_: String, a: &'static str| ts.push(DText { x: r1(xx(x)), y: r1(yy(y)), s: str_, a });
    path(&mut ps, "outline", &[[end, 0.0], [0.0, 0.0], [0.0, c.dn], [c.ln, c.dn], [c.ln, c.h], [end, c.h]]);
    path(
        &mut ps,
        "dim",
        &[
            [end, -30.0],
            [end, c.h / 2.0 - 30.0],
            [end - 30.0, c.h / 2.0],
            [end + 30.0, c.h / 2.0 + 30.0],
            [end, c.h / 2.0 + 60.0],
            [end, c.h + 30.0],
        ],
    ); // the beam goes on
    // bearing plate under the nib
    path(
        &mut ps,
        "plate",
        &[
            [c.xb - c.bl / 2.0, c.dn],
            [c.xb + c.bl / 2.0, c.dn],
            [c.xb + c.bl / 2.0, c.dn + 18.0],
            [c.xb - c.bl / 2.0, c.dn + 18.0],
            [c.xb - c.bl / 2.0, c.dn],
        ],
    );
    let arrow = |ps: &mut Vec<DPath>, x1: f64, y1: f64, x2: f64, y2: f64| {
        path(ps, "arrow", &[[x1, y1], [x2, y2]]);
        let an = atan2(y2 - y1, x2 - x1);
        let k = 18.0;
        path(ps, "arrow", &[[x2 - k * cos(an - 0.4), y2 - k * sin(an - 0.4)], [x2, y2], [x2 - k * cos(an + 0.4), y2 - k * sin(an + 0.4)]]);
    };
    arrow(&mut ps, c.xb, c.dn + 140.0, c.xb, c.dn + 22.0);
    text(&mut ts, c.xb, c.dn + 165.0, format!("Vu {}", shown(c.vu, "force", u)), "middle");
    if nu > 0.0 {
        arrow(&mut ps, c.xb - c.bl / 2.0, c.dn + 36.0, c.xb - c.bl / 2.0 - 100.0, c.dn + 36.0);
        text(&mut ts, c.xb - c.bl / 2.0 - 40.0, c.dn + 66.0, format!("Nu {}", shown(nu, "force", u)), "end");
    }
    // nib bars
    let xm = c.ln + c.ext;
    if c.nib_n != 0.0 && !c.nib_n.is_nan() {
        path(&mut ps, "main", &[[c.cover, d], [xm, d]]);
        text(&mut ts, xm, d - 12.0, format!("{} {}", num_to_string(c.nib_n), c.nib_bar), "end");
    }
    // level ties above the nib bars
    let n_th = min(c.th_n, 12.0);
    let mut i = 0.0;
    while i < n_th {
        let y = d - (i + 1.0) * (d * 2.0 / 3.0) / n_th;
        path(&mut ps, "tie", &[[c.cover, y], [min(c.ln + d, end - 20.0), y]]);
        i += 1.0;
    }
    // upright ties in the nib
    let n_tv = min(c.tv_n, 12.0);
    let x1 = max(c.ln - c.cover, c.cover);
    let x0 = c.cover + (x1 - c.cover) * 0.3;
    let mut i = 0.0;
    while i < n_tv {
        let x = if n_tv > 1.0 { x0 + i * (x1 - x0) / (n_tv - 1.0) } else { (x0 + x1) / 2.0 };
        path(&mut ps, "tie", &[[x, c.cover], [x, c.dn - c.cover]]);
        i += 1.0;
    }
    // hanger stirrups about their centroid
    let n_h = min(c.han_n, 20.0);
    let mut i = 0.0;
    while i < n_h {
        let x = xh + (i - (n_h - 1.0) / 2.0) * s;
        path(&mut ps, "hanger", &[[x, c.cover], [x, c.h - c.cover]]);
        i += 1.0;
    }
    // the two likely cracks: from the re-entrant corner into the beam, and across the nib
    path(&mut ps, "crack", &[[c.ln, c.dn], [c.ln + c.dn, 0.0]]);
    path(&mut ps, "crack", &[[c.xb + c.bl / 2.0, c.dn], [c.ln, 0.0]]);
    // labels and dimensions
    let dim =
        |ps: &mut Vec<DPath>, ts: &mut Vec<DText>, ax: f64, ay: f64, bx: f64, by: f64, str_: String, tx: f64, ty: f64, al: &'static str| {
            path(ps, "dim", &[[ax, ay], [bx, by]]);
            text(ts, tx, ty, str_, al);
        };
    dim(&mut ps, &mut ts, -60.0, 0.0, -60.0, c.h, format!("h {}", shown(c.h, "length", u)), -70.0, c.h - 20.0, "end");
    dim(&mut ps, &mut ts, -30.0, 0.0, -30.0, c.dn, shown(c.dn, "length", u), -40.0, c.dn / 2.0, "end");
    dim(&mut ps, &mut ts, 0.0, -40.0, c.ln, -40.0, shown(c.ln, "length", u), c.ln / 2.0, -50.0, "middle");
    dim(&mut ps, &mut ts, c.xb, -100.0, xh, -100.0, format!("a {}", shown(c.a, "length", u)), (c.xb + xh) / 2.0, -110.0, "middle");
    if n_h != 0.0 && !n_h.is_nan() {
        text(&mut ts, xh, c.h + 45.0, format!("{} {} {}", num_to_string(c.han_n), c.han_bar, w_hangers), "start");
    }
    text(
        &mut ts,
        xh,
        c.h + 75.0,
        format!("{} {} {}, {} {} {}", num_to_string(c.th_n), c.th_bar, w_hties, num_to_string(c.tv_n), c.tv_bar, w_vties),
        "start",
    );
    text(&mut ts, end, c.h + 105.0, format!("{} {}", shown(c.bw, "length", u), w_wide), "end");
    text(&mut ts, c.ln + c.dn, -10.0, w_crack, "start");
    Drawing { w: r1(ox + max(end + 90.0, xh + 520.0)), h: r1(oy + c.h + 140.0), paths: ps, texts: ts, circles: vec![] }
}
