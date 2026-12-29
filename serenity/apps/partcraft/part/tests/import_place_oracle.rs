//! import-place.js (0.17.0) against the JS: `tests/import_place_oracle.mjs` ran every function under node on good and hostile inputs:
//! `node tests/import_place_oracle.mjs <partcraft-0.17.0>/app > tests/data/import_place_oracle.json`.

mod common;

use cc_part::import_place as ip;
use common::close;
use serde_json::{Value, json};

const DATA: &str = include_str!("data/import_place_oracle.json");

fn v3(v: &Value) -> [f64; 3] {
    [v[0].as_f64().unwrap_or(f64::NAN), v[1].as_f64().unwrap_or(f64::NAN), v[2].as_f64().unwrap_or(f64::NAN)]
}
fn arr(a: &[f64]) -> Value {
    Value::Array(a.iter().map(|x| json!(x)).collect())
}
fn pl(v: &Value) -> Option<ip::Place> {
    ip::Place::from_json(v)
}
fn pl_json(p: &ip::Place) -> Value {
    json!({"r": arr(&p.r), "t": arr(&p.t)})
}

fn run(c: &Value) -> Value {
    let a = &c["args"];
    match c["op"].as_str().unwrap_or("") {
        "clean" => ip::clean_place(a).map_or(Value::Null, |p| pl_json(&p)),
        "zero" => json!(ip::is_zero(pl(a).as_ref())),
        "point" => {
            let p = pl(&a["p"]);
            let q = v3(&a["q"]);
            json!([
                arr(&ip::point(p.as_ref(), q)),
                arr(&ip::direction(p.as_ref(), q)),
                arr(&ip::point(Some(&ip::no_place()), q)),
                arr(&ip::direction(None, q))
            ])
        }
        "maps" => {
            let mut out = Vec::new();
            let ps = [
                json!({"up": "y"}),
                json!({"up": "z"}),
                json!({}),
                json!({"up": "y", "place": ip::clean_place(&json!({"r": [0.8660254037844387, -0.49999999999999994, 0, 0.49999999999999994, 0.8660254037844387, 0, 0, 0, 1], "t": [1, 2, 3]})).map(|p| pl_json(&p)).unwrap_or(Value::Null)}),
                json!({"up": "z", "place": pl_json(&ip::clean_place(&json!({"r": [6.123233995736766e-17, -1, 0, 1, 6.123233995736766e-17, 0, 0, 0, 1], "t": [5, 0, -2]})).expect("place"))}),
                json!({"up": "y", "place": pl_json(&ip::no_place())}),
            ];
            for f in &ps {
                for s in [1.0, 25.4, 0.001] {
                    let m = ip::step_maps(f, s);
                    out.push(arr(&m.at(1.0, 2.0, 3.0)));
                    out.push(arr(&m.dir(1.0, 2.0, 3.0)));
                }
            }
            Value::Array(out)
        }
        "compose" => {
            let (x, y) = (pl(&a["a"]).expect("a"), pl(&a["b"]).expect("b"));
            json!([
                pl_json(&ip::compose(&x, &y)),
                pl_json(&ip::compose(&y, &x)),
                pl_json(&ip::inverse(&x)),
                pl_json(&ip::compose(&x, &ip::inverse(&x))),
                arr(&ip::matrix4(&x)),
                arr(&ip::transpose(&x.r))
            ])
        }
        "uses" => {
            let p1 = json!({"r": [0.8660254037844387, -0.49999999999999994, 0, 0.49999999999999994, 0.8660254037844387, 0, 0, 0, 1], "t": [1, 2, 3]});
            json!([
                ip::uses_import_place(&json!({"features": [{"type": "import", "place": p1}]})),
                ip::uses_import_place(&json!({"features": [{"type": "import", "place": pl_json(&ip::no_place())}]})),
                ip::uses_import_place(&json!({"features": [{"type": "extrude", "place": p1}]})),
                ip::uses_import_place(&json!({})),
                ip::uses_import_place(&json!({"features": [null, {"type": "import"}]}))
            ])
        }
        "move" => {
            let p1 = ip::clean_place(
                &json!({"r": [0.8660254037844387, -0.49999999999999994, 0, 0.49999999999999994, 0.8660254037844387, 0, 0, 0, 1], "t": [1, 2, 3]}),
            );
            let mut x = [1.0f32, 2.0, 3.0, 4.0, 5.0, 6.5];
            ip::move_positions(&mut x, p1.as_ref());
            let mut y = [1.0f32, 2.0, 3.0];
            ip::move_positions(&mut y, Some(&ip::no_place()));
            json!([x.iter().map(|v| f64::from(*v)).collect::<Vec<_>>(), y.iter().map(|v| f64::from(*v)).collect::<Vec<_>>(), true])
        }
        "angles" => {
            let r = ip::from_angles(v3(a));
            json!({"r": arr(&r), "back": arr(&ip::angles_of(&r)), "turnAngle": ip::turn_angle(&r)})
        }
        "typed" => {
            let p = pl(&a["pl"]);
            let pv = v3(&a["pv"]);
            let (m, ang) = ip::typed_of(p.as_ref(), pv);
            let back = ip::from_typed(m, ang, pv);
            json!({"t": {"move": arr(&m), "angles": arr(&ang)}, "back": pl_json(&back)})
        }
        "three" => {
            let f = [v3(&a["f"][0]), v3(&a["f"][1]), v3(&a["f"][2])];
            let t = [v3(&a["t"][0]), v3(&a["t"][1]), v3(&a["t"][2])];
            let r = match ip::three_point(&f, &t) {
                ip::ThreePoint::Failed(w) => json!({"ok": false, "why": w}),
                ip::ThreePoint::Done { place, left } => json!({"ok": true, "place": pl_json(&place), "left": arr(&left)}),
            };
            json!([r, ip::in_line(&f), ip::in_line(&t)])
        }
        "flat" => {
            let p: Vec<f64> =
                a["P"].as_array().map(|x| x.iter().map(|y| f64::from(y.as_f64().unwrap_or(0.0) as f32)).collect()).unwrap_or_default();
            let i: Vec<u32> = a["I"].as_array().map(|x| x.iter().map(|y| y.as_u64().unwrap_or(0) as u32).collect()).unwrap_or_default();
            let angle = a["angle"].as_f64().unwrap_or(3.0);
            match ip::flat_region(&p, &i, a["seed"].as_f64().unwrap_or(f64::NAN), angle) {
                None => Value::Null,
                Some(r) => json!({"tris": r.tris, "o": arr(&r.o), "n": arr(&r.n), "area": r.area, "rms": r.rms, "max": r.max}),
            }
        }
        "onto" => arr(&ip::turn_onto(v3(&a["a"]), v3(&a["b"]))),
        "plane" => {
            let o = &a["opt"];
            let p = ip::onto_plane(
                (v3(&a["area"]["o"]), v3(&a["area"]["n"])),
                (v3(&a["plane"]["o"]), v3(&a["plane"]["n"])),
                o["toward"] == "plane",
                o["flip"] == true,
            );
            pl_json(&p)
        }
        "fit" => {
            let pts: Vec<[f64; 3]> = a.as_array().map(|x| x.iter().map(v3).collect()).unwrap_or_default();
            ip::fit_plane(&pts).map_or(Value::Null, |f| json!({"n": arr(&f.n), "o": arr(&f.o), "maxDist": f.max_dist}))
        }
        other => json!(format!("unknown op {other}")),
    }
}

#[test]
fn import_place_matches_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let cases = root["cases"].as_array().expect("cases");
    let mut bad = Vec::new();
    for (i, c) in cases.iter().enumerate() {
        // a JS TypeError on a malformed argument (a number where an array was read) is not a result to match
        let Some(want) = c["out"].get("ok").cloned() else { continue };
        let got = run(c);
        close(&want, &got, &format!("#{i} {} {}", c["op"], c["name"]), &mut bad);
    }
    assert!(cases.len() > 100, "{} cases", cases.len());
    assert!(bad.is_empty(), "{} differences, first: {:#?}", bad.len(), &bad[..bad.len().min(12)]);
}
