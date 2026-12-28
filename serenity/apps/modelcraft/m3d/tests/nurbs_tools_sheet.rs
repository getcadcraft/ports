//! JS-oracle test for the stitched-sheet rows of nurbs/tools.js in `cc_m3d::nurbs_tools`: `unstitch`, `joinsOf`, `keepSheets`,
//! `sheetGroups`. Expected values are Node output (`data/nurbs_tools_sheet_oracle.json`), made with
//!   node oracle_tsheet.mjs > tests/data/nurbs_tools_sheet_oracle.json
//! which imports the 0.17.0 `app/nurbs/*.js` (tools.js with an `export { ... }` line added for its inner functions). The input
//! documents are the JS documents written with `toJSON` and read back by `nurbs_doc::from_json`. Floats to 1e-9.

mod nurbs_g3_util;

use cc_m3d::nurbs_doc::{self as dc, CAPS, Doc, Geom};
use cc_m3d::nurbs_solid as sol;
use cc_m3d::nurbs_tools as tl;
use cc_m3d::nurbs_trim::{Fail, FailVar};
use nurbs_g3_util::*;
use serde_json::{Value, json};
use std::collections::HashMap;

const ORACLE: &str = include_str!("data/nurbs_tools_sheet_oracle.json");

fn doc_of(v: &Value) -> Doc {
    dc::from_json(&v.to_string(), &CAPS).unwrap_or_else(|e| panic!("doc: {}", e.code))
}
fn dump(d: &Doc) -> Value {
    json!({
        "items": d.items.iter().map(|i| i.id.clone()).collect::<Vec<_>>(),
        "solids": sol::solids(d).iter().map(|b| json!({ "id": b.id, "name": b.name, "faces": b.faces })).collect::<Vec<_>>(),
        "shells": sol::shells(d).iter().map(|h| json!({ "id": h.id, "name": h.name, "faces": h.faces, "closed": h.closed, "tol": h.tol,
            "open": h.open.iter().map(|(a, b, k)| match k { Some(k) => json!([a, b, k]), None => json!([a, b]) }).collect::<Vec<_>>() })).collect::<Vec<_>>(),
    })
}
fn err_json(e: &Fail) -> Value {
    let vars: serde_json::Map<String, Value> = e
        .vars
        .iter()
        .map(|(k, v)| {
            (
                k.to_string(),
                match v {
                    FailVar::Num(x) => json!(x),
                    FailVar::Text(t) => json!(t),
                },
            )
        })
        .collect();
    json!({ "err": e.code, "vars": vars })
}
fn strs(v: &Value) -> Vec<String> {
    list(v).iter().map(|x| x.as_str().unwrap_or("").to_string()).collect()
}
fn sheet_items(d: &Doc, ids: &[String]) -> Vec<cc_m3d::nurbs_sheet::SheetItem> {
    ids.iter().filter_map(|i| dc::item(d, i).and_then(tl::sheet_item_of)).collect()
}
fn grow(g: Option<&Value>) -> HashMap<String, Vec<String>> {
    let mut m = HashMap::new();
    if let Some(Value::Object(o)) = g {
        for (k, v) in o {
            m.insert(k.clone(), strs(v));
        }
    }
    m
}

#[test]
fn unstitch_matches_js() {
    let w = parse(ORACLE);
    let docs =
        [("solid", doc_of(&w["solid"])), ("sheet", doc_of(&w["sheet"])), ("loose", doc_of(&w["loose"])), ("opened", doc_of(&w["opened"]))];
    let get = |k: &str| docs.iter().find(|d| d.0 == k).map(|d| d.1.clone()).unwrap_or_else(|| panic!("doc {k}"));
    // (case, document, faces)
    let cases: Vec<(&str, Doc, Vec<&str>)> = vec![
        ("solid", get("solid"), vec!["s1", "s3"]),
        ("sheet", get("sheet"), vec!["s1", "s3"]),
        ("sheetReversed", get("sheet"), vec!["s3", "s1"]),
        ("two", get("sheet"), vec!["s1", "s3", "s2", "s4"]),
        ("twiceSame", get("sheet"), vec!["s1", "s3", "s3", "s1"]),
        ("sameFace", get("sheet"), vec!["s1", "s1"]),
        ("noEdge", get("sheet"), vec!["s1", "s2"]),
        ("none", get("sheet"), vec![]),
        ("odd", get("sheet"), vec!["s1"]),
        ("noItem", get("sheet"), vec!["s1", "zz"]),
        ("loose", get("loose"), vec!["s1", "s7"]),
        ("already", get("opened"), vec!["s1", "s3"]),
        ("another", get("opened"), vec!["s1", "s4"]),
    ];
    for (name, d, faces) in cases {
        let o = tl::UnstitchOpts { faces: faces.iter().map(|s| s.to_string()).collect(), at: vec![] };
        let got = match tl::unstitch(&d, &o) {
            Ok((doc, r)) => json!({ "ok": { "doc": dump(&doc), "report": { "opened": r.opened, "faceIds": r.face_ids,
                "bodies": r.bodies.iter().map(|b| json!({ "id": b.id, "name": b.name, "faces": b.faces, "edges": b.edges, "runs": b.runs, "parts": b.parts })).collect::<Vec<_>>() } } }),
            Err(e) => err_json(&e),
        };
        same(&format!("unstitch {name}"), &got, &w["unstitch"][name]);
    }
    // a pair that meets along two stretches asks for the place clicked
    assert!(w["unstitch"]["twoBodies"]["err"].is_string());
}

#[test]
fn groups_joins_keep_match_js() {
    let w = parse(ORACLE);
    let sd = doc_of(&w["sheet"]);
    let lo = doc_of(&w["loose"]);
    let op = doc_of(&w["opened"]);
    let ids: Vec<String> = strs(&json!(["s1", "s2", "s3", "s4", "s5", "s6"]));
    let ids7: Vec<String> = ids.iter().cloned().chain(["s7".to_string()]).collect();
    let sg = |d: &Doc, l: &[String]| match tl::sheet_groups(d, &sheet_items(d, l)) {
        Ok(g) => json!({ "ok": g }),
        Err(e) => err_json(&e),
    };
    same("groups sheet", &sg(&sd, &ids), &w["groups"]["sheet"]);
    same("groups sheetPart", &sg(&sd, &ids[..3]), &w["groups"]["sheetPart"]);
    same("groups none", &sg(&doc_of(&w["solid"]), &ids), &w["groups"]["none"]);
    same("groups withLoose", &sg(&lo, &ids7), &w["groups"]["withLoose"]);
    same("groups opened", &sg(&op, &ids), &w["groups"]["opened"]);
    let jo = |d: &Doc, l: &[String], tol: f64| match tl::joins_of(&sheet_items(d, l), tol) {
        Ok(j) => json!({ "ok": { "joined": j.joined, "open": j.open, "group": j.group, "groups": j.groups,
            "neighbours": j.neighbours.iter().map(|l| l.iter().map(|n| json!({ "face": n.face, "angle": n.angle, "sense": n.sense })).collect::<Vec<_>>()).collect::<Vec<_>>() } }),
        Err(e) => err_json(&e),
    };
    same("joins all", &jo(&sd, &ids, 0.05), &w["joins"]["all"]);
    same("joins five", &jo(&sd, &ids[..5], 0.05), &w["joins"]["five"]);
    same("joins three", &jo(&sd, &ids[..3], 0.05), &w["joins"]["three"]);
    same("joins withLoose", &jo(&lo, &ids7, 0.05), &w["joins"]["withLoose"]);
    same("joins wide", &jo(&lo, &ids7, 100.0), &w["joins"]["wide"]);
    // keepSheets: the "after" documents are made here with the same edits the oracle made in JS
    let unit = |p: [[f64; 3]; 4]| Geom::Surface(cc_m3d::nurbs_construct::planar_patch(p[0], p[1], p[2], p[3]));
    let half = || unit([[0.0, 0.0, 0.0], [0.0, 10.0, 0.0], [10.0, 10.0, 0.0], [10.0, 0.0, 0.0]]);
    let keep = |before: &Doc, after: &Doc, grew: Option<&Value>| dump(&tl::keep_sheets(before, after, &grow(grew)));
    let ok = |v: Value| json!({ "ok": v });
    let moved = dc::replace(&sd, "s1", unit([[0.0, 0.0, 0.0], [0.0, 10.0, 0.0], [10.0, 10.0, 5.0], [10.0, 0.0, 5.0]]))
        .unwrap_or_else(|e| panic!("{}", e.code));
    let remove = |d: &Doc, id: &str| dc::remove(d, id);
    let grown = |d: &Doc| dc::add(d, half(), "half", Some("s9")).0;
    same("keep same", &ok(keep(&sd, &sd, None)), &w["keep"]["same"]);
    same("keep moved", &ok(keep(&sd, &moved, None)), &w["keep"]["moved"]);
    same("keep removed", &ok(keep(&sd, &remove(&sd, "s6"), None)), &w["keep"]["removed"]);
    same("keep removedTwo", &ok(keep(&sd, &remove(&remove(&sd, "s6"), "s5"), None)), &w["keep"]["removedTwo"]);
    same("keep grew", &ok(keep(&sd, &grown(&sd), Some(&json!({ "s1": ["s9"] })))), &w["keep"]["grew"]);
    let solid = doc_of(&w["solid"]);
    same("keep noSheets", &ok(keep(&solid, &remove(&solid, "s6"), None)), &w["keep"]["noSheets"]);
    same("keep opened", &ok(keep(&op, &remove(&op, "s6"), None)), &w["keep"]["opened"]);
    same("keep openedGrew", &ok(keep(&op, &grown(&op), Some(&json!({ "s3": ["s9"] })))), &w["keep"]["openedGrew"]);
}
