//! landscape/grade.js (0.17.0) against the module run under Node, on TINs built by the JavaScript (their arrays are dumped into the
//! oracle): cleanGrading, the platform / berm / swale / area items and patches, slopeClasses, flowArrows, ponding and gradeSceneItems.
//! Long arrays are summarised on both sides (count, first, last, sum of every number in them) to keep the oracle small.
//! Oracle: `APP=<0.17.0 app folder> node --import ./loader.mjs lg_oracle.mjs > tests/data/landscape_grade_oracle.json`.
mod oracle_util;
use cc_civil::landscape_grade::*;
use cc_civil::tin::Surface;
use oracle_util::assert_same;
use serde_json::{Value, json};

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/landscape_grade_oracle.json")).unwrap_or(Value::Null)
}
fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
fn dsum(v: &Value) -> f64 {
    match v {
        Value::Number(n) => n.as_f64().filter(|x| x.is_finite()).unwrap_or(0.0),
        Value::Array(a) => a.iter().map(dsum).sum(),
        Value::Object(m) => m.values().map(dsum).sum(),
        _ => 0.0,
    }
}
fn shrink(v: &Value) -> Value {
    match v {
        Value::Array(a) if a.len() > 8 => {
            json!({ "_n": a.len(), "_first": shrink(&a[0]), "_last": shrink(&a[a.len() - 1]), "_sum": dsum(v) })
        }
        Value::Array(a) => Value::Array(a.iter().map(shrink).collect()),
        Value::Object(m) => Value::Object(m.iter().map(|(k, x)| (k.clone(), shrink(x))).collect()),
        other => other.clone(),
    }
}
/// The JavaScript's daylight outline corners carry `_k` (the pad side a corner belongs to, used inside sides.js); the Rust `PZ` has no
/// such field, so the key is taken off the expected values (a known difference, the sides' walls and warnings are compared).
fn no_k(v: &Value) -> Value {
    match v {
        Value::Array(a) => Value::Array(a.iter().map(no_k).collect()),
        Value::Object(m) => Value::Object(m.iter().filter(|(k, _)| k.as_str() != "_k").map(|(k, x)| (k.clone(), no_k(x))).collect()),
        other => other.clone(),
    }
}
fn surface(o: &Value, k: &str) -> Surface {
    let s = &o["S"][k];
    let f = |n: &str| list(&s[n]).iter().map(|v| v.as_f64().unwrap_or(f64::NAN)).collect::<Vec<f64>>();
    let tris: Vec<u32> = list(&s["tris"]).iter().map(|v| v.as_u64().unwrap_or(0) as u32).collect();
    Surface::new(f("x"), f("y"), f("z"), tris, s["ox"].as_f64().unwrap_or(0.0), s["oy"].as_f64().unwrap_or(0.0))
}
fn items_json(ls: &Value, units: &str, s: &Surface, only: Option<&str>) -> Vec<Value> {
    ls_grade_items(Some(ls), units)
        .iter()
        .filter(|it| only.is_none_or(|k| it.kind == format!("ls-{k}")))
        .map(|it| json!({ "id": it.id, "kind": it.kind, "name": it.name, "patch": shrink(&(it.patch)(s)) }))
        .collect()
}

#[test]
fn grading_objects_are_cleaned_and_laid_in_as_the_javascript_does() {
    let o = oracle();
    let raw = o["raw"].clone();
    assert_same(&o["clean"]["ft"], &json!(clean_grading(Some(&raw), "ft")), "cleanGrading ft");
    assert_same(&o["clean"]["m"], &json!(clean_grading(Some(&raw), "m")), "cleanGrading m");
    assert_same(&o["clean"]["notArr"], &json!(clean_grading(Some(&json!({})), "ft")), "cleanGrading not a list");
    for w in list(&o["items"]) {
        let (sk, lk) = (w["sk"].as_str().unwrap_or(""), w["lk"].as_str().unwrap_or(""));
        let ls = json!({ "grading": o["clean"][lk] });
        let got = items_json(&ls, lk, &surface(&o, sk), None);
        assert_same(&no_k(&w["items"]), &json!(got), &format!("gradeItems {sk} {lk}"));
    }
    for w in list(&o["area"]) {
        let sk = w["sk"].as_str().unwrap_or("");
        let ls = json!({ "grading": o["clean"]["ft"] });
        let got: Vec<Value> = items_json(&ls, "ft", &surface(&o, sk), Some("area")).iter().map(|i| i["patch"].clone()).collect();
        assert_same(&w["r"], &json!(got), &format!("areaPatch {sk}"));
    }
}

#[test]
fn swales_slopes_flow_and_ponds_match_the_javascript() {
    let o = oracle();
    assert!(list(&o["swale"]).len() >= 40);
    for w in list(&o["swale"]) {
        let (sk, k, u) = (w["sk"].as_str().unwrap_or(""), w["k"].as_str().unwrap_or(""), w["u"].as_str().unwrap_or(""));
        let got = shrink(&swale_patch(&surface(&o, sk), &w["sw"], u));
        assert_same(&w["r"], &got, &format!("swalePatch {sk} {k} {u}"));
    }
    for w in list(&o["slope"]) {
        let sk = w["sk"].as_str().unwrap_or("");
        let lim: Vec<f64> =
            if w["lim"].is_null() { vec![0.05, 1.0 / 3.0] } else { list(&w["lim"]).iter().filter_map(Value::as_f64).collect() };
        assert_same(&w["r"], &shrink(&slope_classes(&surface(&o, sk), &lim)), &format!("slopeClasses {sk} {lim:?}"));
    }
    for w in list(&o["flow"]) {
        let sk = w["sk"].as_str().unwrap_or("");
        let max_n = w["o"]["max"].as_f64().unwrap_or(20000.0);
        let min_slope = w["o"]["minSlope"].as_f64().unwrap_or(1e-4);
        let got = shrink(&json!(flow_arrows(&surface(&o, sk), w["sp"].as_f64().unwrap_or(0.0), max_n, min_slope)));
        assert_same(&w["r"], &got, &format!("flowArrows {sk} {}", w["sp"]));
    }
    for w in list(&o["pond"]) {
        let sk = w["sk"].as_str().unwrap_or("");
        let r = ponding(&surface(&o, sk), w["tol"].as_f64().unwrap_or(1e-3));
        let ponds: Vec<Value> = r
            .ponds
            .iter()
            .map(
                |p| json!({ "depth": p.depth, "area": p.area, "volume": p.volume, "spill": p.spill, "x": p.x, "y": p.y, "verts": p.verts }),
            )
            .collect();
        let fill: Vec<Value> =
            r.fill.iter().map(|v| if v.is_finite() { json!(v) } else { json!(if *v > 0.0 { "Infinity" } else { "-Infinity" }) }).collect();
        assert_same(&w["ponds"], &shrink(&json!(ponds)), &format!("ponding {sk} {}", w["tol"]));
        assert_same(&w["fill"], &shrink(&json!(fill)), &format!("ponding fill {sk} {}", w["tol"]));
    }
}

#[test]
fn the_plan_items_match_the_javascript() {
    let o = oracle();
    let ls = json!({ "grading": o["clean"]["ft"] });
    for w in list(&o["scene"]) {
        let sk = w["sk"].as_str().unwrap_or("");
        let limits: Option<Vec<f64>> = w["o"]["slope"]["limits"].as_array().map(|a| a.iter().filter_map(Value::as_f64).collect());
        let opts =
            SceneOpts { unit_per_mm: w["o"]["unitPerMm"].as_f64().unwrap_or(1.0), slope: limits.as_deref(), flow: w["o"]["flow"] == true };
        let s = if o["S"].get(sk).is_some() { Some(surface(&o, sk)) } else { None };
        let l = if sk == "nols" { None } else { Some(&ls) };
        let got = shrink(&json!(grade_scene_items(l, s.as_ref(), w["u"].as_str().unwrap_or("ft"), &opts, None)));
        assert_same(&w["r"], &got, &format!("gradeSceneItems {sk} {} {}", w["u"], w["o"]));
    }
}
