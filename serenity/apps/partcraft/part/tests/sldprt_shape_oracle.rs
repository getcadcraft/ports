//! sldprt/shape.js (0.17.0) against the JS: `tests/sldprt_shape_oracle.mjs` cut the module's stand-alone functions out of the file
//! and ran them under node (cc-step's vector functions in scope): `node tests/sldprt_shape_oracle.mjs <partcraft-0.17.0>/app >
//! tests/data/sldprt_shape_oracle.json`. Surfaces and curves are the cylinder / line / circle the oracle names.

mod common;

use cc_part::js;
use cc_part::sldprt_shape as s;
use common::compare;
use serde_json::{Value, json};
use std::cell::{Cell, RefCell};

const DATA: &str = include_str!("data/sldprt_shape_oracle.json");
type V3 = [f64; 3];

fn nj(x: f64) -> Value {
    if x.is_finite() { json!(x) } else { Value::Null }
}
fn j3(p: V3) -> Value {
    json!([nj(p[0]), nj(p[1]), nj(p[2])])
}
fn f1(v: &Value) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}
fn p3(v: &Value) -> V3 {
    [f1(&v[0]), f1(&v[1]), f1(&v[2])]
}
fn xt_of(nodes: &Value) -> s::Xt {
    let mut x = s::Xt::default();
    for n in nodes.as_array().cloned().unwrap_or_default() {
        let key = n.get("i").and_then(Value::as_f64).map(js::num_str).unwrap_or_default();
        x.nodes.insert(key, n);
    }
    x
}
fn curve(name: &str) -> Box<dyn Fn(f64) -> V3> {
    match name {
        "line" => Box::new(|t| [t, 2.0 * t, 0.0]),
        "circle" => Box::new(|t| [5.0 * js::cos(t), 5.0 * js::sin(t), 0.0]),
        _ => Box::new(|t| [t, js::sin(t) * 3.0, js::cos(2.0 * t)]),
    }
}
struct Cyl {
    liar: bool,
    calls: RefCell<Vec<char>>,
}
impl s::SurfaceFns for Cyl {
    fn at(&self, u: f64, v: f64) -> V3 {
        [5.0 * js::cos(u), 5.0 * js::sin(u), v]
    }
    fn project(&self, q: V3, from: Option<[f64; 2]>) -> [f64; 2] {
        self.calls.borrow_mut().push(if from.is_some() { 'h' } else { 'n' });
        match from {
            Some(f) if self.liar => f,
            _ => [js::atan2(q[1], q[0]), js::min(10.0, js::max(0.0, q[2]))],
        }
    }
    fn ru(&self) -> [f64; 2] {
        [-std::f64::consts::PI, std::f64::consts::PI]
    }
    fn rv(&self) -> [f64; 2] {
        [0.0, 10.0]
    }
    fn period_u(&self) -> f64 {
        2.0 * std::f64::consts::PI
    }
}

#[test]
fn sldprt_shape_matches_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let cases = root["cases"].as_array().expect("cases");
    let mut bad = Vec::new();
    let mut missing = 0usize;
    for (i, c) in cases.iter().enumerate() {
        let op = c["op"].as_str().unwrap_or("");
        let a = &c["args"];
        let got: Result<Value, String> = match op {
            "knotVector" => {
                let xt = xt_of(&a["nodes"]);
                Ok(s::knot_vector(&xt, &a["a"], &a["b"], f1(&a["c"]))
                    .map_or(Value::Null, |v| Value::Array(v.into_iter().map(nj).collect())))
            }
            "polySearch" => {
                let at = curve(a["name"].as_str().unwrap_or(""));
                Ok(nj(s::poly_search(&*at, f1(&a["lo"]), f1(&a["hi"]), p3(&a["q"]))))
            }
            "polyIndex" => {
                let pts: Vec<V3> = a["pts"].as_array().map(|x| x.iter().map(p3).collect()).unwrap_or_default();
                let refine = |p: V3| [p[0] * 1.01, p[1], p[2] + 0.1];
                let rf: Option<&dyn Fn(V3) -> V3> = if a["rf"].as_bool().unwrap_or(false) { Some(&refine) } else { None };
                match s::poly_index(&pts, rf) {
                    None => Err("fewer than two points".to_string()),
                    Some(p) => {
                        let ts: Vec<f64> = a["ts"].as_array().map(|x| x.iter().map(f1).collect()).unwrap_or_default();
                        let xs: Vec<V3> = a["xs"].as_array().map(|x| x.iter().map(p3).collect()).unwrap_or_default();
                        Ok(
                            json!({"t0": nj(p.t0), "t1": nj(p.t1), "period": nj(p.period), "at": ts.iter().map(|&t| j3(p.at(t))).collect::<Vec<_>>(),
                            "near": xs.iter().map(|&x| { let n = p.nearest(x); json!({"t": nj(n.t), "p": j3(n.p), "d": nj(n.d)}) }).collect::<Vec<_>>()}),
                        )
                    }
                }
            }
            "inMillimeters" => {
                let r = s::in_millimeters(&xt_of(&a["nodes"]), f1(&a["k"]));
                Ok(Value::Array(r.nodes.values().cloned().collect()))
            }
            "modelSize" => Ok(nj(s::model_size(&xt_of(&a["nodes"])))),
            "exactSurf" => Ok(s::exact_surf(Some(&a["n"]), f1(&a["k"])).unwrap_or(Value::Null)),
            "closer" => {
                let cy = Cyl { liar: a["mode"] == "liar", calls: RefCell::new(Vec::new()) };
                let cl = s::closer(&cy, f1(&a["nu"]), f1(&a["nv"]));
                let ticks = Cell::new(0);
                let hints = a["hints"].as_bool().unwrap_or(false);
                let tick = || {
                    ticks.set(ticks.get() + 1);
                    Ok(())
                };
                let mut out = Vec::new();
                for (k, q) in a["pq"].as_array().cloned().unwrap_or_default().iter().enumerate() {
                    let hint = if hints && k % 2 == 0 { Some([0.1 * k as f64, k as f64]) } else { None };
                    match cl.project(p3(q), hint, &tick) {
                        Ok(Some(uv)) => out.push(json!([nj(uv[0]), nj(uv[1])])),
                        Ok(None) => out.push(Value::Null),
                        Err(e) => out.push(json!(e)),
                    }
                }
                let calls: Vec<String> = cy.calls.borrow().iter().map(|c| c.to_string()).collect();
                Ok(json!({"out": out, "calls": calls, "ticks": ticks.get()}))
            }
            "seamStarts" => {
                let cy = Cyl { liar: false, calls: RefCell::new(Vec::new()) };
                let mut loops: Vec<s::SeamLoop> = a["loops"]
                    .as_array()
                    .map(|l| {
                        l.iter()
                            .map(|x| s::SeamLoop {
                                seam2: x.get("seam2").and_then(Value::as_f64),
                                pts: x["pts"].as_array().map(|p| p.iter().map(p3).collect()).unwrap_or_default(),
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                s::seam_starts(&cy, &mut loops);
                Ok(Value::Array(loops.iter().map(|l| Value::Array(l.pts.iter().map(|&p| j3(p)).collect())).collect()))
            }
            other => Err(format!("unknown op {other}")),
        };
        compare(i, op, &c["out"], got, &mut bad, &mut missing);
    }
    eprintln!("error texts that differ only in wording (catalog keys missing from the Rust catalogs): {missing}");
    assert!(bad.is_empty(), "{} differences, first: {:#?}", bad.len(), &bad[..bad.len().min(15)]);
    assert!(cases.len() >= 150, "{} cases", cases.len());
}
