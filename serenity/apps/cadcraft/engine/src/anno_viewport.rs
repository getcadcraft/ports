//! anno-scale-cad.js `viewportScale` (CadCraft 0.17.0): the annotation scale a layout viewport shows the model at, the n of 1:n as
//! its scale reads in the viewport picker. It stands on the sheet scale rule of cc-io-cad (sheets.js `nOf`).

use cc_cad::{Doc, Layout};
use cc_cad_geom::annoscale::valid_ratio;
use cc_io_cad::plot::n_of;

/// The layout that holds a viewport (by id).
pub fn layout_of(doc: &Doc, id: u64) -> Option<&Layout> {
    doc.layouts.iter().find(|l| doc.space_map(l.space).is_some_and(|m| m.get(&id).is_some()))
}
/// `viewportScale(doc, vp, layout)`: the viewport's id (None: no id) and scale `s` (paper units per model unit); `layout` is the
/// layout that holds it when the caller knows it. None when the scale is not usable.
pub fn viewport_scale(doc: &Doc, id: Option<u64>, s: f64, layout: Option<&Layout>) -> Option<f64> {
    if !(s > 0.0) {
        return None;
    }
    let lay = layout.or_else(|| id.and_then(|i| layout_of(doc, i)));
    let unit = if lay.and_then(|l| l.paper.get("unit")).and_then(serde_json::Value::as_str) == Some("in") { "in" } else { "mm" };
    let n = n_of(doc, unit, s);
    valid_ratio(n).then_some(n)
}
