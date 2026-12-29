//! site3d.js `buildSite3D` (0.17.0, with site3d-bodies / -objects / -templates / -rail / -clip / -corridor-body) against the module run under Node
//! (tests/oracle_js_w4_v3/s3_oracle.mjs): corridor bodies (one clipped), retaining walls, a railway with turnouts and sleepers, spot levels, PV tables,
//! a pit, a terrain template, hardscape, plants, two masses (one shaped), IFC references and a pipe network with structure types; the whole scene
//! is compared as summaries of its arrays, in the order the JavaScript lists them.
mod oracle_mesh;
mod oracle_util;
use cc_civil::geo::{P2, P3};
use cc_civil::massing::Mass;
use cc_civil::points::Pt;
use cc_civil::site3d::{Opts, Scene, SiteInput, build_site3d};
use cc_civil::site3d_ext::{CorrExt, IfcRef, MassIn, TplExt};
use cc_civil::site3d_landscape::{Owner, Plant};
use cc_civil::site3d_rail::rail_input;
use cc_civil::site3d_templates::Layer;
use cc_civil::tin::Surface;
use oracle_mesh::sum_of;
use oracle_util::assert_same;
use serde_json::{Value, json};
use std::sync::Arc;

fn nums(v: &Value) -> Vec<f64> {
    v.as_array().map(|a| a.iter().map(|x| x.as_f64().unwrap_or(f64::NAN)).collect()).unwrap_or_default()
}
fn p2s(v: &Value) -> Vec<P2> {
    v.as_array()
        .map(|a| a.iter().map(|p| P2 { x: p["x"].as_f64().unwrap_or(f64::NAN), y: p["y"].as_f64().unwrap_or(f64::NAN) }).collect())
        .unwrap_or_default()
}
fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
fn f(v: &[f32]) -> Vec<f64> {
    v.iter().map(|x| f64::from(*x)).collect()
}
fn u(v: &[u32]) -> Vec<f64> {
    v.iter().map(|x| f64::from(*x)).collect()
}
fn owners(o: &[cc_civil::site3d::Owner]) -> Value {
    json!(
        o.iter()
            .map(|x| {
                let mut j = json!({ "kind": x.kind });
                if let Some(i) = &x.id {
                    j["id"] = i.clone();
                }
                if let Some(n) = &x.name {
                    j["name"] = n.clone();
                }
                j
            })
            .collect::<Vec<_>>()
    )
}

fn input(o: &Value) -> SiteInput {
    let i = &o["input"];
    let mut s = SiteInput::empty("ft");
    s.points = list(&i["points"])
        .iter()
        .map(|p| Pt {
            n: p["n"].as_str().unwrap_or("").to_string(),
            x: p["x"].as_f64().unwrap_or(0.0),
            y: p["y"].as_f64().unwrap_or(0.0),
            z: p["z"].as_f64(),
            d: String::new(),
            blk: None,
        })
        .collect();
    for c in list(&i["corridors"]) {
        let lines = c["lines"]
            .as_object()
            .map(|m| {
                m.iter()
                    .map(|(k, v)| {
                        (
                            k.clone(),
                            list(v)
                                .iter()
                                .map(|p| P3 {
                                    x: p["x"].as_f64().unwrap_or(0.0),
                                    y: p["y"].as_f64().unwrap_or(0.0),
                                    z: p["z"].as_f64().unwrap_or(0.0),
                                })
                                .collect(),
                        )
                    })
                    .collect()
            })
            .unwrap_or_default();
        s.corridors.push(lines);
        s.ext.cbodies.push(CorrExt {
            id: c.get("id").cloned(),
            name: c.get("name").cloned(),
            sections: list(&c["sections"]),
            corner_fill: list(&c["cornerFill"]),
            clip: c["clip"].as_array().map(|r| r.iter().map(p2s).collect()),
            warnings: list(&c["warnings"]).iter().map(|w| w["text"].as_str().unwrap_or("").to_string()).collect(),
        });
    }
    let net = &i["network"];
    s.network = Some(cc_civil::pipes::read_network(net));
    let chk = &i["check"];
    s.check = Some(cc_civil::pipes::Analysis {
        structs: chk["structs"]
            .as_object()
            .map(|m| {
                m.iter()
                    .map(|(k, v)| {
                        (
                            k.clone(),
                            cc_civil::pipes::StructInfo {
                                rim: v["rim"].as_f64(),
                                rim_from: None,
                                ins: vec![],
                                outs: vec![],
                                sump: v["sump"].as_f64(),
                            },
                        )
                    })
                    .collect()
            })
            .unwrap_or_default(),
        pipes: vec![],
        problems: list(&chk["problems"])
            .iter()
            .map(|p| cc_civil::pipes::Problem { id: p["id"].as_str().map(str::to_string), kind: "x", msg: String::new() })
            .collect(),
    });
    s.ext.struct_types = list(&net["types"]);
    for st in list(&net["structures"]) {
        if let (Some(id), Some(t)) = (st["id"].as_str(), st["type"].as_str()) {
            s.ext.struct_type_of.insert(id.to_string(), t.to_string());
        }
    }
    s.ext.tracks = rail_input(&list(&o["railItems"]));
    s.ext.turnouts = list(&i["turnouts"]);
    s.ext.walls = list(&i["walls"]);
    s.ext.spots = list(&i["spots"]);
    s.ext.solar = list(&i["solar"]);
    s.ext.pits = list(&i["pits"]);
    s.ext.hard = list(&i["landscape"]["hard"]);
    s.ext.plants = list(&i["landscape"]["plants"]).iter().map(Plant::read).collect();
    s.ext.plants_unknown = i["landscape"]["unknown"].as_u64().unwrap_or(0) as usize;
    let su = &o["surf"];
    let surf = Arc::new(Surface::new(
        nums(&su["X"]),
        nums(&su["Y"]),
        nums(&su["Z"]),
        nums(&su["tris"]).iter().map(|x| *x as u32).collect(),
        su["ox"].as_f64().unwrap_or(0.0),
        su["oy"].as_f64().unwrap_or(0.0),
    ));
    for t in list(&i["terrainTpl"]) {
        s.ext.terrain_tpl.push(TplExt {
            name: t.get("name").cloned(),
            shape: p2s(&t["shape"]),
            holes: vec![],
            skip: None,
            surf: surf.clone(),
            layers: list(&t["layers"]).iter().map(Layer::read).collect(),
            owner: Owner::read(t.get("owner")),
        });
    }
    for m in list(&i["masses"]) {
        let mm = &m["mass"];
        let mass = Mass {
            id: mm["id"].as_str().map(str::to_string),
            name: mm["name"].as_str().unwrap_or("").to_string(),
            pts: p2s(&mm["pts"]),
            floors: mm["floors"].as_f64().unwrap_or(1.0),
            floor_height: mm["floorHeight"].as_f64().unwrap_or(3.0),
            base: mm["base"].as_str().unwrap_or("").to_string(),
            ground: mm["ground"].as_str().unwrap_or("").to_string(),
            use_: mm["use"].as_str().unwrap_or("").to_string(),
            parcel: None,
        };
        s.ext.masses.push(MassIn {
            id: m.get("id").cloned(),
            name: m.get("name").cloned(),
            mass,
            z0: m["z0"].as_f64().unwrap_or(0.0),
            z_bottom: m["zBottom"].as_f64().unwrap_or(0.0),
            shape: m.get("shape").filter(|x| !x.is_null()).cloned(),
        });
    }
    for r in list(&i["ifcRefs"]) {
        s.ext.ifc_refs.push(IfcRef { positions: nums(&r["positions"]), indices: nums(&r["indices"]) });
    }
    s
}

fn summary(sc: &Scene) -> Value {
    let meshes: Vec<Value> = sc.meshes.iter().map(|m| json!({
        "key": m.key, "name": m.name, "onGround": m.on_ground, "positions": sum_of(&f(&m.positions)), "normals": sum_of(&f(&m.normals)), "colors": sum_of(&f(&m.colors)),
        "indices": sum_of(&u(&m.indices)), "owners": m.owners.as_deref().map_or(Value::Null, owners), "triOwner": m.tri_owner.as_ref().map_or(Value::Null, |t| sum_of(&u(t))),
    })).collect();
    let lines: Vec<Value> = sc.lines.iter().map(|l| json!({
        "key": l.key, "name": l.name, "color": l.color, "positions": sum_of(&f(&l.positions)), "owners": l.owners.as_deref().map_or(Value::Null, owners), "segOwner": l.seg_owner.as_ref().map_or(Value::Null, |t| sum_of(&u(t))),
    })).collect();
    let inst: Vec<Value> = sc
        .instances
        .iter()
        .map(|s| {
            json!({
                "key": s.key, "shape": s.shape, "name": s.name, "count": s.count, "at": sum_of(&f(&s.at)), "size": sum_of(&f(&s.size)),
                "rot": s.rot.as_deref().map_or(Value::Null, |r| sum_of(&f(r))), "colors": sum_of(&f(&s.colors)),
                "owners": s.owners.iter().map(oracle_mesh::owner_json).collect::<Vec<_>>(), "instOwner": sum_of(&u(&s.inst_owner)),
            })
        })
        .collect();
    let c = &sc.counts;
    json!({
        "units": sc.units, "origin": { "x": sc.origin.x, "y": sc.origin.y, "z": sc.origin.z }, "exag": sc.exag, "notes": sc.notes,
        "bbox": sc.bbox.map(|(a, b)| json!({ "min": a, "max": b })),
        "roofs": if sc.roofs.is_empty() { Value::Null } else { json!(sc.roofs.iter().map(|r| json!({ "id": r.id, "z": r.z, "z0": r.z0, "floorHeight": r.floor_height, "floors": r.floors })).collect::<Vec<_>>()) },
        "counts": { "masses": c.masses, "plants": c.plants, "sleepers": c.sleepers, "triangles": c.triangles, "segments": c.segments, "points": c.points, "pipes": c.pipes, "structures": c.structures },
        "labels": sc.labels.iter().map(|l| json!({ "text": l.text, "at": l.at, "kind": l.kind, "pri": l.pri, "color": l.color })).collect::<Vec<_>>(),
        "meshes": meshes, "lines": lines, "instances": inst,
    })
}

#[test]
fn build_site3d_matches_the_javascript() {
    let o: Value = serde_json::from_str(include_str!("data/site3d_scene17_oracle.json")).expect("oracle json");
    for case in o["scenes"].as_array().expect("scenes") {
        let name = case["name"].as_str().unwrap_or("?");
        let opts = Opts::read(Some(&case["opts"]));
        let sc = build_site3d(&input(&o), &opts);
        let mut want = case["scene"].clone();
        // the JS leaves `roofs` / `bbox` / `points` out or empty where the Rust has none
        if want["roofs"].as_array().is_some_and(Vec::is_empty) {
            want["roofs"] = Value::Null;
        }
        want["points"] = Value::Null;
        let mut got = summary(&sc);
        if let Some(m) = got.as_object_mut() {
            m.remove("points");
            m.insert("points".into(), Value::Null);
        }
        assert_same(&want, &got, name);
    }
}
