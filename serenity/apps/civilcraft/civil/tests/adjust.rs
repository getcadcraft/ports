//! adjust.js (0.17.0) against the module run under Node. Expected values are the JavaScript's own:
//!   node.sh adj_oracle.mjs > tests/data/adjust_oracle.json   (inputs are stored in the oracle's `in` object; a network of
//!   distances, directions in two sets, an angle, an azimuth and a GNSS vector, with a gross error, weighted control, a free
//!   network, too few observations, a singular one, an unknown type and a missing point; levelling; the compass rule).

mod oracle_util;
use cc_civil::adjust as adj;
use cc_civil::js::jnum;
use oracle_util::assert_same;
use serde_json::{Map, Value, json};

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/adjust_oracle.json")).expect("oracle")
}
fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
fn pts(v: &Value) -> Vec<(String, adj::Pt)> {
    v.as_object().map(|m| m.iter().map(|(k, p)| (k.clone(), adj::Pt::from_json(p))).collect()).unwrap_or_default()
}
fn obs(v: &Value) -> Vec<adj::Obs> {
    list(v).iter().map(adj::Obs::from_json).collect()
}
fn pts_json(p: &[(String, adj::Pt)]) -> Value {
    Value::Object(p.iter().map(|(k, p)| (k.clone(), p.to_json())).collect::<Map<_, _>>())
}

#[test]
fn network_runs() {
    let o = oracle();
    let ob = obs(&o["in"]["ob"]);
    let approx = pts(&o["in"]["approx"]);
    let d = adj::AdjustOpts::default();
    let run = |p: &[(String, adj::Pt)], ob: &[adj::Obs], opts| adj::adjust_network(p, ob, opts).to_json();
    assert_same(&o["good"], &run(&approx, &ob, d), "good");
    let mut blunder = ob.clone();
    blunder[2].value = blunder[2].value.map(|v| v + 0.5);
    assert_same(&o["blunder"], &run(&approx, &blunder, d), "blunder");
    assert_same(&o["tight"], &run(&approx, &ob, adj::AdjustOpts { iterations: 2, ..d }), "tight");
    assert_same(&o["alpha"], &run(&approx, &ob, adj::AdjustOpts { alpha: 0.05, confidence: 0.99, tol: 1e-12, iterations: 5 }), "alpha");
    assert_same(&o["weighted"], &run(&pts(&o["in"]["wc"]), &ob, d), "weighted");
    let mut np = ob.clone();
    np.push(adj::Obs {
        typ: "dist".into(),
        from: Some("A".into()),
        to: Some("Z".into()),
        value: Some(5.0),
        sd: Some(1.0),
        ..Default::default()
    });
    np.push(adj::Obs {
        typ: "dist".into(),
        from: Some("Q".into()),
        to: Some("Z".into()),
        value: Some(5.0),
        sd: Some(1.0),
        ..Default::default()
    });
    assert_same(&o["noPoint"], &run(&approx, &np, d), "noPoint");
    assert_same(&o["under"], &run(&approx, &ob[..3], d), "under");
    let mut bt = ob.clone();
    bt.push(adj::Obs { typ: "weird".into(), from: Some("A".into()), to: Some("B".into()), ..Default::default() });
    assert_same(&o["badType"], &run(&approx, &bt, d), "badType");
    let dist = |a: &str, b: &str, v: f64, sd: f64| adj::Obs {
        typ: "dist".into(),
        from: Some(a.into()),
        to: Some(b.into()),
        value: Some(v),
        sd: Some(sd),
        ..Default::default()
    };
    let az = |a: &str, b: &str, v: f64, sd: f64| adj::Obs {
        typ: "az".into(),
        from: Some(a.into()),
        to: Some(b.into()),
        value: Some(v),
        sd: Some(sd),
        ..Default::default()
    };
    let fx = |x: f64, y: f64, fixed: bool| adj::Pt { fixed: if fixed { Some(true) } else { None }, ..adj::Pt::new(x, y) };
    let sing =
        vec![("A".to_string(), fx(0.0, 0.0, true)), ("B".to_string(), fx(10.0, 0.0, false)), ("C".to_string(), fx(0.0, 10.0, false))];
    let so = [dist("A", "B", 10.0, 0.01), dist("A", "B", 10.001, 0.01), dist("A", "B", 10.0, 0.01), dist("A", "B", 10.0, 0.01)];
    assert_same(&o["singular"], &run(&sing, &so, d), "singular");
    let tri = vec![("A".to_string(), fx(0.0, 0.0, true)), ("B".to_string(), fx(10.0, 0.0, true)), ("C".to_string(), fx(4.0, 7.0, false))];
    let two = [dist("A", "C", 8.0, 0.01), dist("B", "C", 9.0, 0.01)];
    assert_same(&o["exact"], &run(&tri, &two, d), "exact");
    let three = [two[0].clone(), two[1].clone(), az("A", "C", 0.5, 0.001)];
    assert_same(&o["dof1"], &run(&tri, &three, d), "dof1");
    let four = [three[0].clone(), three[1].clone(), three[2].clone(), az("B", "C", -0.5, 0.001)];
    assert_same(&o["dof2"], &run(&tri, &four, d), "dof2");
    assert_same(&o["empty"], &run(&[], &[], d), "empty");
    // the CSV of each
    let good = adj::adjust_network(&approx, &ob, d);
    let blunder_r = adj::adjust_network(&approx, &blunder, d);
    let weird =
        adj::Adjusted { points: vec![("a,\"b\nc".to_string(), adj::Pt::new(1.23456789, f64::NAN))], ..adj::adjust_network(&[], &[], d) };
    let none = adj::Adjusted { points: Vec::new(), ..adj::adjust_network(&[], &[], d) };
    let np_r = adj::adjust_network(&approx, &np, d);
    let csv = json!([
        adj::adjusted_csv(&good),
        adj::adjusted_csv(&blunder_r),
        adj::adjusted_csv(&weird),
        adj::adjusted_csv(&none),
        adj::adjusted_csv(&np_r)
    ]);
    assert_same(&o["csv"], &csv, "csv");
}

#[test]
fn free_network_and_levels() {
    let o = oracle();
    let ob = obs(&o["in"]["ob"]);
    let free = pts(&o["in"]["free"]);
    let mc = adj::minimal_constraints(&free, &ob[..7]);
    assert_same(&o["mcWith"], &pts_json(&mc), "mcWith");
    let ang = [adj::Obs {
        typ: "angle".into(),
        at: Some("A".into()),
        back: Some("B".into()),
        fore: Some("C".into()),
        value: Some(1.0),
        sd: Some(1e-4),
        ..Default::default()
    }];
    assert_same(&o["mcNoScale"], &pts_json(&adj::minimal_constraints(&free, &ang)), "mcNoScale");
    let two = vec![("A".to_string(), adj::Pt::new(0.0, 0.0)), ("B".to_string(), adj::Pt::new(1.0, 50.0))];
    assert_same(&o["mcTall"], &pts_json(&adj::minimal_constraints(&two, &ob)), "mcTall");
    assert_same(&o["mcOne"], &pts_json(&adj::minimal_constraints(&two[..1], &ob)), "mcOne");
    assert_same(&o["mcNone"], &pts_json(&adj::minimal_constraints(&[], &ob)), "mcNone");
    assert_same(&o["freeAdj"], &adj::adjust_network(&mc, &ob[..7], adj::AdjustOpts::default()).to_json(), "freeAdj");

    let lvl = |v: &Value| -> Vec<(String, adj::Height)> {
        v.as_object()
            .map(|m| {
                m.iter().map(|(k, h)| (k.clone(), adj::Height { h: h["h"].as_f64().unwrap_or(0.0), fixed: h["fixed"] == true })).collect()
            })
            .unwrap_or_default()
    };
    let lv: Vec<adj::Level> = list(&o["in"]["lv"])
        .iter()
        .map(|l| adj::Level {
            from: l["from"].as_str().unwrap_or("").into(),
            to: l["to"].as_str().unwrap_or("").into(),
            dh: l["dh"].as_f64().unwrap_or(f64::NAN),
            length: l["length"].as_f64(),
            sd: l["sd"].as_f64(),
        })
        .collect();
    let show = |r: Option<Result<adj::LevelResult, &'static str>>| -> Value {
        match r {
            Some(Ok(r)) => json!({"ok": true,
                "heights": Value::Object(r.heights.iter().map(|(k, h)| (k.clone(), if h.fixed { json!({"h": jnum(h.h), "fixed": true}) } else { json!({"h": jnum(h.h)}) })).collect::<Map<_, _>>()),
                "residuals": r.residuals.iter().map(|v| jnum(*v)).collect::<Vec<_>>(), "dof": jnum(r.dof), "sigma0": jnum(r.sigma0),
                "sd": Value::Object(r.sd.iter().map(|(k, v)| (k.clone(), jnum(*v))).collect::<Map<_, _>>())}),
            Some(Err(code)) => json!({"ok": false, "problems": [{"code": code}]}),
            None => Value::Null,
        }
    };
    let h = lvl(&o["in"]["H"]);
    assert_same(&o["levels"], &show(adj::adjust_levels(&h, &lv)), "levels");
    let lev = |from: &str, to: &str, dh: f64, sd: Option<f64>| adj::Level { from: from.into(), to: to.into(), dh, length: None, sd };
    let hh = |v: &[(&str, f64, bool)]| -> Vec<(String, adj::Height)> {
        v.iter().map(|(k, h, f)| (k.to_string(), adj::Height { h: *h, fixed: *f })).collect()
    };
    assert_same(
        &o["levels2"],
        &show(adj::adjust_levels(&hh(&[("A", 5.0, true), ("B", 0.0, false)]), &[lev("A", "B", 2.0, None)])),
        "levels2",
    );
    assert_same(
        &o["levelsSing"],
        &show(adj::adjust_levels(&hh(&[("A", 5.0, true), ("B", 0.0, false), ("C", 0.0, false)]), &[lev("A", "B", 2.0, None)])),
        "levelsSing",
    );
    assert_same(
        &o["levelsExact"],
        &show(adj::adjust_levels(
            &hh(&[("A", 5.0, true), ("B", 0.0, false)]),
            &[lev("A", "B", 2.0, Some(0.01)), lev("B", "A", -2.004, Some(0.01))],
        )),
        "levelsExact",
    );
    assert!(adj::adjust_levels(&hh(&[("A", 5.0, true)]), &[lev("A", "Zed", 2.0, None)]).is_none());
}

#[test]
fn traverse_and_numbers() {
    let o = oracle();
    let legs: Vec<adj::Leg> = list(&o["in"]["legs"])
        .iter()
        .map(|l| adj::Leg { dist: l["dist"].as_f64().unwrap_or(0.0), az: l["az"].as_f64().unwrap_or(0.0) })
        .collect();
    let bj = |b: adj::Bowditch| {
        let p = |v: &[(f64, f64)]| Value::Array(v.iter().map(|q| json!({"x": jnum(q.0), "y": jnum(q.1)})).collect());
        json!({"points": p(&b.points), "raw": p(&b.raw), "misclosure": {"dx": jnum(b.misclosure.0), "dy": jnum(b.misclosure.1), "len": jnum(b.misclosure.2)}, "perimeter": jnum(b.perimeter), "precision": jnum(b.precision)})
    };
    let got = json!([
        bj(adj::bowditch((10.0, 20.0), &legs, None)),
        bj(adj::bowditch((10.0, 20.0), &legs, Some((30.0, 25.0)))),
        bj(adj::bowditch((0.0, 0.0), &[], None)),
        bj(adj::bowditch((0.0, 0.0), &[adj::Leg { dist: 0.0, az: 1.0 }], None)),
        bj(adj::bowditch((0.0, 0.0), &[adj::Leg { dist: 10.0, az: 0.0 }, adj::Leg { dist: 10.0, az: std::f64::consts::PI }], None)),
    ]);
    assert_same(&o["bow"], &got, "bowditch");
    let mut chi = Vec::new();
    for p in [0.025, 0.975, 0.5, 0.9] {
        for k in [1.0, 2.0, 3.0, 5.0, 10.0, 50.0, 0.5] {
            chi.push(jnum(adj::chi2_quantile(p, k)));
        }
    }
    assert_same(&o["chi"], &Value::Array(chi), "chi2Quantile");
    let z: Vec<Value> = [0.001, 0.05, 0.5, 0.2, 1e-6, 0.9999].iter().map(|a| jnum(adj::z_crit(*a))).collect();
    assert_same(&o["z"], &Value::Array(z), "zCrit");
    let inv = |m: Vec<Vec<f64>>| {
        adj::invert(&m)
            .map_or(Value::Null, |r| json!(r.iter().map(|row| row.iter().map(|v| jnum(*v)).collect::<Vec<_>>()).collect::<Vec<_>>()))
    };
    let got = json!([
        inv(vec![vec![2.0, 0.0], vec![0.0, 4.0]]),
        inv(vec![vec![1.0, 2.0], vec![2.0, 4.0]]),
        inv(vec![vec![0.0, 1.0], vec![1.0, 0.0]]),
        inv(vec![vec![4.0, 7.0, 2.0], vec![3.0, 6.0, 1.0], vec![2.0, 5.0, 3.0]]),
        inv(vec![])
    ]);
    assert_same(&o["inv"], &got, "invert");
}
