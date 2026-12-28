//! telecom.js (0.17.0) against the module run under Node. Expected values are the JavaScript's own:
//!   node tel_oracle.mjs > tests/data/telecom_oracle.json
//! (wavelength, path loss, Fresnel zone, earth bulge; line-of-sight profiles over a hill, with clutter, flat and with two
//! samples; link and fibre budgets; the mast height search; a fibre route; wind on antennas and a tower base; terrain
//! sampled along a path; Vigants-Barnett outage; rain margin; knife-edge loss; coverage grids with unknown ground, a
//! blind transmitter and a radius under one step; tower legs and their buckling). The file holds the inputs too.

mod oracle_util;
use cc_civil::js::jnum;
use cc_civil::telecom as tc;
use oracle_util::assert_same;
use serde_json::{Value, json};

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/telecom_oracle.json")).expect("oracle")
}
fn terrain(v: &Value) -> Vec<tc::Terrain> {
    v.as_array()
        .map(|a| a.iter().map(|p| tc::Terrain { d: p["d"].as_f64().unwrap_or(f64::NAN), z: p["z"].as_f64().unwrap_or(f64::NAN) }).collect())
        .unwrap_or_default()
}
fn ants(v: &Value) -> Vec<tc::Antenna> {
    v.as_array()
        .map(|a| {
            a.iter()
                .map(|p| tc::Antenna { area: p["area"].as_f64().unwrap_or(0.0), h: p["h"].as_f64().unwrap_or(0.0), cd: p["cd"].as_f64() })
                .collect()
        })
        .unwrap_or_default()
}
fn n(x: f64) -> Value {
    jnum(x).clone()
}
fn los_json(l: &tc::Los) -> Value {
    json!({
        "clear": l.clear,
        "min": l.min.map(|m| json!({"d": n(m.d), "clearance": n(m.clearance), "ratio": n(m.ratio), "F1": n(m.f1)})),
        "samples": l.samples.iter().map(|s| json!({"d": n(s.d), "line": n(s.line), "obstruction": n(s.obstruction), "clearance": n(s.clearance), "F1": n(s.f1), "ratio": n(s.ratio)})).collect::<Vec<_>>(),
        "length": n(l.length),
    })
}
fn ground(x: f64, y: f64) -> f64 {
    if x < -3000.0 { f64::NAN } else { 100.0 + 30.0 * (x / 700.0).sin() + 20.0 * (y / 900.0).cos() + if x * y > 4e6 { 15.0 } else { 0.0 } }
}

#[test]
fn links_and_profiles() {
    let o = oracle();
    let (t, flat) = (terrain(&o["in"]["terrain"]), terrain(&o["in"]["flat"]));
    let b = &o["basic"];
    assert_same(&b["wl"], &json!([tc::wavelength(2400.0), tc::wavelength(900.0)]), "wavelength");
    assert_same(&b["fspl"], &json!([tc::fspl(10.0, 5800.0), tc::fspl(0.1, 900.0), n(tc::fspl(0.0, 100.0))]), "fspl");
    assert_same(
        &b["fres"],
        &json!([tc::fresnel(3.0, 7.0, 5.8, 1.0), tc::fresnel(3.0, 7.0, 5.8, 2.0), tc::fresnel(0.0, 7.0, 5.8, 1.0)]),
        "fresnel",
    );
    assert_same(
        &b["bulge"],
        &json!([tc::earth_bulge(10.0, 20.0, 4.0 / 3.0), tc::earth_bulge(10.0, 20.0, 1.0), tc::earth_bulge(5.0, 5.0, 0.7)]),
        "bulge",
    );
    let k43 = 4.0 / 3.0;
    let two = [tc::Terrain { d: 0.0, z: 1.0 }, tc::Terrain { d: 4.0, z: 2.0 }];
    let los = json!([
        los_json(&tc::los_profile(&t, 10.0, 15.0, 5.8, k43, 0.0)),
        los_json(&tc::los_profile(&t, 60.0, 60.0, 2.0, 1.0, 5.0)),
        los_json(&tc::los_profile(&flat, 30.0, 30.0, 11.0, k43, 0.0)),
        los_json(&tc::los_profile(&two, 3.0, 4.0, 5.0, k43, 0.0))
    ]);
    assert_same(&o["los"], &los, "los");
    let lb = |l: tc::Link| {
        let (f, p, m) = tc::link_budget(&l);
        json!({"fspl": f, "pr": p, "margin": m})
    };
    let link = json!([
        lb(tc::Link { pt: 20.0, gt: 30.0, gr: 30.0, d_km: 20.0, f_mhz: 5800.0, ..Default::default() }),
        lb(tc::Link {
            pt: 27.0,
            gt: 24.0,
            gr: 24.0,
            loss_cable_a: 2.0,
            loss_cable_b: 1.5,
            d_km: 5.0,
            f_mhz: 2400.0,
            other: 6.0,
            sensitivity: -82.0
        })
    ]);
    assert_same(&o["link"], &link, "link");
    let mast = json!([
        tc::mast_height_for(&t, 15.0, 5.8, k43, 0.6, 0.0, 300.0, 2.0),
        tc::mast_height_for(&t, 15.0, 5.8, 1.0, 1.0, 8.0, 300.0, 2.0),
        tc::mast_height_for(&t, 5.0, 40.0, k43, 0.6, 0.0, 20.0, 2.0),
        tc::mast_height_for(&flat, 10.0, 5.0, k43, 0.6, 0.0, 300.0, 6.0)
    ]);
    assert_same(&o["mast"], &mast, "mast");
}

#[test]
fn fibre_towers_and_coverage() {
    let o = oracle();
    let fb = |f: tc::Fibre| {
        let (loss, head, max) = tc::fibre_budget(&f);
        let mut v = json!({"loss": loss, "headroom": head});
        if let Some(m) = max {
            v["maxKm"] = json!(m);
        }
        v
    };
    let fibre = json!([
        fb(tc::Fibre::new(20.0, 0.35)),
        fb(tc::Fibre { splices: 8.0, budget: Some(28.0), ..tc::Fibre::new(20.0, 0.35) }),
        fb(tc::Fibre { budget: Some(10.0), ..tc::Fibre::new(5.0, 0.0) }),
        fb(tc::Fibre {
            budget: Some(5.0),
            connectors: 4.0,
            connector_loss: 0.75,
            margin: 6.0,
            splice_loss: 0.05,
            splices: 3.0,
            ..tc::Fibre::new(80.0, 0.22)
        })
    ]);
    assert_same(&o["fibre"], &fibre, "fibre");
    let pts: Vec<(f64, f64)> = o["in"]["pts"]
        .as_array()
        .map(|a| a.iter().map(|p| (p["x"].as_f64().unwrap_or(0.0), p["y"].as_f64().unwrap_or(0.0))).collect())
        .unwrap_or_default();
    let fr = |p: &[(f64, f64)], s, sp, se, he| {
        let r = tc::fibre_route(p, s, sp, se, he);
        json!({"length": r.length, "cable": r.cable, "splices": r.splices, "handholes": r.handholes})
    };
    let route = json!([
        fr(&pts, 0.02, 50.0, 2000.0, 150.0),
        fr(&pts, 0.05, 20.0, 1000.0, 400.0),
        fr(&[(0.0, 0.0)], 0.02, 50.0, 2000.0, 150.0),
        fr(&[(0.0, 0.0), (10.0, 0.0)], 0.02, 50.0, 2000.0, 150.0)
    ]);
    assert_same(&o["route"], &route, "route");
    let a = ants(&o["in"]["ants"]);
    let wl = |a: &[tc::Antenna], v, rho| {
        let (q, f, s, m) = tc::wind_load(a, v, rho);
        let forces: Vec<Value> = f
            .iter()
            .zip(a)
            .map(|(f, x)| {
                let mut e = json!({"area": x.area, "h": x.h, "F": f});
                if let Some(cd) = x.cd {
                    e["cd"] = json!(cd);
                }
                e
            })
            .collect();
        json!({"q": q, "forces": forces, "shear": s, "moment": m})
    };
    assert_same(&o["wind"], &json!([wl(&a, 40.0, 1.225), wl(&a, 55.0, 1.1), wl(&[], 40.0, 1.225)]), "wind");
    let al = tc::terrain_along(&ground, (-4000.0, 0.0), (4000.0, 2000.0), 10);
    let al2 = tc::terrain_along(&ground, (0.0, 0.0), (1000.0, 0.0), 100);
    let tj = |t: &tc::Terrain| json!({"d": t.d, "z": t.z});
    let summ =
        json!({"n": al2.len(), "first": tj(&al2[0]), "last": tj(&al2[al2.len() - 1]), "sum": al2.iter().fold(0.0, |s, p| s + p.z + p.d)});
    assert_same(&o["along"], &json!([al.iter().map(tj).collect::<Vec<_>>(), summ]), "along");
    let av = |c: f64, d: f64, f: f64, m: f64| {
        let (w, a, s, c) = tc::availability(d, f, m, c);
        json!({"worstMonth": w, "annual": a, "secondsPerYear": s, "C": c})
    };
    let c_of = |k: &str| tc::terrain_c(k).unwrap_or(1.0);
    let avail = json!([
        av(c_of("average"), 30.0, 6.0, 35.0),
        av(c_of("water"), 30.0, 6.0, 20.0),
        av(c_of("dry"), 50.0, 18.0, 5.0),
        av(0.7, 30.0, 6.0, 35.0),
        av(c_of("zzz"), 30.0, 6.0, 35.0)
    ]);
    assert_same(&o["avail"], &avail, "avail");
    let tcj: serde_json::Map<String, Value> =
        ["water", "smooth", "average", "mountain", "dry"].iter().map(|k| (k.to_string(), json!(tc::terrain_c(k)))).collect();
    assert_same(&o["terrainC"], &Value::Object(tcj), "TERRAIN_C");
    assert_same(&o["rain"], &json!([tc::rain_margin(10.0, 0.0751, 1.099, 42.0), tc::rain_margin(0.0, 1.0, 1.0, 0.0)]), "rain");
    let tb = |t: tc::Tower| {
        let r = tc::tower_base(&t);
        json!({"q": r.q, "shaft": {"force": r.shaft_force, "moment": r.shaft_moment}, "antennas": {"force": r.antennas_force, "moment": r.antennas_moment}, "shear": r.shear, "moment": r.moment, "vertical": r.vertical, "fsOverturn": r.fs_overturn})
    };
    let base =
        tc::Tower { height: 40.0, width: 1.5, solidity: 0.3, cf: 2.5, antennas: &[], v: 40.0, rho: 1.225, weight: 0.0, footing: 0.0 };
    let tower = json!([
        tb(base.clone()),
        tb(tc::Tower { height: 60.0, width: 2.0, solidity: 0.4, cf: 2.2, antennas: &a, v: 45.0, rho: 1.2, weight: 80.0, footing: 6.0 }),
        tb(tc::Tower { height: 10.0, width: 1.0, weight: 5.0, ..base })
    ]);
    assert_same(&o["tower"], &tower, "tower");
    let ke: Vec<f64> = [-2.0, -0.78, -0.77, 0.0, 0.1, 1.0, 2.4, 10.0].iter().map(|v| tc::knife_edge_loss(*v)).collect();
    assert_same(
        &o["knife"],
        &json!([tc::diffraction_v(10.0, 3000.0, 5000.0, 0.05), tc::diffraction_v(-4.0, 1000.0, 1000.0, 0.125), ke]),
        "knife",
    );
    let cv = |g: &dyn Fn(f64, f64) -> f64, x: f64, y: f64, h: f64, op: tc::CoverageOpts| {
        let c = tc::coverage(g, tc::Tx { x, y, h }, &op);
        json!({"nx": c.nx, "ny": c.nx, "x0": c.x0, "y0": c.y0, "step": c.step, "pr": c.pr.iter().map(|p| n(f64::from(*p))).collect::<Vec<_>>(), "covered": c.covered, "cells": c.cells})
    };
    let d = tc::CoverageOpts::default();
    let nan = |_: f64, _: f64| f64::NAN;
    let cov = json!([
        cv(&ground, 0.0, 0.0, 20.0, tc::CoverageOpts { radius: 1000.0, step: 250.0, ..d }),
        cv(
            &ground,
            500.0,
            300.0,
            30.0,
            tc::CoverageOpts {
                f: 5.8,
                pt: 20.0,
                gt: 15.0,
                gr: 3.0,
                sensitivity: -75.0,
                rx_h: 5.0,
                radius: 1500.0,
                step: 300.0,
                k: 1.0,
                clutter: 6.0,
                samples: 5.0,
                other: 3.0
            }
        ),
        cv(&ground, -3500.0, 0.0, 10.0, tc::CoverageOpts { radius: 800.0, step: 200.0, ..d }),
        cv(&nan, 0.0, 0.0, 20.0, tc::CoverageOpts { radius: 300.0, step: 100.0, ..d }),
        cv(&ground, 0.0, 0.0, 20.0, tc::CoverageOpts { radius: 50.0, step: 100.0, ..d })
    ]);
    assert_same(&o["cov"], &cov, "coverage");
    let lg = |t: tc::LegsIn| {
        let r = tc::tower_legs(&t);
        json!({"compression": r.compression, "tension": r.tension, "utilization": r.utilization, "pcr": r.pcr, "bucklingUtil": r.buckling_util})
    };
    let legs = json!([
        lg(tc::LegsIn::new(2.0, 50000.0)),
        lg(tc::LegsIn { legs: 3, vertical: 30.0, leg_capacity: 60.0, load_factor: 1.4, i: 400.0, l: 3.0, ..tc::LegsIn::new(2.0, 90000.0) }),
        lg(tc::LegsIn { vertical: 8.0, ..tc::LegsIn::new(0.0, 9.0) }),
        lg(tc::LegsIn { vertical: 100.0, leg_capacity: 20.0, e: 210.0, i: 25.0, l: 2.5, k: 0.8, ..tc::LegsIn::new(1.5, 20000.0) })
    ]);
    assert_same(&o["legs"], &legs, "legs");
}
