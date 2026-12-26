//! Helpers the oracle tests share: the JavaScript side (`node`, see each test's comment) writes summaries of what its
//! readers made; these build the same summaries from the Rust results and compare them (floats to 1e-9, relative).
#![allow(dead_code)]

use cc_m3d::Model;
use cc_m3d::mesh_ws::Mesh;
use serde_json::{Map, Value, json};

pub fn unhex(s: &str) -> Vec<u8> {
    (0..s.len() / 2).map(|i| u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).expect("hex")).collect()
}

/// `sum(a)`, `wsum(a)` (index % 97 + 1 weights) and the first and last six, as the JS harness writes them.
pub fn arr<T: Copy + Into<f64>>(a: &[T]) -> Value {
    let v: Vec<f64> = a.iter().map(|x| (*x).into()).collect();
    arr64(&v)
}
pub fn arr64(a: &[f64]) -> Value {
    let sum: f64 = a.iter().sum();
    let wsum: f64 = a.iter().enumerate().map(|(i, x)| x * ((i % 97) + 1) as f64).sum();
    let first: Vec<f64> = a.iter().take(6).copied().collect();
    let last: Vec<f64> = a.iter().skip(a.len().saturating_sub(6)).copied().collect();
    json!({"len": a.len(), "sum": sum, "wsum": wsum, "first": first, "last": last})
}
pub fn opt_arr<T: Copy + Into<f64>>(a: &Option<Vec<T>>) -> Value {
    a.as_ref().map_or(Value::Null, |v| arr(v))
}
pub fn fnv(ints: &[u32]) -> u32 {
    let mut h: u32 = 2166136261;
    for v in ints {
        h ^= *v;
        h = h.wrapping_mul(16777619);
    }
    h
}

pub fn mesh_summary(mesh: &Mesh) -> Value {
    let mut ints: Vec<u32> = Vec::new();
    let mut live = 0usize;
    for f in 0..mesh.nf as i32 {
        if mesh.face_dead(f) {
            continue;
        }
        live += 1;
        let cs = mesh.face_corners(f);
        ints.push(cs.len() as u32);
        for h in &cs {
            ints.push(mesh.half_edge_vertex(*h) as u32);
        }
        ints.push(mesh.face_mat_index(f) as u32);
    }
    let sharp = (0..mesh.nh as i32).filter(|h| mesh.half_edge_flag(*h) & 8 != 0).count();
    let mut p: Vec<f64> = Vec::new();
    for v in 0..mesh.nv as i32 {
        p.extend_from_slice(&mesh.pos(v));
    }
    let sum: f64 = p.iter().sum();
    let wsum: f64 = p.iter().enumerate().map(|(i, x)| x * ((i % 97) + 1) as f64).sum();
    let mut attrs = Map::new();
    for n in mesh.attr_names() {
        let a = mesh.attr_array(&n).unwrap_or(&[]);
        let s: f64 = a.iter().sum();
        let w: f64 = a.iter().enumerate().map(|(i, x)| x * ((i % 97) + 1) as f64).sum();
        attrs.insert(n, json!({"sum": s, "wsum": w}));
    }
    json!({"nv": mesh.vertex_count(), "nf": live, "nh": mesh.nh, "psum": sum, "pwsum": wsum, "fhash": fnv(&ints),
        "paints": mesh.paints, "sharp": sharp, "attrs": attrs})
}

/// `modelSummary(model, r)`: the group's name and what it places.
pub fn model_summary(model: &Model, def: &str) -> Value {
    let d = model.def(def).expect("def");
    let mut insts = Vec::new();
    for (_, i) in d.insts.iter() {
        let sd = model.def(&i.def).expect("sub");
        insts.push(json!({"name": sd.name, "kind": sd.kind, "mesh": sd.mesh.as_ref().map_or(Value::Null, mesh_summary)}));
    }
    json!({"name": d.name, "insts": insts})
}

pub fn same(a: &Value, b: &Value, path: &str) -> Result<(), String> {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap_or(f64::NAN), y.as_f64().unwrap_or(f64::NAN));
            if x == y || (x - y).abs() <= 1e-9 * (1.0 + x.abs().max(y.abs())) { Ok(()) } else { Err(format!("{path}: {x} vs {y}")) }
        }
        (Value::Array(x), Value::Array(y)) => {
            if x.len() != y.len() {
                return Err(format!("{path}: length {} vs {}", x.len(), y.len()));
            }
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                same(p, q, &format!("{path}[{i}]"))?;
            }
            Ok(())
        }
        (Value::Object(x), Value::Object(y)) => {
            for (k, v) in x {
                match y.get(k) {
                    Some(w) => same(v, w, &format!("{path}.{k}"))?,
                    None => return Err(format!("{path}: key {k} only in expected")),
                }
            }
            for k in y.keys() {
                if !x.contains_key(k) {
                    return Err(format!("{path}: key {k} only in result"));
                }
            }
            Ok(())
        }
        _ => {
            if a == b {
                Ok(())
            } else {
                Err(format!("{path}: {a} vs {b}"))
            }
        }
    }
}

/// `{ok: v}` / `{err: message}` as the JS harness's `runCase` writes it.
pub fn wrap<E: std::fmt::Display>(r: Result<Value, E>) -> Value {
    match r {
        Ok(v) => json!({"ok": v}),
        Err(e) => json!({"err": e.to_string()}),
    }
}

use cc_io_m3d::view_svg::{FacePath, ObjFaces, ObjLines, Pen};

pub fn num_of(v: &Value) -> f64 {
    match v {
        Value::String(s) if s == "__NaN" => f64::NAN,
        _ => v.as_f64().unwrap_or(f64::NAN),
    }
}
fn pen_from(v: &Value) -> Pen {
    Pen { w: num_of(&v["w"]), style: v["style"].as_str().expect("s").into(), color: v["color"].as_str().expect("c").into() }
}
pub fn loops2(v: &Value) -> Vec<Vec<[f64; 2]>> {
    v.as_array().expect("loops").iter().map(|l| l.as_array().expect("l").iter().map(|p| [num_of(&p[0]), num_of(&p[1])]).collect()).collect()
}
fn segs_from(v: &Value) -> Vec<[f64; 4]> {
    v.as_array().expect("segs").iter().map(|s| [num_of(&s[0]), num_of(&s[1]), num_of(&s[2]), num_of(&s[3])]).collect()
}
fn objfaces_from(v: &Value) -> Vec<ObjFaces> {
    v.as_array()
        .expect("g")
        .iter()
        .map(|g| ObjFaces {
            obj: num_of(&g["obj"]),
            name: g["name"].as_str().expect("n").into(),
            paths: g["paths"]
                .as_array()
                .expect("paths")
                .iter()
                .map(|p| FacePath { loops: loops2(&p["loops"]), color: p["color"].as_str().expect("c").into() })
                .collect(),
            kind: g["kind"].as_str().map(str::to_string),
            hatch_color: g["hatchColor"].as_str().map(str::to_string),
            hatch: g.get("hatch").map_or(Vec::new(), segs_from),
        })
        .collect()
}
fn objlines_from(v: &Value) -> Vec<ObjLines> {
    v.as_array()
        .expect("l")
        .iter()
        .map(|g| ObjLines { obj: num_of(&g["obj"]), name: g["name"].as_str().expect("n").into(), segs: segs_from(&g["segs"]) })
        .collect()
}

/// A drawing (view-svg.js's `drawing`) from the JSON the oracle scripts write (non-finite numbers are the text `__NaN`).
pub fn drawing_from(d: &Value) -> cc_io_m3d::view_svg::Drawing {
    use cc_io_m3d::view_svg::*;
    let l = &d["labels"];
    let s = |k: &str| l[k].as_str().expect("label").to_string();
    Drawing {
        scale: d.get("scale").map_or(0.0, num_of),
        width: num_of(&d["width"]),
        height: num_of(&d["height"]),
        labels: Labels {
            ground: s("ground"),
            faces: s("faces"),
            fill: s("fill"),
            edges: s("edges"),
            outline: s("outline"),
            cut: s("cut"),
            hidden: s("hidden"),
        },
        pens: Pens {
            fill_color: d["pens"]["fill"]["color"].as_str().expect("fc").into(),
            crease: pen_from(&d["pens"]["crease"]),
            outline: pen_from(&d["pens"]["outline"]),
            cut: pen_from(&d["pens"]["cut"]),
            hidden: pen_from(&d["pens"]["hidden"]),
        },
        shadows: d["shadows"]
            .as_array()
            .expect("sh")
            .iter()
            .map(|g| Shadow { obj: num_of(&g["obj"]), name: g["name"].as_str().expect("n").into(), loops: loops2(&g["loops"]) })
            .collect(),
        shadow_opacity: num_of(&d["shadowOpacity"]),
        faces: objfaces_from(&d["faces"]),
        fills: objfaces_from(&d["fills"]),
        crease: objlines_from(&d["lines"]["crease"]),
        outline: objlines_from(&d["lines"]["outline"]),
        cut: objlines_from(&d["lines"]["cut"]),
        hidden: objlines_from(&d["lines"]["hidden"]),
    }
}
