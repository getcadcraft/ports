//! wind/abl.js and profile-snap.js (0.17.0) against the modules run under Node. Expected values are the JavaScript's own:
//!   node wp_oracle.mjs > tests/data/wind_profile_oracle.json
//! (log and power wind profiles including the error cases; station speed carried to a site; sectors; wind roses with calm
//! and missing hours; snap candidates; ground height by station; what a pointer snaps to with several reaches and labels;
//! slope out of a PVI; setting a slope with locked PVIs). The file holds the inputs.

mod oracle_util;
use cc_civil::js::{jnum, numf};
use cc_civil::profile_snap as ps;
use cc_civil::wind_abl as wa;
use oracle_util::assert_same;
use serde_json::{Value, json};

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/wind_profile_oracle.json")).expect("oracle")
}
fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
fn eg_of(v: &Value) -> Vec<ps::Eg> {
    list(v).iter().map(|p| ps::Eg { sta: numf(p.get("sta")), z: if p["z"].is_null() { None } else { Some(numf(p.get("z"))) } }).collect()
}
fn pvis_of(v: &Value) -> Vec<ps::Pvi> {
    list(v).iter().map(|p| ps::Pvi { sta: numf(p.get("sta")), z: numf(p.get("z")), locked: p["locked"] == json!(true) }).collect()
}
fn snap_json(s: Option<ps::Snap>) -> Value {
    s.map_or(Value::Null, |s| json!({"sta": jnum(s.sta), "z": jnum(s.z), "kind": s.kind, "label": s.label}))
}
fn pvis_json(p: &[ps::Pvi]) -> Value {
    Value::Array(
        p.iter()
            .map(|x| if x.locked { json!({"sta": x.sta, "z": x.z, "locked": true}) } else { json!({"sta": x.sta, "z": x.z}) })
            .collect(),
    )
}

#[test]
fn wind() {
    let o = oracle();
    let w = &o["wind"];
    let rough: serde_json::Map<String, Value> = wa::ROUGHNESS.iter().map(|(k, v)| (k.to_string(), json!(v))).collect();
    assert_same(&w["rough"], &Value::Object(rough), "roughness");
    let lg: Vec<Value> = [
        (10.0, 0.03, 5.0, 10.0),
        (50.0, 0.03, 5.0, 10.0),
        (0.03, 0.03, 5.0, 10.0),
        (0.01, 0.03, 5.0, 10.0),
        (100.0, 0.5, 8.0, 20.0),
        (30.0, 0.0, 5.0, 10.0),
        (30.0, -1.0, 5.0, 10.0),
        (30.0, 1.0, 5.0, 0.5),
        (5.0, 0.0002, 3.0, 10.0),
        (30.0, f64::NAN, 5.0, 10.0),
    ]
    .iter()
    .map(|(z, z0, u, zr)| match wa::log_profile(*z, *z0, *u, *zr) {
        Ok(v) => jnum(v),
        Err(e) => json!({"error": e}),
    })
    .collect();
    assert_same(&w["log"], &Value::Array(lg), "log profile");
    let pw: Vec<f64> = [
        (10.0, 0.14, 5.0, 10.0),
        (50.0, 0.2, 5.0, 10.0),
        (0.0, 0.2, 5.0, 10.0),
        (-3.0, 0.2, 5.0, 10.0),
        (100.0, 0.3, 8.0, 20.0),
        (30.0, 0.0, 5.0, 10.0),
    ]
    .iter()
    .map(|(z, a, u, zr)| wa::power_profile(*z, *a, *u, *zr))
    .collect();
    assert_same(&w["pow"], &json!(pw), "power profile");
    let met = json!([
        wa::met_to_site(5.0, 0.03, 0.5, 300.0),
        wa::met_to_site(5.0, 0.03, 0.03, 300.0),
        wa::met_to_site(8.0, 0.1, 1.5, 500.0),
        wa::met_to_site(0.0, 0.03, 0.5, 300.0)
    ]);
    assert_same(&w["met"], &met, "met to site");
    let sec: Vec<f64> = [
        (0.0, 8.0),
        (22.4, 8.0),
        (22.5, 8.0),
        (359.0, 8.0),
        (360.0, 8.0),
        (-10.0, 16.0),
        (725.0, 4.0),
        (337.5, 8.0),
        (348.75, 16.0),
        (180.0, 12.0),
    ]
    .iter()
    .map(|(d, n)| wa::sector_of(*d, *n))
    .collect();
    assert_same(&w["sector"], &json!(sec), "sector");
    let hours: Vec<wa::Hour> = list(&w["in"]["hours"]).iter().map(|h| wa::Hour { ws: h["ws"].as_f64(), wd: h["wd"].as_f64() }).collect();
    let rose = |h: &[wa::Hour], n: usize| {
        let r = wa::wind_rose(h, n);
        json!({"n": r.n, "calm": r.calm, "speeds": r.speeds.iter().map(|(s, u)| json!({"sector": s, "u": u})).collect::<Vec<_>>(), "freq": r.freq.iter().map(|f| jnum(*f)).collect::<Vec<_>>()})
    };
    let one = [wa::Hour { ws: Some(0.0), wd: Some(0.0) }];
    assert_same(&w["rose"], &json!([rose(&hours, 8), rose(&hours, 16), rose(&[], 4), rose(&one, 4)]), "wind rose");
}

#[test]
fn profile_snap() {
    let o = oracle();
    let p = &o["prof"];
    let (eg, pvis) = (eg_of(&p["in"]["eg"]), pvis_of(&p["in"]["pvis"]));
    let cand =
        |e: &[ps::Eg], v: &[ps::Pvi], skip| Value::Array(ps::snap_candidates(e, v, skip).into_iter().map(|s| snap_json(Some(s))).collect());
    assert_same(
        &p["cand"],
        &json!([cand(&eg, &pvis, None), cand(&eg, &pvis, Some(1)), cand(&[], &[], None), cand(&[], &[], Some(0))]),
        "candidates",
    );
    let gz: Vec<Value> = [-5.0, 0.0, 5.0, 10.0, 15.0, 20.0, 25.0, 30.0, 45.0, 50.0, 60.0, 61.0, 1e9]
        .iter()
        .map(|s| ps::ground_z(&eg, *s).map_or(Value::Null, jnum))
        .collect();
    assert_same(&p["gz"], &Value::Array(gz), "ground z");
    let one = [ps::Eg { sta: 5.0, z: Some(1.0) }];
    assert_same(&p["gz0"], &json!([Value::Null, Value::Null, ps::ground_z(&one, 5.0)]), "ground z empty");
    let sc = &p["in"]["scale"];
    let (sx_, sy_, x0, y0) = (numf(sc.get("sx")), numf(sc.get("sy")), numf(sc.get("x0")), numf(sc.get("y0")));
    let to_screen = move |sta: f64, z: f64| (x0 + sta * sx_, y0 + z * sy_);
    let to_data = move |x: f64, y: f64| ((x - x0) / sx_, (y - y0) / sy_);
    let labels = ps::Labels { pvi: Some("VIP".into()), ground: Some("G".into()), station: Some("S".into()), groundline: Some("L".into()) };
    let mut snaps = Vec::new();
    for q in list(&p["in"]["pts"]) {
        let (sx, sy) = (numf(q.get(0)), numf(q.get(1)));
        snaps.push(snap_json(ps::snap_profile(sx, sy, &to_screen, &to_data, &eg, &pvis, None, 10.0, &ps::Labels::default())));
        snaps.push(snap_json(ps::snap_profile(sx, sy, &to_screen, &to_data, &eg, &pvis, Some(0), 25.0, &labels)));
        snaps.push(snap_json(ps::snap_profile(sx, sy, &to_screen, &to_data, &[], &pvis, None, 4.0, &ps::Labels::default())));
    }
    assert_same(&p["snap"], &Value::Array(snaps), "snap");
    let so: Vec<Value> = (0..5).map(|i| ps::slope_out(&pvis, i).map_or(Value::Null, jnum)).collect();
    assert_same(&p["slope"], &Value::Array(so), "slope out");
    let two = |a: f64, b: f64, c: f64, d: f64| {
        ps::slope_out(&[ps::Pvi { sta: a, z: b, locked: false }, ps::Pvi { sta: c, z: d, locked: false }], 0).map_or(Value::Null, jnum)
    };
    assert_same(&p["slope2"], &json!([two(5.0, 1.0, 5.0, 3.0), two(0.0, 0.0, 10.0, 1.0)]), "slope out 2");
    let mut sets = Vec::new();
    for (i, g) in [
        (0usize, 0.01),
        (0, -0.025),
        (1, 0.0333333),
        (2, 0.01),
        (3, 0.02),
        (4, 0.1),
        (5, 0.1),
        (9, 0.1),
        (0, f64::NAN),
        (0, f64::INFINITY),
        (4, 0.0),
        (1, 0.0049999),
    ] {
        let mut v = pvis_of(&p["in"]["mk"]);
        let r = ps::set_slope(&mut v, i, g);
        let mut rj = json!({"ok": r.ok, "moved": r.moved});
        if let Some(m) = r.message {
            rj["message"] = json!(m);
        }
        sets.push(json!({"r": rj, "p": pvis_json(&v)}));
    }
    assert_same(&p["set"], &Value::Array(sets), "set slope");
}
