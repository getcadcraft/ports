//! JS-oracle tests for `cc_m3d::nurbs_continuity` (nurbs/continuity.js of the 0.17.0 tree, run under Node): `surface_edge` on
//! planar, cylindrical, spherical, lofted and Coons patches (touching, tilted, gapped, flipped, one sample, custom tolerance),
//! `shared_edges`, `patch_report` and `problems`, `curve_join` / `curve_join_high` / `arc_derivs` on lines, arcs and splines,
//! `normal_section`. Expected values are the Node output (`data/nurbs_continuity_oracle.json`), made with
//!   node oracle_cont.mjs > tests/data/nurbs_continuity_oracle.json
//! (imports `app/nurbs/continuity.js`, `construct.js`, `curve.js`, `fit.js`, `surface.js`). Floats to 1e-9.

mod nurbs_g3_util;

use cc_m3d::nurbs_continuity::*;
use cc_m3d::nurbs_surface as s;
use nurbs_g3_util::*;
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/nurbs_continuity_oracle.json");

fn tol_json(t: &Tol) -> Value {
    json!({ "g0": t.g0, "g1": t.g1, "g2": t.g2, "g2rel": t.g2rel, "g3": t.g3, "g3abs": t.g3abs })
}
fn tol_of(v: &Value) -> Tol {
    if v.is_null() {
        return TOL;
    }
    Tol { g0: num(&v["g0"]), g1: num(&v["g1"]), g2: num(&v["g2"]), g2rel: num(&v["g2rel"]), g3: num(&v["g3"]), g3abs: num(&v["g3abs"]) }
}
fn opt(x: Option<f64>) -> Value {
    x.map(|v| json!(v)).unwrap_or(Value::Null)
}
fn row_json(r: &EdgeRow) -> Value {
    json!({ "t": r.t, "uvA": [r.uv_a.0, r.uv_a.1], "uvB": [r.uv_b.0, r.uv_b.1], "at": r.at, "gap": r.gap, "angle": r.angle, "dk": r.dk, "kA": r.k_a, "kB": r.k_b,
            "rel": r.rel, "dk3": opt(r.dk3), "dkA": opt(r.dk_a), "dkB": opt(r.dk_b) })
}
fn summ(m: &SurfaceEdge) -> Value {
    let sm = |f: &dyn Fn(&EdgeRow) -> f64| -> f64 { m.rows.iter().map(f).sum() };
    json!({
        "n": m.rows.len(), "gap": m.gap, "angle": m.angle, "dk": { "max": m.dk.max, "mean": m.dk.mean, "at": m.dk.at }, "rel": m.rel, "flipped": m.flipped,
        "cls": m.cls, "samples": m.samples, "tol": tol_json(&m.tol),
        "worstAt": { "gap": m.worst_at.gap, "angle": m.worst_at.angle, "dk": m.worst_at.dk, "dk3": m.worst_at.dk3 },
        "dk3": { "max": m.dk3.max, "mean": m.dk3.mean, "at": m.dk3.at, "samples": m.dk3.samples }, "rel3": m.rel3, "g3": m.g3, "level": m.level,
        "sums": { "gap": sm(&|x| x.gap), "angle": sm(&|x| x.angle), "dk": sm(&|x| x.dk), "kA": sm(&|x| x.k_a), "kB": sm(&|x| x.k_b), "rel": sm(&|x| x.rel),
                  "dk3": sm(&|x| x.dk3.unwrap_or(0.0)), "nnull": m.rows.iter().filter(|x| x.dk3.is_none()).count(),
                  "at": sm(&|x| x.at[0] + x.at[1] + x.at[2]), "uvA": sm(&|x| x.uv_a.0 + x.uv_a.1), "uvB": sm(&|x| x.uv_b.0 + x.uv_b.1), "t": sm(&|x| x.t) },
        "first": m.rows.first().map(row_json), "last": m.rows.last().map(row_json),
    })
}
fn join_json(j: &CurveJoin) -> Value {
    json!({ "gap": j.gap, "angle": j.angle, "dk": j.dk, "rel": j.rel, "kA": j.k_a, "kB": j.k_b, "cls": j.cls, "tol": tol_json(&j.tol) })
}

#[test]
fn surface_edges_match_the_js() {
    let o = parse(ORACLE);
    let names: Vec<String> = list(&o["names"]).iter().map(|n| n.as_str().unwrap_or("").to_string()).collect();
    let surfs: Vec<_> = names.iter().map(|n| surf(&o["surfs"][n.as_str()])).collect();
    let by = |n: &str| names.iter().position(|x| x == n).unwrap_or(0);
    let mut n_ok = 0;
    for e in list(&o["edges"]) {
        let (a, b) = (by(e["a"].as_str().unwrap_or("")), by(e["b"].as_str().unwrap_or("")));
        let samples = e["o"]["samples"].as_u64().unwrap_or(33) as usize;
        let tol = tol_of(&e["o"]["tol"]);
        let got = surface_edge(&surfs[a], e["ea"].as_str().unwrap_or(""), &surfs[b], e["eb"].as_str().unwrap_or(""), samples, &tol);
        let mut want = e["r"].clone();
        match got {
            Ok(m) => {
                let mut mine = json!({ "ok": summ(&m) });
                // the loft's u0 edge meets the plane at a right angle all along: the angle is the same to rounding at every row,
                // so which row is first to exceed the others is rounding noise (the maximum itself is compared)
                if e["a"] == "loft" {
                    for v in [&mut mine, &mut want] {
                        if let Some(w) = v["ok"]["worstAt"].as_object_mut() {
                            w.remove("angle");
                        }
                    }
                }
                same(&format!("{}.{}-{}.{} {:?}", e["a"], e["ea"], e["b"], e["eb"], e["o"]), &mine, &want);
                n_ok += 1;
            }
            Err(code) => same("err", &json!({ "err": code }), &want),
        }
    }
    assert!(n_ok > 40);
}

#[test]
fn shared_edges_reports_and_problems_match_the_js() {
    let o = parse(ORACLE);
    let names: Vec<String> = list(&o["names"]).iter().map(|n| n.as_str().unwrap_or("").to_string()).collect();
    let surfs: Vec<_> = names.iter().map(|n| surf(&o["surfs"][n.as_str()])).collect();
    let pj =
        |l: Vec<EdgePair>| Value::Array(l.iter().map(|p| json!({ "a": p.a, "edgeA": p.edge_a, "b": p.b, "edgeB": p.edge_b })).collect());
    same("shared", &pj(shared_edges(&surfs, 0.01)), &o["shared"]);
    same("shared2", &pj(shared_edges(&surfs, 0.1)), &o["shared2"]);
    let rep = patch_report(&surfs, &TOL, 9, None, None).unwrap_or_else(|e| panic!("{e}"));
    let edges: Vec<Value> = rep
        .edges
        .iter()
        .map(|e| json!({ "a": e.a, "edgeA": e.edge_a, "b": e.b, "edgeB": e.edge_b, "want": e.want, "cls": e.cls, "gap": e.m.gap, "angle": e.m.angle, "dkmax": e.m.dk.max, "dk3max": e.m.dk3.max, "level": e.m.level }))
        .collect();
    let w = rep.worst.map(|i| json!([rep.edges[i].a, rep.edges[i].edge_a, rep.edges[i].b, rep.edges[i].edge_b])).unwrap_or(Value::Null);
    same("report", &json!({ "n": rep.edges.len(), "worst": w, "tol": tol_json(&rep.tol), "edges": edges }), &o["repS"]);
    let tol2 = Tol { g0: 0.001, ..TOL };
    let specs: Vec<EdgeSpec> =
        [(0, "u1", 1, "u0", "G2"), (0, "u1", 2, "u0", "G1"), (0, "u1", 3, "u0", "G3"), (4, "u1", 5, "u0", "G3"), (8, "u1", 9, "u0", "G2")]
            .iter()
            .map(|(a, ea, b, eb, w)| EdgeSpec {
                pair: EdgePair { a: *a, edge_a: ea.to_string(), b: *b, edge_b: eb.to_string() },
                want: Some(w.to_string()),
            })
            .collect();
    let rep2 = patch_report(&surfs, &tol2, 9, None, Some(specs)).unwrap_or_else(|e| panic!("{e}"));
    let cls: Vec<Value> = rep2.edges.iter().map(|e| json!([e.want, e.cls])).collect();
    same("rep2", &json!({ "n": rep2.edges.len(), "worstIdx": rep2.worst.map(|i| i as i64).unwrap_or(-1), "cls": cls }), &o["rep2S"]);
    same("problems", &Value::Array(problems(&rep2, Some(&names), None)), &o["probs"]);
    same("problems0", &Value::Array(problems(&rep, None, None)), &o["probs0"]);
}

#[test]
fn curve_joins_and_arc_derivatives_match_the_js() {
    let o = parse(ORACLE);
    for j in list(&o["joins"]) {
        let (a, b) = (curve(&o["cur"][j["a"].as_str().unwrap_or("")]), curve(&o["cur"][j["b"].as_str().unwrap_or("")]));
        let (ea, eb) = (j["ea"].as_str().unwrap_or(""), j["eb"].as_str().unwrap_or(""));
        same("join", &join_json(&curve_join(&a, ea, &b, eb, &TOL)), &j["r"]);
        let h = curve_join_high(&a, ea, &b, eb, &TOL);
        let mut hj = join_json(&h.base);
        if let Some(m) = hj.as_object_mut() {
            m.insert("dk1".into(), json!(h.dk1));
            m.insert("dk2".into(), json!(h.dk2));
            m.insert("rel1".into(), json!(h.rel1));
            m.insert("rel2".into(), json!(h.rel2));
            m.insert("cls".into(), json!(h.cls));
        }
        same("high", &hj, &j["h"]);
    }
    for a in list(&o["arcd"]) {
        let cv = curve(&o["cur"][a["n"].as_str().unwrap_or("")]);
        let end = a["end"].as_str().unwrap_or("");
        let pv = |v: Vec<[f64; 3]>| Value::Array(v.iter().map(|p| json!([p[0], p[1], p[2]])).collect());
        same("arc4", &pv(arc_derivs(&cv, end, 4, None)), &a["r"]);
        same("arc3", &pv(arc_derivs(&cv, end, 3, Some(1.0))), &a["r3"]);
        same("arc2", &pv(arc_derivs(&cv, end, 2, Some(-1.0))), &a["r2"]);
    }
}

#[test]
fn normal_sections_match_the_js() {
    let o = parse(ORACLE);
    let mut some = 0;
    for r in list(&o["ns"]) {
        let sf = surf(&o["surfs"][r["n"].as_str().unwrap_or("")]);
        let got = normal_section(&sf, num(&r["u"]), num(&r["v"]), p3(&r["nn"]), p3(&r["d"]));
        let gj = got.map(|g| json!({ "k": g.k, "dk": g.dk, "du": g.du })).unwrap_or(Value::Null);
        same("ns", &gj, &r["r"]);
        if got.is_some() {
            some += 1;
        }
    }
    assert!(some > 10);
    let _ = s::EdgeParams { dir: 'u', fixed: 0.0, a: 0.0, b: 1.0, inward: 1 };
}
