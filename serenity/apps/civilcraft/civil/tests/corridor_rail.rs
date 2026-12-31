//! corridor.js (0.17.0) `corridorPatch` with `A.rail.on`: a TRACK instead of a road (0.7.1 71.26) — sections with `track`, the ballast top and the
//! daylight cast from the cess edge, the extra lines (SLP_L, BSH_R, BTOE_L, CESS_R …), `info.rail` (plan, quantities, `at(sta)`).
//! Oracle: `APP=<0.17.0 app folder> node --import ./loader.mjs tests/oracle_js_w5_v2/rail_corridor_oracle.mjs > tests/data/corridor_rail_oracle.json`.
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
fn a_track_corridor_matches_the_javascript() {
    let o: Value = serde_json::from_str(include_str!("data/corridor_rail_oracle.json")).unwrap_or(Value::Null);
    let pis: Vec<Pi> = list(&o["pis"]).iter().map(|p| Pi { x: num(&p["x"]), y: num(&p["y"]), r: num(&p["r"]), ..Pi::default() }).collect();
    let al = build_alignment(&pis, 0.0);
    let pvis: Vec<_> = list(&o["pvis"]).iter().map(read_pvi).collect();
    let pr = build_profile(&pvis);
    let pts: Vec<ZPt> = list(&o["pts"]).iter().map(|p| ZPt { x: num(&p["x"]), y: num(&p["y"]), z: p["z"].as_f64() }).collect();
    let Some(surface) = build_surface(&pts, &[], None, 0.0).surface else { panic!("no surface") };
    let cases = list(&o["cases"]);
    assert_eq!(cases.len(), 6);
    let mut tracks = 0;
    for c in cases {
        let name = c["k"].as_str().unwrap_or("");
        let units = c["units"].as_str().unwrap_or("m");
        let asm_json = json!({ "step": c["step"], "rail": c["rail"] });
        let mut asm = read_assembly(&asm_json, units);
        asm.units = units.to_string();
        let cp = corridor_patch(&surface, Some(&al), Some(&pr), &asm);
        let info = cp.info.j();
        let want = &c["r"];
        assert_eq!(want["problems"].as_array().map_or(0, Vec::len), cp.patch.problems.len(), "{name}: problems");
        assert_eq!(want["breaklines"].as_u64(), Some(cp.patch.breaklines.len() as u64), "{name}: breaklines");
        assert_eq!(want["points"].as_u64(), Some(cp.patch.points.len() as u64), "{name}: points");
        let secs = list(&info["sections"]);
        let wsecs = list(&want["sections"]);
        assert_eq!(secs.len(), wsecs.len(), "{name}: sections");
        for (i, (s, w)) in secs.iter().zip(&wsecs).enumerate() {
            let m = format!("{name} section {i}");
            assert_same(&json!({ "sta": w["sta"], "L": w["L"], "R": w["R"] }), &json!({ "sta": s["sta"], "L": s["L"], "R": s["R"] }), &m);
            if w["track"].is_null() {
                assert!(s.get("track").is_none_or(Value::is_null), "{m}: no track");
                continue;
            }
            tracks += 1;
            // the first, middle and last section carry the shape: compare every key the JS wrote
            for (k, wv) in w["track"].as_object().cloned().unwrap_or_default() {
                assert_same(&wv, &s["track"][&k], &format!("{m} track.{k}"));
            }
        }
        let lines: Vec<Value> = cp
            .info
            .lines
            .iter()
            .map(|(k, v)| json!({ "k": k, "n": v.len(), "sx": v.iter().map(|p| p.x).sum::<f64>(), "sy": v.iter().map(|p| p.y).sum::<f64>(), "sz": v.iter().map(|p| p.z).sum::<f64>() }))
            .collect();
        assert_same(&want["lines"], &json!(lines), &format!("{name} lines"));
        // info.rail
        if want["rail"].is_null() {
            assert!(cp.info.rail.is_none(), "{name}: no rail");
            continue;
        }
        let rail = cp.info.rail.clone().unwrap_or(Value::Null);
        // (the cant plan's warning texts are catalog words the Rust leaves as keys until a host says them: compare the rest)
        let no_text = |v: &Value| {
            let mut v = v.clone();
            if let Some(ws) = v.get_mut("warnings").and_then(Value::as_array_mut) {
                for w in ws {
                    if let Some(m) = w.as_object_mut() {
                        m.remove("text");
                    }
                }
            }
            v
        };
        assert_same(&no_text(&want["rail"]["plan"]), &no_text(&rail["plan"]), &format!("{name} rail.plan"));
        for k in ["rail", "units", "quantities"] {
            assert_same(&want["rail"][k], &rail[k], &format!("{name} rail.{k}"));
        }
        for (want_at, sta) in list(&want["rail"]["at"]).iter().zip([0.0, 37.5, 250.0, 333.3, 777.0]) {
            let got = cp.info.rail_at(&pr, sta).unwrap_or(Value::Null);
            assert_same(want_at, &got, &format!("{name} at({sta})"));
        }
    }
    assert!(tracks >= 4 * 31 - 1, "tracks compared: {tracks}");
}
