//! kernel.js (0.17.0), the parts that stand on plain numbers and lists, against the Node oracle:
//! `tests/data/kernel_checks_oracle.json` was made by
//!   node tests/kernel_checks_oracle.mjs <partcraft-0.17.0/app dir> tests/data/kernel_checks_oracle.json
//! from the module as shipped (the page's catalog the one the Rust has). Every case is replayed and compared (1e-9 relative).

use cc_part::i18n::F;
use cc_part::kernel_checks::*;
use serde_json::{Value, json};

const DATA: &str = include_str!("data/kernel_checks_oracle.json");

fn close(a: &Value, b: &Value, path: &str, bad: &mut Vec<String>) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap_or(f64::NAN), y.as_f64().unwrap_or(f64::NAN));
            if (x - y).abs() > 1e-9 * 1.0_f64.max(x.abs()).max(y.abs()) {
                bad.push(format!("{path}: {x} != {y}"));
            }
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
            let mut kx: Vec<&String> = x.keys().collect();
            let mut ky: Vec<&String> = y.keys().collect();
            kx.sort();
            ky.sort();
            if kx != ky {
                bad.push(format!("{path}: keys {kx:?} != {ky:?}"));
                return;
            }
            for (k, v) in x {
                close(v, &y[k], &format!("{path}.{k}"), bad);
            }
        }
        (x, y) => {
            if x != y {
                bad.push(format!("{path}: {x} != {y}"));
            }
        }
    }
}

fn f(v: &Value) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}
fn v3(v: &Value) -> [f64; 3] {
    [f(&v[0]), f(&v[1]), f(&v[2])]
}
fn s(v: &Value) -> String {
    v.as_str().unwrap_or("").to_string()
}
fn truthy(v: &Value) -> bool {
    !matches!(v, Value::Null | Value::Bool(false))
}
fn wall_face(v: &Value) -> WallFace {
    WallFace {
        ty: s(&v["type"]),
        n: if v["n"].is_null() { [0.0; 3] } else { v3(&v["n"]) },
        axis_d: if v["axis"].is_null() { [0.0; 3] } else { v3(&v["axis"]["d"]) },
    }
}
fn edge(v: &Value) -> Option<F> {
    match v {
        Value::Null => None,
        Value::Number(x) => Some(F::N(x.as_f64().unwrap_or(f64::NAN))),
        other => Some(F::S(s(other))),
    }
}
fn result(r: Result<(), FeatureError>) -> Value {
    match r {
        Ok(()) => json!({ "ok": null }),
        Err(e) => json!({ "error": e.message, "info": e.info }),
    }
}
fn gl(v: &Value) -> GlMesh {
    let u32s = |k: &str| -> Vec<u32> { v[k].as_array().map(|a| a.iter().map(|x| f(x) as u32).collect()).unwrap_or_default() };
    GlMesh {
        num_prop: 3,
        vert_properties: v["vertProperties"].as_array().map(|a| a.iter().map(|x| f(x) as f32).collect()).unwrap_or_default(),
        tri_verts: u32s("triVerts"),
        face_id: if v["faceID"].is_null() { None } else { Some(u32s("faceID")) },
        run_index: u32s("runIndex"),
        run_original_id: u32s("runOriginalID"),
    }
}
fn gl_json(m: &GlMesh) -> Value {
    json!({ "numProp": m.num_prop, "vertProperties": m.vert_properties, "triVerts": m.tri_verts, "faceID": m.face_id, "runIndex": m.run_index, "runOriginalID": m.run_original_id })
}

#[test]
fn kernel_checks_match_the_js() {
    let d: Value = serde_json::from_str(DATA).expect("oracle json");
    let mut bad: Vec<String> = Vec::new();
    let cases = d["cases"].as_array().expect("cases");
    for (ci, c) in cases.iter().enumerate() {
        let i = &c["input"];
        let got: Value = match c["fn"].as_str().unwrap_or("") {
            "isWall" => json!({ "ok": is_wall(&wall_face(&i["fc"]), v3(&i["pull"])) }),
            "hexPocket" => json!({ "ok": hex_pocket(f(&i["f"]["turn"]), f(&i["f"]["nutAF"]), f(&i["x"]), f(&i["y"])) }),
            "checkRoundFits" => {
                let rows: Vec<RoundRow> = i["rows"]
                    .as_array()
                    .expect("rows")
                    .iter()
                    .map(|r| RoundRow {
                        s: f(&r["s"]),
                        reach: f(&r["reach"]),
                        size: f(&r["size"]),
                        keepable: r["keepable"] == true,
                        two: r["two"] == true,
                        face: s(&r["face"]),
                        u: v3(&r["u"]),
                        a: v3(&r["a"]),
                        edge: edge(&r["edge"]),
                    })
                    .collect();
                result(check_round_fits(&rows, i["rim"] == true))
            }
            "checkRimFits" => {
                let rims: Vec<Rim> = i["rims"]
                    .as_array()
                    .expect("rims")
                    .iter()
                    .map(|r| Rim {
                        sh: RimShape {
                            wall: f(&r["sh"]["wall"]),
                            room: f(&r["sh"]["room"]),
                            ur: f(&r["sh"]["ur"]),
                            r: f(&r["sh"]["R"]),
                            partial: truthy(&r["sh"]["partial"]),
                            wall_face: s(&r["sh"]["wallFace"]),
                            plane_face: s(&r["sh"]["planeFace"]),
                            c: v3(&r["sh"]["c"]),
                        },
                        dw: f(&r["dw"]),
                        ds: f(&r["ds"]),
                        two: r["two"] == true,
                        size: f(&r["size"]),
                        face: s(&r["face"]),
                    })
                    .collect();
                let fits: Vec<RimFit> = i["fits"]
                    .as_array()
                    .expect("fits")
                    .iter()
                    .map(|r| RimFit { face: s(&r["face"]), a: v3(&r["a"]), u: v3(&r["u"]), s: f(&r["s"]) })
                    .collect();
                result(check_rim_fits(&rims, &fits, &s(&i["what"])))
            }
            "tangentChain" => {
                let m = &d["meshes"][s(&i["mesh"])];
                let indices: Vec<u32> = m["indices"].as_array().expect("indices").iter().map(|x| f(x) as u32).collect();
                let positions: Vec<f32> = m["positions"].as_array().expect("positions").iter().map(|x| f(x) as f32).collect();
                let tri_face: Vec<i32> = m["triFace"].as_array().expect("triFace").iter().map(|x| f(x) as i32).collect();
                let faces: Vec<WallFace> = m["faces"].as_array().expect("faces").iter().map(wall_face).collect();
                let start: Vec<i32> = i["start"].as_array().expect("start").iter().map(|x| f(x) as i32).collect();
                let b = ChainBody { indices: &indices, positions: &positions, tri_face: &tri_face, faces: &faces };
                json!({ "ok": tangent_chain(&b, &start, v3(&i["pull"]), f(&i["res"])) })
            }
            "faceHintsOf" => {
                let hints: Vec<(u32, u32)> =
                    i["hints"].as_array().expect("hints").iter().map(|h| (f(&h[0]) as u32, f(&h[1]) as u32)).collect();
                json!({ "ok": face_hints_of(&gl(&i["gm"]), &hints) })
            }
            "sideBySide" => {
                let list: Vec<(GlMesh, BBox)> = i["bodies"]
                    .as_array()
                    .expect("bodies")
                    .iter()
                    .map(|b| (gl(&b["gm"]), BBox { min: v3(&b["box"]["min"]), max: v3(&b["box"]["max"]) }))
                    .collect();
                let (m, b) = side_by_side(&list).expect("non-empty");
                json!({ "ok": { "mesh": gl_json(&m), "box": { "min": b.min, "max": b.max } } })
            }
            "styleRuns" => match style_runs(&i["f"], f(&i["nt"]) as usize) {
                None => json!({ "ok": null }),
                Some((g, of)) => {
                    json!({ "ok": { "groups": g.iter().map(|x| json!({ "n": x.n, "body": x.body, "colour": x.colour })).collect::<Vec<_>>(), "groupOf": of } })
                }
            },
            "withRounds" => {
                let pairs =
                    |v: &Value| -> Vec<(String, f64)> { v.as_array().expect("pairs").iter().map(|p| (s(&p[0]), f(&p[1]))).collect() };
                let out = with_rounds(&pairs(&i["frames"]), &pairs(&i["rounds"]));
                json!({ "ok": out.iter().map(|(k, v)| json!([k, v])).collect::<Vec<_>>() })
            }
            other => panic!("no fn {other}"),
        };
        close(&c["out"], &got, &format!("#{ci} {} {}", c["fn"], c["input"].to_string().chars().take(70).collect::<String>()), &mut bad);
    }
    assert!(
        bad.is_empty(),
        "{} of {} cases differ:\n{}",
        bad.len(),
        cases.len(),
        bad.iter().take(20).cloned().collect::<Vec<_>>().join("\n")
    );
}
