//! The pure helpers of two ground modules of BimCraft 0.17.0:
//!
//! * `res-terrain-regions.js` (0.13 FX.719): `hexToRgb`, `packPoints` and the figures part of `rgQuantities` (what a schedule reads for
//!   a terrain region: plan area, area on the slope, volume).
//! * `res-terrain-ifc.js` (0.13 FX.720): `uppermost`, the triangles of a layered ground that lie on top, and `ifcTerrainSpec`.

#![allow(clippy::arithmetic_side_effects)]

use std::collections::HashMap;

use crate::js;
use crate::res_terrain_shape::Pt;

/// `hexToRgb(h)`: `#rrggbb` (the `#` optional, either case) as three 0..1 components; `None` for anything else
pub fn hex_to_rgb(h: &str) -> Option<[f64; 3]> {
    let s = h.strip_prefix('#').unwrap_or(h);
    if s.len() != 6 || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let c = |i: usize| s.get(i..i + 2).and_then(|t| u8::from_str_radix(t, 16).ok()).map(|v| f64::from(v) / 255.0);
    Some([c(0)?, c(2)?, c(4)?])
}
/// `round(v, 3)` of model-write.js (−0 → 0)
fn round3(v: f64) -> f64 {
    let r = js::round(v * 1000.0) / 1000.0;
    if r == 0.0 { 0.0 } else { r }
}
/// `packPoints(w, pts)`: `x,y;x,y…` in the file's unit (`unit_mm` = mm per file unit), 3 decimals
pub fn pack_points(pts: &[[f64; 2]], unit_mm: f64) -> String {
    pts.iter()
        .map(|p| format!("{},{}", js::num_str(round3(p[0] / unit_mm)), js::num_str(round3(p[1] / unit_mm))))
        .collect::<Vec<_>>()
        .join(";")
}

/// A region's quantities as the schedule reads them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RgQuantities {
    /// m², plan
    pub area: f64,
    /// m², on the slope
    pub area3d: Option<f64>,
    /// m³
    pub volume: f64,
}
/// `rgQuantities(w, rg)`: `found` = the `(Name, value)` of the quantities in the region's `Qto_TerrainRegionQuantities` set (the hand
/// figure, from the outline and `depth` in mm, where there is none yet)
pub fn rg_quantities(found: &[(String, f64)], points: &[[f64; 2]], depth: f64) -> RgQuantities {
    let (mut area, mut area3d, mut volume): (Option<f64>, Option<f64>, Option<f64>) = (None, None, None);
    for (n, v) in found {
        match n.as_str() {
            "GrossArea" => area = Some(*v),
            "SurfaceArea" => area3d = Some(*v),
            "Volume" => volume = Some(*v),
            _ => {}
        }
    }
    let mut a = 0.0;
    for i in 0..points.len() {
        let b = points[(i + 1) % points.len()];
        a += points[i][0] * b[1] - b[0] * points[i][1];
    }
    let plan = a.abs() / 2.0 / 1e6;
    RgQuantities { area: area.unwrap_or(plan), area3d, volume: volume.unwrap_or(plan * depth / 1000.0) }
}

/// A ground triangle: three points and whether it faces up.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tri {
    pub p: [Pt; 3],
    pub up: bool,
}
/// `uppermost(tris)`: the upward triangles with no other upward triangle above their middle (found through a grid of cells); all of
/// `tris` when none faces up
pub fn uppermost(tris: &[Tri]) -> Vec<Tri> {
    let ups: Vec<&Tri> = tris.iter().filter(|t| t.up).collect();
    if ups.is_empty() {
        return tris.to_vec();
    }
    let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for t in &ups {
        for q in &t.p {
            x0 = js::min(x0, q.x);
            x1 = js::max(x1, q.x);
            y0 = js::min(y0, q.y);
            y1 = js::max(y1, q.y);
        }
    }
    let cell = js::max(1.0, ((x1 - x0) * (y1 - y0) / ups.len() as f64).sqrt() * 2.0);
    let at = |v: f64, o: f64| ((v - o) / cell).floor();
    let key = |a: f64, b: f64| ((a + 0.0).to_bits(), (b + 0.0).to_bits());
    let mut grid: HashMap<(u64, u64), Vec<usize>> = HashMap::new();
    for (n, t) in ups.iter().enumerate() {
        let mn = |f: fn(&Pt) -> f64| js::min(js::min(f(&t.p[0]), f(&t.p[1])), f(&t.p[2]));
        let mx = |f: fn(&Pt) -> f64| js::max(js::max(f(&t.p[0]), f(&t.p[1])), f(&t.p[2]));
        let (i0, i1) = (at(mn(|q| q.x), x0), at(mx(|q| q.x), x0));
        let (j0, j1) = (at(mn(|q| q.y), y0), at(mx(|q| q.y), y0));
        if !(i0.is_finite() && i1.is_finite() && j0.is_finite() && j1.is_finite()) {
            continue;
        }
        let mut i = i0;
        while i <= i1 {
            let mut j = j0;
            while j <= j1 {
                grid.entry(key(i, j)).or_default().push(n);
                j += 1.0;
            }
            i += 1.0;
        }
    }
    let mut out = Vec::new();
    for (n, t) in ups.iter().enumerate() {
        let x = (t.p[0].x + t.p[1].x + t.p[2].x) / 3.0;
        let y = (t.p[0].y + t.p[1].y + t.p[2].y) / 3.0;
        let z = (t.p[0].z + t.p[1].z + t.p[2].z) / 3.0;
        let covered = grid.get(&key(at(x, x0), at(y, y0))).is_some_and(|list| {
            list.iter().any(|&k| {
                if k == n {
                    return false;
                }
                let Some(u) = ups.get(k) else { return false };
                let (a, b, c) = (u.p[0], u.p[1], u.p[2]);
                let d = (b.y - c.y) * (a.x - c.x) + (c.x - b.x) * (a.y - c.y);
                let l1 = ((b.y - c.y) * (x - c.x) + (c.x - b.x) * (y - c.y)) / d;
                let l2 = ((c.y - a.y) * (x - c.x) + (a.x - c.x) * (y - c.y)) / d;
                let l3 = 1.0 - l1 - l2;
                l1 >= -1e-9 && l2 >= -1e-9 && l3 >= -1e-9 && l1 * a.z + l2 * b.z + l3 * c.z > z + 0.5
            })
        });
        if !covered {
            out.push(**t);
        }
    }
    out
}
