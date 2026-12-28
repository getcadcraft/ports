//! picture-adjust.js (CadCraft 0.17.0, MW.87): the five picture adjustments, one formula for screen, plot and viewports.
//!
//! brightness 0 to 100 (50 neutral, as a DWG counts it), contrast 0 to 100 (50 neutral), fade 0 to 100 (0 neutral; the picture's
//! own `fade`, drawn as see-through), saturation 0 to 200 % (100 neutral), hue -180 to 180 degrees (0 neutral). Saturation, then
//! hue (a turn about the grey axis), then contrast about mid grey, then brightness (a shift of up to ±128 levels): all linear
//! before the final clamp, so the whole is one 3×4 matrix.

use serde_json::Value;

use crate::entity::{Obj, num};
use crate::js;

pub const KEYS: [&str; 5] = ["brightness", "contrast", "fade", "saturation", "hue"];
/// `NEUTRAL`: the value of each key that changes nothing.
pub const NEUTRAL: [f64; 5] = [50.0, 50.0, 0.0, 100.0, 0.0];
/// `RANGES`: the limits of each key.
pub const RANGES: [(f64, f64); 5] = [(0.0, 100.0), (0.0, 100.0), (0.0, 100.0), (0.0, 200.0), (-180.0, 180.0)];

/// A set of the five values, plus `then`: a second set applied after this one (a picture's own, then its sheet viewport's).
#[derive(Clone, Debug, PartialEq)]
pub struct Adjust {
    pub brightness: f64,
    pub contrast: f64,
    pub fade: f64,
    pub saturation: f64,
    pub hue: f64,
    pub then: Option<Box<Adjust>>,
}

fn neutral_of(k: &str) -> f64 {
    KEYS.iter().position(|x| *x == k).and_then(|i| NEUTRAL.get(i)).copied().unwrap_or(f64::NAN)
}
/// `NUM(v, d)`: the number when it is a finite number, else the default.
fn num_or(v: Option<&Value>, d: f64) -> f64 {
    match v.and_then(Value::as_f64) {
        Some(x) if x.is_finite() => x,
        _ => d,
    }
}

impl Adjust {
    /// What `adj?.[k]` reads from an object, a key that is no finite number as neutral (`then` read the same way).
    pub fn of_value(v: Option<&Value>) -> Adjust {
        let o = v.and_then(Value::as_object);
        let g = |k: &str| num_or(o.and_then(|o| o.get(k)), neutral_of(k));
        Adjust {
            brightness: g("brightness"),
            contrast: g("contrast"),
            fade: g("fade"),
            saturation: g("saturation"),
            hue: g("hue"),
            then: o.and_then(|o| o.get("then")).filter(|t| js::truthy(Some(t))).map(|t| Box::new(Adjust::of_value(Some(t)))),
        }
    }
    fn get(&self, k: &str) -> f64 {
        match k {
            "brightness" => self.brightness,
            "contrast" => self.contrast,
            "fade" => self.fade,
            "saturation" => self.saturation,
            _ => self.hue,
        }
    }
    fn without_then(&self) -> Adjust {
        Adjust { then: None, ..self.clone() }
    }
}

/// `adjustOf(pic)`: the picture's five values (finite ones), clamped to their ranges; neutral where it keeps none.
pub fn adjust_of(pic: Option<&Obj>) -> Adjust {
    let g = |k: &str| {
        let i = KEYS.iter().position(|x| *x == k).unwrap_or(0);
        let (lo, hi) = RANGES.get(i).copied().unwrap_or((0.0, 0.0));
        js::max(lo, js::min(hi, num_or(pic.and_then(|p| p.get(k)), neutral_of(k))))
    };
    Adjust { brightness: g("brightness"), contrast: g("contrast"), fade: g("fade"), saturation: g("saturation"), hue: g("hue"), then: None }
}

/// `isNeutral(adj)`: all five values neutral (`then` is not looked at).
pub fn is_neutral(adj: &Adjust) -> bool {
    KEYS.iter().all(|k| adj.get(k) == neutral_of(k))
}

/// `colourNeutral(adj)`: only the colour values (not fade, which is see-through and already drawn) differ from neutral.
pub fn colour_neutral(adj: &Adjust) -> bool {
    ["brightness", "contrast", "saturation", "hue"].iter().all(|k| adj.get(k) == neutral_of(k))
        && adj.then.as_ref().is_none_or(|t| colour_neutral(t))
}

/// `checkValue(key, v)`: a value checked against its range → the number, or None.
pub fn check_value(key: &str, v: &Value) -> Option<f64> {
    let i = KEYS.iter().position(|x| *x == key)?;
    let (lo, hi) = RANGES.get(i).copied()?;
    let x = v.as_f64().filter(|x| x.is_finite())?;
    if x < lo || x > hi { None } else { Some(x) }
}

/// `withAdjust(pic, patch)`: a pic with `patch` applied: the four values and fade are kept only when not neutral.
pub fn with_adjust(pic: &Obj, patch: &Obj) -> Obj {
    let mut out = pic.clone();
    for (i, k) in KEYS.iter().enumerate() {
        let Some(v) = patch.get(*k) else { continue };
        if v.as_f64().is_some_and(|x| x == NEUTRAL.get(i).copied().unwrap_or(f64::NAN)) {
            out.shift_remove(*k);
        } else {
            out.insert((*k).into(), v.clone());
        }
    }
    out
}

/// `adjustKey(adj)`: a fingerprint, the five values joined with '/', `then` after a '>'.
pub fn adjust_key(adj: &Adjust) -> String {
    let mut s = KEYS.iter().map(|k| js::num_to_string(adj.get(k))).collect::<Vec<_>>().join("/");
    if let Some(t) = &adj.then {
        s.push('>');
        s.push_str(&adjust_key(t));
    }
    s
}

/// `colourMatrix(adj)`: the 3×4 matrix of the colour part: [r' g' b'] = A·[r g b] + t (levels 0 to 255).
pub fn colour_matrix(adj: &Adjust) -> ([[f64; 3]; 3], f64) {
    let a = adjust_of(Some(&adjust_obj(adj)));
    let s = a.saturation / 100.0;
    let h = (a.hue * core::f64::consts::PI) / 180.0;
    let (co, si) = (h.cos(), h.sin());
    let cf = if a.contrast <= 50.0 { a.contrast / 50.0 } else { 1.0 + ((a.contrast - 50.0) / 50.0) * 3.0 };
    let sh = ((a.brightness - 50.0) / 50.0) * 128.0;
    let l = [0.2126, 0.7152, 0.0722];
    let at = |a: &[f64; 3], k: usize| a.get(k).copied().unwrap_or(0.0);
    let sat: [[f64; 3]; 3] = core::array::from_fn(|i| core::array::from_fn(|j| (1.0 - s) * at(&l, j) + if i == j { s } else { 0.0 }));
    let r = [
        [l[0] + co * (1.0 - l[0]) - si * l[0], l[1] - co * l[1] - si * l[1], l[2] - co * l[2] + si * (1.0 - l[2])],
        [l[0] - co * l[0] + si * 0.143, l[1] + co * (1.0 - l[1]) + si * 0.14, l[2] - co * l[2] - si * 0.283],
        [l[0] - co * l[0] - si * (1.0 - l[0]), l[1] - co * l[1] + si * l[1], l[2] + co * (1.0 - l[2]) + si * l[2]],
    ];
    let m: [[f64; 3]; 3] = core::array::from_fn(|i| {
        let ri = r.get(i).copied().unwrap_or([0.0; 3]);
        core::array::from_fn(|j| cf * (at(&ri, 0) * at(&sat[0], j) + at(&ri, 1) * at(&sat[1], j) + at(&ri, 2) * at(&sat[2], j)))
    });
    (m, 128.0 - 128.0 * cf + sh)
}

fn adjust_obj(a: &Adjust) -> Obj {
    let mut o = Obj::new();
    for k in KEYS {
        o.insert(k.into(), num(a.get(k)));
    }
    o
}

fn clamp(v: f64) -> f64 {
    v.clamp(0.0, 255.0)
}

/// `colourFn(adj)`: rgb → rgb (levels 0 to 255, rounded).
pub fn colour_fn(adj: &Adjust) -> Box<dyn Fn(f64, f64, f64) -> [f64; 3]> {
    if colour_neutral(adj) {
        return Box::new(|r, g, b| [r, g, b]);
    }
    if let Some(t) = &adj.then {
        let first = colour_fn(&adj.without_then());
        let next = colour_fn(t);
        return Box::new(move |r, g, b| {
            let [x, y, z] = first(r, g, b);
            next(x, y, z)
        });
    }
    let (a, t) = colour_matrix(adj);
    Box::new(move |r, g, b| {
        core::array::from_fn(|i| {
            let m = a.get(i).copied().unwrap_or([0.0; 3]);
            js::round(clamp(m[0] * r + m[1] * g + m[2] * b + t))
        })
    })
}

/// `adjustPixels(data, adj)`: RGBA bytes changed in place (alpha untouched), the screen and plot path. The bytes clamp to 0 to 255
/// as a `Uint8ClampedArray` does.
pub fn adjust_pixels(data: &mut [u8], adj: &Adjust) {
    if colour_neutral(adj) {
        return;
    }
    if let Some(t) = &adj.then {
        adjust_pixels(data, &adj.without_then());
        adjust_pixels(data, t);
        return;
    }
    let (a, t) = colour_matrix(adj);
    for px in data.as_chunks_mut::<4>().0 {
        let (r, g, b) = (
            f64::from(px.first().copied().unwrap_or(0)),
            f64::from(px.get(1).copied().unwrap_or(0)),
            f64::from(px.get(2).copied().unwrap_or(0)),
        );
        for (i, slot) in px.iter_mut().take(3).enumerate() {
            let m = a.get(i).copied().unwrap_or([0.0; 3]);
            let v = js::round(clamp(m[0] * r + m[1] * g + m[2] * b + t));
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            {
                *slot = v as u8;
            }
        }
    }
}
