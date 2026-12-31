//! rivet-nut.js — rivet nuts (blind threaded sleeves squeezed onto a thin wall), 0.15 MW.734. The table is NOT a standard: these
//! are typical starting sizes for round-body, flat-flange steel rivet nuts (mm). Ported: the table, `rivetNut`, `rivetBody`,
//! `rivetBodyD`, `usesRivetNut`, `gripText`, `measureHole` (the wall and edge distance at a hole, from a triangle mesh),
//! `faceEdge`, `rivetReport`, `rivetProblem`, `rivetCheck`. Where the JS throws a `TypeError` for a size that is not in the
//! table (`RIVET_NUTS[size].length`), the Rust returns `None`. Spec gap: the JS indexes a plain object, so a size named after an
//! `Object.prototype` member (`constructor`, `__proto__`) reads that member; `rivet_nut` and the others answer None for it.

use crate::i18n::F;
use crate::voxel::TriMesh;
use crate::{js, jv};
use serde_json::Value;
use std::collections::HashMap;

/// One row of the table (mm).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RivetNut {
    pub name: &'static str,
    pub thread: f64,
    /// the hole in the wall (the body diameter plus 0.1)
    pub hole: f64,
    pub flange: f64,
    pub flange_h: f64,
    /// body length of the short grip range; the longer range has a body `LONG_EXTRA` longer
    pub length: f64,
    /// the wall thicknesses each body holds, [thinnest, thickest], in order and touching
    pub grips: [[f64; 2]; 2],
}

pub const RIVET_NUTS: [RivetNut; 6] = [
    RivetNut { name: "M3", thread: 3.0, hole: 5.0, flange: 7.5, flange_h: 0.8, length: 9.0, grips: [[0.5, 2.0], [2.0, 3.5]] },
    RivetNut { name: "M4", thread: 4.0, hole: 6.0, flange: 9.0, flange_h: 0.8, length: 10.5, grips: [[0.5, 2.5], [2.5, 4.5]] },
    RivetNut { name: "M5", thread: 5.0, hole: 7.0, flange: 10.0, flange_h: 1.0, length: 12.0, grips: [[0.5, 3.0], [3.0, 5.5]] },
    RivetNut { name: "M6", thread: 6.0, hole: 9.0, flange: 13.0, flange_h: 1.5, length: 14.5, grips: [[0.5, 3.0], [3.0, 5.5]] },
    RivetNut { name: "M8", thread: 8.0, hole: 11.0, flange: 16.0, flange_h: 1.5, length: 16.5, grips: [[0.5, 3.0], [3.0, 5.5]] },
    RivetNut { name: "M10", thread: 10.0, hole: 13.0, flange: 19.0, flange_h: 2.0, length: 20.0, grips: [[1.0, 3.5], [3.5, 6.0]] },
];
pub const RIVET_SIZES: [&str; 6] = ["M3", "M4", "M5", "M6", "M8", "M10"];
pub const LONG_EXTRA: f64 = 2.0;
pub const BLIND_SPARE: f64 = 1.0;
/// Mesh points come as 32-bit numbers: lengths are compared with this slack (mm).
const TOL: f64 = 1e-4;

/// `rivetNut(size)`: the row, or None.
pub fn rivet_nut(size: &str) -> Option<&'static RivetNut> {
    RIVET_NUTS.iter().find(|r| r.name == size)
}

/// `rivetBody(size, grip)`: the body length, the long range's 2 mm longer. None for a size not in the table.
pub fn rivet_body(size: &str, grip: Option<&Value>) -> Option<f64> {
    let r = rivet_nut(size)?;
    let long = grip.and_then(Value::as_f64) == Some(1.0);
    Some(js::fixed_num(r.length + if long { LONG_EXTRA } else { 0.0 }, 4))
}

/// `rivetBodyD(size)`: the body diameter.
pub fn rivet_body_d(size: &str) -> Option<f64> {
    rivet_nut(size).map(|r| js::fixed_num(r.hole - 0.1, 4))
}

/// `usesRivetNut(part)`: some hole is of kind `rivetnut`.
pub fn uses_rivet_nut(part: &Value) -> bool {
    jv::arr(part.get("features")).iter().any(|f| jv::is_str(f.get("type"), "hole") && jv::is_str(f.get("kind"), "rivetnut"))
}

/// `gripText(v)`: a grip figure as it is written: at least one decimal ("3.0", "0.5").
pub fn grip_text(v: f64) -> String {
    if (v * 10.0 - js::round(v * 10.0)).abs() < 1e-9 { js::to_fixed(v, 1) } else { js::num_str(js::fixed_num(v, 3)) }
}

/// `num(v)`: `String(+v.toFixed(2))`.
fn num(v: f64) -> String {
    js::num_str(js::fixed_num(v, 2))
}

/// What `measureHole` found at one hole (distances from the hole's centre along its direction, mm).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HoleMark {
    /// from where the line enters the material to where it first comes out
    pub wall: Option<f64>,
    pub entry: Option<f64>,
    pub exit: Option<f64>,
    /// in-plane distance from the centre to the nearest edge of the entry face
    pub edge: Option<f64>,
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

/// A mesh vertex index as the JS reads `I[t]`: the position of its first number in `q`, or None (`undefined`: NaN numbers).
fn vert(indices: &[usize], t: usize) -> Option<usize> {
    indices.get(t).and_then(|v| v.checked_mul(3))
}
/// `q[i + k]`: NaN outside the array (`undefined` in arithmetic).
fn qv(q: &[f64], i: Option<usize>, k: usize) -> f64 {
    i.and_then(|i| q.get(i.checked_add(k)?)).copied().unwrap_or(f64::NAN)
}

/// `measureHole(mesh, o, din)`: the wall and the edge distance at one hole. `o` = the hole's centre on the sketch plane, `din` =
/// the unit direction into the material.
pub fn measure_hole(mesh: &TriMesh, o: [f64; 3], din: [f64; 3]) -> HoleMark {
    let (p, ind) = (&mesh.positions, &mesh.indices);
    let seed = if din[0].abs() < 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] };
    let mut ex = cross(din, seed);
    let l = js::hypot(&ex);
    ex = ex.map(|v| v / l);
    let ey = cross(din, ex);
    let nv = p.len() / 3;
    let mut q = vec![0.0; nv * 3];
    for i in 0..nv {
        let x = p[i * 3] - o[0];
        let y = p[i * 3 + 1] - o[1];
        let z = p[i * 3 + 2] - o[2];
        q[i * 3] = x * ex[0] + y * ex[1] + z * ex[2];
        q[i * 3 + 1] = x * ey[0] + y * ey[1] + z * ey[2];
        q[i * 3 + 2] = x * din[0] + y * din[1] + z * din[2];
    }
    let mut hits: Vec<(f64, bool)> = Vec::new(); // (distance along din, leaves the material)
    let mut t = 0;
    while t < ind.len() {
        let (a, b, c) = (vert(ind, t), vert(ind, t + 1), vert(ind, t + 2));
        let g = |i: Option<usize>, k: usize| qv(&q, i, k);
        let area = (g(b, 0) - g(a, 0)) * (g(c, 1) - g(a, 1)) - (g(c, 0) - g(a, 0)) * (g(b, 1) - g(a, 1));
        t += 3;
        if area.abs() < 1e-12 {
            continue;
        }
        let wa = (g(b, 0) * g(c, 1) - g(c, 0) * g(b, 1)) / area;
        let wb = (g(c, 0) * g(a, 1) - g(a, 0) * g(c, 1)) / area;
        let wc = 1.0 - wa - wb;
        if wa < -1e-6 || wb < -1e-6 || wc < -1e-6 {
            continue;
        }
        hits.push((wa * g(a, 2) + wb * g(b, 2) + wc * g(c, 2), area > 0.0));
    }
    // a stable sort by the JS comparator `x[0] - y[0]` (a NaN difference counts as equal)
    for i in 1..hits.len() {
        let mut j = i;
        while j > 0 && hits[j - 1].0 - hits[j].0 > 0.0 {
            hits.swap(j - 1, j);
            j -= 1;
        }
    }
    let enter = hits.iter().find(|(w, out)| !out && *w >= -1e-3).copied();
    let first_out = hits.iter().find(|(w, out)| *out && *w > 1e-6).copied();
    // a sketch plane inside the material: the way out comes before any way in
    let inside = match (first_out, enter) {
        (Some(_), None) => true,
        (Some(f), Some(e)) => f.0 < e.0 - TOL,
        _ => false,
    };
    let entry = if inside { Some(0.0) } else { enter.map(|e| e.0) };
    let exit = entry.and_then(|en| hits.iter().find(|(w, out)| *out && *w > en + TOL).map(|h| h.0));
    let wall = match (exit, entry) {
        (Some(x), Some(e)) => Some(x - e),
        _ => None,
    };
    let edge = match entry {
        Some(e) if !inside => face_edge(&q, ind, e),
        _ => None,
    };
    HoleMark { wall, entry, exit: if entry.is_none() { None } else { exit }, edge }
}

/// `faceEdge(q, I, at)`: distance in the face's plane from (0, 0) to the nearest edge of the flat face at distance `at` that faces
/// back along the hole.
fn face_edge(q: &[f64], ind: &[usize], at: f64) -> Option<f64> {
    struct E {
        n: usize,
        i: usize,
        j: usize,
    }
    let mut edges: HashMap<String, E> = HashMap::new();
    let mut under = false;
    let key = |i: usize| format!("{},{}", js::num_str(js::round(qv(q, Some(i), 0) * 1e4)), js::num_str(js::round(qv(q, Some(i), 1) * 1e4)));
    let mut t = 0;
    while t < ind.len() {
        let v = [vert(ind, t), vert(ind, t + 1), vert(ind, t + 2)];
        t += 3;
        if v.iter().any(|i| (qv(q, *i, 2) - at).abs() > 1e-3) {
            continue;
        }
        let [a, b, c] = v;
        let g = |i: Option<usize>, k: usize| qv(q, i, k);
        let area = (g(b, 0) - g(a, 0)) * (g(c, 1) - g(a, 1)) - (g(c, 0) - g(a, 0)) * (g(b, 1) - g(a, 1));
        if !(area < -1e-12) {
            continue;
        }
        let wa = (g(b, 0) * g(c, 1) - g(c, 0) * g(b, 1)) / area;
        let wb = (g(c, 0) * g(a, 1) - g(a, 0) * g(c, 1)) / area;
        if wa >= -1e-6 && wb >= -1e-6 && 1.0 - wa - wb >= -1e-6 {
            under = true;
        }
        // every vertex is a real one here (a missing index fails the plane test above, `undefined - at` being NaN)
        let (Some(a), Some(b), Some(c)) = (a, b, c) else { continue };
        for (i, j) in [(a, b), (b, c), (c, a)] {
            let (ki, kj) = (key(i), key(j));
            if ki == kj {
                continue;
            }
            let k = if ki < kj { format!("{ki}|{kj}") } else { format!("{kj}|{ki}") };
            edges.entry(k).and_modify(|e| e.n += 1).or_insert(E { n: 1, i, j });
        }
    }
    if !under {
        return None;
    }
    let mut best = f64::INFINITY;
    for e in edges.values() {
        if e.n != 1 {
            continue;
        }
        let g = |i: usize, k: usize| qv(q, Some(i), k);
        let dx = g(e.j, 0) - g(e.i, 0);
        let dy = g(e.j, 1) - g(e.i, 1);
        let l2 = dx * dx + dy * dy;
        let s = if l2 > 0.0 { js::max(0.0, js::min(1.0, -(g(e.i, 0) * dx + g(e.i, 1) * dy) / l2)) } else { 0.0 };
        best = js::min(best, js::hypot2(g(e.i, 0) + s * dx, g(e.i, 1) + s * dy));
    }
    if best.is_finite() { Some(best) } else { None }
}

fn holds(r: [f64; 2], a: f64, b: f64) -> bool {
    a >= r[0] - TOL && b <= r[1] + TOL
}

/// What a rebuild says about a rivet nut hole (`rivetReport`).
#[derive(Clone, Debug, PartialEq)]
pub struct RivetReport {
    pub size: String,
    /// 0 | 1 | None: the range in force
    pub grip: Option<usize>,
    pub range: Option<[f64; 2]>,
    pub picked: bool,
    /// the thinnest measured
    pub wall: Option<f64>,
    pub note: String,
    pub warnings: Vec<String>,
}

/// The language function the report words go through: a key and its fills.
pub type Say<'a> = &'a dyn Fn(&str, &[(&str, F)]) -> String;

fn s(v: String) -> F {
    F::S(v)
}

/// `rivetReport(f, marks, depth, t)`: f = the hole (JSON), marks = one `measure_hole` per point, depth = the hole's depth. A size
/// that is not in the table is read as far as the JS gets: it throws (here None) only where it reads the row (a picked grip range,
/// a measured wall, a measured edge).
pub fn rivet_report(f: &Value, marks: &[HoleMark], depth: f64, t: Say) -> Option<RivetReport> {
    let size = jv::as_str(f.get("screw")).unwrap_or("");
    let row = rivet_nut(size);
    let grip_n = f.get("grip").and_then(Value::as_f64);
    let pick = match grip_n {
        Some(0.0) => Some(0),
        Some(1.0) => Some(1),
        _ => None,
    };
    let picked = pick.is_some();
    let range = match (pick, row) {
        (Some(i), Some(r)) => r.grips.get(i).copied(),
        (Some(_), None) => return None, // R.grips of a size not in the table
        _ => None,
    };
    let mut out = RivetReport { size: size.to_string(), grip: pick, range, picked, wall: None, note: String::new(), warnings: Vec::new() };
    let words = |g: [f64; 2]| [("lo", s(grip_text(g[0]))), ("hi", s(grip_text(g[1])))];
    let through = jv::truthy(f.get("through"));
    // the walls the hole comes out of (a blind hole that stays inside a thick part has none to grip)
    let walls: Vec<f64> = marks
        .iter()
        .filter(|m| m.wall.is_some() && (through || depth >= m.exit.unwrap_or(f64::NAN) - TOL))
        .filter_map(|m| m.wall)
        .collect();
    if marks.is_empty() || marks.iter().any(|m| m.wall.is_none()) {
        out.warnings.push(t("app.hole.rivet_unmeasured", &[]));
    } else if walls.is_empty() {
        out.note = t("app.hole.rivet_blind", &[]);
    }
    if !walls.is_empty() {
        let r = row?;
        let min = js::min_of(walls.iter().copied());
        let max = js::max_of(walls.iter().copied());
        let lo = r.grips[0][0];
        let hi = r.grips[r.grips.len() - 1][1];
        out.wall = Some(min);
        let said = if max - min > TOL { t("app.hole.rivet_walls", &[("min", s(num(min))), ("max", s(num(max)))]) } else { num(min) };
        if !picked {
            if let Some(i) = r.grips.iter().position(|g| holds(*g, min, max)) {
                out.grip = Some(i);
                out.range = Some(r.grips[i]);
            }
        }
        match out.range {
            Some(rg) if holds(rg, min, max) => {
                let w = words(rg);
                out.note = t(
                    if picked { "app.hole.rivet_picked" } else { "app.hole.rivet_chosen" },
                    &[w[0].clone(), w[1].clone(), ("wall", s(said))],
                );
            }
            _ if min < lo - TOL => {
                out.warnings.push(t("app.hole.rivet_thin", &[("wall", s(num(min))), ("lo", s(grip_text(lo))), ("short", s(num(lo - min)))]))
            }
            _ if max > hi + TOL => {
                out.warnings.push(t("app.hole.rivet_thick", &[("wall", s(num(max))), ("hi", s(grip_text(hi))), ("over", s(num(max - hi)))]))
            }
            Some(rg) if picked => {
                let w = words(rg);
                out.warnings.push(t("app.hole.rivet_not_held", &[w[0].clone(), w[1].clone(), ("wall", s(said))]));
            }
            _ => out.warnings.push(t("app.hole.rivet_mixed", &[("wall", s(said))])),
        }
    }
    let edges: Vec<f64> = marks.iter().filter_map(|m| m.edge).collect();
    if !edges.is_empty() && js::min_of(edges.iter().copied()) < row?.flange - 1e-3 {
        let r = row?;
        out.warnings.push(t("app.hole.rivet_edge", &[("edge", s(num(js::min_of(edges.iter().copied())))), ("flange", s(num(r.flange)))]));
    }
    Some(out)
}

/// `rivetProblem(f)`: why a rivet nut hole cannot be cut → (message key, fills), else None. A hole with no `depth` and not through
/// reads it as NaN (the JS would throw on `undefined.toFixed`).
pub fn rivet_problem(f: &Value) -> Option<(&'static str, Vec<(&'static str, F)>)> {
    let screw = f.get("screw");
    let size = jv::as_str(screw).unwrap_or("");
    if rivet_nut(size).is_none() {
        let shown = if jv::truthy(screw) { js::str_of(screw) } else { "—".to_string() };
        return Some(("app.hole.rivet_refused", vec![("size", F::S(shown))]));
    }
    if jv::is_str(f.get("far"), "cbore") || jv::is_str(f.get("far"), "csink") {
        return Some(("app.hole.rivet_no_far", vec![]));
    }
    if jv::truthy(f.get("taper")) {
        return Some(("app.hole.rivet_no_taper", vec![]));
    }
    if jv::truthy(f.get("printShape")) && !jv::is_str(f.get("printShape"), "round") {
        return Some(("holeshape.err.kind", vec![]));
    }
    let need = rivet_body(size, f.get("grip"))? + BLIND_SPARE;
    let depth = f.get("depth").and_then(Value::as_f64).unwrap_or(f64::NAN);
    if !jv::truthy(f.get("through")) && !(depth >= need - 1e-9) {
        return Some(("app.hole.rivet_blind_short", vec![("depth", F::S(num(depth))), ("need", F::S(num(need)))]));
    }
    None
}

/// `rivetCheck(f, mesh, centres, din, depth, t)`: the report for the holes at `centres` (world points on the sketch plane),
/// measured on the body before they are cut; no mesh: nothing measured.
pub fn rivet_check(f: &Value, mesh: Option<&TriMesh>, centres: &[[f64; 3]], din: [f64; 3], depth: f64, t: Say) -> Option<RivetReport> {
    let marks: Vec<HoleMark> = match mesh {
        Some(m) => centres.iter().map(|o| measure_hole(m, *o, din)).collect(),
        None => Vec::new(),
    };
    rivet_report(f, &marks, depth, t)
}
