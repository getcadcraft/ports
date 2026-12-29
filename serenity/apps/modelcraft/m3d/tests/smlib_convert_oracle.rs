//! JS-oracle test for `cc_m3d::smlib_convert` (kernel-smlib/convert.js of the 0.17.0 tree, run under Node): five small
//! topologies (a cylinder with its seam, a box with a split top face, a sphere with pole edges, pieces of one cylinder face, a
//! face with an edge that has no curve) through `immaterialEdges` (names on and off) and `seamless`; `sameSurface` over 19 records
//! (361 pairs); the four record converters on good and broken records; `movedTopology` for five matrices (a rotation, a mirror, the
//! identity, a skew and a short one, a NaN one) over five solids, with and without a name suffix; `sphereFrames` on six faces.
//! Expected values are Node output (`data/smlib_convert_oracle.json`), made with
//!   JSAPP=<app folder of the 0.17.0 JS> node g_convert.mjs > tests/data/smlib_convert_oracle.json
//! Numbers are compared as numbers to 1e-9 (relative); a JS error is expected as the same `why` and `vars`.

use cc_m3d::smlib_convert::{
    Refused, cc_curve, cc_surface, immaterial_edges, moved_topology, same_surface, seamless, sm_curve, sm_surface, sphere_frames,
};
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/smlib_convert_oracle.json");

fn veq(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => match (x.as_f64(), y.as_f64()) {
            (Some(x), Some(y)) => (x - y).abs() <= 1e-9 * (1.0 + x.abs().max(y.abs())),
            _ => false,
        },
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(a, b)| veq(a, b)),
        (Value::Object(x), Value::Object(y)) => x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| veq(v, w))),
        _ => a == b,
    }
}

/// Rust result → the oracle's `{ ok }` / `{ err, vars }` shape.
fn shape(r: Result<Value, Refused>) -> Value {
    match r {
        Ok(v) => json!({ "ok": v }),
        Err(e) => json!({ "err": e.why, "vars": e.vars }),
    }
}
fn same_result(got: &Value, want: &Value) -> bool {
    if want.get("err").is_some() {
        got.get("err") == want.get("err") && (want["vars"].as_object().is_none_or(|o| o.is_empty()) || veq(&got["vars"], &want["vars"]))
    } else {
        veq(got, &json!({ "ok": want["ok"] }))
    }
}

#[test]
fn topology_like_js() {
    let w: Value = serde_json::from_str(ORACLE).unwrap_or(Value::Null);
    let mut bad = Vec::new();
    for (name, c) in w["topo"].as_object().cloned().unwrap_or_default() {
        let t = &c["topo"];
        for (label, names) in [("immaterial", true), ("immaterialAny", false)] {
            let got: Vec<usize> = immaterial_edges(t, names);
            if !veq(&json!({ "ok": got }), &json!({ "ok": c[label]["ok"] })) {
                bad.push(format!("{name} {label}: {got:?} vs {}", c[label]));
            }
        }
        let got = shape(seamless(t));
        if !same_result(&got, &c["seamless"]) {
            bad.push(format!("{name} seamless: {got} vs {}", c["seamless"]));
        }
    }
    assert!(bad.is_empty(), "{} differences:\n{}", bad.len(), bad.join("\n"));
}

#[test]
fn same_surface_like_js() {
    let w: Value = serde_json::from_str(ORACLE).unwrap_or(Value::Null);
    let surfs = w["surfs"].as_array().cloned().unwrap_or_default();
    let pairs = w["same"].as_array().cloned().unwrap_or_default();
    assert_eq!(pairs.len(), surfs.len() * surfs.len());
    let mut bad = 0;
    let mut yes = 0;
    for p in &pairs {
        let (i, j) = (p[0].as_u64().unwrap_or(0) as usize, p[1].as_u64().unwrap_or(0) as usize);
        let got = same_surface(&surfs[i], &surfs[j], 1e-9);
        yes += usize::from(got);
        if Some(got) != p[2].as_bool() {
            bad += 1;
        }
    }
    assert_eq!(bad, 0);
    assert!(yes >= 25);
}

#[test]
fn records_like_js() {
    let w: Value = serde_json::from_str(ORACLE).unwrap_or(Value::Null);
    let mut bad = Vec::new();
    for c in w["records"]["curves"].as_array().cloned().unwrap_or_default() {
        let got = shape(cc_curve(&c["rec"]));
        if !same_result(&got, &c["cc"]) {
            bad.push(format!("ccCurve {}: {got} vs {}", c["rec"], c["cc"]));
        }
    }
    for c in w["records"]["smCurves"].as_array().cloned().unwrap_or_default() {
        if !veq(&sm_curve(&c["rec"]), &c["sm"]) {
            bad.push(format!("smCurve {}", c["rec"]));
        }
    }
    for c in w["records"]["surfaces"].as_array().cloned().unwrap_or_default() {
        let got = shape(cc_surface(&c["rec"]));
        if !same_result(&got, &c["cc"]) {
            bad.push(format!("ccSurface {}: {got} vs {}", c["rec"], c["cc"]));
        }
    }
    for c in w["records"]["smSurfaces"].as_array().cloned().unwrap_or_default() {
        if !veq(&sm_surface(&c["rec"]), &c["sm"]) {
            bad.push(format!("smSurface {}", c["rec"]));
        }
    }
    assert!(bad.is_empty(), "{} differences:\n{}", bad.len(), bad.join("\n"));
}

#[test]
fn moved_and_frames_like_js() {
    let w: Value = serde_json::from_str(ORACLE).unwrap_or(Value::Null);
    let mut bad = Vec::new();
    let moved = w["moved"].as_array().cloned().unwrap_or_default();
    assert!(moved.len() >= 40);
    for c in &moved {
        let got = shape(moved_topology(&c["topology"], &c["M"], c["suffix"].as_str().unwrap_or("")));
        if !same_result(&got, &c["r"]) {
            bad.push(format!("moved {} {} '{}': {got} vs {}", c["topo"], c["m"], c["suffix"], c["r"]));
        }
    }
    for c in w["frames"].as_array().cloned().unwrap_or_default() {
        let plain = if c["plain"].is_null() { &w["framesPlain"] } else { &c["plain"] };
        let k = c["k"].as_u64().map_or(usize::MAX, |k| k as usize);
        let k = if c["k"] == json!("sph") { 0 } else { k };
        let got = json!({ "ok": sphere_frames(plain, k) });
        if !veq(&got, &c["r"]) {
            bad.push(format!("sphereFrames {}: {got} vs {}", c["k"], c["r"]));
        }
    }
    assert!(bad.is_empty(), "{} differences:\n{}", bad.len(), bad.iter().take(6).cloned().collect::<Vec<_>>().join("\n"));
}
