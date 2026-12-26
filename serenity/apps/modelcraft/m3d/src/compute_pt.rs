//! compute-pt.js — the path tracer on every CPU core (0.7 CU.5). The page's worker pool, `cpu-render.js` and the packed
//! scene (`pt-pack.js`) are not in this tree; what stands alone is `mean3`, the mean of the accumulated samples that the
//! parity batches use. (`cpuRenderFor` and `cpuKernel` need that pool: not ported.)

/// `mean3(acc, w, h)`: from RGBA sums (the alpha slot counts the samples; 0 reads as 1) to the mean RGB, as `f32`.
pub fn mean3(acc: &[f32], w: usize, h: usize) -> Vec<f32> {
    let mut out = vec![0f32; w * h * 3];
    for i in 0..w * h {
        let c = acc.get(i * 4 + 3).copied().unwrap_or(0.0);
        let n = if c == 0.0 || c.is_nan() { 1.0 } else { f64::from(c) };
        for k in 0..3 {
            let a = acc.get(i * 4 + k).copied().map(f64::from);
            // an index past the end of a typed array reads `undefined`, which divides to NaN
            out[i * 3 + k] = match a {
                Some(a) => (a / n) as f32,
                None => f32::NAN,
            };
        }
    }
    out
}
