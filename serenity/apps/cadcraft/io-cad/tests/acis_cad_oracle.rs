//! acis_cad.rs (acis-cad.js; CadCraft 0.17.0) against the JavaScript. `tests/data/acis_cad_oracle.json` was made by
//! `node acis_cad_oracle.mjs > acis_cad_oracle.json` (keptFromDwg / keptFromDxf over solids, surfaces, meshes, blocks, paper
//! space, ACDSDATA and hostile entries; cleanSolids; placedSolids over nested, mirrored, hidden and self-holding blocks;
//! solidMeshes with a stand-in ACIS reader; solidShown; itemsForDwg).

use cc_cad::doc::Layer;
use cc_io_cad::acis_cad::*;
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/acis_cad_oracle.json");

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
fn color_of(e: &Value) -> Value {
    match e.get("type").and_then(Value::as_str) {
        Some("REGION") => json!("bad"),
        Some("3DSOLID") => json!(300),
        Some("BODY") => json!("#AbCdEf"),
        Some("PLANESURFACE") => json!(256),
        Some("SURFACE") => json!(3.5),
        _ => Value::Null,
    }
}

#[test]
fn dwg_items_match_the_javascript() {
    let o = oracle();
    let d = &o["dwg"];
    let ents = arr(&d["in"]);
    let mut used = Vec::new();
    let got = kept_from_dwg(ents, &color_of, Some(&mut used));
    same(&Value::Array(got), &d["kept"], "kept");
    same(&json!(used), &d["used"], "used");
}

fn kept_json(k: &DxfKept) -> Value {
    json!({"kept": k.kept, "blocks": {"$map": k.blocks.iter().map(|(n, l)| json!([n, l])).collect::<Vec<_>>()}, "inBlocks": k.in_blocks})
}

#[test]
fn dxf_items_match_the_javascript() {
    let o = oracle();
    for key in ["dxf", "dxf2", "dxf3"] {
        let pairs: Vec<(i64, String)> =
            arr(&o[key]["in"]).iter().map(|p| (p[0].as_i64().unwrap(), p[1].as_str().unwrap().to_string())).collect();
        same(&kept_json(&kept_from_dxf(&pairs)), &o[key]["r"], key);
    }
}

#[test]
fn clean_solids_matches_the_javascript() {
    let o = oracle();
    let c = &o["clean"];
    same(&Value::Array(clean_solids(&c["in"])), &c["r"], "clean");
    for v in [json!(null), json!({}), json!("x")] {
        assert!(clean_solids(&v).is_empty());
    }
}

fn placed_json(p: &[PlacedSolid]) -> Value {
    Value::Array(
        p.iter()
            .map(|x| {
                json!({"s": x.s["acis"]["data"], "at": x.at.map(|a| json!({"m": a.m, "z": a.z, "zs": a.zs})), "layer": x.layer, "layers": x.layers, "color": x.color, "colorLayer": x.color_layer})
            })
            .collect(),
    )
}

#[test]
fn placed_solids_match_the_javascript() {
    let o = oracle();
    let pl = &o["placed"];
    let (solids, blocks, ents) = (arr(&pl["solids"]), arr(&pl["blocks"]), arr(&pl["ents"]));
    same(&placed_json(&placed_solids(solids, blocks, ents, None)), &pl["r"], "placed");
    let hide = |e: &Value| matches!(e.get("id").and_then(Value::as_f64), Some(1.0) | Some(3.0));
    same(&placed_json(&placed_solids(solids, blocks, ents, Some(&hide))), &o["placedHidden"], "hidden");
    let empty_block = [json!({"name": "Z", "entities": [], "solids": []})];
    assert_eq!(placed_solids(&[], &empty_block, ents, None).len() as f64, o["placedNone"][0].as_f64().unwrap());
    assert_eq!(placed_solids(&[], &[], &[], None).len() as f64, 0.0);
}

struct Fake;
impl AcisReader for Fake {
    fn read_acis(&self, acis: &Value) -> Reading {
        let data = acis["data"].as_str().unwrap_or("");
        let body = Body {
            positions: vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 1.0, 0.5, 0.0, 1.0, 1.0],
            triangles: vec![0, 1, 2, 0, 2, 3],
            faces: vec![json!({"loops": [[[0, 0, 0], [1, 0, 0], [1, 1, 0.5]]], "id": 1}), json!({"notLoops": 1})],
            volume: Some(if data == "m2" { f64::NAN } else { 0.5 }),
            area: 1.0,
            bbox: [0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
        };
        Reading {
            faces: if data == "c1" { 150000.0 } else { 2.0 },
            triangles: if data == "c2" { 4_000_000.0 } else { 2.0 },
            drawn: 1.0,
            bodies: if data == "b1" {
                vec![]
            } else if data == "a1" {
                vec![body.clone(), body]
            } else {
                vec![body]
            },
            limited: data == "a2",
            asked: 9.0,
            used: 4.0,
            not_drawn: if data == "a1" || data == "b2" { vec![("SPLINE".into(), 2.0), ("X".into(), 1.0)] } else { vec![] },
        }
    }
}
fn nj(x: f64) -> Value {
    if x.is_nan() { json!("NaN") } else { json!(x) }
}

#[test]
fn solid_meshes_match_the_javascript() {
    let o = oracle();
    let pl = &o["placed"];
    // the oracle's document had references 1 and 3 hidden when solidMeshes ran
    let hide = |e: &Value| matches!(e.get("id").and_then(Value::as_f64), Some(1.0) | Some(3.0));
    let placed = placed_solids(arr(&pl["solids"]), arr(&pl["blocks"]), arr(&pl["ents"]), Some(&hide));
    let sm = solid_meshes(&placed, &Fake);
    let list: Vec<Value> = sm
        .list
        .iter()
        .map(|x| {
            json!({"body": {"positions": x.body.positions, "triangles": x.body.triangles, "faces": x.body.faces, "volume": x.body.volume.map(nj), "area": x.body.area, "box": x.body.bbox},
                "layer": x.layer, "layers": x.layers, "color": x.color, "colorLayer": x.color_layer})
        })
        .collect();
    let got = json!({"solids": sm.solids, "faces": sm.faces, "drawn": sm.drawn, "triangles": sm.triangles, "left": sm.left,
        "limited": sm.limited.map(|(a, u)| json!({"asked": a, "used": u, "limited": true})).unwrap_or(Value::Null),
        "notDrawn": sm.not_drawn.iter().map(|(k, v)| json!([k, v])).collect::<Vec<_>>(), "list": list});
    let mut want = o["meshes"].clone();
    want["notDrawn"] = want["notDrawn"].clone();
    // the JavaScript's limited object has `asked` and `used` as the reader gave them
    same(&got, &want, "meshes");
}

#[test]
fn shown_and_dwg_items_match_the_javascript() {
    let o = oracle();
    let mk = |on: bool, frozen: bool| {
        let mut l = Layer::from_value(&json!({"name": "x"}));
        l.on = on;
        l.frozen = frozen;
        l
    };
    let look = |n: &str| match n {
        "on" => Some(mk(true, false)),
        "off" => Some(mk(false, false)),
        "fz" => Some(mk(true, true)),
        _ => None,
    };
    for c in arr(&o["shown"]) {
        let x = &c["x"];
        let p = PlacedSolid {
            s: Value::Null,
            at: None,
            layer: x["layer"].as_str().unwrap().to_string(),
            layers: x.get("layers").map(|l| arr(l).iter().map(|s| s.as_str().unwrap().to_string()).collect()).unwrap_or_default(),
            color: Value::Null,
            color_layer: String::new(),
        };
        assert_eq!(solid_shown(&look, &p), c["r"].as_bool().unwrap(), "{c}");
    }
    let col = |c: &Value| if c.is_null() { json!("none") } else { json!(format!("c{}", c)) };
    let d = &o["dwgItems"];
    let items = arr(&d["in"]);
    same(&Value::Array(items_for_dwg(items, &col)), &d["r"], "itemsForDwg");
    assert_eq!(solids_saved(items) as f64, d["saved"].as_f64().unwrap());
    assert_eq!(solids_for_dwg(items, &col).len() as f64, d["none"][2].as_f64().unwrap());
    assert_eq!(solids_saved(&[]) as f64, d["none"][0].as_f64().unwrap());
}
