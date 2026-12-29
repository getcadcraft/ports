//! plainbearing.js (0.16 MW.1271, 0.17.0): the Printed hardware kind Plain bearing, DOM-free: two rings printed in one piece, lying flat, the inner
//! ring with a V ridge round its middle and the outer ring with a V groove. Millimetres, 64-bit. The sizes are starting values, not a standard.
//! The kind's entry in hardware.rs (its place in `HARDWARE_KINDS`, its reader and its revolved mesh) is not wired here.

use crate::js;
use crate::jv;
use serde_json::{Value, json};
use std::f64::consts::{PI, SQRT_2};

const E: f64 = 1e-9;
/// `PLAIN_MIN_GAP`.
pub const PLAIN_MIN_GAP: f64 = 0.1;
/// `PLAIN_MIN_BEHIND`: the least material behind the groove.
pub const PLAIN_MIN_BEHIND: f64 = 0.8;
/// `PLAIN_SIZES`: bore x outside diameter x width.
pub const PLAIN_SIZES: [[f64; 3]; 5] = [[8.0, 22.0, 7.0], [10.0, 26.0, 8.0], [12.0, 28.0, 8.0], [15.0, 32.0, 9.0], [20.0, 42.0, 12.0]];

/// `PLAIN_DEFAULTS`.
pub fn plain_defaults() -> Value {
    json!({"bore": 8, "od": 22, "width": 7, "clearance": 0.3, "ridge": 1.2, "chamfer": 0.5})
}
fn r6(v: f64) -> f64 {
    js::prec_num(v, 6)
}
/// `plainSizeId(s)`.
pub fn plain_size_id(s: &[f64; 3]) -> String {
    s.iter().map(|x| js::num_str(*x)).collect::<Vec<_>>().join("x")
}
fn f(v: &Value, k: &str) -> f64 {
    jv::as_num(v.get(k)).unwrap_or(f64::NAN)
}
/// `plainSizeOf(f)`: the list entry the typed numbers are: one of the sizes, or 'own'.
pub fn plain_size_of(v: &Value) -> String {
    PLAIN_SIZES
        .iter()
        .find(|s| f(v, "bore") == s[0] && f(v, "od") == s[1] && f(v, "width") == s[2])
        .map_or_else(|| "own".to_string(), plain_size_id)
}

/// What `plainGeometry` answers.
#[derive(Clone, Copy, Debug)]
pub struct Geometry {
    pub ri: f64,
    pub ro: f64,
    pub tip: f64,
    pub root: f64,
    pub half: f64,
    pub inner_wall: f64,
    pub outer_wall: f64,
    pub behind: f64,
}
impl Geometry {
    pub fn to_json(&self) -> Value {
        json!({"ri": jv::num(self.ri), "ro": jv::num(self.ro), "tip": jv::num(self.tip), "root": jv::num(self.root), "half": jv::num(self.half),
            "innerWall": jv::num(self.inner_wall), "outerWall": jv::num(self.outer_wall), "behind": jv::num(self.behind)})
    }
}
/// `plainGeometry(f)`.
pub fn plain_geometry(v: &Value) -> Geometry {
    let (g, h, bore, od) = (f(v, "clearance"), f(v, "ridge"), f(v, "bore"), f(v, "od"));
    let ri = (bore + od) / 4.0 - g / 2.0;
    let ro = ri + g;
    let half = h + g * (SQRT_2 - 1.0);
    Geometry {
        ri,
        ro,
        tip: ri + h,
        root: ro + half,
        half,
        inner_wall: ri - bore / 2.0,
        outer_wall: od / 2.0 - ro,
        behind: od / 2.0 - ro - half,
    }
}
/// `plainSections(f)`: the two sections in (radius, height), the bearing lying on height 0: `[inner, outer]`.
pub fn plain_sections(v: &Value) -> [Vec<[f64; 2]>; 2] {
    let g = plain_geometry(v);
    let (w, h, c, b, o) = (f(v, "width"), f(v, "ridge"), f(v, "chamfer"), f(v, "bore") / 2.0, f(v, "od") / 2.0);
    let m = w / 2.0;
    let clean = |pts: Vec<[f64; 2]>| -> Vec<[f64; 2]> {
        let n = pts.len();
        pts.iter()
            .enumerate()
            .filter(|(i, p)| {
                let q = pts[(i + n - 1) % n];
                js::hypot2(p[0] - q[0], p[1] - q[1]) > 1e-9
            })
            .map(|(_, p)| *p)
            .collect()
    };
    let inner = vec![[b + c, 0.0], [g.ri, 0.0], [g.ri, m - h], [g.tip, m], [g.ri, m + h], [g.ri, w], [b + c, w], [b, w - c], [b, c]];
    let outer =
        vec![[g.ro, 0.0], [o - c, 0.0], [o, c], [o, w - c], [o - c, w], [g.ro, w], [g.ro, m + g.half], [g.root, m], [g.ro, m - g.half]];
    [clean(inner), clean(outer)]
}
/// `plainProblem(f)`: the message key and its values, or none.
pub fn plain_problem(v: &Value) -> Option<(&'static str, Value)> {
    let pos = |x: f64| x.is_finite() && x > 0.0;
    let nn = |x: f64| x.is_finite() && x >= 0.0;
    let (bore, od, width, ridge, clearance, chamfer, wall) =
        (f(v, "bore"), f(v, "od"), f(v, "width"), f(v, "ridge"), f(v, "clearance"), f(v, "chamfer"), f(v, "wall"));
    if !(pos(bore) && pos(od) && pos(width) && pos(ridge) && nn(clearance) && nn(chamfer) && pos(wall)) {
        return Some(("hardware.err.positive", Value::Null));
    }
    if clearance < PLAIN_MIN_GAP - E {
        return Some(("hardware.err.plain_gap", json!({"min": PLAIN_MIN_GAP})));
    }
    let need = bore + 4.0 * wall + 2.0 * clearance;
    if od < need - E {
        return Some((
            "hardware.err.plain_od",
            json!({"wall": jv::num(r6(wall)), "gap": jv::num(r6(clearance)), "min": jv::num(r6(need))}),
        ));
    }
    let g = plain_geometry(v);
    if ridge <= clearance + E {
        return Some(("hardware.err.plain_loose", json!({"gap": jv::num(r6(clearance))})));
    }
    let most = js::min(js::min(0.4 * width, g.outer_wall - PLAIN_MIN_BEHIND), width / 2.0 - 0.4 - clearance * (SQRT_2 - 1.0));
    if ridge > most + E {
        return Some(("hardware.err.plain_ridge", json!({"max": jv::num(r6(js::max(0.0, (most * 1000.0).floor() / 1000.0)))})));
    }
    let ch_max = js::min(js::min(g.inner_wall / 2.0, g.outer_wall / 2.0), width / 4.0);
    if chamfer > ch_max + E {
        return Some(("hardware.err.plain_chamfer", json!({"max": jv::num(r6((ch_max * 1000.0).floor() / 1000.0))})));
    }
    None
}
/// `plainFacts(f)`: closed-form volumes (mm³) of the two rings (Pappus), for true circles.
pub fn plain_facts(v: &Value) -> Value {
    let g = plain_geometry(v);
    let (w, c, b, o, ridge) = (f(v, "width"), f(v, "chamfer"), f(v, "bore") / 2.0, f(v, "od") / 2.0, f(v, "ridge"));
    let chamfers = |r: f64| 2.0 * (2.0 * PI * r * c * c / 2.0);
    let inner = PI * (g.ri * g.ri - b * b) * w + 2.0 * PI * (g.ri + ridge / 3.0) * ridge * ridge - chamfers(b + c / 3.0);
    let outer = PI * (o * o - g.ro * g.ro) * w - 2.0 * PI * (g.ro + g.half / 3.0) * g.half * g.half - chamfers(o - c / 3.0);
    let mut out = g.to_json();
    jv::set(&mut out, "inner", jv::num(inner));
    jv::set(&mut out, "outer", jv::num(outer));
    jv::set(&mut out, "volume", jv::num(inner + outer));
    out
}
/// `usesPlainBearing(part)`: a part with a plain bearing (an older PartCraft would not know the kind).
pub fn uses_plain_bearing(part: &Value) -> bool {
    jv::arr(part.get("features")).iter().any(|x| jv::is_str(x.get("type"), "hardware") && jv::is_str(x.get("kind"), "plainbearing"))
}
