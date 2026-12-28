//! scanstart/place.js (0.17.0) against the module run under Node. Expected values are the JavaScript's own:
//!   node pl_scan_oracle.mjs > tests/data/scanstart_place_oracle.json
//! (scale from two points and from a stated scale, the geotransform of a sheet, apply / invert / scale / rotation, similarity and
//! affine least-squares fits with residuals, trace layers, the provenance record).

mod oracle_util;
use cc_civil::js::jnum;
use cc_civil::scanstart_place as sp;
use oracle_util::assert_same;
use serde_json::{Value, json};

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/scanstart_place_oracle.json")).expect("oracle")
}
fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
fn f(v: &Value) -> f64 {
    match v {
        Value::Number(n) => n.as_f64().unwrap_or(f64::NAN),
        Value::String(s) if s == "$NaN" => f64::NAN,
        _ => f64::NAN,
    }
}
fn opt(x: Option<f64>) -> Value {
    x.map_or(Value::Null, jnum)
}
fn gt(v: &Value) -> sp::Gt {
    let a = list(v);
    let g = |i: usize| a.get(i).map_or(f64::NAN, f);
    [g(0), g(1), g(2), g(3), g(4), g(5)]
}
fn pairs(v: &Value) -> Vec<sp::Pair> {
    list(v).iter().map(|q| sp::Pair { px: f(&q["px"]), py: f(&q["py"]), x: f(&q["x"]), y: f(&q["y"]) }).collect()
}

#[test]
fn scale_and_geotransform() {
    let o = oracle();
    for (k, v) in o["unit"].as_object().expect("unit") {
        assert_same(v, &json!(sp::unit_m(k)), k);
    }
    assert!(sp::unit_m("furlong").is_none());
    let p = |x: f64, y: f64| (x, y);
    let two = [
        sp::scale_from_two(p(0.0, 0.0), p(300.0, 400.0), 100.0),
        sp::scale_from_two(p(1.0, 1.0), p(1.0, 1.0), 5.0),
        sp::scale_from_two(p(0.0, 0.0), p(10.0, 0.0), 0.0),
        sp::scale_from_two(p(0.0, 0.0), p(10.0, 0.0), -3.0),
        sp::scale_from_two(p(0.0, 0.0), p(10.0, 0.0), f64::NAN),
        sp::scale_from_two(p(0.0, 0.0), p(10.0, 0.0), 12.5),
    ];
    assert_same(&o["two"], &Value::Array(two.iter().map(|x| opt(*x)).collect()), "scaleFromTwo");
    let n = f64::NAN;
    let stated = [
        sp::scale_from_stated(300.0, Some(50.0), None, "ft"),
        sp::scale_from_stated(150.0, None, Some(500.0), "m"),
        sp::scale_from_stated(150.0, None, Some(500.0), "ft"),
        sp::scale_from_stated(200.0, None, Some(100.0), "ftUS"),
        sp::scale_from_stated(0.0, Some(5.0), None, "ft"),
        sp::scale_from_stated(n, Some(5.0), None, "ft"),
        sp::scale_from_stated(300.0, Some(-1.0), Some(24.0), "ft"),
        sp::scale_from_stated(300.0, Some(0.0), Some(24.0), "in"),
        sp::scale_from_stated(300.0, None, Some(24.0), "furlong"),
        sp::scale_from_stated(300.0, None, None, "ft"),
        sp::scale_from_stated(300.0, Some(n), Some(1000.0), "mm"),
        sp::scale_from_stated(n, None, None, "ft"),
    ];
    assert_same(&o["stated"], &Value::Array(stated.iter().map(|x| opt(*x)).collect()), "scaleFromStated");
    let gts = [
        sp::gt_from_scale(0.5, 1000.0, (0.0, 0.0), 0.0),
        sp::gt_from_scale(0.25, 2000.0, (100.0, 200.0), 30.0),
        sp::gt_from_scale(1.0, 10.0, (0.0, 0.0), 90.0),
        sp::gt_from_scale(2.0, 0.0, (-5.0, 7.0), -45.5),
        sp::gt_from_scale(0.0, 5.0, (0.0, 0.0), 0.0),
    ];
    assert_same(&o["gtScale"], &Value::Array(gts.iter().map(|g| json!(g.to_vec())).collect()), "gtFromScale");
    let mut ap = Vec::new();
    for (x, y) in [(0.0, 0.0), (100.0, 50.0), (-3.0, 2.5), (2000.0, 2000.0)] {
        ap.push(Value::Array(
            gts.iter()
                .map(|g| {
                    let r = sp::apply(g, x, y);
                    json!([r.0, r.1])
                })
                .collect(),
        ));
    }
    assert_same(&o["apply"], &Value::Array(ap), "apply");
    let mut inv: Vec<Value> = gts.iter().map(|g| sp::invert(g).map_or(Value::Null, |i| json!(i.to_vec()))).collect();
    for g in list(&o["in"]["extraGts"]) {
        inv.push(sp::invert(&gt(&g)).map_or(Value::Null, |i| json!(i.to_vec())));
    }
    assert_same(&o["invert"], &Value::Array(inv), "invert");
    let up: Vec<Value> = gts.iter().map(|g| json!([sp::units_per_pixel(g), sp::rotation_of(g)])).collect();
    assert_same(&o["upp"], &Value::Array(up), "unitsPerPixel / rotationOf");
}

#[test]
fn fits_traces_and_records() {
    let o = oracle();
    let (base, noisy, skew) = (pairs(&o["in"]["pairs"]["base"]), pairs(&o["in"]["pairs"]["noisy"]), pairs(&o["in"]["pairs"]["skew"]));
    let bad = vec![base[0], sp::Pair { px: 5.0, py: 5.0, x: f64::NAN, y: 1.0 }, base[1]];
    let flat = vec![
        sp::Pair { px: 0.0, py: 0.0, x: 0.0, y: 0.0 },
        sp::Pair { px: 10.0, py: 10.0, x: 5.0, y: 5.0 },
        sp::Pair { px: 20.0, py: 20.0, x: 10.0, y: 10.0 },
    ];
    let cases: Vec<(Vec<sp::Pair>, &str)> = vec![
        (base[..2].to_vec(), "similarity"),
        (base[..3].to_vec(), "similarity"),
        (base.clone(), "similarity"),
        (noisy.clone(), "similarity"),
        (noisy[..4].to_vec(), "similarity"),
        (base[..2].to_vec(), "affine"),
        (base[..3].to_vec(), "affine"),
        (skew.clone(), "affine"),
        (noisy.clone(), "affine"),
        (noisy[..4].to_vec(), "affine"),
        (vec![base[0], base[0], base[0]], "affine"),
        (vec![base[0], base[0]], "similarity"),
        (bad, "similarity"),
        (flat, "affine"),
        (vec![], "similarity"),
        (vec![], "similarity"),
        (base.clone(), "similarity"),
    ];
    let got: Vec<Value> = cases.iter().map(|(p, m)| sp::fit_points(p, m).map_or(Value::Null, |f| f.to_json())).collect();
    assert_same(&o["fit"], &Value::Array(got), "fitPoints");
    let result: Value = serde_json::from_str(o["in"]["result"].as_str().expect("result")).expect("result json");
    // the JS reads "$NaN" as a number string; the oracle input held a NaN
    let result = {
        let mut r = result;
        if let Some(a) = r.get_mut("arcs").and_then(Value::as_array_mut) {
            if let Some(last) = a.last_mut() {
                last["cx"] = jnum(f64::NAN);
            }
        }
        r
    };
    let g = gt(&o["in"]["gts"][1]);
    let lay = |r: &Value, name: &str, src: Value, min: f64| Value::Array(sp::trace_layers(r, &g, name, &src, min));
    let mut result_x = result.clone();
    if let Some(l) = result_x.get_mut("lines").and_then(Value::as_array_mut) {
        if let Some(e) = l.get_mut(2) {
            e["x1"] = json!("a");
        }
    }
    let got = json!([
        lay(&result_x, "SCAN-TRACE", Value::Null, 0.0),
        lay(&result_x, "T", json!({"f": "x"}), 10.0),
        lay(&json!({}), "SCAN-TRACE", Value::Null, 0.0),
        lay(&Value::Null, "SCAN-TRACE", Value::Null, 0.0),
        lay(&json!({"lines": [{"x1": 0, "y1": 0, "x2": 1, "y2": 0}]}), "SCAN-TRACE", Value::Null, 100.0)
    ]);
    assert_same(&o["trace"], &got, "traceLayers");
    let recs: Vec<Value> = list(&o["in"]["records"]).iter().map(sp::record).collect();
    assert_same(&o["record"], &Value::Array(recs), "record");
}
