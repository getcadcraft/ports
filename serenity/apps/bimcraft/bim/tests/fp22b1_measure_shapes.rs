//! measure-shapes.js (measure_shapes.rs) against the JavaScript's own run (BimCraft 0.17.0), recorded in
//! data/measure_shapes_oracle.json by:
//!   node tests/oracle_js/measure_shapes.mjs tests/data <bimcraft-0.17.0 release folder>
mod common_e;
use cc_bim::measure_shapes::*;
use common_e::{close, load};
use serde_json::{Value as J, json};

fn nums(v: &J) -> Vec<f64> {
    v.as_array().unwrap().iter().map(|x| x.as_f64().unwrap_or(f64::NAN)).collect()
}
fn v3(v: &J) -> [f64; 3] {
    let n = nums(v);
    [n[0], n[1], n[2]]
}
fn pts(p: &[[f64; 3]]) -> J {
    J::Array(p.iter().map(|q| json!([q[0], q[1], q[2]])).collect())
}
fn shape(s: &Option<RoundShape>) -> J {
    match s {
        Some(s) => json!({"shape": s.shape, "radius": s.radius, "center": s.center, "axis": s.axis}),
        None => J::Null,
    }
}

#[test]
fn measure_shapes_match_the_js_oracle() {
    let d = load("measure_shapes_oracle.json");
    let soups: std::collections::BTreeMap<String, Vec<f64>> =
        d["soups"].as_object().unwrap().iter().map(|(k, v)| (k.clone(), nums(v))).collect();
    for c in d["slope"].as_array().unwrap() {
        let s = slope_of(v3(&c["d"]));
        let got = json!({"kind": s.kind, "deg": s.deg, "pct": s.pct, "run": s.run});
        close(&got, &c["out"], &format!("slope {c}"));
    }
    for (k, want) in d["volume"].as_object().unwrap() {
        let v = solid_volume(&soups[k]);
        close(&json!({"closed": v.closed, "volume": v.volume}), want, &format!("volume {k}"));
    }
    let mut round_hits = 0;
    for (k, cases) in d["round"].as_object().unwrap() {
        for c in cases.as_array().unwrap() {
            let got = shape(&round_fit(&soups[k], c["s"].as_f64().unwrap()));
            round_hits += usize::from(!got.is_null());
            close(&got, &c["out"], &format!("roundFit {k} {}", c["s"]));
        }
    }
    assert!(round_hits > 10);
    let mut arc_hits = 0;
    for (k, cases) in d["arcFit"].as_object().unwrap() {
        for c in cases.as_array().unwrap() {
            let p = v3(&c["p"]);
            for (key, deg) in [("out", 30.0), ("out10", 10.0), ("out80", 80.0)] {
                let got = shape(&arc_fit(&soups[k], p, deg));
                arc_hits += usize::from(!got.is_null());
                close(&got, &c[key], &format!("arcFit {k} {} {key}", c["p"]));
            }
        }
    }
    assert!(arc_hits > 5);
    for (k, cases) in d["nearest"].as_object().unwrap() {
        for c in cases.as_array().unwrap() {
            assert_eq!(nearest_triangle(&soups[k], v3(&c["p"])), c["out"].as_i64().unwrap(), "nearestTriangle {k} {}", c["p"]);
        }
    }
    let face = |f: &Option<TwoFaces>| match f {
        None => J::Null,
        Some(TwoFaces::Gap { value, a, b }) => json!({"kind": "gap", "value": value, "a": a, "b": b}),
        Some(TwoFaces::Angle { value, center, s1, s2, p1, p2, dist }) => {
            json!({"kind": "angle", "value": value, "center": center, "s1": s1, "s2": s2, "p1": p1, "p2": p2, "dist": dist})
        }
    };
    for c in d["twoFaces"].as_array().unwrap() {
        let i = &c["in"];
        let (t1, t2) = (nums(&i[0]), nums(&i[2]));
        close(&face(&two_faces(&t1, v3(&i[1]), &t2, v3(&i[3]), 0.5)), &c["out"], &format!("twoFaces {i}"));
        close(&face(&two_faces(&t1, v3(&i[1]), &t2, v3(&i[3]), 20.0)), &c["loose"], &format!("twoFaces loose {i}"));
    }
    for c in d["arcPath"].as_array().unwrap() {
        let i = &c["in"];
        let n = i[3].as_u64().map_or(24, |n| usize::try_from(n).unwrap());
        close(&pts(&arc_path(v3(&i[0]), v3(&i[1]), v3(&i[2]), n)), &c["out"], &format!("arcPath {i}"));
    }
    for c in d["circlePath"].as_array().unwrap() {
        let i = &c["in"];
        let n = i[3].as_u64().map_or(64, |n| usize::try_from(n).unwrap());
        close(&pts(&circle_path(v3(&i[0]), v3(&i[1]), v3(&i[2]), n)), &c["out"], &format!("circlePath {i}"));
    }
}

#[test]
fn even_steps_and_lsq_helpers() {
    use std::f64::consts::PI;
    let ring: Vec<f64> = (0..12).map(|i| -PI + 2.0 * PI * f64::from(i) / 12.0).collect();
    assert!(even_steps(&ring));
    let pairs: Vec<f64> = [0.0, 0.1, 1.5, 1.6, 3.0, 3.1, -1.5, -1.6].to_vec();
    assert!(!even_steps(&pairs));
    assert!(!even_steps(&[]));
    // y = 2x + 1 through four points
    let rows: Vec<(Vec<f64>, f64)> = (0..4).map(|i| (vec![f64::from(i), 1.0], 2.0 * f64::from(i) + 1.0)).collect();
    let s = lsq(&rows, 2).unwrap();
    assert!((s[0] - 2.0).abs() < 1e-12 && (s[1] - 1.0).abs() < 1e-12);
    assert!(lsq(&[(vec![0.0, 0.0], 1.0)], 2).is_none());
}
