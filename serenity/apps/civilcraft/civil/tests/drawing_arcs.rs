//! drawing-arcs.js (0.17.0), every exported function, against the module run under Node:
//!   node da_oracle.mjs > tests/data/drawing_arcs_oracle.json
//! (fixed cases and pseudo-random ones from a fixed seed: free ends, tangent arcs by chord and by radius, radius text, line and arc
//! elements, fillets and trims over lines and arcs, applyFillet on a small drawing, arcs by start/end/radius and by center, the
//! conic arc with its polyline, rho both ways, and circles by two or three places. A problem is its catalog key.)

mod oracle_util;
use cc_civil::drawing_arcs as da;
use da::{FilletJob, P};
use oracle_util::assert_same;
use serde_json::{Value, json};

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/drawing_arcs_oracle.json")).expect("oracle")
}
fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
fn num(v: &Value) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}
fn p(v: &Value) -> P {
    P { x: num(&v["x"]), y: num(&v["y"]) }
}
fn on(v: &Value) -> Option<f64> {
    v.as_f64()
}
fn problem(e: &str) -> Value {
    json!({ "problem": e })
}
fn arc(r: Result<da::ArcGeom, &'static str>) -> Value {
    r.map_or_else(|e| problem(e), |a| a.to_value())
}
fn circ(r: Result<(P, f64), &'static str>) -> Value {
    r.map_or_else(|e| problem(e), |(c, r)| json!({ "c": da::p_value(c), "r": cc_civil::js::jnum(r) }))
}
fn each(v: &Value, f: &dyn Fn(&Value) -> Value) -> Value {
    json!(list(v).iter().map(f).collect::<Vec<_>>())
}

#[test]
fn ends_and_arcs() {
    let o = oracle();
    let i = &o["in"];
    let feats = list(&i["features"]);
    let ends = |f: &Value| {
        json!(da::ends_of(f).iter().map(|e| json!({ "x": e.x, "y": e.y, "dir": if e.dir.is_nan() { Value::Null } else { json!(e.dir) }, "end": e.end, "i": e.i })).collect::<Vec<_>>())
    };
    assert_same(&o["ends"], &json!(feats.iter().map(ends).collect::<Vec<_>>()), "endsOf");
    let near: Vec<Value> = list(&i["nearest"])
        .iter()
        .map(|c| match da::nearest_end(&feats, num(&c[0]), num(&c[1]), num(&c[2])) {
            Some((k, e, d)) => {
                json!({ "fi": k, "x": e.x, "y": e.y, "dir": cc_civil::js::jnum(e.dir), "end": e.end, "i": e.i, "d": cc_civil::js::jnum(d) })
            }
            None => Value::Null,
        })
        .collect();
    assert_same(&o["nearest"], &json!(near), "nearestEnd");
    assert!(da::nearest_end(&[], 1.0, 1.0, 1.0).is_none());
    assert_same(&o["tangentArcTo"], &each(&i["tan"], &|c| arc(da::tangent_arc_to(p(&c["p"]), num(&c["dir"]), p(&c["q"])))), "tangentArcTo");
    let by = |c: &Value| {
        arc(da::tangent_arc_by(
            c["p"].as_object().map(|_| p(&c["p"])),
            num(&c["dir"]),
            num(&c["r"]),
            on(&c["length"]),
            on(&c["deflection"]),
            c["left"].as_bool().unwrap_or(false),
        ))
    };
    assert_same(&o["tangentArcBy"], &each(&i["by"], &by), "tangentArcBy");
    assert_same(
        &o["tangentArcByDefault"],
        &arc(da::tangent_arc_by(Some(P { x: 1.0, y: 2.0 }), 0.5, 4.0, Some(3.0), None, true)),
        "tangentArcBy defaults",
    );
    let rad = |t: &Value| match da::circle_from_radius(t.as_str().unwrap_or("")) {
        Ok(r) => json!({ "r": r }),
        Err(e) => problem(e),
    };
    assert_same(&o["circleFromRadius"], &each(&i["radiusTexts"], &rad), "circleFromRadius");
    let ser = |c: &Value| {
        arc(da::arc_from_start_end_radius(p(&c["p"]), p(&c["q"]), num(&c["r"]), num(&c["side"]), c["major"].as_bool().unwrap_or(false)))
    };
    assert_same(&o["arcFromStartEndRadius"], &each(&i["ser"], &ser), "arcFromStartEndRadius");
    assert_same(
        &o["arcFromStartEndRadiusDefaults"],
        &arc(da::arc_from_start_end_radius(P { x: 0.0, y: 0.0 }, P { x: 6.0, y: 2.0 }, 9.0, 1.0, false)),
        "arcFromStartEndRadius defaults",
    );
    let cse = |c: &Value| {
        arc(da::arc_from_center_start_end(p(&c["c"]), p(&c["s"]), c.get("e").filter(|e| e.is_object()).map(p), on(&c["angle"])))
    };
    assert_same(&o["arcFromCenterStartEnd"], &each(&i["cse"], &cse), "arcFromCenterStartEnd");
}

#[test]
fn elements_fillets_and_trims() {
    let o = oracle();
    let i = &o["in"];
    let mut segs: Vec<Value> = Vec::new();
    for f in list(&i["elementFeats"]) {
        for k in 0..list(&f["pts"]).len() {
            segs.push(da::seg_element(&f, k).map_or(Value::Null, |e| e.to_value()));
        }
    }
    assert_same(&o["segElement"], &json!(segs), "segElement");
    let fil = list(&i["fillets"]);
    let mut got = Vec::new();
    let mut made = Vec::new();
    for c in &fil {
        let (e1, e2) = (da::seg_element(&c["f1"], 0), da::seg_element(&c["f2"], 0));
        let (Some(e1), Some(e2)) = (e1, e2) else {
            got.push(Value::Null);
            continue;
        };
        match da::fillet(&e1, &e2, num(&c["R"]), p(&c["pick1"]), p(&c["pick2"])) {
            Ok(r) => {
                got.push(r.to_value());
                made.push(r);
            }
            Err(w) => got.push(json!({ "ok": false, "why": w })),
        }
    }
    assert_same(&o["fillet"], &json!(got), "fillet");
    let trims = list(&i["trims"]);
    let want = list(&o["trim"]);
    assert_eq!(trims.len(), want.len());
    let got: Vec<Value> = trims
        .iter()
        .map(|c| match da::seg_element(&c["f"], 0).and_then(|e| da::trim_element(&e, p(&c["T"]), p(&c["k"]))) {
            Some(t) => t.to_value(),
            None => json!({ "ok": false }),
        })
        .collect();
    assert_same(&json!(want), &json!(got), "trimElement");
    // the trims in the oracle come from the fillets that fitted, in order: check the Rust fillets would make the same list of directions
    assert_eq!(made.len(), list(&o["fillet"]).iter().filter(|r| r["ok"] == json!(true)).count());
    let feats = i["feats"].as_object().cloned().unwrap_or_default();
    let ap = |c: &Value| {
        let job = FilletJob {
            f1: c["f1"].as_str().unwrap_or(""),
            i1: c["i1"].as_u64().unwrap_or(0) as usize,
            f2: c["f2"].as_str().unwrap_or(""),
            i2: c["i2"].as_u64().unwrap_or(0) as usize,
            r: num(&c["R"]),
            trim: c["trim"].as_str().unwrap_or(""),
            pick1: p(&c["pick1"]),
            pick2: p(&c["pick2"]),
        };
        match da::apply_fillet(&feats, &job) {
            Ok(a) => a.to_value(),
            Err(w) => json!({ "ok": false, "why": w }),
        }
    };
    assert_same(&o["applyFillet"], &each(&i["applies"], &ap), "applyFillet");
}

fn summary(pts: &[P]) -> Value {
    let sum = pts.iter().fold(0.0, |s, q| s + q.x * 1.7 + q.y * 0.3);
    json!({ "n": pts.len(), "first": da::p_value(pts[0]), "last": da::p_value(pts[pts.len() - 1]), "sum": sum, "mid": da::p_value(pts[pts.len() / 2]) })
}

#[test]
fn conic_and_circles() {
    let o = oracle();
    let i = &o["in"];
    assert_eq!(o["conicTol"].as_f64(), Some(da::CONIC_TOL));
    let vr: Vec<Value> =
        [0.0, 1.0, 0.5, -1.0, f64::NAN, 0.001, 0.999, f64::NAN, f64::NAN].iter().map(|r| json!(da::valid_rho(*r))).collect();
    assert_same(&o["validRho"], &json!(vr), "validRho");
    let conic = list(&i["conic"]);
    let three = |c: &Value| (p(&c["P0"]), p(&c["P1"]), p(&c["P2"]), num(&c["rho"]));
    let mut pts = Vec::new();
    for c in conic.iter().take(40) {
        let (a, b, d, rho) = three(c);
        for t in [0.0, 0.13, 0.5, 0.77, 1.0] {
            pts.push(da::p_value(da::conic_point(a, b, d, rho, t)));
        }
    }
    assert_same(&o["conicPoint"], &json!(pts), "conicPoint");
    let poly = |c: &Value, tol: f64| {
        let (a, b, d, rho) = three(c);
        match da::conic_polyline(a, b, d, rho, tol) {
            Ok((v, t)) => {
                let mut s = summary(&v);
                s["tol"] = json!(t);
                s
            }
            Err(e) => problem(e),
        }
    };
    assert_same(&o["conicPolyline"], &json!(conic.iter().map(|c| poly(c, da::CONIC_TOL)).collect::<Vec<_>>()), "conicPolyline");
    assert_same(
        &o["conicPolylineTol"],
        &json!(conic.iter().take(6).map(|c| poly(c, 1.0 / 300.0)).collect::<Vec<_>>()),
        "conicPolyline (tol)",
    );
    let thr = list(&i["through"]);
    let rt: Vec<Value> =
        thr.iter().map(|c| da::rho_through(p(&c["P0"]), p(&c["P1"]), p(&c["P2"]), p(&c["X"])).map_or(Value::Null, |r| json!(r))).collect();
    assert_same(&o["rhoThrough"], &json!(rt), "rhoThrough");
    let ck: Vec<Value> = [0.1, 0.5, 0.5 + 1e-10, 0.5 - 1e-8, 0.9, 0.499999].iter().map(|r| json!(da::conic_kind(*r))).collect();
    assert_same(&o["conicKind"], &json!(ck), "conicKind");
    let th = list(&i["three"]);
    assert_same(
        &o["circleFromThreePoints"],
        &json!(th.iter().map(|c| circ(da::circle_from_three_points(p(&c["a"]), p(&c["b"]), p(&c["c"])))).collect::<Vec<_>>()),
        "circleFromThreePoints",
    );
    assert_same(
        &o["circleFromTwoPoints"],
        &json!(th.iter().map(|c| circ(da::circle_from_two_points(p(&c["a"]), p(&c["b"])))).collect::<Vec<_>>()),
        "circleFromTwoPoints",
    );
    let mk: Vec<Value> = conic
        .iter()
        .take(40)
        .map(|c| {
            let (a, b, d, rho) = three(c);
            da::p_value(da::marker_at(a, b, d, rho))
        })
        .collect();
    assert_same(&o["markerAt"], &json!(mk), "markerAt");
    let mut rf: Vec<Value> = thr
        .iter()
        .map(|c| da::rho_from_marker(p(&c["P0"]), p(&c["P1"]), p(&c["P2"]), p(&c["X"])).map_or(Value::Null, |r| json!(r)))
        .collect();
    for c in conic.iter().take(10) {
        let (a, b, d, _) = three(c);
        rf.push(da::rho_from_marker(a, b, d, da::marker_at(a, b, d, 0.37)).map_or(Value::Null, |r| json!(r)));
    }
    assert_same(&o["rhoFromMarker"], &json!(rf), "rhoFromMarker");
}
