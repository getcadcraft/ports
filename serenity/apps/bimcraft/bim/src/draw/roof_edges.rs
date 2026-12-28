//! res-roof.js pure rows: `edgeEntry`, `keepOverhangs`, `clipBandLocal` (with res-roofshape.js `clipBand`).

use crate::draw::m::{self, V2};
use crate::draw::roof::EdgeSet;

/// `edgeEntry(cur, kind, patch, roofPitch)`: one wall's stored setting after a change in Properties. `patch` fields that are `Some`
/// replace the stored ones (`Some(None)` clears a number, like a JS `undefined`/NaN patch). None = a plain pitched row.
pub fn edge_entry(
    cur: Option<&EdgeSet>,
    kind: &str,
    patch_kind: Option<&str>,
    patch_pitch: Option<Option<f64>>,
    patch_overhang: Option<Option<f64>>,
    roof_pitch: f64,
) -> Option<EdgeSet> {
    let base = cur.cloned().unwrap_or(EdgeSet { kind: kind.to_string(), pitch: None, overhang: None });
    let k = patch_kind.map_or(base.kind.clone(), str::to_string);
    let pitch = patch_pitch.unwrap_or(base.pitch);
    let overhang = patch_overhang.unwrap_or(base.overhang);
    let mut out = EdgeSet { kind: k.clone(), pitch: None, overhang: None };
    if k == "pitch"
        && let Some(p) = pitch.filter(|p| p.is_finite())
        && (p - roof_pitch).abs() >= 1e-6
    {
        out.pitch = Some(p);
    }
    if let Some(o) = overhang.filter(|o| o.is_finite()) {
        out.overhang = Some(o);
    }
    if out.kind == "pitch" && out.pitch.is_none() && out.overhang.is_none() { None } else { Some(out) }
}

/// `keepOverhangs(next, prev)`: a preset rebuilds the per-wall map; each wall's typed overhang carries over unless its new kind takes none.
pub fn keep_overhangs(mut next: Vec<(String, EdgeSet)>, prev: &[(String, EdgeSet)]) -> Vec<(String, EdgeSet)> {
    for (k, e) in prev {
        let Some(o) = e.overhang.filter(|o| o.is_finite()) else { continue };
        let idx = next.iter().position(|(nk, _)| nk == k);
        let mut n = idx.map_or(EdgeSet { kind: "pitch".into(), pitch: None, overhang: None }, |i| next[i].1.clone());
        if n.kind != "none" {
            n.overhang = Some(o);
            match idx {
                Some(i) => next[i].1 = n,
                None => next.push((k.clone(), n)),
            }
        }
    }
    next
}

/// `clipBand(P, f, lo, hi)` with `f` the coordinate on `axis` (`clipBandLocal`).
pub fn clip_band_local(poly: &[V2], axis: usize, lo: f64, hi: f64) -> Vec<V2> {
    fn half(poly: &[V2], keep: &dyn Fn(V2) -> f64) -> Vec<V2> {
        let mut out = Vec::new();
        for i in 0..poly.len() {
            let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
            let (fa, fb) = (keep(a), keep(b));
            if fa >= 0.0 {
                out.push(a);
            }
            if (fa >= 0.0) != (fb >= 0.0) {
                let k = fa / (fa - fb);
                out.push([a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k]);
            }
        }
        out
    }
    let lower = half(poly, &|p| p[axis] - lo);
    half(&lower, &|p| hi - p[axis])
}
