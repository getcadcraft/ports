//! model-footings.js, the rules and numbers (no model, no writer): the defaults, where piles stand under a cap, the size of a cap,
//! the corners of a footing on the plan and which footing holds a point.
//!
//! Not here: `readFootings`, `readPiles`, `planAt`, `writeFooting`, `writePile`, `lowerColumnsOnto`, the `place*`, `change*` and
//! `remove*` operations and `columnsOntoFootings`; they stand on struct-types.js (`setTyping`, `sizeText`, `typeFor`, profiles),
//! model-columns.js and `model-ops.js`' `op`, none of which is in the tree (see the ledger).

use crate::draw::m;

pub const FOOTING_PSET: &str = "CadCraft_Footing";
pub const PILE_PSET: &str = "CadCraft_Pile";
pub const FOOTING_KINDS: [&str; 2] = ["pad", "pilecap"];
pub const PILE_KINDS: [&str; 2] = ["bored", "driven"];
pub const PILE_COUNTS: [i64; 8] = [0, 1, 2, 3, 4, 5, 6, 9];

/// `FOOTING_DEFAULTS`
#[derive(Clone, Debug, PartialEq)]
pub struct FootingDefaults {
    pub kind: &'static str,
    pub width: f64,
    pub length: f64,
    pub thickness: f64,
    pub angle: f64,
    pub top: f64,
    pub piles: i64,
    pub pile_dia: f64,
    pub pile_length: f64,
    pub pile_spacing: f64,
    pub pile_kind: &'static str,
}
pub const FOOTING_DEFAULTS: FootingDefaults = FootingDefaults {
    kind: "pad",
    width: 1200.0,
    length: 1200.0,
    thickness: 400.0,
    angle: 0.0,
    top: -300.0,
    piles: 4,
    pile_dia: 450.0,
    pile_length: 9000.0,
    pile_spacing: 1350.0,
    pile_kind: "bored",
};
/// `PILE_DEFAULTS`
#[derive(Clone, Debug, PartialEq)]
pub struct PileDefaults {
    pub diameter: f64,
    pub length: f64,
    pub top: f64,
    pub kind: &'static str,
}
pub const PILE_DEFAULTS: PileDefaults = PileDefaults { diameter: 450.0, length: 9000.0, top: -300.0, kind: "bored" };

/// `pileLayout(n, s)`: where n piles stand under a cap, from its centre (s = centre to centre)
pub fn pile_layout(n: f64, s: f64) -> Vec<[f64; 2]> {
    let h = s / 2.0;
    let r3 = 3f64.sqrt();
    // switch (n): only these whole numbers match (strict equality)
    if n == 1.0 {
        vec![[0.0, 0.0]]
    } else if n == 2.0 {
        vec![[-h, 0.0], [h, 0.0]]
    } else if n == 3.0 {
        vec![[0.0, s / r3], [-h, -s / (2.0 * r3)], [h, -s / (2.0 * r3)]]
    } else if n == 4.0 {
        vec![[-h, -h], [h, -h], [h, h], [-h, h]]
    } else if n == 5.0 {
        let q = s / std::f64::consts::SQRT_2;
        vec![[-q, -q], [q, -q], [q, q], [-q, q], [0.0, 0.0]]
    } else if n == 6.0 {
        vec![[-s, -h], [0.0, -h], [s, -h], [-s, h], [0.0, h], [s, h]]
    } else if n == 9.0 {
        let mut out = Vec::new();
        for y in [-s, 0.0, s] {
            for x in [-s, 0.0, s] {
                out.push([x, y]);
            }
        }
        out
    } else {
        Vec::new()
    }
}

/// `capSize(n, s, dia, edge)`: a cap that covers its piles with `edge` (150 mm) of concrete round them → (width, length)
pub fn cap_size(n: f64, s: f64, dia: f64, edge: f64) -> (f64, f64) {
    let pts = pile_layout(n, s);
    if pts.is_empty() {
        return (FOOTING_DEFAULTS.width, FOOTING_DEFAULTS.length);
    }
    let xs = pts.iter().map(|p| p[0]);
    let ys = pts.iter().map(|p| p[1]);
    (m::max_of(xs.clone()) - m::min_of(xs) + dia + 2.0 * edge, m::max_of(ys.clone()) - m::min_of(ys) + dia + 2.0 * edge)
}

/// A footing as the plan rules take it: where it is, its two sides and how it is turned (degrees).
#[derive(Clone, Debug, PartialEq)]
pub struct Footing {
    pub at: [f64; 2],
    pub width: f64,
    pub length: f64,
    pub angle: f64,
    pub top: f64,
}

fn turn(p: [f64; 2], deg: f64) -> [f64; 2] {
    // `(deg || 0)`: NaN and 0 are 0
    let deg = if deg.is_nan() { 0.0 } else { deg };
    let a = deg * std::f64::consts::PI / 180.0;
    let (c, s) = (m::cos(a), m::sin(a));
    [p[0] * c - p[1] * s, p[0] * s + p[1] * c]
}
/// `footingPoly(f)`: the four corners on the plan
pub fn footing_poly(f: &Footing) -> Vec<[f64; 2]> {
    let (hw, hl) = (f.width / 2.0, f.length / 2.0);
    [[-hw, -hl], [hw, -hl], [hw, hl], [-hw, hl]]
        .iter()
        .map(|p| {
            let q = turn(*p, f.angle);
            [f.at[0] + q[0], f.at[1] + q[1]]
        })
        .collect()
}
fn inside(f: &Footing, p: [f64; 2]) -> bool {
    let q = turn([p[0] - f.at[0], p[1] - f.at[1]], -f.angle);
    q[0].abs() <= f.width / 2.0 + 0.5 && q[1].abs() <= f.length / 2.0 + 0.5
}
/// `footingAt(list, p)`: the first footing whose rectangle holds p
pub fn footing_at<'a>(list: &'a [Footing], p: [f64; 2]) -> Option<&'a Footing> {
    list.iter().find(|f| inside(f, p))
}

/// MW.1183: `STRIP_DEFAULTS`
pub const STRIP_WIDTH: f64 = 600.0;
pub const STRIP_THICKNESS: f64 = 300.0;
pub const STRIP_TOP: f64 = -600.0;

/// What a strip also answers as a rectangle: its middle, length along the line and turn (its length runs along its Y).
#[derive(Clone, Debug, PartialEq)]
pub struct StripRect {
    pub at: [f64; 2],
    pub length: f64,
    pub angle: f64,
}
/// `stripRect(a, b)`
pub fn strip_rect(a: [f64; 2], b: [f64; 2]) -> StripRect {
    let d2r = std::f64::consts::PI / 180.0;
    StripRect {
        at: [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0],
        length: m::hypot(b[0] - a[0], b[1] - a[1]),
        angle: m::atan2(b[1] - a[1], b[0] - a[0]) / d2r - 90.0,
    }
}
/// A strip footing drawn along its own line.
#[derive(Clone, Debug, PartialEq)]
pub struct Strip {
    pub guid: String,
    pub storey: u64,
    pub a: [f64; 2],
    pub b: [f64; 2],
    pub width: f64,
    pub top: f64,
}
/// `stripOutlines(strips)`: the plan outlines of strips as they are built: those of one level with one top meet like walls (a mitred
/// corner where two end on a point, a strip ending on another's side stops at its face). → guid → polygon, in the JS Map's order
pub fn strip_outlines(strips: &[Strip]) -> Vec<(String, Vec<[f64; 2]>)> {
    use crate::draw::wall_outlines::{WallSpec, wall_outlines};
    let mut groups: Vec<(String, Vec<&Strip>)> = Vec::new();
    for f in strips {
        let k = format!("{}|{}", f.storey, crate::js::num_str(m::round(f.top)));
        match groups.iter_mut().find(|g| g.0 == k) {
            Some(g) => g.1.push(f),
            None => groups.push((k, vec![f])),
        }
    }
    let mut out: Vec<(String, Vec<[f64; 2]>)> = Vec::new();
    for (_, g) in &groups {
        let specs: Vec<WallSpec> = g
            .iter()
            .map(|f| WallSpec { key: f.guid.clone(), a: f.a, b: f.b, t: f.width, bulge: 0.0, off: None, ts: None, te: None, fix: None })
            .collect();
        let polys = wall_outlines(&specs, 1.0, None);
        for f in g {
            let poly = match polys.get(&f.guid) {
                Some(Some(o)) => o.poly.clone(),
                _ => {
                    let r = strip_rect(f.a, f.b);
                    footing_poly(&Footing { at: r.at, width: f.width, length: r.length, angle: r.angle, top: f.top })
                }
            };
            match out.iter_mut().find(|o| o.0 == f.guid) {
                Some(o) => o.1 = poly,
                None => out.push((f.guid.clone(), poly)),
            }
        }
    }
    out
}
/// `polyArea(p)`: the area of a polygon, however it turns
pub fn poly_area(p: &[[f64; 2]]) -> f64 {
    let n = p.len();
    p.iter()
        .enumerate()
        .fold(0.0, |s, (i, q)| {
            let r = p[(i + 1) % n];
            s + q[0] * r[1] - r[0] * q[1]
        })
        .abs()
        / 2.0
}
