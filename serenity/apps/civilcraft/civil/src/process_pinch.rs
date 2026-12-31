//! process/pinch.js (0.17.0; the same file in CadCraft, BIMCraft and CivilCraft): pinch analysis and heat-integration targets.
//! The problem table (Linnhoff and Flower, AIChE J. 24 (1978) 633), composite curves (Umeda et al., 1979), the area target
//! (Townsend and Linnhoff, AIChE J. 29 (1983) 742: vertical heat transfer, uniform film coefficients) and the minimum number of
//! units (Hohmann, 1971). A stream is `{ Ts, Tt, CP }` (CP = mass flow × heat capacity in W/K, constant over the span), hot if
//! Ts > Tt; `h` (W/m²K) is optional.
//!
//! [`segments_from_enthalpy`] takes the flash as a closure (`th.flashPT(T, P, z).H` in the JS: the thermodynamics package is not in
//! this tree). A stream or temperature that is NaN gives what the JS's comparisons give; a `Set` and a sort of NaN are not modelled.

#![deny(clippy::indexing_slicing)]

use crate::js::{jnum, max, min};
use serde_json::{Value, json};

/// A process stream: `{ Ts, Tt, CP, h? }`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stream {
    pub ts: f64,
    pub tt: f64,
    pub cp: f64,
    /// `h`: film coefficient in W/m²K; none (or 0, or NaN) takes the default.
    pub h: Option<f64>,
}
impl Stream {
    pub fn new(ts: f64, tt: f64, cp: f64) -> Self {
        Stream { ts, tt, cp, h: None }
    }
    fn hot(&self) -> bool {
        self.ts > self.tt
    }
}

/// A process stream given by its state at one end: `{ F, T, P, z, H }`.
#[derive(Debug, Clone, PartialEq)]
pub struct State {
    pub f: f64,
    pub t: f64,
    pub p: f64,
    pub z: Value,
    pub h: f64,
}
/// One segment of a stream from enthalpies: `{ Ts, Tt, CP, duty }`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Segment {
    pub ts: f64,
    pub tt: f64,
    pub cp: f64,
    pub duty: f64,
}

/// `segmentsFromEnthalpy(th, sIn, sOut, nSeg)`: segments of a process stream from nSeg equal temperature steps, using H(T) from `flash_h(T, P, z)`.
pub fn segments_from_enthalpy(flash_h: &mut dyn FnMut(f64, f64, &Value) -> f64, s_in: &State, s_out: &State, n_seg: usize) -> Vec<Segment> {
    let mut segs = Vec::new();
    let n = f64::from(u32::try_from(n_seg).unwrap_or(u32::MAX));
    let (mut prev_t, mut prev_h) = (s_in.t, s_in.h);
    for k in 1..=n_seg {
        let kf = f64::from(u32::try_from(k).unwrap_or(u32::MAX));
        let t = s_in.t + (s_out.t - s_in.t) * kf / n;
        let h = flash_h(t, s_in.p, &s_in.z);
        let q = s_in.f * (h - prev_h);
        if (t - prev_t).abs() > 1e-9 {
            segs.push(Segment { ts: prev_t, tt: t, cp: (q / (t - prev_t)).abs(), duty: q });
        }
        prev_t = t;
        prev_h = h;
    }
    segs
}

/// One interval of the problem table: `{ hi, lo, net }`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Interval {
    pub hi: f64,
    pub lo: f64,
    pub net: f64,
}
/// What `problemTable` returns. A temperature the JS leaves `undefined` (no streams) is NaN here.
#[derive(Debug, Clone, PartialEq)]
pub struct ProblemTable {
    pub d_tmin: f64,
    pub qh_min: f64,
    pub qc_min: f64,
    /// `None` where the JS has `undefined` (no streams, so no temperatures).
    pub pinch_shifted: Option<f64>,
    pub pinch_hot: f64,
    pub pinch_cold: f64,
    pub intervals: Vec<Interval>,
    /// `cascade`: `(T, heat)`.
    pub cascade: Vec<(f64, f64)>,
}
impl ProblemTable {
    /// The JS result object.
    pub fn to_json(&self) -> Value {
        let undef = self.pinch_shifted.is_none();
        let row = |t: f64, k: &str, h: f64, undef: bool| {
            let mut o = serde_json::Map::new();
            if !undef {
                o.insert("T".into(), jnum(t));
            }
            o.insert(k.into(), jnum(h));
            Value::Object(o)
        };
        let mut v = json!({
            "dTmin": jnum(self.d_tmin), "QHmin": jnum(self.qh_min), "QCmin": jnum(self.qc_min),
            "pinchHot": jnum(self.pinch_hot), "pinchCold": jnum(self.pinch_cold),
            "intervals": self.intervals.iter().map(|i| json!({ "hi": jnum(i.hi), "lo": jnum(i.lo), "net": jnum(i.net) })).collect::<Vec<_>>(),
            "cascade": self.cascade.iter().map(|c| row(c.0, "heat", c.1, undef)).collect::<Vec<_>>(),
            "grand": self.cascade.iter().map(|c| row(c.0, "H", c.1, undef)).collect::<Vec<_>>(),
        });
        if let (Some(p), Some(o)) = (self.pinch_shifted, v.as_object_mut()) {
            o.insert("pinchShifted".into(), jnum(p));
        }
        v
    }
}

/// `[...new Set(xs)].sort(...)`: distinct values, ascending or descending.
fn distinct_sorted(mut xs: Vec<f64>, descending: bool) -> Vec<f64> {
    xs.sort_by(|a, b| {
        let o = a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal);
        if descending { o.reverse() } else { o }
    });
    xs.dedup();
    xs
}

/// `problemTable(streams, dTmin)`: the Problem Table algorithm.
pub fn problem_table(streams: &[Stream], d_tmin: f64) -> ProblemTable {
    let d = d_tmin / 2.0;
    struct Sh {
        hot: bool,
        cp: f64,
        a: f64,
        b: f64,
    }
    let sh: Vec<Sh> = streams
        .iter()
        .map(|s| {
            let hot = s.hot();
            let off = if hot { -d } else { d };
            Sh { hot, cp: s.cp, a: s.ts + off, b: s.tt + off }
        })
        .collect();
    let temps = distinct_sorted(sh.iter().flat_map(|s| [s.a, s.b]).collect(), true);
    let mut ints = Vec::new();
    for w in temps.windows(2) {
        let (hi, lo) = (w.first().copied().unwrap_or(f64::NAN), w.get(1).copied().unwrap_or(f64::NAN));
        let mut net = 0.0;
        for s in &sh {
            let (top, bot) = (max(s.a, s.b), min(s.a, s.b));
            if top >= hi - 1e-12 && bot <= lo + 1e-12 {
                net += (if s.hot { 1.0 } else { -1.0 }) * s.cp * (hi - lo);
            }
        }
        ints.push(Interval { hi, lo, net });
    }
    let (mut cum, mut min_cum) = (0.0, 0.0);
    let mut cascade = vec![(temps.first().copied().unwrap_or(f64::NAN), 0.0)];
    for it in &ints {
        cum += it.net;
        cascade.push((it.lo, cum));
        min_cum = min(min_cum, cum);
    }
    let qh = 0.0 - min_cum;
    let cascade2: Vec<(f64, f64)> = cascade.iter().map(|c| (c.0, c.1 + qh)).collect();
    let qc = cascade2.last().map_or(f64::NAN, |c| c.1);
    let pinch_row =
        cascade2.iter().find(|c| c.1.abs() < 1e-9 * (1.0 + qh)).or_else(|| cascade2.first()).copied().unwrap_or((f64::NAN, f64::NAN));
    ProblemTable {
        d_tmin,
        qh_min: qh,
        qc_min: qc,
        pinch_shifted: if temps.is_empty() { None } else { Some(pinch_row.0) },
        pinch_hot: pinch_row.0 + d_tmin / 2.0,
        pinch_cold: pinch_row.0 - d_tmin / 2.0,
        intervals: ints,
        cascade: cascade2,
    }
}

/// A composite curve as `[H, T]` points.
pub type Curve = Vec<[f64; 2]>;
/// What `compositeCurves` returns.
#[derive(Debug, Clone, PartialEq)]
pub struct Composites {
    pub hot: Curve,
    pub cold: Curve,
    pub targets: ProblemTable,
}
impl Composites {
    /// The JS result object.
    pub fn to_json(&self) -> Value {
        let c = |v: &Curve| Value::Array(v.iter().map(|p| json!([jnum(p[0]), jnum(p[1])])).collect());
        json!({ "hot": c(&self.hot), "cold": c(&self.cold), "targets": self.targets.to_json() })
    }
}

/// `compositeCurves(streams, dTmin)`: composite curves as `[H, T]` point lists (actual temperatures), the cold curve shifted by the utility targets.
pub fn composite_curves(streams: &[Stream], d_tmin: f64) -> Composites {
    let pt = problem_table(streams, d_tmin);
    let build = |list: &[&Stream]| -> Curve {
        let t = distinct_sorted(list.iter().flat_map(|s| [s.ts, s.tt]).collect(), false);
        let mut h = 0.0;
        let mut pts = vec![[0.0, t.first().copied().unwrap_or(f64::NAN)]];
        for w in t.windows(2) {
            let (t0, t1) = (w.first().copied().unwrap_or(f64::NAN), w.get(1).copied().unwrap_or(f64::NAN));
            let mut cp = 0.0;
            for s in list {
                let (lo, hi) = (min(s.ts, s.tt), max(s.ts, s.tt));
                if lo <= t0 + 1e-12 && hi >= t1 - 1e-12 {
                    cp += s.cp;
                }
            }
            h += cp * (t1 - t0);
            pts.push([h, t1]);
        }
        pts
    };
    let hots: Vec<&Stream> = streams.iter().filter(|s| s.ts > s.tt).collect();
    let colds: Vec<&Stream> = streams.iter().filter(|s| s.ts < s.tt).collect();
    let hot = build(&hots);
    let cold = build(&colds).into_iter().map(|[h, t]| [h + pt.qc_min, t]).collect();
    Composites { hot, cold, targets: pt }
}

/// The temperature of a composite curve at enthalpy `h`.
fn at(curve: &Curve, h: f64) -> Option<f64> {
    for w in curve.windows(2) {
        let ([h0, t0], [h1, t1]) = (w.first().copied()?, w.get(1).copied()?);
        if h >= h0 - 1e-9 && h <= h1 + 1e-9 {
            return Some(if h1 == h0 { t0 } else { t0 + (t1 - t0) * (h - h0) / (h1 - h0) });
        }
    }
    None
}

/// `areaTarget(streams, dTmin, hDefault)`: the minimum area (m²) by vertical heat transfer between the composites; `h` defaults to 1000 W/m²K
/// per stream unless the stream gives its own.
pub fn area_target(streams: &[Stream], d_tmin: f64, h_default: f64) -> f64 {
    let Composites { hot, cold, .. } = composite_curves(streams, d_tmin);
    let hs = distinct_sorted(hot.iter().chain(cold.iter()).map(|p| p[0]).collect(), false);
    let mut area = 0.0;
    for w in hs.windows(2) {
        let (h0, h1) = (w.first().copied().unwrap_or(f64::NAN), w.get(1).copied().unwrap_or(f64::NAN));
        let q = h1 - h0;
        if q <= 0.0 {
            continue;
        }
        let (Some(th0), Some(th1), Some(tc0), Some(tc1)) = (at(&hot, h0), at(&hot, h1), at(&cold, h0), at(&cold, h1)) else { continue };
        let (d0, d1) = (th0 - tc0, th1 - tc1);
        if d0 <= 0.0 || d1 <= 0.0 {
            continue;
        }
        let lm = if (d0 - d1).abs() < 1e-9 { d0 } else { (d0 - d1) / (d0 / d1).ln() };
        // film term: sum over streams present in the interval of q_i / h_i with q_i = CP_i * dT_i
        let mut film = 0.0;
        for s in streams {
            let (lo, hi) = (min(s.ts, s.tt), max(s.ts, s.tt));
            let hot_ = s.ts > s.tt;
            let t = if hot_ { 0.5 * (th0 + th1) } else { 0.5 * (tc0 + tc1) };
            let d_t = if hot_ { (th1 - th0).abs() } else { (tc1 - tc0).abs() };
            if t >= lo - 1e-9 && t <= hi + 1e-9 {
                let h = s.h.filter(|h| *h != 0.0 && !h.is_nan()).unwrap_or(h_default);
                film += s.cp * d_t / h;
            }
        }
        area += film / lm;
    }
    area
}

/// One row of [`tradeoff`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TradeRow {
    pub d_tmin: f64,
    pub qh_min: f64,
    pub qc_min: f64,
    pub pinch_hot: f64,
    pub area: f64,
}
/// `tradeoff(streams, dTs, hDefault)`: targets over a range of ΔTmin, the trade-off between energy and area.
pub fn tradeoff(streams: &[Stream], d_ts: &[f64], h_default: f64) -> Vec<TradeRow> {
    d_ts.iter()
        .map(|&d| {
            let t = problem_table(streams, d);
            TradeRow { d_tmin: d, qh_min: t.qh_min, qc_min: t.qc_min, pinch_hot: t.pinch_hot, area: area_target(streams, d, h_default) }
        })
        .collect()
}

/// What `minUnits` returns.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MinUnits {
    pub above: f64,
    pub below: f64,
    pub total: f64,
}
/// `minUnits(streams, dTmin)`: the minimum number of units for maximum energy recovery; above and below the pinch, N streams + N utilities - 1 each.
pub fn min_units(streams: &[Stream], d_tmin: f64) -> MinUnits {
    let pt = problem_table(streams, d_tmin);
    let d = d_tmin / 2.0;
    let p = pt.pinch_shifted.unwrap_or(f64::NAN);
    let (mut above, mut below) = (0.0f64, 0.0f64);
    for s in streams {
        let hot = s.hot();
        let off = if hot { -d } else { d };
        let (a, b) = (s.ts + off, s.tt + off);
        let (hi, lo) = (max(a, b), min(a, b));
        if hi > p + 1e-9 {
            above += 1.0;
        }
        if lo < p - 1e-9 {
            below += 1.0;
        }
    }
    let u_a = above + if pt.qh_min > 1e-9 { 1.0 } else { 0.0 } - 1.0;
    let u_b = below + if pt.qc_min > 1e-9 { 1.0 } else { 0.0 } - 1.0;
    let (a, b) = (max(u_a, 0.0), max(u_b, 0.0));
    MinUnits { above: a, below: b, total: a + b }
}
