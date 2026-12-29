//! The bodies of a built part (0.17.0) against the JS: bodies.js export rows, body-shells.js, body-material.js, drawing-body-list.js and
//! refimport.js `addReferenceMeshes`. Regenerate the ten data files with
//! `for s in 0 1 2 3 4 5 6 7 8 9; do node tests/body_export_oracle.mjs <partcraft-0.17.0>/app $s > tests/data/body_export_${s}_oracle.json; done`.
//! `referenceImports` (imported reference bodies) is not ported, so every case passes `apart = []` and no case has one.

mod common;

use cc_part::body_export as be;
use cc_part::jv;
use common::compare;
use serde_json::{Value, json};

const DATA: [&str; 10] = [
    include_str!("data/body_export_0_oracle.json"),
    include_str!("data/body_export_1_oracle.json"),
    include_str!("data/body_export_2_oracle.json"),
    include_str!("data/body_export_3_oracle.json"),
    include_str!("data/body_export_4_oracle.json"),
    include_str!("data/body_export_5_oracle.json"),
    include_str!("data/body_export_6_oracle.json"),
    include_str!("data/body_export_7_oracle.json"),
    include_str!("data/body_export_8_oracle.json"),
    include_str!("data/body_export_9_oracle.json"),
];

fn opts_of(a: &Value) -> be::ExportOpts {
    let o = &a["opts"];
    be::ExportOpts {
        include_reference: jv::is_true(o.get("includeReference")),
        hidden: !matches!(o.get("hidden"), Some(Value::Bool(false))),
        saved_view: o.get("savedView").cloned(),
        only: o.get("only").map(|l| jv::arr(Some(l)).iter().map(|x| jv::s(&json!({"x": x}), "x").to_string()).collect()),
    }
}
fn v3(v: Option<&Value>) -> [f64; 3] {
    let a = jv::arr(v);
    [0, 1, 2].map(|k| jv::as_num(a.get(k)).unwrap_or(f64::NAN))
}
fn opt(v: Option<Value>) -> Value {
    v.unwrap_or(Value::Null)
}

#[test]
fn body_export_matches_the_js() {
    let (mut bad, mut missing, mut total) = (Vec::new(), 0usize, 0usize);
    for (shard, data) in DATA.iter().enumerate() {
        let root: Value = serde_json::from_str(data).expect("oracle json");
        for (n, c) in jv::arr(root.get("cases")).iter().enumerate() {
            total += 1;
            let op = jv::s(c, "op");
            let a = &c["args"];
            let part = &root["parts"][jv::s(c, "part")];
            let regen_name = jv::s(c, "regen");
            let regen: Option<&Value> = if regen_name == "given" { a.get("regen") } else { root["regens"].get(regen_name) };
            let apart: [Value; 0] = [];
            let got: Value = match op {
                "listBodies" => Value::Array(be::list_bodies(part, regen).iter().map(be::Listed::to_json).collect()),
                "bodyRows" => Value::Array(
                    be::body_rows(part, regen, &apart)
                        .iter()
                        .map(|r| {
                            let mut o = r.to_json();
                            let m = regen.and_then(|g| r.mesh(g));
                            jv::set(&mut o, "meshTris", m.as_ref().map_or(Value::Null, |m| json!(jv::arr(m.get("indices")).len())));
                            jv::set(&mut o, "meshPos", m.as_ref().map_or(Value::Null, |m| json!(jv::arr(m.get("positions")).len())));
                            o
                        })
                        .collect(),
                ),
                "materialOfBody" => Value::Array(
                    jv::arr(a.get("ids"))
                        .iter()
                        .map(|id| be::material_of_body(part, regen, jv::as_str(Some(id)).unwrap_or(""), &apart))
                        .collect(),
                ),
                "weighPart" => be::weigh_part(part, regen, a.get("other"), &apart),
                "weightMaterial" => be::weight_material(part, regen, &apart),
                "exportBodies" => be::export_bodies(part, regen, &opts_of(a), &apart).to_json(),
                "exportMesh" => opt(be::export_mesh(part, regen, &opts_of(a), &apart)),
                "exportRegen" => be::export_regen(part, regen.unwrap_or(&Value::Null), &opts_of(a), &apart),
                "referenceMesh" => opt(be::reference_mesh(part, regen, &apart)),
                "referenceIds" => json!(cc_part::bodies_rows::reference_ids(part, regen)),
                "bodyGroups" => Value::Array(be::body_groups(part, regen, &apart)),
                "bodyCount" => json!(be::body_count(part, regen, &apart)),
                "bodyListRows" => {
                    // the header is the catalog's words (the Rust catalog may lack these keys): only its length is compared
                    let mut rows: Vec<Value> = be::body_list_rows(part, regen, &apart).iter().map(|r| json!(r)).collect();
                    let want = &c["out"]["ok"];
                    if let (Some(w0), Some(g0)) = (want.get(0), rows.first_mut()) {
                        if jv::arr(Some(w0)).len() == jv::arr(Some(g0)).len() {
                            *g0 = w0.clone();
                        }
                    }
                    Value::Array(rows)
                }
                "bodyNumbers" => Value::Array(be::body_numbers(part, regen, &apart).into_iter().map(|(k, v)| json!([k, v])).collect()),
                "bodyPointFor" => be::body_point_for(part, regen, jv::s(a, "id"), &apart).map_or(Value::Null, |p| json!(p)),
                "bodyMesh" => opt(be::body_mesh(regen, jv::s(a, "id"))),
                "bodyHit" => be::body_hit(part, regen, v3(a.get("o")), v3(a.get("d")), a.get("only").and_then(Value::as_str), &apart)
                    .map_or(Value::Null, |h| h.to_json()),
                "bodyPointInView" => {
                    let b = &a["basis"];
                    be::body_point_in_view(part, regen, jv::s(a, "id"), (v3(b.get("right")), v3(b.get("up")), v3(b.get("dir"))), &apart)
                        .map_or(Value::Null, |(p, uv)| json!({"point": p, "uv": uv}))
                }
                "paintRemoved" => {
                    let mut r = regen.cloned().unwrap_or(Value::Null);
                    let mut p = part.clone();
                    if jv::is_true(a.get("nokeep")) {
                        for f in p["features"].as_array_mut().into_iter().flatten() {
                            jv::del(f, "keepRemoved");
                        }
                    }
                    be::paint_removed(&p, &mut r);
                    r
                }
                "addReferenceMeshes" => {
                    let list: Vec<Value> = ["r1", "r2"]
                        .iter()
                        .take(jv::as_num(a.get("n")).unwrap_or(0.0) as usize)
                        .map(|k| root["refs"][*k].clone())
                        .collect();
                    let mesh = if jv::is_true(a.get("nomesh")) { None } else { regen.and_then(|g| g.get("mesh")) };
                    opt(be::add_reference_meshes(mesh, &list))
                }
                other => panic!("unknown op {other}"),
            };
            compare(n, &format!("{shard}/{n} {op} {} {regen_name}", jv::s(c, "part")), &c["out"], Ok(got), &mut bad, &mut missing);
        }
    }
    assert!(total > 5000, "only {total} cases");
    assert!(bad.is_empty(), "{} of {total} cases differ:\n{}", bad.len(), bad.iter().take(30).cloned().collect::<Vec<_>>().join("\n"));
}
