//! pivot.js (MW.1014) — the turning point of a placement. Stored on the placement as `pivot` = [x, y, z] in the
//! DEFINITION's own coordinates (absent = the middle of the bottom of the definition's box). The `Inst` of this crate
//! has no `pivot` field, so these functions take it as `Option<P3>`.

use crate::vec::{BBox, M4, P3, apply, det3, invert, mmul, rotation};

/// The middle of the bottom of a definition's box; the origin when the definition is empty.
pub fn default_pivot(bbox: Option<&BBox>) -> P3 {
    bbox.map_or([0.0; 3], |b| [(b.min[0] + b.max[0]) / 2.0, (b.min[1] + b.max[1]) / 2.0, b.min[2]])
}
/// The pivot in the definition's own coordinates.
pub fn pivot_local(pivot: Option<P3>, bbox: Option<&BBox>) -> P3 {
    pivot.unwrap_or_else(|| default_pivot(bbox))
}
/// The pivot in the coordinates of the group the placement sits in.
pub fn pivot_in(m: &M4, pivot: Option<P3>, bbox: Option<&BBox>) -> P3 {
    apply(m, pivot_local(pivot, bbox))
}
/// The definition-coordinate point that sits at `p` (context coordinates). Refuses a placement squashed flat.
pub fn set_pivot_from(m: &M4, p: P3) -> Result<P3, String> {
    use crate::js::hypot3;
    let k = hypot3(m[0], m[1], m[2]) * hypot3(m[4], m[5], m[6]) * hypot3(m[8], m[9], m[10]);
    if !(det3(m).abs() > k * 1e-9) {
        return Err(crate::i18n::t("m3d.pivot.flat", &[]));
    }
    Ok(apply(&invert(m), p))
}
/// The placement matrix that puts the pivot on `target`: only the place (m[12..14]) changes.
pub fn move_to(m: &M4, pivot: Option<P3>, bbox: Option<&BBox>, target: P3) -> M4 {
    let at = pivot_in(m, pivot, bbox);
    let mut out = *m;
    for k in 0..3 {
        out[12 + k] += target[k] - at[k];
    }
    out
}
/// The placement matrix after a turn of `angle` (radians, right hand) about the line through the pivot along `axis`.
pub fn turn_about(m: &M4, pivot: Option<P3>, bbox: Option<&BBox>, axis: P3, angle: f64) -> M4 {
    mmul(&rotation(axis, angle, pivot_in(m, pivot, bbox)), m)
}
