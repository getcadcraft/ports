//! process/env/water.js against the 0.17.0 JS: `tests/data/env_water_oracle.json` was written by `tests/data/env_water_oracle.mjs`
//! (node, the JS as released) from the plants and calls below; numbers are compared to 1e-9 (relative).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic)]

use cc_civil::env_water::*;
use serde_json::{Map, Value, json};

const DATA: &str = include_str!("data/env_water_oracle.json");

fn n(x: f64) -> Value {
    if x.is_finite() {
        json!(x)
    } else if x.is_nan() {
        json!("NaN")
    } else if x > 0.0 {
        json!("Infinity")
    } else {
        json!("-Infinity")
    }
}
fn deq(path: &str, a: &Value, b: &Value) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap(), y.as_f64().unwrap());
            assert!((x - y).abs() <= 1e-9 * (1.0 + x.abs().max(y.abs())), "{path}: JS {x} vs Rust {y}");
        }
        (Value::Array(x), Value::Array(y)) => {
            assert_eq!(x.len(), y.len(), "{path}: length");
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                deq(&format!("{path}[{i}]"), p, q);
            }
        }
        (Value::Object(x), Value::Object(y)) => {
            let mut kx: Vec<&String> = x.keys().collect();
            let mut ky: Vec<&String> = y.keys().collect();
            kx.sort();
            ky.sort();
            assert_eq!(kx, ky, "{path}: keys");
            for k in kx {
                deq(&format!("{path}.{k}"), &x[k], &y[k]);
            }
        }
        _ => assert_eq!(a, b, "{path}"),
    }
}
fn obj(pairs: Vec<(&str, Value)>) -> Value {
    let mut m = Map::new();
    for (k, v) in pairs {
        m.insert(k.to_string(), v);
    }
    Value::Object(m)
}
fn conc_json(c: &Conc) -> Value {
    obj(COMP.iter().enumerate().map(|(i, k)| (*k, n(c[i]))).collect())
}
fn conc_of(v: &Value) -> Conc {
    let mut c = [0.0; 13];
    if let Some(o) = v.as_object() {
        for (k, x) in o {
            if let (Some(i), Some(f)) = (comp_index(k), x.as_f64()) {
                c[i] = f;
            }
        }
    }
    c
}
fn opt(v: &Value, k: &str) -> Option<f64> {
    match v.get(k) {
        Some(Value::Number(x)) => x.as_f64(),
        Some(Value::String(s)) if s == "NaN" => Some(f64::NAN),
        Some(Value::String(s)) if s == "Infinity" => Some(f64::INFINITY),
        _ => None,
    }
}
fn plant_of(v: &Value) -> Plant {
    let tanks = v["tanks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| Tank {
            id: t["id"].as_str().unwrap().to_string(),
            v: opt(t, "V").unwrap_or(f64::NAN),
            aerated: t["aerated"].as_bool().unwrap_or(false),
            kla: opt(t, "KLa").unwrap_or(0.0),
            so_fixed: opt(t, "SOfixed"),
        })
        .collect();
    let settler = v.get("settler").filter(|s| s.is_object()).map(|s| {
        let p = s.get("params").cloned().unwrap_or(Value::Null);
        SettlerIn {
            area: opt(s, "area"),
            height: opt(s, "height"),
            layers: opt(s, "layers"),
            feed_layer: opt(s, "feedLayer"),
            blanket_at: opt(s, "blanketAt"),
            v0max: opt(&p, "v0max"),
            v0: opt(&p, "v0"),
            rh: opt(&p, "rh"),
            rp: opt(&p, "rp"),
            fns: opt(&p, "fns"),
            xt: opt(&p, "Xt"),
        }
    });
    let par = v
        .get("par")
        .and_then(|p| p.as_object())
        .map(|o| o.iter().map(|(k, x)| (k.clone(), x.as_f64().unwrap())).collect())
        .unwrap_or_default();
    Plant {
        tanks,
        qin: opt(v, "Qin").unwrap_or(f64::NAN),
        qint: opt(v, "Qint"),
        qr: opt(v, "Qr").unwrap_or(f64::NAN),
        qw: opt(v, "Qw").unwrap_or(f64::NAN),
        influent: conc_of(&v["influent"]),
        capture: opt(v, "capture"),
        settler,
        t: opt(v, "T"),
        so_sat: opt(v, "soSat"),
        so_sat_from_t: v.get("soSatFromT").and_then(Value::as_bool).unwrap_or(false),
        par,
        init: v.get("init").and_then(|i| i.as_array()).map(|a| a.iter().map(conc_of).collect()),
        settler_init: None,
        max_iter: opt(v, "maxIter"),
        tol: opt(v, "tol"),
    }
}
fn steady_json(r: &Steady) -> Value {
    let sa = r.sludge_age.map_or(Value::Null, |(b, o)| json!({"biomass": n(b), "reactorsOnly": n(o)}));
    let settler = r.settler.as_ref().map_or(Value::Null, |s| {
        json!({
            "area": n(s.area), "height": n(s.height),
            "layers": s.layers.iter().map(|l| json!({"layer": l.layer, "top": n(l.top), "X": n(l.x), "vs": n(l.vs)})).collect::<Vec<_>>(),
            "feedLayer": s.feed_layer, "feedTSS": n(s.feed_tss), "effluentTSS": n(s.effluent_tss), "underflowTSS": n(s.underflow_tss),
            "vup": n(s.vup), "vdn": n(s.vdn), "solidsLoading": n(s.solids_loading),
            "blanket": {"height": n(s.blanket_height), "threshold": n(s.blanket_threshold)},
            "solids": {"in": n(s.solids_in), "out": n(s.solids_out), "residual": n(s.solids_residual), "rel": n(s.solids_rel)},
            "thickening": s.thickening.map_or(Value::Null, n), "thinning": s.thinning.map_or(Value::Null, n),
            "params": {"v0max": n(s.params.v0max), "v0": n(s.params.v0), "rh": n(s.params.rh), "rp": n(s.params.rp), "fns": n(s.params.fns), "Xt": n(s.params.xt)},
        })
    });
    let temp = r.temperature.as_ref().map_or(Value::Null, |t| {
        json!({"T": n(t.t), "factors": obj(t.factors.iter().map(|(k, v)| (*k, n(*v))).collect()), "law": TEMP_LAW, "soSat": n(t.so_sat)})
    });
    let b = &r.balances;
    json!({
        "model": "asm1",
        "tanks": r.tanks.iter().map(|(id, c)| json!({"id": id, "c": conc_json(c)})).collect::<Vec<_>>(),
        "effluent": conc_json(&r.effluent), "waste": conc_json(&r.waste),
        "flows": {"Qin": n(r.flows.qin), "Qint": n(r.flows.qint), "Qr": n(r.flows.qr), "Qw": n(r.flows.qw), "Qe": n(r.flows.qe), "Qu": n(r.flows.qu), "Qt": n(r.flows.qt)},
        "srt": n(r.srt), "sludgeAge": sa, "settler": settler, "temperature": temp, "volume": n(r.volume),
        "balances": {
            "cod": {"in": n(b.cod_in), "out": n(b.cod_out), "reaction": n(b.cod_reaction), "residual": n(b.cod_residual), "rel": n(b.cod_rel)},
            "n": {"in": n(b.n_in), "out": n(b.n_out), "n2Lost": n(b.n2_lost), "residual": n(b.n_residual), "rel": n(b.n_rel)},
            "oxygen": {"used": n(b.oxygen_used), "supplied": n(b.oxygen_supplied), "residual": n(b.oxygen_residual)},
        },
        "converged": r.converged, "iterations": r.iterations, "problems": r.problems, "notes": r.notes,
    })
}
fn par_json(p: &Par) -> Value {
    obj(["YA", "YH", "fP", "iXB", "iXP", "muH", "KS", "KOH", "KNO", "bH", "etag", "etah", "kh", "KX", "muA", "KNH", "bA", "KOA", "ka"]
        .iter()
        .map(|k| (*k, n(p.get(k).unwrap())))
        .collect())
}
fn res<T>(r: Result<T, String>, f: impl Fn(T) -> Value) -> Value {
    match r {
        Ok(v) => json!({"ok": f(v)}),
        Err(e) => json!({"err": e}),
    }
}

#[test]
fn plants_match_js() {
    let d: Value = serde_json::from_str(DATA).unwrap();
    for p in d["plants"].as_array().unwrap() {
        let name = p["name"].as_str().unwrap();
        let plant = plant_of(&p["plant"]);
        let got = plant_steady(&plant);
        let want = &p["result"];
        match (&got, want.get("ok")) {
            (Ok(r), Some(w)) => {
                deq(name, w, &steady_json(r));
                if p.get("compare").is_some() {
                    let c = compare_bsm1(r, BSM1_TOLERANCE);
                    let rows: Vec<Value> = c.rows.iter().map(|x| json!({"what": x.what, "ours": n(x.ours), "published": n(x.published), "deviation": n(x.deviation), "limit": n(x.limit), "within": x.within})).collect();
                    let worst = c.worst.map_or(Value::Null, |i| rows[i].clone());
                    deq(
                        &format!("{name} compare"),
                        &p["cmp"],
                        &json!({"rows": rows, "within": c.within, "total": c.total, "worst": worst}),
                    );
                }
                if p.get("oxygen").is_some() {
                    let o = oxygen_report(r);
                    deq(
                        &format!("{name} oxygen"),
                        &p["oxy"],
                        &json!({"usedKgPerDay": n(o.used_kg_per_day), "suppliedKgPerDay": n(o.supplied_kg_per_day), "problems": o.problems}),
                    );
                }
            }
            (Err(e), None) => assert_eq!(e, want["err"].as_str().unwrap(), "{name}"),
            _ => panic!("{name}: JS {want}, Rust {got:?}"),
        }
    }
}

#[test]
fn calls_match_js() {
    let d: Value = serde_json::from_str(DATA).unwrap();
    let c = &d["calls"];
    let st = |m: [[f64; 13]; 8]| Value::Array(m.iter().map(|r| conc_json(r)).collect());
    deq("stoich", &c["stoich"], &st(stoich(&PAR)));
    let mut p2 = PAR;
    p2.yh = 0.6;
    p2.ya = 0.2;
    p2.fp = 0.1;
    deq("stoichPar", &c["stoichPar"], &st(stoich(&p2)));
    let infl = bsm1_plant().influent;
    let mut concs: Vec<Conc> = Vec::new();
    let mut a = infl;
    for (k, v) in
        [("SS", 5.0), ("SO", 2.0), ("XBH", 2500.0), ("XBA", 150.0), ("XS", 60.0), ("SNO", 8.0), ("SNH", 3.0), ("SND", 1.0), ("XND", 5.0)]
    {
        a[comp_index(k).unwrap()] = v;
    }
    concs.push(a);
    let mut b = [30.0, 70.0, 50.0, 200.0, 28.0, 0.0, 0.0, 0.0, 0.0, 30.0, 7.0, 10.0, 7.0];
    b[comp_index("SO").unwrap()] = 0.0;
    b[comp_index("SNO").unwrap()] = 10.0;
    b[comp_index("XBH").unwrap()] = 1000.0;
    b[comp_index("SS").unwrap()] = 20.0;
    concs.push(b);
    concs.push(conc(&[("SS", -1.0), ("SO", -2.0), ("XBH", 0.0)]));
    concs.push([0.0; 13]);
    // the JS concs 0 and 1 start from the test influent {SI 30, SS 70, ...}, not BSM1's
    let ti = [30.0, 70.0, 50.0, 200.0, 28.0, 0.0, 0.0, 0.0, 0.0, 30.0, 7.0, 10.0, 7.0];
    let mut a = ti;
    for (k, v) in
        [("SS", 5.0), ("SO", 2.0), ("XBH", 2500.0), ("XBA", 150.0), ("XS", 60.0), ("SNO", 8.0), ("SNH", 3.0), ("SND", 1.0), ("XND", 5.0)]
    {
        a[comp_index(k).unwrap()] = v;
    }
    concs[0] = a;
    for (i, cc) in concs.iter().enumerate() {
        deq(&format!("rates {i}"), &c["rates"][i], &Value::Array(rates(cc, &PAR).iter().map(|x| n(*x)).collect()));
        deq(&format!("derivs {i}"), &c["derivs"][i], &conc_json(&derivs(cc, &PAR)));
    }
    for (i, t) in [0.0, 5.0, 10.0, 15.0, 20.0, 30.0, f64::NAN].iter().enumerate() {
        deq(&format!("soSat {i}"), &c["soSat"][i], &res(so_sat_at(*t), n));
    }
    for (i, t) in [10.0, 12.5, 15.0, 8.0, 25.0, f64::NAN, f64::INFINITY].iter().enumerate() {
        let r = res(
            asm1_at_temperature(&PAR, *t),
            |a| json!({"par": par_json(&a.par), "factors": obj(a.factors.iter().map(|(k, v)| (*k, n(*v))).collect()), "problems": a.problems}),
        );
        deq(&format!("atTemp {i}"), &c["atTemp"][i], &r);
    }
    let mut p5 = PAR;
    p5.muh = 5.0;
    deq(
        "atTempPar",
        &c["atTempPar"],
        &res(
            asm1_at_temperature(&p5, 13.0),
            |a| json!({"par": par_json(&a.par), "factors": obj(a.factors.iter().map(|(k, v)| (*k, n(*v))).collect()), "problems": a.problems}),
        ),
    );
    let t300 = Takacs { v0: 300.0, ..TAKACS_BSM1 };
    for (i, (x, m, p)) in
        [(0.0, 3.0, TAKACS_BSM1), (100.0, 0.5, TAKACS_BSM1), (3000.0, 6.8, TAKACS_BSM1), (8000.0, 6.8, TAKACS_BSM1), (2000.0, 5.0, t300)]
            .iter()
            .enumerate()
    {
        deq(&format!("takacs {i}"), &c["takacs"][i], &n(takacs_vs(*x, *m, p)));
    }
    let x10 = [6393.9599, 356.0738, 356.0738, 356.0738, 356.0738, 356.0738, 68.9779, 29.5402, 18.1132, 12.4969];
    let o1 = SettlerFlow { height: 4.0, area: 1500.0, feed_layer: 6, qf: 36892.0, qe: 18061.0, qu: 18831.0, params: TAKACS_BSM1 };
    let o2 = SettlerFlow {
        height: 3.0,
        area: 800.0,
        feed_layer: 4,
        qf: 20000.0,
        qe: 9000.0,
        qu: 11000.0,
        params: Takacs { xt: 2000.0, ..TAKACS_BSM1 },
    };
    deq("settlerRates 0", &c["settlerRates"][0], &Value::Array(settler_rates(&x10, 3285.0, &o1).iter().map(|x| n(*x)).collect()));
    deq(
        "settlerRates 1",
        &c["settlerRates"][1],
        &Value::Array(
            settler_rates(&[5000.0, 4000.0, 3500.0, 3200.0, 3100.0, 3000.0, 2900.0, 100.0, 10.0, 1.0], 3000.0, &o2)
                .iter()
                .map(|x| n(*x))
                .collect(),
        ),
    );
    for (i, (x, h, t)) in
        [(&x10[..], 4.0, 300.0), (&x10[..], 4.0, 7000.0), (&x10[..], 4.0, 10.0), (&[1.0, 2.0][..], 3.0, 0.5)].iter().enumerate()
    {
        deq(&format!("blanket {i}"), &c["blanket"][i], &n(blanket_of(x, *h, *t)));
    }
    for (i, (be, w, b, v, th)) in
        [(2.42, 0.01, 0.025, 0.9, 60.0), (1.79, 0.02, 0.03, 1.1, 45.0), (0.0, 1.0, 1.0, 1.0, 60.0)].iter().enumerate()
    {
        deq(&format!("screen {i}"), &c["screen"][i], &res(screen_loss(*be, *w, *b, *v, *th), n));
    }
    for (i, (q, a, vs)) in [(5000.0, 200.0, 20.0), (5000.0, 200.0, 30.0), (0.0, 1.0, 1.0)].iter().enumerate() {
        deq(
            &format!("ideal {i}"),
            &c["ideal"][i],
            &res(ideal_clarifier(*q, *a, *vs), |(o, r)| json!({"overflowRate": n(o), "removal": n(r)})),
        );
    }
    for (i, e) in [0.4, 1.2].iter().enumerate() {
        deq(&format!("filter {i}"), &c["filter"][i], &res(filter_loss(0.6, 0.0017, 0.0005, *e, 1.0e-6), n));
    }
    for (i, (k, nn, cc, t)) in
        [(0.8, 1.0, 1.5, 10.0), (0.8, 1.3, 1.5, 10.0), (0.8, 1.0, 2.0, 3.0), (-1.0, 1.0, 1.0, 1.0)].iter().enumerate()
    {
        deq(
            &format!("chick {i}"),
            &c["chick"][i],
            &res(chick_watson(*k, *nn, *cc, *t), |(s, l)| json!({"surviving": n(s), "log10": n(l)})),
        );
    }
    for (i, (k, nn, cc, l)) in [(0.8, 1.0, 1.5, 4.0), (0.8, 1.3, 1.5, 3.0), (0.0, 1.0, 1.0, 1.0)].iter().enumerate() {
        deq(&format!("ct {i}"), &c["ct"][i], &res(ct_for(*k, *nn, *cc, *l), n));
    }
    for (i, (v, x, qw, xw, qe, xe)) in
        [(5000.0, 3000.0, 200.0, 8000.0, 0.0, 0.0), (5000.0, 3000.0, 200.0, 8000.0, 9000.0, 12.0), (5000.0, 3000.0, 0.0, 0.0, 0.0, 0.0)]
            .iter()
            .enumerate()
    {
        deq(&format!("srt {i}"), &c["srt"][i], &n(srt_of(*v, *x, *qw, *xw, *qe, *xe)));
    }
    let sp = Plant {
        tanks: vec![
            Tank { id: "A".into(), v: 800.0, aerated: false, kla: 0.0, so_fixed: None },
            Tank { id: "B".into(), v: 1200.0, aerated: true, kla: 0.0, so_fixed: None },
            Tank { id: "C".into(), v: 0.0, aerated: false, kla: 0.0, so_fixed: None },
            Tank { id: "D".into(), v: 1500.0, aerated: false, kla: 0.0, so_fixed: None },
        ],
        ..Plant::default()
    };
    let link = |l: &SiteLink| json!({"id": l.id, "kind": "basin", "volume": n(l.volume), "depth": n(l.depth), "area": n(l.area), "side": n(l.side), "aerated": l.aerated, "note": SITE_NOTE});
    let by = Depths::ByTank(vec![("A".into(), 3.0), ("D".into(), 6.0)]);
    for (i, dp) in [Depths::All(4.0), Depths::All(5.0), by].iter().enumerate() {
        deq(&format!("site {i}"), &c["site"][i], &Value::Array(site_links(&sp, dp).iter().map(link).collect()));
    }
    let bj = |b: BasinPlan| {
        let mut basins = Vec::new();
        for x in &b.basins {
            let mut o = link(&x.link);
            o["polygon"] = json!(x.polygon.iter().map(|p| json!([n(p[0]), n(p[1])])).collect::<Vec<_>>());
            basins.push(o);
        }
        json!({"basins": basins, "geojson": b.geojson, "dxf": b.dxf, "problems": b.problems})
    };
    let one = Plant { tanks: vec![Tank { id: "7".into(), v: 1000.0, aerated: false, kla: 0.0, so_fixed: None }], ..Plant::default() };
    let plans = [
        bj(basin_plan(&sp, &Depths::All(4.0), 5.0, None)),
        bj(basin_plan(&sp, &Depths::ByTank(vec![("A".into(), 3.0)]), 2.0, Some([100.0, 50.0]))),
        bj(basin_plan(&sp, &Depths::All(4.0), -1.0, Some([f64::NAN, 1.0]))),
        bj(basin_plan(&one, &Depths::All(0.0), 5.0, None)),
        bj(basin_plan(&Plant::default(), &Depths::All(4.0), 5.0, None)),
    ];
    for (i, p) in plans.iter().enumerate() {
        deq(&format!("basin {i}"), &c["basin"][i], p);
    }
}
