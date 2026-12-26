//! gear-math.js — the tooth maths of PartCraft's gears (DOM-free, 64-bit): the involute and cycloidal tooth outlines, the
//! gear's numbers ([`gear_dims`]), the shaft holes ([`bore_hole`], [`bore_loop`], [`bore_segs`]), the refusals
//! ([`gear_problem`] and one per kind), areas, racks and rings, the read-outs, the bevel, crown, worm and wheel gears, the
//! meshing pair ([`pair_plan`], the 4×4 helpers), the ratchet wheel and the face coupling.
//!
//! Parameters are the feature's JSON object (`jv::n` reads a number, NaN when absent, as JS arithmetic on `undefined`
//! does). A refusal is a [`Problem`] (`[key, vars]` in the JS). What the JS builds with a `throw` is an `Err(&'static str)`
//! carrying the `gear.err.*` word it threw. `GEAR_RACK` of shapes/parts.js is the `GEAR_RACK_*` constants here.

use crate::hardware::Problem;
use crate::js;
use crate::jv;
use serde_json::Value;

/// `GEAR_RACK` of shapes/parts.js: the basic rack's pressure angle (°), addendum, dedendum and root radius (× module).
pub const GEAR_RACK_ALPHA: f64 = 20.0;
/// `GEAR_RACK.addendum`.
pub const GEAR_RACK_ADDENDUM: f64 = 1.0;
/// `GEAR_RACK.dedendum`.
pub const GEAR_RACK_DEDENDUM: f64 = 1.25;
/// `GEAR_RACK.rootRadius`.
pub const GEAR_RACK_ROOT_RADIUS: f64 = 0.38;
/// Degrees to radians.
pub const DEG: f64 = std::f64::consts::PI / 180.0;
/// The default rolling circle of the cycloidal tooth form, in modules (a diameter of 6 m).
pub const CYC_ROLL_MODULES: f64 = 6.0;
const TAU: f64 = std::f64::consts::TAU;
const PI: f64 = std::f64::consts::PI;
/// The shaft-hole shapes.
pub const BORE_SHAPES: [&str; 4] = ["round", "d", "dd", "spline"];
/// The kinds a pair can be made of.
pub const PAIR_KINDS: [&str; 5] = ["spur", "helical", "bevel", "worm", "wheel"];
/// The kinds added in 0.14.
pub const NEW_KINDS: [&str; 4] = ["bevel", "crown", "worm", "wheel"];
/// Lead angle (°) under which a worm is said to lock itself.
pub const SELF_LOCK_DEG: f64 = 5.0;
/// `RATCHET_DEFAULTS.depth`.
pub const RATCHET_DEPTH: f64 = 3.0;
/// `RATCHET_DEFAULTS.rake`.
pub const RATCHET_RAKE: f64 = 0.0;
/// `RATCHET_DEFAULTS.tipLand`.
pub const RATCHET_TIP_LAND: f64 = 0.4;
/// `RATCHET_DEFAULTS.rootR`.
pub const RATCHET_ROOT_R: f64 = 0.5;
/// The most teeth a ratchet wheel has.
pub const RATCHET_MAX_TEETH: f64 = 200.0;
/// The depth is at most this share of the outside radius.
pub const RATCHET_DEPTH_SHARE: f64 = 0.4;

const CAP: usize = 2_000_000;

// ---------------------------------------------------------------- small helpers

fn n(p: &Value, k: &str) -> f64 {
    jv::n(p, k)
}
/// `p[k] ?? d`.
fn nd(p: &Value, k: &str, d: f64) -> f64 {
    if jv::nullish(p.get(k)) { d } else { n(p, k) }
}
/// `p[k] || 0`.
fn or0(p: &Value, k: &str) -> f64 {
    let v = n(p, k);
    if v.is_nan() || v == 0.0 { 0.0 } else { v }
}
/// `typeof v === 'number' && Number.isFinite(v) && v >= lo && v <= hi`.
fn fin(v: f64, lo: f64, hi: f64) -> bool {
    v.is_finite() && v >= lo && v <= hi
}
fn prob(key: &'static str) -> Option<Problem> {
    Some(Problem { key, vars: Vec::new() })
}
fn at2(v: &[[f64; 2]], i: usize) -> [f64; 2] {
    v.get(i).copied().unwrap_or([f64::NAN, f64::NAN])
}
fn dist(a: [f64; 2], b: [f64; 2]) -> f64 {
    js::hypot2(a[0] - b[0], a[1] - b[1])
}
fn pj(p: [f64; 2]) -> Value {
    jv::pt2(p)
}
fn pts_json(v: &[[f64; 2]]) -> Value {
    Value::Array(v.iter().map(|p| pj(*p)).collect())
}
fn floor(x: f64) -> f64 {
    x.floor()
}
fn wrap(a: f64) -> f64 {
    a - floor(a / TAU) * TAU
}
fn is_str(p: &Value, k: &str, s: &str) -> bool {
    p.get(k).and_then(Value::as_str) == Some(s)
}
fn kind_of(p: &Value) -> &str {
    p.get("kind").and_then(Value::as_str).unwrap_or("")
}
fn fixed3(v: f64) -> f64 {
    js::fixed_num(v, 3)
}

/// `inv(a) = tan a − a`.
pub fn inv(a: f64) -> f64 {
    js::tan(a) - a
}

// ---------------------------------------------------------------- the numbers of a gear

/// The numbers of a gear (`gearDims`): module, teeth, pressure angle (rad), pitch, base, tip and root radii, the tooth
/// thickness on the pitch circle `s`, the rack's addendum `ha` and dedendum `hf` (× module) and the fillet radius `rho`.
#[derive(Debug, Clone, PartialEq)]
pub struct Dims {
    /// cycloidal tooth form
    pub cyc: bool,
    /// the rolling circle's radius (0 unless cycloidal)
    pub rc: f64,
    /// module
    pub m: f64,
    /// teeth
    pub z: f64,
    /// pressure angle (rad)
    pub alpha: f64,
    /// a ring gear: the tooth SPACE shape
    pub ring: bool,
    /// pitch radius
    pub rp: f64,
    /// base radius
    pub rb: f64,
    /// tooth thickness on the pitch circle
    pub s: f64,
    /// addendum (× m)
    pub ha: f64,
    /// dedendum (× m)
    pub hf: f64,
    /// tip radius
    pub ra: f64,
    /// root radius
    pub rf: f64,
    /// root fillet radius
    pub rho: f64,
    /// `tipRadius`
    pub tip_radius: f64,
    /// `rootRadius`
    pub root_radius: f64,
}

impl Dims {
    /// The JS object, keys in its order.
    pub fn to_json(&self) -> Value {
        jv::obj(vec![
            ("cyc", Value::Bool(self.cyc)),
            ("rc", jv::num(self.rc)),
            ("m", jv::num(self.m)),
            ("z", jv::num(self.z)),
            ("alpha", jv::num(self.alpha)),
            ("ring", Value::Bool(self.ring)),
            ("rp", jv::num(self.rp)),
            ("rb", jv::num(self.rb)),
            ("s", jv::num(self.s)),
            ("ha", jv::num(self.ha)),
            ("hf", jv::num(self.hf)),
            ("ra", jv::num(self.ra)),
            ("rf", jv::num(self.rf)),
            ("rho", jv::num(self.rho)),
            ("tipRadius", jv::num(self.tip_radius)),
            ("rootRadius", jv::num(self.root_radius)),
        ])
    }
}

fn first_of(p: &Value, a: &str, b: &str) -> f64 {
    if jv::nullish(p.get(a)) { n(p, b) } else { n(p, a) }
}

/// `gearDims(p)`.
pub fn gear_dims(p: &Value) -> Dims {
    let m = first_of(p, "module", "m");
    let z = first_of(p, "teeth", "z");
    let alpha = nd(p, "pressure", GEAR_RACK_ALPHA) * DEG;
    let b = or0(p, "backlash");
    let ha = GEAR_RACK_ADDENDUM;
    let hf = GEAR_RACK_DEDENDUM;
    let rp = m * z / 2.0;
    let rb = rp * js::cos(alpha);
    let ring = is_str(p, "kind", "ring");
    let s = PI * m / 2.0 + if ring { b } else { -b };
    let cyc = is_str(p, "form", "cycloidal");
    let rc = if cyc { if n(p, "roll") > 0.0 { n(p, "roll") / 2.0 } else { CYC_ROLL_MODULES * m / 2.0 } } else { 0.0 };
    Dims {
        cyc,
        rc,
        m,
        z,
        alpha,
        ring,
        rp,
        rb,
        s,
        ha,
        hf,
        ra: if ring { rp + hf * m } else { rp + ha * m },
        rf: if ring { rp - ha * m } else { rp - hf * m },
        rho: if ring { 0.0 } else { GEAR_RACK_ROOT_RADIUS * m },
        tip_radius: rp + ha * m,
        root_radius: rp - hf * m,
    }
}

/// `halfAngle(d, r)`: half the tooth's angular thickness at radius r (r ≥ rb).
pub fn half_angle(d: &Dims, r: f64) -> f64 {
    d.s / (2.0 * d.rp) + inv(d.alpha) - inv(js::acos(js::min(1.0, d.rb / r)))
}

/// `pointRadius(d, hi)`: the radius at which the two flanks meet (η = 0), bisected; infinity when they never do below `hi`.
pub fn point_radius(d: &Dims, hi: f64) -> f64 {
    if half_angle(d, hi) >= 0.0 {
        return f64::INFINITY;
    }
    let mut hi = hi;
    let mut lo = js::max(d.rb, 1e-12) * (1.0 + 1e-12);
    for _ in 0..200 {
        let mid = (lo + hi) / 2.0;
        if half_angle(d, mid) > 0.0 {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    (lo + hi) / 2.0
}

/// `undercutLimit(alphaDeg)`: the fewest teeth a basic rack cuts without undercut.
pub fn undercut_limit(alpha_deg: f64) -> f64 {
    2.0 * GEAR_RACK_ADDENDUM / js::pow(js::sin(alpha_deg * DEG), 2.0)
}

// ---------------------------------------------------------------- the shaft hole

/// `boreShapeOf(p)`.
pub fn bore_shape_of(p: &Value) -> &'static str {
    let s = p.get("boreShape").and_then(Value::as_str).unwrap_or("");
    BORE_SHAPES.iter().find(|b| **b == s).copied().unwrap_or("round")
}
/// `splineCount(p)`: the splined bore's count (default 25).
pub fn spline_count(p: &Value) -> f64 {
    nd(p, "splines", 25.0)
}
/// `splineRootOf(p)`: the splined bore's root diameter (default 0.9 of the bore).
pub fn spline_root_of(p: &Value) -> f64 {
    if jv::nullish(p.get("splineRoot")) { 0.9 * or0(p, "bore") } else { n(p, "splineRoot") }
}
/// `splineStar(p)`: the 2N corners of a splined hole, counter-clockwise, each `[x, y, angle in [0, 2π)]`.
pub fn spline_star(p: &Value) -> Vec<[f64; 3]> {
    let nn = spline_count(p);
    let c = or0(p, "boreClear");
    let big = or0(p, "bore") / 2.0 + c;
    let r = spline_root_of(p) / 2.0 + c;
    (0..js::count(2.0 * nn, CAP))
        .map(|i| {
            let a = js::f(i) * PI / nn;
            let rr = if i % 2 == 1 { r } else { big };
            [rr * js::cos(a), rr * js::sin(a), a - floor(a / TAU) * TAU]
        })
        .collect()
}

/// The shaft hole ([`bore_hole`]).
#[derive(Debug, Clone, PartialEq)]
pub struct BoreHole {
    /// round | d | dd | spline
    pub shape: &'static str,
    /// the round radius
    pub r: f64,
    /// where the flat(s) sit on x (D and double D)
    pub xf: Option<f64>,
}
/// `boreHole(p)`.
pub fn bore_hole(p: &Value) -> BoreHole {
    let sh = bore_shape_of(p);
    let br = or0(p, "bore") / 2.0;
    if sh == "round" || !(br > 0.0) {
        return BoreHole { shape: "round", r: br, xf: None };
    }
    if sh == "spline" {
        return BoreHole { shape: "spline", r: br + or0(p, "boreClear"), xf: None };
    }
    let c = or0(p, "boreClear");
    let r = br + c;
    let xf = if sh == "d" { -br + or0(p, "flat") } else { or0(p, "flat") / 2.0 + c };
    BoreHole { shape: sh, r, xf: Some(xf) }
}

/// `boreLoop(p, res)`: the hole's outline, counter-clockwise, the flat on +x; each point `[x, y, angle in [0, 2π)]`.
pub fn bore_loop(p: &Value, res: f64) -> Vec<[f64; 3]> {
    let h = bore_hole(p);
    let nn = js::max(8.0, js::round(res));
    let pt = |r: f64, a: f64| [r * js::cos(a), r * js::sin(a), a - floor(a / TAU) * TAU];
    if h.shape == "round" {
        return (0..js::count(nn, CAP)).map(|i| pt(h.r, js::f(i) * TAU / nn)).collect();
    }
    if h.shape == "spline" {
        return spline_star(p);
    }
    let tf = js::acos(js::max(-1.0, js::min(1.0, h.xf.unwrap_or(f64::NAN) / h.r)));
    let arc = |a0: f64, a1: f64| -> Vec<[f64; 3]> {
        let mut cuts = vec![a0];
        let mut q = floor(a0 / (PI / 2.0)) + 1.0;
        while q * PI / 2.0 < a1 - 1e-12 && q < 1e6 {
            if q * PI / 2.0 > a0 + 1e-12 {
                cuts.push(q * PI / 2.0);
            }
            q += 1.0;
        }
        cuts.push(a1);
        let mut out = Vec::new();
        for w in cuts.windows(2) {
            let (c0, c1) = (w.first().copied().unwrap_or(f64::NAN), w.get(1).copied().unwrap_or(f64::NAN));
            let k = js::count(js::max(1.0, (nn * (c1 - c0) / TAU).ceil()), CAP);
            for i in 0..k {
                out.push(pt(h.r, c0 + (c1 - c0) * js::f(i) / js::f(k)));
            }
        }
        out.push(pt(h.r, a1));
        out
    };
    if h.shape == "d" {
        return arc(tf, TAU - tf);
    }
    let mut v = arc(tf, PI - tf);
    v.extend(arc(PI + tf, TAU - tf));
    v
}

/// `boreProblem(p, wallR)`: why a bore cannot be, or None.
pub fn bore_problem(p: &Value, wall_r: f64) -> Option<Problem> {
    let shape_ok = match p.get("boreShape") {
        None | Some(Value::Null) => true,
        Some(v) => v.as_str().is_some_and(|s| BORE_SHAPES.contains(&s)),
    };
    if !shape_ok {
        return prob("gear.err.bore_shape");
    }
    if !fin(nd(p, "boreClear", 0.0), 0.0, 5.0) {
        return prob("gear.err.bore_clear");
    }
    if bore_shape_of(p) == "spline" && or0(p, "bore") > 0.0 {
        let c = spline_count(p);
        if !(js::is_integer(c) && (4.0..=60.0).contains(&c)) {
            return prob("gear.err.spline_count");
        }
        let d = spline_root_of(p);
        if !(d.is_finite() && d > n(p, "bore") / 2.0 && d < n(p, "bore")) {
            return prob("gear.err.spline_root");
        }
    }
    let sh = bore_shape_of(p);
    if sh != "round" && sh != "spline" && or0(p, "bore") > 0.0 && !(fin(n(p, "flat"), 1e-6, 1e6) && n(p, "flat") < n(p, "bore")) {
        return prob("gear.err.bore_flat");
    }
    if bore_hole(p).r >= wall_r {
        return prob("gear.err.bore");
    }
    None
}

// ---------------------------------------------------------------- cycloidal flank, outline

/// `cycFlank` result: the +flank from the tip down to the root, the root angle, the tip radius and whether it is pointed.
#[derive(Debug, Clone, PartialEq)]
pub struct Flank {
    /// `[radius, angle]` points, tip → root
    pub plus: Vec<[f64; 2]>,
    /// the angle at the root
    pub phi_c: f64,
    /// the tip radius
    pub tip_r: f64,
    /// the tip was cut where the flanks meet
    pub pointed: bool,
    /// the root fillet radius used (0 for cycloidal)
    pub rho: f64,
}

/// `cycFlank(d, nF)`: the cycloidal flank, or the `gear.err.*` word it is bad with.
pub fn cyc_flank(d: &Dims, nf: usize) -> Result<Flank, &'static str> {
    let (rp, rf, rc) = (d.rp, d.rf, d.rc);
    let psi0 = d.s / (2.0 * rp);
    if !(rc > 0.0) || !(rc < rp) {
        return Err("gear.err.cyc_roll");
    }
    let ke = (rp + rc) / rc;
    let kh = (rp - rc) / rc;
    let qe = |t: f64| [(rp + rc) * js::cos(t) - rc * js::cos(ke * t), -(rp + rc) * js::sin(t) + rc * js::sin(ke * t)];
    let qh = |t: f64| [(rp - rc) * js::cos(t) + rc * js::cos(kh * t), (rp - rc) * js::sin(t) - rc * js::sin(kh * t)];
    let pt = |q: [f64; 2]| [js::hypot2(q[0], q[1]), psi0 + js::atan2(q[1], q[0])];
    let ce = (js::pow(rp + rc, 2.0) + rc * rc - d.ra * d.ra) / (2.0 * rc * (rp + rc));
    let ch = (rf * rf - js::pow(rp - rc, 2.0) - rc * rc) / (2.0 * rc * (rp - rc));
    if ce < -1.0 || ch < -1.0 {
        return Err("gear.err.cyc_reach");
    }
    let mut ta = rc / rp * js::acos(js::min(1.0, ce));
    let mut pointed = false;
    let tf = rc / rp * js::acos(js::min(1.0, ch));
    if pt(qe(ta))[1] <= 1e-9 {
        let mut lo = 0.0;
        let mut hi = ta;
        for _ in 0..200 {
            let mid = (lo + hi) / 2.0;
            if pt(qe(mid))[1] > 1e-9 {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        ta = lo;
        pointed = true;
    }
    let mut plus = Vec::new();
    let nff = js::f(nf);
    for i in 0..=nf {
        plus.push(pt(qe(ta * (1.0 - js::f(i) / nff))));
    }
    for i in 1..=nf {
        plus.push(pt(qh(tf * js::f(i) / nff)));
    }
    let phi_c = plus.last().map_or(f64::NAN, |l| l[1]);
    if !(phi_c > 0.0) || !(phi_c < PI / d.z * 0.98) {
        return Err("gear.err.cyc_root");
    }
    let tip_r = at2(&plus, 0)[0];
    Ok(Flank { plus, phi_c, tip_r, pointed, rho: 0.0 })
}

fn arc_sweep(a0: f64, a1: f64) -> f64 {
    let mut a1 = a1;
    let mut guard = 0;
    while a1 < a0 - 1e-12 && guard < 1000 {
        a1 += TAU;
        guard += 1;
    }
    if a1 - a0 > PI {
        a1 -= TAU;
    }
    a1
}

/// `plusSide(d, nF)`: points of the +side flank of an external-tooth shape from the tip down, then the radial run and the
/// fillet to the root circle; the cycloidal form throws its word.
pub fn plus_side(d: &Dims, nf: usize) -> Result<Flank, &'static str> {
    if d.cyc {
        return cyc_flank(d, nf);
    }
    let (rb, rf) = (d.rb, d.rf);
    let mut ra = d.ra;
    let mut pointed = false;
    let rt = point_radius(d, ra);
    if rt != f64::INFINITY {
        ra = rt * (1.0 + 1e-9);
        pointed = true;
    }
    let r0 = js::max(rb, rf);
    let th = |r: f64| js::sqrt(js::max(0.0, js::pow(r / rb, 2.0) - 1.0));
    let polar = |r: f64| half_angle(d, js::max(r, rb));
    let cart = |r: f64, phi: f64| [r * js::cos(phi), r * js::sin(phi)];
    let t1 = th(ra);
    let t0 = th(r0);
    let nff = js::f(nf);
    let mut flank = Vec::new();
    for i in 0..=nf {
        let t = t1 + (t0 - t1) * js::f(i) / nff;
        let r = rb * js::sqrt(1.0 + t * t);
        flank.push([r, polar(r)]);
    }
    let c_base = polar(rb);
    let half = PI / d.z;
    let mut out = flank.clone();
    let mut phi_c: Option<f64> = None;
    let mut rho = 0.0;
    let mut k = 0;
    let mut trial = d.rho;
    while k < 7 && trial > 1e-9 * d.m && !d.ring {
        let raw = js::pow(rf + trial, 2.0) - rb * rb;
        let th_t = if raw >= 0.0 { (-trial + js::sqrt(raw)) / rb } else { -1.0 };
        if th_t >= 0.0 && th_t >= t0 - 1e-12 && rb >= 0.0 {
            let mx = rb * (js::cos(th_t) + th_t * js::sin(th_t));
            let my = -rb * (js::sin(th_t) - th_t * js::cos(th_t));
            let q = [mx + trial * js::sin(th_t), my + trial * js::cos(th_t)];
            let rot = |q: [f64; 2]| {
                let (c, s) = (js::cos(c_base), js::sin(c_base));
                [q[0] * c - q[1] * s, q[0] * s + q[1] * c]
            };
            let qr = rot(q);
            let mr = rot([mx, my]);
            let phi_q = js::atan2(qr[1], qr[0]);
            if !(phi_q < half - 1e-9) {
                k += 1;
                trial /= 2.0;
                continue;
            }
            let root_pt = [qr[0] * rf / (rf + trial), qr[1] * rf / (rf + trial)];
            let a0 = js::atan2(mr[1] - qr[1], mr[0] - qr[0]);
            let a1 = arc_sweep(a0, js::atan2(root_pt[1] - qr[1], root_pt[0] - qr[0]));
            out = Vec::new();
            for i in 0..=nf {
                let t = t1 + (th_t - t1) * js::f(i) / nff;
                let r = rb * js::sqrt(1.0 + t * t);
                out.push([r, polar(r)]);
            }
            let na = js::count(js::max(3.0, ((a1 - a0).abs() / (TAU / 48.0)).ceil()), CAP);
            for i in 1..=na {
                let a = a0 + (a1 - a0) * js::f(i) / js::f(na);
                let qq = [qr[0] + trial * js::cos(a), qr[1] + trial * js::sin(a)];
                out.push([js::hypot2(qq[0], qq[1]), js::atan2(qq[1], qq[0])]);
            }
            if let Some(l) = out.last_mut() {
                *l = [rf, js::atan2(root_pt[1], root_pt[0])];
            }
            phi_c = Some(js::atan2(root_pt[1], root_pt[0]));
            rho = trial;
            break;
        }
        if th_t < 0.0 && rb >= rf {
            let phi_q = c_base + js::asin(trial / (rf + trial));
            if !(phi_q < half - 1e-9) {
                k += 1;
                trial /= 2.0;
                continue;
            }
            let q = cart(rf + trial, phi_q);
            let tl = cart(js::sqrt(rf * rf + 2.0 * rf * trial), c_base);
            let root_pt = cart(rf, phi_q);
            let a0 = js::atan2(tl[1] - q[1], tl[0] - q[0]);
            let a1 = arc_sweep(a0, js::atan2(root_pt[1] - q[1], root_pt[0] - q[0]));
            out = flank.clone();
            if js::sqrt(rf * rf + 2.0 * rf * trial) < rb - 1e-12 * rb {
                out.push([js::sqrt(rf * rf + 2.0 * rf * trial), c_base]);
            }
            let na = js::count(js::max(3.0, ((a1 - a0).abs() / (TAU / 48.0)).ceil()), CAP);
            for i in 1..=na {
                let a = a0 + (a1 - a0) * js::f(i) / js::f(na);
                let qq = [q[0] + trial * js::cos(a), q[1] + trial * js::sin(a)];
                out.push([js::hypot2(qq[0], qq[1]), js::atan2(qq[1], qq[0])]);
            }
            if let Some(l) = out.last_mut() {
                *l = [rf, phi_q];
            }
            phi_c = Some(phi_q);
            rho = trial;
            break;
        }
        k += 1;
        trial /= 2.0;
    }
    let phi_c = match phi_c {
        Some(v) => v,
        None => {
            if rb > rf {
                out.push([rf, c_base]);
            }
            if rb > rf { c_base } else { polar(rf) }
        }
    };
    Ok(Flank { plus: out, phi_c, tip_r: ra, pointed, rho })
}

/// A bevel gear's planar section (`bev` of `outline`): the teeth to draw and the map from (radius, angle) to a point.
pub struct Bev<'a> {
    /// the number of teeth drawn
    pub count: f64,
    /// `map(r, phi) → [x, y]`
    pub map: &'a dyn Fn(f64, f64) -> [f64; 2],
}

/// `outline(d, n, bev)`: the outline of an external gear (or a ring gear's tooth-space shape) as one counter-clockwise polygon.
pub fn outline(d: &Dims, nf: usize, bev: Option<&Bev>) -> Result<Vec<[f64; 2]>, &'static str> {
    let fl = plus_side(d, nf)?;
    let (plus, phi_c, tip_r) = (&fl.plus, fl.phi_c, fl.tip_r);
    let tip_eta = at2(plus, 0)[1];
    let pitch = TAU / d.z;
    let mut pts = Vec::new();
    let step = TAU / js::max(96.0, 6.0 * js::f(nf));
    let tip_arc = js::count(js::max(2.0, (2.0 * tip_eta / step).ceil()), CAP);
    let root_arc = |a: f64, b: f64| js::count(js::max(1.0, ((b - a) / step).ceil()), CAP);
    let polar_pt = |r: f64, phi: f64| match bev {
        Some(b) => (b.map)(r, phi),
        None => [r * js::cos(phi), r * js::sin(phi)],
    };
    let kn = bev.map_or(d.z, |b| b.count);
    let mut k = 0.0;
    while k < kn && k < 5.0e6 {
        let base = k * pitch;
        for i in (0..plus.len()).rev() {
            let q = at2(plus, i);
            pts.push(polar_pt(q[0], base - q[1]));
        }
        for i in 1..tip_arc {
            pts.push(polar_pt(tip_r, base - tip_eta + 2.0 * tip_eta * js::f(i) / js::f(tip_arc)));
        }
        for i in 0..plus.len() {
            let q = at2(plus, i);
            pts.push(polar_pt(q[0], base + q[1]));
        }
        let a = base + phi_c;
        let b = base + pitch - phi_c;
        let nr = root_arc(a, b);
        for i in 1..nr {
            pts.push(polar_pt(d.rf, a + (b - a) * js::f(i) / js::f(nr)));
        }
        k += 1.0;
    }
    Ok(pts)
}

/// `outlineInfo(d)`: what `outline()` built: whether the tip was pointed, the fillet radius used and the tip radius.
pub fn outline_info(d: &Dims) -> Result<(bool, f64, f64), &'static str> {
    let f = plus_side(d, 4)?;
    Ok((f.pointed, f.rho, f.tip_r))
}

/// `area(poly)`: polygon area (shoelace).
pub fn area(poly: &[[f64; 2]]) -> f64 {
    let len = poly.len();
    let mut s = 0.0;
    for i in 0..len {
        let a = at2(poly, i);
        let b = at2(poly, (i + 1) % len);
        s += a[0] * b[1] - b[0] * a[1];
    }
    s / 2.0
}

/// `gauss(f, a, b, parts)`: Gauss–Legendre 16 points on [a, b], composite over `parts` panels.
fn gauss(f: &dyn Fn(f64) -> f64, a: f64, b: f64, parts: usize) -> f64 {
    const X: [f64; 8] = [
        0.095_012_509_837_637_4,
        0.281_603_550_779_258_9,
        0.458_016_777_657_227_4,
        0.617_876_244_402_643_3,
        0.755_404_408_355_003,
        0.865_631_202_387_831_8,
        0.944_575_023_073_232_6,
        0.989_400_934_991_649_9,
    ];
    const W: [f64; 8] = [
        0.189_450_610_455_068_5,
        0.182_603_415_044_923_6,
        0.169_156_519_395_002_5,
        0.149_595_988_816_576_7,
        0.124_628_971_255_533_9,
        0.095_158_511_682_492_8,
        0.062_253_523_938_647_9,
        0.027_152_459_411_754_1,
    ];
    let pf = js::f(parts);
    let mut s = 0.0;
    for p in 0..parts {
        let lo = a + (b - a) * js::f(p) / pf;
        let hi = a + (b - a) * (js::f(p) + 1.0) / pf;
        let c = (lo + hi) / 2.0;
        let h = (hi - lo) / 2.0;
        for (x, w) in X.iter().zip(W.iter()) {
            s += w * h * (f(c + h * x) + f(c - h * x));
        }
    }
    s
}

/// `areaClosed(d)`: the exact area of an external gear's outline with no root fillet.
pub fn area_closed(d: &Dims) -> f64 {
    let (rb, rf) = (d.rb, d.rf);
    let mut ra = d.ra;
    let rt = point_radius(d, ra);
    if rt != f64::INFINITY {
        ra = rt;
    }
    let r0 = js::max(rb, rf);
    let mut tooth = gauss(&|r| 2.0 * half_angle(d, r) * r, r0, ra, 64);
    if rb > rf {
        tooth += half_angle(d, rb) * (rb * rb - rf * rf);
    }
    PI * rf * rf + d.z * tooth
}

// ---------------------------------------------------------------- rack and ring

/// `rackCyc(p)`: a cycloidal rack's rolling circle radius and roll angles; `bad` is a problem word.
#[derive(Debug, Clone, PartialEq)]
pub struct RackCyc {
    /// rolling circle radius
    pub rc: f64,
    /// roll angle reaching the tip (NaN where the JS leaves it undefined)
    pub ta: f64,
    /// roll angle reaching the root
    pub tf: f64,
    /// the problem word
    pub bad: Option<&'static str>,
}
/// `rackCyc(p)`.
pub fn rack_cyc(p: &Value) -> RackCyc {
    let m = n(p, "module");
    let rc = if n(p, "roll") > 0.0 { n(p, "roll") / 2.0 } else { CYC_ROLL_MODULES * m / 2.0 };
    let ha = GEAR_RACK_ADDENDUM * m;
    let hf = GEAR_RACK_DEDENDUM * m;
    let s = PI * m / 2.0 - or0(p, "backlash");
    if ha > 2.0 * rc || hf > 2.0 * rc {
        return RackCyc { rc, ta: f64::NAN, tf: f64::NAN, bad: Some("gear.err.cyc_reach") };
    }
    let ta = js::acos(1.0 - ha / rc);
    let tf = js::acos(1.0 - hf / rc);
    if !(s / 2.0 - rc * (ta - js::sin(ta)) > 0.02 * m) {
        return RackCyc { rc, ta, tf, bad: Some("gear.err.cyc_root") };
    }
    RackCyc { rc, ta, tf, bad: None }
}

/// The outline of one rack ([`rack_outline`]).
#[derive(Debug, Clone, PartialEq)]
pub struct RackOutline {
    /// counter-clockwise polygon, the pitch line at y = 0, tooth tips up, centred on x = 0
    pub poly: Vec<[f64; 2]>,
    /// length
    pub length: f64,
    /// tip y
    pub tip_y: f64,
    /// root y
    pub root_y: f64,
    /// base y
    pub base_y: f64,
}
/// `rackOutline(p)`.
pub fn rack_outline(p: &Value) -> RackOutline {
    let m = n(p, "module");
    let nt = n(p, "teeth");
    let a = n(p, "pressure") * DEG;
    let b = or0(p, "backlash");
    let ha = GEAR_RACK_ADDENDUM * m;
    let hf = GEAR_RACK_DEDENDUM * m;
    let pitch = PI * m;
    let s = pitch / 2.0 - b;
    let ta = js::tan(a);
    let length = nt * pitch;
    let x0 = -length / 2.0;
    let base = -hf - n(p, "rim");
    let mut pts = vec![[x0, base], [x0 + length, base], [x0 + length, -hf]];
    let rcy = if is_str(p, "form", "cycloidal") { Some(rack_cyc(p)) } else { None };
    let mut k = nt - 1.0;
    while k >= 0.0 && k > nt - 5.0e6 {
        let c = x0 + (k + 0.5) * pitch;
        if let Some(r) = &rcy {
            let nf = 12usize;
            let f = |t: f64| r.rc * (t - js::sin(t));
            let g = |t: f64| r.rc * (1.0 - js::cos(t));
            let nff = js::f(nf);
            for i in 0..=nf {
                let t = r.tf * (1.0 - js::f(i) / nff);
                pts.push([c + s / 2.0 + f(t), -g(t)]);
            }
            for i in 1..=nf {
                let t = r.ta * js::f(i) / nff;
                pts.push([c + s / 2.0 - f(t), g(t)]);
            }
            for i in (0..=nf).rev() {
                let t = r.ta * js::f(i) / nff;
                pts.push([c - s / 2.0 + f(t), g(t)]);
            }
            for i in 1..=nf {
                let t = r.tf * js::f(i) / nff;
                pts.push([c - s / 2.0 - f(t), -g(t)]);
            }
        } else {
            pts.push([c + s / 2.0 + hf * ta, -hf]);
            pts.push([c + s / 2.0 - ha * ta, ha]);
            pts.push([c - s / 2.0 + ha * ta, ha]);
            pts.push([c - s / 2.0 - hf * ta, -hf]);
        }
        k -= 1.0;
    }
    pts.push([x0, -hf]);
    RackOutline { poly: pts, length, tip_y: ha, root_y: -hf, base_y: base }
}

/// `rackArea(p)`: the exact area of a rack.
pub fn rack_area(p: &Value) -> f64 {
    let m = n(p, "module");
    let nt = n(p, "teeth");
    let ta = js::tan(n(p, "pressure") * DEG);
    let b = or0(p, "backlash");
    let (ha, hf) = (GEAR_RACK_ADDENDUM, GEAR_RACK_DEDENDUM);
    let s = PI * m / 2.0 - b;
    nt * PI * m * n(p, "rim") + nt * (ha + hf) * m * (s + (hf - ha) * m * ta)
}

/// The ring gear's outline ([`ring_outline`]).
#[derive(Debug, Clone)]
pub struct RingOutline {
    /// the outer circle (counter-clockwise)
    pub outer: Vec<[f64; 2]>,
    /// the space shape (the hole)
    pub hole: Vec<[f64; 2]>,
    /// outer radius
    pub ro: f64,
    /// the numbers
    pub d: Dims,
}
/// `ringOutline(p, n, segments)`.
pub fn ring_outline(p: &Value, nf: usize, segments: f64) -> Result<RingOutline, &'static str> {
    let d = gear_dims(p);
    let ro = d.rp + d.hf * n(p, "module") + n(p, "rim");
    let k = js::max(24.0, segments);
    let kk = js::count(k, CAP);
    let outer = (0..kk).map(|i| [ro * js::cos(TAU * js::f(i) / k), ro * js::sin(TAU * js::f(i) / k)]).collect();
    let hole = outline(&d, nf, None)?;
    Ok(RingOutline { outer, hole, ro, d })
}

/// `twistOf(d, width, helixDeg)`: the twist (rad) of a helical tooth over the face width on the pitch circle.
pub fn twist_of(d: &Dims, width: f64, helix_deg: f64) -> f64 {
    width * js::tan(helix_deg * DEG) / d.rp
}

/// `gearReadout(p, mateTeeth)`: pitch, tip, root and base diameters, normal module and pressure angle, undercut limit,
/// pointed, tooth thickness and, for a mate, centre distance, ratio, turn and contact ratio.
pub fn gear_readout(p: &Value, mate_teeth: f64) -> Result<Value, &'static str> {
    let d = gear_dims(p);
    let kind = kind_of(p);
    let helixed = kind == "helical" || kind == "herringbone";
    let beta = if helixed { n(p, "helix") * DEG } else { 0.0 };
    let ring = kind == "ring";
    let lim = undercut_limit(n(p, "pressure"));
    let mut pointed = false;
    if kind != "ring" && kind != "rack" {
        pointed = outline_info(&d)?.0;
    }
    let mut mate = Value::Null;
    if mate_teeth > 0.0 && kind != "rack" {
        let mut q = p.clone();
        jv::set(&mut q, "teeth", jv::num(mate_teeth));
        jv::set(&mut q, "kind", Value::String("spur".into()));
        let d2 = gear_dims(&q);
        let centre = if ring { (d.rp - d2.rp).abs() } else { d.rp + d2.rp };
        let g1 = js::sqrt(js::max(0.0, js::pow(d.rp + d.ha * d.m, 2.0) - js::pow(d.rb, 2.0)));
        let g2 = js::sqrt(js::max(0.0, js::pow(d2.rp + d2.ha * d2.m, 2.0) - js::pow(d2.rb, 2.0)));
        mate = jv::obj(vec![
            ("teeth", jv::num(mate_teeth)),
            ("centre", jv::num(centre)),
            ("ratio", jv::num(if ring { n(p, "teeth") / mate_teeth } else { mate_teeth / n(p, "teeth") })),
            (
                "turn",
                jv::num(if ring {
                    0.0
                } else if mate_teeth % 2.0 == 0.0 {
                    180.0 / mate_teeth
                } else {
                    0.0
                }),
            ),
            ("contact", if ring { Value::Null } else { jv::num((g1 + g2 - centre * js::sin(d.alpha)) / (PI * d.m * js::cos(d.alpha))) }),
        ]);
    }
    Ok(jv::obj(vec![
        ("pitch", jv::num(2.0 * d.rp)),
        ("tip", jv::num(if ring { 2.0 * (d.rp - d.ha * d.m) } else { 2.0 * d.tip_radius })),
        ("root", jv::num(if ring { 2.0 * (d.rp + d.hf * d.m) } else { 2.0 * d.root_radius })),
        ("base", jv::num(2.0 * d.rb)),
        ("normalModule", jv::num(d.m * js::cos(beta))),
        ("normalPressure", jv::num(js::atan(js::tan(d.alpha) * js::cos(beta)) / DEG)),
        ("undercutLimit", jv::num(lim)),
        ("undercut", Value::Bool(kind != "ring" && kind != "rack" && n(p, "teeth") < lim)),
        ("pointed", Value::Bool(pointed)),
        ("toothThickness", jv::num(if d.ring { PI * d.m - d.s } else { d.s })),
        ("mate", mate),
    ]))
}

// ---------------------------------------------------------------- the problem of a gear

/// `gearProblem(p)`: the one thing wrong with the numbers, or None.
pub fn gear_problem(p: &Value) -> Option<Problem> {
    match kind_of(p) {
        "bevel" => return bevel_problem(p),
        "crown" => return crown_problem(p),
        "worm" => return worm_problem(p),
        "wheel" => return wheel_problem(p),
        "ratchet" => return ratchet_problem(p),
        _ => {}
    }
    let m = n(p, "module");
    let z = n(p, "teeth");
    let kind = kind_of(p);
    let form_ok = match p.get("form") {
        None => true,
        Some(v) => v.as_str().is_some_and(|s| s == "involute" || s == "cycloidal"),
    };
    if !form_ok {
        return prob("gear.err.form");
    }
    if !fin(nd(p, "roll", 0.0), 0.0, 1e6) {
        return prob("gear.err.cyc_roll");
    }
    if is_str(p, "form", "cycloidal") && kind == "ring" {
        return prob("gear.err.cyc_kind");
    }
    if !fin(m, 1e-3, 1e3) {
        return prob("gear.err.module");
    }
    if !(js::is_integer(z) && (3.0..=2000.0).contains(&z)) {
        return prob("gear.err.teeth");
    }
    if !fin(n(p, "pressure"), 5.0, 35.0) {
        return prob("gear.err.pressure");
    }
    if !fin(n(p, "width"), 1e-6, 1e6) {
        return prob("gear.err.width");
    }
    if !fin(nd(p, "backlash", 0.0), 0.0, m * 0.5) {
        return prob("gear.err.backlash");
    }
    if (kind == "helical" || kind == "herringbone") && !fin(n(p, "helix"), 0.5, 45.0) {
        return prob("gear.err.helix");
    }
    let d = gear_dims(p);
    if kind == "ring" {
        if !(z >= 20.0) {
            return prob("gear.err.ring_teeth");
        }
        if !fin(n(p, "rim"), 1e-3, 1e6) {
            return prob("gear.err.rim");
        }
        if !(d.rb < d.rp - d.ha * m) {
            return prob("gear.err.ring_base");
        }
    } else if kind == "rack" {
        if !fin(n(p, "rim"), 1e-3, 1e6) {
            return prob("gear.err.rim");
        }
        if is_str(p, "form", "cycloidal") {
            if let Some(b) = rack_cyc(p).bad {
                return prob(b);
            }
        }
    } else {
        if !(d.rf > 0.0) {
            return prob("gear.err.root");
        }
        if d.cyc {
            if let Err(b) = cyc_flank(&d, 4) {
                return prob(b);
            }
        }
        if !fin(nd(p, "bore", 0.0), 0.0, 1e6) || !(or0(p, "bore") / 2.0 < d.rf * 0.98) {
            return prob("gear.err.bore");
        }
        if let Some(bp) = bore_problem(p, d.rf * 0.98) {
            return Some(bp);
        }
    }
    if kind != "rack" && !(d.s > 0.05 * m) {
        return prob("gear.err.thin");
    }
    None
}

// ---------------------------------------------------------------- bevel and crown

/// The numbers of a bevel gear (`bevelDims`).
#[derive(Debug, Clone, PartialEq)]
pub struct BevelDims {
    /// module at the large end
    pub m: f64,
    /// teeth
    pub z: f64,
    /// the mate's teeth
    pub z2: f64,
    /// shaft angle (rad)
    pub sigma: f64,
    /// pitch cone angle (rad)
    pub delta: f64,
    /// the mate's pitch cone angle
    pub delta2: f64,
    /// cos δ
    pub cd: f64,
    /// sin δ
    pub sd: f64,
    /// cone distance
    pub r: f64,
    /// widest face
    pub f_max: f64,
    /// face width used
    pub f: f64,
    /// the width was clamped
    pub clamped: bool,
    /// `H`
    pub h: f64,
    /// the pitch point's height above the apex
    pub z_p: f64,
    /// scale at the small end
    pub scale_top: f64,
    /// pitch radius
    pub rp: f64,
    /// equivalent teeth
    pub zv: f64,
    /// the equivalent gear
    pub vd: Dims,
    /// outside diameter
    pub od: f64,
    /// the mate's pitch point height
    pub z_p2: f64,
}
/// `bevelDims(p)`.
pub fn bevel_dims(p: &Value) -> BevelDims {
    let m = n(p, "module");
    let z = n(p, "teeth");
    let z2 = n(p, "mate");
    let sg = nd(p, "shaft", 90.0) * DEG;
    let dl = js::atan2(js::sin(sg), z2 / z + js::cos(sg));
    let dl2 = sg - dl;
    let cd = js::cos(dl);
    let sd = js::sin(dl);
    let r = m * z / (2.0 * sd);
    let f_max = r / 3.0;
    let f = js::min(n(p, "width"), f_max);
    let rp = m * z / 2.0;
    let zv = z / cd;
    let q = jv::obj(vec![
        ("module", jv::num(m)),
        ("teeth", jv::num(zv)),
        ("pressure", p.get("pressure").cloned().unwrap_or(Value::Null)),
        ("backlash", jv::num(or0(p, "backlash"))),
    ]);
    let vd = gear_dims(&q);
    BevelDims {
        m,
        z,
        z2,
        sigma: sg,
        delta: dl,
        delta2: dl2,
        cd,
        sd,
        r,
        f_max,
        f,
        clamped: n(p, "width") > f_max * (1.0 + 1e-12),
        h: f * cd,
        z_p: r * cd,
        scale_top: 1.0 - f / r,
        rp,
        zv,
        vd,
        od: m * z + 2.0 * m * cd,
        z_p2: r * js::cos(dl2),
    }
}
/// `bevelMap(b)`: the planar section's map from (radius, angle) of the equivalent gear to a point.
pub fn bevel_map(b: &BevelDims) -> impl Fn(f64, f64) -> [f64; 2] + '_ {
    move |r: f64, phi: f64| {
        let u = r - b.vd.rp;
        let rho = b.rp + u * b.cd;
        let zz = b.z_p - u * b.sd;
        let k = b.z_p / zz;
        let a = phi / b.cd;
        [rho * k * js::cos(a), rho * k * js::sin(a)]
    }
}
/// `bevelOutline(p, nF)`.
pub fn bevel_outline(p: &Value, nf: usize) -> Result<Vec<[f64; 2]>, &'static str> {
    let b = bevel_dims(p);
    let map = bevel_map(&b);
    outline(&b.vd, nf, Some(&Bev { count: n(p, "teeth"), map: &map }))
}
/// `bevelRootR(b)`: the radius of the root circle's section at the large end.
pub fn bevel_root_r(b: &BevelDims) -> f64 {
    bevel_map(b)(b.vd.rf, 0.0)[0]
}
/// `bevelProblem(p)`.
pub fn bevel_problem(p: &Value) -> Option<Problem> {
    if !fin(n(p, "module"), 1e-3, 1e3) {
        return prob("gear.err.module");
    }
    let (t, mt) = (n(p, "teeth"), n(p, "mate"));
    if !(js::is_integer(t) && (6.0..=2000.0).contains(&t)) {
        return prob("gear.err.teeth");
    }
    if !(js::is_integer(mt) && (6.0..=2000.0).contains(&mt)) {
        return prob("gear.err.bevel_mate");
    }
    if !fin(n(p, "pressure"), 5.0, 35.0) {
        return prob("gear.err.pressure");
    }
    if !fin(n(p, "width"), 1e-6, 1e6) {
        return prob("gear.err.width");
    }
    if !fin(nd(p, "backlash", 0.0), 0.0, n(p, "module") * 0.5) {
        return prob("gear.err.backlash");
    }
    if !fin(nd(p, "shaft", 90.0), 20.0, 160.0) {
        return prob("gear.err.bevel_shaft");
    }
    if is_str(p, "form", "cycloidal") {
        return prob("gear.err.cyc_kind");
    }
    let b = bevel_dims(p);
    if !(b.delta > DEG && b.delta < 89.0 * DEG && b.delta2 > DEG && b.delta2 < 89.0 * DEG) {
        return prob("gear.err.bevel_cone");
    }
    if !(b.vd.rf > 0.0) {
        return prob("gear.err.root");
    }
    if !(b.vd.s > 0.05 * b.m) {
        return prob("gear.err.thin");
    }
    if !fin(nd(p, "bore", 0.0), 0.0, 1e6) {
        return prob("gear.err.bore");
    }
    let wall = bevel_root_r(&b) * (1.0 - b.f / b.r) * 0.98;
    bore_problem(p, wall)
}
/// `bevelReadout(p)`.
pub fn bevel_readout(p: &Value) -> Result<Value, &'static str> {
    let b = bevel_dims(p);
    Ok(jv::obj(vec![
        ("delta", jv::num(b.delta / DEG)),
        ("delta2", jv::num(b.delta2 / DEG)),
        ("R", jv::num(b.r)),
        ("od", jv::num(b.od)),
        ("pitch", jv::num(b.m * b.z)),
        ("F", jv::num(b.f)),
        ("Fmax", jv::num(b.f_max)),
        ("clamped", Value::Bool(b.clamped)),
        ("ratio", jv::num(b.z2 / b.z)),
        ("apex", jv::num(b.z_p)),
        ("pointed", Value::Bool(outline_info(&b.vd)?.0)),
        ("undercut", Value::Bool(b.zv < undercut_limit(n(p, "pressure")))),
        ("zv", jv::num(b.zv)),
    ]))
}

/// `crownAsFace(p)`: a crown gear as the face-coupling numbers `faceDims` takes.
pub fn crown_as_face(p: &Value) -> Value {
    let m = n(p, "module");
    let a = n(p, "pressure") * DEG;
    let b = or0(p, "backlash");
    let ha = GEAR_RACK_ADDENDUM * m;
    let hf = GEAR_RACK_DEDENDUM * m;
    let ro = m * n(p, "teeth") / 2.0;
    let s = PI * m / 2.0 - b;
    let f = js::min(n(p, "width"), ro / 3.0);
    let mut o = jv::obj(vec![
        ("teeth", jv::num(n(p, "teeth"))),
        ("outer", jv::num(2.0 * ro)),
        ("inner", jv::num(2.0 * (ro - f))),
        ("tooth", jv::num(2.0 * n(p, "pressure"))),
        ("crest", jv::num(s - 2.0 * ha * js::tan(a))),
        ("rootflat", jv::num(PI * m - s - 2.0 * hf * js::tan(a))),
        ("base", jv::num(nd(p, "base", 4.0))),
        ("clearance", jv::num(0.0)),
        ("mating", Value::Bool(false)),
        ("kr", jv::num(hf / (ha + hf))),
        ("bore", jv::num(or0(p, "bore"))),
    ]);
    for k in ["boreShape", "flat", "boreClear"] {
        if let Some(v) = p.get(k) {
            jv::set(&mut o, k, v.clone());
        }
    }
    jv::set(&mut o, "clamped", Value::Bool(n(p, "width") > ro / 3.0 * (1.0 + 1e-12)));
    o
}
/// `crownProblem(p)`.
pub fn crown_problem(p: &Value) -> Option<Problem> {
    if !fin(n(p, "module"), 1e-3, 1e3) {
        return prob("gear.err.module");
    }
    let t = n(p, "teeth");
    if !(js::is_integer(t) && (12.0..=2000.0).contains(&t)) {
        return prob("gear.err.crown_teeth");
    }
    let mt = n(p, "mate");
    if !(p.get("mate").is_none() || (js::is_integer(mt) && (0.0..=2000.0).contains(&mt))) {
        return prob("gear.err.crown_pinion");
    }
    if !fin(n(p, "pressure"), 5.0, 35.0) {
        return prob("gear.err.pressure");
    }
    if !fin(n(p, "width"), 1e-6, 1e6) {
        return prob("gear.err.width");
    }
    if !fin(nd(p, "backlash", 0.0), 0.0, n(p, "module") * 0.5) {
        return prob("gear.err.backlash");
    }
    if !fin(nd(p, "base", 4.0), 1e-6, 1e5) {
        return prob("gear.err.face_base");
    }
    if is_str(p, "form", "cycloidal") {
        return prob("gear.err.cyc_kind");
    }
    let ff = crown_as_face(p);
    if !(n(&ff, "crest") >= 0.0) {
        return prob("gear.err.crown_pointed");
    }
    if !fin(nd(p, "bore", 0.0), 0.0, 1e5) || !(or0(p, "bore") < n(&ff, "inner")) {
        return prob("gear.err.face_bore");
    }
    if let Some(bp) = bore_problem(p, n(&ff, "inner") / 2.0) {
        return if bp.key == "gear.err.bore" { prob("gear.err.face_bore") } else { Some(bp) };
    }
    let d = face_dims(&ff);
    if !(d.q > 1e-9) || !(d.wb > 1e-9 && d.hc > 1e-9) {
        return prob("gear.err.face_flank");
    }
    None
}
/// `crownReadout(p)`.
pub fn crown_readout(p: &Value) -> Value {
    let ff = crown_as_face(p);
    let d = face_dims(&ff);
    let m = n(p, "module");
    let mate = n(p, "mate");
    jv::obj(vec![
        ("pitch", jv::num(m * n(p, "teeth"))),
        ("inner", jv::num(n(&ff, "inner"))),
        ("F", jv::num((n(&ff, "outer") - n(&ff, "inner")) / 2.0)),
        ("clamped", ff.get("clamped").cloned().unwrap_or(Value::Null)),
        ("ratio", if mate > 0.0 { jv::num(n(p, "teeth") / mate) } else { Value::Null }),
        ("pinion", if mate > 0.0 { jv::num(m * mate) } else { Value::Null }),
        ("axisAbove", if mate > 0.0 { jv::num(d.a + m * mate / 2.0) } else { Value::Null }),
        ("hOut", jv::num(d.h_out)),
        ("step", jv::num(d.step)),
        ("apex", jv::num(d.a)),
    ])
}

// ---------------------------------------------------------------- worm and wheel

/// The numbers of a worm (`wormDims`).
#[derive(Debug, Clone, PartialEq)]
pub struct WormDims {
    /// axial module
    pub m: f64,
    /// starts
    pub z1: f64,
    /// pitch diameter
    pub dw: f64,
    /// pitch radius
    pub rp: f64,
    /// addendum
    pub ha: f64,
    /// dedendum
    pub hf: f64,
    /// tip radius
    pub ra: f64,
    /// root radius
    pub rf: f64,
    /// pressure angle (rad)
    pub alpha: f64,
    /// tan α
    pub tan: f64,
    /// lead
    pub l: f64,
    /// lead angle (rad)
    pub gamma: f64,
    /// thread thickness on the pitch circle
    pub s: f64,
}
/// `wormDims(p)`.
pub fn worm_dims(p: &Value) -> WormDims {
    let m = n(p, "module");
    let z1 = nd(p, "starts", 1.0);
    let dw = nd(p, "wormDia", 20.0);
    let al = n(p, "pressure") * DEG;
    let b = or0(p, "backlash");
    let rp = dw / 2.0;
    let ha = GEAR_RACK_ADDENDUM * m;
    let hf = GEAR_RACK_DEDENDUM * m;
    let l = z1 * PI * m;
    WormDims {
        m,
        z1,
        dw,
        rp,
        ha,
        hf,
        ra: rp + ha,
        rf: rp - hf,
        alpha: al,
        tan: js::tan(al),
        l,
        gamma: js::atan2(z1 * m, dw),
        s: PI * m / 2.0 - b,
    }
}
/// `wormEta(d, r)`: half angle (rad) of the worm's section square to its axis, at radius r.
pub fn worm_eta(d: &WormDims, r: f64) -> f64 {
    (d.s / 2.0 - (r - d.rp) * d.tan) * TAU / d.l
}
/// `wormOutline(p, nF)`: the section of a worm square to its axis, counter-clockwise: z1 lobes.
pub fn worm_outline(p: &Value, nf: usize) -> Vec<[f64; 2]> {
    let d = worm_dims(p);
    let pitch = TAU / d.z1;
    let step = TAU / 192.0;
    let pp = |r: f64, a: f64| [r * js::cos(a), r * js::sin(a)];
    let e_t = worm_eta(&d, d.ra);
    let e_r = worm_eta(&d, d.rf);
    let tip_arc = js::count(js::max(2.0, (2.0 * e_t / step).ceil()), CAP);
    let root_arc = js::count(js::max(1.0, ((pitch - 2.0 * e_r) / step).ceil()), CAP);
    let nff = js::f(nf);
    let rr = |i: usize| d.rf + (d.ra - d.rf) * js::f(i) / nff;
    let mut pts = Vec::new();
    let mut k = 0.0;
    while k < d.z1 && k < 5.0e6 {
        let base = k * pitch;
        for i in 0..=nf {
            pts.push(pp(rr(i), base - worm_eta(&d, rr(i))));
        }
        for i in 1..tip_arc {
            pts.push(pp(d.ra, base - e_t + 2.0 * e_t * js::f(i) / js::f(tip_arc)));
        }
        for i in (0..=nf).rev() {
            pts.push(pp(rr(i), base + worm_eta(&d, rr(i))));
        }
        for i in 1..root_arc {
            pts.push(pp(d.rf, base + e_r + (pitch - 2.0 * e_r) * js::f(i) / js::f(root_arc)));
        }
        k += 1.0;
    }
    pts
}
fn worm_common(p: &Value) -> Option<Problem> {
    if !fin(n(p, "module"), 1e-3, 1e3) {
        return prob("gear.err.module");
    }
    let st = nd(p, "starts", 1.0);
    if !(js::is_integer(st) && (1.0..=4.0).contains(&st)) {
        return prob("gear.err.worm_starts");
    }
    let wd = nd(p, "wormDia", 20.0);
    if !fin(wd, 1e-3, 1e6) || !(wd > 3.0 * n(p, "module")) {
        return prob("gear.err.worm_dia");
    }
    if !fin(n(p, "pressure"), 5.0, 35.0) {
        return prob("gear.err.pressure");
    }
    if !fin(n(p, "width"), 1e-6, 1e6) {
        return prob("gear.err.width");
    }
    if !fin(nd(p, "backlash", 0.0), 0.0, n(p, "module") * 0.5) {
        return prob("gear.err.backlash");
    }
    if is_str(p, "form", "cycloidal") {
        return prob("gear.err.cyc_kind");
    }
    if !(p.get("hand").is_none() || is_str(p, "hand", "right") || is_str(p, "hand", "left")) {
        return prob("gear.err.worm_hand");
    }
    None
}
/// `wormProblem(p)`.
pub fn worm_problem(p: &Value) -> Option<Problem> {
    if let Some(c) = worm_common(p) {
        return Some(c);
    }
    let mt = n(p, "mate");
    if !(p.get("mate").is_none() || (js::is_integer(mt) && (0.0..=2000.0).contains(&mt))) {
        return prob("gear.err.worm_wheel");
    }
    let d = worm_dims(p);
    if !(d.rf > 0.0) {
        return prob("gear.err.root");
    }
    if !(worm_eta(&d, d.ra) > 0.02 * TAU / d.l * d.m) || !(worm_eta(&d, d.rf) < PI / d.z1 * 0.98) {
        return prob("gear.err.worm_thread");
    }
    if !fin(nd(p, "bore", 0.0), 0.0, 1e6) {
        return prob("gear.err.bore");
    }
    bore_problem(p, d.rf * 0.98)
}
/// `wheelSpec(p)`: the wheel as the helical gear it is (the lead angle as its helix angle).
pub fn wheel_spec(p: &Value) -> Value {
    let mut o = p.clone();
    jv::set(&mut o, "kind", Value::String("helical".into()));
    jv::set(&mut o, "helix", jv::num(worm_dims(p).gamma / DEG));
    jv::del(&mut o, "form");
    jv::del(&mut o, "roll");
    let hand = if jv::truthy(p.get("hand")) { p.get("hand").cloned().unwrap_or(Value::Null) } else { Value::String("right".into()) };
    jv::set(&mut o, "hand", hand);
    o
}
/// The rim's throat of a wheel.
#[derive(Debug, Clone, PartialEq)]
pub struct Throat {
    /// tube radius
    pub t: f64,
    /// centre distance
    pub a: f64,
    /// the rim's edge height
    pub edge: f64,
    /// the tip at mid-width
    pub mid: f64,
}
/// The wheel's numbers (`wheelDims`).
#[derive(Debug, Clone)]
pub struct WheelDims {
    /// the helical gear the wheel is
    pub spec: Value,
    /// its numbers (tip drawn out to the rim's edge with a throat)
    pub d: Dims,
    /// the worm's numbers
    pub w: WormDims,
    /// centre distance
    pub a: f64,
    /// the throat, when there is one
    pub throat: Option<Throat>,
}
/// `wheelDims(p)`.
pub fn wheel_dims(p: &Value) -> WheelDims {
    let sp = wheel_spec(p);
    let mut d = gear_dims(&sp);
    let w = worm_dims(p);
    let a = (w.dw + n(p, "module") * n(p, "teeth")) / 2.0;
    let mut throat = None;
    if or0(p, "throat") > 0.0 {
        let t = n(p, "throat");
        let half = n(p, "width") / 2.0;
        let edge = a - js::sqrt(js::max(0.0, t * t - half * half));
        throat = Some(Throat { t, a, edge, mid: a - t });
        d.ra = js::max(d.ra, edge);
    }
    WheelDims { spec: sp, d, w, a, throat }
}
/// `wheelProblem(p)`.
pub fn wheel_problem(p: &Value) -> Option<Problem> {
    if let Some(c) = worm_common(p) {
        return Some(c);
    }
    let t = n(p, "teeth");
    if !(js::is_integer(t) && (6.0..=2000.0).contains(&t)) {
        return prob("gear.err.teeth");
    }
    if !fin(nd(p, "throat", 0.0), 0.0, 1e6) {
        return prob("gear.err.throat");
    }
    let w = worm_dims(p);
    let sp = wheel_spec(p);
    if !fin(n(&sp, "helix"), 0.5, 45.0) {
        return prob("gear.err.worm_lead");
    }
    if or0(p, "throat") > 0.0 {
        let m = n(p, "module");
        let a = (w.dw + m * t) / 2.0;
        let rpw = m * t / 2.0;
        let lo = a - rpw - GEAR_RACK_ADDENDUM * m;
        let hi = a - rpw;
        let th = n(p, "throat");
        if !(th > n(p, "width") / 2.0) || !(th >= lo - 1e-9) || !(th <= hi + 1e-9) {
            return Some(Problem {
                key: "gear.err.throat",
                vars: vec![("lo", Value::String(js::num_str(fixed3(lo)))), ("hi", Value::String(js::num_str(fixed3(hi))))],
            });
        }
    }
    gear_problem(&sp)
}
/// `wormReadout(p)`: read-out of a worm or a wheel with its partner's tooth count.
pub fn worm_readout(p: &Value) -> Value {
    let w = worm_dims(p);
    let zw = if is_str(p, "kind", "wheel") { n(p, "teeth") } else { n(p, "mate") };
    let m = n(p, "module");
    jv::obj(vec![
        ("pitch", jv::num(w.dw)),
        ("tip", jv::num(2.0 * w.ra)),
        ("root", jv::num(2.0 * w.rf)),
        ("lead", jv::num(w.l)),
        ("gamma", jv::num(w.gamma / DEG)),
        ("ratio", if zw > 0.0 { jv::num(zw / w.z1) } else { Value::Null }),
        ("centre", if zw > 0.0 { jv::num((w.dw + m * zw) / 2.0) } else { Value::Null }),
        ("selfLock", Value::Bool(w.gamma / DEG < SELF_LOCK_DEG)),
        ("wheelPitch", if zw > 0.0 { jv::num(m * zw) } else { Value::Null }),
    ])
}

// ---------------------------------------------------------------- the pair

/// A 4×4 rigid transform, column-major.
pub type Mat = [f64; 16];
const MAT_I: Mat = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];
fn mg(a: &Mat, i: usize) -> f64 {
    a.get(i).copied().unwrap_or(f64::NAN)
}
/// `matMul(A, B)`.
pub fn mat_mul(a: &Mat, b: &Mat) -> Mat {
    let mut o = [0.0; 16];
    for c in 0..4 {
        for r in 0..4 {
            for k in 0..4 {
                if let Some(x) = o.get_mut(c * 4 + r) {
                    *x += mg(a, k * 4 + r) * mg(b, c * 4 + k);
                }
            }
        }
    }
    o
}
/// `matRigidInv(A)`.
pub fn mat_rigid_inv(a: &Mat) -> Mat {
    let mut o = MAT_I;
    for c in 0..3 {
        for r in 0..3 {
            if let Some(x) = o.get_mut(c * 4 + r) {
                *x = mg(a, r * 4 + c);
            }
        }
    }
    for r in 0..3 {
        let v = -(mg(&o, r) * mg(a, 12) + mg(&o, 4 + r) * mg(a, 13) + mg(&o, 8 + r) * mg(a, 14));
        if let Some(x) = o.get_mut(12 + r) {
            *x = v;
        }
    }
    o
}
/// `matRotZ(deg)`.
pub fn mat_rot_z(deg: f64) -> Mat {
    let (c, s) = (js::cos(deg * DEG), js::sin(deg * DEG));
    [c, s, 0.0, 0.0, -s, c, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0]
}
/// `matTransZ(z)`.
pub fn mat_trans_z(z: f64) -> Mat {
    let mut o = MAT_I;
    if let Some(x) = o.get_mut(14) {
        *x = z;
    }
    o
}
fn mat_json(m: &Mat) -> Value {
    jv::nums(m)
}
/// `spec.k = v` where an `undefined` value leaves the key out of the JSON.
fn set_or_del(o: &mut Value, k: &str, v: Option<&Value>) {
    match v {
        Some(x) => jv::set(o, k, x.clone()),
        None => jv::del(o, k),
    }
}
fn jmod(a: f64, nn: f64) -> f64 {
    ((a % nn) + nn) % nn
}

/// `pairPlan(f)`: everything about the second body of a pair, or None when the kind has no pair: `{spec, M, centre,
/// ratio, …}` (or `{problem}`). Backlash b is shared: each body gets b / 2.
pub fn pair_plan(f: &Value) -> Option<Value> {
    if !jv::truthy(f.get("pair")) || !PAIR_KINDS.contains(&kind_of(f)) {
        return None;
    }
    let b2 = or0(f, "backlash") / 2.0;
    let m = n(f, "module");
    let id = match f.get("id") {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(x)) => js::num_str(x.as_f64().unwrap_or(f64::NAN)),
        None => "undefined".to_string(),
        Some(Value::Null) => "null".to_string(),
        Some(v) => jv::stringify(v),
    };
    let mut base = f.clone();
    jv::set(&mut base, "pair", Value::Bool(false));
    jv::set(&mut base, "backlash", jv::num(b2));
    jv::set(&mut base, "id", Value::String(format!("{id}.b")));
    let kind = kind_of(f);
    let at = |i: usize| jv::arr(f.get("at")).get(i).and_then(|v| jv::as_num(Some(v))).unwrap_or(f64::NAN);
    let problem = |k: &'static str| Some(jv::obj(vec![("problem", Value::Array(vec![Value::String(k.into())]))]));
    if kind == "spur" || kind == "helical" {
        let z2 = n(f, "mate");
        if !(js::is_integer(z2) && (3.0..=2000.0).contains(&z2)) {
            return problem("gear.err.pair_mate");
        }
        let d1 = gear_dims(f);
        let mut q = f.clone();
        jv::set(&mut q, "teeth", jv::num(z2));
        let d2 = gear_dims(&q);
        let a = d1.rp + d2.rp;
        let ang = or0(f, "angle") * DEG;
        let mut spec = base;
        jv::set(&mut spec, "teeth", jv::num(z2));
        set_or_del(&mut spec, "mate", f.get("teeth"));
        if kind == "helical" {
            jv::set(&mut spec, "hand", Value::String(if is_str(f, "hand", "left") { "right" } else { "left" }.into()));
        }
        jv::set(&mut spec, "at", jv::nums(&[at(0) + a * js::cos(ang), at(1) + a * js::sin(ang)]));
        jv::set(&mut spec, "angle", jv::num(or0(f, "angle") + if z2 % 2.0 == 0.0 { 180.0 / z2 } else { 0.0 }));
        return Some(jv::obj(vec![("spec", spec), ("M", Value::Null), ("centre", jv::num(a)), ("ratio", jv::num(z2 / n(f, "teeth")))]));
    }
    if kind == "bevel" {
        let b = bevel_dims(f);
        let s = b.sigma;
        let (ss, cs) = (js::sin(s), js::cos(s));
        let x2 = [-cs, 0.0, -ss];
        let y2 = [0.0, -1.0, 0.0];
        let u2 = [-ss, 0.0, cs];
        let apex = [0.0, 0.0, b.z_p];
        let o = [apex[0] - b.z_p2 * u2[0], apex[1] - b.z_p2 * u2[1], apex[2] - b.z_p2 * u2[2]];
        let r: Mat = [x2[0], x2[1], x2[2], 0.0, y2[0], y2[1], y2[2], 0.0, u2[0], u2[1], u2[2], 0.0, o[0], o[1], o[2], 1.0];
        let mut spec = base;
        set_or_del(&mut spec, "teeth", f.get("mate"));
        set_or_del(&mut spec, "mate", f.get("teeth"));
        jv::set(&mut spec, "width", jv::num(b.f));
        let mm = mat_mul(&r, &mat_rot_z(180.0 / n(f, "mate")));
        return Some(jv::obj(vec![
            ("spec", spec),
            ("M", mat_json(&mm)),
            ("centre", Value::Null),
            ("ratio", jv::num(n(f, "mate") / n(f, "teeth"))),
            ("apex", jv::num(b.z_p)),
        ]));
    }
    // worm (this body is the worm) or wheel (this body is the wheel)
    let w = worm_dims(f);
    let is_worm = kind == "worm";
    let zw = if is_worm { n(f, "mate") } else { n(f, "teeth") };
    if !(js::is_integer(zw) && (6.0..=2000.0).contains(&zw)) {
        return problem("gear.err.pair_wheel");
    }
    let a = (w.dw + m * zw) / 2.0;
    let rpw = m * zw / 2.0;
    let rt = rpw + w.ha;
    let rtw = w.ra;
    let wheel_w = if is_worm { js::max(3.0 * m, 0.75 * w.dw) } else { n(f, "width") };
    let worm_l = if is_worm { n(f, "width") } else { 2.0 * js::sqrt(js::max(0.0, rt * rt - js::pow(a - rtw, 2.0))) + 2.0 * PI * m };
    let zc = worm_l / 2.0;
    let hs = if is_str(f, "hand", "left") { -1.0 } else { 1.0 };
    let tw = wheel_w * js::tan(w.gamma) / rpw;
    let theta0 = hs * tw / 2.0;
    let period = TAU / zw;
    let psi = jmod((0.5 * PI * m - zc) / rpw - theta0, period) / DEG;
    let rel: Mat = [-1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, a, 0.0, zc, 1.0];
    let mw = mat_mul(&rel, &mat_mul(&mat_rot_z(psi), &mat_trans_z(-wheel_w / 2.0)));
    if is_worm {
        let mut spec = base;
        jv::set(&mut spec, "kind", Value::String("wheel".into()));
        jv::set(&mut spec, "teeth", jv::num(zw));
        jv::set(&mut spec, "mate", jv::num(0.0));
        jv::set(&mut spec, "width", jv::num(wheel_w));
        jv::set(&mut spec, "throat", jv::num(0.0));
        jv::set(&mut spec, "starts", jv::num(w.z1));
        return Some(jv::obj(vec![
            ("spec", spec),
            ("M", mat_json(&mw)),
            ("centre", jv::num(a)),
            ("ratio", jv::num(zw / w.z1)),
            ("wheelW", jv::num(wheel_w)),
        ]));
    }
    let mut spec = base;
    jv::set(&mut spec, "kind", Value::String("worm".into()));
    set_or_del(&mut spec, "teeth", f.get("teeth"));
    set_or_del(&mut spec, "mate", f.get("teeth"));
    jv::set(&mut spec, "width", jv::num(worm_l));
    jv::set(&mut spec, "starts", jv::num(w.z1));
    Some(jv::obj(vec![
        ("spec", spec),
        ("M", mat_json(&mat_rigid_inv(&mw))),
        ("centre", jv::num(a)),
        ("ratio", jv::num(zw / w.z1)),
        ("wormL", jv::num(worm_l)),
    ]))
}

// ---------------------------------------------------------------- the ratchet wheel

/// `ratchetNums(p)`: the numbers of a ratchet wheel.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ratchet {
    /// outside radius
    pub ro: f64,
    /// teeth
    pub n: f64,
    /// tooth depth
    pub h: f64,
    /// rake (rad)
    pub g: f64,
    /// tip land
    pub land: f64,
    /// root fillet radius typed
    pub r: f64,
}
/// `ratchetNums(p)`.
pub fn ratchet_nums(p: &Value) -> Ratchet {
    Ratchet {
        ro: n(p, "outer") / 2.0,
        n: n(p, "teeth"),
        h: nd(p, "depth", RATCHET_DEPTH),
        g: nd(p, "rake", RATCHET_RAKE) * DEG,
        land: nd(p, "tipLand", RATCHET_TIP_LAND),
        r: nd(p, "rootR", RATCHET_ROOT_R),
    }
}

fn rot_pt(pt: [f64; 2], a: f64) -> [f64; 2] {
    [pt[0] * js::cos(a) - pt[1] * js::sin(a), pt[0] * js::sin(a) + pt[1] * js::cos(a)]
}

/// `ratchetTooth(q, r, res)`: the tooth at tip 0 for a fillet radius r, or None when it does not fit.
pub fn ratchet_tooth(q: &Ratchet, r: f64, res: f64) -> Option<Vec<[f64; 2]>> {
    let Ratchet { ro, n: nt, h, g, land, .. } = *q;
    let rr = ro - h;
    let pitch = TAU / nt;
    let beta = land / (2.0 * ro);
    if !(2.0 * beta < pitch * (1.0 - 1e-6)) || !(rr > 0.0) {
        return None;
    }
    let p = [ro * js::cos(beta), ro * js::sin(beta)];
    let er = [js::cos(beta), js::sin(beta)];
    let et = [-er[1], er[0]];
    let d = [-js::cos(g) * er[0] - js::sin(g) * et[0], -js::cos(g) * er[1] - js::sin(g) * et[1]];
    let nn = [js::cos(g) * et[0] - js::sin(g) * er[0], js::cos(g) * et[1] - js::sin(g) * er[1]];
    let p0 = [p[0] + r * nn[0], p[1] + r * nn[1]];
    let pd = p0[0] * d[0] + p0[1] * d[1];
    let disc = pd * pd - (js::pow(p0[0], 2.0) + js::pow(p0[1], 2.0) - js::pow(rr + r, 2.0));
    if !(disc >= 0.0) {
        return None;
    }
    let tt = -pd - js::sqrt(disc);
    if !(tt > 0.02 * h) {
        return None;
    }
    let c = [p0[0] + tt * d[0], p0[1] + tt * d[1]];
    let a_pt = [ro * js::cos(pitch - beta), ro * js::sin(pitch - beta)];
    let th_a = pitch - beta;
    let th_t = js::atan2(c[1], c[0]);
    let th_u = th_a - js::acos(js::min(1.0, rr / ro));
    if !(th_t < th_a - 1e-9) {
        return None;
    }
    let a_f = js::atan2(-nn[1], -nn[0]);
    let a_t = th_t + PI;
    let arc_step = TAU / js::max(48.0, res);
    let ring_step = TAU / js::max(96.0, 2.0 * res);
    let mut pts: Vec<[f64; 2]> = Vec::new();
    let tip_arc = if land > 0.0 { js::count(js::max(1.0, (2.0 * beta / ring_step).ceil()), CAP) } else { 0 };
    for i in 0..tip_arc {
        let a = -beta + 2.0 * beta * js::f(i) / js::f(tip_arc);
        pts.push([ro * js::cos(a), ro * js::sin(a)]);
    }
    pts.push(p);
    let fillet_arc = |pts: &mut Vec<[f64; 2]>, from: f64, sweep: f64| {
        let k = js::count(js::max(1.0, (sweep / arc_step - 1e-9).ceil()), CAP);
        for i in 1..=k {
            let a = from - sweep * js::f(i) / js::f(k);
            pts.push([c[0] + r * js::cos(a), c[1] + r * js::sin(a)]);
        }
    };
    pts.push([p[0] + tt * d[0], p[1] + tt * d[1]]);
    let sweep_t = wrap(a_f - a_t);
    if th_u > th_t + 1e-9 {
        if r > 0.0 && sweep_t > 1e-9 {
            fillet_arc(&mut pts, a_f, sweep_t);
        }
        let k = js::count(js::max(1.0, ((th_u - th_t) / ring_step).ceil()), CAP);
        for i in 1..=k {
            let a = th_t + (th_u - th_t) * js::f(i) / js::f(k);
            pts.push([rr * js::cos(a), rr * js::sin(a)]);
        }
    } else if r > 0.0 {
        let vx = a_pt[0] - c[0];
        let vy = a_pt[1] - c[1];
        let dd = js::hypot2(vx, vy);
        if !(dd > r) {
            return None;
        }
        let u = [vx / dd, vy / dd];
        let mut w = [-u[1], u[0]];
        if w[0] * c[0] + w[1] * c[1] > 0.0 {
            w = [-w[0], -w[1]];
        }
        let cc = r / dd;
        let s = js::sqrt(1.0 - cc * cc);
        let sp = [c[0] + r * (cc * u[0] + s * w[0]), c[1] + r * (cc * u[1] + s * w[1])];
        let sweep_s = wrap(a_f - js::atan2(sp[1] - c[1], sp[0] - c[0]));
        if !(sweep_s < PI * 1.5) || !(js::atan2(sp[1], sp[0]) < th_a) {
            return None;
        }
        if sweep_t > 1e-9 && sweep_s > sweep_t + 1e-9 {
            fillet_arc(&mut pts, a_f, sweep_t);
            fillet_arc(&mut pts, a_f - sweep_t, sweep_s - sweep_t);
        } else {
            fillet_arc(&mut pts, a_f, sweep_s);
        }
    }
    let mut out: Vec<[f64; 2]> = Vec::new();
    for pt in pts {
        if out.last().is_none_or(|l| dist(pt, *l) > 1e-9 * ro) {
            out.push(pt);
        }
    }
    if out.last().is_some_and(|l| dist(*l, a_pt) <= 1e-9 * ro) {
        out.pop();
    }
    if ratchet_clean(&out, a_pt, pitch) { Some(out) } else { None }
}

/// `ratchetClean(tooth, end, pitch)`: does this tooth's outline stay clear of itself and the two beside it?
fn ratchet_clean(tooth: &[[f64; 2]], end: [f64; 2], pitch: f64) -> bool {
    let mut line: Vec<[f64; 2]> = tooth.to_vec();
    line.push(end);
    let m = tooth.len();
    let side = |a: [f64; 2], b: [f64; 2], c: [f64; 2]| (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
    for k in [-1.0_f64, 0.0, 1.0] {
        let other: Vec<[f64; 2]> = if k != 0.0 { line.iter().map(|p| rot_pt(*p, k * pitch)).collect() } else { line.clone() };
        for i in 0..m {
            for j in 0..m {
                let gap = k * js::f(m) + js::f(j) - js::f(i);
                if gap.abs() <= 1.0 {
                    continue;
                }
                let (a, b, c, d) = (at2(&line, i), at2(&line, i + 1), at2(&other, j), at2(&other, j + 1));
                if side(a, b, c) * side(a, b, d) < 0.0 && side(c, d, a) * side(c, d, b) < 0.0 {
                    return false;
                }
            }
        }
    }
    true
}

/// `ratchetFillet(q, res)`: the root fillet really drawn; None = not even a sharp root fits.
pub fn ratchet_fillet(q: &Ratchet, res: f64) -> Option<f64> {
    if ratchet_tooth(q, q.r, res).is_some() {
        return Some(q.r);
    }
    ratchet_tooth(q, 0.0, res)?;
    let mut lo = 0.0;
    let mut hi = q.r;
    for _ in 0..40 {
        let mid = (lo + hi) / 2.0;
        if ratchet_tooth(q, mid, res).is_some() {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    Some(if lo > 1e-6 * q.ro { lo } else { 0.0 })
}

/// `ratchetOutline(p, res)`: the wheel's outline as one counter-clockwise polygon (None when no fillet fits).
pub fn ratchet_outline(p: &Value, res: f64) -> Option<Vec<[f64; 2]>> {
    let q = ratchet_nums(p);
    let r = ratchet_fillet(&q, res)?;
    let tooth = ratchet_tooth(&q, r, res)?;
    let pitch = TAU / q.n;
    let mut pts = Vec::new();
    let mut k = 0.0;
    while k < q.n && k < 5.0e6 {
        let (c, s) = (js::cos(k * pitch), js::sin(k * pitch));
        for [x, y] in &tooth {
            pts.push([x * c - y * s, x * s + y * c]);
        }
        k += 1.0;
    }
    if is_str(p, "hand", "left") {
        return Some(pts);
    }
    Some(pts.into_iter().map(|[x, y]| [x, -y]).rev().collect())
}

fn seg_line(a: [f64; 2], b: [f64; 2], id: &str) -> Value {
    jv::obj(vec![("type", Value::String("line".into())), ("a", pj(a)), ("b", pj(b)), ("id", Value::String(id.into()))])
}
fn seg_arc(c: [f64; 2], rad: f64, a0: f64, sweep: f64, id: &str) -> Value {
    let polar = |a: f64| [c[0] + rad * js::cos(a), c[1] + rad * js::sin(a)];
    jv::obj(vec![
        ("type", Value::String("arc".into())),
        ("c", pj(c)),
        ("r", jv::num(rad)),
        ("a", pj(polar(a0))),
        ("mid", pj(polar(a0 + sweep / 2.0))),
        ("b", pj(polar(a0 + sweep))),
        ("id", Value::String(id.into())),
    ])
}
fn seg_pt(v: &Value, k: &str) -> [f64; 2] {
    let a = jv::arr(v.get(k));
    let g = |i: usize| a.get(i).and_then(|x| jv::as_num(Some(x))).unwrap_or(f64::NAN);
    [g(0), g(1)]
}

/// `ratchetSegs(p)`: the same outline as exact pieces (`{type:'line'|'arc', …, id}`), counter-clockwise, closed.
pub fn ratchet_segs(p: &Value) -> Option<Vec<Value>> {
    let q = ratchet_nums(p);
    let r = ratchet_fillet(&q, 64.0)?;
    let Ratchet { ro, n: nt, h, g, land, .. } = q;
    let rr = ro - h;
    let pitch = TAU / nt;
    let beta = land / (2.0 * ro);
    let pp = [ro * js::cos(beta), ro * js::sin(beta)];
    let er = [js::cos(beta), js::sin(beta)];
    let et = [-er[1], er[0]];
    let d = [-js::cos(g) * er[0] - js::sin(g) * et[0], -js::cos(g) * er[1] - js::sin(g) * et[1]];
    let nn = [js::cos(g) * et[0] - js::sin(g) * er[0], js::cos(g) * et[1] - js::sin(g) * er[1]];
    let p0 = [pp[0] + r * nn[0], pp[1] + r * nn[1]];
    let pd = p0[0] * d[0] + p0[1] * d[1];
    let disc = pd * pd - (js::pow(p0[0], 2.0) + js::pow(p0[1], 2.0) - js::pow(rr + r, 2.0));
    let tt = -pd - js::sqrt(disc);
    let c = [p0[0] + tt * d[0], p0[1] + tt * d[1]];
    let a_pt = [ro * js::cos(pitch - beta), ro * js::sin(pitch - beta)];
    let th_a = pitch - beta;
    let th_t = js::atan2(c[1], c[0]);
    let th_u = th_a - js::acos(js::min(1.0, rr / ro));
    let a_f = js::atan2(-nn[1], -nn[0]);
    let a_t = th_t + PI;
    let sweep_t = wrap(a_f - a_t);
    let polar = |cc: [f64; 2], rad: f64, a: f64| [cc[0] + rad * js::cos(a), cc[1] + rad * js::sin(a)];
    let mut tooth: Vec<Value> = Vec::new();
    if land > 0.0 {
        tooth.push(seg_arc([0.0, 0.0], ro, -beta, 2.0 * beta, "tip"));
    }
    let foot = [pp[0] + tt * d[0], pp[1] + tt * d[1]];
    tooth.push(seg_line(pp, foot, "flank"));
    if th_u > th_t + 1e-9 {
        if r > 0.0 && sweep_t > 1e-9 {
            tooth.push(seg_arc(c, r, a_f, -sweep_t, "fillet"));
        }
        tooth.push(seg_arc([0.0, 0.0], rr, th_t, th_u - th_t, "root"));
        tooth.push(seg_line(polar([0.0, 0.0], rr, th_u), a_pt, "back"));
    } else if r > 0.0 {
        let vx = a_pt[0] - c[0];
        let vy = a_pt[1] - c[1];
        let dd = js::hypot2(vx, vy);
        let u = [vx / dd, vy / dd];
        let mut w = [-u[1], u[0]];
        if w[0] * c[0] + w[1] * c[1] > 0.0 {
            w = [-w[0], -w[1]];
        }
        let cc = r / dd;
        let s = js::sqrt(1.0 - cc * cc);
        let sp = [c[0] + r * (cc * u[0] + s * w[0]), c[1] + r * (cc * u[1] + s * w[1])];
        let sweep_s = wrap(a_f - js::atan2(sp[1] - c[1], sp[0] - c[0]));
        tooth.push(seg_arc(c, r, a_f, -sweep_s, "fillet"));
        tooth.push(seg_line(sp, a_pt, "back"));
    } else {
        tooth.push(seg_line(foot, a_pt, "back"));
    }
    let mut all: Vec<Value> = Vec::new();
    let mut k = 0.0;
    while k < nt && k < 5.0e6 {
        for s in &tooth {
            let mut o = jv::obj(vec![
                ("type", s.get("type").cloned().unwrap_or(Value::Null)),
                ("a", pj(rot_pt(seg_pt(s, "a"), k * pitch))),
                ("b", pj(rot_pt(seg_pt(s, "b"), k * pitch))),
                ("id", Value::String(format!("{}:{}", jv::s(s, "id"), js::num_str(k)))),
            ]);
            if jv::s(s, "type") == "arc" {
                jv::set(&mut o, "c", pj(rot_pt(seg_pt(s, "c"), k * pitch)));
                jv::set(&mut o, "r", jv::num(n(s, "r")));
                jv::set(&mut o, "mid", pj(rot_pt(seg_pt(s, "mid"), k * pitch)));
            }
            all.push(o);
        }
        k += 1.0;
    }
    let m = all.len();
    let starts: Vec<[f64; 2]> = all.iter().map(|s| seg_pt(s, "a")).collect();
    for (i, s) in all.iter_mut().enumerate() {
        jv::set(s, "b", pj(at2(&starts, (i + 1) % m)));
    }
    if is_str(p, "hand", "left") {
        return Some(all);
    }
    let fl = |pt: [f64; 2]| [pt[0], -pt[1]];
    Some(
        all.iter()
            .map(|s| {
                let mut o = s.clone();
                jv::set(&mut o, "a", pj(fl(seg_pt(s, "b"))));
                jv::set(&mut o, "b", pj(fl(seg_pt(s, "a"))));
                if jv::s(s, "type") == "arc" {
                    jv::set(&mut o, "c", pj(fl(seg_pt(s, "c"))));
                    jv::set(&mut o, "mid", pj(fl(seg_pt(s, "mid"))));
                }
                o
            })
            .rev()
            .collect(),
    )
}

/// `boreSegs(p)`: the shaft hole as exact pieces, counter-clockwise, the flat on +x (None when there is no hole).
pub fn bore_segs(p: &Value) -> Option<Vec<Value>> {
    let h = bore_hole(p);
    if !(h.r > 0.0) {
        return None;
    }
    if h.shape == "round" {
        return Some(vec![jv::obj(vec![
            ("type", Value::String("circle".into())),
            ("c", pj([0.0, 0.0])),
            ("r", jv::num(h.r)),
            ("id", Value::String("bore".into())),
        ])]);
    }
    if h.shape == "spline" {
        let s = spline_star(p);
        let len = s.len();
        let g = |i: usize| s.get(i).map_or([f64::NAN, f64::NAN], |q| [q[0], q[1]]);
        return Some((0..len).map(|i| seg_line(g(i), g((i + 1) % len), &format!("bore{i}"))).collect());
    }
    let pt = |a: f64| [h.r * js::cos(a), h.r * js::sin(a)];
    let tf = js::acos(js::max(-1.0, js::min(1.0, h.xf.unwrap_or(f64::NAN) / h.r)));
    let arc = |a0: f64, a1: f64, id: &str| {
        jv::obj(vec![
            ("type", Value::String("arc".into())),
            ("c", pj([0.0, 0.0])),
            ("r", jv::num(h.r)),
            ("a", pj(pt(a0))),
            ("mid", pj(pt((a0 + a1) / 2.0))),
            ("b", pj(pt(a1))),
            ("id", Value::String(id.into())),
        ])
    };
    if h.shape == "d" {
        let a = arc(tf, TAU - tf, "bore");
        let line = seg_line(seg_pt(&a, "b"), seg_pt(&a, "a"), "boreflat");
        return Some(vec![a, line]);
    }
    let a1 = arc(tf, PI - tf, "bore");
    let a2 = arc(PI + tf, TAU - tf, "bore2");
    let l1 = seg_line(seg_pt(&a1, "b"), seg_pt(&a2, "a"), "boreflat2");
    let l2 = seg_line(seg_pt(&a2, "b"), seg_pt(&a1, "a"), "boreflat");
    Some(vec![a1, l1, a2, l2])
}

/// `ratchetProblem(p)`: why a ratchet wheel cannot be, or None.
pub fn ratchet_problem(p: &Value) -> Option<Problem> {
    if !fin(n(p, "outer"), 1e-3, 1e5) {
        return prob("gear.err.ratchet_size");
    }
    let t = n(p, "teeth");
    if !(js::is_integer(t) && (3.0..=RATCHET_MAX_TEETH).contains(&t)) {
        return Some(Problem { key: "gear.err.ratchet_teeth", vars: vec![("max", jv::num(RATCHET_MAX_TEETH))] });
    }
    if !fin(n(p, "width"), 1e-6, 1e6) {
        return prob("gear.err.width");
    }
    let q = ratchet_nums(p);
    let most = fixed3(RATCHET_DEPTH_SHARE * q.ro);
    if !(fin(q.h, 1e-6, 1e5) && q.h <= RATCHET_DEPTH_SHARE * q.ro * (1.0 + 1e-12)) {
        return Some(Problem { key: "gear.err.ratchet_depth", vars: vec![("max", jv::num(most))] });
    }
    if !fin(nd(p, "rake", 0.0), -10.0, 30.0) {
        return prob("gear.err.ratchet_rake");
    }
    if !fin(q.land, 0.0, 1e4) || !fin(q.r, 0.0, 1e4) {
        return prob("gear.err.ratchet_size");
    }
    if !fin(nd(p, "bore", 0.0), 0.0, 1e6) || !(or0(p, "bore") / 2.0 < (q.ro - q.h) * 0.98) {
        return Some(Problem { key: "gear.err.ratchet_bore", vars: vec![("root", jv::num(fixed3(2.0 * (q.ro - q.h))))] });
    }
    if let Some(bp) = bore_problem(p, (q.ro - q.h) * 0.98) {
        return Some(bp);
    }
    if p.get("hand").is_some() && !is_str(p, "hand", "right") && !is_str(p, "hand", "left") {
        return prob("gear.err.ratchet_size");
    }
    if ratchet_fillet(&q, 64.0).is_some() {
        return None;
    }
    let mut nn = q.n - 1.0;
    while nn >= 3.0 {
        if ratchet_tooth(&Ratchet { n: nn, ..q }, 0.0, 64.0).is_some() {
            return Some(Problem { key: "gear.err.ratchet_fit", vars: vec![("z", jv::num(q.n)), ("max", jv::num(nn))] });
        }
        nn -= 1.0;
    }
    prob("gear.err.ratchet_shape")
}

/// `ratchetReadout(p, res)`.
pub fn ratchet_readout(p: &Value, res: f64) -> Value {
    let q = ratchet_nums(p);
    let used = ratchet_fillet(&q, res);
    jv::obj(vec![
        ("pitchTip", jv::num(TAU * q.ro / q.n)),
        ("step", jv::num(360.0 / q.n)),
        ("root", jv::num(2.0 * (q.ro - q.h))),
        ("rootR", used.map_or(Value::Null, jv::num)),
        ("rootClamped", Value::Bool(used.is_some_and(|u| u < q.r - 1e-9))),
    ])
}

/// `kindReadout(p)`: one read-out for any kind the panel shows (the old kinds keep [`gear_readout`]); None for those.
pub fn kind_readout(p: &Value) -> Result<Option<Value>, &'static str> {
    let kind = kind_of(p);
    let tag = |k: &str, v: Value| {
        let mut o = jv::obj(vec![("kind", Value::String(k.into()))]);
        if let Value::Object(m) = v {
            for (key, x) in m {
                jv::set(&mut o, &key, x);
            }
        }
        o
    };
    Ok(match kind {
        "bevel" => Some(tag("bevel", bevel_readout(p)?)),
        "crown" => Some(tag("crown", crown_readout(p))),
        "worm" | "wheel" => Some(tag(kind, worm_readout(p))),
        "ratchet" => Some(tag("ratchet", ratchet_readout(p, 64.0))),
        _ => None,
    })
}

// ---------------------------------------------------------------- the face coupling

/// The numbers of a face coupling (`faceDims`).
#[derive(Debug, Clone, PartialEq)]
pub struct FaceDims {
    /// teeth
    pub n: f64,
    /// pitch angle
    pub phi: f64,
    /// share of the height below the pitch plane
    pub kr: f64,
    /// half a pitch for the mating disc
    pub shift: f64,
    /// outer radius
    pub ro: f64,
    /// inner radius
    pub ri: f64,
    /// bore radius
    pub rb: f64,
    /// base thickness
    pub b: f64,
    /// tan of half the tooth angle
    pub tan_h: f64,
    /// crest flat (angle)
    pub ca: f64,
    /// root flat (angle)
    pub fa: f64,
    /// clearance (angle)
    pub da: f64,
    /// flank run (angle)
    pub q: f64,
    /// height per radius
    pub eta: f64,
    /// tooth width at its foot
    pub wb: f64,
    /// crest height per radius
    pub hc: f64,
    /// crest flat after the clearance
    pub wt: f64,
    /// the apex height
    pub a: f64,
    /// the clearance cut the crest
    pub cut: bool,
    /// tooth height at the outer diameter
    pub h_out: f64,
    /// tooth height at the inner diameter
    pub h_in: f64,
    /// indexing step (°)
    pub step: f64,
    /// pitch at the outer diameter
    pub pitch_out: f64,
    /// pitch at the inner diameter
    pub pitch_in: f64,
    /// top of the teeth
    pub z_top: f64,
    /// the two discs' stack thickness
    pub stack: f64,
}
/// `faceDims(p)`.
pub fn face_dims(p: &Value) -> FaceDims {
    let nt = n(p, "teeth");
    let phi = TAU / nt;
    let ro = n(p, "outer") / 2.0;
    let ri = n(p, "inner") / 2.0;
    let th = js::tan(nd(p, "tooth", 60.0) * DEG / 2.0);
    let mating = jv::truthy(p.get("mating"));
    let crest = if mating { or0(p, "rootflat") } else { or0(p, "crest") };
    let rootf = if mating { or0(p, "crest") } else { or0(p, "rootflat") };
    let ca = crest / ro;
    let fa = rootf / ro;
    let da = or0(p, "clearance") / ro;
    let b = n(p, "base");
    let q = (phi - ca - fa) / 2.0;
    let eta = q / th;
    let wb = phi - fa - 2.0 * da;
    let hc = js::min(eta, wb / (2.0 * th));
    let wt = js::max(0.0, wb - 2.0 * hc * th);
    let kr = nd(p, "kr", 0.5);
    let a = b + ro * eta * kr;
    FaceDims {
        n: nt,
        phi,
        kr,
        shift: if mating { phi / 2.0 } else { 0.0 },
        ro,
        ri,
        rb: or0(p, "bore") / 2.0,
        b,
        tan_h: th,
        ca,
        fa,
        da,
        q,
        eta,
        wb,
        hc,
        wt,
        a,
        cut: hc < eta - 1e-12,
        h_out: ro * hc,
        h_in: ri * hc,
        step: 360.0 / nt,
        pitch_out: PI * n(p, "outer") / nt,
        pitch_in: PI * n(p, "inner") / nt,
        z_top: b + ro * hc,
        stack: 2.0 * a,
    }
}
/// `faceHeightAt(d, r)`: the tooth height at radius r, in proportion to r.
pub fn face_height_at(d: &FaceDims, r: f64) -> f64 {
    r * d.hc
}
/// `faceProblem(p)`.
pub fn face_problem(p: &Value) -> Option<Problem> {
    let t = n(p, "teeth");
    if !(js::is_integer(t) && (6.0..=360.0).contains(&t)) {
        return prob("gear.err.face_teeth");
    }
    if !fin(n(p, "outer"), 1e-3, 1e5) || !fin(n(p, "inner"), 1e-3, 1e5) {
        return prob("gear.err.face_size");
    }
    if !(n(p, "inner") < n(p, "outer")) {
        return prob("gear.err.face_inner");
    }
    if !fin(n(p, "tooth"), 40.0, 120.0) {
        return prob("gear.err.face_angle");
    }
    if !fin(n(p, "base"), 1e-6, 1e5) {
        return prob("gear.err.face_base");
    }
    if !fin(nd(p, "crest", 0.0), 0.0, 1e5) || !fin(nd(p, "rootflat", 0.0), 0.0, 1e5) || !fin(nd(p, "clearance", 0.0), 0.0, 1e5) {
        return prob("gear.err.face_flats");
    }
    if !fin(nd(p, "bore", 0.0), 0.0, 1e5) || !(or0(p, "bore") < n(p, "inner")) {
        return prob("gear.err.face_bore");
    }
    if let Some(bp) = bore_problem(p, n(p, "inner") / 2.0) {
        return if bp.key == "gear.err.bore" { prob("gear.err.face_bore") } else { Some(bp) };
    }
    let d = face_dims(p);
    if !(d.q > 1e-9) {
        return prob("gear.err.face_flank");
    }
    if !(d.wb > 1e-9 && d.hc > 1e-9) {
        return prob("gear.err.face_clearance");
    }
    None
}

/// A point of the face profile: angle and height per radius.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProfPt {
    /// angle
    pub th: f64,
    /// z = A + r g
    pub g: f64,
}
/// One step of [`face_profile`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProfStep {
    /// angle of this step
    pub th: f64,
    /// the segment's start
    pub a: ProfPt,
    /// the segment's end
    pub b: ProfPt,
    /// the end's angle (+2π on the last segment)
    pub bt: f64,
    /// step number in the segment
    pub j: usize,
    /// steps in the segment
    pub k: usize,
}
/// `faceProfile(d, step)`: the tooth profile going round once, flats and flanks cut into steps of at most `step` rad;
/// `Err` where the JS would throw (no teeth).
pub fn face_profile(d: &FaceDims, step: f64) -> Result<Vec<ProfStep>, &'static str> {
    let mut pts: Vec<ProfPt> = Vec::new();
    let lo = -d.eta * d.kr;
    let hi = lo + d.hc;
    let mut key = |th: f64, g: f64, pts: &mut Vec<ProfPt>| {
        if pts.last().is_none_or(|l| (l.th - th).abs() > 1e-12 || (l.g - g).abs() > 1e-12) {
            pts.push(ProfPt { th, g });
        }
    };
    let mut k = 0.0;
    while k < d.n && k < 5.0e6 {
        let c = k * d.phi + d.shift;
        key(c - d.wb / 2.0, lo, &mut pts);
        key(c - d.wt / 2.0, hi, &mut pts);
        key(c + d.wt / 2.0, hi, &mut pts);
        key(c + d.wb / 2.0, lo, &mut pts);
        k += 1.0;
    }
    pts.sort_by(|x, y| (x.th - y.th).partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal));
    let (Some(l), Some(f)) = (pts.last().copied(), pts.first().copied()) else {
        return Err("empty");
    };
    let wrap_th = f.th + TAU;
    if (l.th - wrap_th).abs() < 1e-12 && (l.g - f.g).abs() < 1e-12 {
        pts.pop();
    }
    let len = pts.len();
    let mut out = Vec::new();
    for i in 0..len {
        let a = pts.get(i).copied().ok_or("empty")?;
        let b = pts.get((i + 1) % len).copied().ok_or("empty")?;
        let bt = if i + 1 < len { b.th } else { b.th + TAU };
        let kk = js::count(js::max(1.0, ((bt - a.th) / step - 1e-9).ceil()), CAP);
        for j in 0..kk {
            out.push(ProfStep { th: a.th + (bt - a.th) * js::f(j) / js::f(kk), a, b, bt, j, k: kk });
        }
    }
    Ok(out)
}
/// `faceZ(d, r, th, a, b, bt)`: z of the tooth surface at radius r and angle th on the segment a to b: a flat is the cone
/// z = A + r g, a flank the plane through the apex.
pub fn face_z(d: &FaceDims, r: f64, th: f64, a: ProfPt, b: ProfPt, bt: f64) -> f64 {
    if (a.g - b.g).abs() < 1e-12 {
        return d.a + r * a.g;
    }
    let (ca, sa, cb, sb) = (js::cos(a.th), js::sin(a.th), js::cos(bt), js::sin(bt));
    let det = ca * sb - sa * cb;
    let x = r * js::cos(th);
    let y = r * js::sin(th);
    let s = (x * sb - y * cb) / det;
    let u = (ca * y - sa * x) / det;
    d.a + s * a.g + u * b.g
}
/// `faceReadout(p)`.
pub fn face_readout(p: &Value) -> Value {
    let d = face_dims(p);
    jv::obj(vec![
        ("step", jv::num(d.step)),
        ("hOut", jv::num(d.h_out)),
        ("hIn", jv::num(d.h_in)),
        ("pitchOut", jv::num(d.pitch_out)),
        ("pitchIn", jv::num(d.pitch_in)),
        ("cut", Value::Bool(d.cut)),
        ("stack", jv::num(d.stack)),
        ("wt", jv::num(d.wt * d.ro)),
    ])
}

/// Points as JSON (for the tests and the callers that keep outlines as values).
pub fn outline_json(v: &[[f64; 2]]) -> Value {
    pts_json(v)
}
