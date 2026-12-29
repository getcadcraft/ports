//! stands-on.js and openings.js (0.17.0) against the JS run under node. Oracle data: tests/data/openings_oracle.json, made with
//! `JSAPP=<ModelCraft 0.17.0 app folder> node op.mjs > openings_oracle.json` (op.mjs builds nine small walls-and-doors scenes with the JS `Model` (its
//! openings hook switched off), writes each scene's JSON before and after `syncOpenings` (and `openingState` of each opening), and runs the pure
//! functions of stands-on.js and `cleanCut` on chosen and hostile inputs). Every expected value is what the JS returned.

use cc_m3d::Model;
use cc_m3d::openings::{opening_state, sync_openings};
use cc_m3d::stands_on::{Box3, clean_cut, clean_stands, clean_stands_without_cut, face_ok, face_rect, fit_size, frame_on, stand_matrix};
use serde_json::{Value, json};

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/openings_oracle.json")).unwrap_or(Value::Null)
}
fn n(v: &Value) -> f64 {
    match v {
        Value::String(s) if s == "@nan" => f64::NAN,
        Value::String(s) if s == "@inf" => f64::INFINITY,
        Value::String(s) if s == "@-inf" => f64::NEG_INFINITY,
        x => x.as_f64().unwrap_or(f64::NAN),
    }
}
fn close(a: f64, b: f64) -> bool {
    (a.is_nan() && b.is_nan()) || a == b || (a - b).abs() <= 1e-9 * (1.0 + b.abs())
}
/// Deep equality, numbers to 1e-9.
fn deq(got: &Value, want: &Value, at: &str) {
    match (got, want) {
        (Value::Number(a), w) => assert!(close(a.as_f64().unwrap_or(f64::NAN), n(w)), "{at}: {got} vs {want}"),
        (Value::Array(a), Value::Array(b)) => {
            assert_eq!(a.len(), b.len(), "{at}: length {got} vs {want}");
            for (i, (x, y)) in a.iter().zip(b.iter()).enumerate() {
                deq(x, y, &format!("{at}/{i}"));
            }
        }
        (Value::Object(a), Value::Object(b)) => {
            let (mut ka, mut kb): (Vec<&String>, Vec<&String>) = (a.keys().collect(), b.keys().collect());
            ka.sort();
            kb.sort();
            assert_eq!(ka, kb, "{at}: keys");
            for k in kb {
                deq(&a[k], &b[k], &format!("{at}/{k}"));
            }
        }
        (a, b) => assert_eq!(a, b, "{at}"),
    }
}
fn p3(v: &Value) -> [f64; 3] {
    [n(&v[0]), n(&v[1]), n(&v[2])]
}
fn arr(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
const UP: [f64; 3] = [0.0, 0.0, 1.0];
const RED: [f64; 3] = [1.0, 0.0, 0.0];

#[test]
fn walls_and_doors_agree_with_the_js() {
    let o = oracle();
    for c in arr(&o["cases"]) {
        let name = c["name"].as_str().unwrap_or("?").to_string();
        let mut m = Model::new();
        assert!(m.load(&c["pre"], false).is_ok(), "{name}: load");
        let changed = sync_openings(&mut m);
        assert_eq!(json!(changed), c["changed"], "{name}: changed");
        let got: Value = serde_json::from_str(&m.to_json_string(false)).unwrap_or(Value::Null);
        // the model's other keys (0.17 `sectionHatch`, ...) are not this module's
        deq(&got["defs"], &c["post"]["defs"], &name);
        deq(&got["nextId"], &c["post"]["nextId"], &name);
        for s in arr(&c["states"]) {
            let path: Vec<f64> = arr(&s["path"]).iter().map(n).collect();
            assert_eq!(json!(opening_state(&mut m, &path)), s["state"]["state"], "{name}: opening state");
        }
        if !c["again"].is_null() {
            assert_eq!(json!(sync_openings(&mut m)), c["again"], "{name}: second sync");
        }
    }
}

#[test]
fn clean_cut_and_clean_stands() {
    let o = oracle();
    for (i, c) in arr(&o["clean_cut"]).iter().enumerate() {
        let input = if c["in"] == json!("@undef") { None } else { Some(&c["in"]) };
        let got = clean_cut(input).map_or(Value::Null, |x| x.to_value());
        deq(&got, &c["out"], &format!("cleanCut {i}"));
    }
    for (i, c) in arr(&o["clean_stands"]).iter().enumerate() {
        let input = if c["in"] == json!("@undef") || c["in"] == json!("@nan") { None } else { Some(&c["in"]) };
        let got = clean_stands(input).map_or(Value::Null, |x| x.to_value());
        deq(&got, &c["out"], &format!("cleanStands {i}"));
        // the BIMCraft / TakeoffCraft copy is the same without `cut`
        let mut want = c["out"].clone();
        if let Some(w) = want.as_object_mut() {
            w.remove("cut");
        }
        let got2 = clean_stands_without_cut(input).map_or(Value::Null, |x| x.to_value());
        deq(&got2, &want, &format!("cleanStands without cut {i}"));
    }
}

#[test]
fn frames_matrices_rectangles_and_fits() {
    let o = oracle();
    for (i, f) in arr(&o["frames"]).iter().enumerate() {
        let got = frame_on(p3(&f["n"]), UP, f["back"].as_str().unwrap_or("z"), p3(&f["side"]));
        let want = &f["out"];
        for k in 0..3 {
            deq(&json!(got.cols[k]), &want["cols"][k], &format!("frame {i} col {k}"));
        }
        assert_eq!(
            (json!(got.a), json!(got.b), json!(got.c), json!(got.level)),
            (want["a"].clone(), want["b"].clone(), want["c"].clone(), want["level"].clone()),
            "frame {i}"
        );
    }
    for (i, f) in arr(&o["faceok"]).iter().enumerate() {
        assert_eq!(json!(face_ok(f["on"].as_str().unwrap_or(""), p3(&f["n"]), UP)), f["out"], "faceOk {i}");
    }
    for (i, f) in arr(&o["smat"]).iter().enumerate() {
        let bx = Box3 { min: [0.1, 0.2, 0.3], max: [0.7, 0.3, 1.1] };
        let got = stand_matrix(&bx, f["back"].as_str().unwrap_or("z"), p3(&f["n"]), UP, RED, [1.0, 2.0, 3.0]);
        deq(&json!(got.to_vec()), &f["out"], &format!("standMatrix {i}"));
    }
    let tris = |v: &Value| -> Vec<[[f64; 3]; 3]> { arr(v).iter().map(|t| [p3(&t[0]), p3(&t[1]), p3(&t[2])]).collect() };
    for (i, r) in arr(&o["rects"]).iter().enumerate() {
        let got = face_rect(&tris(&r["tris"]), p3(&r["hit"]), [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
        let want = &r["out"];
        let mut g = json!({ "u0": got.u0, "u1": got.u1, "v0": got.v0, "v1": got.v1, "exact": got.exact, "centre": got.centre });
        if got.approx {
            g["approx"] = json!(true);
        }
        deq(&g, want, &format!("faceRect {i}"));
    }
    let sq = |x0: f64, y0: f64, x1: f64, y1: f64| -> Vec<[[f64; 3]; 3]> {
        vec![[[x0, 0.0, y0], [x1, 0.0, y0], [x1, 0.0, y1]], [[x0, 0.0, y0], [x1, 0.0, y1], [x0, 0.0, y1]]]
    };
    for (i, f) in arr(&o["fits"]).iter().enumerate() {
        let back = f["back"].as_str().unwrap_or("z");
        let bx = Box3 { min: [0.0, 0.0, 0.0], max: [0.6, 0.02, 0.9] };
        let fr = frame_on([0.0, -1.0, 0.0], UP, back, RED);
        let got = fit_size(&bx, n(&f["margin"]), &fr, &sq(0.0, 0.0, 4.0, 2.7), [1.0, 0.0, 1.0]);
        match (&got, &f["out"]) {
            (None, Value::Null) => {}
            (Some(g), w) if !w.is_null() => {
                deq(&json!(g.size), &w["size"], &format!("fitSize {i} size"));
                deq(&json!(g.centre), &w["centre"], &format!("fitSize {i} centre"));
                deq(&json!(g.rect.u1 - g.rect.u0), &json!(n(&w["rect"]["u1"]) - n(&w["rect"]["u0"])), &format!("fitSize {i} rect"));
            }
            _ => panic!("fitSize {i}: {got:?} vs {}", f["out"]),
        }
    }
}
