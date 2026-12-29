//! kernel.js `prefixKeys(part)` (0.17.0): the key of every feature's prefix, so a rebuild can reuse the checkpoints of an unchanged
//! prefix. A 64-bit-ish hash of each feature's JSON (after the sketches are solved), its build condition and whatever the feature reads
//! from outside itself (a picture parameter's drawing, a joined path's curves, a boundary fill's surfaces, a pattern's resolved cells,
//! the sheet row, the mass-point's reference bodies).
//!
//! The four outside readers are not in the Rust tree (`pictureKey` is picture-params.js, `curvesKey` path-joined.js, `surfacesKey`
//! fill-surfaces.js, `valuesKey` pattern-values.js): they come in as [`OutsideKeys`].

use crate::build_when::condition_states;
use crate::sheet_limits::{limits_of, row_of};
use crate::solver::solve_sketch;
use crate::{js, jv};
use serde_json::Value;

/// The key strings of what a feature reads from other modules.
pub struct OutsideKeys<'a> {
    /// `pictureKey(part, name)`
    pub picture: &'a dyn Fn(&Value, &str) -> String,
    /// `curvesKey(part, items)`
    pub curves: &'a dyn Fn(&Value, &Value) -> String,
    /// `surfacesKey(part, refs)`
    pub surfaces: &'a dyn Fn(&Value, &Value) -> String,
    /// `valuesKey(part, f)`
    pub values: &'a dyn Fn(&Value, &Value) -> String,
}

/// `x | 0`.
fn to_int32(x: f64) -> i32 {
    if !x.is_finite() {
        return 0;
    }
    (x.trunc().rem_euclid(4_294_967_296.0) as u64 as u32) as i32
}
fn base36(mut n: u32) -> String {
    if n == 0 {
        return "0".to_string();
    }
    let mut d = Vec::new();
    while n > 0 {
        d.push(char::from_digit(n % 36, 36).unwrap_or('0'));
        n /= 36;
    }
    d.iter().rev().collect()
}

/// `prefixKeys(part)`: solves the part's sketches in place (the page reads the solved ones), then the key of each feature.
pub fn prefix_keys(part: &mut Value, ext: &OutsideKeys) -> Vec<String> {
    if let Some(list) = part.get_mut("features").and_then(Value::as_array_mut) {
        for f in list.iter_mut() {
            if f.get("type").and_then(Value::as_str) == Some("sketch") && jv::truthy(f.get("sketch")) {
                if let Some(sk) = f.get_mut("sketch") {
                    solve_sketch(sk, None, None);
                }
            }
        }
    }
    let mut h1: i32 = (0xdead_beef_u32 as i32) ^ to_int32(jv::as_num(part.get("resolution")).unwrap_or(0.0));
    let mut h2: i32 = 0x41c6_ce57;
    let when = condition_states(part);
    let (c1, c2, c3, c4): (i32, i32, i32, i32) =
        (2_654_435_761_u32 as i32, 1_597_334_677, 2_246_822_507_u32 as i32, 3_266_489_909_u32 as i32);
    let mut keys = Vec::new();
    for f in jv::arr(part.get("features")) {
        let w = when.iter().find(|s| jv::strict_eq(Some(&s.id), f.get("id")));
        let mut s = jv::stringify(f);
        if let Some(w) = w {
            if w.off {
                s.push_str("!0");
            } else {
                s.push_str("!1");
                if let Some(e) = w.error.as_deref().filter(|e| !e.is_empty()) {
                    s.push_str(e);
                }
            }
        }
        if jv::truthy(f.get("picture")) {
            s.push('|');
            s.push_str(&(ext.picture)(part, &js::string_of(f.get("picture"))));
        }
        if jv::truthy(f.get("bump")) {
            s.push_str("|f");
            s.push_str(&js::string_of(row_of(&limits_of(part)).get("f")));
        }
        let ty = f.get("type").and_then(Value::as_str).unwrap_or("");
        if (ty == "pathpattern" || ty == "sweep") && jv::truthy(f.get("path")) {
            s.push('|');
            s.push_str(&(ext.curves)(part, f.get("path").unwrap_or(&Value::Null)));
        }
        if ty == "boundaryfill" && f.get("surfaces").and_then(Value::as_array).is_some_and(|a| !a.is_empty()) {
            s.push('|');
            s.push_str(&(ext.surfaces)(part, f.get("surfaces").unwrap_or(&Value::Null)));
        }
        if ty == "pointpattern" && jv::truthy(f.get("values")) {
            s.push('|');
            s.push_str(&(ext.values)(part, f));
        }
        if ty == "point" && f.get("mode").and_then(Value::as_str) == Some("mass") {
            s.push('|');
            let info = part.get("bodyInfo").filter(|b| jv::truthy(Some(b)));
            let ids: Vec<&str> = info
                .and_then(Value::as_object)
                .map(|o| o.iter().filter(|(_, v)| jv::truthy(v.get("ref"))).map(|(k, _)| k.as_str()).collect())
                .unwrap_or_default();
            s.push_str(&ids.join(","));
        }
        for c in s.encode_utf16() {
            let c = i32::from(c);
            h1 = (h1 ^ c).wrapping_mul(c1);
            h2 = (h2 ^ c).wrapping_mul(c2);
        }
        h1 = (h1 ^ ((h1 as u32) >> 16) as i32).wrapping_mul(c3) ^ (h2 ^ ((h2 as u32) >> 13) as i32).wrapping_mul(c4);
        h2 = (h2 ^ ((h2 as u32) >> 16) as i32).wrapping_mul(c3) ^ (h1 ^ ((h1 as u32) >> 13) as i32).wrapping_mul(c4);
        keys.push(format!("{}{}:{}", base36(h2 as u32), base36(h1 as u32), js::len16(&s)));
    }
    keys
}
