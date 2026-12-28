//! depth-cue.js — depth cueing in elevations and sections: what lies further from the view plane is drawn paler.

use serde_json::Value as J;

use crate::js;
use crate::jsv::{get, jnum, jobj, num, truthy};

pub const CUE_STEPS: f64 = 32.0;

/// A cue: mm from the view plane up to which a line is full, from which it is at `faint` percent.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cue {
    pub near: f64,
    pub far: f64,
    pub faint: f64,
}

impl Cue {
    pub fn json(&self) -> J {
        jobj(vec![("near", jnum(self.near)), ("far", jnum(self.far)), ("faint", jnum(self.faint))])
    }
}

/// `cleanCue(v)`: the setting, or None (off, or not a usable one).
pub fn clean_cue(v: Option<&J>) -> Option<Cue> {
    let v = v.filter(|x| truthy(Some(x)))?;
    if !matches!(v, J::Object(_) | J::Array(_)) || matches!(get(v, "on"), Some(J::Bool(false))) {
        return None;
    }
    // Number.isFinite(Number(x)) for each of the three
    let (near, far, faint) = (num(get(v, "near")), num(get(v, "far")), num(get(v, "faint")));
    if ![near, far, faint].iter().all(|x| x.is_finite()) || near < 0.0 || far <= near || far > 1e8 || !(5.0..=100.0).contains(&faint) {
        return None;
    }
    Some(Cue { near, far, faint })
}

/// `shadeAt(distance, cue)` → 0…1 (1 = full ink).
pub fn shade_at(distance: f64, cue: Option<&Cue>) -> f64 {
    let Some(c) = cue else { return 1.0 };
    let f = js::max(0.0, js::min(1.0, (distance - c.near) / (c.far - c.near)));
    1.0 - f * (1.0 - c.faint / 100.0)
}

/// `parseInt(c.slice(i, i + 2), 16)` of one channel (NaN when it is not hex).
fn channel(c: &str, i: usize) -> f64 {
    let s: Vec<char> = c.encode_utf16().map(|u| char::from_u32(u32::from(u)).unwrap_or('\u{fffd}')).collect();
    let part: String = s.iter().skip(i).take(2).collect();
    // parseInt reads the leading hex digits and ignores the rest
    let digits: String = part.trim_start_matches(cc_cad::js::is_ws).chars().take_while(char::is_ascii_hexdigit).collect();
    if digits.is_empty() { f64::NAN } else { f64::from(u32::from_str_radix(&digits, 16).unwrap_or(0)) }
}

/// `cueColor(shade, ink, paper)` → '#rrggbb' between the paper's colour and the ink's.
pub fn cue_color(shade: f64, ink: &str, paper: &str) -> String {
    let mut out = String::from("#");
    for i in [1usize, 3, 5] {
        let (a, b) = (channel(ink, i), channel(paper, i));
        let v = js::round(b + (a - b) * shade);
        if v.is_nan() {
            out.push_str("NaN");
            continue;
        }
        // Number.prototype.toString(16).padStart(2, '0') of an integer
        let h = if v.is_finite() { format!("{:x}", v.abs() as u64) } else { "Infinity".into() };
        let t = if v < 0.0 {
            format!("-{h}")
        } else if h.len() < 2 {
            format!("0{h}")
        } else {
            h
        };
        out.push_str(&t);
    }
    out
}
