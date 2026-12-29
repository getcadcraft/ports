//! ifc_link.rs (the plan geometry of ifc-link.js; CadCraft 0.17.0) against the JavaScript. `tests/data/ifc_link_oracle.json` was made by
//! `CC_APP=<0.17.0 app folder> node ifc_link_oracle.mjs > ifc_link_oracle.json` (meshes cut at ten heights and seen from above, chained,
//! straightened and fitted with arcs; the welder; hand-made segments, paths and circles; doors on stub reader objects).
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use cc_cad_geom::ifc_link::*;
use serde_json::Value;

const ORACLE: &str = include_str!("data/ifc_link_oracle.json");

fn o() -> Value {
    serde_json::from_str(ORACLE).unwrap()
}
fn f(v: &Value) -> f64 {
    match v {
        Value::String(s) if s == "NaN" => f64::NAN,
        Value::String(s) if s == "Infinity" => f64::INFINITY,
        Value::String(s) if s == "-Infinity" => f64::NEG_INFINITY,
        _ => v.as_f64().unwrap(),
    }
}
fn near(a: f64, b: f64, what: &str) {
    assert!(a == b || (a.is_nan() && b.is_nan()) || (a - b).abs() <= 1e-9 * (1.0 + a.abs().max(b.abs())), "{what}: {a} vs {b}");
}
fn fs(v: &Value) -> Vec<f64> {
    v.as_array().unwrap().iter().map(f).collect()
}
fn pts(v: &Value) -> Vec<Pt> {
    v.as_array().unwrap().iter().map(|p| [f(&p[0]), f(&p[1])]).collect()
}
fn nears(a: &[f64], b: &[f64], what: &str) {
    assert_eq!(a.len(), b.len(), "{what}: length");
    for (i, (x, y)) in a.iter().zip(b).enumerate() {
        near(*x, *y, &format!("{what}[{i}]"));
    }
}
fn paths(got: &[Path], want: &Value, what: &str) {
    let w = want.as_array().unwrap();
    assert_eq!(got.len(), w.len(), "{what}: paths");
    for (i, (g, w)) in got.iter().zip(w).enumerate() {
        assert_eq!(g.closed, w["closed"].as_bool().unwrap(), "{what}[{i}] closed");
        let wp = pts(&w["pts"]);
        assert_eq!(g.pts.len(), wp.len(), "{what}[{i}] points");
        for (a, b) in g.pts.iter().zip(&wp) {
            nears(a, b, &format!("{what}[{i}]"));
        }
    }
}
fn verts(got: &[PlanVertex], want: &Value, what: &str) {
    let w = want.as_array().unwrap();
    assert_eq!(got.len(), w.len(), "{what}: vertices");
    for (g, w) in got.iter().zip(w) {
        nears(&[g.x, g.y, g.b], &[f(&w["x"]), f(&w["y"]), f(&w["b"])], what);
    }
}
fn mesh(w: &Value) -> (Vec<f64>, Vec<usize>) {
    (fs(&w["P"]), w["I"].as_array().unwrap().iter().map(|i| i.as_u64().unwrap() as usize).collect())
}
fn straight(p: &[Pt], closed: bool) -> Vec<Pt> {
    straighten(p, closed, WELD_MM / 2.0)
}

#[test]
fn cuts_edges_and_paths() {
    let o = o();
    let meshes = o["meshes"].as_array().unwrap();
    let get = |name: &str| mesh(meshes.iter().find(|m| m["name"] == name).unwrap());
    let mut with_arcs = 0;
    for w in o["cuts"].as_array().unwrap() {
        let (p, idx) = get(w["name"].as_str().unwrap());
        let mut segs = Vec::new();
        cut_segments(&p, &idx, f(&w["z"]), &mut segs);
        let what = format!("cut {} z {}", w["name"], w["z"]);
        nears(&segs, &fs(&w["segs"]), &what);
        let ch = chain(&segs, WELD_MM);
        paths(&ch, &w["chain"], &what);
        for (i, c) in ch.iter().enumerate() {
            let s = straight(&c.pts, c.closed);
            verts(&fit_arcs(&s, c.closed), &w["fit"][i], &format!("{what} fit {i}"));
            near(area(&s), f(&w["area"][i]), &format!("{what} area {i}"));
            with_arcs += fit_arcs(&s, c.closed).iter().filter(|v| v.b != 0.0).count();
        }
    }
    assert!(with_arcs > 0, "no arc was fitted in the cuts");
    for w in o["edges"].as_array().unwrap() {
        let (p, idx) = get(w["name"].as_str().unwrap());
        let mut segs = Vec::new();
        edges_from_above(&p, &idx, &mut segs);
        let what = format!("edges {}", w["name"]);
        nears(&segs, &fs(&w["segs"]), &what);
        let ch = chain(&segs, WELD_MM);
        paths(&ch, &w["chain"], &what);
        for (i, c) in ch.iter().enumerate() {
            verts(&fit_arcs(&straight(&c.pts, c.closed), c.closed), &w["fit"][i], &format!("{what} fit {i}"));
        }
    }
}

#[test]
fn welder_chain_straighten_fit() {
    let o = o();
    for w in o["welder"].as_array().unwrap() {
        let mut wd = Welder::new(f(&w["tol"]));
        for a in w["adds"].as_array().unwrap() {
            assert_eq!(wd.add(f(&a["x"]), f(&a["y"])) as u64, a["r"].as_u64().unwrap(), "welder {a}");
        }
        let want = pts(&w["pts"]);
        assert_eq!(wd.pts.len(), want.len());
        for (a, b) in wd.pts.iter().zip(&want) {
            nears(a, b, "welder pts");
        }
    }
    for w in o["chains"].as_array().unwrap() {
        paths(&chain(&fs(&w["segs"]), f(&w["tol"])), &w["r"], &format!("chain {}", w["name"]));
    }
    for w in o["straighten"].as_array().unwrap() {
        let p = pts(&w["p"]);
        let tol = if w["tol"].is_null() { WELD_MM / 2.0 } else { f(&w["tol"]) };
        let got = straighten(&p, w["closed"].as_bool().unwrap(), tol);
        let want = pts(&w["r"]);
        assert_eq!(got.len(), want.len(), "straighten {w}");
        for (a, b) in got.iter().zip(&want) {
            nears(a, b, "straighten");
        }
        near(area(&p), f(&w["area"]), "area");
    }
    for w in o["areaOnly"].as_array().unwrap() {
        near(area(&pts(&w["p"])), f(&w["r"]), &format!("area {w}"));
    }
    let mut arcs = 0;
    for w in o["fit"].as_array().unwrap() {
        let got = fit_arcs(&pts(&w["p"]), w["closed"].as_bool().unwrap());
        if w["r"] == "threw" {
            continue;
        }
        verts(&got, &w["r"], &format!("fit {} closed {}", w["name"], w["closed"]));
        arcs += got.iter().filter(|v| v.b != 0.0).count();
    }
    assert!(arcs > 10);
    for w in o["arcOver"].as_array().unwrap() {
        let got = arc_over(&pts(&w["p"]), w["i"].as_u64().unwrap() as usize, w["j"].as_u64().unwrap() as usize);
        match (&w["r"], got) {
            (Value::Null, None) => {}
            (r, Some(s)) if !r.is_null() => near(s, f(&r["sweep"]), &format!("arcOver {w}")),
            (r, g) => panic!("arcOver {}: {g:?} vs {r}", w["name"]),
        }
    }
    for w in o["circle"].as_array().unwrap() {
        let p = |k: &str| pts(&Value::Array(vec![w[k].clone()]))[0];
        match (circle(p("a"), p("b"), p("c")), &w["r"]) {
            (None, Value::Null) => {}
            (Some((x, y, r)), v) if !v.is_null() => nears(&[x, y, r], &[f(&v["x"]), f(&v["y"]), f(&v["r"])], "circle"),
            (g, v) => panic!("circle: {g:?} vs {v}"),
        }
    }
}

#[test]
fn doors() {
    let o = o();
    for w in o["doors"].as_array().unwrap() {
        let m: [f64; 16] = fs(&w["m"]).try_into().unwrap();
        // the reader's lookups: the type's operation wins over the door's own; no placement, or a width that is not above 0, is no swing
        let op = w["op"].as_str().unwrap();
        let got = if w["place"] == 0 { None } else { door_swing(op, f(&w["width"]), &m, f(&w["mm"])) };
        match (&w["r"], got) {
            (Value::Null, None) => {}
            (r, Some(d)) if !r.is_null() => {
                let (line, arc) = (&r[0], &r[1]);
                nears(
                    &[f(&line["x1"]), f(&line["y1"]), f(&line["x2"]), f(&line["y2"])],
                    &[d.hinge[0], d.hinge[1], d.tip[0], d.tip[1]],
                    "leaf",
                );
                nears(&[f(&arc["cx"]), f(&arc["cy"]), f(&arc["r"]), f(&arc["a0"]), f(&arc["a1"])], &[d.cx, d.cy, d.r, d.a0, d.a1], "arc");
            }
            (r, g) => panic!("door {w}: {g:?} vs {r}"),
        }
    }
}
