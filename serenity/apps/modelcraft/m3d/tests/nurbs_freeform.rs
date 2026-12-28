//! JS-oracle tests for `cc_m3d::nurbs_freeform` (nurbs/freeform.js of the 0.17.0 tree, run under Node): `slab_brep` of a plane, a
//! bicubic dome and wave, and a sphere patch (the topology and its surfaces), `measure` of those slabs (volume, area, centroid,
//! per-face area) and of one with two edges treated as fitted, `uv_on` on an exact map and on a table of feet, `trim_for`
//! (rectangles, a hole, the whole patch, refusals), `rec_of`, `iso_edge`. Expected values are the Node output
//! (`data/nurbs_freeform_oracle.json`), made with
//!   node oracle_ff.mjs > tests/data/nurbs_freeform_oracle.json
//! (imports `app/nurbs/freeform.js`, `analytic.js`, `construct.js`, `curve.js`, `surface.js`). Floats to 1e-9.

mod nurbs_g3_util;

use cc_m3d::nurbs_analytic::{self as a, ACurve, Refuse};
use cc_m3d::nurbs_brep::{Brep, Item};
use cc_m3d::nurbs_freeform::*;
use cc_m3d::nurbs_json::trim_json;
use nurbs_g3_util::*;
use serde_json::{Map, Value, json};

const ORACLE: &str = include_str!("data/nurbs_freeform_oracle.json");

fn vars_json(r: &Refuse) -> Value {
    let mut m = Map::new();
    for (k, t) in &r.vars {
        m.insert(k.clone(), t.parse::<f64>().map(|x| json!(x)).unwrap_or_else(|_| json!(t)));
    }
    Value::Object(m)
}
fn edge_json(e: &cc_m3d::nurbs_brep::Edge) -> Value {
    let (fitted, dev, sc) = match &e.c {
        ACurve::Bspline(q) => (json!(q.fitted), json!(q.dev), json!(q.sc)),
        _ => (Value::Null, Value::Null, Value::Null),
    };
    json!({ "kind": e.c.kind(), "fitted": fitted, "dev": dev, "sc": sc, "t": e.t, "v": e.v })
}
fn brep_json(b: &Brep) -> Value {
    json!({
        "surfaces": b.surfaces.iter().map(|r| r.kind()).collect::<Vec<_>>(),
        "vertices": b.vertices,
        "edges": b.edges.iter().map(edge_json).collect::<Vec<_>>(),
        "faces": b.faces.iter().map(|f| json!({ "s": f.s, "out": f.out, "loops": f.loops })).collect::<Vec<_>>(),
    })
}
fn mres(m: &FfMeasure) -> Value {
    json!({ "volume": m.volume, "area": m.area, "centroid": m.centroid, "faceArea": m.face_area, "fitted": m.fitted, "dev": m.dev, "method": m.method })
}
fn items_of(surfs: &[cc_m3d::nurbs_surface::Surface]) -> Vec<Item> {
    surfs.iter().map(|s| Item { surface: s.clone(), trim: None }).collect()
}

#[test]
fn slabs_and_measures_like_the_js() {
    let o = parse(ORACLE);
    let mut n = 0;
    for (k, want) in o["slabs"].as_object().cloned().unwrap_or_default() {
        let sf = surf(&o["surfs"][&k]);
        let (b, ss) = slab_brep(&sf, p3(&want["vec"])).unwrap_or_else(|e| panic!("slab {k}: {e}"));
        assert_eq!(ss.len() as f64, num(&want["nsurf"]));
        same(&format!("{k} brep"), &brep_json(&b), &want["brep"]);
        for (i, w) in list(&want["surfaces"]).iter().enumerate() {
            let want_s = surf(w);
            assert_eq!(ss[i], want_s, "{k} surface {i}");
        }
        let m = match measure(&b, &items_of(&ss)) {
            Ok(m) => json!({ "ok": mres(&m) }),
            Err(e) => json!({ "err": e.why, "vars": vars_json(&e) }),
        };
        let mut m = m;
        if let Some(mm) = m.as_object_mut() {
            mm.entry("err").or_insert(Value::Null);
            mm.entry("vars").or_insert(Value::Null);
            mm.entry("ok").or_insert(Value::Null);
        }
        let w = json!({ "ok": want["m"]["ok"], "err": want["m"]["err"], "vars": want["m"]["vars"] });
        same(&format!("{k} measure"), &m, &w);
        n += 1;
    }
    assert_eq!(n, 4);
    // two edges treated as fitted: the distance of each from its faces is measured
    let sf = surf(&o["surfs"]["wave"]);
    let (mut b, ss) = slab_brep(&sf, p3(&o["slabs"]["wave"]["vec"])).unwrap_or_else(|e| panic!("{e}"));
    for i in [0usize, 4] {
        if let ACurve::Bspline(q) = &mut b.edges[i].c {
            q.fitted = true;
        }
    }
    let m = measure(&b, &items_of(&ss)).unwrap_or_else(|e| panic!("{}", e.why));
    same("fitted", &mres(&m), &o["fitted"]["ok"]);
}

#[test]
fn rec_of_and_iso_edge_like_the_js() {
    let o = parse(ORACLE);
    for (k, want) in o["rec"].as_object().cloned().unwrap_or_default() {
        assert_eq!(rec_of(&surf(&o["surfs"][&k])).kind(), want.as_str().unwrap_or(""), "{k}");
    }
    for (k, want) in o["iso"].as_object().cloned().unwrap_or_default() {
        let sf = surf(&o["surfs"][&k]);
        let c = cc_m3d::nurbs_surface::iso_curve(&sf, 'v', 0.5);
        let e = iso_edge(c);
        let ACurve::Bspline(q) = &e else { panic!("bspline") };
        same(&k, &json!({ "sc": q.sc, "kind": e.kind(), "fitted": q.fitted, "dev": q.dev }), &want);
    }
    let c = &o["consts"];
    assert_eq!(SURFACE_TOL, num(&c["SURFACE_TOL"]));
    assert_eq!(QUAD_REL, num(&c["QUAD_REL"]));
    assert_eq!(QUAD_REL_FITTED, num(&c["QUAD_REL_FITTED"]));
    assert_eq!(INNER as f64, num(&c["INNER"]));
}

#[test]
fn uv_on_like_the_js() {
    let o = parse(ORACLE);
    let pl = surf(&o["surfs"]["pl"]);
    let line = a::line([1.0, 1.0, 0.0], [1.0, 0.5, 0.0]);
    let f = uv_on(&pl, &line, 0.0, 6.0);
    for w in list(&o["uv"]["plane"]) {
        let q = f.at(num(&w["t"]));
        same(
            "plane",
            &json!({ "u": q.u, "v": q.v, "p": q.p, "d": q.d, "Su": q.e.su, "Sv": q.e.sv }),
            &json!({ "u": w["u"], "v": w["v"], "p": w["p"], "d": w["d"], "Su": w["Su"], "Sv": w["Sv"] }),
        );
        assert!(q.off.is_nan());
    }
    let wv = &o["uv"]["wave"];
    let sf = surf(&o["surfs"]["wave"]);
    let e = iso_edge(curve(&wv["curve"]));
    let (t0, t1) = (num(&wv["t"][0]), num(&wv["t"][1]));
    let f = uv_on(&sf, &e, t0, t1);
    for w in list(&wv["r"]) {
        let q = f.at(num(&w["t"]));
        same(
            "wave",
            &json!({ "u": q.u, "v": q.v, "p": q.p, "d": q.d, "off": q.off }),
            &json!({ "u": w["u"], "v": w["v"], "p": w["p"], "d": w["d"], "off": w["off"] }),
        );
    }
}

#[test]
fn trim_for_like_the_js() {
    let o = parse(ORACLE);
    let mut n = 0;
    for (k, want) in o["trims"].as_object().cloned().unwrap_or_default() {
        let sf = surf(&want["surface"]);
        let loops: Vec<Vec<LoopEdge>> = list(&want["loops"])
            .iter()
            .map(|l| {
                list(l)
                    .iter()
                    .map(|e| LoopEdge {
                        c: iso_edge(curve(&e["curve"])),
                        t: [num(&e["t"][0]), num(&e["t"][1])],
                        fwd: e["fwd"].as_bool().unwrap_or(false),
                    })
                    .collect()
            })
            .collect();
        let got = match trim_for(&sf, &loops, num(&want["sign"]), num(&want["tol"])) {
            Ok((_, tr)) => {
                json!({ "ok": { "trim": tr.as_ref().map(trim_json).unwrap_or(Value::Null) }, "err": Value::Null, "vars": Value::Null })
            }
            Err(e) => json!({ "ok": Value::Null, "err": e.why, "vars": vars_json(&e) }),
        };
        same(&k, &got, &json!({ "ok": want["ok"], "err": want["err"], "vars": want["vars"] }));
        n += 1;
    }
    assert_eq!(n, 6);
}
