//! fcstd/brep.js (0.17.0) against the Node oracle: `tests/data/fcstd_brep_oracle.json` was made by
//!   node tests/fcstd_brep_oracle.mjs <partcraft-0.17.0/app dir> tests/data/fcstd_brep_oracle.json
//! from the module as shipped. Texts (and their cut or token-replaced variants) are rebuilt here the way the script built
//! them; the parse results and error reasons must agree (1e-9 relative).

use cc_part::fcstd_brep::*;
use cc_part::js;
use serde_json::{Value, json};

const DATA: &str = include_str!("data/fcstd_brep_oracle.json");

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

fn tok(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => js::num_str(n.as_f64().unwrap_or(f64::NAN)),
        _ => String::new(),
    }
}
fn nums(v: &Value) -> Vec<f64> {
    v.as_array().map(|a| a.iter().map(|x| x.as_f64().unwrap_or(f64::NAN)).collect()).unwrap_or_default()
}
fn mat(v: &Value) -> Mat {
    let a = nums(v);
    if a.len() == 12 {
        let mut m = [0.0; 12];
        m.copy_from_slice(&a);
        Some(m)
    } else {
        None
    }
}
fn outcome(r: Result<Value, ShapeBad>) -> Value {
    match r {
        Ok(v) => json!({ "ok": v }),
        Err(e) => json!({ "error": "ccfc.err.shape_bad", "what": e.what, "msg": "ccfc.err.shape_bad" }),
    }
}

#[test]
fn fcstd_brep_matches_the_js() {
    let d: Value = serde_json::from_str(DATA).expect("oracle json");
    let cases = d["cases"].as_array().expect("cases");
    let bases: Vec<Vec<String>> = cases
        .iter()
        .filter(|c| c["kind"] == "base")
        .map(|c| c["tokens"].as_array().map(|a| a.iter().map(tok).collect()).unwrap_or_default())
        .collect();
    let mut bad: Vec<String> = Vec::new();
    for (ci, c) in cases.iter().enumerate() {
        let kind = c["kind"].as_str().unwrap_or("");
        let text = match kind {
            "base" => c["tokens"].as_array().map(|a| a.iter().map(tok).collect::<Vec<_>>().join(" ")).unwrap_or_default(),
            "raw" => c["text"].as_str().unwrap_or("").to_string(),
            "cut" => {
                let b = &bases[c["b"].as_u64().unwrap_or(0) as usize];
                b[..c["at"].as_u64().unwrap_or(0) as usize].join(" ")
            }
            _ => {
                let mut b = bases[c["b"].as_u64().unwrap_or(0) as usize].clone();
                b[c["at"].as_u64().unwrap_or(0) as usize] = c["val"].as_str().unwrap_or("").to_string();
                b.join(" ")
            }
        };
        let got = outcome(parse_brep(&text));
        close(&c["out"], &got, &format!("#{ci} {kind}"), &mut bad);
    }
    for (i, h) in d["helpers"].as_array().expect("helpers").iter().enumerate() {
        let m = mat(&h["m"]);
        let inv = match invert(&m) {
            Ok(v) => json!({ "ok": v.map(|x| x.to_vec()) }),
            Err(e) => json!({ "error": "ccfc.err.shape_bad", "what": e.what, "msg": "ccfc.err.shape_bad" }),
        };
        close(&h["inv"], &inv, &format!("helper {i} inv"), &mut bad);
        close(&h["scale"], &json!(scale_of(&m)), &format!("helper {i} scale"), &mut bad);
        close(&h["point"], &json!(move_point(&m, [1.0, 2.0, 3.0]).to_vec()), &format!("helper {i} point"), &mut bad);
        close(&h["dir"], &json!(move_dir(&m, [1.0, -2.0, 0.5]).to_vec()), &format!("helper {i} dir"), &mut bad);
        for (k, v) in h.as_object().expect("object") {
            if let Some(rest) = k.strip_prefix("mul") {
                let b: Value = serde_json::from_str(rest).unwrap_or(Value::Null);
                close(v, &json!(mul_m(&m, &mat(&b)).map(|x| x.to_vec())), &format!("helper {i} {k}"), &mut bad);
            }
        }
    }
    for (i, u) in d["unwrapCases"].as_array().expect("unwrap").iter().enumerate() {
        let inp = &u["in"];
        let w = if inp["W"].is_null() { None } else { inp["W"].as_array().cloned() };
        let r = unwrap(
            inp["P"].as_array().cloned().unwrap_or_default(),
            w,
            &nums(&inp["K"]),
            &nums(&inp["M"]),
            inp["p"].as_u64().unwrap_or(0) as usize,
            inp["periodic"].as_f64().unwrap_or(0.0) != 0.0,
        );
        let got = match r {
            Ok((p, w, uu)) => json!({ "ok": { "P": p, "W": w, "U": uu } }),
            Err(e) => json!({ "error": "ccfc.err.shape_bad", "what": e.what, "msg": "ccfc.err.shape_bad" }),
        };
        close(&u["out"], &got, &format!("unwrap {i}"), &mut bad);
    }
    assert!(bad.is_empty(), "{} differences:\n{}", bad.len(), bad.iter().take(25).cloned().collect::<Vec<_>>().join("\n"));
}
