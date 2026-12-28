//! boundarycut.rs, region2d.rs (the parts boundarycut stands on) and earcut.rs against the JavaScript (CadCraft 0.17.0
//! boundarycut.js). `tests/data/boundarycut_oracle.json` was made by running the reference under node:
//! `node bc_oracle.mjs > cad-geom/tests/data/boundarycut_oracle.json` (boundaries, objects of every kind including hostile ones,
//! regions, plans, spline pieces and the 3D prism functions; the inputs are recorded in the file).
mod h3common;
use cc_cad::doc::Block;
use cc_cad::entity::{Entity, Vertex};
use cc_cad_geom::boundarycut::*;
use cc_cad_geom::geom::Blocks;
use h3common::same;
use serde_json::{Value, json};

fn verts(v: &Value) -> Vec<Vertex> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|p| Vertex {
            x: p["x"].as_f64().unwrap_or(f64::NAN),
            y: p["y"].as_f64().unwrap_or(f64::NAN),
            b: p.get("b").and_then(Value::as_f64),
            extra: Default::default(),
        })
        .collect()
}
fn v3(v: &Value) -> V3 {
    let a = v.as_array().unwrap();
    [a[0].as_f64().unwrap(), a[1].as_f64().unwrap(), a[2].as_f64().unwrap()]
}
fn tris(v: &Value) -> Vec<[V3; 3]> {
    v.as_array().unwrap().iter().map(|t| [v3(&t[0]), v3(&t[1]), v3(&t[2])]).collect()
}
fn ent(v: &Value) -> Entity {
    Entity::from_value(v)
}
fn bsum(b: &Result<Boundary, &'static str>) -> Value {
    match b {
        Err(e) => json!({ "error": e }),
        Ok(b) => json!({
            "pts": b.pts.iter().map(Vertex::to_value).collect::<Vec<_>>(),
            "poly": b.poly.to_value(),
            "prims": b.prims.iter().map(|p| p.to_value()).collect::<Vec<_>>(),
            "ext": b.ext, "tol": b.tol
        }),
    }
}
fn bsmall(b: &Result<Boundary, &'static str>) -> Value {
    match b {
        Err(e) => json!({ "error": e }),
        Ok(b) => json!({
            "n": b.pts.len(), "first": b.pts.first().map(Vertex::to_value), "mid": b.pts.get(b.pts.len() >> 1).map(Vertex::to_value),
            "last": b.pts.last().map(Vertex::to_value), "nprims": b.prims.len(), "ext": b.ext, "tol": b.tol
        }),
    }
}
fn bounds_of(key: &str, cases: &[Value]) -> Boundary {
    let c = cases.iter().find(|c| c["name"] == "boundaryFromPoints" && c["key"] == key).unwrap();
    boundary_from_points(&verts(&c["pts"])).unwrap()
}

#[test]
fn boundarycut_against_javascript() {
    let cases: Vec<Value> = serde_json::from_str(include_str!("data/boundarycut_oracle.json")).unwrap();
    assert!(cases.len() > 600 - 100);
    let mut blocks = Blocks::new();
    blocks.insert(
        "B".into(),
        Block::new(
            "B",
            cc_geom::P2::new(0.0, 0.0),
            vec![Entity::from_value(&json!({"type":"line","x1":0,"y1":0,"x2":1,"y2":1,"layer":"0"}))],
        ),
    );
    let circ = cases.iter().find(|c| c["name"] == "boundaryFromObject" && c["key"] == "circ").unwrap();
    let csp = cases.iter().find(|c| c["name"] == "boundaryFromObject" && c["key"] == "csp").unwrap();
    let bd = |k: &str| -> Boundary {
        match k {
            "circ" => boundary_from_object(Some(&ent(&circ["e"]))).unwrap(),
            "csp" => boundary_from_object(Some(&ent(&csp["e"]))).unwrap(),
            other => bounds_of(other, &cases),
        }
    };
    let mut counts = std::collections::BTreeMap::new();
    for (n, c) in cases.iter().enumerate() {
        let name = c["name"].as_str().unwrap();
        *counts.entry(name).or_insert(0) += 1;
        let want = &c["out"];
        let got: Value = match name {
            "boundaryFromPoints" => bsum(&boundary_from_points(&verts(&c["pts"]))),
            "boundaryFromRect" => {
                let p = |v: &Value| cc_geom::P2::new(v["x"].as_f64().unwrap(), v["y"].as_f64().unwrap());
                bsum(&boundary_from_rect(p(&c["a"]), p(&c["b"])))
            }
            "boundaryFromObject" => {
                let eo = if c["e"].is_null() { None } else { Some(ent(&c["e"])) };
                let r = boundary_from_object(eo.as_ref());
                if matches!(c["key"].as_str(), Some("fullEll" | "csp" | "circ")) { bsmall(&r) } else { bsum(&r) }
            }
            "cutEntity" => {
                let b = bd(c["b"].as_str().unwrap());
                cut_entity(&ent(&c["e"]), &b, c["keep"].as_str().unwrap(), Some(&blocks)).to_value()
            }
            "cutRegion" => {
                let b = bd(c["b"].as_str().unwrap());
                let m: Vec<Entity> = c["members"].as_array().unwrap().iter().map(ent).collect();
                cut_region(&m, &b, c["keep"].as_str().unwrap()).to_value()
            }
            "planCut" => {
                let b = bd(c["b"].as_str().unwrap());
                let es: Vec<Entity> = c["ents"].as_array().unwrap().iter().map(ent).collect();
                plan_cut(&es, &b, c["keep"].as_str().unwrap(), Some(&blocks)).to_value()
            }
            "splinePiece" => {
                let e = c["e"].as_object().unwrap().clone();
                spline_piece(&e, c["a"].as_f64().unwrap(), c["b"].as_f64().unwrap()).map_or(Value::Null, Value::Object)
            }
            "acrossView" => {
                let ring: Vec<V3> = c["ring"].as_array().unwrap().iter().map(v3).collect();
                across_view(&ring, v3(&c["d"])).map_or(Value::Null, |a| {
                    json!({"u": a.u, "v": a.v, "flat": a.flat.iter().map(|p| json!({"x": p.x, "y": p.y})).collect::<Vec<_>>(), "area": a.area})
                })
            }
            "prismPolys" => {
                let ring: Vec<V3> = c["ring"].as_array().unwrap().iter().map(v3).collect();
                prism_polys(&ring, v3(&c["d"]), c["half"].as_f64().unwrap()).map_or(Value::Null, |f| json!(f))
            }
            "prismRelation" => {
                let ring: Vec<V3> = c["ring"].as_array().unwrap().iter().map(v3).collect();
                json!(prism_relation(&tris(&c["tris"]), &ring, v3(&c["d"])))
            }
            "clipTrisByPrism" => {
                let ring: Vec<V3> = c["ring"].as_array().unwrap().iter().map(v3).collect();
                json!(clip_tris_by_prism(&tris(&c["tris"]), &ring, v3(&c["d"]), c["keep"].as_str().unwrap()))
            }
            other => panic!("unknown {other}"),
        };
        same(&got, want, &format!("#{n} {name} {} {} {}", c["b"], c["ek"], c["keep"]));
    }
    assert!(counts["cutEntity"] > 250, "{counts:?}");
}
