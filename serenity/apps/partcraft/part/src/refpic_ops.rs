//! refpic.js (0.17.0; lib/refpic, the same file in ModelCraft and PartCraft): what `refpic.rs` leaves — a picture's place on its
//! plane and the edits to it. `newPic`, `heightOf`, `picToWorld` / `worldToPic`, `corners`, `moveBy`, `turnBy`, `flip`,
//! `setOpacity`, `setWidth`, the tone of a picture (`setBrightness`, `setContrast`, `resetTone`, `adjust`, `adjustKey`,
//! `adjustPixels`), `scaleBy2`, `homography` / `applyH`, `checkQuad` and `rectify` (a slanted photo straightened).
//!
//! A picture is [`Pic`] (the fields of the JS object that the maths reads; `brightness` and `contrast` are kept only when not 0).
//! Errors are [`RefpicError`] `{ code, vars }` with the JS's keys (`refpic.err.*`). `rectify` writes its picture the way a
//! `Uint8ClampedArray` does (round half to even, clamped; NaN is 0).

use crate::js;
use serde_json::{Value, json};

/// `{ code, vars }`: the error a function throws, with a key of the app's words.
#[derive(Debug, Clone, PartialEq)]
pub struct RefpicError {
    pub code: &'static str,
    pub vars: Value,
}

fn err(code: &'static str) -> RefpicError {
    RefpicError { code, vars: json!({}) }
}

type V3 = [f64; 3];

/// An orthonormal frame in the model's units: `o` a point of the plane, `x` and `y` in it, `n` square to it.
#[derive(Debug, Clone, PartialEq)]
pub struct Plane {
    pub o: V3,
    pub x: V3,
    pub y: V3,
    pub n: V3,
}

/// A reference picture.
#[derive(Debug, Clone, PartialEq)]
pub struct Pic {
    pub id: String,
    pub name: String,
    pub data: String,
    pub iw: f64,
    pub ih: f64,
    pub plane: Plane,
    pub cx: f64,
    pub cy: f64,
    pub width: f64,
    pub angle: f64,
    pub flip_h: bool,
    pub flip_v: bool,
    pub opacity: f64,
    pub locked: bool,
    pub hidden: bool,
    pub brightness: Option<f64>,
    pub contrast: Option<f64>,
}

fn fin(v: &[f64]) -> bool {
    v.iter().all(|x| x.is_finite())
}
fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn mul(a: V3, k: f64) -> V3 {
    [a[0] * k, a[1] * k, a[2] * k]
}
fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// `newPic({ id, name, data, iw, ih, plane, width, center })`: a picture 0.6 opaque, upright, not locked or hidden.
#[allow(clippy::too_many_arguments)]
pub fn new_pic(
    id: &str,
    name: &str,
    data: &str,
    iw: f64,
    ih: f64,
    plane: Plane,
    width: Option<f64>,
    center: [f64; 2],
) -> Result<Pic, RefpicError> {
    let bad = |v: f64| !js::is_integer(v) || v < 1.0 || v > 8192.0;
    if bad(iw) || bad(ih) {
        return Err(RefpicError { code: "refpic.err.size", vars: json!({ "max": 8192 }) });
    }
    Ok(Pic {
        id: id.to_string(),
        name: name.to_string(),
        data: data.to_string(),
        iw,
        ih,
        plane,
        cx: center[0],
        cy: center[1],
        width: width.unwrap_or(1.0),
        angle: 0.0,
        flip_h: false,
        flip_v: false,
        opacity: 0.6,
        locked: false,
        hidden: false,
        brightness: None,
        contrast: None,
    })
}

/// `heightOf(p)`: width * ih / iw.
pub fn height_of(p: &Pic) -> f64 {
    (p.width * p.ih) / p.iw
}

/// `picToWorld(p, px, py)`: a pixel of the picture → a point of space.
pub fn pic_to_world(p: &Pic, px: f64, py: f64) -> V3 {
    let mut sx = px / p.iw - 0.5;
    let mut sy = 0.5 - py / p.ih;
    if p.flip_h {
        sx = -sx;
    }
    if p.flip_v {
        sy = -sy;
    }
    let lx = sx * p.width;
    let ly = sy * height_of(p);
    let a = (p.angle * std::f64::consts::PI) / 180.0;
    let (c, s) = (a.cos(), a.sin());
    let u = p.cx + lx * c - ly * s;
    let v = p.cy + lx * s + ly * c;
    add(add(p.plane.o, mul(p.plane.x, u)), mul(p.plane.y, v))
}

/// `worldToPic(p, w)`: a point of space (projected onto the plane first) → a pixel of the picture.
pub fn world_to_pic(p: &Pic, w: V3) -> [f64; 2] {
    let d = sub(w, p.plane.o);
    let u = dot(d, p.plane.x) - p.cx;
    let v = dot(d, p.plane.y) - p.cy;
    let a = (-p.angle * std::f64::consts::PI) / 180.0;
    let (c, s) = (a.cos(), a.sin());
    let lx = u * c - v * s;
    let ly = u * s + v * c;
    let mut sx = lx / p.width;
    let mut sy = ly / height_of(p);
    if p.flip_h {
        sx = -sx;
    }
    if p.flip_v {
        sy = -sy;
    }
    [(sx + 0.5) * p.iw, (0.5 - sy) * p.ih]
}

/// `corners(p)`: top-left, top-right, bottom-right, bottom-left of the unflipped picture, in space.
pub fn corners(p: &Pic) -> [V3; 4] {
    [(0.0, 0.0), (p.iw, 0.0), (p.iw, p.ih), (0.0, p.ih)].map(|(x, y)| pic_to_world(p, x, y))
}

/// `moveBy(p, from, to)`: the picture moves by the plane part of (to - from).
pub fn move_by(p: &Pic, from: V3, to: V3) -> Pic {
    let d = sub(to, from);
    Pic { cx: p.cx + dot(d, p.plane.x), cy: p.cy + dot(d, p.plane.y), ..p.clone() }
}

/// `turnBy(p, deg)`: the angle stays in -180 to 180.
pub fn turn_by(p: &Pic, deg: f64) -> Result<Pic, RefpicError> {
    if !deg.is_finite() {
        return Err(err("refpic.err.number"));
    }
    let a = (((p.angle + deg) % 360.0) + 360.0) % 360.0;
    Ok(Pic { angle: if a > 180.0 { a - 360.0 } else { a }, ..p.clone() })
}

/// `flip(p, axis)`: 'v' flips up-down, anything else left-right.
pub fn flip(p: &Pic, axis: &str) -> Pic {
    if axis == "v" { Pic { flip_v: !p.flip_v, ..p.clone() } } else { Pic { flip_h: !p.flip_h, ..p.clone() } }
}

/// `setOpacity(p, x)`: 0.05 to 1; a value that is not finite keeps the old one.
pub fn set_opacity(p: &Pic, x: f64) -> Pic {
    Pic { opacity: js::max(0.05, js::min(1.0, if x.is_finite() { x } else { p.opacity })), ..p.clone() }
}

/// `tone(x)`: a whole number -100 to 100 (0 for anything else).
pub fn tone(x: f64) -> f64 {
    if !x.is_finite() {
        return 0.0;
    }
    let v = js::max(-100.0, js::min(100.0, js::round(x)));
    if v == 0.0 { 0.0 } else { v }
}

fn with_tone(p: &Pic, brightness: bool, x: f64) -> Pic {
    let mut out = p.clone();
    let v = tone(x);
    let slot = if brightness { &mut out.brightness } else { &mut out.contrast };
    *slot = if v != 0.0 { Some(v) } else { None };
    out
}
/// `setBrightness(p, x)`: how the picture is SHOWN; `data` is never changed.
pub fn set_brightness(p: &Pic, x: f64) -> Pic {
    if x.is_finite() { with_tone(p, true, x) } else { p.clone() }
}
/// `setContrast(p, x)`.
pub fn set_contrast(p: &Pic, x: f64) -> Pic {
    if x.is_finite() { with_tone(p, false, x) } else { p.clone() }
}
/// `resetTone(p)`.
pub fn reset_tone(p: &Pic) -> Pic {
    with_tone(&with_tone(p, true, 0.0), false, 0.0)
}

/// `adjust(p)`: None when both are 0, else (gain, shift): a shown level = gain * level + shift (0..255), alpha untouched.
pub fn adjust(p: &Pic) -> Option<(f64, f64)> {
    let b = tone(p.brightness.unwrap_or(0.0));
    let c = tone(p.contrast.unwrap_or(0.0));
    if b == 0.0 && c == 0.0 {
        return None;
    }
    let gain = if c <= 0.0 { 1.0 + c / 100.0 } else { 1.0 + (c / 100.0) * 3.0 };
    Some((gain, 128.0 - 128.0 * gain + (b / 100.0) * 128.0))
}

/// `adjustKey(p)`: '' when neutral, else a text that changes with the two numbers.
pub fn adjust_key(p: &Pic) -> String {
    if adjust(p).is_some() {
        format!("{}/{}", js::num_str(tone(p.brightness.unwrap_or(0.0))), js::num_str(tone(p.contrast.unwrap_or(0.0))))
    } else {
        String::new()
    }
}

/// `adjustPixels(data, p)`: in place, RGBA bytes (alpha untouched).
pub fn adjust_pixels(data: &mut [u8], p: &Pic) {
    let Some((gain, shift)) = adjust(p) else { return };
    let lut: Vec<u8> = (0..256).map(|v| js::round(js::max(0.0, js::min(255.0, gain * f64::from(v) + shift))) as u8).collect();
    for px in data.chunks_mut(4) {
        for c in px.iter_mut().take(3) {
            *c = lut.get(usize::from(*c)).copied().unwrap_or(0);
        }
    }
}

/// `setWidth(p, w)`: the picture's width in model units.
pub fn set_width(p: &Pic, w: f64) -> Result<Pic, RefpicError> {
    if !(w > 0.0) || !w.is_finite() {
        return Err(err("refpic.err.number"));
    }
    Ok(Pic { width: w, ..p.clone() })
}

/// `scaleBy2(p, A, B, real)` → (picture, factor): scaled about A so that the distance A to B becomes `real`.
pub fn scale_by2(p: &Pic, a: V3, b: V3, real: f64) -> Result<(Pic, f64), RefpicError> {
    if !(real > 0.0) || !real.is_finite() {
        return Err(err("refpic.err.distance"));
    }
    let (a, b) = (sub(a, p.plane.o), sub(b, p.plane.o));
    let (au, av, bu, bv) = (dot(a, p.plane.x), dot(a, p.plane.y), dot(b, p.plane.x), dot(b, p.plane.y));
    let d = js::hypot2(bu - au, bv - av);
    if !(d > 1e-12) {
        return Err(err("refpic.err.same_point"));
    }
    let k = real / d;
    Ok((Pic { width: p.width * k, cx: au + (p.cx - au) * k, cy: av + (p.cy - av) * k, ..p.clone() }, k))
}

/// `homography(from, to)`: the 3x3 (row-major) taking the four points `from` to the four points `to`.
#[allow(clippy::indexing_slicing)]
pub fn homography(from: &[[f64; 2]; 4], to: &[[f64; 2]; 4]) -> Result<[f64; 9], RefpicError> {
    let mut a: Vec<[f64; 9]> = Vec::with_capacity(8);
    for i in 0..4 {
        let [x, y] = from[i];
        let [u, v] = to[i];
        a.push([x, y, 1.0, 0.0, 0.0, 0.0, -u * x, -u * y, u]);
        a.push([0.0, 0.0, 0.0, x, y, 1.0, -v * x, -v * y, v]);
    }
    for c in 0..8 {
        let mut m = c;
        for r in c + 1..8 {
            if a[r][c].abs() > a[m][c].abs() {
                m = r;
            }
        }
        if a[m][c].abs() < 1e-12 {
            return Err(err("refpic.err.quad"));
        }
        a.swap(c, m);
        for r in 0..8 {
            if r == c {
                continue;
            }
            let f = a[r][c] / a[c][c];
            if f != 0.0 && !f.is_nan() {
                let pivot = a[c];
                for k in c..9 {
                    a[r][k] -= f * pivot[k];
                }
            }
        }
    }
    let mut h = [1.0; 9];
    for i in 0..8 {
        h[i] = a[i][8] / a[i][i];
    }
    Ok(h)
}

/// `applyH(H, x, y)`.
pub fn apply_h(h: &[f64; 9], x: f64, y: f64) -> [f64; 2] {
    let w = h[6] * x + h[7] * y + h[8];
    [(h[0] * x + h[1] * y + h[2]) / w, (h[3] * x + h[4] * y + h[5]) / w]
}

/// `checkQuad(q)`: a convex quadrilateral with some area, corners in order (either way round).
#[allow(clippy::indexing_slicing)]
pub fn check_quad(q: &[[f64; 2]; 4]) -> Result<(), RefpicError> {
    let (mut sign, mut area) = (0.0f64, 0.0f64);
    for i in 0..4 {
        let (a, b, c) = (q[i], q[(i + 1) % 4], q[(i + 2) % 4]);
        let z = (b[0] - a[0]) * (c[1] - b[1]) - (b[1] - a[1]) * (c[0] - b[0]);
        if z.abs() < 1e-9 {
            return Err(err("refpic.err.quad"));
        }
        if sign != 0.0 && js::sign(z) != sign {
            return Err(err("refpic.err.quad"));
        }
        sign = js::sign(z);
        area += a[0] * b[1] - b[0] * a[1];
    }
    if area.abs() / 2.0 < 4.0 {
        return Err(err("refpic.err.quad"));
    }
    Ok(())
}

/// A photo: `w` x `h` RGBA bytes.
#[derive(Debug, Clone)]
pub struct Rgba {
    pub w: f64,
    pub h: f64,
    pub data: Vec<u8>,
}

/// What `rectify` returns: the straightened picture and the real size it stands for.
#[derive(Debug, Clone, PartialEq)]
pub struct Rectified {
    pub w: usize,
    pub h: usize,
    pub data: Vec<u8>,
    pub width: f64,
    pub height: f64,
}

/// A `Uint8ClampedArray` store: NaN is 0, clamped, rounded half to even.
fn clamp_u8(x: f64) -> u8 {
    if x.is_nan() || x <= 0.0 {
        return 0;
    }
    if x >= 255.0 {
        return 255;
    }
    let f = x.floor();
    let d = x - f;
    let r = if d < 0.5 {
        f
    } else if d > 0.5 || (f % 2.0) != 0.0 {
        f + 1.0
    } else {
        f
    };
    r as u8
}

/// `rectify(img, corners4, realW, realH, { maxPx })`: a photo taken at a slant straightened (outside the photo: transparent).
pub fn rectify(img: &Rgba, q: &[[f64; 2]; 4], real_w: f64, real_h: f64, max_px: f64) -> Result<Rectified, RefpicError> {
    if !(real_w > 0.0 && real_h > 0.0) || !fin(&[real_w, real_h]) {
        return Err(err("refpic.err.distance"));
    }
    if !q.iter().all(|p| fin(p)) {
        return Err(err("refpic.err.quad"));
    }
    check_quad(q)?;
    let scale = max_px / js::max(real_w, real_h);
    let wf = js::max(1.0, js::round(real_w * scale));
    let hf = js::max(1.0, js::round(real_h * scale));
    if !(wf * hf * 4.0 < 1.0e9) {
        return Err(err("refpic.err.distance"));
    }
    let (w, h) = (wf as usize, hf as usize);
    let hm = homography(&[[0.0, 0.0], [wf, 0.0], [wf, hf], [0.0, hf]], q)?;
    let mut out = vec![0u8; w * h * 4];
    let (sw, sh) = (img.w, img.h);
    let px = |xx: f64, yy: f64| -> f64 {
        let cx = js::max(0.0, js::min(sw - 1.0, xx));
        let cy = js::max(0.0, js::min(sh - 1.0, yy));
        (cy * sw + cx) * 4.0
    };
    let src = |at: f64, c: usize| -> f64 {
        if at >= 0.0 && at.fract() == 0.0 { img.data.get(at as usize + c).map_or(f64::NAN, |b| f64::from(*b)) } else { f64::NAN }
    };
    for j in 0..h {
        for i in 0..w {
            let [x, y] = apply_h(&hm, i as f64 + 0.5, j as f64 + 0.5);
            let o = (j * w + i) * 4;
            let (fx, fy) = (x - 0.5, y - 0.5);
            let (x0, y0) = (fx.floor(), fy.floor());
            if x < 0.0 || y < 0.0 || x > sw || y > sh {
                continue;
            }
            let (tx, ty) = (fx - x0, fy - y0);
            let p00 = px(x0, y0);
            let p10 = px(x0 + 1.0, y0);
            let p01 = px(x0, y0 + 1.0);
            let p11 = px(x0 + 1.0, y0 + 1.0);
            for c in 0..4 {
                let v = src(p00, c) * (1.0 - tx) * (1.0 - ty)
                    + src(p10, c) * tx * (1.0 - ty)
                    + src(p01, c) * (1.0 - tx) * ty
                    + src(p11, c) * tx * ty;
                if let Some(b) = out.get_mut(o + c) {
                    *b = clamp_u8(v);
                }
            }
        }
    }
    Ok(Rectified { w, h, data: out, width: real_w, height: real_h })
}

#[cfg(test)]
mod tests {
    use super::clamp_u8;

    #[test]
    fn clamped_store_rounds_half_to_even() {
        assert_eq!(
            [
                clamp_u8(0.5),
                clamp_u8(1.5),
                clamp_u8(2.5),
                clamp_u8(2.4),
                clamp_u8(2.6),
                clamp_u8(-3.0),
                clamp_u8(300.0),
                clamp_u8(f64::NAN)
            ],
            [0, 2, 2, 2, 3, 0, 255, 0]
        );
    }
}
