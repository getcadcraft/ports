//! brep-gtrsf.js (0.17.0), `affineShape` without OpenCascade, against the Node oracle: `tests/data/brep_gtrsf_oracle.json`
//! was made by
//!   node tests/brep_gtrsf_oracle.mjs <partcraft-0.17.0/app dir> tests/data/brep_gtrsf_oracle.json
//! from the module as shipped (OpenCascade's Write and Read stood in for by a pair that hand over the text). The mapped text
//! is compared token by token (numbers at 1e-9 relative), with the deviation bound and the count of approximated geometries.
//! Texts from the writer's oracle are taken by name from `brep_write_oracle.json`.

use cc_part::brep_gtrsf::*;
use serde_json::Value;

const DATA: &str = include_str!("data/brep_gtrsf_oracle.json");
const WRITTEN: &str = include_str!("data/brep_write_oracle.json");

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
                _ => bad.push(format!("{path} line {i}: `{p}` != `{q}`")),
            }
        }
    }
}

fn num_close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9 * 1.0_f64.max(a.abs()).max(b.abs())
}

fn f(v: &Value) -> f64 {
    match v {
        Value::Number(n) => n.as_f64().unwrap_or(f64::NAN),
        _ => f64::NAN,
    }
}
fn v3(v: &Value) -> [f64; 3] {
    [f(&v[0]), f(&v[1]), f(&v[2])]
}

#[test]
fn brep_gtrsf_matches_the_js() {
    let d: Value = serde_json::from_str(DATA).expect("oracle json");
    let written: Value = serde_json::from_str(WRITTEN).expect("written json");
    let cases = d["cases"].as_array().expect("cases");
    let mut bad: Vec<String> = Vec::new();
    for c in cases {
        let name = c["name"].as_str().unwrap_or("?");
        let text = match c["from"].as_str() {
            Some(from) => written["cases"]
                .as_array()
                .and_then(|a| a.iter().find(|w| w["name"] == from))
                .and_then(|w| w["out"]["ok"]["text"].as_str())
                .unwrap_or("")
                .to_string(),
            None => c["text"].as_str().unwrap_or("").to_string(),
        };
        let mp = &d["maps"][c["map"].as_str().unwrap_or("")];
        let a = Affine { m: [v3(&mp["m"][0]), v3(&mp["m"][1]), v3(&mp["m"][2])], t: v3(&mp["t"]) };
        let bb = Bbox { min: v3(&c["bbox"]["min"]), max: v3(&c["bbox"]["max"]) };
        let got = affine_text(&text, &a, &bb);
        match (c["out"].get("ok"), &got) {
            (Some(ex), Ok(g)) => {
                text_close(ex["text"].as_str().unwrap_or(""), &g.text, &format!("{name} text"), &mut bad);
                if !num_close(f(&ex["deviation"]), g.deviation) {
                    bad.push(format!("{name}: deviation {} != {}", ex["deviation"], g.deviation));
                }
                if !num_close(f(&ex["approximated"]), g.approximated) {
                    bad.push(format!("{name}: approximated {} != {}", ex["approximated"], g.approximated));
                }
            }
            (Some(_), Err(e)) => bad.push(format!("{name}: Rust refuses: {}", e.0)),
            (None, Ok(_)) => bad.push(format!("{name}: JS refuses with {}, Rust maps", c["out"]["error"])),
            (None, Err(e)) => {
                let expected = c["out"]["error"].as_str().unwrap_or("");
                // a JS TypeError on a damaged text is only to be refused here too
                if !expected.starts_with("Cannot ") && expected != e.0 {
                    bad.push(format!("{name}: error `{expected}` != `{}`", e.0));
                }
            }
        }
    }
    assert!(bad.is_empty(), "{} differences:\n{}", bad.len(), bad.iter().take(30).cloned().collect::<Vec<_>>().join("\n"));
}
