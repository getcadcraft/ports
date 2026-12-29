//! splarcs.rs (splarcs.js) and spline_cmd.rs (spline-cmd.js; CadCraft 0.17.0) against the JavaScript. `tests/data/spline_cmd_oracle.json`
//! was made by `CC_APP=<0.17.0 app folder> node spline_cmd_oracle.mjs > spline_cmd_oracle.json` (eleven splines, fit / CV / closed /
//! weighted / tiny / huge / straight, arcs at four tolerances, biarcs, distances, polyline conversions of splines, nine polylines).
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use cc_cad::entity::Obj;
use cc_cad_geom::splarcs::*;
use cc_cad_geom::spline_cmd::*;
use cc_geom::P2;
use serde_json::Value;

const ORACLE: &str = include_str!("data/spline_cmd_oracle.json");

fn same(a: &Value, b: &Value, path: &str) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap(), y.as_f64().unwrap());
            assert!(x == y || (x - y).abs() <= 1e-9 * (1.0 + x.abs().max(y.abs())), "{path}: {x} vs {y}");
        }
        (Value::Array(x), Value::Array(y)) => {
            assert_eq!(x.len(), y.len(), "{path}: length\n got  {a}\n want {b}");
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                same(p, q, &format!("{path}[{i}]"));
            }
        }
        (Value::Object(x), Value::Object(y)) => {
            let mut kx: Vec<&String> = x.keys().collect();
            let mut ky: Vec<&String> = y.keys().collect();
            kx.sort();
            ky.sort();
            assert_eq!(kx, ky, "{path}: keys\n got  {a}\n want {b}");
            for (k, p) in x {
                same(p, &y[k], &format!("{path}.{k}"));
            }
        }
        (Value::Null, Value::String(y)) if y == "NaN" => {}
        _ => assert_eq!(a, b, "{path}"),
    }
}
fn oracle() -> Value {
    serde_json::from_str(ORACLE).unwrap()
}
fn obj(v: &Value) -> Obj {
    v.as_object().unwrap().clone()
}
fn p2(v: &Value) -> P2 {
    P2::new(v["x"].as_f64().unwrap(), v["y"].as_f64().unwrap())
}
fn arr(p: [f64; 2]) -> P2 {
    P2::new(p[0], p[1])
}
fn pair(v: &Value) -> P2 {
    P2::new(v[0].as_f64().unwrap(), v[1].as_f64().unwrap())
}
fn seg_json(s: &ArcSeg) -> Value {
    serde_json::json!({ "a": { "x": s.a.x, "y": s.a.y }, "b": { "x": s.b.x, "y": s.b.y }, "bulge": s.bulge })
}
fn pt_json(p: &PlinePt) -> Value {
    serde_json::json!({ "x": p.x, "y": p.y, "b": p.b })
}
fn sm_json(a: &[Value]) -> Value {
    let (mut sx, mut sb) = (0.0, 0.0);
    for q in a {
        let (qx, qy) = match q.get("a") {
            Some(a) => (a["x"].as_f64().unwrap(), a["y"].as_f64().unwrap()),
            None => (q["x"].as_f64().unwrap(), q["y"].as_f64().unwrap()),
        };
        sx += qx + qy * 3.0;
        let b = q.get("b").filter(|b| b.is_number()).or_else(|| q.get("bulge")).and_then(Value::as_f64).unwrap_or(0.0);
        sb += b * (1.0 + qx * 0.01);
    }
    serde_json::json!({ "n": a.len(), "first": a.first().cloned().unwrap_or(Value::Null), "last": a.last().cloned().unwrap_or(Value::Null), "sx": sx, "sb": sb })
}

#[test]
fn arcs_of_splines() {
    let o = oracle();
    let splines: Vec<(String, Obj)> = o["splines"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|s| s["e"].is_object())
        .map(|s| (s["name"].as_str().unwrap().to_string(), obj(&s["e"])))
        .collect();
    let mut n = 0;
    for w in o["arcs"].as_array().unwrap() {
        let name = w["name"].as_str().unwrap();
        if name == "invalid" {
            let r = spline_to_arcs(&obj(&serde_json::json!({ "type": "spline", "degree": 3, "ctrl": [], "knots": [] })), 0.0, 16.0);
            assert!(r.segs.is_empty() && !r.at_limit && r.tol == 0.0);
            continue;
        }
        let e = &splines.iter().find(|s| s.0 == name).unwrap().1;
        if let Some(d) = w.get("defaultTol") {
            same(&Value::from(default_tol(e)), d, name);
            continue;
        }
        let tol = w["tol"].as_f64().unwrap();
        if let Some(depth) = w.get("depth") {
            let r = spline_to_arcs(e, tol, depth.as_f64().unwrap());
            let got: Vec<Value> = r.segs.iter().map(seg_json).collect();
            same(&Value::Array(got), &w["segs"], &format!("{name} depth"));
            assert_eq!(r.at_limit, w["atLimit"].as_bool().unwrap(), "{name} atLimit");
            continue;
        }
        let r = spline_to_arcs(e, tol, 16.0);
        let tag = format!("{name} tol {tol}");
        assert_eq!(r.closed, w["closed"].as_bool().unwrap(), "{tag}");
        assert_eq!(r.at_limit, w["atLimit"].as_bool().unwrap(), "{tag}");
        same(&Value::from(r.tol), &w["rtol"], &tag);
        let segs: Vec<Value> = r.segs.iter().map(seg_json).collect();
        if !w["segs"].is_null() {
            same(&Value::Array(segs.clone()), &w["segs"], &tag);
        }
        same(&sm_json(&segs), &w["segsSum"], &format!("{tag} sum"));
        let pts: Vec<Value> = segs_to_pts(&r.segs, r.closed).iter().map(pt_json).collect();
        if !w["pts"].is_null() {
            same(&Value::Array(pts.clone()), &w["pts"], &tag);
        }
        same(&sm_json(&pts), &w["ptsSum"], &format!("{tag} ptsSum"));
        let open: Vec<Value> = segs_to_pts(&r.segs, false).iter().map(pt_json).collect();
        same(&sm_json(&open), &w["ptsOpen"], &format!("{tag} open"));
        if r.segs.len() < 400 {
            let d = deviation(e, &r.segs);
            same(
                &serde_json::json!({ "max": d.max, "curveToArcs": d.curve_to_arcs, "arcsToCurve": d.arcs_to_curve }),
                &w["dev"],
                &format!("{tag} dev"),
            );
        } else {
            assert!(w["dev"].is_null());
        }
        let tans: Vec<Value> = r
            .segs
            .iter()
            .take(5)
            .map(|s| {
                let (a, b) = seg_tangents(s);
                serde_json::json!({ "start": { "x": a.x, "y": a.y }, "end": { "x": b.x, "y": b.y } })
            })
            .collect();
        same(&Value::Array(tans), &w["tan"], &format!("{tag} tan"));
        n += 1;
    }
    assert!(n >= 30);
}

#[test]
fn biarcs_and_distances() {
    let o = oracle();
    for w in o["biarc"].as_array().unwrap() {
        let r = biarc(pair(&w["p0"]), pair(&w["t0"]), pair(&w["p1"]), pair(&w["t1"]));
        match (&w["r"], r) {
            (Value::Null, None) => {}
            (Value::Array(want), Some(got)) => {
                let g: Vec<Value> = got.iter().map(seg_json).collect();
                same(&Value::Array(g), &Value::Array(want.clone()), &format!("{w}"));
            }
            (a, b) => panic!("{w}: {a} vs {b:?}"),
        }
    }
    for w in o["dist"].as_array().unwrap() {
        let p = pair(&w["p"]);
        let (a, b) = if w.get("a").is_some() { (pair(&w["a"]), pair(&w["b"])) } else { (arr([0.0, 0.0]), arr([10.0, 0.0])) };
        same(&Value::from(dist_to_seg(p, a, b, w["bulge"].as_f64().unwrap())), &w["r"], &format!("{w}"));
    }
}

#[test]
fn spline_to_polyline_vertices() {
    let o = oracle();
    let splines: Vec<(String, Obj)> = o["splines"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|s| s["e"].is_object())
        .map(|s| (s["name"].as_str().unwrap().to_string(), obj(&s["e"])))
        .collect();
    for w in o["convertPts"].as_array().unwrap() {
        let e = &splines.iter().find(|s| s.0 == w["name"].as_str().unwrap()).unwrap().1;
        let h = &w["how"];
        let how = ConvertHow {
            mode: h["mode"].as_u64().unwrap() as u8,
            precision: h.get("precision").and_then(Value::as_f64).unwrap_or(f64::NAN),
            tol: h.get("tol").and_then(Value::as_f64).unwrap_or(0.0),
        };
        let got: Vec<Value> = convert_pts(e, how).iter().map(pt_json).collect();
        same(&Value::Array(got), &w["r"], &format!("{} {h}", w["name"]));
    }
}

#[test]
fn polylines_curves_reverse() {
    let o = oracle();
    let polys: Vec<Obj> = o["polys"].as_array().unwrap().iter().map(obj).collect();
    for (i, e) in polys.iter().enumerate() {
        same(&Value::Object(decurve_poly(e)), &o["decurve"][i], &format!("decurve {i}"));
        same(&Value::Object(reverse_poly(e)), &o["reverse"][i], &format!("reverse {i}"));
        let v: Vec<Value> = poly_vertices(e).iter().map(|p| serde_json::json!({ "x": p.x, "y": p.y })).collect();
        same(&Value::Array(v), &o["vertices"][i], &format!("vertices {i}"));
    }
    let mut k = 0;
    for e in &polys {
        for kind in ["fit", "cubic", "quad"] {
            let w = &o["curve"][k];
            k += 1;
            let c = curve_poly(e, kind, 8.0);
            same(&Value::Object(c.clone()), &w["r"], &format!("curve {kind}"));
            same(&Value::Object(decurve_poly(&c)), &w["back"], &format!("curve back {kind}"));
            same(&Value::Object(reverse_poly(&c)), &w["rev"], &format!("curve rev {kind}"));
            let n3 = curve_poly(e, kind, 3.0).get("pts").and_then(Value::as_array).map_or(0, Vec::len);
            same(&Value::from(n3), &w["per3"], "per3");
        }
    }
    assert_eq!(k, o["curve"].as_array().unwrap().len());
}

#[test]
fn to_poly_and_small_helpers() {
    let o = oracle();
    for w in o["toPoly"].as_array().unwrap() {
        let e = obj(&w["e"]);
        let how = match &w["how"] {
            Value::Null => ConvertHow::default(),
            h => ConvertHow {
                mode: h["mode"].as_u64().unwrap() as u8,
                precision: h["precision"].as_f64().unwrap(),
                tol: h.get("tol").and_then(Value::as_f64).unwrap_or(0.0),
            },
        };
        let got = to_poly(&e, how).map_or(Value::Null, Value::Object);
        same(&got, &w["r"], &format!("{}", w["e"]));
    }
    for w in o["nearest"].as_array().unwrap() {
        let l: Vec<P2> = w["l"].as_array().unwrap().iter().map(p2).collect();
        assert_eq!(nearest(&l, p2(&w["p"])), w["r"].as_i64().unwrap());
    }
    for w in o["unit"].as_array().unwrap() {
        let got = unit(P2::new(w["x"].as_f64().unwrap(), w["y"].as_f64().unwrap()))
            .map_or(Value::Null, |p| serde_json::json!({ "x": p.x, "y": p.y }));
        same(&got, &w["r"], &format!("{w}"));
    }
    for w in o["fmt"].as_array().unwrap() {
        let x = match &w["x"] {
            Value::String(s) if s == "NaN" => f64::NAN,
            Value::String(_) => f64::INFINITY,
            v => v.as_f64().unwrap(),
        };
        assert_eq!(fmt_num(x), w["r"].as_str().unwrap(), "{w}");
    }
}
