//! kernel-smlib/convert.js — the parts that need no cc-nurbs library: the solid's topology as plain data crossing between the
//! kernel and cc-nurbs. Ported from `modelcraft-v0.17.0/app/kernel-smlib/convert.js`: `sameSurface`, `immaterialEdges`,
//! `seamless` (seams, poles and cut pieces of one face taken out, loops re-linked), the record converters `ccCurve`,
//! `smCurve`, `ccSurface`, `smSurface` (+ `isNums`), `movedTopology` (a rigid motion or a mirror) and `sphereFrames`, with the
//! `curvePoint` and `unit` the folder's file keeps. Records and topologies are the JSON values of the JavaScript, so fields the
//! module does not read (`aka`, `at`, …) pass through untouched, as the JS spread does. `Refused(why, vars)` is [`Refused`].
//!
//! NOT here: `ccBrep`, `exactMeasure`, `toCcNurbs`, `fromCcNurbs`, `cutAtSeams`, `fromSeam`, `ccSurfaces`, `holdsFreeform` — they
//! drive the cc-nurbs library the host hands in as `N` (its `brep`, `analytic`, `freeform`, `curve`, `surface`, `ssi`, `solid`
//! and `doc` objects); this tree has no such facade to call them through.

use std::collections::{HashMap, HashSet};

use serde_json::{Map, Value, json};

use crate::js;
use crate::jsmath::{fd_cos, fd_sin};

/// `Refused(why, vars)`.
#[derive(Clone, Debug, PartialEq)]
pub struct Refused {
    pub why: String,
    pub vars: Value,
}
type Res<T> = Result<T, Refused>;
fn refused<T>(why: &str) -> Res<T> {
    Err(Refused { why: why.to_string(), vars: json!({}) })
}

/// `FITTED_JOIN`: how far a fitted edge's end may be from its vertex (mm).
pub const FITTED_JOIN: f64 = 1e-5;

type V3 = [f64; 3];
fn num(v: &Value) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}
fn v3(v: &Value) -> V3 {
    [num(&v[0]), num(&v[1]), num(&v[2])]
}
fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn len(a: V3) -> f64 {
    js::hypot3(a[0], a[1], a[2])
}
/// This file's `unit`: divides by the length (NaN for a zero vector).
fn unit(a: V3) -> V3 {
    let l = len(a);
    [a[0] / l, a[1] / l, a[2] / l]
}
fn arr(a: V3) -> Value {
    json!([a[0], a[1], a[2]])
}

/// `sameSurface(a, b, eps)`: are two surface records one surface in space, whatever frame each was written in?
pub fn same_surface(a: &Value, b: &Value, eps: f64) -> bool {
    if !a.is_object() || !b.is_object() || a["kind"] != b["kind"] || a["kind"].is_null() {
        return false;
    }
    let par = |u: V3, v: V3| len(cross(u, v)) < 1e-10;
    let near = |p: V3, q: V3| len(sub(p, q)) <= eps;
    let on_axis = |p: V3, o: V3, z: V3| len(cross(sub(p, o), z)) <= eps;
    let (ao, bo, az, bz) = (v3(&a["o"]), v3(&b["o"]), v3(&a["z"]), v3(&b["z"]));
    match a["kind"].as_str().unwrap_or("") {
        "plane" => par(v3(&a["n"]), v3(&b["n"])) && dot(sub(bo, ao), v3(&a["n"])).abs() <= eps,
        "cylinder" => par(az, bz) && on_axis(bo, ao, az) && (num(&a["r"]) - num(&b["r"])).abs() <= eps,
        "cone" => near(ao, bo) && par(az, bz) && dot(az, bz) > 0.0 && (num(&a["a"]) - num(&b["a"])).abs() <= 1e-12,
        "sphere" => near(ao, bo) && (num(&a["r"]) - num(&b["r"])).abs() <= eps,
        "torus" => near(ao, bo) && par(az, bz) && (num(&a["R"]) - num(&b["R"])).abs() <= eps && (num(&a["r"]) - num(&b["r"])).abs() <= eps,
        "nurbs" => {
            let eq = |p: &Value, q: &Value| match (p.as_array(), q.as_array()) {
                (Some(p), Some(q)) => p.len() == q.len() && p.iter().zip(q).all(|(x, y)| x.as_f64().is_some() && x.as_f64() == y.as_f64()),
                _ => false,
            };
            let same_num = |x: &Value, y: &Value| (x.is_null() && y.is_null()) || (x.as_f64().is_some() && x.as_f64() == y.as_f64());
            same_num(&a["du"], &b["du"])
                && same_num(&a["dv"], &b["dv"])
                && eq(&a["ku"], &b["ku"])
                && eq(&a["kv"], &b["kv"])
                && eq(&a["cps"], &b["cps"])
                && (if !a["w"].is_null() || !b["w"].is_null() { eq(&a["w"], &b["w"]) } else { true })
        }
        _ => false,
    }
}

fn list<'a>(v: &'a Value, k: &str) -> &'a [Value] {
    v.get(k).and_then(Value::as_array).map_or(&[], Vec::as_slice)
}
fn ce_of(x: &Value) -> i64 {
    x.as_f64().unwrap_or(0.0) as i64
}
/// Where each edge of the topology is used: the faces of its co-edges, in face / loop / co-edge order.
fn edge_uses(topo: &Value) -> Vec<Vec<usize>> {
    let mut uses: Vec<Vec<usize>> = vec![Vec::new(); list(topo, "edges").len()];
    for (fi, f) in list(topo, "faces").iter().enumerate() {
        for lp in list(f, "loops") {
            for ce in lp.as_array().map_or(&[][..], Vec::as_slice) {
                let i = ce_of(ce).unsigned_abs() as usize;
                if i >= 1 && i - 1 < uses.len() {
                    uses[i - 1].push(fi);
                }
            }
        }
    }
    uses
}

/// `immaterialEdges(topo, { names })`: the edges whose curve says nothing about the solid's shape (a seam, an edge with no curve,
/// an edge between two pieces of one named face on one surface), as a sorted list of edge indexes.
pub fn immaterial_edges(topo: &Value, names: bool) -> Vec<usize> {
    let uses = edge_uses(topo);
    let (edges, faces) = (list(topo, "edges"), list(topo, "faces"));
    let mut out = Vec::new();
    for (i, e) in edges.iter().enumerate() {
        let u = &uses[i];
        if e.get("c").is_none_or(Value::is_null) || u.len() != 2 || u[0] == u[1] {
            out.push(i);
            continue;
        }
        let (fa, fb) = (&faces[u[0]], &faces[u[1]]);
        if fa["out"] == fb["out"] && (!names || fa["name"] == fb["name"]) && same_surface(&fa["s"], &fb["s"], 1e-9) {
            out.push(i);
        }
    }
    out
}

/// `seamless(topo)`: seams, poles and the cuts between pieces of one face taken out; the pieces become one face again, loops are
/// re-linked round the removed edges, unused vertices are dropped.
pub fn seamless(topo: &Value) -> Res<Value> {
    let drop_list = immaterial_edges(topo, true);
    let drop: HashSet<usize> = drop_list.iter().copied().collect();
    let faces_in = list(topo, "faces");
    let mut parent: Vec<usize> = (0..faces_in.len()).collect();
    fn find(parent: &mut [usize], mut a: usize) -> usize {
        while parent[a] != a {
            parent[a] = parent[parent[a]];
            a = parent[a];
        }
        a
    }
    let uses = edge_uses(topo);
    for &i in &drop_list {
        let u = &uses[i];
        if u.len() == 2 && u[0] != u[1] {
            let (ra, rb) = (find(&mut parent, u[0]), find(&mut parent, u[1]));
            parent[ra] = rb;
        }
    }
    let mut group_order: Vec<usize> = Vec::new();
    let mut groups: HashMap<usize, Vec<usize>> = HashMap::new();
    for fi in 0..faces_in.len() {
        let g = find(&mut parent, fi);
        groups.entry(g).or_insert_with(|| {
            group_order.push(g);
            Vec::new()
        });
        groups.entry(g).or_default().push(fi);
    }
    let mut faces: Vec<Value> = Vec::new();
    for g in &group_order {
        let members = &groups[g];
        let mut order: Vec<i64> = Vec::new();
        let mut next: HashMap<i64, i64> = HashMap::new();
        let mut prev: HashMap<i64, i64> = HashMap::new();
        for &fi in members {
            for lp in list(&faces_in[fi], "loops") {
                let l: Vec<i64> = lp.as_array().map_or(Vec::new(), |a| a.iter().map(ce_of).collect());
                for (k, &ce) in l.iter().enumerate() {
                    let nx = l[(k + 1) % l.len()];
                    if !next.contains_key(&ce) {
                        order.push(ce);
                    }
                    next.insert(ce, nx);
                    prev.insert(nx, ce);
                }
            }
        }
        for &ce in &order.clone() {
            if ce < 0 || !drop.contains(&((ce - 1) as usize)) {
                continue;
            }
            if !next.contains_key(&ce) {
                continue;
            }
            let (a, b) = (ce, -ce);
            if !next.contains_key(&b) {
                return refused("seam");
            }
            let (pa, na, pb, nb) = (prev.get(&a).copied(), next.get(&a).copied(), prev.get(&b).copied(), next.get(&b).copied());
            next.remove(&a);
            next.remove(&b);
            prev.remove(&a);
            prev.remove(&b);
            let gone = |x: Option<i64>| x == Some(a) || x == Some(b);
            if !gone(pa) && !gone(nb) {
                if let (Some(pa), Some(nb)) = (pa, nb) {
                    next.insert(pa, nb);
                    prev.insert(nb, pa);
                }
            }
            if !gone(pb) && !gone(na) {
                if let (Some(pb), Some(na)) = (pb, na) {
                    next.insert(pb, na);
                    prev.insert(na, pb);
                }
            }
        }
        let mut loops: Vec<Value> = Vec::new();
        let mut seen: HashSet<i64> = HashSet::new();
        for &start in &order {
            if !next.contains_key(&start) || seen.contains(&start) || drop.contains(&((start.unsigned_abs() as usize).wrapping_sub(1))) {
                continue;
            }
            let mut lp: Vec<i64> = Vec::new();
            let mut ce = start;
            let mut guard = 0u64;
            while !seen.contains(&ce) {
                seen.insert(ce);
                lp.push(ce);
                guard += 1;
                match next.get(&ce) {
                    Some(&n) if guard <= 1_000_000 => ce = n,
                    _ => return refused("seam"),
                }
            }
            if ce != start {
                return refused("seam");
            }
            loops.push(json!(lp));
        }
        let mut first = faces_in[members[0]].clone();
        if let Some(m) = first.as_object_mut() {
            m.insert("loops".into(), Value::Array(loops));
        }
        faces.push(first);
    }
    let mut edge_at: HashMap<usize, usize> = HashMap::new();
    let mut vertex_at: HashMap<usize, usize> = HashMap::new();
    let mut edges: Vec<Value> = Vec::new();
    let mut vertices: Vec<Value> = Vec::new();
    let tv = list(topo, "vertices");
    let mut vtx = |v: usize, vertices: &mut Vec<Value>| -> usize {
        *vertex_at.entry(v).or_insert_with(|| {
            vertices.push(tv.get(v).cloned().unwrap_or(Value::Null));
            vertices.len() - 1
        })
    };
    for (i, e) in list(topo, "edges").iter().enumerate() {
        if drop.contains(&i) {
            continue;
        }
        edge_at.insert(i, edges.len());
        let v0 = vtx(num(&e["v"][0]) as usize, &mut vertices);
        let v1 = vtx(num(&e["v"][1]) as usize, &mut vertices);
        edges.push(json!({ "c": e.get("c").cloned().unwrap_or(Value::Null), "t": e["t"].clone(), "v": [v0, v1] }));
    }
    for f in &mut faces {
        let loops: Vec<Value> = list(f, "loops")
            .iter()
            .map(|lp| {
                Value::Array(
                    lp.as_array()
                        .map_or(Vec::new(), |a| a.iter().map(ce_of).collect::<Vec<_>>())
                        .iter()
                        .map(|&ce| match edge_at.get(&((ce.unsigned_abs() as usize).wrapping_sub(1))) {
                            Some(&k) => json!((if ce > 0 { 1 } else { -1 }) * (k as i64 + 1)),
                            None => Value::Null,
                        })
                        .collect(),
                )
            })
            .collect();
        if let Some(m) = f.as_object_mut() {
            m.insert("loops".into(), Value::Array(loops));
        }
    }
    Ok(json!({ "vertices": vertices, "edges": edges, "faces": faces }))
}

// ---------------------------------------------------------------- records, one shape to the other

/// `isNums(a)`: an array of finite numbers.
pub fn is_nums(a: &Value) -> bool {
    a.as_array().is_some_and(|l| l.iter().all(|x| x.as_f64().is_some_and(f64::is_finite)))
}
fn is_int(v: &Value) -> Option<i64> {
    v.as_f64().filter(|x| x.fract() == 0.0 && x.is_finite()).map(|x| x as i64)
}
fn nums_of(v: &Value) -> Vec<f64> {
    v.as_array().map_or(Vec::new(), |a| a.iter().map(num).collect())
}

/// `ccCurve(c)`: the module's `nurbs` curve record → a cc-nurbs NURBS curve `{ deg, knots, cvs, w }`.
pub fn cc_curve(c: &Value) -> Res<Value> {
    let w_ok = c["w"].is_null() || (is_nums(&c["w"]) && list(c, "w").len() * 3 == list(c, "cps").len());
    let (Some(deg), true) = (is_int(&c["degree"]), is_nums(&c["knots"]) && is_nums(&c["cps"]) && list(c, "cps").len() % 3 == 0 && w_ok)
    else {
        return refused("edge_record");
    };
    let cps = nums_of(&c["cps"]);
    let cvs: Vec<Value> = cps.chunks(3).map(|p| json!([p[0], p[1], p[2]])).collect();
    let knots = nums_of(&c["knots"]);
    if knots.len() as i64 != cvs.len() as i64 + deg + 1 {
        return refused("edge_record");
    }
    let w = nums_of(&c["w"]);
    let weighted = !c["w"].is_null() && w.iter().any(|x| *x != 1.0);
    Ok(json!({ "deg": deg, "knots": knots, "cvs": cvs, "w": if weighted { json!(w) } else { Value::Null } }))
}

/// `smCurve(curve)`: a cc-nurbs NURBS curve → the module's `nurbs` curve record.
pub fn sm_curve(curve: &Value) -> Value {
    let cps: Vec<f64> = list(curve, "cvs").iter().flat_map(|p| [num(&p[0]), num(&p[1]), num(&p[2])]).collect();
    let mut out = json!({ "kind": "nurbs", "degree": curve["deg"].clone(), "knots": curve["knots"].clone(), "cps": cps });
    if !curve["w"].is_null() {
        out["w"] = curve["w"].clone();
    }
    out
}

/// `ccSurface(s)`: the module's `nurbs` surface record → a cc-nurbs surface `{ degU, degV, knotsU, knotsV, cvs[i][j], w }`.
pub fn cc_surface(s: &Value) -> Res<Value> {
    let (Some(du), Some(dv)) = (is_int(&s["du"]), is_int(&s["dv"])) else { return refused("surface_record") };
    if !(is_nums(&s["ku"]) && is_nums(&s["kv"]) && is_nums(&s["cps"])) {
        return refused("surface_record");
    }
    let (ku, kv, cps) = (nums_of(&s["ku"]), nums_of(&s["kv"]), nums_of(&s["cps"]));
    let nu = ku.len() as i64 - du - 1;
    let nv = kv.len() as i64 - dv - 1;
    if !(nu > du && nv > dv)
        || cps.len() as i64 != nu * nv * 3
        || (!s["w"].is_null() && !(is_nums(&s["w"]) && list(s, "w").len() as i64 == nu * nv))
    {
        return refused("surface_record");
    }
    let w = nums_of(&s["w"]);
    let weighted = !s["w"].is_null() && w.iter().any(|x| *x != 1.0);
    let mut cvs: Vec<Value> = Vec::new();
    let mut wm: Vec<Value> = Vec::new();
    for i in 0..nu as usize {
        let mut row: Vec<Value> = Vec::new();
        let mut wr: Vec<Value> = Vec::new();
        for j in 0..nv as usize {
            let k = (i * nv as usize + j) * 3;
            row.push(json!([cps[k], cps[k + 1], cps[k + 2]]));
            if weighted {
                wr.push(json!(w[i * nv as usize + j]));
            }
        }
        cvs.push(Value::Array(row));
        if weighted {
            wm.push(Value::Array(wr));
        }
    }
    Ok(
        json!({ "degU": du, "degV": dv, "knotsU": ku, "knotsV": kv, "cvs": cvs, "w": if weighted { Value::Array(wm) } else { Value::Null } }),
    )
}

/// `smSurface(surface)`: a cc-nurbs surface → the module's `nurbs` surface record.
pub fn sm_surface(surface: &Value) -> Value {
    let rows = list(surface, "cvs");
    let nu = rows.len();
    let nv = rows.first().map_or(0, |r| r.as_array().map_or(0, Vec::len));
    let cps: Vec<f64> = rows
        .iter()
        .flat_map(|r| r.as_array().map_or(Vec::new(), |a| a.iter().flat_map(|p| [num(&p[0]), num(&p[1]), num(&p[2])]).collect()))
        .collect();
    let mut out = json!({ "kind": "nurbs", "du": surface["degU"].clone(), "dv": surface["degV"].clone(), "nu": nu, "nv": nv,
        "ku": surface["knotsU"].clone(), "kv": surface["knotsV"].clone(), "cps": cps });
    if !surface["w"].is_null() {
        out["w"] = Value::Array(list(surface, "w").iter().flat_map(|r| r.as_array().cloned().unwrap_or_default()).collect());
    }
    out
}

/// `curvePoint(c, t)`: a point of a line or conic record.
pub fn curve_point(c: &Value, t: f64) -> V3 {
    if c["kind"].as_str() == Some("line") {
        let (p, d) = (v3(&c["p"]), v3(&c["d"]));
        return [p[0] + t * d[0], p[1] + t * d[1], p[2] + t * d[2]];
    }
    let (cc, x, y) = (v3(&c["c"]), v3(&c["x"]), v3(&c["y"]));
    let (a, b) = (num(&c["a"]), num(&c["b"]));
    let (co, si) = (fd_cos(t), fd_sin(t));
    [0, 1, 2].map(|k| cc[k] + a * co * x[k] + b * si * y[k])
}

// ---------------------------------------------------------------- spheres on other frames

/// `sphereFrames(plain, k)`: other frames of the same sphere to offer the kernel when it refuses face `k`:
/// `[{ z, turn }]`, else an empty list.
pub fn sphere_frames(plain: &Value, k: usize) -> Vec<Value> {
    let Some(f) = list(plain, "faces").get(k) else { return Vec::new() };
    let loops = list(f, "loops");
    if f["s"]["kind"].as_str() != Some("sphere") || loops.is_empty() {
        return Vec::new();
    }
    let s = &f["s"];
    let o = v3(&s["o"]);
    let mut axes: Vec<V3> = Vec::new();
    for lp in loops {
        let mut m = [0.0f64; 3];
        let mut n = 0.0f64;
        for ce in lp.as_array().map_or(&[][..], Vec::as_slice) {
            let ei = (ce_of(ce).unsigned_abs() as usize).wrapping_sub(1);
            let Some(e) = list(plain, "edges").get(ei) else { continue };
            if e["c"]["kind"].as_str() == Some("nurbs") {
                let cps = nums_of(&e["c"]["cps"]);
                let mut i = 0;
                while i + 2 < cps.len() {
                    m[0] += cps[i];
                    m[1] += cps[i + 1];
                    m[2] += cps[i + 2];
                    n += 1.0;
                    i += 3;
                }
                continue;
            }
            let (t0, t1) = (num(&e["t"][0]), num(&e["t"][1]));
            for i in 0..8 {
                let p = curve_point(&e["c"], t0 + (t1 - t0) * (i as f64 + 0.5) / 8.0);
                m[0] += p[0];
                m[1] += p[1];
                m[2] += p[2];
                n += 1.0;
            }
        }
        let d = if n != 0.0 { sub([m[0] / n, m[1] / n, m[2] / n], o) } else { [0.0, 0.0, 0.0] };
        if len(d) > 1e-6 * num(&s["r"]) {
            axes.push(unit(d));
        }
    }
    let (x, y) = (unit(v3(&s["x"])), unit(v3(&s["y"])));
    let z = cross(x, y);
    let mix = |a: f64, b: f64, c: f64| unit([0, 1, 2].map(|q| a * x[q] + b * y[q] + c * z[q]));
    axes.push(x);
    axes.push(y);
    axes.push(mix(0.3, 0.7, 0.648));
    axes.push(mix(-0.61, 0.35, 0.71));
    let first_len = loops[0].as_array().map_or(0, Vec::len);
    let turns = first_len.min(4);
    let mut out = Vec::new();
    for ax in &axes {
        for q in 0..turns {
            out.push(json!({ "z": arr(*ax), "turn": q }));
        }
    }
    out
}

// ---------------------------------------------------------------- a solid moved or mirrored

/// `movedTopology(topo, M, suffix)`: plain topology moved by M (16 numbers, row by row; an orthonormal 3 × 3: a rigid motion, or a
/// reflection when its determinant is −1). Analytic records only; every face name (and aka) gets `suffix`.
pub fn moved_topology(topo: &Value, m: &Value, suffix: &str) -> Res<Value> {
    let Some(ml) = m.as_array().filter(|a| a.len() == 16 && a.iter().all(|x| x.as_f64().is_some_and(f64::is_finite))) else {
        return refused("matrix");
    };
    let mm: Vec<f64> = ml.iter().map(num).collect();
    let r = [[mm[0], mm[1], mm[2]], [mm[4], mm[5], mm[6]], [mm[8], mm[9], mm[10]]];
    for i in 0..3 {
        for j in i..3 {
            if (dot(r[i], r[j]) - if i == j { 1.0 } else { 0.0 }).abs() > 1e-12 {
                return refused("matrix");
            }
        }
    }
    let mirror = dot(r[0], cross(r[1], r[2])) < 0.0;
    let p = |q: V3| [dot(r[0], q) + mm[3], dot(r[1], q) + mm[7], dot(r[2], q) + mm[11]];
    let d = |q: V3| [dot(r[0], q), dot(r[1], q), dot(r[2], q)];
    let dm = |q: V3| {
        let t = d(q);
        if mirror { [-t[0], -t[1], -t[2]] } else { t }
    };
    let with = |base: &Value, set: Vec<(&str, Value)>| -> Value {
        let mut o: Map<String, Value> = base.as_object().cloned().unwrap_or_default();
        for (k, v) in set {
            o.insert(k.to_string(), v);
        }
        Value::Object(o)
    };
    let curve = |c: &Value| -> Res<Value> {
        match c["kind"].as_str() {
            Some("line") => Ok(json!({ "kind": "line", "p": arr(p(v3(&c["p"]))), "d": arr(d(v3(&c["d"]))) })),
            Some("circle") | Some("ellipse") => {
                Ok(with(c, vec![("c", arr(p(v3(&c["c"])))), ("x", arr(d(v3(&c["x"])))), ("y", arr(d(v3(&c["y"]))))]))
            }
            other => Err(Refused { why: "transform_spline".into(), vars: json!({ "curve": other.map_or(Value::Null, |s| json!(s)) }) }),
        }
    };
    let surf = |rs: &Value| -> Res<Value> {
        match rs["kind"].as_str() {
            Some("plane") => {
                let mut set = vec![
                    ("o", arr(p(v3(&rs["o"])))),
                    ("x", arr(d(v3(&rs["x"])))),
                    ("y", arr(dm(v3(&rs["y"])))),
                    ("n", arr(d(v3(&rs["n"])))),
                ];
                if js::truthy(if rs["z"].is_null() { 0.0 } else { 1.0 }) {
                    set.push(("z", arr(d(v3(&rs["z"])))));
                }
                Ok(with(rs, set))
            }
            Some("cylinder") | Some("cone") | Some("sphere") | Some("torus") => Ok(with(
                rs,
                vec![("o", arr(p(v3(&rs["o"])))), ("x", arr(d(v3(&rs["x"])))), ("y", arr(dm(v3(&rs["y"])))), ("z", arr(d(v3(&rs["z"]))))],
            )),
            other => Err(Refused { why: "transform_spline".into(), vars: json!({ "surface": other.map_or(Value::Null, |s| json!(s)) }) }),
        }
    };
    let vertices: Vec<Value> = list(topo, "vertices").iter().map(|v| arr(p(v3(v)))).collect();
    let mut edges = Vec::new();
    for e in list(topo, "edges") {
        let c = match e.get("c") {
            Some(c) if !c.is_null() => curve(c)?,
            Some(c) => c.clone(),
            None => Value::Null,
        };
        edges.push(json!({ "c": c, "t": e["t"].clone(), "v": e["v"].clone() }));
    }
    let mut faces = Vec::new();
    for f in list(topo, "faces") {
        let name = format!("{}{}", f["name"].as_str().unwrap_or(""), suffix);
        let mut o = Map::new();
        o.insert("name".into(), json!(name));
        let aka = list(f, "aka");
        if !aka.is_empty() {
            o.insert("aka".into(), Value::Array(aka.iter().map(|a| json!(format!("{}{}", a.as_str().unwrap_or(""), suffix))).collect()));
        }
        o.insert("s".into(), surf(&f["s"])?);
        o.insert("out".into(), f["out"].clone());
        let loops: Vec<Value> = list(f, "loops")
            .iter()
            .map(|lp| {
                let l: Vec<i64> = lp.as_array().map_or(Vec::new(), |a| a.iter().map(ce_of).collect());
                if mirror { json!(l.iter().rev().map(|ce| -ce).collect::<Vec<_>>()) } else { json!(l) }
            })
            .collect();
        o.insert("loops".into(), Value::Array(loops));
        faces.push(Value::Object(o));
    }
    Ok(json!({ "vertices": vertices, "edges": edges, "faces": faces }))
}
