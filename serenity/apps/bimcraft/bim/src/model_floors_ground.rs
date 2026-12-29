//! model-floors.js (BimCraft 0.17.0), the parts of a drawn floor that are numbers: where the ground is read under an outline
//! (`groundSamples`), the ground height an outline asks for (`groundUnder`: high, low or mid), the gap under the lowest corner
//! (`gapUnderCorner`, given the ground lookup), and the edge faces of a raised or sunk area (`edgeBands`). The reading and writing
//! of a drawn floor (`readDrawnFloors`, `writeFloorShape`, …) is `model_floors.rs` and the ops of `model-floors.js` that need
//! floor frames, floor shapes and element types are not here.

use cc_io_ifc::jsmath::{hypot2, max, min};

pub const GROUND_MEASURES: [&str; 3] = ["high", "low", "mid"];
const SAMPLE_STEP: f64 = 500.0;
const SAMPLE_MOST: usize = 400;

type P2 = [f64; 2];

/// `inPoly(p, poly)` of model-floors.js (even-odd).
fn in_poly(p: P2, poly: &[P2]) -> bool {
    let mut c = false;
    let n = poly.len();
    let mut j = n.wrapping_sub(1);
    for i in 0..n {
        let (Some(a), Some(b)) = (poly.get(i), poly.get(j)) else { continue };
        if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0] {
            c = !c;
        }
        j = i;
    }
    c
}

fn centroid(p: &[P2]) -> Option<P2> {
    let (mut a, mut x, mut y) = (0.0, 0.0, 0.0);
    for (i, q) in p.iter().enumerate() {
        let r = p.get((i + 1) % p.len())?;
        let k = q[0] * r[1] - r[0] * q[1];
        a += k;
        x += (q[0] + r[0]) * k;
        y += (q[1] + r[1]) * k;
    }
    if a != 0.0 && !a.is_nan() { Some([x / (3.0 * a), y / (3.0 * a)]) } else { p.first().copied() }
}

/// `groundSamples(points)`: the corners, the edge middles and a grid about 500 mm apart inside, 400 points at most.
pub fn ground_samples(points: &[P2]) -> Vec<P2> {
    let mut out: Vec<P2> = points.to_vec();
    for (i, a) in points.iter().enumerate() {
        if let Some(b) = points.get((i + 1) % points.len()) {
            out.push([(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0]);
        }
    }
    let fold = |f: fn(f64, f64) -> f64, k: usize, init: f64| points.iter().map(|p| p[k]).fold(init, f);
    let (x0, x1, y0, y1) =
        (fold(min, 0, f64::INFINITY), fold(max, 0, f64::NEG_INFINITY), fold(min, 1, f64::INFINITY), fold(max, 1, f64::NEG_INFINITY));
    let room = max(1.0, SAMPLE_MOST as f64 - out.len() as f64);
    let mut step = SAMPLE_STEP;
    while (((x1 - x0) / step).floor() + 1.0) * (((y1 - y0) / step).floor() + 1.0) > room {
        step *= 1.2;
    }
    let mut x = x0 + step / 2.0;
    while x < x1 {
        let mut y = y0 + step / 2.0;
        while y < y1 {
            if in_poly([x, y], points) {
                out.push([x, y]);
            }
            y += step;
        }
        x += step;
    }
    out.truncate(SAMPLE_MOST);
    out
}

/// `groundUnder(points, measure, ground)`: the ground height under an outline as `measure` asks ('high' | 'low' | 'mid'); None where no
/// sample found ground. `ground(x, y)` is the lookup (None outside the ground).
pub fn ground_under(points: &[P2], measure: &str, ground: &dyn Fn(f64, f64) -> Option<f64>) -> Option<f64> {
    let hit: Vec<(P2, f64)> =
        ground_samples(points).into_iter().filter_map(|p| ground(p[0], p[1]).filter(|z| z.is_finite()).map(|z| (p, z))).collect();
    if hit.is_empty() {
        return None;
    }
    let zs = || hit.iter().map(|x| x.1);
    if measure == "low" {
        return Some(zs().fold(f64::INFINITY, min));
    }
    if measure != "mid" {
        return Some(zs().fold(f64::NEG_INFINITY, max));
    }
    let c = centroid(points)?;
    if let Some(at) = ground(c[0], c[1]).filter(|z| z.is_finite()) {
        return Some(at);
    }
    // the nearest sample (the first of two equally near)
    let mut best = *hit.first()?;
    for h in hit.iter().skip(1) {
        if hypot2(best.0[0] - c[0], best.0[1] - c[1]) > hypot2(h.0[0] - c[0], h.0[1] - c[1]) {
            best = *h;
        }
    }
    Some(best.1)
}

/// A raised or sunk area's heights (`fa`): the host's top and bottom (mm).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FloorArea {
    pub host_top: f64,
    pub host_bottom: f64,
}

/// `edgeBands(f)`: `[[z0, z1]…]` bands between the two floors (the edge faces of a raised or sunk area); empty for a plain floor.
pub fn edge_bands(fa: Option<&FloorArea>, offset: f64, thickness: f64) -> Vec<[f64; 2]> {
    let Some(fa) = fa else { return vec![] };
    let (ab, at) = (offset - thickness, offset);
    let mut out = Vec::new();
    if ab - fa.host_bottom > 0.5 {
        out.push([fa.host_bottom, ab]); // raised: the side from the floor's underside up to the area's
    }
    if fa.host_top - at > 0.5 {
        out.push([at, fa.host_top]); // sunk: the pit's side from the area's surface up to the floor's
    }
    out
}

/// `gapUnderCorner(w, f)` with the ground lookup given (None: no ground): how far the ground lies below the underside at the corner
/// where it is lowest (negative: the floor is that far in the ground); None outside the ground.
pub fn gap_under_corner(ground: Option<&dyn Fn(f64, f64) -> Option<f64>>, points: &[P2], offset: f64, thickness: f64) -> Option<f64> {
    let ground = ground?;
    let zs: Vec<f64> = points.iter().filter_map(|p| ground(p[0], p[1]).filter(|z| z.is_finite())).collect();
    if zs.is_empty() { None } else { Some(offset - thickness - zs.iter().copied().fold(f64::INFINITY, min)) }
}
