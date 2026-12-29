//! cutters-model.js 0.17.0, the mesh side: hostsOf, candidatesOf, volumeOf, addCutter, changeCutter, removeCutters and syncCutters (draw/cutters_geo.rs
//! on the Rust mesh and boolean engine) against the JavaScript on a house of four walls, a floor, a ceiling and a pitched roof. Each scenario runs its
//! steps as ONE change and compares what every step returned or threw and every line that changed. Expected values come from the JavaScript
//! (manifold-3d 3.5.4 under node) in data/cutters_sync_oracle.json:
//!   node tests/cutters_sync_oracle.mjs tests/data <scratch-dir> <bimcraft-0.17.0 release folder> <manifold-3d folder>
mod common_e;
use cc_bim::api::JsErr;
use cc_bim::draw::cutters_geo::{self as cg, CutterChange, CutterSpec};
use cc_bim::draw::writer::W;
use common_e::{f, load, run_op};
use serde_json::{Value as J, json};

fn r9(x: f64) -> f64 {
    (x * 1e9).round() / 1e9
}
fn n(v: &J) -> f64 {
    if v.is_null() { f64::NAN } else { f(v) }
}
fn p2(v: &J) -> Vec<[f64; 2]> {
    v.as_array().map(|a| a.iter().map(|q| [n(&q[0]), n(&q[1])]).collect()).unwrap_or_default()
}
fn p3(v: &J) -> Option<[f64; 3]> {
    v.as_array().map(|a| [n(&a[0]), n(&a[1]), n(&a[2])])
}
fn spec(s: &J, info: &J) -> CutterSpec {
    let lv = |i: &J| info["levels"][i.as_u64().unwrap_or(99) as usize].as_str().unwrap_or("").to_string();
    CutterSpec {
        shape: s["shape"].as_str().map(str::to_string),
        width: s["width"].as_f64().unwrap_or(f64::NAN),
        depth: s["depth"].as_f64().unwrap_or(f64::NAN),
        height: s["height"].as_f64().unwrap_or(f64::NAN),
        diameter: s["diameter"].as_f64().unwrap_or(f64::NAN),
        points: p2(&s["points"]),
        storey: lv(&s["storey"]),
        origin: p3(&s["origin"]),
        angles: p3(&s["angles"]),
        targets: s["targets"].as_array().map(|a| {
            a.iter()
                .map(|t| {
                    t.as_u64().map_or_else(
                        || t.as_str().unwrap_or("").to_string(),
                        |i| info["walls"][i as usize].as_str().unwrap_or("").to_string(),
                    )
                })
                .collect()
        }),
        mode: s["mode"].as_str().map(str::to_string),
        ..CutterSpec::default()
    }
}
fn change(c: &J, info: &J) -> CutterChange {
    CutterChange {
        width: c["width"].as_f64(),
        mode: c["mode"].as_str().map(str::to_string),
        origin: p3(&c["origin"]),
        shape: c["shape"].as_str().map(str::to_string),
        points: c.get("points").map(p2),
        targets: c.get("targets").map(|t| {
            t.as_array()
                .map(|a| a.iter().map(|x| info["walls"][x.as_u64().unwrap_or(0) as usize].as_str().unwrap_or("").to_string()).collect())
        }),
        storey: c["storey"].as_u64().and_then(|i| info["levels"][i as usize].as_str().map(str::to_string)),
        ..CutterChange::default()
    }
}
fn step(w: &mut W<'_>, s: &J, info: &J, made: &mut Vec<String>) -> Result<J, JsErr> {
    Ok(match s["fn"].as_str().unwrap_or("") {
        "add" => {
            let (_, g) = cg::add_cutter(w, &spec(&s["spec"], info))?;
            made.push(g);
            json!({ "ok": 1 })
        }
        "change" => {
            let g = made.get(s["cutter"].as_u64().unwrap_or(0) as usize).cloned().unwrap_or_default();
            cg::change_cutter(w, &g, &change(&s["changes"], info))?;
            json!({ "ok": 1 })
        }
        "remove" => {
            let gs: Vec<String> = s["cutters"].as_array().unwrap().iter().filter_map(|i| made.get(i.as_u64().unwrap_or(0) as usize).cloned()).collect();
            json!({ "n": cg::remove_cutters(w, &gs)? })
        }
        "sync" => {
            let r = cg::sync_cutters(w)?;
            json!({ "made": r.made, "dropped": r.dropped, "failed": r.failed })
        }
        "candidates" => J::Array(cg::candidates_of(w)?.iter().map(|c| json!({ "kind": c.kind, "guid": c.guid, "own": c.own, "curved": c.curved })).collect()),
        "hosts" => J::Array(
            cg::hosts_of(w)?
                .iter()
                .map(|h| json!({ "kind": h.kind, "guid": h.guid, "z0": h.z0, "z1": h.z1, "thickness": h.thickness, "poly": h.poly, "targets": h.targets.len() }))
                .collect(),
        ),
        "volumes" => {
            let mut v = Vec::new();
            for c in cg::candidates_of(w)? {
                v.push(cg::volume_of(w, c.id)?.map_or(J::Null, |x| json!(r9(x))));
            }
            J::Array(v)
        }
        "deduct" => {
            let ids: Vec<_> = cg::candidates_of(w)?.iter().map(|c| c.id).collect();
            J::Array(cg::cut_volumes(w, &ids)?.iter().map(|(_, v)| json!({ "cut": r9(v.cut), "add": r9(v.add), "net": r9(v.net), "area": r9(v.area) })).collect())
        }
        other => return Err(JsErr(format!("step {other}"))),
    })
}

#[test]
fn cutters_sync_matches_the_javascript() {
    let d = load("cutters_sync_oracle.json");
    let base = d["base"].as_str().unwrap().to_string();
    for sc in d["scenarios"].as_array().unwrap() {
        let steps = sc["steps"].as_array().unwrap().clone();
        let info = d["info"].clone();
        let want = sc["op"].clone();
        run_op(base.clone(), &want, move |w| {
            let mut made: Vec<String> = Vec::new();
            let results: Vec<J> = steps
                .iter()
                .map(|s| match step(w, s, &info, &mut made) {
                    Ok(v) => json!({ "ok": v }),
                    Err(e) => json!({ "threw": e.0 }),
                })
                .collect();
            Ok(json!({ "results": results }))
        });
    }
}
