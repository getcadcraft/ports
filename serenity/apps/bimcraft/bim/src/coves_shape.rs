//! coves-shape.js (BimCraft 0.17.0), the pure parts: the light cove and strip profiles, the strip's settings, the glow colours of a lit
//! strip and the light points along a strip (`stripLamps`). No DOM, no mesh code.

#![allow(clippy::arithmetic_side_effects, clippy::indexing_slicing)]

use serde_json::{Value as J, json};

use crate::js::{self, round};
use crate::jsv::{get, jnum, num, truthy};

pub const COVE_PROFILE_ID: &str = "cove-lit-trough";
pub const STRIP_PROFILE_ID: &str = "cove-light-strip";
pub const KELVIN_MIN: f64 = 2200.0;
pub const KELVIN_MAX: f64 = 6500.0;
pub const DROP_MIN: f64 = 170.0;
const ANCHORS: [(f64, [f64; 3]); 6] = [
    (2200.0, [255.0, 160.0, 80.0]),
    (2700.0, [255.0, 184.0, 120.0]),
    (3000.0, [255.0, 196.0, 137.0]),
    (4000.0, [255.0, 219.0, 186.0]),
    (5000.0, [255.0, 236.0, 224.0]),
    (6500.0, [255.0, 249.0, 253.0]),
];

/// `coveProfile(lip, width)`.
pub fn cove_profile(lip: f64, width: f64) -> J {
    let l = |x: f64, y: f64| json!({ "x": jnum(x), "y": jnum(y) });
    json!({ "id": COVE_PROFILE_ID, "name": "Light cove", "insert": [0, 0], "face": "left", "note": "Trough with a lip, for a ceiling cove",
        "loops": [[l(0.0, -20.0), l(width + 20.0, -20.0), l(width + 20.0, lip), l(width, lip), l(width, 0.0), l(0.0, 0.0)]] })
}
/// `stripProfile()`.
pub fn strip_profile() -> J {
    let l = |x: f64, y: f64| json!({ "x": x, "y": y });
    json!({ "id": STRIP_PROFILE_ID, "name": "Light strip", "insert": [0, 0], "face": "bottom", "note": "The light strip in a cove",
        "loops": [[l(30.0, 0.0), l(50.0, 0.0), l(50.0, 12.0), l(30.0, 12.0)]] })
}

#[derive(Debug, Clone, PartialEq)]
pub struct Strip {
    pub on: bool,
    pub kelvin: f64,
    pub brightness: f64,
}
/// `cleanStrip(raw)`.
pub fn clean_strip(raw: Option<&J>) -> Strip {
    let o = raw.filter(|v| v.is_object());
    let g = |k: &str| o.and_then(|o| o.get(k));
    let k = num(g("kelvin"));
    let b = num(g("brightness"));
    let on = match g("on") {
        None => true,
        Some(J::Bool(false)) => false,
        Some(J::String(s)) if s == "false" => false,
        Some(_) => true,
    };
    Strip {
        on,
        kelvin: round(js::min(KELVIN_MAX, js::max(KELVIN_MIN, if k.is_finite() { k } else { 3000.0 })) / 100.0) * 100.0,
        brightness: round(js::min(100.0, js::max(0.0, if b.is_finite() { b } else { 80.0 }))),
    }
}
/// `kelvinRgb(k)`: 0-255.
pub fn kelvin_rgb(k: f64) -> [f64; 3] {
    let kk = if k.is_nan() || k == 0.0 { 3000.0 } else { k };
    let x = js::min(KELVIN_MAX, js::max(KELVIN_MIN, kk));
    for i in 1..ANCHORS.len() {
        let ((k1, c1), (k0, c0)) = (ANCHORS[i], ANCHORS[i - 1]);
        if x <= k1 {
            let f = (x - k0) / (k1 - k0);
            return [0, 1, 2].map(|j| round(c0[j] + (c1[j] - c0[j]) * f));
        }
    }
    ANCHORS[ANCHORS.len() - 1].1
}
/// `stripColor(strip)`: 0-1.
pub fn strip_color(raw: Option<&J>) -> [f64; 3] {
    let s = clean_strip(raw);
    if s.on { kelvin_rgb(s.kelvin).map(|v| v / 255.0) } else { [0.62, 0.62, 0.6] }
}
/// `isGlowRgb(r, g, b)`: is this a colour a lit strip is drawn in (0-1 floats, or whole 0-255 when any is above 1)?
pub fn is_glow_rgb(r: f64, g: f64, b: f64) -> bool {
    let f = if r > 1.0 || g > 1.0 || b > 1.0 { 1.0 } else { 255.0 };
    let key = |v: [f64; 3]| v.map(|x| js::num_str(round(x * f))).join(",");
    let want = key([r, g, b]);
    let mut k = KELVIN_MIN;
    while k <= KELVIN_MAX {
        if kelvin_rgb(k).map(js::num_str).join(",") == want {
            return true;
        }
        k += 100.0;
    }
    false
}

/// `stripLamps(mesh, pieces, strip, { step, max })`: `[{ p: [x, y, z] mm, lumens }]`. `mesh` = `{ points, length }`, `pieces` = `[{ pts, closed }]`.
pub fn strip_lamps(mesh: &J, pieces: &J, strip: Option<&J>, step: f64, max: f64) -> J {
    let s = clean_strip(strip);
    let pcs = pieces.as_array().map_or(&[][..], Vec::as_slice);
    let pts = get(mesh, "points").and_then(J::as_array).map_or(&[][..], Vec::as_slice);
    let n: f64 = pcs.iter().map(|p| get(p, "pts").and_then(J::as_array).map_or(0, Vec::len) as f64).sum();
    if n == 0.0 || pts.is_empty() || !s.on || s.brightness <= 0.0 {
        return json!([]);
    }
    let per = pts.len() as f64 / n;
    if per.fract() != 0.0 || per < 1.0 {
        return json!([]);
    }
    let per = per as usize;
    let at3 = |p: &J| [num(p.get(0)), num(p.get(1)), num(p.get(2))];
    let centre = |i: usize| -> [f64; 3] {
        let mut c = [0.0; 3];
        for j in 0..per {
            let p = pts.get(i * per + j).map_or([f64::NAN; 3], at3);
            for (a, b) in c.iter_mut().zip(p) {
                *a += b;
            }
        }
        c.map(|v| v / per as f64)
    };
    let total = if truthy(get(mesh, "length")) { num(get(mesh, "length")) } else { 1.0 };
    let step_use = js::max(step, total / max);
    let mut out: Vec<([f64; 3], f64)> = vec![];
    let mut base = 0usize;
    for piece in pcs {
        let m = get(piece, "pts").and_then(J::as_array).map_or(0, Vec::len);
        let ring: Vec<[f64; 3]> = (0..m).map(|i| centre(base + i)).collect();
        let last = if truthy(get(piece, "closed")) { m } else { m.saturating_sub(1) };
        for i in 0..last {
            let (a, b) = (ring[i], ring[(i + 1) % m]);
            let d = (b[0] - a[0]).hypot(b[1] - a[1]);
            let k = js::max(1.0, round(d / step_use));
            for q in 0..(k as usize) {
                let f = (q as f64 + 0.5) / k;
                out.push(([0, 1, 2].map(|j| a[j] + (b[j] - a[j]) * f), d / k));
            }
        }
        base += m;
    }
    let per_m = 700.0 * (s.brightness / 100.0);
    let cap = (max * 2.0).max(0.0) as usize;
    J::Array(
        out.into_iter()
            .take(cap)
            .map(
                |(p, at)| json!({ "p": p.map(|v| jnum(round(v * 10.0) / 10.0)), "lumens": jnum(js::max(1.0, round(per_m * at / 1000.0))) }),
            )
            .collect(),
    )
}
