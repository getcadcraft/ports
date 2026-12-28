//! cam-post.js against the JS (`tests/cam_post_a2_oracle.mjs`): `post`, `postSides`, `postLegacy`, `toolpathCsv`, `toolpathJson` on
//! small programs with every built-in post and a custom one (text compared byte for byte), also the tap/ream/bore cycles of the
//! 0.17.0 posts. Numbers at 1e-9.

mod a2_common;
use a2_common::{dec, replay};
use cc_part::cam_post as p;
use cc_part::cam_posts_builtin::blank_post;
use cc_part::jv;
use serde_json::{Value, json};

const DATA: &str = include_str!("data/cam_post_a2_oracle.json");

fn answer(fix: &Value, f: &str, i: &Value) -> Result<Value, String> {
    let programs = &fix["programs"];
    let prog = |n: &str| -> Value {
        match n {
            "sides" => fix["sides"].clone(),
            _ => programs[n].clone(),
        }
    };
    let custom = json!([{"id": "mine", "text": blank_post("mine", "Mine")}]);
    let kind = i.get("kind").and_then(Value::as_str);
    Ok(match f {
        "programs" => fix["programs"].clone(),
        "sidesProgram" => fix["sides"].clone(),
        "finishPrograms" => fix["fin"].clone(),
        "post" => {
            let pn = jv::s(i, "pn");
            let mut o = jv::obj(vec![("name", "My part ⌀ (x)".into())]);
            if let Some(k) = kind {
                jv::set(&mut o, "post", k.into());
            }
            jv::set(&mut o, "posts", custom);
            jv::set(&mut o, "note", if pn == "plain" { "Check the clamps".into() } else { Value::Null });
            p::post(&prog(pn), Some(&o))?
        }
        "postDefault" => {
            let mut o = jv::obj(vec![]);
            if let Some(k) = kind {
                jv::set(&mut o, "post", k.into());
                jv::set(&mut o, "posts", custom);
            }
            p::post(&prog(jv::s(i, "pn")), Some(&o))?
        }
        "postSides" => {
            let mut o = jv::obj(vec![]);
            if let Some(k) = kind {
                jv::set(&mut o, "post", k.into());
            }
            jv::set(&mut o, "posts", custom);
            Value::Array(p::post_sides(&prog(jv::s(i, "pn")), Some(&o))?)
        }
        "postLegacy" => p::post_legacy(&prog(jv::s(i, "pn")), kind, i.get("name").and_then(Value::as_str))?,
        "toolpathCsv" => p::toolpath_csv(&prog(jv::s(i, "pn")))?.into(),
        "toolpathJson" => p::toolpath_json(&prog(jv::s(i, "pn"))).into(),
        "postFinish" => {
            let o = jv::obj(vec![("post", kind.unwrap_or("").into()), ("posts", custom)]);
            p::post(&fix["fin"][jv::s(i, "pn")], Some(&o))?
        }
        other => return Err(format!("unknown fn {other}")),
    })
}

#[test]
fn post_matches_the_js() {
    let cases: Vec<Value> = serde_json::from_str(DATA).unwrap_or_default();
    let get = |name: &str| dec(&cases.iter().find(|c| c["fn"] == name).map(|c| c["out"]["ok"].clone()).unwrap_or(Value::Null));
    let fix = json!({"programs": get("programs"), "sides": get("sidesProgram"), "fin": get("finishPrograms")});
    let (n, bad) = replay(DATA, &|f, i| answer(&fix, f, i));
    assert!(n > 400, "cases: {n}");
    assert!(bad.is_empty(), "{} differ, first: {:#?}", bad.len(), bad.iter().take(6).collect::<Vec<_>>());
}
