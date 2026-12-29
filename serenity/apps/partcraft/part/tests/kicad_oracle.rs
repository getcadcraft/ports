//! kicad.js (0.17.0) against the JS: `tests/kicad_oracle.mjs` saved every answer.
//!   node tests/kicad_oracle.mjs <app dir> tests/data/kicad_oracle.json

mod fp19b;

use cc_part::jv;
use cc_part::kicad as K;
use fp19b::{arr3, replay};
use serde_json::Value;

const DATA: &str = include_str!("data/kicad_oracle.json");

fn model_json(m: Option<K::KicadModel>) -> Value {
    match m {
        None => Value::Null,
        Some(m) => jv::obj(vec![
            ("path", m.path.into()),
            ("offset", jv::nums(&m.offset)),
            ("scale", jv::nums(&m.scale)),
            ("rotate", jv::nums(&m.rotate)),
            ("hidden", m.hidden.into()),
        ]),
    }
}
fn model_in(v: &Value) -> K::KicadModel {
    K::KicadModel {
        path: String::new(),
        offset: arr3(v.get("offset")),
        scale: arr3(v.get("scale")),
        rotate: arr3(v.get("rotate")),
        hidden: false,
    }
}

fn run(fname: &str, i: &Value) -> Option<Value> {
    Some(match fname {
        "parseSexp" => match K::parse_sexp(i.as_str().unwrap_or("")) {
            Ok(v) => v,
            Err(e) => return Some(jv::obj(vec![("error", e.into())])),
        },
        "parseSexpDepth" => {
            // the input is "<length>:<opens>:<closed|open|x>": rebuilt here
            let parts: Vec<&str> = i.as_str().unwrap_or("").split(':').collect();
            let opens: usize = parts.get(1).and_then(|x| x.parse().ok()).unwrap_or(0);
            let text = match parts.get(2).copied() {
                Some("closed") => format!("{}{}", "(".repeat(opens), ")".repeat(opens)),
                Some("x") => format!("{}x", "(".repeat(opens)),
                _ => "(".repeat(opens),
            };
            match K::parse_sexp(&text) {
                Ok(v) => {
                    let (mut d, mut x) = (0.0, &v);
                    while let Some(first) = x.as_array().and_then(|a| a.first()).filter(|f| f.is_array()) {
                        x = first;
                        d += 1.0;
                    }
                    jv::num(d)
                }
                Err(e) => return Some(jv::obj(vec![("error", e.into())])),
            }
        }
        "guessHeight" => jv::num(K::guess_height(i.as_str().unwrap_or(""))),
        "readModel" => {
            let node = K::parse_sexp(i.as_str().unwrap_or("")).ok()?;
            let first = node.as_array()?.first()?.as_array()?.clone();
            model_json(K::read_model(&first))
        }
        "modelPoint" => {
            let p = i.get("p")?;
            let at = p
                .get("at")
                .and_then(Value::as_array)
                .map(|a| [jv::as_num(a.first()).unwrap_or(0.0), jv::as_num(a.get(1)).unwrap_or(0.0)])?;
            let part = K::KicadPart { at, rot: jv::as_num(p.get("rot")).unwrap_or(0.0), back: jv::s(p, "side") == "B" };
            let r = K::model_point(&part, &model_in(i.get("m")?), jv::n(i, "th"), arr3(i.get("q")));
            jv::nums(&r)
        }
        _ => return None,
    })
}

#[test]
fn kicad_matches_js() {
    let (seen, bad) = replay(DATA, &|f, i| run(f, i));
    assert!(bad.is_empty(), "{} of {seen} mismatches:\n{}", bad.len(), bad.iter().take(20).cloned().collect::<Vec<_>>().join("\n"));
    assert!(seen > 250);
}
