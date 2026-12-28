//! The rest of drawing-color.js (0.17.0) against the JS:
//! `node tests/drawing_color_rest_oracle.mjs <partcraft-0.17.0>/app > tests/data/drawing_color_rest_oracle.json`
//! (every case is replayed; the drawing and the sheet are the ones the oracle used).

mod common;

use cc_part::drawing_color as k;
use cc_part::jv;
use common::compare;
use serde_json::{Value, json};
use std::collections::HashSet;

const DATA: &str = include_str!("data/drawing_color_rest_oracle.json");

fn strs(v: Option<&Value>) -> Vec<Value> {
    jv::arr(v).to_vec()
}
fn flag(a: &Value, f: &str) -> bool {
    a.get(f).is_some()
}

#[test]
fn drawing_color_matches_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let (mut bad, mut missing) = (Vec::new(), 0usize);
    let cases = jv::arr(root.get("cases"));
    for (n, c) in cases.iter().enumerate() {
        let op = jv::s(c, "op");
        let a = &c["args"];
        let mut d = root["drawing"].clone();
        let got: Result<Value, String> = match op {
            "setLineColor" => {
                if flag(a, "only") {
                    d = json!({"lineColors": {"visible": "#ff0000"}});
                } else if flag(a, "empty") {
                    d = json!({});
                }
                k::set_line_color(&mut d, jv::s(a, "k"), a.get("c"));
                Ok(d)
            }
            "colorableIds" => {
                let ids = strs(a.get("ids"));
                Ok(Value::Array(k::colorable_ids(if flag(a, "d") { None } else { Some(&d) }, &ids)))
            }
            "colorOf" => Ok(k::color_of(if flag(a, "d") { None } else { Some(&d) }, a.get("id"))),
            "setColor" => {
                k::set_color(&mut d, &strs(a.get("ids")), a.get("c"));
                Ok(d)
            }
            "setDefaultColor" => {
                if flag(a, "bare") {
                    d = if a["c"].is_null() { json!({"colors": {"notes": "#102030"}}) } else { json!({}) };
                }
                k::set_default_color(&mut d, jv::s(a, "kind"), a.get("c"));
                Ok(d)
            }
            "idsNow" => {
                let set = k::ids_now(if flag(a, "d") { None } else { Some(&d) });
                Ok(
                    json!({"size": set.len(), "has": jv::arr(a.get("probes")).iter().map(|p| Value::Bool(set.contains(&k::id_key(Some(p))))).collect::<Vec<_>>()}),
                )
            }
            "startColors" => {
                let had: HashSet<String> = if flag(a, "idsNow") {
                    let before = k::ids_now(Some(&d));
                    d["items"]
                        .as_array_mut()
                        .map(|i| i.extend([json!({"id": "new1", "kind": "note"}), json!({"id": "new2", "kind": "fcf"})]));
                    d["dims"].as_array_mut().map(|i| i.push(json!({"id": "new3"})));
                    before
                } else {
                    jv::arr(a.get("had")).iter().map(|x| k::id_key(Some(x))).collect()
                };
                if flag(a, "noColors") {
                    jv::del(&mut d, "colors");
                }
                if flag(a, "partial") {
                    jv::set(&mut d, "colors", json!({"notes": "#aaaaaa"}));
                }
                k::start_colors(&mut d, &had);
                Ok(d)
            }
            "rgbUnit" => Ok(json!(k::rgb_unit(jv::s(a, "hex")).map(jv::num))),
            "palette" => Ok(json!({
                "PALETTE": k::PALETTE.iter().map(|(n, c)| json!([n, c])).collect::<Vec<_>>(),
                "COLOR_KINDS": k::COLOR_KINDS, "LINE_KINDS": k::LINE_KINDS
            })),
            "blackSheet" => {
                let mut s = root["sheet"].clone();
                if flag(a, "stamp") {
                    let st = match a["stamp"].as_str() {
                        Some("nocolor") => json!({"text": "OK"}),
                        Some("null") => Value::Null,
                        _ => json!({"text": "DRAFT", "color": {"rgb": [1, 0, 0], "aci": 1, "hex": "#ff0000"}, "x": 1}),
                    };
                    jv::set(&mut s, "statusStamp", st);
                }
                if flag(a, "nolc") {
                    jv::del(&mut s, "lineColors");
                }
                if flag(a, "empty") {
                    for key in ["strokes", "fills", "texts"] {
                        jv::set(&mut s, key, json!([]));
                    }
                }
                if flag(a, "nostrokes") {
                    jv::del(&mut s, "strokes");
                }
                if flag(a, "order") {
                    s = json!({"texts": [{"s": 1, "color": "#fff"}], "extra": 1, "fills": [], "lineColors": {}, "strokes": [{"color": "x"}]});
                }
                k::black_sheet(&s).ok_or_else(|| "Cannot read properties of undefined (reading 'map')".to_string())
            }
            other => Err(format!("unknown op {other}")),
        };
        // a JS throw has the engine's own words: only that it threw is checked
        if let Some(Value::String(_)) = c["out"].get("err") {
            if got.is_ok() {
                bad.push(format!("#{n} {op}: JS threw, Rust answered"));
            }
            continue;
        }
        let want = c["out"].clone();
        compare(n, op, &want, got, &mut bad, &mut missing);
    }
    assert!(
        bad.is_empty(),
        "{} of {} cases differ:\n{}",
        bad.len(),
        cases.len(),
        bad.iter().take(30).cloned().collect::<Vec<_>>().join("\n")
    );
}
