//! corner-cut.js and hole-far.js (0.17.0) against the JS: `tests/corner_far_oracle.mjs` ran the corner finder, shape and tool and the far
//! side of a hole with its ray test under node:
//! `node tests/corner_far_oracle.mjs <partcraft-0.17.0>/app > tests/data/corner_far_oracle.json`.

mod common;

use cc_part::corner_far as cf;
use cc_part::faces::Mesh;
use cc_part::meshfaces::{EdgeRec, FaceRec};
use cc_part::vec::V3;
use common::compare;
use serde_json::{Value, json};

const DATA: &str = include_str!("data/corner_far_oracle.json");

fn v3(v: &Value) -> V3 {
    let g = |i: usize| v.get(i).and_then(Value::as_f64).unwrap_or(f64::NAN);
    [g(0), g(1), g(2)]
}
fn pts(v: &Value) -> Vec<f64> {
    v.as_array().map(|a| a.iter().filter_map(Value::as_f64).collect()).unwrap_or_default()
}
fn ints(v: &Value) -> Vec<u32> {
    v.as_array().map(|a| a.iter().filter_map(|x| x.as_u64().map(|n| n as u32)).collect()).unwrap_or_default()
}
fn faces_of(b: &Value) -> Vec<FaceRec> {
    b["faces"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|f| FaceRec {
                    name: f["name"].as_str().map(str::to_string),
                    ty: f["type"].as_str().unwrap_or("").to_string(),
                    area: 0.0,
                    at: [0.0; 3],
                    n: f.get("n").filter(|x| !x.is_null()).map(v3),
                    o: None,
                    axis: None,
                    r: None,
                    surf: None,
                    was: None,
                    split: false,
                    line: None,
                })
                .collect()
        })
        .unwrap_or_default()
}
fn edges_of(b: &Value) -> Vec<EdgeRec> {
    b["edges"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|e| EdgeRec {
                    faces: [e["faces"][0].as_str().unwrap_or("").to_string(), e["faces"][1].as_str().unwrap_or("").to_string()],
                    at: [0.0; 3],
                    a: v3(&e["a"]),
                    b: v3(&e["b"]),
                    len: 0.0,
                    ty: if e["type"] == "line" { "line" } else { "arc" },
                    circ: None,
                    lines: None,
                    alt: None,
                    pts: None,
                })
                .collect()
        })
        .unwrap_or_default()
}
fn mesh_of(b: &Value) -> Option<(Mesh, Vec<i32>)> {
    let m = b.get("mesh").filter(|m| !m.is_null())?;
    let tf = m["triFace"].as_array()?.iter().filter_map(|x| x.as_i64().map(|n| n as i32)).collect();
    Some((Mesh { positions: pts(&m["positions"]), indices: ints(&m["indices"]), tri_face: None }, tf))
}
fn slim(c: &cf::CornerPoint) -> Value {
    json!({"p": c.p, "ends": c.ends.iter().map(|x| json!({"ei": x.ei, "other": x.other})).collect::<Vec<_>>()})
}
fn shape_json(s: &cf::Shape) -> Value {
    match s {
        cf::Shape::Error(e) => json!({"error": e}),
        cf::Shape::Ok { p, edges } => {
            json!({"p": p, "edges": edges.iter().map(|e| json!({"ei": e.ei, "u": e.u, "len": e.len})).collect::<Vec<_>>()})
        }
    }
}
fn exit_json(e: Option<cf::Exit>) -> Value {
    match e {
        None => Value::Null,
        Some(x) => json!({"axis": x.axis, "ref": x.reference, "hi": x.hi, "entry": x.entry}),
    }
}
struct Raw {
    vp: Vec<f32>,
    np: usize,
    tv: Vec<u32>,
}
fn raw(m: &Value) -> Raw {
    Raw {
        vp: m["vertProperties"].as_array().map(|a| a.iter().map(|x| x.as_f64().unwrap_or(f64::NAN) as f32).collect()).unwrap_or_default(),
        np: m["numProp"].as_u64().unwrap_or(3) as usize,
        tv: ints(&m["triVerts"]),
    }
}

fn answer(op: &str, a: &Value) -> Result<Value, String> {
    let body = &a["body"];
    let (faces, edges) = (faces_of(body), edges_of(body));
    let mesh = mesh_of(body);
    let cb = cf::CornerBody { faces: &faces, mesh: mesh.as_ref().map(|(m, t)| (m, t.as_slice())) };
    let points = cf::corner_points(&edges);
    let at = a["at"].as_u64().unwrap_or(0) as usize;
    Ok(match op {
        "points" => Value::Array(points.iter().map(slim).collect()),
        "shape" => shape_json(&cf::corner_shape(&cb, &points[at])),
        "into" => {
            let (m, t) = mesh.as_ref().ok_or("no mesh")?;
            let fi = a["fi"].as_u64().unwrap_or(0) as usize;
            let n = faces[fi].n.ok_or("no normal")?;
            cf::into(m, t, fi, n, v3(&a["at"]), v3(&a["d"]), a["L"].as_f64().unwrap_or(0.0)).map_or(Value::Null, |u| json!(u))
        }
        "near" => cf::corner_near(&points, v3(&a["p"]), a["tol"].as_f64().unwrap_or(1e-4)).map_or(Value::Null, slim),
        "ref" => cf::corner_ref(&points[at]),
        "find" => {
            let faces: Vec<String> =
                a["ref"]["faces"].as_array().map(|x| x.iter().filter_map(|s| s.as_str().map(str::to_string)).collect()).unwrap_or_default();
            let pos = a["ref"].get("at").filter(|x| !x.is_null()).map(v3);
            match cf::find_corner_point(&points, &faces, pos) {
                None => Value::Null,
                Some(c) if a["body"]["edges"].as_array().is_some_and(|e| e.len() > 12) => json!({"n": c.ends.len(), "p": c.p}),
                Some(c) => slim(c),
            }
        }
        "dist" => json!(cf::corner_distances(&a["f"])),
        "tool" => {
            let s = cf::corner_shape(&cb, &points[at]);
            let cf::Shape::Ok { p, edges } = s else { return Err("not a corner".into()) };
            let d = pts(&a["dist"]);
            let (q, hull) = cf::corner_tool(p, &edges, &[d[0], d[1], d[2]]);
            json!({"q": q, "points": hull})
        }
        "sink" => json!(cf::sink_depth(
            a["D"].as_f64().unwrap_or(f64::NAN),
            a["d"].as_f64().unwrap_or(f64::NAN),
            a["angle"].as_f64().unwrap_or(f64::NAN)
        )),
        "applies" => json!(cf::far_applies(&a["f"])),
        "uses" => json!(cf::uses_far_side(&a["part"])),
        "read" => {
            let mut g = json!({});
            match cf::read_far(&a["f"], &mut g) {
                Ok(()) => g,
                Err(k) => json!({"err": k}),
            }
        }
        "set" => {
            let mut f = a["f"].clone();
            cf::set_far(&mut f, a["kind"].as_str().unwrap_or(""));
            f
        }
        "exit" => {
            let r = raw(&a["mesh"]);
            let m = cf::RayMesh { vert_properties: &r.vp, num_prop: r.np, tri_verts: &r.tv };
            let (ex, ey) = if a["din"][2] == json!(-1) { ([0.0, 1.0, 0.0], [1.0, 0.0, 0.0]) } else { ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]) };
            exit_json(cf::far_exit(&m, v3(&a["o"]), ex, ey, v3(&a["din"]), &pts(&a["radii"]), a["box"].as_f64()))
        }
        "hits" => {
            let r = raw(&a["mesh"]);
            let m = cf::RayMesh { vert_properties: &r.vp, num_prop: r.np, tri_verts: &r.tv };
            let h = cf::ray_hits(&m, v3(&a["o"]), [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0], a["R"].as_f64().unwrap_or(0.0));
            Value::Array(
                a["uv"]
                    .as_array()
                    .map(|x| {
                        x.iter()
                            .map(|q| {
                                Value::Array(
                                    h.at(q[0].as_f64().unwrap_or(0.0), q[1].as_f64().unwrap_or(0.0))
                                        .into_iter()
                                        .map(|(d, o)| json!([d, o]))
                                        .collect(),
                                )
                            })
                            .collect()
                    })
                    .unwrap_or_default(),
            )
        }
        other => return Err(format!("unknown op {other}")),
    })
}

#[test]
fn corner_far_matches_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let cases = root["cases"].as_array().expect("cases");
    let mut bad = Vec::new();
    let mut missing = 0usize;
    for (i, c) in cases.iter().enumerate() {
        let op = c["op"].as_str().unwrap_or("");
        compare(i, &format!("{op} {}", c["name"].as_str().unwrap_or("")), &c["out"], answer(op, &c["args"]), &mut bad, &mut missing);
    }
    assert!(bad.is_empty(), "{} differences, first: {:#?}", bad.len(), &bad[..bad.len().min(15)]);
    assert!(cases.len() >= 60, "{} cases", cases.len());
}
