//! cam-holeops.js (0.17.0) against the JS: `tests/cam_holeops_oracle.mjs` ran holeGroups and holeOps under node and saved
//! what they answered (`tests/data/cam_holeops_oracle.json`); every case is replayed here and compared, numbers at 1e-9
//! (relative). New operations' ids are dropped on both sides (the JS appends random letters).

use cc_part::cam_holeops as ho;
use cc_part::jv;
use serde_json::Value;

const DATA: &str = include_str!("data/cam_holeops_oracle.json");

fn close(a: &Value, b: &Value, path: &str, bad: &mut Vec<String>) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap_or(f64::NAN), y.as_f64().unwrap_or(f64::NAN));
            if x == y || (x.is_nan() && y.is_nan()) {
                return;
            }
            if (x - y).abs() > 1e-9 * 1.0_f64.max(x.abs()).max(y.abs()) || x.is_nan() != y.is_nan() {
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
            let mut kx: Vec<&String> = x.keys().collect();
            let mut ky: Vec<&String> = y.keys().collect();
            kx.sort();
            ky.sort();
            if kx != ky {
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
                bad.push(format!("{path}: {a} != {b}"));
            }
        }
    }
}

/// The oracle's spelling back to values: "$NaN" … to numbers.
fn dec(v: &Value) -> Value {
    match v {
        Value::String(s) if s == "$NaN" => jv::num(f64::NAN),
        Value::String(s) if s == "$Inf" => jv::num(f64::INFINITY),
        Value::String(s) if s == "$-Inf" => jv::num(f64::NEG_INFINITY),
        Value::Array(a) => Value::Array(a.iter().map(|x| if x.as_str() == Some("$undef") { Value::Null } else { dec(x) }).collect()),
        Value::Object(m) => {
            Value::Object(m.iter().filter(|(_, x)| x.as_str() != Some("$undef")).map(|(k, x)| (k.clone(), dec(x))).collect())
        }
        _ => v.clone(),
    }
}
fn n(v: &Value, k: &str) -> f64 {
    jv::n(v, k)
}
fn no_id(v: &Value) -> Value {
    let mut o = v.clone();
    jv::del(&mut o, "id");
    o
}
fn list(v: Option<&Value>) -> Vec<Value> {
    jv::arr(v).to_vec()
}
fn group_json(g: &ho::HoleGroups, strip_new: bool) -> Value {
    let groups: Vec<Value> = g
        .groups
        .iter()
        .map(|x| {
            let mut x = x.clone();
            if strip_new && jv::s(&x["tool"], "from") == "new" {
                let t = no_id(&x["tool"]["tool"]);
                jv::set(&mut x["tool"], "tool", t);
            }
            x
        })
        .collect();
    jv::obj(vec![("groups", Value::Array(groups)), ("left", jv::unum(g.left))])
}

fn answer(c: &Value, d: &Value) -> Result<Value, String> {
    let f = c.get("fn").and_then(Value::as_str).unwrap_or("");
    let i = dec(c.get("input").unwrap_or(&Value::Null));
    let groups_of = |i: &Value| -> ho::HoleGroups {
        let holes = list(d["holeSets"].get(jv::s(i, "hs")));
        let ts = &d["toolSets"][jv::s(i, "ts")];
        let ops = list(d["opSets"].get(jv::s(i, "os")));
        let stock_top = if jv::s(i, "hs") == "mixed" && i.get("stockTop").is_some() && i["stockTop"].as_str() != Some("$undef") {
            Some(14.0)
        } else {
            None
        };
        let side_b = jv::s(i, "side") == "b";
        let face_of = |r: &Value| jv::s(r, "name").parse::<f64>().unwrap_or(f64::NAN);
        let use_face = jv::truthy(i.get("faceOf")) && i["faceOf"] == Value::Bool(true);
        ho::hole_groups(
            &holes,
            &list(ts.get("tools")),
            &list(ts.get("library")),
            &ops,
            stock_top,
            side_b,
            if use_face { Some(&face_of) } else { None },
        )
    };
    Ok(match f {
        "holeGroups" => {
            if i.get("nofaceOf").is_some() {
                let g = groups_of(&i);
                return Ok(Value::Array(g.groups.iter().map(|x| x["done"].clone()).collect()));
            }
            group_json(&groups_of(&i), true)
        }
        "holeOps" => {
            let g = groups_of(&jv::obj(vec![("hs", i["hs"].clone()), ("ts", i["ts"].clone()), ("os", "none".into())]));
            let pick: Vec<usize> = if i["pick"].as_str() == Some("set") {
                vec![0, 2]
            } else {
                jv::arr(i.get("pick")).iter().map(|x| jv::as_num(Some(x)).unwrap_or(0.0) as usize).collect()
            };
            let r = ho::hole_ops(&g.groups, &pick, &d["studies"][jv::s(&i, "st")])?;
            jv::obj(vec![
                ("tools", Value::Array(r.tools)),
                ("ops", Value::Array(r.ops.iter().map(no_id).collect())),
                ("ng", jv::unum(g.groups.len())),
            ])
        }
        _ => return Err(format!("unknown fn {f} {}", n(&i, "x"))),
    })
}

#[test]
fn cam_holeops_match_the_js() {
    let cases: Vec<Value> = serde_json::from_str(DATA).expect("oracle json");
    let find = |name: &str| {
        cases
            .iter()
            .find(|c| c.get("fn").and_then(Value::as_str) == Some(name))
            .map(|c| dec(&c["out"])["ok"].clone())
            .unwrap_or(Value::Null)
    };
    let data = jv::obj(vec![
        ("holeSets", find("holeSets")),
        ("toolSets", find("toolSets")),
        ("opSets", find("opSets")),
        ("studies", find("studies")),
    ]);
    let mut bad = Vec::new();
    let mut checked = 0;
    for (k, c) in cases.iter().enumerate() {
        let fname = c.get("fn").and_then(Value::as_str).unwrap_or("");
        if matches!(fname, "holeSets" | "toolSets" | "opSets" | "studies") {
            continue;
        }
        checked += 1;
        let expect = dec(c.get("out").unwrap_or(&Value::Null));
        match (expect.get("error"), answer(c, &data)) {
            (Some(_), Err(_)) => {}
            (Some(e), Ok(v)) => bad.push(format!("case {k} {fname}: JS threw {e}, Rust gave {v}")),
            (None, Err(e)) => bad.push(format!("case {k} {fname}: Rust error {e}")),
            (None, Ok(v)) => close(&v, expect.get("ok").unwrap_or(&Value::Null), &format!("case {k} {fname}"), &mut bad),
        }
    }
    assert!(checked > 100, "only {checked} cases");
    bad.truncate(25);
    assert!(bad.is_empty(), "{} mismatches:\n{}", bad.len(), bad.join("\n"));
}
