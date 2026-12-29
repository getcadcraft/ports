//! dimkinds.rs (dimkinds.js; CadCraft 0.17.0) against the JavaScript. `tests/data/dimkinds_oracle.json` was made by
//! `node dimkinds_oracle.mjs > dimkinds_oracle.json` (ordinate, arc and jogged dimensions measured, checked and built;
//! breaks, a linear jog and inspection frames applied to part lists, with hostile cuts and missing fields). Non-finite inputs
//! are strings in the file.

use cc_cad::entity::Dim;
use cc_cad_geom::dimkinds::*;
use cc_cad_geom::dims::{angular_sweep, readable};
use cc_geom::P2;
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/dimkinds_oracle.json");

fn same(a: &Value, b: &Value, path: &str) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap(), y.as_f64().unwrap());
            assert!(x == y || (x - y).abs() <= 1e-9 * (1.0 + x.abs().max(y.abs())), "{path}: {x} vs {y}");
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
fn oracle() -> Value {
    serde_json::from_str(ORACLE).unwrap()
}
fn arr(v: &Value) -> &Vec<Value> {
    v.as_array().unwrap()
}
fn p2(v: &Value) -> P2 {
    P2::new(num(&v["x"]), num(&v["y"]))
}
fn num(v: &Value) -> f64 {
    match v {
        Value::String(s) => s.parse().unwrap_or(f64::NAN),
        v => v.as_f64().unwrap_or(f64::NAN),
    }
}
fn dim_of(e: &Value) -> Dim {
    let g = |k: &str| e.get(k).filter(|p| p.is_object()).map(p2);
    Dim { c: g("c"), p1: g("p1"), p2: g("p2"), loc: g("loc"), ..Dim::default() }
}
fn sweep(e: &Value) -> (f64, f64, f64) {
    angular_sweep(&dim_of(e))
}
fn pj(p: P2) -> Value {
    json!({"x": p.x, "y": p.y})
}

#[test]
fn measure_axes_and_usable_match_the_javascript() {
    let o = oracle();
    for m in arr(&o["measure"]) {
        let got = measure_more(&m["e"], &sweep);
        let want = num(&m["r"]);
        assert!(
            got == want || (got - want).abs() <= 1e-9 * (1.0 + want.abs()) || (got.is_nan() && m["r"].is_null()),
            "{}: {got} vs {want}",
            m["e"]
        );
    }
    for a in arr(&o["axes"]) {
        let (c, ux, uy) = ordinate_axes(&a["e"]);
        same(&json!({"o": pj(c), "ux": pj(ux), "uy": pj(uy)}), &a["r"], "axes");
    }
    for u in arr(&o["usable"]) {
        assert_eq!(more_usable(&u["d"]), u["r"].as_bool().unwrap(), "{}", u["d"]);
    }
}

fn part_json(p: &Part, s: &str) -> Value {
    match p {
        Part::Line { a, b, role } => json!({"k": "line", "a": pj(*a), "b": pj(*b), "role": role}),
        Part::Arrow { at, ang, role } => json!({"k": "arrow", "at": pj(*at), "ang": ang, "role": role}),
        Part::Text { at, ang, ha, va } => json!({"k": "text", "at": pj(*at), "ang": ang, "ha": ha, "va": va, "s": s}),
        Part::Raw(v) => v.clone(),
    }
}

#[test]
fn built_kinds_match_the_javascript() {
    let o = oracle();
    for b in arr(&o["build"]) {
        let x = &b["x"];
        let g = |k: &str, d: f64| x.get(k).and_then(Value::as_f64).unwrap_or(d);
        let h = BuildHelpers {
            asz: g("asz", 2.5),
            exe: g("exe", 1.25),
            exo: g("exo", 0.625),
            gap: 0.625,
            txt: 2.5,
            tw: g("tw", 14.0),
            fxl: x.get("fxl").and_then(Value::as_f64),
            angular_sweep: &sweep,
            readable: &readable,
        };
        let got: Vec<Value> = build_more(&b["e"], &h).iter().map(|p| part_json(p, "12.5")).collect();
        same(&Value::Array(got), &b["r"], &format!("{} {x}", b["e"]));
    }
}

#[test]
fn extras_match_the_javascript() {
    let o = oracle();
    for c in arr(&o["cuttable"]) {
        let got: Vec<usize> = cuttable(arr(&c["p"])).into_iter().collect();
        let want: Vec<usize> = arr(&c["r"]).iter().map(|x| x.as_u64().unwrap() as usize).collect();
        assert_eq!(got, want);
    }
    for c in arr(&o["extras"]) {
        let mut out = arr(&c["p"]).clone();
        apply_extras(&c["e"], &mut out, num(&c["txt"]));
        same(&Value::Array(out), &c["r"], &format!("{} {}", c["e"], c["p"]));
    }
}
