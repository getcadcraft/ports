//! JS-oracle test for `cc_m3d::smlib_convert_nurbs` (kernel-smlib/convert.js of the 0.17.0 tree, run under Node with the cc-nurbs JS
//! modules as `N`): `toCcNurbs` over the kernel's box / cylinder / sphere / cut solids (every refusal) and over solids made by cc-nurbs
//! (a box, a cylinder, a sphere, a box with a face laid out as a NURBS patch or a free-form one, a fitted edge, a cylinder whose top
//! circle is two fitted arcs), with the patch set it writes; then `fromCcNurbs` over each of those patch sets, over patch sets made by
//! cc-nurbs and over the refusals (no solid, no topology), with sphere frames; `cutAtSeams` is reached by the cylinder with spline
//! arcs (one spline crosses the seam and is cut). Expected values are the Node output (`data/smlib_to_cc_oracle.json`):
//!   node tests/smlib_to_cc_oracle.mjs <app folder of the 0.17.0 JS> tests/data/smlib_convert_oracle.json > tests/data/smlib_to_cc_oracle.json
//! Numbers agree to 1e-9; the refusal and its variables exactly.

mod nurbs_g3_util;

use cc_m3d::nurbs_doc as nd;
use cc_m3d::smlib_convert_nurbs::{self as cv, Frame};
use nurbs_g3_util::*;
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/smlib_to_cc_oracle.json");

/// A refusal's `why` and `vars`.
struct Refused2(String, Value);

fn doc_of(v: &Value) -> Option<nd::Doc> {
    nd::clean_doc(v, &nd::CAPS).ok()
}
fn refusal(name: &str, got: &Refused2, want: &Value) {
    assert_eq!(want["refused"].as_str(), Some(got.0.as_str()), "{name}: refusal");
    if !want["vars"].is_null() {
        same(&format!("{name}: vars"), &got.1, &want["vars"]);
    }
}
fn plain_json(p: &cv::Plain) -> Value {
    p.to_json()
}

#[test]
fn to_cc_nurbs_matches_js() {
    let want = parse(ORACLE);
    let (mut ok, mut refused) = (0, 0);
    for c in list(&want["cases"]) {
        let name = c["name"].as_str().unwrap_or("?");
        let o = &c["opts"];
        let got = cv::to_cc_nurbs(&c["topo"], o["name"].as_str().unwrap_or(""), o["tol"].as_f64());
        let to = &c["to"];
        match got {
            Err(e) => {
                refusal(&format!("{name} to"), &Refused2(e.why, e.vars), to);
                refused += 1;
                continue;
            }
            Ok(r) => {
                assert!(to["refused"].is_null(), "{name}: JS refused {}, Rust did not", to["refused"]);
                let mut got_doc = nd::to_json(&r.doc);
                if name == "mbox-free-face-fitted" {
                    // The face's fingerprint (`sig`, FNV-1a over the exact bits of its polygon trim) differs from the JS's here and
                    // only here: the free-form face has a fitted spline in its loop and the sampled polygon differs in the last
                    // bits (every number of the document agrees to 1e-9, the comparison below). Every other sig is compared.
                    assert_ne!(
                        got_doc["solids"][0]["brep"]["sig"][0], to["doc"]["solids"][0]["brep"]["sig"][0],
                        "the known sig difference is gone: compare it"
                    );
                    got_doc["solids"][0]["brep"]["sig"][0] = to["doc"]["solids"][0]["brep"]["sig"][0].clone();
                }
                same(&format!("{name}: doc"), &got_doc, &to["doc"]);
                match (&r.fitted, &r.measured) {
                    (Some((n, dev, gap)), Some(m)) => {
                        same(&format!("{name}: fitted"), &json!({ "edges": n, "dev": dev, "gap": gap }), &to["fitted"]);
                        assert_eq!(r.free_faces as f64, to["freeFaces"].as_f64().unwrap_or(-1.0), "{name}: freeFaces");
                        same(
                            &format!("{name}: measured"),
                            &json!({ "volume": m.volume, "area": m.area, "method": m.method, "fitted": m.fitted, "dev": m.dev }),
                            &to["measured"],
                        );
                    }
                    _ => assert!(to["fitted"].is_null() && to["measured"].is_null(), "{name}: JS has fitted/measured"),
                }
                ok += 1;
                // and back: fromCcNurbs over the patch set
                let from = &c["from"];
                match cv::from_cc_nurbs(&r.doc, &[]) {
                    Ok(p) => {
                        assert!(from["refused"].is_null(), "{name}: JS refused the way back: {}", from["refused"]);
                        same(&format!("{name}: from"), &plain_json(&p), from);
                    }
                    Err(e) => refusal(&format!("{name} from"), &Refused2(e.why, e.vars), from),
                }
            }
        }
    }
    eprintln!("toCcNurbs: {ok} written, {refused} refused");
    assert!(ok >= 9 && refused >= 8);
}

#[test]
fn from_cc_nurbs_matches_js() {
    let want = parse(ORACLE);
    let mut n = 0;
    for c in list(&want["froms"]) {
        let name = c["name"].as_str().unwrap_or("?");
        let doc = doc_of(&c["data"]["doc"]).unwrap_or_else(nd::new_doc);
        let frames: Vec<Frame> = list(&c["frames"])
            .iter()
            .filter_map(|f| {
                let z = f[1]["z"].as_array().filter(|a| a.len() == 3)?;
                Some(Frame {
                    face: f[0].as_u64()? as usize,
                    z: [num(&z[0]), num(&z[1]), num(&z[2])],
                    turn: f[1]["turn"].as_u64().unwrap_or(0) as usize,
                })
            })
            .collect();
        let out = &c["out"];
        match cv::from_cc_nurbs(&doc, &frames) {
            Ok(p) => {
                assert!(out["refused"].is_null(), "{name}: JS refused {}", out["refused"]);
                same(&format!("{name}: out"), &plain_json(&p), out);
            }
            Err(e) => refusal(name, &Refused2(e.why, e.vars), out),
        }
        n += 1;
    }
    assert!(n >= 8);
}

#[test]
fn a_spline_that_crosses_the_seam_is_cut() {
    let want = parse(ORACLE);
    let c = list(&want["cases"]).into_iter().find(|c| c["name"] == "mcyl-spline-arcs").unwrap_or(Value::Null);
    assert_eq!(c["from"]["handover"]["cuts"], json!(1));
    let to = cv::to_cc_nurbs(&c["topo"], "part", None).map(|r| r.doc);
    let p = to.ok().and_then(|d| cv::from_cc_nurbs(&d, &[]).ok());
    assert_eq!(p.map(|p| p.handover.cuts), Some(1));
}
