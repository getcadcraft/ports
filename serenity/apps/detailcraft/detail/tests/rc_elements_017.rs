//! rc/elements.js of DetailCraft 0.17.0 against the JS run under node: elementBars + checkElement of beams (set-out rules per layer,
//! per-bar laps, skin bars in pieces, 90 degree stirrups), columns (cross-ties, 90 degree ties, bars of two sizes), slabs and walls
//! (castAbove, edge U-bars by rule, openings at a wall's foot, trimmers short of room) and members with a dapped end or a corbel
//! (MW.1506); the private helpers beamLayerBars, pruneLapBars, endSteps and castAbove.
//!
//! Oracle data: tests/data/rc_elements_017_{,beams_,cols_,panels_}oracle.json, made with
//!   DC_APP=<DetailCraft 0.17.0 app folder> node o_el017.mjs out.json scene.json
//! (o_el017.mjs copies app/rc/elements.js with its private names exported, the app folder is not touched; scene.json = the nine
//! elements of the 0.16 test scene). Every expected value is what the 0.17.0 JS returned; numbers compare to 1e-9.
//! The 0.16 data files (element_bars_oracle.json, check_element_oracle.json, rc_elements_oracle.json) are kept as they were: they
//! pinned the old closed tie (dims.C 75.0 and cut length 1358.5 where 0.17 gives 75.0019 and 1425.9); the in-file tests of
//! rc/elements.rs now read the 0.17 run of the same scene.

mod common;
use cc_detail::rc::elements as el;
use common::{arr, deq, n};
use serde_json::{Map, Value, json};

fn load(s: &str) -> Value {
    serde_json::from_str(s).unwrap_or(Value::Null)
}
fn has_bar(name: &str) -> bool {
    !cc_detail::rc_detail::bar_of(name).is_null()
}
fn run_cases(cases: &Value) {
    for case in arr(cases) {
        let name = case["name"].as_str().unwrap_or("");
        let settings = el::clean_settings(Some(&case["settings"]));
        let mut elements: Vec<Value> = Vec::new();
        for e in arr(&case["scene"]) {
            let r = el::clean_element(&e, &has_bar);
            assert_eq!(r["ok"], json!(true), "{name}: scene element refused: {}", r["code"]);
            let mut rec = Map::new();
            rec.insert("id".into(), e["id"].clone());
            rec.insert("phase".into(), json!(1));
            if let Some(ob) = r["element"].as_object() {
                for (k, v) in ob {
                    rec.insert(k.clone(), v.clone());
                }
            }
            elements.push(Value::Object(rec));
        }
        let footings = vec![
            json!({ "id": "f1", "x": 0, "y": 0, "top": 0, "L": 300, "B": 300, "rotation": 0, "starters": { "on": true, "bar": "#8", "projection": 600 } }),
        ];
        let ctx = el::Ctx { settings: &settings, elements: &elements, footings: &footings };
        let want = case["out"].as_object().cloned().unwrap_or_default();
        assert!(!want.is_empty(), "{name}: no expected members");
        for e in &elements {
            let id = e["id"].as_str().unwrap_or("");
            let Some(w) = want.get(id) else { continue };
            let placed = case["placed"].get(id).filter(|p| !p.is_null());
            let res = el::element_bars_placed(e, &ctx, placed);
            deq(&res, &w["res"], &format!("{name} {id} bars"));
            let checks = el::check_element(e, &res, &ctx);
            deq(&Value::Array(checks), &w["checks"], &format!("{name} {id} checks"));
        }
    }
}

#[test]
fn beams_017() {
    let o = load(include_str!("data/rc_elements_017_beams_oracle.json"));
    run_cases(&o);
    // the set-out rules came through: a refused rule is told, the typed count is kept
    let b = arr(&o)[0]["out"]["m1"]["res"]["info"]["setIssues"].clone();
    assert!(arr(&b).iter().any(|q| q["beam"] == json!(true)));
    // per-bar laps: bars of the long beam carry their own places
    let laps = arr(&arr(&o)[0]["out"]["m2"]["res"]["laps"]);
    assert!(laps.iter().any(|l| l["bars"].as_array().is_some_and(|b| !b.is_empty())));
    let checks = arr(&arr(&o)[0]["out"]["m2"]["checks"]);
    assert!(checks.iter().any(|c| c["code"] == json!("lap-bar-gone")));
}

#[test]
fn columns_and_placed_017() {
    let o = load(include_str!("data/rc_elements_017_cols_oracle.json"));
    run_cases(&o);
    // cross-ties are placed, the 90 degree tie has its own shape, and a dapped beam carries the dap's bars and a profile
    let k1 = &arr(&o)[0]["out"]["k1"]["res"];
    assert!(arr(&k1["groups"]).iter().any(|g| g["role"] == json!("xtie")));
    assert!(arr(&k1["groups"]).iter().any(|g| g["shape"] == json!("T90")));
    assert!(
        arr(&arr(&o)[2]["out"]["d1"]["res"]["body"]["solids"]).len() > 1 || arr(&o)[2]["out"]["d1"]["res"]["body"].get("profile").is_some()
    );
}

#[test]
fn panels_017() {
    let o = load(include_str!("data/rc_elements_017_panels_oracle.json"));
    run_cases(&o);
    let checks = arr(&arr(&o)[0]["out"]["p3"]["checks"]);
    assert!(checks.iter().any(|c| c["code"] == json!("trim-short") || c["code"] == json!("trim")));
}

#[test]
fn private_helpers_017() {
    let o = load(include_str!("data/rc_elements_017_oracle.json"));
    let p = &o["private"];
    for r in arr(&p["beamLayerBars"]) {
        let el_j = json!({ "w": r["w"], "cover": r["cover"] });
        let got = el::beam_layer_bars(&el_j, &r["spec"], n(&r["stDb"]), n(&r["db"]));
        let w = &r["r"];
        deq(&json!(got.ys), &w["ys"], "ys");
        assert_eq!(got.pitch.is_some(), !w["pitch"].is_null());
        if let Some(pt) = got.pitch {
            assert!(common::close(pt, n(&w["pitch"])));
        }
        assert_eq!(got.refused.is_some(), !w["refused"].is_null());
        if let Some(rf) = &got.refused {
            assert_eq!(rf["code"], w["refused"]["code"]);
            deq(&rf["vars"], &w["refused"]["vars"], "refused vars");
        }
        assert!(common::close(got.y_max, n(&w["yMax"])));
    }
    for r in arr(&p["pruneLapBars"]) {
        let mut lp = r["lp"].clone();
        el::prune_lap_bars(&r["el"], &mut lp);
        deq(&lp, &r["after"], "pruneLapBars");
    }
    for r in arr(&p["endSteps"]) {
        assert!(common::close(el::end_steps(n(&r["zl"]), n(&r["es"])), n(&r["r"])), "endSteps {r}");
    }
    for r in arr(&p["castAbove"]) {
        let s = json!({ "code": r["code"] });
        assert_eq!(el::cast_above(&s, n(&r["below"]), n(&r["h"])), r["r"].as_bool().unwrap_or(false), "castAbove {r}");
    }
}
