//! pattern-skip.js, pattern-moved.js, pattern-bounds.js and pattern-values.js (0.17.0) against the JS:
//! `node tests/oracle_js/pattern_family.mjs <partcraft-0.17.0>/app > tests/data/pattern_family_oracle.json`.
//! Skip lists (clean, parse, format, set, copy numbers of face names), moved copies (clean, read, every frame, `movedAt`), the bounds and size
//! steps (read, distances, inside list, size factors and the whole `patternPlan` on real sketches) and the per-copy values of a point pattern.
//! A message is its catalog key in the JS (i18n is not started there); words of the Rust catalog are compared by key only where the JS
//! gave a key, and by count where the words come from `valueProblem`.

mod p1common;

use cc_part::jv;
use cc_part::omap::OMap;
use cc_part::pattern_bounds as pb;
use cc_part::pattern_extent::Bx;
use cc_part::pattern_moved as pm;
use cc_part::pattern_skip as ps;
use cc_part::pattern_values as pv;
use p1common::{report, same};
use serde_json::{Value, json};
use std::cell::Cell;
use std::collections::{BTreeSet, HashMap, HashSet};

const DATA: &str = include_str!("data/pattern_family_oracle.json");

fn f(v: &Value) -> f64 {
    match v {
        Value::String(t) if t == "NaN" => f64::NAN,
        Value::String(t) if t == "Inf" => f64::INFINITY,
        Value::String(t) if t == "-Inf" => f64::NEG_INFINITY,
        o => o.as_f64().unwrap_or(f64::NAN),
    }
}
fn v3(v: &Value) -> [f64; 3] {
    let a = jv::arr(Some(v));
    [f(&a[0]), f(&a[1]), f(&a[2])]
}
fn opt3(v: &Value) -> Option<[f64; 3]> {
    if v.is_null() { None } else { Some(v3(v)) }
}
fn m4(v: &Value) -> [f64; 16] {
    let mut o = [0.0; 16];
    for (i, x) in jv::arr(Some(v)).iter().enumerate().take(16) {
        o[i] = f(x);
    }
    o
}
fn ints<I: IntoIterator<Item = i64>>(it: I) -> Value {
    Value::Array(it.into_iter().map(|x| jv::num(x as f64)).collect())
}
fn frame_json(fr: &pm::Frame3) -> Value {
    json!({"along": jv::nums(&fr.along), "across": jv::nums(&fr.across), "up": jv::nums(&fr.up)})
}
/// The JS result of a call that may throw: `{ r }` or `{ threw }`.
fn want<'a>(c: &'a Value) -> (&'a Value, Option<&'a str>) {
    (c.get("r").unwrap_or(&Value::Null), c.get("threw").and_then(Value::as_str))
}
fn undef(v: &Value) -> Option<&Value> {
    if v == "__undefined__" { None } else { Some(v) }
}

#[test]
fn pattern_skip_matches_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let sk = &root["skip"];
    let mut bad = Vec::new();
    for (i, c) in jv::arr(sk.get("features")).iter().enumerate() {
        let ft = &c["f"];
        let out1: BTreeSet<i64> = [2, 3, 40].into();
        let out2: BTreeSet<i64> = [1, 2].into();
        let got = json!({"f": ft, "second": ps::second(ft), "total": jv::num(ps::copy_total(ft)), "hasSkip": ps::has_skip(ft), "clean": ints(ps::clean_skip(ft.get("skip"))),
            "active": ints(ps::active_skips(ft, None)), "activeOut": ints(ps::active_skips(ft, Some(&out1))), "made": jv::num(ps::copies_made(ft, None)), "madeOut": jv::num(ps::copies_made(ft, Some(&out2)))});
        same(c, &got, &format!("features[{i}] {ft}"), &mut bad);
    }
    for (i, c) in jv::arr(sk.get("parts")).iter().enumerate() {
        let p = &c["part"];
        let got = json!({"part": p, "pattern2": ps::uses_pattern2(p), "skip": ps::uses_pattern_skip(p), "path": ps::uses_path_skip(p)});
        same(c, &got, &format!("parts[{i}]"), &mut bad);
    }
    for c in jv::arr(sk.get("parse")) {
        let text = match &c["t"] {
            Value::String(t) if t == "__undefined__" => String::new(),
            Value::String(t) => t.clone(),
            Value::Null => String::new(),
            other => jv::stringify(other),
        };
        let got = match ps::parse_skip(&text) {
            Ok(l) => json!({"list": ints(l)}),
            Err(e) => json!({"error": e.key}),
        };
        same(&c["r"], &got, &format!("parse {}", c["t"]), &mut bad);
    }
    for c in jv::arr(sk.get("format")) {
        same(&c["r"], &json!(ps::format_skip(Some(&c["l"]))), &format!("format {}", c["l"]), &mut bad);
    }
    // the same sequence the JS ran
    let mut ft = json!({"type": "lpattern", "count": 9});
    let seq = [
        (1.0, true),
        (3.0, true),
        (2.0, true),
        (3.0, false),
        (1.0, false),
        (2.0, false),
        (2.0, false),
        (7.0, true),
        (0.0, true),
        (2.5, true),
        (1001.0, true),
        (5.0, false),
    ];
    let steps = jv::arr(sk.get("set"));
    for (i, (n, on)) in seq.iter().enumerate() {
        ps::set_skipped(&mut ft, *n, *on);
        same(&steps[i]["f"], &ft, &format!("set step {i}"), &mut bad);
    }
    let mut g = json!({"type": "lpattern", "skip": ["4", "z", 2]});
    ps::set_skipped(&mut g, 9.0, true);
    same(&steps[seq.len()]["g"], &g, "set g", &mut bad);
    let mut h = json!({"type": "cpattern", "skip": [1]});
    ps::set_skipped(&mut h, 1.0, false);
    same(&steps[seq.len() + 1]["h"], &h, "set h", &mut bad);
    let mut k2 = json!({});
    ps::set_skipped(&mut k2, 2.5, true);
    same(&steps[seq.len() + 2]["k2"], &k2, "set k2", &mut bad);
    for c in jv::arr(sk.get("names")) {
        let s = |v: &Value| match v {
            Value::String(t) => Some(t.clone()),
            Value::Number(n) => {
                Some(jv::num(n.as_f64().unwrap_or(0.0)).to_string()).map(|_| cc_part::js::num_str(n.as_f64().unwrap_or(0.0)))
            }
            _ => None,
        };
        let falsy = |v: &Value| v.is_null() || v == "" || v.as_f64() == Some(0.0);
        let got = if falsy(&c["n"]) || falsy(&c["id"]) {
            0.0
        } else {
            ps::copy_of_name(&s(&c["n"]).unwrap_or_default(), &s(&c["id"]).unwrap_or_default())
        };
        same(&c["r"]["r"], &jv::num(got), &format!("copyOfName {} {}", c["n"], c["id"]), &mut bad);
    }
    report("pattern_skip", &bad);
}

#[test]
fn pattern_moved_matches_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let mv = &root["moved"];
    let mut bad = Vec::new();
    for (i, c) in jv::arr(mv.get("has")).iter().enumerate() {
        let ft = &c["f"];
        same(&c["has"]["r"], &json!(pm::has_moved(ft)), &format!("has[{i}]"), &mut bad);
        same(&c["part"]["r"], &json!(pm::uses_pattern_moved(&json!({"features": [ft]}))), &format!("part[{i}]"), &mut bad);
    }
    for c in jv::arr(mv.get("goodOffset")) {
        same(&c["r"], &json!(pm::good_offset(&c["v"])), &format!("goodOffset {}", c["v"]), &mut bad);
    }
    for c in jv::arr(mv.get("goodNumber")) {
        let n = c["n"].as_f64().unwrap_or(f64::NAN);
        same(&c["r"], &json!(pm::good_number(n)), &format!("goodNumber {}", c["n"]), &mut bad);
    }
    for c in jv::arr(mv.get("clean")) {
        let got = pm::clean_moved(undef(&c["raw"])).unwrap_or(Value::Null);
        same(&c["r"]["r"], &got, &format!("clean {}", c["raw"]), &mut bad);
    }
    for c in jv::arr(mv.get("read")) {
        let mut g = json!({"name": "Pat 1", "type": c["f"]["type"]});
        let res = pm::read_moved(&c["f"], &mut g);
        let w = c.get("threw").and_then(Value::as_str);
        match (&res, w) {
            (Err(e), Some(k)) => assert_eq!(e.key, k),
            (Ok(()), None) => {}
            _ => bad.push(format!("read {}: Rust {res:?} against JS {w:?}", c["f"])),
        }
        same(&c["g"], &g, &format!("read g {}", c["f"]), &mut bad);
    }
    for c in jv::arr(mv.get("straight")) {
        let got = frame_json(&pm::straight_frame(v3(&c["d"]), opt3(&c["d2"])));
        same(&c["r"]["r"], &got, &format!("straight {} {}", c["d"], c["d2"]), &mut bad);
    }
    for c in jv::arr(mv.get("linear")) {
        let fr = pm::linear_frames(f(&c["spacing"]), v3(&c["dir"]), opt3(&c["d2"]));
        same(&c["r"]["r"], &frame_json(&fr(3.0)), &format!("linear {} {} {}", c["spacing"], c["dir"], c["d2"]), &mut bad);
    }
    let rot = |o: [f64; 3], d: [f64; 3], a: f64| -> [f64; 16] {
        let n = cc_part::js::hypot3(d[0], d[1], d[2]);
        let (x, y, z) = (d[0] / n, d[1] / n, d[2] / n);
        let (c, s) = (a.cos(), a.sin());
        let t = 1.0 - c;
        let mut r = [
            t * x * x + c,
            t * x * y + s * z,
            t * x * z - s * y,
            0.0,
            t * x * y - s * z,
            t * y * y + c,
            t * y * z + s * x,
            0.0,
            t * x * z + s * y,
            t * y * z - s * x,
            t * z * z + c,
            0.0,
            0.0,
            0.0,
            0.0,
            1.0,
        ];
        r[12] = o[0] - (r[0] * o[0] + r[4] * o[1] + r[8] * o[2]);
        r[13] = o[1] - (r[1] * o[0] + r[5] * o[1] + r[9] * o[2]);
        r[14] = o[2] - (r[2] * o[0] + r[6] * o[1] + r[10] * o[2]);
        r
    };
    for c in jv::arr(mv.get("circle")) {
        let (o, d) = (v3(&c["o"]), v3(&c["d"]));
        let (bmin, bmax) = (v3(&c["box"]["min"]), v3(&c["box"]["max"]));
        let calls = Cell::new(0);
        let at = |k: f64| rot(o, d, k * std::f64::consts::PI / 6.0);
        let boxes = || {
            calls.set(calls.get() + 1);
            vec![Bx { min: bmin, max: bmax }, Bx { min: bmin.map(|x| x + 0.5), max: bmax.map(|x| x + 1.0) }]
        };
        let mut fr = pm::circle_frames(o, d, &at, &boxes, c["rev"].as_bool().unwrap_or(false));
        for (j, k) in [0.0, 1.0, 2.0, 5.0, 11.0].iter().enumerate() {
            same(&c["frames"][j]["r"], &frame_json(&fr(*k)), &format!("circle {} {} k={k}", c["o"], c["d"]), &mut bad);
        }
        assert_eq!(f64::from(calls.get()), f(&c["calls"]), "boxes() is called once");
    }
    for c in jv::arr(mv.get("sketch")) {
        let fr = pm::sketch_frames(v3(&c["frame"]["x"]), v3(&c["frame"]["y"]), v3(&c["frame"]["n"]));
        same(&c["r"]["r"], &frame_json(&fr(1.0)), "sketchFrames", &mut bad);
    }
    for c in jv::arr(mv.get("at")) {
        let ft = &c["f"];
        let at0 = |k: f64| -> [f64; 16] { [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, k, 2.0 * k, 3.0, 1.0] };
        let frame = pm::straight_frame([1.0, 1.0, 0.0], Some([0.0, 0.0, 1.0]));
        let fa = |_k: f64| frame;
        let at = pm::moved_at(ft, &at0, &fa);
        same(&c["same"], &json!(!pm::has_moved(ft)), "movedAt returns the same function", &mut bad);
        for (j, k) in [0.0, 1.0, 2.0, 3.0, 4.0].iter().enumerate() {
            same(&c["rows"][j]["r"], &jv::nums(&at(*k)), &format!("movedAt {ft} k={k}"), &mut bad);
        }
    }
    let _ = m4(&Value::Null);
    report("pattern_moved", &bad);
}

fn loops_of(v: &Value) -> Vec<Vec<[f64; 2]>> {
    jv::arr(Some(v))
        .iter()
        .map(|l| {
            jv::arr(Some(l))
                .iter()
                .map(|p| [f(&p.as_array().map_or(Value::Null, |a| a[0].clone())), f(&p.as_array().map_or(Value::Null, |a| a[1].clone()))])
                .collect()
        })
        .collect()
}
fn p2(v: &Value) -> [f64; 2] {
    let a = jv::arr(Some(v));
    [f(&a[0]), f(&a[1])]
}

#[test]
fn pattern_bounds_matches_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let b = &root["bounds"];
    let mut bad = Vec::new();
    for (i, c) in jv::arr(b.get("feats")).iter().enumerate() {
        let ft = &c["f"];
        same(&c["steps"]["r"], &jv::nums(&pb::size_steps_of(ft)), &format!("steps[{i}]"), &mut bad);
        same(&c["has"], &json!(pb::has_size_step(ft)), &format!("has[{i}]"), &mut bad);
        let part = json!({"features": [ft]});
        same(&c["part"], &json!(pb::uses_pattern_bounds(&part)), &format!("part[{i}] {ft}"), &mut bad);
        same(&c["angle"], &json!(pb::uses_angle_or_body_step(&part)), &format!("angle[{i}]"), &mut bad);
    }
    let ids: HashSet<String> = ["s1", "s2"].iter().map(|s| (*s).to_string()).collect();
    for c in jv::arr(b.get("read")) {
        let mut g = json!({"name": "LP", "type": c["f"]["type"], "count2": c["f"]["count2"]});
        let res = pb::read_pattern_bounds(&c["f"], &mut g, &ids);
        let w = c.get("threw").and_then(Value::as_str);
        match (&res, w) {
            (Err(e), Some(k)) => assert_eq!(e.key, k),
            (Ok(()), None) => {}
            _ => bad.push(format!("read {}: Rust {res:?} against JS {w:?}", c["f"])),
        }
        same(&c["g"], &g, &format!("read g {}", c["f"]), &mut bad);
    }
    for c in jv::arr(b.get("dist")) {
        same(
            &c["d"],
            &jv::num(pb::edge_distance(&loops_of(&c["loops"]), p2(&c["p"]))),
            &format!("dist {} {}", c["loops"], c["p"]),
            &mut bad,
        );
    }
    for c in jv::arr(b.get("inside")) {
        let places: Vec<[f64; 2]> = jv::arr(c.get("places")).iter().map(p2).collect();
        same(
            &c["r"],
            &ints(pb::inside_list(&places, &loops_of(&c["loops"]), f(&c["margin"]))),
            &format!("inside {}", c["margin"]),
            &mut bad,
        );
    }
    for c in jv::arr(b.get("mid")) {
        let boxes: Vec<Bx> = jv::arr(c.get("b")).iter().map(|x| Bx { min: v3(&x["min"]), max: v3(&x["max"]) }).collect();
        same(&c["r"], &jv::nums(&pb::seed_middle(&boxes)), "mid", &mut bad);
    }
    for c in jv::arr(b.get("plane")) {
        let fr = &c["frame"];
        same(&c["r"], &jv::nums(&pb::on_plane(v3(&fr["o"]), v3(&fr["x"]), v3(&fr["y"]), v3(&c["p"]))), "onPlane", &mut bad);
    }
    for c in jv::arr(b.get("scale")) {
        same(&c["r"], &jv::nums(&pb::scale_about(v3(&c["c"]), f(&c["s"]))), "scaleAbout", &mut bad);
    }
    let ring_of = |v: &Value| -> Option<Vec<f64>> { v.as_array().map(|a| a.iter().map(f).collect()) };
    for c in jv::arr(b.get("factor")) {
        let ring = ring_of(&c["ring"]);
        for (j, k) in [0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 7.0, 11.0].iter().enumerate() {
            same(
                &c["r"][j]["r"],
                &jv::num(pb::size_factor(&c["f"], *k, ring.as_deref())),
                &format!("factor {} {} k={k}", c["f"], c["ring"]),
                &mut bad,
            );
        }
    }
    for c in jv::arr(b.get("range")) {
        let ring = ring_of(&c["ring"]);
        let (mn, mx) = pb::size_range(&c["f"], 12.0, ring.as_deref());
        let got = json!({"min": {"k": jv::num(mn.k), "s": jv::num(mn.s)}, "max": {"k": jv::num(mx.k), "s": jv::num(mx.s)}});
        same(&c["r"]["r"], &got, &format!("range {} {}", c["f"], c["ring"]), &mut bad);
    }
    let sketches = b["sketches"].as_object().expect("sketches");
    for c in jv::arr(b.get("outline")) {
        let name = c["name"].as_str().unwrap_or("");
        let w = c["r"].get("r").filter(|w| w.get("error").is_none());
        match (pb::outline_of(&sketches[name]), w) {
            (Ok(loops), Some(w)) => {
                let got = json!({"loops": loops.iter().map(|l| Value::Array(l.iter().map(|p| jv::nums(p)).collect())).collect::<Vec<_>>()});
                same(w, &got, &format!("outline {name}"), &mut bad);
            }
            (Err(_), None) => {}
            (a, w) => bad.push(format!("outline {name}: Rust {:?} against JS {w:?}", a.map(|_| "loops"))),
        }
    }
    let frame1 = pb::SketchFrame { o: [0.0, 0.0, 0.0], x: [1.0, 0.0, 0.0], y: [0.0, 1.0, 0.0] };
    let frame2 = pb::SketchFrame { o: [0.0, 0.0, 5.0], x: [0.0, 0.0, 1.0], y: [1.0, 0.0, 0.0] };
    let frames: HashMap<String, pb::SketchFrame> = [("sk1".to_string(), frame1), ("sk2".to_string(), frame2)].into();
    let (mut planned, mut refused) = (0, 0);
    for c in jv::arr(b.get("plan")) {
        let name = c["name"].as_str().unwrap_or("");
        let which = c["part"].as_str().unwrap_or("square");
        let part = json!({"features": [
            {"id": "sk1", "type": "sketch", "name": "Outline", "sketch": sketches[which]}, {"id": "ex1", "type": "extrude", "sketch": "sk1"}, {"id": "lp1", "type": "lpattern"},
            {"id": "sk2", "type": "sketch", "name": "Late", "sketch": sketches["square"]}, {"id": "pt1", "type": "point"}]});
        let ex = &c["extra"];
        let step = ex.get("step").map_or(8.0, f);
        let dy = ex.get("dy").map_or(0.0, f);
        let total = ex.get("total").map_or(6.0, f);
        let at = move |k: f64| -> [f64; 16] { [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, k * step, k * dy, 0.0, 1.0] };
        let boxes = || vec![Bx { min: [1.0, 1.0, 0.0], max: [3.0, 3.0, 2.0] }];
        let ring: Option<Vec<f64>> = ring_of(&ex["ring"]);
        let h = pb::Hold { part: &part, frames: &frames, total, at: &at, boxes: &boxes, ring: ring.as_deref() };
        let res = pb::pattern_plan(&c["f"], &h);
        let w = &c["r"]["r"];
        match (res, w.get("error")) {
            (Err(e), Some(k)) => {
                refused += 1;
                assert_eq!(Some(e.key), k.as_str(), "{name}");
            }
            (Ok(p), None) => {
                planned += 1;
                let last = total - 1.0;
                let ks = [0.0, 1.0, 2.0, last];
                let got = json!({"outside": p.outside.as_ref().map(|o| ints(o.iter().copied())), "hasOutside": p.outside.is_some(), "info": p.info,
                    "warning": p.warning.as_ref().map(|s| s.key), "mats": ks.iter().map(|k| jv::nums(&(p.at)(*k))).collect::<Vec<_>>(), "scales": ks.iter().map(|k| jv::num((p.scale_of)(*k))).collect::<Vec<_>>()});
                let mut want = w.clone();
                for k in ["same", "atSame"] {
                    jv::del(&mut want, k);
                }
                same(&want, &got, name, &mut bad);
            }
            (a, w) => bad.push(format!("{name}: Rust {:?} against JS {w:?}", a.map(|_| "plan").map_err(|e| e.key))),
        }
    }
    assert!(planned >= 12 && refused >= 8, "{planned} planned {refused} refused");
    report("pattern_bounds", &bad);
}

#[test]
fn pattern_values_matches_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let v = &root["values"];
    let mut bad = Vec::new();
    for c in jv::arr(v.get("uses")) {
        same(&c["r"], &json!(pv::uses_pattern_values(&c["part"])), &format!("uses {}", c["part"]), &mut bad);
    }
    for c in jv::arr(v.get("clean")) {
        same(&c["r"]["r"], &pv::clean_values(Some(&c["raw"])).unwrap_or(Value::Null), &format!("clean {}", c["raw"]), &mut bad);
    }
    for c in jv::arr(v.get("fields")) {
        let seed = undef(&c["seed"]).filter(|s| !s.is_null());
        same(&c["r"], &jv::strs(&pv::fields_of_seed(seed)), &format!("fields {}", c["seed"]), &mut bad);
    }
    let part = &v["part"];
    for c in jv::arr(v.get("columns")) {
        let id = c["id"].as_str().unwrap_or("");
        let pat = jv::arr(part.get("features")).iter().find(|x| x["id"] == id).expect("pattern");
        let got: Vec<Value> = pv::value_columns(part, pat)
            .iter()
            .map(|x| json!({"key": x.key, "field": x.field, "kind": x.kind, "base": jv::num(x.base), "seed": x.seed["id"]}))
            .collect();
        let want: Vec<Value> = jv::arr(c["r"].get("r")).iter().cloned().chain(jv::arr(Some(&c["r"])).iter().cloned()).collect();
        let want: Vec<Value> = want
            .iter()
            .map(|w| json!({"key": w["key"], "field": w["field"], "kind": w["kind"], "base": w["base"], "seed": w["seed"]}))
            .collect();
        same(&json!(want), &json!(got), &format!("columns {id}"), &mut bad);
    }
    for c in jv::arr(v.get("vars")) {
        let got: Vec<Value> = pv::variable_values(&c["part"]).iter().map(|(k, x)| json!([k, jv::num(*x)])).collect();
        same(&c["r"], &json!(got), &format!("vars {}", c["part"]), &mut bad);
    }
    let vars = pv::variable_values(part);
    for c in jv::arr(v.get("plans")) {
        let p = pv::copy_plan(part, &c["f"], f(&c["n"]), &vars);
        let clones: Vec<Value> = p.clones.iter().map(|(k, x)| json!([k, x])).collect();
        same(&c["clones"], &json!(clones), &format!("plan clones n={}", c["n"]), &mut bad);
        assert_eq!(p.errors.len() as f64, f(&c["nerrors"]), "plan errors n={} {:?}", c["n"], p.errors);
        same(&c["unused"], &jv::strs(&p.unused), &format!("plan unused n={}", c["n"]), &mut bad);
    }
    for c in jv::arr(v.get("key")) {
        let p = if c.get("part2").is_some() { json!({"features": []}) } else { part.clone() };
        same(&c["r"]["r"], &json!(pv::values_key(&p, &c["f"])), &format!("key {}", c["f"]), &mut bad);
    }
    for c in jv::arr(v.get("rename")) {
        let mut feats: Vec<Value> = vec![
            json!({"id": "a", "type": "pointpattern", "values": {"1": {"h1.d": "w + w2", "h1.depth": "k*w"}, "2": {"h1.d": "3"}}}),
            json!({"id": "q", "type": "qrcode", "text": "size {w} and {w} {k}"}),
            json!({"id": "b", "type": "braille", "text": "{w}{w}"}),
            json!({"id": "c", "type": "pointpattern"}),
            json!({"id": "e", "type": "lpattern", "values": {"1": {"x": "w"}}}),
        ];
        pv::rename_in_values(&mut feats, c["from"].as_str().unwrap_or(""), c["to"].as_str().unwrap_or(""));
        same(&c["features"], &json!(feats), &format!("rename {} {}", c["from"], c["to"]), &mut bad);
    }
    for c in jv::arr(v.get("names")) {
        same(&c["r"]["r"], &jv::strs(&pv::names_in_values(&c["f"])), &format!("names {}", c["f"]), &mut bad);
    }
    for c in jv::arr(v.get("block")) {
        let text = match &c["t"] {
            Value::String(t) if t == "__undefined__" => String::new(),
            Value::String(t) => t.clone(),
            Value::Null => String::new(),
            other => jv::stringify(other),
        };
        let names: Vec<String> = jv::arr(c.get("names")).iter().map(|x| x.as_str().unwrap_or("").to_string()).collect();
        let rows: Vec<Value> = pv::parse_block(&text, &names).iter().map(|r| jv::strs(r)).collect();
        same(&c["r"]["r"], &json!(rows), &format!("block {} {names:?}", c["t"]), &mut bad);
    }
    for c in jv::arr(v.get("failed")) {
        let bads: Vec<(f64, String)> = jv::arr(c.get("bad")).iter().map(|x| (f(&x[0]), x[1].as_str().unwrap_or("").to_string())).collect();
        let t = |k: &str, _v: &[(&str, String)]| k.to_string();
        same(&c["r"]["r"], &json!(pv::copies_failed(&bads, &t)), "copiesFailed", &mut bad);
    }
    for c in jv::arr(v.get("hold")) {
        let mut ctx: pv::Notes = pv::Notes::new();
        for (k, m) in c["ctx"].as_object().into_iter().flatten() {
            ctx.insert(k.clone(), jv::arr(Some(m)).iter().map(|e| (e[0].as_str().unwrap_or("").to_string(), e[1].clone())).collect());
        }
        let held = pv::hold_notes(&ctx, "f1");
        for m in ctx.values_mut() {
            m.insert("f1".into(), json!("changed"));
            m.insert("new".into(), json!(1));
        }
        let dump = |c: &pv::Notes| -> Value {
            Value::Object(c.iter().map(|(k, m)| (k.clone(), Value::Array(m.iter().map(|(a, b)| json!([a, b])).collect()))).collect())
        };
        // the JS Map keeps insertion order, a BTreeMap sorts: compare as sets of entries
        let norm = |v: &Value| -> Value {
            Value::Object(
                v.as_object()
                    .into_iter()
                    .flatten()
                    .map(|(k, e)| {
                        let mut a: Vec<String> = jv::arr(Some(e)).iter().map(|x| x.to_string()).collect();
                        a.sort();
                        (k.clone(), json!(a))
                    })
                    .collect(),
            )
        };
        same(&norm(&c["after"]), &norm(&dump(&ctx)), "hold after", &mut bad);
        pv::restore_notes(&mut ctx, &held, "f1");
        same(&norm(&c["rest"]), &norm(&dump(&ctx)), "hold restored", &mut bad);
    }
    let _ = OMap::<f64>::new();
    report("pattern_values", &bad);
}
