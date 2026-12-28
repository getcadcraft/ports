//! `class Sim` of cam-sim.js against the JS (`tests/cam_zmap_a2_oracle.mjs`): the Z-map cut move by move, gouges, engraving and
//! edge-break allowances, the report, the turned simulation and `bothSides`. Numbers at 1e-9.

mod a2_common;
use a2_common::replay;
use cc_part::cam_sim::both_sides;
use cc_part::cam_zmap::{Sim, SimModel, SimOpts, SimStock, Watch};
use cc_part::jv;
use serde_json::{Value, json};
use std::rc::Rc;

const DATA: &str = include_str!("data/cam_zmap_a2_oracle.json");

fn nv(x: f64) -> Value {
    jv::num(x)
}
fn n(v: &Value, k: &str) -> f64 {
    jv::as_num(v.get(k)).unwrap_or(f64::NAN)
}
fn sm(a: &[f64]) -> Value {
    let fin: f64 = a.iter().filter(|v| v.is_finite()).sum();
    jv::obj(vec![
        ("n", nv(a.len() as f64)),
        ("sum", nv(fin)),
        ("ninf", nv(a.iter().filter(|v| **v == f64::NEG_INFINITY).count() as f64)),
        ("nnan", nv(a.iter().filter(|v| v.is_nan()).count() as f64)),
        ("sample", Value::Array(a.iter().step_by(37).map(|v| nv(*v)).collect())),
    ])
}
fn smf(a: &[f32]) -> Value {
    sm(&a.iter().map(|v| f64::from(*v)).collect::<Vec<_>>())
}
fn smu(a: &[u8]) -> Value {
    sm(&a.iter().map(|v| f64::from(*v)).collect::<Vec<_>>())
}
fn stock(name: &str) -> SimStock {
    SimStock {
        kind: if name == "cyl" { "cylinder" } else { "box" }.into(),
        min: [0.0, 0.0, -10.0],
        max: [40.0, 30.0, 0.0],
        c: [20.0, 15.0],
        r: if name == "cyl" { 15.0 } else { 0.0 },
    }
}
fn model(sn: &str, hn: &str) -> Rc<SimModel> {
    let h: Box<dyn Fn(f64, f64) -> f64> = match hn {
        "plate" => Box::new(|x, y| if (8.0..=32.0).contains(&x) && (6.0..=24.0).contains(&y) { -4.0 } else { f64::NEG_INFINITY }),
        "hill" => Box::new(|x, y| {
            let r = (x - 20.0).hypot(y - 15.0);
            if r < 12.0 { -3.0 - 0.3 * r } else { f64::NEG_INFINITY }
        }),
        _ => Box::new(|_, _| f64::NEG_INFINITY),
    };
    Rc::new(SimModel { stock: stock(sn), box_min: [8.0, 6.0, -9.0], box_max: [32.0, 24.0, -3.0], height_at: h })
}
fn tool(name: &str) -> Value {
    match name {
        "flat" => json!({"kind": "flat", "d": 6}),
        "ball" => json!({"kind": "ball", "d": 4}),
        "bull" => json!({"kind": "bull", "d": 6, "cornerR": 1}),
        "drill" => json!({"kind": "drill", "d": 5, "angle": 118}),
        _ => json!({"kind": "chamfer", "d": 8, "angle": 90, "tipD": 1}),
    }
}
fn rap(x: f64, y: f64, z: f64) -> Value {
    json!({"k": "rapid", "p": [x, y, z]})
}
fn fed(x: f64, y: f64, z: f64, f: f64) -> Value {
    json!({"k": "feed", "p": [x, y, z], "f": f})
}
fn rows(z: f64, y0: f64, y1: f64, step: f64) -> Vec<Value> {
    let mut m = vec![rap(5.0, y0, 5.0), fed(5.0, y0, z, 500.0)];
    let mut dir = 1.0;
    let mut y = y0;
    while y <= y1 {
        m.push(fed(if dir > 0.0 { 35.0 } else { 5.0 }, y, z, 500.0));
        if y + step <= y1 {
            m.push(fed(if dir > 0.0 { 35.0 } else { 5.0 }, y + step, z, 500.0));
        }
        dir = -dir;
        y += step;
    }
    m.push(rap(if dir > 0.0 { 5.0 } else { 35.0 }, y1, 5.0));
    m
}
fn path(name: &str, tl: &Value) -> Value {
    let pi = std::f64::consts::PI;
    let (moves, extra): (Vec<Value>, Vec<(&str, Value)>) = match name {
        "shallow" => (rows(-2.0, 8.0, 22.0, 4.0), vec![]),
        "deep" => (rows(-6.0, 8.0, 22.0, 4.0), vec![]),
        "gouge" => (rows(-4.5, 10.0, 20.0, 5.0), vec![]),
        "rapid" => (vec![rap(0.0, 15.0, 5.0), rap(0.0, 15.0, -3.0), rap(40.0, 15.0, -3.0), rap(40.0, 15.0, 5.0)], vec![]),
        "ramp" => (
            vec![
                rap(5.0, 5.0, 5.0),
                fed(5.0, 5.0, -1.0, 500.0),
                fed(35.0, 5.0, -4.0, 500.0),
                fed(35.0, 25.0, -4.0, 500.0),
                fed(5.0, 25.0, -1.0, 500.0),
            ],
            vec![],
        ),
        "arcs" => (
            vec![
                rap(20.0, 15.0, 5.0),
                fed(20.0, 15.0, -3.0, 500.0),
                fed(26.0, 15.0, -3.0, 500.0),
                json!({"k": "arc", "p": [20, 21, -3], "c": [20, 15], "sw": pi / 2.0, "f": 300}),
                json!({"k": "arc", "p": [14, 15, -5], "c": [20, 15], "sw": pi / 2.0, "f": 300}),
                fed(14.0, 15.0, -3.0, 500.0),
            ],
            vec![],
        ),
        "plunge" => (vec![rap(10.0, 10.0, 5.0), fed(10.0, 10.0, -8.0, 100.0), fed(10.0, 10.0, -2.0, 100.0)], vec![]),
        "engrave" => (rows(-5.0, 10.0, 20.0, 5.0), vec![("info", json!({"engraveDepth": 1.5}))]),
        "engraveDeep" => (rows(-6.5, 10.0, 20.0, 5.0), vec![("info", json!({"engraveDepth": 1.5}))]),
        "breaks" => (
            vec![rap(5.0, 6.0, 5.0), fed(5.0, 6.0, -4.4, 500.0), fed(35.0, 6.0, -4.4, 500.0), rap(35.0, 6.0, 5.0)],
            vec![(
                "breaks",
                json!([{"a": [8, 6, -4], "b": [32, 6, -4], "L": 1.5, "depth": 0.5}, {"a": [8, 6, -4], "b": [8, 24, -4], "L": 1.5, "depth": 0.2}]),
            )],
        ),
        "breaksEmpty" => (rows(-4.2, 10.0, 12.0, 2.0), vec![("breaks", json!([]))]),
        _ => (vec![], vec![]),
    };
    let mut p = json!({"op": {"id": name}, "tool": tl, "moves": moves});
    for (k, v) in extra {
        jv::set(&mut p, k, v);
    }
    p
}
fn seq(q: &str) -> Vec<&'static str> {
    match q {
        "a" => vec!["shallow", "deep", "rapid"],
        "b" => vec!["gouge", "ramp", "arcs", "plunge"],
        _ => vec!["engrave", "engraveDeep", "breaks", "breaksEmpty", "empty", "shallow"],
    }
}
fn spots(a: &[[f64; 3]]) -> Value {
    Value::Array(a.iter().map(|p| json!([nv(p[0]), nv(p[1]), nv(p[2])])).collect())
}
fn run_json(r: &cc_part::cam_zmap::RunResult) -> Value {
    let mut o = jv::obj(vec![
        ("removed", nv(r.removed)),
        ("gouges", nv(r.gouges as f64)),
        ("at", spots(&r.at)),
        ("rapidCuts", nv(r.rapid_cuts as f64)),
    ]);
    if let Some(ra) = &r.rapid_at {
        jv::set(&mut o, "rapidAt", spots(ra));
    }
    if let Some(d) = r.deepest {
        jv::set(&mut o, "deepest", nv(d));
    }
    o
}

fn sim_case(i: &Value) -> Result<Value, String> {
    let (sn, hn, qn, tn) = (jv::s(i, "sn"), jv::s(i, "hn"), jv::s(i, "qn"), jv::s(i, "tn"));
    let m = model(sn, hn);
    let mut sim = Sim::new(Rc::clone(&m), SimOpts { cell: 1.0, ..SimOpts::default() })?;
    let tl = tool(tn);
    let mut results = Vec::new();
    for name in seq(qn) {
        results.push(run_json(&sim.run(&path(name, &tl), None, None).map_err(|e| format!("{e:?}"))?));
    }
    let rep = sim.report();
    let mut out = jv::obj(vec![
        ("cell", nv(sim.cell)),
        ("nx", nv(sim.nx as f64)),
        ("ny", nv(sim.ny as f64)),
        ("tolLat", nv(sim.tol_lat)),
        ("results", Value::Array(results)),
    ]);
    jv::set(
        &mut out,
        "report",
        jv::obj(vec![
            ("remaining", nv(rep.remaining)),
            ("maxLeft", nv(rep.max_left)),
            ("gouges", nv(rep.gouges as f64)),
            ("deepest", nv(rep.deepest)),
            ("cell", nv(rep.cell)),
            ("nx", nv(rep.nx as f64)),
            ("ny", nv(rep.ny as f64)),
            ("tolV", nv(rep.tol_v)),
            ("tolLat", nv(rep.tol_lat)),
            ("volume", nv(rep.volume)),
        ]),
    );
    jv::set(&mut out, "volume", nv(sim.volume()));
    jv::set(
        &mut out,
        "at",
        Value::Array(
            [(-1.0, 0.0), (5.0, 5.0), (20.0, 15.0), (39.9, 29.9), (41.0, 3.0), (10.5, 7.5)]
                .iter()
                .map(|(x, y)| nv(sim.at(*x, *y)))
                .collect(),
        ),
    );
    jv::set(
        &mut out,
        "maxIn",
        Value::Array(
            [(20.0, 15.0, 3.0), (0.0, 0.0, 1.0), (45.0, 45.0, 2.0), (20.0, 15.0, 100.0)]
                .iter()
                .map(|(x, y, r)| nv(sim.max_in(*x, *y, *r)))
                .collect(),
        ),
    );
    jv::set(&mut out, "z", sm(&sim.z));
    let dev = sim.deviation();
    jv::set(&mut out, "dev", smf(&dev));
    jv::set(&mut out, "hp", sm(&sim.part_heights()));
    jv::set(&mut out, "gouge", smu(&sim.gouge));
    let mut cols: Vec<Value> = [-1.0, -0.02, 0.0, 0.5, 1.0, 3.0, f64::NAN].iter().map(|d| spots(&[sim.color_at(*d, 1.0)])).collect();
    cols.push(spots(&[sim.color_at(0.3, 0.2)]));
    // `colorAt` answers `[r, g, b]`, not a list of spots
    let cols: Vec<Value> = cols.into_iter().map(|c| c.get(0).cloned().unwrap_or(Value::Null)).collect();
    jv::set(&mut out, "colors", Value::Array(cols));
    let mesh = sim.to_mesh(2, true, 2.0);
    let f64s = |v: &[f32]| v.iter().map(|x| f64::from(*x)).collect::<Vec<_>>();
    jv::set(
        &mut out,
        "mesh",
        jv::obj(vec![
            ("pos", sm(&f64s(&mesh.positions))),
            ("idx", jv::obj(vec![("n", nv(mesh.indices.len() as f64)), ("sum", nv(mesh.indices.iter().map(|x| f64::from(*x)).sum()))])),
            ("col", sm(&f64s(mesh.colors.as_deref().unwrap_or(&[])))),
        ]),
    );
    let mesh1 = sim.to_mesh(1, false, 1.0);
    jv::set(
        &mut out,
        "mesh1",
        jv::obj(vec![
            ("pos", sm(&f64s(&mesh1.positions))),
            ("n", nv(mesh1.indices.len() as f64)),
            ("hasColors", Value::Bool(mesh1.colors.is_some())),
        ]),
    );
    let mut turned = jv::obj(vec![]);
    for about in ["x", "y"] {
        let mut b = sim.turned_sim(Rc::clone(&m), about)?;
        let both = both_sides(&sim.grid(), &b.grid(), about);
        let t = jv::obj(vec![
            ("x0", nv(b.x0)),
            ("y0", nv(b.y0)),
            ("z", sm(&b.z)),
            ("lo", sm(b.lo.as_deref().unwrap_or(&[]))),
            ("inStock", smu(&b.in_stock)),
            (
                "both",
                jv::obj(vec![
                    ("remaining", nv(both.remaining)),
                    ("maxLeft", nv(both.max_left)),
                    ("volume", nv(both.volume)),
                    ("empty", nv(both.empty as f64)),
                ]),
            ),
            ("vol", nv(b.volume())),
        ]);
        jv::set(&mut turned, about, t);
    }
    jv::set(&mut out, "turned", turned);
    jv::set(
        &mut out,
        "log",
        Value::Array(sim.log.iter().map(|(op, r)| json!([op, nv(r.removed), nv(r.gouges as f64), nv(r.rapid_cuts as f64)])).collect()),
    );
    Ok(out)
}

fn answer(f: &str, i: &Value) -> Result<Value, String> {
    Ok(match f {
        "Sim" => sim_case(i)?,
        "watch" => {
            let mut sim = Sim::new(model("box", "plate"), SimOpts { cell: 1.0, ..SimOpts::default() })?;
            let p = path("ramp", &tool("flat"));
            let lead = json!({"k": "rapid", "a": [0, 0, 5], "b": [5, 5, 5], "f": 0, "op": "o1"});
            let mut segs = vec![lead];
            for k in 0..4 {
                segs.push(json!({"k": "feed", "a": [k, 0, 0], "b": [k + 1, 0, 0], "f": 1, "op": "x"}));
            }
            let mut seen: Vec<Value> = Vec::new();
            let start = json!([0, 0, 5]);
            let mut after = |s: &Value| {
                seen.push(Value::String(format!(
                    "{}{}",
                    jv::s(s, "k"),
                    cc_part::js::num_str(jv::as_num(jv::arr(s.get("b")).first()).unwrap_or(f64::NAN))
                )))
            };
            let r = sim.run(&p, Some(&start), Some(Watch { segs: &segs, after: &mut after })).map_err(|e| format!("{e:?}"))?;
            jv::obj(vec![("r", run_json(&r)), ("seen", Value::Array(seen))])
        }
        "ctor" => {
            let mut out = jv::obj(vec![]);
            let big = |x: f64, y: f64| SimStock { kind: "box".into(), min: [0.0, 0.0, -10.0], max: [x, y, 0.0], c: [20.0, 15.0], r: 0.0 };
            let cases: Vec<(&str, SimOpts, SimStock)> = vec![
                ("tol", SimOpts { cell: 0.0, tol_v: 0.05, tol_lat: Some(0.3) }, big(40.0, 30.0)),
                ("coarse", SimOpts { cell: 100.0, ..SimOpts::default() }, big(40.0, 30.0)),
                ("auto", SimOpts::default(), big(1000.0, 800.0)),
                ("huge", SimOpts { cell: 0.01, ..SimOpts::default() }, big(1000.0, 800.0)),
                ("thin", SimOpts::default(), big(0.1, 0.1)),
            ];
            for (name, o, st) in cases {
                let m = Rc::new(SimModel {
                    stock: st,
                    box_min: [0.0, 0.0, -10.0],
                    box_max: [3.0, 4.0, 0.0],
                    height_at: Box::new(|_, _| f64::NEG_INFINITY),
                });
                let v = match Sim::new(m, o) {
                    Ok(s) => jv::obj(vec![
                        ("cell", nv(s.cell)),
                        ("nx", nv(s.nx as f64)),
                        ("ny", nv(s.ny as f64)),
                        ("tolV", nv(s.tol_v)),
                        ("tolLat", nv(s.tol_lat)),
                    ]),
                    Err(e) => jv::obj(vec![("error", Value::String(e))]),
                };
                jv::set(&mut out, name, v);
            }
            out
        }
        other => return Err(format!("unknown fn {other}")),
    })
}

#[test]
fn zmap_sim_matches_the_js() {
    let (n, bad) = replay(DATA, &answer);
    assert!(n >= 60, "cases: {n}");
    assert!(bad.is_empty(), "{} differ, first: {:#?}", bad.len(), bad.iter().take(8).collect::<Vec<_>>());
}
