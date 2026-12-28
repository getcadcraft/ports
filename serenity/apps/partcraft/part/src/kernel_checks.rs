//! The parts of kernel.js (0.17.0) that stand on plain numbers and lists, not on the mesh library's bodies: whether a round
//! or a rim round fits (`checkRoundFits`, `checkRimFits`), the wall test and the tangent chain of faces, the flat-face hints
//! of a mesh body, the runs of a coloured import, several solids read as one, a nut pocket's corners and the merged table
//! of sketch frames. Every function follows the JavaScript's order of operations so the numbers agree.
//!
//! Not here (they work on a live build context `ctx` with manifold handles, which has no JavaScript oracle under node):
//! the checkpoints, `keepFarEdge`, `arcTips`, `cornerTools`, the shell and draft checks, the linked-body functions.

use crate::fillet_second_words::second_words;
use crate::i18n::{F, t};
use crate::js;
use crate::rim_corners_words::rim_words;
use crate::vec::{V3, cross, dot, len, norm, sub};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet, VecDeque};

/// A `FeatureError`: the words, and the `info` the button that finds the largest size reads.
#[derive(Clone, Debug, PartialEq)]
pub struct FeatureError {
    pub message: String,
    pub info: Option<Value>,
}
fn fail<T>(message: String, info: Option<Value>) -> Result<T, FeatureError> {
    Err(FeatureError { message, info })
}
fn n(x: f64) -> F {
    F::S(js::num_str(x))
}

/// A face of the named body, as `isWall` reads it.
#[derive(Clone, Debug)]
pub struct WallFace {
    pub ty: String,
    pub n: V3,
    pub axis_d: V3,
}
/// `isWall(fc, pull)`: a wall along the pull: a flat face not facing along it, or a cylinder or cone whose axis is along it.
pub fn is_wall(fc: &WallFace, pull: V3) -> bool {
    if fc.ty == "plane" {
        dot(fc.n, pull).abs() < 0.7
    } else {
        (fc.ty == "cylinder" || fc.ty == "cone") && dot(norm(fc.axis_d), pull).abs() > js::cos(0.5 * std::f64::consts::PI / 180.0)
    }
}

/// `hexPocket(f, x, y)`: the six corners of a nut's pocket (`turn` degrees, `nutAF` across flats).
pub fn hex_pocket(turn: f64, nut_af: f64, x: f64, y: f64) -> [[f64; 2]; 6] {
    [0.0, 1.0, 2.0, 3.0, 4.0, 5.0].map(|k| {
        let a = (turn + 60.0 * k) * std::f64::consts::PI / 180.0;
        let r = nut_af / js::sqrt(3.0);
        [x + r * js::cos(a), y + r * js::sin(a)]
    })
}

/// One edge and face of a round (`rows` of `checkRoundFits`).
#[derive(Clone, Debug)]
pub struct RoundRow {
    pub s: f64,
    pub reach: f64,
    pub size: f64,
    pub keepable: bool,
    pub two: bool,
    pub face: String,
    pub u: V3,
    pub a: V3,
    /// The edge's name, when it is a rim edge.
    pub edge: Option<F>,
}
fn edge_truthy(e: &Option<F>) -> bool {
    match e {
        None => false,
        Some(F::N(x)) => *x != 0.0 && !x.is_nan(),
        Some(F::S(s)) => !s.is_empty(),
    }
}
struct Why {
    one: bool,
    room: f64,
    size: f64,
    hint: bool,
    two: bool,
    edges: Option<[F; 2]>,
}
/// `checkRoundFits(rows, rim)`: every round must land on its faces. Fails in words with the largest radius that works.
pub fn check_round_fits(rows: &[RoundRow], rim: bool) -> Result<(), FeatureError> {
    let tol = 1e-9;
    let mut ratio = f64::INFINITY;
    let mut why: Option<Why> = None;
    let say = |v: f64| js::num_str(js::round(v * 10.0) / 10.0);
    for r in rows {
        if r.s > r.reach * (1.0 + tol) {
            let q = r.reach / r.s;
            if q < ratio {
                ratio = q;
                why = Some(Why { one: true, room: r.reach, size: r.size, hint: r.keepable, two: r.two, edges: None });
            }
        }
    }
    for i in 0..rows.len() {
        for j in (i + 1)..rows.len() {
            let (p, q) = (&rows[i], &rows[j]);
            if p.face != q.face || dot(p.u, q.u) > -0.99 {
                continue;
            }
            let gap = dot(sub(q.a, p.a), p.u);
            if gap > 0.0 && p.s + q.s > gap * (1.0 + tol) {
                let k = gap / (p.s + q.s);
                if k < ratio {
                    ratio = k;
                    let edges = match (&p.edge, &q.edge) {
                        (Some(a), Some(b)) if rim && edge_truthy(&p.edge) && edge_truthy(&q.edge) => Some([a.clone(), b.clone()]),
                        _ => None,
                    };
                    why = Some(Why { one: false, room: gap, size: js::max(p.size, q.size), hint: false, two: p.two || q.two, edges });
                }
            }
        }
    }
    let Some(why) = why else { return Ok(()) };
    let max = f64_floor(why.size * ratio * 10.0 + 1e-6) / 10.0;
    let info = Some(json!({ "code": "round_no_fit", "max": max, "ratio": ratio }));
    let vars = [("size", n_s(say(why.size))), ("room", n_s(say(why.room))), ("max", n_s(say(max)))];
    if why.two {
        return fail(second_words(if why.one { "kernel.mesh.fillet_two_room" } else { "kernel.mesh.fillet_two_room_two" }, &vars), info);
    }
    if let Some([a, b]) = why.edges {
        let v = [("a", a), ("b", b), ("size", n_s(say(why.size))), ("room", n_s(say(why.room))), ("max", n_s(say(max)))];
        return fail(rim_words("kernel.mesh.round_too_big_rim", &v), info);
    }
    let key = if why.one {
        if why.hint { "kernel.mesh.round_too_big_keep" } else { "kernel.mesh.round_too_big" }
    } else {
        "kernel.mesh.round_too_big_two"
    };
    fail(t(key, &vars), info)
}
fn n_s(s: String) -> F {
    F::S(s)
}

/// What a rim's shape says (`r.sh` of `checkRimFits`).
#[derive(Clone, Debug)]
pub struct RimShape {
    pub wall: f64,
    pub room: f64,
    pub ur: f64,
    pub r: f64,
    pub partial: bool,
    pub wall_face: String,
    pub plane_face: String,
    pub c: V3,
}
#[derive(Clone, Debug)]
pub struct Rim {
    pub sh: RimShape,
    pub dw: f64,
    pub ds: f64,
    pub two: bool,
    pub size: f64,
    pub face: String,
}
/// A straight edge's round that shares a rim's face (`fits`).
#[derive(Clone, Debug)]
pub struct RimFit {
    pub face: String,
    pub a: V3,
    pub u: V3,
    pub s: f64,
}
/// `checkRimFits(rims, fits, what)`: a round or bevel on a rim must stay within the wall's height, the circle's radius and
/// the flat face's width; two of them on one wall or one face share that room.
pub fn check_rim_fits(rims: &[Rim], fits: &[RimFit], what: &str) -> Result<(), FeatureError> {
    let tol = 1e-6;
    let say = |v: f64| js::num_str(f64_floor(v * 100.0 + 1e-4) / 100.0);
    for r in rims {
        let (wall, room, ur, big_r) = (r.sh.wall, r.sh.room, r.sh.ur, r.sh.r);
        let (qw, qr) = (wall / r.dw, room / r.ds);
        if js::min(qw, qr) >= 1.0 - tol {
            continue;
        }
        let key = if qw <= qr {
            "kernel.mesh.rim_wall"
        } else if ur < 0.0 && room >= big_r * (1.0 - tol) {
            "kernel.mesh.rim_radius"
        } else {
            "kernel.mesh.rim_room"
        };
        let lim = if r.two { if qw <= qr { r.dw } else { r.ds } } else { r.size };
        let m = js::min(qw, qr);
        let vars = [
            ("what", F::S(what.to_string())),
            ("size", n_s(say(lim))),
            ("room", n_s(say(if m == qw { wall } else { room }))),
            ("max", n_s(js::num_str(f64_floor(lim * m * 10.0 + 1e-4) / 10.0))),
        ];
        return fail(t(key, &vars), Some(json!({ "code": "rim_no_fit", "max": f64_floor(r.size * m * 10.0 + 1e-4) / 10.0, "ratio": m })));
    }
    let shared = |room: f64| -> Result<(), FeatureError> {
        fail(
            t("kernel.mesh.rim_shared", &[("what", F::S(what.to_string())), ("room", n_s(say(js::max(0.0, room))))]),
            Some(json!({ "code": "rim_shared" })),
        )
    };
    for (i, p) in rims.iter().enumerate() {
        for q in &rims[i + 1..] {
            if p.sh.partial || q.sh.partial {
                continue;
            }
            if p.sh.wall_face == q.sh.wall_face && p.dw + q.dw > p.sh.wall * (1.0 + tol) {
                shared(p.sh.wall)?;
            }
            if p.sh.plane_face != q.sh.plane_face {
                continue;
            }
            let apart = len(sub(p.sh.c, q.sh.c));
            if p.sh.ur > 0.0 && q.sh.ur > 0.0 {
                let gap = apart - p.sh.r - q.sh.r;
                if p.ds + q.ds > gap * (1.0 + tol) {
                    shared(gap)?;
                }
            } else if p.sh.ur != q.sh.ur {
                let gap = (p.sh.r - q.sh.r).abs() - apart;
                if p.ds + q.ds > gap * (1.0 + tol) {
                    shared(gap)?;
                }
            }
        }
        if p.sh.ur < 0.0 {
            continue;
        }
        for s in fits {
            if s.face != p.face {
                continue;
            }
            let gap = dot(sub(p.sh.c, s.a), s.u) - p.sh.r;
            if gap > 0.0 && p.ds + s.s > gap * (1.0 + tol) {
                shared(gap)?;
            }
        }
    }
    Ok(())
}

/// The triangles and faces of a named body, as `tangentChain` reads them.
pub struct ChainBody<'a> {
    pub indices: &'a [u32],
    pub positions: &'a [f32],
    pub tri_face: &'a [i32],
    pub faces: &'a [WallFace],
}
/// `tangentChain(B, start, pull, res)`: the walls that run on tangentially from the faces in `start`.
pub fn tangent_chain(b: &ChainBody, start: &[i32], pull: V3, res: f64) -> Vec<i32> {
    let (idx, pos) = (b.indices, b.positions);
    let nt = idx.len() / 3;
    let tol = js::cos(js::max(8.0, 270.0 / js::max(res, 8.0)) * std::f64::consts::PI / 180.0);
    let g = |ti: usize, k: usize| -> V3 {
        let v = idx[ti * 3 + k] as usize * 3;
        [f64::from(pos[v]), f64::from(pos[v + 1]), f64::from(pos[v + 2])]
    };
    let tri_n = |ti: usize| norm(cross(sub(g(ti, 1), g(ti, 0)), sub(g(ti, 2), g(ti, 0))));
    let mut order: Vec<u64> = Vec::new();
    let mut edges: HashMap<u64, Vec<usize>> = HashMap::new();
    for ti in 0..nt {
        for k in 0..3 {
            let (u, v) = (u64::from(idx[ti * 3 + k]), u64::from(idx[ti * 3 + (k + 1) % 3]));
            let key = if u < v { (u << 32) | v } else { (v << 32) | u };
            match edges.get_mut(&key) {
                Some(l) => l.push(ti),
                None => {
                    order.push(key);
                    edges.insert(key, vec![ti]);
                }
            }
        }
    }
    let mut nb: HashMap<i32, Vec<i32>> = HashMap::new();
    let mut link = |a: i32, c: i32| {
        let l = nb.entry(a).or_default();
        if !l.contains(&c) {
            l.push(c);
        }
    };
    for key in &order {
        let tris = &edges[key];
        if tris.len() != 2 {
            continue;
        }
        let (fa, fb) = (b.tri_face[tris[0]], b.tri_face[tris[1]]);
        if fa < 0 || fb < 0 || fa == fb {
            continue;
        }
        if dot(tri_n(tris[0]), tri_n(tris[1])) >= tol {
            link(fa, fb);
            link(fb, fa);
        }
    }
    let mut seen: HashSet<i32> = start.iter().copied().collect();
    let mut out = Vec::new();
    let mut todo: VecDeque<i32> = start.iter().copied().collect();
    while let Some(a) = todo.pop_front() {
        for &c in nb.get(&a).map_or(&[][..], Vec::as_slice) {
            if !seen.contains(&c) && b.faces.get(c as usize).is_some_and(|f| is_wall(f, pull)) {
                seen.insert(c);
                out.push(c);
                todo.push_back(c);
            }
        }
    }
    out
}

/// A mesh body's runs, as `faceHintsOf` and `sideBySide` read them (manifold's `getMesh()`).
#[derive(Clone, Debug, PartialEq)]
pub struct GlMesh {
    pub num_prop: usize,
    pub vert_properties: Vec<f32>,
    pub tri_verts: Vec<u32>,
    pub face_id: Option<Vec<u32>>,
    pub run_index: Vec<u32>,
    pub run_original_id: Vec<u32>,
}
/// `faceHintsOf(gm, hints)`: triangles of a body made from a mesh know their flat face from manifold's faceID. →
/// per triangle the surface index in its tool's list, -1 none, -2 not known; `None` when no such tool is in the body.
pub fn face_hints_of(gm: &GlMesh, hints: &[(u32, u32)]) -> Option<Vec<i32>> {
    if hints.is_empty() {
        return None;
    }
    let runs = &gm.run_index;
    let ids = &gm.run_original_id;
    let mut out: Option<Vec<i32>> = None;
    for r in 0..runs.len().saturating_sub(1) {
        let Some(k) = ids.get(r).and_then(|id| hints.iter().find(|(h, _)| h == id)).map(|(_, k)| *k) else { continue };
        let Some(fid) = gm.face_id.as_ref().filter(|f| !f.is_empty()) else { continue };
        let o = out.get_or_insert_with(|| vec![-2; gm.tri_verts.len() / 3]);
        for ti in (runs[r] / 3) as usize..(runs[r + 1] / 3) as usize {
            if let Some(slot) = o.get_mut(ti) {
                *slot = match fid.get(ti) {
                    Some(f) if *f < k => *f as i32,
                    _ => -1,
                };
            }
        }
    }
    out
}

/// A group of one colour in one solid.
#[derive(Clone, Debug, PartialEq)]
pub struct StyleGroup {
    pub n: usize,
    pub body: usize,
    pub colour: Option<String>,
}
/// `styleRuns(f, nt)`: the runs of a coloured import: triangles grouped by (solid, colour). `None` when the feature has no
/// colour (one run).
pub fn style_runs(f: &Value, nt: usize) -> Option<(Vec<StyleGroup>, Vec<u32>)> {
    let solids = f.get("solids")?.as_array().filter(|s| !s.is_empty())?;
    let fc = f.get("fcol").filter(|v| !v.is_null());
    let has_colour = |s: &Value| s.get("colour").is_some_and(|c| !matches!(c, Value::Null | Value::Bool(false)) && c.as_str() != Some(""));
    let fc_has = fc.is_some_and(|fc| fc.get("p").and_then(Value::as_array).is_some_and(|p| !p.is_empty()));
    if !solids.iter().any(has_colour) && !fc_has {
        return None;
    }
    let r: Vec<f64> = fc
        .and_then(|fc| fc.get("r"))
        .and_then(Value::as_array)
        .map(|a| a.iter().map(|v| v.as_f64().unwrap_or(f64::NAN)).collect())
        .unwrap_or_default();
    let p: Vec<Value> = fc.and_then(|fc| fc.get("p")).and_then(Value::as_array).cloned().unwrap_or_default();
    let mut groups: Vec<StyleGroup> = Vec::new();
    let mut ix: HashMap<String, usize> = HashMap::new();
    let mut group_of = vec![0u32; nt];
    let (mut ti, mut ri) = (0usize, 0usize);
    let mut left = if fc.is_some() { r.first().copied().unwrap_or(f64::NAN) } else { 0.0 };
    for (body, s) in solids.iter().enumerate() {
        let tris = s.get("tris").and_then(Value::as_f64).unwrap_or(0.0);
        let mut k = 0.0;
        while k < tris {
            let mut c: Option<String> = s.get("colour").and_then(Value::as_str).filter(|c| !c.is_empty()).map(str::to_string);
            if fc.is_some() {
                while left == 0.0 && ri + 2 < r.len() {
                    ri += 2;
                    left = r[ri];
                }
                let x = r.get(ri + 1).copied().unwrap_or(f64::NAN);
                if x >= 0.0 {
                    c = p.get(x as usize).and_then(Value::as_str).map(str::to_string);
                }
                left -= 1.0;
            }
            let key = format!("{body}|{}", c.clone().unwrap_or_default());
            let g = *ix.entry(key).or_insert_with(|| {
                groups.push(StyleGroup { n: 0, body, colour: c.clone() });
                groups.len() - 1
            });
            groups[g].n += 1;
            if ti < nt {
                group_of[ti] = g as u32;
            }
            k += 1.0;
            ti += 1;
        }
    }
    if ti == nt { Some((groups, group_of)) } else { None }
}

/// A solid's bounding box (manifold's `boundingBox()`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BBox {
    pub min: V3,
    pub max: V3,
}
/// `sideBySide(list)`: several solids as one, for reading only: their triangles side by side, each keeping its run and
/// face numbers. → the merged mesh and the box that holds every box.
pub fn side_by_side(list: &[(GlMesh, BBox)]) -> Option<(GlMesh, BBox)> {
    let np = list.first()?.0.num_prop;
    let (mut vp, mut tv, mut fid, mut ri, mut roi): (Vec<f32>, Vec<u32>, Vec<u32>, Vec<u32>, Vec<u32>) = Default::default();
    for (g, _) in list {
        let v0 = (vp.len() / np) as u32;
        let t0 = tv.len() as u32;
        vp.extend_from_slice(&g.vert_properties);
        tv.extend(g.tri_verts.iter().map(|v| v + v0));
        for i in 0..g.tri_verts.len() / 3 {
            fid.push(g.face_id.as_ref().and_then(|f| f.get(i)).copied().unwrap_or(0));
        }
        for r in 0..g.run_original_id.len() {
            ri.push(g.run_index[r] + t0);
            roi.push(g.run_original_id[r]);
        }
    }
    ri.push(tv.len() as u32);
    let min = [0, 1, 2].map(|k| list.iter().fold(f64::INFINITY, |m, (_, b)| js::min(m, b.min[k])));
    let max = [0, 1, 2].map(|k| list.iter().fold(f64::NEG_INFINITY, |m, (_, b)| js::max(m, b.max[k])));
    Some((
        GlMesh { num_prop: np, vert_properties: vp, tri_verts: tv, face_id: Some(fid), run_index: ri, run_original_id: roi },
        BBox { min, max },
    ))
}

/// `withRounds(ctx)`: the sketch frames, with the frames of the sketches on round faces laid over them (a `Map` of both:
/// a round's key that a frame has too keeps the frame's place in the order and takes the round's value).
pub fn with_rounds<V: Clone>(frames: &[(String, V)], rounds: &[(String, V)]) -> Vec<(String, V)> {
    if rounds.is_empty() {
        return frames.to_vec();
    }
    let mut out: Vec<(String, V)> = frames.to_vec();
    for (k, v) in rounds {
        match out.iter_mut().find(|(o, _)| o == k) {
            Some(e) => e.1 = v.clone(),
            None => out.push((k.clone(), v.clone())),
        }
    }
    out
}

fn f64_floor(x: f64) -> f64 {
    x.floor()
}
