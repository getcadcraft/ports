//! brep-file/write.js and brep-file/from-topo.js (0.17.0) against the Node oracle: `tests/data/brep_write_oracle.json` was
//! made by
//!   node tests/brep_write_oracle.mjs <partcraft-0.17.0/app dir> tests/data/brep_write_oracle.json
//! from the modules as shipped. Every model is written here and the text compared token by token (numbers at 1e-9
//! relative, everything else exactly), with the counts and the notes. Models the JS fails on with a TypeError must be
//! refused here too.

use cc_part::brep_write::*;
use serde_json::{Value, json};

const DATA: &str = include_str!("data/brep_write_oracle.json");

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

fn text_close(a: &str, b: &str, path: &str, bad: &mut Vec<String>) {
    let (la, lb): (Vec<&str>, Vec<&str>) = (a.split('\n').collect(), b.split('\n').collect());
    if la.len() != lb.len() {
        bad.push(format!("{path}: {} lines != {}", la.len(), lb.len()));
        return;
    }
    for (i, (x, y)) in la.iter().zip(&lb).enumerate() {
        let (tx, ty): (Vec<&str>, Vec<&str>) = (x.split(' ').collect(), y.split(' ').collect());
        if tx.len() != ty.len() {
            bad.push(format!("{path} line {i}: `{x}` != `{y}`"));
            continue;
        }
        for (p, q) in tx.iter().zip(&ty) {
            if p == q {
                continue;
            }
            match (p.parse::<f64>(), q.parse::<f64>()) {
                (Ok(u), Ok(v)) if (u - v).abs() <= 1e-9 * 1.0_f64.max(u.abs()).max(v.abs()) => {}
                _ => bad.push(format!("{path} line {i}: `{p}` != `{q}` in `{x}`")),
            }
        }
    }
}

fn f(v: &Value) -> f64 {
    match v {
        Value::Number(n) => n.as_f64().unwrap_or(f64::NAN),
        Value::Object(o) => match o.get("nonfinite").and_then(Value::as_str) {
            Some("Infinity") => f64::INFINITY,
            Some("-Infinity") => f64::NEG_INFINITY,
            _ => f64::NAN,
        },
        _ => f64::NAN,
    }
}
fn opt(v: &Value) -> Option<f64> {
    if v.is_null() { None } else { Some(f(v)) }
}
fn v3(v: &Value) -> [f64; 3] {
    [f(&v[0]), f(&v[1]), f(&v[2])]
}
fn opt3(v: &Value) -> Option<[f64; 3]> {
    if v.is_null() { None } else { Some(v3(v)) }
}
fn arr(v: &Value) -> Vec<f64> {
    v.as_array().map(|a| a.iter().map(f).collect()).unwrap_or_default()
}

fn model_of(m: &Value) -> Model {
    Model {
        vertices: m["vertices"].as_array().map(|a| a.iter().map(v3).collect()).unwrap_or_default(),
        edges: m["edges"]
            .as_array()
            .map(|a| {
                a.iter()
                    .map(|p| {
                        let id = f(&p[0]) as i64;
                        let e = &p[1];
                        if e.is_null() {
                            return (id, None);
                        }
                        (
                            id,
                            Some(EdgeIn {
                                kind: e["kind"].as_str().unwrap_or("").to_string(),
                                v0: f(&e["v0"]) as usize,
                                v1: f(&e["v1"]) as usize,
                                p: opt3(&e["p"]).unwrap_or([0.0; 3]),
                                d: opt3(&e["d"]).unwrap_or([0.0; 3]),
                                len: opt(&e["len"]),
                                c: opt3(&e["c"]).unwrap_or([0.0; 3]),
                                x: opt3(&e["x"]).unwrap_or([0.0; 3]),
                                y: opt3(&e["y"]).unwrap_or([0.0; 3]),
                                a: f(&e["a"]),
                                b: f(&e["b"]),
                                deg: f(&e["deg"]) as usize,
                                cvs: e["cvs"].as_array().map(|a| a.iter().map(v3).collect()).unwrap_or_default(),
                                knots: arr(&e["knots"]),
                                w: if e["w"].is_null() { None } else { Some(arr(&e["w"])) },
                                t0: opt(&e["t0"]),
                                t1: opt(&e["t1"]),
                                dev: if e["dev"].is_null() { 0.0 } else { f(&e["dev"]) },
                            }),
                        )
                    })
                    .collect()
            })
            .unwrap_or_default(),
        faces: m["faces"]
            .as_array()
            .map(|a| {
                a.iter()
                    .map(|fc| FaceIn {
                        surf: SurfIn {
                            ty: fc["surf"]["type"].as_str().unwrap_or("").to_string(),
                            o: opt3(&fc["surf"]["o"]),
                            n: opt3(&fc["surf"]["n"]),
                            d: opt3(&fc["surf"]["d"]),
                            r: f(&fc["surf"]["r"]),
                            big_r: f(&fc["surf"]["R"]),
                            k: f(&fc["surf"]["k"]),
                            h0: f(&fc["surf"]["h0"]),
                        },
                        same: fc["same"] == true,
                        loops: fc["loops"]
                            .as_array()
                            .map(|ls| {
                                ls.iter()
                                    .map(|l| {
                                        l.as_array()
                                            .map(|its| its.iter().map(|it| (f(&it[0]) as i64, it[1] == true)).collect())
                                            .unwrap_or_default()
                                    })
                                    .collect()
                            })
                            .unwrap_or_default(),
                    })
                    .collect()
            })
            .unwrap_or_default(),
        solids: m["solids"]
            .as_array()
            .map(|a| {
                a.iter()
                    .map(|s| SolidIn {
                        faces: s["faces"].as_array().map(|x| x.iter().map(|i| f(i) as usize).collect()).unwrap_or_default(),
                        voids: s["voids"]
                            .as_array()
                            .map(|vs| {
                                vs.iter()
                                    .map(|v| v.as_array().map(|x| x.iter().map(|i| f(i) as usize).collect()).unwrap_or_default())
                                    .collect()
                            })
                            .unwrap_or_default(),
                    })
                    .collect()
            })
            .unwrap_or_default(),
    }
}

fn model_json(m: &Model) -> Value {
    let edges: Vec<Value> = m
        .edges
        .iter()
        .map(|(id, e)| {
            let e = e.as_ref().expect("edge");
            let body = if e.kind == "line" {
                json!({ "kind": "line", "v0": e.v0, "v1": e.v1, "p": e.p, "d": e.d, "len": e.len, "dev": 0 })
            } else {
                json!({ "kind": e.kind, "v0": e.v0, "v1": e.v1, "c": e.c, "x": e.x, "y": e.y, "a": e.a, "b": e.b, "t0": e.t0, "t1": e.t1, "dev": 0 })
            };
            json!([id, body])
        })
        .collect();
    let faces: Vec<Value> = m
        .faces
        .iter()
        .map(|fc| {
            let s = &fc.surf;
            let surf = match s.ty.as_str() {
                "plane" => json!({ "type": "plane", "o": s.o, "n": s.n }),
                "cylinder" => json!({ "type": "cylinder", "o": s.o, "d": s.d, "r": s.r }),
                "sphere" => json!({ "type": "sphere", "o": s.o, "r": s.r }),
                "torus" => json!({ "type": "torus", "o": s.o, "d": s.d, "R": s.big_r, "r": s.r }),
                _ => json!({ "type": "cone", "o": s.o, "d": s.d, "k": s.k, "h0": s.h0 }),
            };
            json!({ "surf": surf, "same": fc.same, "loops": fc.loops.iter().map(|l| l.iter().map(|(e, fw)| json!([e, fw])).collect::<Vec<_>>()).collect::<Vec<_>>() })
        })
        .collect();
    json!({ "vertices": m.vertices, "edges": edges, "faces": faces, "solids": m.solids.iter().map(|s| json!({ "faces": s.faces, "voids": s.voids })).collect::<Vec<_>>() })
}

fn outcome(r: Result<Written, BrepWriteError>) -> Value {
    match r {
        Ok(w) => json!({ "ok": { "text": w.text, "counts": w.counts.to_json(), "notes": w.notes_json() } }),
        Err(e) => json!({ "error": e.code, "detail": e.detail }),
    }
}

fn compare(expected: &Value, got: &Value, name: &str, bad: &mut Vec<String>) {
    if let Some(e) = expected.get("error") {
        let known = ["no_solid", "edge_kind", "number", "fit"].contains(&e.as_str().unwrap_or(""));
        match got.get("error") {
            None => bad.push(format!("{name}: JS refuses with {e}, Rust writes")),
            Some(g) if known && g != e => bad.push(format!("{name}: error {e} != {g}")),
            _ => {}
        }
        if known && expected.get("detail") != got.get("detail") {
            bad.push(format!("{name}: detail {} != {}", expected["detail"], got["detail"]));
        }
        return;
    }
    let (Some(ex), Some(go)) = (expected.get("ok"), got.get("ok")) else {
        bad.push(format!("{name}: Rust refuses ({}), JS writes", got["error"]));
        return;
    };
    text_close(ex["text"].as_str().unwrap_or(""), go["text"].as_str().unwrap_or(""), &format!("{name} text"), bad);
    close(&ex["counts"], &go["counts"], &format!("{name} counts"), bad);
    close(&ex["notes"], &go["notes"], &format!("{name} notes"), bad);
}

#[test]
fn brep_write_matches_the_js() {
    let d: Value = serde_json::from_str(DATA).expect("oracle json");
    let cases = d["cases"].as_array().expect("cases");
    let mut bad: Vec<String> = Vec::new();
    for c in cases {
        let name = c["name"].as_str().unwrap_or("?");
        if c["kind"] == "write" {
            compare(&c["out"], &outcome(write_brep(&model_of(&c["input"]))), name, &mut bad);
        } else {
            let made = model_from_topo(&c["topo"]);
            match (&c["out"].get("ok"), &made) {
                (Some(exp), Ok(m)) => {
                    close(exp, &model_json(m), &format!("{name} model"), &mut bad);
                    compare(&c["written"], &outcome(write_brep(m)), &format!("{name} written"), &mut bad);
                }
                (Some(_), Err(e)) => bad.push(format!("{name}: Rust refuses ({} {})", e.code, e.detail)),
                (None, Ok(_)) => bad.push(format!("{name}: JS refuses with {}, Rust makes a model", c["out"]["error"])),
                (None, Err(_)) => {}
            }
        }
    }
    assert!(bad.is_empty(), "{} differences:\n{}", bad.len(), bad.iter().take(30).cloned().collect::<Vec<_>>().join("\n"));
}
