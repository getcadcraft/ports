//! own-section.js — 0.17 ORS4.39: a person's own structural member profile, taken from a sketch. A profile is
//! `{ name, loops: [[[u, v]…]…] }` in millimeters: the first loop is the outside (counter-clockwise), the rest are holes
//! (clockwise), centered on the outside's box. Ported: `cleanName`, `cleanOwn`, `ownFromSketch`, `loadOwn`, `saveOwn` (the
//! browser's `localStorage` is the [`OwnStore`] trait).

use crate::sketch::{inside_loops, loop_area, profile};
use crate::spline::P2;
use crate::{js, jv};
use serde_json::{Value, json};

pub const OWN_FAMILY: &str = "OWN";
pub const OWN_KEY: &str = "partcraft.ownSections";
pub const MAX_OWN: usize = 50;
pub const MAX_LOOPS: usize = 40;
pub const MAX_POINTS: usize = 2000;
pub const MIN_SIZE: f64 = 0.5;
pub const MAX_SIZE: f64 = 2000.0;

/// `cleanName(s)`: `String(s ?? '')` without control characters, trimmed, at most 40 UTF-16 units.
pub fn clean_name(s: Option<&Value>) -> String {
    js::slice16(js::trim(&js::strip_ctrl_c1(&js::str_of(s))), 40)
}

/// `cleanOwn(o)`: the profile if it is sound, as a fresh copy; else None. For files and saved lists (untrusted).
pub fn clean_own(o: &Value) -> Option<Value> {
    let name = clean_name(o.get("name"));
    let loops = o.get("loops").and_then(Value::as_array);
    let Some(loops) = loops.filter(|l| !name.is_empty() && !l.is_empty() && l.len() <= MAX_LOOPS) else { return None };
    let mut n = 0usize;
    for l in loops {
        let Some(pts) = l.as_array().filter(|p| p.len() >= 3) else { return None };
        n += pts.len();
        let ok = |p: &Value| {
            p.as_array().is_some_and(|a| a.len() == 2 && a.iter().all(|v| v.as_f64().is_some_and(|x| x.is_finite() && x.abs() <= MAX_SIZE)))
        };
        if n > MAX_POINTS || !pts.iter().all(ok) {
            return None;
        }
    }
    let copy: Vec<Value> = loops
        .iter()
        .map(|l| {
            Value::Array(l.as_array().map(|pts| pts.iter().map(|p| json!([p[0].clone(), p[1].clone()])).collect()).unwrap_or_default())
        })
        .collect();
    Some(json!({"name": name, "loops": copy}))
}

/// `ownFromSketch(sk, name)` → `{ own }` or `{ error: 'name' | 'open' (with message) | 'empty' | 'shape' | 'size' | 'points' }`.
pub fn own_from_sketch(sk: &Value, name: &Value) -> Value {
    let nm = clean_name(Some(name));
    if nm.is_empty() {
        return json!({"error": "name"});
    }
    let pr = match profile(sk, 48.0) {
        Ok(p) => p,
        Err(e) => return json!({"error": "open", "message": e.error}),
    };
    if pr.loops.is_empty() {
        return json!({"error": "empty"});
    }
    let mut sorted: Vec<&Vec<P2>> = pr.loops.iter().collect();
    sorted.sort_by(|a, b| (loop_area(b).abs() - loop_area(a).abs()).partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal));
    let outer = sorted[0];
    let holes = &sorted[1..];
    let outer_set = [outer.clone()];
    let bad = holes.iter().enumerate().any(|(hi, h)| {
        let p = h.first().copied().unwrap_or([f64::NAN, f64::NAN]);
        !inside_loops(&outer_set, p) || holes.iter().enumerate().any(|(gi, g)| gi != hi && inside_loops(&[(*g).clone()], p))
    });
    if bad {
        return json!({"error": "shape"});
    }
    let us: Vec<f64> = outer.iter().map(|p| p[0]).collect();
    let vs: Vec<f64> = outer.iter().map(|p| p[1]).collect();
    let (umax, umin) = (js::max_of(us.iter().copied()), js::min_of(us.iter().copied()));
    let (vmax, vmin) = (js::max_of(vs.iter().copied()), js::min_of(vs.iter().copied()));
    let (w, ht) = (umax - umin, vmax - vmin);
    if !(js::min(w, ht) >= MIN_SIZE && js::max(w, ht) <= MAX_SIZE) {
        return json!({"error": "size"});
    }
    let (cu, cv) = ((umax + umin) / 2.0, (vmax + vmin) / 2.0);
    let fix = |l: &[P2], ccw: bool| -> Vec<P2> {
        let mut pts: Vec<P2> = l.iter().map(|p| [js::round((p[0] - cu) * 1e6) / 1e6, js::round((p[1] - cv) * 1e6) / 1e6]).collect();
        if (loop_area(&pts) > 0.0) != ccw {
            pts.reverse();
        }
        pts
    };
    let mut loops: Vec<Value> = vec![loop_json(&fix(outer, true))];
    for h in holes {
        loops.push(loop_json(&fix(h, false)));
    }
    match clean_own(&json!({"name": nm, "loops": loops})) {
        Some(own) => json!({"own": own}),
        None => json!({"error": "points"}),
    }
}
fn loop_json(l: &[P2]) -> Value {
    Value::Array(l.iter().map(|p| json!([jv::num(p[0]), jv::num(p[1])])).collect())
}

/// The browser's `localStorage` as `loadOwn` / `saveOwn` use it.
pub trait OwnStore {
    fn get_item(&self, key: &str) -> Option<String>;
    /// false when the store refuses (full, blocked)
    fn set_item(&mut self, key: &str, value: &str) -> bool;
}
/// `loadOwn(store)`: the saved own profiles (at most 50, the sound ones).
pub fn load_own(store: Option<&dyn OwnStore>) -> Vec<Value> {
    let raw = store.and_then(|s| s.get_item(OWN_KEY));
    let text = match raw {
        Some(s) if !s.is_empty() => s,
        _ => "[]".to_string(),
    };
    match jv::parse(&text) {
        Some(Value::Array(a)) => a.iter().take(MAX_OWN).filter_map(clean_own).collect(),
        _ => Vec::new(),
    }
}
/// `saveOwn(store, own)`: put `own` first, replacing a profile of the same name; false when the store refuses (true without a store, as `store?.setItem` does nothing and the JS still answers true).
pub fn save_own(store: Option<&mut dyn OwnStore>, own: &Value) -> bool {
    let name = own.get("name");
    let mut list: Vec<Value> = vec![own.clone()];
    if let Some(s) = store.as_deref() {
        list.extend(load_own(Some(s)).into_iter().filter(|x| !jv::strict_eq(x.get("name"), name)));
    }
    list.truncate(MAX_OWN);
    match store {
        Some(s) => s.set_item(OWN_KEY, &jv::stringify(&Value::Array(list))),
        None => true,
    }
}
