//! The part of annoscale.js and anno-scale-cad.js (CadCraft 0.17.0) the rest of the drawing code asks about: the one rule that says
//! how big a paper height is in the model ([`model_of`]), which ratios count ([`valid_ratio`]), and the drawing's annotation
//! scale ([`anno_scale_of`]): `meta.annoScale`, else the scale most annotative objects are sized for, else 1.

use cc_cad::Doc;
use cc_cad::entity::Entity;
use cc_cad::js;
use serde_json::Value;

/// `validRatio(r)`: 0.01 to 100000 (2:1 enlarged = 0.5).
pub fn valid_ratio(r: f64) -> bool {
    r.is_finite() && (0.01..=100_000.0).contains(&r)
}
/// `validRatio` of a JSON value: it must be a number.
fn valid_ratio_v(v: Option<&Value>) -> Option<f64> {
    v.and_then(|x| if x.is_number() { x.as_f64() } else { None }).filter(|r| valid_ratio(*r))
}
/// `modelOf(paperMm, ratio, unitMm)`: a paper size in millimetres at 1:ratio, in drawing units (NaN when any input is not usable).
pub fn model_of(paper_mm: f64, ratio: f64, unit_mm: f64) -> f64 {
    if !paper_mm.is_finite() || !valid_ratio(ratio) || !(unit_mm > 0.0) {
        return f64::NAN;
    }
    paper_mm * ratio / unit_mm
}
/// `isAnnoType(e)`: text (single line and paragraph) and dimensions.
pub fn is_anno_type(e: &Entity) -> bool {
    match e.geo.type_name() {
        Some("text" | "dim") => true,
        _ => e.to_obj().get("type").and_then(Value::as_str) == Some("tolerance"),
    }
}
/// `annotatives(doc)`: the annotative objects in model space.
pub fn annotatives(doc: &Doc) -> Vec<&Entity> {
    doc.model().filter(|e| js::truthy(e.get("ann")) && is_anno_type(e)).collect()
}
/// `annoScaleOf(doc)`.
pub fn anno_scale_of(doc: &Doc) -> f64 {
    if let Some(r) = valid_ratio_v(doc.meta.get("annoScale")) {
        return r;
    }
    let mut n: Vec<(f64, u32)> = Vec::new();
    for e in annotatives(doc) {
        if let Some(r) = valid_ratio_v(e.get("as")) {
            match n.iter_mut().find(|(k, _)| *k == r) {
                Some((_, c)) => *c += 1,
                None => n.push((r, 1)),
            }
        }
    }
    let (mut best, mut top) = (1.0, 0);
    for (k, c) in n {
        if c > top || (c == top && k < best) {
            best = k;
            top = c;
        }
    }
    best
}
