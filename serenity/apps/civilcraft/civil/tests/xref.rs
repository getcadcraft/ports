//! xref.js (0.17.0) against the module run under Node, on real projects (the ground is a TIN built from points, the references
//! are made, read again and taken out; every step's result, the references and the number of undo steps are compared).
//! Oracle: `APP=<0.17.0 app folder> node --import ./loader.mjs xr_oracle.mjs > tests/data/xref_oracle.json`.
mod oracle_util;
use cc_civil::points::Pt;
use cc_civil::project::Project;
use cc_civil::xref::*;
use oracle_util::assert_same;
use serde_json::{Value, json};
use std::collections::HashMap;

const NOW: &str = "2026-12-03T10:00:00.000Z";
const NOW2: &str = "2026-12-04T11:30:00.000Z";

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/xref_oracle.json")).unwrap_or(Value::Null)
}
fn ground(p: &mut Project, z: f64) {
    let mut pts = Vec::new();
    let mut n = 1;
    for x in (0..=100).step_by(50) {
        for y in (0..=100).step_by(50) {
            let bump = if x == 50 && y == 50 { 2.0 } else { 0.0 };
            pts.push(Pt { n: n.to_string(), x: f64::from(x), y: f64::from(y), z: Some(z + bump), d: "G".into(), blk: None });
            n += 1;
        }
    }
    p.set_points(pts, "ground");
}
fn al(id: &str, name: &str, y: f64, z: f64) -> Value {
    json!({ "id": id, "name": name, "start": 0, "pis": [{ "x": 0, "y": y, "r": 0 }, { "x": 100, "y": y, "r": 0 }], "pvis": [{ "sta": 0, "z": z, "L": 0 }, { "sta": 100, "z": z, "L": 0 }] })
}
fn source(z: f64, name: &str, aligns: Vec<Value>, units: Option<&str>) -> Project {
    let mut p = Project::new();
    if let Some(u) = units {
        p.change("u", &mut |s: &mut Value| s["units"] = json!(u));
    }
    p.change("n", &mut |s: &mut Value| s["name"] = json!(name));
    ground(&mut p, z);
    p.change("al", &mut |s: &mut Value| s["alignments"] = json!(aligns.clone()));
    p
}
fn pts(a: &[[f64; 3]]) -> Vec<Value> {
    a.iter().map(|q| json!({ "x": q[0], "y": q[1], "z": q[2] })).collect()
}
fn ids(p: &Project) -> Value {
    let al: Vec<Value> = p.state["alignments"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .map(|a| {
            json!([
                a["id"],
                a["name"],
                a["ref"]["file"].as_str().map_or(Value::Null, |s| json!(s)),
                a["ref"].get("corridor").cloned().unwrap_or(Value::Null)
            ])
        })
        .collect();
    let sf: Vec<Value> = p
        .extra_list()
        .iter()
        .map(|m| {
            json!([
                m["id"],
                m["name"],
                m["ref"]["file"].as_str().map_or(Value::Null, |s| json!(s)),
                m["ref"].get("role").cloned().unwrap_or(Value::Null),
                m["nPts"],
                m["nTris"]
            ])
        })
        .collect();
    json!({ "al": al, "sf": sf, "seq": p.state["seq"] })
}

#[test]
fn tin_signatures_and_what_a_file_offers_match_the_javascript() {
    let o = oracle();
    let p = |a: &[[f64; 3]]| pts(a);
    let faces = |v: Vec<Vec<f64>>| v.into_iter().map(|f| json!(f)).collect::<Vec<_>>();
    let sigs = [
        tin_sig(&[], &[]),
        tin_sig(&p(&[[0.0, 0.0, 0.0], [1.0, 0.0, 0.5], [0.0, 1.0, 1e-7]]), &faces(vec![vec![0.0, 1.0, 2.0]])),
        tin_sig(&p(&[[1_234_567.891, -98_765.4321, 1e9], [0.1234567, 7e12, -3.5]]), &faces(vec![vec![0.0, 1.0, 0.0], vec![1.0, 1.0, 1.0]])),
        tin_sig(&[json!({ "x": "$NaN", "y": 1, "z": 2 })], &[]),
        tin_sig(&p(&[[1e15, 1e-9, -1e15]]), &faces(vec![vec![4_294_967_295.0, 4_294_967_296.0, 2_147_483_648.0]])),
    ];
    assert_same(&o["sig"], &json!(sigs), "tinSig");
    let mut s1 = source(90.0, "Alpha", vec![al("a1", "Road", 0.0, 100.0), al("a2", "Side", 50.0, 101.0)], None);
    let mut s2 = source(95.0, "Beta", vec![al("a1", "Road", 0.0, 100.0), al("a2", "Spur", 25.0, 103.0)], None);
    s2.add_extra_surfaces("x", &[json!({ "name": "Pond", "pts": pts(&[[10.0, 10.0, 80.0], [40.0, 10.0, 81.0], [10.0, 40.0, 82.0], [40.0, 40.0, 83.0]]), "faces": [[0, 1, 2], [1, 3, 2]] })]);
    s2.change("pad", &mut |s: &mut Value| s["pads"] = json!([{ "id": "pd1", "name": "Pad", "z": 99, "pts": [{ "x": 20, "y": 20 }, { "x": 60, "y": 20 }, { "x": 60, "y": 60 }, { "x": 20, "y": 60 }] }]));
    let mut sm = source(10.0, "Metric", vec![al("a1", "Road", 0.0, 12.0)], Some("m"));
    assert_same(&o["list"]["s1"], &list_source(&mut s1), "listSource s1");
    assert_same(&o["list"]["s2"], &list_source(&mut s2), "listSource s2");
    assert_same(&o["list"]["sm"], &list_source(&mut sm), "listSource sm");
    let summ = |s: &mut Project| {
        surfaces_of(s)
            .iter()
            .map(|g| {
                let (p, f) = (g["pts"].as_array().cloned().unwrap_or_default(), g["faces"].as_array().cloned().unwrap_or_default());
                json!({ "name": g["name"], "kind": g["kind"], "role": g["role"], "n": p.len(), "f": f.len(), "sig": tin_sig(&p, &f) })
            })
            .collect::<Vec<_>>()
    };
    assert_same(&o["surf"]["s1"], &json!(summ(&mut s1)), "surfacesOf s1");
    assert_same(&o["surf"]["s2"], &json!(summ(&mut s2)), "surfacesOf s2");
}

#[test]
fn references_are_made_checked_refreshed_and_taken_out_as_the_javascript_does() {
    let o = oracle();
    let mut s1 = source(90.0, "Alpha", vec![al("a1", "Road", 0.0, 100.0), al("a2", "Side", 50.0, 101.0)], None);
    let mut s2 = source(95.0, "Beta", vec![al("a1", "Road", 0.0, 100.0), al("a2", "Spur", 25.0, 103.0)], None);
    s2.add_extra_surfaces("x", &[json!({ "name": "Pond", "pts": pts(&[[10.0, 10.0, 80.0], [40.0, 10.0, 81.0], [10.0, 40.0, 82.0], [40.0, 40.0, 83.0]]), "faces": [[0, 1, 2], [1, 3, 2]] })]);
    s2.change("pad", &mut |s: &mut Value| s["pads"] = json!([{ "id": "pd1", "name": "Pad", "z": 99, "pts": [{ "x": 20, "y": 20 }, { "x": 60, "y": 20 }, { "x": 60, "y": 60 }, { "x": 20, "y": 60 }] }]));
    let mut sm = source(10.0, "Metric", vec![al("a1", "Road", 0.0, 12.0)], Some("m"));
    let mut mine = Project::new();
    let steps = o["steps"].as_array().cloned().unwrap_or_default();
    let mut it = steps.iter();
    let mut check = |mine: &Project, v: Value, name: &str| {
        let want = it.next().cloned().unwrap_or(Value::Null);
        assert_eq!(want["name"].as_str(), Some(name), "the oracle's step order");
        assert_same(&want["v"], &v, &format!("{name}: result"));
        assert_eq!(want["undo"].as_u64().unwrap_or(u64::MAX) as usize, mine.undo_stack.len(), "{name}: undo steps");
        assert_same(&want["refs"], &json!(refs_of(mine)), &format!("{name}: refsOf"));
        assert_same(&want["ids"], &ids(mine), &format!("{name}: alignments and surfaces"));
        assert_eq!(want["gsig"].as_str(), Some(cc_civil::ref_bundle::ground_sig(mine).as_str()), "{name}: groundSig");
    };
    check(&mine, container_info(&mine), "empty-container");
    let r = reference_file(&mut mine, &mut s1, "alpha.cc", &json!({ "surfaces": "*", "alignments": "*", "now": NOW }));
    check(&mine, r, "ref-alpha");
    let r = reference_file(&mut mine, &mut s1, "alpha.cc", &json!({ "surfaces": "*", "alignments": "*", "now": NOW }));
    check(&mine, r, "again");
    let r = reference_file(&mut mine, &mut s1, "", &json!({ "surfaces": "*", "now": NOW }));
    check(&mine, r, "nofile");
    let r = reference_file(&mut mine, &mut s2, "beta.cc", &json!({ "surfaces": [], "alignments": [], "now": NOW }));
    check(&mine, r, "nothing");
    let r = reference_file(&mut mine, &mut sm, "metric.cc", &json!({ "surfaces": "*", "alignments": "*", "now": NOW }));
    check(&mine, r, "units");
    let r = reference_file(
        &mut mine,
        &mut s2,
        "beta.cc",
        &json!({ "surfaces": ["Pond", "Nope"], "alignments": ["a2"], "corridor": true, "now": NOW }),
    );
    check(&mine, r, "ref-beta-some");
    let r = reference_file(&mut mine, &mut s2, "beta.cc", &json!({ "surfaces": "*", "alignments": "*", "now": NOW }));
    check(&mine, r, "ref-beta-more");
    check(&mine, container_info(&mine), "container");
    let mut both: HashMap<String, Project> = HashMap::new();
    both.insert("alpha.cc".into(), s1);
    both.insert("beta.cc".into(), s2);
    let r = check_sources(&mine, &mut both);
    check(&mine, json!(r), "check-same");
    let mut only: HashMap<String, Project> = HashMap::new();
    only.insert("alpha.cc".into(), both.remove("alpha.cc").unwrap_or_else(Project::new));
    let r = check_sources(&mine, &mut only);
    check(&mine, json!(r), "check-nofile");
    mine.change("hack", &mut |s: &mut Value| s["alignments"][0]["pis"] = json!([]));
    let blocked = json!({ "blocked": mine.ref_blocked() });
    check(&mine, blocked, "blocked");
    mine.change("rename", &mut |s: &mut Value| s["alignments"][0]["name"] = json!("Renamed"));
    let blocked = json!({ "blocked": mine.ref_blocked() });
    check(&mine, blocked, "after-rename");
    let mut s1 = only.remove("alpha.cc").unwrap_or_else(Project::new);
    let mut s2 = both.remove("beta.cc").unwrap_or_else(Project::new);
    s1.change("al2", &mut |s: &mut Value| s["alignments"][0]["pis"] = json!([{ "x": 0, "y": 0, "r": 0 }, { "x": 120, "y": 5, "r": 0 }]));
    ground(&mut s1, 91.0);
    s2.change("drop", &mut |s: &mut Value| {
        let kept: Vec<Value> = s["alignments"].as_array().cloned().unwrap_or_default().into_iter().filter(|a| a["id"] == "a1").collect();
        s["alignments"] = json!(kept);
    });
    let mut both: HashMap<String, Project> = HashMap::new();
    both.insert("alpha.cc".into(), s1);
    both.insert("beta.cc".into(), s2);
    let r = check_sources(&mine, &mut both);
    check(&mine, json!(r), "check-changed");
    let mut s1 = both.remove("alpha.cc").unwrap_or_else(Project::new);
    let mut s2 = both.remove("beta.cc").unwrap_or_else(Project::new);
    let r = refresh_file(&mut mine, &mut s1, "alpha.cc", &json!({ "now": NOW2 }));
    check(&mine, r, "refresh-alpha");
    let r = refresh_file(&mut mine, &mut s2, "beta.cc", &json!({ "now": NOW2 }));
    check(&mine, r, "refresh-beta");
    let r = refresh_file(&mut mine, &mut s2, "none.cc", &json!({ "now": NOW2 }));
    check(&mine, r, "refresh-none");
    let mut both: HashMap<String, Project> = HashMap::new();
    both.insert("alpha.cc".into(), s1);
    both.insert("beta.cc".into(), s2);
    let r = check_sources(&mine, &mut both);
    check(&mine, json!(r), "check-after");
    let n = unreference(&mut mine, "beta.cc");
    check(&mine, json!(n), "unref-beta");
    let n = unreference(&mut mine, "beta.cc");
    check(&mine, json!(n), "unref-none");
    mine.change("own", &mut |s: &mut Value| {
        s["pads"] = json!([{ "id": "pd9", "name": "Own", "z": 90, "pts": [{ "x": 0, "y": 0 }, { "x": 5, "y": 0 }, { "x": 5, "y": 5 }] }])
    });
    check(&mine, container_info(&mine), "container-own");
    let mut m2 = Project::new();
    let r = reference_file(&mut m2, &mut sm, "metric.cc", &json!({ "surfaces": "*", "alignments": "*", "adoptUnits": true, "now": NOW }));
    check(&m2, r, "adopt");
    assert_eq!(m2.state["units"], o["adoptUnits"]);
}
