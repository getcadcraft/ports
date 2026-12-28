//! model-arcs.js `arcAxisCurve` / `profileCurve` and head-body.js `headBody` (draw/arc_write.rs): the lines written, compared with the
//! JavaScript's own run (BimCraft 0.17.0), recorded in data/arc_write_oracle.json by:
//!   node tests/arc_write_oracle.mjs tests/data <scratch-dir> <bimcraft-0.17.0 release folder>
mod common_e;
use cc_bim::draw::arc_write::{arc_axis_curve, head_body, profile_curve};
use cc_bim::draw::opening_heads::RawHead;
use cc_bim::draw::writer::W;
use common_e::{f, load, run_op};
use serde_json::{Value as J, json};

fn v2(v: &J) -> [f64; 2] {
    [f(&v[0]), f(&v[1])]
}
fn pts3(v: &J) -> Vec<[f64; 3]> {
    v.as_array().unwrap().iter().map(|p| [f(&p[0]), f(&p[1]), p.get(2).and_then(J::as_f64).unwrap_or(0.0)]).collect()
}

#[test]
fn curves_and_head_solids() {
    let d = load("arc_write_oracle.json");
    let texts = d["texts"].as_object().unwrap();
    assert!(texts.contains_key("v23"));
    let (mut threw, mut made) = (0, 0);
    for op in d["ops"].as_array().unwrap() {
        let name = op["name"].as_str().unwrap().to_string();
        threw += usize::from(op["threw"].is_string());
        made += usize::from(op["result"]["id"].is_number());
        let text = texts[op["text"].as_str().unwrap()].as_str().unwrap().to_string();
        run_op(text, op, |w: &mut W<'_>| {
            let id = if name.starts_with("arcAxisCurve") {
                arc_axis_curve(w, v2(&op["wall"]["a"]), v2(&op["wall"]["b"]), f(&op["wall"]["bulge"]))?
            } else if name.starts_with("profileCurve") {
                profile_curve(w, &pts3(&op["pts"]))?
            } else {
                let h = &op["head"];
                let raw = (!h.is_null()).then(|| RawHead {
                    kind: h["kind"].as_str().unwrap().to_string(),
                    rise: h["rise"].as_f64().unwrap_or(f64::NAN),
                    radius: h["radius"].as_f64().unwrap_or(f64::NAN),
                    pts: h.get("pts").map(pts3),
                });
                head_body(w, raw.as_ref(), f(&op["width"]), f(&op["height"]), f(&op["deep"]))?
            };
            Ok(json!({ "id": id }))
        });
    }
    assert!(threw >= 2 && made > 30, "{threw} {made}");
}
