//! earthwork.js (0.17.0), every exported function, against the module run under Node:
//!   node ew_oracle.mjs > tests/data/earthwork_oracle.json
//! (a made-up ground with a hole, polygons and cell sizes, flat and tilted designs, every option of the balancer, the tilt search
//! and the haul plan, and 23 random transport problems; large lists are compared by their count, a weighted sum, first and last.)

mod oracle_util;
use cc_civil::earthwork as ew;
use cc_civil::js;
use ew::{Cell, PlaneOpts};
use oracle_util::assert_same;
use serde_json::{Value, json};

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/earthwork_oracle.json")).expect("oracle")
}
fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
fn num(v: &Value) -> f64 {
    js::number(Some(v))
}
fn opt(v: Option<&Value>) -> Option<f64> {
    v.filter(|v| !v.is_null()).map(num)
}
fn ground(x: f64, y: f64) -> Option<f64> {
    if x > 90.0 && y > 60.0 { None } else { Some(50.0 + 3.0 * (x / 20.0).sin() + 2.0 * (y / 15.0).cos() + 0.05 * x) }
}
fn poly(v: &Value) -> Vec<(f64, f64)> {
    list(v).iter().map(|p| (num(&p["x"]), num(&p["y"]))).collect()
}
fn null_nan(v: Value) -> Value {
    match v {
        Value::String(s) if s == "$NaN" => Value::Null,
        Value::Array(a) => Value::Array(a.into_iter().map(null_nan).collect()),
        Value::Object(m) => Value::Object(m.into_iter().map(|(k, v)| (k, null_nan(v))).collect()),
        v => v,
    }
}
fn flat(_: f64, _: f64, z0: f64) -> f64 {
    z0
}
fn design(g: &(f64, f64)) -> Box<dyn Fn(f64, f64, f64) -> f64> {
    if g.0 == 0.0 && g.1 == 0.0 { Box::new(flat) } else { Box::new(ew::plane_of(50.0, 40.0, g.0, g.1)) }
}
fn sets(o: &Value) -> Vec<Vec<Cell>> {
    let p = &o["in"]["polys"];
    [(0, Some(4.0)), (1, Some(3.0)), (2, None), (3, Some(5.0))]
        .iter()
        .map(|(i, c)| ew::cells_inside(&ground, &poly(&p[*i]), *c).0)
        .collect()
}
fn opts_of(o: &Value) -> (f64, f64) {
    (opt(o.get("area")).unwrap_or(1.0), opt(o.get("factor")).unwrap_or(1.0))
}

#[test]
fn cells_and_volumes() {
    let o = oracle();
    let i = &o["in"];
    let mut got = Vec::new();
    for p in list(&i["polys"]) {
        for c in list(&i["cells"]) {
            let (cells, size) = ew::cells_inside(&ground, &poly(&p), opt(Some(&c)));
            let sum = cells.iter().fold(0.0, |s, p| s + p.x * 1.7 + p.y * 0.3 + p.zg * 0.11);
            got.push(json!({ "n": cells.len(), "cell": js::jnum(size), "sum": sum, "first": cells.first().map_or(Value::Null, |c| c.to_value()), "last": cells.last().map_or(Value::Null, |c| c.to_value()) }));
        }
    }
    assert_same(&o["cellsInside"], &null_nan(json!(got)), "cellsInside");
    let (cells, size) = ew::cells_inside(&ground, &poly(&i["polys"][0]), None);
    assert_same(&o["cellsInsideDefault"], &json!({ "n": cells.len(), "cell": size }), "cellsInside default");
    assert_same(
        &o["planeOf"],
        &json!([
            ew::plane_of(0.0, 0.0, 0.0, 0.0)(3.0, 4.0, 10.0),
            ew::plane_of(1.0, 2.0, 0.1, 0.2)(3.0, 4.0, 10.0),
            ew::plane_of(5.0, 0.0, 0.0, 0.0)(0.0, 0.0, 1.0)
        ]),
        "planeOf",
    );
    let ss = sets(&o);
    let designs: Vec<_> = list(&i["designs"]).iter().map(|d| design(&(num(&d[0]), num(&d[1])))).collect();
    let (mut vols, mut bal) = (Vec::new(), Vec::new());
    for c in &ss {
        for d in &designs {
            for z0 in list(&i["z0s"]) {
                for op in list(&i["opts"]) {
                    let (a, f) = opts_of(&op);
                    let v = ew::volumes(c, d.as_ref(), num(&z0), a, f);
                    vols.push(json!({ "cut": v.cut, "fill": v.fill, "usable": v.usable, "net": v.net }));
                }
            }
            for op in list(&i["opts"]) {
                let (a, f) = opts_of(&op);
                bal.push(ew::balance_level(c, d.as_ref(), a, f, None, None).to_value());
            }
        }
    }
    assert_same(&o["volumes"], &json!(vols), "volumes");
    assert_same(&o["balance"], &json!(bal), "balanceLevel");
    let b = |c: &[Cell], a: f64, lo: Option<f64>, hi: Option<f64>| ew::balance_level(c, &flat, a, 1.0, lo, hi).to_value();
    assert_same(
        &o["balanceLimits"],
        &json!([
            b(&ss[0], 16.0, Some(40.0), Some(60.0)),
            b(&ss[0], 1.0, Some(40.0), None),
            b(&[], 1.0, None, None),
            b(&ss[0], 1.0, Some(55.0), Some(60.0))
        ]),
        "balanceLevel limits",
    );
}

#[test]
fn planes_and_haul() {
    let o = oracle();
    let i = &o["in"];
    let ss = sets(&o);
    let mut got = Vec::new();
    for c in &ss {
        for op in list(&i["planeOpts"]) {
            let d = PlaneOpts::default();
            let po = PlaneOpts {
                area: opt(op.get("area")).unwrap_or(d.area),
                factor: opt(op.get("factor")).unwrap_or(d.factor),
                max_grade: opt(op.get("maxGrade")).unwrap_or(d.max_grade),
                steps: opt(op.get("steps")).map_or(d.steps, |s| s as i64),
                cx: opt(op.get("cx")),
                cy: opt(op.get("cy")),
                min_grade: opt(op.get("minGrade")).unwrap_or(d.min_grade),
            };
            got.push(ew::best_plane(c, &po).map_or(Value::Null, ew::Plane::to_value));
        }
    }
    assert_same(&o["bestPlane"], &json!(got), "bestPlane");
    assert_same(
        &o["bestPlaneDefault"],
        &ew::best_plane(&ss[1], &PlaneOpts::default()).map_or(Value::Null, ew::Plane::to_value),
        "bestPlane defaults",
    );
    assert!(o["bestPlaneEmpty"].is_null() && ew::best_plane(&[], &PlaneOpts::default()).is_none());
    let designs: Vec<_> = list(&i["designs"]).iter().map(|d| design(&(num(&d[0]), num(&d[1])))).collect();
    let mut got = Vec::new();
    for c in &ss {
        for dz in list(&i["haulDi"]) {
            for op in list(&i["haulOpts"]) {
                let (a, f) = opts_of(&op);
                let h = ew::haul_plan(
                    c,
                    designs[dz[0].as_u64().unwrap_or(0) as usize].as_ref(),
                    num(&dz[1]),
                    a,
                    f,
                    opt(op.get("blocks")).unwrap_or(60.0),
                    opt(op.get("offsite")),
                );
                let mut v = h.to_value();
                if h.flows.len() > 30 {
                    let (first, last) = (v["flows"][0].clone(), v["flows"][h.flows.len() - 1].clone());
                    v["flows"] = json!({ "n": h.flows.len(), "sumVol": h.flows.iter().fold(0.0, |s, f| s + f.vol), "sumDist": h.flows.iter().fold(0.0, |s, f| s + f.dist * 1.3 + f.from.0), "first": first, "last": last });
                }
                got.push(v);
            }
        }
    }
    assert_same(&o["haulPlan"], &json!(got), "haulPlan");
    let got: Vec<Value> = list(&i["transports"])
        .iter()
        .map(|t| {
            let (sup, dem): (Vec<f64>, Vec<f64>) =
                (list(&t["supply"]).iter().map(num).collect(), list(&t["demand"]).iter().map(num).collect());
            let cost: Vec<Vec<f64>> = list(&t["cost"]).iter().map(|r| list(r).iter().map(num).collect()).collect();
            let (flows, flow) = ew::transport(&sup, &dem, &cost);
            json!({ "flows": flows.iter().map(|(a, b, v)| json!({ "i": a, "j": b, "vol": v })).collect::<Vec<_>>(), "flow": flow })
        })
        .collect();
    assert_same(&o["transport"], &json!(got), "transport");
}
