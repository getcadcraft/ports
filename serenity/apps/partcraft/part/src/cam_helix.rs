//! cam-helix.js — a helix as helical arcs on a toolpath (MW.1752). It reads cam-offset.js and writes into the [`Path`]
//! it is given, so a post sees ordinary G2/G3 moves with Z.

use crate::cam_offset as o;
use crate::cam_paths::Path;

const TAU: f64 = 2.0 * std::f64::consts::PI;

/// `feedAtCentre(edgeFeed, rho, cutterR, inside)`: the feed of the tool's centre for a wanted feed at the cutting edge.
/// `rho` is the radius of the centre's circle, `inside` = the edge works outward (a bore) rather than inward (a boss).
pub fn feed_at_centre(edge_feed: f64, rho: f64, cutter_r: f64, inside: bool) -> f64 {
    let contact = if inside { rho + cutter_r } else { rho - cutter_r };
    if contact > 1e-6 && rho > 1e-9 { (edge_feed * rho) / contact } else { edge_feed }
}

/// What `helix` takes (`{ c, r, z0, z1, turns = 1, ccw = true, f, a0 = 0 }`).
#[derive(Clone, Copy, Debug)]
pub struct Helix {
    pub c: [f64; 2],
    pub r: f64,
    pub z0: f64,
    pub z1: f64,
    pub turns: f64,
    pub ccw: bool,
    pub f: f64,
    pub a0: f64,
}

/// `helix(P, {...})`: one circle or helix about c at radius r from angle a0, `turns` turns, while Z goes evenly from
/// z0 to z1. → the angle it ends at.
pub fn helix(pa: &mut Path, h: &Helix) -> f64 {
    if !(h.turns > 1e-9) || !(h.r > 1e-9) {
        return h.a0;
    }
    let n = crate::js::max(1.0, (h.turns - 1e-9).ceil()) as usize;
    let dir = if h.ccw { 1.0 } else { -1.0 };
    for i in 0..n {
        let u0 = i as f64;
        let u1 = crate::js::min(h.turns, u0 + 1.0);
        let arc = o::arc(h.c, h.r, h.a0 + dir * TAU * u0, dir * TAU * (u1 - u0), None, None);
        pa.prim(&arc, h.z0 + ((h.z1 - h.z0) * u0) / h.turns, h.z0 + ((h.z1 - h.z0) * u1) / h.turns, h.f);
    }
    h.a0 + dir * TAU * h.turns
}

/// `onCircle(c, r, a)`: the point of the circle about c at radius r and angle a.
pub fn on_circle(c: [f64; 2], r: f64, a: f64) -> [f64; 2] {
    [c[0] + r * a.cos(), c[1] + r * a.sin()]
}
