//! clash-results.js (clash_results.rs) against the JavaScript's own run (BimCraft 0.17.0), recorded in
//! data/clash_results_oracle.json by:
//!   node tests/oracle_js/clash_results.mjs tests/data <bimcraft-0.17.0 release folder>
mod common_e;
use std::collections::HashMap;

use cc_bim::clash_results::*;
use common_e::{close, load};
use serde_json::{Value as J, json};

fn words(k: &str, p: &[(&str, String)]) -> String {
    if p.is_empty() {
        return k.to_string();
    }
    let mut v: Vec<String> = p.iter().map(|(a, b)| format!("{a}={b}")).collect();
    v.sort_by_key(|s| s.split('=').next().unwrap_or_default().to_string());
    format!("{k}{{{}}}", v.join(","))
}
fn raw_of(v: &J) -> RawClash {
    RawClash {
        a: v["a"].as_i64().unwrap(),
        b: v["b"].as_i64().unwrap(),
        point: [0, 1, 2].map(|i| v["point"][i].as_f64().unwrap_or(f64::NAN)),
        depth: v["depth"].as_f64().unwrap_or(f64::NAN),
        kind: v.get("kind").and_then(J::as_str).map(str::to_string),
        touch: v.get("touch").and_then(J::as_bool).unwrap_or(false),
    }
}
fn ids(v: &J) -> Vec<String> {
    v.as_array().unwrap().iter().map(|x| x.as_str().unwrap().to_string()).collect()
}
fn none(v: &J) -> Option<&J> {
    if v.is_null() { None } else { Some(v) }
}
fn misc<'a>(d: &'a J, what: &str) -> &'a J {
    d["misc"].as_array().unwrap().iter().find(|m| m["what"] == what).unwrap_or_else(|| panic!("no {what}"))
}

#[test]
fn hits_runs_and_groups() {
    let d = load("clash_results_oracle.json");
    let info: HashMap<i64, J> = d["info"].as_object().unwrap().iter().map(|(k, v)| (k.parse().unwrap(), v.clone())).collect();
    let infof = |k: i64| {
        info.get(&k).map(|v| ElInfo {
            guid: v["guid"].as_str().map(str::to_string),
            name: v["name"].as_str().unwrap_or_default().to_string(),
            cls: v["cls"].as_str().unwrap_or_default().to_string(),
            level: v["level"].as_str().unwrap_or_default().to_string(),
        })
    };
    let raw: Vec<RawClash> = d["raw"].as_array().unwrap().iter().map(raw_of).collect();
    let hits = to_hits(&raw, &infof, &|p| p.to_vec());
    close(&J::Array(hits.clone()), &d["hits"], "toHits");
    assert_eq!(pair_id("b", "a"), "a|b");
    for c in d["runs"].as_array().unwrap() {
        let o = &c["opts"];
        let prev = none(&c["prev"]);
        let hs = c["hits"].as_array().unwrap();
        let r = compare_runs(
            prev,
            hs,
            o.get("posTol").and_then(J::as_f64).unwrap_or(0.01),
            o.get("at").and_then(J::as_str),
            o.get("rules").and_then(J::as_str).unwrap_or(""),
            o.get("tol").and_then(J::as_f64).unwrap_or(0.0),
        );
        let mut got = r.result.clone();
        let mut pairs: Vec<J> = r.id_map.iter().map(|(a, b)| json!([a, b])).collect();
        pairs.sort_by_key(|p| p[0].as_str().unwrap().to_string());
        got.as_object_mut().unwrap().insert("idMap".into(), J::Array(pairs));
        let mut want = c["out"].clone();
        if let Some(m) = want["idMap"].as_array_mut() {
            m.sort_by_key(|p| p[0].as_str().unwrap().to_string());
        }
        close(&got, &want, "compareRuns");
    }
    // groups
    let many: J = d["groups"][0]["out"]["hits"].clone();
    let mres = json!({"v": 1, "runAt": null, "rules": "", "tol": 0, "hits": many, "resolved": [], "groups": []});
    for c in d["groups"].as_array().unwrap() {
        let dist = c["distance"].as_f64().unwrap_or(1.0);
        let got = group_by(&mres, c["how"].as_str().unwrap(), dist, None).unwrap();
        close(&got, &c["out"], &format!("groupBy {} {}", c["how"], c["distance"]));
    }
    assert_eq!(group_by(&mres, "zzz", 1.0, None), Err("clash.group.how"));
    let grouped = group_by(&mres, "level", 1.0, None).unwrap();
    let h0 = many[0]["id"].as_str().unwrap().to_string();
    let h1 = many[1]["id"].as_str().unwrap().to_string();
    let h2 = many[2]["id"].as_str().unwrap().to_string();
    let hand = hand_group(&grouped, &[h0.clone(), h1, "nope".into(), h0.clone()], "By hand");
    close(&hand, &misc(&d, "hand")["out"], "handGroup");
    close(&hand_group(&grouped, &["nope".into()], "x"), &misc(&d, "hand none")["out"], "handGroup none");
    close(&hand_group(&grouped, &[h2], ""), &misc(&d, "hand noname")["out"], "handGroup noname");
    let regroup = group_by(&hand, "element", 1.0, None).unwrap();
    close(&regroup, &misc(&d, "regroup")["out"], "regroup");
    close(&group_by(&regroup, "element", 1.0, None).unwrap(), &misc(&d, "regroup again")["out"], "regroup again");
    let named = |g: &str| if g.starts_with("Gid200") { Some(format!("Named {g}")) } else { None };
    close(&group_by(&mres, "element", 1.0, Some(&named)).unwrap(), &misc(&d, "nameOf")["out"], "nameOf");
    let gid0 = regroup["groups"][0]["id"].as_str().unwrap().to_string();
    close(&rename_group(&regroup, &gid0, "Renamed"), &misc(&d, "rename")["out"], "rename");
    close(&rename_group(&regroup, &gid0, ""), &misc(&d, "rename empty")["out"], "rename empty");
    close(&remove_group(&regroup, &gid0), &misc(&d, "remove")["out"], "remove");
    close(&ungroup_hit(&regroup, &h0), &misc(&d, "ungroup")["out"], "ungroup");
    let who = Who { by: "Zed".into(), note: "why".into(), at: Some("2026-03-03".into()) };
    for st in ["review", "approved", "resolved", "bogus"] {
        close(&set_group_status(&regroup, &gid0, st, &who), &misc(&d, &format!("status {st}"))["out"], st);
    }
    close(&set_group_status(&regroup, "zz", "approved", &Who::default()), &misc(&d, "status nogroup")["out"], "nogroup");
    let a = set_approved(&mres, std::slice::from_ref(&h0), true, &Who { by: "a".into(), note: String::new(), at: Some("x".into()) });
    close(&set_approved(&a, &[h0], false, &Who::default()), &misc(&d, "unapprove")["out"], "unapprove");
    // carry
    let c = misc(&d, "carry");
    let prev = json!({"groups": c["prevGroups"]});
    let r2 = &d["runs"][1]["out"];
    let carried_in = {
        let mut r = r2.clone();
        let hs: Vec<J> = many
            .as_array()
            .unwrap()
            .iter()
            .take(5)
            .enumerate()
            .map(|(i, h)| {
                let mut h = h.clone();
                if i == 0 {
                    h["id"] = json!("moved");
                }
                h
            })
            .collect();
        r["hits"] = J::Array(hs);
        r.as_object_mut().unwrap().remove("idMap");
        r
    };
    let idm: HashMap<String, String> = HashMap::from([(many[0]["id"].as_str().unwrap().to_string(), "moved".to_string())]);
    close(&carry_groups(Some(&prev), &carried_in, &idm), &c["out"], "carryGroups");
    // counts / rows
    let counts = misc(&d, "counts");
    let approved = &misc(&d, "approved")["out"];
    close(&counts_of(Some(approved)), &counts["out"], "countsOf");
    close(&counts_of(None), &counts["none"], "countsOf none");
    close(&J::Array(group_rows(&regroup)), &counts["rows"], "groupRows");
    let rows = misc(&d, "found")["rows"].as_array().unwrap().clone();
    let r = |n: usize| -> Vec<RawClash> { raw.iter().take(n).cloned().collect() };
    assert_eq!(found_line(&r(2), &words), rows[0].as_str().unwrap());
    assert_eq!(found_line(&raw, &words), rows[1].as_str().unwrap());
    assert_eq!(found_line(&[], &words), rows[2].as_str().unwrap());
}

#[test]
fn topics_cleaning_and_packing() {
    let d = load("clash_results_oracle.json");
    let many: J = d["groups"][0]["out"]["hits"].clone();
    let mres = json!({"v": 1, "runAt": null, "rules": "", "tol": 0, "hits": many, "resolved": [], "groups": []});
    let regroup = {
        let hand = hand_group(
            &group_by(&mres, "level", 1.0, None).unwrap(),
            &[many[0]["id"].as_str().unwrap().into(), many[1]["id"].as_str().unwrap().into()],
            "By hand",
        );
        group_by(&hand, "element", 1.0, None).unwrap()
    };
    let mut with_rec = regroup.clone();
    with_rec["record"] = json!({"at": "2026-01-02T03:04:05Z", "ruleSet": "Std"});
    let mut n = 0;
    let mut guid = || {
        n += 1;
        format!("T{n:03}")
    };
    let opts =
        |author: &str, now: &str, inc: bool| TopicOpts { author: author.into(), now: now.into(), include_approved: inc, viewpoint: None };
    let got = group_topics(&with_rec, &mut guid, &opts("me", "2026-04-04T00:00:00Z", false));
    close(&J::Array(got), &misc(&d, "topics")["out"], "topics");
    let ap = set_approved(&with_rec, &[many[0]["id"].as_str().unwrap().to_string()], true, &Who::default());
    close(&J::Array(group_topics(&ap, &mut guid, &opts("me", "N", true))), &misc(&d, "topics approved")["out"], "topics approved");
    let approved = &misc(&d, "approved")["out"];
    close(&J::Array(group_topics(approved, &mut guid, &opts("", "N2", false))), &misc(&d, "topics hits only")["out"], "topics hits only");
    let vp = |sel: &[String], hs: &[J]| json!({"camera": {"n": sel.len()}, "selection": sel, "extra": hs.len()});
    let o = TopicOpts { author: "q".into(), now: "N3".into(), include_approved: false, viewpoint: Some(&vp) };
    close(&J::Array(group_topics(&mres, &mut guid, &o)), &misc(&d, "topics vp")["out"], "topics vp");
    // cleaning
    for c in misc(&d, "clean")["rows"].as_array().unwrap() {
        close(&clean_result(&c["raw"]).unwrap_or(J::Null), &c["out"], &format!("cleanResult {}", c["raw"]));
    }
    let _ = clean_hit(&J::Null);
    // packing
    for c in misc(&d, "pack")["rows"].as_array().unwrap() {
        let text = pack_result(&c["in"]).unwrap();
        assert_eq!(
            serde_json::from_str::<J>(&text).unwrap(),
            serde_json::from_str::<J>(c["text"].as_str().unwrap()).unwrap(),
            "packResult"
        );
        close(&unpack_result(&text).unwrap_or(J::Null), &c["back"], "unpackResult");
    }
    for c in misc(&d, "unpack")["rows"].as_array().unwrap() {
        close(&unpack_result(c["s"].as_str().unwrap_or("")).unwrap_or(J::Null), &c["out"], &format!("unpack {}", c["s"]));
    }
    let big = misc(&d, "big");
    let ids: Vec<String> = (0..500).map(|i| format!("id{i}")).collect();
    let hits: Vec<J> = (0..5000)
        .map(|i| json!({"id": format!("h{i}"), "ga": format!("a{i}"), "gb": format!("b{i}"), "na": "n".repeat(250), "nb": "m".repeat(250), "ca": "IfcWall", "cb": "IfcSlab", "level": "L", "pt": [i, i, i], "depth": 0.1, "kind": "hard", "state": "new"}))
        .collect();
    let res =
        json!({"v": 1, "hits": hits, "resolved": [], "groups": [], "record": {"at": "x", "out": {"neither": {"n": 500, "ids": ids}}}});
    assert_eq!(pack_result(&res), Err("clash.save.toobig"));
    assert_eq!(big["err"], "clash.save.toobig");
    let w = misc(&d, "window");
    let (k, extra) = (usize::try_from(w["k"].as_u64().unwrap()).unwrap(), usize::try_from(w["extra"].as_u64().unwrap()).unwrap());
    let hits: Vec<J> = (0..5000)
        .map(|i| json!({"id": format!("h{i}"), "ga": format!("a{i}"), "gb": format!("b{i}"), "na": "n".repeat(k + usize::from(i < extra)), "nb": "m", "ca": "IfcWall", "cb": "IfcSlab", "level": "L", "pt": [i, i, i], "depth": 0.1, "kind": "hard", "state": "new"}))
        .collect();
    let ids: Vec<String> = (0..500).map(|i| format!("id{i}")).collect();
    let res =
        json!({"v": 1, "hits": hits, "resolved": [], "groups": [], "record": {"at": "x", "out": {"neither": {"n": 500, "ids": ids}}}});
    let text = pack_result(&res).unwrap();
    assert_eq!(text.encode_utf16().count(), usize::try_from(w["len"].as_u64().unwrap()).unwrap());
    let back: J = serde_json::from_str(&text).unwrap();
    assert_eq!(back["record"]["out"]["neither"]["ids"].as_array().unwrap().len(), 0);
    let _ = ids;
}
