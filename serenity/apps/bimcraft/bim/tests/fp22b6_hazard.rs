//! hazard.js (hazard.rs) against the JavaScript's own run (BimCraft 0.17.0), recorded in data/hazard_oracle.json by:
//!   node tests/oracle_js/hazard.mjs tests/data <bimcraft-0.17.0 release folder>
mod common_e;
use cc_bim::hazard::*;
use common_e::{close, load};
use serde_json::{Value as J, json};

/// The oracle writes non-finite numbers as "$Inf" / "$-Inf" / "$NaN"; the Rust side is mapped the same way.
fn jn(x: f64) -> J {
    if x.is_nan() {
        json!("$NaN")
    } else if x == f64::INFINITY {
        json!("$Inf")
    } else if x == f64::NEG_INFINITY {
        json!("$-Inf")
    } else {
        json!(x)
    }
}
fn jv(v: &[f64]) -> J {
    J::Array(v.iter().map(|x| jn(*x)).collect())
}
fn jm(m: &[Vec<f64>]) -> J {
    J::Array(m.iter().map(|r| jv(r)).collect())
}
fn f(v: &J) -> f64 {
    match v {
        J::String(s) if s == "$NaN" => f64::NAN,
        J::String(s) if s == "$Inf" => f64::INFINITY,
        J::String(s) if s == "$-Inf" => f64::NEG_INFINITY,
        _ => v.as_f64().unwrap_or(f64::NAN),
    }
}
fn fv(v: &J) -> Vec<f64> {
    v.as_array().unwrap().iter().map(f).collect()
}
fn same(got: &J, want: &J, what: &str) {
    // `close` treats strings by equality; non-finite markers compare as equal strings
    close(got, want, what);
}

fn building_json(b: &Building) -> J {
    json!({"ok": true, "n": b.n, "m": jv(&b.m), "k": jv(&b.k), "K": jm(&b.kmat), "totalMass": jn(b.total_mass), "full": b.full,
        "modes": b.modes.iter().map(|x| json!({"omega": jn(x.omega), "period": jn(x.period), "shape": jv(&x.shape), "gamma": jn(x.gamma), "effMass": jn(x.eff_mass)})).collect::<Vec<_>>()})
}
fn building_of(j: &J) -> Building {
    let m = fv(&j["m"]);
    let k: Vec<f64> = fv(&j["k"]);
    let km: Vec<Vec<f64>> = j["K"].as_array().unwrap().iter().map(fv).collect();
    building_from_k(&m, &km, if j["full"] == json!(true) { None } else { Some(&k) })
}

#[test]
fn flood_and_wall_push_match() {
    let d = load("hazard_oracle.json");
    let rooms: Vec<FloodRoom> = [
        ("A", Some("Ground"), 0.0, 20.0),
        ("B", Some("Hall"), 0.1, 10.0),
        ("C", Some("Up"), 3.0, 15.0),
        ("D", None, -1.2, 8.0),
        ("E", Some("Dry"), 1.5, 5.0),
    ]
    .iter()
    .map(|(id, n, fl, a)| FloodRoom { id: (*id).into(), name: n.map(str::to_string), floor: *fl, area_m2: *a })
    .collect();
    let op = |a: &str, b: Option<&str>, sill: f64| FloodOpening { a: a.into(), b: b.map(str::to_string), sill };
    let ops = vec![
        op("A", None, 0.9),
        op("A", Some("B"), 0.0),
        op("B", Some("C"), 0.2),
        op("D", Some("A"), 0.1),
        op("E", Some("B"), 1.8),
        op("D", None, 0.0),
    ];
    let (mut oks, mut errs) = (0, 0);
    for c in d["flood"].as_array().unwrap() {
        let hydro: Vec<[f64; 2]> = c["hydro"].as_array().unwrap().iter().map(|p| [f(&p[0]), f(&p[1])]).collect();
        let ops_used: Vec<FloodOpening> = match c.get("ops") {
            Some(o) if o.as_array().unwrap().len() == 2 => vec![op("A", None, 0.0), op("A", Some("ZZ"), 0.0)],
            Some(_) => vec![],
            None => ops.clone(),
        };
        let got = flood_run(&rooms, &ops_used, &hydro, f(&c["dt"]));
        let o = &c["out"];
        match got {
            Ok(r) => {
                oks += 1;
                let want = &o["ok"];
                assert!(want.is_object(), "flood {c}: {want}");
                let j = json!({"ok": true, "times": jv(&r.times), "level": jv(&r.level), "dt": r.dt, "wetCount": r.wet_count, "peak": jn(r.peak),
                    "rooms": r.rooms.iter().map(|x| json!({"id": x.id, "name": x.name, "firstWet": x.first_wet, "maxDepth": x.max_depth, "wetFor": x.wet_for, "depth": jv(&x.depth)})).collect::<Vec<_>>()});
                // a room without a name has none in the oracle (undefined is dropped from JSON)
                let mut j = j;
                if let Some(rs) = j["rooms"].as_array_mut() {
                    for r in rs {
                        if r["name"].is_null() {
                            r.as_object_mut().unwrap().remove("name");
                        }
                    }
                }
                same(&j, want, &format!("flood {} {}", c["hydro"], c["dt"]));
            }
            Err(e) if e == "nohydrograph" => assert_eq!(o["ok"], json!({"ok": false, "reason": "nohydrograph"}), "{c}"),
            Err(_) => {
                errs += 1;
                assert!(o.get("err").is_some(), "flood {c}");
            }
        }
    }
    assert!(oks > 12 && errs >= 3, "{oks} {errs}");
    for c in d["push"].as_array().unwrap() {
        same(&jn(wall_push(f(&c["d"]))), &c["out"], "wallPush");
    }
}

#[test]
fn wind_and_buildings_match() {
    let d = load("hazard_oracle.json");
    let st = |z: f64, h: f64, w: f64| WindStorey { z, h, width: w };
    let storeys = vec![st(1.5, 3.0, 12.0), st(4.5, 3.0, 12.0), st(7.5, 3.0, 12.0), st(10.5, 3.0, 10.0), st(30.0, 3.5, 8.0)];
    let mut oks = 0;
    for c in d["wind"].as_array().unwrap() {
        let a = &c["a"];
        let sts: Vec<WindStorey> = match a.get("storeys") {
            None => vec![],
            Some(s) if s.as_array().unwrap().is_empty() => vec![],
            Some(s) if s.as_array().unwrap().len() == 2 => vec![st(0.0, 3.0, 5.0), st(-3.0, 3.0, 5.0)],
            Some(_) => storeys.clone(),
        };
        let mut o = WindOpts::default();
        if let Some(x) = a.get("alpha") {
            o.alpha = f(x);
        }
        if let Some(x) = a.get("G") {
            o.gust = f(x);
        }
        if let Some(x) = a.get("cpWind") {
            o.cp_wind = f(x);
        }
        if let Some(x) = a.get("cpLee") {
            o.cp_lee = f(x);
        }
        if let Some(x) = a.get("rho") {
            o.rho = f(x);
        }
        match wind_run(f(&a["V10"]), &sts, &o) {
            Ok(r) => {
                oks += 1;
                let j = json!({"ok": true, "floors": jv(&r.floors), "base": {"shear": jn(r.shear), "moment": jn(r.moment)},
                    "storeys": r.storeys.iter().map(|x| json!({"z": x.z, "h": x.h, "V": jn(x.v), "q": jn(x.q), "force": jn(x.force), "shear": jn(x.shear), "moment": jn(x.moment)})).collect::<Vec<_>>()});
                same(&j, &c["out"]["ok"], &format!("wind {a}"));
            }
            Err(e) => assert_eq!(c["out"]["ok"], json!({"ok": false, "reason": e}), "{c}"),
        }
    }
    assert!(oks >= 3);
    let mut bad = 0;
    for c in d["build"].as_array().unwrap() {
        let b = &c["b"];
        match shear_building(&fv(&b["m"]), &fv(&b["k"])) {
            Ok(r) => same(&building_json(&r), &c["out"]["ok"], &format!("build {b}")),
            Err(e) => {
                bad += 1;
                assert_eq!(c["out"]["ok"], json!({"ok": false, "reason": e}), "{c}");
            }
        }
    }
    assert!(bad >= 4);
    for c in d["jac"].as_array().unwrap() {
        let a: Vec<Vec<f64>> = c["A"].as_array().unwrap().iter().map(fv).collect();
        let (vals, vecs) = jacobi(&a, a.len());
        same(&json!({"values": jv(&vals), "vectors": jm(&vecs)}), &c["out"], "jacobi");
    }
    let full = &d["full"];
    let fk: Vec<Vec<f64>> = full["K"].as_array().unwrap().iter().map(fv).collect();
    let fb = building_from_k(&fv(&full["m"]), &fk, None);
    same(&building_json(&fb), &full["out"], "fromK");
    let sw = static_sway(&fb, &[1e4, 2e4, 3e4]);
    same(&json!({"u": jv(&sw.u), "drift": jv(&sw.drift)}), &full["sway"], "sway full");
    let sing = static_sway(&building_from_k(&[1.0, 1.0], &[vec![1.0, 1.0], vec![1.0, 1.0]], None), &[1.0, 1.0]);
    assert!(sing.singular);
    same(&json!({"u": jv(&sing.u), "drift": jv(&sing.drift), "singular": true}), &full["swaySing"], "sway singular");
    for c in d["unif"].as_array().unwrap() {
        let got = uniform_for(&fv(&c["m"]), f(&c["T"]));
        match (got, c["out"].get("ok")) {
            (Ok(v), Some(w)) => same(&jn(v), w, "uniformFor"),
            (Err(_), None) => assert!(c["out"].get("err").is_some()),
            (g, w) => panic!("uniformFor {c}: {g:?} vs {w:?}"),
        }
    }
}

#[test]
fn ground_quake_and_sway_match() {
    let d = load("hazard_oracle.json");
    let (mut oks, mut errs) = (0, 0);
    for c in d["ground"].as_array().unwrap() {
        let g = &c["g"];
        let mut o = GroundOpts::default();
        o.kind = g.get("kind").and_then(J::as_str).unwrap_or("ricker");
        if let Some(x) = g.get("pga") {
            o.pga = f(x);
        }
        o.duration = f(&g["duration"]);
        o.dt = g.get("dt").map_or(0.01, f);
        if let Some(x) = g.get("f") {
            o.f = f(x);
        }
        if let Some(x) = g.get("seed") {
            o.seed = f(x);
        }
        match ground_motion(&o) {
            Ok(a) => {
                oks += 1;
                same(&jv(&a), &c["out"]["ok"], &format!("ground {g}"));
            }
            Err(_) => {
                errs += 1;
                assert!(c["out"].get("err").is_some(), "ground {c}");
            }
        }
    }
    assert!(oks >= 9 && errs >= 1, "{oks} {errs}");
    let accs: Vec<Vec<f64>> = d["accs"].as_array().unwrap().iter().map(fv).collect();
    let bs: Vec<Building> = d["bs"].as_array().unwrap().iter().map(building_of).collect();
    for c in d["quake"].as_array().unwrap() {
        let (bi, ai) = (c["bi"].as_u64().unwrap() as usize, c["ai"].as_u64().unwrap() as usize);
        let mut o = QuakeOpts::default();
        o.dt = f(&c["o"]["dt"]);
        if let Some(z) = c["o"].get("zeta") {
            o.zeta = f(z);
        }
        if let Some(k) = c["o"].get("keep") {
            o.keep = k.as_u64().unwrap() as usize;
        }
        let r = quake_run(&bs[bi], &accs[ai], &o).unwrap();
        let j = json!({"ok": true, "t": jv(&r.t), "u": jm(&r.u), "dt": r.dt, "shear": jv(&r.shear),
            "peak": {"drift": jv(&r.peak.drift), "acc": jv(&r.peak.acc), "shear": jn(r.peak.shear), "top": jn(r.peak.top)}});
        same(&j, &c["out"]["ok"], &format!("quake {bi} {ai} {}", c["o"]));
    }
    assert_eq!(d["quakeBad"], json!({"ok": false, "reason": "badbuilding"}));
    for c in d["sway"].as_array().unwrap() {
        let b = &bs[c["bi"].as_u64().unwrap() as usize];
        let r = static_sway(b, &fv(&c["F"]));
        same(&json!({"u": jv(&r.u), "drift": jv(&r.drift)}), &c["out"]["ok"], &format!("sway {c}"));
    }
}
