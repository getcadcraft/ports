//! views-model.js (BimCraft 0.17.0), the functions on plain data: the parts of a view key (`parseViewKey`), the check of a view range
//! (`checkRange`), a crop box (`cropOf`), the callouts inside a callout (`calloutsInside`) and a placed view's design choice read from its
//! JSON text (`parseChoice`). Everything of views-model.js that reads or writes the model is not here.

#![allow(clippy::arithmetic_side_effects, clippy::indexing_slicing)]

use serde_json::{Map, Value as J, json};

use crate::jsv::{get, num, sval, truthy};
use crate::work_status_read::js_entries;

/// `parseViewKey(k)`: `{ kind, ref }` or None.
pub fn parse_view_key(k: Option<&J>) -> Option<J> {
    let s = if truthy(k) { sval(k) } else { String::new() };
    let (kind, r) = s.split_once(':')?;
    if !matches!(kind, "plan" | "rcp" | "callout" | "section" | "elevation") {
        return None;
    }
    if r.is_empty() || r.chars().any(|c| matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}')) {
        return None;
    }
    if kind == "elevation" && !matches!(r, "north" | "east" | "south" | "west") {
        return None;
    }
    Some(json!({ "kind": kind, "ref": r }))
}

fn nan_missing(v: Option<&J>) -> f64 {
    match v {
        None => f64::NAN,
        other => num(other),
    }
}
/// `checkRange(r, levelHeight)`: Err is the error key `model.err.vr.order` the JS refuses with.
pub fn check_range(r: &J, level_height: Option<f64>) -> Result<(), String> {
    let lh = level_height.unwrap_or(1e9);
    let (top_v, bottom, cut, depth) =
        (nan_missing(get(r, "top")), nan_missing(get(r, "bottom")), nan_missing(get(r, "cut")), nan_missing(get(r, "depth")));
    let top = if top_v > 0.0 { top_v } else { lh };
    if !(bottom <= cut && cut <= top) || depth.is_nan() || depth < 0.0 {
        return Err("model.err.vr.order".into());
    }
    Ok(())
}
/// `cropOf(c)`: a crop box `[x0, y0, x1, y1]` made safe, or None.
pub fn crop_of(c: Option<&J>) -> Option<[f64; 4]> {
    let a = c?.as_array().filter(|a| a.len() == 4)?;
    let v: Vec<f64> = a.iter().map(|x| num(Some(x))).collect();
    if !v.iter().all(|x| x.is_finite()) {
        return None;
    }
    if v.iter().all(|x| *x == 0.0) {
        return None;
    }
    let r = [v[0].min(v[2]), v[1].min(v[3]), v[0].max(v[2]), v[1].max(v[3])];
    (r[2] - r[0] >= 100.0 && r[3] - r[1] >= 100.0).then_some(r)
}
/// `calloutsInside(callouts, id)`: the ids of the callouts inside one (its children, theirs, ...), not itself.
pub fn callouts_inside(callouts: &[J], id: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    let mut todo: Vec<String> = vec![id.to_string()];
    while let Some(t) = todo.pop() {
        let p = format!("callout:{t}");
        for c in callouts {
            let cid = get(c, "id").and_then(J::as_str);
            if get(c, "parent").and_then(J::as_str) == Some(p.as_str()) {
                if let Some(cid) = cid {
                    if !out.iter().any(|o| o == cid) && cid != id {
                        out.push(cid.to_string());
                        todo.push(cid.to_string());
                    }
                }
            }
        }
    }
    out
}
/// `parseChoice(v)`: `{ set: option }` from the view's JSON text; anything else is no choice (an empty object).
pub fn parse_choice(v: Option<&J>) -> J {
    let text = if truthy(v) { sval(v) } else { String::new() };
    let Ok(J::Object(o)) = serde_json::from_str::<J>(&text) else { return J::Object(Map::new()) };
    let mut m = Map::new();
    for (k, x) in js_entries(&o).into_iter().filter(|(k, x)| x.is_string() && !k.is_empty()).take(50) {
        m.insert(k.clone(), x.clone());
    }
    J::Object(m)
}
