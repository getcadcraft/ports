//! site3d-solar.js and site3d-pit.js (0.17.0): ground PV tables and open pits in the 3D view. Geometry only.
//!
//! - [`solar_mesh`] (0.8 EG.15): one flat-shaded panel (two triangles, both faces) per table on its own tilted plane, and a pile under
//!   each lower corner down to the ground. Owner = the array.
//! - [`pit_mesh`] / [`pit_lines`] (0.8 EG.27): the haul ramp as a road-wide ribbon on the walls, each bench's rim as segment pairs.

use crate::js::JsHypot;
use serde_json::Value;

use crate::js::arr;
use crate::site3d_clip::Sink;
use crate::site3d_landscape::{Owner, rgb_of};

/// `SOLAR_COLORS`.
pub const SOLAR_COLORS: [(&str, &str); 3] = [("panel", "#1f3a6e"), ("back", "#8d939c"), ("pile", "#6b6f76")];
/// `MAX_TABLES_3D`.
pub const MAX_TABLES_3D: usize = 6000;
/// `PIT_COLORS`.
pub const PIT_COLORS: [(&str, &str); 2] = [("ramp", "#d9730d"), ("bench", "#4a3b2a")];
const RAMP: [f64; 3] = [0.85, 0.45, 0.1];

type LFn<'a> = &'a dyn Fn(f64, f64, f64) -> [f64; 3];

fn nf(v: Option<&Value>) -> f64 {
    v.and_then(Value::as_f64).unwrap_or(f64::NAN)
}
fn p3(v: Option<&Value>) -> [f64; 3] {
    [nf(v.and_then(|c| c.get(0))), nf(v.and_then(|c| c.get(1))), nf(v.and_then(|c| c.get(2)))]
}

fn tri(b: &mut dyn Sink, a: [f64; 3], bb: [f64; 3], c: [f64; 3], col: [f64; 3], flip: bool) {
    let (mut bb, mut c) = (bb, c);
    let (ux, uy, uz) = (bb[0] - a[0], bb[1] - a[1], bb[2] - a[2]);
    let (vx, vy, vz) = (c[0] - a[0], c[1] - a[1], c[2] - a[2]);
    let (mut nx, mut ny, mut nz) = (uy * vz - uz * vy, uz * vx - ux * vz, ux * vy - uy * vx);
    let l = crate::js::hypot3(nx, ny, nz);
    if !(l > 1e-12) {
        return;
    }
    if flip {
        nx = -nx;
        ny = -ny;
        nz = -nz;
        std::mem::swap(&mut bb, &mut c);
    }
    let n = [nx / l, ny / l, nz / l];
    let (i0, i1, i2) = (b.vert(a, n, col), b.vert(bb, n, col), b.vert(c, n, col));
    b.tri(i0, i1, i2);
}

/// `solarMesh(B, list, L, groundAt)` → the number of tables drawn. `list`: `[{ id, name, plan: { tables: [{ corners }] } }]`.
pub fn solar_mesh(b: &mut dyn Sink, list: &[Value], l: LFn, ground_at: Option<&dyn Fn(f64, f64) -> Option<f64>>) -> usize {
    let hex = |k: &str| SOLAR_COLORS.iter().find(|(n, _)| *n == k).map_or("", |(_, v)| *v);
    let (panel, back, pile) = (rgb_of(hex("panel")), rgb_of(hex("back")), rgb_of(hex("pile")));
    let mut n = 0;
    for a in list {
        b.owner(Owner { kind: "solar".into(), id: a.get("id").cloned(), name: a.get("name").cloned() });
        for tb in arr(a.get("plan").and_then(|p| p.get("tables"))) {
            if n >= MAX_TABLES_3D {
                return n;
            }
            let corners = arr(tb.get("corners"));
            let pts: Vec<[f64; 3]> = corners.iter().map(|c| p3(Some(c))).map(|c| l(c[0], c[1], c[2])).collect();
            let (Some(&p0), Some(&p1), Some(&p2), Some(&p3_)) = (pts.first(), pts.get(1), pts.get(2), pts.get(3)) else { continue };
            tri(b, p0, p1, p2, panel, false);
            tri(b, p0, p2, p3_, panel, false);
            tri(b, p0, p2, p1, back, false);
            tri(b, p0, p3_, p2, back, false);
            // piles: a thin post under each lower corner, to the ground when it is known
            if let Some(g) = ground_at {
                for c in corners.iter().take(2).map(|c| p3(Some(c))) {
                    let Some(z) = g(c[0], c[1]).filter(|z| z.is_finite()) else { continue };
                    if c[2] - z < 1e-3 {
                        continue;
                    }
                    let d = 0.08;
                    let (a0, a1, b0, b1) = (l(c[0] - d, c[1], c[2]), l(c[0] + d, c[1], c[2]), l(c[0] - d, c[1], z), l(c[0] + d, c[1], z));
                    tri(b, a0, b0, b1, pile, false);
                    tri(b, a0, b1, a1, pile, false);
                    tri(b, a0, b1, b0, pile, false);
                    tri(b, a0, a1, b1, pile, false);
                }
            }
            n += 1;
        }
    }
    n
}

/// `pitMesh(B, list, L)` → the number of ribbons drawn. `list`: `[{ id, name, road: { pts: [[x, y, z]], width } | null, benches }]`.
pub fn pit_mesh(b: &mut dyn Sink, list: &[Value], l: LFn) -> usize {
    let mut n = 0;
    for pit in list {
        let Some(r) = pit.get("road").filter(|r| r.is_object()) else { continue };
        let pts: Vec<[f64; 3]> = arr(r.get("pts")).iter().map(|p| p3(Some(p))).collect();
        if pts.len() < 2 {
            continue;
        }
        b.owner(Owner { kind: "pit".into(), id: pit.get("id").cloned(), name: pit.get("name").cloned() });
        let width = {
            let w = crate::js::number(r.get("width"));
            if w == 0.0 || w.is_nan() { 0.0 } else { w }
        };
        let h = width / 2.0;
        if !(h > 0.0) {
            continue;
        }
        let side: Vec<[f64; 2]> = (0..pts.len())
            .map(|i| {
                let a = pts.get(i.saturating_sub(1)).copied().unwrap_or([0.0; 3]);
                let bb = pts.get((i + 1).min(pts.len() - 1)).copied().unwrap_or([0.0; 3]);
                let (dx, dy) = (bb[0] - a[0], bb[1] - a[1]);
                let len = dx.hypot2(dy);
                let len = if len != 0.0 && !len.is_nan() { len } else { 1.0 };
                [-dy / len * h, dx / len * h]
            })
            .collect();
        for i in 0..pts.len() - 1 {
            let (Some(a), Some(bb), Some(sa), Some(sb)) = (pts.get(i), pts.get(i + 1), side.get(i), side.get(i + 1)) else { continue };
            let lift = 0.02 * (if width != 0.0 { width } else { 1.0 });
            let q = [
                l(a[0] + sa[0], a[1] + sa[1], a[2] + lift),
                l(a[0] - sa[0], a[1] - sa[1], a[2] + lift),
                l(bb[0] - sb[0], bb[1] - sb[1], bb[2] + lift),
                l(bb[0] + sb[0], bb[1] + sb[1], bb[2] + lift),
            ];
            let v: Vec<u32> = q.iter().map(|p| b.vert(*p, [0.0, 0.0, 1.0], RAMP)).collect();
            if let [v0, v1, v2, v3] = v[..] {
                b.tri(v0, v1, v2);
                b.tri(v0, v2, v3);
                b.tri(v0, v2, v1);
                b.tri(v0, v3, v2);
            }
        }
        n += 1;
    }
    n
}

/// `pitLines(list, L)`: the bench rims as segment pairs (a Float32Array in the JS).
pub fn pit_lines(list: &[Value], l: LFn) -> Vec<f32> {
    let mut out: Vec<f64> = Vec::new();
    for pit in list {
        for bn in arr(pit.get("benches")) {
            let z = nf(bn.get("z"));
            for lp in arr(bn.get("loops")) {
                let ring = arr(Some(lp));
                for (i, p) in ring.iter().enumerate() {
                    let Some(q) = ring.get((i + 1) % ring.len()) else { continue };
                    let (px, py, qx, qy) = (nf(p.get(0)), nf(p.get(1)), nf(q.get(0)), nf(q.get(1)));
                    out.extend_from_slice(&l(px, py, z));
                    out.extend_from_slice(&l(qx, qy, z));
                }
            }
        }
    }
    out.iter().map(|x| *x as f32).collect()
}
