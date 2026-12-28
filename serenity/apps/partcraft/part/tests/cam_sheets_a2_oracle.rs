//! The pure parts of cam-sheets.js against the JS (`tests/cam_sheets_a2_oracle.mjs`): `loopToPrims`, `bboxExact`, `layerTexts`.

mod a2_common;
use a2_common::replay;
use cc_part::cam_sheets as cs;
use cc_part::jv;
use serde_json::{Value, json};

const DATA: &str = include_str!("data/cam_sheets_a2_oracle.json");

fn answer(f: &str, i: &Value) -> Result<Value, String> {
    Ok(match f {
        "loopToPrims" => Value::Array(cs::loop_to_prims(jv::arr(i.get("l")))),
        "bboxExact" => {
            let b = |r: cs::Box2| json!({"x0": jv::num(r.x0), "y0": jv::num(r.y0), "x1": jv::num(r.x1), "y1": jv::num(r.y1)});
            let names: Vec<String> = jv::arr(i.get("names")).iter().map(|x| jv::s(&json!({"v": x}), "v").to_string()).collect();
            let rect = vec![json!({"x": 0, "y": 0}), json!({"x": 10, "y": 0}), json!({"x": 10, "y": 5}), json!({"x": 0, "y": 5})];
            let bulged = vec![
                json!({"x": 0, "y": 0, "b": 0.5}),
                json!({"x": 10, "y": 0}),
                json!({"x": 10, "y": 5, "b": -0.3}),
                json!({"x": 0, "y": 5}),
            ];
            match names.first().map(String::as_str) {
                Some("rect+bulged") => b(cs::bbox_exact(&[rect, bulged])),
                None => b(cs::bbox_exact(&[])),
                _ => return Err("the all-loops case is replayed from the file".into()),
            }
        }
        "layerTexts" => Value::Array(
            cs::layer_texts(jv::s(i, "text"), jv::s(i, "layer"))
                .into_iter()
                .map(|t| {
                    jv::obj(vec![
                        ("type", t.kind.into()),
                        ("layer", t.layer.into()),
                        ("x", jv::num(t.x)),
                        ("y", jv::num(t.y)),
                        ("s", t.s.into()),
                    ])
                })
                .collect(),
        ),
        other => return Err(format!("unknown fn {other}")),
    })
}

#[test]
fn sheets_pure_parts_match_the_js() {
    let cases: Vec<Value> = serde_json::from_str(DATA).unwrap_or_default();
    // the loops of the "all" bboxExact case are rebuilt from the loopToPrims cases' inputs, in file order
    let mut loops: Vec<Vec<Value>> = Vec::new();
    for c in &cases {
        if c["fn"] == "loopToPrims" {
            let l = jv::arr(c["input"].get("l")).to_vec();
            if !l.is_empty() {
                loops.push(l);
            }
        }
    }
    let (n, mut bad) = replay(DATA, &|f, i| {
        if f == "bboxExact" && jv::arr(i.get("names")).len() > 2 {
            let mut out = Vec::new();
            for l in &loops {
                let b = cs::bbox_exact(std::slice::from_ref(l));
                out.push(json!({"x0": jv::num(b.x0), "y0": jv::num(b.y0), "x1": jv::num(b.x1), "y1": jv::num(b.y1)}));
            }
            return Ok(Value::Array(out));
        }
        answer(f, i)
    });
    assert!(n > 50, "cases: {n}");
    bad.truncate(8);
    assert!(bad.is_empty(), "{} differ, first: {:#?}", bad.len(), bad);
}
