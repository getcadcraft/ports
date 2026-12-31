//! braille.js (0.17.0) against the JS: `tests/oracle_js/braille_oracle.mjs` ran it under node (no language catalog: a message is its key) on
//! chosen texts, features, files and translators, hostile ones too:
//! `node tests/oracle_js/braille_oracle.mjs <partcraft-0.17.0>/app > tests/data/braille_oracle.json`. Every case is replayed.

mod common;

use cc_part::braille as b;
use cc_part::jv;
use common::close;
use serde_json::{Value, json};

const DATA: &str = include_str!("data/braille_oracle.json");

/// A string of 50000 characters or more is saved as `{ "$rep": [first character, length] }`.
fn expand(v: &Value) -> Value {
    match v {
        Value::Object(o) if o.len() == 1 && o.contains_key("$rep") => {
            let a = jv::arr(o.get("$rep"));
            let ch = a.first().and_then(Value::as_str).unwrap_or("x");
            let n = a.get(1).and_then(Value::as_u64).unwrap_or(0);
            Value::String(ch.repeat(usize::try_from(n).unwrap_or(0)))
        }
        Value::Array(a) => Value::Array(a.iter().map(expand).collect()),
        Value::Object(o) => Value::Object(o.iter().map(|(k, x)| (k.clone(), expand(x))).collect()),
        o => o.clone(),
    }
}
/// The same shortening on a Rust answer, so the two are compared as the JS saved them.
fn shorten(v: &Value) -> Value {
    match v {
        Value::String(s) if s.chars().count() >= 50000 => {
            json!({"$rep": [s.chars().next().map(String::from).unwrap_or_default(), s.chars().count()]})
        }
        Value::Array(a) => Value::Array(a.iter().map(shorten).collect()),
        Value::Object(o) => Value::Object(o.iter().map(|(k, x)| (k.clone(), shorten(x))).collect()),
        o => o.clone(),
    }
}
fn s(v: &Value) -> String {
    v.as_str().unwrap_or("").to_string()
}
fn chars(v: &Value) -> Vec<char> {
    jv::arr(Some(v)).iter().filter_map(|x| x.as_str().and_then(|s| s.chars().next())).collect()
}
fn num(v: &Value, k: &str) -> f64 {
    v.get(k).and_then(Value::as_f64).unwrap_or(f64::NAN)
}
fn refused_of(v: &Value) -> Vec<b::BrfRefused> {
    jv::arr(Some(v))
        .iter()
        .map(|r| b::BrfRefused {
            ch: r.get("ch").and_then(Value::as_str).and_then(|s| s.chars().next()).unwrap_or('?'),
            page: r.get("page").and_then(Value::as_u64).and_then(|n| usize::try_from(n).ok()).unwrap_or(0),
            line: r.get("line").and_then(Value::as_u64).and_then(|n| usize::try_from(n).ok()).unwrap_or(0),
        })
        .collect()
}
fn fake_plane(p: Option<&Value>) -> Result<Value, String> {
    match p {
        None | Some(Value::Null) => Err("The plane is bad.".to_string()),
        Some(p) => match p.get("kind").and_then(Value::as_str) {
            Some("bad") => Err("The plane is bad.".to_string()),
            Some("nodot") => Err("No dot".to_string()),
            _ => {
                let mut q = p.clone();
                jv::set(&mut q, "read", json!(true));
                Ok(q)
            }
        },
    }
}

fn answer(op: &str, a: &[Value]) -> Option<Result<Value, String>> {
    let arg = |i: usize| a.get(i).cloned().unwrap_or(Value::Null);
    Some(Ok(match op {
        "brailleCells" => b::braille_cells(&s(&arg(0))).to_json(),
        "brailleRefusal" => json!(b::braille_refusal(&chars(&arg(0)))),
        "brfCell" => {
            let c = s(&arg(0)).chars().next().unwrap_or('\0');
            b::brf_cell(c).map_or(Value::Null, |c| json!(c))
        }
        "brfPages" => b::brf_pages(&s(&arg(0))).to_json(),
        "brfPage" => json!(b::brf_page(&arg(0), arg(1).as_u64().and_then(|n| usize::try_from(n).ok()).unwrap_or(0))),
        "brfRefusal" => json!(b::brf_refusal(&refused_of(&arg(0)), arg(1).as_u64().and_then(|n| usize::try_from(n).ok()).unwrap_or(0))),
        "goodCells" => json!(b::good_cells(&arg(0))),
        "brailleDefaultSizes" => Value::Object(b::braille_default_sizes().into_iter().map(|(k, v)| (k.to_string(), json!(v))).collect()),
        "consts" => json!({
            "BRAILLE_SIZES": Value::Object(b::BRAILLE_SIZES.iter().map(|z| (z.key.to_string(), json!({"d": z.d, "lo": z.lo, "hi": z.hi, "min": z.min, "max": z.max}))).collect()),
            "BRAILLE_PLATE": Value::Object(b::BRAILLE_PLATE.iter().map(|z| (z.key.to_string(), json!({"d": z.d, "min": z.min, "max": z.max}))).collect()),
            "TEXT": b::BRAILLE_TEXT_MAX, "LINES": b::BRAILLE_LINES_MAX, "CELLS": b::BRAILLE_CELLS_MAX, "BRF": b::BRF_TEXT_MAX,
            "PERLINE": b::BRF_CELLS_PER_LINE, "PERPAGE": b::BRF_LINES_PER_PAGE, "TABLE": b::BRF_TABLE,
            "NUM": b::number_sign(), "CAP": b::capital_sign(), "LET": b::letter_sign(),
        }),
        "brailleProblem" => b::braille_problem(&arg(0)).unwrap_or(Value::Null),
        "brailleWarnings" => {
            Value::Array(b::braille_warnings(&arg(0)).into_iter().map(|(k, lo, hi)| json!({"key": k, "lo": lo, "hi": hi})).collect())
        }
        "brailleLines" => b::lines_json(&b::braille_lines(&arg(0))),
        "brailleLayout" => {
            let sz = arg(1);
            b::braille_layout(
                &b::cells_of(&arg(0)),
                num(&sz, "dotDia"),
                num(&sz, "dotSpacing"),
                num(&sz, "cellSpacing"),
                num(&sz, "lineSpacing"),
            )
            .to_json()
        }
        "domeVolume" => json!(b::dome_volume(arg(0).as_f64().unwrap_or(f64::NAN), arg(1).as_f64().unwrap_or(f64::NAN))),
        "brailleDeps" => json!(b::braille_deps(&arg(0), &|n: &str| vec![format!("f{}", n.chars().count()), "g1".to_string()])),
        "usesBraille" => json!(b::uses_braille(&arg(0))),
        "usesBrfBraille" => json!(b::uses_brf_braille(&arg(0))),
        "usesContractedBraille" => json!(b::uses_contracted_braille(&arg(0))),
        "brailleNamesUsed" => json!(b::braille_names_used(&arg(0))),
        "readBraille" => {
            let name = if arg(0).as_str() == Some("n") { "Name" } else { "Br1" };
            let f = if arg(0).as_str() == Some("n") {
                json!({"plane": {"kind": "base", "name": "top"}, "at": [1, 2], "angle": 10, "text": "abc", "plate": true, "margin": 3, "plateHeight": 0.6, "dotDia": 1.5, "dotHeight": 0.5, "dotSpacing": 2.5, "cellSpacing": 6, "lineSpacing": 10})
            } else {
                arg(0)
            };
            let mut g = json!({"name": name});
            return Some(b::read_braille(&f, &mut g, &fake_plane).map(|_| g));
        }
        "brailleTranslator" => json!(!b::braille_translator()),
        _ => return None,
    }))
}

#[test]
fn braille_matches_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let cases = jv::arr(root.get("cases"));
    let mut bad = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for (i, c) in cases.iter().enumerate() {
        let op = c.get("op").and_then(Value::as_str).unwrap_or("");
        seen.insert(op.to_string());
        if op == "brailleContract" || op == "offOrder" {
            continue;
        }
        let args: Vec<Value> = jv::arr(c.get("args")).iter().map(expand).collect();
        let want = c.get("out").cloned().unwrap_or(Value::Null);
        let Some(got) = answer(op, &args) else {
            bad.push(format!("#{i} {op}: no Rust function mapped"));
            continue;
        };
        let want = expand(&want);
        match (want.get("ok"), want.get("err"), got) {
            (Some(w), _, Ok(g)) => close(&shorten(&expand(w)), &shorten(&g), &format!("#{i} {op}"), &mut bad),
            (_, Some(w), Err(g)) => {
                if w.as_str() != Some(g.as_str()) {
                    bad.push(format!("#{i} {op}: error {w} != {g:?}"));
                }
            }
            (w, e, g) => bad.push(format!("#{i} {op}: JS ok {w:?} err {e:?}, Rust {g:?}")),
        }
    }
    assert!(bad.is_empty(), "{} differences:\n{}", bad.len(), bad.iter().take(25).cloned().collect::<Vec<_>>().join("\n"));
    assert!(cases.len() > 400, "oracle has {} cases", cases.len());
    assert!(seen.len() >= 22, "ops seen: {seen:?}");
}

#[test]
fn the_translator_matches_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let cases = jv::arr(root.get("cases"));
    let contract = cases.iter().find(|c| c.get("op").and_then(Value::as_str) == Some("brailleContract")).expect("contract cases");
    let mut bad = Vec::new();
    for (i, c) in jv::arr(contract.get("cases")).iter().enumerate() {
        let text = expand(c.get("text").unwrap_or(&Value::Null)).as_str().unwrap_or("").to_string();
        let r = c.get("r").cloned().unwrap_or(Value::Null);
        let id = if c.get("set").and_then(Value::as_bool) != Some(true) {
            None
        } else {
            let r2 = r.clone();
            Some(b::set_braille_translator(Box::new(
                move |_s| if r2.as_str() == Some("throw") { Err("x".to_string()) } else { Ok(r2.clone()) },
            )))
        };
        let got = b::braille_contract(&text);
        let has = b::braille_translator();
        if let Some(id) = id {
            b::off_braille_translator(id);
        }
        let after = !b::braille_translator();
        close(c.get("out").unwrap_or(&Value::Null), &got, &format!("contract #{i}"), &mut bad);
        if c.get("has").and_then(Value::as_bool) != Some(has) || c.get("after").and_then(Value::as_bool) != Some(after) {
            bad.push(format!("contract #{i}: has {has} after {after}"));
        }
    }
    // an older `off` does not remove a newer translator
    let a = b::set_braille_translator(Box::new(|_| Ok(json!({"ok": true, "cells": [[[1]]]}))));
    let bb = b::set_braille_translator(Box::new(|_| Ok(json!({"ok": true, "cells": [[[2]]]}))));
    b::off_braille_translator(a);
    let still = b::braille_translator();
    b::off_braille_translator(bb);
    let want = cases
        .iter()
        .find(|c| c.get("op").and_then(Value::as_str) == Some("offOrder"))
        .and_then(|c| c.get("out"))
        .cloned()
        .unwrap_or(Value::Null);
    assert_eq!(want.get("stillB").and_then(Value::as_bool), Some(still));
    assert_eq!(want.get("none").and_then(Value::as_bool), Some(!b::braille_translator()));
    assert!(bad.is_empty(), "{bad:?}");
}
