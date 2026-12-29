//! vstyle_view.rs (vstyle-view.js; CadCraft 0.17.0) against the JavaScript. `tests/data/vstyle_view_oracle.json` was made by
//! `node vstyle_view_oracle.mjs > vstyle_view_oracle.json`: the module's own functions run under node with a small stand-in for
//! three.js (a loader hook in the script gives the module its imports and exports its private functions).

use cc_io_cad::vstyle_view::*;
use cc_m3d::def::{Def, Edge, Face};
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/vstyle_view_oracle.json");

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
fn f(v: &Value) -> f64 {
    match v {
        Value::String(s) => s.parse().unwrap_or(f64::NAN),
        v => v.as_f64().unwrap(),
    }
}
fn fs(v: &Value) -> Vec<f64> {
    arr(v).iter().map(f).collect()
}
fn p3(v: &Value) -> [f64; 3] {
    [f(&v[0]), f(&v[1]), f(&v[2])]
}

#[test]
fn dashes_match_the_javascript() {
    for d in arr(&oracle()["dash"]) {
        let pattern = if d["pattern"].is_null() { None } else { Some(fs(&d["pattern"])) };
        same(&json!(screen_dash(pattern.as_deref())), &d["r"], &format!("{}", d["name"]));
    }
}

fn def_of(d: &Value) -> Def {
    let mut def = Def::new("d", "group", "d");
    for v in arr(&d["verts"]) {
        def.verts.set(f(&v[0]), p3(&v[1]));
    }
    for e in arr(&d["edges"]) {
        let o = &e[1];
        def.edges.set(
            f(&e[0]),
            Edge { a: f(&o["a"]), b: f(&o["b"]), soft: o["soft"].as_bool().unwrap(), curve: None, hidden: o["hidden"].as_bool().unwrap() },
        );
    }
    for fc in arr(&d["faces"]) {
        let loops = arr(&fc[1]["loops"]).iter().map(fs).collect();
        def.faces.set(f(&fc[0]), Face { loops, color: None, hidden: false });
    }
    def
}

#[test]
fn edges_match_the_javascript() {
    let o = oracle();
    for c in arr(&o["edges"]) {
        let name = c["name"].as_str().unwrap();
        let info = edge_info(&def_of(&c["def"]));
        let got: Vec<Value> = info
            .iter()
            .map(|e| json!({"a": e.a, "b": e.b, "soft": e.soft, "faces": e.faces.iter().map(|n| json!({"n": n})).collect::<Vec<_>>()}))
            .collect();
        same(&Value::Array(got), &c["info"], name);
        for w in arr(&c["points"]) {
            let want = Want {
                outline: w["w"]["outline"].as_bool().unwrap_or(false),
                creases: w["w"]["creases"].as_bool().unwrap_or(false),
                facets: w["w"]["facets"].as_bool().unwrap_or(false),
            };
            for e in arr(&w["eyes"]) {
                let en = e["name"].as_str().unwrap();
                let eye = |at: [f64; 3], n: [f64; 3]| match en {
                    "allSeen" => true,
                    "zUp" => n[2] > 0.0,
                    "xPlus" => n[0] > 0.0,
                    _ => {
                        let _ = at;
                        false
                    }
                };
                same(&json!(edge_points(&info, want, Some(&eye))), &e["r"], &format!("{name} {} {en}", w["w"]));
            }
        }
    }
}

#[test]
fn eye_and_camera_key_match_the_javascript() {
    let o = oracle();
    for c in arr(&o["eye"]) {
        let m: [f64; 16] = fs(&c["m"]).try_into().unwrap();
        let cam = Cam { persp: c["cam"].get("persp").and_then(Value::as_bool), eye: p3(&c["cam"]["eye"]), target: p3(&c["cam"]["target"]) };
        let test = eye_test(&m, &cam);
        let normals =
            [[0.0, 0.0, 1.0], [0.0, 0.0, -1.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.6, 0.8, 0.0], [1e-10, 0.0, 0.0], [0.0, 0.0, 0.0]];
        let ats = [[0.0, 0.0, 0.0], [5.0, 5.0, 5.0], [-100.0, 3.0, 8.0]];
        let mut got = Vec::new();
        for at in ats {
            for n in normals {
                got.push(json!(test(at, n)));
            }
        }
        assert_eq!(Value::Array(got), c["r"], "{} {}", c["m"], c["cam"]);
    }
    for c in arr(&o["camKey"]) {
        let cam = Cam { persp: c["cam"].get("persp").and_then(Value::as_bool), eye: p3(&c["cam"]["eye"]), target: p3(&c["cam"]["target"]) };
        assert_eq!(cam_key(&cam), c["r"].as_str().unwrap());
    }
}

#[test]
fn buffers_and_materials_match_the_javascript() {
    let o = oracle();
    for m in arr(&o["mesh"]) {
        let (pos, oth, cor) = line_buffers(&fs(&m["pts"]));
        let j = |v: Vec<f32>| json!(v.iter().map(|x| f64::from(*x)).collect::<Vec<_>>());
        same(&j(pos), &m["pos"], "position");
        same(&j(oth), &m["other"], "other");
        same(&j(cor), &m["corner"], "corner");
    }
    for c in arr(&o["lineMat"]) {
        let r = &c["r"];
        let m = line_material(1.5, &fs(&c["pattern"]), c["hidden"].as_bool().unwrap());
        same(&json!(m.dash), &r["dash"], "dash");
        assert_eq!(m.count as f64, f(&r["count"]));
        same(&json!([m.period, m.bias, m.width]), &json!([r["period"], r["bias"], r["width"]]), "numbers");
        assert_eq!(if m.depth_greater { "greater" } else { "lequal" }, r["depth"].as_str().unwrap());
    }
    for c in arr(&o["faceMat"]) {
        let r = &c["r"];
        let style = FaceStyle { opacity: f(&r["opacity"]), light: r["light"].as_bool().unwrap(), faces: r["faces"].as_str().unwrap() };
        let m = face_material(&style, "#abcdef", c["vertex"].as_bool().unwrap());
        let w = &c["m"];
        assert_eq!(if m.lambert { "lambert" } else { "basic" }, w["kind"].as_str().unwrap(), "{c}");
        assert_eq!(m.vertex_colors, w["vertexColors"].as_bool().unwrap());
        assert_eq!(m.transparent, w["transparent"].as_bool().unwrap());
        assert_eq!(m.opacity, f(&w["opacity"]));
        assert_eq!(m.depth_write, w["depthWrite"].as_bool().unwrap());
        assert_eq!(m.color.as_deref(), w["color"].as_str());
        assert_eq!(m.program_key, w["key"].as_str());
        assert_eq!(m.program_key.is_some(), w["compile"].as_bool().unwrap());
    }
}
