//! mining.js (0.17.0) against the module run under Node. Expected values are the JavaScript's own:
//!   node min_oracle.mjs > tests/data/mining_oracle.json
//! (overall slope; a small model and its centres; inverse-distance grades with power, radius and a minimum count; block values;
//! the ultimate pit of a synthetic orebody at 45, 55 (4 neighbours) and 30 degrees, an all-waste model and a tiny one, with
//! the maximum flow; grade-tonnage; bench reports; layer cells; nested pits; ramp length; capacity-limited schedules).
//! Large arrays are compared by count, sum and a position-weighted hash, as the script prints them.

mod oracle_util;
use cc_civil::mining as mn;
use oracle_util::assert_same;
use serde_json::{Value, json};

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/mining_oracle.json")).expect("oracle")
}
fn j(x: f64) -> Value {
    cc_civil::js::jnum(x)
}
fn jv(a: &[f64]) -> Value {
    Value::Array(a.iter().map(|x| j(*x)).collect())
}
fn big(nx: usize, ny: usize, nz: usize) -> mn::Model {
    let mut m = mn::Model::new(nx, ny, nz, [10.0, 10.0, 5.0], [0.0, 0.0, 0.0], 2.6);
    for k in 0..nz {
        for jj in 0..ny {
            for i in 0..nx {
                let d = cc_cad::js::hypot(
                    cc_civil::js::hypot3(i as f64 - nx as f64 / 2.0, jj as f64 - ny as f64 / 2.0, 0.0),
                    (k as f64 - nz as f64 * 0.25) * 1.5,
                );
                let idx = m.index(i, jj, k);
                m.grade[idx] = cc_cad::js::max(0.0, 2.2 - d * 0.35);
            }
        }
    }
    m
}
fn sum_pit(r: &mn::Pit) -> Value {
    let hash = r.mined.iter().enumerate().fold(0u64, |h, (i, x)| (h + u64::from(*x) * (i as u64 + 1)) % 1_000_003);
    json!({"mined": r.mined.iter().map(|x| u32::from(*x)).sum::<u32>(), "minedHash": hash, "value": r.value, "ore": r.ore, "waste": r.waste, "blocks": r.blocks, "flow": r.flow, "bound": r.bound})
}
fn bench_json(b: &[mn::Bench]) -> Value {
    Value::Array(
        b.iter()
            .map(|x| json!({"level": x.level, "z": x.z, "ore": x.ore, "waste": x.waste, "grade": x.grade, "strip": j(x.strip)}))
            .collect(),
    )
}

#[test]
fn model_grades_and_pits() {
    let o = oracle();
    let d = std::f64::consts::PI / 180.0;
    assert_same(
        &o["slope"],
        &json!([
            mn::overall_slope(10.0, 70.0 * d, 6.0, 0.0, 1.0),
            mn::overall_slope(15.0, 0.9, 8.0, 12.0, 0.25),
            mn::overall_slope(15.0, 0.9, 8.0, 12.0, 1.0)
        ]),
        "slope",
    );
    let m0 = mn::Model::new(3, 2, 2, [10.0, 20.0, 5.0], [100.0, 200.0, 0.0], 2.7);
    assert_same(
        &o["model"],
        &json!({"vol": m0.volume, "c": m0.centre(1, 1, 1), "idx": m0.index(2, 1, 1), "dens": m0.density, "n": m0.grade.len(), "rock": m0.rock}),
        "model",
    );
    let s = |x, y, z, grade| mn::Sample { x, y, z, grade };
    let samples = [s(105.0, 205.0, 2.5, 1.2), s(125.0, 225.0, 7.5, 0.4), s(115.0, 215.0, 2.5, 3.0), s(160.0, 260.0, 20.0, 5.0)];
    let mut out = Vec::new();
    for (p, r, mi) in [(2.0, f64::INFINITY, 1.0), (3.0, 30.0, 1.0), (1.0, 60.0, 2.0), (2.0, 5.0, 1.0)] {
        let mut m = mn::Model::new(3, 2, 2, [10.0, 20.0, 5.0], [100.0, 200.0, 0.0], 2.7);
        mn::idw(&mut m, &samples, p, r, mi);
        out.push(jv(&m.grade));
    }
    assert_same(&o["idw"], &Value::Array(out), "idw");
    let m1 = big(14, 12, 8);
    let pr = mn::Params { price: 40.0, recovery: 0.9, process_cost: 20.0, mining_cost: 3.0, waste_cost: None };
    let v1 = mn::block_values(&m1, pr.price, pr.recovery, pr.process_cost, pr.mining_cost, None);
    let w = mn::block_values(&m1, 40.0, 0.8, 20.0, 3.0, Some(5.0));
    assert_same(
        &o["vals"],
        &json!({"sum": v1.iter().fold(0.0, |s, x| s + x), "pos": v1.iter().filter(|x| **x > 0.0).count(), "first": v1[..8], "w": w[100..108]}),
        "values",
    );
    let r1 = mn::ultimate_pit(&m1, &v1, 45.0 * d, 8);
    let neg: Vec<f64> = v1.iter().map(|_| -1.0).collect();
    let pits = json!([
        sum_pit(&r1),
        sum_pit(&mn::ultimate_pit(&m1, &v1, 55.0 * d, 4)),
        sum_pit(&mn::ultimate_pit(&m1, &v1, 30.0 * d, 8)),
        sum_pit(&mn::ultimate_pit(&m1, &neg, 45.0 * d, 8)),
        sum_pit(&mn::ultimate_pit(&mn::Model::new(2, 2, 1, [1.0; 3], [0.0; 3], 2.7), &[5.0, -1.0, 3.0, 0.0], 45.0 * d, 8))
    ]);
    assert_same(&o["pit"], &pits, "pit");
    let gt = |a: Vec<(f64, f64, f64)>| Value::Array(a.iter().map(|(c, t, g)| json!({"cutoff": c, "tonnes": t, "grade": g})).collect());
    assert_same(
        &o["gt"],
        &json!([gt(mn::grade_tonnage(&m1, &[0.0, 0.5, 1.0, 2.0, 5.0], None)), gt(mn::grade_tonnage(&m1, &[0.5, 1.5], Some(&r1.mined)))]),
        "grade tonnage",
    );
    let none = vec![0u8; m1.grade.len()];
    assert_same(
        &o["bench"],
        &json!([
            bench_json(&mn::bench_report(&m1, &r1.mined, &v1, 1)),
            bench_json(&mn::bench_report(&m1, &r1.mined, &v1, 3)),
            bench_json(&mn::bench_report(&m1, &none, &v1, 1))
        ]),
        "bench",
    );
    let cells = |k| Value::Array(mn::layer_cells(&m1, &r1.mined, k).iter().map(|(i, jj)| json!([i, jj])).collect());
    assert_same(&o["cells"], &json!([cells(4), cells(7)]), "cells");
    let sm = |r: &mn::Pit, bb| {
        let (value, ore, waste, strip, blocks, benches) = mn::pit_summary(&m1, &v1, r, bb);
        json!({"value": value, "ore": ore, "waste": waste, "strip": j(strip), "blocks": blocks, "benches": bench_json(&benches)})
    };
    assert_same(&o["sum"], &sm(&r1, 2), "summary");
    let fake = mn::Pit { mined: none.clone(), value: 0.0, ore: 0.0, waste: 5.0, blocks: 1, flow: 0.0, bound: 0.0 };
    assert_same(&o["sum0"], &sm(&fake, 1), "summary empty");
}

#[test]
fn nested_ramps_and_schedules() {
    let o = oracle();
    let d = std::f64::consts::PI / 180.0;
    let m1 = big(14, 12, 8);
    let pr = mn::Params { price: 40.0, recovery: 0.9, process_cost: 20.0, mining_cost: 3.0, waste_cost: None };
    let v1 = mn::block_values(&m1, pr.price, pr.recovery, pr.process_cost, pr.mining_cost, None);
    let np = mn::nested_pits(&m1, &pr, &[0.4, 0.6, 0.8, 1.0], 45.0 * d);
    let sp = |r: &mn::Pit| {
        let hash = r.mined.iter().enumerate().fold(0u64, |h, (i, x)| (h + u64::from(*x) * (i as u64 + 1)) % 1_000_003);
        json!({"mined": r.mined.iter().map(|x| u32::from(*x)).sum::<u32>(), "minedHash": hash, "value": r.value, "ore": r.ore, "waste": r.waste, "blocks": r.blocks, "flow": r.flow, "bound": r.bound})
    };
    let nest: Vec<Value> =
        np.iter().map(|n| json!({"factor": n.factor, "vsum": n.values.iter().fold(0.0, |s, x| s + x), "pit": sp(&n.result)})).collect();
    assert_same(&o["nest"], &json!(nest), "nested");
    let np2 = mn::nested_pits(&m1, &pr, &[1.0, 0.5, 0.75], 50.0 * d);
    assert_same(&o["nest2"], &json!(np2.iter().map(|n| json!({"factor": n.factor, "pit": sp(&n.result)})).collect::<Vec<_>>()), "nested 2");
    let rl = |h, g, b| {
        let (p, t) = mn::ramp_length(h, g, b);
        json!({"perBench": j(p), "total": j(t)})
    };
    assert_same(&o["ramp"], &json!([rl(15.0, 0.1, 6.0), rl(15.0, 0.0, 1.0), rl(15.0, 0.08, 1.0)]), "ramp");
    let inf = f64::INFINITY;
    let sch = |oc, mc, dc, per| {
        let s = mn::schedule(&m1, &np, &v1, oc, mc, dc, per);
        let hash = s.period.iter().enumerate().fold(0u64, |h, (i, x)| (h + (i64::from(*x) + 2) as u64 * (i as u64 + 1)) % 1_000_003);
        json!({"periods": s.periods.iter().map(|p| json!({"period": p.period, "ore": p.ore, "waste": p.waste, "grade": p.grade, "cash": p.cash, "pv": p.pv})).collect::<Vec<_>>(),
            "npv": s.npv, "und": s.undiscounted, "unscheduled": s.unscheduled, "per": {"n": s.period.len(), "hash": hash, "neg": s.period.iter().filter(|x| **x < 0).count()}})
    };
    let sched = json!([
        sch(inf, inf, 0.1, 60.0),
        sch(40000.0, 150000.0, 0.08, 20.0),
        sch(40000.0, 150000.0, 0.1, 3.0),
        sch(100.0, 150000.0, 0.1, 60.0),
        sch(inf, 90000.0, 0.0, 60.0)
    ]);
    assert_same(&o["sched"], &sched, "schedule");
}
