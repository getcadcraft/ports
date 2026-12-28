//! anno-scale-cad.js (0.17.0), the part text styles stand on: the drawing's annotation scale and the annotative flag. (annoscale.js
//! `validRatio` is here too.) Not ported: `setAnnoScale`, the scale lists (`asl`), `annoView`, `annoHidden`, `viewportScale`,
//! `annoTextHeight`, `paperSizeOf` and the rest of the file.
//!
//!   [`is_anno_type`]   text, dimensions and tolerances
//!   [`annotatives`]    the annotative objects in model space
//!   [`anno_scale_of`]  the drawing's annotation scale: `meta.annoScale`, else the scale most annotative objects are sized for, else 1
//!   [`with_annotative`] switch the flag: on = sized for the drawing's annotation scale as it is now

use cc_cad::entity::Entity;
use cc_cad::{Doc, js};
use serde_json::Value;

/// annoscale.js `validRatio(r)`: 0.01 ... 100000.
pub fn valid_ratio(r: f64) -> bool {
    r.is_finite() && (0.01..=100000.0).contains(&r)
}
fn type_of(e: &Entity) -> Option<String> {
    e.geo.type_name().map(str::to_string).or_else(|| e.extra.get("type").and_then(Value::as_str).map(str::to_string))
}
/// `isAnnoType(e)`
pub fn is_anno_type(e: &Entity) -> bool {
    matches!(type_of(e).as_deref(), Some("text" | "dim" | "tolerance"))
}
fn num_key(e: &Entity, k: &str) -> Option<f64> {
    e.extra.get(k).and_then(Value::as_f64)
}
/// `e.ann` is truthy
pub fn is_annotative(e: &Entity) -> bool {
    js::truthy(e.extra.get("ann"))
}
/// `annotatives(doc)`
pub fn annotatives(doc: &Doc) -> Vec<&Entity> {
    doc.model().filter(|e| is_annotative(e) && is_anno_type(e)).collect()
}
/// `annoScaleOf(doc)`
pub fn anno_scale_of(doc: &Doc) -> f64 {
    if let Some(s) = doc.meta.get("annoScale").and_then(Value::as_f64).filter(|s| valid_ratio(*s)) {
        return s;
    }
    let mut n: Vec<(f64, usize)> = Vec::new();
    for e in annotatives(doc) {
        if let Some(a) = num_key(e, "as").filter(|a| valid_ratio(*a)) {
            match n.iter_mut().find(|(k, _)| *k == a) {
                Some(slot) => slot.1 += 1,
                None => n.push((a, 1)),
            }
        }
    }
    let (mut best, mut top) = (1.0, 0usize);
    for (k, c) in n {
        if c > top || (c == top && k < best) {
            best = k;
            top = c;
        }
    }
    best
}
/// `withAnnotative(doc, e, on)`: its scale list goes with the flag when it is switched off.
pub fn with_annotative(doc: &Doc, e: &Entity, on: bool) -> Entity {
    let mut n = e.clone();
    if on {
        n.extra.insert("ann".into(), Value::Bool(true));
        let s = anno_scale_of(doc);
        if s != 1.0 {
            n.extra.insert("as".into(), cc_cad::entity::num(s));
        } else {
            n.extra.remove("as");
        }
    } else {
        n.extra.remove("ann");
        n.extra.remove("as");
        n.extra.remove("asl");
    }
    n
}
