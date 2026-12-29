//! boundarycut_3d.rs `plan_kept` / `run_kept` (planKept, runKept of boundarycut-cmd.js; CadCraft 0.17.0) against the JavaScript.
//! `tests/data/boundarycut_kept_oracle.json` was made by `node boundarycut_kept_oracle.mjs <0.17.0 app dir> <manifold-3d dir>`
//! (its output is `data/boundarycut_kept_oracle.json`): meshes, a surface, closed and part-read bodies on plain, locked and frozen layers, with a
//! stand-in ACIS reader that reads `acis.data` as JSON (the same stand-in is used here); the boundary, direction, side kept,
//! "everything" and "yes" vary. The plan, the counts, `doc.solids` after and the 3D model after are compared.

use cc_cad::Doc;
use cc_cad_geom::boundarycut::boundary_from_rect;
use cc_cad_geom::boundarycut_faces::TessBody;
use cc_engine::boundarycut_3d::*;
use cc_m3d::Model;
use cc_m3d::solids::solid_info;
use serde_json::{Value, json};

fn close(x: f64, y: f64, what: &str) {
    assert!(x == y || (x - y).abs() <= 1e-9 * (1.0 + x.abs().max(y.abs())), "{what}: {x} vs {y}");
}
fn v3(v: &Value) -> [f64; 3] {
    [v[0].as_f64().unwrap(), v[1].as_f64().unwrap(), v[2].as_f64().unwrap()]
}
fn reader(acis: &Value) -> Option<KeptReading> {
    let j: Value = serde_json::from_str(acis.get("data")?.as_str()?).ok()?;
    let mut r = KeptReading::default();
    for b in j["bodies"].as_array()? {
        r.bodies.push(TessBody {
            positions: b["positions"].as_array()?.iter().map(|x| x.as_f64().unwrap_or(f64::NAN)).collect(),
            triangles: b["triangles"].as_array()?.iter().map(|x| x.as_u64().unwrap_or(0) as usize).collect(),
        });
        r.closed.push(b["closed"].as_bool().unwrap_or(false));
    }
    for x in j["notDrawn"].as_array().into_iter().flatten() {
        r.not_drawn.push((x[0].as_str()?.to_string(), x[1].as_f64()?));
    }
    Some(r)
}
fn nd_text(nd: &[(String, f64)]) -> String {
    format!("ND:{}", nd.iter().map(|(a, b)| format!("{a}x{b}")).collect::<Vec<_>>().join(","))
}

#[test]
fn kept_matches() {
    let o: Value = serde_json::from_str(include_str!("data/boundarycut_kept_oracle.json")).unwrap();
    let solids: Vec<Value> = o["solids"].as_array().unwrap().clone();
    let k = o["K"].as_f64().unwrap();
    let layer_of = |name: &str| -> Option<(bool, bool)> {
        let l = o["layers"].get(name)?;
        Some((l["on"].as_bool()? && !l["frozen"].as_bool()?, l["locked"].as_bool()?))
    };
    let tv = |key: &str, _: &[(&str, String)]| -> String {
        match key.strip_prefix("bcut.name.") {
            Some(w) => w.to_string(),
            None => key.to_string(),
        }
    };
    for c in o["cases"].as_array().unwrap() {
        let name = c["name"].as_str().unwrap();
        let b = &o["bounds"][c["bk"].as_str().unwrap()];
        let p2 = |v: &Value| cc_geom::P2::new(v[0].as_f64().unwrap(), v[1].as_f64().unwrap());
        let boundary = boundary_from_rect(p2(&b[0]), p2(&b[1])).unwrap();
        let (d, keep) = (v3(&c["d"]), c["keep"].as_str().unwrap());
        let plan = plan_kept(
            &solids,
            &layer_of,
            k,
            &boundary,
            d,
            keep,
            c["everything"].as_bool().unwrap(),
            Some(&|a: &Value| reader(a)),
            &|nd: &[(String, f64)]| nd_text(nd),
        );
        let wp = &c["plan"];
        let jobs = wp["jobs"].as_array().unwrap();
        assert_eq!(plan.jobs.len(), jobs.len(), "{name} jobs");
        for (j, w) in plan.jobs.iter().zip(jobs) {
            assert_eq!(j.at as u64, w["i"].as_u64().unwrap(), "{name} job index");
            let act = match j.act {
                KeptAct::Drop => "drop",
                KeptAct::Mesh => "mesh",
                KeptAct::Solid => "solid",
                KeptAct::Surface => "surface",
            };
            assert_eq!(act, w["act"].as_str().unwrap(), "{name} act");
            assert_eq!(j.tris.len() as u64, w["n"].as_u64().unwrap(), "{name} tris");
            assert_eq!(j.faces.as_ref().map(|f| f.len() as u64), w["faces"].as_u64(), "{name} faces");
        }
        assert_eq!(plan.locked as u64, wp["locked"].as_u64().unwrap(), "{name} locked");
        let un: Vec<&str> = wp["unreadable"].as_array().unwrap().iter().map(|x| x.as_str().unwrap()).collect();
        assert_eq!(plan.unreadable.iter().map(String::as_str).collect::<Vec<_>>(), un, "{name} unreadable");
        assert_eq!(plan.ring.as_ref().map(|r| r.len() as u64), wp["ring"].as_u64(), "{name} ring");

        let mut doc = Doc::new();
        doc.solids = solids.clone();
        let mut m3 = Model::new();
        let mut count = KeptCount::default();
        doc.change("BOUNDARYCUT", |dc| run_kept(dc, &mut m3, &plan, d, keep, &mut count, c["yes"].as_bool().unwrap(), &tv)).unwrap();
        let wc = &c["count"];
        assert_eq!(count.gone_kept as u64, wc["goneKept"].as_u64().unwrap(), "{name} goneKept");
        assert_eq!(count.mesh_faces as u64, wc["meshFaces"].as_u64().unwrap(), "{name} meshFaces");
        assert_eq!(count.chosen as u64, wc["chosen"].as_u64().unwrap(), "{name} chosen");
        assert_eq!(count.surface_faces as u64, wc["surfaceFaces"].as_u64().unwrap(), "{name} surfaceFaces");
        assert_eq!(count.replaced as u64, wc["replaced"].as_u64().unwrap(), "{name} replaced");
        assert_eq!(count.failed.len(), wc["failed"].as_array().unwrap().len(), "{name} failed");
        close(count.volume, wc["volume"].as_f64().unwrap(), &format!("{name} volume"));
        let left: Vec<usize> = doc.solids.iter().map(|s| solids.iter().position(|t| t == s).unwrap()).collect();
        let wl: Vec<usize> = c["left"].as_array().unwrap().iter().map(|x| x.as_u64().unwrap() as usize).collect();
        assert_eq!(left, wl, "{name} doc.solids");
        let root = m3.root().unwrap();
        let wm = c["model"].as_array().unwrap();
        assert_eq!(root.insts.len(), wm.len(), "{name} instances");
        for ((iid, inst), w) in root.insts.iter().zip(wm) {
            assert_eq!(iid, w["iid"].as_f64().unwrap(), "{name} iid");
            assert_eq!(inst.name.as_deref(), w["name"].as_str(), "{name} name");
            assert_eq!(inst.tag.as_deref(), w["tag"].as_str(), "{name} tag");
            let def = m3.def(&inst.def).unwrap();
            assert_eq!(def.verts.len() as u64, w["verts"].as_u64().unwrap(), "{name} verts");
            assert_eq!(def.faces.len() as u64, w["faces"].as_u64().unwrap(), "{name} faces");
            assert_eq!(def.edges.values().filter(|e| e.soft).count() as u64, w["soft"].as_u64().unwrap(), "{name} soft");
            let info = cc_m3d::def::with_plain_face_tris(|| solid_info(def));
            assert_eq!(info.closed, w["closed"].as_bool().unwrap(), "{name} closed");
            match w["volume"].as_f64() {
                Some(v) => close(info.volume.unwrap_or(f64::NAN), v, &format!("{name} facet volume")),
                None => assert!(info.volume.is_none_or(f64::is_nan), "{name} volume of an open sheet"),
            }
            let mut colors: Vec<Value> = def.faces.values().map(|f| f.color.clone().map_or(Value::Null, Value::String)).collect();
            colors.dedup();
            let mut want: Vec<Value> = w["colors"].as_array().unwrap().clone();
            colors.sort_by_key(Value::to_string);
            colors.dedup();
            want.sort_by_key(Value::to_string);
            assert_eq!(colors, want, "{name} colors");
        }
        let tags: Vec<&str> = m3.tags.iter().map(|t| t.name.as_str()).collect();
        let wt: Vec<&str> = c["tags"].as_array().unwrap().iter().map(|x| x.as_str().unwrap()).collect();
        assert_eq!(tags, wt, "{name} tags");
        let _ = json!(null);
    }
}
