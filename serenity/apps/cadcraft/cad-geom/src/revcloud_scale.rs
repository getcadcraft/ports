//! revcloud-scale.js (CadCraft 0.17.0, MW.230): how long the arcs of a new revision cloud are.
//!
//! The choice is kept with the drawing in `doc.current.revcloud = { scale: 'f' | 'a', arc?, paper? }` and saved in the file with
//! the other "current" values (session-file.js):
//! - `f` Fixed: `arc` is the length in drawing units (not set: 4 x the dimension text height x the dimension scale);
//! - `a` Annotation: `paper` is the length in millimetres on paper (not set: 10 mm); in the model it is that times the drawing's
//!   annotation scale in drawing units, on a sheet it is that on the sheet itself.

use cc_cad::Doc;
use cc_cad::js;
use serde_json::{Map, Value};

use crate::annoscale::{anno_scale_of, model_of};
use crate::units::mm_per_drawing_unit;

pub const PAPER_ARC_MM: f64 = 10.0;

/// What `revcloudSetting` returns: the choice with the defaults filled in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RevcloudSetting {
    /// 'a' (annotation) when true, else 'f' (fixed)
    pub annotation: bool,
    pub arc: f64,
    pub paper: f64,
}
impl RevcloudSetting {
    pub fn scale(&self) -> &'static str {
        if self.annotation { "a" } else { "f" }
    }
}
fn num_of(v: Option<&Value>) -> f64 {
    v.map_or(f64::NAN, js::to_number)
}
/// `x || d` for a number.
fn or_num(x: f64, d: f64) -> f64 {
    if x == 0.0 || x.is_nan() { d } else { x }
}
/// `v || d` read as a number: a truthy value as `+v`, else `d`.
fn or_v(v: Option<&Value>, d: f64) -> f64 {
    if js::truthy(v) { num_of(v) } else { d }
}
/// `revcloudSetting(doc)`.
pub fn revcloud_setting(doc: &Doc) -> RevcloudSetting {
    let s = doc.current.revcloud.as_ref().and_then(Value::as_object);
    let dim = &doc.current.dim;
    let get = |k: &str| s.and_then(|m| m.get(k));
    let arc = num_of(get("arc"));
    let paper = num_of(get("paper"));
    // `dim.txt || 2.5`, `dim.scale || 1` (a number, or a string that reads as one)
    let txt = or_v(dim.get("txt"), 2.5);
    let dscale = or_v(dim.get("scale"), 1.0);
    RevcloudSetting {
        annotation: get("scale").and_then(Value::as_str) == Some("a"),
        arc: if arc > 0.0 { arc } else { txt * dscale * 4.0 },
        paper: if paper > 0.0 { paper } else { PAPER_ARC_MM },
    }
}
/// `revcloudRatio(doc)`: the n of 1:n that applies where a cloud is drawn now (1 on a sheet).
pub fn revcloud_ratio(doc: &Doc) -> f64 {
    if doc.layout().is_some() { 1.0 } else { anno_scale_of(doc) }
}
/// `revcloudArc(doc)`: the arc length in drawing units to draw with now.
pub fn revcloud_arc(doc: &Doc) -> f64 {
    let s = revcloud_setting(doc);
    if !s.annotation {
        return s.arc;
    }
    let unit_mm = match doc.layout() {
        Some(l) => {
            if l.paper.get("unit").and_then(Value::as_str) == Some("in") {
                25.4
            } else {
                1.0
            }
        }
        None => {
            let lunits = match doc.meta.get("lunits") {
                None => 2.0,
                Some(v) => js::to_number(v),
            };
            let units = doc.meta.get("units").filter(|v| js::truthy(Some(v))).map(js::to_js_string).unwrap_or_default();
            or_num(mm_per_drawing_unit(lunits, &units).unwrap_or(f64::NAN), 1.0)
        }
    };
    // `modelOf` takes only a number as the paper length: a string that reads as one gives NaN there, so the fixed arc is used
    let raw = doc.current.revcloud.as_ref().and_then(|r| r.get("paper"));
    let paper_is_number = !(num_of(raw) > 0.0) || raw.is_some_and(Value::is_number);
    let v = model_of(if paper_is_number { s.paper } else { f64::NAN }, revcloud_ratio(doc), unit_mm);
    if v > 0.0 { v } else { s.arc }
}
/// `setRevcloud(doc, patch)`: keeps the choice (the patch over what was there); the drawing then needs saving.
pub fn set_revcloud(doc: &mut Doc, patch: &Map<String, Value>) {
    let mut m = doc.current.revcloud.as_ref().and_then(Value::as_object).cloned().unwrap_or_default();
    for (k, v) in patch {
        m.insert(k.clone(), v.clone());
    }
    doc.current.revcloud = Some(Value::Object(m));
    doc.touch();
}
