//! sketch-curves.js, sketch.js `ellipseRange` / `tessCurve` and kernel.js `freeCurve` (0.17.0) against the JS:
//! `node tests/sketch_curves_oracle.mjs <partcraft-0.17.0>/app > tests/data/sketch_curves_oracle.json`.

mod common;

use cc_part::sketch::Ent;
use cc_part::sketch_curves as sc;
use cc_part::sketch_dims::Ellipse;
use common::compare;
use serde_json::{Value, json};

const DATA: &str = include_str!("data/sketch_curves_oracle.json");

fn p2(v: &Value) -> [f64; 2] {
    [v[0].as_f64().unwrap_or(f64::NAN), v[1].as_f64().unwrap_or(f64::NAN)]
}
fn ell(v: &Value) -> Ellipse {
    Ellipse {
        c: p2(&v["c"]),
        a: v["a"].as_f64().unwrap_or(f64::NAN),
        b: v["b"].as_f64().unwrap_or(f64::NAN),
        phi: v["phi"].as_f64().unwrap_or(f64::NAN),
    }
}
fn ell_json(e: &Ellipse) -> Value {
    json!({"c": e.c, "a": e.a, "b": e.b, "phi": e.phi})
}
fn find<'a>(sk: &'a Value, id: &str) -> Option<&'a Value> {
    sk["entities"].as_array()?.iter().find(|e| e["id"] == id)
}

fn answer(op: &str, a: &Value) -> Result<Value, String> {
    let num = |k: &str| a[k].as_f64().unwrap_or(f64::NAN);
    Ok(match op {
        "point" => json!(sc::ellipse_point(&ell(&a["el"]), num("t"))),
        "local" => json!(sc::ellipse_local(&ell(&a["el"]), p2(&a["q"]))),
        "angle" => json!(sc::ellipse_angle(&ell(&a["el"]), p2(&a["q"]))),
        "residual" => json!(sc::ellipse_residual(&ell(&a["el"]), p2(&a["q"]))),
        "sweep" => json!(sc::sweep_of(num("t0"), num("t1"))),
        "w" => json!([sc::rho_to_w(num("rho")), sc::conic_kind(num("rho"))]),
        "consts" => json!([sc::TAU, sc::RHO_MIN, sc::RHO_MAX]),
        "range" => {
            let e = find(&a["sk"], "el").ok_or("no entity")?;
            let (el, t0, sweep, full) = sc::ellipse_range(&a["sk"], &Ent::E(e));
            json!([ell_json(&el), t0, sweep, full])
        }
        "tess" | "free" => {
            let e = find(&a["sk"], a["id"].as_str().unwrap_or("")).ok_or("no entity")?;
            let pts = if op == "tess" {
                sc::tess_curve(&a["sk"], &Ent::E(e), num("seg"))?
            } else {
                sc::free_curve(&a["sk"], &Ent::E(e), num("res"))?
            };
            json!(pts)
        }
        other => return Err(format!("unknown op {other}")),
    })
}

#[test]
fn sketch_curves_match_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let cases = root["cases"].as_array().expect("cases");
    let mut bad = Vec::new();
    let mut missing = 0usize;
    for (i, c) in cases.iter().enumerate() {
        let op = c["op"].as_str().unwrap_or("");
        compare(i, &format!("{op} {}", c["name"].as_str().unwrap_or("")), &c["out"], answer(op, &c["args"]), &mut bad, &mut missing);
    }
    assert!(bad.is_empty(), "{} differences, first: {:#?}", bad.len(), &bad[..bad.len().min(15)]);
    assert!(cases.len() >= 80, "{} cases", cases.len());
}
