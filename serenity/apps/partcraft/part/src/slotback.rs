//! wallmount.js (0.16, 0.17.0): the Slot back and the Wall peg, two of the wall-mount Printed hardware kinds, DOM-free: a grid of keyhole-shaped slots on
//! the back of a part, and the peg of our own that goes in them. Their tables, the keyhole's sizes they stand on, the grid's and the peg's sizes and
//! the refusals of their numbers. The other wall-mount kinds (keyhole, cleat, adhesive, zip tie, board pegs, joiner, panel) and the solids
//! (wallmount-mesh.js, Manifold) are not ported here.

use crate::hardware::screw;
use crate::js;
use crate::jv;
use serde_json::{Value, json};

/// `SLOT_MAX`: the most columns or rows of slots, and the most pegs in a row.
pub const SLOT_MAX: f64 = 12.0;
/// `WALLMOUNT_FIELDS.slotback`.
pub const SLOTBACK_FIELDS: [&str; 10] = ["columns", "rows", "spacing", "headD", "neckD", "lip", "pocket", "clearance", "travel", "wall"];
/// `WALLMOUNT_FIELDS.wallpeg`.
pub const WALLPEG_FIELDS: [&str; 10] = ["count", "spacing", "headD", "neckD", "lip", "pocket", "clearance", "baseD", "baseT", "wall"];

/// `WALLMOUNT_DEFAULTS.slotback`.
pub fn slotback_defaults() -> Value {
    json!({"op": "cut", "columns": 2, "rows": 1, "spacing": 25, "headD": 10, "neckD": 6, "lip": 1.6, "pocket": 3, "clearance": 0.4, "travel": 10, "wall": 0.8})
}
/// `WALLMOUNT_DEFAULTS.wallpeg`.
pub fn wallpeg_defaults() -> Value {
    json!({"op": "new", "count": 1, "strip": false, "spacing": 25, "headD": 10, "neckD": 6, "lip": 1.6, "pocket": 3, "clearance": 0.4, "baseD": 16, "baseT": 3,
        "screw": "M3", "wall": 0.8})
}
fn f(v: &Value, k: &str) -> f64 {
    jv::n(v, k)
}
fn r6(x: f64) -> f64 {
    js::prec_num(x, 6)
}
fn n6(x: f64) -> Value {
    jv::num(r6(x))
}
fn pos(x: f64) -> bool {
    x.is_finite() && x > 0.0
}
fn nn(x: f64) -> bool {
    x.is_finite() && x >= 0.0
}
fn count_ok(x: f64) -> bool {
    js::is_integer(x) && x >= 1.0 && x <= SLOT_MAX
}

/// `keyholeGeometry(f, screws)` for the slot grid: `{ d, head, entry, slot, travel, lip, pocket, depth }` from the keyhole's own sizes `key_d`, `key_s`
/// (a size of 0 or less takes the screw's), the screw's diameter `d` and the clearance.
#[derive(Clone, Copy, Debug)]
pub struct Keyhole {
    pub d: f64,
    pub head: f64,
    pub entry: f64,
    pub slot: f64,
    pub travel: f64,
    pub lip: f64,
    pub pocket: f64,
    pub depth: f64,
}
/// `keyholeGeometry({ screw, keyD, keyS, travel, lip, pocket, clearance }, screws)`; `d` is the screw's diameter (NaN for an unknown screw).
pub fn keyhole_with(d: f64, key_d: f64, key_s: f64, travel: f64, lip: f64, pocket: f64, clearance: f64) -> Keyhole {
    let head = 2.0 * d;
    let entry = if key_d > 0.0 { key_d } else { head + clearance };
    let slot = if key_s > 0.0 { key_s } else { d + clearance };
    let pocket = if pocket > 0.0 { pocket } else { r6(0.6 * d) };
    Keyhole { d, head, entry, slot, travel, lip, pocket, depth: lip + pocket }
}
/// `keyholeGeometry(f, SCREWS)` for a keyhole feature.
pub fn keyhole_geometry(v: &Value) -> Keyhole {
    let d = jv::as_str(v.get("screw")).and_then(screw).map_or(f64::NAN, |s| s.d);
    keyhole_with(d, f(v, "keyD"), f(v, "keyS"), f(v, "travel"), f(v, "lip"), f(v, "pocket"), f(v, "clearance"))
}

/// `slotGeometry(f)`: the slot back's sizes.
#[derive(Clone, Debug)]
pub struct SlotGeom {
    pub key: Keyhole,
    pub at: Vec<[f64; 2]>,
    pub width: f64,
    pub height: f64,
}
impl SlotGeom {
    pub fn to_json(&self) -> Value {
        let k = &self.key;
        jv::obj(vec![
            ("d", jv::num(k.d)),
            ("head", jv::num(k.head)),
            ("entry", jv::num(k.entry)),
            ("slot", jv::num(k.slot)),
            ("travel", jv::num(k.travel)),
            ("lip", jv::num(k.lip)),
            ("pocket", jv::num(k.pocket)),
            ("depth", jv::num(k.depth)),
            ("at", Value::Array(self.at.iter().map(|p| jv::nums(p)).collect())),
            ("width", jv::num(self.width)),
            ("height", jv::num(self.height)),
        ])
    }
}
fn clamp_count(x: f64) -> usize {
    if js::is_integer(x) && x > 0.0 { js::min(x, SLOT_MAX) as usize } else { 0 }
}
pub fn slot_geometry(v: &Value) -> SlotGeom {
    let (head_d, neck_d, clearance) = (f(v, "headD"), f(v, "neckD"), f(v, "clearance"));
    let g = keyhole_with(neck_d, r6(head_d + clearance), r6(neck_d + clearance), f(v, "travel"), f(v, "lip"), f(v, "pocket"), clearance);
    let (nc, nr) = (clamp_count(f(v, "columns")), clamp_count(f(v, "rows")));
    let spacing = f(v, "spacing");
    let mut at = Vec::new();
    for j in 0..nr {
        for i in 0..nc {
            at.push([(i as f64 - (nc as f64 - 1.0) / 2.0) * spacing, (j as f64 - (nr as f64 - 1.0) / 2.0) * spacing - g.travel / 2.0]);
        }
    }
    SlotGeom { width: (nc as f64 - 1.0) * spacing + g.entry, height: (nr as f64 - 1.0) * spacing + g.travel + g.entry, key: g, at }
}

/// `wallPegGeometry(f, SCREWS)`: the wall peg's sizes.
pub fn wall_peg_geometry(v: &Value) -> Value {
    let s = jv::as_str(v.get("screw")).and_then(screw);
    let hole = s.map_or(f64::NAN, |s| s.clear);
    let sink = s.map_or(f64::NAN, |s| 2.0 * s.d);
    let (lip, clearance, pocket, base_t) = (f(v, "lip"), f(v, "clearance"), f(v, "pocket"), f(v, "baseT"));
    let neck_l = r6(lip + clearance);
    let head_h = r6(pocket - clearance);
    let n = clamp_count(f(v, "count"));
    let spacing = f(v, "spacing");
    let at: Vec<f64> = (0..n).map(|i| (i as f64 - (n as f64 - 1.0) / 2.0) * spacing).collect();
    jv::obj(vec![
        ("head", jv::num(f(v, "headD"))),
        ("neck", jv::num(f(v, "neckD"))),
        ("headH", jv::num(head_h)),
        ("neckL", jv::num(neck_l)),
        ("height", jv::num(r6(base_t + neck_l + head_h))),
        ("entry", jv::num(r6(f(v, "headD") + clearance))),
        ("slot", jv::num(r6(f(v, "neckD") + clearance))),
        ("hole", jv::num(hole)),
        ("sink", jv::num(sink)),
        ("sinkDepth", jv::num((sink - hole) / 2.0)),
        ("at", jv::nums(&at)),
    ])
}

/// `slotbackProblem(f, pos, nn)`: the message key and its values, or none.
pub fn slotback_problem(v: &Value) -> Option<(&'static str, Value)> {
    let (spacing, head_d, neck_d, lip, pocket, travel, clearance, wall) =
        (f(v, "spacing"), f(v, "headD"), f(v, "neckD"), f(v, "lip"), f(v, "pocket"), f(v, "travel"), f(v, "clearance"), f(v, "wall"));
    if !(pos(spacing) && pos(head_d) && pos(neck_d) && pos(lip) && pos(pocket) && pos(travel) && nn(clearance)) {
        return Some(("hardware.err.positive", Value::Null));
    }
    let (cols, rows) = (f(v, "columns"), f(v, "rows"));
    if !(count_ok(cols) && count_ok(rows)) {
        return Some(("hardware.err.slot_count", json!({"max": SLOT_MAX})));
    }
    if neck_d + clearance > head_d - 1.0 + 1e-9 {
        return Some(("hardware.err.slot_neck", json!({"max": n6(js::max(0.0, head_d - 1.0 - clearance))})));
    }
    let g = slot_geometry(v);
    let min = (g.key.entry + g.key.slot) / 2.0;
    if g.key.travel < min - 1e-9 {
        return Some(("hardware.err.key_short", json!({"min": n6(min)})));
    }
    if cols > 1.0 && spacing < g.key.entry + wall - 1e-9 {
        return Some(("hardware.err.slot_close", json!({"min": n6(g.key.entry + wall)})));
    }
    if rows > 1.0 && spacing < g.key.entry + g.key.travel + wall - 1e-9 {
        return Some(("hardware.err.slot_close", json!({"min": n6(g.key.entry + g.key.travel + wall)})));
    }
    None
}

/// `wallpegProblem(f, pos, nn, SCREWS)`: the message key and its values, or none.
pub fn wallpeg_problem(v: &Value) -> Option<(&'static str, Value)> {
    let scr = jv::as_str(v.get("screw")).and_then(screw);
    if !matches!(v.get("strip"), Some(Value::Bool(_))) || scr.is_none() {
        return Some(("hardware.err.kind", Value::Null));
    }
    let (spacing, head_d, neck_d, lip, pocket, base_d, base_t, clearance, wall) = (
        f(v, "spacing"),
        f(v, "headD"),
        f(v, "neckD"),
        f(v, "lip"),
        f(v, "pocket"),
        f(v, "baseD"),
        f(v, "baseT"),
        f(v, "clearance"),
        f(v, "wall"),
    );
    if !(pos(spacing) && pos(head_d) && pos(neck_d) && pos(lip) && pos(pocket) && pos(base_d) && pos(base_t) && nn(clearance)) {
        return Some(("hardware.err.positive", Value::Null));
    }
    let count = f(v, "count");
    if !count_ok(count) {
        return Some(("hardware.err.wallpeg_count", json!({"max": SLOT_MAX})));
    }
    if neck_d + clearance > head_d - 1.0 + 1e-9 {
        return Some(("hardware.err.slot_neck", json!({"max": n6(js::max(0.0, head_d - 1.0 - clearance))})));
    }
    let g = wall_peg_geometry(v);
    let (hole, sink, head_h, sink_depth) = (f(&g, "hole"), f(&g, "sink"), f(&g, "headH"), f(&g, "sinkDepth"));
    let name = v.get("screw").cloned().unwrap_or(Value::Null);
    if base_d < neck_d - 1e-9 {
        return Some(("hardware.err.wallpeg_base", json!({"min": n6(neck_d)})));
    }
    if neck_d < hole + 2.0 * wall - 1e-9 {
        return Some(("hardware.err.wallpeg_screw", json!({"min": n6(hole + 2.0 * wall), "screw": name})));
    }
    if sink > head_d - 2.0 * wall + 1e-9 {
        return Some(("hardware.err.wallpeg_screw_head", json!({"min": n6(sink + 2.0 * wall), "screw": name})));
    }
    if head_h < sink_depth + 0.4 - 1e-9 {
        return Some(("hardware.err.wallpeg_head_low", json!({"min": n6(sink_depth + 0.4 + clearance), "screw": name})));
    }
    let apart = if jv::is_true(v.get("strip")) { head_d } else { base_d };
    if count > 1.0 && spacing <= apart + 1e-9 {
        return Some(("hardware.err.wallpeg_close", json!({"min": n6(apart)})));
    }
    None
}
