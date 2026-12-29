//! curve-return.js (0.17.0) against the module run under Node.
//! Oracle: `node scratch/cr_oracle.mjs > tests/data/curve_return_oracle.json` (legOf, parallelMeet, crossings, cleanCurveReturn and
//! buildCurveReturn on straight and curved lines, one to three arcs, with and without elevations, refusals and hostile records).
mod oracle_util;
use cc_civil::alignment::{Alignment, Pi, build_alignment};
use cc_civil::curve_return::*;
use oracle_util::assert_same;
use serde_json::{Value, json};
use std::collections::BTreeMap;

type Zf = Box<dyn Fn(f64) -> Option<f64>>;
struct Line {
    al: Alignment,
    z: Zf,
}

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/curve_return_oracle.json")).unwrap_or(Value::Null)
}
fn lines(o: &Value) -> BTreeMap<String, Line> {
    let mut out = BTreeMap::new();
    for (name, d) in o["lines"].as_object().cloned().unwrap_or_default() {
        let pis: Vec<Pi> = d["pis"]
            .as_array()
            .cloned()
            .unwrap_or_default()
            .iter()
            .map(|p| Pi {
                x: p["x"].as_f64().unwrap_or(0.0),
                y: p["y"].as_f64().unwrap_or(0.0),
                r: p["r"].as_f64().unwrap_or(0.0),
                ..Pi::default()
            })
            .collect();
        let start = d["start"].as_f64().unwrap_or(0.0);
        let (z0, g) = (d["z0"].as_f64(), d["g"].as_f64().unwrap_or(0.0));
        let z: Zf = Box::new(move |s| z0.map(|z| z + g * (s - start)));
        out.insert(name, Line { al: build_alignment(&pis, start), z });
    }
    out
}
fn leg<'a>(l: &'a Line, name: &str) -> Leg<'a> {
    leg_of(&l.al, &*l.z, l.al.start, l.al.end, name)
}
fn at_json(a: cc_civil::alignment::At) -> Value {
    json!({ "x": a.x, "y": a.y, "dir": a.dir })
}

#[test]
fn legs_meets_and_crossings_match_the_javascript() {
    let o = oracle();
    let ls = lines(&o);
    for row in o["leg"].as_array().cloned().unwrap_or_default() {
        let n = row["n"].as_str().unwrap_or("");
        let l = leg(&ls[n], n);
        for r in row["rows"].as_array().cloned().unwrap_or_default() {
            let s = r[0].as_f64().unwrap_or(f64::NAN);
            assert_same(&r[1], &at_json(l.at(s)), &format!("{n} at {s}"));
            assert_same(&r[2], &json!(l.z(s)), &format!("{n} z {s}"));
            assert_same(&r[3], &json!(l.grade(s)), &format!("{n} grade {s}"));
        }
    }
    for (i, p) in o["pmIn"].as_array().cloned().unwrap_or_default().iter().enumerate() {
        let (a, b) = (p[0].as_str().unwrap_or(""), p[2].as_str().unwrap_or(""));
        let got = parallel_meet(
            &leg(&ls[a], a),
            p[1].as_f64().unwrap_or(0.0),
            &leg(&ls[b], b),
            p[3].as_f64().unwrap_or(0.0),
            p[4].as_f64().unwrap_or(0.0),
            p[5].as_f64().unwrap_or(0.0),
        );
        assert_same(
            &o["pm"][i],
            &got.map_or(Value::Null, |m| json!({ "s": m.s, "t": m.t, "x": m.x, "y": m.y })),
            &format!("parallelMeet {i}"),
        );
    }
    for (i, c) in o["cxIn"].as_array().cloned().unwrap_or_default().iter().enumerate() {
        let (a, b) = (c[0].as_str().unwrap_or(""), c[1].as_str().unwrap_or(""));
        let got: Vec<Value> = crossings(&leg(&ls[a], a), &leg(&ls[b], b), c[2].as_f64().unwrap_or(0.0))
            .iter()
            .map(|m| json!({ "s": m.s, "t": m.t, "x": m.x, "y": m.y }))
            .collect();
        assert_same(&o["cx"][i], &Value::Array(got), &format!("crossings {i}"));
    }
}

#[test]
fn curve_returns_build_and_clean_like_the_javascript() {
    let o = oracle();
    let ls = lines(&o);
    for (i, b) in o["built"].as_array().cloned().unwrap_or_default().iter().enumerate() {
        let names: Vec<Option<String>> =
            b["names"].as_array().cloned().unwrap_or_default().iter().map(|n| n.as_str().map(str::to_string)).collect();
        let leg_of_name = |k: usize| names.get(k).and_then(|n| n.as_deref()).map(|n| leg(&ls[n], n));
        let (la, lb) = (leg_of_name(0), leg_of_name(1));
        let r = build_curve_return(&b["rec"], la.as_ref(), lb.as_ref());
        let mut got = r.to_value();
        if let Some(al) = &r.al {
            got["al_len"] = json!(al.length);
            got["nEl"] = json!(al.elements.len());
        }
        // the alignment builder's and the curve return's own errors are catalog keys under Node and the localized sentence here (t reads the 0.17.0 overlay)
        let mut want = b["out"].clone();
        if want["errors"][0].as_str().is_some_and(|e| e.starts_with("al.err.") || e.starts_with("cret.")) {
            assert!(got["errors"][0].as_str().is_some_and(|e| !e.is_empty()));
            want["errors"][0] = json!("<al>");
            got["errors"][0] = json!("<al>");
        }
        if want["notes"][0].as_str().is_some_and(|e| e.starts_with("cret.")) {
            assert!(got["notes"][0].as_str().is_some_and(|e| !e.is_empty()));
            want["notes"][0] = json!("<note>");
            got["notes"][0] = json!("<note>");
        }
        assert_same(&want, &got, &format!("build {i}"));
        if let Some(al) = &r.al {
            let samples: Vec<Value> = [0.0, 0.1, 0.5, 0.9, 1.0]
                .iter()
                .map(|u| {
                    let s = r.start + (r.end - r.start) * u;
                    json!([s, r.z(s), al.point_at(s).map(at_json)])
                })
                .collect();
            assert_same(&b["samples"], &Value::Array(samples), &format!("samples {i}"));
            assert_same(&b["zbeyond"], &json!([r.z(-1e9), r.z(1e9)]), &format!("z beyond {i}"));
        }
    }
    for (i, c) in o["cleanIn"].as_array().cloned().unwrap_or_default().iter().enumerate() {
        let mut cleaned = clean_curve_return(c).unwrap_or(Value::Null);
        if o["clean"][i]["name"] == json!("cret.name.default") && cleaned["name"].as_str().is_some_and(|n| !n.is_empty()) {
            cleaned["name"] = json!("cret.name.default"); // the default name is a catalog key under Node
        }
        assert_same(&o["clean"][i], &cleaned, &format!("clean {i}"));
    }
}
