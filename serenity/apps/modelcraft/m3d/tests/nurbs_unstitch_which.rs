//! JS-oracle test for the `unstitch_which` path of `cc_m3d::nurbs_tools::unstitch` (tools.js `unstitch`): two faces that meet along
//! SEVERAL stretches (a square and a U-shaped face beside it, joined along two separate stretches of one edge), where the place
//! clicked says which one is opened; also the refusals (`unstitch_which`, `unstitch_already`) and opening the stretches one after
//! the other. Expected values are Node output (`data/nurbs_unstitch_oracle.json`), made with
//!   node oracle_unstitch.mjs > tests/data/nurbs_unstitch_oracle.json
//! which imports the 0.17.0 `app/nurbs/*.js` (tools.js with an `export { ... }` line added for its inner functions). Floats to 1e-9.

mod nurbs_g3_util;

use cc_m3d::nurbs_doc::{self as dc, CAPS, Doc};
use cc_m3d::nurbs_solid as sol;
use cc_m3d::nurbs_tools as tl;
use cc_m3d::nurbs_trim::{Fail, FailVar};
use nurbs_g3_util::*;
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/nurbs_unstitch_oracle.json");

fn doc_of(v: &Value) -> Doc {
    dc::from_json(&v.to_string(), &CAPS).unwrap_or_else(|e| panic!("doc: {}", e.code))
}
fn dump(d: &Doc) -> Value {
    json!({
        "items": d.items.iter().map(|i| i.id.clone()).collect::<Vec<_>>(),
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

#[test]
fn unstitch_which_matches_js() {
    let w = parse(ORACLE);
    let (sheet, o1, o2) = (doc_of(&w["sheet"]), doc_of(&w["opened1"]), doc_of(&w["opened2"]));
    let mut which = 0;
    let mut errs = 0;
    for (name, c) in w["cases"].as_object().cloned().unwrap_or_default() {
        let d = if name.starts_with("bothOpen") {
            &o2
        } else if name.starts_with("open") {
            &o1
        } else {
            &sheet
        };
        let faces: Vec<String> = list(&c["faces"]).iter().map(|x| x.as_str().unwrap_or("").to_string()).collect();
        let at: Vec<Option<[f64; 3]>> = list(&c["at"])
            .iter()
            .map(|p| {
                let l = list(p);
                // JS: anything that is not three finite numbers asks again (unstitch_which)
                if l.len() == 3 && l.iter().all(|x| x.is_number()) { Some([num(&l[0]), num(&l[1]), num(&l[2])]) } else { None }
            })
            .collect();
        let o = tl::UnstitchOpts { faces, at };
        let got = match tl::unstitch(d, &o) {
            Ok((doc, r)) => json!({ "ok": { "doc": dump(&doc), "report": { "opened": r.opened, "faceIds": r.face_ids,
                "bodies": r.bodies.iter().map(|b| json!({ "id": b.id, "name": b.name, "faces": b.faces, "edges": b.edges, "runs": b.runs, "parts": b.parts })).collect::<Vec<_>>() } } }),
            Err(e) => err_json(&e),
        };
        if c["r"]["err"].as_str() == Some("nurbs.err.unstitch_which") {
            errs += 1;
        }
        if c["r"]["ok"]["doc"]["shells"][0]["open"].to_string().contains(",1]") {
            which += 1;
        }
        same(&format!("unstitch {name}"), &got, &c["r"]);
    }
    // the place clicked picked the second stretch in some cases and the question was asked in others
    assert!(which >= 4 && errs >= 5, "{which} {errs}");
}
