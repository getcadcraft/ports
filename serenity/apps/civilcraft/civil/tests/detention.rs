//! detention.js (0.17.0) against the module run under Node. Expected values are the JavaScript's own:
//!   node det_oracle.mjs > tests/data/detention_oracle.json
//! (curve-number runoff; SCS and rational hydrographs; stage-storage from tables and slopes; storage from the ground;
//! every outlet kind at eleven levels; storage-outflow routing; routing through a pond with a start level, an overtopped
//! pond, a dry one and a drowned outlet; the orifice that meets a target, too small, larger-ok; the checks; pond defaults,
//! cleaning of dirty ponds, and whole runs in metres and feet with the uniform and the IDF storm). The file holds the inputs.

mod oracle_util;
use cc_civil::detention as dt;
use oracle_util::assert_same;
use serde_json::{Value, json};

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/detention_oracle.json")).expect("oracle")
}
fn f64s(v: &Value) -> Vec<f64> {
    v.as_array().map(|a| a.iter().map(|x| x.as_f64().unwrap_or(f64::NAN)).collect()).unwrap_or_default()
}
fn rows_json(r: &[dt::Row]) -> Value {
    Value::Array(r.iter().map(dt::Row::to_json).collect())
}
fn devs(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
fn ground(x: f64, y: f64) -> Option<f64> {
    if x > 90.0 { None } else { Some(100.0 + ((x - 50.0).powi(2) + (y - 50.0).powi(2)) / 500.0) }
}
fn summ(a: Vec<dt::Row>) -> Value {
    if a.len() > 30 {
        json!({"n": a.len(), "first": a[0].to_json(), "last": a[a.len() - 1].to_json(), "sum": a.iter().fold(0.0, |s, r| s + r.storage + r.area)})
    } else {
        rows_json(&a)
    }
}

#[test]
fn runoff_and_storage() {
    let o = oracle();
    let ro: Vec<f64> =
        [(0.0, 80.0), (10.0, 80.0), (50.0, 80.0), (100.0, 80.0), (100.0, 0.0), (100.0, 101.0), (100.0, 100.0), (30.0, 55.5), (250.0, 98.0)]
            .iter()
            .map(|(p, c)| dt::runoff_depth(*p, *c))
            .collect();
    assert_same(&o["runoff"], &json!(ro), "runoff");
    let steps = vec![(0.0, 20.0), (15.0, 60.0), (30.0, 40.0), (45.0, 5.0)];
    let scs = json!([
        dt::scs_hydrograph(50000.0, 80.0, 20.0, &dt::Rain::Const(75.0), 60.0, 5.0, None).to_json(),
        dt::scs_hydrograph(120000.0, 70.0, 45.0, &dt::Rain::Steps(steps), 60.0, 10.0, Some(120.0)).to_json(),
        dt::scs_hydrograph(1000.0, 98.0, 5.0, &dt::Rain::Const(100.0), 10.0, 1.0, None).to_json(),
        dt::scs_hydrograph(1000.0, 30.0, 5.0, &dt::Rain::Const(10.0), 10.0, 1.0, None).to_json(),
    ]);
    assert_same(&o["scs"], &scs, "scs");
    assert_same(
        &o["rat"],
        &json!([
            dt::rational_hydrograph(0.7, 20000.0, 80.0, 15.0, 30.0, 5.0).to_json(),
            dt::rational_hydrograph(0.5, 5000.0, 120.0, 10.0, 5.0, 2.0).to_json()
        ]),
        "rational",
    );
    let rows = json!({"kind": "table", "rows": o["in"]["rows"]});
    let slopes = json!({"kind": "slopes", "bottom": 100, "area0": 600, "perimeter0": 100, "side": 3, "top": 104, "step": 0.5});
    let ss = json!([
        rows_json(&dt::stage_storage(&rows)),
        rows_json(&dt::stage_storage(&slopes)),
        rows_json(&dt::stage_storage(&json!({"kind": "slopes", "bottom": 10, "area0": 100, "perimeter0": 40, "top": 12}))),
        rows_json(&dt::stage_storage(
            &json!({"kind": "slopes", "bottom": 10, "area0": 100, "perimeter0": 40, "side": 0, "top": 11, "step": 0.3})
        )),
        rows_json(&dt::stage_storage(&json!({"kind": "table"}))),
        rows_json(&dt::stage_storage(&json!({"kind": "table", "rows": [{"z": 1, "area": 5}]}))),
    ]);
    assert_same(&o["ss"], &ss, "stage storage");
    let poly: Vec<(f64, f64)> = o["in"]["poly"]
        .as_array()
        .map(|a| a.iter().map(|p| (p["x"].as_f64().unwrap_or(0.0), p["y"].as_f64().unwrap_or(0.0))).collect())
        .unwrap_or_default();
    let flat = |_: f64, _: f64| Some(5.0);
    let none = |_: f64, _: f64| None;
    let gs = json!([
        summ(dt::ground_storage(&ground, &poly, None, None, None, Some(5.0))),
        summ(dt::ground_storage(&ground, &poly, Some(100.0), Some(103.0), Some(0.5), Some(8.0))),
        summ(dt::ground_storage(&ground, &poly, None, None, None, None)),
        summ(dt::ground_storage(&none, &poly, None, None, None, None)),
        summ(dt::ground_storage(&ground, &[(0.0, 0.0), (1.0, 0.0)], None, None, None, None)),
        summ(dt::ground_storage(&flat, &poly, Some(5.0), Some(6.0), None, Some(20.0))),
    ]);
    assert_same(&o["gs"], &gs, "ground storage");
}

#[test]
fn outlets_and_routing() {
    let o = oracle();
    let ds = devs(&o["in"]["devs"]);
    let zs = [99.0, 100.0, 100.1, 100.5, 101.0, 101.5, 102.0, 102.5, 103.0, 103.5, 104.0];
    let flow: Vec<Vec<f64>> = ds.iter().map(|d| zs.iter().map(|z| dt::outlet_flow(std::slice::from_ref(d), *z)).collect()).collect();
    let flow: Vec<Vec<Value>> = flow.iter().map(|r| r.iter().map(|x| cc_civil::js::jnum(*x)).collect()).collect();
    assert_same(&o["flow"], &json!(flow), "device flow");
    let tab = |d: &[Value], z: &[f64]| Value::Array(dt::outlet_table(d, z).iter().map(|(z, q)| json!({"z": z, "q": q})).collect());
    assert_same(&o["table"], &json!([tab(&ds[..5], &zs), tab(&[], &[1.0, 2.0]), tab(&[], &[3.0])]), "outlet table");
    let inflow = f64s(&o["in"]["inflow"]);
    let dtm = o["in"]["dt"].as_f64().unwrap_or(5.0);
    let st =
        dt::stage_storage(&json!({"kind": "slopes", "bottom": 100, "area0": 600, "perimeter0": 100, "side": 3, "top": 104, "step": 0.5}));
    let dd = vec![json!({"kind": "orifice", "invert": 100, "diameter": 0.15}), json!({"kind": "spillway", "crest": 103, "length": 3})];
    let rt = |i: &[f64], d: f64, s: &[f64], oo: &[f64], s0: f64| {
        let (a, b) = dt::route_table(i, d, s, oo, s0);
        json!({"storage": a, "q": b})
    };
    let w = [0.0, 1.0, 3.0, 2.0, 1.0, 0.0, 0.0, 0.0];
    let (s, oo) = ([0.0, 100.0, 300.0, 800.0], [0.0, 0.2, 0.6, 2.0]);
    assert_same(
        &o["rt"],
        &json!([rt(&w, 10.0, &s, &oo, 0.0), rt(&w, 10.0, &s, &oo, 50.0), rt(&[5.0, 5.0, 5.0], 5.0, &[0.0, 10.0], &[0.0, 1.0], 0.0)]),
        "route table",
    );
    let rp: Vec<dt::Route> = vec![
        dt::route_pond(&inflow, dtm, &st, &dd, None),
        dt::route_pond(&inflow, dtm, &st, &dd, Some(101.0)),
        dt::route_pond(&inflow, dtm, &st, &[json!({"kind": "spillway", "crest": 103.5, "length": 1})], None),
        dt::route_pond(&[0.0, 0.0, 0.0], 5.0, &st, &dd, None),
        dt::route_pond(&[2.0, 4.0, 2.0, 0.0, 0.0, 0.0, 0.0], 5.0, &st, &[json!({"kind": "orifice", "invert": 99, "diameter": 5})], None),
    ];
    assert_same(&o["rp"], &Value::Array(rp.iter().map(dt::Route::to_json).collect()), "route pond");
    let sz = |o: dt::SizeOpts| dt::size_orifice(&inflow, dtm, &st, &o);
    let spill = vec![json!({"kind": "spillway", "crest": 103, "length": 3})];
    let size = json!([
        sz(dt::SizeOpts::new(0.05)),
        sz(dt::SizeOpts { devices: spill, ..dt::SizeOpts::new(0.2) }),
        sz(dt::SizeOpts::new(1e-9)),
        sz(dt::SizeOpts { z0: Some(100.5), base: Some(100.2), cd: 0.7, lo: 0.05, hi: 1.0, ..dt::SizeOpts::new(50.0) }),
        sz(dt::SizeOpts { hi: 0.5, ..dt::SizeOpts::new(0.08) })
    ]);
    assert_same(&o["size"], &size, "size orifice");
    let d0 = dt::CheckOpts::default();
    let chk = json!([
        dt::check_pond(&rp[0], &dt::CheckOpts { top: Some(104.0), target: Some(0.05), ..d0 }),
        dt::check_pond(&rp[2], &dt::CheckOpts { top: Some(100.5), target: Some(0.0001), ..d0 }),
        dt::check_pond(&rp[3], &d0),
        dt::check_pond(&rp[4], &dt::CheckOpts { drawdown_max: 1.0, ..d0 }),
        dt::check_pond(&rp[0], &d0),
        dt::check_pond(&rp[0], &dt::CheckOpts { drawdown_max: 5.0, min_attenuation: 0.99, ..d0 }),
    ]);
    assert_same(&o["chk"], &chk, "checks");
}

#[test]
fn saved_ponds() {
    let o = oracle();
    assert_same(&o["cp"], &json!([dt::pond_defaults("m"), dt::pond_defaults("ft"), dt::pond_defaults("ft")]), "defaults");
    let dirty = o["in"]["dirty"].as_array().cloned().unwrap_or_default();
    let mut clean = Vec::new();
    for u in ["m", "ft"] {
        for d in &dirty {
            clean.push(dt::clean_pond(d, u).unwrap_or(Value::Null));
        }
    }
    assert_same(&o["clean"], &Value::Array(clean), "clean");
    let idf = o["in"]["hydro"]["idf"].clone();
    let idf = Some((idf["a"].as_f64().unwrap_or(0.0), idf["b"].as_f64().unwrap_or(0.0), idf["c"].as_f64().unwrap_or(0.0)));
    let mut runs = Vec::new();
    for u in ["m", "ft"] {
        for d in o["in"]["good"].as_array().cloned().unwrap_or_default() {
            runs.push(dt::run_pond(&d, u, idf).unwrap_or(Value::Null));
            runs.push(dt::run_pond(&d, u, None).unwrap_or(Value::Null));
        }
    }
    runs.push(dt::run_pond(&Value::Null, "m", None).unwrap_or(Value::Null));
    runs.push(dt::run_pond(&json!(5), "ft", None).unwrap_or(Value::Null));
    assert_same(&o["run"], &Value::Array(runs), "run");
}
