//! rim-round.js (0.17.0) against the JS: `node tests/rim_round_oracle.mjs <partcraft-0.17.0>/app > tests/data/rim_round_oracle.json`
//! ran rimKind, rimShape (full and partial rims of revolved bodies), rimSection, rimArc and sweptSection under node. Both sides cut
//! the end faces of a swept section with the same fan.

mod common;

use cc_part::rim_round as rr;
use common::{close, plain};
use serde_json::{Value, json};

const DATA: &str = include_str!("data/rim_round_oracle.json");

fn nums(x: &Value) -> Vec<f64> {
    x.as_array().map(|a| a.iter().map(|v| v.as_f64().unwrap_or(f64::NAN)).collect()).unwrap_or_default()
}
fn with_body<T>(b: &Value, f: impl FnOnce(&rr::RimBody) -> T) -> T {
    let pos = nums(&b["mesh"]["positions"]);
    let idx: Vec<u32> = nums(&b["mesh"]["indices"]).iter().map(|&x| x as u32).collect();
    let tf: Vec<i32> = nums(&b["triFace"]).iter().map(|&x| x as i32).collect();
    let faces: Vec<Value> = b["faces"].as_array().cloned().unwrap_or_default();
    f(&rr::RimBody { positions: &pos, indices: &idx, tri_face: &tf, faces: &faces })
}
fn opt(x: Option<rr::RimKind>) -> Value {
    x.map_or(Value::Null, |k| k.to_json())
}
fn nn(v: &Value) -> Option<&Value> {
    if v.is_null() { None } else { Some(v) }
}
fn fan(loops: &[Vec<[f64; 2]>]) -> Vec<[usize; 3]> {
    let n = loops[0].len();
    (1..n.saturating_sub(1)).map(|i| [0, i, i + 1]).collect()
}
fn pairs(x: &[[f64; 2]]) -> Value {
    json!(x)
}
fn pairs_of(x: &Value) -> Vec<[f64; 2]> {
    x.as_array()
        .map(|a| a.iter().map(|p| [p[0].as_f64().unwrap_or(f64::NAN), p[1].as_f64().unwrap_or(f64::NAN)]).collect())
        .unwrap_or_default()
}

fn run(c: &Value) -> Value {
    let a = &c["input"];
    match c["op"].as_str().unwrap_or("") {
        "kind" if c["name"] == "not round" => {
            let th_faces = json!([{"type": "plane", "n": [0, 0, 1], "o": [0, 0, 10]}]);
            json!([
                opt(rr::rim_kind(&json!({"type": "line"}), None, None)),
                opt(rr::rim_kind(&json!({"type": "circle", "circ": {"c": [0, 0, 10], "r": 5}}), th_faces.get(0), None)),
                opt(rr::rim_kind(&json!({"type": "curve"}), Some(&json!({"type": "plane"})), Some(&json!({"type": "cylinder"})))),
                opt(rr::rim_kind(
                    &json!({"type": "circle"}),
                    Some(&json!({"type": "plane", "n": [0, 0, 1], "o": [0, 0, 10]})),
                    Some(&json!({"type": "cylinder", "axis": {"o": [0, 0, 0], "d": [0, 0, 1]}, "r": 5}))
                ))
            ])
        }
        "kind" if a.get("f").is_some() => {
            let (e, f) = (&a["e"], &a["f"]);
            let mut e1 = e.clone();
            let mut set = |k: &str, v: Value| {
                e1 = e.clone();
                e1[k] = v;
                e1.clone()
            };
            let mut f0 = f[0].clone();
            f0["n"] = json!([0, 0.1, 1]);
            json!([
                opt(rr::rim_kind(&set("circ", json!({"c": [1, 0, 10], "r": 5})), Some(&f[0]), Some(&f[1]))),
                opt(rr::rim_kind(&set("circ", json!({"c": [0, 0, 11], "r": 5})), Some(&f[0]), Some(&f[1]))),
                opt(rr::rim_kind(&set("circ", json!({"c": [0, 0, 10], "r": 6})), Some(&f[0]), Some(&f[1]))),
                opt(rr::rim_kind(e, Some(&f0), Some(&f[1]))),
                opt(rr::rim_kind(&set("b", json!([0, 5, 10])), Some(&f[0]), Some(&f[1]))),
                opt(rr::rim_kind(&set("len", json!(10)), Some(&f[0]), Some(&f[1]))),
                opt(rr::rim_kind(&set("type", json!("curve")), Some(&f[0]), Some(&f[1])))
            ])
        }
        "kind" => json!([opt(rr::rim_kind(&a["e"], nn(&a["fa"]), nn(&a["fb"]))), opt(rr::rim_kind(&a["e"], nn(&a["fb"]), nn(&a["fa"])))]),
        "shape" if c["name"] == "unreadable" => {
            let rim = rr::rim_kind(&a["e"], a["f"].get(0), a["f"].get(1)).expect("rim");
            let b = &a["B"];
            let e = &a["e"];
            let renamed = |all: bool| {
                let mut b2 = b.clone();
                if let Some(fs) = b2["faces"].as_array_mut() {
                    for (i, f) in fs.iter_mut().enumerate() {
                        if all {
                            f["name"] = json!("zz");
                        } else if i == 1 {
                            f["name"] = json!("other");
                        }
                    }
                }
                b2
            };
            let mut b_none = b.clone();
            b_none["triFace"] = Value::Array(vec![json!(-1); b["triFace"].as_array().map_or(0, Vec::len)]);
            let one = |bb: &Value| with_body(bb, |body| rr::rim_shape(body, e, &rim, 24.0, false)).map_or(Value::Null, |s| s.to_json());
            json!([one(&renamed(true)), one(&b_none), one(&renamed(false))])
        }
        "shape" => {
            let rim = rr::rim_kind(&a["e"], nn(&a["fa"]), nn(&a["fb"])).expect("rim");
            let seg = a["seg"].as_f64().unwrap_or(24.0);
            match with_body(&a["B"], |body| rr::rim_shape(body, &a["e"], &rim, seg, false)) {
                Some(sh) => {
                    json!({"sh": sh.to_json(), "section": pairs(&rr::rim_section(&sh, 2.0, 3.0, &rr::rim_arc(&sh, 2.0, seg), seg)), "arc": pairs(&rr::rim_arc(&sh, 1.5, seg)),
                    "plain": pairs(&rr::rim_section(&sh, 1.0, 1.0, &[], seg))})
                }
                None => json!({"sh": null, "section": null, "arc": null, "plain": null}),
            }
        }
        "arc" => {
            let rim = rr::rim_kind(&a["e"], nn(&a["fa"]), nn(&a["fb"])).expect("rim");
            let seg = a["seg"].as_f64().unwrap_or(24.0);
            let rimj = rim.to_json();
            match with_body(&a["B"], |body| rr::rim_shape(body, &a["e"], &rim, seg, true)) {
                None => json!({"rim": rimj, "sh": null}),
                Some(sh) => {
                    let profile = rr::rim_section(&sh, 2.0, 3.0, &rr::rim_arc(&sh, 2.0, seg), seg);
                    let g = rr::swept_section(&sh, &profile, &fan);
                    json!({"rim": rimj, "sh": sh.to_json(), "profile": pairs(&profile), "verts": g.vert_properties.iter().map(|x| f64::from(*x)).collect::<Vec<_>>(), "tris": g.tri_verts})
                }
            }
        }
        other => json!(format!("unknown op {other}")),
    }
}

#[test]
fn rim_round_matches_the_js() {
    let _ = pairs_of(&Value::Null);
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let cases = root["cases"].as_array().expect("cases");
    let mut bad = Vec::new();
    for (i, c) in cases.iter().enumerate() {
        let name = format!("#{i} {} {}", c["op"], c["name"]);
        let Some(want) = c["out"].get("ok") else {
            bad.push(format!("{name}: the JS threw {}", c["out"]["err"]));
            continue;
        };
        close(want, &plain(&run(c)), &name, &mut bad);
    }
    assert!(cases.len() >= 39, "{} cases", cases.len());
    assert!(bad.is_empty(), "{} differences, first: {:#?}", bad.len(), &bad[..bad.len().min(12)]);
}
