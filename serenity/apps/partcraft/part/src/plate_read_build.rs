//! plate-read.js (0.17.0), the second half: the read plate built as features of a part (`buildPlate`), the check of the file's
//! points against the built mesh (`checkPlate`), what a part offers to read (`plateSource`), the try (`tryPlate`), the editable
//! result (`makeEditable`) and the plate in facts and words (`plateFacts`, `plateWhy`, `plateText`). The reading is in
//! [`crate::plate_read`].

use crate::i18n::F;
use crate::mesh_import::{self, UNITS};
use crate::plate_read::{Group, HoleGroup, PlateRead, Surf, SurfKind, tidy};
use crate::vec::{self, V3};
use crate::{js, jv, kernel, part, sketch};
use serde_json::{Value, json};
use std::collections::HashMap;

type P2 = [f64; 2];

// ------------------------------------------------------------------------------------------------ the check

/// What `checkPlate` returns.
#[derive(Clone, Copy, Debug)]
pub struct Check {
    pub max: f64,
    pub mean: f64,
    pub volume_diff: Option<f64>,
    pub points: usize,
    pub ok: bool,
}

fn closest(p: V3, t: &[V3; 3]) -> V3 {
    let (a, b, c) = (t[0], t[1], t[2]);
    let ab = vec::sub(b, a);
    let ac = vec::sub(c, a);
    let ap = vec::sub(p, a);
    let (d1, d2) = (vec::dot(ab, ap), vec::dot(ac, ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return a;
    }
    let bp = vec::sub(p, b);
    let (d3, d4) = (vec::dot(ab, bp), vec::dot(ac, bp));
    if d3 >= 0.0 && d4 <= d3 {
        return b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        return vec::add(a, vec::mul(ab, d1 / (d1 - d3)));
    }
    let cp = vec::sub(p, c);
    let (d5, d6) = (vec::dot(ab, cp), vec::dot(ac, cp));
    if d6 >= 0.0 && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        return vec::add(a, vec::mul(ac, d2 / (d2 - d6)));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && d4 - d3 >= 0.0 && d5 - d6 >= 0.0 {
        return vec::add(b, vec::mul(vec::sub(c, b), (d4 - d3) / (d4 - d3 + (d5 - d6))));
    }
    let k = 1.0 / (va + vb + vc);
    vec::add(a, vec::add(vec::mul(ab, vb * k), vec::mul(ac, vc * k)))
}

/// `checkPlate(read, built, volume, max)`: the distance of the file's points (at most `max` of them) to the built triangles, and
/// the volume difference.
pub fn check_plate(read: &PlateRead, positions: &[f64], indices: &[u32], volume: Option<f64>, max: usize) -> Check {
    let cell = js::max(1.0, read.mesh_size / 40.0);
    let at = |i: u32| -> V3 {
        let i = i as usize;
        [
            positions.get(i * 3).copied().unwrap_or(0.0),
            positions.get(i * 3 + 1).copied().unwrap_or(0.0),
            positions.get(i * 3 + 2).copied().unwrap_or(0.0),
        ]
    };
    let mut grid: HashMap<(i64, i64, i64), Vec<usize>> = HashMap::new();
    let mut tris: Vec<[V3; 3]> = Vec::new();
    let mut big: Vec<usize> = Vec::new();
    let fl = |x: f64| js::i64_of(x.floor());
    for t in indices.chunks_exact(3) {
        let tri = [at(t[0]), at(t[1]), at(t[2])];
        let k = tris.len();
        let lo: [i64; 3] = [0, 1, 2].map(|j| fl(js::min(js::min(tri[0][j], tri[1][j]), tri[2][j]) / cell));
        let hi: [i64; 3] = [0, 1, 2].map(|j| fl(js::max(js::max(tri[0][j], tri[1][j]), tri[2][j]) / cell));
        tris.push(tri);
        if (hi[0] - lo[0] + 1) * (hi[1] - lo[1] + 1) * (hi[2] - lo[2] + 1) > 64 {
            big.push(k);
            continue;
        }
        for x in lo[0]..=hi[0] {
            for y in lo[1]..=hi[1] {
                for z in lo[2]..=hi[2] {
                    grid.entry((x, y, z)).or_default().push(k);
                }
            }
        }
    }
    let step = 1usize.max((read.points.len() as f64 / max as f64).ceil() as usize);
    let (mut worst, mut sum, mut count) = (0.0, 0.0, 0usize);
    let mut i = 0;
    while i < read.points.len() {
        let p = read.points[i];
        let c = [fl(p[0] / cell), fl(p[1] / cell), fl(p[2] / cell)];
        let mut best = f64::INFINITY;
        let mut look = |k: usize, best: &mut f64| {
            if let Some(t) = tris.get(k) {
                let d = js::hypot3(p[0] - closest(p, t)[0], p[1] - closest(p, t)[1], p[2] - closest(p, t)[2]);
                if d < *best {
                    *best = d;
                }
            }
        };
        for &k in &big {
            look(k, &mut best);
        }
        for r in 0i64..60 {
            for x in -r..=r {
                for y in -r..=r {
                    for z in -r..=r {
                        if x.abs().max(y.abs()).max(z.abs()) != r {
                            continue;
                        }
                        if let Some(l) = grid.get(&(c[0] + x, c[1] + y, c[2] + z)) {
                            for &k in l {
                                look(k, &mut best);
                            }
                        }
                    }
                }
            }
            if best <= r as f64 * cell {
                break;
            }
        }
        worst = js::max(worst, best);
        sum += best;
        count += 1;
        i += step;
    }
    let mean = if count > 0 { sum / count as f64 } else { 0.0 };
    let volume_diff = match volume {
        Some(v) if read.closed && read.mesh_volume > 0.0 => Some((v - read.mesh_volume).abs() / read.mesh_volume),
        _ => None,
    };
    let ok = if read.scan {
        worst <= 5.0 * read.noise + 0.02 && mean <= read.noise + 0.01
    } else {
        worst <= js::max(0.1, 0.002 * read.mesh_size) && volume_diff.is_none_or(|d| d <= 0.003)
    };
    Check { max: worst, mean, volume_diff, points: count, ok }
}

// ------------------------------------------------------------------------------------------------ building

/// What `buildPlate` returns: the features added, the sketch's freedom and the conflicts it ended with.
#[derive(Clone, Debug)]
pub struct Made {
    pub sketch: Value,
    pub extrude: Value,
    pub holes: Vec<Value>,
    pub patterns: Vec<Value>,
    pub dof: usize,
    pub conflicts: usize,
}

struct Rel<'a> {
    sk: &'a mut Value,
}
impl Rel<'_> {
    /// `rel(type, refs, value)`: add a relation when it applies and leaves the sketch solvable without a conflict.
    fn add(&mut self, ty: &str, refs: &[&str], value: Option<f64>) -> bool {
        let before = sketch::constraints(self.sk).len();
        let save = self.sk.get("entities").cloned().unwrap_or(Value::Null);
        let refs: Vec<String> = refs.iter().map(|s| (*s).to_string()).collect();
        let v = value.map(jv::num);
        if sketch::add_constraint(self.sk, ty, &refs, v.as_ref(), None).is_ok() {
            let r = crate::solver::solve_sketch(self.sk, None, None);
            if r.ok && r.conflicts.is_empty() && r.redundant.is_empty() {
                return true;
            }
        }
        if let Some(c) = sketch::constraints_mut(self.sk) {
            c.truncate(before);
        }
        jv::set(self.sk, "entities", save);
        false
    }
}

fn push_entity(sk: &mut Value, prefix: &str, props: Vec<(&str, Value)>) -> String {
    let id = sketch::next_id(sk, prefix);
    let mut pairs = vec![("id", Value::from(id.as_str()))];
    pairs.extend(props);
    if let Some(v) = sketch::entities_mut(sk) {
        v.push(jv::obj(pairs));
    }
    id
}

fn axis_ref(d: V3) -> (Value, f64) {
    match (0..3).find(|&i| d[i].abs() > 1.0 - 1e-9) {
        Some(k) => {
            let axis = ["x", "y", "z"].get(k).copied().unwrap_or("x");
            (json!({ "kind": "world", "axis": axis }), js::sign(d[k]))
        }
        None => (json!({ "kind": "fixed", "o": [0, 0, 0], "d": d.map(|v| tidy(v, 12)) }), 1.0),
    }
}

/// `buildPlate(P, part, read)`: add the sketch, Extrude, hole sketches, Holes and patterns to `part`.
pub fn build_plate(part: &mut Value, read: &PlateRead) -> Result<Made, String> {
    let (n, f, theta) = (read.n, read.frame, read.theta);
    let (c, s) = (js::cos(theta), js::sin(theta));
    let mid = read.mid;
    let uv = |x: f64, y: f64| -> P2 {
        let (a, b) = (x + mid[0], y + mid[1]);
        [tidy(c * a - s * b, 9), tidy(s * a + c * b, 9)]
    };
    let mut sk = sketch::new_sketch();
    let center = {
        let [x, y] = uv(0.0, 0.0);
        sketch::add_point(&mut sk, x, y, true)
    };
    enum Used {
        Circle { e: String, p: String, r: f64 },
        Tangent([String; 2]),
    }
    struct Straight {
        dx: f64,
        dy: f64,
        x: f64,
        y: f64,
        a: String,
        b: String,
        outer: bool,
        e: String,
    }
    struct Radius {
        r: f64,
        e: String,
        cp: String,
    }
    let mut used: Vec<Used> = Vec::new();
    let mut radii: Vec<Radius> = Vec::new();
    let mut straight: Vec<Straight> = Vec::new();
    for l in &read.loops {
        if let Some(lc) = &l.circle {
            let [x, y] = uv(lc[0], lc[1]);
            let p = sketch::add_point(&mut sk, x, y, false);
            let e = push_entity(&mut sk, "c", vec![("type", "circle".into()), ("c", p.as_str().into()), ("r", jv::num(lc[2]))]);
            used.push(Used::Circle { e, p, r: lc[2] });
            continue;
        }
        let m = l.pieces.len();
        let pts: Vec<String> = l
            .pieces
            .iter()
            .map(|q| {
                let [x, y] = uv(q.start[0], q.start[1]);
                sketch::add_point(&mut sk, x, y, false)
            })
            .collect();
        let mut ents: Vec<String> = Vec::new();
        for (i, q) in l.pieces.iter().enumerate() {
            let (a, b) = (pts[i].clone(), pts[(i + 1) % m].clone());
            if !q.arc {
                let e = push_entity(&mut sk, "l", vec![("type", "line".into()), ("p1", a.as_str().into()), ("p2", b.as_str().into())]);
                straight.push(Straight { dx: q.dx, dy: q.dy, x: q.x, y: q.y, a, b, outer: l.outer, e: e.clone() });
                ents.push(e);
            } else {
                let [x, y] = uv(q.x, q.y);
                let cp = sketch::add_point(&mut sk, x, y, false);
                let (s0, e0) = if q.ccw { (a, b) } else { (b, a) };
                let e = push_entity(
                    &mut sk,
                    "a",
                    vec![("type", "arc".into()), ("c", cp.as_str().into()), ("s", s0.as_str().into()), ("e", e0.as_str().into())],
                );
                radii.push(Radius { r: q.r, e: e.clone(), cp });
                ents.push(e);
            }
        }
        for (i, q) in l.pieces.iter().enumerate() {
            if q.tangent_end {
                used.push(Used::Tangent([ents[i].clone(), ents[(i + 1) % m].clone()]));
            }
        }
    }
    let mut rel = Rel { sk: &mut sk };
    rel.add("fix", &[&center], None);
    let axis_aligned = theta.abs() < 1e-9;
    if axis_aligned {
        for x in &straight {
            if x.dy == 0.0 {
                rel.add("horizontal", &[&x.e], None);
            } else if x.dx == 0.0 {
                rel.add("vertical", &[&x.e], None);
            }
        }
    }
    for u in &used {
        if let Used::Tangent(r) = u {
            rel.add("tangent", &[&r[0], &r[1]], None);
        }
    }
    let mut first: Vec<usize> = Vec::new();
    for (ai, a) in radii.iter().enumerate() {
        match first.iter().find(|&&q| (radii[q].r - a.r).abs() < 1e-6) {
            Some(&q) => {
                rel.add("equal", &[&radii[q].e, &a.e], None);
            }
            None => {
                first.push(ai);
                rel.add("radius", &[&a.e], Some(a.r));
            }
        }
    }
    for u in &used {
        if let Used::Circle { e, p, r } = u {
            rel.add("radius", &[e], Some(*r));
            rel.add("hdistance", &[&center, p], None);
            rel.add("vdistance", &[&center, p], None);
        }
    }
    if axis_aligned {
        for vertical in [true, false] {
            let ty = if vertical { "hdistance" } else { "vdistance" };
            let mut list: Vec<&Straight> =
                straight.iter().filter(|x| x.outer && (if vertical { x.dx == 0.0 } else { x.dy == 0.0 })).collect();
            list.sort_by(|p, q| {
                let (a, b) = if vertical { (p.x, q.x) } else { (p.y, q.y) };
                (a - b).partial_cmp(&0.0).unwrap_or(core::cmp::Ordering::Equal)
            });
            if list.len() >= 2 {
                rel.add(ty, &[&list[0].a, &list[list.len() - 1].a], None);
            }
            for x in &list {
                rel.add(ty, &[&center, &x.a], None);
            }
        }
        for x in straight.iter().filter(|q| !q.outer) {
            if x.dx == 0.0 || x.dy == 0.0 {
                rel.add(if x.dx == 0.0 { "hdistance" } else { "vdistance" }, &[&center, &x.a], None);
            }
        }
    }
    for a in &radii {
        rel.add("hdistance", &[&center, &a.cp], None);
        rel.add("vdistance", &[&center, &a.cp], None);
    }
    for x in &straight {
        for p in [&x.a, &x.b] {
            rel.add("hdistance", &[&center, p], None);
            rel.add("vdistance", &[&center, p], None);
        }
    }
    let solved = crate::solver::solve_sketch(&mut sk, None, None);

    let at = vec::mul(n, read.base);
    let plane_ref = json!({ "kind": "fixed", "o": at.map(|v| tidy(v, 9)), "n": n.map(|v| tidy(v, 12)) });
    let sketch_f = part::add_feature(part, "sketch", &json!({ "plane": plane_ref, "sketch": sk }))?;
    let extrude = part::add_feature(part, "extrude", &json!({ "sketch": sketch_f["id"], "depth": read.thickness }))?;

    let world = |x: f64, y: f64, h: f64| -> V3 {
        let [u, v] = uv(x, y);
        vec::add(vec::add(vec::add(f.o, vec::mul(f.x, u)), vec::mul(f.y, v)), vec::mul(n, h))
    };
    let dir_of = |x: f64, y: f64| -> V3 {
        let d = vec::add(vec::mul(f.x, c * x - s * y), vec::mul(f.y, s * x + c * y));
        vec::norm(d)
    };
    let mut made = Made {
        sketch: sketch_f,
        extrude: extrude.clone(),
        holes: Vec::new(),
        patterns: Vec::new(),
        dof: solved.dof,
        conflicts: solved.conflicts.len(),
    };
    for hg in &read.groups {
        let HoleGroup { group: g, holes } = hg;
        let gh = |i: usize| holes.get(i).and_then(|&k| read.holes.get(k));
        let mut seed: P2;
        let mut pattern: Option<(&str, Value)> = None;
        match g.kind {
            "grid" => {
                let has: std::collections::HashSet<(i64, i64)> = g.cells.iter().map(|c| (c[0], c[1])).collect();
                let corner = [[0, 0], [g.nx - 1, 0], [0, g.ny - 1], [g.nx - 1, g.ny - 1]]
                    .into_iter()
                    .find(|c| has.contains(&(c[0], c[1])))
                    .unwrap_or([0, 0]);
                let sx = if corner[0] != 0 { -1.0 } else { 1.0 };
                let sy = if corner[1] != 0 { -1.0 } else { 1.0 };
                seed = [g.origin[0] + corner[0] as f64 * g.dx, g.origin[1] + corner[1] as f64 * g.dy];
                let mut skip: Vec<i64> = Vec::new();
                for j in 0..g.ny {
                    for i in 0..g.nx {
                        let ci = corner[0] + (sx as i64) * i;
                        let cj = corner[1] + (sy as i64) * j;
                        if !has.contains(&(ci, cj)) {
                            skip.push(i + j * g.nx);
                        }
                    }
                }
                let (a_dir, a_sign) = axis_ref(dir_of(sx, 0.0));
                let (b_dir, b_sign) = axis_ref(dir_of(0.0, sy));
                let mut props = json!({ "dir": a_dir, "spacing": tidy(g.dx * a_sign, 6), "count": g.nx, "dir2": b_dir, "spacing2": tidy(g.dy * b_sign, 6), "count2": g.ny });
                if !skip.is_empty() {
                    jv::set(&mut props, "skip", json!(skip));
                }
                pattern = Some(("lpattern", props));
            }
            "row" => {
                seed = g.origin;
                let (a_dir, a_sign) = axis_ref(dir_of(g.dir[0], g.dir[1]));
                pattern = Some(("lpattern", json!({ "dir": a_dir, "spacing": tidy(g.step * a_sign, 6), "count": holes.len() })));
            }
            "circle" => {
                seed = [g.cx + g.r * js::cos(g.start), g.cy + g.r * js::sin(g.start)];
                let mut near = gh(0);
                for i in 1..holes.len() {
                    if let (Some(h), Some(b)) = (gh(i), near) {
                        if js::hypot2(h.x - seed[0], h.y - seed[1]) < js::hypot2(b.x - seed[0], b.y - seed[1]) {
                            near = Some(h);
                        }
                    }
                }
                if let Some(nh) = near {
                    seed = [nh.x, nh.y];
                }
                let o = world(g.cx, g.cy, 0.0).map(|v| tidy(v, 9));
                pattern = Some((
                    "cpattern",
                    json!({ "axis": { "kind": "fixed", "o": o, "d": n.map(|v| tidy(v, 12)) }, "count": holes.len(), "angle": tidy(js::round(g.angle / 0.5) * 0.5, 6) }),
                ));
            }
            _ => {
                seed = gh(0).map_or([0.0, 0.0], |h| [h.x, h.y]);
            }
        }
        let Some(h) = gh(0) else { continue };
        let top = h.side > 0;
        let out = if top { n } else { vec::mul(n, -1.0) };
        let p = world(seed[0], seed[1], if top { read.thickness } else { 0.0 });
        let hf = vec::frame_for(out, p);
        let at2 = [tidy(vec::dot(vec::sub(p, hf.o), hf.x), 9), tidy(vec::dot(vec::sub(p, hf.o), hf.y), 9)];
        let mut hs = sketch::new_sketch();
        let mp = world(0.0, 0.0, if top { read.thickness } else { 0.0 });
        let c2 = sketch::add_point(&mut hs, tidy(vec::dot(vec::sub(mp, hf.o), hf.x), 9), tidy(vec::dot(vec::sub(mp, hf.o), hf.y), 9), true);
        let pt = sketch::add_point(&mut hs, at2[0], at2[1], false);
        let _ = sketch::add_constraint(&mut hs, "fix", std::slice::from_ref(&c2), None, None);
        for ty in ["hdistance", "vdistance"] {
            let _ = sketch::add_constraint(&mut hs, ty, &[c2.clone(), pt.clone()], None, None);
        }
        let hsk = part::add_feature(
            part,
            "sketch",
            &json!({ "plane": { "kind": "face", "feature": extrude["id"], "face": if top { "end" } else { "start" } }, "sketch": hs }),
        )?;
        let mut props = json!({ "sketch": hsk["id"], "kind": h.kind, "d": h.d, "through": h.through, "depth": if h.through { read.thickness } else { h.depth } });
        if h.kind == "cbore" {
            jv::set(&mut props, "cboreD", jv::num(h.cbore_d.unwrap_or(f64::NAN)));
            jv::set(&mut props, "cboreDepth", jv::num(h.cbore_depth.unwrap_or(f64::NAN)));
        }
        if h.kind == "csink" {
            jv::set(&mut props, "csinkD", jv::num(h.csink_d.unwrap_or(f64::NAN)));
            jv::set(&mut props, "csinkAngle", jv::num(h.csink_angle.unwrap_or(f64::NAN)));
        }
        let hole = part::add_feature(part, "hole", &props)?;
        let hole_id = hole["id"].clone();
        made.holes.push(hole);
        if let Some((ty, mut pp)) = pattern {
            let mut all = json!({ "seeds": [hole_id] });
            if let (Some(a), Some(b)) = (all.as_object_mut(), pp.as_object_mut()) {
                for (k, v) in b.iter() {
                    a.insert(k.clone(), v.clone());
                }
            }
            made.patterns.push(part::add_feature(part, ty, &all)?);
        }
    }
    Ok(made)
}

// ------------------------------------------------------------------------------------------------ from the part, and in words

const PASSIVE: [&str; 5] = ["sketch", "sketch3d", "plane", "axis", "point"];

/// What `plateSource` finds: the one opened body in the part's own space (with a STEP file's exact faces), or why not.
#[derive(Clone, Debug)]
pub enum Source {
    Ok { positions: Vec<f64>, indices: Vec<u32>, surfs: Option<Vec<Surf>>, feature_id: String },
    Refused { why: &'static str },
}

/// `isZero(place)`.
fn place_is_zero(p: Option<&Value>) -> bool {
    let Some(p) = p.filter(|v| !v.is_null()) else { return true };
    let id = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
    let r: Vec<f64> = jv::arr(p.get("r")).iter().map(|v| v.as_f64().unwrap_or(f64::NAN)).collect();
    let t: Vec<f64> = jv::arr(p.get("t")).iter().map(|v| v.as_f64().unwrap_or(f64::NAN)).collect();
    r.iter().enumerate().all(|(i, v)| (v - id.get(i).copied().unwrap_or(0.0)).abs() < 1e-12) && t.iter().all(|v| v.abs() < 1e-12)
}
fn turn9(r: &[f64], p: V3) -> V3 {
    let g = |i: usize| r.get(i).copied().unwrap_or(0.0);
    [g(0) * p[0] + g(1) * p[1] + g(2) * p[2], g(3) * p[0] + g(4) * p[1] + g(5) * p[2], g(6) * p[0] + g(7) * p[1] + g(8) * p[2]]
}
/// `stepMaps(f, scale)` of import-place.js: file coordinates → the part's, for an import step (`at` for points, `dir` for directions).
pub fn step_maps(f: &Value, scale: f64) -> (impl Fn(V3) -> V3 + '_, impl Fn(V3) -> V3 + '_) {
    let zup = f.get("up").and_then(Value::as_str) != Some("y");
    let place = if place_is_zero(f.get("place")) { None } else { f.get("place") };
    let rot = place.map(|p| jv::arr(p.get("r")).iter().map(|v| v.as_f64().unwrap_or(f64::NAN)).collect::<Vec<f64>>());
    let tr = place.map(|p| jv::arr(p.get("t")).iter().map(|v| v.as_f64().unwrap_or(f64::NAN)).collect::<Vec<f64>>());
    let rot2 = rot.clone();
    let at = move |p: V3| -> V3 {
        let q = if zup { [p[0] * scale, p[2] * scale, -p[1] * scale] } else { [p[0] * scale, p[1] * scale, p[2] * scale] };
        match (&rot, &tr) {
            (Some(r), Some(t)) => vec::add(
                turn9(r, q),
                [t.first().copied().unwrap_or(0.0), t.get(1).copied().unwrap_or(0.0), t.get(2).copied().unwrap_or(0.0)],
            ),
            _ => q,
        }
    };
    let dir = move |d: V3| -> V3 {
        let q = if zup { [d[0], d[2], -d[1]] } else { d };
        match &rot2 {
            Some(r) => turn9(r, q),
            None => q,
        }
    };
    (at, dir)
}

/// `plateSource(part)`: what a part offers to read: its one opened body, in the part's own space, else why not
/// (`no_import` or `other_steps`).
pub fn plate_source(part: &Value) -> Source {
    let feats = part::features(part);
    let imports: Vec<&Value> = feats
        .iter()
        .filter(|f| jv::is_str(f.get("type"), "import") && jv::truthy(f.get("mesh")) && !jv::truthy(f.get("suppressed")))
        .collect();
    if imports.len() != 1 {
        return Source::Refused { why: if imports.is_empty() { "no_import" } else { "other_steps" } };
    }
    let f = imports[0];
    if feats.iter().any(|g| !std::ptr::eq(g, f) && !jv::truthy(g.get("suppressed")) && !PASSIVE.contains(&jv::s(g, "type"))) {
        return Source::Refused { why: "other_steps" };
    }
    let Some(mesh) = f.get("mesh") else { return Source::Refused { why: "no_import" } };
    let Ok(src) = mesh_import::decode_mesh(mesh) else { return Source::Refused { why: "other_steps" } };
    let units = f.get("units").and_then(Value::as_str).unwrap_or("");
    let s = UNITS.iter().find(|(k, _)| *k == units).map_or(1.0, |(_, v)| *v);
    let (at, dir) = step_maps(f, s);
    let mut positions = vec![0.0; src.positions.len()];
    for (i, p) in src.positions.chunks_exact(3).enumerate() {
        let q = at([p[0], p[1], p[2]]);
        positions[i * 3] = q[0];
        positions[i * 3 + 1] = q[1];
        positions[i * 3 + 2] = q[2];
    }
    let surfs = src.round.as_ref().map(|(ss, _)| {
        ss.iter()
            .map(|q| {
                let v3 = |k: &str| -> V3 {
                    let a = jv::arr(q.get(k));
                    [0, 1, 2].map(|i| a.get(i).and_then(Value::as_f64).unwrap_or(0.0))
                };
                match q.get("type").and_then(Value::as_str) {
                    Some("plane") => Surf { kind: SurfKind::Plane, n: dir(v3("n")), o: at(v3("o")), d: [0.0; 3], r: 0.0 },
                    Some("cylinder") => {
                        Surf { kind: SurfKind::Cylinder, n: [0.0; 3], o: at(v3("o")), d: dir(v3("d")), r: jv::n(q, "r") * s }
                    }
                    _ => Surf { kind: SurfKind::Other, n: [0.0; 3], o: [0.0; 3], d: [0.0; 3], r: 0.0 },
                }
            })
            .collect()
    });
    Source::Ok { positions, indices: src.indices, surfs, feature_id: js::str_of(f.get("id")) }
}

/// What `tryPlate` returns: the read (or why not), what was made in a scratch part and the check.
#[derive(Clone, Debug)]
pub struct Tried {
    pub read: Result<PlateRead, (String, Value)>,
    pub made: Option<Made>,
    pub check: Option<Check>,
}

/// `tryPlate(env, source)`: read the source, build it into a scratch part, rebuild that and measure it.
pub fn try_plate(source: &Source) -> Tried {
    let refused = |why: &str, vars: Value| Tried { read: Err((why.to_string(), vars)), made: None, check: None };
    let (positions, indices, surfs) = match source {
        Source::Refused { why } => return refused(why, json!({})),
        Source::Ok { positions, indices, surfs, .. } => (positions, indices, surfs),
    };
    let read = match crate::plate_read::read_plate(positions, indices, surfs.as_deref()) {
        Ok(r) => r,
        Err(e) => return Tried { read: Err((e.why, e.vars)), made: None, check: None },
    };
    let mut scratch = part::new_part("Plate");
    jv::set(&mut scratch, "resolution", 256.into());
    let made = match build_plate(&mut scratch, &read) {
        Ok(m) => m,
        Err(e) => return refused("rebuild", json!({ "why": e })),
    };
    let r = kernel::regenerate(&scratch, None);
    let bad = r.results.values().find(|v| jv::is_str(v.get("status"), "error") || jv::is_str(v.get("status"), "skipped"));
    let stats = r.stats.as_ref();
    if bad.is_some() || r.raw_mesh.is_none() || stats.is_none_or(|s| jv::n(s, "bodies") != 1.0) {
        let why = bad.map(|v| js::str_of(v.get("message"))).unwrap_or_default();
        return refused("rebuild", json!({ "why": why }));
    }
    let Some(mesh) = r.raw_mesh.as_ref() else { return refused("rebuild", json!({ "why": "" })) };
    let volume = stats.map(|s| jv::n(s, "volume"));
    let check = check_plate(&read, &mesh.positions, &mesh.indices, volume, 3000);
    if !check.ok {
        let vars = json!({ "max": tidy(check.max, 3), "mean": tidy(check.mean, 3), "noise": tidy(read.noise, 3) });
        return Tried { read: Err(("apart".to_string(), vars)), made: None, check: Some(check) };
    }
    Tried { read: Ok(read), made: Some(made), check: Some(check) }
}

/// `makeEditable(P, part, source, read, check)`: build the plate into the part, its steps after the opened body, which becomes a
/// hidden reference body.
pub fn make_editable(part: &mut Value, feature_id: &str, read: &PlateRead, check: Option<&Check>) -> Result<Made, String> {
    let mut made = build_plate(part, read)?;
    if let Some(fs) = part.get_mut("features").and_then(Value::as_array_mut) {
        if let Some(f) = fs.iter_mut().find(|f| js::str_of(f.get("id")) == feature_id) {
            jv::set(f, "reference", true.into());
        }
    }
    let mut info = part.get("bodyInfo").filter(|v| v.is_object()).cloned().unwrap_or_else(|| json!({}));
    let mut mine = info.get(feature_id).filter(|v| v.is_object()).cloned().unwrap_or_else(|| json!({}));
    jv::set(&mut mine, "hidden", true.into());
    jv::set(&mut info, feature_id, mine);
    jv::set(part, "bodyInfo", info);
    let res = js::max(jv::as_num(part.get("resolution")).filter(|v| *v != 0.0).unwrap_or(0.0), 256.0);
    jv::set(part, "resolution", jv::num(res));
    jv::set(part, "rollback", Value::Null);
    if let Some(c) = check {
        let vd = c.volume_diff.map_or(Value::Null, |v| jv::num(tidy(v, 6)));
        jv::set(
            &mut made.extrude,
            "plateCheck",
            json!({ "max": tidy(c.max, 4), "mean": tidy(c.mean, 4), "volumeDiff": vd, "noise": tidy(read.noise, 4) }),
        );
        let ex_id = js::str_of(made.extrude.get("id"));
        let pc = made.extrude.get("plateCheck").cloned().unwrap_or(Value::Null);
        if let Some(fs) = part.get_mut("features").and_then(Value::as_array_mut) {
            if let Some(f) = fs.iter_mut().find(|f| js::str_of(f.get("id")) == ex_id) {
                jv::set(f, "plateCheck", pc);
            }
        }
    }
    Ok(made)
}

/// `plateFacts({ read, made, check })`: the read plate as plain facts.
pub fn plate_facts(read: &Result<PlateRead, (String, Value)>, dof: Option<usize>, check: Option<&Check>) -> Value {
    let read = match read {
        Err((why, vars)) => return json!({ "plate": false, "why": why, "vars": vars }),
        Ok(r) => r,
    };
    let loop_facts = |l: &crate::plate_read::RLoop| -> Value {
        if let Some(c) = &l.circle {
            return json!({ "circle": 2.0 * c[2] });
        }
        let mut radii: Vec<f64> = Vec::new();
        for p in l.pieces.iter().filter(|p| p.arc) {
            if !radii.contains(&p.r) {
                radii.push(p.r);
            }
        }
        json!({ "lines": l.pieces.iter().filter(|p| !p.arc).count(), "arcs": l.pieces.iter().filter(|p| p.arc).count(), "radii": radii })
    };
    let holes: Vec<Value> = read
        .holes
        .iter()
        .map(|h| {
            let mut o = json!({ "kind": h.kind, "d": h.d, "through": h.through });
            if let Some(m) = o.as_object_mut() {
                if !h.through {
                    m.insert("depth".into(), json!(h.depth));
                }
                if h.kind == "cbore" {
                    m.insert("cboreD".into(), json!(h.cbore_d));
                    m.insert("cboreDepth".into(), json!(h.cbore_depth));
                }
                if h.kind == "csink" {
                    m.insert("csinkD".into(), json!(h.csink_d));
                    m.insert("csinkAngle".into(), json!(h.csink_angle));
                }
            }
            o
        })
        .collect();
    let patterns: Vec<Value> = read
        .groups
        .iter()
        .filter(|g| g.group.kind != "single")
        .map(|g: &HoleGroup| {
            let gr: &Group = &g.group;
            let mut o = json!({ "type": gr.kind, "count": g.holes.len() });
            if let Some(m) = o.as_object_mut() {
                match gr.kind {
                    "grid" => {
                        m.insert("rows".into(), json!(gr.ny));
                        m.insert("columns".into(), json!(gr.nx));
                        m.insert("step".into(), json!([tidy(gr.dx, 3), tidy(gr.dy, 3)]));
                    }
                    "row" => {
                        m.insert("step".into(), json!(tidy(gr.step, 3)));
                    }
                    _ => {
                        m.insert("diameter".into(), json!(tidy(2.0 * gr.r, 3)));
                        m.insert("angle".into(), json!(tidy(gr.angle, 1)));
                    }
                }
            }
            o
        })
        .collect();
    json!({
        "plate": true, "units": "mm", "thickness": read.thickness, "size": read.size,
        "outline": loop_facts(&read.loops[0]), "windows": read.loops.iter().skip(1).map(loop_facts).collect::<Vec<_>>(),
        "holes": holes, "patterns": patterns,
        "rounding": { "lengths": read.rounding.step, "holeDiameters": read.rounding.hole, "angles": read.rounding.angle },
        "measured": { "thickness": tidy(read.raw_thickness, 5), "holes": read.raw_holes.iter().map(|(d, dp)| json!({ "d": tidy(*d, 5), "depth": tidy(*dp, 5) })).collect::<Vec<_>>() },
        "scan": read.scan, "noise": tidy(read.noise, 4), "closed": read.closed, "sketchFreedom": dof,
        "distance": check.map(|c| json!({ "max": tidy(c.max, 4), "mean": tidy(c.mean, 4), "volumeDiffPercent": c.volume_diff.map(|v| tidy(v * 100.0, 4)) })),
    })
}

/// `plateWhy(read, t)`: why it is no plate, as a sentence (`t` answers a catalog key with its variables).
pub fn plate_why(why: &str, vars: &Value, t: &dyn Fn(&str, &[(&str, F)]) -> String) -> String {
    t(&format!("plate.why.{why}"), &vars_of(vars))
}
fn vars_of(v: &Value) -> Vec<(&str, F)> {
    v.as_object()
        .map(|o| {
            o.iter()
                .map(|(k, x)| {
                    (
                        k.as_str(),
                        match x {
                            Value::Number(n) => F::N(n.as_f64().unwrap_or(f64::NAN)),
                            Value::String(s) => F::S(s.clone()),
                            other => F::S(other.to_string()),
                        },
                    )
                })
                .collect()
        })
        .unwrap_or_default()
}

/// `plateText({ read, made, check }, t, num)`: the preview as sentences, in the order they are read.
pub fn plate_text(
    read: &Result<PlateRead, (String, Value)>,
    dof: Option<usize>,
    check: Option<&Check>,
    t: &dyn Fn(&str, &[(&str, F)]) -> String,
    num: &dyn Fn(f64, usize) -> String,
) -> Vec<String> {
    let read = match read {
        Err((why, vars)) => return vec![t("plate.refused", &[("why", F::S(plate_why(why, vars, t)))])],
        Ok(r) => r,
    };
    let n = |v: f64| F::S(num(v, 3));
    let mut out = vec![t("plate.size", &[("w", n(read.size[0])), ("h", n(read.size[1])), ("t", n(read.thickness))])];
    let o = &read.loops[0];
    if let Some(c) = &o.circle {
        out.push(t("plate.outline_circle", &[("d", n(2.0 * c[2]))]));
    } else {
        out.push(t(
            "plate.outline",
            &[
                ("lines", F::N(o.pieces.iter().filter(|p| !p.arc).count() as f64)),
                ("arcs", F::N(o.pieces.iter().filter(|p| p.arc).count() as f64)),
            ],
        ));
    }
    let mut radii: Vec<f64> = Vec::new();
    for p in o.pieces.iter().filter(|p| p.arc) {
        if !radii.contains(&p.r) {
            radii.push(p.r);
        }
    }
    if !radii.is_empty() {
        out.push(t("plate.radii", &[("list", F::S(radii.iter().map(|r| num(*r, 3)).collect::<Vec<_>>().join(", ")))]));
    }
    if read.loops.len() > 1 {
        out.push(t("plate.windows", &[("n", F::N((read.loops.len() - 1) as f64))]));
    }
    let mut kinds: Vec<(String, usize)> = Vec::new();
    for h in &read.holes {
        let key = match h.kind {
            "cbore" => "plate.hole.cbore",
            "csink" => "plate.hole.csink",
            _ => "plate.hole.simple",
        };
        let big = h.cbore_d.filter(|v| *v != 0.0).or(h.csink_d.filter(|v| *v != 0.0)).unwrap_or(0.0);
        let mut s =
            t(key, &[("d", n(h.d)), ("D", n(big)), ("deep", n(h.cbore_depth.unwrap_or(0.0))), ("angle", n(h.csink_angle.unwrap_or(0.0)))]);
        if !h.through {
            s.push_str(&t("plate.hole.blind", &[("depth", n(h.depth))]));
        }
        match kinds.iter_mut().find(|k| k.0 == s) {
            Some(k) => k.1 += 1,
            None => kinds.push((s, 1)),
        }
    }
    if kinds.is_empty() {
        out.push(t("plate.no_holes", &[]));
    }
    for (kind, c) in &kinds {
        out.push(t("plate.holes", &[("n", F::N(*c as f64)), ("kind", F::S(kind.clone()))]));
    }
    for hg in &read.groups {
        let g = &hg.group;
        let cnt = F::N(hg.holes.len() as f64);
        match g.kind {
            "grid" => out.push(t(
                "plate.pattern.grid",
                &[("n", cnt), ("cols", F::N(g.nx as f64)), ("rows", F::N(g.ny as f64)), ("dx", n(g.dx)), ("dy", n(g.dy))],
            )),
            "row" => out.push(t("plate.pattern.row", &[("n", cnt), ("step", n(g.step))])),
            "circle" => {
                out.push(t("plate.pattern.circle", &[("n", cnt), ("d", F::S(num(2.0 * g.r, 2))), ("angle", F::S(num(g.angle, 1)))]))
            }
            _ => {}
        }
    }
    out.push(t(
        if read.exact { "plate.rounding_exact" } else { "plate.rounding" },
        &[("step", n(read.rounding.step)), ("hole", n(read.rounding.hole)), ("angle", n(read.rounding.angle))],
    ));
    if read.scan {
        out.push(t("plate.scan", &[("noise", F::S(num(read.noise, 3)))]));
    }
    if !read.closed {
        let pct = |v: f64| F::N(js::min(100.0, js::round(100.0 * v)));
        out.push(t("plate.open", &[("a", pct(read.coverage[0])), ("b", pct(read.coverage[1]))]));
    }
    if let Some(c) = check {
        out.push(t("plate.distance", &[("max", F::S(num(c.max, 4))), ("mean", F::S(num(c.mean, 4)))]));
        if let Some(v) = c.volume_diff {
            out.push(t("plate.volume", &[("diff", F::S(num(v * 100.0, 3)))]));
        }
    }
    if let Some(d) = dof {
        out.push(if d != 0 { t("plate.freedom", &[("n", F::N(d as f64))]) } else { t("plate.defined", &[]) });
    }
    out
}
