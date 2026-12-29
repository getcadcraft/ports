//! plan-cad.js (BimCraft 0.17.0), the helpers of the DWG/DXF plan export that are pure: a grey, an RGB triple or a `#rrggbb` text as the
//! integer a DWG colour is (`grayRgb`, `rgbInt`, `hexInt`), and the dimension style's end (`endVars`, `endBlocks`: the style variables and
//! the end block of an arrow, an open arrow or a dot). The drawing itself (`CadOut`, `drawPlan` and the sheet writers) is not here.

use serde_json::{Value as J, json};

use crate::dim_ends::end_shape;

/// `JS Math.round`: half toward +Infinity.
fn rnd(x: f64) -> f64 {
    (x + 0.5).floor()
}

/// JS `v << 16` etc. on a number: ToInt32 (wraps modulo 2^32), as a signed 32-bit value.
fn to_i32(x: f64) -> i32 {
    if !x.is_finite() {
        return 0;
    }
    let m = x.trunc().rem_euclid(4_294_967_296.0);
    (m as u64 as u32) as i32
}

/// `grayRgb(g)`: a grey 0..1 as 0xRRGGBB (NaN: black, as `Math.round(NaN)` is NaN and `NaN << 16` is 0).
pub fn gray_rgb(g: f64) -> i32 {
    let v = to_i32(clamp255(rnd(g * 255.0)));
    (v << 16) | (v << 8) | v
}

/// `Math.max(0, Math.min(255, x))` with NaN passing through (then 0 under `<<`).
fn clamp255(x: f64) -> f64 {
    if x.is_nan() { 0.0 } else { x.clamp(0.0, 255.0) }
}

/// `rgbInt([r, g, b])`: three 0..1 numbers as 0xRRGGBB (no clamping, as the JavaScript has none: out-of-range values wrap in the shifts).
pub fn rgb_int(c: [f64; 3]) -> i32 {
    (to_i32(rnd(c[0] * 255.0)).wrapping_shl(16)) | (to_i32(rnd(c[1] * 255.0)).wrapping_shl(8)) | to_i32(rnd(c[2] * 255.0))
}

/// `hexInt(s)`: `#rrggbb` (any case) → its number; anything else → None.
pub fn hex_int(s: &str) -> Option<i32> {
    let b = s.as_bytes();
    if b.len() == 7 && b[0] == b'#' && b[1..].iter().all(u8::is_ascii_hexdigit) { i32::from_str_radix(&s[1..], 16).ok() } else { None }
}

fn end_block(kind: &str) -> Option<&'static str> {
    match kind {
        "arrow" => Some("_CLOSEDFILLED"),
        "open" => Some("_OPEN"),
        "dot" => Some("_DOT"),
        _ => None,
    }
}

/// `endVars(e)`: the dimension style variables of the end `{kind, size}`: a tick is DIMTSZ; an arrow or dot is its size (DIMASZ) and the end
/// block (DIMBLK; null when the kind is none of arrow, open, dot: `undefined` in the JavaScript).
pub fn end_vars(kind: &str, size: f64) -> J {
    if kind == "tick" {
        return json!({"DIMASZ": size, "DIMTSZ": size});
    }
    let mut o = serde_json::Map::new();
    o.insert("DIMASZ".into(), json!(size));
    o.insert("DIMTSZ".into(), json!(0));
    o.insert("DIMBLK".into(), json!(end_block(kind))); // an unknown kind: `undefined`, here null as the oracle's `clean` makes it
    J::Object(o)
}

/// `endBlocks(e)`: the end block, one unit long with its tip (or centre) at the origin and its body toward -x, as a dimension style's arrow
/// is: `[]` for a tick; else one block `{name, base, entities}` of LINE and filled HATCH entities.
pub fn end_blocks(kind: &str) -> J {
    if kind == "tick" {
        return json!([]);
    }
    let own = |t: &str| json!({"layer": "0", "color": {"index": 0}, "lineweight": -2, "type": t});
    let v = |p: [f64; 2]| json!({"x": p[0], "y": p[1], "z": 0});
    let sh = end_shape(kind, 1.0, [0.0, 0.0], [-1.0, 0.0], [0.0, 1.0], 1.0, 1.0);
    let mut ents: Vec<J> = Vec::new();
    for [p, q] in &sh.lines {
        let mut e = own("LINE");
        e["start"] = v(*p);
        e["end"] = v(*q);
        ents.push(e);
    }
    for f in &sh.fills {
        let mut e = own("HATCH");
        e["solid"] = json!(true);
        e["pattern"] = json!("SOLID");
        e["style"] = json!(0);
        e["patternType"] = json!(1);
        e["loops"] = json!([{"flags": 1, "polyline": {"vertices": f.iter().map(|p| json!({"x": p[0], "y": p[1]})).collect::<Vec<_>>(), "closed": true}}]);
        ents.push(e);
    }
    json!([{"name": end_block(kind), "base": v([0.0, 0.0]), "entities": ents}]) // an unknown kind has no name: `undefined`, null here
}
