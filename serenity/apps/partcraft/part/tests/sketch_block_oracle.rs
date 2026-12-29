//! sketch-block.js (0.17.0) against the JS: `tests/sketch_block_oracle.mjs` ran every function under node on good and hostile
//! inputs: `node tests/sketch_block_oracle.mjs <partcraft-0.17.0>/app > tests/data/sketch_block_oracle.json`.

mod common;

use cc_part::sketch_block as b;
use common::close;
use serde_json::{Value, json};

const DATA: &str = include_str!("data/sketch_block_oracle.json");

fn remove(s: &mut Value, ids: &[String]) {
    let has = |v: &Value| ids.iter().any(|i| v.as_str() == Some(i.as_str()));
    let keep = |list: Option<&Value>, f: &dyn Fn(&Value) -> bool| -> Vec<Value> {
        list.and_then(Value::as_array).map(|a| a.iter().filter(|x| f(x)).cloned().collect()).unwrap_or_default()
    };
    let ents = keep(s.get("entities"), &|e| !has(&e["id"]));
    s["entities"] = Value::Array(ents);
    if s.get("texts").is_some_and(|t| !t.is_null()) {
        let t = keep(s.get("texts"), &|r| !has(&r["id"]));
        s["texts"] = Value::Array(t);
    }
    let c = keep(s.get("constraints"), &|c| !c["refs"].as_array().is_some_and(|r| r.iter().any(has)));
    s["constraints"] = Value::Array(c);
}
fn made(m: b::Made) -> Value {
    match m {
        b::Made::Error(e) => json!({"error": e}),
        b::Made::Block { block, instance, dropped_outer } => {
            if block.is_null() {
                json!({"instance": instance})
            } else {
                json!({"block": block, "instance": instance, "droppedOuter": dropped_outer})
            }
        }
    }
}
fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}

fn run(c: &Value) -> Value {
    let a = &c["args"];
    match c["op"].as_str().unwrap_or("") {
        "inst" if c["name"].as_str().is_some_and(|n| n.starts_with("instance entities")) => {
            let inst = &a["blocks"][0];
            json!({
                "ents": b::instance_entities(a, inst), "derived": b::derived(a).len(),
                "byId": b::derived_by_id(a, &json!("k1:l")), "none": b::derived_by_id(a, &json!("zz")),
                "copy": [b::is_copy_id(&json!("k1:l")), b::is_copy_id(&json!("k1")), b::is_copy_id(&json!(5))],
                "inst": b::inst_of_id(a, &json!("k1:a")), "noinst": b::inst_of_id(a, &json!("k2:a")),
                "has": b::has_blocks(a), "def": b::def_of(a, "B1"), "nodef": b::def_of(a, "B9")
            })
        }
        "inst" => match c["name"].as_str().unwrap_or("") {
            "splines and texts" => {
                json!({"ents": b::instance_entities(a, &a["blocks"][0]), "texts": b::instance_texts(a, &a["blocks"][0]), "wd": b::with_derived(a)})
            }
            "no texts" => {
                let mut x = a.clone();
                x["blockDefs"] = json!([{"id": "B1", "name": "Slot", "base": [0, 0], "entities": []}]);
                let mut i = a["blocks"][0].clone();
                i["block"] = json!("B1");
                json!(b::instance_texts(&x, &i))
            }
            "withDerived without blocks" => json!({"wd": b::with_derived(a), "same": true, "derived": b::derived(a)}),
            _ => json!(b::instance_entities(a, &a["blocks"][0])),
        },
        "counts" => b::counts(&list(a).into_iter().filter(|x| !x.is_null()).collect::<Vec<_>>()),
        "free" => {
            let l = list(a);
            json!([b::free_id(&l), b::free_name(&l, "Slot"), b::free_name(&l, "Other"), b::free_id(&[]), b::free_name(&[], "X")])
        }
        "make" => {
            let mut s = a["s"].clone();
            let mut blocks = list(&a["blocks"]);
            let ids: Vec<String> = list(&a["ids"]).iter().map(|x| x.as_str().unwrap_or("").to_string()).collect();
            let r = made(b::make_block(&mut s, &mut blocks, &ids, &a["name"], a.get("base").filter(|x| !x.is_null()), &remove));
            if c["name"].as_str().is_some_and(|n| n == "too many" || n == "origin-like") {
                r
            } else {
                json!({"r": r, "s": s, "blocks": blocks})
            }
        }
        "insert" => {
            let mut s = a["s"].clone();
            let blocks = list(&a["blocks"]);
            if c["name"] == "insert" {
                let r = made(b::insert_block(
                    &mut s,
                    &blocks,
                    "B1",
                    &list(&a["at"]),
                    a["angle"].as_f64().unwrap_or(0.0),
                    a["scale"].as_f64().unwrap_or(1.0),
                ));
                json!({"r": r, "s": s})
            } else {
                let at0 = [json!(0), json!(0)];
                let bad_at = [json!(0), json!("x")];
                let mut out = vec![
                    made(b::insert_block(&mut s, &blocks, "B9", &at0, 0.0, 1.0)),
                    made(b::insert_block(&mut s, &blocks, "B1", &at0, 0.0, 0.0)),
                    made(b::insert_block(&mut s, &blocks, "B1", &bad_at, 0.0, 1.0)),
                    made(b::insert_block(&mut s, &blocks, "B1", &at0, 1e10, 1.0)),
                    made(b::insert_block(&mut s, &blocks, "B1", &at0, 0.0, -1.0)),
                ];
                out.push(s["seq"].clone());
                Value::Array(out)
            }
        }
        "sync" => {
            let mut s = a["s"].clone();
            let blocks = list(&a["blocks"]);
            b::sync_defs(&mut s, &blocks);
            let first = s.clone();
            s["blocks"] = json!([]);
            b::sync_defs(&mut s, &blocks);
            json!([first, s])
        }
        "explode" => {
            let mut x = a.clone();
            let id = if c["name"] == "explode missing" {
                "zz"
            } else if c["name"].as_str().is_some_and(|n| n.contains("splines")) {
                "k2"
            } else {
                "k1"
            };
            let r = match b::explode(&mut x, id) {
                Ok(n) => json!({"entities": n}),
                Err(e) => json!({"error": e}),
            };
            if id == "zz" { json!([r, x]) } else { json!({"r": r, "x": x}) }
        }
        "remove" => {
            let mut x = a.clone();
            let r1 = b::remove_instance(&mut x, "k1");
            let r2 = b::remove_instance(&mut x, "k1");
            json!([r1, r2, x])
        }
        "lost" => {
            let mut x = a.clone();
            if let Some(v) = x["constraints"].as_array_mut() {
                v.push(json!({"id": "c2", "type": "distance", "refs": ["k1:zz", "p7"], "value": 1}));
            }
            let r = b::drop_lost(&mut x);
            let again = b::drop_lost(&mut x);
            json!({"r": r, "x": x, "again": again})
        }
        "write" => {
            let mut sketches = list(&a["sketches"]);
            let mut blocks = list(&a["blocks"]);
            if sketches.is_empty() {
                return match b::write_back(&mut blocks, "B9", &json!({}), &mut sketches) {
                    Ok(_) => Value::Null,
                    Err(e) => json!({"error": e}),
                };
            }
            let edited = json!({"seq": 12, "entities": [{"id": "a", "type": "point", "x": 0, "y": 0}, {"id": "b", "type": "point", "x": 6, "y": 0}, {"id": "l", "type": "line", "p1": "a", "p2": "b"}, {"id": "x", "type": "ellipse"}], "constraints": [], "texts": []});
            if let Some(v) = sketches[0]["constraints"].as_array_mut() {
                v.push(json!({"id": "c9", "type": "distance", "refs": ["k1:c", "p7"], "value": 2}));
            }
            match b::write_back(&mut blocks, "B1", &edited, &mut sketches) {
                Ok((lost, dropped)) => {
                    json!({"r": {"lost": lost, "dropped": dropped.iter().map(|(at, c)| json!({"at": at, "c": c})).collect::<Vec<_>>()}, "x": {"sketches": sketches, "blocks": blocks}})
                }
                Err(e) => json!({"error": e}),
            }
        }
        "defsk" => json!([b::definition_sketch(a), b::definition_sketch(&a_t()), b::definition_sketch(&json!({"entities": []}))]),
        "read" => match b::read_blocks(if a.is_null() { None } else { Some(a) }) {
            Ok(v) => Value::Array(v),
            Err(e) => json!({"__err": e}),
        },
        "insts" => {
            let mut s = json!({"seq": 3, "entities": [{"id": "p1", "type": "point", "x": 1, "y": 1}], "constraints": []});
            let blocks = vec![
                json!({"id": "B1", "name": "n", "base": [0, 0], "seq": 1, "entities": [{"id": "a", "type": "point", "x": 0, "y": 0}], "constraints": []}),
            ];
            let e = b::read_instances(&mut s, Some(a), &blocks).err();
            json!({"e": e, "s": s})
        }
        "uses" => {
            let def1 = json!({"id": "B1", "entities": [{"type": "line"}]});
            let def_t = a_t();
            let inst_sk = json!({"blocks": [{"id": "k1"}], "constraints": [{"refs": ["k1:a", "p7"]}]});
            json!([
                b::uses_block_parts(&json!({"sketchBlocks": [def_t], "features": []})),
                b::uses_block_parts(&json!({"sketchBlocks": [def1], "features": []})),
                b::uses_block_parts(&json!({"sketchBlocks": [], "features": [{"type": "sketch", "sketch": inst_sk}]})),
                b::uses_block_parts(
                    &json!({"features": [{"type": "sketch", "sketch": {"blocks": [{"id": "k"}], "constraints": [{"refs": ["a"]}]}}, {"type": "extrude"}]})
                ),
                b::uses_block_parts(&json!({"features": []}))
            ])
        }
        "file" => {
            let g = json!({"id": "B1", "name": "n", "base": [0, 0], "seq": 1, "entities": [{"id": "a", "type": "point", "x": 0, "y": 0}], "constraints": []});
            let f = b::block_to_file(&g);
            let mut out = vec![f.clone(), b::block_from_file(&f).unwrap_or(Value::Null)];
            let bads = [
                json!({}),
                json!({}),
                json!({"format": "x"}),
                json!({"format": b::FILE_FORMAT, "version": 2, "block": g}),
                json!({"format": b::FILE_FORMAT, "version": 1.5, "block": g}),
                json!({"format": b::FILE_FORMAT, "version": 1}),
                json!({"format": b::FILE_FORMAT, "version": 1, "block": {"id": "!"}}),
            ];
            for x in &bads {
                out.push(match b::block_from_file(x) {
                    Ok(v) => v,
                    Err(e) => json!({"err": e}),
                });
            }
            Value::Array(out)
        }
        "const" => json!([b::FILE_FORMAT, b::FILE_VERSION, b::MAX_BLOCKS, b::MAX_ENTITIES, b::BLOCK_TYPES, b::PART_VERSION]),
        "profile" => {
            let p = cc_part::sketch::profile(a, 48.0);
            let bd = cc_part::sketch::bounds(a);
            match p {
                Ok(pr) => {
                    json!({"loops": pr.loops.iter().map(|l| l.iter().map(|q| json!([q[0], q[1]])).collect::<Vec<_>>()).collect::<Vec<_>>(), "bounds": bd.map(|q| json!({"x0": q[0], "y0": q[1], "x1": q[2], "y1": q[3]}))})
                }
                Err(e) => json!({"error": e.error, "bounds": bd.map(|q| json!({"x0": q[0], "y0": q[1], "x1": q[2], "y1": q[3]}))}),
            }
        }
        other => json!(format!("unknown op {other}")),
    }
}
fn a_t() -> Value {
    json!({"id": "B2", "name": "Words", "base": [1, 1], "seq": 4, "entities": [{"id": "a", "type": "point", "x": 1, "y": 1}, {"id": "b", "type": "point", "x": 4, "y": 2}, {"id": "c", "type": "point", "x": 7, "y": 1}, {"id": "s", "type": "spline", "pts": ["a", "b", "c"], "a0": 0.5, "a1": -2}, {"id": "q", "type": "line", "p1": "a", "p2": "c", "construction": true}], "constraints": [], "texts": [{"id": "t1", "x": 2, "y": 3, "angle": 10, "size": 4, "loops": [[1, 2, 3, 4]], "strokes": [[0, 1, 2, 3]], "stencil": {"width": 2, "height": 5}, "path": {"a": 1}, "glyphs": [], "placed": []}, {"id": "t2", "x": 0, "y": 0, "size": 1}]})
}

#[test]
fn sketch_block_matches_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let cases = root["cases"].as_array().expect("cases");
    let mut bad = Vec::new();
    for (i, c) in cases.iter().enumerate() {
        let got = run(c);
        let name = format!("#{i} {} {}", c["op"], c["name"]);
        if let Some(e) = c["out"].get("err") {
            // the JS threw its message: the Rust answers the same message
            if let Some(g) = got.get("__err") {
                close(e, g, &name, &mut bad);
            } else {
                bad.push(format!("{name}: JS threw {e}, Rust answered {got}"));
            }
            continue;
        }
        let want = c["out"]["ok"].clone();
        close(&want, &got, &name, &mut bad);
    }
    assert!(cases.len() > 70, "{} cases", cases.len());
    assert!(bad.is_empty(), "{} differences, first: {:#?}", bad.len(), &bad[..bad.len().min(12)]);
}
