//! hardware-mesh.js (0.17.0) triangle-list helpers and magnet-shape.js hexagon helpers against the JS: `node tests/hardware_mesh_oracle.mjs <partcraft-0.17.0>/app > tests/data/hardware_mesh_oracle.json`;
//! every case is replayed here and compared (floats at 1e-9, texts, flags and lists exactly).

use cc_part::hardware_mesh_rows as w;
use cc_part::jv;
use serde_json::{Value, json};

const DATA: &str = include_str!("data/hardware_mesh_oracle.json");

fn close(a: &Value, c: &Value, path: &str, bad: &mut Vec<String>) {
    match (a, c) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap_or(f64::NAN), y.as_f64().unwrap_or(f64::NAN));
            if (x - y).abs() > 1e-9 * 1.0_f64.max(x.abs()).max(y.abs()) {
                bad.push(format!("{path}: {x} != {y}"));
            }
        }
        (Value::Array(x), Value::Array(y)) => {
            if x.len() != y.len() {
                bad.push(format!("{path}: length {} != {}", x.len(), y.len()));
                return;
            }
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                close(p, q, &format!("{path}[{i}]"), bad);
            }
        }
        (Value::Object(x), Value::Object(y)) => {
            for (k, v) in x {
                match y.get(k) {
                    Some(o) => close(v, o, &format!("{path}.{k}"), bad),
                    None => bad.push(format!("{path}.{k}: missing in the Rust answer")),
                }
            }
            for k in y.keys() {
                if !x.contains_key(k) {
                    bad.push(format!("{path}.{k}: extra in the Rust answer"));
                }
            }
        }
        _ => {
            if a != c {
                bad.push(format!("{path}: {a} != {c}"));
            }
        }
    }
}
fn plain(v: &Value) -> Value {
    match v {
        Value::String(_) if jv::nonfinite(v).is_some() => Value::Null,
        Value::Array(a) => Value::Array(a.iter().map(plain).collect()),
        Value::Object(o) => Value::Object(o.iter().map(|(k, x)| (k.clone(), plain(x))).collect()),
        other => other.clone(),
    }
}
fn f(v: Option<&Value>) -> f64 {
    match v {
        Some(Value::Null) | None => f64::NAN,
        Some(x) => jv::as_num(Some(x)).unwrap_or(f64::NAN),
    }
}
fn nums(v: Option<&Value>) -> Vec<f64> {
    jv::arr(v).iter().map(|x| f(Some(x))).collect()
}
fn idx(v: Option<&Value>) -> Vec<usize> {
    jv::arr(v).iter().map(|x| x.as_u64().unwrap_or(0) as usize).collect()
}
fn v3(v: Option<&Value>) -> [f64; 3] {
    let a = nums(v);
    [a.first().copied().unwrap_or(f64::NAN), a.get(1).copied().unwrap_or(f64::NAN), a.get(2).copied().unwrap_or(f64::NAN)]
}
/// A number the way the oracle saved it: Infinity as text.
fn out(x: f64) -> Value {
    if x == f64::INFINITY { json!("Infinity") } else { jv::num(x) }
}
fn r(a: &[f64]) -> Value {
    Value::Array(a.iter().map(|x| jv::num(*x)).collect())
}
fn solid(m: &Value, np: usize) -> w::SolidMesh {
    let p = nums(m.get("P"));
    let mut vp: Vec<f32> = Vec::new();
    for i in (0..p.len()).step_by(3) {
        vp.extend([p[i] as f32, p[i + 1] as f32, p[i + 2] as f32]);
        for k in 3..np {
            vp.push((100 + i + k) as f32);
        }
    }
    w::SolidMesh { num_prop: np, vert_properties: vp, tri_verts: idx(m.get("I")).iter().map(|x| *x as u32).collect() }
}
fn geo(g: &Value) -> w::PocketG {
    let n = |k: &str| f(g.get(k));
    w::PocketG {
        hex: g.get("shape").and_then(Value::as_str) == Some("hex"),
        pocket: n("pocket"),
        well: n("well"),
        well_h: n("wellH"),
        top: n("top"),
        seat: n("seat"),
        depth: n("depth"),
        turn: n("turn"),
    }
}
fn run(op: &str, a: &Value, meshes: &Value) -> Result<Value, String> {
    let g = |k: &str| a.get(k);
    let mesh = || {
        let m = meshes.get(g("mesh").and_then(Value::as_str).unwrap_or("")).cloned().unwrap_or(Value::Null);
        (nums(m.get("P")), idx(m.get("I")))
    };
    Ok(match op {
        "hexOutline" => Value::Array(w::hex_outline(f(g("size")), f(g("turn"))).iter().map(|p| r(p)).collect()),
        "cornerRadius" => jv::num(w::corner_radius(f(g("size")), g("hex") == Some(&json!(true)))),
        "hexReach" => jv::num(w::hex_reach(f(g("size")), f(g("turn")), f(g("a")))),
        "hexRays" => Value::Array(
            w::hex_rays(f(g("size")), f(g("turn")), 12, 24).iter().map(|q| json!({"x": q.x, "y": q.y, "dx": q.dx, "dy": q.dy})).collect(),
        ),
        "castWall" => {
            let (p, i) = mesh();
            let list: Vec<usize> = (0..i.len()).step_by(3).collect();
            out(w::cast_wall(&p, &i, f(g("s")), &list, v3(g("o")), v3(g("dir"))))
        }
        "castWallList" => {
            let (p, i) = mesh();
            out(w::cast_wall(&p, &i, 1.0, &idx(g("list")), v3(g("o")), v3(g("dir"))))
        }
        "pocketWalls" => {
            let (p, i) = mesh();
            let (beside, under) = w::pocket_walls(&p, &i, &geo(g("g").unwrap_or(&Value::Null)), f(g("s")));
            json!({"beside": out(beside), "under": out(under)})
        }
        "sideBySide" => {
            let np = g("np").and_then(Value::as_u64).unwrap_or(3) as usize;
            let list: Vec<w::SolidMesh> = jv::arr(g("list")).iter().map(|m| solid(m, np)).collect();
            let (p, i) = w::side_by_side(&list);
            json!({"numProp": 3, "P": r(&p.iter().map(|x| f64::from(*x)).collect::<Vec<_>>()), "I": i})
        }
        "facedSideBySide" => {
            let np = g("np").and_then(Value::as_u64).unwrap_or(3) as usize;
            let list: Vec<w::SolidMesh> = jv::arr(g("list")).iter().map(|m| solid(m, np)).collect();
            let names: Vec<String> = jv::arr(g("names")).iter().map(|x| x.as_str().unwrap_or("").to_string()).collect();
            let fd = w::faced_side_by_side(&list, &names);
            json!({"P": r(&fd.positions.iter().map(|x| f64::from(*x)).collect::<Vec<_>>()), "I": fd.tri_verts, "face": fd.face, "surfs": fd.surfs, "oid": 42, "run": [0, fd.tri_verts.len()], "runOriginalID": [42]})
        }
        other => return Err(format!("op not handled: {other}")),
    })
}

#[test]
fn hardware_mesh_helpers_match_the_js_under_node() {
    let data: Value = serde_json::from_str(DATA).expect("the oracle file parses");
    let cases = data["cases"].as_array().cloned().unwrap_or_default();
    assert!(cases.len() > 900, "{} cases", cases.len());
    let mut bad: Vec<String> = Vec::new();
    for (i, c) in cases.iter().enumerate() {
        let op = c["op"].as_str().unwrap_or("");
        let args = c["args"].clone();
        let label = format!("#{i} {op} {}", args.to_string().chars().take(120).collect::<String>());
        let got = run(op, &args, &data["meshes"]);
        match (c["out"].get("ok"), c["out"].get("err")) {
            (Some(want), _) => match got {
                Ok(g) => close(want, &plain(&g), &label, &mut bad),
                Err(e) => bad.push(format!("{label}: the JS answered, the Rust refused: {e}")),
            },
            (None, Some(e)) => match got {
                Err(g) if Some(g.as_str()) == e.as_str() => {}
                Err(g) => bad.push(format!("{label}: error text {g:?} != {e}")),
                Ok(g) => bad.push(format!("{label}: the JS refused ({e}), the Rust answered {g}")),
            },
            _ => bad.push(format!("{label}: no answer in the oracle")),
        }
    }
    assert!(
        bad.is_empty(),
        "{} of {} cases differ; first ones:\n{}",
        bad.len(),
        cases.len(),
        bad.iter().take(40).cloned().collect::<Vec<_>>().join("\n")
    );
}
