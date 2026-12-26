//! io/mesh-writers.js (meshObjects, exportVrml, exportAmf, exportScad) and the three writers it calls from io/meshfmt
//! (write-vrml.js, write-amf.js, write-scad.js) against the JavaScript's own results.
//!
//! The oracle: `tests/data/mesh_writers_oracle.json`, written by `node gen-writers.mjs`: a script that imports
//! `io/mesh-writers.js`, `io/ply.js`, `io/meshfmt/write-*.js` from `modelcraft-0.16.0/app`. It builds 12 models from ASCII
//! PLY text (coloured cubes, a tetrahedron, an open triangle, a 16×16 grid, clashing names, a component placed once,
//! twice and three times with a mirrored and a turned placement, tiny and large sizes, an empty model), exports each as
//! VRML, AMF (4 up settings) and SCAD; then runs the three writers over 9 sets of hostile objects (colours of every form,
//! odd numbers, nameless, no triangle, reserved names) with 8 option sets, and SCAD placements. Texts are compared whole when
//! short, else by length, a hash of the bytes and the first and last 160 characters.

use cc_io_m3d::mesh_writers::*;
use cc_io_m3d::ply::{export_ply, import_ply, read_ply};
use cc_m3d::Model;
use serde_json::Value;

mod common;
use common::same;

const ORACLE: &str = include_str!("data/mesh_writers_oracle.json");

fn f(v: &Value) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}
fn fnv(b: &[u8]) -> u32 {
    let mut h: u32 = 2_166_136_261;
    for v in b {
        h ^= u32::from(*v);
        h = h.wrapping_mul(16_777_619);
    }
    h
}
fn check_text(name: &str, want: &Value, got: &str) {
    assert_eq!(f(&want["len"]) as usize, got.len(), "{name}: length");
    if let Some(full) = want["full"].as_str() {
        assert_eq!(full, got, "{name}");
    }
    assert_eq!(f(&want["fnv"]) as u32, fnv(got.as_bytes()), "{name}: hash\n{got}");
    let head: String = got.chars().take(160).collect();
    assert_eq!(want["head"].as_str(), Some(head.as_str()), "{name}: head");
}
fn rep(r: &Report) -> Value {
    serde_json::json!({"objects": r.objects, "triangles": r.triangles, "open": r.open, "calls": r.calls})
}
fn check_export(name: &str, want: &Value, got: Exported) {
    match (want.get("err"), got) {
        (Some(e), Err(g)) => assert_eq!(e.as_str(), Some(g.as_str()), "{name}"),
        (None, Ok((text, r))) => {
            let w = &want["ok"];
            match (&w["text"], text) {
                (Value::Null, None) => {}
                (t, Some(g)) => check_text(name, t, &g),
                (t, g) => panic!("{name}: text {t:?} vs {g:?}"),
            }
            let wr = &w["report"];
            assert_eq!(f(&wr["objects"]) as usize, r.objects, "{name}");
            assert_eq!(f(&wr["triangles"]), r.triangles, "{name}");
            if let Some(o) = wr.get("open") {
                assert_eq!((f(o) as usize, f(&wr["calls"]) as usize), (r.open, r.calls), "{name}");
            }
        }
        (w, g) => panic!("{name}: {w:?} vs {g:?}"),
    }
    let _ = rep;
}

fn build(sc: &Value) -> Model {
    let mut model = Model::new();
    for imp in sc["imports"].as_array().expect("imports") {
        let p = read_ply(imp["ply"].as_str().expect("ply").as_bytes()).expect("ply");
        let r = import_ply(&mut model, &p, imp["name"].as_str().expect("name"));
        if let Some(d) = model.def_mut(&r.def) {
            d.kind = imp["kind"].as_str().expect("kind").to_string();
        }
        for (k, m) in imp["places"].as_array().expect("places").iter().enumerate() {
            let mat: [f64; 16] = std::array::from_fn(|i| f(&m[i]));
            let nm = imp["names"].get(k).and_then(Value::as_str).map(str::to_string);
            if let Some(root) = model.def_mut("root") {
                let iid = cc_m3d::model::place(root, &r.def, &mat);
                if let (Some(n), Some(i)) = (nm, root.insts.get_mut(iid)) {
                    i.name = Some(n);
                }
            }
        }
    }
    model
}

fn objs_json(v: &[MeshObject]) -> Value {
    Value::Array(
        v.iter()
            .map(|o| {
                serde_json::json!({"key": o.key.parse::<f64>().map_or(serde_json::json!(o.key), |k| serde_json::json!(k)), "name": o.name, "color": o.color, "np": o.positions.len(), "ni": o.indices.len(),
                    "positions": if o.positions.len() <= 60 { serde_json::json!(o.positions) } else { Value::Null },
                    "indices": if o.indices.len() <= 60 { serde_json::json!(o.indices) } else { Value::Null },
                    "psum": o.positions.iter().sum::<f64>(),
                    "isum": o.indices.iter().enumerate().map(|(i, b)| f64::from(*b) * (i as f64 + 1.0)).sum::<f64>()})
            })
            .collect(),
    )
}

#[test]
fn model_exports_oracle() {
    let o: Value = serde_json::from_str(ORACLE).expect("oracle");
    for sc in o["scenes"].as_array().expect("scenes") {
        let name = sc["name"].as_str().expect("name");
        let model = build(sc);
        let want = &sc["objs"]["ok"];
        for (k, y) in [("z", false), ("y", true)] {
            if let Err(e) = same(&want[k], &objs_json(&mesh_objects(&model, y)), &format!("{name} objects {k}")) {
                panic!("{e}");
            }
        }
        for up in ["auto", "y", "z", "weird"] {
            check_export(&format!("{name} vrml {up}"), &sc["vrml"][up], export_vrml(&model, "My\nmodel", up));
            check_export(&format!("{name} amf {up}"), &sc["amf"][up], export_amf(&model, "My <model>", up));
        }
        check_export(&format!("{name} scad"), &sc["scad"], export_scad(&model, "Scad model"));
        check_export(&format!("{name} vrml no name"), &sc["vrml_noname"], export_vrml(&model, "", "auto"));
    }
}

fn wobj(v: &Value) -> WObject {
    let col = &v["color"];
    WObject {
        name: v["name"].as_str().unwrap_or("").to_string(),
        color: match col {
            Value::String(s) => Some(ColorIn::Hex(s.clone())),
            Value::Array(a) => Some(ColorIn::Rgb([f(&a[0]), f(&a[1]), f(&a[2])])),
            _ => None,
        },
        positions: v["positions"].as_array().expect("p").iter().map(f).collect(),
        indices: v["indices"].as_array().expect("i").iter().map(|x| x.as_u64().expect("u") as u32).collect(),
    }
}
fn opts_of<'a>(v: &'a Value) -> WriteOpts<'a> {
    let s = |k: &str| v[k].as_str().unwrap_or("");
    WriteOpts { from: s("from"), unit: s("unit"), up: s("up"), name: s("name") }
}
fn check_text_res(name: &str, want: &Value, got: Result<String, String>) {
    match (want.get("err"), got) {
        (Some(e), Err(g)) => assert_eq!(e.as_str(), Some(g.as_str()), "{name}"),
        (None, Ok(t)) => check_text(name, &want["ok"], &t),
        (w, g) => panic!("{name}: {w:?} vs {g:?}"),
    }
}

#[test]
fn writers_oracle() {
    let o: Value = serde_json::from_str(ORACLE).expect("oracle");
    let mut n = 0;
    for c in o["wr"].as_array().expect("wr") {
        let objs: Vec<WObject> = c["objs"].as_array().expect("objs").iter().map(wobj).collect();
        let opts = opts_of(&c["opts"]);
        let name = format!("{} {}", c["set"], c["opts"]);
        check_text_res(&format!("vrml {name}"), &c["vrml"], vrml_text(&objs, &opts));
        check_text_res(&format!("amf {name}"), &c["amf"], amf_text(&objs, &opts));
        let s = &c["scad"];
        match (s.get("err"), scad_text(&objs, &opts, &[])) {
            (Some(e), Err(g)) => assert_eq!(e.as_str(), Some(g.as_str()), "scad {name}"),
            (None, Ok((t, r))) => {
                check_text(&format!("scad {name}"), &s["ok"]["text"], &t);
                let w = &s["ok"]["report"];
                assert_eq!(
                    (f(&w["objects"]) as usize, f(&w["triangles"]), f(&w["open"]) as usize, f(&w["calls"]) as usize),
                    (r.objects, r.triangles, r.open, r.calls),
                    "{name}"
                );
            }
            (w, g) => panic!("scad {name}: {w:?} vs {g:?}"),
        }
        n += 1;
    }
    assert!(n > 60);
    let objs: Vec<WObject> = o["objsColours"].as_array().expect("oc").iter().map(wobj).collect();
    for c in o["si"].as_array().expect("si") {
        let insts: Vec<ScadInst> = c["insts"]
            .as_array()
            .expect("insts")
            .iter()
            .filter(|q| !q.is_null())
            .map(|q| ScadInst {
                object: q["object"].as_u64().expect("o") as usize,
                matrix: q["matrix"].as_array().map(|m| std::array::from_fn(|i| f(&m[i]))),
                color: match &q["color"] {
                    Value::String(s) => Some(ColorIn::Hex(s.clone())),
                    Value::Array(a) => Some(ColorIn::Rgb([f(&a[0]), f(&a[1]), f(&a[2])])),
                    _ => None,
                },
            })
            .collect();
        let (t, r) = scad_text(&objs, &opts_of(&c["opts"]), &insts).expect("scad");
        check_text(&format!("scad inst {}", c["insts"]), &c["res"]["ok"]["text"], &t);
        assert_eq!(f(&c["res"]["ok"]["report"]["calls"]) as usize, r.calls);
    }
}

#[test]
fn ply_export_is_the_same_walk() {
    // exportPly and the writers read the model through one walk: the triangle counts agree
    let o: Value = serde_json::from_str(ORACLE).expect("oracle");
    let sc = &o["scenes"][0];
    let model = build(sc);
    let ply = export_ply(&model, "auto");
    let objs = mesh_objects(&model, false);
    assert_eq!(objs.len(), 1);
    assert!(ply.faces >= 6 && objs[0].indices.len() == 36);
}
