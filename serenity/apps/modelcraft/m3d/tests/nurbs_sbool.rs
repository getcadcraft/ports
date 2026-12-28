//! JS-oracle tests for `cc_m3d::nurbs_sbool` (nurbs/sbool.js of the 0.17.0 tree, run under Node): the surface Boolean (union,
//! subtract, intersect) of a bicubic wave and dome slab against boxes (free-form faces: marched and fitted edges, kept and
//! cut faces, polygon trims), of boxes against boxes (closed-form edges), of disjoint boxes (every face whole; empty), and the
//! refusal `ssi_unresolved`. The solids are made with `nurbs_freeform::slab_brep` (itself checked against the JS). Expected
//! values are the Node output (`data/nurbs_sbool_oracle.json`), made with
//!   node oracle_sb.mjs > tests/data/nurbs_sbool_oracle.json
//! (imports `app/nurbs/sbool.js`, `freeform.js`, `construct.js`). Floats to 1e-9.

mod nurbs_g3_util;

use cc_m3d::nurbs_analytic::{ACurve, Refuse};
use cc_m3d::nurbs_brep::{Brep, Item};
use cc_m3d::nurbs_freeform::slab_brep;
use cc_m3d::nurbs_json::{curve_json, trim_json};
use cc_m3d::nurbs_sbool::*;
use cc_m3d::nurbs_surface::Surface;
use nurbs_g3_util::*;
use serde_json::{Map, Value, json};

const ORACLE: &str = include_str!("data/nurbs_sbool_oracle.json");

fn vars_json(r: &Refuse) -> Value {
    let mut m = Map::new();
    for (k, t) in &r.vars {
        let v = if t.contains(',') {
            Value::from(t.split(',').map(|x| x.parse::<f64>().unwrap_or(f64::NAN)).collect::<Vec<_>>())
        } else if let Ok(x) = t.parse::<f64>() {
            json!(x)
        } else {
            json!(t)
        };
        m.insert(k.clone(), v);
    }
    Value::Object(m)
}
fn sum_s(s: &Surface) -> Value {
    let total: f64 = s.cvs.iter().flatten().flat_map(|p| p.iter()).sum();
    json!({ "degU": s.deg_u, "degV": s.deg_v, "n": [s.cvs.len(), s.cvs[0].len()], "sum": total })
}
fn edge_out(e: &cc_m3d::nurbs_brep::Edge, full: bool) -> Value {
    let mut m = Map::new();
    m.insert("kind".into(), json!(e.c.kind()));
    m.insert("t".into(), json!(e.t));
    m.insert("v".into(), json!(e.v));
    match &e.c {
        ACurve::Bspline(q) => {
            m.insert("fitted".into(), json!(q.fitted));
            m.insert("dev".into(), json!(q.dev));
            m.insert("sc".into(), json!(q.sc));
            m.insert("n".into(), json!(q.curve.cvs.len()));
            m.insert("sum".into(), json!(q.curve.cvs.iter().flat_map(|p| p.iter()).sum::<f64>()));
            if full {
                m.insert("curve".into(), curve_json(&q.curve));
            }
        }
        ACurve::Line { p, d } => {
            m.insert("p".into(), json!(p));
            m.insert("d".into(), json!(d));
        }
        _ => {}
    }
    Value::Object(m)
}
fn brep_out(b: &Brep, full: bool) -> Value {
    json!({
        "surfaces": b.surfaces.iter().map(|r| r.kind()).collect::<Vec<_>>(),
        "vertices": b.vertices,
        "edges": b.edges.iter().map(|e| edge_out(e, full)).collect::<Vec<_>>(),
        "faces": b.faces.iter().map(|f| json!({ "s": f.s, "out": f.out, "loops": f.loops })).collect::<Vec<_>>(),
        "sig": b.sig, "tol": b.tol,
    })
}
fn solid_of(o: &Value, name: &str) -> Solid {
    let s = &o["solids"][name];
    let (brep, surfaces) = slab_brep(&surf(&s["base"]), p3(&s["vec"])).unwrap_or_else(|e| panic!("slab {name}: {e}"));
    Solid { brep, items: surfaces.into_iter().map(|surface| Item { surface, trim: None }).collect() }
}

#[test]
fn surface_booleans_like_the_js() {
    let o = parse(ORACLE);
    let mut n = 0;
    for case in list(&o["cases"]) {
        let (a, b, op) = (case["a"].as_str().unwrap_or(""), case["b"].as_str().unwrap_or(""), case["op"].as_str().unwrap_or(""));
        let full = a == "wave" && b == "boxA" && op == "union";
        let got = match boolean(&solid_of(&o, a), &solid_of(&o, b), op, 0.05, cc_m3d::nurbs_ssi::EDGE_TOL) {
            Ok(SbOut::Empty) => json!({ "empty": true }),
            Ok(SbOut::Done(r)) => {
                let st = r.stats;
                json!({ "ok": {
                    "brep": brep_out(&r.brep, full),
                    "items": r.items.iter().map(|it| json!({ "surface": sum_s(&it.surface), "trim": it.trim.as_ref().map(trim_json).unwrap_or(Value::Null) })).collect::<Vec<_>>(),
                    "from": r.from.iter().map(|f| json!({ "solid": f.0, "face": f.1 })).collect::<Vec<_>>(),
                    "same": r.same,
                    "stats": { "pairs": st.pairs, "curves": st.curves, "pieces": st.pieces, "fitted": st.fitted, "exactEdges": st.exact_edges, "dev": st.dev, "rays": st.rays },
                } })
            }
            Err(e) => json!({ "err": e.why, "vars": vars_json(&e) }),
        };
        let mut got = got;
        let want = json!({ "ok": case["ok"], "err": case["err"], "vars": case["vars"], "empty": case["empty"] });
        if let Some(m) = got.as_object_mut() {
            for k in ["ok", "err", "vars", "empty"] {
                m.entry(k).or_insert(Value::Null);
            }
        }
        same(&format!("{a} {op} {b}"), &got, &want);
        n += 1;
    }
    assert_eq!(n, 12);
}
