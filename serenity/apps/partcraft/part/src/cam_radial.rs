//! cam-radial.js — Radial and Spiral finishing (0.15): the stand-alone parts. [`round_area`] (centre and radii),
//! [`radial_spokes`], [`spiral_curve`] and [`cut_curve`] (the pieces of a curve that can be finished). The operations
//! themselves stand on the operation context and the drop cutter and are not here.

use crate::cam_finish::{CutDropper, thin};
use crate::i18n::t;
use crate::js;
use crate::jv;
use serde_json::Value;

type P2 = [f64; 2];
type P3 = [f64; 3];
const DEG: f64 = std::f64::consts::PI / 180.0;
/// `MAX_SPOKES`, `MAX_TURNS`.
pub const MAX_SPOKES: f64 = 20000.0;
pub const MAX_TURNS: f64 = 4000.0;

fn opt(p: &Value, k: &str) -> Option<f64> {
    match p.get(k) {
        Some(x) if !x.is_null() => jv::as_num(Some(x)),
        _ => None,
    }
}

/// Centre and radii of a Radial or Spiral operation.
#[derive(Clone, Copy, Debug)]
pub struct RoundArea {
    pub c: P2,
    pub r_in: f64,
    pub r_out: f64,
}

/// `roundArea(model, p)`: blank centre = the middle of the model's box, blank outer radius = its reach. `box_min`/`box_max`
/// are the model's box; `p` the operation's params. The error is the JS's text.
pub fn round_area(box_min: P3, box_max: P3, p: &Value) -> Result<RoundArea, String> {
    let c = [opt(p, "centerX").unwrap_or((box_min[0] + box_max[0]) / 2.0), opt(p, "centerY").unwrap_or((box_min[1] + box_max[1]) / 2.0)];
    let corners = [[box_min[0], box_min[1]], [box_max[0], box_min[1]], [box_max[0], box_max[1]], [box_min[0], box_max[1]]];
    let reach = js::max_of(corners.iter().map(|q| js::hypot2(q[0] - c[0], q[1] - c[1])));
    let r_in = js::max(0.0, opt(p, "radiusIn").unwrap_or(0.0));
    let r_out = opt(p, "radiusOut").unwrap_or(reach);
    if !(r_out > r_in + 1e-6) {
        return Err(t("mfg.round.radii", &[]));
    }
    Ok(RoundArea { c, r_in, r_out })
}

/// One spoke: its angle (degrees) and the radius it starts at.
#[derive(Clone, Copy, Debug)]
pub struct Spoke {
    pub a: f64,
    pub r0: f64,
}

/// `radialSpokes(angle, rOut, rIn, s, start, sweep)`: one spoke every `angle` degrees from `start` through `sweep`; near the
/// centre they crowd, so every second, fourth ... spoke starts farther out.
pub fn radial_spokes(angle: f64, r_out: f64, r_in: f64, s: f64, start: f64, sweep: f64) -> Result<Vec<Spoke>, String> {
    let full = sweep >= 360.0 - 1e-9;
    let nf = js::max(1.0, (sweep / angle - 1e-9).ceil());
    if nf > MAX_SPOKES {
        return Err(t("mfg.round.too_many", &[]));
    }
    let n = nf as i64;
    let step = sweep / nf;
    let count = if full { n } else { n + 1 };
    let mut out = Vec::new();
    for i in 0..count {
        let mut stride: f64 = if i == 0 { f64::INFINITY } else { (i & -i) as f64 };
        if full && i > 0 {
            while stride > 1.0 && (n as f64) % stride != 0.0 {
                stride /= 2.0;
            }
        }
        let r0 = js::max(r_in, if stride == f64::INFINITY { 0.0 } else { s / 4.0 / (step * DEG * stride) });
        if r0 < r_out - 1e-6 {
            out.push(Spoke { a: start + i as f64 * step, r0 });
        }
    }
    Ok(out)
}

/// An Archimedean spiral from rIn to rOut (`spiralCurve`): `at(u)`, the turns of the path in all, the spiral's turns.
pub struct Spiral {
    pub c: P2,
    pub r_in: f64,
    pub r_out: f64,
    pub pitch: f64,
    pub sense: f64,
    pub total: f64,
    pub turns: f64,
    head: f64,
}
impl Spiral {
    /// `radius(w)`.
    pub fn radius(&self, w: f64) -> f64 {
        if w <= self.head {
            self.r_in
        } else if w >= self.head + self.turns {
            self.r_out
        } else {
            self.r_in + (w - self.head) * self.pitch
        }
    }
    /// `at(u)`.
    pub fn at(&self, u: f64) -> P2 {
        let w = u * self.total;
        let a = self.sense * 2.0 * std::f64::consts::PI * w;
        let r = self.radius(w);
        [self.c[0] + r * a.cos(), self.c[1] + r * a.sin()]
    }
}

/// `spiralCurve(c, rIn, rOut, pitch, sense)`: `pitch` farther out each turn, with a full circle at the outer radius (and at an
/// inner one).
pub fn spiral_curve(c: P2, r_in: f64, r_out: f64, pitch: f64, sense: f64) -> Result<Spiral, String> {
    let turns = (r_out - r_in) / pitch;
    if turns > MAX_TURNS {
        return Err(t("mfg.round.too_many", &[]));
    }
    let head = if r_in > 0.0 { 1.0 } else { 0.0 };
    let total = head + turns + 1.0;
    Ok(Spiral { c, r_in, r_out, pitch, sense, total, turns, head })
}

/// `cutCurve(dr, f, n, {tol})`: the pieces of the curve f(u) -> [x, y], u in 0..1, that can be finished: `[[x, y, z] ...]`
/// each, within `tol` of the true path.
pub fn cut_curve(dr: &dyn CutDropper, f: &dyn Fn(f64) -> P2, n: f64, tol: f64) -> Vec<Vec<P3>> {
    let good = |u: f64| {
        let p = f(u);
        dr.ok(p[0], p[1])
    };
    let pt = |u: f64| -> P3 {
        let p = f(u);
        [p[0], p[1], dr.tip(p[0], p[1])]
    };
    let edge = |mut bad: f64, mut ok: f64| -> f64 {
        for _ in 0..12 {
            let m = (bad + ok) / 2.0;
            if good(m) {
                ok = m;
            } else {
                bad = m;
            }
        }
        ok
    };
    let ni = n as i64;
    let mut runs: Vec<[f64; 4]> = Vec::new();
    let mut from: i64 = -1;
    for k in 0..=ni {
        let g = good(k as f64 / n);
        if g && from < 0 {
            from = k;
        }
        if (!g || k == ni) && from >= 0 {
            let last = if g { k } else { k - 1 };
            let u0 = if from == 0 { 0.0 } else { edge((from - 1) as f64 / n, from as f64 / n) };
            let u1 = if last == ni { 1.0 } else { edge((last + 1) as f64 / n, last as f64 / n) };
            runs.push([u0, u1, from as f64, last as f64]);
            from = -1;
        }
    }
    let mut out = Vec::new();
    for [u0, u1, k0, k1] in runs {
        let mut us = vec![u0];
        let mut k = k0 as i64;
        while k <= k1 as i64 {
            let uk = k as f64 / n;
            if uk > u0 + 1e-12 && uk < u1 - 1e-12 {
                us.push(uk);
            }
            k += 1;
        }
        if u1 > u0 + 1e-12 {
            us.push(u1);
        }
        if us.len() < 2 {
            continue;
        }
        let mut line: Vec<P3> = vec![pt(u0)];
        #[allow(clippy::too_many_arguments)]
        fn rec(line: &mut Vec<P3>, pt: &dyn Fn(f64) -> P3, tol: f64, p0: P3, t0: f64, p1: P3, t1: f64, depth: i32) {
            if depth < 12 && js::hypot2(p1[0] - p0[0], p1[1] - p0[1]) > 0.02 {
                let tm = (t0 + t1) / 2.0;
                let pm = pt(tm);
                if js::hypot3(pm[0] - (p0[0] + p1[0]) / 2.0, pm[1] - (p0[1] + p1[1]) / 2.0, pm[2] - (p0[2] + p1[2]) / 2.0) > tol / 2.0 {
                    rec(line, pt, tol, p0, t0, pm, tm, depth + 1);
                    rec(line, pt, tol, pm, tm, p1, t1, depth + 1);
                    return;
                }
            }
            line.push(p1);
        }
        let mut prev = line[0];
        for k in 1..us.len() {
            let q = pt(us[k]);
            rec(&mut line, &pt, tol, prev, us[k - 1], q, us[k], 0);
            prev = q;
        }
        out.push(thin(&line, tol * 0.1));
    }
    out
}
