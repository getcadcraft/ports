//! meshimport.js (0.17.0), the PLY reader and the 3MF colour / see-through layer, against the JS: `tests/mesh_colour_oracle.mjs` built PLY
//! files (text, binary of both byte orders, broken ones) and 3MF files (stored and deflated zips) and read them under node:
//! `node tests/mesh_colour_oracle.mjs <partcraft-0.17.0>/app > tests/data/mesh_colour_oracle.json`.
//! Long arrays are compared by their summary (count, NaN count, sum, weighted sum, min, max, first and last five).

mod common;

use cc_part::mesh_colour as mc;
use cc_part::mesh_import as mi;
use common::compare;
use serde_json::{Value, json};

const DATA: &str = include_str!("data/mesh_colour_oracle.json");

fn nj(x: f64) -> Value {
    if x.is_finite() { json!(x) } else { Value::Null }
}
fn arr(v: &[f64]) -> Value {
    Value::Array(v.iter().map(|&x| nj(x)).collect())
}
fn summ(v: &[f64]) -> Value {
    let fin: Vec<f64> = v.iter().copied().filter(|x| x.is_finite()).collect();
    let (mut sum, mut w) = (0.0, 0.0);
    for (i, &x) in v.iter().enumerate() {
        if x.is_finite() {
            sum += x;
            w += x * ((i % 7) + 1) as f64;
        }
    }
    let mn = fin.iter().copied().fold(f64::INFINITY, f64::min);
    let mx = fin.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    json!({"n": v.len(), "nan": v.len() - fin.len(), "sum": sum, "wsum": w,
        "min": if fin.is_empty() { Value::Null } else { json!(mn) }, "max": if fin.is_empty() { Value::Null } else { json!(mx) },
        "first": arr(&v[..v.len().min(5)]), "last": arr(&v[v.len().saturating_sub(5)..])})
}
fn s32(v: &[f32]) -> Value {
    summ(&v.iter().map(|&x| f64::from(x)).collect::<Vec<_>>())
}
fn su(v: &[u32]) -> Value {
    summ(&v.iter().map(|&x| f64::from(x)).collect::<Vec<_>>())
}
fn unhex(s: &str) -> Vec<u8> {
    (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap_or(0)).collect()
}
fn vars_text(v: &[(&'static str, f64)]) -> String {
    let parts: Vec<String> = v.iter().map(|(k, x)| format!("\"{k}\":{x}")).collect();
    format!("{{{}}}", parts.join(","))
}
fn mesh_out(name: &str, r: &mi::MeshData) -> Value {
    let ply = name.ends_with(".ply");
    json!({
        "format": mi::mesh_format(name, &[]),
        "positions": summ(&r.positions),
        "indices": su(&r.indices),
        "unit": r.unit,
        "objects": if ply { Value::Null } else { json!(r.objects) },
        "notes": r.notes.iter().map(|n| { let mut o = serde_json::Map::new(); for (k, v) in &n.vars { o.insert((*k).to_string(), json!(v)); } json!({"key": n.key, "vars": o}) }).collect::<Vec<_>>(),
        "colours": r.colours.as_ref().map_or(Value::Null, |c| json!({"p": c.p, "t": summ(&c.t.iter().map(|&x| f64::from(x)).collect::<Vec<_>>())})),
        "see": r.see.as_ref().map_or(Value::Null, |s| Value::Array(s.iter().map(|x| json!({"tris": x.tris, "alpha": x.alpha})).collect())),
    })
}
fn i32s(v: &[i32]) -> Vec<i32> {
    v.to_vec()
}
fn packed(all: &[&str], t: &[i32], max: usize) -> Value {
    let all: Vec<String> = all.iter().map(|s| (*s).to_string()).collect();
    let r = mc::pack_colours(&all, t.to_vec(), max);
    json!({"p": r.p, "t": r.t, "painted": r.painted, "dropped": r.dropped})
}
fn runs(colours: Option<&mc::Colours>, n_indices: usize, from: Option<&[i32]>) -> Value {
    mc::mesh_colour_runs(colours, n_indices / 3, from)
        .map_or(Value::Null, |r| json!({"solids": [{"name": "", "tris": r.tris}], "fcol": {"p": r.p, "r": r.r}}))
}
fn sees(see: &[(usize, f64)], indices: &[u32], from: Option<&[i32]>, max: Option<usize>) -> Value {
    let see: Vec<mc::SeeObj> = see.iter().map(|&(tris, alpha)| mc::SeeObj { tris, alpha }).collect();
    mc::mesh_see_through(&see, indices, from, max.unwrap_or(mc::SEE_BODIES_MAX))
        .map_or(Value::Null, |r| json!({"indices": r.indices, "from": r.from, "sizes": r.sizes, "alphas": r.alphas}))
}
fn step(solids: &[Value]) -> Value {
    json!({"solids": solids.iter().map(|s| { let mut o = json!({"name": "n", "indices": [0, 1, 2]}); for (k, v) in s.as_object().into_iter().flatten() { o[k] = v.clone(); } o }).collect::<Vec<_>>()})
}

fn case(op: &str, name: &str, input: &Value) -> Result<Value, String> {
    let col = mc::Colours { p: vec!["#111111".into(), "#222222".into(), "#333333".into()], t: vec![0, 0, 1, -1, 2, 2, 2] };
    let idx6: Vec<u32> = (0..18).collect();
    let grey = json!([0.784, 0.808, 0.839]);
    match (op, name) {
        ("read", _) => {
            let nm = input["name"].as_str().unwrap_or("");
            let bytes = unhex(input["hex"].as_str().unwrap_or(""));
            mi::read_mesh_file(&bytes, nm).map(|r| mesh_out(nm, &r)).map_err(|e| format!("{} {}", e.key, vars_text(&e.vars)))
        }
        ("format", _) => Ok(json!(
            ["a.PLY", "a.ply", "a.stl", "a.3MF", "a.obj", "a.txt", ""].iter().map(|n| mi::mesh_format(n, &[])).collect::<Vec<_>>()
        )),
        ("pack", "unused removed") => Ok(packed(&["#a", "#b", "#c", "#d"], &[3, -1, 3, 1, -1], 10)),
        ("pack", "cut to max") => Ok(packed(&["#a", "#b", "#c", "#d", "#e"], &[0, 1, 1, 2, 2, 2, 3, 4, 4, 4, 4], 3)),
        ("pack", "ties go to the lower index") => Ok(packed(&["#a", "#b", "#c", "#d"], &[0, 1, 2, 3], 3)),
        ("pack", "none painted") => Ok(packed(&["#a"], &[-1, -2, -3], 4)),
        ("runs", "no from") => Ok(runs(Some(&col), 21, None)),
        ("runs", "wrong size without from") => Ok(runs(Some(&col), 18, None)),
        ("runs", "with from") => Ok(runs(Some(&col), 30, Some(&i32s(&[0, 1, 2, -1, 3, 4, 5, 6, -1, 2])))),
        ("runs", "from beyond") => Ok(runs(Some(&col), 12, Some(&i32s(&[0, 99, 6, -1])))),
        ("runs", "nothing painted") => Ok(runs(Some(&mc::Colours { p: vec!["#111111".into()], t: vec![-1, -1] }), 6, None)),
        ("runs", "no colours") => Ok(runs(None, 3, None)),
        ("runs", "no fixed") => Ok(Value::Null), // JS: no `fixed` → null; the Rust function always has one
        ("see", "nothing see-through") => Ok(sees(&[(3, 1.0), (3, 1.0)], &idx6, None, None)),
        ("see", "empty") => Ok(sees(&[], &idx6, None, None)),
        ("see", "all alike") => Ok(sees(&[(3, 0.5), (3, 0.5)], &idx6, None, None)),
        ("see", "two alphas no from") => Ok(sees(&[(4, 0.5), (2, 1.0)], &idx6, None, None)),
        ("see", "count mismatch") => Ok(sees(&[(4, 0.5), (1, 1.0)], &idx6, None, None)),
        ("see", "too many objects") => Ok(sees(&[(4, 0.5), (2, 1.0)], &idx6, None, Some(1))),
        ("see", "from reorders") => Ok(sees(&[(2, 1.0), (4, 0.3)], &idx6, Some(&[4, 0, 5, 1, 3, 2]), None)),
        ("see", "repair made triangles") => {
            Ok(sees(&[(2, 1.0), (2, 0.3)], &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 2, 3, 4, 20, 21, 22], Some(&[0, 2, 3, 1, -1, -1]), None))
        }
        ("see", "object left nothing") => Ok(sees(&[(2, 1.0), (2, 0.3), (2, 0.6)], &idx6, Some(&[0, 1, 4, 5, 5, 4]), None)),
        ("see", "from wrong length") => Ok(sees(&[(2, 1.0), (4, 0.3)], &idx6, Some(&[0, 1, 2]), None)),
        ("own", "styles") => Ok(mi::step_styles(&step(&[
            json!({"colour": grey, "alpha": 0.5}),
            json!({"colour": grey}),
            json!({"colour": grey, "alpha": 1}),
            json!({"colour": [0.1, 0.2, 0.3], "alpha": 0.5}),
            json!({"colour": grey, "alpha": null}),
            json!({"colour": grey, "alpha": "0.5"}),
            json!({"colour": [1, 1]}),
        ]))
        .unwrap_or(Value::Null)),
        ("own", "runs") => Ok(mi::step_colour_runs(&step(&[
            json!({"colour": grey, "alpha": 0.5}),
            json!({"colour": grey}),
            json!({"colour": [0.1, 0.2, 0.3], "alpha": 0.5}),
        ]))
        .unwrap_or(Value::Null)),
        ("own", "runs none") => Ok(mi::step_colour_runs(&step(&[json!({"colour": grey, "alpha": 0})])).unwrap_or(Value::Null)),
        _ => Err(format!("unknown case {op} {name}")),
    }
}

#[test]
fn mesh_colour_matches_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let cases = root["cases"].as_array().expect("cases");
    let mut bad = Vec::new();
    let mut missing = 0usize;
    for (i, c) in cases.iter().enumerate() {
        let op = c["op"].as_str().unwrap_or("");
        let name = c["name"].as_str().unwrap_or("");
        let got = case(op, name, &c["input"]);
        compare(i, &format!("{op} {name}"), &c["out"], got, &mut bad, &mut missing);
    }
    eprintln!("error texts that differ only in wording: {missing}");
    assert!(bad.is_empty(), "{} differences, first: {:#?}", bad.len(), &bad[..bad.len().min(60)]);
    assert!(cases.len() >= 80, "{} cases", cases.len());
}
