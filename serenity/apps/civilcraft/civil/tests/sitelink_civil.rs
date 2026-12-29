//! sitelink-civil.js (0.17.0), the functions that do not write a package, against the module run under Node:
//!   node sl_oracle.mjs > tests/data/sitelink_civil_oracle.json
//! (the package side stands on sitelink.js and the project's graded, corridor and parking models and is not in the crate.)

mod oracle_util;
use cc_civil::geo::P3;
use cc_civil::js;
use cc_civil::project::Project;
use cc_civil::sitelink_civil as sl;
use oracle_util::assert_same;
use serde_json::{Value, json};

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/sitelink_civil_oracle.json")).expect("oracle")
}
fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}

/// The oracle writes NaN as null; the port's JSON form writes it as a text.
fn nulls(v: Value) -> Value {
    match v {
        Value::String(s) if s == "$NaN" => Value::Null,
        Value::Array(a) => Value::Array(a.into_iter().map(nulls).collect()),
        Value::Object(m) => Value::Object(m.into_iter().map(|(k, v)| (k, nulls(v))).collect()),
        v => v,
    }
}

#[test]
fn records_and_conversions() {
    let o = oracle();
    let i = &o["in"];
    let got: Vec<Value> = list(&i["links"]).iter().map(|l| sl::clean_site_link(l).unwrap_or(Value::Null)).collect();
    assert_same(&o["cleanSiteLink"], &json!(got), "cleanSiteLink");
    let got: Vec<Value> = list(&i["origins"])
        .iter()
        .map(|pts| {
            let p: Option<Vec<P3>> = pts.as_array().map(|a| {
                a.iter()
                    .map(|q| P3 { x: q["x"].as_f64().unwrap_or(0.0), y: q["y"].as_f64().unwrap_or(0.0), z: q["z"].as_f64().unwrap_or(0.0) })
                    .collect()
            });
            let (x, y, z) = sl::choose_origin(p.as_deref());
            json!({ "x": js::jnum(x), "y": js::jnum(y), "z": js::jnum(z) })
        })
        .collect();
    assert_same(&o["chooseOrigin"], &json!(got), "chooseOrigin");
    let mut got = Vec::new();
    for p in list(&i["pkgs"]) {
        for u in ["m", "ft", "x"] {
            got.push(json!(sl::refs_from_package(&p, u)));
        }
    }
    assert_same(&o["refsFromPackage"], &nulls(json!(got)), "refsFromPackage");
    let mut got = Vec::new();
    for c in list(&i["changes"]) {
        for l in list(&i["chLinks"]) {
            for u in ["m", "ft", "x"] {
                got.push(sl::change_to_project(&c, &l, u));
            }
        }
    }
    assert_same(&o["changeToProject"], &nulls(json!(got)), "changeToProject");
    let got: Vec<Value> = list(&i["siteRefs"]).iter().map(|l| json!(sl::clean_site_refs(l))).collect();
    assert_same(&o["cleanSiteRefs"], &json!(got), "cleanSiteRefs");
}

#[test]
fn incoming_pads_and_parcels() {
    let o = oracle();
    let i = &o["in"];
    let changes = list(&i["changes"]);
    let link = &i["chLinks"][0];
    let got: Vec<Value> = ["m", "ft"]
        .iter()
        .map(|u| {
            let mut apply = |ch: &Value| -> Result<Value, String> {
                match ch["id"].as_str().unwrap_or("") {
                    "lot:b" => Err("sl.err.x".into()),
                    "wall:p:3" => Ok(json!({ "ok": false, "problems": ["sl.problem.a", "sl.problem.b"] })),
                    "lot:c" => {
                        if ch["units"] == json!("ft") {
                            Err("plain".into())
                        } else {
                            Ok(Value::Null)
                        }
                    }
                    _ => Ok(json!({ "ok": true, "problems": [] })),
                }
            };
            json!(sl::apply_incoming(u, &changes, link, &mut apply))
        })
        .collect();
    assert_same(&o["applyIncoming"], &json!(got), "applyIncoming");
    let (mut p, _) = Project::from_json(&i["start"]).expect("project");
    let refs = list(&i["refs"]);
    let nobody = |_: f64, _: f64| None;
    let got: Vec<Value> = refs
        .iter()
        .map(|r| {
            let id = sl::pad_from_ref(&mut p, r, &nobody);
            json!({ "id": id, "pads": p.state["pads"], "seq": p.state["seq"] })
        })
        .collect();
    assert_same(&o["pads"], &json!(got), "padFromRef");
    let got: Vec<Value> = refs
        .iter()
        .map(|r| {
            let id = sl::parcel_from_ref(&mut p, r);
            json!({ "id": id, "parcels": p.state["parcels"], "seq": p.state["seq"] })
        })
        .collect();
    assert_same(&o["parcels"], &json!(got), "parcelFromRef");
}
