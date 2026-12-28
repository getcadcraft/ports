//! wall-stack.js and the file-writing parts of wall-stack-model.js (draw/wall_stack.rs). Expected values come from the JavaScript
//! (BimCraft 0.17.0), recorded in data/wall_stack_oracle.json by:
//!   node tests/wall_stack_oracle.mjs tests/data <bimcraft-0.17.0 release folder>
mod common_e;
use cc_bim::draw::wall_model::{StackMark, read_model_walls};
use cc_bim::draw::wall_stack as ws;
use cc_bim::draw::writer::W;
use common_e::{close, f, load, open, read_op, run_op};
use serde_json::{Value as J, json};
use std::collections::HashMap;

fn v2(v: &J) -> [f64; 2] {
    [f(&v[0]), f(&v[1])]
}
fn opt(v: &J) -> Option<f64> {
    if v.is_null() { None } else { Some(f(v)) }
}
fn ok(v: J) -> J {
    json!({ "ok": v })
}
fn line(v: &J) -> ([f64; 2], [f64; 2]) {
    (v2(&v["a"]), v2(&v["b"]))
}
fn line_json(l: &([f64; 2], [f64; 2])) -> J {
    json!({ "a": l.0, "b": l.1 })
}
fn types_json(t: &[ws::StackType]) -> J {
    J::Array(t.iter().map(ws::StackType::to_json).collect())
}
fn strs(v: &J) -> Vec<String> {
    v.as_array().unwrap().iter().map(|g| g.as_str().unwrap().to_string()).collect()
}

#[test]
fn the_rules() {
    let d = load("wall_stack_oracle.json");
    let c = &d["cases"];
    let mut kept = 0;
    for e in c["clean"].as_array().unwrap() {
        let got = ws::clean_stack_type(&e["input"]);
        kept += usize::from(got.is_some());
        close(&ok(got.map_or(J::Null, |t| t.to_json())), &e["out"], "clean");
    }
    assert!(kept >= 10);
    for e in c["offsets"].as_array().unwrap() {
        let thick: Vec<f64> = e["thick"].as_array().unwrap().iter().map(f).collect();
        let got = ws::step_offsets(e["align"].as_str().unwrap(), &thick, e["ext"].as_str().unwrap_or("left"));
        close(&ok(json!(got)), &e["out"], "offsets");
    }
    for e in c["bands"].as_array().unwrap() {
        let hs: Vec<Option<f64>> = e["heights"].as_array().unwrap().iter().map(opt).collect();
        let got = ws::step_bands(&hs, f(&e["offset"]), f(&e["total"]))
            .map_or(J::Null, |b| J::Array(b.iter().map(|(o, h)| json!({ "baseOffset": o, "height": h })).collect()));
        close(&ok(got), &e["out"], "bands");
    }
    for e in c["stepFor"].as_array().unwrap() {
        let hs: Vec<f64> = e["heights"].as_array().unwrap().iter().map(f).collect();
        let got = ws::step_for(&hs, f(&e["sill"]), f(&e["height"])).map_or(J::Null, |(k, s)| json!({ "k": k, "sill": s }));
        close(&ok(got), &e["out"], "stepFor");
    }
    for e in c["offsetLine"].as_array().unwrap() {
        let bulge = opt(&e["bulge"]).unwrap_or(0.0);
        let off = if e["off"].is_null() { f64::NAN } else { f(&e["off"]) };
        let got = ws::offset_line(v2(&e["a"]), v2(&e["b"]), bulge, off);
        close(&ok(line_json(&got)), &e["out"], "offsetLine");
    }
    for e in c["crossing"].as_array().unwrap() {
        close(&ok(ws::crossing(line(&e["p"]), line(&e["q"])).map_or(J::Null, |p| json!(p))), &e["out"], "crossing");
    }
    for e in c["join"].as_array().unwrap() {
        let mut stacks: Vec<ws::StackLines> = e["stacks"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| ws::StackLines {
                storey: opt(&s["storey"]),
                a: v2(&s["base"]["a"]),
                b: v2(&s["base"]["b"]),
                bulge: f(&s["base"]["bulge"]),
                lines: s["lines"].as_array().unwrap().iter().map(line).collect(),
                thick: s["thick"].as_array().unwrap().iter().map(f).collect(),
            })
            .collect();
        ws::join_stacks(&mut stacks, f(&e["tol"]));
        let got: Vec<J> = stacks.iter().zip(e["stacks"].as_array().unwrap()).map(|(s, src)| json!({ "storey": s.storey, "base": src["base"], "lines": s.lines.iter().map(line_json).collect::<Vec<_>>(), "thick": s.thick })).collect();
        close(&ok(J::Array(got)), &e["out"], "join");
    }
    for e in c["meet"].as_array().unwrap() {
        assert_eq!(ws::steps_meet(opt(&e["a"]), opt(&e["b"])), e["out"].as_bool().unwrap());
    }
}

fn texts(d: &J) -> HashMap<String, String> {
    d["texts"].as_object().unwrap().iter().map(|(k, v)| (k.clone(), v.as_str().unwrap().to_string())).collect()
}

#[test]
fn the_file() {
    let d = load("wall_stack_oracle.json");
    let t = texts(&d);
    for op in d["reads"].as_array().unwrap() {
        let text = t[op["text"].as_str().unwrap()].clone();
        read_op(text, op, |w: &mut W<'_>| Ok(types_json(&ws::read_stack_types(w)?)));
    }
    let mut threw = 0;
    for op in d["ops"].as_array().unwrap() {
        let name = op["name"].as_str().unwrap().to_string();
        threw += usize::from(op["threw"].is_string());
        let text = t[op["text"].as_str().unwrap()].clone();
        let types = |v: &J| -> Vec<ws::StackType> { v.as_array().unwrap().iter().filter_map(ws::clean_stack_type).collect() };
        run_op(text, op, |w: &mut W<'_>| {
            let kind = name.split(['-']).next().unwrap_or("");
            match kind {
                "writeStackTypes" => {
                    // the JavaScript writes the types it is given: so must the port (they are all sound here)
                    let given = types(&op["types"]);
                    assert_eq!(given.len(), op["types"].as_array().unwrap().len());
                    ws::write_stack_types(w, &given)?;
                    Ok(J::Null)
                }
                "addStackTypes" => {
                    let raw: Vec<J> = op["raw"].as_array().unwrap().clone();
                    let map: HashMap<String, String> = op["map"]
                        .as_object()
                        .map(|m| m.iter().map(|(k, v)| (k.clone(), v.as_str().unwrap().to_string())).collect())
                        .unwrap_or_default();
                    ws::add_stack_types(w, &raw, &map)?;
                    Ok(J::Null)
                }
                "writeMark" => {
                    let id = w.by_guid(op["guid"].as_str().unwrap())?.unwrap();
                    ws::write_mark(w, id, &StackMark { id: "X".into(), ty: "T1".into(), k: 1.0, n: 2.0 })?;
                    if name.ends_with("twice") {
                        ws::write_mark(w, id, &StackMark { id: "Y".into(), ty: "T2".into(), k: 0.0, n: 3.0 })?;
                    }
                    Ok(J::Null)
                }
                "markStacksIn" => {
                    ws::mark_stacks_in(w, &strs(&op["guids"]), op["typeId"].as_str().unwrap())?;
                    Ok(J::Null)
                }
                "saveStackTypeIn" => {
                    ws::save_stack_type_in(w, &op["input"])?;
                    Ok(J::Null)
                }
                "deleteStackTypeIn" => {
                    ws::delete_stack_type_in(w, op["id"].as_str().unwrap())?;
                    Ok(J::Null)
                }
                "unstackIn" => {
                    let (storeys, ids) = ws::unstack_in(w, &strs(&op["guids"]))?;
                    Ok(json!({ "storeys": storeys, "ids": ids }))
                }
                "retypeStackIn" => Ok(json!({ "ids": ws::retype_stack_in(w, &strs(&op["guids"]), op["typeId"].as_str().unwrap())? })),
                other => panic!("{other}"),
            }
        });
    }
    assert!(threw >= 10);
    let _ = open;
    for op in d["wholes"].as_array().unwrap() {
        let text = t[op["text"].as_str().unwrap()].clone();
        let guids = strs(&op["guids"]);
        read_op(text, op, |w: &mut W<'_>| {
            let walls = read_model_walls(w, None)?;
            Ok(json!(ws::whole_stack_guids(&walls, &guids)))
        });
    }
}
