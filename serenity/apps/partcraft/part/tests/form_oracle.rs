//! form.js (0.17.0) against the JS: `tests/form_oracle.mjs` ran the module under node on cases chosen with the hostile ones
//! (node tests/form_oracle.mjs <partcraft-0.17.0>/app > tests/data/form_oracle.json) and saved what it answered; every case is
//! replayed here (cage model, subdivision and patches, reader, plane and circular symmetry, the edits, the fits and the cage
//! from an outline) and compared, floats at 1e-9 (relative), integers and texts exactly.

use cc_part::form;
use cc_part::form_cage as fc;
use cc_part::form_cage::{EKey, Form, Sym};
use cc_part::form_circ as circ;
use cc_part::form_edit as fe;
use cc_part::form_sym as fs;
use cc_part::jv;
use serde_json::{Value, json};
use std::collections::HashMap;

const DATA: &str = include_str!("data/form_oracle.json");

fn close(a: &Value, b: &Value, path: &str, bad: &mut Vec<String>) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap_or(f64::NAN), y.as_f64().unwrap_or(f64::NAN));
            // an angle from acos of a dot product within a few ulps of 1 carries that noise (about 1e-6 degrees)
            let tol = if path.ends_with(".deg") || path.ends_with(".degExact") { 1e-5 } else { 1e-9 };
            if (x - y).abs() > tol * 1.0_f64.max(x.abs()).max(y.abs()) {
                bad.push(format!("{path}: {x} != {y}"));
            }
        }
        (Value::Null, Value::Number(_)) | (Value::Number(_), Value::Null) => {
            // a JS NaN or Infinity is null in JSON; serde keeps no such number, so a number here is a real one
            bad.push(format!("{path}: {a} != {b}"));
        }
        (Value::Array(x), Value::Array(y)) => {
            if x.len() != y.len() {
                bad.push(format!("{path}: length {} != {}", x.len(), y.len()));
                return;
            }
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                close(p, q, &format!("{path}[{i}]"), bad);
            }
        }
        (Value::Object(x), Value::Object(y)) => {
            for (k, v) in x {
                match y.get(k) {
                    Some(w) => close(v, w, &format!("{path}.{k}"), bad),
                    None => bad.push(format!("{path}.{k}: missing in the Rust answer")),
                }
            }
            for k in y.keys() {
                if !x.contains_key(k) {
                    bad.push(format!("{path}.{k}: extra in the Rust answer"));
                }
            }
        }
        _ => {
            if a != b {
                bad.push(format!("{path}: {a} != {b}"));
            }
        }
    }
}

type R = Result<Value, String>;

/// The JS's NaN and Infinity are `null` in the JSON the oracle saved; the Rust keeps them as marks (`jv::NONFINITE`).
fn plain(v: &Value) -> Value {
    match v {
        Value::String(_) if jv::nonfinite(v).is_some() => Value::Null,
        Value::Array(a) => Value::Array(a.iter().map(plain).collect()),
        Value::Object(o) => Value::Object(o.iter().map(|(k, x)| (k.clone(), plain(x))).collect()),
        other => other.clone(),
    }
}

fn num(v: Option<&Value>) -> f64 {
    match v {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(f64::NAN),
        _ => f64::NAN,
    }
}
fn p3(v: Option<&Value>) -> [f64; 3] {
    let a = jv::arr(v);
    [num(a.first()), num(a.get(1)), num(a.get(2))]
}
fn usizes(v: Option<&Value>) -> Vec<usize> {
    jv::arr(v).iter().map(|x| x.as_f64().unwrap_or(0.0) as usize).collect()
}
fn keys(v: Option<&Value>) -> Vec<EKey> {
    jv::arr(v).iter().filter_map(|x| x.as_str().and_then(fc::key_pair_text)).collect()
}
fn key(v: Option<&Value>) -> EKey {
    v.and_then(Value::as_str).and_then(fc::key_pair_text).unwrap_or((usize::MAX, usize::MAX))
}
fn sel(v: Option<&Value>) -> fs::Sel {
    fs::Sel {
        verts: usizes(v.and_then(|s| s.get("verts"))),
        edges: keys(v.and_then(|s| s.get("edges"))),
        faces: usizes(v.and_then(|s| s.get("faces"))),
    }
}
fn m4(v: Option<&Value>) -> [f64; 16] {
    let a = jv::arr(v);
    let mut m = [0.0; 16];
    for (i, x) in m.iter_mut().enumerate() {
        *x = num(a.get(i));
    }
    m
}
fn pick(v: Option<&Value>) -> fe::Pick {
    match v.and_then(|x| x.get("face")) {
        Some(f) => fe::Pick::Face(f.as_f64().unwrap_or(0.0) as usize),
        None => fe::Pick::Edge(key(v.and_then(|x| x.get("edge")))),
    }
}
fn facept(v: &Value) -> circ::FacePt {
    match v {
        Value::Number(n) => circ::FacePt::Vert(n.as_f64().unwrap_or(0.0) as usize),
        _ => circ::FacePt::At(p3(Some(v))),
    }
}
fn weights_json(f: &Form) -> Option<Value> {
    if f.weights.is_empty() { None } else { Some(Value::Array(f.weights.iter().map(|c| json!([c.0, jv::num(c.1)])).collect())) }
}
fn sum3(ps: &[[f64; 3]], weighted: bool) -> Value {
    let mut s = [0.0; 3];
    for (i, p) in ps.iter().enumerate() {
        let w = if weighted { (i + 1) as f64 } else { 1.0 };
        for k in 0..3 {
            s[k] += w * p[k];
        }
    }
    jv::pt3(s)
}
/// `sumForm(f)` of the oracle.
fn sum_form(f: &Form) -> Value {
    let v = f.to_value();
    let verts = if f.verts.len() <= 24 {
        v["verts"].clone()
    } else {
        json!({"n": f.verts.len(), "sum": sum3(&f.verts, false), "wsum": sum3(&f.verts, true), "first": jv::pt3(f.verts[0]), "last": jv::pt3(f.verts[f.verts.len() - 1])})
    };
    let faces = if f.faces.len() <= 30 {
        v["faces"].clone()
    } else {
        let mut h = 0usize;
        for (i, g) in f.faces.iter().enumerate() {
            let s: usize = g.iter().enumerate().map(|(k, &b)| (k + 1) * b).sum();
            h = (h + (i + 1) * s) % 1000003;
        }
        json!({"n": f.faces.len(), "len": f.faces.iter().map(Vec::len).sum::<usize>(), "h": h})
    };
    let mut o = serde_json::Map::new();
    o.insert("version".into(), v["version"].clone());
    o.insert("verts".into(), verts);
    o.insert("faces".into(), faces);
    o.insert("creases".into(), v["creases"].clone());
    o.insert("corners".into(), v["corners"].clone());
    o.insert("sym".into(), v["sym"].clone());
    if let Some(w) = weights_json(f) {
        o.insert("weights".into(), w);
    }
    Value::Object(o)
}
fn fr(f: Result<Form, String>) -> R {
    f.map(|f| json!({"form": sum_form(&f)}))
}
fn fr_opt(f: Result<Option<Form>, String>) -> R {
    f.map(|f| match f {
        Some(f) => json!({"form": sum_form(&f)}),
        None => Value::Null,
    })
}
fn key_text(k: EKey) -> Value {
    Value::String(fc::ek_text(k))
}
fn num_v(x: f64) -> Value {
    jv::num(x)
}

fn mesh_summary(m: &fc::Mesh) -> Value {
    let sum_p: f64 = m.p.iter().map(|p| p.iter().sum::<f64>()).sum();
    let wsum_p: f64 = m.p.iter().enumerate().map(|(i, p)| (i + 1) as f64 * p.iter().sum::<f64>()).sum();
    let faces = if m.f.len() > 200 {
        let mut h = 0usize;
        for (i, f) in m.f.iter().enumerate() {
            let s: usize = f.iter().enumerate().map(|(k, &b)| (k + 1) * b).sum();
            h = (h + (i + 1) * s) % 1000003;
        }
        json!({"n": m.f.len(), "hash": h})
    } else {
        Value::Array(m.f.iter().map(|f| Value::Array(f.iter().map(|&v| jv::unum(v)).collect())).collect())
    };
    let mut w: Vec<(String, Value)> =
        m.w.iter().map(|(k, x)| (fc::ek_text(*k), if *x == f64::INFINITY { json!("inf") } else { num_v(*x) })).collect();
    w.sort_by(|a, b| a.0.cmp(&b.0));
    json!({"nP": m.p.len(), "nF": m.f.len(), "sumP": sum_p, "wsumP": wsum_p, "faces": faces,
        "W": w.iter().take(12).map(|(k, x)| json!([k, x])).collect::<Vec<_>>(), "nW": m.w.len(), "H": m.h})
}
fn lim_sum(m: &fc::Mesh, t: &fc::Topo) -> Value {
    let (mut s, mut n) = ([0.0; 3], 0);
    for v in 0..m.p.len() {
        if t.ve[v].is_empty() {
            continue;
        }
        let p = fc::limit_point(m, t, v);
        for k in 0..3 {
            s[k] += (v + 1) as f64 * p[k];
        }
        n += 1;
    }
    json!({"n": n, "s": jv::pt3(s)})
}
fn nrm_sum(m: &fc::Mesh, t: &fc::Topo) -> Value {
    let (mut s, mut n, mut nulls) = ([0.0; 3], 0, 0);
    for v in 0..m.p.len() {
        if t.ve[v].is_empty() {
            continue;
        }
        match fc::tangent_normal(m, t, v) {
            None => nulls += 1,
            Some(p) => {
                for k in 0..3 {
                    s[k] += (v + 1) as f64 * p[k];
                }
                n += 1;
            }
        }
    }
    json!({"n": n, "nulls": nulls, "s": jv::pt3(s)})
}
fn net_json(b: &fc::Net, h: bool) -> Value {
    let k = if h { 4 } else { 3 };
    Value::Array(
        b.iter()
            .map(|row| Value::Array(row.iter().map(|p| Value::Array(p.iter().take(k).map(|x| num_v(*x)).collect())).collect()))
            .collect(),
    )
}
fn flat_net(ps: &fc::PatchSet) -> Vec<f64> {
    let k = if ps.mesh.h { 4 } else { 3 };
    ps.patches.iter().flat_map(|p| p.b.iter().flat_map(move |r| r.iter().flat_map(move |q| q.iter().take(k).copied()))).collect()
}
fn rep_json(r: (f64, f64, f64)) -> Value {
    json!({"gap": r.0, "deg": r.1, "degExact": r.2})
}

fn sym_of(v: Option<&Value>) -> Option<Sym> {
    v.and_then(Sym::from_value)
}

fn circ_opts(o: &Value) -> circ::CircOpts {
    circ::CircOpts {
        origin: p3(o.get("origin")),
        axis: p3(o.get("axis")),
        count: num(o.get("count")),
        mirror: jv::is_true(o.get("mirror")),
        start: o.get("start").map(|s| p3(Some(s))),
        reff: o.get("ref").and_then(|r| r.get("feature")).and_then(Value::as_str).map(str::to_string),
    }
}

fn run(op: &str, base: Option<&Form>, args: &Value) -> R {
    let f = || base.cloned().unwrap_or_else(fc::empty_form);
    let a = |k: &str| args.get(k);
    match op {
        "readForm" => form::read_form_typed(a("raw")).map(|f| json!({"form": sum_form(&f)})),
        "box" | "plane" | "cylinder" | "torus" | "sphere" | "torusFitted" => {
            let x = jv::arr(a("a"));
            let g = |i: usize, d: f64| x.get(i).map(|v| v.as_f64().unwrap_or(f64::NAN)).unwrap_or(d);
            let out = match op {
                "box" => fc::box_cage(g(0, 1.0), g(1, 1.0), g(2, 1.0), g(3, 100.0), g(4, 100.0), g(5, 100.0)),
                "plane" => fc::plane(g(0, 2.0), g(1, 2.0), g(2, 100.0), g(3, 100.0)),
                "cylinder" => fc::cylinder(g(0, 8.0), g(1, 1.0), g(2, 50.0), g(3, 100.0), x.get(4).and_then(Value::as_bool).unwrap_or(true))?,
                "torus" => fc::torus(g(0, 8.0), g(1, 6.0), g(2, 50.0), g(3, 20.0)),
                "sphere" => fc::sphere(g(0, 2.0), g(1, 50.0), x.get(2).and_then(Value::as_bool).unwrap_or(true)),
                _ => fc::torus_fitted(g(0, 8.0), g(1, 6.0), g(2, 50.0), g(3, 20.0)),
            };
            Ok(json!({"form": sum_form(&out)}))
        }
        "refine" => {
            let k = num(a("k"));
            let m = fc::refine(&f(), k, false);
            let t = fc::topo(&m);
            let quads = m.f.iter().all(|g| g.len() == 4);
            Ok(json!({"mesh": mesh_summary(&m), "lim": if quads { lim_sum(&m, &t) } else { Value::Null }, "nrm": if quads && k >= 1.0 { nrm_sum(&m, &t) } else { Value::Null }, "edges": t.edges.len()}))
        }
        "conversionLevel" => Ok(num_v(fc::conversion_level(&f(), a("level").and_then(Value::as_f64)))),
        "formStats" => {
            let s = fc::form_stats(&f());
            Ok(json!({"verts": s.verts, "faces": s.faces, "edges": s.edges, "boundary": s.boundary, "nonQuads": s.non_quads, "extraordinary": s.extraordinary, "closed": s.closed}))
        }
        "cageEdges" => {
            let e = fc::cage_edges(&f());
            let wsum: f64 = e.iter().enumerate().map(|(i, x)| (i + 1) as f64 * (x.a as f64 * 3.0 + x.b as f64 * 5.0 + x.w)).sum();
            Ok(json!({"n": e.len(), "boundary": e.iter().filter(|x| x.boundary).count(), "wsum": wsum,
                "first": e.iter().take(3).map(|x| json!({"a": x.a, "b": x.b, "key": fc::ek_text(x.key), "w": x.w, "boundary": x.boundary})).collect::<Vec<_>>()}))
        }
        "patches" => {
            let lv = a("level").and_then(Value::as_f64);
            let pr = fc::patches(&f(), lv)?;
            let flat = flat_net(&pr);
            let sum_b: f64 = flat.iter().sum();
            if lv.is_some() {
                return Ok(json!({"level": pr.level, "n": pr.patches.len(), "exact": pr.exact, "irregular": pr.irregular, "sumB": sum_b, "rep": rep_json(fc::patch_report(&pr, 3))}));
            }
            let wsum: f64 = flat.iter().enumerate().map(|(i, b)| (i + 1) as f64 * b).sum();
            let uv: f64 = pr.patches.iter().map(|p| p.uv.iter().map(|q| q[0] + 2.0 * q[1]).sum::<f64>()).sum();
            Ok(json!({"level": pr.level, "n": pr.patches.len(), "exact": pr.exact, "approx": pr.approx, "irregular": pr.irregular, "sumB": sum_b, "wsumB": wsum,
                "first": net_json(&pr.patches[0].b, pr.mesh.h), "roots": pr.patches.iter().take(100).map(|p| p.root).collect::<Vec<_>>(),
                "flags": pr.patches.iter().take(100).map(|p| p.exact).collect::<Vec<_>>(), "uvsum": uv, "rep": rep_json(fc::patch_report(&pr, 5))}))
        }
        "limitMesh" => {
            let (pos, idx, tf) = fc::limit_mesh(&f(), num(a("level")));
            let s: f64 = pos.iter().map(|x| f64::from(*x)).sum();
            let ix: f64 = idx.iter().enumerate().map(|(i, b)| (i + 1) as f64 * f64::from(*b)).sum::<f64>() % 1000003.0;
            let tfs: f64 = tf.iter().enumerate().map(|(i, b)| (i + 1) as f64 * *b as f64).sum();
            Ok(json!({"np": pos.len(), "sum": s, "idx": ix, "ni": idx.len(), "triFace": tfs, "nt": tf.len()}))
        }
        "limitSamples" => {
            let r = fc::limit_samples(&f(), num(a("k")), num(a("extra")) as usize);
            let mut s = [0.0; 3];
            let mut faces = 0.0;
            for (i, q) in r.iter().enumerate() {
                s[0] += q.2[0] + q.1[0];
                s[1] += q.2[1] + q.1[1];
                s[2] += q.2[2];
                faces += (i + 1) as f64 * q.0 as f64;
            }
            let first = r.first().map(|q| json!({"face": q.0, "uv": q.1, "p": jv::pt3(q.2)}));
            Ok(json!({"n": r.len(), "s": jv::pt3(s), "first": first, "faces": faces}))
        }
        "quadPatch" => {
            let m = fc::mesh_of(&f());
            let t = fc::topo(&m);
            fc::quad_patch(&m, &t, 0, None).map(|(b, e)| json!({"b": net_json(&b, m.h), "exact": e}))
        }
        "edgeLoop" => Ok(Value::Array(fe::edge_loop(&f(), key(a("key"))).into_iter().map(key_text).collect())),
        "edgeRing" => fe::edge_ring(&f(), key(a("key"))).map(|v| Value::Array(v.into_iter().map(key_text).collect())),
        "loopPreview" => fe::loop_preview(&f(), key(a("key")), num(a("t"))).map(|(lines, closed, t)| {
            json!({"lines": lines.iter().map(|l| Value::Array(l.iter().map(|p| jv::pt3(*p)).collect())).collect::<Vec<_>>(), "closed": closed, "t": t})
        }),
        "loopEnds" => fe::loop_ends(&f(), key(a("key"))).map(|(x, y, l)| json!({"first": jv::pt3(x), "last": jv::pt3(y), "length": l})),
        "loopShare" => fe::loop_share(&f(), key(a("key")), a("distance").map(|_| num(a("distance"))), a("percent").and_then(Value::as_f64)).map(num_v),
        "selVerts" => Ok(Value::Array(fe::sel_verts(&f(), &sel(a("sel"))).into_iter().map(jv::unum).collect())),
        "extrudeFaces" => fr(fe::extrude_faces(&f(), &usizes(a("ids")), num(a("dist")))),
        "extrudeEdges" => fr(fe::extrude_edges(&f(), &keys(a("keys")), p3(a("vec")))),
        "insertEdgeLoop" => fr(fe::insert_edge_loop(&f(), key(a("key")), num(a("t")))),
        "insertPoint" => fr(fe::insert_point(&f(), key(a("key")), num(a("t")))),
        "subdivideFaces" => fr(fe::subdivide_faces(&f(), &usizes(a("ids")))),
        "deleteFaces" => fr(fe::delete_faces(&f(), &usizes(a("ids")))),
        "deleteVerts" => fr(fe::delete_verts(&f(), &usizes(a("ids")))),
        "deleteEdges" => fr(fe::delete_edges(&f(), &keys(a("keys")))),
        "weld" => fr(fe::weld(&f(), &usizes(a("ids")))),
        "crease" => fr(fe::crease(&f(), &keys(a("keys")), num(a("w")))),
        "uncrease" => fr(fe::uncrease(&f(), &keys(a("keys")))),
        "setWeights" => fr(fe::set_weights(&f(), &usizes(a("ids")), num(a("w")))),
        "setCorners" => fr(fe::set_corners(&f(), &usizes(a("ids")), a("on").and_then(Value::as_bool).unwrap_or(true))),
        "transform" => fr(fe::transform(&f(), &sel(a("sel")), &m4(a("M4")), num(a("soft")))),
        "move" => fr(fe::move_(&f(), &sel(a("sel")), p3(a("d")), num(a("soft")))),
        "rotate" => fr(fe::rotate(&f(), &sel(a("sel")), p3(a("center")), p3(a("axis")), num(a("deg")), num(a("soft")))),
        "scale" => {
            let s = match a("s") {
                Some(Value::Array(_)) => p3(a("s")),
                _ => [num(a("s")); 3],
            };
            fr(fe::scale(&f(), &sel(a("sel")), p3(a("center")), s, num(a("soft"))))
        }
        "selCenter" => Ok(jv::pt3(fe::sel_center(&f(), &sel(a("sel"))))),
        "flatten" => {
            let pl = a("pl").filter(|p| !p.is_null()).map(|p| (p3(p.get("o")), p3(p.get("n"))));
            fr(fe::flatten(&f(), &sel(a("sel")), pl))
        }
        "fillHole" => fr(fe::fill_hole(&f(), key(a("key")))),
        "boundaryLoop" => fe::boundary_loop(&f(), key(a("key"))).map(|v| Value::Array(v.into_iter().map(jv::unum).collect())),
        "addFace" => {
            let pts: Vec<circ::FacePt> = jv::arr(a("pts")).iter().map(facept).collect();
            fr(fe::add_face(&f(), &pts, num(a("tol"))))
        }
        "bridge" => fr(fe::bridge(&f(), &pick(a("A")), &pick(a("B")), num(a("segments")))),
        "setSymmetry" => {
            let x = jv::arr(a("a"));
            fr(fs::set_symmetry(&f(), x.first().and_then(Value::as_str).unwrap_or(""), num(x.get(1)), num(x.get(2))))
        }
        "setSymmetryPlane" => {
            let o = a("o").cloned().unwrap_or(Value::Null);
            let side = o.get("side").and_then(Value::as_f64).unwrap_or(1.0);
            let reff = o.get("ref").and_then(|r| r.get("feature")).and_then(Value::as_str).map(str::to_string);
            fr(fs::set_symmetry_plane(&f(), p3(o.get("o")), p3(o.get("n")), side, reff.as_deref()))
        }
        "planeThrough" => fs::plane_through(p3(a("a")), p3(a("b")), p3(a("c"))).map(|(o, n)| json!({"o": jv::pt3(o), "n": jv::pt3(n)})),
        "partners" => Ok(Value::Array(fs::partners(&f()).into_iter().map(|x| json!(x)).collect())),
        "resym" => fr(fs::resym(f())),
        "clearSymmetry" => Ok(json!({"form": sum_form(&fs::clear_symmetry(&f()))})),
        "symPlane" => Ok(match &f().sym {
            Some(s) => {
                let p = fs::sym_plane(s);
                json!({"o": jv::pt3(p.o), "n": jv::pt3(p.n), "axis": p.axis})
            }
            None => Value::Null,
        }),
        "followPlane" => {
            let pl = a("plane").cloned().unwrap_or(Value::Null);
            fr_opt(fs::follow_plane(&f(), p3(pl.get("o")), p3(pl.get("n"))))
        }
        "setSymmetryCircular" => fr(circ::set_symmetry_circular(&f(), &circ_opts(a("opts").unwrap_or(&Value::Null)))),
        "setSectors" => fr(circ::set_sectors(&f(), num(a("count")))),
        "followAxis" => {
            let l = a("line").cloned().unwrap_or(Value::Null);
            Ok(match circ::follow_axis(&f(), p3(l.get("o")), p3(l.get("d"))) {
                Some(f) => json!({"form": sum_form(&f)}),
                None => Value::Null,
            })
        }
        "sectorMoves" => {
            let Some(Sym::Circular(c)) = f().sym.clone() else { return Err("not circular".into()) };
            Ok(Value::Array(
                circ::sector_moves(&c)
                    .iter()
                    .map(|g| json!({"flip": g.flip, "identity": g.identity, "p": jv::pt3(g.point([3.0, 4.0, 5.0])), "d": jv::pt3(g.dir([1.0, 2.0, 3.0]))}))
                    .collect(),
            ))
        }
        "axisFrame" => {
            let Some(Sym::Circular(c)) = f().sym.clone() else { return Err("not circular".into()) };
            let x = circ::axis_frame(&c);
            Ok(json!({"o": jv::pt3(x.o), "a": jv::pt3(x.a), "u": jv::pt3(x.u), "w": jv::pt3(x.w)}))
        }
        "keptAngle" => {
            let Some(Sym::Circular(c)) = f().sym.clone() else { return Err("not circular".into()) };
            Ok(num_v(circ::kept_angle(&c)))
        }
        "fitTo" => {
            let r = num(a("R"));
            Ok(json!({"form": sum_form(&fc::fit_to(&f(), &|p| cc_part::vec::mul(cc_part::vec::norm(p), r), num(a("rounds")) as usize))}))
        }
        "pullTo" | "interpolate" => {
            let o = a("opts").cloned().unwrap_or(Value::Null);
            let (form_out, moved, worst, extra) = if op == "pullTo" {
                let r = num(a("R"));
                let mut opts = fe::PullOpts { verts: o.get("verts").map(|v| usizes(Some(v))), ..fe::PullOpts::default() };
                if let Some(g) = o.get("gap").and_then(Value::as_f64) {
                    opts.gap = g;
                }
                if let Some(g) = o.get("maxDist").and_then(Value::as_f64) {
                    opts.max_dist = g;
                }
                if let Some(g) = o.get("rounds").and_then(Value::as_f64) {
                    opts.rounds = g;
                }
                let mut proj = |l: [f64; 3], _h: Option<f64>, _v: usize| fe::Hit { p: cc_part::vec::mul(cc_part::vec::norm(l), r), n: None, tri: None };
                let res = fe::pull_to(&f(), &mut proj, &opts, None);
                (res.form, res.moved, res.worst, json!({"skipped": res.skipped, "rounds": res.rounds}))
            } else {
                let v = o.get("verts").map(|v| usizes(Some(v)));
                let res = fe::interpolate(&f(), v.as_deref(), None, 300.0);
                (res.form, res.moved, res.error, json!({"exact": res.exact, "rounds": res.rounds}))
            };
            let mut out = serde_json::Map::new();
            out.insert("form".into(), sum_form(&form_out));
            out.insert("moved".into(), json!(moved));
            out.insert(if op == "pullTo" { "worst" } else { "error" }.into(), num_v(worst));
            for (k, v) in extra.as_object().cloned().unwrap_or_default() {
                out.insert(k, v);
            }
            Ok(Value::Object(out))
        }
        "limitRows" => {
            let rows = fe::limit_rows(&f());
            let sum: f64 = rows.iter().map(|r| r.as_ref().map(|r| r.iter().map(|e| e.1 * (e.0 as f64 + 1.0)).sum::<f64>()).unwrap_or(0.0)).sum();
            let first = rows.first().and_then(|r| r.as_ref()).map(|r| Value::Array(r.iter().map(|e| json!([e.0, e.1])).collect()));
            Ok(json!({"n": rows.len(), "nulls": rows.iter().filter(|r| r.is_none()).count(),
                "lens": rows.iter().take(60).map(|r| r.as_ref().map(|r| r.len() as i64).unwrap_or(-1)).collect::<Vec<_>>(), "sum": sum, "first": first}))
        }
        "outlineCorners" => {
            let pts: Vec<[f64; 3]> = jv::arr(a("pts")).iter().map(|p| p3(Some(p))).collect();
            Ok(Value::Array(fe::outline_corners(&pts, num(a("deg"))).into_iter().map(jv::unum).collect()))
        }
        "fromOutline" => {
            let pts: Vec<[f64; 3]> = jv::arr(a("pts")).iter().map(|p| p3(Some(p))).collect();
            let o = a("opts").cloned().unwrap_or(Value::Null);
            let mut op = fe::OutlineOpts::new(num(o.get("height")));
            if let Some(l) = o.get("layers").and_then(Value::as_f64) {
                op.layers = l;
            }
            op.around = o.get("around").and_then(Value::as_f64);
            if let Some(c) = o.get("closed").and_then(Value::as_bool) {
                op.closed = c;
            }
            op.sharp = jv::is_true(o.get("sharp"));
            op.corners = o.get("corners").map(|c| usizes(Some(c)));
            op.normal = o.get("normal").map(|n| p3(Some(n)));
            fr(fe::from_outline(&pts, &op))
        }
        "chainLoops" => {
            let lines: Vec<Vec<[f64; 3]>> = jv::arr(a("lines")).iter().map(|l| jv::arr(Some(l)).iter().map(|p| p3(Some(p))).collect()).collect();
            let (loops, open) = fe::chain_loops(&lines, None);
            Ok(json!({"loops": loops.iter().map(|l| Value::Array(l.iter().map(|p| jv::pt3(*p)).collect())).collect::<Vec<_>>(), "open": open}))
        }
        "bestNormal" => {
            let pts: Vec<[f64; 3]> = jv::arr(a("pts")).iter().map(|p| p3(Some(p))).collect();
            Ok(jv::pt3(fe::best_normal(&pts)))
        }
        "partUses" => {
            let part = a("part").cloned().unwrap_or(Value::Null);
            Ok(json!({"plane": form::uses_plane_sym(&part), "weights": form::uses_form_weights(&part)}))
        }
        "toJSON" => Ok(Value::String(form::to_json(&f()))),
        other => Err(format!("op not handled: {other}")),
    }
}

#[test]
fn form_matches_the_js_under_node() {
    let data: Value = serde_json::from_str(DATA).expect("the oracle file parses");
    let bases: HashMap<String, Form> = data["bases"]
        .as_object()
        .map(|o| o.iter().filter_map(|(k, v)| Some((k.clone(), Form::from_value(v)?))).collect())
        .unwrap_or_default();
    // a base the JS made is read back, every field, before it is used
    for (k, v) in data["bases"].as_object().into_iter().flatten() {
        let b = &bases[k];
        let mut bad = Vec::new();
        close(v, &b.to_value(), k, &mut bad);
        assert!(bad.is_empty(), "base {k} does not survive a round trip: {bad:?}");
    }
    let cases = data["cases"].as_array().cloned().unwrap_or_default();
    assert!(cases.len() > 1000, "{} cases", cases.len());
    let mut bad: Vec<String> = Vec::new();
    for (i, c) in cases.iter().enumerate() {
        let op = c["op"].as_str().unwrap_or("");
        let base = c["base"].as_str().and_then(|b| bases.get(b));
        let args = &c["args"];
        let got = run(op, base, args);
        let want = &c["out"];
        let label = format!("#{i} {op} {} {}", c["base"], args.to_string().chars().take(80).collect::<String>());
        match (want.get("ok"), want.get("err")) {
            (Some(w), _) => match got {
                Ok(g) => close(w, &plain(&g), &label, &mut bad),
                Err(e) => bad.push(format!("{label}: the JS answered, the Rust refused: {e}")),
            },
            (None, Some(e)) => match got {
                Err(g) => {
                    if Some(g.as_str()) != e.as_str() {
                        bad.push(format!("{label}: error text {g:?} != {e}"));
                    }
                }
                Ok(g) => bad.push(format!(
                    "{label}: the JS refused ({e}), the Rust answered {}",
                    g.to_string().chars().take(100).collect::<String>()
                )),
            },
            _ => bad.push(format!("{label}: no answer in the oracle")),
        }
    }
    assert!(
        bad.is_empty(),
        "{} of {} cases differ; first ones:\n{}",
        bad.len(),
        cases.len(),
        bad.iter().take(40).cloned().collect::<Vec<_>>().join("\n")
    );
}
