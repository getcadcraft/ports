//! The file-version tests of drawing-model.js (0.17.0) that `fileVersion` of an assembly asks of a drawing: a detail view with a
//! region that is not a circle (MW.661), free views, a sheet copy grid, a typed scale (MW.1011, MW.1057) and the standard scales
//! (ISO 5455) they are measured against.

use crate::jv;
use serde_json::Value;

/// `VIEW_SCALES`: ISO 5455 plus 1:2.5, 1:25 and 1:75.
pub fn view_scales() -> [f64; 16] {
    [
        10.0,
        5.0,
        2.0,
        1.0,
        1.0 / 2.0,
        1.0 / 2.5,
        1.0 / 5.0,
        1.0 / 10.0,
        1.0 / 20.0,
        1.0 / 25.0,
        1.0 / 50.0,
        1.0 / 75.0,
        1.0 / 100.0,
        1.0 / 200.0,
        1.0 / 500.0,
        1.0 / 1000.0,
    ]
}

/// `sameScale(a, b)`.
pub fn same_scale(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9 * a.max(b)
}

/// drawing-model.js's `num(v)`: a finite number within ±1e7.
fn num7(v: &Value) -> Option<f64> {
    jv::finite(Some(v)).filter(|x| x.abs() <= 1e7)
}

/// `standardScale(s)`: one of the scales of ISO 5455 (and 1:2.5, 1:25, 1:75).
pub fn standard_scale(s: Option<&Value>) -> bool {
    let Some(x) = s.and_then(num7) else { return false };
    view_scales().iter().any(|q| same_scale(*q, x))
}

fn views_of(d: &Value) -> &[Value] {
    jv::arr(d.get("views"))
}

/// `usesDetailShapes(d)` (MW.661): a detail view with a region that is not a circle, or another border.
pub fn uses_detail_shapes(d: Option<&Value>) -> bool {
    let Some(d) = d.filter(|d| jv::truthy(Some(d))) else { return false };
    let shaped = |q: &Value| jv::truthy(Some(q)) && (jv::truthy(q.get("shape")) || jv::truthy(q.get("border")));
    d.get("detail").is_some_and(shaped) || views_of(d).iter().filter(|v| jv::is_str(v.get("type"), "detail")).any(shaped)
}

/// `usesFreeViews(d)`: a projected view or a free standard view.
pub fn uses_free_views(d: Option<&Value>) -> bool {
    d.is_some_and(|d| {
        views_of(d)
            .iter()
            .any(|v| jv::is_str(v.get("type"), "proj") || (jv::is_str(v.get("type"), "standard") && jv::is_str(v.get("std"), "free")))
    })
}

/// `usesSheetCopyGrid(d)`: a grid, a tangent dimension or a main view.
pub fn uses_sheet_copy_grid(d: Option<&Value>) -> bool {
    let Some(d) = d.filter(|d| jv::truthy(Some(d))) else { return false };
    jv::truthy(d.get("grid"))
        || jv::arr(d.get("dims")).iter().any(|m| jv::truthy(m.get("tan")))
        || views_of(d).iter().any(|v| jv::truthy(v.get("main")))
}

/// `usesTypedScale(d)` (MW.1011, MW.1057): a point of a drawn shape in a dimension, or a scale that is not a standard one.
pub fn uses_typed_scale(d: Option<&Value>) -> bool {
    let Some(d) = d.filter(|d| jv::truthy(Some(d))) else { return false };
    if jv::arr(d.get("dims"))
        .iter()
        .any(|m| jv::arr(m.get("refs")).iter().any(|a| jv::is_str(a.get("k"), "il") || jv::is_str(a.get("k"), "sk")))
    {
        return true;
    }
    let mut scales: Vec<Option<&Value>> = vec![d.get("scale")];
    scales.extend(jv::arr(d.get("sheets")).iter().map(|s| s.get("scale")));
    if let Some(Value::Object(l)) = d.get("layout") {
        scales.extend(l.values().map(|e| e.get("scale")));
    }
    scales.into_iter().any(|s| !jv::nullish(s) && !standard_scale(s))
}
