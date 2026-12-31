//! rivet-nut.js (0.17.0) against the JS: `node tests/oracle_js/rivet_nut.mjs <partcraft-0.17.0>/app > tests/data/rivet_nut_oracle.json`.
//! Meshes are boxes, stacks, a tilted plate and hostile triangle lists; the expected walls, edges, reports and refusals are what the
//! JS answers. The language function is a stub that returns the key and its fills, so the words are compared as key and fills.

use cc_part::i18n::F;
use cc_part::rivet_nut::*;
use cc_part::voxel::TriMesh;
use serde_json::Value;

const DATA: &str = include_str!("data/rivet_nut_oracle.json");

fn num(v: &Value) -> f64 {
    match v {
        Value::String(t) if t == "NaN" => f64::NAN,
        Value::String(t) if t == "Inf" => f64::INFINITY,
        Value::String(t) if t == "-Inf" => f64::NEG_INFINITY,
        Value::Null => f64::NAN,
        other => other.as_f64().unwrap_or(f64::NAN),
    }
}
fn close(a: f64, b: f64) -> bool {
    (a.is_nan() && b.is_nan()) || a == b || (a - b).abs() <= 1e-9 * (1.0 + a.abs().max(b.abs()))
}
fn opt(a: Option<f64>, w: &Value) -> bool {
    match (a, w.is_null()) {
        (None, true) => true,
        (Some(x), false) => close(x, num(w)),
        _ => false,
    }
}
fn say(k: &str, v: &[(&str, F)]) -> String {
    format!("{k}|{}", v.iter().map(|(a, b)| format!("{a}={}", b.text())).collect::<Vec<_>>().join(";"))
}
fn mesh(m: &Value) -> TriMesh {
    TriMesh {
        positions: m["positions"].as_array().map_or(vec![], |a| a.iter().map(num).collect()),
        indices: m["indices"]
            .as_array()
            .map_or(vec![], |a| a.iter().filter_map(|x| x.as_u64().and_then(|v| usize::try_from(v).ok())).collect()),
        tri_face: None,
    }
}
fn p3(v: &Value) -> [f64; 3] {
    [num(&v[0]), num(&v[1]), num(&v[2])]
}
fn mark(m: &Value) -> HoleMark {
    let o = |k: &str| if m[k].is_null() { None } else { Some(num(&m[k])) };
    HoleMark { wall: o("wall"), entry: o("entry"), exit: o("exit"), edge: o("edge") }
}
fn same_mark(g: &HoleMark, w: &Value) -> bool {
    opt(g.wall, &w["wall"]) && opt(g.entry, &w["entry"]) && opt(g.exit, &w["exit"]) && opt(g.edge, &w["edge"])
}
fn same_report(g: &RivetReport, w: &Value) -> bool {
    let warns: Vec<&str> = w["warnings"].as_array().map_or(vec![], |a| a.iter().filter_map(Value::as_str).collect());
    g.size == w["size"].as_str().unwrap_or("")
        && g.grip.map(|x| x as f64) == w["grip"].as_f64()
        && g.picked == w["picked"].as_bool().unwrap_or(false)
        && opt(g.wall, &w["wall"])
        && g.note == w["note"].as_str().unwrap_or("?")
        && g.warnings.iter().map(String::as_str).collect::<Vec<_>>() == warns
        && match (g.range, w["range"].as_array()) {
            (None, None) => true,
            (Some(r), Some(a)) => close(r[0], num(&a[0])) && close(r[1], num(&a[1])),
            _ => false,
        }
}

#[test]
fn rivet_nut_matches_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let mut bad: Vec<String> = Vec::new();

    // the table
    for (row, w) in RIVET_NUTS.iter().zip(root["table"].as_object().expect("table")) {
        let w = w.1;
        let ok = row.name == RIVET_SIZES[RIVET_NUTS.iter().position(|r| r.name == row.name).unwrap_or(0)]
            && close(row.thread, num(&w["thread"]))
            && close(row.hole, num(&w["hole"]))
            && close(row.flange, num(&w["flange"]))
            && close(row.flange_h, num(&w["flangeH"]))
            && close(row.length, num(&w["length"]))
            && (0..2).all(|i| (0..2).all(|j| close(row.grips[i][j], num(&w["grips"][i][j]))));
        if !ok {
            bad.push(format!("table {}", row.name));
        }
    }
    let sizes: Vec<&str> = root["sizes"].as_array().expect("sizes").iter().filter_map(Value::as_str).collect();
    assert_eq!(sizes, RIVET_SIZES);
    assert!(close(num(&root["extra"][0]), LONG_EXTRA) && close(num(&root["extra"][1]), BLIND_SPARE));

    // measureHole
    let meshes = &root["meshes"];
    let (mut walls, mut edges) = (0, 0);
    for m in root["measures"].as_array().expect("measures") {
        let name = m["mesh"].as_str().unwrap_or("");
        let got = measure_hole(&mesh(&meshes[name]), p3(&m["o"]), p3(&m["din"]));
        let Some(w) = m["want"].get("v") else {
            bad.push(format!("measure {name}: the JS threw {}", m["want"]));
            continue;
        };
        walls += usize::from(got.wall.is_some());
        edges += usize::from(got.edge.is_some());
        if !same_mark(&got, w) {
            bad.push(format!("measure {name} {} {}: {got:?} want {w}", m["o"], m["din"]));
        }
    }
    assert!(walls > 100 && edges > 30, "{walls} walls, {edges} edges");

    // rivetReport
    let sets: Vec<Vec<HoleMark>> =
        root["marksSets"].as_array().expect("sets").iter().map(|s| s.as_array().map_or(vec![], |a| a.iter().map(mark).collect())).collect();
    let (mut built, mut refused) = (0, 0);
    for r in root["reports"].as_array().expect("reports") {
        let marks = &sets[usize::try_from(r["marks"].as_u64().unwrap_or(0)).unwrap_or(0)];
        let got = rivet_report(&r["f"], marks, num(&r["depth"]), &say);
        match (got, r["want"].get("v")) {
            (Some(g), Some(w)) => {
                built += 1;
                if !same_report(&g, w) {
                    bad.push(format!("report {} {} {}: {g:?} want {w}", r["f"], r["marks"], r["depth"]));
                }
            }
            (None, None) => refused += 1,
            (g, w) => bad.push(format!("report {}: {g:?} vs {w:?}", r["f"])),
        }
    }
    assert!(built > 500 && refused > 100, "{built} built, {refused} not in the table");

    // rivetProblem (the JS throws on a blind hole with no depth: skipped, the Rust reads the depth as NaN)
    let mut said = 0;
    for p in root["problems"].as_array().expect("problems") {
        let Some(w) = p["want"].get("v") else { continue };
        let got = rivet_problem(&p["f"]);
        match (got, w.as_array()) {
            (None, None) => {}
            (Some((k, fills)), Some(a)) => {
                said += 1;
                let wf = a[1].as_object().expect("fills");
                let same = a[0].as_str() == Some(k)
                    && fills.len() == wf.len()
                    && fills.iter().zip(wf).all(|((fk, fv), (wk, wv))| {
                        *fk == wk.as_str() && fv.text() == wv.as_str().map_or_else(|| wv.to_string(), str::to_string)
                    });
                if !same {
                    bad.push(format!("problem {}: {k} {fills:?} want {w}", p["f"]));
                }
            }
            (g, _) => bad.push(format!("problem {}: {g:?} want {w}", p["f"])),
        }
    }
    assert!(said > 80, "{said} refusals");

    // rivetCheck
    for c in root["checks"].as_array().expect("checks") {
        let centres: Vec<[f64; 3]> = c["centres"].as_array().map_or(vec![], |a| a.iter().map(p3).collect());
        let m = mesh(&meshes[c["mesh"].as_str().unwrap_or("")]);
        let got = rivet_check(&c["f"], Some(&m), &centres, p3(&c["din"]), 20.0, &say);
        match (got, c["want"].get("v")) {
            (Some(g), Some(w)) => {
                if !same_report(&g, w) {
                    bad.push(format!("check {} {}: {g:?} want {w}", c["mesh"], c["centres"]));
                }
            }
            (g, w) => bad.push(format!("check {}: {g:?} vs {w:?}", c["mesh"])),
        }
    }
    let none = rivet_check(&serde_json::json!({"screw": "M4", "through": true}), None, &[[0.0; 3]], [0.0, 0.0, 1.0], 5.0, &say);
    match (none, root["noMesh"].get("v")) {
        (Some(g), Some(w)) => assert!(same_report(&g, w), "{g:?} {w}"),
        (g, w) => panic!("{g:?} {w:?}"),
    }

    // the small helpers
    for b in root["bodies"].as_array().expect("bodies") {
        let size = b["size"].as_str().unwrap_or("undefined");
        let grip = if b["grip"].is_null() { None } else { Some(&b["grip"]) };
        match (rivet_body(size, grip), b["body"].get("v")) {
            (Some(g), Some(w)) => assert!(close(g, num(w)), "body {size}"),
            (None, None) => {}
            (g, w) => panic!("body {size}: {g:?} {w:?}"),
        }
        match (rivet_body_d(size), b["d"].get("v")) {
            (Some(g), Some(w)) => assert!(close(g, num(w)), "body_d {size}"),
            (None, None) => {}
            (g, w) => panic!("body_d {size}: {g:?} {w:?}"),
        }
        assert_eq!(rivet_nut(size).is_some(), !b["nut"].is_null(), "rivet_nut {size}");
    }
    for g in root["gripTexts"].as_array().expect("grips") {
        assert_eq!(grip_text(num(&g["v"])), g["want"].as_str().unwrap_or("?"), "{}", g["v"]);
    }
    for p in root["parts"].as_array().expect("parts") {
        assert_eq!(uses_rivet_nut(&p["p"]), p["want"].as_bool().unwrap_or(false), "{}", p["p"]);
    }
    assert!(bad.is_empty(), "{} mismatches, first: {:#?}", bad.len(), &bad[..bad.len().min(10)]);
}
