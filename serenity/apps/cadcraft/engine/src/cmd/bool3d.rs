//! boolean3d.js: union, subtract and intersect solids on the 3D tab (0.4 C12) through cc-manifold (the same results as
//! the manifold-3d wasm the JS loads). Solids are welded and moved near their common middle before Manifold sees them
//! (its vertices are 32-bit floats), and back after on the 1 µm grid of the drawing; the result is one group whose
//! coplanar triangles read as one face (meshDef's soft edges).
//!
//! Handle lifetimes follow the JS: the inputs and the result live until the model has changed (its `finally` deletes
//! them), and the two batch unions a subtraction makes are never deleted there — they stay until the end too (the lazy
//! CSG tree only folds a node no other handle holds, so this decides the result).

use crate::curves_round::{Circle, ExactCut, exact_solid, find_rim, is_planar, refine_round, shape_sig};
use cc_m3d::Model;
use cc_m3d::def::face_tris;
use cc_m3d::meshin::{PolyIn, mesh_def_in};
use cc_m3d::model::place;
use cc_m3d::vec::{M4, P3, apply, mmul, translation};
use cc_manifold::{Manifold, Mesh, Status};

/// The catalog's words with fills (the engine's `tv`).
pub type Tv<'a> = &'a dyn Fn(&str, &[(&str, String)]) -> String;

/// Most triangles one solid may bring (the JS runs out of memory long before).
const MAX_TRIS: usize = 8_000_000;
/// Most definitions visited for one solid (definitions placed in each other multiply).
const MAX_VISITS: u64 = 4_000_000;

/// `solidTriangles(model, iid)`: every triangle of a root instance (its definition and the instances inside it), in
/// meters. CadCraft 0.5's copy of the kernel triangulates every face with earcut.
pub fn solid_triangles(model: &Model, iid: f64) -> Vec<[P3; 3]> {
    let mut out = Vec::new();
    let Some(inst) = model.root().and_then(|r| r.insts.get(iid)) else { return out };
    // the JS recursion, depth first in order: a stack of pending (def, matrix, depth), children pushed in reverse
    let mut stack: Vec<(String, M4, u32)> = vec![(inst.def.clone(), inst.m, 0)];
    let mut visits = 0u64;
    cc_m3d::def::with_plain_face_tris(|| {
        while let Some((did, m, depth)) = stack.pop() {
            let Some(d) = model.def(&did) else { continue };
            if depth > 32 {
                continue;
            }
            visits = visits.saturating_add(1);
            if visits > MAX_VISITS || out.len() > MAX_TRIS {
                break;
            }
            for f in d.faces.values() {
                for t in face_tris(d, f) {
                    out.push([apply(&m, d.v(t[0])), apply(&m, d.v(t[1])), apply(&m, d.v(t[2]))]);
                }
            }
            let subs: Vec<(String, M4)> = d.insts.values().map(|s| (s.def.clone(), mmul(&m, &s.m))).collect();
            for (sd, sm) in subs.into_iter().rev() {
                stack.push((sd, sm, depth.saturating_add(1)));
            }
        }
    });
    out
}

/// `toManifold(M, tris, o, label)`: triangles (meters) → a Manifold near `o`; refused when they do not close a volume.
fn to_manifold(tris: &[[P3; 3]], o: P3, label: &str, tv: Tv<'_>) -> Result<Manifold, String> {
    let mut key: std::collections::HashMap<String, u32> = std::collections::HashMap::new();
    let mut verts: Vec<f64> = Vec::new();
    let mut idx: Vec<u32> = Vec::new();
    let mut vid = |p: P3, verts: &mut Vec<f64>| -> u32 {
        let q = [p[0] - o[0], p[1] - o[1], p[2] - o[2]];
        let mut k = String::new();
        for (i, x) in q.iter().enumerate() {
            if i > 0 {
                k.push(',');
            }
            cc_m3d::js::push_num(&mut k, cc_m3d::js::round(x * 1e7));
        }
        if let Some(&i) = key.get(&k) {
            return i;
        }
        let i = u32::try_from(verts.len() / 3).unwrap_or(u32::MAX);
        key.insert(k, i);
        verts.extend_from_slice(&q);
        i
    };
    for t in tris {
        let a = vid(t[0], &mut verts);
        let b = vid(t[1], &mut verts);
        let c = vid(t[2], &mut verts);
        if a != b && b != c && a != c {
            idx.extend_from_slice(&[a, b, c]);
        }
    }
    let mut mesh = Mesh::new(3, verts.iter().map(|&x| cc_io_m3d::stl::f32_of(x)).collect(), idx);
    mesh.merge();
    let man = Manifold::from_mesh_unchecked(&mesh);
    // manifold-3d's `new Manifold(mesh)` throws a ManifoldError on a bad status (its message is what the JS prints)
    if man.status() != Status::NoError {
        return Err(manifold_error(man.status()).into());
    }
    if man.is_empty() {
        return Err(tv("cmd.bool.open", &[("name", label.to_string())]));
    }
    Ok(man)
}

/// manifold-3d's `ManifoldError` messages.
fn manifold_error(s: Status) -> &'static str {
    match s {
        Status::NonFiniteVertex => "Non-finite vertex",
        Status::NotManifold => "Not manifold",
        Status::VertexOutOfBounds => "Vertex index out of bounds",
        Status::PropertiesWrongLength => "Properties have wrong length",
        Status::MissingPositionProperties => "Less than three properties",
        Status::MergeVectorsDifferentLengths => "Merge vectors have different lengths",
        Status::MergeIndexOutOfBounds => "Merge index out of bounds",
        Status::TransformWrongLength => "Transform vector has wrong length",
        Status::RunIndexWrongLength => "Run index vector has wrong length",
        Status::FaceIDWrongLength => "Face ID vector has wrong length",
        Status::InvalidConstruction => "Manifold constructed with invalid parameters",
        Status::ResultTooLarge => "Result exceeds maximum size",
        Status::InvalidTangents => "Invalid halfedge tangents",
        _ => "Unknown error",
    }
}

/// `name.replace(/\s*\(\d+\)$/, '')`
fn strip_count(s: &str) -> String {
    let Some(body) = s.strip_suffix(')') else { return s.to_string() };
    let digits = body.chars().rev().take_while(char::is_ascii_digit).count();
    if digits == 0 {
        return s.to_string();
    }
    let cut = body.len().saturating_sub(digits);
    match body.get(..cut).and_then(|r| r.strip_suffix('(')) {
        Some(rest) => rest.trim_end_matches(cc_cad::js::is_ws).to_string(),
        None => s.to_string(),
    }
}

/// `booleanSolids(M, model, op, a, b)`: op "union" | "subtract" | "intersect"; a, b = root instance ids (b: the ones
/// taken away, for subtract; for the others a holds every solid and b is empty). One new solid in place of all of
/// them, in one change of the model (one undo step) → its instance id, or the plain message why not.
pub fn boolean_solids(model: &mut Model, op: &str, a: &[f64], b: &[f64], tv: Tv<'_>) -> Result<f64, String> {
    boolean_solids_full(model, op, a, b, tv).map(|r| r.iid)
}

/// What `booleanSolids` gives besides the new instance: `{ iid, faces, volume, closed, curve }`.
#[derive(Clone, Debug, PartialEq)]
pub struct BoolResult {
    pub iid: f64,
    pub faces: f64,
    /// m³ in the solid's own units (the true volume of its circles when `curve`, else the facets')
    pub volume: f64,
    pub closed: bool,
    /// the volume is worked out from true circles (`curves_round::exact_solid`)
    pub curve: bool,
}

/// An operand as it was: its triangles and the true circles it still knows (boolean3d.js `{ tris, circles }`).
#[derive(Clone)]
struct Leaf {
    tris: Vec<[P3; 3]>,
    circles: Vec<Circle>,
}

/// A boolean's operand tree (boolean3d.js nodes): a solid as it was, or an operation on trees. Kept with a solid a boolean cut
/// a circle into (`def.exactCut.tree`), so that a later boolean can draw the circles finer.
#[derive(Clone)]
enum Node {
    Leaf(Leaf),
    Op { op: String, a: Vec<Node>, b: Vec<Node> },
}

/// Triangles kept with one solid at most (a saved file carries them).
const KEPT_MAX: usize = 6000;
/// Deepest tree read from a file or moved.
const NODE_DEPTH: usize = 40;

fn leaves<'a>(n: &'a Node, out: &mut Vec<&'a Leaf>) {
    match n {
        Node::Leaf(l) => out.push(l),
        Node::Op { a, b, .. } => {
            for x in a.iter().chain(b.iter()) {
                leaves(x, out);
            }
        }
    }
}

/// `moved(node, m)`: the tree moved by the matrix `m` (uniform scale); `None` when it is too deep.
#[allow(clippy::arithmetic_side_effects, clippy::indexing_slicing)]
fn moved(n: &Node, m: &M4, depth: usize) -> Option<Node> {
    if depth > NODE_DEPTH {
        return None;
    }
    match n {
        Node::Op { op, a, b } => {
            let a = a.iter().map(|x| moved(x, m, depth + 1)).collect::<Option<Vec<_>>>()?;
            let b = b.iter().map(|x| moved(x, m, depth + 1)).collect::<Option<Vec<_>>>()?;
            Some(Node::Op { op: op.clone(), a, b })
        }
        Node::Leaf(l) => {
            let s = cc_m3d::js::hypot3(m[0], m[1], m[2]);
            Some(Node::Leaf(Leaf {
                tris: l.tris.iter().map(|t| [apply(m, t[0]), apply(m, t[1]), apply(m, t[2])]).collect(),
                circles: l
                    .circles
                    .iter()
                    .map(|q| Circle {
                        c: apply(m, q.c),
                        axis: [0usize, 1, 2].map(|i| (m[i] * q.axis[0] + m[4 + i] * q.axis[1] + m[8 + i] * q.axis[2]) / s),
                        r: q.r * s,
                        n: q.n,
                    })
                    .collect(),
            }))
        }
    }
}

fn p3_value(p: &P3) -> serde_json::Value {
    serde_json::Value::Array(p.iter().map(|&x| cc_m3d::file::jn(x)).collect())
}
fn p3_of(v: &serde_json::Value) -> Option<P3> {
    let a = v.as_array()?;
    if a.len() != 3 {
        return None;
    }
    Some([a.first()?.as_f64()?, a.get(1)?.as_f64()?, a.get(2)?.as_f64()?])
}

/// The tree as the file keeps it (`{op, a, b}` or `{tris, circles}`).
fn node_value(n: &Node) -> serde_json::Value {
    use serde_json::{Map, Value};
    let mut m = Map::new();
    match n {
        Node::Op { op, a, b } => {
            m.insert("op".into(), Value::String(op.clone()));
            m.insert("a".into(), Value::Array(a.iter().map(node_value).collect()));
            m.insert("b".into(), Value::Array(b.iter().map(node_value).collect()));
        }
        Node::Leaf(l) => {
            m.insert("tris".into(), Value::Array(l.tris.iter().map(|t| Value::Array(t.iter().map(p3_value).collect())).collect()));
            let circles = l.circles.iter().map(|q| {
                let mut c = Map::new();
                c.insert("c".into(), p3_value(&q.c));
                c.insert("axis".into(), p3_value(&q.axis));
                c.insert("r".into(), cc_m3d::file::jn(q.r));
                c.insert("n".into(), cc_m3d::file::jn(q.n));
                Value::Object(c)
            });
            m.insert("circles".into(), Value::Array(circles.collect()));
        }
    }
    Value::Object(m)
}

/// A tree read from a file (an untrusted one: anything that is not a tree makes `None`, and the solid is read from its circles).
fn node_of_value(v: &serde_json::Value, depth: usize) -> Option<Node> {
    if depth > NODE_DEPTH {
        return None;
    }
    if let Some(op) = v.get("op").and_then(serde_json::Value::as_str) {
        let side = |k: &str| v.get(k)?.as_array()?.iter().map(|x| node_of_value(x, depth.saturating_add(1))).collect::<Option<Vec<_>>>();
        return Some(Node::Op { op: op.to_string(), a: side("a")?, b: side("b")? });
    }
    let tris = v
        .get("tris")?
        .as_array()?
        .iter()
        .map(|t| {
            let t = t.as_array()?;
            Some([p3_of(t.first()?)?, p3_of(t.get(1)?)?, p3_of(t.get(2)?)?])
        })
        .collect::<Option<Vec<_>>>()?;
    let circles = v
        .get("circles")?
        .as_array()?
        .iter()
        .map(|q| Some(Circle { c: p3_of(q.get("c")?)?, axis: p3_of(q.get("axis")?)?, r: q.get("r")?.as_f64()?, n: q.get("n")?.as_f64()? }))
        .collect::<Option<Vec<_>>>()?;
    Some(Node::Leaf(Leaf { tris, circles }))
}

/// `nodeOf(model, iid, tris)`: one operand as a node; `None` when it has a curve nothing accounts for (or is stretched). A solid
/// that carries the tree of the boolean that made it gives that tree, moved to where the solid stands.
#[allow(clippy::indexing_slicing)]
fn node_of(model: &Model, iid: f64, tris: &[[P3; 3]]) -> Option<Node> {
    let inst = model.root()?.insts.get(iid)?;
    let def = model.def(&inst.def)?;
    let m = inst.m;
    if !def.insts.is_empty() {
        return None;
    }
    if let Some(c) = &def.exact_cut
        && let Some(tree) = &c.tree
        && c.sig == shape_sig(&def.verts, &def.faces)
    {
        let s: Vec<f64> =
            [0usize, 4, 8].iter().map(|&k| cc_m3d::js::hypot3(m[k], m[k.saturating_add(1)], m[k.saturating_add(2)])).collect();
        if s.iter().any(|x| (x - s[0]).abs() > 1e-9 * s[0]) {
            return None;
        }
        return node_of_value(tree, 0).and_then(|n| moved(&n, &m, 0));
    }
    circles_of(model, iid).map(|circles| Node::Leaf(Leaf { tris: tris.to_vec(), circles }))
}

/// `circlesOf(model, iid)`: the true circles one operand still knows, in world meters; `None` when it has a curve they do not
/// account for (or is stretched).
#[allow(clippy::arithmetic_side_effects, clippy::indexing_slicing)]
fn circles_of(model: &Model, iid: f64) -> Option<Vec<Circle>> {
    let inst = model.root()?.insts.get(iid)?;
    let def = model.def(&inst.def)?;
    let m = inst.m;
    if !def.insts.is_empty() {
        return None;
    }
    let cut = crate::curves_round::cut_of(def);
    let q0 = exact_solid(&def.verts, &def.faces, &def.edges, cut.as_ref());
    let Some(q0) = q0.filter(|q| !q.circles.is_empty()) else {
        return is_planar(&def.verts, &def.faces, &def.edges).then(Vec::new);
    };
    let s: Vec<f64> = [0usize, 4, 8].iter().map(|&c| cc_m3d::js::hypot3(m[c], m[c + 1], m[c + 2])).collect();
    if s.iter().any(|x| (x - s[0]).abs() > 1e-9 * s[0]) {
        return None;
    }
    Some(
        q0.circles
            .iter()
            .map(|q| Circle {
                c: apply(&m, q.c),
                axis: [0usize, 1, 2].map(|i| (m[i] * q.axis[0] + m[4 + i] * q.axis[1] + m[8 + i] * q.axis[2]) / s[0]),
                r: q.r * s[0],
                n: q.n,
            })
            .collect(),
    )
}

/// `keepCircles(def, circles, o)`: mark the rims that came through a boolean whole as circles again (a boolean makes new
/// edges). A rim cut into is left unmarked.
#[allow(clippy::arithmetic_side_effects, clippy::indexing_slicing)]
fn keep_circles(def: &mut cc_m3d::def::Def, circles: &[Circle], o: P3) {
    for q in circles {
        let c = [q.c[0] - o[0], q.c[1] - o[1], q.c[2] - o[2]];
        let moved = Circle { c, ..q.clone() };
        for ring in find_rim(&def.verts, &moved) {
            let n = ring.len();
            let whole = (0..n).all(|i| {
                let (a, b) = (ring.get(i).copied().unwrap_or(f64::NAN), ring.get((i + 1) % n).copied().unwrap_or(f64::NAN));
                match cc_m3d::def::edge_between(def, a, b) {
                    Some(e) => def.edges.get(e).is_some_and(|e| e.curve.as_deref().is_none_or(str::is_empty)),
                    None => false,
                }
            });
            if !whole {
                continue;
            }
            for &id in &ring {
                // the boolean rounds corners to 1 µm: put them back on their circle
                let p = def.v(id);
                let h = (p[0] - c[0]) * q.axis[0] + (p[1] - c[1]) * q.axis[1] + (p[2] - c[2]) * q.axis[2];
                let out = [0usize, 1, 2].map(|i| p[i] - c[i] - h * q.axis[i]);
                let k = q.r / cc_m3d::js::hypot3(out[0], out[1], out[2]);
                def.verts.set(id, [0usize, 1, 2].map(|i| c[i] + h * q.axis[i] + out[i] * k));
            }
            let pts: Vec<P3> = ring.iter().map(|&v| def.v(v)).collect();
            cc_m3d::ops::tag_curve(def, &pts, "circle", true);
        }
    }
}

/// `combine(M, op, A, B)` on manifolds.
fn combine(op: &str, a: &[Manifold], b: &[Manifold]) -> Manifold {
    match op {
        "union" => Manifold::union(a),
        "intersect" => Manifold::intersection(a),
        _ => Manifold::union(a).subtract(&Manifold::union(b)),
    }
}

/// `fineVolume(M, node, o)`: the true volume (m³) of a boolean that cuts into a circle: the same boolean on the operands with
/// their circles drawn 8 and 16 times finer, and the limit of the two (the error falls with the square of the segment count).
/// `None`: not every curve is known.
fn fine_volume(node: &Node, o: P3, tv: Tv<'_>) -> Option<f64> {
    let mut ls = Vec::new();
    leaves(node, &mut ls);
    if !ls.iter().any(|x| !x.circles.is_empty()) {
        return None;
    }
    fn run(n: &Node, levels: u32, o: P3, tv: Tv<'_>) -> Option<Manifold> {
        match n {
            Node::Leaf(x) => to_manifold(&refine_round(&x.tris, &x.circles, levels), o, "", tv).ok(),
            Node::Op { op, a, b } => {
                let ma = a.iter().map(|x| run(x, levels, o, tv)).collect::<Option<Vec<_>>>()?;
                let mb = b.iter().map(|x| run(x, levels, o, tv)).collect::<Option<Vec<_>>>()?;
                Some(combine(op, &ma, &mb))
            }
        }
    }
    let at = |levels: u32| -> Option<f64> {
        let r = run(node, levels, o, tv)?;
        let g = r.get_mesh();
        let np = usize::try_from(g.num_prop).unwrap_or(3);
        let vp = |i: u32, k: usize| {
            f64::from(
                g.vert_properties
                    .get(usize::try_from(i).unwrap_or(usize::MAX).saturating_mul(np).saturating_add(k))
                    .copied()
                    .unwrap_or(f32::NAN),
            )
        };
        let mut v = 0.0;
        for &[p, q, s] in g.tri_verts.as_chunks::<3>().0 {
            let (p, q, s) = ([vp(p, 0), vp(p, 1), vp(p, 2)], [vp(q, 0), vp(q, 1), vp(q, 2)], [vp(s, 0), vp(s, 1), vp(s, 2)]);
            v += (p[0] * (q[1] * s[2] - q[2] * s[1]) - p[1] * (q[0] * s[2] - q[2] * s[0]) + p[2] * (q[0] * s[1] - q[1] * s[0])) / 6.0;
        }
        Some(v.abs())
    };
    let coarse = at(3)?;
    let fine = at(4)?;
    Some(fine + (fine - coarse) / 3.0)
}

/// `booleanSolids(M, model, op, a, b)` with the whole result. The true volume a boolean that cuts into a circle works out
/// (`fineVolume`) is reported in `volume` and `curve` and kept with the new definition (`def.exactCut`, with the operand tree
/// when it is small enough, so that a later boolean can draw the circles finer).
pub fn boolean_solids_full(model: &mut Model, op: &str, a: &[f64], b: &[f64], tv: Tv<'_>) -> Result<BoolResult, String> {
    let all: Vec<f64> = a.iter().chain(b.iter()).copied().collect();
    let refuse = if op == "subtract" { a.is_empty() || b.is_empty() } else { all.len() < 2 };
    if refuse {
        return Err(tv(if op == "subtract" { "cmd.bool.need.subtract" } else { "cmd.bool.need.two" }, &[]));
    }
    // a Map: an instance named twice is one entry (the first place, the last value)
    let mut tris: Vec<(u64, Vec<[P3; 3]>)> = Vec::new();
    for &iid in &all {
        let v = solid_triangles(model, iid);
        match tris.iter_mut().find(|(k, _)| *k == iid.to_bits()) {
            Some(slot) => slot.1 = v,
            None => tris.push((iid.to_bits(), v)),
        }
    }
    // the origin: the middle of everything, so the 32-bit vertices keep their precision
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for (_, ts) in &tris {
        for t in ts {
            for p in t {
                for k in 0..3usize {
                    if let (Some(l), Some(h), Some(&v)) = (lo.get_mut(k), hi.get_mut(k), p.get(k)) {
                        *l = cc_m3d::js::min(*l, v);
                        *h = cc_m3d::js::max(*h, v);
                    }
                }
            }
        }
    }
    let o = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0, (lo[2] + hi[2]) / 2.0];
    let names: Vec<(f64, String)> = model
        .root()
        .map(|r| {
            r.insts
                .iter()
                .map(|(iid, inst)| {
                    (iid, model.def(&inst.def).map(|d| d.name.clone()).filter(|n| !n.is_empty()).unwrap_or_else(|| "Solid".into()))
                })
                .collect()
        })
        .unwrap_or_default();
    let name_of = |iid: f64| names.iter().find(|(i, _)| *i == iid).map(|(_, n)| n.clone());
    let tris_of = |iid: f64| tris.iter().find(|(k, _)| *k == iid.to_bits()).map_or(&[][..], |(_, v)| v.as_slice());
    let label_of = |iid: f64| name_of(iid).unwrap_or_else(|| tv("cmd.bool.asolid", &[]));
    // the true circles each operand still knows, and the operands as they were (for the true volume of a cut into a circle)
    let circles: Vec<(f64, Option<Vec<Circle>>)> = all.iter().map(|&iid| (iid, circles_of(model, iid))).collect();
    let circles_for = |iid: f64| circles.iter().find(|(i, _)| *i == iid).and_then(|(_, c)| c.clone());
    let nodes: Vec<(f64, Option<Node>)> = all.iter().map(|&iid| (iid, node_of(model, iid, tris_of(iid)))).collect();
    let node_for = |iid: f64| nodes.iter().find(|(i, _)| *i == iid).and_then(|(_, n)| n.clone());
    let mut a_list: Vec<Manifold> = Vec::new();
    for &iid in a {
        a_list.push(to_manifold(tris_of(iid), o, &label_of(iid), tv)?);
    }
    let mut b_list: Vec<Manifold> = Vec::new();
    for &iid in b {
        b_list.push(to_manifold(tris_of(iid), o, &label_of(iid), tv)?);
    }
    let mut temps: Vec<Manifold> = Vec::new();
    let r = match op {
        "union" => Manifold::union(&a_list),
        "intersect" => Manifold::intersection(&a_list),
        _ => {
            let ua = Manifold::union(&a_list);
            let ub = Manifold::union(&b_list);
            let r = ua.subtract(&ub);
            temps.push(ua);
            temps.push(ub);
            r
        }
    };
    if r.is_empty() {
        return Err(tv(if op == "intersect" { "cmd.bool.empty.intersect" } else { "cmd.bool.empty" }, &[]));
    }
    let g = r.get_mesh();
    // back from 32-bit floats: each corner on the 1 µm grid of the drawing (exact sizes stay exact), relative to o again
    let np = usize::try_from(g.num_prop).unwrap_or(3);
    let r6 = |v: f32, k: usize| {
        let ok = o.get(k).copied().unwrap_or(f64::NAN);
        cc_m3d::js::round((ok + f64::from(v)) * 1e6) / 1e6 - ok
    };
    let vp = |i: u32, k: usize| -> f32 {
        let i = usize::try_from(i).unwrap_or(usize::MAX);
        g.vert_properties.get(i.saturating_mul(np).saturating_add(k)).copied().unwrap_or(f32::NAN)
    };
    let pt = |i: u32| -> P3 { [r6(vp(i, 0), 0), r6(vp(i, 1), 1), r6(vp(i, 2), 2)] };
    let polys: Vec<PolyIn> = g.tri_verts.as_chunks::<3>().0.iter().map(|&[x, y, z]| PolyIn::outline(vec![pt(x), pt(y), pt(z)])).collect();
    let label = match op {
        "union" => "UNION",
        "subtract" => "SUBTRACT",
        _ => "INTERSECT",
    };
    let base = a.first().and_then(|i| name_of(*i)).unwrap_or_else(|| "Solid".into());
    let all_c = all.clone();
    let all_circles: Vec<Circle> = all.iter().flat_map(|&id| circles_for(id).unwrap_or_default()).collect();
    let nodes_a: Option<Vec<Node>> = a.iter().map(|&i| node_for(i)).collect();
    let nodes_b: Option<Vec<Node>> = b.iter().map(|&i| node_for(i)).collect();
    let (iid, cut) = model
        .change(label, |m| {
            let uname = m.unique_name(&strip_count(&base));
            let nd = mesh_def_in(m, &polys, Some(&uname), "group", &[]);
            let mut cut: Option<ExactCut> = None;
            if let Some(def) = m.def_mut(&nd) {
                keep_circles(def, &all_circles, o);
                // a circle cut into leaves no whole rim: the true volume is worked out now and kept with the shape
                let closed = cc_m3d::def::with_plain_face_tris(|| cc_m3d::solids::solid_info(def)).closed;
                if def.insts.is_empty()
                    && exact_solid(&def.verts, &def.faces, &def.edges, None).is_none()
                    && closed
                    && let (Some(na), Some(nb)) = (&nodes_a, &nodes_b)
                {
                    let node = Node::Op { op: op.to_string(), a: na.clone(), b: nb.clone() };
                    if let Some(v) = fine_volume(&node, o, tv)
                        && v > 0.0
                    {
                        let sig = shape_sig(&def.verts, &def.faces);
                        let mut ls = Vec::new();
                        leaves(&node, &mut ls);
                        let keep = ls.iter().fold(0usize, |s, x| s.saturating_add(x.tris.len())) <= KEPT_MAX;
                        let tree = if keep { moved(&node, &translation([-o[0], -o[1], -o[2]]), 0).map(|n| node_value(&n)) } else { None };
                        def.exact_cut = Some(cc_m3d::def::ExactCutRec { v, sig: sig.clone(), tree });
                        cut = Some(ExactCut { v, sig });
                    }
                }
            }
            let Some(root) = m.root_mut() else { return Err(cc_m3d::Error::Type) };
            for id in &all_c {
                root.insts.delete(*id);
            }
            Ok((place(root, &nd, &translation(o)), cut))
        })
        .map_err(|_| tv("cmd.bool.empty", &[]))?;
    let result = {
        let def = model.root().and_then(|r| r.insts.get(iid)).and_then(|i| model.def(&i.def));
        match def {
            Some(def) => {
                let info = cc_m3d::def::with_plain_face_tris(|| cc_m3d::solids::solid_info(def));
                let exact = if info.closed { exact_solid(&def.verts, &def.faces, &def.edges, cut.as_ref()) } else { None };
                BoolResult {
                    iid,
                    faces: info.faces,
                    volume: exact.as_ref().map_or_else(|| info.volume.unwrap_or(0.0).abs(), |e| e.volume),
                    closed: info.closed,
                    curve: exact.is_some(),
                }
            }
            None => BoolResult { iid, faces: 0.0, volume: 0.0, closed: false, curve: false },
        }
    };
    drop(r);
    drop(a_list);
    drop(b_list);
    drop(temps);
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::strip_count;
    #[test]
    fn names() {
        assert_eq!(strip_count("Box (2)"), "Box");
        assert_eq!(strip_count("Box(12)"), "Box");
        assert_eq!(strip_count("Box"), "Box");
        assert_eq!(strip_count("Box ()"), "Box ()");
    }
}
