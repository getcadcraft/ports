//! JS-oracle test for `cc_m3d::nurbs_nfill` (nurbs/nfill.js of the 0.17.0 tree, run under Node): `order_ring` and `fill_hole` on
//! flat, wobbling and raised rings of five to seven edges, shuffled and flipped edges, with a planar neighbour (position,
//! tangent) and a spherical one (tangent, curvature, mixed), and the refusals (three, four or nine edges, an open ring, a bad
//! height, a bad match, a tiny edge, edges that run straight on). Expected values are Node output
//! (`data/nurbs_nfill_oracle.json`), made with
//!   node oracle_nfill.mjs > tests/data/nurbs_nfill_oracle.json
//! The surfaces are compared by their control-point sum, first and last point, the point and normal at fixed places. Floats
//! to 1e-9 (relative to the value, at least 1).

mod nurbs_g3_util;

use cc_m3d::nurbs_continuity::TOL;
use cc_m3d::nurbs_nfill::*;
use cc_m3d::nurbs_surface as s;
use cc_m3d::nurbs_trim::{Fail, FailVar};
use nurbs_g3_util::*;
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/nurbs_nfill_oracle.json");

fn err_json(e: &Fail) -> Value {
    let vars: serde_json::Map<String, Value> = e
        .vars
        .iter()
        .map(|(k, v)| {
            (
                k.to_string(),
                match v {
                    FailVar::Num(x) => json!(x),
                    FailVar::Text(t) => json!(t),
                },
            )
        })
        .collect();
    json!({ "err": e.code, "vars": vars })
}
fn s_out(sf: &s::Surface) -> Value {
    let sum: f64 = sf.cvs.iter().flatten().flat_map(|p| p.iter()).sum();
    let nv = sf.cvs[0].len();
    json!({ "degU": sf.deg_u, "degV": sf.deg_v, "nu": sf.cvs.len(), "nv": nv, "sum": sum, "first": sf.cvs[0][0], "last": sf.cvs[sf.cvs.len() - 1][nv - 1],
        "mid": s::point(sf, 0.5, 0.5), "p1": s::point(sf, 0.3, 0.8), "n": s::normal(sf, 0.7, 0.4) })
}

fn loose(path: &str, got: &Value, want: &Value, out: &mut Vec<String>) {
    match (got, want) {
        (Value::Number(a), Value::Number(b)) => {
            let (a, b) = (a.as_f64().unwrap_or(f64::NAN), b.as_f64().unwrap_or(f64::NAN));
            if (a - b).abs() > 1e-9 * b.abs().max(1.0) {
                out.push(format!("{path}: {a} != {b}"));
            }
        }
        (Value::Array(a), Value::Array(b)) if a.len() == b.len() => {
            a.iter().zip(b).enumerate().for_each(|(i, (x, y))| loose(&format!("{path}[{i}]"), x, y, out))
        }
        (Value::Object(a), Value::Object(b)) => {
            for (k, y) in b {
                match a.get(k) {
                    Some(x) => loose(&format!("{path}.{k}"), x, y, out),
                    None if y.is_null() => {}
                    None => out.push(format!("{path}.{k}: missing")),
                }
            }
        }
        (a, b) if a == b => {}
        (a, b) => out.push(format!("{path}: {a} != {b}")),
    }
}

#[test]
fn order_ring_matches_js() {
    let w = parse(ORACLE);
    let curves: Vec<_> = list(&w["ordCurves"]).iter().map(curve).collect();
    for (k, idx) in [[0usize, 1, 2, 3, 4, 5], [2, 0, 4, 1, 5, 3]].iter().enumerate() {
        let cs: Vec<_> =
            idx.iter().map(|i| if i % 2 == 1 { cc_m3d::nurbs_curve::reverse(&curves[*i]) } else { curves[*i].clone() }).collect();
        let got = match order_ring(&cs, 0.01) {
            Ok(o) => json!({ "ok": o.iter().map(|x| json!({ "i": x.i, "flip": x.flip })).collect::<Vec<_>>() }),
            Err(e) => err_json(&e),
        };
        same(&format!("orderRing {k}"), &got, &w["orders"][k]);
    }
    for (k, n) in [3usize, 4, 9].iter().enumerate() {
        let cs: Vec<_> = curves.iter().cycle().take(*n).cloned().collect();
        let got = match order_ring(&cs, 0.01) {
            Ok(_) => json!({ "ok": null }),
            Err(e) => err_json(&e),
        };
        same(&format!("orderRing n={n}"), &got, &w["ordErr"][k]);
    }
    assert_eq!(
        (MIN_EDGES, MAX_EDGES, CLOSE),
        (
            w["consts"]["MIN_EDGES"].as_u64().unwrap_or(0) as usize,
            w["consts"]["MAX_EDGES"].as_u64().unwrap_or(0) as usize,
            num(&w["consts"]["CLOSE"])
        )
    );
}

#[test]
fn fill_hole_matches_js() {
    let w = parse(ORACLE);
    let mut n = 0;
    for c in list(&w["cases"]) {
        let name = c["name"].as_str().unwrap_or("?");
        let edges: Vec<FillEdge> = list(&c["edges"])
            .iter()
            .map(|e| FillEdge {
                curve: curve(&e["curve"]),
                neighbor: if e["neighbor"].is_null() { None } else { Some(surf(&e["neighbor"])) },
                matching: e["match"].as_str().map(|x| x.to_string()),
            })
            .collect();
        let height = c["o"]["height"].as_f64().unwrap_or(0.0);
        let got = match fill_hole(&edges, height, &TOL) {
            Ok(r) => json!({ "ok": {
                "surfaces": r.surfaces.iter().map(s_out).collect::<Vec<_>>(),
                "edges": r.edges.iter().map(|e| json!({ "index": e.index, "match": e.matching, "gap": e.gap, "angle": e.angle, "dk": e.dk, "rel": e.rel, "met": e.met })).collect::<Vec<_>>(),
                "order": r.order,
                "seams": { "angle": r.seams.angle, "gap": r.seams.gap, "worst": r.seams.worst, "met": r.seams.met },
                "folded": r.folded, "centre": r.centre, "normal": r.normal, "spans": r.spans, "height": r.height, "met": r.met } }),
            Err(e) => err_json(&e),
        };
        let mut want = c["r"].clone();
        if want.get("err").is_some() && want["vars"].is_null() {
            want["vars"] = json!({});
        }
        let mut diffs = Vec::new();
        loose(name, &got, &want, &mut diffs);
        assert!(diffs.is_empty(), "{} differences:\n{}", diffs.len(), diffs.iter().take(15).cloned().collect::<Vec<_>>().join("\n"));
        n += 1;
    }
    assert!(n >= 18);
}
