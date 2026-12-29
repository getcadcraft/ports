//! cutters-model.js, the parts that are rules and numbers (no meshes, no IFC): the frame of a cutting solid, the sleeve preset, the outline
//! and corners of a solid, the text form of an outline and the check of a cutter spec before it is written.
//!
//! Not here (they stand on meshes: `worldTris`, geo-bool.js `boolean`, geo-mesh.js `Mesh`, cutters-shape.js and cutters-solid.js, none of
//! which is in the tree): `readCutters`, `candidatesOf`, `touchedBy`, `addCutter`, `changeCutter`, `removeCutters`, `meets`, `syncCutters`,
//! `cutVolumes`, `wrapMass` and the rest of the file.

use crate::api::{JsErr, R};
use crate::draw::m;
use crate::util::{M4, apply4};

pub const CUTTER_PSET: &str = "CadCraft_Cutter";
pub const CUTTER_OPEN_PSET: &str = "CadCraft_CutterOpening";
pub const CUTTER_TYPE: &str = "CadCraft.CuttingSolid";
pub const CUTTER_MASS_PSET: &str = "CadCraft_CutterMass";
pub const DEDUCT_PSET: &str = "CadCraft_CutterDeduct";
pub const MODES: [&str; 3] = ["cut", "keep", "add"];
/// The sleeve preset: the gap left round a pipe or duct (mm).
pub const SLEEVE_CLEARANCE: f64 = 25.0;
pub const SHAPES: [&str; 4] = ["box", "cylinder", "outline", "solid"];
/// What a cutter "from a solid" can be made of: masses and imported or library solids, never walls, floors or roofs.
pub const SOURCE_CLASSES: [&str; 3] = ["IFCBUILDINGELEMENTPROXY", "IFCFURNITURE", "IFCFURNISHINGELEMENT"];

/// `frameOf(origin, angles)`: rotation about X, then Y, then Z (degrees), as a column-major 4 x 4 with the origin (mm)
pub fn frame_of(origin: [f64; 3], angles: [f64; 3]) -> M4 {
    let d2r = std::f64::consts::PI / 180.0;
    let [ax, ay, az] = angles.map(|a| a * d2r);
    let (cx, sx, cy, sy, cz, sz) = (m::cos(ax), m::sin(ax), m::cos(ay), m::sin(ay), m::cos(az), m::sin(az));
    let r = [
        [cz * cy, cz * sy * sx - sz * cx, cz * sy * cx + sz * sx],
        [sz * cy, sz * sy * sx + cz * cx, sz * sy * cx - cz * sx],
        [-sy, cy * sx, cy * cx],
    ];
    [r[0][0], r[1][0], r[2][0], 0.0, r[0][1], r[1][1], r[2][1], 0.0, r[0][2], r[1][2], r[2][2], 0.0, origin[0], origin[1], origin[2], 1.0]
}

/// The size of a cutter as the rules take it.
#[derive(Clone, Debug, PartialEq)]
pub struct Shape {
    pub shape: String,
    pub width: f64,
    pub depth: f64,
    pub height: f64,
    pub diameter: f64,
    pub points: Vec<[f64; 2]>,
}
/// The size of a sleeve (`sleeveSize`): a diameter for a cylinder, else a width and depth.
#[derive(Clone, Debug, PartialEq)]
pub enum Sleeve {
    Diameter(f64),
    Box { width: f64, depth: f64 },
}
/// `sleeveSize(c, clearance)`: the opening for a pipe or duct of this size, the clearance left all round it (mm)
pub fn sleeve_size(c: &Shape, clearance: f64) -> Sleeve {
    if c.shape == "cylinder" {
        Sleeve::Diameter(c.diameter + 2.0 * clearance)
    } else {
        Sleeve::Box { width: c.width + 2.0 * clearance, depth: c.depth + 2.0 * clearance }
    }
}

/// `profilePoints(c)`: the solid's outline in its own X/Y (mm): a box is centred on the origin
pub fn profile_points(c: &Shape) -> Vec<[f64; 2]> {
    if c.shape == "outline" {
        return c.points.clone();
    }
    let (hw, hd) = (c.width / 2.0, c.depth / 2.0);
    vec![[-hw, -hd], [hw, -hd], [hw, hd], [-hw, hd]]
}
/// `cornersOf(c, M)` for a solid that is not "from a solid": the eight corners (a cylinder: the bounding box corners) in the world (mm)
pub fn corners_of(c: &Shape, mat: &M4) -> Vec<[f64; 3]> {
    let (xs, ys): ([f64; 2], [f64; 2]) = if c.shape == "cylinder" {
        let r = c.diameter / 2.0;
        ([-r, r], [-r, r])
    } else {
        let p = profile_points(c);
        (
            [m::min_of(p.iter().map(|q| q[0])), m::max_of(p.iter().map(|q| q[0]))],
            [m::min_of(p.iter().map(|q| q[1])), m::max_of(p.iter().map(|q| q[1]))],
        )
    };
    let mut out = Vec::new();
    for x in xs {
        for y in ys {
            for z in [0.0, c.height] {
                out.push(apply4(mat, x, y, z));
            }
        }
    }
    out
}

/// `ptsText(p)`
pub fn pts_text(p: &[[f64; 2]]) -> String {
    p.iter()
        .map(|q| {
            format!(
                "{},{}",
                crate::js::num_str(crate::draw::writer::round_d(q[0], 3)),
                crate::js::num_str(crate::draw::writer::round_d(q[1], 3))
            )
        })
        .collect::<Vec<_>>()
        .join(";")
}
/// `ptsOf(s)`
pub fn pts_of(s: &str) -> Vec<[f64; 2]> {
    s.split(';')
        .map(|x| x.split(',').map(crate::js::str_num).collect::<Vec<f64>>())
        .filter(|q| q.len() == 2 && q.iter().all(|v| v.is_finite()))
        .map(|q| [q[0], q[1]])
        .collect()
}

fn poly_area(p: &[[f64; 2]]) -> f64 {
    let mut s = 0.0;
    for i in 0..p.len() {
        let (a, b) = (p[i], p[(i + 1) % p.len()]);
        s += a[0] * b[1] - a[1] * b[0];
    }
    s / 2.0
}
fn crosses(a: [f64; 2], b: [f64; 2], c: [f64; 2], d: [f64; 2]) -> bool {
    let sign = |v: f64| {
        if v > 0.0 {
            1.0
        } else if v < 0.0 {
            -1.0
        } else {
            v
        }
    };
    let o = |p: [f64; 2], q: [f64; 2], r: [f64; 2]| sign((q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0]));
    o(a, b, c) * o(a, b, d) < 0.0 && o(c, d, a) * o(c, d, b) < 0.0
}
/// `polyProblem(points)` of spaces-geom.js: 'few' (under three corners), 'cross' (it crosses itself), 'small' (under 100 mm2), or None
pub fn poly_problem(points: &[[f64; 2]]) -> Option<&'static str> {
    if points.len() < 3 {
        return Some("few");
    }
    let n = points.len();
    for i in 0..n {
        for j in (i + 1)..n {
            if j - i <= 1 || (i == 0 && j == n - 1) {
                continue;
            }
            if crosses(points[i], points[(i + 1) % n], points[j], points[(j + 1) % n]) {
                return Some("cross");
            }
        }
    }
    if poly_area(points).abs() < 100.0 { Some("small") } else { None }
}

/// What a spec asks for, as `check(spec)` reads it (`NaN` = not a number / missing).
#[derive(Clone, Debug, PartialEq)]
pub struct Spec {
    pub shape: Option<String>,
    pub source: bool,
    pub width: f64,
    pub depth: f64,
    pub height: f64,
    pub diameter: f64,
    /// `spec.points || []`: the corners, each as the numbers of `Number(q[0])`, `Number(q[1])`
    pub points: Vec<[f64; 2]>,
}
/// `check(spec)`: the shape to make and its outline (anticlockwise), or the refusal (a catalog key)
pub fn check_spec(spec: &Spec) -> R<(String, Vec<[f64; 2]>)> {
    let refuse = |k: &str| Err(JsErr(k.to_string()));
    let shape = match &spec.shape {
        Some(s) if SHAPES.contains(&s.as_str()) => s.clone(),
        _ => "box".to_string(),
    };
    if shape == "solid" {
        if !spec.source {
            return refuse("model.err.cutter.source");
        }
        return Ok((shape, Vec::new()));
    }
    if !(spec.height > 0.0) {
        return refuse("model.err.small");
    }
    if shape == "box" && !(spec.width > 0.0 && spec.depth > 0.0) {
        return refuse("model.err.small");
    }
    if shape == "cylinder" && !(spec.diameter > 0.0) {
        return refuse("model.err.small");
    }
    let mut pts: Vec<[f64; 2]> = Vec::new();
    if shape == "outline" {
        pts = spec.points.clone();
        if poly_problem(&pts).is_some() {
            return refuse("spaces.err.outline");
        }
        if poly_area(&pts) < 0.0 {
            pts.reverse();
        }
    }
    Ok((shape, pts))
}
