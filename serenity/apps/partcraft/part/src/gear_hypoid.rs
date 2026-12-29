//! gear-hypoid.js (0.16 MW.1516, 0.17.0): a hypoid pair (shafts at 90 degrees that do not meet), DOM-free, 64-bit. The wheel's
//! flanks are given, the pinion's are their envelope, solved by Newton and bisection; the blank, the running check, the readout
//! and the closed triangle meshes of both members. The words are in gear.js (`gear.err.hyp_*`).
//!
//! "Math frame": the wheel's axis is Z, its pitch cone has its apex at the origin and the mean point M is at azimuth 0.
//! The JS keeps the last twelve pairs in a cache; here every call works its pair out again (the same numbers).

use crate::js;
use serde_json::{Value, json};

type V3 = [f64; 3];
const DEG: f64 = core::f64::consts::PI / 180.0;
const TAU: f64 = 2.0 * core::f64::consts::PI;
/// `HYP_ADD`, `HYP_DED`, `HYP_CLEAR`: addendum, dedendum and clearance in mean modules.
pub const HYP_ADD: f64 = 1.0;
pub const HYP_DED: f64 = 1.25;
pub const HYP_CLEAR: f64 = 0.25;
/// `HYP_LIMITS`.
pub const HYP_LIMITS: HypLimits = HypLimits { offset_share: 0.4, pinion: 5.0, wheel: 20.0, ratio: 1.5, spiral: 45.0, tip: 0.2 };
/// The limits of a hypoid pair.
#[derive(Clone, Copy, Debug)]
pub struct HypLimits {
    pub offset_share: f64,
    pub pinion: f64,
    pub wheel: f64,
    pub ratio: f64,
    pub spiral: f64,
    pub tip: f64,
}

fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn lin(a: V3, s: f64, b: V3, t: f64) -> V3 {
    [a[0] * s + b[0] * t, a[1] * s + b[1] * t, a[2] * s + b[2] * t]
}
fn unit(a: V3) -> V3 {
    let l = js::hypot3(a[0], a[1], a[2]);
    [a[0] / l, a[1] / l, a[2] / l]
}
fn rot_z(p: V3, a: f64) -> V3 {
    let (c, s) = (js::cos(a), js::sin(a));
    [c * p[0] - s * p[1], s * p[0] + c * p[1], p[2]]
}
/// `rotK(p, k, a)`: rotate the vector `p` about the unit axis `k` by `a` (Rodrigues).
pub fn rot_k(p: V3, k: V3, a: f64) -> V3 {
    let (c, s) = (js::cos(a), js::sin(a));
    let x = cross(k, p);
    let d = dot(k, p) * (1.0 - c);
    [p[0] * c + x[0] * s + k[0] * d, p[1] * c + x[1] * s + k[1] * d, p[2] * c + x[2] * s + k[2] * d]
}
fn hyp3(a: V3) -> f64 {
    js::hypot3(a[0], a[1], a[2])
}

/// The numbers `pitchAt` starts from.
#[derive(Clone, Copy, Debug)]
pub struct Nums {
    pub n1: f64,
    pub n2: f64,
    pub d2: f64,
    pub f: f64,
    pub b2: f64,
}
/// What `pitchAt` returns.
#[derive(Clone, Copy, Debug)]
pub struct Pitch {
    pub e: f64,
    pub delta1: f64,
    pub delta2: f64,
    pub r1: f64,
    pub r2: f64,
    pub big_r1: f64,
    pub big_r2: f64,
    pub m: V3,
    pub g1: V3,
    pub g2: V3,
    pub nn: V3,
    pub a1: V3,
    pub big_a1: V3,
    pub off: f64,
}

/// `pitchAt(n, e, s)`: the pitch surfaces for wheel spiral `b2` (rad) and the pinion's extra spiral `e` (rad, signed); `s` = +1 / -1 is the trace's turn.
pub fn pitch_at(n: &Nums, e: f64, s: f64) -> Pitch {
    let Nums { n1, n2, d2, f, b2 } = *n;
    let k = n1 * js::cos(b2) / (n2 * js::cos(b2 + e));
    let d1 = js::atan(k);
    let delta2 = js::atan(js::cos(e) / k);
    let r2 = d2 / 2.0 - f / 2.0 * js::sin(delta2);
    let r1 = k * r2;
    let big_r2 = r2 / js::sin(delta2);
    let big_r1 = r1 / js::sin(d1);
    let m = [r2, 0.0, big_r2 * js::cos(delta2)];
    let g2 = [js::sin(delta2), 0.0, js::cos(delta2)];
    let nn = [js::cos(delta2), 0.0, -js::sin(delta2)];
    let t = [0.0, 1.0, 0.0];
    let g1 = lin(g2, js::cos(e), t, -s * js::sin(e));
    let a1 = unit(lin(g1, js::cos(d1), nn, js::sin(d1)));
    let big_a1 = sub(m, lin(g1, big_r1, g1, 0.0));
    let across = cross([0.0, 0.0, 1.0], a1);
    Pitch { e, delta1: d1, delta2, r1, r2, big_r1, big_r2, m, g1, g2, nn, a1, big_a1, off: s * dot(big_a1, unit(across)) }
}

/// A problem key with its variables, as `hypoidDims` and `hypoidBuild` answer a pair that cannot be made.
#[derive(Clone, Debug, PartialEq)]
pub struct Problem(pub &'static str, pub Value);
fn bad(key: &'static str, vars: Value) -> Problem {
    Problem(key, vars)
}

/// The geometry of a hypoid pair (`hypoidDims`'s answer).
#[derive(Clone, Debug)]
pub struct Dims {
    pub p: Pitch,
    pub n1: f64,
    pub n2: f64,
    pub ratio: f64,
    pub m: f64,
    pub f: f64,
    pub e_off: f64,
    pub off_sign: f64,
    pub s: f64,
    pub hand: &'static str,
    pub below: bool,
    pub alpha: f64,
    pub b2: f64,
    pub b1: f64,
    pub mn: f64,
    pub rc: f64,
    pub ro: f64,
    pub ri: f64,
    pub x1: V3,
    pub y1: V3,
    pub backlash: f64,
    pub bore: f64,
    pub bore2: f64,
    pub d2: f64,
    pub k: f64,
    pub ca: f64,
    pub branch: f64,
    pub cl: f64,
    pub half: f64,
    pub za: f64,
    pub zb: f64,
}
impl Dims {
    /// `gam(rho)`.
    pub fn gam(&self, rho: f64) -> f64 {
        js::acos(js::max(-1.0, js::min(1.0, (rho * rho + self.cl * self.cl - self.rc * self.rc) / (2.0 * rho * self.cl))))
    }
    /// `thetaT(rho)`.
    pub fn theta_t(&self, rho: f64) -> f64 {
        (self.ca + self.branch * self.gam(rho)) / js::sin(self.p.delta2)
    }
    /// `betaAt(rho)`.
    pub fn beta_at(&self, rho: f64) -> f64 {
        js::asin(js::max(-1.0, js::min(1.0, (rho * rho + self.rc * self.rc - self.cl * self.cl) / (2.0 * rho * self.rc))))
    }
    fn a1(&self) -> V3 {
        self.p.a1
    }
    fn big_a1(&self) -> V3 {
        self.p.big_a1
    }
    /// `d.R2`.
    pub fn big_r2(&self) -> f64 {
        self.p.big_r2
    }
}

fn fin(v: Option<f64>, lo: f64, hi: f64) -> bool {
    v.is_some_and(|x| x.is_finite() && x >= lo && x <= hi)
}
fn num_of(v: Option<&Value>) -> Option<f64> {
    v.and_then(Value::as_f64)
}
/// `v ?? dflt` for a number field: absent or null gives the default, a number itself, anything else `None` (not a number).
fn or_default(v: Option<&Value>, dflt: f64) -> Option<f64> {
    match v {
        None | Some(Value::Null) => Some(dflt),
        Some(x) => x.as_f64(),
    }
}
fn truthy_num(v: Option<&Value>) -> f64 {
    match v.and_then(Value::as_f64) {
        Some(x) if x != 0.0 && !x.is_nan() => x,
        _ => 0.0,
    }
}
fn is_int(v: Option<f64>) -> Option<f64> {
    v.filter(|x| x.is_finite() && x.fract() == 0.0)
}

/// `hypoidDims(p)`: the numbers of a hypoid pair from the feature's values, or why not.
pub fn hypoid_dims(p: &Value) -> Result<Dims, Problem> {
    let l = HYP_LIMITS;
    let n1 = is_int(num_of(p.get("teeth")));
    let n2 = is_int(num_of(p.get("mate")));
    let m = num_of(p.get("module"));
    let fw = num_of(p.get("width"));
    let e_in = or_default(p.get("offset"), 0.0);
    let spiral = or_default(p.get("spiral"), 30.0);
    let pressure = num_of(p.get("pressure"));
    let Some(n1) = n1.filter(|x| *x >= l.pinion && *x <= 400.0) else { return Err(bad("gear.err.hyp_pinion", json!({ "min": l.pinion }))) };
    let Some(n2) = n2.filter(|x| *x >= l.wheel && *x <= 400.0) else { return Err(bad("gear.err.hyp_wheel", json!({ "min": l.wheel }))) };
    if !(n2 / n1 >= l.ratio - 1e-12) {
        return Err(bad("gear.err.hyp_ratio", json!({ "min": l.ratio })));
    }
    if !fin(spiral, 0.0, l.spiral) {
        return Err(bad("gear.err.hyp_spiral", json!({ "max": l.spiral })));
    }
    if !fin(e_in, 0.0, 1e5) {
        return Err(bad("gear.err.hyp_offset_sign", json!({})));
    }
    if !fin(m, 1e-3, 1e3) || !fin(pressure, 5.0, 35.0) || !fin(fw, 1e-6, 1e6) {
        return Err(bad("gear.err.hyp_size", json!({})));
    }
    let (m, fw, e_off, spiral, pressure) =
        (m.unwrap_or(0.0), fw.unwrap_or(0.0), e_in.unwrap_or(0.0), spiral.unwrap_or(0.0), pressure.unwrap_or(0.0));
    let d2 = m * n2;
    let b2 = spiral * DEG;
    let al = pressure * DEG;
    if !(fw <= 0.19 * d2) {
        return Err(bad("gear.err.hyp_width", json!({ "max": js::fixed_num(0.19 * d2, 2) })));
    }
    let hand: &'static str = if p.get("hand").and_then(Value::as_str) == Some("right") { "right" } else { "left" };
    let below = p.get("below") != Some(&Value::Bool(false));
    let s = if hand == "left" { 1.0 } else { -1.0 };
    let sign = if (hand == "left") == below { 1.0 } else { -1.0 };
    let nums = Nums { n1, n2, d2, f: fw, b2 };
    let most = l.offset_share * pitch_at(&nums, 0.0, s).r2;
    if !(e_off <= most + 1e-9) {
        return Err(bad("gear.err.hyp_offset", json!({ "max": js::fixed_num(most, 2) })));
    }
    let mut e = 0.0;
    if e_off > 0.0 {
        let off_at = |x: f64| pitch_at(&nums, sign * x, s).off.abs();
        let cap = js::min(80.0 * DEG, if sign > 0.0 { 84.0 * DEG - b2 } else { 80.0 * DEG });
        let (mut lo, mut hi) = (0.0, 0.0);
        for i in 1..=160 {
            let x = cap * f64::from(i) / 160.0;
            if off_at(x) >= e_off {
                hi = x;
                lo = cap * f64::from(i - 1) / 160.0;
                break;
            }
        }
        if hi == 0.0 || hi.is_nan() {
            return Err(bad("gear.err.hyp_open", json!({})));
        }
        for _ in 0..70 {
            let mid = (lo + hi) / 2.0;
            if off_at(mid) < e_off {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        e = sign * (lo + hi) / 2.0;
    }
    let pp = pitch_at(&nums, e, s);
    if !((pp.off.abs() - e_off).abs() < 1e-9 * js::max(1.0, e_off)) {
        return Err(bad("gear.err.hyp_open", json!({})));
    }
    let Pitch { delta2, r2, big_r2, a1, g1, nn, delta1, .. } = pp;
    let mn = 2.0 * r2 * js::cos(b2) / n2;
    let ro = big_r2 + fw / 2.0;
    let ri = big_r2 - fw / 2.0;
    let x1 = unit(lin(g1, js::sin(delta1), nn, -js::cos(delta1)));
    let y1 = cross(a1, x1);
    let rc = big_r2;
    let c = [big_r2 - rc * js::sin(b2), s * rc * js::cos(b2)];
    let cl = js::hypot2(c[0], c[1]);
    let ca = js::atan2(c[1], c[0]);
    let mut d = Dims {
        p: pp,
        n1,
        n2,
        ratio: n2 / n1,
        m,
        f: fw,
        e_off,
        off_sign: sign,
        s,
        hand,
        below,
        alpha: al,
        b2,
        b1: b2 + e,
        mn,
        rc,
        ro,
        ri,
        x1,
        y1,
        backlash: truthy_num(p.get("backlash")),
        bore: truthy_num(p.get("bore")),
        bore2: truthy_num(p.get("bore2")),
        d2,
        k: n2 / n1,
        ca,
        branch: 0.0,
        cl,
        half: core::f64::consts::PI / (2.0 * n2),
        za: 0.0,
        zb: 0.0,
    };
    let g_r2 = d.gam(big_r2);
    d.branch = if (ca - g_r2).abs() < (ca + g_r2).abs() { -1.0 } else { 1.0 };
    let Some(span) = pinion_span(&d) else { return Err(bad("gear.err.hyp_open", json!({}))) };
    d.za = span.0;
    d.zb = span.1;
    if !(d.za > 0.0 && d.zb > d.za) {
        return Err(bad("gear.err.hyp_open", json!({})));
    }
    Ok(d)
}

/// `wheelPoint(d, side, rho, eta, thin)`: a point of a wheel flank: side +1 / -1, cone distance rho, height eta in mean modules (tapering with rho).
pub fn wheel_point(d: &Dims, side: f64, rho: f64, eta: f64, thin: f64) -> V3 {
    let h = eta * d.mn * rho / d.big_r2();
    let th = d.theta_t(rho) + side * (d.half - thin - h * js::tan(d.alpha) / (js::cos(d.beta_at(rho)) * rho * js::sin(d.p.delta2)));
    let (sd, cd) = (js::sin(d.p.delta2), js::cos(d.p.delta2));
    let (c, sn) = (js::cos(th), js::sin(th));
    let q = rho * sd + h * cd;
    [q * c, q * sn, rho * cd - h * sd]
}
/// A flank point and its unit normal (out of the tooth).
#[derive(Clone, Copy, Debug)]
pub struct FlankAt {
    pub p: V3,
    pub n: V3,
}
/// `wheelFlankAt(d, side, rho, eta, thin)`.
pub fn wheel_flank_at(d: &Dims, side: f64, rho: f64, eta: f64, thin: f64) -> FlankAt {
    let p = wheel_point(d, side, rho, eta, thin);
    let k = 1e-6 * d.big_r2();
    let j = 1e-6;
    let du = sub(wheel_point(d, side, rho + k, eta, thin), wheel_point(d, side, rho - k, eta, thin));
    let dv = sub(wheel_point(d, side, rho, eta + j, thin), wheel_point(d, side, rho, eta - j, thin));
    let mut n = unit(cross(du, dv));
    let az = js::atan2(p[1], p[0]);
    let out = [-js::sin(az) * side, js::cos(az) * side, 0.0];
    if dot(n, out) < 0.0 {
        n = [-n[0], -n[1], -n[2]];
    }
    FlankAt { p, n }
}
/// `wheelFlank(p, nu, nv)`: the wheel flanks of one tooth on a grid `[i][j]`, left (side +1) and right (side -1).
pub fn wheel_flank(p: &Value, nu: usize, nv: usize) -> Result<(Vec<Vec<FlankAt>>, Vec<Vec<FlankAt>>), Problem> {
    let d = hypoid_dims(p)?;
    let grid = |side: f64| -> Vec<Vec<FlankAt>> {
        (0..=nu)
            .map(|i| {
                (0..=nv)
                    .map(|j| {
                        wheel_flank_at(
                            &d,
                            side,
                            d.ri + d.f * i as f64 / nu as f64,
                            -HYP_DED + (HYP_ADD + HYP_DED) * j as f64 / nv as f64,
                            d.backlash / 4.0 / d.p.r2,
                        )
                    })
                    .collect()
            })
            .collect()
    };
    Ok((grid(1.0), grid(-1.0)))
}

/// What `contactAt` returns.
#[derive(Clone, Copy, Debug)]
pub struct Contact {
    pub phi: f64,
    pub p: V3,
    pub n: V3,
    pub f: f64,
    pub z: f64,
    pub r: f64,
    pub psi: f64,
    pub q: V3,
    pub nn: V3,
}
/// `contactAt(d, side, rho, eta, guess)`: solve the meshing equation for one wheel flank point: the wheel's turn phi at which it touches the pinion.
pub fn contact_at(d: &Dims, side: f64, rho: f64, eta: f64, guess: Option<f64>) -> Option<Contact> {
    let FlankAt { p, n } = wheel_flank_at(d, side, rho, eta, 0.0);
    let (a1, big_a1) = (d.a1(), d.big_a1());
    let f = |phi: f64| -> f64 {
        let q = rot_z(p, phi);
        let nr = rot_z(n, phi);
        let v2 = [-q[1], q[0], 0.0];
        let w = cross(a1, sub(q, big_a1));
        nr[0] * (-d.k * w[0] - v2[0]) + nr[1] * (-d.k * w[1] - v2[1]) + nr[2] * (-d.k * w[2] - v2[2])
    };
    let start = guess.unwrap_or_else(|| -js::atan2(p[1], p[0]));
    let mut x = start;
    let mut ok = false;
    for _ in 0..40 {
        let v = f(x);
        let h = 1e-6;
        let gr = (f(x + h) - f(x - h)) / (2.0 * h);
        if gr == 0.0 || gr.is_nan() {
            break;
        }
        let mut step = v / gr;
        if step.abs() > 0.2 {
            step = 0.2 * js::sign(step);
        }
        x -= step;
        if step.abs() < 1e-12 {
            ok = true;
            break;
        }
    }
    if !ok || (x - start).abs() > 1.6 {
        ok = false;
        let w = 0.04;
        let mut i = 0;
        while i < 40 && !ok {
            for dir in [1.0, -1.0] {
                let mut lo = start + dir * f64::from(i) * w;
                let mut hi = start + dir * f64::from(i + 1) * w;
                let mut a = f(lo);
                if a * f(hi) > 0.0 {
                    continue;
                }
                for _ in 0..60 {
                    let mid = (lo + hi) / 2.0;
                    let b = f(mid);
                    if a * b <= 0.0 {
                        hi = mid;
                    } else {
                        lo = mid;
                        a = b;
                    }
                }
                x = (lo + hi) / 2.0;
                ok = true;
                break;
            }
            i += 1;
        }
        if !ok {
            return None;
        }
    }
    let q = rot_z(p, x);
    let nr = rot_z(n, x);
    let back = d.k * x;
    let qq = rot_k(sub(q, big_a1), a1, back);
    let qn = rot_k(nr, a1, back);
    let (u, v, z) = (dot(qq, d.x1), dot(qq, d.y1), dot(qq, a1));
    Some(Contact {
        phi: x,
        p: q,
        n: nr,
        f: f(x),
        z,
        r: js::hypot2(u, v),
        psi: js::atan2(v, u),
        q: [u, v, z],
        nn: [dot(qn, d.x1), dot(qn, d.y1), dot(qn, a1)],
    })
}

/// `pinionSpan(d)`: the pinion's face: the axial positions touched by the wheel's toe and heel at the pitch height.
pub fn pinion_span(d: &Dims) -> Option<(f64, f64)> {
    let mut zs = Vec::new();
    for rho in [d.ri, d.ro] {
        for side in [1.0, -1.0] {
            zs.push(contact_at(d, side, rho, 0.0, None)?.z);
        }
    }
    Some((zs.iter().fold(f64::INFINITY, |a, b| js::min(a, *b)), zs.iter().fold(f64::NEG_INFINITY, |a, b| js::max(a, *b))))
}

/// `coneReach(d, eta, z)`: closest approach to the pinion axis, at axial position z, of the wheel's cone at height eta (mean modules).
pub fn cone_reach(d: &Dims, eta: f64, z: f64) -> f64 {
    let k = eta * d.mn / d.big_r2();
    let (sd, cd) = (js::sin(d.p.delta2), js::cos(d.p.delta2));
    let (a1, big_a1) = (d.a1(), d.big_a1());
    let a1a = dot(big_a1, a1);
    let at = |th: f64| -> f64 {
        let g = [(sd + k * cd) * js::cos(th), (sd + k * cd) * js::sin(th), cd - k * sd];
        let den = dot(g, a1);
        if !(den > 1e-9) {
            return f64::INFINITY;
        }
        let rho = (z + a1a) / den;
        let q = sub([g[0] * rho, g[1] * rho, g[2] * rho], big_a1);
        js::hypot2(dot(q, d.x1), dot(q, d.y1))
    };
    let (mut best, mut val) = (0.0, at(0.0));
    for i in -60..=60 {
        let v = at(f64::from(i) * 0.02);
        if v < val {
            val = v;
            best = f64::from(i) * 0.02;
        }
    }
    let (mut lo, mut hi) = (best - 0.02, best + 0.02);
    for _ in 0..50 {
        let a = lo + (hi - lo) / 3.0;
        let b = hi - (hi - lo) / 3.0;
        if at(a) < at(b) {
            hi = b;
        } else {
            lo = a;
        }
    }
    js::min(val, at((lo + hi) / 2.0))
}
/// `pinionBlank(d, z)`: the pinion's blank radii at axial position z (from the apex of its pitch cone): `(tip, root)`.
pub fn pinion_blank(d: &Dims, z: f64) -> (f64, f64) {
    (cone_reach(d, -HYP_DED, z) - HYP_CLEAR * d.mn, cone_reach(d, HYP_ADD, z) - HYP_CLEAR * d.mn)
}

/// `inPinion(d, side, rho, eta, phi)`: the wheel flank point carried into the pinion's frame at the wheel's turn phi: [axial, radius, angle].
pub fn in_pinion(d: &Dims, side: f64, rho: f64, eta: f64, phi: f64) -> V3 {
    let q = rot_k(sub(rot_z(wheel_point(d, side, rho, eta, 0.0), phi), d.big_a1()), d.a1(), d.k * phi);
    let (u, v) = (dot(q, d.x1), dot(q, d.y1));
    [dot(q, d.a1()), js::hypot2(u, v), js::atan2(v, u)]
}

/// A crossing of a flank with a circle about the pinion axis.
#[derive(Clone, Copy, Debug)]
pub struct Crossing {
    pub rho: f64,
    pub eta: f64,
    pub phi: f64,
    pub psi: f64,
}
/// `crossing(d, side, phi, z, r, from)`: where one flank, at the wheel's turn phi, crosses the circle (z, r) about the pinion axis: Newton on (rho, eta) from `from`.
pub fn crossing(d: &Dims, side: f64, phi: f64, z: f64, r: f64, from: (f64, f64)) -> Option<Crossing> {
    let (mut rho, mut eta) = from;
    let hr = 1e-6 * d.big_r2();
    let he = 1e-6;
    for _ in 0..25 {
        let c = in_pinion(d, side, rho, eta, phi);
        let (ez, er) = (c[0] - z, c[1] - r);
        if ez.abs() < 1e-9 * d.big_r2() && er.abs() < 1e-9 * d.big_r2() {
            return Some(Crossing { rho, eta, phi, psi: c[2] });
        }
        let a = in_pinion(d, side, rho + hr, eta, phi);
        let b = in_pinion(d, side, rho, eta + he, phi);
        let (j11, j12, j21, j22) = ((a[0] - c[0]) / hr, (b[0] - c[0]) / he, (a[1] - c[1]) / hr, (b[1] - c[1]) / he);
        let det = j11 * j22 - j12 * j21;
        if det == 0.0 {
            return None;
        }
        let mut du = (ez * j22 - j12 * er) / det;
        let mut dv = (j11 * er - ez * j21) / det;
        let cap = js::max(js::max(1.0, du.abs() / (0.2 * d.f)), dv.abs() / 0.6);
        du /= cap;
        dv /= cap;
        rho -= du;
        eta -= dv;
        if !(eta.abs() < 3.0 && rho > 0.5 * d.ri && rho < 1.5 * d.ro) {
            return None;
        }
    }
    None
}

/// What `sweptReach` returns: the extreme angles each way (`None` = not reached) and whether an undercut shows.
#[derive(Clone, Copy, Debug)]
pub struct Reach {
    pub seed: Crossing,
    pub hi: Option<f64>,
    pub lo: Option<f64>,
    pub hi_under: bool,
    pub lo_under: bool,
}
/// A starting place on a flank: cone distance, height, the wheel's turn and the circle it is on.
#[derive(Clone, Copy, Debug)]
pub struct Seed {
    pub rho: f64,
    pub eta: f64,
    pub phi: f64,
    pub z: f64,
    pub r: f64,
}

/// `sweptReach(d, side, z, r, seed, ref)`: how far one flank reaches round the circle (z, r) as the wheel turns, with the wheel no higher than its tip.
pub fn swept_reach(d: &Dims, side: f64, z: f64, r: f64, seed: &Seed, rf: f64) -> Option<Reach> {
    let step = TAU / d.n2 / 6.0;
    let wrap = |a: f64| a - js::round((a - rf) / TAU) * TAU;
    let first = crossing(d, side, seed.phi, z, r, (seed.rho, seed.eta))?;
    let mut list: Vec<Crossing> = vec![first];
    for dir in [1.0, -1.0] {
        let mut prev = first;
        let mut before: Option<Crossing> = None;
        for i in 1..=90 {
            let guess = match before {
                Some(b) => (2.0 * prev.rho - b.rho, 2.0 * prev.eta - b.eta),
                None => (prev.rho, prev.eta),
            };
            let Some(got) = crossing(d, side, seed.phi + dir * f64::from(i) * step, z, r, guess) else { break };
            if dir > 0.0 {
                list.push(got);
            } else {
                list.insert(0, got);
            }
            if got.eta > HYP_ADD + 0.4 {
                break;
            }
            before = Some(prev);
            prev = got;
        }
    }
    let inside = |c: &Option<Crossing>| c.is_some_and(|c| c.eta <= HYP_ADD && c.eta > -HYP_DED - 0.4);
    let mut out = Reach { seed: first, hi: None, lo: None, hi_under: false, lo_under: false };
    for (name, sign) in [("hi", 1.0), ("lo", -1.0)] {
        let val = |c: &Option<Crossing>| -> f64 { if inside(c) { sign * c.map_or(0.0, |c| wrap(c.psi)) } else { f64::NEG_INFINITY } };
        let (mut at, mut best, mut interior) = (-1i64, f64::NEG_INFINITY, f64::NEG_INFINITY);
        for (i, c) in list.iter().enumerate() {
            let v = val(&Some(*c));
            if v > best {
                best = v;
                at = i as i64;
            }
        }
        for i in 1..list.len().saturating_sub(1) {
            let v = val(&Some(list[i]));
            if v > val(&Some(list[i - 1])) && v >= val(&Some(list[i + 1])) && inside(&Some(list[i - 1])) && inside(&Some(list[i + 1])) {
                interior = js::max(interior, v);
            }
        }
        if at < 0 {
            continue;
        }
        let at = at as usize;
        let mut lo = list.get(at.wrapping_sub(1)).unwrap_or(&list[at]).phi;
        let mut hi = list.get(at + 1).unwrap_or(&list[at]).phi;
        let from = list[at];
        let f = |phi: f64| -> f64 {
            let c = crossing(d, side, phi, z, r, (from.rho, from.eta));
            val(&c)
        };
        for _ in 0..28 {
            let m1 = lo + (hi - lo) / 3.0;
            let m2 = hi - (hi - lo) / 3.0;
            let (a, b) = (f(m1), f(m2));
            if a > best {
                best = a;
            }
            if b > best {
                best = b;
            }
            let (in_a, in_b) = (a > f64::NEG_INFINITY, b > f64::NEG_INFINITY);
            if in_a && in_b {
                if a < b {
                    lo = m1;
                } else {
                    hi = m2;
                }
            } else if in_a {
                hi = m2;
            } else if in_b {
                lo = m1;
            } else if m1 > from.phi {
                hi = m1;
            } else {
                lo = m2;
            }
        }
        let under = interior > f64::NEG_INFINITY && best - interior > 0.05 * d.mn / r;
        if name == "hi" {
            out.hi = Some(sign * best);
            out.hi_under = under;
        } else {
            out.lo = Some(sign * best);
            out.lo_under = under;
        }
    }
    Some(out)
}

/// What `pinionFlank` returns: the pinion's flanks of one tooth space on a grid.
#[derive(Clone, Debug)]
pub struct PinionFlank {
    pub nu: usize,
    pub nv: usize,
    pub z: Vec<f64>,
    pub root: Vec<f64>,
    pub tip: Vec<f64>,
    pub lo: Vec<Vec<f64>>,
    pub hi: Vec<Vec<f64>>,
    pub undercut: bool,
    pub tip_width: f64,
}

/// `pinionFlank(d, nu, nv)`: nu steps along the axis, nv from root to tip.
pub fn pinion_flank(d: &Dims, nu: usize, nv: usize) -> Option<PinionFlank> {
    let z: Vec<f64> = (0..=nu).map(|i| d.za + (d.zb - d.za) * i as f64 / nu as f64).collect();
    let blanks: Vec<(f64, f64)> = z.iter().map(|x| pinion_blank(d, *x)).collect();
    let root: Vec<f64> = blanks.iter().map(|b| b.1).collect();
    let tip: Vec<f64> = blanks.iter().map(|b| b.0).collect();
    if !root.iter().enumerate().all(|(i, r)| *r > 0.0 && tip[i] > *r) {
        return None;
    }
    let mut undercut = false;
    let (mut lo, mut hi): (Vec<Vec<f64>>, Vec<Vec<f64>>) = (Vec::new(), Vec::new());
    let mut seeds: [Seed; 2] = [Seed { rho: 0.0, eta: 0.0, phi: 0.0, z: 0.0, r: 0.0 }; 2];
    for (si, s) in [1.0, -1.0].into_iter().enumerate() {
        let c = contact_at(d, s, d.big_r2(), 0.0, None)?;
        seeds[si] = Seed { rho: d.big_r2(), eta: 0.0, phi: c.phi, z: c.z, r: c.r };
    }
    let walk_to = |s: f64, from: &Seed, zz: f64, r: f64| -> Option<Seed> {
        let mut cur = (from.rho, from.eta);
        let n = 1.0f64.max((js::hypot2(zz - from.z, r - from.r) / (0.5 * d.mn)).ceil()) as i64;
        for i in 1..=n {
            let got =
                crossing(d, s, from.phi, from.z + (zz - from.z) * i as f64 / n as f64, from.r + (r - from.r) * i as f64 / n as f64, cur)?;
            cur = (got.rho, got.eta);
        }
        Some(Seed { rho: cur.0, eta: cur.1, phi: from.phi, z: zz, r })
    };
    let mid = js::round(nv as f64 / 2.0) as usize;
    for i in 0..=nu {
        let mut lr = vec![f64::NAN; nv + 1];
        let mut hr = vec![f64::NAN; nv + 1];
        let rad = |j: usize| root[i] + (tip[i] - root[i]) * j as f64 / nv as f64;
        let rho = d.ri + d.f * i as f64 / nu as f64;
        let mut at: [Seed; 2] = seeds;
        for (si, s) in [1.0, -1.0].into_iter().enumerate() {
            let c = contact_at(d, s, rho, 0.0, None)?;
            let from = Seed { rho, eta: 0.0, phi: c.phi, z: c.z, r: c.r };
            at[si] = walk_to(s, &from, z[i], rad(mid)).or_else(|| walk_to(s, &seeds[si], z[i], rad(mid)))?;
            seeds[si] = at[si];
        }
        let mut mids = [0.0; 2];
        for (si, s) in [1.0, -1.0].into_iter().enumerate() {
            mids[si] = crossing(d, s, at[si].phi, z[i], rad(mid), (at[si].rho, at[si].eta))?.psi;
        }
        let rf = (mids[0] + mids[1]) / 2.0;
        for dir in [1i64, -1] {
            let mut cur = at;
            let mut j: i64 = if dir > 0 { mid as i64 } else { mid as i64 - 1 };
            while j >= 0 && j <= nv as i64 {
                let ju = j as usize;
                let (mut a, mut b) = (f64::INFINITY, f64::NEG_INFINITY);
                for (si, s) in [1.0, -1.0].into_iter().enumerate() {
                    let Some(start) = walk_to(s, &cur[si], z[i], rad(ju)) else { continue };
                    let Some(got) = swept_reach(d, s, z[i], rad(ju), &start, rf) else { continue };
                    cur[si] = start;
                    if let Some(l) = got.lo {
                        if l < a {
                            a = l;
                        }
                    }
                    if let Some(h) = got.hi {
                        if h > b {
                            b = h;
                        }
                    }
                    if (got.hi_under || got.lo_under) && ju > 0 {
                        undercut = true;
                    }
                }
                if !(b > a) {
                    if ju == mid {
                        return None;
                    }
                    let prev = (ju as i64 - dir) as usize;
                    a = lr[prev];
                    b = hr[prev];
                }
                if dir < 0 {
                    a = js::min(a, lr[ju + 1]);
                    b = js::max(b, hr[ju + 1]);
                }
                lr[ju] = a;
                hr[ju] = b;
                j += dir;
            }
        }
        lo.push(lr);
        hi.push(hr);
    }
    let pitch = TAU / d.n1;
    let mut tip_width = f64::INFINITY;
    for i in 0..=nu {
        tip_width = js::min(tip_width, (pitch - (hi[i][nv] - lo[i][nv]) - d.backlash / 2.0 / d.p.r1) * tip[i]);
    }
    Some(PinionFlank { nu, nv, z, root, tip, lo, hi, undercut, tip_width })
}

fn cubic(p0: f64, p1: f64, p2: f64, p3: f64, t: f64) -> f64 {
    p1 + 0.5 * t * (p2 - p0 + t * (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3 + t * (3.0 * (p1 - p2) + p3 - p0)))
}
/// `sample(g, x, y)`: Catmull-Rom on a grid, with linear continuation at the edges.
pub fn sample(g: &[Vec<f64>], x: f64, y: f64) -> f64 {
    let nx = g.len() as i64 - 1;
    let ny = g[0].len() as i64 - 1;
    let i = js::i64_of(js::max(0.0, js::min((nx - 1) as f64, x.floor())));
    let j = js::i64_of(js::max(0.0, js::min((ny - 1) as f64, y.floor())));
    let (tx, ty) = (x - i as f64, y - j as f64);
    fn at(g: &[Vec<f64>], nx: i64, ny: i64, a: i64, b: i64) -> f64 {
        let v = |a: i64, b: i64| g[a as usize][b as usize];
        if a < 0 {
            return 2.0 * at(g, nx, ny, 0, b) - at(g, nx, ny, 1, b);
        }
        if a > nx {
            return 2.0 * at(g, nx, ny, nx, b) - at(g, nx, ny, nx - 1, b);
        }
        if b < 0 {
            return 2.0 * v(a, 0) - v(a, 1);
        }
        if b > ny {
            return 2.0 * v(a, ny) - v(a, ny - 1);
        }
        v(a, b)
    }
    let col = |a: i64| cubic(at(g, nx, ny, a, j - 1), at(g, nx, ny, a, j), at(g, nx, ny, a, j + 1), at(g, nx, ny, a, j + 2), ty);
    cubic(col(i - 1), col(i), col(i + 1), col(i + 2), tx)
}

/// What `hypoidCheck` returns.
#[derive(Clone, Copy, Debug)]
pub struct HypCheck {
    pub min: f64,
    pub max: f64,
    pub points: usize,
    pub steps: usize,
}
/// `hypoidCheck(d, F, steps, pinionLead)`: the running check: both members at the pair's position; negative = the wheel cuts in.
pub fn hypoid_check(d: &Dims, fl: &PinionFlank, steps: usize, pinion_lead: f64) -> HypCheck {
    let (nu, nv) = (24usize, 10usize);
    let (pitch1, pitch2) = (TAU / d.n1, TAU / d.n2);
    let thin2 = d.backlash / 4.0 / d.p.r2;
    let thin1 = d.backlash / 4.0 / d.p.r1;
    let mut pts: Vec<V3> = Vec::new();
    for side in [1.0, -1.0] {
        for i in 0..=nu {
            for j in 0..=nv {
                pts.push(wheel_point(
                    d,
                    side,
                    d.ri + d.f * i as f64 / nu as f64,
                    -HYP_DED + (HYP_ADD + HYP_DED) * j as f64 / nv as f64,
                    thin2,
                ));
            }
        }
    }
    let reach = fl.tip.iter().fold(f64::NEG_INFINITY, |a, b| js::max(a, *b)) * 1.02;
    let teeth: Vec<usize> =
        (0..d.n2 as usize).filter(|k| js::atan2(js::sin(*k as f64 * pitch2), js::cos(*k as f64 * pitch2)).abs() < 1.3).collect();
    let dz = (d.zb - d.za) / fl.nu as f64;
    let (mut min, mut max, mut points) = (f64::INFINITY, f64::NEG_INFINITY, 0usize);
    let (a1, big_a1) = (d.a1(), d.big_a1());
    for st in 0..steps {
        let phi2 = pitch2 * st as f64 / steps as f64;
        let phi1 = -d.k * phi2 + pinion_lead;
        let mut low = f64::INFINITY;
        for &k in &teeth {
            for pp in &pts {
                let q0 = rot_z(*pp, phi2 + k as f64 * pitch2);
                let q = rot_k(sub(q0, big_a1), a1, -phi1);
                let z = dot(q, a1);
                if z < d.za || z > d.zb {
                    continue;
                }
                let (u, v) = (dot(q, d.x1), dot(q, d.y1));
                let r = js::hypot2(u, v);
                if r > reach {
                    continue;
                }
                let x = (z - d.za) / dz;
                let i = js::min((fl.nu - 1) as f64, x.floor()) as usize;
                let t = x - i as f64;
                let root = fl.root[i] + t * (fl.root[i + 1] - fl.root[i]);
                let tip = fl.tip[i] + t * (fl.tip[i + 1] - fl.tip[i]);
                if r > tip || r < root {
                    continue;
                }
                let y = (r - root) / (tip - root) * fl.nv as f64;
                let lo = sample(&fl.lo, x, y) - thin1;
                let hi = sample(&fl.hi, x, y) + thin1;
                let c = (lo + hi) / 2.0;
                let mut psi = js::atan2(v, u);
                psi -= js::round((psi - c) / pitch1) * pitch1;
                let on_lo = psi - lo < hi - psi;
                let g = if on_lo { &fl.lo } else { &fl.hi };
                let ang = if on_lo { psi - lo } else { hi - psi };
                let dr = (sample(g, x, y + 0.5) - sample(g, x, y - 0.5)) / ((tip - root) / fl.nv as f64);
                let da = (sample(g, x + 0.5, y) - sample(g, x - 0.5, y)) / dz;
                let gap = ang * r / js::sqrt(1.0 + (r * dr).powi(2) + (r * da).powi(2));
                points += 1;
                if gap < low {
                    low = gap;
                }
            }
        }
        if low < min {
            min = low;
        }
        if low > max && low < f64::INFINITY {
            max = low;
        }
    }
    HypCheck { min, max, points, steps }
}

/// What `hypoidBuild` returns: everything about one pair.
#[derive(Clone, Debug)]
pub struct Built {
    pub d: Dims,
    pub flank: PinionFlank,
    pub check: HypCheck,
}
/// `hypoidBuild(p)`: everything about one pair, or why it cannot be made.
pub fn hypoid_build(p: &Value) -> Result<Built, Problem> {
    let d = hypoid_dims(p)?;
    let Some(flank) = pinion_flank(&d, 24, 16) else { return Err(bad("gear.err.hyp_open", json!({}))) };
    if !(flank.tip_width >= HYP_LIMITS.tip * d.mn) {
        return Err(bad("gear.err.hyp_pointed", json!({})));
    }
    let most1 = 2.0 * (flank.root[0] - 0.4 * d.mn);
    let most2 = 2.0 * (wheel_rim(&d).ri - 0.8 * d.mn);
    let b1 = truthy_num(p.get("bore"));
    if !(b1 >= 0.0 && b1 < most1) {
        return Err(bad("gear.err.hyp_bore", json!({ "max": js::fixed_num(most1, 2) })));
    }
    let b2 = truthy_num(p.get("bore2"));
    if !(b2 >= 0.0 && b2 < most2) {
        return Err(bad("gear.err.hyp_bore2", json!({ "max": js::fixed_num(most2, 2) })));
    }
    let check = hypoid_check(&d, &flank, 48, 0.0);
    Ok(Built { d, flank, check })
}
/// `hypoidProblem(p)`: why the pair cannot be made, or `None`.
pub fn hypoid_problem(p: &Value) -> Option<Problem> {
    hypoid_build(p).err()
}

/// The wheel's blank in the math frame.
#[derive(Clone, Copy, Debug)]
pub struct WheelRim {
    pub ri: f64,
    pub zi: f64,
    pub ro: f64,
    pub zo: f64,
    pub z_back: f64,
}
/// `wheelRim(d)`: root cone at the toe (ri, zi) and heel (ro, zo), and the flat back at zBack.
pub fn wheel_rim(d: &Dims) -> WheelRim {
    let (sd, cd) = (js::sin(d.p.delta2), js::cos(d.p.delta2));
    let at = |rho: f64| -> (f64, f64) {
        let h = -HYP_DED * d.mn * rho / d.big_r2();
        (rho * sd + h * cd, rho * cd - h * sd)
    };
    let (ri, zi) = at(d.ri);
    let (ro, zo) = at(d.ro);
    WheelRim { ri, zi, ro, zo, z_back: js::max(zi, zo) + 2.0 * d.mn }
}

/// `hypoidReadout(p)`: the numbers of the pair for display, or the problem.
pub fn hypoid_readout(p: &Value) -> Result<Value, Problem> {
    let b = hypoid_build(p)?;
    let (d, fl, ck) = (&b.d, &b.flank, &b.check);
    let outer_wheel = 2.0 * (d.ro * js::sin(d.p.delta2) + HYP_ADD * d.mn * d.ro / d.big_r2() * js::cos(d.p.delta2));
    Ok(json!({
        "ratio": d.ratio, "offset": d.e_off, "spiralPinion": d.b1 / DEG, "spiralWheel": d.b2 / DEG, "conePinion": d.p.delta1 / DEG,
        "coneWheel": d.p.delta2 / DEG, "meanPinion": d.p.big_r1, "meanWheel": d.p.big_r2,
        "outerPinion": 2.0 * fl.tip.iter().fold(f64::NEG_INFINITY, |a, b| js::max(a, *b)), "outerWheel": outer_wheel, "gap": ck.min,
        "meanModule": d.mn, "undercut": fl.undercut, "tipWidth": fl.tip_width,
    }))
}

// ---- the bodies: one closed, outward triangle mesh each, straight from the flank grids ----

/// What `meshMaker().done()` returns: positions, triangles (outward), the tag of each triangle and the volume.
#[derive(Clone, Debug)]
pub struct HypMesh {
    pub pos: Vec<f64>,
    pub tri: Vec<u32>,
    pub tags: Vec<&'static str>,
    pub volume: f64,
}
/// `meshMaker()`.
#[derive(Default)]
pub struct MeshMaker {
    pos: Vec<f64>,
    tri: Vec<u32>,
    tags: Vec<&'static str>,
}
impl MeshMaker {
    /// `vert(p)`.
    pub fn vert(&mut self, p: V3) -> usize {
        self.pos.extend_from_slice(&p);
        self.pos.len() / 3 - 1
    }
    /// `face(a, b, c, tag)`.
    pub fn face(&mut self, a: usize, b: usize, c: usize, tag: &'static str) {
        if a != b && b != c && a != c {
            self.tri.extend([a as u32, b as u32, c as u32]);
            self.tags.push(tag);
        }
    }
    /// `quad(a, b, c, e, tag)`.
    pub fn quad(&mut self, a: usize, b: usize, c: usize, e: usize, tag: &'static str) {
        self.face(a, b, c, tag);
        self.face(a, c, e, tag);
    }
    fn p(&self, v: usize) -> V3 {
        [self.pos[v * 3], self.pos[v * 3 + 1], self.pos[v * 3 + 2]]
    }
    /// `done()`.
    pub fn done(self) -> HypMesh {
        let p = &self.pos;
        let mut t = self.tri;
        let mut vol = 0.0;
        for c in t.chunks_exact(3) {
            let (a, b, cc) = (c[0] as usize * 3, c[1] as usize * 3, c[2] as usize * 3);
            vol += p[a] * (p[b + 1] * p[cc + 2] - p[b + 2] * p[cc + 1])
                + p[a + 1] * (p[b + 2] * p[cc] - p[b] * p[cc + 2])
                + p[a + 2] * (p[b] * p[cc + 1] - p[b + 1] * p[cc]);
        }
        vol /= 6.0;
        if vol < 0.0 {
            for c in t.chunks_exact_mut(3) {
                c.swap(1, 2);
            }
        }
        HypMesh { pos: self.pos, tri: t, tags: self.tags, volume: vol.abs() }
    }
}

struct Tooth {
    a: Vec<V3>,
    tip: Vec<V3>,
    b: Vec<V3>,
    root: Vec<V3>,
}
struct TIds {
    a: Vec<usize>,
    tip: Vec<usize>,
    b: Vec<usize>,
    root: Vec<usize>,
}
/// `toothRing(mm, rows, endTag)`: a toothed ring from rows of loops; returns the root-level rings of the first and last station.
fn tooth_ring(mm: &mut MeshMaker, rows: &[Vec<Tooth>], end_tag: &'static str) -> (Vec<usize>, Vec<usize>) {
    let ids: Vec<Vec<TIds>> = rows
        .iter()
        .map(|teeth| {
            teeth
                .iter()
                .map(|t| TIds {
                    a: t.a.iter().map(|p| mm.vert(*p)).collect(),
                    tip: t.tip.iter().map(|p| mm.vert(*p)).collect(),
                    b: t.b.iter().map(|p| mm.vert(*p)).collect(),
                    root: t.root.iter().map(|p| mm.vert(*p)).collect(),
                })
                .collect()
        })
        .collect();
    let loop_of = |st: &[TIds]| -> (Vec<usize>, Vec<&'static str>) {
        let (mut out, mut tag) = (Vec::new(), Vec::new());
        for t in st {
            let seq: Vec<usize> = t.a.iter().chain(&t.tip).chain(&t.b).chain(&t.root).copied().collect();
            let na = t.a.len() - 1;
            let nt = t.tip.len() + 1;
            for (i, v) in seq.iter().enumerate() {
                out.push(*v);
                tag.push(if i < na {
                    "flank"
                } else if i < na + nt {
                    "tip"
                } else if i < na + nt + na {
                    "flank"
                } else {
                    "root"
                });
            }
        }
        (out, tag)
    };
    let loops: Vec<(Vec<usize>, Vec<&'static str>)> = ids.iter().map(|s| loop_of(s)).collect();
    for i in 0..loops.len().saturating_sub(1) {
        let (a, b) = (&loops[i].0, &loops[i + 1].0);
        let n = a.len();
        for j in 0..n {
            let k = (j + 1) % n;
            mm.quad(a[j], a[k], b[k], b[j], loops[i].1[j]);
        }
    }
    let caps = |mm: &mut MeshMaker, st: &[TIds], flip: bool| {
        let mut f =
            |mm: &mut MeshMaker, a: usize, b: usize, c: usize| if flip { mm.face(a, c, b, end_tag) } else { mm.face(a, b, c, end_tag) };
        for t in st {
            let n = t.a.len();
            let a = &t.a;
            let b: Vec<usize> = t.b.iter().rev().copied().collect();
            for j in 0..n.saturating_sub(2) {
                f(mm, a[j], b[j], b[j + 1]);
                f(mm, a[j], b[j + 1], a[j + 1]);
            }
            let top: Vec<usize> = core::iter::once(a[n - 1]).chain(t.tip.iter().copied()).chain(core::iter::once(b[n - 1])).collect();
            for j in 0..top.len() - 1 {
                f(mm, a[n - 2], top[j + 1], top[j]);
            }
            f(mm, a[n - 2], b[n - 2], b[n - 1]);
        }
    };
    caps(mm, &ids[0], false);
    caps(mm, &ids[ids.len() - 1], true);
    let ring = |st: &[TIds]| -> Vec<usize> {
        st.iter().flat_map(|t| core::iter::once(t.a[0]).chain(core::iter::once(t.b[t.b.len() - 1])).chain(t.root.iter().copied())).collect()
    };
    (ring(&ids[0]), ring(&ids[ids.len() - 1]))
}

/// `disc(mm, outer, z, rb, flip, tag, cuts)`: close an end: the root ring to the bore circle (or a centre point). Returns the bore ring's ids.
fn disc(
    mm: &mut MeshMaker,
    outer: &[usize],
    z: f64,
    rb: f64,
    flip: bool,
    tag: &'static str,
    cuts: &dyn Fn(usize) -> usize,
) -> Option<Vec<usize>> {
    let n = outer.len();
    let f = |mm: &mut MeshMaker, a: usize, b: usize, c: usize| if flip { mm.face(a, c, b, tag) } else { mm.face(a, b, c, tag) };
    if !(rb > 0.0) {
        let c = mm.vert([0.0, 0.0, z]);
        for j in 0..n {
            f(mm, c, outer[(j + 1) % n], outer[j]);
        }
        return None;
    }
    let ang: Vec<f64> = outer.iter().map(|v| js::atan2(mm.pos[v * 3 + 1], mm.pos[v * 3])).collect();
    let inner: Vec<usize> = ang.iter().map(|a| mm.vert([rb * js::cos(*a), rb * js::sin(*a), z])).collect();
    let mut all = Vec::new();
    for j in 0..n {
        let k = (j + 1) % n;
        let m = cuts(j);
        let span = ang[k] - ang[j] - TAU * js::round((ang[k] - ang[j]) / TAU);
        let mut arc = vec![inner[j]];
        for i in 0..m.saturating_sub(1) {
            let a = ang[j] + span * (i + 1) as f64 / m as f64;
            arc.push(mm.vert([rb * js::cos(a), rb * js::sin(a), z]));
        }
        arc.push(inner[k]);
        f(mm, arc[0], outer[k], outer[j]);
        for i in 0..m {
            f(mm, arc[i], arc[i + 1], outer[k]);
        }
        all.extend_from_slice(&arc[..m]);
    }
    Some(all)
}

/// `pinionMesh(b)`: the pinion in its own frame: axis z, its toe face on z = 0.
pub fn pinion_mesh(b: &Built) -> HypMesh {
    let (d, fl) = (&b.d, &b.flank);
    let pitch = TAU / d.n1;
    let thin = d.backlash / 4.0 / d.p.r1;
    let rows: Vec<Vec<Tooth>> =
        fl.z.iter()
            .enumerate()
            .map(|(i, zz)| {
                let z = zz - d.za;
                let (rr, rt) = (fl.root[i], fl.tip[i]);
                let radius = |j: usize| rr + (rt - rr) * j as f64 / fl.nv as f64;
                let at = |r: f64, th: f64| -> V3 { [r * js::cos(th), r * js::sin(th), z] };
                (0..d.n1 as usize)
                    .map(|k| {
                        let kf = k as f64;
                        let from: Vec<f64> = fl.hi[i].iter().map(|v| v + thin + kf * pitch).collect();
                        let to: Vec<f64> = fl.lo[i].iter().map(|v| v - thin + (kf + 1.0) * pitch).collect();
                        let a: Vec<V3> = from.iter().enumerate().map(|(j, th)| at(radius(j), *th)).collect();
                        let bb: Vec<V3> = to.iter().enumerate().map(|(j, th)| at(radius(j), *th)).rev().collect();
                        let (t0, t1, r0) = (from[fl.nv], to[fl.nv], to[0]);
                        let r1 = fl.hi[i][0] + thin + (kf + 1.0) * pitch;
                        let tip: Vec<V3> = [1.0, 2.0].iter().map(|q| at(rt, t0 + (t1 - t0) * q / 3.0)).collect();
                        let root: Vec<V3> = [1.0, 2.0, 3.0].iter().map(|q| at(rr, r0 + (r1 - r0) * q / 4.0)).collect();
                        Tooth { a, tip, b: bb, root }
                    })
                    .collect()
            })
            .collect();
    let mut mm = MeshMaker::default();
    let (first, last) = tooth_ring(&mut mm, &rows, "end");
    let len = d.zb - d.za;
    let rb = d.bore / 2.0;
    let cuts = |j: usize| if j % 5 == 0 { 4 } else { 1 };
    let i0 = disc(&mut mm, &first, 0.0, rb, false, "start", &cuts);
    let i1 = disc(&mut mm, &last, len, rb, true, "end", &cuts);
    if rb > 0.0 {
        if let (Some(i0), Some(i1)) = (i0, i1) {
            for j in 0..i0.len() {
                let k = (j + 1) % i0.len();
                mm.quad(i0[k], i0[j], i1[j], i1[k], "bore");
            }
        }
    }
    mm.done()
}

/// `wheelMesh(b)`: the wheel in its own frame: axis z, the flat back on z = 0, the teeth upwards.
pub fn wheel_mesh(b: &Built) -> HypMesh {
    let d = &b.d;
    let rim = wheel_rim(d);
    let pitch = TAU / d.n2;
    let thin = d.backlash / 4.0 / d.p.r2;
    let (nu, nv) = (20usize, 10usize);
    let local = |p: V3| -> V3 { [p[0], -p[1], rim.z_back - p[2]] };
    let (sd, cd) = (js::sin(d.p.delta2), js::cos(d.p.delta2));
    let rows: Vec<Vec<Tooth>> = (0..=nu)
        .map(|i| {
            let rho = d.ri + d.f * i as f64 / nu as f64;
            let eta = |j: usize| -HYP_DED + (HYP_ADD + HYP_DED) * j as f64 / nv as f64;
            let cone = |e: f64, th: f64| -> V3 {
                let h = e * d.mn * rho / d.big_r2();
                let q = rho * sd + h * cd;
                [q * js::cos(th), q * js::sin(th), rho * cd - h * sd]
            };
            let az = |p: V3| js::atan2(p[1], p[0]);
            let mid = d.theta_t(rho);
            let near = |th: f64| th - js::round((th - mid) / TAU) * TAU;
            let low_p: Vec<V3> = (0..=nv).map(|j| wheel_point(d, -1.0, rho, eta(j), thin)).collect();
            let up_p: Vec<V3> = (0..=nv).map(|j| wheel_point(d, 1.0, rho, eta(j), thin)).collect();
            let t0 = near(az(low_p[nv]));
            let t1 = near(az(up_p[nv]));
            let r0 = near(az(up_p[0]));
            let r1 = near(az(low_p[0])) + pitch;
            (0..d.n2 as usize)
                .map(|k| {
                    let turn = |p: V3| local(rot_z(p, k as f64 * pitch));
                    Tooth {
                        a: low_p.iter().map(|p| turn(*p)).collect(),
                        tip: [1.0, 2.0].iter().map(|q| turn(cone(HYP_ADD, t0 + (t1 - t0) * q / 3.0))).collect(),
                        b: up_p.iter().map(|p| turn(*p)).rev().collect(),
                        root: [1.0, 2.0, 3.0].iter().map(|q| turn(cone(-HYP_DED, r0 + (r1 - r0) * q / 4.0))).collect(),
                    }
                })
                .collect()
        })
        .collect();
    let mut mm = MeshMaker::default();
    let (first, last) = tooth_ring(&mut mm, &rows, "end");
    let rb = d.bore2 / 2.0;
    let toe_z = rim.z_back - rim.zi;
    let one = |_: usize| 1usize;
    let front = disc(&mut mm, &first, toe_z, rb, false, "front", &one);
    let low: Vec<usize> = last.iter().map(|v| mm.vert([mm.pos[v * 3], mm.pos[v * 3 + 1], 0.0])).collect();
    for j in 0..low.len() {
        let k = (j + 1) % low.len();
        mm.quad(last[j], last[k], low[k], low[j], "outer");
    }
    let back = disc(&mut mm, &low, 0.0, rb, true, "start", &one);
    if rb > 0.0 {
        if let (Some(front), Some(back)) = (front, back) {
            let ang = |mm: &MeshMaker, v: usize| -> f64 {
                let a = js::atan2(mm.pos[v * 3 + 1], mm.pos[v * 3]);
                if a < 0.0 { a + TAU } else { a }
            };
            let sorted = |mm: &MeshMaker, ids: &[usize]| -> Vec<usize> {
                let mut s = 0;
                for (i, v) in ids.iter().enumerate() {
                    if ang(mm, *v) < ang(mm, ids[s]) {
                        s = i;
                    }
                }
                ids[s..].iter().chain(&ids[..s]).copied().collect()
            };
            let (t, bt) = (sorted(&mm, &front), sorted(&mm, &back));
            zip(&mut mm, &t, &bt);
        }
    }
    mm.done()
}

/// `zip(mm, top, bot, ang)`: join two rings round the z axis (different vertex angles) into a tube; both are in one angular order.
fn zip(mm: &mut MeshMaker, top: &[usize], bot: &[usize]) {
    let ang = |mm: &MeshMaker, v: usize| -> f64 {
        let a = js::atan2(mm.pos[v * 3 + 1], mm.pos[v * 3]);
        if a < 0.0 { a + TAU } else { a }
    };
    let (na, nb) = (top.len(), bot.len());
    let step = if (ang(mm, top[1]) - ang(mm, top[0]) + TAU) % TAU < core::f64::consts::PI { 1 } else { -1 };
    let rev = |r: &[usize]| -> Vec<usize> { core::iter::once(r[0]).chain(r[1..].iter().rev().copied()).collect() };
    let tt: Vec<usize> = if step > 0 { top.to_vec() } else { rev(top) };
    let bb: Vec<usize> = if step > 0 { bot.to_vec() } else { rev(bot) };
    let at = |mm: &MeshMaker, ring: &[usize], i: usize| -> f64 { if i < ring.len() { ang(mm, ring[i]) } else { ang(mm, ring[0]) + TAU } };
    let (mut i, mut j) = (0usize, 0usize);
    while i < na || j < nb {
        let adv = i < na && (j >= nb || at(mm, &tt, i + 1) <= at(mm, &bb, j + 1));
        if adv {
            mm.face(tt[i % na], tt[(i + 1) % na], bb[j % nb], "bore");
            i += 1;
        } else {
            mm.face(bb[(j + 1) % nb], bb[j % nb], tt[i % na], "bore");
            j += 1;
        }
    }
}

/// `hypoidMatrix(d)`: the pinion's own frame (pinionMesh) placed in the wheel's own frame (wheelMesh): column-major 4x4.
pub fn hypoid_matrix(d: &Dims) -> [f64; 16] {
    let rim = wheel_rim(d);
    let v = |a: V3| [a[0], -a[1], -a[2]];
    let (a1, big_a1) = (d.a1(), d.big_a1());
    let o = [big_a1[0] + d.za * a1[0], big_a1[1] + d.za * a1[1], big_a1[2] + d.za * a1[2]];
    let (x, y, z) = (v(d.x1), v(d.y1), v(a1));
    [x[0], x[1], x[2], 0.0, y[0], y[1], y[2], 0.0, z[0], z[1], z[2], 0.0, o[0], -o[1], rim.z_back - o[2], 1.0]
}

// ---- JSON forms (the shapes the JavaScript objects have), for tests and callers that hold documents ----

impl Problem {
    /// `[key, vars]`.
    pub fn to_json(&self) -> Value {
        json!([self.0, self.1])
    }
}
impl Dims {
    /// The object `hypoidDims` returns (without its three functions).
    pub fn to_json(&self) -> Value {
        let p = &self.p;
        let mut m = serde_json::Map::new();
        let mut put = |k: &str, v: Value| {
            m.insert(k.to_string(), v);
        };
        for (k, v) in
            [("e", p.e), ("delta1", p.delta1), ("delta2", p.delta2), ("r1", p.r1), ("r2", p.r2), ("R1", p.big_r1), ("R2", p.big_r2)]
        {
            put(k, json!(v));
        }
        for (k, v) in [("M", p.m), ("g1", p.g1), ("g2", p.g2), ("nn", p.nn), ("a1", p.a1), ("A1", p.big_a1)] {
            put(k, json!(v));
        }
        for (k, v) in [
            ("off", p.off),
            ("N1", self.n1),
            ("N2", self.n2),
            ("ratio", self.ratio),
            ("m", self.m),
            ("F", self.f),
            ("E", self.e_off),
            ("offSign", self.off_sign),
            ("s", self.s),
        ] {
            put(k, json!(v));
        }
        put("hand", json!(self.hand));
        put("below", json!(self.below));
        for (k, v) in
            [("alpha", self.alpha), ("b2", self.b2), ("b1", self.b1), ("mn", self.mn), ("rc", self.rc), ("Ro", self.ro), ("Ri", self.ri)]
        {
            put(k, json!(v));
        }
        put("x1", json!(self.x1));
        put("y1", json!(self.y1));
        for (k, v) in [
            ("backlash", self.backlash),
            ("bore", self.bore),
            ("bore2", self.bore2),
            ("d2", self.d2),
            ("k", self.k),
            ("Ca", self.ca),
            ("branch", self.branch),
            ("Cl", self.cl),
            ("half", self.half),
            ("za", self.za),
            ("zb", self.zb),
        ] {
            put(k, json!(v));
        }
        Value::Object(m)
    }
}
impl Contact {
    /// The object `contactAt` returns.
    pub fn to_json(&self) -> Value {
        json!({ "phi": self.phi, "P": self.p, "N": self.n, "f": self.f, "z": self.z, "r": self.r, "psi": self.psi, "q": self.q, "n": self.nn })
    }
}
impl PinionFlank {
    /// The object `pinionFlank` returns (its grids).
    pub fn to_json(&self) -> Value {
        json!({ "z": self.z, "root": self.root, "tip": self.tip, "lo": self.lo, "hi": self.hi, "undercut": self.undercut, "tipWidth": self.tip_width })
    }
}
impl HypCheck {
    /// The object `hypoidCheck` returns.
    pub fn to_json(&self) -> Value {
        json!({ "min": self.min, "max": self.max, "points": self.points, "steps": self.steps })
    }
}
impl WheelRim {
    /// The object `wheelRim` returns.
    pub fn to_json(&self) -> Value {
        json!({ "ri": self.ri, "zi": self.zi, "ro": self.ro, "zo": self.zo, "zBack": self.z_back })
    }
}
