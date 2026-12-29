//! type-pack.js, the parts that stand on the pack's own text alone: the limits, the text cleaner and `compareTypePacks`. Reading a pack
//! (`readTypePack`) stands on project-materials.js, element-types.js, classify/classify.js and type-values.js, and putting one into a
//! project (`importTypesInto`) on the wall type writers and the family library, none of which this crate holds (see the ledger).

use serde_json::Value as J;

use crate::jsv::{get, sstr, stringify};

pub const TYPE_PACK_FORMAT: &str = "cadcraft-type-pack";
pub const MAX_BYTES: usize = 4 * 1024 * 1024;
pub const MAX_TYPES: usize = 500;
pub const MAX_MATERIALS: usize = 2000;

/// `text(s, n)`: control characters as spaces, runs of white space as one, trimmed, at most `n` UTF-16 units
pub fn text(s: &str, n: usize) -> String {
    let mut out = String::new();
    let mut gap = false;
    for c in s.chars() {
        let c = if c <= '\u{1f}' || ('\u{7f}'..='\u{9f}').contains(&c) { ' ' } else { c };
        let space = (c.is_whitespace() && c != '\u{85}') || c == '\u{feff}';
        if space {
            gap = true;
        } else {
            if gap && !out.is_empty() {
                out.push(' ');
            }
            gap = false;
            out.push(c);
        }
    }
    crate::js::slice16(&out, n)
}
/// `Math.round(v * 1000) / 1000`
pub fn r3(v: f64) -> f64 {
    crate::js::round(v * 1000.0) / 1000.0
}
type Keyed<'a> = Vec<(String, &'a J)>;
/// `new Map(list.map((x) => [f(x), x]))`: a later one with the same key takes the place of the first
fn by_key<'a>(list: Option<&'a J>, f: &dyn Fn(&J) -> String) -> Keyed<'a> {
    let mut out: Keyed<'a> = Vec::new();
    if let Some(a) = list.and_then(J::as_array) {
        for x in a {
            let k = f(x);
            match out.iter_mut().find(|(n, _)| *n == k) {
                Some(slot) => slot.1 = x,
                None => out.push((k, x)),
            }
        }
    }
    out
}
fn show(v: Option<&J>) -> String {
    match v {
        None => "undefined".to_string(),
        Some(x) => stringify(x),
    }
}
fn keys_of(v: Option<&J>) -> Vec<String> {
    v.and_then(J::as_object).map(|m| m.keys().cloned().collect()).unwrap_or_default()
}
fn union(a: Vec<String>, b: Vec<String>) -> Vec<String> {
    let mut out = a;
    for k in b {
        if !out.contains(&k) {
            out.push(k);
        }
    }
    out
}
fn rf<'a>(r: Option<&'a J>, f: &str) -> Option<&'a J> {
    r.and_then(|r| get(r, f))
}
fn dict(v: Option<&J>) -> J {
    match v {
        Some(x) if crate::jsv::truthy(Some(x)) => x.clone(),
        _ => J::Object(serde_json::Map::new()),
    }
}
/// `compareTypePacks(a, b)`: what differs (nothing = the same types, materials, tags and codes)
pub fn compare_type_packs(a: &J, b: &J) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut diff = |out: &mut Vec<String>, wh: String, x: Option<&J>, y: Option<&J>| {
        let (sx, sy) = (x.map(stringify), y.map(stringify));
        if sx != sy {
            out.push(format!("{wh}: {} / {}", show(x), show(y)));
        }
    };
    let rkey = |t: &J| sstr(get(t, "recipe").and_then(|r| get(r, "key")));
    let (ta, tb) = (by_key(get(a, "types"), &rkey), by_key(get(b, "types"), &rkey));
    for (k, _) in &ta {
        if !tb.iter().any(|(n, _)| n == k) {
            out.push(format!("type {k}: only in the first"));
        }
    }
    for (k, _) in &tb {
        if !ta.iter().any(|(n, _)| n == k) {
            out.push(format!("type {k}: only in the second"));
        }
    }
    for (k, x) in &ta {
        let Some((_, y)) = tb.iter().find(|(n, _)| n == k) else { continue };
        let (rx, ry) = (get(x, "recipe"), get(y, "recipe"));
        diff(&mut out, format!("type {k} name"), rf(rx, "name"), rf(ry, "name"));
        diff(&mut out, format!("type {k} exterior"), rf(rx, "exterior"), rf(ry, "exterior"));
        diff(&mut out, format!("type {k} thickness"), get(x, "thickness"), get(y, "thickness"));
        let (lx, ly) = (
            rf(rx, "layers").and_then(J::as_array).cloned().unwrap_or_default(),
            rf(ry, "layers").and_then(J::as_array).cloned().unwrap_or_default(),
        );
        let (nx, ny) = (J::from(lx.len()), J::from(ly.len()));
        diff(&mut out, format!("type {k} layer count"), Some(&nx), Some(&ny));
        for (i, l) in lx.iter().enumerate() {
            let m = ly.get(i).cloned().unwrap_or_else(|| J::Object(serde_json::Map::new()));
            for f in union(keys_of(Some(l)), keys_of(Some(&m))) {
                diff(&mut out, format!("type {k} layer {} {f}", i + 1), get(l, &f), get(&m, &f));
            }
        }
        let tags = |r: Option<&J>| -> J {
            let mut o = serde_json::Map::new();
            if let Some(m) = r.and_then(J::as_object) {
                for (n, v) in m {
                    if !matches!(n.as_str(), "layers" | "key" | "name" | "exterior") {
                        o.insert(n.clone(), v.clone());
                    }
                }
            }
            J::Object(o)
        };
        let (tx, ty) = (tags(rx), tags(ry));
        for f in union(keys_of(Some(&tx)), keys_of(Some(&ty))) {
            diff(&mut out, format!("type {k} tag {f}"), get(&tx, &f), get(&ty, &f));
        }
        let (cx, cy) = (dict(get(x, "classification")), dict(get(y, "classification")));
        diff(&mut out, format!("type {k} classification"), Some(&cx), Some(&cy));
    }
    let mid = |m: &J| sstr(get(m, "id"));
    let (ma, mb) = (by_key(get(a, "materials"), &mid), by_key(get(b, "materials"), &mid));
    for (k, _) in &ma {
        if !mb.iter().any(|(n, _)| n == k) {
            out.push(format!("material {k}: only in the first"));
        }
    }
    for (k, _) in &mb {
        if !ma.iter().any(|(n, _)| n == k) {
            out.push(format!("material {k}: only in the second"));
        }
    }
    for (k, x) in &ma {
        if let Some((_, y)) = mb.iter().find(|(n, _)| n == k) {
            for f in keys_of(Some(x)) {
                diff(&mut out, format!("material {k} {f}"), get(x, &f), get(y, &f));
            }
        }
    }
    let empty = J::Array(Vec::new());
    let tv = |p: &J| match get(p, "typeValues") {
        Some(v) if crate::jsv::truthy(Some(v)) => v.clone(),
        _ => empty.clone(),
    };
    let (va, vb) = (tv(a), tv(b));
    diff(&mut out, "type values".to_string(), Some(&va), Some(&vb));
    let fkey = |f: &J| sstr(get(f, "key"));
    let (fa, fb) = (by_key(get(a, "families"), &fkey), by_key(get(b, "families"), &fkey));
    for (k, _) in &fa {
        if !fb.iter().any(|(n, _)| n == k) {
            out.push(format!("family {k}: only in the first"));
        }
    }
    for (k, _) in &fb {
        if !fa.iter().any(|(n, _)| n == k) {
            out.push(format!("family {k}: only in the second"));
        }
    }
    for (k, x) in &fa {
        if let Some((_, y)) = fb.iter().find(|(n, _)| n == k) {
            diff(&mut out, format!("family {k}"), Some(x), Some(y));
        }
    }
    out
}
