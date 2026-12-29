//! landscape/plant-labels.js (0.17.0) against the module run under Node. Expected values are the JavaScript's own:
//!   node pl_oracle.mjs > tests/data/plant_labels_oracle.json
//! (styles, label lines, label boxes, and placement scenes: crowded, fixed boxes, past `max`, same-place requests).

mod oracle_util;
use cc_civil::plant_labels::{self as pl, Box4, LabelFields, Request};
use oracle_util::assert_same;
use serde_json::{Value, json};

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/plant_labels_oracle.json")).expect("oracle")
}
fn s(v: &Value) -> String {
    match v {
        Value::String(x) => x.clone(),
        Value::Null => String::new(),
        o => o.to_string(),
    }
}

#[test]
fn styles_and_lines() {
    let o = oracle();
    let k = json!({ "labelStyle": "keycount" });
    let b = json!({ "labelStyle": "botanical" });
    let z = json!({ "labelStyle": "zz" });
    let kl = json!({ "labelStyle": "keyleader" });
    let x = json!({ "labelStyle": "x" });
    let got = vec![
        pl::style_of(Some(&k), Some(&b)),
        pl::style_of(Some(&json!({})), Some(&b)),
        pl::style_of(Some(&z), Some(&kl)),
        pl::style_of(None, None),
        pl::style_of(None, Some(&x)),
    ];
    assert_same(&o["styleOf"], &json!(got), "styleOf");
    let mut lines = Vec::new();
    for st in ["text", "keycount", "botanical", "keyleader", "zz"] {
        for v in o["in"]["vs"].as_array().cloned().unwrap_or_default() {
            let f = LabelFields {
                key: s(&v["key"]),
                name: s(&v["name"]),
                botanical: s(&v["botanical"]),
                qty: s(&v["qty"]),
                text: s(&v["text"]),
            };
            lines.push(json!(pl::style_lines(st, &f)));
        }
    }
    assert_same(&o["lines"], &json!(lines), "lines");
}

fn bx(b: Box4) -> Value {
    json!({ "x0": b.x0, "y0": b.y0, "x1": b.x1, "y1": b.y1 })
}

#[test]
fn boxes() {
    let o = oracle();
    let l = |a: &[&str]| a.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    let got = vec![
        bx(pl::label_box(&l(&["ab", "abcdef"]), 2.0, 1.0, 1.0, "left")),
        bx(pl::label_box(&l(&["ab"]), 2.0, 1.0, 1.0, "right")),
        bx(pl::label_box(&[], 1.0, 0.0, 0.0, "left")),
        bx(pl::label_box(&l(&["é😀"]), 1.5, 3.0, 4.0, "left")),
    ];
    assert_same(&o["box"], &json!(got), "box");
}

#[test]
fn placement() {
    let o = oracle();
    for (i, sc) in o["scenes"].as_array().cloned().unwrap_or_default().iter().enumerate() {
        let inp = &sc["in"];
        let reqs: Vec<Request> = inp["reqs"]
            .as_array()
            .cloned()
            .unwrap_or_default()
            .iter()
            .map(|r| Request {
                id: r["id"].as_u64().unwrap_or(0) as usize,
                ax: r["ax"].as_f64().unwrap_or(0.0),
                ay: r["ay"].as_f64().unwrap_or(0.0),
                r: r["r"].as_f64().unwrap_or(0.0),
                lines: r["lines"].as_array().cloned().unwrap_or_default().iter().map(s).collect(),
                leader: r["leader"].as_bool().unwrap_or(false),
            })
            .collect();
        let fixed: Vec<Box4> = inp["fixed"]
            .as_array()
            .cloned()
            .unwrap_or_default()
            .iter()
            .map(|b| Box4 {
                x0: b["x0"].as_f64().unwrap_or(0.0),
                y0: b["y0"].as_f64().unwrap_or(0.0),
                x1: b["x1"].as_f64().unwrap_or(0.0),
                y1: b["y1"].as_f64().unwrap_or(0.0),
            })
            .collect();
        let placed = pl::place_labels(&reqs, inp["h"].as_f64().unwrap_or(1.0), &fixed, inp["max"].as_u64().unwrap_or(500) as usize);
        let got: Vec<Value> = placed
            .iter()
            .map(|p| {
                let leader = p.leader.map_or(Value::Null, |(a, b)| json!({ "from": { "x": a.0, "y": a.1 }, "to": { "x": b.0, "y": b.1 } }));
                json!({ "id": p.id, "lines": p.lines, "x": p.x, "y": p.y, "align": p.align, "leader": leader, "box": bx(p.bx) })
            })
            .collect();
        assert_same(&sc["out"], &json!(got), &format!("scene {i}"));
    }
}
