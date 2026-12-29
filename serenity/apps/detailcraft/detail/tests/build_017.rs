//! `build` of 0.17.0 (build.js) against the JS run under node. Oracle data: tests/data/share_bolts_oracle.json, made with
//! `node --import ./reg.mjs o_share.mjs share_bolts_oracle.json` (o_share.mjs imports build.js of DetailCraft 0.17.0 with `shareBolts` exported
//! and runs it on bolt lists: pairs through one web, bolts of other sizes and grades, near misses, cell borders ...), and
//! tests/data/build_017_oracle.json, made with `node --import ./reg.mjs o_build.mjs build_017_oracle.json` (models saved with `toJSON`, read back
//! and built by the JS: a hole on a face the section does not have, AISC bolt spacing notes). The Rust `share_bolts` and `build_017` give the same.

use cc_detail::build::{BProblem, build_017, share_bolts};
use cc_detail::connections::Bolt;
use cc_detail::model::read_model_json;
use serde_json::Value;

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9 * (1.0 + b.abs())
}
fn num(v: &Value) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}
fn p3(v: &Value) -> [f64; 3] {
    [num(&v[0]), num(&v[1]), num(&v[2])]
}
fn bolt_of(b: &Value) -> Bolt {
    Bolt {
        conn: b["conn"].as_str().map(str::to_string),
        loose: b["loose"].as_str().map(str::to_string),
        d: num(&b["d"]),
        length: num(&b["length"]),
        grip: num(&b["grip"]),
        grade: b["grade"].as_str().unwrap_or("").to_string(),
        head: p3(&b["head"]),
        axis: p3(&b["axis"]),
        kind: b["kind"].as_str().unwrap_or("").to_string(),
        phase: num(&b["phase"]),
        also: None,
        shop: false,
    }
}

#[test]
fn bolts_through_one_web_are_shared() {
    let cases: Vec<Value> = serde_json::from_str::<Value>(include_str!("data/share_bolts_oracle.json"))
        .ok()
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default();
    assert_eq!(cases.len(), 19);
    let mut merged = 0;
    for c in &cases {
        let name = c["name"].as_str().unwrap_or("");
        let bolts: Vec<Bolt> = c["bolts"].as_array().cloned().unwrap_or_default().iter().map(bolt_of).collect();
        let mut problems: Vec<BProblem> = Vec::new();
        let got = share_bolts(bolts.clone(), &mut problems);
        let want = c["r"].as_array().cloned().unwrap_or_default();
        assert_eq!(got.len(), want.len(), "{name}: bolts");
        for (g, w) in got.iter().zip(&want) {
            assert_eq!(g.conn.as_deref(), w["conn"].as_str(), "{name}");
            assert!(
                close(g.d, num(&w["d"])) && close(g.length, num(&w["length"])) && close(g.grip, num(&w["grip"])),
                "{name}: size {} {} {}",
                g.d,
                g.length,
                g.grip
            );
            assert_eq!(g.also.as_deref(), w["also"].as_str(), "{name}: also");
        }
        assert_eq!(problems.len(), c["problems"].as_array().map_or(0, Vec::len), "{name}: problems");
        for (p, w) in problems.iter().zip(c["problems"].as_array().cloned().unwrap_or_default()) {
            assert_eq!(p.r#ref.as_deref(), w["ref"].as_str(), "{name}");
        }
        if got.len() < bolts.len() {
            merged += 1;
        }
    }
    assert!(merged >= 7, "{merged}");
}

#[test]
fn built_models_say_what_the_js_says() {
    let cases: Vec<Value> = serde_json::from_str::<Value>(include_str!("data/build_017_oracle.json"))
        .ok()
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default();
    assert_eq!(cases.len(), 10);
    let mut noted = 0;
    for c in &cases {
        let name = c["name"].as_str().unwrap_or("");
        let (state, _) = read_model_json(c["text"].as_str().unwrap_or("")).expect("read");
        let b = build_017(&state).expect("build");
        assert_eq!(b.parts.len() as u64, c["nparts"].as_u64().unwrap_or(0), "{name}: parts");
        let want = c["bolts"].as_array().cloned().unwrap_or_default();
        assert_eq!(b.bolts.len(), want.len(), "{name}: bolts");
        for (g, w) in b.bolts.iter().zip(&want) {
            assert!(close(g.d, num(&w[2])) && close(g.length, num(&w[3])) && close(g.grip, num(&w[4])), "{name}: bolt size");
            assert_eq!(g.grade, w[5].as_str().unwrap_or(""), "{name}");
        }
        let wp = c["problems"].as_array().cloned().unwrap_or_default();
        assert_eq!(b.problems.len(), wp.len(), "{name}: problems");
        for (g, w) in b.problems.iter().zip(&wp) {
            assert_eq!(g.r#ref.as_deref(), w[0].as_str(), "{name}");
            assert_eq!(g.hard == Some(true), w[2] == Value::Bool(true), "{name}");
            noted += 1;
        }
    }
    assert!(noted >= 3, "{noted}");
}
