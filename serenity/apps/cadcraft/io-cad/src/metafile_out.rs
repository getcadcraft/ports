//! metafile-out.js (0.17.0): the selected objects as a Windows metafile. Only the self-contained part is here:
//! [`contour_pts`], a TrueType contour as flat points (quadratic pieces cut to about 0.01 mm), which WMF text uses for the
//! outlines of the font's own letters. `buildMetafile` stands on `selectionList` (svgout.js), `flatList` (plot.js) and the
//! writers cvt2d/emf-write.js and cvt2d/wmf-write.js, none of which is in the CadCraft Rust; `facesFor` loads fonts.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap
)]

use cc_cad::js;

/// `contourPts(contour, T)`: `contour` is points `[x, y, onCurve]` in font units; `t` maps one to the picture.
pub fn contour_pts(contour: &[[f64; 3]], t: &dyn Fn(f64, f64) -> [f64; 2]) -> Vec<f64> {
    let n = contour.len();
    if n < 2 {
        return Vec::new();
    }
    let on = |q: &[f64; 3]| q[2] != 0.0 && !q[2].is_nan();
    let mut start = contour.iter().position(on).map_or(-1i64, |i| i as i64);
    let mut seq: Vec<[f64; 3]> = Vec::new();
    if start < 0 {
        seq.push([(contour[0][0] + contour[1][0]) / 2.0, (contour[0][1] + contour[1][1]) / 2.0, 1.0]);
        start = 1;
    }
    for i in 0..n {
        seq.push(contour[(start as usize + i) % n]);
    }
    let first = t(seq[0][0], seq[0][1]);
    let mut out = vec![first[0], first[1]];
    let mut cur = first;
    let len = seq.len();
    let mut i = 1;
    while i <= len {
        let q = seq[i % len];
        let p = t(q[0], q[1]);
        if on(&q) {
            if i < len {
                out.push(p[0]);
                out.push(p[1]);
            }
            cur = p;
            i += 1;
            continue;
        }
        let nx = seq[(i + 1) % len];
        let np = t(nx[0], nx[1]);
        let end = if on(&nx) { np } else { [(p[0] + np[0]) / 2.0, (p[1] + np[1]) / 2.0] };
        let dev = js::hypot(cur[0] - 2.0 * p[0] + end[0], cur[1] - 2.0 * p[1] + end[1]);
        let m = js::max(1.0, js::min(32.0, (dev / 0.04).sqrt().ceil()));
        let mut k = 1.0;
        while k <= m {
            let (tt, u) = (k / m, 1.0 - k / m);
            out.push(u * u * cur[0] + 2.0 * u * tt * p[0] + tt * tt * end[0]);
            out.push(u * u * cur[1] + 2.0 * u * tt * p[1] + tt * tt * end[1]);
            k += 1.0;
        }
        cur = end;
        if on(&nx) {
            i += 1;
        }
        i += 1;
    }
    out
}
