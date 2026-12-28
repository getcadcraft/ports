//! The readers of asm_files17 (asm-sub-read.js, gdt.js, bom.js, asm-envelope.js, asm-cuts-read.js, asm-mount-read.js, assist-record.js,
//! part-talk.js, drawing-set.js, named-views.js, named-selections.js, 0.17.0) against the JS:
//! `node tests/asm_files17_oracle.mjs <partcraft-0.17.0>/app > tests/data/asm_files17_oracle.json` (floats to 1e-9, texts exactly).

mod common;

use cc_part::asm_files17 as a;
use cc_part::jv;
use cc_part::readers::{Ctx, read_plane};
use common::compare;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

const DATA: &str = include_str!("data/asm_files17_oracle.json");

fn und(v: Option<&Value>) -> Option<&Value> {
    v.filter(|x| x.as_str() != Some("$undefined"))
}
/// A `take` like readAssembly's: checks the id's shape, refuses one seen before.
fn mk_take() -> impl FnMut(Option<&Value>, char) -> Result<String, String> {
    let mut ids: HashSet<String> = HashSet::new();
    move |id, p| {
        let s = id.and_then(Value::as_str).filter(|s| {
            let b = s.as_bytes();
            (2..=10).contains(&b.len()) && b[0] == p as u8 && b[1..].iter().all(u8::is_ascii_digit) && !ids.contains(*s)
        });
        let Some(s) = s else { return Err("bad id".into()) };
        ids.insert(s.to_string());
        Ok(s.to_string())
    }
}
fn base36(mut n: u64) -> String {
    if n == 0 {
        return "0".into();
    }
    let mut out = Vec::new();
    while n > 0 {
        out.push(b"0123456789abcdefghijklmnopqrstuvwxyz"[(n % 36) as usize]);
        n /= 36;
    }
    out.reverse();
    String::from_utf8(out).unwrap_or_default()
}
fn rd_drawing(d: &Value) -> Result<Value, String> {
    if jv::is_true(d.get("bad")) {
        return Err("drawing bad".into());
    }
    let mut o = d.clone();
    jv::set(&mut o, "read", true.into());
    Ok(o)
}
fn opt(v: Option<Value>) -> Value {
    v.unwrap_or(Value::Null)
}

#[test]
fn asm_files_match_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let (mut bad, mut missing) = (Vec::new(), 0usize);
    let cases = jv::arr(root.get("cases"));
    let ids: HashSet<String> = ["i1", "i2", "i3"].iter().map(ToString::to_string).collect();
    let empty_ids: HashSet<String> = HashSet::new();
    let empty_types: HashMap<String, String> = HashMap::new();
    let ctx = Ctx { ids: &empty_ids, types: &empty_types, any_id: true };
    let plane_of = |p: Option<&Value>| read_plane(p, &ctx, false).map(Some);
    for (n, c) in cases.iter().enumerate() {
        let op = jv::s(c, "op");
        let g = &c["args"];
        let raw = und(g.get("raw"));
        let many = raw.and_then(|r| r.get("many")).and_then(Value::as_u64);
        let got: Result<Value, String> = match op {
            "readEmptySubs" if g["raw"] == "take throws" => {
                let mut t = mk_take();
                let _ = t(Some(&json!("g9")), 'g');
                a::read_empty_subs(Some(&json!([{"id": "g9"}])), &json!({}), &mut t).map(Value::Array)
            }
            "readEmptySubs" => a::read_empty_subs(raw, &g["asm"], &mut mk_take()).map(Value::Array),
            "readWeldStandard" => Ok(a::read_weld_standard(und(g.get("v"))).map_or(Value::Null, Value::from)),
            "cleanExtra" => {
                let rows = Value::Array((1..=250).map(|k| json!({"id": format!("x{k}"), "qty": 2})).collect());
                Ok(Value::Array(a::clean_extra(if many.is_some() { Some(&rows) } else { raw })))
            }
            "readEnvelope" => Ok(opt(a::read_envelope(raw))),
            "cutSizes" => Ok(opt(a::cut_sizes(und(g.get("c"))))),
            "readCuts" => {
                let list: Vec<Value> = (1..=600).map(|k| json!({"id": format!("c{k}"), "name": "Hole", "face": {"inst": "i1", "plane": {"kind": "ref", "feature": "f3"}}, "at": [1, 2, 3], "shape": "round", "d": 5, "depth": null, "parts": ["i1", "i2", "i1", "i9"]})).collect();
                let src = Value::Array(list);
                Ok(Value::Array(a::read_cuts(if many.is_some() { Some(&src) } else { raw }, &ids, &plane_of, &mut mk_take())))
            }
            "readMounts" => {
                let list: Vec<Value> = (1..=600).map(|k| json!({"id": format!("m{k}"), "inst": "i1", "onto": "i2", "cuts": ["c1", "c2", "c1", "c9"], "set": "h1", "depth": "wall"})).collect();
                let src = Value::Array(list);
                Ok(Value::Array(a::read_mounts(if many.is_some() { Some(&src) } else { raw }, &g["asm"], &mut mk_take())))
            }
            "cleanSteps" if many.is_some() => {
                let rows: Vec<Value> = (0..2100).map(|k| json!({"id": format!("r{k}"), "at": 1000, "who": "me", "did": "did it", "tool": "t", "s": "ok", "n": 3, "b": "b", "h": "h", "z": "QUJD"})).collect();
                let r = a::clean_steps(Some(&json!({"v": 1, "rows": rows}))).unwrap_or(Value::Null);
                let rs = jv::arr(r.get("rows"));
                Ok(json!({"n": rs.len(), "first": rs.first().map(|x| x["id"].clone()), "last": rs.last().map(|x| x["id"].clone())}))
            }
            "cleanSteps" => Ok(opt(a::clean_steps(raw))),
            "cleanTalk" => {
                let mut k = 0u64;
                let mut new_id = || {
                    let s = format!("t{}{}", base36(1_700_000_000_000 + k), base36(23328));
                    k += 1;
                    s
                };
                if many.is_some() {
                    let turns: Vec<Value> = (0..2100).map(|k| json!({"id": format!("t{k}x"), "at": "2026-12-23T08:00:00Z", "who": "me", "asked": "q", "answered": "a", "steps": []})).collect();
                    let r = a::clean_talk(Some(&json!({"turns": turns, "dropped": 4})), &mut new_id).unwrap_or(Value::Null);
                    Ok(json!({"n": jv::arr(r.get("turns")).len(), "first": r["turns"][0]["id"], "dropped": r["dropped"]}))
                } else {
                    Ok(opt(a::clean_talk(raw, &mut new_id)))
                }
            }
            "readDrawingSet" => a::read_drawing_set(und(g.get("j")), &rd_drawing, "set is bad"),
            "setCleanName" => Ok(Value::String(a::set_clean_name(&cc_part::js::str_of(und(g.get("s")))))),
            "readHome" => Ok(a::read_home(raw, &g["doc"])),
            "readSets" => Ok(a::read_sets(raw)),
            "goodLine" => Ok(Value::Bool(a::good_line(und(g.get("v"))))),
            "consts" => Ok(json!({"MAX_SUBS": a::MAX_SUBS, "WELD_STANDARDS": a::WELD_STANDARDS, "MAX_EXTRA_ROWS": a::MAX_EXTRA_ROWS,
                "EXTRA_TEXT": a::EXTRA_TEXT.iter().map(|(k, v)| ((*k).to_string(), json!(v))).collect::<serde_json::Map<String, Value>>(), "CUT_SHAPES": a::CUT_SHAPES, "MAX_CUTS": a::MAX_CUTS,
                "MAX_SIZE": a::MAX_SIZE, "MAX_MOUNTS": a::MAX_MOUNTS, "DEPTHS": a::MOUNT_DEPTHS, "LIMITS": {"turns": a::TALK_TURNS, "chars": a::TALK_CHARS, "steps": a::TALK_STEPS, "label": a::TALK_LABEL, "who": a::TALK_WHO, "tool": a::TALK_TOOL},
                "MAX_DRAWINGS": a::MAX_DRAWINGS, "MAX_SETS": a::MAX_SETS, "SEL_NAME_MAX": a::SEL_NAME_MAX, "MAX_ITEMS": a::MAX_ITEMS})),
            other => Err(format!("unknown op {other}")),
        };
        compare(n, op, &c["out"], got, &mut bad, &mut missing);
    }
    assert!(
        bad.is_empty(),
        "{} of {} cases differ:\n{}",
        bad.len(),
        cases.len(),
        bad.iter().take(40).cloned().collect::<Vec<_>>().join("\n")
    );
}
