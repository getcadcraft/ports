//! corridor.js (0.17.0) `walkTemplates`: feature-template `ranges` (`rangeControl`), `noEnd` sides (`edgeEnd`, and an end condition's own
//! tie to the ground taken off), against `corridorPatch` run under Node.
//! Oracle: `APP=<0.17.0 app folder> node --import ./loader.mjs tests/oracle_js_w4_v2/co_oracle.mjs > tests/data/corridor_ranges_oracle.json`.
mod oracle_util;
use cc_civil::alignment::{Pi, build_alignment};
use cc_civil::corridor::{corridor_patch, read_assembly};
use cc_civil::js::J;
use cc_civil::profile::{build_profile, read_pvi};
use cc_civil::tin::{ZPt, build_surface};
use oracle_util::assert_same;
use serde_json::{Value, json};

fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
fn num(v: &Value) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}

#[test]
fn ranges_and_no_end_sides_match_the_javascript() {
    let o: Value = serde_json::from_str(include_str!("data/corridor_ranges_oracle.json")).unwrap_or(Value::Null);
    let pis: Vec<Pi> = list(&o["pis"]).iter().map(|p| Pi { x: num(&p["x"]), y: num(&p["y"]), r: num(&p["r"]), ..Pi::default() }).collect();
    let al = build_alignment(&pis, 0.0);
    let pvis: Vec<_> = list(&o["pvis"]).iter().map(read_pvi).collect();
    let pr = build_profile(&pvis);
    let pts: Vec<ZPt> = list(&o["pts"]).iter().map(|p| ZPt { x: num(&p["x"]), y: num(&p["y"]), z: p["z"].as_f64() }).collect();
    let Some(surface) = build_surface(&pts, &[], None, 0.0).surface else { panic!("no surface") };
    let cases = list(&o["cases"]);
    assert!(cases.len() >= 12);
    for c in cases {
        let name = c["k"].as_str().unwrap_or("");
        let mut asm_json = json!({ "step": 25, "templates": o["templates"], "regions": c["asm"]["regions"] });
        if !list(&c["asm"]["ranges"]).is_empty() {
            asm_json["ranges"] = c["asm"]["ranges"].clone();
        }
        let asm = read_assembly(&asm_json, "ft");
        let cp = corridor_patch(&surface, Some(&al), Some(&pr), &asm);
        let info = cp.info.j();
        let sections: Vec<Value> = list(&info["sections"]).iter().map(|s| json!({ "sta": s["sta"], "L": s["L"], "R": s["R"] })).collect();
        let want = &c["r"];
        assert_eq!(want["problems"].as_array().map_or(0, Vec::len), cp.patch.problems.len(), "{name}: problems");
        {
            assert_eq!(want["breaklines"].as_u64(), Some(cp.patch.breaklines.len() as u64), "{name}: breaklines");
        }
        assert_same(&want["sections"], &json!(sections), name);
        assert_eq!(want["points"].as_u64(), Some(cp.patch.points.len() as u64), "{name}: points");
        let lines: Vec<Value> = cp
            .info
            .lines
            .iter()
            .map(|(k, v)| json!({ "k": k, "n": v.len(), "sx": v.iter().map(|p| p.x).sum::<f64>(), "sy": v.iter().map(|p| p.y).sum::<f64>(), "sz": v.iter().map(|p| p.z).sum::<f64>() }))
            .collect();
        assert_same(&want["lines"], &json!(lines), &format!("{name} lines"));
    }
}
