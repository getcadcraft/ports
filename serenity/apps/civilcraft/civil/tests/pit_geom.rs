//! pit-geom.js (0.17.0) against the module run under Node. Expected values are the JavaScript's own:
//!   node.sh pg_oracle.mjs > tests/data/pit_geom_oracle.json   (a Node script that imports pit-geom.js and mining.js; the
//!   inputs are the eight block models rebuilt below by the same rules as the script: stepped pits, a hole, corner-touching
//!   blocks, an L, narrow benches, nothing mined, everything mined, one block).

mod oracle_util;
use cc_civil::js::jnum;
use cc_civil::mining::Model;
use cc_civil::pit_geom as pg;
use oracle_util::assert_same;
use serde_json::{Value, json};

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/pit_geom_oracle.json")).expect("oracle")
}
type Rule = fn(i64, i64, i64) -> bool;
fn rule(name: &str) -> Rule {
    match name {
        "pit" => |i, j, k| {
            let s = 4 - k;
            i >= s && i < 24 - s && j >= s && j < 20 - s
        },
        "pitHole" => |i, j, k| i >= 1 && i < 13 && j >= 1 && j < 13 && !(i >= 5 && i < 8 && j >= 5 && j < 8 && k < 2),
        "corner" => |i, j, k| (i == 1 && j == 1) || (i == 2 && j == 2) || (k == 0 && (3..5).contains(&i) && (3..5).contains(&j)),
        "L" => |i, j, k| (i >= 2 + k && i < 18 - k && j >= 2 + k && j < 8) || (i >= 2 + k && i < 9 && j >= 2 && j < 18 - k),
        "narrow" => |i, j, k| i >= k && i < 10 - k && j >= k && j < 10 - k - if k == 2 { 3 } else { 0 },
        "empty" => |_, _, _| false,
        _ => |_, _, _| true,
    }
}
fn arr3(v: &Value) -> [f64; 3] {
    let g = |i: usize| v[i].as_f64().unwrap_or(f64::NAN);
    [g(0), g(1), g(2)]
}
fn sum_pts<const N: usize>(p: &[[f64; N]]) -> Value {
    let sum = p.iter().fold(0.0, |s, q| s + q[0] + q[1] * 3.0 + if N > 2 { q[2] * 5.0 } else { 0.0 });
    let j = |q: Option<&[f64; N]>| q.map_or(Value::Null, |q| Value::Array(q.iter().map(|v| jnum(*v)).collect()));
    json!({"n": p.len(), "sum": jnum(sum), "first": j(p.first()), "last": j(p.last())})
}
fn obj_opt(v: Option<f64>) -> Value {
    v.map_or(Value::Null, jnum)
}

#[test]
fn pits() {
    let o = oracle();
    #[allow(clippy::type_complexity)]
    let params: [(&str, [f64; 3], [f64; 3], usize, usize, usize); 8] = [
        ("pit", [10.0, 10.0, 12.0], [1000.0, 2000.0, 300.0], 24, 20, 5),
        ("pitHole", [5.0, 5.0, 5.0], [0.0, 0.0, 0.0], 14, 14, 3),
        ("corner", [1.0, 1.0, 1.0], [0.0, 0.0, 0.0], 6, 6, 2),
        ("L", [8.0, 8.0, 10.0], [-50.0, 40.0, 100.0], 20, 20, 4),
        ("narrow", [5.0, 5.0, 15.0], [0.0, 0.0, 0.0], 10, 10, 3),
        ("empty", [1.0, 1.0, 1.0], [0.0, 0.0, 0.0], 4, 4, 2),
        ("full", [2.0, 2.0, 3.0], [5.0, 5.0, 5.0], 4, 3, 2),
        ("single", [3.0, 3.0, 3.0], [0.0, 0.0, 0.0], 1, 1, 1),
    ];
    for (name, size, origin, nx, ny, nz) in params {
        let inp = &o["in"]["cases"][name];
        assert_eq!(inp["nx"], json!(nx));
        assert_eq!(arr3(&inp["size"]), size);
        let m = Model::new(nx, ny, nz, size, origin, 2.7);
        let mut mined = vec![0u8; nx * ny * nz];
        let f = rule(name);
        for k in 0..nz {
            for j in 0..ny {
                for i in 0..nx {
                    if f(i as i64, j as i64, k as i64) {
                        mined[m.index(i, j, k)] = 1;
                    }
                }
            }
        }
        let e = &o["cases"][name];
        assert_eq!(e["minedCount"], json!(mined.iter().map(|v| *v as u64).sum::<u64>()), "{name} count");
        // benches
        for k in 0..nz {
            let ls = pg::bench_loops(&m, &mined, k);
            let want = e["loops"][k].as_array().expect("loops");
            assert_eq!(ls.len(), want.len(), "{name} loops {k}");
            for (l, w) in ls.iter().zip(want) {
                assert_same(&w["pts"], &sum_pts(&l.pts), &format!("{name} loop pts {k}"));
                assert_same(
                    &json!([w["area"], w["perimeter"]]),
                    &json!([jnum(l.area), jnum(l.perimeter)]),
                    &format!("{name} loop area {k}"),
                );
                if let Some(all) = w.get("all") {
                    let mine: Vec<Value> = l.pts.iter().map(|p| json!([jnum(p[0]), jnum(p[1])])).collect();
                    assert_same(all, &Value::Array(mine), &format!("{name} loop all {k}"));
                }
            }
        }
        let cf = pg::column_floors(&m, &mined);
        assert_same(&e["floors"]["vals"], &Value::Array(cf.iter().map(|v| jnum(*v)).collect()), &format!("{name} floors"));
        // ramps
        let ground_pt = origin;
        let starts = [None, None, Some((ground_pt[0] + 30.0, ground_pt[1] + 30.0)), None, None, None, Some((-1e3, 1e3)), None];
        let gw = [(0.1, 20.0), (0.1, 8.0), (0.08, 12.0), (0.5, 3.0), (0.0, 10.0), (0.05, 0.0), (0.12, 40.0), (f64::NAN, 10.0)];
        for (idx, ((grade, width), start)) in gw.iter().zip(starts).enumerate() {
            let want = &e["ramps"][idx];
            match pg::ramp_route(&m, &mined, *grade, *width, start) {
                Err(_) => assert_eq!(want["throws"], json!(true), "{name} ramp {idx} throws"),
                Ok(r) => {
                    let benches: Vec<Value> = r
                        .benches
                        .iter()
                        .map(|b| json!({"level": b.level, "run": jnum(b.run), "perimeter": jnum(b.perimeter), "laps": jnum(b.laps), "ringOk": b.ring_ok, "widthOk": b.width_ok, "zTop": jnum(b.z_top), "zBot": jnum(b.z_bot)}))
                        .collect();
                    let mut got = json!({"pts": sum_pts(&r.pts), "length": jnum(r.length), "drop": jnum(r.drop), "benches": benches, "flags": r.flags});
                    if let Some(g) = r.grade {
                        got["grade"] = jnum(g);
                        got["width"] = obj_opt(r.width);
                    }
                    // the JavaScript's sum of an empty list has no first / last; compare the rest only when there are points
                    let mut want = want.clone();
                    if r.pts.is_empty() {
                        want["pts"] = got["pts"].clone();
                    }
                    assert_same(&want, &got, &format!("{name} ramp {idx}"));
                }
            }
        }
        // cutting the ground
        let (ox, oy) = (origin[0], origin[1]);
        let ground = move |x: f64, y: f64| -> Option<f64> {
            if name == "L" { if x > 0.0 { None } else { Some(330.0 + 0.01 * x) } } else { Some(330.0 + 0.05 * (x - ox) - 0.02 * (y - oy)) }
        };
        for (mg, want) in [0i64, 1, 2].iter().zip(e["cuts"].as_array().expect("cuts")) {
            let c = pg::cut_nodes(&m, &mined, ground, *mg);
            let sum =
                c.nodes.iter().fold(0.0, |s, q| s + q.x + q.y * 3.0 + q.z * 5.0 + q.ground * 7.0 + q.a as f64 * 11.0 + q.b as f64 * 13.0);
            let nj = |q: Option<&pg::CutNode>| {
                q.map_or(
                    Value::Null,
                    |q| json!({"x": jnum(q.x), "y": jnum(q.y), "z": jnum(q.z), "ground": jnum(q.ground), "a": q.a, "b": q.b}),
                )
            };
            let got = json!({"n": c.nodes.len(), "sum": jnum(sum), "first": nj(c.nodes.first()), "last": nj(c.nodes.last()),
                "box": {"x0": jnum(c.bbox[0]), "y0": jnum(c.bbox[1]), "x1": jnum(c.bbox[2]), "y1": jnum(c.bbox[3])},
                "dug": jnum(c.dug), "belowTop": c.below_top, "nx": c.nx, "ny": c.ny, "margin": c.margin});
            assert_same(want, &got, &format!("{name} cut margin {mg}"));
        }
        let d = pg::cut_nodes(&m, &mined, ground, 2);
        assert_same(&e["cutDefault"], &json!({"n": d.nodes.len(), "dug": jnum(d.dug), "margin": d.margin}), &format!("{name} cut default"));
        let nan = pg::cut_nodes(&m, &mined, |x, _| if x < origin[0] + 20.0 { Some(f64::NAN) } else { Some(340.0) }, 1);
        assert_same(&e["cutNaN"], &json!({"n": nan.nodes.len(), "dug": jnum(nan.dug), "below": nan.below_top}), &format!("{name} cut NaN"));
    }
}

#[test]
fn slope_with_ramp() {
    let o = oracle();
    let got: Vec<Value> = o["in"]["slope"]
        .as_array()
        .expect("slope")
        .iter()
        .map(|c| {
            jnum(pg::slope_with_ramp(
                c[0].as_f64().unwrap_or(f64::NAN),
                c[1].as_f64().unwrap_or(f64::NAN),
                c[2].as_f64().unwrap_or(f64::NAN),
            ))
        })
        .collect();
    assert_same(&o["slope"], &Value::Array(got), "slopeWithRamp");
}
