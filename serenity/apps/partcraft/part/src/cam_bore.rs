//! cam-bore.js — Bore and Thread-mill operations (MW.1752): the stand-alone parts. [`minor_diameter`], [`bore_radii`],
//! [`lead_half`], [`levels_of`] and [`picked_rounds`] (the model's face queries as closures). `threadForRound` needs the part's
//! `holeThread` (design-features.js, which stands on the inch and taper tables of threads.js) and the operations
//! themselves stand on the operation context: neither is here.

use crate::cam_helix::on_circle;
use crate::cam_offset as o;
use crate::cam_paths::Path;
use crate::i18n::t;
use crate::js;
use crate::jv;
use serde_json::Value;

type P2 = [f64; 2];

/// `minorDiameter(d, p, inside)`: the minor diameter of a 60 degree thread of major diameter d and pitch p, inside a hole or
/// on a boss (ISO basic and root forms).
pub fn minor_diameter(d: f64, p: f64, inside: bool) -> f64 {
    d - (if inside { 1.082532 } else { 1.226869 }) * p
}

/// `boreRadii(finalRho, cutterR, step)`: the centre-path radii of a bore, inside out.
pub fn bore_radii(final_rho: f64, cutter_r: f64, step: f64) -> Vec<f64> {
    let first = js::min(final_rho, 0.9 * cutter_r);
    let n = ((final_rho - first) / step - 1e-9).ceil();
    let cnt = if n.is_finite() && n >= 0.0 { n as usize } else { 0 };
    (0..=cnt).map(|i| if i == cnt { final_rho } else { first + ((final_rho - first) * i as f64) / n }).collect()
}

/// `leadHalf(P, c, rho, a, z, ccw, f, out)`: a half circle between the middle of the hole and the wall point at angle a,
/// turning the same way as the circle it joins.
#[allow(clippy::too_many_arguments)]
pub fn lead_half(pa: &mut Path, c: P2, rho: f64, a: f64, z: f64, ccw: bool, f: f64, out: bool) {
    let mid = on_circle(c, rho / 2.0, a);
    let dir = if ccw { 1.0 } else { -1.0 };
    let arc = o::arc(mid, rho / 2.0, if out { a } else { a + std::f64::consts::PI }, dir * std::f64::consts::PI, None, None);
    pa.prim(&arc, z, z, f);
}

/// The heights of a Bore or Thread-mill operation (`levelsOf`).
#[derive(Clone, Copy, Debug)]
pub struct Levels {
    pub clearance: f64,
    pub retract: f64,
    pub top: f64,
    pub bottom: f64,
    pub feed: f64,
}

/// `levelsOf(op, ctx, h)`: `params` are the operation's, `stock_top` the model stock's top, `h_top`/`h_bottom` the hole's,
/// `clamp_z` the clamp floor if any.
pub fn levels_of(params: &Value, stock_top: f64, h_top: f64, h_bottom: f64, clamp_z: Option<f64>) -> Levels {
    let st = stock_top;
    let clearance = st + jv::n(params, "clearance");
    let opt = |k: &str| match params.get(k) {
        Some(x) if !x.is_null() => jv::as_num(Some(x)),
        _ => None,
    };
    let top = opt("top").unwrap_or(h_top);
    let bottom = opt("bottom").unwrap_or(h_bottom + jv::n(params, "bottomOff"));
    let lift = |z: f64| match clamp_z {
        None => z,
        Some(c) => js::max(z, c),
    };
    Levels {
        clearance: lift(clearance),
        retract: lift(js::min(clearance, st + jv::n(params, "retract"))),
        top,
        bottom,
        feed: js::max(top, h_top) + jv::n(params, "feedHeight"),
    }
}

/// `pickedRounds(op, model, bosses)`: the round faces an operation was given → `[{c, r, d, top, bottom, hole, through, ...}]`;
/// holes only unless bosses are taken. `faces` are the operation's `geo.faces`, `face_index(ref)` the model's `faceIndex`
/// (negative = gone) and `cylinder_info(i)` its `cylinderInfo` (None = not a round face).
pub fn picked_rounds(
    faces: &[Value],
    bosses: bool,
    face_index: &dyn Fn(&Value) -> i64,
    cylinder_info: &dyn Fn(i64) -> Option<Value>,
) -> Result<Vec<Value>, String> {
    let mut out = Vec::new();
    for r in faces {
        let i = face_index(r);
        if i < 0 {
            return Err(t("mfg.drill.gone", &[("name", crate::i18n::F::from(jv::s(r, "name")))]));
        }
        let h = cylinder_info(i);
        let ok = h.as_ref().is_some_and(|h| jv::truthy(h.get("full")) && (bosses || jv::truthy(h.get("hole"))));
        let Some(h) = h.filter(|_| ok) else {
            return Err(t(if bosses { "mfg.thread.pick_round" } else { "mfg.drill.pick_holes" }, &[]));
        };
        let mut v = h.clone();
        jv::set(&mut v, "d", jv::num(2.0 * jv::n(&h, "r")));
        out.push(v);
    }
    Ok(out)
}
