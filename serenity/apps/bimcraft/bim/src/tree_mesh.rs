//! tree-mesh.js (BimCraft 0.17.0, MW.368 lane 1) — a light tree from numbers: `treeSpec`, `treeMesh`, `treeKey`, `treePlan`,
//! `treeOutline`. Metres, local frame z up with the base at 0. The mesh's positions are 32-bit floats as the JavaScript's
//! `Float32Array` holds them.

use cc_io_ifc::jsmath::{hypot2, hypot3, max, min};
use serde_json::Value as J;

use crate::api::JsErr;
use crate::js::num_str;
use crate::load_takedown_read::js_number;

pub const SHAPES: [&str; 6] = ["round", "oval", "cone", "column", "umbrella", "weeping"];
pub const CROWN_MAX: usize = 150;
pub const TREE_MAX: usize = 170;
const SEG: usize = 8;
const TAU: f64 = std::f64::consts::PI * 2.0;

/// A checked tree spec (metres).
#[derive(Clone, Debug, PartialEq)]
pub struct Spec {
    pub height: f64,
    pub crown: f64,
    pub shape: String,
    pub trunk_clear: f64,
    pub trunk_dia: f64,
    pub leaf: bool,
}

/// `clamp(v, a, b, d)`: `+v` when finite, kept within a..b, else `d`. `v` None is undefined.
fn clamp(v: Option<&J>, a: f64, b: f64, d: f64) -> f64 {
    let x = v.map_or(f64::NAN, js_number);
    if x.is_finite() { min(b, max(a, x)) } else { d }
}

/// `treeSpec(o)`: the numbers clamped, an unknown shape round. `o` is the options object (None: undefined → `{}`); a `null` throws.
pub fn tree_spec(o: Option<&J>) -> Result<Spec, JsErr> {
    let empty = J::Object(Default::default());
    let o = o.unwrap_or(&empty);
    if o.is_null() {
        return Err(JsErr("TypeError".into()));
    }
    let g = |k: &str| o.get(k);
    let height = clamp(g("height"), 0.5, 60.0, 8.0);
    let crown = clamp(g("crown"), 0.2, 40.0, 5.0);
    let trunk_clear = clamp(g("trunkClear"), 0.0, height * 0.9, min(height * 0.3, 2.5));
    let trunk_dia = clamp(g("trunkDia"), 0.02, 3.0, max(0.1, min(0.6, height * 0.03)));
    let shape = g("shape").and_then(J::as_str).filter(|s| SHAPES.contains(s)).unwrap_or("round").to_string();
    Ok(Spec { height, crown, shape, trunk_clear, trunk_dia, leaf: g("leaf") != Some(&J::Bool(false)) })
}

/// The same from a [`Spec`] already checked (what `treeSpec(spec)` gives back for its own output).
pub fn recheck(s: &Spec) -> Spec {
    let o = serde_json::json!({"height": s.height, "crown": s.crown, "shape": s.shape, "trunkClear": s.trunk_clear, "trunkDia": s.trunk_dia, "leaf": s.leaf});
    tree_spec(Some(&o)).unwrap_or_else(|_| s.clone())
}

/// Crown profile as [radius fraction, height fraction] from the bottom of the crown to its top.
fn profile(shape: &str) -> &'static [[f64; 2]] {
    match shape {
        "oval" => &[[0.0, 0.0], [0.6, 0.1], [1.0, 0.45], [0.8, 0.8], [0.0, 1.0]],
        "cone" => &[[0.0, 0.0], [1.0, 0.0], [0.62, 0.4], [0.3, 0.72], [0.0, 1.0]],
        "column" => &[[0.0, 0.0], [0.7, 0.04], [1.0, 0.3], [1.0, 0.75], [0.0, 1.0]],
        "umbrella" => &[[0.0, 0.0], [0.35, 0.05], [1.0, 0.55], [0.85, 1.0], [0.0, 1.0]],
        "weeping" => &[[0.0, 0.0], [0.55, 0.02], [1.0, 0.35], [0.95, 0.75], [0.5, 1.0], [0.0, 1.0]],
        _ => &[[0.0, 0.0], [0.7, 0.12], [1.0, 0.5], [0.7, 0.88], [0.0, 1.0]],
    }
}

/// `ToInt32` of a number.
fn to_i32(x: f64) -> i32 {
    if !x.is_finite() {
        return 0;
    }
    let m = x.trunc().rem_euclid(4_294_967_296.0);
    (m as u64 as u32) as i32
}

/// The seeded generator (`rng(s)`): mulberry32.
struct Rng(u32);
impl Rng {
    fn new(s: i32) -> Rng {
        let a = s as u32;
        Rng(if a == 0 { 1 } else { a })
    }
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x6D2B_79F5);
        let mut t = self.0 as i32;
        t = (t ^ ((t as u32) >> 15) as i32).wrapping_mul(t | 1);
        t ^= t.wrapping_add((t ^ ((t as u32) >> 7) as i32).wrapping_mul(t | 61));
        f64::from((t ^ ((t as u32) >> 14) as i32) as u32) / 4_294_967_296.0
    }
}

fn crown_rings(s: &Spec) -> Vec<[f64; 2]> {
    let top = s.height;
    let bot = min(top - s.height * 0.1, max(s.trunk_clear, if s.shape == "weeping" { s.height * 0.15 } else { s.trunk_clear }));
    let h = top - bot;
    let r = s.crown / 2.0;
    profile(&s.shape).iter().map(|[rf, z]| [rf * r, bot + z * h]).collect()
}

fn revolve(rings: &[[f64; 2]], pos: &mut Vec<f64>, idx: &mut Vec<usize>, rot: f64) {
    let mut rows: Vec<Vec<usize>> = Vec::new();
    for [r, z] in rings {
        let mut row = Vec::new();
        if *r <= 1e-9 {
            pos.extend([0.0, 0.0, *z]);
            row.push(pos.len() / 3 - 1);
        } else {
            for i in 0..SEG {
                let a = rot + (i as f64 / SEG as f64) * TAU;
                pos.extend([r * a.cos(), r * a.sin(), *z]);
                row.push(pos.len() / 3 - 1);
            }
        }
        rows.push(row);
    }
    for k in 0..rows.len().saturating_sub(1) {
        let (Some(a), Some(b)) = (rows.get(k), rows.get(k + 1)) else { continue };
        for i in 0..SEG {
            let j = (i + 1) % SEG;
            if a.len() == 1 && b.len() == 1 {
                continue;
            }
            let at = |v: &Vec<usize>, n: usize| v.get(n).copied().unwrap_or(0);
            if a.len() == 1 {
                idx.extend([at(a, 0), at(b, j), at(b, i)]);
            } else if b.len() == 1 {
                idx.extend([at(a, i), at(a, j), at(b, 0)]);
            } else {
                idx.extend([at(a, i), at(a, j), at(b, j), at(a, i), at(b, j), at(b, i)]);
            }
        }
    }
    // flat cap where a ring of radius > 0 is the bottom or top of the solid
    for (ri, up) in [(0usize, false), (rows.len().wrapping_sub(1), true)] {
        let (Some(row), Some(ring)) = (rows.get(ri), rings.get(ri)) else { continue };
        if row.len() == 1 {
            continue;
        }
        pos.extend([0.0, 0.0, ring[1]]);
        let c = pos.len() / 3 - 1;
        for i in 0..SEG {
            let j = (i + 1) % SEG;
            let at = |n: usize| row.get(n).copied().unwrap_or(0);
            idx.extend([c, if up { at(i) } else { at(j) }, if up { at(j) } else { at(i) }]);
        }
    }
}

/// A 4-sided stroke: 8 side triangles and 2 caps.
fn prism(p0: [f64; 3], p1: [f64; 3], w: f64, pos: &mut Vec<f64>, idx: &mut Vec<usize>) {
    let (dx, dy, dz) = (p1[0] - p0[0], p1[1] - p0[1], p1[2] - p0[2]);
    let h3 = hypot3(dx, dy, dz);
    let l = if h3 == 0.0 || h3.is_nan() { 1.0 } else { h3 };
    let (ux, uy, uz) = (dx / l, dy / l, dz / l);
    let (mut vx, mut vy, vz) = (-uy, ux, 0.0);
    let mut vl = hypot2(vx, vy);
    if vl < 1e-6 {
        vx = 1.0;
        vy = 0.0;
        vl = 1.0;
    }
    vx /= vl;
    vy /= vl;
    let (wx, wy, wz) = (uy * vz - uz * vy, uz * vx - ux * vz, ux * vy - uy * vx);
    let h = w / 2.0;
    let base = pos.len() / 3;
    for p in [p0, p1] {
        for (a, b) in [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)] {
            pos.extend([p[0] + h * (a * vx + b * wx), p[1] + h * (a * vy + b * wy), p[2] + h * (a * vz + b * wz)]);
        }
    }
    for i in 0..4 {
        let j = (i + 1) % 4;
        idx.extend([base + i, base + j, base + 4 + j, base + i, base + 4 + j, base + 4 + i]);
    }
    idx.extend([base, base + 2, base + 1, base, base + 3, base + 2, base + 4, base + 5, base + 6, base + 4, base + 6, base + 7]);
}

/// A tree's mesh: 32-bit positions (x, y, z per vertex) and the triangles' vertex numbers.
#[derive(Clone, Debug, PartialEq)]
pub struct Mesh {
    pub pos: Vec<f32>,
    pub idx: Vec<u32>,
    pub trunk_tris: usize,
    pub crown_tris: usize,
}

/// `treeMesh(spec, seed)`.
pub fn tree_mesh(spec_in: &Spec, seed: f64) -> Mesh {
    let spec = recheck(spec_in);
    let (mut pos, mut idx): (Vec<f64>, Vec<usize>) = (Vec::new(), Vec::new());
    // trunk: a 6-sided tapering prism up to the crown base (or the full height when bare)
    let tr = spec.trunk_dia / 2.0;
    let tz = if spec.leaf { max(spec.trunk_clear, spec.height * 0.5) } else { spec.height * 0.8 };
    let start = pos.len() / 3;
    for (r, z) in [(tr, 0.0), (tr * 0.6, tz)] {
        for i in 0..6 {
            let a = (i as f64 / 6.0) * TAU;
            pos.extend([r * a.cos(), r * a.sin(), z]);
        }
    }
    for i in 0..6 {
        let j = (i + 1) % 6;
        idx.extend([start + i, start + j, start + 6 + j, start + i, start + 6 + j, start + 6 + i]);
    }
    let trunk_tris = idx.len() / 3;
    if spec.leaf {
        revolve(&crown_rings(&spec), &mut pos, &mut idx, 0.0);
    } else {
        let mut rnd = Rng::new(to_i32(f64::from(to_i32(seed)) + 17.0));
        let rings = crown_rings(&spec);
        let n = 12usize;
        let bw = max(0.03, spec.trunk_dia * 0.35);
        let r = spec.crown / 2.0;
        let z0 = tz * 0.9;
        for i in 0..n {
            let a = (i as f64 / n as f64) * TAU + rnd.next() * 0.4;
            let top = rings.len().saturating_sub(2);
            let ki = min(top as f64, 1.0 + (rnd.next() * top as f64).floor()) as usize;
            let k = rings.get(ki).copied().unwrap_or([0.0, 0.0]);
            let rr = max(0.2 * r, k[0] * (0.8 + rnd.next() * 0.2));
            prism([0.0, 0.0, z0], [rr * a.cos(), rr * a.sin(), max(z0 + 0.2, k[1])], bw, &mut pos, &mut idx);
        }
    }
    let total = idx.len() / 3;
    Mesh {
        pos: pos.iter().map(|v| *v as f32).collect(),
        idx: idx.iter().map(|v| *v as u32).collect(),
        trunk_tris,
        crown_tris: total - trunk_tris,
    }
}

/// `treeKey(spec, seed)`: trees with the same key share one mesh.
pub fn tree_key(spec_in: &Spec, seed: f64) -> String {
    let s = recheck(spec_in);
    let sd = if s.leaf { "0".to_string() } else { to_i32(seed).to_string() };
    [
        s.shape.clone(),
        if s.leaf { "L".into() } else { "B".into() },
        num_str(s.height),
        num_str(s.crown),
        num_str(s.trunk_clear),
        num_str(s.trunk_dia),
        sd,
    ]
    .join("|")
}

/// `treePlan(spec, n)`: the plan symbol at the crown width: the radius and `n` points of its ring.
pub fn tree_plan(spec_in: &Spec, n: usize) -> (f64, Vec<[f64; 2]>) {
    let s = recheck(spec_in);
    let r = s.crown / 2.0;
    (r, (0..n).map(|i| [r * ((i as f64 / n as f64) * TAU).cos(), r * ((i as f64 / n as f64) * TAU).sin()]).collect())
}

/// `treeOutline(spec)`: the trunk and (in leaf) the crown as closed outlines `[x, z]` for section and elevation.
pub fn tree_outline(spec_in: &Spec) -> (Vec<[f64; 2]>, Vec<[f64; 2]>) {
    let s = recheck(spec_in);
    let t = s.trunk_dia / 2.0;
    let rings = crown_rings(&s);
    let mut all: Vec<[f64; 2]> = rings.clone();
    all.extend(rings.iter().rev().map(|[r, z]| [-r, *z]));
    let mut crown: Vec<[f64; 2]> = Vec::new();
    for p in all {
        if crown.last() != Some(&p) {
            crown.push(p);
        }
    }
    let z0 = rings.first().map_or(0.0, |r| r[1]);
    (vec![[-t, 0.0], [t, 0.0], [t * 0.6, z0], [-t * 0.6, z0]], if s.leaf { crown } else { vec![] })
}
