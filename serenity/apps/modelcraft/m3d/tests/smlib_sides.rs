//! JS-oracle tests for `cc_m3d::smlib_profile2d`, `smlib_sides` and `smlib_offset_round` (kernel-smlib/profile2d.js,
//! sides.js and offset-round.js of the 0.17.0 tree, run under Node). Expected values are the Node output in
//! `data/smlib_sides_oracle.json`, made with
//!   node oracle_sides.mjs > tests/data/smlib_sides_oracle.json
//! (the script imports `app/kernel-smlib/{sides,offset-round}.js` and a copy of `profile2d.js` with its private `cuts`
//! exported; the topologies are a box, cylinders (upright, tilted, lying), a frustum, a cylinder with a dome and a whole
//! sphere, in the shape `bind_topo.cpp` writes). Floats are compared to 1e-9 (relative above 1). A number array of more than
//! 40 entries is summarised as `{ n, sum, first, last }` on both sides.

mod smlib_support;

use cc_m3d::smlib_offset_round::round_grown;
use cc_m3d::smlib_profile2d::*;
use cc_m3d::smlib_sides::*;
use cc_m3d::smlib_topo::{TAU, Topo, V2, V3};
use serde_json::{Value, json};
use smlib_support::*;
use std::collections::HashSet;

const ORACLE: &str = include_str!("data/smlib_sides_oracle.json");

fn v2(v: &Value) -> V2 {
    [v[0].as_f64().unwrap_or(f64::NAN), v[1].as_f64().unwrap_or(f64::NAN)]
}
fn v3(v: &Value) -> V3 {
    [v[0].as_f64().unwrap_or(f64::NAN), v[1].as_f64().unwrap_or(f64::NAN), v[2].as_f64().unwrap_or(f64::NAN)]
}
fn c2(v: &Value) -> C2 {
    if v["t"] == "L" {
        line(v2(&v["a"]), v2(&v["b"]))
    } else {
        arc(v2(&v["c"]), v["r"].as_f64().unwrap_or(f64::NAN), v["a0"].as_f64().unwrap_or(f64::NAN), v["sw"].as_f64().unwrap_or(f64::NAN))
    }
}
fn c2j(c: &C2) -> Value {
    match *c {
        C2::L { a, b } => json!({ "t": "L", "a": a, "b": b }),
        C2::A { c, r, a0, sw } => json!({ "t": "A", "c": c, "r": r, "a0": a0, "sw": sw }),
    }
}
fn piecej(p: &Piece) -> Value {
    json!({ "c": c2j(&p.c), "back": p.back })
}
fn loopsj(l: &Option<Vec<Vec<Piece>>>) -> Value {
    match l {
        None => Value::Null,
        Some(ls) => Value::Array(ls.iter().map(|l| Value::Array(l.iter().map(piecej).collect())).collect()),
    }
}
fn near_j(n: &Near) -> Value {
    json!({ "d": n.d, "q": n.q, "u": n.u, "end": n.end })
}

#[test]
fn profile2d_primitives() {
    let o = parse(ORACLE);
    let p = &o["profile2d"];
    let curves: Vec<C2> = p["in"]["curves"].as_array().unwrap().iter().map(c2).collect();
    let pts: Vec<V2> = p["in"]["pts"].as_array().unwrap().iter().map(v2).collect();
    let got = |f: &dyn Fn(&C2) -> Value| Value::Array(curves.iter().map(f).collect());
    assert_same("pointAt", &p["pointAt"], &got(&|c| json!([point_at(c, 0.0), point_at(c, 0.3), point_at(c, 1.0)])));
    assert_same("tangentAt", &p["tangentAt"], &got(&|c| json!([tangent_at(c, 0.0), tangent_at(c, 0.5), tangent_at(c, 1.0)])));
    assert_same("lengthOf", &p["lengthOf"], &got(&|c| json!(length_of(c))));
    assert_same("startEnd", &p["startEnd"], &got(&|c| json!([start_of(c), end_of(c)])));
    assert_same("nearest", &p["nearest"], &got(&|c| Value::Array(pts.iter().map(|q| near_j(&nearest(c, *q))).collect())));
    let rect = &curves[..4];
    let inside_r: Vec<Value> = pts.iter().map(|q| json!(inside(rect, *q))).collect();
    assert_eq!(p["inside"], Value::Array(inside_r));
    let two = [arc([2.0, 2.0], 1.5, 0.0, TAU), arc([2.0, 2.0], 0.5, 0.0, TAU)];
    let inside_a: Vec<Value> = pts.iter().map(|q| json!(inside(&two, *q))).collect();
    assert_eq!(p["insideArcs"], Value::Array(inside_a));
    // cuts: every ordered pair (null on the diagonal)
    let cuts_got: Vec<Value> = curves
        .iter()
        .enumerate()
        .map(|(i, a)| {
            Value::Array(curves.iter().enumerate().map(|(j, b)| if i == j { Value::Null } else { json!(cuts(a, b, 1e-9)) }).collect())
        })
        .collect();
    assert_same("cuts", &p["cuts"], &Value::Array(cuts_got));
    let fwd = Piece { c: curves[0], back: false };
    let bk = Piece { c: curves[4], back: true };
    assert_same("reversed", &p["reversed"], &json!([piecej(&reversed(&fwd)), piecej(&reversed(&bk))]));
    assert_same("dist2", &p["dist2"], &json!(dist2([1.0, 2.0], [4.0, 6.0])));
    assert_same("len", &p["len"], &json!(len([3.0, 4.0])));
    assert_same("piece", &p["piece"], &json!([piece_from(&bk), piece_to(&bk), piece_heading(&bk, 0.3), piece_heading(&fwd, 0.5)]));
    let meets: Vec<Value> = p["meetIn"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| match meet(&c2(&m[0]), &c2(&m[1]), v2(&m[2])) {
            Some(q) => json!(q),
            None => Value::Null,
        })
        .collect();
    assert_same("meet", &p["meet"], &Value::Array(meets));
}

fn offsets(rect: &[C2], a: f64) -> Vec<C2> {
    let mut out = Vec::new();
    for c in rect {
        if let C2::L { a: p, b: q } = *c {
            let u = tangent_at(c, 0.0);
            let n = [-u[1] * a, u[0] * a];
            for k in [1.0, -1.0] {
                out.push(line([p[0] + k * n[0], p[1] + k * n[1]], [q[0] + k * n[0], q[1] + k * n[1]]));
            }
        }
    }
    out
}

#[test]
fn profile2d_regions_and_merging() {
    let o = parse(ORACLE);
    let p = &o["profile2d"];
    let curves: Vec<C2> = p["in"]["curves"].as_array().unwrap().iter().map(c2).collect();
    let rect: Vec<C2> = curves[..4].to_vec();
    let dist_r = |q: V2| rect.iter().map(|c| nearest(c, q).d).fold(f64::INFINITY, f64::min);
    let rounds: Vec<C2> = rect.iter().filter_map(|c| if let C2::L { a, .. } = *c { Some(arc(a, 0.5, 0.0, TAU)) } else { None }).collect();
    let merged_all = |l: &Option<Vec<Vec<Piece>>>| -> Value {
        match l {
            None => Value::Null,
            Some(ls) => loopsj(&Some(ls.iter().map(|x| merged(x, 1e-8)).collect())),
        }
    };
    let mut grown_c = rect.clone();
    grown_c.extend(offsets(&rect, 0.5));
    grown_c.extend(rounds);
    let grown = region(&grown_c, &|q| inside(&rect, q) || dist_r(q) < 0.5, 1e-9);
    assert_same("regionGrown", &p["regionGrown"], &loopsj(&grown));
    assert_same("mergedGrown", &p["mergedGrown"], &merged_all(&grown));
    let mut shr_c = rect.clone();
    shr_c.extend(offsets(&rect, 0.5));
    let shrunk = region(&shr_c, &|q| inside(&rect, q) && dist_r(q) > 0.5, 1e-9);
    assert_same("regionShrunk", &p["regionShrunk"], &loopsj(&shrunk));
    assert_same("mergedShrunk", &p["mergedShrunk"], &merged_all(&shrunk));
    let ring = region(
        &[arc([0.0, 0.0], 2.0, 0.0, TAU), arc([0.0, 0.0], 1.0, 0.0, TAU)],
        &|q| (q[0].hypot(q[1])) < 2.0 && q[0].hypot(q[1]) > 1.0,
        1e-9,
    );
    assert_same("regionRing", &p["regionRing"], &loopsj(&ring));
    assert_same("mergedRing", &p["mergedRing"], &merged_all(&ring));
    let open = region(&[line([0.0, 0.0], [1.0, 0.0]), line([1.0, 0.0], [1.0, 1.0])], &|q| q[0] > 0.5 && q[1] < 0.5, 1e-9);
    assert_same("regionOpen", &p["regionOpen"], &loopsj(&open));
    let ma = merged(
        &[
            Piece { c: arc([0.0, 0.0], 1.0, 0.0, std::f64::consts::PI), back: false },
            Piece { c: arc([0.0, 0.0], 1.0, std::f64::consts::PI, std::f64::consts::PI), back: false },
            Piece { c: line([1.0, 0.0], [2.0, 0.0]), back: false },
        ],
        1e-9,
    );
    assert_same("mergedArcs", &p["mergedArcs"], &Value::Array(ma.iter().map(piecej).collect()));
    let ml = merged(
        &[
            Piece { c: line([0.0, 0.0], [1.0, 0.0]), back: false },
            Piece { c: line([1.0, 0.0], [3.0, 0.0]), back: false },
            Piece { c: line([3.0, 0.0], [3.0, 2.0]), back: false },
        ],
        1e-9,
    );
    assert_same("mergedLines", &p["mergedLines"], &Value::Array(ml.iter().map(piecej).collect()));
}

fn result_json(r: &Result<SidesResult, SidesRefused>) -> Value {
    match r {
        Err(e) => json!({ "err": e.why, "face": if e.face.is_empty() { Value::Null } else { json!(e.face) }, "vars": Value::Null }),
        Ok(r) => {
            let paths: Vec<Value> = r
                .paths
                .iter()
                .map(|(face, path, dev)| match dev {
                    Some(d) => json!({ "face": face, "path": path, "dev": d }),
                    None => json!({ "face": face, "path": path }),
                })
                .collect();
            json!({ "ok": {
                "vertices": r.vertices,
                "edges": r.edges.iter().map(|e| e.to_json()).collect::<Vec<_>>(),
                "faces": r.faces.iter().map(|f| f.to_json()).collect::<Vec<_>>(),
                "fit": { "faces": r.fit_faces, "dev": r.fit_dev },
                "paths": paths,
            } })
        }
    }
}

#[test]
fn sides_solid_matches_javascript() {
    let o = parse(ORACLE);
    let cases = o["sides"].as_array().unwrap();
    assert!(cases.len() >= 18);
    let mut fitted = 0;
    for c in cases {
        let topo = Topo::from_json(&c["topo"]);
        let fp: Vec<Vec<V3>> = c["facePoints"].as_array().unwrap().iter().map(|l| l.as_array().unwrap().iter().map(v3).collect()).collect();
        let axis = v3(&c["axis"]);
        let d = c["d"].as_f64().unwrap_or(f64::NAN);
        let r = sides_solid(&topo, axis, d, &fp);
        if let Ok(r) = &r {
            fitted += r.fit_faces;
        }
        let got = summ(&result_json(&r));
        let name = c["name"].as_str().unwrap_or("?");
        assert_same(name, &c["result"], &got);
    }
    assert!(fitted >= 5, "the fitted path is exercised");
}

#[test]
fn mesh_crossing_matches_javascript() {
    let o = parse(ORACLE);
    for c in o["crossing"].as_array().unwrap() {
        let m = &c["mesh"];
        let mesh = FaceMesh {
            positions: m["positions"].as_array().unwrap().iter().map(|x| x.as_f64().unwrap_or(f64::NAN)).collect(),
            indices: m["indices"].as_array().unwrap().iter().map(|x| x.as_u64().unwrap_or(0) as usize).collect(),
            tri_face: m["triFace"].as_array().unwrap().iter().map(|x| x.as_u64().unwrap_or(0) as usize).collect(),
        };
        let near: HashSet<(usize, usize)> = c["near"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|s| {
                let s = s.as_str()?;
                let (a, b) = s.split_once('|')?;
                Some((a.parse().ok()?, b.parse().ok()?))
            })
            .collect();
        let got = match mesh_crossing(&mesh, &near) {
            Some(p) => json!([p[0], p[1]]),
            None => Value::Null,
        };
        assert_eq!(c["result"], got);
    }
}

#[test]
fn round_grown_matches_javascript() {
    let o = parse(ORACLE);
    let mut written = 0;
    for c in o["round"].as_array().unwrap() {
        let topo = Topo::from_json(&c["topo"]);
        let d = c["d"].as_f64().unwrap_or(f64::NAN);
        let got = match round_grown(&topo, d) {
            Some(t) => {
                written += 1;
                summ(&t.to_json())
            }
            None => Value::Null,
        };
        assert_same(c["name"].as_str().unwrap_or("?"), &c["result"], &got);
    }
    assert!(written >= 3);
}

#[test]
fn hostile_inputs_do_not_panic() {
    // an empty topology, a face with no edges, a zero axis
    let empty = Topo::default();
    assert!(sides_solid(&empty, [0.0, 0.0, 1.0], 1.0, &[]).is_ok());
    assert!(round_grown(&empty, 1.0).is_none());
    assert!(sides_solid(&empty, [0.0; 3], 1.0, &[]).is_err());
}
