//! The small pure helpers of the exact-kernel files of PartCraft 0.17.0: brep.js (`refName`, `hashText`, `innerPoint`),
//! brep-draw.js (`onceOnly`), brep-xcaf.js (`productName`) and part-kernels.js (`kernelInUse`).

use crate::js;
use serde_json::Value;
use unicode_normalization::UnicodeNormalization;

/// `String(v)` for the values a face reference holds (a missing field is "undefined").
fn js_text(v: Option<&Value>) -> String {
    match v {
        None => "undefined".to_string(),
        Some(Value::Null) => "null".to_string(),
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => js::num_str(n.as_f64().unwrap_or(f64::NAN)),
        Some(Value::Bool(b)) => b.to_string(),
        Some(other) => other.to_string(),
    }
}

fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) | Some(Value::Bool(false)) => false,
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Number(n)) => n.as_f64().is_some_and(|x| x != 0.0 && !x.is_nan()),
        Some(_) => true,
    }
}

/// `refName(ref)`: the face name a PlaneRef points at (old files: feature + face + entity); `None` for a ref that is not a face.
pub fn ref_name(r: &Value) -> Option<Value> {
    if r.get("kind").and_then(Value::as_str) != Some("face") {
        return None;
    }
    if truthy(r.get("name")) {
        return r.get("name").cloned();
    }
    let mut s = format!("{}.{}", js_text(r.get("feature")), js_text(r.get("face")));
    if truthy(r.get("entity")) {
        s.push(':');
        s.push_str(&js_text(r.get("entity")));
    }
    Some(Value::String(s))
}

/// `hashText(s)`: an FNV-1a hash of the UTF-16 units in hex, then ":" and the length in units.
pub fn hash_text(s: &str) -> String {
    let mut h: u32 = 2166136261;
    let mut n = 0usize;
    for u in s.encode_utf16() {
        h ^= u32::from(u);
        h = h.wrapping_mul(16777619);
        n += 1;
    }
    format!("{h:x}:{n}")
}

fn signed_area(poly: &[[f64; 2]]) -> f64 {
    let mut s = 0.0;
    let mut j = poly.len().wrapping_sub(1);
    for i in 0..poly.len() {
        if let (Some(a), Some(b)) = (poly.get(j), poly.get(i)) {
            s += a[0] * b[1] - b[0] * a[1];
        }
        j = i;
    }
    s / 2.0
}

/// `innerPoint(poly)`: a point a hair to the inner side of the longest edge (`None` for an empty loop).
pub fn inner_point(poly: &[[f64; 2]]) -> Option<[f64; 2]> {
    let mut best = 0.0;
    let mut bi = 0usize;
    for i in 0..poly.len() {
        let a = poly.get(i)?;
        let b = poly.get((i + 1) % poly.len())?;
        let l = js::hypot2(b[0] - a[0], b[1] - a[1]);
        if l > best {
            best = l;
            bi = i;
        }
    }
    let a = poly.get(bi)?;
    let b = poly.get((bi + 1) % poly.len())?;
    let m = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
    let nx = -(b[1] - a[1]) / best;
    let ny = (b[0] - a[0]) / best;
    let sg = js::sign(signed_area(poly));
    let s = if sg == 0.0 || sg.is_nan() { 1.0 } else { sg };
    let eps = 1e-6 * 1.0_f64.max(best);
    Some([m[0] + nx * eps * s, m[1] + ny * eps * s])
}

/// `onceOnly(segs)`: the segments (x1, y1, x2, y2) that occur once, either way round, at 1e-5 resolution.
pub fn once_only(segs: &[[f64; 4]]) -> Vec<[f64; 4]> {
    let key = |x: f64, y: f64| format!("{},{}", js::num_str(js::round(x * 1e5)), js::num_str(js::round(y * 1e5)));
    let id = |s: &[f64; 4]| {
        let mut k = [key(s[0], s[1]), key(s[2], s[3])];
        k.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
        k.join(" ")
    };
    let mut n: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for s in segs {
        *n.entry(id(s)).or_insert(0) += 1;
    }
    segs.iter().filter(|s| n.get(&id(s)) == Some(&1)).copied().collect()
}

/// `productName(name)`: the product name as plain ASCII (accents dropped, anything else "_", at most 120 characters).
pub fn product_name(name: Option<&str>) -> String {
    let name = match name {
        Some(s) if !s.is_empty() => s,
        _ => "Part",
    };
    let mut out = String::new();
    for c in name.nfd() {
        if ('\u{0300}'..='\u{036f}').contains(&c) {
            continue;
        }
        if c == '\'' || !(' '..='~').contains(&c) {
            for _ in 0..c.len_utf16() {
                out.push('_');
            }
        } else {
            out.push(c);
        }
    }
    let t: String = out.trim_matches(' ').chars().take(120).collect();
    if t.is_empty() { "Part".to_string() } else { t }
}

/// `kernelInUse(addonServes)`: the kernel a part is built on.
pub fn kernel_in_use(addon_serves: bool) -> &'static str {
    if addon_serves { "exact" } else { "mesh" }
}
