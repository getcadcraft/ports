//! draft_small.rs (draft-small.js; CadCraft 0.17.0) against the JavaScript. `tests/data/draft_small_oracle.json` was made by
//! running the reference under node: `node draft_small_oracle.mjs > draft_small_oracle.json` (the script calls each exported
//! function on the inputs recorded in the file; the drawing for BLOCKREPLACE is built with doc.js; long lists are summarised).

use cc_cad::Block;
use cc_cad::doc::Doc;
use cc_cad::entity::{Entity, Obj, num, pt};
use cc_cad_geom::draft_small::*;
use cc_geom::P2;
use serde_json::{Value, json};

fn same(a: &Value, b: &Value, path: &str) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap(), y.as_f64().unwrap());
            assert!((x - y).abs() <= 1e-9 * (1.0 + x.abs().max(y.abs())), "{path}: {x} vs {y}");
        }
        (Value::Array(x), Value::Array(y)) => {
            assert_eq!(x.len(), y.len(), "{path}: length\n got  {a}\n want {b}");
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                same(p, q, &format!("{path}[{i}]"));
            }
        }
        (Value::Object(x), Value::Object(y)) => {
            let mut kx: Vec<&String> = x.keys().collect();
            let mut ky: Vec<&String> = y.keys().collect();
            kx.sort();
            ky.sort();
            assert_eq!(kx, ky, "{path}: keys\n got  {a}\n want {b}");
            for (k, p) in x {
                same(p, &y[k], &format!("{path}.{k}"));
            }
        }
        // the port writes NaN as "$NaN" (entity::num); the oracle's replacer wrote "NaN"
        (Value::String(x), Value::String(y))
            if (x == "$NaN" && y == "NaN") || (x == "$Inf" && y == "Infinity") || (x == "$-Inf" && y == "-Infinity") => {}
        (Value::Null, Value::String(y)) if y == "NaN" || y == "Infinity" || y == "-Infinity" => {}
        _ => assert_eq!(a, b, "{path}"),
    }
}

/// A number the oracle's replacer wrote ("NaN", "Infinity" as strings).
fn fl(v: &Value) -> f64 {
    match v {
        Value::String(s) if s == "NaN" => f64::NAN,
        Value::String(s) if s == "Infinity" => f64::INFINITY,
        Value::String(s) if s == "-Infinity" => f64::NEG_INFINITY,
        _ => v.as_f64().unwrap(),
    }
}
fn p2(v: &Value) -> P2 {
    P2::new(fl(&v["x"]), fl(&v["y"]))
}
fn ent(v: &Value) -> Entity {
    Entity::from_value(&fix(v))
}
/// The JSON the oracle wrote with its non-finite numbers as strings, turned back into numbers (the model keeps NaN as a number).
fn fix(v: &Value) -> Value {
    match v {
        Value::String(s) if s == "NaN" || s == "Infinity" || s == "-Infinity" => num(fl(v)),
        Value::Array(a) => Value::Array(a.iter().map(fix).collect()),
        Value::Object(o) => Value::Object(o.iter().map(|(k, x)| (k.clone(), fix(x))).collect()),
        _ => v.clone(),
    }
}
fn ents(v: &Value) -> Vec<Entity> {
    v.as_array().unwrap().iter().map(ent).collect()
}
fn block(v: &Value) -> Option<Block> {
    if v.is_null() { None } else { Some(Block::from_value(v)) }
}
fn evals(v: &[Entity]) -> Value {
    Value::Array(v.iter().map(Entity::to_value).collect())
}
fn marks(r: Result<Vec<Mark>, &str>) -> Value {
    match r {
        Ok(r) => {
            json!({"n": r.len(), "first": r.first().map(mark_json), "last": r.last().map(mark_json), "sx": r.iter().map(|p| p.x).sum::<f64>(), "sy": r.iter().map(|p| p.y).sum::<f64>(), "sa": r.iter().map(|p| p.ang).sum::<f64>()})
        }
        Err(e) => json!({"error": e}),
    }
}
fn mk_doc() -> Doc {
    let mut d = Doc::new();
    d.change("t", |d| {
        let b = |v: Value| Block::from_value(&v);
        d.define_block(&b(json!({"name":"A","base":{"x":0,"y":0},"entities":[{"type":"line","x1":0,"y1":0,"x2":1,"y2":1,"layer":"0"}],"attdefs":[{"tag":"T","def":"x"},{"tag":"U","def":"u"}]})))?;
        d.define_block(&b(json!({"name":"B","base":{"x":0,"y":0},"entities":[{"type":"circle","cx":0,"cy":0,"r":1,"layer":"0"}],"attdefs":[{"tag":"T","def":"bt"},{"tag":"N","def":""}]})))?;
        d.define_block(&b(json!({"name":"C","base":{"x":0,"y":0},"entities":[{"type":"insert","block":"A","x":0,"y":0,"sx":1,"sy":1,"rot":0,"layer":"0","attrs":{"T":"in-c","Z":"zz"}},{"type":"line","x1":0,"y1":0,"x2":2,"y2":2,"layer":"0"}]})))?;
        d.define_block(&b(json!({"name":"D","base":{"x":0,"y":0},"entities":[{"type":"insert","block":"B","x":0,"y":0,"layer":"0"}]})))?;
        d.define_block(&b(json!({"name":"X","base":{"x":0,"y":0},"entities":[],"xref":{"path":"x.dwg"}})))?;
        for e in [
            json!({"type":"insert","block":"A","x":1,"y":2,"sx":1,"sy":1,"rot":0,"layer":"0","attrs":{"T":"q","U":"uu","Q":"r"},"attloc":{"T":{"x":1,"y":1},"U":{"x":2,"y":2}}}),
            json!({"type":"insert","block":"A","x":5,"y":2,"sx":2,"sy":2,"rot":1,"layer":"0"}),
            json!({"type":"line","x1":0,"y1":0,"x2":1,"y2":1,"layer":"0"}),
        ] {
            d.add(Entity::from_value(&e))?;
        }
        Ok(())
    })
    .unwrap();
    d
}
fn sum_doc(d: &Doc) -> Value {
    json!({"model": d.every_entity().map(Entity::to_value).collect::<Vec<_>>(), "blocks": d.blocks.values().map(Block::to_value).collect::<Vec<_>>()})
}

#[test]
fn draft_small_against_javascript() {
    let cases: Vec<Value> = serde_json::from_str(include_str!("data/draft_small_oracle.json")).unwrap();
    assert!(cases.len() > 500);
    for (n, c) in cases.iter().enumerate() {
        let name = c["name"].as_str().unwrap();
        let want = &c["out"];
        let got: Value = match name {
            "walker" => match walker(&ent(&c["e"])) {
                None => Value::Null,
                Some(w) => {
                    let l = w.len;
                    json!({"len": l, "closed": w.closed, "exact": w.exact, "a0": mark_json(&w.at(0.0)), "a1": mark_json(&w.at(l / 3.0)), "a2": mark_json(&w.at(l / 2.0)), "a3": mark_json(&w.at(l)), "a4": mark_json(&w.at(-5.0)), "a5": mark_json(&w.at(l * 9.0)), "e0": w.end_len(false), "e1": w.end_len(true)})
                }
            },
            "dividePoints" => marks(divide_points(&ent(&c["e"]), fl(&c["n"]))),
            "measurePoints" => marks(measure_points(&ent(&c["e"]), fl(&c["d"]), c.get("pick").filter(|p| !p.is_null()).map(p2))),
            "endInfo" => end_info(&ent(&c["e"]), p2(&c["pick"])).map_or(Value::Null, |e| end_info_json(&e)),
            "markEntities" => {
                let pts: Vec<Mark> =
                    c["pts"].as_array().unwrap().iter().map(|p| Mark { x: fl(&p["x"]), y: fl(&p["y"]), ang: fl(&p["ang"]) }).collect();
                evals(&mark_entities(&pts, c["block"].as_str(), block(&c["blk"]).as_ref(), c["align"].as_bool().unwrap()))
            }
            "circlesOf" => {
                let es = ents(&c["es"]);
                let r: Vec<&Entity> = es.iter().collect();
                Value::Array(circles_of(&r, None).iter().map(|k| json!({"cx": k.cx, "cy": k.cy, "r": k.r})).collect())
            }
            "boundaryPolys" => {
                let es = ents(&c["es"]);
                let r: Vec<&Entity> = es.iter().collect();
                match boundary_polys(&r, p2(&c["at"]), None, None, c["islands"].as_bool().unwrap()) {
                    Ok((polys, loops)) => json!({"polys": polys, "loops": loops}),
                    Err(e) => json!({"error": e}),
                }
            }
            "loopToPoly" => {
                let flat: Vec<f64> = c["flat"].as_array().unwrap().iter().map(fl).collect();
                let circles: Vec<Circ> =
                    c["circles"].as_array().unwrap().iter().map(|k| Circ { cx: fl(&k["cx"]), cy: fl(&k["cy"]), r: fl(&k["r"]) }).collect();
                loop_to_poly(&flat, &circles, fl(&c["tol"])).unwrap_or(Value::Null)
            }
            "blendCurve" => match blend_curve(&ent(&c["a"]), p2(&c["pa"]), &ent(&c["b"]), p2(&c["pb"]), c["smooth"].as_bool().unwrap()) {
                Ok(s) => Value::Object(s),
                Err(e) => json!({"error": e}),
            },
            "chspaceEntities" => {
                let vp = &c["vp"];
                if vp.is_null() {
                    // JS answers [] for a null viewport
                    json!([])
                } else {
                    evals(&chspace_entities(&ents(&c["ents"]), &ent(vp), c["toModel"].as_bool().unwrap()))
                }
            }
            "chspaceScale" => num(chspace_scale(fl(&c["s"]), c["toModel"].as_bool().unwrap())),
            "minsertRefs" => {
                let s = &c["spec"];
                let g = |k: &str, d: f64| s.get(k).map_or(d, fl);
                let sx = g("sx", 1.0);
                let spec = Minsert {
                    block: s["block"].as_str().unwrap(),
                    x: g("x", 0.0),
                    y: g("y", 0.0),
                    sx,
                    sy: s.get("sy").map_or(sx, fl),
                    rot: g("rot", 0.0),
                    rows: g("rows", 1.0),
                    cols: g("cols", 1.0),
                    dr: g("dr", 0.0),
                    dc: g("dc", 0.0),
                };
                match minsert_refs(block(&c["blk"]).as_ref(), &spec) {
                    Ok(r) if r.len() > 40 => {
                        json!({"n": r.len(), "first": r.first().map(Entity::to_value), "last": r.last().map(Entity::to_value), "sx": r.iter().map(|e| e.to_value()["x"].as_f64().unwrap()).sum::<f64>(), "sy": r.iter().map(|e| e.to_value()["y"].as_f64().unwrap()).sum::<f64>()})
                    }
                    Ok(r) => evals(&r),
                    Err(e) => json!({"error": e}),
                }
            }
            "planBlockReplace" => match plan_block_replace(&mk_doc(), c["from"].as_str().unwrap(), c["to"].as_str().unwrap()) {
                Ok(p) => json!({"from": p.from, "to": p.to, "refs": p.refs, "inBlocks": p.in_blocks, "lost": p.lost}),
                Err(e) => json!({"error": e}),
            },
            "applyBlockReplace" => {
                let mut d = mk_doc();
                let (f, t) = (c["from"].as_str().unwrap().to_string(), c["to"].as_str().unwrap().to_string());
                let k = d.change("r", |d| Ok(apply_block_replace(d, &f, &t))).unwrap();
                json!({"n": k, "after": sum_doc(&d)})
            }
            "pasteBlockName" => {
                let mut d = Doc::new();
                d.change("t", |d| {
                    for nm in c["have"].as_array().unwrap() {
                        d.define_block(&Block::new(nm.as_str().unwrap(), P2::new(0.0, 0.0), Vec::new()))?;
                    }
                    Ok(())
                })
                .unwrap();
                Value::String(paste_block_name(&d))
            }
            "findBlock" => {
                let d = mk_doc();
                Value::Array(
                    want.as_array()
                        .unwrap()
                        .iter()
                        .map(|k| json!([k[0], block_key(&d, k[0].as_str().unwrap_or("")).map_or(Value::Null, Value::String)]))
                        .collect(),
                )
            }
            "replacedRef" => {
                let d = mk_doc();
                let to = d.blocks.get(&c["to"].as_str().unwrap().to_string()).unwrap();
                replaced_ref(&ent(&c["e"]), to).to_value()
            }
            other => panic!("unknown {other}"),
        };
        let _ = (pt(P2::new(0.0, 0.0)), Obj::new());
        same(&got, want, &format!("#{n} {name} {}", c.get("k").unwrap_or(&Value::Null)));
    }
}
