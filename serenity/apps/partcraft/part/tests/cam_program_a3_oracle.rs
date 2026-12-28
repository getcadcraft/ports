//! generateProgram and the cam-paths.js operations (0.17.0) against the JS: `tests/cam_program_a3_oracle.mjs` built small
//! solids (three blocks with a pocket, a through hole, a blind hole and a big hole, and a wedge), ran the unchanged JS on 92 studies and
//! saved every path (moves up to 40 per path), the info, warnings, simulation result and holder result, and the grbl and fanuc
//! G-code (length, FNV-1a hash of the bytes and its first lines). Every case is replayed here. Numbers at 1e-9 (relative), G-code
//! byte for byte.
//!   node tests/cam_program_a3_oracle.mjs <app dir of PartCraft 0.17.0> tests/data/cam_program_a3_oracle.json

use cc_part::cam::effective_setup;
use cc_part::cam_model::machine_model;
use cc_part::cam_post::post;
use cc_part::cam_program::{GenOpts, generate_program, new_sim};
use cc_part::jv;
use serde_json::Value;
use std::rc::Rc;

const DATA: [&str; 2] = [include_str!("data/cam_program_a3_oracle.json"), include_str!("data/cam_program_a3b_oracle.json")];

fn close(a: &Value, b: &Value, path: &str, bad: &mut Vec<String>) {
    if bad.len() > 40 {
        return;
    }
    if let Value::String(s) = a {
        if s == "$NaN" || s == "$Inf" || s == "$-Inf" {
            if !(b.is_null() || b.as_str() == Some(s.as_str())) {
                bad.push(format!("{path}: {s} != {b}"));
            }
            return;
        }
    }
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap_or(f64::NAN), y.as_f64().unwrap_or(f64::NAN));
            if x == y {
                return;
            }
            if (x - y).abs() > 1e-9 * 1.0_f64.max(x.abs()).max(y.abs()) {
                bad.push(format!("{path}: {x} != {y}"));
            }
        }
        (Value::Array(x), Value::Array(y)) => {
            if x.len() != y.len() {
                bad.push(format!("{path}: length {} != {}", x.len(), y.len()));
                return;
            }
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                close(p, q, &format!("{path}[{i}]"), bad);
            }
        }
        (Value::Object(x), Value::Object(y)) => {
            let kx: Vec<&String> = x.iter().filter(|(_, v)| v.as_str() != Some("$undef")).map(|(k, _)| k).collect();
            let ky: Vec<&String> = y.keys().collect();
            let mut sx = kx.clone();
            let mut sy = ky.clone();
            sx.sort();
            sy.sort();
            if sx != sy {
                bad.push(format!("{path}: keys {kx:?} != {ky:?}"));
                return;
            }
            for (k, v) in x {
                if let Some(w) = y.get(k) {
                    close(v, w, &format!("{path}.{k}"), bad);
                }
            }
        }
        _ => {
            if a != b {
                let (sa, sb) = (a.to_string(), b.to_string());
                bad.push(format!("{path}: {} != {}", &sa[..sa.len().min(160)], &sb[..sb.len().min(160)]));
            }
        }
    }
}

fn fnv(s: &str) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in s.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{h:x}")
}

fn run_case(regen: &Value, tools: &Value, c: &Value) -> Result<Vec<String>, String> {
    let mut study = c["study"].clone();
    jv::set(&mut study, "tools", tools.clone());
    let study = &study;
    let cell = jv::n(c, "cell");
    let model = Rc::new(machine_model(regen, &effective_setup(study), None, "a")?);
    let sim = new_sim(&model, cell)?;
    let f = move |m: Rc<cc_part::cam_model::Model>| new_sim(&m, cell).ok();
    let prog = generate_program(
        study,
        regen,
        &GenOpts { sim: Some(sim), model: Some(Rc::clone(&model)), sim_for: Some(&f), ..GenOpts::default() },
    )?;
    let mut bad = Vec::new();
    let out = &c["out"];
    let mut paths = Vec::new();
    let mut moves = Vec::new();
    for p in &prog.paths {
        let mut q = p.clone();
        let m = jv::arr(q.get("moves")).to_vec();
        jv::set(&mut q, "nMoves", jv::unum(m.len()));
        jv::del(&mut q, "moves");
        if let Some(b) = q.get("breaks").cloned() {
            let list = jv::arr(Some(&b)).to_vec();
            let sample: Vec<Value> = list.iter().step_by(25).cloned().collect();
            jv::set(&mut q, "breaks", jv::obj(vec![("n", jv::unum(list.len())), ("sample", Value::Array(sample))]));
        }
        jv::del(&mut q, "op");
        jv::del(&mut q, "tool");
        paths.push(q);
        moves.push(Value::Array(m));
    }
    close(&out["paths"], &Value::Array(paths), "paths", &mut bad);
    for (i, e) in jv::arr(out.get("moves")).iter().enumerate() {
        if !e.is_null() {
            close(e, moves.get(i).unwrap_or(&Value::Null), &format!("moves[{i}]"), &mut bad);
        }
    }
    let pv = jv::obj(vec![
        ("model", jv::obj(vec![("stock", prog.stock.to_value())])),
        ("paths", Value::Array(prog.paths.clone())),
        ("setup", prog.setup.clone()),
        ("tools", Value::Array(prog.tools.clone())),
    ]);
    let kinds: Vec<String> = out["text"].as_object().map(|m| m.keys().cloned().collect()).unwrap_or_default();
    for kind in kinds.iter().map(String::as_str) {
        let o = jv::obj(vec![("post", kind.into()), ("name", "Case".into())]);
        let want = &out["text"][kind];
        match post(&pv, Some(&o)) {
            Ok(r) => {
                let text = jv::s(&r, "text").to_string();
                let head: Vec<&str> = text.split('\n').take(14).collect();
                if want.get("hash").and_then(Value::as_str) != Some(fnv(&text).as_str())
                    || jv::n(want, "len") != text.chars().map(|c| c.len_utf16()).sum::<usize>() as f64
                {
                    bad.push(format!("{kind} text differs (len {}); head {:?}", text.len(), head));
                    // the first line that differs
                    if let Some(h) = want.get("head").and_then(Value::as_str) {
                        for (k, (a, b)) in h.split('\n').zip(head.iter()).enumerate() {
                            if a != *b {
                                bad.push(format!("  line {k}: want {a:?} got {b:?}"));
                                break;
                            }
                        }
                    }
                }
            }
            Err(e) => {
                // the JS oracle stores a failing post as "$error <message>"
                if jv::s(want, "head") != format!("$error {e}") {
                    bad.push(format!("{kind}: post failed: {e}"));
                }
            }
        }
    }
    Ok(bad)
}

#[test]
fn programs_match_js() {
    let only = std::env::var("CASE").ok();
    let mut failures = Vec::new();
    let mut total = 0;
    for text in DATA {
        let data: Value = serde_json::from_str(text).unwrap_or(Value::Null);
        let regen = data["regen"].clone();
        let tools = data["tools"].clone();
        let cases = jv::arr(data.get("cases")).to_vec();
        assert!(cases.len() >= 10, "oracle data missing");
        total += cases.len();
        for c in &cases {
            let name = jv::s(c, "name").to_string();
            if only.as_deref().is_some_and(|o| o != name) {
                continue;
            }
            if c["out"].get("error").is_some() {
                continue;
            }
            match run_case(&regen, &tools, c) {
                Ok(bad) if bad.is_empty() => {}
                Ok(bad) => failures.push(format!("{name}:\n  {}", bad.join("\n  "))),
                Err(e) => failures.push(format!("{name}: Rust error: {e}")),
            }
        }
    }
    assert!(failures.is_empty(), "{} of {} cases differ:\n{}", failures.len(), total, failures.join("\n"));
}
