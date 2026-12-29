//! solids-shape.js: the flat and solid geometry of a free Solid (MW.1658). No model. An outline is [[u, v, bulge]…] in the plane's own axes (mm), one
//! closed loop; a bulge is tan(angle / 4) of the arc to the next point (+ counter-clockwise), 0 = straight. A circle is two half-circle arcs
//! ([`circle_outline`]).

use cc_io_ifc::geo::tri::triangulate;

use crate::draw::cutters_model::poly_problem;
use crate::draw::m;
use crate::family_model::arc_points;

pub const MAX_TAPER: f64 = 80.0;
const D2R: f64 = std::f64::consts::PI / 180.0;

/// One corner of an outline: u, v and the bulge of the arc to the next corner (0 = straight).
pub type Pt = [f64; 3];
pub type Ring = Vec<[f64; 2]>;

/// A closed mesh: positions (x, y, z flat) and triangle indices.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct SolidMesh {
    pub positions: Vec<f64>,
    pub indices: Vec<usize>,
}

/// `ringArea(ring)`: signed, positive counter-clockwise
pub fn ring_area(ring: &[[f64; 2]]) -> f64 {
    let mut a = 0.0;
    for (i, p) in ring.iter().enumerate() {
        let q = ring[(i + 1) % ring.len()];
        a += p[0] * q[1] - q[0] * p[1];
    }
    a / 2.0
}
/// `circleOutline(c, r)`
pub fn circle_outline(c: [f64; 2], r: f64) -> Vec<Pt> {
    vec![[c[0] - r, c[1], 1.0], [c[0] + r, c[1], 1.0]]
}
/// `outlineRing(outline)`: counter-clockwise, arcs as chords
pub fn outline_ring(outline: &[Pt]) -> Ring {
    let mut out: Ring = Vec::new();
    for (i, a) in outline.iter().enumerate() {
        let b = outline[(i + 1) % outline.len()];
        out.push([a[0], a[1]]);
        if a[2] != 0.0 && !a[2].is_nan() {
            for q in arc_points([a[0], a[1]], [b[0], b[1]], a[2]) {
                out.push([q[0], q[1]]);
            }
        }
    }
    let n = out.len();
    let mut clean: Ring = out
        .iter()
        .enumerate()
        .filter(|(i, p)| m::hypot(p[0] - out[(i + 1) % n][0], p[1] - out[(i + 1) % n][1]) > 0.01)
        .map(|(_, p)| *p)
        .collect();
    let mut i = 0;
    while i < clean.len() && clean.len() > 3 {
        // points on a straight run go: a cap would skip them and leave the mesh open
        let k = clean.len();
        let (a, b, c) = (clean[(i + k - 1) % k], clean[i], clean[(i + 1) % k]);
        if ((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])).abs() <= 1e-7 * m::hypot(c[0] - a[0], c[1] - a[1]) {
            clean.remove(i);
        } else {
            i += 1;
        }
    }
    if ring_area(&clean) < 0.0 {
        clean.reverse();
    }
    clean
}
/// `outlineProblem(outline)`: '' | 'few' | 'cross' | 'small'
pub fn outline_problem(outline: &[Pt]) -> &'static str {
    if outline.len() < 2 || (outline.len() == 2 && !outline.iter().any(|p| p[2] != 0.0 && !p[2].is_nan())) {
        return "few";
    }
    if !outline.iter().all(|p| p[0].is_finite() && p[1].is_finite()) {
        return "few";
    }
    poly_problem(&outline_ring(outline)).unwrap_or("")
}
/// `offsetRing(ring, d)`: the outline moved d inward (negative = outward), or None where it would cross itself or vanish
pub fn offset_ring(ring: &[[f64; 2]], d: f64) -> Option<Ring> {
    if d == 0.0 || d.is_nan() {
        return Some(ring.to_vec());
    }
    let n = ring.len();
    let mut lines: Vec<([f64; 2], [f64; 2])> = Vec::new();
    for i in 0..n {
        let (a, b) = (ring[i], ring[(i + 1) % n]);
        let l = m::hypot(b[0] - a[0], b[1] - a[1]);
        let (ux, uy) = ((b[0] - a[0]) / l, (b[1] - a[1]) / l);
        lines.push(([a[0] - uy * d, a[1] + ux * d], [ux, uy])); // the left of a counter-clockwise edge is inside
    }
    let mut out: Ring = Vec::new();
    for i in 0..n {
        let (l0, l1) = (lines[(i + n - 1) % n], lines[i]);
        let den = l0.1[0] * l1.1[1] - l0.1[1] * l1.1[0];
        if den.abs() < 1e-9 {
            out.push([l1.0[0], l1.0[1]]);
            continue;
        }
        let t = ((l1.0[0] - l0.0[0]) * l1.1[1] - (l1.0[1] - l0.0[1]) * l1.1[0]) / den;
        out.push([l0.0[0] + l0.1[0] * t, l0.0[1] + l0.1[1] * t]);
    }
    for i in 0..n {
        // no edge may turn round or close up
        let (a, b, u) = (out[i], out[(i + 1) % n], lines[i].1);
        if (b[0] - a[0]) * u[0] + (b[1] - a[1]) * u[1] < 0.01 {
            return None;
        }
    }
    if poly_problem(&out) == Some("cross") || !(ring_area(&out) > 1.0) {
        return None;
    }
    Some(out)
}
/// `maxTaper(ring, reach)`: the largest taper angle (degrees, floored to 0.1) that still works over `reach` mm
pub fn max_taper(ring: &[[f64; 2]], reach: f64) -> f64 {
    if !(reach > 0.0) {
        return MAX_TAPER;
    }
    let (mut lo, mut hi) = (0.0, MAX_TAPER);
    if offset_ring(ring, reach * m::tan(hi * D2R)).is_some() {
        return MAX_TAPER;
    }
    for _ in 0..30 {
        let mid = (lo + hi) / 2.0;
        if offset_ring(ring, reach * m::tan(mid * D2R)).is_some() {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    (lo * 10.0).floor() / 10.0
}
/// `extrudeMesh(ring, d1, d2, taper)`: a closed mesh, outward, z from -d2 to +d1; taper narrows away from z = 0
pub fn extrude_mesh(ring: &[[f64; 2]], d1: f64, d2: f64, taper: f64) -> Option<SolidMesh> {
    let k = m::tan(taper * D2R);
    let mut levels: Vec<f64> = Vec::new();
    if d2 > 0.01 {
        levels.push(-d2);
    }
    if !(d2 > 0.01) || (k != 0.0 && !k.is_nan() && d1 > 0.01) {
        levels.push(0.0);
    }
    if d1 > 0.01 {
        levels.push(d1);
    }
    let rings: Vec<Option<Ring>> = levels.iter().map(|z| offset_ring(ring, z.abs() * k)).collect();
    if levels.len() < 2 || rings.iter().any(Option::is_none) {
        return None;
    }
    let rings: Vec<Ring> = rings.into_iter().flatten().collect();
    let n = ring.len();
    let mut mesh = SolidMesh::default();
    for (i, r) in rings.iter().enumerate() {
        for p in r {
            mesh.positions.extend_from_slice(&[p[0], p[1], levels[i]]);
        }
    }
    let mut cap = |r: &Ring, level: usize, up: bool| {
        let t = triangulate(r, &[]);
        let mut i = 0;
        while i + 2 < t.len() {
            let (b, c) = if up { (t[i + 1], t[i + 2]) } else { (t[i + 2], t[i + 1]) };
            mesh.indices.extend_from_slice(&[level * n + t[i], level * n + b, level * n + c]);
            i += 3;
        }
    };
    cap(&rings[0], 0, false);
    cap(&rings[rings.len() - 1], rings.len() - 1, true);
    for l in 0..rings.len() - 1 {
        for i in 0..n {
            let j = (i + 1) % n;
            let (a, b, c, d) = (l * n + i, l * n + j, (l + 1) * n + j, (l + 1) * n + i);
            mesh.indices.extend_from_slice(&[a, b, c, a, c, d]);
        }
    }
    Some(mesh)
}
/// `meshVolume(mesh)`: signed
pub fn mesh_volume(mesh: &SolidMesh) -> f64 {
    let p = &mesh.positions;
    let at = |i: usize| [p[3 * i], p[3 * i + 1], p[3 * i + 2]];
    let mut v = 0.0;
    let mut t = 0;
    while t + 2 < mesh.indices.len() {
        let (a, b, c) = (at(mesh.indices[t]), at(mesh.indices[t + 1]), at(mesh.indices[t + 2]));
        v += (a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0]) + a[2] * (b[0] * c[1] - b[1] * c[0])) / 6.0;
        t += 3;
    }
    v
}
/// Signed distance of p from the axis [u0, v0, u1, v1] (+ to its left).
fn off(p: [f64; 2], a: [f64; 4]) -> f64 {
    ((a[2] - a[0]) * (p[1] - a[1]) - (a[3] - a[1]) * (p[0] - a[0])) / m::hypot(a[2] - a[0], a[3] - a[1])
}
/// `axisSide(ring, axis)`: 1 | -1 | 0 (on both sides)
pub fn axis_side(ring: &[[f64; 2]], axis: Option<[f64; 4]>) -> i32 {
    let Some(axis) = axis else { return 0 };
    if !(m::hypot(axis[2] - axis[0], axis[3] - axis[1]) > 0.5) {
        return 0;
    }
    let (mut pos, mut neg) = (0, 0);
    for p in ring {
        let s = off(*p, axis);
        if s > 0.01 {
            pos += 1;
        } else if s < -0.01 {
            neg += 1;
        }
    }
    if pos > 0 && neg > 0 {
        0
    } else if pos > 0 {
        1
    } else if neg > 0 {
        -1
    } else {
        0
    }
}
/// `turnVolume(ring, axis, angle)` (Pappus)
pub fn turn_volume(ring: &[[f64; 2]], axis: [f64; 4], angle: f64) -> f64 {
    let a = ring_area(ring);
    let (mut cx, mut cy) = (0.0, 0.0);
    for (i, p) in ring.iter().enumerate() {
        let q = ring[(i + 1) % ring.len()];
        let f = p[0] * q[1] - q[0] * p[1];
        cx += (p[0] + q[0]) * f;
        cy += (p[1] + q[1]) * f;
    }
    a.abs() * off([cx / (6.0 * a), cy / (6.0 * a)], axis).abs() * angle * D2R
}
