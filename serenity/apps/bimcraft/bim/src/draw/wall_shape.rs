//! wall-shape.js, the pure part: the base of a wall on the ground (MW.516): `GROUND_STEP` and `groundBottom`.
//!
//! Not here: everything else of wall-shape.js (`readShape`, `attachedTop`, `roofUnderOf`, `attachChoices`, `bodyFor`, `planOutline`,
//! `readWallOpenings`, `putOpening`, the wall opening commands, `setWallShape*`, `readBaseOnGround`, `setWallBaseOnGround`,
//! `rebuildWallBasesOnGround`, `attachTargets`, `withShapeCopies`): see the ledger. They stand on walls/shape.js (`parseShape`,
//! `checkProfile`, `cutOutline`), roof-outline.js, res-roof.js, model-slabs.js `readDerived`/`storeyLoops`, model-rooms.js, opening-heads.js,
//! head-body.js, res-terrain.js `groundLookup`, the 0.17 model-openings.js and model-ops.js `op`, none of which is in the tree.

use crate::draw::m::{self, V2};

/// The step of a stepped base (mm; 8 in. in an imperial project, the footing's step)
pub const GROUND_STEP: f64 = 200.0;
pub const OPENING_PSET: &str = "CadCraft_Opening";
pub const WALL_OPENING: &str = "wallopening";

/// `groundBottom(wall, ground, step)`: the wall's bottom line on the ground: for each `step` length the lowest finished ground along it, as
/// mm above the wall's base (negative = below), level across the step and a jump to the next. `ground(x, y)` is the ground height at a point
/// of the wall's own plan frame (None = no ground there). None where the wall has no ground under it.
pub fn ground_bottom(
    a: V2,
    b: V2,
    len: f64,
    base_offset: f64,
    ground: &dyn Fn(f64, f64) -> Option<f64>,
    step: f64,
) -> Option<Vec<[f64; 2]>> {
    let l = len;
    let u = [(b[0] - a[0]) / l, (b[1] - a[1]) / l];
    let n_f = m::max(1.0, (l / step - 1e-9).ceil());
    if !n_f.is_finite() || n_f > 1e6 {
        return None;
    }
    let n = n_f as usize;
    let mut zs: Vec<Option<f64>> = Vec::with_capacity(n);
    for i in 0..n {
        let s0 = i as f64 * step;
        let s1 = m::min(l, (i as f64 + 1.0) * step);
        let k = m::max(2.0, ((s1 - s0) / 50.0).ceil());
        let k_n = if k.is_finite() && k <= 1e6 { k as usize } else { return None };
        let mut lo = f64::INFINITY;
        for j in 0..=k_n {
            let s = s0 + (s1 - s0) * j as f64 / k;
            if let Some(g) = ground(a[0] + u[0] * s, a[1] + u[1] * s)
                && g < lo
            {
                lo = g;
            }
        }
        zs.push(if lo.is_finite() { Some(crate::js::round((lo - base_offset) * 10.0) / 10.0) } else { None });
    }
    let mut last = zs.iter().find_map(|z| *z)?;
    for z in &mut zs {
        match z {
            None => *z = Some(last),
            Some(v) => last = *v,
        }
    }
    let mut out: Vec<[f64; 2]> = Vec::new();
    for (i, z) in zs.iter().enumerate() {
        let z = (*z)?;
        let a0 = if i > 0 { m::min(l, i as f64 * step + 0.5) } else { 0.0 };
        let b0 = m::min(l, (i as f64 + 1.0) * step);
        if let Some(prev) = out.last_mut()
            && prev[1] == z
        {
            *prev = [b0, z];
            continue;
        }
        if a0 >= b0 {
            continue;
        }
        out.push([a0, z]);
        out.push([b0, z]);
    }
    for i in 1..out.len() {
        if out[i][0] <= out[i - 1][0] {
            out[i][0] = out[i - 1][0] + 0.25;
        }
    }
    if out.len() >= 2 { Some(out) } else { None }
}
