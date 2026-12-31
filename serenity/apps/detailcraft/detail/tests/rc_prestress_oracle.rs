//! frame/rc-prestress.js (0.17.0) against the JS: `cleanPrestress`, `prestressCheck`, `prestressProblems`, `prestressTable` and
//! `prestressNum` on 60 beams (every strand type, flanged and rectangular sections, the three classes, every state of every row,
//! typed strings, hostile input). `tests/oracle_js/rc_prestress_oracle.mjs` ran them under node (`tests/data/rc_prestress_oracle.json`);
//! the catalog is a stub that writes its key and variables. Numbers at 1e-9 (relative), keys as sets.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic)]

use cc_detail::i18n::F;
use cc_detail::rc_prestress as ps;
use serde_json::{Value, json};

fn close(a: &Value, b: &Value, path: &str, bad: &mut Vec<String>) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap(), y.as_f64().unwrap());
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
                close(p, q, &format!("{path}/{i}"), bad);
            }
        }
        (Value::Object(x), Value::Object(y)) => {
            let (mut kx, mut ky): (Vec<&String>, Vec<&String>) = (x.keys().collect(), y.keys().collect());
            kx.sort();
            ky.sort();
            if kx != ky {
                bad.push(format!("{path}: keys {kx:?} != {ky:?}"));
                return;
            }
            for (k, p) in x {
                close(p, &y[k], &format!("{path}/{k}"), bad);
            }
        }
        _ => {
            if a != b {
                bad.push(format!("{path}: {a} != {b}"));
            }
        }
    }
}

/// `(k, v) => v ? k + JSON.stringify(v) : k`.
fn stub(k: &str, vars: &[(&str, F)]) -> String {
    if vars.is_empty() {
        return k.to_string();
    }
    let body: Vec<String> = vars
        .iter()
        .map(|(n, v)| {
            let s = match v {
                F::S(s) => serde_json::to_string(s).unwrap(),
                F::N(x) => x.to_string(),
            };
            format!("\"{n}\":{s}")
        })
        .collect();
    format!("{k}{{{}}}", body.join(","))
}
fn len(mm: f64) -> String {
    format!("{}mm", cc_cad::js::to_fixed(mm, 1))
}

#[test]
fn prestress_matches_the_js_under_node() {
    let data: Value = serde_json::from_str(include_str!("data/rc_prestress_oracle.json")).unwrap();
    let cases = data["cases"].as_array().unwrap();
    assert!(cases.len() >= 60);
    let mut bad = Vec::new();
    let lenf: &dyn Fn(f64) -> String = &len;
    for (n, c) in cases.iter().enumerate() {
        let input = if c["undef"] == json!(true) { Value::Null } else { c["in"].clone() };
        let name = format!("#{n}");
        if c.get("clean").is_some() {
            let got = ps::clean_prestress(&input).map_or(Value::Null, |p| p.to_json());
            close(&got, &c["clean"], &format!("{name} clean"), &mut bad);
        }
        let res = ps::prestress_check(&input);
        close(&ps::check_json(&res), &c["check"], &format!("{name} check"), &mut bad);
        close(&Value::Array(ps::prestress_problems(&res, &stub)), &c["problems"], &format!("{name} problems"), &mut bad);
        if let Ok(chk) = &res {
            close(&ps::prestress_table(chk, &stub, None), &c["table"], &format!("{name} table"), &mut bad);
            if c.get("tableLen").is_some() {
                close(&ps::prestress_table(chk, &stub, Some(lenf)), &c["tableLen"], &format!("{name} tableLen"), &mut bad);
            }
        }
    }
    for c in data["nums"].as_array().unwrap() {
        let v = if c["undef"] == json!(true) {
            None
        } else {
            match &c["v"] {
                Value::String(s) if s == "NaN" => Some(f64::NAN),
                Value::String(s) if s == "Infinity" => Some(f64::INFINITY),
                Value::Null => None,
                x => x.as_f64(),
            }
        };
        let got = ps::prestress_num(v, c["unit"].as_str().unwrap());
        if c["out"].as_str() != Some(got.as_str()) {
            bad.push(format!("num {} {}: {got:?} != {}", c["v"], c["unit"], c["out"]));
        }
    }
    assert!(bad.is_empty(), "{} differences, first:\n{}", bad.len(), bad.iter().take(15).cloned().collect::<Vec<_>>().join("\n"));
}
