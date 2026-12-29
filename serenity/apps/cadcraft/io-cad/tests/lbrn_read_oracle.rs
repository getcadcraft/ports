//! lbrn_read.rs (lbrn-read.js, CadCraft 0.17.0) against the JavaScript. `tests/data/lbrn_read_oracle.json` was made by:
//! `node lbrn_read_oracle.mjs <0.17.0 app dir> > data/lbrn_read_oracle.json` (inputs and expected results both come from it).
use cc_io_cad::lbrn_read::*;
use serde_json::{Value, json};

fn same(a: &Value, b: &Value, path: &str) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap_or(f64::NAN), y.as_f64().unwrap_or(f64::NAN));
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
        _ => assert_eq!(a, b, "{path}"),
    }
}

fn vert_json(v: &Option<Vec<Vert>>) -> Value {
    match v {
        None => Value::Null,
        Some(l) => Value::Array(
            l.iter()
                .map(|p| {
                    let mut o = json!({"x": p.x, "y": p.y});
                    if let Some(c) = p.c0 {
                        o["c0"] = json!({"x": c.0, "y": c.1});
                    }
                    if let Some(c) = p.c1 {
                        o["c1"] = json!({"x": c.0, "y": c.1});
                    }
                    o
                })
                .collect(),
        ),
    }
}

#[test]
fn lbrn_read_against_javascript() {
    let all: Value = serde_json::from_str(include_str!("data/lbrn_read_oracle.json")).unwrap();
    for c in all["cases"].as_array().unwrap() {
        let name = c["name"].as_str().unwrap();
        let text = c["text"].as_str().unwrap();
        let missing: Vec<String> = c["missing"].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_string()).collect();
        let has_font = |f: &str| if missing.iter().any(|m| m == f) { Some(false) } else { None };
        let got = read_lbrn(text, &has_font, &|n| format!("Group {n}"));
        match (got, c.get("err")) {
            (Err(e), Some(w)) => assert_eq!(e.code(), w.as_str().unwrap(), "{name}"),
            (Ok(x), None) => {
                let layers: Vec<Value> = x
                    .layers
                    .iter()
                    .map(|l| json!({"index": l.index, "name": l.name, "color": l.color, "op": l.op, "priority": l.priority}))
                    .collect();
                let pics: Vec<Value> = x
                    .pictures
                    .iter()
                    .map(|p| json!({"key": p.key, "name": p.name, "mime": p.mime, "w": p.w, "h": p.h, "len": p.bytes.len()}))
                    .collect();
                let skipped: Vec<Value> = x
                    .skipped
                    .iter()
                    .map(|s| {
                        let mut o = json!({"what": s.what, "n": s.n});
                        if let Some(n) = &s.name {
                            o["name"] = json!(n);
                        }
                        o
                    })
                    .collect();
                let g = json!({
                    "formatVersion": x.format_version, "layers": layers, "job": x.job, "entities": x.entities, "blocks": x.blocks,
                    "pictures": pics, "shapes": x.shapes, "used": x.used, "counts": x.counts, "skipped": skipped,
                });
                same(&g, &c["ok"], name);
            }
            (g, w) => panic!("{name}: got {:?} want {:?}", g.map(|_| "ok"), w),
        }
    }
    for c in all["vert"].as_array().unwrap() {
        let g = vert_json(&parse_vert_list(c["s"].as_str().unwrap()));
        same(&g, &c["r"], &format!("vert {}", c["s"]));
    }
    for c in all["prim"].as_array().unwrap() {
        let g = match parse_prim_list(c["s"].as_str().unwrap(), c["n"].as_u64().unwrap() as usize) {
            None => Value::Null,
            Some(l) => Value::Array(l.iter().map(|p| json!({"t": p.t.to_string(), "p0": p.p0, "p1": p.p1})).collect()),
        };
        same(&g, &c["r"], &format!("prim {}", c["s"]));
    }
}
