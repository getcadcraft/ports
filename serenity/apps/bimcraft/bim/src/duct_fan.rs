//! mep/duct-fan.js — the fan's working point against a typed fan curve, and the balancing table of a duct network
//! (FX.1215, key bf-fan-point). SI inside (L/s, Pa, W; m³/s for the network). Functions: [`clean_fan`], [`fan_curve`],
//! [`meet`], [`working_point`], [`compare_fans`], [`balance`].

use std::collections::HashMap;

use serde_json::{Map, Value as J};

use crate::js::jn as jn_of;
use crate::js::{locale_cmp, max, min, sign_ord};
use crate::jsv::{get, num, sstr, truthy};
use crate::mep_network::Tree;

const N_SAMPLES: usize = 240;
const RMIN: f64 = 1e-12;

fn nf(i: usize) -> f64 {
    f64::from(u32::try_from(i).unwrap_or(u32::MAX))
}

/// `p?.[i]` of a typed point: an array element, a character of a string, or the property of an object.
fn idx(p: &J, i: usize) -> Option<J> {
    match p {
        J::Array(a) => a.get(i).cloned(),
        J::String(s) => s.encode_utf16().nth(i).map(|u| J::String(String::from_utf16_lossy(&[u]))),
        J::Object(o) => o.get(&i.to_string()).cloned(),
        _ => None,
    }
}

/// A clean fan definition: points (q rising), the shut-off pressure and the efficiency in percent.
#[derive(Clone, Debug, PartialEq)]
pub struct CleanFan {
    pub points: Vec<[f64; 2]>,
    pub shutoff_pa: f64,
    pub eff_pct: f64,
}

/// `cleanFan(f)`: `Err(key)` is the JavaScript's `{ error }`.
pub fn clean_fan(f: &J) -> Result<CleanFan, &'static str> {
    if !matches!(f, J::Object(_) | J::Array(_)) {
        return Err("fan.few");
    }
    let mut pts: Vec<[f64; 2]> = match get(f, "points") {
        Some(J::Array(a)) => a
            .iter()
            .take(60)
            .map(|p| [num(idx(p, 0).as_ref()), num(idx(p, 1).as_ref())])
            .filter(|p| p[0].is_finite() && p[1].is_finite() && p[0] >= 0.0 && p[1] >= 0.0 && p[0] <= 1e7 && p[1] <= 1e6)
            .collect(),
        _ => Vec::new(),
    };
    pts.sort_by(|a, b| sign_ord(a[0] - b[0]));
    let or0 = |x: f64| if x.is_nan() { 0.0 } else { x };
    let shut = max(0.0, min(1e6, or0(num(get(f, "shutoffPa")))));
    if shut > 0.0 && !pts.iter().any(|p| p[0] == 0.0) {
        pts.insert(0, [0.0, shut]);
    }
    let eff = max(0.0, min(100.0, or0(num(get(f, "effPct")))));
    if pts.windows(2).any(|w| w[0][0] == w[1][0]) {
        return Err("fan.order");
    }
    let (first, last) = match (pts.first(), pts.last()) {
        (Some(a), Some(b)) if pts.len() >= 2 => (*a, *b),
        _ => return Err("fan.few"),
    };
    if pts.len() == 2 && first[0] != 0.0 {
        return Err("fan.few");
    }
    if pts.len() == 2 && !(first[1] > last[1]) {
        return Err("fan.rise");
    }
    if pts.len() > 2 && last[1] >= pts.iter().fold(f64::NEG_INFINITY, |m, p| max(m, p[1])) {
        return Err("fan.rise");
    }
    if !pts.iter().any(|p| p[1] > 0.0) {
        return Err("fan.few");
    }
    Ok(CleanFan { points: pts, shutoff_pa: shut, eff_pct: eff })
}

/// How the curve between the points is drawn.
#[derive(Clone, Debug, PartialEq)]
enum Shape {
    Duty { p0: f64, r: f64 },
    Parabola,
    Pchip { h: Vec<f64>, m: Vec<f64> },
}

/// `fanCurve(fan)`: the curve as a function (`p(q)`), its range, kind and peak.
#[derive(Clone, Debug, PartialEq)]
pub struct FanCurve {
    pub q_min: f64,
    pub q_max: f64,
    pub kind: &'static str,
    pub peak: [f64; 2],
    pub points: Vec<[f64; 2]>,
    shape: Shape,
}

fn pt(p: &[[f64; 2]], i: usize) -> [f64; 2] {
    p.get(i).copied().unwrap_or([f64::NAN, f64::NAN])
}
fn at(v: &[f64], i: usize) -> f64 {
    v.get(i).copied().unwrap_or(f64::NAN)
}

impl FanCurve {
    fn raw(&self, q: f64) -> f64 {
        let p = &self.points;
        match &self.shape {
            Shape::Duty { p0, r } => max(0.0, p0 - r * q * q),
            Shape::Parabola => {
                let ([x0, y0], [x1, y1], [x2, y2]) = (pt(p, 0), pt(p, 1), pt(p, 2));
                y0 * (q - x1) * (q - x2) / ((x0 - x1) * (x0 - x2))
                    + y1 * (q - x0) * (q - x2) / ((x1 - x0) * (x1 - x2))
                    + y2 * (q - x0) * (q - x1) / ((x2 - x0) * (x2 - x1))
            }
            Shape::Pchip { h, m } => {
                let n = p.len();
                let mut i = 0;
                while i < n.saturating_sub(2) && q > pt(p, i + 1)[0] {
                    i += 1;
                }
                let t = (q - pt(p, i)[0]) / at(h, i);
                let (t2, t3) = (t * t, t * t * t);
                (2.0 * t3 - 3.0 * t2 + 1.0) * pt(p, i)[1]
                    + (t3 - 2.0 * t2 + t) * at(h, i) * at(m, i)
                    + (-2.0 * t3 + 3.0 * t2) * pt(p, i + 1)[1]
                    + (t3 - t2) * at(h, i) * at(m, i + 1)
            }
        }
    }
    /// `curve.p(q)`: the total pressure (Pa) at airflow `q` (L/s), never below 0.
    pub fn p(&self, q: f64) -> f64 {
        max(0.0, self.raw(q))
    }
}

/// `fanCurve(fan)` for a clean fan. None for fewer than two points.
pub fn fan_curve(c: &CleanFan) -> Option<FanCurve> {
    fan_curve_points(&c.points)
}

/// `fanCurve(fan)` for what a person typed (cleaned first), or, when it carries `points`, those points as they stand.
pub fn fan_curve_json(fan: &J) -> Option<FanCurve> {
    if truthy(get(fan, "points")) {
        let pts: Vec<[f64; 2]> = match get(fan, "points") {
            // a `null` point makes the JavaScript throw (`P[0][0]` of null): None here too
            Some(J::Array(a)) if !a.iter().any(J::is_null) => {
                a.iter().map(|p| [num(idx(p, 0).as_ref()), num(idx(p, 1).as_ref())]).collect()
            }
            _ => return None,
        };
        return fan_curve_points(&pts);
    }
    fan_curve(&clean_fan(fan).ok()?)
}

fn fan_curve_points(pts: &[[f64; 2]]) -> Option<FanCurve> {
    let n = pts.len();
    if n < 2 {
        return None;
    }
    let (first, last) = (pt(pts, 0), pt(pts, n - 1));
    let (mut q_min, mut q_max) = (first[0], last[0]);
    let (kind, shape) = if n == 2 {
        let (p0, [q1, p1]) = (first[1], last);
        let r = (p0 - p1) / (q1 * q1);
        q_min = 0.0;
        q_max = if r > 0.0 { (p0 / r).sqrt() } else { q1 };
        ("duty", Shape::Duty { p0, r })
    } else if n == 3 {
        ("parabola", Shape::Parabola)
    } else {
        let mut h = Vec::new();
        let mut d = Vec::new();
        for i in 0..n - 1 {
            h.push(pt(pts, i + 1)[0] - pt(pts, i)[0]);
            d.push((pt(pts, i + 1)[1] - pt(pts, i)[1]) / at(&h, i));
        }
        let mut m = vec![0.0; n];
        for i in 1..n - 1 {
            let slot = if at(&d, i - 1) * at(&d, i) <= 0.0 {
                0.0
            } else {
                let w1 = 2.0 * at(&h, i) + at(&h, i - 1);
                let w2 = at(&h, i) + 2.0 * at(&h, i - 1);
                (w1 + w2) / (w1 / at(&d, i - 1) + w2 / at(&d, i))
            };
            if let Some(x) = m.get_mut(i) {
                *x = slot;
            }
        }
        let end = |h0: f64, h1: f64, d0: f64, d1: f64| -> f64 {
            let mut s = ((2.0 * h0 + h1) * d0 - h0 * d1) / (h0 + h1);
            if s * d0 <= 0.0 {
                s = 0.0;
            } else if d0 * d1 <= 0.0 && s.abs() > 3.0 * d0.abs() {
                s = 3.0 * d0;
            }
            s
        };
        let m0 = end(at(&h, 0), at(&h, 1), at(&d, 0), at(&d, 1));
        // JS: end(h[n-2], h[n-3], d[n-2], d[n-3]); n >= 4 here
        let ml = end(at(&h, n - 2), at(&h, n - 3), at(&d, n - 2), at(&d, n - 3));
        if let Some(x) = m.first_mut() {
            *x = m0;
        }
        if let Some(x) = m.last_mut() {
            *x = ml;
        }
        ("pchip", Shape::Pchip { h, m })
    };
    let mut c = FanCurve { q_min, q_max, kind, peak: [q_min, 0.0], points: pts.to_vec(), shape };
    c.peak = [q_min, c.p(q_min)];
    for i in 0..=N_SAMPLES {
        let q = q_min + (q_max - q_min) * nf(i) / nf(N_SAMPLES);
        let v = c.p(q);
        if v > c.peak[1] + 1e-9 {
            c.peak = [q, v];
        }
    }
    Some(c)
}

/// How a fan curve meets the system curve.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Meet {
    /// `ok`, `beyond` or `short`
    pub status: &'static str,
    pub q: f64,
    pub p: f64,
}

/// `meet(curve, k)`: where the fan curve meets the square-law system curve `p = k q²` (k in Pa per (L/s)²).
pub fn meet(curve: &FanCurve, k: f64) -> Meet {
    let g = |q: f64| curve.p(q) - k * q * q;
    if g(curve.q_max) > 1e-9 {
        return Meet { status: "beyond", q: curve.q_max, p: curve.p(curve.q_max) };
    }
    let mut hi = curve.q_max;
    let mut lo: Option<f64> = None;
    for i in (0..N_SAMPLES).rev() {
        let q = curve.q_min + (curve.q_max - curve.q_min) * nf(i) / nf(N_SAMPLES);
        if g(q) >= 0.0 {
            lo = Some(q);
            break;
        }
        hi = q;
    }
    let Some(mut lo) = lo else {
        return Meet { status: "short", q: curve.q_min, p: curve.p(curve.q_min) };
    };
    for _ in 0..80 {
        let m = (lo + hi) / 2.0;
        if g(m) >= 0.0 {
            lo = m;
        } else {
            hi = m;
        }
    }
    let q = (lo + hi) / 2.0;
    Meet { status: "ok", q, p: curve.p(q) }
}

/// The design the fan has to serve: airflow (L/s) and the fan pressure (Pa) the network needs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Design {
    pub q_lps: f64,
    pub p_pa: f64,
}

/// `workingPoint`'s answer.
#[derive(Clone, Debug, PartialEq)]
pub struct WorkingPoint {
    pub kind: &'static str,
    pub status: &'static str,
    pub q: f64,
    pub p: f64,
    pub pct: f64,
    pub left_of_peak: bool,
    pub shaft_w: Option<f64>,
    pub sfp: Option<f64>,
    pub k: f64,
    pub curve: FanCurve,
    pub eff_pct: f64,
    pub design: Design,
    pub fan: Vec<[f64; 2]>,
    pub system: Vec<[f64; 2]>,
    pub point: Option<[f64; 2]>,
    pub top: f64,
}

/// `workingPoint(fan, design)`: `Err(key)` is the JavaScript's `{ ok: false, key }`.
pub fn working_point(fan: &J, design: Option<&Design>) -> Result<WorkingPoint, &'static str> {
    let c = clean_fan(fan)?;
    let curve = fan_curve(&c).ok_or("fan.few")?;
    let d = match design {
        Some(d) if d.q_lps > 0.0 && d.p_pa > 0.0 => *d,
        _ => return Err("fan.nodesign"),
    };
    let k = d.p_pa / (d.q_lps * d.q_lps);
    let m = meet(&curve, k);
    let eff = if c.eff_pct > 0.0 { c.eff_pct / 100.0 } else { 0.0 };
    let left_of_peak = m.status == "ok"
        && curve.kind != "duty"
        && curve.peak[0] > 0.0
        && m.q < curve.peak[0] - 1e-9
        && curve.peak[1] > curve.p(curve.q_min) + 1e-9;
    let shaft_w = if m.status == "ok" && eff != 0.0 { Some((m.q / 1000.0) * m.p / eff) } else { None };
    let sfp = shaft_w.map(|w| w / m.q);
    let top = max(curve.q_max, d.q_lps * 1.1) * 1.05;
    let (mut fan_line, mut sys) = (Vec::new(), Vec::new());
    for i in 0..=60 {
        let q = top * nf(i) / 60.0;
        if q >= curve.q_min - 1e-9 && q <= curve.q_max + 1e-9 {
            fan_line.push([q, curve.p(q)]);
        }
        sys.push([q, k * q * q]);
    }
    Ok(WorkingPoint {
        kind: curve.kind,
        status: m.status,
        q: m.q,
        p: m.p,
        pct: m.q / d.q_lps * 100.0,
        left_of_peak,
        shaft_w,
        sfp,
        k,
        eff_pct: c.eff_pct,
        design: d,
        point: if m.status == "ok" { Some([m.q, m.p]) } else { None },
        fan: fan_line,
        system: sys,
        top,
        curve,
    })
}

/// One row of [`compare_fans`].
#[derive(Clone, Debug, PartialEq)]
pub struct FanRow {
    pub name: String,
    pub ok: bool,
    pub key: Option<&'static str>,
    pub status: &'static str,
    pub q: Option<f64>,
    pub p: Option<f64>,
    pub pct: Option<f64>,
    pub short: bool,
    pub left_of_peak: bool,
    pub shaft_w: Option<f64>,
    pub sfp: Option<f64>,
}

/// `compareFans`' answer.
#[derive(Clone, Debug, PartialEq)]
pub struct FanCompare {
    pub rows: Vec<FanRow>,
    pub best: i64,
    pub design: Option<Design>,
    /// each fan's name and its points on the shared airflow axis
    pub fans: Vec<(String, Vec<[f64; 2]>)>,
    pub system: Vec<[f64; 2]>,
    pub top: f64,
}

/// `compareFans(list, design)`: several typed fans read against the same duct system (at most six).
pub fn compare_fans(list: &J, design: Option<&Design>) -> FanCompare {
    let fans: Vec<&J> = list.as_array().map(|a| a.iter().take(6).collect()).unwrap_or_default();
    let wps: Vec<Result<WorkingPoint, &'static str>> = fans.iter().map(|f| working_point(f, design)).collect();
    let names: Vec<String> = fans
        .iter()
        .map(|f| match get(f, "name") {
            None | Some(J::Null) => String::new(),
            other => sstr(other),
        })
        .collect();
    let rows: Vec<FanRow> = wps
        .iter()
        .zip(&names)
        .map(|(w, name)| match w {
            Err(key) => FanRow {
                name: name.clone(),
                ok: false,
                key: Some(key),
                status: "error",
                q: None,
                p: None,
                pct: None,
                short: false,
                left_of_peak: false,
                shaft_w: None,
                sfp: None,
            },
            Ok(w) => FanRow {
                name: name.clone(),
                ok: true,
                key: None,
                status: w.status,
                q: Some(w.q),
                p: Some(w.p),
                pct: Some(w.pct),
                short: w.status == "ok" && w.pct < 100.0 - 1e-9,
                left_of_peak: w.left_of_peak,
                shaft_w: w.shaft_w,
                sfp: w.sfp,
            },
        })
        .collect();
    let mut best: i64 = -1;
    let mut best_pct = f64::NAN;
    for (i, r) in rows.iter().enumerate() {
        let pct = r.pct.unwrap_or(f64::NAN);
        if r.ok && r.status == "ok" && !r.left_of_peak && pct >= 100.0 - 1e-9 && (best < 0 || pct < best_pct) {
            best = i64::try_from(i).unwrap_or(-1);
            best_pct = pct;
        }
    }
    let good: Vec<&WorkingPoint> = wps.iter().filter_map(|w| w.as_ref().ok()).collect();
    let top = if good.is_empty() { 0.0 } else { good.iter().fold(f64::NEG_INFINITY, |m, w| max(m, w.top)) };
    let lines: Vec<(String, Vec<[f64; 2]>)> = wps
        .iter()
        .zip(&names)
        .map(|(w, name)| match w {
            Err(_) => (name.clone(), Vec::new()),
            Ok(w) => {
                let mut pts = Vec::new();
                for j in 0..=60 {
                    let q = top * nf(j) / 60.0;
                    if q >= w.curve.q_min - 1e-9 && q <= w.curve.q_max + 1e-9 {
                        pts.push([q, w.curve.p(q)]);
                    }
                }
                (name.clone(), pts)
            }
        })
        .collect();
    let mut system = Vec::new();
    if let Some(g) = good.first() {
        for j in 0..=60 {
            let q = top * nf(j) / 60.0;
            system.push([q, g.k * q * q]);
        }
    }
    FanCompare { rows, best, design: good.first().map(|g| g.design), fans: lines, system, top }
}

// ---------------------------------------------------------------------------------------------------- the balancing table

/// A piece of the duct network as `balance` reads it (the `analyzeDucts` segment).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BalSeg {
    pub id: String,
    pub flow: f64,
    pub dp: f64,
    /// the `pa` of each `damper-volume` inline part of the piece
    pub damper_volume_pa: Vec<f64>,
}

/// A terminal as `balance` reads it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BalTerm {
    pub key: String,
    pub node: String,
    pub label: Option<String>,
    pub lps: f64,
    pub dp: f64,
    /// `reached === false` is `Some(false)`
    pub reached: Option<bool>,
    /// the terminal's own pressure (`Number.isFinite(t.termPa)`)
    pub term_pa: Option<f64>,
    /// `t.damperPa || 0`
    pub damper_pa: f64,
    pub path: Vec<String>,
}

/// What `balance` reads of the `analyzeDucts` result: the tree (with each piece's far node in `seg_of`), the pieces, the
/// terminals, whether there is a critical path and the equipment drop.
pub struct BalInput<'a> {
    pub tree: &'a Tree,
    pub segs: &'a [BalSeg],
    pub terminals: &'a [BalTerm],
    pub has_critical: bool,
    pub equip_dp: f64,
}

/// One row of the balancing table.
#[derive(Clone, Debug, PartialEq)]
pub struct BalRow {
    pub key: String,
    pub label: String,
    pub design_lps: f64,
    pub path_pa: f64,
    pub damper_pa: f64,
    pub own_open_pa: Option<f64>,
    pub open_lps: f64,
    pub open_pct: Option<f64>,
    pub open_damper_pa: Option<f64>,
}

/// `balance`'s answer.
#[derive(Clone, Debug, PartialEq)]
pub struct Balance {
    pub rows: Vec<BalRow>,
    pub index: Option<String>,
    pub design_total_lps: f64,
    pub open_total_lps: f64,
    pub open_pa: f64,
    pub status: &'static str,
    pub fan_assumed: bool,
    pub term_dp_pa: f64,
    pub own_term: usize,
    pub damper_loss: bool,
    pub unreached: Vec<String>,
}

fn cond(r: f64) -> f64 {
    if r == f64::INFINITY { 0.0 } else { 1.0 / max(r, RMIN).sqrt() }
}
fn parallel(list: &[f64]) -> f64 {
    let g = list.iter().fold(0.0, |s, r| s + cond(*r));
    if g > 0.0 { 1.0 / (g * g) } else { f64::INFINITY }
}

enum Branch<'a> {
    Term(&'a BalTerm, f64),
    Seg(&'a str, f64),
}

struct Net<'a> {
    inp: &'a BalInput<'a>,
    segs: HashMap<&'a str, &'a BalSeg>,
    terms_at: Vec<(&'a str, Vec<&'a BalTerm>)>,
    term_dp: f64,
    memo_node: HashMap<String, f64>,
    memo_seg: HashMap<String, f64>,
}

impl<'a> Net<'a> {
    fn term_of(&self, t: &BalTerm) -> f64 {
        t.term_pa.unwrap_or(self.term_dp)
    }
    fn r_term(&self, t: &BalTerm) -> f64 {
        let tp = self.term_of(t);
        if tp > 0.0 { tp / ((t.lps / 1000.0) * (t.lps / 1000.0)) } else { 0.0 }
    }
    fn r_seg(&self, id: &str) -> f64 {
        match self.segs.get(id) {
            Some(s) if s.flow > 0.0 && s.dp > 0.0 => s.dp / (s.flow * s.flow),
            _ => 0.0,
        }
    }
    fn branches_at(&mut self, n: &str) -> Vec<Branch<'a>> {
        let mut out: Vec<Branch<'a>> = Vec::new();
        let terms: Vec<&'a BalTerm> = self.terms_at.iter().find(|(k, _)| *k == n).map(|(_, v)| v.clone()).unwrap_or_default();
        for t in terms {
            out.push(Branch::Term(t, self.r_term(t)));
        }
        let kids: Vec<&'a String> = self.inp.tree.children.get(n).map(|v| v.iter().collect()).unwrap_or_default();
        for id in kids {
            let r = self.r_sub(id);
            out.push(Branch::Seg(id.as_str(), r));
        }
        out
    }
    fn r_node(&mut self, n: &str) -> f64 {
        if let Some(v) = self.memo_node.get(n) {
            return *v;
        }
        let rs: Vec<f64> = self
            .branches_at(n)
            .iter()
            .map(|b| match b {
                Branch::Term(_, r) | Branch::Seg(_, r) => *r,
            })
            .collect();
        let v = parallel(&rs);
        self.memo_node.insert(n.to_string(), v);
        v
    }
    fn r_sub(&mut self, id: &str) -> f64 {
        if let Some(v) = self.memo_seg.get(id) {
            return *v;
        }
        let far = self.inp.tree.seg_of.get(id).map(|s| s.b.clone()).unwrap_or_default();
        let v = self.r_seg(id) + self.r_node(&far);
        self.memo_seg.insert(id.to_string(), v);
        v
    }
}

/// `balance(res, { fan?, termDpPa? })`: the balancing table. `fan` is what was typed (None: the fan is taken to give the
/// design total airflow, said in `fan_assumed`); `term_dp_pa` the pressure a terminal takes at its design airflow.
/// `Err("bal.none")` is the JavaScript's `{ ok: false, key: 'bal.none' }`.
pub fn balance(res: &BalInput<'_>, fan: Option<&J>, term_dp_pa: f64) -> Result<Balance, &'static str> {
    let reached: Vec<&BalTerm> = res.terminals.iter().filter(|t| t.reached != Some(false) && t.lps > 0.0).collect();
    if reached.is_empty() || !res.has_critical {
        return Err("bal.none");
    }
    let term_dp = if term_dp_pa.is_nan() { 0.0 } else { max(0.0, term_dp_pa) };
    let q_total = reached.iter().fold(0.0, |s, t| s + t.lps / 1000.0);
    let equip_dp = if res.equip_dp.is_nan() { 0.0 } else { max(0.0, res.equip_dp) };
    let mut terms_at: Vec<(&str, Vec<&BalTerm>)> = Vec::new();
    for t in &reached {
        match terms_at.iter_mut().find(|(k, _)| *k == t.node.as_str()) {
            Some((_, v)) => v.push(t),
            None => terms_at.push((t.node.as_str(), vec![t])),
        }
    }
    let mut net = Net {
        inp: res,
        segs: res.segs.iter().map(|s| (s.id.as_str(), s)).collect(),
        terms_at,
        term_dp,
        memo_node: HashMap::new(),
        memo_seg: HashMap::new(),
    };
    let own_term = reached.iter().filter(|t| t.term_pa.is_some()).count();
    let crit_tot = if own_term > 0 { reached.iter().fold(f64::NEG_INFINITY, |m, t| max(m, t.dp + net.term_of(t))) } else { 0.0 };
    let segs_by_id = net.segs.clone();
    let vol_pa = |t: &BalTerm| -> f64 {
        t.path.iter().fold(0.0, |a, id| a + segs_by_id.get(id.as_str()).map_or(0.0, |s| s.damper_volume_pa.iter().fold(0.0, |n, p| n + p)))
    };
    let root = res.tree.root.clone();
    let r_root = net.r_node(&root);
    let r_net = r_root + if equip_dp > 0.0 { equip_dp / (q_total * q_total) } else { 0.0 };
    if !r_net.is_finite() {
        return Err("bal.none");
    }
    let (mut q_open, mut fan_assumed, mut status, mut open_pa) = (q_total, true, "ok", None::<f64>);
    if let Some(f) = fan
        && truthy(Some(f))
        && let Some(curve) = fan_curve_json(f)
    {
        let m = meet(&curve, r_net * 1e-6);
        status = m.status;
        q_open = m.q / 1000.0;
        fan_assumed = false;
        open_pa = Some(m.p);
    }
    let open_pa = open_pa.unwrap_or(r_net * q_open * q_open);
    // share the pressure down the tree
    let mut open: HashMap<String, (f64, f64)> = HashMap::new();
    let p_node = open_pa - if equip_dp > 0.0 { (equip_dp / (q_total * q_total)) * q_open * q_open } else { 0.0 };
    fn share(net: &mut Net<'_>, open: &mut HashMap<String, (f64, f64)>, n: &str, qn: f64, p: f64) {
        let list = net.branches_at(n);
        let g = list.iter().fold(0.0, |g, b| {
            g + cond(match b {
                Branch::Term(_, r) | Branch::Seg(_, r) => *r,
            })
        });
        for b in list {
            let r = match &b {
                Branch::Term(_, r) | Branch::Seg(_, r) => *r,
            };
            let q = if g > 0.0 { qn * cond(r) / g } else { 0.0 };
            match b {
                Branch::Term(t, _) => {
                    open.insert(t.key.clone(), (q, p));
                }
                Branch::Seg(id, _) => {
                    let far = net.inp.tree.seg_of.get(id).map(|s| s.b.clone()).unwrap_or_default();
                    let rs = net.r_seg(id);
                    share(net, open, &far, q, max(0.0, p - rs * q * q));
                }
            }
        }
    }
    share(&mut net, &mut open, &root, q_open, max(0.0, p_node));
    let mut rows: Vec<BalRow> = res
        .terminals
        .iter()
        .filter(|t| t.reached != Some(false))
        .map(|t| {
            let o2 = open.get(&t.key);
            let q = o2.map_or(0.0, |o| o.0 * 1000.0);
            let vp = vol_pa(t);
            BalRow {
                key: t.key.clone(),
                label: t.label.clone().filter(|l| !l.is_empty()).unwrap_or_else(|| t.key.clone()),
                design_lps: t.lps,
                path_pa: t.dp,
                damper_pa: max(0.0, if own_term > 0 { crit_tot - (t.dp + net.term_of(t)) } else { t.damper_pa }),
                own_open_pa: if vp > 0.0 { Some(vp) } else { None },
                open_lps: q,
                open_pct: if t.lps > 0.0 { Some(q / t.lps * 100.0) } else { None },
                open_damper_pa: o2.map(|o| max(0.0, o.1 - if net.term_of(t) > 0.0 { net.r_term(t) * o.0 * o.0 } else { 0.0 })),
            }
        })
        .collect();
    rows.sort_by(|a, b| {
        let d = a.damper_pa - b.damper_pa;
        if d != 0.0 && !d.is_nan() { sign_ord(d) } else { locale_cmp(&a.key, &b.key) }
    });
    let damper_loss = rows.iter().any(|r| r.own_open_pa.is_some());
    Ok(Balance {
        index: rows.first().map(|r| r.key.clone()),
        design_total_lps: q_total * 1000.0,
        open_total_lps: q_open * 1000.0,
        open_pa,
        status,
        fan_assumed,
        term_dp_pa: term_dp,
        own_term,
        damper_loss,
        unreached: res
            .terminals
            .iter()
            .filter(|t| t.reached == Some(false))
            .map(|t| t.label.clone().filter(|l| !l.is_empty()).unwrap_or_else(|| t.key.clone()))
            .collect(),
        rows,
    })
}

// ------------------------------------------------------------------------------------------------ JSON, as the JavaScript's objects

fn opt(v: Option<f64>) -> J {
    v.map_or(J::Null, jn_of)
}
fn pairs(v: &[[f64; 2]]) -> J {
    J::Array(v.iter().map(|p| J::Array(vec![jn_of(p[0]), jn_of(p[1])])).collect())
}

impl WorkingPoint {
    /// The JavaScript's object, without the curve's function.
    pub fn to_json(&self) -> J {
        let mut m = Map::new();
        m.insert("ok".into(), J::Bool(true));
        m.insert("kind".into(), self.kind.into());
        m.insert("status".into(), self.status.into());
        m.insert("q".into(), jn_of(self.q));
        m.insert("p".into(), jn_of(self.p));
        m.insert("pct".into(), jn_of(self.pct));
        m.insert("leftOfPeak".into(), J::Bool(self.left_of_peak));
        m.insert("shaftW".into(), opt(self.shaft_w));
        m.insert("sfp".into(), opt(self.sfp));
        m.insert("k".into(), jn_of(self.k));
        m.insert("effPct".into(), jn_of(self.eff_pct));
        m.insert("design".into(), serde_json::json!({"qLps": jn_of(self.design.q_lps), "pPa": jn_of(self.design.p_pa)}));
        m.insert(
            "chart".into(),
            serde_json::json!({"fan": pairs(&self.fan), "system": pairs(&self.system), "point": self.point.map_or(J::Null, |p| pairs(&[p]).as_array().and_then(|a| a.first().cloned()).unwrap_or(J::Null)), "top": jn_of(self.top)}),
        );
        J::Object(m)
    }
}

impl FanCurve {
    /// `{ qMin, qMax, kind, peak: { q, p }, points }`.
    pub fn to_json(&self) -> J {
        serde_json::json!({"qMin": jn_of(self.q_min), "qMax": jn_of(self.q_max), "kind": self.kind, "peak": {"q": jn_of(self.peak[0]), "p": jn_of(self.peak[1])}, "points": pairs(&self.points)})
    }
}

impl FanCompare {
    /// The JavaScript's object.
    pub fn to_json(&self) -> J {
        let rows: Vec<J> = self
            .rows
            .iter()
            .map(|r| {
                let mut m = Map::new();
                m.insert("name".into(), r.name.clone().into());
                m.insert("ok".into(), J::Bool(r.ok));
                if let Some(k) = r.key {
                    m.insert("key".into(), k.into());
                }
                m.insert("status".into(), r.status.into());
                m.insert("q".into(), opt(r.q));
                m.insert("p".into(), opt(r.p));
                m.insert("pct".into(), opt(r.pct));
                m.insert("short".into(), J::Bool(r.short));
                m.insert("leftOfPeak".into(), J::Bool(r.left_of_peak));
                m.insert("shaftW".into(), opt(r.shaft_w));
                m.insert("sfp".into(), opt(r.sfp));
                J::Object(m)
            })
            .collect();
        serde_json::json!({
            "rows": rows, "best": self.best,
            "design": self.design.map_or(J::Null, |d| serde_json::json!({"qLps": jn_of(d.q_lps), "pPa": jn_of(d.p_pa)})),
            "chart": {"fans": self.fans.iter().map(|(n, p)| serde_json::json!({"name": n, "points": pairs(p)})).collect::<Vec<_>>(), "system": pairs(&self.system), "top": jn_of(self.top)}
        })
    }
}

impl Balance {
    /// The JavaScript's object.
    pub fn to_json(&self) -> J {
        let rows: Vec<J> = self
            .rows
            .iter()
            .map(|r| {
                let mut m = Map::new();
                m.insert("key".into(), r.key.clone().into());
                m.insert("label".into(), r.label.clone().into());
                m.insert("designLps".into(), jn_of(r.design_lps));
                m.insert("pathPa".into(), jn_of(r.path_pa));
                m.insert("damperPa".into(), jn_of(r.damper_pa));
                if let Some(v) = r.own_open_pa {
                    m.insert("ownOpenPa".into(), jn_of(v));
                }
                m.insert("openLps".into(), jn_of(r.open_lps));
                m.insert("openPct".into(), opt(r.open_pct));
                m.insert("openDamperPa".into(), opt(r.open_damper_pa));
                J::Object(m)
            })
            .collect();
        let mut m = Map::new();
        m.insert("ok".into(), J::Bool(true));
        m.insert("rows".into(), J::Array(rows));
        m.insert("index".into(), self.index.clone().map_or(J::Null, J::String));
        m.insert("designTotalLps".into(), jn_of(self.design_total_lps));
        m.insert("openTotalLps".into(), jn_of(self.open_total_lps));
        m.insert("openPa".into(), jn_of(self.open_pa));
        m.insert("status".into(), self.status.into());
        m.insert("fanAssumed".into(), J::Bool(self.fan_assumed));
        m.insert("termDpPa".into(), jn_of(self.term_dp_pa));
        if self.own_term > 0 {
            m.insert("ownTerm".into(), jn_of(nf(self.own_term)));
        }
        if self.damper_loss {
            m.insert("damperLoss".into(), J::Bool(true));
        }
        m.insert("unreached".into(), J::Array(self.unreached.iter().map(|s| J::String(s.clone())).collect()));
        J::Object(m)
    }
}
