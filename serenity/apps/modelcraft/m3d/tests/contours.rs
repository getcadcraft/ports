//! JS-oracle tests for `cc_m3d::contours` (contours.js): `planLevels`, `countLevels`, `sliceLevels` (a box, a sphere, a
//! torus, an open strip, degenerate and empty triangle lists, under 20 option sets including every refusal), `joinOpen`,
//! `layFlat` and `trisOfMesh`. Expected values are the Node output of the 0.16.0 JavaScript
//! (`data/contours_oracle.json`; `node o_cont.mjs`). Non-finite numbers travel as the strings "NaN" / "Infinity".

use cc_m3d::anim_math::V3;
use cc_m3d::contours::*;
use cc_m3d::mesh_ws::Mesh;
use serde_json::Value;

const ORACLE: &str = include_str!("data/contours_oracle.json");
const TOL: f64 = 1e-9;

fn num(v: &Value) -> f64 {
    match v {
        Value::Number(n) => n.as_f64().unwrap(),
        Value::String(s) => match s.as_str() {
            "NaN" => f64::NAN,
            "Infinity" => f64::INFINITY,
            "-Infinity" => f64::NEG_INFINITY,
            _ => f64::NAN,
        },
        _ => f64::NAN,
    }
}
fn p3(v: &Value) -> V3 {
    [num(&v[0]), num(&v[1]), num(&v[2])]
}
fn tris(v: &Value) -> Vec<Tri> {
    v.as_array().unwrap().iter().map(|t| [p3(&t[0]), p3(&t[1]), p3(&t[2])]).collect()
}
fn close(a: f64, b: f64, what: &str) {
    assert!((a - b).abs() <= TOL * (1.0 + b.abs()), "{what}: {a} vs {b}");
}
fn pts_close(a: &[V3], b: &Value, what: &str) {
    let w = b.as_array().unwrap();
    assert_eq!(a.len(), w.len(), "{what}: points");
    for (i, (p, q)) in a.iter().zip(w).enumerate() {
        for k in 0..3 {
            close(p[k], num(&q[k]), &format!("{what}[{i}][{k}]"));
        }
    }
}
fn loops_close(a: &[Loop], b: &Value, what: &str) {
    let w = b.as_array().unwrap();
    assert_eq!(a.len(), w.len(), "{what}: loops");
    for (i, (l, e)) in a.iter().zip(w).enumerate() {
        assert_eq!(l.closed, e["closed"].as_bool().unwrap(), "{what}[{i}] closed");
        pts_close(&l.pts, &e["pts"], &format!("{what}[{i}]"));
    }
}
fn opts(o: &Value) -> LevelOpts {
    let mut l = LevelOpts::default();
    if let Some(a) = o["axis"].as_str() {
        l.axis = a.into();
    }
    if let Some(s) = o.get("spacing") {
        l.spacing = num(s);
    }
    if let Some(m) = o["max"].as_f64() {
        l.max = m;
    }
    if let Some(f) = o.get("first") {
        l.first = match f {
            Value::String(s) if s == "lowest" => None,
            other => Some(num(other)),
        };
    }
    if let Some(a) = o["levels"].as_array() {
        l.levels = Some(a.iter().map(num).collect());
    }
    l
}
fn err_matches(e: &ContourError, w: &Value, what: &str) {
    assert_eq!(e.code(), w["err"].as_str().unwrap(), "{what}");
    assert_eq!(e.message(), w["msg"].as_str().unwrap(), "{what}");
    if let ContourError::TooMany { count, max } = e {
        assert_eq!(*count, num(&w["count"]), "{what}: count");
        assert_eq!(*max, num(&w["max"]), "{what}: max");
    }
}

#[test]
fn slice_plan_and_count() {
    let o: Value = serde_json::from_str(ORACLE).unwrap();
    let sets: Vec<LevelOpts> = o["optSets"].as_array().unwrap().iter().map(opts).collect();
    for c in o["cases"].as_array().unwrap() {
        let name = c["name"].as_str().unwrap();
        let i = c["i"].as_u64().unwrap() as usize;
        let t = tris(&o["shapes"][name]);
        let what = format!("{name} #{i}");
        match (plan_levels(&t, &sets[i]), c["plan"].get("ok")) {
            (Ok(p), Some(w)) => {
                let wl: Vec<f64> = w["levels"].as_array().unwrap().iter().map(num).collect();
                assert_eq!(p.levels.len(), wl.len(), "{what}: levels");
                for (a, b) in p.levels.iter().zip(&wl) {
                    close(*a, *b, &format!("{what} level"));
                }
                close(p.lo, num(&w["lo"]), "lo");
                close(p.hi, num(&w["hi"]), "hi");
            }
            (Err(e), None) => err_matches(&e, &c["plan"], &format!("{what} plan")),
            (r, w) => panic!("{what}: plan {r:?} vs {w:?}"),
        }
        match (count_levels(0.0, 3.0, &sets[i]), c["count"].get("ok")) {
            (Ok(n), Some(w)) => close(n, num(w), &format!("{what} count")),
            (Err(e), None) => err_matches(&e, &c["count"], &format!("{what} count")),
            (r, w) => panic!("{what}: count {r:?} vs {w:?}"),
        }
        match (slice_levels(&t, &sets[i], &SliceOpts::default()), c["slice"].get("ok")) {
            (Ok(ls), Some(w)) => {
                let w = w.as_array().unwrap();
                assert_eq!(ls.len(), w.len(), "{what}: level count");
                for (l, e) in ls.iter().zip(w) {
                    close(l.level, num(&e["level"]), "level");
                    assert_eq!(l.n as f64, num(&e["n"]));
                    loops_close(&l.loops, &e["loops"], &format!("{what} level {}", l.n));
                }
            }
            (Err(e), None) => err_matches(&e, &c["slice"], &format!("{what} slice")),
            (r, w) => panic!("{what}: slice {:?} vs {w:?}", r.map(|x| x.len())),
        }
    }
}

fn loops_of(v: &Value) -> Vec<Loop> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|l| Loop { closed: l["closed"].as_bool().unwrap(), pts: l["pts"].as_array().unwrap().iter().map(p3).collect() })
        .collect()
}

#[test]
fn joining_open_chains() {
    let o: Value = serde_json::from_str(ORACLE).unwrap();
    let strip = tris(&o["shapes"]["strip"]);
    let lv = slice_levels(&strip, &LevelOpts { spacing: 0.3, ..Default::default() }, &SliceOpts::default()).unwrap();
    for e in o["join"].as_array().unwrap() {
        let tol = num(&e[0]);
        for (l, w) in lv.iter().zip(e[1].as_array().unwrap()) {
            let (loops, open) = join_open(&l.loops, tol);
            assert_eq!(open as f64, num(&w["open"]));
            loops_close(&loops, &w["loops"], &format!("strip join tol {tol}"));
        }
    }
    let chains = loops_of(&o["chains"]);
    for e in o["joinChains"].as_array().unwrap() {
        let tol = num(&e[0]);
        let (loops, open) = join_open(&chains, tol);
        assert_eq!(open as f64, num(&e[1]["open"]), "open at {tol}");
        loops_close(&loops, &e[1]["loops"], &format!("chains tol {tol}"));
    }
    let (l, n) = join_open(&[], 1.0);
    assert!(l.is_empty() && n == 0 && o["joinNone"]["open"] == 0);
}

#[test]
fn laying_flat_and_mesh_triangles() {
    let o: Value = serde_json::from_str(ORACLE).unwrap();
    let mut by_name = std::collections::HashMap::new();
    let shape = |n: &str| tris(&o["shapes"][n]);
    let mk = |n: &str, axis: &str, sp: f64| {
        slice_levels(&shape(n), &LevelOpts { axis: axis.into(), spacing: sp, ..Default::default() }, &SliceOpts::default()).unwrap()
    };
    by_name.insert("box", mk("box", "z", 0.5));
    by_name.insert("sphere", mk("sphere", "z", 0.4));
    by_name.insert("torus", mk("torus", "z", 0.3));
    by_name.insert("torusx", mk("torus", "x", 0.7));
    by_name.insert("boxy", mk("box", "y", 0.5));
    for e in o["lay"].as_array().unwrap() {
        let name = e["name"].as_str().unwrap();
        let axis = e["o"]["axis"].as_str().unwrap_or("z");
        let got = lay_flat(&by_name[name], num(&e["gap"]), axis, e["o"]["textHeight"].as_f64());
        let w = e["r"].as_array().unwrap();
        assert_eq!(got.len(), w.len(), "{name}");
        for (g, x) in got.iter().zip(w) {
            close(g.level, num(&x["level"]), "level");
            assert_eq!(g.n as f64, num(&x["n"]));
            loops_close(&g.loops, &x["loops"], name);
            pts_close(&[g.label.at], &serde_json::json!([x["label"]["at"]]), "label at");
            assert_eq!(g.label.text, x["label"]["text"].as_str().unwrap());
            close(g.label.height, num(&x["label"]["height"]), "label height");
            pts_close(&[g.min, g.max], &serde_json::json!([x["box"]["min"], x["box"]["max"]]), "box");
        }
    }
    assert!(lay_flat(&[], 1.0, "z", None).is_empty());
    assert!(lay_flat(&[Level { level: 1.0, n: 1, loops: vec![] }], 1.0, "z", None).is_empty());
    // an unknown axis is not refused: the x–z plane
    let q = lay_flat(&by_name["box"], 1.0, "q", None);
    assert_eq!(q.len(), o["layAxisX"].as_array().unwrap().len());
    for (g, x) in q.iter().zip(o["layAxisX"].as_array().unwrap()) {
        loops_close(&g.loops, &x["loops"], "unknown axis");
    }
    // the triangles of a mesh, with and without a matrix
    let pts: Vec<[f64; 3]> = o["meshIn"]["pts"].as_array().unwrap().iter().map(p3).collect();
    let faces: Vec<Vec<i32>> = o["meshIn"]["faces"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f.as_array().unwrap().iter().map(|x| x.as_i64().unwrap() as i32).collect())
        .collect();
    let m = Mesh::from_lists(&pts, &faces).unwrap();
    let mm = [0.0, 1.0, 0.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 2.0, 0.0, 5.0, 6.0, 7.0, 1.0];
    for (got, w) in
        [tris_of_mesh(&m, None), tris_of_mesh(&m, Some(&mm)), tris_of_mesh(&m, None)].iter().zip(o["trisOfMesh"].as_array().unwrap())
    {
        let want = tris(w);
        assert_eq!(got.len(), want.len());
        for (a, b) in got.iter().zip(&want) {
            for i in 0..3 {
                for k in 0..3 {
                    close(a[i][k], b[i][k], "tri");
                }
            }
        }
    }
}
