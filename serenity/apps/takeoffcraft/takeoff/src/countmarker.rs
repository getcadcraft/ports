//! `countmarker.js` — one size rule for count markers (the dots), on screen and in the marked PDF.
//!
//! The setting is the dot's radius on screen in CSS px (extra small 3, small 4.5, medium 6 = the default, large 8). The PDF
//! draws the same dot at that size on paper (1 CSS px = 0.75 pt, divided by the page's `/UserUnit`). On a dense page the dot
//! shrinks to 0.45 × the 10th-percentile nearest-neighbour distance, never below a third of the set size.

use std::cmp::Ordering;

/// `MARKER_SIZES`: key and radius in CSS px, in the JS key order.
pub const MARKER_SIZES: [(&str, f64); 4] = [("xsmall", 3.0), ("small", 4.5), ("medium", 6.0), ("large", 8.0)];
pub const MARKER_DEFAULT: &str = "medium";
/// CSS reference pixel in PDF points (1/96 in ÷ 1/72 in).
pub const PT_PER_PX: f64 = 0.75;
/// The white outline, as a share of the radius.
pub const OUTLINE: f64 = 0.25;
/// A selected dot on screen (7.5 px on a 6 px dot).
pub const SELECTED: f64 = 1.25;

/// `markerKey(k)`: a known size key, else the default.
pub fn marker_key(k: &str) -> &'static str {
    MARKER_SIZES.iter().find(|(name, _)| *name == k).map_or(MARKER_DEFAULT, |(name, _)| *name)
}

/// `markerPx(k)`: radius on screen, CSS px.
pub fn marker_px(k: &str) -> f64 {
    let key = marker_key(k);
    MARKER_SIZES.iter().find(|(name, _)| *name == key).map_or(6.0, |(_, px)| *px)
}

/// `markerPdfRadius(k, userUnit)`: radius in the PDF, in the page's user units, before the dense-page limit.
pub fn marker_pdf_radius(k: &str, user_unit: f64) -> f64 {
    (marker_px(k) * PT_PER_PX) / if user_unit > 0.0 { user_unit } else { 1.0 }
}

/// `crowding(pts, same)`: the 10th-percentile nearest-neighbour distance of a page's count centres; infinity with fewer than
/// two distinct spots. Dots closer than `same` are one spot.
pub fn crowding(pts: &[[f64; 2]], same: f64) -> f64 {
    let mut p: Vec<[f64; 2]> = pts.to_vec();
    p.sort_by(|a, b| {
        let dx = a[0] - b[0];
        if dx != 0.0 && !dx.is_nan() {
            return dx.partial_cmp(&0.0).unwrap_or(Ordering::Equal);
        }
        (a[1] - b[1]).partial_cmp(&0.0).unwrap_or(Ordering::Equal)
    });
    let n = p.len();
    if n < 2 {
        return f64::INFINITY;
    }
    let mut near = vec![f64::INFINITY; n];
    for i in 0..n {
        for j in i.saturating_add(1)..n {
            let (Some(pi), Some(pj)) = (p.get(i), p.get(j)) else { continue };
            let dx = pj[0] - pi[0];
            if near.get(i).is_some_and(|ni| dx >= *ni) {
                break; // sorted by x: nothing further right can be nearer
            }
            let d = dx.hypot(pj[1] - pi[1]);
            if d < same {
                continue;
            }
            if let Some(ni) = near.get_mut(i)
                && d < *ni
            {
                *ni = d;
            }
            if let Some(nj) = near.get_mut(j)
                && d < *nj
            {
                *nj = d;
            }
        }
    }
    let mut d: Vec<f64> = near.into_iter().filter(|v| v.is_finite()).collect();
    d.sort_by(|a, b| a.partial_cmp(b).unwrap_or(Ordering::Equal));
    if d.is_empty() {
        return f64::INFINITY;
    }
    let idx = (((d.len() - 1) as f64) * 0.1).floor() as usize;
    d.get(idx).copied().unwrap_or(f64::INFINITY)
}

/// `pageMarkerRadius(k, pts, userUnit)`: the radius every count dot on one PDF page gets: the set size, less when the page's
/// dots would touch.
pub fn page_marker_radius(k: &str, pts: &[[f64; 2]], user_unit: f64) -> f64 {
    let r = marker_pdf_radius(k, user_unit);
    let d = crowding(pts, r / 100.0);
    if d >= 2.0 * r { r } else { (r / 3.0).max(0.45 * d) }
}
