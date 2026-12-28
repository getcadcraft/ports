//! hatch-real.js (hatch_real.rs) (CadCraft 0.17.0) against the JavaScript. `tests/data/hatch_real_oracle.json` was made by running the reference under node:
//! `node hatchreal_oracle.mjs <dir>` (every bond, timber sequences, hostile sizes, hatches carrying sizes in their xdata).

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

use cc_cad::entity::Entity;
use cc_cad_geom::hatch_real::*;
use serde_json::{Value, json};

fn unu(v: &Value) -> Value {
    if v == "undef" { Value::Null } else { v.clone() }
}
fn ob(o: Option<cc_cad::entity::Obj>) -> Value {
    o.map_or(Value::Null, Value::Object)
}
/// The oracle writes a JS NaN / Infinity as the string "NaN" / "Infinity"; every place the module reads a number goes through `Number(...)`
/// (`+p.length`, `.map(Number)`), which reads those strings back as the same numbers, so they are handed in as they are.
fn fix(v: &Value) -> Value {
    v.clone()
}

#[test]
fn hatch_real_against_javascript() {
    let cases: Vec<Value> = serde_json::from_str(include_str!("data/hatch_real_oracle.json")).unwrap();
    assert!(cases.len() > 250);
    for (n, c) in cases.iter().enumerate() {
        let name = c["name"].as_str().unwrap();
        let tag = format!("#{n} {name}");
        let p = || fix(&unu(&c["p"]));
        let got = match name {
            "defaultReal" => {
                let kind = c["kind"].as_str().unwrap();
                let mm = match &c["mm"] {
                    Value::String(s) if s == "undef" => 1.0,
                    Value::String(s) if s == "NaN" => f64::NAN,
                    x => x.as_f64().unwrap(),
                };
                Value::Object(default_real(if kind == "undef" { "" } else { kind }, mm))
            }
            "cleanReal" => ob(clean_real(&p())),
            "realLines" => real_lines(&p()).map_or(Value::Null, |l| Value::Array(l.into_iter().map(Value::Object).collect())),
            "realName" => json!(real_name(&p())),
            "realProps" => ob(real_props(&p())),
            "realOf" => ob(real_of(&Entity::from_value(&c["e"]))),
            "withReal" => with_real(&Entity::from_value(&c["e"]), &fix(&unu(&c["p"]))).to_value(),
            "consts" => {
                json!({"REAL_APP": REAL_APP, "REAL_KINDS": REAL_KINDS, "BRICK_BONDS": BRICK_BONDS, "DEFAULT_MM": {"brick": {"length": DEFAULT_BRICK_MM[0], "height": DEFAULT_BRICK_MM[1], "joint": DEFAULT_BRICK_MM[2]}, "timber": DEFAULT_TIMBER_MM}})
            }
            other => panic!("unknown {other}"),
        };
        same(&got, &c["out"], &tag);
    }
}
