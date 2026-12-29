//! desckeys.js (0.17.0): `cleanDescKeys` (layer, es, existing), `cleanLineCodes` (curve codes pc / pt), `parseDesc`, `figures` (curves,
//! heightless line codes), `figureLine` and `pointStyler`, against the module run under Node.
//! Oracle: `APP=<0.17.0 app folder> node --import ./loader.mjs tests/oracle_js_w4_v2/dk_oracle.mjs > tests/data/desckeys_w4_oracle.json`.
mod oracle_util;
use cc_civil::desckeys::*;
use cc_civil::js::J;
use cc_civil::points::Pt;
use oracle_util::assert_same;
use serde_json::{Value, json};

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/desckeys_w4_oracle.json")).unwrap_or(Value::Null)
}
fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
fn pt(v: &Value) -> Pt {
    Pt {
        n: v["n"].as_str().unwrap_or("").to_string(),
        x: v["x"].as_f64().unwrap_or(f64::NAN),
        y: v["y"].as_f64().unwrap_or(f64::NAN),
        z: v["z"].as_f64(),
        d: v["d"].as_str().unwrap_or("").to_string(),
        blk: None,
    }
}
fn line_codes(v: &Value) -> LineCodes {
    let opt = |k: &str| v.get(k).filter(|x| x.is_array()).map(|a| list(a).iter().map(|s| s.as_str().unwrap_or("").to_string()).collect());
    let l = |k: &str| opt(k).unwrap_or_default();
    LineCodes { on: v["on"] != json!(false), begin: l("begin"), end: l("end"), close: l("close"), pc: opt("pc"), pt: opt("pt") }
}
fn xyz(p: &cc_civil::geo::P3) -> Value {
    json!({ "x": p.x, "y": p.y, "z": p.z })
}

#[test]
fn keys_and_line_codes_are_cleaned_as_the_javascript_does() {
    let o = oracle();
    for w in list(&o["keys"]) {
        let got: Vec<Value> = clean_desc_keys(Some(&w["l"])).iter().map(|k| k.j()).collect();
        assert_same(&w["r"], &json!(got), &format!("cleanDescKeys {}", w["l"]));
    }
    for w in list(&o["codes"]) {
        let input = if w["c"] == json!("$undefined") { None } else { Some(&w["c"]) };
        assert_same(&w["r"], &clean_line_codes(input).j(), &format!("cleanLineCodes {}", w["c"]));
    }
}

#[test]
fn descriptions_parse_with_curve_codes() {
    let o = oracle();
    let lcs = [
        clean_line_codes(Some(&json!({ "pc": ["PC"], "pt": ["PT"] }))),
        clean_line_codes(Some(&json!({ "on": false, "pc": ["PC"], "pt": ["PT"] }))),
        default_line_codes(),
    ];
    assert!(list(&o["parse"]).len() > 50);
    for w in list(&o["parse"]) {
        let lc = &lcs[w["lc"].as_u64().unwrap_or(0) as usize];
        let p = parse_desc_full(w["d"].as_str().unwrap_or(""), lc);
        let mut got = json!({ "code": p.code, "ctrl": p.ctrl, "rest": p.rest });
        if let Some(c) = p.curve {
            got["curve"] = json!(c);
        }
        assert_same(&w["r"], &got, &format!("parseDesc {} {}", w["d"], w["lc"]));
    }
}

#[test]
fn figures_carry_their_curves_and_figure_line_draws_them() {
    let o = oracle();
    for w in list(&o["figs"]) {
        let pts: Vec<Pt> = list(&w["pts"]).iter().map(pt).collect();
        let keys = clean_desc_keys(Some(&w["keys"]));
        let only: Option<Vec<String>> = w.get("only").map(|a| list(a).iter().map(|s| s.as_str().unwrap_or("").to_string()).collect());
        let f = figures(&pts, &keys, &line_codes(&w["lc"]), only.as_deref());
        let got: Vec<Value> = f.iter().map(|x| x.j()).collect();
        let what = format!("figures {} {}", w["k"], w["lk"]);
        assert_same(&w["figs"], &json!(got), &what);
        if w.get("lines").is_some() {
            let lines: Vec<Value> = f.iter().map(|x| json!(figure_line(x).iter().map(xyz).collect::<Vec<_>>())).collect();
            assert_same(&w["lines"], &json!(lines), &format!("figureLine {} {}", w["k"], w["lk"]));
        }
    }
    for w in list(&o["line"]) {
        let pts: Vec<Pt> = list(&w["f"]["pts"])
            .iter()
            .map(|p| Pt {
                n: String::new(),
                x: p["x"].as_f64().unwrap_or(0.0),
                y: p["y"].as_f64().unwrap_or(0.0),
                z: p["z"].as_f64(),
                d: String::new(),
                blk: None,
            })
            .collect();
        let curves: Vec<(usize, usize)> =
            list(&w["f"]["curves"]).iter().map(|c| (c[0].as_u64().unwrap_or(0) as usize, c[1].as_u64().unwrap_or(0) as usize)).collect();
        let f = Figure { code: String::new(), group: String::new(), pts, closed: false, coded: false, curves };
        let got: Vec<Value> = figure_line(&f).iter().map(xyz).collect();
        assert_same(&w["r"], &json!(got), &format!("figureLine {}", w["f"]));
    }
}

#[test]
fn point_styler_styles_the_points_of_styled_keys() {
    let o = oracle();
    for w in list(&o["styler"]) {
        let keys = clean_desc_keys(Some(&w["keys"]));
        let f = point_styler(&keys);
        assert_eq!(f.is_some(), w["hasFn"] == json!(true), "pointStyler has a function {}", w["keys"]);
        let Some(f) = f else { continue };
        let pts: Vec<Pt> = list(&w["pts"])
            .iter()
            .map(|p| Pt { n: String::new(), x: 0.0, y: 0.0, z: None, d: p["d"].as_str().unwrap_or("").to_string(), blk: None })
            .collect();
        let got: Vec<Value> = pts.iter().map(|p| f(p).map_or(Value::Null, |s| s.j())).collect();
        assert_same(&w["r"], &json!(got), &format!("pointStyler {}", w["keys"]));
    }
}
