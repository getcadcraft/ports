// Oracle test for sweeps-model.js (BimCraft 0.17.0): profiles, trims and sweeps along walls, a room, a path, a drawn floor and a roof's
// eave, replayed step by step on one small building. Expected values come from the JavaScript, run through the real `op` of model-ops.js:
//   node tests/fp19b1_e_oracle.mjs tests/data <bimcraft-0.17.0 folder>   (this also writes data/fp19b1_e_base.ifc)
mod fp19f_common;
use std::sync::Arc;

use cc_bim::draw::sweeps_model as sm;
use cc_bim::draw::writer::W;
use cc_bim::wapi::Api;
use serde_json::{Value as J, json};

const DOC: &str = include_str!("data/fp19b1_e_oracle.json");
const BASE: &str = include_str!("data/fp19b1_e_base.ifc");

fn without_ids(v: &J, map: &[(String, String)]) -> J {
    match v {
        J::Object(m) => J::Object(
            m.iter()
                .filter(|(k, _)| !matches!(k.as_str(), "id" | "ids" | "journal" | "storey"))
                .map(|(k, x)| (k.clone(), without_ids(x, map)))
                .collect(),
        ),
        J::Array(a) => J::Array(a.iter().map(|x| without_ids(x, map)).collect()),
        J::String(s) => J::String(map.iter().find(|(r, _)| r == s).map_or_else(|| s.clone(), |(_, j)| j.clone())),
        o => o.clone(),
    }
}
fn to_rust(v: &J, map: &[(String, String)]) -> J {
    match v {
        J::Array(a) => J::Array(a.iter().map(|x| to_rust(x, map)).collect()),
        J::Object(m) => J::Object(m.iter().map(|(k, x)| (k.clone(), to_rust(x, map))).collect()),
        J::String(s) => J::String(map.iter().find(|(_, j)| j == s).map_or_else(|| s.clone(), |(r, _)| r.clone())),
        o => o.clone(),
    }
}
fn state(w: &mut W<'_>) -> (Vec<J>, J) {
    let sweeps: Vec<J> = sm::read_sweeps(w, None).expect("sweeps").iter().map(sm::Sweep::to_json).collect();
    let all: Vec<J> = sm::all_profiles(w).expect("all").iter().map(sm::Offered::to_json).collect();
    let own: Vec<J> = sm::read_profiles(w).expect("own").iter().map(cc_bim::arch_profiles::profile_to_json).collect();
    let rows: Vec<J> = sm::sweep_rows(w)
        .expect("rows")
        .iter()
        .map(|r| json!({ "profile": r.profile, "material": r.material, "length": r.length, "count": r.count, "lost": r.lost }))
        .collect();
    let trims = json!([sm::trims_shown(w, "v1"), sm::trims_shown(w, "v2"), sm::trims_shown(w, "")]);
    let users: Vec<J> = ["start-skirting", "custom", "nope"].iter().map(|p| json!(sm::users_of(w, p, &[]).expect("users"))).collect();
    (sweeps.clone(), json!({ "sweeps": sweeps, "all": all, "own": own, "rows": rows, "trims": trims, "users": users }))
}

#[test]
fn fp19b1_sweeps_match_the_javascript() {
    let doc: J = serde_json::from_str(DOC).expect("the oracle file is JSON");
    let mut api = Api::open(Arc::from(BASE.as_bytes().to_vec().into_boxed_slice()), 1).expect("the model opens");
    let mut w = W::new(&mut api).expect("writer");
    let mut map: Vec<(String, String)> = Vec::new();
    let mut bad: Vec<String> = Vec::new();
    for (i, s) in doc["steps"].as_array().expect("steps").iter().enumerate() {
        let a = &to_rust(&s["args"], &map);
        let f = s["fn"].as_str().unwrap_or("");
        let got = w
            .run(|w| match f {
                "addSweep" => sm::add_sweep(w, &a[0]).map(|o| o.to_json()),
                "changeSweep" => sm::change_sweep_in(w, a[0].as_str().unwrap_or(""), &a[1]).map(|o| o.to_json()),
                "deleteSweep" => sm::delete_sweep(w, a[0].as_str().unwrap_or("")).map(|o| o.to_json()),
                "setTrimsShown" => sm::set_trims_shown(w, a[0].as_str().unwrap_or(""), a[1].as_bool().unwrap_or(false))
                    .map(|(id, ids)| json!({ "id": id, "ids": ids })),
                "saveProfilesOp" => sm::save_profiles(w, &a[0], &[], &mut |_| Ok(())).map(|(id, ids)| json!({ "id": id, "ids": ids })),
                other => panic!("unknown step {other}"),
            })
            .map(|(v, _)| v)
            .map_err(|e| e.0);
        let (mine, mut st) = state(&mut w);
        let want = &s["state"];
        for (x, y) in mine.iter().zip(want["sweeps"].as_array().map(Vec::as_slice).unwrap_or(&[])) {
            if let (Some(r), Some(j)) = (x["guid"].as_str(), y["guid"].as_str())
                && !map.iter().any(|(rr, _)| rr == r)
            {
                map.push((r.to_string(), j.to_string()));
            }
        }
        st = without_ids(&st, &map);
        match (&got, s.get("throws").and_then(J::as_str)) {
            (Err(k), Some(want)) => {
                if k != want {
                    bad.push(format!("step#{i} {f}: refused with {k}, JS {want}"));
                }
            }
            (Ok(v), None) => {
                if let Err(e) = fp19f_common::same(&without_ids(v, &map), &without_ids(&s["out"], &[]), &format!("step#{i} {f}.out")) {
                    bad.push(e);
                }
            }
            (g, t) => bad.push(format!("step#{i} {f}: Rust {g:?}, JS throws {t:?}")),
        }
        // the names `usersOf` gives come from the catalog (sweep.used.sweep, "Trim {name}"), which the Rust catalogs do not hold: only their number is compared
        let count =
            |v: &J| J::Array(v.as_array().map(|a| a.iter().map(|x| json!(x.as_array().map_or(0, Vec::len))).collect()).unwrap_or_default());
        if let Err(e) = fp19f_common::same(&count(&st["users"]), &count(&want["users"]), &format!("step#{i} {f}.users")) {
            bad.push(e);
        }
        for k in ["sweeps", "all", "own", "rows", "trims"] {
            if let Err(e) = fp19f_common::same(&st[k], &without_ids(&want[k], &[]), &format!("step#{i} {f}.{k}")) {
                bad.push(e);
            }
        }
    }
    assert!(bad.is_empty(), "{} differences, first: {:#?}", bad.len(), bad.iter().take(14).collect::<Vec<_>>());
}
