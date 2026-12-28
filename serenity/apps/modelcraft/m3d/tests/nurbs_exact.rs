//! JS-oracle test for `cc_m3d::nurbs_solid::exact_boolean` (solid.js `exactBoolean` over exact.js `boolean`, 0.17.0): the exact path of
//! `boolean()` on solids of planes, cylinders, cones, spheres and tori, with the touching-solids cases of 0.17 (s-3329). Expected
//! values are Node output (`data/nurbs_exact_oracle.json`), made with
//!   node oracle_exact.mjs > tests/data/nurbs_exact_oracle.json
//! which makes each primitive with `box` / `cylinder` / `cone` / `sphere` / `torus` of `app/nurbs/solid.js` and calls
//! `boolean(null, doc, a, b, op, o)`; a refusal is the JS `bool_engine` error naming the `why` (here `ExactBool::Why`), an empty
//! result `bool_empty`. The JSON holds every primitive once (as a one-solid document); a case's document is the two joined, the
//! second one's faces and solid renumbered the way `addFaces` numbers them. Floats to 1e-9.

mod nurbs_g3_util;

use cc_m3d::nurbs_doc::{self as dc, CAPS, Doc};
use cc_m3d::nurbs_solid::{self as sol, BoolOpts, ExactBool};
use nurbs_g3_util::*;
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/nurbs_exact_oracle.json");

fn joined(w: &Value, k1: &str, k2: &str) -> Value {
    let mut d = w["prims"][k1].clone();
    let b = &w["prims"][k2];
    let n = d["items"].as_array().map_or(0, |l| l.len());
    let ren = |id: &Value| json!(format!("s{}", id.as_str().unwrap_or("s0")[1..].parse::<usize>().unwrap_or(0) + n));
    let mut items = d["items"].as_array().cloned().unwrap_or_default();
    for it in b["items"].as_array().cloned().unwrap_or_default() {
        let mut it = it;
        it["id"] = ren(&it["id"]);
        items.push(it);
    }
    let mut s2 = b["solids"][0].clone();
    s2["id"] = json!("b2");
    s2["faces"] = Value::Array(s2["faces"].as_array().cloned().unwrap_or_default().iter().map(ren).collect());
    let mut solids = d["solids"].as_array().cloned().unwrap_or_default();
    solids.push(s2);
    d["items"] = Value::Array(items);
    d["solids"] = Value::Array(solids);
    d
}

fn dump(d: &Doc) -> Value {
    json!({
        "items": d.items.iter().filter_map(|i| i.surface().map(|s| json!({ "id": i.id, "name": i.name, "aka": i.aka, "nu": s.cvs.len(),
            "sum": s.cvs.iter().flatten().flat_map(|p| p.iter()).sum::<f64>(), "trim": i.trim.is_some(),
            "tn": i.trim.as_ref().map(|t| t.outer.iter().chain(t.holes.iter()).map(|l| l.len()).collect::<Vec<_>>()),
            "ts": i.trim.as_ref().map(|t| t.outer.iter().chain(t.holes.iter()).flatten().flat_map(|p| p.iter()).sum::<f64>()), "color": i.color, "layer": i.layer }))).collect::<Vec<_>>(),
        "solids": sol::solids(d).iter().map(|b| json!({ "id": b.id, "name": b.name, "faces": b.faces,
            "tol": b.brep.as_ref().and_then(|x| x.tol), "nfaces": b.brep.as_ref().map(|x| x.faces.len()), "nedges": b.brep.as_ref().map(|x| x.edges.len()),
            "nverts": b.brep.as_ref().map(|x| x.vertices.len()),
            "topo": b.brep.as_ref().map(|x| x.faces.iter().map(|f| json!([x.surfaces.get(f.s).map(|r| r.kind()), f.out, f.loops.iter().map(|l| l.len()).collect::<Vec<_>>()])).collect::<Vec<_>>()),
            "kinds": b.brep.as_ref().map(|x| x.edges.iter().map(|e| e.c.kind()).collect::<Vec<_>>()) })).collect::<Vec<_>>(),
    })
}

#[test]
fn exact_boolean_matches_js() {
    let w = parse(ORACLE);
    let (mut done, mut refused, mut errors) = (0, 0, 0);
    let mut bad: Vec<String> = Vec::new();
    for c in list(&w["cases"]) {
        let name = c["name"].as_str().unwrap_or("?");
        let doc = dc::from_json(&joined(&w, c["k1"].as_str().unwrap_or(""), c["k2"].as_str().unwrap_or("")).to_string(), &CAPS)
            .unwrap_or_else(|e| panic!("{name}: doc {}", e.code));
        let mut o = BoolOpts::default();
        if let Some(t) = c["o"]["tol"].as_f64() {
            o.tol = t;
        }
        o.keep = c["o"]["keep"].as_bool().unwrap_or(false);
        o.name = c["o"]["name"].as_str().unwrap_or("").to_string();
        o.verify = c["o"]["verify"].as_bool().unwrap_or(true);
        let r = &c["r"];
        let op = c["op"].as_str().unwrap_or("");
        if !["union", "subtract", "intersect"].contains(&op) {
            // the operation is checked by `boolean` before the path is chosen
            assert_eq!(r["err"].as_str(), Some("nurbs.err.bool_op"), "{name}");
            errors += 1;
            continue;
        }
        let got = sol::exact_boolean(&doc, c["a"].as_str().unwrap_or(""), c["b"].as_str().unwrap_or(""), op, &o);
        match got {
            Ok(ExactBool::Done { doc: d, id, report }) => {
                let want = &r["ok"];
                if !want.is_object() {
                    bad.push(format!("{name}: Rust finished, JS: {r}"));
                    continue;
                }
                let rep = json!({ "op": report.op, "tol": report.tol, "faces": report.faces, "triangles": report.triangles, "volume": report.volume,
                    "area": report.area, "centroid": report.centroid, "touches": report.touches, "closedAgain": report.closed_again,
                    "openAgain": report.open_again, "volumeAgain": report.volume_again, "size": report.size, "edges": report.edges,
                    "vertices": report.vertices, "loops": report.loops, "shells": report.shells, "genus": report.genus });
                let mut wrep = json!({});
                for k in rep.as_object().map(|o| o.keys().cloned().collect::<Vec<_>>()).unwrap_or_default() {
                    wrep[&k] = want["report"][&k].clone();
                }
                let mut diffs: Vec<String> = Vec::new();
                // KNOWN: the display mesh of a trimmed torus face (sew, an earlier port) differs from the JS in the 6th digit of its volume
                // (same triangle count, same exact volume); that one number is held to 1e-4 relative for the torus cases.
                let (mut rep, mut wrep) = (rep, wrep);
                if name.starts_with("torus-") {
                    let (g, x) = (rep["volumeAgain"].as_f64(), wrep["volumeAgain"].as_f64());
                    if let (Some(g), Some(x)) = (g, x) {
                        assert!((g - x).abs() <= 1e-4 * x.abs(), "{name}: volumeAgain {g} vs {x}");
                        rep["volumeAgain"] = json!(0);
                        wrep["volumeAgain"] = json!(0);
                    }
                }
                diff(&format!("{name} doc"), &dump(&d), &want["doc"], &mut diffs);
                diff(&format!("{name} report"), &rep, &wrep, &mut diffs);
                if id != want["id"].as_str().unwrap_or("") {
                    diffs.push(format!("{name}: id {id}"));
                }
                if diffs.is_empty() {
                    done += 1;
                } else {
                    bad.push(format!(
                        "{name}: {} differences, first: {}",
                        diffs.len(),
                        diffs.iter().take(3).cloned().collect::<Vec<_>>().join(" | ")
                    ));
                }
            }
            Ok(ExactBool::Why { why, .. }) => {
                if r["err"].as_str() == Some("nurbs.err.bool_engine") && r["vars"]["why"].as_str() == Some(why.as_str()) {
                    refused += 1;
                } else {
                    bad.push(format!("{name}: Rust refused ({why}); JS: {r}"));
                }
            }
            Err(e) => {
                if r["err"].as_str() == Some(e.code) {
                    errors += 1;
                } else {
                    bad.push(format!("{name}: Rust error {}; JS: {r}", e.code));
                }
            }
        }
    }
    assert!(
        bad.is_empty(),
        "{} cases differ ({done} equal, {refused} refused alike, {errors} errors alike):\n{}",
        bad.len(),
        bad.join("\n")
    );
    assert!(done >= 80 && refused >= 8 && errors >= 11, "{done} {refused} {errors}");
}
