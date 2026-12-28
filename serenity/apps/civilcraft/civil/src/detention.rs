//! detention.js (0.17.0): detention ponds. Runoff hydrographs, stage-storage, outlet structures, hydrograph routing through
//! the pond (Modified Puls), a size-the-outlet helper and the checks a reviewer asks for. SI inside (m, m2, m3, m3/s,
//! minutes, mm). A calculation aid, not a stamped design.
//!
//! Published maths: runoff depth by the curve number method (NRCS NEH 630 ch. 10), the triangular unit hydrograph (ch. 16),
//! the rational method, Modified Puls routing (Chow, Maidment and Mays § 8.4), orifice, weir, V-notch and riser flow, and
//! the offset of a convex polygon (Steiner) for the slope-sided pond.
//!
//! Devices and saved ponds are JSON values (their fields are optional with defaults, as in the JS).
//! Documented deviations: `groundStorage` stops after the first level when the step is not positive (the JS never ends);
//! `interp` on an empty table answers NaN (the JS throws).

use serde_json::{Map, Value};

use crate::js::{self, fin, jnum, max, min, number, round, truthy};
use crate::rain::alternating_block;

const G: f64 = 9.80665;

/// A stage-storage row.
#[derive(Clone, Copy, Debug)]
pub struct Row {
    pub z: f64,
    pub area: f64,
    pub storage: f64,
}
impl Row {
    pub fn to_json(&self) -> Value {
        crate::jo! { "z" => self.z, "area" => self.area, "storage" => self.storage }
    }
}

/// A runoff hydrograph.
#[derive(Clone, Debug)]
pub struct Hydro {
    pub dt: f64,
    pub q: Vec<f64>,
    pub volume: f64,
    pub depth: f64,
    pub peak: f64,
    pub t_peak: f64,
}
impl Hydro {
    pub fn to_json(&self) -> Value {
        crate::jo! { "dt" => self.dt, "q" => self.q.clone(), "volume" => self.volume, "depth" => self.depth, "peak" => self.peak, "tPeak" => self.t_peak }
    }
}

/// `runoffDepth(P, cn)`: mm, `Q = (P - 0.2 S)^2 / (P + 0.8 S)` for `P > 0.2 S`, `S = 25400 / CN - 254`.
pub fn runoff_depth(p: f64, cn: f64) -> f64 {
    if !(cn > 0.0 && cn <= 100.0) {
        return 0.0;
    }
    let s = 25400.0 / cn - 254.0;
    let ia = 0.2 * s;
    if p > ia { js::pow(p - ia, 2.0) / (p + 0.8 * s) } else { 0.0 }
}

/// The rain of a storm: a constant intensity (mm/h) or steps `(t minutes, i mm/h)`.
#[derive(Clone, Debug)]
pub enum Rain {
    Const(f64),
    Steps(Vec<(f64, f64)>),
}
fn rain_at(rain: &Rain, t: f64) -> f64 {
    match rain {
        Rain::Const(v) => *v,
        Rain::Steps(s) => {
            let mut v = 0.0;
            for r in s {
                if r.0 <= t + 1e-9 {
                    v = r.1;
                } else {
                    break;
                }
            }
            v
        }
    }
}

/// `scsHydrograph({ area (m2), cn, tc (min), rain, duration (min), dt, tail })`: the triangular unit hydrograph (peak
/// `0.208 A / Tp`, `Tp = dt/2 + 0.6 Tc` hours, base `2.67 Tp`) applied to each step's excess rain.
pub fn scs_hydrograph(area: f64, cn: f64, tc: f64, rain: &Rain, duration: f64, dt: f64, tail: Option<f64>) -> Hydro {
    let n = max(1.0, round(duration / dt)) as usize;
    let mut incr = Vec::with_capacity(n);
    let (mut cum_p, mut cum_q) = (0.0, 0.0);
    for k in 0..n {
        cum_p += (rain_at(rain, k as f64 * dt) * dt) / 60.0;
        let q = runoff_depth(cum_p, cn);
        incr.push(q - cum_q);
        cum_q = q;
    }
    let tp_h = (dt / 2.0 + 0.6 * tc) / 60.0;
    let qp = (0.208 * (area / 1e6)) / tp_h;
    let tp_min = tp_h * 60.0;
    let base = 2.67 * tp_min;
    let total = duration + base + tail.unwrap_or(0.0);
    let m = ((total / dt).ceil() + 1.0).max(0.0) as usize;
    let uh = |t: f64| -> f64 {
        if t <= 0.0 || t >= base {
            0.0
        } else if t < tp_min {
            (qp * t) / tp_min
        } else {
            (qp * (base - t)) / (base - tp_min)
        }
    };
    let mut q = vec![0.0; m];
    for (i, qi) in q.iter_mut().enumerate() {
        let mut s = 0.0;
        for (k, inc) in incr.iter().enumerate() {
            if *inc > 0.0 {
                s += inc * uh((i as f64 - k as f64) * dt - 0.0);
            }
        }
        *qi = s;
    }
    let (mut vol, mut peak, mut tp) = (0.0, 0.0, 0.0);
    for (i, v) in q.iter().enumerate() {
        vol += v * dt * 60.0;
        if *v > peak {
            peak = *v;
            tp = i as f64 * dt;
        }
    }
    Hydro { dt, q, volume: vol, depth: cum_q, peak, t_peak: tp }
}

/// `rationalHydrograph({ c, area, intensity, tc, duration, dt })`: `Q = C i A / 360` (i mm/h, A ha), rising over Tc,
/// holding until the storm ends, falling over Tc.
pub fn rational_hydrograph(c: f64, area: f64, intensity: f64, tc: f64, duration: f64, dt: f64) -> Hydro {
    let qp = (c * intensity * (area / 1e4)) / 360.0;
    let d = max(duration, tc);
    let total = d + tc;
    let m = ((total / dt).ceil() + 1.0).max(0.0) as usize;
    let mut q = Vec::with_capacity(m);
    for i in 0..m {
        let t = i as f64 * dt;
        q.push(if t <= tc {
            (qp * t) / tc
        } else if t <= d {
            qp
        } else if t < d + tc {
            (qp * (d + tc - t)) / tc
        } else {
            0.0
        });
    }
    let mut vol = 0.0;
    for v in &q {
        vol += v * dt * 60.0;
    }
    Hydro { dt, q, volume: vol, depth: (vol / area) * 1000.0, peak: qp, t_peak: tc }
}

/// `stageStorage(def)`: `{ kind: 'table', rows: [{ z, area }] }` (frustums between the areas) or `{ kind: 'slopes',
/// bottom, area0, perimeter0, side, top, step }` (a pond with side slope m has area `A0 + P0 m h + pi m2 h2`).
pub fn stage_storage(def: &Value) -> Vec<Row> {
    let g = |k: &str| def.get(k);
    if g("kind").and_then(Value::as_str) == Some("slopes") {
        let (bottom, top) = (number(g("bottom")), number(g("top")));
        let (area0, perimeter0) = (number(g("area0")), number(g("perimeter0")));
        let side = number(g("side"));
        let m = if side == 0.0 || side.is_nan() { 0.0 } else { side };
        let step = number(g("step"));
        let st = if step == 0.0 || step.is_nan() { (top - bottom) / 20.0 } else { step };
        let n = max(1.0, ((top - bottom) / st - 1e-9).ceil()) as usize;
        let mut out = Vec::new();
        for k in 0..=n {
            let h = min(top - bottom, (k as f64 * (top - bottom)) / n as f64);
            out.push(Row {
                z: bottom + h,
                area: area0 + perimeter0 * m * h + std::f64::consts::PI * m * m * h * h,
                storage: area0 * h + (perimeter0 * m * h * h) / 2.0 + (std::f64::consts::PI * m * m * js::pow(h, 3.0)) / 3.0,
            });
        }
        return out;
    }
    let mut rows: Vec<(f64, f64)> = js::arr(g("rows")).iter().map(|r| (number(r.get("z")), number(r.get("area")))).collect();
    js::sort_by(&mut rows, |a, b| a.0 - b.0);
    let mut out = Vec::new();
    let mut s = 0.0;
    for k in 0..rows.len() {
        if k > 0 {
            let (a1, a2, h) = (rows[k - 1].1, rows[k].1, rows[k].0 - rows[k - 1].0);
            s += (h / 3.0) * (a1 + a2 + (a1 * a2).sqrt());
        }
        out.push(Row { z: rows[k].0, area: rows[k].1, storage: s });
    }
    out
}

fn point_in_polygon(x: f64, y: f64, pts: &[(f64, f64)]) -> bool {
    let mut inside = false;
    let mut j = pts.len().wrapping_sub(1);
    for i in 0..pts.len() {
        let (p, q) = (pts[i], pts[j]);
        if (p.1 > y) != (q.1 > y) && x < ((q.0 - p.0) * (y - p.1)) / (q.1 - p.1) + p.0 {
            inside = !inside;
        }
        j = i;
    }
    inside
}

/// `groundStorage(ground, polygon, { bottom, top, step, cell })`: the pond that is the ground's own low place inside
/// `polygon`; `ground(x, y)` gives the height or None.
pub fn ground_storage(
    ground: &dyn Fn(f64, f64) -> Option<f64>,
    polygon: &[(f64, f64)],
    bottom: Option<f64>,
    top: Option<f64>,
    step: Option<f64>,
    cell: Option<f64>,
) -> Vec<Row> {
    let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for p in polygon {
        x0 = min(x0, p.0);
        y0 = min(y0, p.1);
        x1 = max(x1, p.0);
        y1 = max(y1, p.1);
    }
    let c = match cell {
        Some(c) if c > 0.0 => c,
        _ => (((x1 - x0) * (y1 - y0)) / 40000.0).sqrt(),
    };
    let a = c * c;
    let mut zs: Vec<f64> = Vec::new();
    let mut y = y0 + c / 2.0;
    while y < y1 {
        let mut x = x0 + c / 2.0;
        while x < x1 {
            if point_in_polygon(x, y, polygon) {
                if let Some(z) = ground(x, y).filter(|z| z.is_finite()) {
                    zs.push(z);
                }
            }
            x += c;
        }
        y += c;
    }
    if zs.is_empty() {
        return vec![];
    }
    let lo = bottom.unwrap_or_else(|| zs.iter().copied().fold(f64::INFINITY, f64::min));
    let hi = top.unwrap_or_else(|| zs.iter().copied().fold(f64::NEG_INFINITY, f64::max));
    let st = match step {
        Some(s) if s != 0.0 && !s.is_nan() => s,
        _ => (hi - lo) / 20.0,
    };
    let mut out = Vec::new();
    let mut z = lo;
    while z <= hi + 1e-9 {
        let (mut area, mut vol) = (0.0, 0.0);
        for v in &zs {
            if *v < z {
                area += a;
                vol += (z - v) * a;
            }
        }
        out.push(Row { z, area, storage: vol });
        if !(st > 0.0) {
            break;
        }
        z += st;
    }
    out
}

fn nn(v: Option<&Value>) -> Option<f64> {
    v.filter(|x| !x.is_null()).map(|x| number(Some(x)))
}

/// `deviceFlow(d, z)`: m3/s through one device at level `z`. Kinds: orifice, pipe, weir, spillway, vnotch, riser.
pub fn device_flow(d: &Value, z: f64) -> f64 {
    let g = |k: &str| d.get(k);
    match g("kind").and_then(Value::as_str) {
        Some("orifice") | Some("pipe") => {
            let dia = nn(g("diameter")).unwrap_or_else(|| ((4.0 * number(g("area"))) / std::f64::consts::PI).sqrt());
            let area = nn(g("area")).unwrap_or((std::f64::consts::PI * dia * dia) / 4.0);
            let head = z - number(g("invert"));
            let cd = nn(g("cd")).unwrap_or(0.6);
            if head <= 0.0 {
                return 0.0;
            }
            let full = cd * area * (2.0 * G * (dia / 2.0)).sqrt();
            if head < dia { full * js::pow(head / dia, 1.5) } else { cd * area * (2.0 * G * (head - dia / 2.0)).sqrt() }
        }
        Some(k @ ("weir" | "spillway")) => {
            let h = z - number(g("crest"));
            if h <= 0.0 {
                return 0.0;
            }
            let broad = k == "spillway" || truthy(g("broad"));
            let cw = nn(g("cw")).unwrap_or(if broad { 1.66 } else { 1.84 });
            let len = number(g("length"));
            cw * (if broad { len } else { max(0.0, len - 0.2 * nn(g("contractions")).unwrap_or(2.0) * h) }) * js::pow(h, 1.5)
        }
        Some("vnotch") => {
            let h = z - number(g("invert"));
            if h <= 0.0 {
                return 0.0;
            }
            (8.0 / 15.0)
                * nn(g("cd")).unwrap_or(0.58)
                * (2.0 * G).sqrt()
                * ((nn(g("angle")).unwrap_or(90.0) * std::f64::consts::PI) / 360.0).tan()
                * js::pow(h, 2.5)
        }
        Some("riser") => {
            let h = z - number(g("crest"));
            if h <= 0.0 {
                return 0.0;
            }
            let per = nn(g("perimeter")).unwrap_or(std::f64::consts::PI * nn(g("diameter")).unwrap_or(1.0));
            let qw = nn(g("cw")).unwrap_or(1.66) * per * js::pow(h, 1.5);
            let barrel = nn(g("barrel")).or_else(|| nn(g("diameter"))).unwrap_or(0.5);
            let a = nn(g("barrelArea")).unwrap_or((std::f64::consts::PI * js::pow(barrel, 2.0)) / 4.0);
            let inv = nn(g("barrelInvert")).unwrap_or(number(g("crest")) - 1.0);
            let qo = nn(g("cd")).unwrap_or(0.6) * a * (2.0 * G * max(1e-9, z - inv)).sqrt();
            min(qw, qo)
        }
        _ => 0.0,
    }
}
/// `outletFlow(devices, z)`: m3/s, the sum of the devices (a negative flow counts as 0).
pub fn outlet_flow(devices: &[Value], z: f64) -> f64 {
    devices.iter().fold(0.0, |s, d| s + max(0.0, device_flow(d, z)))
}
/// `outletTable(devices, zs)`: `[{ z, q }]`.
pub fn outlet_table(devices: &[Value], zs: &[f64]) -> Vec<(f64, f64)> {
    zs.iter().map(|z| (*z, outlet_flow(devices, *z))).collect()
}

fn at(a: &[f64], i: usize) -> f64 {
    js::atf(a, i)
}
fn interp(xs: &[f64], ys: &[f64], x: f64) -> f64 {
    let n = xs.len();
    if n == 0 {
        return f64::NAN;
    }
    if x <= xs[0] {
        return at(ys, 0);
    }
    if x >= xs[n - 1] {
        let (a, b) = (at(xs, n - 1), if n >= 2 { at(xs, n - 2) } else { f64::NAN });
        let d = a - b;
        let d = if d == 0.0 { 1.0 } else { d };
        return at(ys, n - 1) + ((x - a) * (at(ys, n - 1) - if n >= 2 { at(ys, n - 2) } else { f64::NAN })) / d;
    }
    let (mut lo, mut hi) = (0usize, n - 1);
    while hi - lo > 1 {
        let m = (lo + hi) >> 1;
        if xs[m] <= x {
            lo = m;
        } else {
            hi = m;
        }
    }
    let d = xs[hi] - xs[lo];
    let d = if d == 0.0 { 1.0 } else { d };
    at(ys, lo) + ((at(ys, hi) - at(ys, lo)) * (x - xs[lo])) / d
}

/// `routeTable(inflow, dt, { s, o, s0 })`: storage-outflow table routing (`s` ascending storage m3, `o` outflow m3/s);
/// `(storage, q)` per step.
pub fn route_table(inflow: &[f64], dt: f64, s: &[f64], o: &[f64], s0: f64) -> (Vec<f64>, Vec<f64>) {
    let t = dt * 60.0;
    let ind: Vec<f64> = s.iter().enumerate().map(|(k, v)| (2.0 * v) / t + at(o, k)).collect();
    let mut out_s = vec![s0];
    let mut out_o = vec![interp(s, o, s0)];
    let mut ind1 = (2.0 * s0) / t - out_o[0];
    for i in 1..inflow.len() {
        let rhs = inflow[i - 1] + inflow[i] + ind1;
        let o2 = max(0.0, interp(&ind, o, rhs));
        let s2 = max(0.0, ((rhs - o2) * t) / 2.0);
        out_s.push(s2);
        out_o.push(o2);
        ind1 = rhs - 2.0 * o2;
    }
    (out_s, out_o)
}

/// The result of routing a hydrograph through a pond.
#[derive(Clone, Debug)]
pub struct Route {
    pub dt: f64,
    pub z: Vec<f64>,
    pub q: Vec<f64>,
    pub storage: Vec<f64>,
    pub peak_out: f64,
    pub peak_in: f64,
    pub t_peak: f64,
    pub z_max: f64,
    pub s_max: f64,
    pub attenuation: f64,
    pub drawdown: Option<f64>,
    pub s0: f64,
    pub volume_in: f64,
    pub volume_out: f64,
}
impl Route {
    pub fn to_json(&self) -> Value {
        crate::jo! { "dt" => self.dt, "z" => self.z.clone(), "q" => self.q.clone(), "storage" => self.storage.clone(), "peakOut" => self.peak_out, "peakIn" => self.peak_in, "tPeak" => self.t_peak,
        "zMax" => self.z_max, "sMax" => self.s_max, "attenuation" => self.attenuation, "drawdown" => self.drawdown, "s0" => self.s0, "volumeIn" => self.volume_in, "volumeOut" => self.volume_out }
    }
}

/// `routePond(inflow, dt, storage, devices, { z0, tailEmpty })`: the hydrograph routed through the pond (Modified Puls).
pub fn route_pond(inflow: &[f64], dt: f64, storage: &[Row], devices: &[Value], z0: Option<f64>) -> Route {
    let zs: Vec<f64> = storage.iter().map(|r| r.z).collect();
    let s: Vec<f64> = storage.iter().map(|r| r.storage).collect();
    let o: Vec<f64> = zs.iter().map(|z| outlet_flow(devices, *z)).collect();
    let z_start = z0.unwrap_or_else(|| at(&zs, 0));
    let s0 = interp(&zs, &s, z_start);
    let (r_storage, r_q) = route_table(inflow, dt, &s, &o, s0);
    let z: Vec<f64> = r_storage.iter().map(|v| interp(&s, &zs, *v)).collect();
    let (mut peak_out, mut t_peak, mut peak_in, mut z_max, mut s_max) = (0.0, 0.0, 0.0, f64::NEG_INFINITY, 0.0);
    for i in 0..r_q.len() {
        if r_q[i] > peak_out {
            peak_out = r_q[i];
            t_peak = i as f64 * dt;
        }
        if at(inflow, i) > peak_in {
            peak_in = inflow[i];
        }
        if z[i] > z_max {
            z_max = z[i];
        }
        if r_storage[i] > s_max {
            s_max = r_storage[i];
        }
    }
    let mut drawdown = None;
    let i_max = r_storage.iter().position(|v| *v == s_max);
    if let Some(i_max) = i_max {
        for i in i_max..r_storage.len() {
            if r_storage[i] <= s0 + max(1e-6, s_max * 1e-3) {
                drawdown = Some((i - i_max) as f64 * dt);
                break;
            }
        }
    }
    let vol = |a: &[f64]| a.iter().enumerate().fold(0.0, |acc, (i, v)| acc + if i > 0 { ((a[i - 1] + v) / 2.0) * dt * 60.0 } else { 0.0 });
    Route {
        dt,
        z,
        q: r_q.clone(),
        storage: r_storage,
        peak_out,
        peak_in,
        t_peak,
        z_max,
        s_max,
        attenuation: if peak_in > 0.0 { 1.0 - peak_out / peak_in } else { 0.0 },
        drawdown,
        s0,
        volume_in: vol(inflow),
        volume_out: vol(&r_q),
    }
}

/// Options of [`size_orifice`] (the JS defaults in `new`).
#[derive(Clone, Debug)]
pub struct SizeOpts {
    pub target: f64,
    pub z0: Option<f64>,
    pub base: Option<f64>,
    pub cd: f64,
    pub lo: f64,
    pub hi: f64,
    pub devices: Vec<Value>,
}
impl SizeOpts {
    pub fn new(target: f64) -> Self {
        Self { target, z0: None, base: None, cd: 0.6, lo: 0.02, hi: 2.0, devices: vec![] }
    }
}
/// `sizeOrifice(inflow, dt, storage, opts)`: the orifice that holds the peak to `target`; `{ diameter, peakOut, zMax, sMax,
/// met, reason? }`.
pub fn size_orifice(inflow: &[f64], dt: f64, storage: &[Row], o: &SizeOpts) -> Value {
    let inv = o.base.unwrap_or_else(|| storage.first().map_or(f64::NAN, |r| r.z));
    let run = |dia: f64| {
        let mut devs = o.devices.clone();
        devs.push(crate::jo! { "kind" => "orifice", "invert" => inv, "diameter" => dia, "cd" => o.cd });
        route_pond(inflow, dt, storage, &devs, o.z0)
    };
    let pick = |dia: f64, r: &Route, met: bool, reason: Option<&str>| {
        let mut v = crate::jo! { "diameter" => dia, "peakOut" => r.peak_out, "zMax" => r.z_max, "sMax" => r.s_max, "met" => met };
        if let (Some(reason), Some(m)) = (reason, v.as_object_mut()) {
            m.insert("reason".into(), reason.into());
        }
        v
    };
    let r_lo = run(o.lo);
    if r_lo.peak_out > o.target {
        return pick(o.lo, &r_lo, false, Some("too-small"));
    }
    let r_hi = run(o.hi);
    if r_hi.peak_out < o.target {
        return pick(o.hi, &r_hi, true, Some("larger-ok"));
    }
    let (mut a, mut b) = (o.lo, o.hi);
    for _ in 0..50 {
        let m = (a + b) / 2.0;
        if run(m).peak_out > o.target {
            b = m;
        } else {
            a = m;
        }
    }
    pick(a, &run(a), true, None)
}

/// Options of [`check_pond`].
#[derive(Clone, Copy, Debug)]
pub struct CheckOpts {
    pub top: Option<f64>,
    pub target: Option<f64>,
    pub drawdown_max: f64,
    pub min_attenuation: f64,
}
impl Default for CheckOpts {
    fn default() -> Self {
        Self { top: None, target: None, drawdown_max: 72.0 * 60.0, min_attenuation: 0.05 }
    }
}
/// `checkPond(result, opts)`: `[{ code, ... }]`, codes overtop, over-target, no-attenuation, draindown, dry.
pub fn check_pond(res: &Route, o: &CheckOpts) -> Vec<Value> {
    let mut out = Vec::new();
    if let Some(top) = o.top {
        if res.z_max > top + 1e-9 {
            out.push(crate::jo! { "code" => "overtop", "zMax" => res.z_max, "top" => top, "by" => res.z_max - top });
        }
    }
    if let Some(t) = o.target {
        if res.peak_out > t * 1.0001 {
            out.push(crate::jo! { "code" => "over-target", "peakOut" => res.peak_out, "target" => t });
        }
    }
    if res.peak_in > 0.0 && res.attenuation < o.min_attenuation {
        out.push(crate::jo! { "code" => "no-attenuation", "attenuation" => res.attenuation });
    }
    match res.drawdown {
        None => out.push(crate::jo! { "code" => "draindown", "drawdown" => Value::Null, "max" => o.drawdown_max }),
        Some(d) if d > o.drawdown_max => out.push(crate::jo! { "code" => "draindown", "drawdown" => d, "max" => o.drawdown_max }),
        _ => {}
    }
    if res.s_max <= 1e-9 {
        out.push(crate::jo! { "code" => "dry" });
    }
    out
}

// ---------------------------------------------------------------------------------------------------------------
// A pond as saved in the project file (state.ponds), in the project's units (ft: ft, ft2, in, cfs | m: m, m2, mm, m3/s)

/// `POND_KINDS`.
pub const POND_KINDS: [&str; 4] = ["orifice", "weir", "vnotch", "spillway"];

fn clamp_n(v: Option<&Value>, d: f64, lo: f64, hi: f64) -> f64 {
    match fin(v) {
        Some(x) if x >= lo && x <= hi => x,
        _ => d,
    }
}
fn nm(v: Option<&Value>, d: &str) -> String {
    let s = js::string_or_empty(v);
    let s = js::trim(&js::strip_controls(&s, " ")).to_string();
    let s = js::slice16_range(&s, 0, Some(120));
    if s.is_empty() { d.to_string() } else { s }
}

/// `pondDefaults(units)`.
pub fn pond_defaults(units: &str) -> Value {
    let m = units == "m";
    crate::jo! {
        "id" => Value::Null, "name" => "Pond", "area" => if m { 20000.0 } else { 5.0 }, "cn" => 80, "tc" => 20, "catchment" => Value::Null,
        "storm" => crate::jo! { "mode" => "uniform", "depth" => if m { 75.0 } else { 3.0 }, "duration" => 60 }, "start" => Value::Null, "target" => Value::Null, "drawdownMax" => 72,
        "storage" => crate::jo! { "bottom" => 100, "area0" => if m { 600.0 } else { 6000.0 }, "perimeter0" => if m { 100.0 } else { 320.0 }, "side" => 3, "top" => 104 },
        "devices" => Value::Array(vec![crate::jo! { "kind" => "orifice", "invert" => 100, "diameter" => if m { 0.15 } else { 0.5 } },
            crate::jo! { "kind" => "spillway", "crest" => 103, "length" => if m { 3.0 } else { 10.0 } }]),
    }
}

/// `cleanPond(o, units)`: the pond with every field in range (None when `o` is not an object).
pub fn clean_pond(o: &Value, units: &str) -> Option<Value> {
    let d = pond_defaults(units);
    if !o.is_object() {
        return None;
    }
    let g = |k: &str| o.get(k);
    let empty = Value::Object(Map::new());
    let s = g("storage").filter(|v| truthy(Some(v))).unwrap_or(&empty);
    let st = g("storm").filter(|v| truthy(Some(v))).unwrap_or(&empty);
    let dv = |p: &str, k: &str| number(d.get(p).and_then(|x| x.get(k)));
    let devices: Vec<Value> = js::arr(g("devices"))
        .iter()
        .take(20)
        .filter_map(|x| {
            let kind = x.get("kind").and_then(Value::as_str).filter(|k| POND_KINDS.contains(k))?;
            let f = |k: &str| x.get(k);
            Some(match kind {
                "orifice" => crate::jo! { "kind" => "orifice", "invert" => clamp_n(f("invert"), 0.0, -1e5, 1e5),
                    "diameter" => clamp_n(f("diameter"), number(d.get("devices").and_then(|a| a.get(0)).and_then(|x| x.get("diameter"))), 0.001, 100.0), "cd" => clamp_n(f("cd"), 0.6, 0.1, 1.0) },
                "vnotch" => crate::jo! { "kind" => "vnotch", "invert" => clamp_n(f("invert"), 0.0, -1e5, 1e5), "angle" => clamp_n(f("angle"), 90.0, 5.0, 170.0) },
                _ => crate::jo! { "kind" => kind, "crest" => clamp_n(f("crest"), 0.0, -1e5, 1e5), "length" => clamp_n(f("length"), 1.0, 0.01, 1e4) },
            })
        })
        .collect();
    let id = match g("id").map(|v| js::to_js_string(v)) {
        Some(t) if js::test(js::js_regex(r"^q\d{1,16}$", false).as_ref(), &t) => Value::String(t),
        _ => Value::Null,
    };
    let catchment = match g("catchment") {
        Some(Value::String(c)) if c.encode_utf16().count() < 40 => Value::String(c.clone()),
        _ => Value::Null,
    };
    let mode = if st.get("mode").and_then(Value::as_str) == Some("idf") { "idf" } else { "uniform" };
    Some(crate::jo! {
        "id" => id, "name" => nm(g("name"), "Pond"),
        "area" => clamp_n(g("area"), number(d.get("area")), 1e-6, 1e12), "cn" => clamp_n(g("cn"), 80.0, 1.0, 100.0), "tc" => clamp_n(g("tc"), 20.0, 1.0, 5000.0), "catchment" => catchment,
        "storm" => crate::jo! { "mode" => mode, "depth" => clamp_n(st.get("depth"), dv("storm", "depth"), 0.001, 5000.0), "duration" => clamp_n(st.get("duration"), 60.0, 1.0, 4320.0) },
        "start" => fin(g("start")), "target" => fin(g("target")).filter(|t| *t > 0.0), "drawdownMax" => clamp_n(g("drawdownMax"), 72.0, 1.0, 2000.0),
        "storage" => crate::jo! { "bottom" => clamp_n(s.get("bottom"), 100.0, -1e5, 1e5), "area0" => clamp_n(s.get("area0"), dv("storage", "area0"), 0.0, 1e10),
            "perimeter0" => clamp_n(s.get("perimeter0"), dv("storage", "perimeter0"), 0.0, 1e7), "side" => clamp_n(s.get("side"), 3.0, 0.0, 20.0), "top" => clamp_n(s.get("top"), 104.0, -1e5, 1e5) },
        "devices" => if devices.is_empty() { d.get("devices").cloned().unwrap_or(Value::Null) } else { Value::Array(devices) },
    })
}

/// `runPond(pond, units, { hydro })`: runs a saved pond: converts to SI, builds the inflow, routes it, checks it. `idf` is
/// the project's IDF settings `(a, b, c)` for the IDF storm. The result is `{ pond, hydro, rows, devices, route, checks,
/// conv, runoffVolume, show }` (None when the pond is not an object).
pub fn run_pond(pond: &Value, units: &str, idf: Option<(f64, f64, f64)>) -> Option<Value> {
    let p = clean_pond(pond, units)?;
    let m = units == "m";
    let (l, a, q_conv) = if m { (1.0, 1.0, 1.0) } else { (0.3048, 0.092_903_04, 0.028_316_846_592) };
    let pf = |path: &[&str]| -> f64 {
        let mut v = Some(&p);
        for k in path {
            v = v.and_then(|x| x.get(*k));
        }
        number(v)
    };
    let area_m2 = if m { pf(&["area"]) } else { pf(&["area"]) * 4046.856_422_4 };
    let depth_mm = |v: f64| if m { v } else { v * 25.4 };
    let vconv = l * l * l;
    let duration = pf(&["storm", "duration"]);
    let dt = max(1.0, min(10.0, round(duration / 60.0)));
    let rain = if p["storm"]["mode"] == "idf" && idf.is_some() {
        let (ia, ib, ic) = idf.unwrap_or((0.0, 0.0, 0.0));
        let f = |tc: f64| ia / js::pow(tc + ib, ic);
        let blocks = alternating_block(&f, duration, dt);
        Rain::Steps(js::arr(Some(&blocks)).iter().map(|r| (number(r.get("t")), depth_mm(number(r.get("i"))))).collect())
    } else {
        Rain::Const((depth_mm(pf(&["storm", "depth"])) / duration) * 60.0)
    };
    let hy = scs_hydrograph(area_m2, pf(&["cn"]), pf(&["tc"]), &rain, duration, dt, None);
    let (bottom, top) = (pf(&["storage", "bottom"]), pf(&["storage", "top"]));
    let rows = stage_storage(
        &crate::jo! { "kind" => "slopes", "bottom" => bottom * l, "area0" => pf(&["storage", "area0"]) * a, "perimeter0" => pf(&["storage", "perimeter0"]) * l,
        "side" => pf(&["storage", "side"]), "top" => top * l, "step" => max(0.02, (top - bottom) * l / 30.0) },
    );
    let devs: Vec<Value> = js::arr(p.get("devices"))
        .iter()
        .map(|d| {
            let mut o = d.as_object().cloned().unwrap_or_default();
            let sc = |o: &mut Map<String, Value>, k: &str| {
                let v = number(o.get(k)) * l;
                o.insert(k.into(), jnum(v));
            };
            match d.get("kind").and_then(Value::as_str) {
                Some("orifice") => {
                    sc(&mut o, "invert");
                    sc(&mut o, "diameter");
                }
                Some("vnotch") => sc(&mut o, "invert"),
                _ => {
                    sc(&mut o, "crest");
                    sc(&mut o, "length");
                }
            }
            Value::Object(o)
        })
        .collect();
    let start = fin(p.get("start")).unwrap_or(bottom) * l;
    let r = route_pond(&hy.q, hy.dt, &rows, &devs, Some(start));
    let target = fin(p.get("target")).map(|t| t * q_conv);
    let checks = check_pond(&r, &CheckOpts { top: Some(top * l), target, drawdown_max: pf(&["drawdownMax"]) * 60.0, ..Default::default() });
    let cap = rows.last().map_or(f64::NAN, |x| x.storage);
    Some(crate::jo! {
        "pond" => p.clone(), "hydro" => hy.to_json(), "rows" => Value::Array(rows.iter().map(Row::to_json).collect()), "devices" => Value::Array(devs), "route" => r.to_json(), "checks" => Value::Array(checks),
        "conv" => crate::jo! { "len" => l, "area" => a, "vol" => vconv, "flow" => q_conv }, "runoffVolume" => hy.volume,
        "show" => crate::jo! { "peakIn" => hy.peak / q_conv, "peakOut" => r.peak_out / q_conv, "zMax" => r.z_max / l, "storageMax" => r.s_max / vconv, "capacity" => cap / vconv, "runoff" => hy.volume / vconv },
    })
}
