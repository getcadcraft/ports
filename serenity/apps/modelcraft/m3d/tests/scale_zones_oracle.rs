//! `cc_m3d::scale_zones` (scale-zones.js of 0.17.0: scaleSel, boxCuts, zoneScope, setZone) against the JS under Node:
//! `node sz.mjs` scales small models (loose geometry, a selected group, a zone inside a group, a definition shared by two
//! placements, overlapping zones, a curve, a scale into a zone) and writes every definition before and after, and the
//! refusals, to `data/scale_zones_oracle.json`. Numbers compare to 1e-9 (relative).

use cc_m3d::def::{f_add, v_add};
use cc_m3d::model::place;
use cc_m3d::ops::Sel;
use cc_m3d::scale_zones::{Zone, ZoneError, box_cuts, scale_sel, set_zone, zone_scope};
use cc_m3d::vec::M4;
use cc_m3d::{Model, def::Def};
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/scale_zones_oracle.json");

fn oracle() -> Value {
    serde_json::from_str(ORACLE).unwrap_or(Value::Null)
}
fn f(v: &Value) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}
fn tr(x: f64, y: f64, z: f64) -> M4 {
    [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, x, y, z, 1.0]
}
fn same(a: &Value, b: &Value, at: &str) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap_or(f64::NAN), y.as_f64().unwrap_or(f64::NAN));
            assert!((x - y).abs() <= 1e-9 * (1.0 + x.abs().max(y.abs())), "{at}: {x} vs {y}");
        }
        (Value::Array(x), Value::Array(y)) => {
            assert_eq!(x.len(), y.len(), "{at}: length");
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                same(p, q, &format!("{at}[{i}]"));
            }
        }
        (Value::Object(x), Value::Object(y)) => {
            assert_eq!(x.len(), y.len(), "{at}: keys");
            for (k, v) in x {
                same(v, y.get(k).unwrap_or(&Value::Null), &format!("{at}.{k}"));
            }
        }
        (Value::Null, Value::Number(n)) | (Value::Number(n), Value::Null) => assert!(n.as_f64().is_none_or(|v| !v.is_finite()), "{at}"),
        _ => assert_eq!(a, b, "{at}"),
    }
}

fn dump(m: &Model) -> Value {
    Value::Array(
        m.defs
            .values()
            .map(|d| {
                json!({
                    "id": d.id, "name": d.name, "kind": d.kind,
                    "verts": d.verts.iter().map(|(id, p)| json!([id, p])).collect::<Vec<_>>(),
                    "edges": d.edges.iter().map(|(id, e)| json!([id, e.a, e.b, e.soft, e.curve, e.hidden])).collect::<Vec<_>>(),
                    "faces": d.faces.iter().map(|(id, fc)| json!([id, fc.loops, fc.color, fc.hidden])).collect::<Vec<_>>(),
                    "insts": d.insts.iter().map(|(id, i)| json!([id, i.def, i.m, i.zone, i.name])).collect::<Vec<_>>(),
                    "splines": d.splines.iter().map(|(id, s)| json!([id, s.pts, s.closed, s.segs])).collect::<Vec<_>>(),
                })
            })
            .collect(),
    )
}

fn boxed(def: &mut Def, x0: f64, y0: f64, z0: f64, w: f64, h: f64, d: f64) {
    let p =
        |i: usize| [x0 + if i & 1 != 0 { w } else { 0.0 }, y0 + if i & 2 != 0 { h } else { 0.0 }, z0 + if i & 4 != 0 { d } else { 0.0 }];
    let v: Vec<f64> = (0..8).map(|i| v_add(def, p(i))).collect();
    for f in [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]] {
        f_add(def, vec![f.iter().map(|i| v[*i]).collect()], None, None, false);
    }
}
fn root_mut(m: &mut Model) -> &mut Def {
    m.defs.get_mut("root").unwrap_or_else(|| unreachable!())
}
fn zone_on(d: &mut Def, zone_def: &str, at: M4) {
    let z = place(d, zone_def, &at);
    if let Some(i) = d.insts.get_mut(z) {
        i.zone = true;
    }
}

fn build(kind: &str) -> Model {
    let mut m = Model::new();
    let zid = m.new_def("group", Some("Port"));
    if let Some(d) = m.defs.get_mut(&zid) {
        boxed(d, 0.0, 0.0, 0.0, 0.5, 0.5, 0.5);
    }
    match kind {
        "loose" => {
            boxed(root_mut(&mut m), 0.0, 0.0, 0.0, 4.0, 2.0, 1.0);
            zone_on(root_mut(&mut m), &zid, tr(3.75, -0.25, -0.25));
        }
        "mid" => {
            boxed(root_mut(&mut m), 0.0, 0.0, 0.0, 4.0, 2.0, 1.0);
            zone_on(root_mut(&mut m), &zid, tr(1.75, -0.25, -0.25));
        }
        "group" => {
            let g = m.new_def("group", Some("Tank"));
            if let Some(d) = m.defs.get_mut(&g) {
                boxed(d, 0.0, 0.0, 0.0, 4.0, 2.0, 1.0);
            }
            place(root_mut(&mut m), &g, &tr(1.0, 1.0, 0.0));
            zone_on(root_mut(&mut m), &zid, tr(4.75, 0.75, -0.25));
        }
        "inner" | "shared" => {
            let g = m.new_def("group", Some("Tank"));
            if let Some(d) = m.defs.get_mut(&g) {
                boxed(d, 0.0, 0.0, 0.0, 4.0, 2.0, 1.0);
                zone_on(d, &zid, tr(3.75, -0.25, -0.25));
            }
            place(root_mut(&mut m), &g, &tr(1.0, 1.0, 0.0));
            if kind == "shared" {
                place(root_mut(&mut m), &g, &tr(1.0, 6.0, 0.0));
            }
        }
        "overlap" => {
            boxed(root_mut(&mut m), 0.0, 0.0, 0.0, 4.0, 2.0, 1.0);
            for x in [3.75, 4.0] {
                zone_on(root_mut(&mut m), &zid, tr(x, -0.25, -0.25));
            }
        }
        "curve" => {
            boxed(root_mut(&mut m), 0.0, 0.0, 0.0, 4.0, 2.0, 1.0);
            zone_on(root_mut(&mut m), &zid, tr(3.75, -0.25, -0.25));
            let d = root_mut(&mut m);
            let ek: Vec<f64> = d.edges.keys().collect();
            for id in ek.iter().take(4) {
                if let Some(e) = d.edges.get_mut(*id) {
                    e.curve = Some("curve:1".into());
                }
            }
            d.splines.set(
                "curve:1".into(),
                cc_m3d::def::Spline {
                    pts: vec![[0.0, 0.0, 0.0], [4.0, 0.0, 0.0], [4.0, 2.0, 0.0], [0.0, 2.0, 0.0]],
                    closed: true,
                    segs: 8.0,
                },
            );
        }
        _ => {}
    }
    m
}

fn all_geo(m: &Model) -> Vec<Sel> {
    let r = m.defs.get("root").unwrap_or_else(|| unreachable!());
    r.faces.keys().map(|id| Sel::new("f", id)).chain(r.edges.keys().map(|id| Sel::new("e", id))).collect()
}
fn inst(m: &Model, k: usize) -> Vec<Sel> {
    let r = m.defs.get("root").unwrap_or_else(|| unreachable!());
    vec![Sel::new("i", r.insts.keys().nth(k).unwrap_or(f64::NAN))]
}

#[test]
fn scaling_through_zones_matches_the_javascript() {
    let o = oracle();
    let cases = o["cases"].as_array().cloned().unwrap_or_default();
    assert_eq!(cases.len(), 19);
    let (mut refused, mut changed) = (0, 0);
    for c in &cases {
        let name = c["name"].as_str().unwrap_or("?");
        let kind = c["kind"].as_str().unwrap_or("");
        let mut m = build(kind);
        let sel: Vec<Sel> = match name {
            "group x2" | "group x1" | "inner zone x2" | "inner zone x3 about point" | "shared def one placement" => inst(&m, 0),
            "both placements" => {
                let n = m.defs.get("root").map_or(0, |r| r.insts.len());
                (0..n).flat_map(|k| inst(&m, k)).collect()
            }
            "zone alone" => inst(&m, 0),
            "loose one face" => {
                let r = m.defs.get("root").unwrap_or_else(|| unreachable!());
                vec![Sel::new("f", r.faces.keys().next().unwrap_or(f64::NAN))]
            }
            "zone with geometry" => all_geo(&m).into_iter().chain(inst(&m, 0)).collect(),
            _ => all_geo(&m),
        };
        let m4: M4 = {
            let w: Vec<f64> = c["m4"].as_array().map(|a| a.iter().map(f).collect()).unwrap_or_default();
            let mut a = [0.0; 16];
            a.copy_from_slice(&w);
            a
        };
        same(&dump(&m), &c["before"], &format!("{name}: before"));
        let r = scale_sel(&mut m, "root", &sel, &m4);
        match (&r, c["err"].is_null()) {
            (Ok(()), true) => {}
            (Err(ZoneError::Zone(msg)), false) => {
                refused += 1;
                let key = c["err"]["message"].as_str().unwrap_or("");
                // the JS prints the catalog's English; here the same words come from this crate's table (a key alone when absent)
                assert!(c["err"]["zone"].as_bool().unwrap_or(false), "{name}");
                assert!(!msg.is_empty(), "{name}: {key}");
                assert!(!msg.contains("{"));
            }
            other => panic!("{name}: {other:?} vs {}", c["err"]),
        }
        if c["err"].is_null() {
            changed += 1;
            same(&dump(&m), &c["after"], &format!("{name}: after"));
        }
    }
    assert!(refused >= 2 && changed >= 10, "{refused} refused, {changed} changed");
}

#[test]
fn box_cuts_zone_scope_and_set_zone_match_the_javascript() {
    let o = oracle();
    let z = Zone { parent: "root".into(), iid: 1.0, min: [0.0; 3], max: [1.0; 3], c: [0.5; 3], name: "z".into(), moved: None };
    for e in o["cuts"].as_array().cloned().unwrap_or_default() {
        let p = |v: &Value| [f(&v[0]), f(&v[1]), f(&v[2])];
        same(&json!(box_cuts(&z, p(&e["p"]), p(&e["q"]))), &e["r"], &format!("cuts {e}"));
    }
    for e in o["scopes"].as_array().cloned().unwrap_or_default() {
        let k = e["k"].as_str().unwrap_or("");
        let (m, sel) = match k {
            "inner" => {
                let m = build("inner");
                let s = inst(&m, 0);
                (m, s)
            }
            "inner none" => (build("inner"), vec![]),
            "loose" => {
                let m = build("loose");
                let s = all_geo(&m);
                (m, s)
            }
            "nozone" => (Model::new(), vec![]),
            _ => {
                let m = build("group");
                let s = inst(&m, 0);
                (m, s)
            }
        };
        assert_eq!(json!(zone_scope(&m, "root", &sel, &[])), e["r"], "scope {k}");
    }
    let sets = o["sets"].as_array().cloned().unwrap_or_default();
    let mut m = build("group");
    let ids: Vec<f64> = m.defs.get("root").map(|r| r.insts.keys().collect()).unwrap_or_default();
    let r = root_mut(&mut m);
    assert_eq!(set_zone(r, &[ids[0], 99.0], true) as f64, f(&sets[0]["n"]));
    let after: Vec<Value> = r.insts.iter().map(|(id, i)| json!([id, i.def, i.m, i.zone, i.name])).collect();
    same(&Value::Array(after), &sets[0]["after"], "set on");
    assert_eq!(set_zone(r, &ids, false) as f64, f(&sets[1]["n"]));
    let after: Vec<Value> = r.insts.iter().map(|(id, i)| json!([id, i.def, i.m, i.zone, i.name])).collect();
    same(&Value::Array(after), &sets[1]["after"], "set off");
}

/// A protected zone survives saving and loading (model.js writes `zone: true` on a placement and reads it back).
#[test]
fn a_zone_is_kept_in_the_file() {
    let mut m = build("loose");
    let s = m.to_json_string(false);
    assert!(s.contains("\"zone\":true"), "{s}");
    let mut back = Model::new();
    let j: Value = serde_json::from_str(&s).unwrap_or(Value::Null);
    assert!(back.load(&j, false).is_ok());
    let zones: usize = back.defs.values().map(|d| d.insts.values().filter(|i| i.zone).count()).sum();
    assert_eq!(zones, 1);
    // and an ordinary model writes none
    assert!(!build("none").to_json_string(false).contains("zone"));
}
