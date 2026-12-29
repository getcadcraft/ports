// Oracle test for elec-circuits.js (BimCraft 0.17.0): the project's electrical settings and cable makeups, circuits written and changed,
// the checks and a panel's schedule, replayed step by step on the same model. Expected values come from the JavaScript, run through the real
// `op` of model-ops.js: node tests/fp19b1_c_oracle.mjs tests/data <bimcraft-0.17.0 folder> (this also writes data/fp19b1_c_base.ifc).
mod fp19f_common;
use std::sync::Arc;

use cc_bim::draw::elec_circuits as ec;
use cc_bim::draw::writer::W;
use cc_bim::res_elec::read_devices_ifc;
use cc_bim::wapi::Api;
use serde_json::{Value as J, json};

const DOC: &str = include_str!("data/fp19b1_c_oracle.json");
const BASE: &str = include_str!("data/fp19b1_c_base.ifc");

fn strs(v: &J) -> Vec<String> {
    v.as_array().map(|a| a.iter().map(|x| x.as_str().unwrap_or("").to_string()).collect()).unwrap_or_default()
}
fn t(k: &str, p: Option<&[(&str, J)]>) -> String {
    match p {
        Some(p) => {
            let mut m = serde_json::Map::new();
            for (a, b) in p {
                m.insert((*a).to_string(), b.clone());
            }
            format!("T:{k}:{}", J::Object(m))
        }
        None => format!("T:{k}"),
    }
}
fn state(w: &mut W<'_>) -> J {
    let devs = read_devices_ifc(w).expect("devices");
    let circuits: Vec<J> = ec::read_circuits(w, Some(&devs)).expect("circuits").iter().map(ec::Circuit::to_json).collect();
    let settings = ec::read_elec_settings(w).expect("settings").to_json();
    let makeups: Vec<J> = ec::read_makeups(w).expect("makeups").iter().map(ec::Makeup::to_json).collect();
    let labels: Vec<J> = devs.iter().map(|d| json!([d.tag, d.circuit])).collect();
    let chk = ec::check_circuits(w, true, &t).expect("check");
    let mut scheds = Vec::new();
    for tag in ["P1", "P2"] {
        let g = devs.iter().find(|d| d.tag == tag).map(|d| d.guid.clone()).unwrap_or_default();
        let sc = ec::panel_schedule(&chk, &g, true, &|k| t(k, None));
        scheds.push((sc.to_json(), ec::schedule_csv(&sc)));
    }
    json!({ "circuits": circuits, "settings": settings, "makeups": makeups, "labels": labels, "check": chk.to_json(),
            "sch": scheds.iter().map(|s| s.0.clone()).collect::<Vec<_>>(), "csv": scheds.iter().map(|s| s.1.clone()).collect::<Vec<_>>() })
}
/// ids and guids are the writer's own (new guids are random): ids are dropped from both sides, guids are mapped to the JavaScript's
fn strip(v: &J, map: &[(String, String)]) -> J {
    match v {
        J::Object(m) => J::Object(
            m.iter().filter(|(k, _)| !matches!(k.as_str(), "id" | "ids" | "journal")).map(|(k, x)| (k.clone(), strip(x, map))).collect(),
        ),
        J::Array(a) => J::Array(a.iter().map(|x| strip(x, map)).collect()),
        J::String(s) => J::String(map.iter().find(|(r, _)| r == s).map_or_else(|| s.clone(), |(_, j)| j.clone())),
        o => o.clone(),
    }
}
/// every string of `v` that is one of the JavaScript's guids, as ours
fn to_rust(v: &J, map: &[(String, String)]) -> J {
    match v {
        J::Array(a) => J::Array(a.iter().map(|x| to_rust(x, map)).collect()),
        J::Object(m) => J::Object(m.iter().map(|(k, x)| (k.clone(), to_rust(x, map))).collect()),
        J::String(s) => J::String(map.iter().find(|(_, j)| j == s).map_or_else(|| s.clone(), |(r, _)| r.clone())),
        o => o.clone(),
    }
}
/// pairs (ours, JavaScript's) for each circuit, its breaker and its cable, in the same order
fn learn(map: &mut Vec<(String, String)>, ours: &J, js: &J) {
    let (Some(a), Some(b)) = (ours.as_array(), js.as_array()) else { return };
    for (x, y) in a.iter().zip(b.iter()) {
        for k in ["guid", "breaker", "cable"] {
            if let (Some(r), Some(j)) = (x[k].as_str(), y[k].as_str())
                && !map.iter().any(|(rr, _)| rr == r)
            {
                map.push((r.to_string(), j.to_string()));
            }
        }
    }
}

#[test]
fn fp19b1_elec_circuits_match_the_javascript() {
    let doc: J = serde_json::from_str(DOC).expect("the oracle file is JSON");
    let mut api = Api::open(Arc::from(BASE.as_bytes().to_vec().into_boxed_slice()), 1).expect("the model opens");
    let mut w = W::new(&mut api).expect("writer");
    let mut bad: Vec<String> = Vec::new();
    let mut proposals: Vec<J> = Vec::new();
    let mut map: Vec<(String, String)> = Vec::new();
    for (i, s) in doc["steps"].as_array().expect("steps").iter().enumerate() {
        let a_js = &s["args"];
        let a = &to_rust(a_js, &map);
        let fname = s["fn"].as_str().unwrap_or("");
        if fname == "proposals" {
            let chk = w.run(|w| ec::check_circuits(w, true, &t).map(|c| c.proposals)).map(|(v, _)| v).expect("check");
            proposals = chk;
            if let Err(e) = fp19f_common::same(&strip(&J::Array(proposals.clone()), &map), &s["out"], &format!("step#{i}.proposals")) {
                bad.push(e);
            }
            continue;
        }
        let got = w
            .run(|w| match fname {
                "setElecSettings" => ec::set_elec_settings(w, &a[0]),
                "setMakeups" => {
                    let renames: std::collections::HashMap<String, String> = a
                        .get(1)
                        .and_then(J::as_object)
                        .map(|m| m.iter().map(|(k, v)| (k.clone(), v.as_str().unwrap_or("").to_string())).collect())
                        .unwrap_or_default();
                    ec::set_makeups(w, a[0].as_array().map(Vec::as_slice).unwrap_or(&[]), &renames, true)
                }
                "addCircuit" => ec::add_circuit(w, &a[0], true),
                "changeCircuit" => ec::change_circuit(w, a[0].as_str().unwrap_or(""), &a[1], true),
                "setMakeup" => ec::set_makeup(w, &strs(&a[0]), a[1].as_str().unwrap_or(""), true),
                "assignDevices" => ec::assign_devices(w, a[0].as_str(), &strs(&a[1]), true),
                "removeCircuits" => ec::remove_circuits(w, &strs(&a[0])),
                "circuitsFromLabels" => ec::circuits_from_labels(w, a[0].as_str().unwrap_or(""), true),
                "applySizes" => ec::apply_sizes(w, &proposals, true),
                other => panic!("unknown step {other}"),
            })
            .map(|(v, _)| v)
            .map_err(|e| e.0);
        let mut st = state(&mut w);
        let want = &s["state"];
        learn(&mut map, &st["circuits"], &want["circuits"]);
        st = strip(&st, &map);
        match (&got, s.get("throws").and_then(J::as_str)) {
            (Err(k), Some(want)) => {
                if k != want {
                    bad.push(format!("step#{i} {fname}: refused with {k}, JS {want}"));
                }
            }
            (Ok(v), None) => {
                if let Err(e) = fp19f_common::same(&strip(&v.to_json(), &map), &strip(&s["out"], &[]), &format!("step#{i} {fname}.out")) {
                    bad.push(e);
                }
            }
            (g, th) => bad.push(format!("step#{i} {fname}: Rust {g:?}, JS throws {th:?}")),
        }
        for k in ["circuits", "settings", "makeups", "labels", "check"] {
            if let Err(e) = fp19f_common::same(&st[k], &strip(&want[k], &[]), &format!("step#{i} {fname}.{k}")) {
                bad.push(e);
            }
        }
        for (n, sc) in want["schedules"].as_array().map(Vec::as_slice).unwrap_or(&[]).iter().enumerate() {
            if let Err(e) = fp19f_common::same(&st["sch"][n], &sc["sc"], &format!("step#{i} {fname}.schedule{n}")) {
                bad.push(e);
            }
            if let Some(csv) = sc.get("csv")
                && let Err(e) = fp19f_common::same(&st["csv"][n], csv, &format!("step#{i} {fname}.csv{n}"))
            {
                bad.push(e);
            }
        }
    }
    let shown: Vec<String> = bad.iter().take(12).cloned().collect();
    assert!(bad.is_empty(), "{} differences, first: {:#?}", bad.len(), shown);
}
