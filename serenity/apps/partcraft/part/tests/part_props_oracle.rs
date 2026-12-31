//! prop-codes.js, part-props.js and qrcode.js (0.17.0) against the JS: `node tests/oracle_js/part_props.mjs <partcraft-0.17.0>/app >
//! tests/data/part_props_oracle.json`. fillCodes / fillNote on 23 texts, paramText in 17 unit settings (cm, m, ft, in with places and
//! fractions, feet-inches, a unit of one's own), valueTextOf on 24 properties (chains, circles, symbols, a 500-character cut),
//! partLookup, standardText, readProps on 47 files, 8 scripts of changes (add, set, rename, kind, choices, move, remove, load),
//! template files, isDate, and the QR code's names, facts, problems, rectangles, reader and dependencies. The JS encoder's answers are
//! saved in the file and given back through the `QrEncoder` the Rust side asks for. Floats to 1e-9.

mod p1common;

use cc_part::jv;
use cc_part::part_props::*;
use cc_part::prop_codes::*;
use cc_part::qrcode::*;
use p1common::same;
use serde_json::{Map, Value, json};
use std::collections::HashMap;

const DATA: &str = include_str!("data/part_props_oracle.json");

fn num(v: &Value) -> f64 {
    match v {
        Value::String(t) if t == "NaN" => f64::NAN,
        Value::String(t) if t == "Inf" => f64::INFINITY,
        Value::String(t) if t == "-Inf" => f64::NEG_INFINITY,
        other => other.as_f64().unwrap_or(f64::NAN),
    }
}

struct Recorded {
    by: HashMap<(String, String), Qr>,
    max: HashMap<String, usize>,
}
impl QrEncoder for Recorded {
    fn encode(&self, text: &str, ecc: &str) -> Qr {
        let ecc = if ["L", "M", "Q", "H"].contains(&ecc) { ecc } else { "M" };
        self.by.get(&(text.to_string(), ecc.to_string())).cloned().unwrap_or_default()
    }
    fn max_bytes(&self, ecc: &str) -> usize {
        self.max.get(ecc).copied().unwrap_or(0)
    }
    fn runs(&self, modules: &[u8], n: usize) -> Vec<Run> {
        let mut out = Vec::new();
        for y in 0..n {
            let mut x = 0;
            while x < n {
                if modules.get(y * n + x).copied().unwrap_or(0) == 0 {
                    x += 1;
                    continue;
                }
                let mut e = x;
                while e < n && modules.get(y * n + e).copied().unwrap_or(0) != 0 {
                    e += 1;
                }
                out.push(Run { x, y, w: e - x });
                x = e;
            }
        }
        out
    }
}

fn recorded(root: &Value) -> Recorded {
    let mut by = HashMap::new();
    for e in root["enc"].as_array().expect("enc") {
        let q = Qr {
            ok: e["ok"].as_bool().unwrap_or(false),
            max: e["max"].as_u64().unwrap_or(0) as usize,
            version: e["version"].as_u64().unwrap_or(0) as usize,
            size: e["size"].as_u64().unwrap_or(0) as usize,
            bytes: e["bytes"].as_u64().unwrap_or(0) as usize,
            modules: e["modules"].as_str().unwrap_or("").bytes().map(|b| b - b'0').collect(),
        };
        by.insert((e["text"].as_str().unwrap_or("").to_string(), e["ecc"].as_str().unwrap_or("").to_string()), q);
    }
    let max = root["maxBytes"].as_object().expect("max").iter().map(|(k, v)| (k.clone(), v.as_u64().unwrap_or(0) as usize)).collect();
    Recorded { by, max }
}

fn lookup_table(inside: &str) -> Option<String> {
    match inside {
        "a" => Some("A".into()),
        "b" => Some(String::new()),
        "x y" => Some("XY".into()),
        "dia" => Some("D!".into()),
        "free" => Some("F!".into()),
        "q{" => Some("Q".into()),
        "s" => Some("a\\b{c}".into()),
        _ => None,
    }
}
fn opt_s(s: Option<String>) -> Value {
    s.map_or(Value::Null, Value::String)
}
fn res(r: Result<Value, String>) -> (Option<Value>, Option<String>) {
    match r {
        Ok(v) => (Some(v), None),
        Err(e) => (None, Some(e)),
    }
}
fn step_result(part: &mut Value, s: &Value) -> Value {
    let id = s["id"].as_str().unwrap_or("");
    let r: Result<Value, String> = match s["op"].as_str().unwrap_or("") {
        "add" => add_field(part, &s["spec"]).map(|f| json!({ "field": f })),
        "setValue" => set_value(part, id, &s["value"]).map(|f| json!({ "field": f })),
        "rename" => rename_field(part, id, &s["name"]).map(|f| json!({ "field": f })),
        "setKind" => set_kind(part, id, &s["kind"]).map(|f| json!({ "field": f })),
        "setChoices" => set_choices(part, id, &s["list"]).map(|f| json!({ "field": f })),
        "move" => Ok(json!({ "moved": move_field(part, id, s["delta"].as_i64().unwrap_or(0)) })),
        "remove" => Ok(json!({ "removed": remove_field(part, id) })),
        "load" => {
            let fields: Vec<Value> = jv::arr(Some(&s["fields"])).to_vec();
            load_template(part, &fields).map(|l| json!({ "loaded": l }))
        }
        _ => Ok(Value::Null),
    };
    let r = r.unwrap_or_else(|e| json!({ "err": e }));
    json!({ "r": r, "props": part.get("props").cloned().unwrap_or(Value::Null) })
}

#[test]
fn part_props_match_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let parts: Vec<Value> = root["parts"].as_array().expect("parts").clone();
    let enc = recorded(&root);
    let mut bad: Vec<String> = Vec::new();
    let mut counts: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
    for (n, c) in root["cases"].as_array().expect("cases").iter().enumerate() {
        let op = c["op"].as_str().unwrap_or("?");
        let inp = &c["input"];
        *counts.entry(op.to_string()).or_default() += 1;
        let id = format!("#{n} {op}");
        let part = |k: &str| -> Value { parts.get(inp[k].as_u64().unwrap_or(0) as usize).cloned().unwrap_or(Value::Null) };
        let text = inp["text"].as_str().unwrap_or("");
        // (answer, refusal)
        let (ok, err): (Option<Value>, Option<String>) = match op {
            "fillCodes" => (Some(json!(fill_codes(text, &mut |i| lookup_table(i)))), None),
            "fillNote" => (Some(json!(fill_note(text, &mut |i| lookup_table(i)))), None),
            "paramText" => {
                let p = part("part");
                let name = inp["name"].as_str().unwrap_or("");
                let units = if inp.get("units").is_some() { inp.get("units") } else { p.get("sizeUnits") };
                (Some(opt_s(param_text(&p, name, units, None))), None)
            }
            "valueTextOf" => (Some(json!(value_text_of(&part("part"), inp["field"].as_u64().unwrap_or(0) as usize))), None),
            "partLookup" => {
                let p = part("part");
                let units = if inp["units"].is_null() { None } else { Some(&inp["units"]) };
                let mut lk = part_lookup(&p, units);
                (Some(opt_s(lk(inp["inside"].as_str().unwrap_or("")))), None)
            }
            "standardText" => (Some(json!(standard_text(&part("part"), inp["key"].as_str().unwrap_or("")))), None),
            "isDate" => (Some(json!(is_date(inp["s"].as_str().unwrap_or("")))), None),
            "readProps" => {
                let raw = if inp["raw"].is_null() { None } else { Some(&inp["raw"]) };
                let (o, e) = res(read_props(raw).map(|p| p.unwrap_or(Value::Null)));
                (o, e)
            }
            "steps" => {
                let mut p = inp.get("start").cloned().unwrap_or_else(|| json!({}));
                let list: Vec<Value> = jv::arr(Some(&inp["steps"])).iter().map(|s| step_result(&mut p, s)).collect();
                (Some(Value::Array(list)), None)
            }
            "propsTemplate" => (Some(json!(props_template(if inp["props"].is_null() { None } else { Some(&inp["props"]) }))), None),
            "readTemplate" => res(read_template(inp["text"].as_str().unwrap_or("")).map(Value::Array)).into(),
            "valueText" => (Some(json!(value_text(&inp["f"]))), None),
            "usesNames" => (Some(json!(uses_names(text))), None),
            "qrcodeText" => {
                let (t, m) = qrcode_text(text, &part("part"));
                (Some(json!({ "text": t, "missing": m })), None)
            }
            "codeNamesUsed" => (Some(json!(code_names_used(&part("part")))), None),
            "usesQrcode" => (Some(json!(uses_qrcode(&part("part")))), None),
            "qrcodeFacts" => (Some(qrcode_facts(&inp["f"], &enc)), None),
            "qrcodeProblem" => (
                Some(match qrcode_problem(&inp["f"], &enc) {
                    None => Value::Null,
                    Some(p) if p.vars.is_empty() => json!([p.key]),
                    Some(p) => {
                        let mut m = Map::new();
                        for (k, v) in &p.vars {
                            m.insert((*k).to_string(), v.clone());
                        }
                        json!([p.key, m])
                    }
                }),
                None,
            ),
            "qrcodeRects" => {
                let r = qrcode_rects(&inp["f"], num(&inp["grow"]), &enc);
                let sum: f64 = r.iter().map(|x| x.iter().sum::<f64>()).sum();
                let area: f64 = r.iter().map(|x| (x[2] - x[0]) * (x[3] - x[1])).sum();
                let first: Vec<_> = r.iter().take(3).collect();
                let last: Vec<_> = r.iter().skip(r.len().saturating_sub(2)).collect();
                (Some(json!({ "n": r.len(), "sum": sum, "first": first, "last": last, "area": area })), None)
            }
            "readQrcode" => {
                let mut g = json!({ "name": "qr1", "type": "qrcode", "id": "f9" });
                let mut rp = |p: &Value| -> Result<Value, String> {
                    match p["kind"].as_str() {
                        Some("bad") => Err("The plane is off the part.".to_string()),
                        Some("bad2") => Err("No dot at the end".to_string()),
                        _ => {
                            let mut q = p.clone();
                            jv::set(&mut q, "read", json!(true));
                            Ok(q)
                        }
                    }
                };
                match read_qrcode(&inp["f"], &mut g, &mut rp) {
                    Ok(()) => (Some(g), None),
                    Err(e) => (None, Some(e)),
                }
            }
            "qrcodeDeps" => {
                let nf = |n: &str| vec![json!(format!("{n}1")), json!("f9")];
                (Some(Value::Array(qrcode_deps(&inp["f"], &nf))), None)
            }
            other => {
                bad.push(format!("{id}: unknown op {other}"));
                continue;
            }
        };
        let mut here = Vec::new();
        match (c["out"].get("ok"), c["out"].get("err"), ok, err) {
            (Some(w), _, Some(g), _) => same(w, &g, &id, &mut here),
            (Some(_), _, None, Some(e)) => here.push(format!("{id}: Rust refused ({e}), the JS answered")),
            (None, Some(w), _, Some(e)) => {
                if w.as_str() != Some(e.as_str()) {
                    here.push(format!("{id}: refusal JS {w} != Rust {e:?}"));
                }
            }
            (None, Some(w), Some(_), _) => here.push(format!("{id}: the JS refused ({w}), Rust answered")),
            _ => here.push(format!("{id}: odd case")),
        }
        bad.extend(here.into_iter().take(2));
    }
    eprintln!("{counts:?}");
    assert!(bad.is_empty(), "{} differences:\n{}", bad.len(), bad.iter().take(40).cloned().collect::<Vec<_>>().join("\n"));
}
