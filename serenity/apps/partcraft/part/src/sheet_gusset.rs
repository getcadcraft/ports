//! sheet-gusset.js — a stiffening gusset pressed across a sheet metal bend (0.16; DOM-free, no words): the numbers, the
//! places along the bend, the refusals as codes, and the two tools. `sheet-mesh.js` (`sheetgusset`) finds the bend and
//! its walls and applies them.
//!
//! Seen along the bend's axis a bend is a corner: the two inner wall faces meet in K, rounded to the inside radius r.
//! All the shapes are measured from K. `add` is the wedge inside the bend; `cut` the same face moved out by the
//! thickness, narrowed by the factor that takes out as much metal as the wedge adds. Local frame of the tools: x along
//! the bend (0 at the gusset's middle), U out from the edge the bend grows from, V to the side it turns to.

use crate::js;
use crate::jv;
use cc_manifold::Manifold;
use serde_json::Value;

/// `GUSSET_STYLES`.
pub const GUSSET_STYLES: [&str; 2] = ["flat", "round"];
/// `GUSSET_MAX`.
pub const GUSSET_MAX: f64 = 200.0;
/// `ANGLE_MIN`, degrees.
pub const ANGLE_MIN: f64 = 60.0;
/// `ANGLE_MAX`, degrees.
pub const ANGLE_MAX: f64 = 120.0;
/// `NO_GUSSET_BENDS`: feature types whose bends take no gusset.
pub const NO_GUSSET_BENDS: [&str; 2] = ["sheethem", "sheetjog"];

/// `gussetDefaults()`.
pub fn gusset_defaults() -> Value {
    jv::obj(vec![
        ("bend", Value::Null),
        ("style", "flat".into()),
        ("width", jv::num(6.0)),
        ("reach", jv::num(8.0)),
        ("count", jv::num(1.0)),
        ("from", jv::num(10.0)),
        ("spacing", "even".into()),
        ("flip", false.into()),
    ])
}

fn finite(v: Option<&Value>, lo: f64, hi: f64) -> bool {
    jv::finite(v).is_some_and(|x| x >= lo && x <= hi)
}

/// `bendRefOk(b)`: null, or `<id>.<n>` (id of 1 to 60 of `[A-Za-z0-9_:-]`, n of 1 to 4 digits).
pub fn bend_ref_ok(b: Option<&Value>) -> bool {
    match b {
        Some(Value::Null) => true,
        Some(Value::String(s)) => {
            let Some(dot) = s.rfind('.') else { return false };
            let (id, n) = (&s[..dot], &s[dot + 1..]);
            let id_ok =
                !id.is_empty() && id.len() <= 60 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == ':' || c == '-');
            id_ok && !n.is_empty() && n.len() <= 4 && n.chars().all(|c| c.is_ascii_digit())
        }
        _ => false,
    }
}

/// `gussetNumbersOk(g)`: true when the numbers of a gusset read from a file are in range.
pub fn gusset_numbers_ok(g: &Value) -> bool {
    bend_ref_ok(g.get("bend"))
        && jv::as_str(g.get("style")).is_some_and(|s| GUSSET_STYLES.contains(&s))
        && finite(g.get("width"), 0.1, 1000.0)
        && finite(g.get("reach"), 0.1, 1000.0)
        && jv::int(g.get("count")).is_some_and(|c| (1.0..=GUSSET_MAX).contains(&c))
        && finite(g.get("from"), 0.0, 1e5)
        && (jv::is_str(g.get("spacing"), "even") || finite(g.get("spacing"), 0.1, 1e5))
}

/// A gusset's numbers as the tools read them.
#[derive(Clone, Debug)]
pub struct Gusset {
    pub style: String,
    pub width: f64,
    pub reach: f64,
    pub count: f64,
    pub from: f64,
    /// `None` is `'even'`.
    pub spacing: Option<f64>,
    pub flip: bool,
}

impl Gusset {
    /// From the feature's JSON (`spacing` the string `even` or a number).
    pub fn from_json(g: &Value) -> Gusset {
        Gusset {
            style: jv::s(g, "style").to_string(),
            width: jv::n(g, "width"),
            reach: jv::n(g, "reach"),
            count: jv::n(g, "count"),
            from: jv::n(g, "from"),
            spacing: if jv::is_str(g.get("spacing"), "even") { None } else { jv::as_num(g.get("spacing")) },
            flip: jv::is_true(g.get("flip")),
        }
    }
}

/// `gussetPlaces(g, s0, s1)`: the middles of the gussets along a bend that runs from `s0` to `s1`.
pub fn gusset_places(g: &Gusset, s0: f64, s1: f64) -> Vec<f64> {
    let n = g.count;
    let l = s1 - s0;
    (0..js::usize_of(js::i64_of(n)))
        .map(|i| {
            let i = js::f(i);
            match g.spacing {
                None => s0 + l * (i + 1.0) / (n + 1.0),
                Some(sp) => {
                    let d = g.from + i * sp;
                    if g.flip { s1 - d } else { s0 + d }
                }
            }
        })
        .collect()
}

/// `tangentAt(r3, theta)`: where the wall's tangent line lies, measured from the corner K.
pub fn tangent_at(r3: f64, theta: f64) -> f64 {
    r3 * js::tan(theta / 2.0)
}

/// `longestReach(r3, theta, len, th)`: the longest reach a flat wall of length `len` (from the bend) takes, leaving half
/// a thickness of it flat.
pub fn longest_reach(r3: f64, theta: f64, len: f64, th: f64) -> f64 {
    tangent_at(r3, theta) + len - 0.5 * th
}

/// A wall of the bend: its flat length and name.
#[derive(Clone, Debug)]
pub struct GussetWall {
    pub len: f64,
    pub name: String,
}

/// The bend a gusset is checked against: `{ r3, theta (radians), s0, s1, walls }` (`walls` none = not two flat walls).
#[derive(Clone, Debug)]
pub struct GussetBend {
    pub r3: f64,
    pub theta: f64,
    pub s0: f64,
    pub s1: f64,
    pub walls: Option<Vec<GussetWall>>,
}

/// `gussetProblem(b, g, th)`: why the gusset cannot be made, or null: `{ code, ... }` with the codes `kind`, `angle`,
/// `narrow`, `short`, `overlap`, `wide`, `long`.
pub fn gusset_problem(b: &GussetBend, g: &Gusset, th: f64) -> Option<Value> {
    let Some(walls) = &b.walls else { return Some(jv::obj(vec![("code", "kind".into())])) };
    let deg = b.theta * 180.0 / core::f64::consts::PI;
    if !(deg >= ANGLE_MIN - 1e-6 && deg <= ANGLE_MAX + 1e-6) {
        return Some(jv::obj(vec![("code", "angle".into()), ("angle", jv::num(deg))]));
    }
    if g.width < 3.0 * th - 1e-9 {
        return Some(jv::obj(vec![("code", "narrow".into()), ("min", jv::num(3.0 * th))]));
    }
    let least = tangent_at(b.r3, b.theta) + th;
    if g.reach < least - 1e-9 {
        return Some(jv::obj(vec![("code", "short".into()), ("min", jv::num(least))]));
    }
    let at = gusset_places(g, b.s0, b.s1);
    let mut sorted = at.clone();
    sorted.sort_by(|p, q| (p - q).partial_cmp(&0.0).unwrap_or(core::cmp::Ordering::Equal));
    for i in 1..sorted.len() {
        if sorted[i] - sorted[i - 1] < g.width + 1e-6 {
            return Some(jv::obj(vec![
                ("code", "overlap".into()),
                ("width", jv::num(g.width)),
                ("step", jv::num(sorted[i] - sorted[i - 1])),
            ]));
        }
    }
    let first = sorted.first().copied().unwrap_or(f64::NAN);
    let last = sorted.last().copied().unwrap_or(f64::NAN);
    if first - g.width / 2.0 < b.s0 + 0.5 * th - 1e-9 || last + g.width / 2.0 > b.s1 - 0.5 * th + 1e-9 {
        return Some(jv::obj(vec![("code", "wide".into()), ("len", jv::num(b.s1 - b.s0))]));
    }
    let mut worst: Option<(String, f64)> = None;
    for w in walls {
        let max = longest_reach(b.r3, b.theta, w.len, th);
        if g.reach > max + 1e-9 && worst.as_ref().is_none_or(|x| max < x.1) {
            worst = Some((w.name.clone(), max));
        }
    }
    worst.map(|(wall, max)| jv::obj(vec![("code", "long".into()), ("wall", wall.into()), ("max", jv::num(max))]))
}

/// The area between a line `h` from a corner (along the bisector) and that corner rounded to the radius `R`.
fn section_area(h: f64, r: f64, theta: f64) -> f64 {
    let half = theta / 2.0;
    if h >= r * js::tan(half) * js::sin(half) {
        return h * h / js::tan(half) - r * r * (js::tan(half) - half);
    }
    let p = r / js::cos(half) - h;
    if p >= r { 0.0 } else { r * r * js::acos(p / r) - p * js::sqrt(r * r - p * p) }
}

/// `crest(style, H, edge, W, x)`: the height of the crest above K at `x` (from the middle); `edge` = the height at the
/// sides.
pub fn crest(style: &str, h: f64, edge: f64, w: f64, x: f64) -> f64 {
    let q = js::min(1.0, x.abs() / (w / 2.0));
    if style == "round" {
        return edge + (h - edge) * js::sqrt(js::max(0.0, 1.0 - q * q));
    }
    if q <= 0.5 { h } else { h + (edge - h) * (q - 0.5) / 0.5 }
}

/// The numbers both tools are made from.
#[derive(Clone, Copy, Debug)]
pub struct GussetShape {
    pub h: f64,
    pub edge: f64,
    /// the cut's width factor
    pub c: f64,
    pub lp: f64,
    pub added: f64,
}

/// `gussetShape(r3, theta, g, th)`: H, edge height, the cut's width factor, `lp` and the area `added`.
pub fn gusset_shape(r3: f64, theta: f64, g: &Gusset, th: f64) -> GussetShape {
    let half = theta / 2.0;
    let h = g.reach * js::sin(half);
    let edge = tangent_at(r3, theta) * js::sin(half) + 1e-5 * th;
    let w = g.width;
    let mut inside = 0.0;
    let mut outside = 0.0;
    let n = 400.0;
    let more = th / js::cos(half) - th;
    for i in 0..400 {
        let hh = crest(&g.style, h, edge, w, -w / 2.0 + w * (js::f(i) + 0.5) / n);
        inside += section_area(hh, r3, theta);
        outside += section_area(hh + more, r3 + th, theta);
    }
    let c = js::max(0.5, js::min(1.0 - th / (2.0 * w), if outside > 0.0 { inside / outside } else { 1.0 }));
    GussetShape { h, edge, c, lp: g.reach - tangent_at(r3, theta), added: inside * w / n }
}

/// `across(style, W)`: sample places across the width: the corners of a flat style; closer at the steep sides of a
/// round one.
fn across(style: &str, w: f64) -> Vec<f64> {
    if style == "flat" {
        return vec![-w / 2.0, -w / 4.0, w / 4.0, w / 2.0];
    }
    let n = 16.0;
    (0..=16).map(|i| -w / 2.0 * js::cos(core::f64::consts::PI * js::f(i) / n)).collect()
}

/// The two tools of one gusset in its local frame, and the shape they came from.
#[derive(Debug)]
pub struct GussetTools {
    pub add: Manifold,
    pub cut: Manifold,
    pub shape: GussetShape,
}

/// `gussetTools(M, T, { r3, theta, nseg }, g, th)`: the `add` and `cut` hulls of one gusset in its local frame.
pub fn gusset_tools(r3: f64, theta: f64, nseg: f64, g: &Gusset, th: f64) -> GussetTools {
    let half = theta / 2.0;
    let eps = 0.25 * th;
    let w = g.width;
    let shape = gusset_shape(r3, theta, g, th);
    let sin = js::sin(theta);
    let cos = js::cos(theta);
    let tan = tangent_at(r3, theta);
    let on_parent = |x: f64, a: f64, m: f64| [x, tan - a, -m];
    let on_leg = |x: f64, a: f64, m: f64| [x, tan + a * cos + m * sin, a * sin - m * cos];
    let arc = |x: f64, r: f64| -> Vec<[f64; 3]> {
        (0..=js::count(nseg, 100_000))
            .map(|i| {
                let q = theta * js::f(i) / nseg;
                [x, r * js::sin(q), r3 - r * js::cos(q)]
            })
            .collect()
    };
    let mut add: Vec<[f64; 3]> = Vec::new();
    let mut cut: Vec<[f64; 3]> = Vec::new();
    for x in across(&g.style, w) {
        let h = crest(&g.style, shape.h, shape.edge, w, x);
        let a = h / js::sin(half);
        add.push(on_parent(x, a, 0.0));
        add.push(on_parent(x, a, eps));
        add.push(on_leg(x, a, 0.0));
        add.push(on_leg(x, a, eps));
        add.extend(arc(x, r3 + eps));
        let xc = x * shape.c;
        let m = th + eps;
        let ac = (h - th + m * js::cos(half)) / js::sin(half);
        cut.push(on_parent(xc, ac, m));
        cut.push(on_leg(xc, ac, m));
        cut.extend(arc(xc, r3 + th + eps));
    }
    GussetTools { add: Manifold::hull_points(&add), cut: Manifold::hull_points(&cut), shape }
}

/// A placed gusset as `gussetFlatMarks` reads it: the style and width, the shape's numbers, `s` along the bend and
/// `sinHalf`.
#[derive(Clone, Debug)]
pub struct PlacedGusset {
    pub style: String,
    pub width: f64,
    pub h: f64,
    pub edge: f64,
    pub lp: f64,
    pub sin_half: f64,
    pub s: f64,
}

/// The gusset's outline, center line and box across the flat bend strip.
#[derive(Clone, Debug)]
pub struct FlatMarks {
    pub outline: Vec<[f64; 2]>,
    pub line: [[f64; 2]; 2],
    pub bbox: [f64; 4],
}

/// `gussetFlatMarks(g, ba)`: the gusset's outline and center line across the flat bend strip, as (s along the bend, d
/// across the strip) pairs; the strip is 0 … `ba` wide, the walls lie at d < 0 and d > `ba`.
pub fn gusset_flat_marks(g: &PlacedGusset, ba: f64) -> FlatMarks {
    let half = g.width / 2.0;
    let pts: Vec<[f64; 2]> = across(&g.style, g.width)
        .into_iter()
        .map(|x| {
            let h = crest(&g.style, g.h, g.edge, g.width, x);
            let lp = g.lp - (g.h - h) / g.sin_half;
            [x, js::max(0.0, lp)]
        })
        .collect();
    let mut outline: Vec<[f64; 2]> = pts.iter().map(|[x, l]| [g.s + x, ba + l]).collect();
    outline.extend(pts.iter().rev().map(|[x, l]| [g.s + x, -l]));
    FlatMarks { outline, line: [[g.s, -g.lp], [g.s, ba + g.lp]], bbox: [g.s - half, g.s + half, -g.lp, ba + g.lp] }
}
