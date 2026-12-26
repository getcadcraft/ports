//! The matrix and quaternion helpers of `render/anim.js` (decompose, compose, slerp, eulerToQuat, quatToEuler,
//! pathKey) and the 3-vector helpers of `geom-vec.js` that the animation modules (`anim/*.js`) stand on. The rest of
//! `render/anim.js` (the animation document, keys and curves) is not in this tree; the animation modules here take
//! what they need from it as plain arguments. Matrices are 16 numbers, column-major; quaternions are `[x, y, z, w]`.

use crate::js::{hypot, hypot3};
use crate::jsmath::JsMath;

pub type M16 = [f64; 16];
pub type V3 = [f64; 3];
pub type Q4 = [f64; 4];

pub const IDENT: M16 = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];
const DEG: f64 = std::f64::consts::PI / 180.0;

pub fn add3(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
pub fn sub3(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
pub fn scale3(a: V3, s: f64) -> V3 {
    [a[0] * s, a[1] * s, a[2] * s]
}
pub fn dot3(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub fn cross3(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
pub fn len3(a: V3) -> f64 {
    hypot3(a[0], a[1], a[2])
}
/// `unit3`: a zero vector is divided by 1 (it stays zero).
pub fn unit3(a: V3) -> V3 {
    let l = hypot3(a[0], a[1], a[2]);
    let l = if l == 0.0 || l.is_nan() { 1.0 } else { l };
    [a[0] / l, a[1] / l, a[2] / l]
}

/// `pathKey(path)`: the numbers joined with "/".
pub fn path_key(path: &[f64]) -> String {
    path.iter().map(|x| crate::js::num_str(*x)).collect::<Vec<_>>().join("/")
}

/// A placement matrix as position, rotation (unit quaternion) and scale (a mirror shows as a negative x scale).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Trs {
    pub t: V3,
    pub q: Q4,
    pub s: V3,
}

pub fn decompose(m: &M16) -> Trs {
    let col = |c: usize| [m[c * 4], m[c * 4 + 1], m[c * 4 + 2]];
    let (mut x, mut y, mut z) = (col(0), col(1), col(2));
    let (mut sx, sy, sz) = (hypot(&x), hypot(&y), hypot(&z));
    let det = x[0] * (y[1] * z[2] - y[2] * z[1]) - x[1] * (y[0] * z[2] - y[2] * z[0]) + x[2] * (y[0] * z[1] - y[1] * z[0]);
    if det < 0.0 {
        sx = -sx;
    }
    let n = |v: V3, s: f64| if s.abs() > 1e-12 { [v[0] / s, v[1] / s, v[2] / s] } else { v };
    x = n(x, sx);
    y = n(y, sy);
    z = n(z, sz);
    let (m00, m10, m20) = (x[0], x[1], x[2]);
    let (m01, m11, m21) = (y[0], y[1], y[2]);
    let (m02, m12, m22) = (z[0], z[1], z[2]);
    let tr = m00 + m11 + m22;
    let q: Q4 = if tr > 0.0 {
        let s = (tr + 1.0).sqrt() * 2.0;
        [(m21 - m12) / s, (m02 - m20) / s, (m10 - m01) / s, 0.25 * s]
    } else if m00 > m11 && m00 > m22 {
        let s = (1.0 + m00 - m11 - m22).sqrt() * 2.0;
        [0.25 * s, (m01 + m10) / s, (m02 + m20) / s, (m21 - m12) / s]
    } else if m11 > m22 {
        let s = (1.0 + m11 - m00 - m22).sqrt() * 2.0;
        [(m01 + m10) / s, 0.25 * s, (m12 + m21) / s, (m02 - m20) / s]
    } else {
        let s = (1.0 + m22 - m00 - m11).sqrt() * 2.0;
        [(m02 + m20) / s, (m12 + m21) / s, 0.25 * s, (m10 - m01) / s]
    };
    let ql = hypot(&q);
    let ql = if ql == 0.0 || ql.is_nan() { 1.0 } else { ql };
    Trs { t: [m[12], m[13], m[14]], q: [q[0] / ql, q[1] / ql, q[2] / ql, q[3] / ql], s: [sx, sy, sz] }
}

pub fn compose(t: V3, q: Q4, s: V3) -> M16 {
    let [x, y, z, w] = q;
    let (xx, yy, zz, xy, xz, yz, wx, wy, wz) = (x * x, y * y, z * z, x * y, x * z, y * z, w * x, w * y, w * z);
    [
        (1.0 - 2.0 * (yy + zz)) * s[0],
        2.0 * (xy + wz) * s[0],
        2.0 * (xz - wy) * s[0],
        0.0,
        2.0 * (xy - wz) * s[1],
        (1.0 - 2.0 * (xx + zz)) * s[1],
        2.0 * (yz + wx) * s[1],
        0.0,
        2.0 * (xz + wy) * s[2],
        2.0 * (yz - wx) * s[2],
        (1.0 - 2.0 * (xx + yy)) * s[2],
        0.0,
        t[0],
        t[1],
        t[2],
        1.0,
    ]
}
pub fn compose_trs(d: &Trs) -> M16 {
    compose(d.t, d.q, d.s)
}

/// Spherical blend of two unit quaternions, the short way round.
pub fn slerp(a: Q4, b: Q4, k: f64) -> Q4 {
    let mut d = a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3];
    let bb: Q4 = if d < 0.0 { [-b[0], -b[1], -b[2], -b[3]] } else { b };
    d = d.abs();
    if d > 0.9995 {
        let r = [a[0] + (bb[0] - a[0]) * k, a[1] + (bb[1] - a[1]) * k, a[2] + (bb[2] - a[2]) * k, a[3] + (bb[3] - a[3]) * k];
        let l = hypot(&r);
        let l = if l == 0.0 || l.is_nan() { 1.0 } else { l };
        return [r[0] / l, r[1] / l, r[2] / l, r[3] / l];
    }
    let th = d.min(1.0).jacos();
    let sn = th.jsin();
    let wa = ((1.0 - k) * th).jsin() / sn;
    let wb = (k * th).jsin() / sn;
    [a[0] * wa + bb[0] * wb, a[1] * wa + bb[1] * wb, a[2] * wa + bb[2] * wb, a[3] * wa + bb[3] * wb]
}

pub fn qmul(a: Q4, b: Q4) -> Q4 {
    [
        a[3] * b[0] + a[0] * b[3] + a[1] * b[2] - a[2] * b[1],
        a[3] * b[1] - a[0] * b[2] + a[1] * b[3] + a[2] * b[0],
        a[3] * b[2] + a[0] * b[1] - a[1] * b[0] + a[2] * b[3],
        a[3] * b[3] - a[0] * b[0] - a[1] * b[1] - a[2] * b[2],
    ]
}

/// XYZ angles in degrees (X first, then Y, then Z, all in the parent's axes) → a unit quaternion.
pub fn euler_to_quat(e: V3) -> Q4 {
    let h = |a: f64| (a * DEG) / 2.0;
    let qx = [h(e[0]).jsin(), 0.0, 0.0, h(e[0]).jcos()];
    let qy = [0.0, h(e[1]).jsin(), 0.0, h(e[1]).jcos()];
    let qz = [0.0, 0.0, h(e[2]).jsin(), h(e[2]).jcos()];
    qmul(qz, qmul(qy, qx))
}

/// A unit quaternion → XYZ angles in degrees; `near` picks, of the equal answers, the one closest to it.
pub fn quat_to_euler(q: Q4, near: Option<V3>) -> V3 {
    let [x, y, z, w] = q;
    let r00 = 1.0 - 2.0 * (y * y + z * z);
    let r10 = 2.0 * (x * y + w * z);
    let r20 = 2.0 * (x * z - w * y);
    let r21 = 2.0 * (y * z + w * x);
    let r22 = 1.0 - 2.0 * (x * x + y * y);
    let r01 = 2.0 * (x * y - w * z);
    let r11 = 1.0 - 2.0 * (x * x + z * z);
    let sy = (-r20).clamp(-1.0, 1.0);
    let e0: V3 = if sy.abs() < 0.999999 { [r21.jatan2(r22), sy.jasin(), r10.jatan2(r00)] } else { [(r01 * sy).jatan2(r11), sy.jasin(), 0.0] };
    let e = [e0[0] / DEG, e0[1] / DEG, e0[2] / DEG];
    let Some(near) = near else { return e };
    let alt = [e[0] + 180.0, 180.0 - e[1], e[2] + 180.0];
    let wrap = |a: f64, n: f64| a + 360.0 * crate::js::round((n - a) / 360.0);
    let fit = |c: V3| [wrap(c[0], near[0]), wrap(c[1], near[1]), wrap(c[2], near[2])];
    let a = fit(e);
    let b = fit(alt);
    let dist = |c: V3| (c[0] - near[0]).abs() + (c[1] - near[1]).abs() + (c[2] - near[2]).abs();
    if dist(b) + 1e-9 < dist(a) {
        b
    } else {
        a
    }
}
