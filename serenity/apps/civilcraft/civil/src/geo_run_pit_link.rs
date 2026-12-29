//! geo-run.js (0.17.0) `runPit`, `pitLoops`, `runLink` and `runCover`: the open-pit, microwave-link and coverage calculations run from a
//! saved item in the PROJECT's length unit (every engine works in metres). Items and results are JSON, as in `geo_run.rs`; the typed
//! arrays of the JavaScript (`mined`, `values`, the block model's grade and density) are plain arrays here, and what the JavaScript
//! leaves `undefined` is left out. The ground is a `Surface` (as `ground.elevationAt(x, y)`), or none (a flat zero ground).

use crate::geo_run::to_m;
use crate::js::{arr, jnum, max as jmax, numf, string_of, truthy};
use crate::mining::{self, Model, Params, Sample};
use crate::pit_geom;
use crate::telecom::{self, Antenna, CoverageOpts, LegsIn, Tower, Tx};
use crate::tin::Surface;
use serde_json::{Value, json};

const D2R: f64 = std::f64::consts::PI / 180.0;

/// A field read as a number, or `default` when it is missing or null (JS destructuring defaults; null is not undefined, but the
/// saved items never hold null here).
fn num_or(v: Option<&Value>, default: f64) -> f64 {
    match v {
        Some(x) if !x.is_null() => numf(Some(x)),
        _ => default,
    }
}
fn f(item: &Value, key: &str) -> f64 {
    numf(item.get(key))
}
fn vec3(v: Option<&Value>, k: f64) -> [f64; 3] {
    let a = arr(v);
    let g = |i: usize| a.get(i).map_or(f64::NAN, |x| numf(Some(x)) * k);
    [g(0), g(1), g(2)]
}
fn nums(v: &[f64]) -> Value {
    Value::Array(v.iter().map(|x| jnum(*x)).collect())
}
fn model_json(m: &Model) -> Value {
    json!({ "nx": m.nx, "ny": m.ny, "nz": m.nz, "size": nums(&m.size), "origin": nums(&m.origin), "density": nums(&m.density),
        "grade": nums(&m.grade), "rock": m.rock.iter().map(|r| u32::from(*r)).collect::<Vec<_>>(), "volume": jnum(m.volume) })
}
fn ramp_json(r: &pit_geom::RampRoute) -> Value {
    let mut o = json!({ "pts": r.pts.iter().map(|p| nums(p)).collect::<Vec<_>>(), "length": jnum(r.length), "drop": jnum(r.drop),
        "benches": r.benches.iter().map(|b| json!({ "level": b.level, "run": jnum(b.run), "perimeter": jnum(b.perimeter), "laps": jnum(b.laps),
            "ringOk": b.ring_ok, "widthOk": b.width_ok, "zTop": jnum(b.z_top), "zBot": jnum(b.z_bot) })).collect::<Vec<_>>(),
        "flags": r.flags });
    if let Some(g) = r.grade {
        o["grade"] = jnum(g);
    }
    if let Some(w) = r.width {
        o["width"] = jnum(w);
    }
    o
}

/// `runPit(p, units)` → `{ model, values, result, phases, plan, ramp, road, problems, slopeUsed, summary, gradeTonnage }`. The error is the
/// JavaScript's TypeError when the haul ramp has no lane to follow.
pub fn run_pit(p: &Value, units: &str) -> Result<Value, String> {
    let k = to_m(units);
    let size = vec3(p.get("size"), k);
    let origin = vec3(p.get("origin"), k);
    let (nx, ny, nz) = (f(p, "nx") as usize, f(p, "ny") as usize, f(p, "nz") as usize);
    let mut model = Model::new(nx, ny, nz, size, origin, num_or(p.get("density"), 2.7));
    let samples: Vec<Sample> = arr(p.get("samples"))
        .iter()
        .map(|s| Sample { x: f(s, "x") * k, y: f(s, "y") * k, z: f(s, "z") * k, grade: f(s, "grade") })
        .collect();
    mining::idw(&mut model, &samples, 2.0, f64::INFINITY, 1.0);
    let (price, recovery) = (f(p, "price"), num_or(p.get("recovery"), 1.0));
    let (process_cost, mining_cost) = (num_or(p.get("processCost"), 0.0), num_or(p.get("miningCost"), 0.0));
    let values = mining::block_values(&model, price, recovery, process_cost, mining_cost, None);
    let ramp_w = num_or(p.get("rampWidth").filter(|v| truthy(Some(v))), 0.0) * k;
    let slope = f(p, "slope") * D2R;
    let slope_rad = if p.get("rampOn").and_then(Value::as_str) == Some("yes") && ramp_w > 0.0 {
        pit_geom::slope_with_ramp(slope, vec3(p.get("size"), 1.0)[2] * k, ramp_w)
    } else {
        slope
    };
    let result = mining::ultimate_pit(&model, &values, slope_rad, 8);
    let mut phases_v = Value::Null;
    let mut plan_v = Value::Null;
    if f(p, "phases") > 0.0 {
        let n = jmax(1.0, crate::js::round(f(p, "phases"))) as usize;
        let factors: Vec<f64> = (0..n).map(|i| if n == 1 { 1.0 } else { 0.4 + (0.6 * i as f64) / (n as f64 - 1.0) }).collect();
        let params = Params { price, recovery, process_cost, mining_cost, waste_cost: None };
        let phases = mining::nested_pits(&model, &params, &factors, slope_rad);
        phases_v = Value::Array(
            phases
                .iter()
                .map(|ph| json!({ "factor": jnum(ph.factor), "values": nums(&ph.values), "result": ph.result.to_json() }))
                .collect(),
        );
        if f(p, "oreCapacity") > 0.0 || f(p, "moveCapacity") > 0.0 {
            let cap = |key: &str| if f(p, key) > 0.0 { f(p, key) } else { f64::INFINITY };
            let discount = num_or(p.get("discount"), 0.1);
            let s = mining::schedule(&model, &phases, &values, cap("oreCapacity"), cap("moveCapacity"), discount, 60.0);
            plan_v = json!({ "periods": s.periods.iter().map(|r| json!({ "period": r.period, "ore": jnum(r.ore), "waste": jnum(r.waste),
                "grade": jnum(r.grade), "cash": jnum(r.cash), "pv": jnum(r.pv) })).collect::<Vec<_>>(),
                "npv": jnum(s.npv), "undiscounted": jnum(s.undiscounted), "period": s.period, "unscheduled": s.unscheduled });
        }
    }
    let (value, ore, waste, strip, blocks, benches) = mining::pit_summary(&model, &values, &result, 1);
    let summary = json!({ "value": jnum(value), "ore": jnum(ore), "waste": jnum(waste), "strip": jnum(strip), "blocks": blocks,
        "benches": benches.iter().map(mining::Bench::to_json).collect::<Vec<_>>() });
    let grade_rate = num_or(p.get("rampGrade").filter(|v| truthy(Some(v))), 0.1);
    let bench_h = vec3(p.get("size"), 1.0)[2] * k;
    let (per, total) = mining::ramp_length(bench_h, grade_rate, jmax(0.0, benches.len() as f64));
    let ramp = json!({ "perBench": jnum(per), "total": jnum(total) });
    let road = if ramp_w > 0.0 {
        Some(pit_geom::ramp_route(&model, &result.mined, grade_rate, ramp_w, None).map_err(str::to_string)?)
    } else {
        None
    };
    let id = if truthy(p.get("name")) { string_of(p.get("name")) } else { string_of(p.get("id")) };
    let problems: Vec<Value> = road
        .as_ref()
        .map(|r| r.flags.iter().filter(|c| *c != "noRamp").map(|c| json!({ "code": format!("pit.ramp.{c}"), "item": id })).collect())
        .unwrap_or_default();
    let top = model.grade.iter().fold(f64::NEG_INFINITY, |a, b| jmax(a, *b));
    let unit = if top.is_nan() || top / 4.0 == 0.0 { 1.0 } else { top / 4.0 };
    let cutoffs: Vec<f64> = [0.0, 0.25, 0.5, 1.0, 2.0, 4.0].iter().map(|v| v * unit).collect();
    let gt: Vec<Value> = mining::grade_tonnage(&model, &cutoffs, Some(&result.mined))
        .iter()
        .map(|(c, t, g)| json!({ "cutoff": jnum(*c), "tonnes": jnum(*t), "grade": jnum(*g) }))
        .collect();
    Ok(
        json!({ "model": model_json(&model), "values": nums(&values), "result": result.to_json(), "phases": phases_v, "plan": plan_v, "ramp": ramp,
        "road": road.as_ref().map_or(Value::Null, ramp_json), "problems": problems, "slopeUsed": jnum(slope_rad / D2R), "summary": summary,
        "gradeTonnage": gt }),
    )
}

/// `pitLoops(r)`: each bench's outline (metres) of a finished pit run (`r` as [`run_pit`] built it, with the model and the mined flags
/// given here): `[{ level, z, loops }]`, the top bench first.
pub fn pit_loops(model: &Model, mined: &[u8]) -> Vec<Value> {
    let mut out = Vec::new();
    for kk in (0..model.nz).rev() {
        let l = pit_geom::bench_loops(model, mined, kk);
        if !l.is_empty() {
            out.push(json!({ "level": kk, "z": jnum(model.origin[2] + (kk as f64 + 1.0) * model.size[2]),
                "loops": l.iter().map(|x| json!({ "pts": x.pts.iter().map(|p| nums(p)).collect::<Vec<_>>(), "area": jnum(x.area), "perimeter": jnum(x.perimeter) })).collect::<Vec<_>>() }));
        }
    }
    out
}

fn ground_fn<'a>(ground: Option<&'a Surface>, k: f64) -> impl Fn(f64, f64) -> f64 + 'a {
    move |x: f64, y: f64| match ground {
        None => 0.0,
        Some(s) => s.elevation_at(x / k, y / k, 1e-9).map_or(f64::NAN, |v| v * k),
    }
}
fn xy(v: Option<&Value>, k: f64) -> (f64, f64) {
    (numf(v.and_then(|p| p.get("x"))) * k, numf(v.and_then(|p| p.get("y"))) * k)
}

/// `runLink(l, units, ground)` → `{ terrain, los, budget, mast, dKm, fspl, availability, tower, legs, problems }`.
pub fn run_link(l: &Value, units: &str, ground: Option<&Surface>) -> Value {
    let k = to_m(units);
    let (a, b) = (xy(l.get("a"), k), xy(l.get("b"), k));
    let ha = numf(l.get("a").and_then(|p| p.get("h"))) * k;
    let hb = numf(l.get("b").and_then(|p| p.get("h"))) * k;
    let g = ground_fn(ground, k);
    let terrain = telecom::terrain_along(&g, a, b, 100);
    let d_km = crate::js::hypot(b.0 - a.0, b.1 - a.1) / 1000.0;
    let (fq, kk, clutter) = (f(l, "f"), f(l, "k"), f(l, "clutter") * k);
    let los = telecom::los_profile(&terrain, ha, hb, fq, kk, clutter);
    let (fspl, pr, margin) = telecom::link_budget(&telecom::Link {
        pt: f(l, "pt"),
        gt: f(l, "gt"),
        gr: f(l, "gr"),
        d_km,
        f_mhz: fq * 1000.0,
        sensitivity: num_or(l.get("sensitivity"), -90.0),
        ..telecom::Link::default()
    });
    let mast = if los.clear { None } else { telecom::mast_height_for(&terrain, hb, fq, kk, 0.6, clutter, 300.0, 2.0) };
    let c = match l.get("terrain") {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(1.0),
        Some(Value::String(s)) => telecom::terrain_c(s).unwrap_or(1.0),
        _ => 1.0,
    };
    let (wm, an, spy, cc) = telecom::availability(d_km, fq, margin, c);
    let tower = if f(l, "towerWidth") > 0.0 {
        let ant = [Antenna { area: f(l, "antennaArea") * k * k, h: ha, cd: Some(1.2) }];
        Some(telecom::tower_base(&Tower {
            height: ha,
            width: f(l, "towerWidth") * k,
            solidity: num_or(l.get("towerSolidity"), 0.3),
            cf: 2.5,
            antennas: &ant,
            v: num_or(l.get("wind"), 40.0),
            rho: 1.225,
            weight: num_or(l.get("towerWeight"), 0.0),
            footing: num_or(l.get("footing"), 0.0) * k,
        }))
    } else {
        None
    };
    let legs = tower.as_ref().map(|t| {
        let mut li = LegsIn::new(f(l, "towerWidth") * k, t.moment);
        li.legs = num_or(l.get("towerLegs"), 4.0) as u8;
        li.vertical = num_or(l.get("towerWeight"), 0.0);
        li.leg_capacity = num_or(l.get("legCapacity"), 0.0);
        li.load_factor = num_or(l.get("loadFactor"), 1.0);
        li.e = num_or(l.get("legE"), 200.0);
        li.i = num_or(l.get("legI"), 0.0);
        li.l = num_or(l.get("legLength"), 0.0) * k;
        li.k = num_or(l.get("legK"), 1.0);
        telecom::tower_legs(&li)
    });
    let mut problems: Vec<Value> = Vec::new();
    if !los.clear {
        let mut p = json!({ "code": "tel.los.blocked" });
        if let Some(m) = &los.min {
            p["clearance"] = jnum(m.clearance);
            p["ratio"] = jnum(m.ratio);
        }
        problems.push(p);
    }
    if margin < 10.0 {
        problems.push(json!({ "code": "tel.margin.low", "margin": jnum(margin) }));
    }
    if let Some(u) = legs.as_ref().and_then(|x| x.utilization).filter(|u| *u > 1.0) {
        problems.push(json!({ "code": "tel.leg.over", "util": jnum(u) }));
    }
    if let Some(u) = legs.as_ref().and_then(|x| x.buckling_util).filter(|u| *u > 1.0) {
        problems.push(json!({ "code": "tel.leg.buckling", "util": jnum(u) }));
    }
    let opt = |v: Option<f64>| v.map_or(Value::Null, jnum);
    json!({
        "terrain": terrain.iter().map(|t| json!({ "d": jnum(t.d), "z": jnum(t.z) })).collect::<Vec<_>>(),
        "los": { "clear": los.clear, "min": los.min.map_or(Value::Null, |m| json!({ "d": jnum(m.d), "clearance": jnum(m.clearance), "ratio": jnum(m.ratio), "F1": jnum(m.f1) })),
            "samples": los.samples.iter().map(|s| json!({ "d": jnum(s.d), "line": jnum(s.line), "obstruction": jnum(s.obstruction), "clearance": jnum(s.clearance), "F1": jnum(s.f1), "ratio": jnum(s.ratio) })).collect::<Vec<_>>(),
            "length": jnum(los.length) },
        "budget": { "fspl": jnum(fspl), "pr": jnum(pr), "margin": jnum(margin) },
        "mast": opt(mast.map(|m| m / k)),
        "dKm": jnum(d_km),
        "fspl": jnum(telecom::fspl(d_km, fq * 1000.0)),
        "availability": { "worstMonth": jnum(wm), "annual": jnum(an), "secondsPerYear": jnum(spy), "C": jnum(cc) },
        "tower": tower.map_or(Value::Null, |t| json!({ "q": jnum(t.q), "shaft": { "force": jnum(t.shaft_force), "moment": jnum(t.shaft_moment) },
            "antennas": { "force": jnum(t.antennas_force), "moment": jnum(t.antennas_moment) }, "shear": jnum(t.shear), "moment": jnum(t.moment),
            "vertical": jnum(t.vertical), "fsOverturn": opt(t.fs_overturn) })),
        "legs": legs.map_or(Value::Null, |g| json!({ "compression": jnum(g.compression), "tension": jnum(g.tension), "utilization": opt(g.utilization),
            "pcr": opt(g.pcr), "bucklingUtil": opt(g.buckling_util) })),
        "problems": problems,
    })
}

/// `runCover(c, units, ground)` → `{ ok, nx, ny, x0, y0, step, pr, covered, cells, farthest, problems }` (metres for the grid), or
/// `{ ok: false, problems }` when the grid would be too fine.
pub fn run_cover(c: &Value, units: &str, ground: Option<&Surface>) -> Value {
    let k = to_m(units);
    let g = ground_fn(ground, k);
    let n = (f(c, "range") / f(c, "step")).floor();
    if n > 150.0 {
        return json!({ "ok": false, "problems": [{ "code": "tel.cover.fine", "cells": jnum((2.0 * n + 1.0).powi(2)) }] });
    }
    let tx = c.get("tx");
    let (tx_x, tx_y) = xy(tx, k);
    let th = numf(tx.and_then(|p| p.get("h"))) * k;
    let sens = f(c, "sensitivity");
    let o = CoverageOpts {
        f: f(c, "f"),
        pt: f(c, "pt"),
        gt: f(c, "gt"),
        gr: f(c, "gr"),
        sensitivity: sens,
        rx_h: f(c, "rxH") * k,
        radius: f(c, "range") * k,
        step: f(c, "step") * k,
        k: f(c, "k"),
        clutter: f(c, "clutter") * k,
        ..CoverageOpts::default()
    };
    let r = telecom::coverage(&g, Tx { x: tx_x, y: tx_y, h: th }, &o);
    let mut far = 0.0;
    for j in 0..r.nx {
        for i in 0..r.nx {
            let p = f64::from(r.pr.get(i + r.nx * j).copied().unwrap_or(f32::NAN));
            if p >= sens {
                far = jmax(far, crate::js::hypot(r.x0 + i as f64 * r.step - tx_x, r.y0 + j as f64 * r.step - tx_y));
            }
        }
    }
    let problems: Vec<Value> = if r.cells == 0 { vec![json!({ "code": "tel.cover.noground" })] } else { Vec::new() };
    json!({ "ok": true, "nx": r.nx, "ny": r.nx, "x0": jnum(r.x0), "y0": jnum(r.y0), "step": jnum(r.step),
        "pr": r.pr.iter().map(|v| jnum(f64::from(*v))).collect::<Vec<_>>(), "covered": jnum(r.covered), "cells": r.cells,
        "farthest": jnum(far / k), "problems": problems })
}
