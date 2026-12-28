//! cam-copy.js against the JS: `tests/cam_copy_a2_oracle.mjs` ran the 0.17.0 module under node and saved what it answered
//! (`tests/data/cam_copy_a2_oracle.json`); every case is replayed, numbers at 1e-9. New ids are random in the JS and counted up
//! in this port, so both sides rename them N1, N2 ... (operations) and T1 ... (tools) before comparing.

mod a2_common;
use a2_common::{dec, replay};
use cc_part::cam::new_op;
use cc_part::cam_copy as k;
use cc_part::cam_tools::new_tool;
use cc_part::jv;
use serde_json::{Value, json};
use std::collections::HashSet;

const DATA: &str = include_str!("data/cam_copy_a2_oracle.json");

fn remap(v: &Value, m: &[(String, String)]) -> Value {
    match v {
        Value::String(s) => Value::String(m.iter().find(|(a, _)| a == s).map_or_else(|| s.clone(), |(_, b)| b.clone())),
        Value::Array(a) => Value::Array(a.iter().map(|x| remap(x, m)).collect()),
        Value::Object(o) => Value::Object(o.iter().map(|(k, x)| (k.clone(), remap(x, m))).collect()),
        _ => v.clone(),
    }
}
fn strs(v: &[String]) -> Value {
    Value::Array(v.iter().map(|s| json!(s)).collect())
}

fn answer(fix: &Value, f: &str, i: &Value) -> Result<Value, String> {
    let study = &fix["studies"]["same"];
    let sel = |k: &str| -> Vec<Value> {
        match k {
            "one" => vec![json!("p1")],
            "detailOnly" => vec![json!("c2")],
            "both" => vec![json!("c1"), json!("c2")],
            "several" => vec![json!("p1"), json!("d1"), json!("f1"), json!("m1")],
            "unknown" => vec![json!("zz")],
            _ => vec![],
        }
    };
    Ok(match f {
        "fixtures" => fix.clone(),
        "study" => study.clone(),
        "copyOps" => {
            let long = format!("My part {}", "x".repeat(100));
            k::copy_ops(study, &sel(jv::s(i, "k")), &long, Some(&json!([0, 0, 0, 1, 1, 1])))
        }
        "copyOpsNoBox" => k::copy_ops(study, &sel(jv::s(i, "k")), "", None),
        "copySetup" => k::copy_setup(&fix["studies"]["setupStudy"], "whole", None),
        "copySetupPlain" => k::copy_setup(study, "whole", Some(&json!([1, 2, 3, 4, 5, 6]))),
        "readPacket" => {
            let src = i["src"].clone();
            k::read_packet(&src)?
        }
        "readPacketBig" => k::read_packet(&json!("x".repeat(2 * 1024 * 1024 + 1)))?,
        "readPacketMany" => {
            let mut p = fix["packets"]["ops"].clone();
            let o0 = p["ops"][0].clone();
            let ops: Vec<Value> = (0..501)
                .map(|n| {
                    let mut o = o0.clone();
                    jv::set(&mut o, "id", json!(format!("o{n}")));
                    o
                })
                .collect();
            jv::set(&mut p, "ops", Value::Array(ops));
            k::read_packet(&p)?
        }
        "packetText" => json!(k::packet_text(&fix["packets"]["ops"])?),
        "packetTextBig" => json!(k::packet_text(&json!({"x": "y".repeat(2 * 1024 * 1024)}))?),
        "freeName" => {
            let names: HashSet<String> = jv::arr(i.get("names")).iter().map(|s| s.as_str().unwrap_or("").to_string()).collect();
            json!(k::free_name(&names, jv::s(i, "name")))
        }
        "pasteOps" => {
            let (sn, pn) = (jv::s(i, "sn"), jv::s(i, "pn"));
            let mut s = match sn {
                "toolsCap" => {
                    let mut s = fix["studies"]["fresh"].clone();
                    let tools: Vec<Value> = (0..200)
                        .map(|n| new_tool("flat", Some(&json!({"id": format!("q{n}"), "number": n + 10, "d": 2.0 + n as f64 / 10.0}))))
                        .collect();
                    jv::set(&mut s, "tools", Value::Array(tools));
                    s
                }
                "opsCap" => {
                    let mut s = fix["studies"]["fresh"].clone();
                    let ops: Vec<Value> = (0..498)
                        .map(|n| new_op("face", Some(&json!({"id": format!("w{n}"), "name": format!("W{n}")}))).unwrap_or(Value::Null))
                        .collect();
                    jv::set(&mut s, "ops", Value::Array(ops));
                    s
                }
                "postCap" => {
                    let mut s = study.clone();
                    let text = fix["studies"]["setupStudy"]["posts"][0]["text"].clone();
                    let posts: Vec<Value> = (0..20).map(|n| json!({"id": format!("p{n}"), "text": text})).collect();
                    jv::set(&mut s, "posts", Value::Array(posts));
                    s
                }
                other => fix["studies"][other].clone(),
            };
            let old_tools: Vec<Value> = jv::arr(s.get("tools")).iter().filter_map(|x| x.get("id").cloned()).collect();
            let opts = &i["opts"];
            let after = i.get("after").filter(|v| !v.is_null());
            let packet = &fix["packets"][pn];
            let r = k::paste_ops(
                &mut s,
                packet,
                after,
                opts.get("samePart").is_none_or(|v| jv::truthy(Some(v))),
                jv::truthy(opts.get("withSetup")),
            )?;
            let mut m: Vec<(String, String)> = r.ids.iter().enumerate().map(|(n, id)| (id.clone(), format!("N{}", n + 1))).collect();
            let mut n = 0;
            for x in jv::arr(s.get("tools")) {
                if !old_tools.iter().any(|o| jv::strict_eq(Some(o), x.get("id"))) {
                    n += 1;
                    m.push((jv::s(x, "id").to_string(), format!("T{n}")));
                }
            }
            let ops: Vec<Value> = jv::arr(s.get("ops"))
                .iter()
                .map(|o| {
                    let mut e = jv::obj(vec![]);
                    for key in ["id", "name", "tool", "restOf", "side", "geo"] {
                        if let Some(v) = o.get(key) {
                            jv::set(&mut e, key, v.clone());
                        }
                    }
                    let p = o.get("params");
                    for (k2, src) in [("tabAt", "tabAt"), ("startAt", "startAt")] {
                        if let Some(v) = p.and_then(|p| p.get(src)) {
                            jv::set(&mut e, k2, v.clone());
                        }
                    }
                    jv::set(&mut e, "nparams", json!(p.and_then(Value::as_object).map_or(0, |o| o.len())));
                    e
                })
                .collect();
            let tools: Vec<Value> =
                jv::arr(s.get("tools")).iter().map(|x| json!([x.get("id"), x.get("number"), x.get("name"), x.get("d")])).collect();
            let mut setup = jv::obj(vec![]);
            if let Some(sd) = s["setup"].get("sides") {
                jv::set(&mut setup, "sides", sd.clone());
            }
            jv::set(&mut setup, "post", s["setup"]["machine"]["post"].clone());
            jv::set(&mut setup, "program", s["setup"]["program"].clone());
            jv::set(&mut setup, "material", s["setup"]["material"].clone());
            let posts: Vec<Value> =
                jv::arr(s.get("posts")).iter().map(|q| json!([q.get("id"), jv::s(q, "text").encode_utf16().count()])).collect();
            let res = jv::obj(vec![
                ("ids", strs(&r.ids)),
                ("names", strs(&r.names)),
                ("needs", strs(&r.needs)),
                ("added", strs(&r.added)),
                ("setup", json!(r.setup)),
            ]);
            remap(
                &jv::obj(vec![
                    ("r", res),
                    (
                        "study",
                        jv::obj(vec![
                            ("ops", Value::Array(ops)),
                            ("tools", Value::Array(tools)),
                            ("setup", setup),
                            ("posts", Value::Array(posts)),
                        ]),
                    ),
                ]),
                &m,
            )
        }
        "copySettings" => {
            let (a, b) = (&i["a"], &i["b"]);
            let mut to = b.clone();
            let tools: Vec<Value> = jv::arr(fix.get("tools")).to_vec();
            let no = jv::s(i, "suits") == "no";
            let took = k::copy_settings(a, &mut to, &|_| !no, &tools);
            jv::obj(vec![("took", strs(&took)), ("to", to)])
        }
        "needsGeometry" => json!([k::needs_geometry(&i["o"])]),
        other => return Err(format!("unknown fn {other}")),
    })
}

#[test]
fn copy_matches_the_js() {
    let cases: Vec<Value> = serde_json::from_str(DATA).unwrap_or_default();
    let fix = dec(&cases.iter().find(|c| c["fn"] == "fixtures").map(|c| c["out"]["ok"].clone()).unwrap_or(Value::Null));
    assert!(fix.get("studies").is_some());
    let (n, bad) = replay(DATA, &|f, i| answer(&fix, f, i));
    assert!(n > 200, "cases: {n}");
    assert!(bad.is_empty(), "{} differ, first: {:#?}", bad.len(), bad.iter().take(8).collect::<Vec<_>>());
}
