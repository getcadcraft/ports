//! tool-sweep.js against the JS: `tests/tool_sweep_oracle.mjs` ran the 0.17.0 module under node and saved what it
//! answered (`tests/data/tool_sweep_oracle.json`); every case is replayed here and compared, numbers at 1e-9 (relative).
//! A body that the JS summarised (long) or digested is reduced the same way before the comparison.

use cc_part::tool_sweep as ts;
use cc_part::tool_sweep::{FSeg, Move, Piece, Tool, Topo};
use serde_json::{Value, json};
use std::rc::Rc;

const DATA: &str = include_str!("data/tool_sweep_oracle.json");
const PI: f64 = std::f64::consts::PI;

fn close(a: &Value, b: &Value, path: &str, bad: &mut Vec<String>) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap_or(f64::NAN), y.as_f64().unwrap_or(f64::NAN));
            if (x - y).abs() > 1e-9 * 1.0_f64.max(x.abs()).max(y.abs()) {
                bad.push(format!("{path}: {x} != {y}"));
            }
        }
        (Value::Array(x), Value::Array(y)) => {
            if x.len() != y.len() {
                bad.push(format!("{path}: length {} != {}", x.len(), y.len()));
                return;
            }
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                close(p, q, &format!("{path}[{i}]"), bad);
            }
        }
        (Value::Object(x), Value::Object(y)) => {
            let mut kx: Vec<&String> = x.keys().collect();
            let mut ky: Vec<&String> = y.keys().collect();
            kx.sort();
            ky.sort();
            if kx != ky {
                bad.push(format!("{path}: keys {kx:?} != {ky:?}"));
                return;
            }
            for (k, v) in x {
                close(v, &y[k], &format!("{path}.{k}"), bad);
            }
        }
        (x, y) => {
            if x != y {
                bad.push(format!("{path}: {x} != {y}"));
            }
        }
    }
}

fn nums(v: &Value) -> Vec<f64> {
    v.as_array().map(|a| a.iter().map(|x| x.as_f64().unwrap_or(f64::NAN)).collect()).unwrap_or_default()
}
fn v3(v: &Value) -> [f64; 3] {
    let n = nums(v);
    [n[0], n[1], n[2]]
}
fn p2(v: &Value) -> [f64; 2] {
    let n = nums(v);
    [n[0], n[1]]
}
fn f(v: &Value) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}

fn tool_of(v: &Value) -> Tool {
    Tool {
        kind: v["kind"].as_str().unwrap_or("").to_string(),
        d: v["d"].as_f64().unwrap_or(f64::NAN),
        corner_r: v.get("cornerR").and_then(|x| x.as_f64()).unwrap_or(f64::NAN),
    }
}
fn curve_fn(m: &Value) -> Rc<dyn Fn(f64) -> ([f64; 3], [f64; 3])> {
    let g = |k: &str| f(&m[k]);
    match m["curve"].as_str().unwrap_or("") {
        "sine" => {
            let (len, amp, z0, dz) = (g("len"), g("amp"), g("z0"), g("dz"));
            Rc::new(move |u: f64| ([len * u, amp * (2.0 * PI * u).sin(), z0 + dz * u], [len, amp * 2.0 * PI * (2.0 * PI * u).cos(), dz]))
        }
        "helix" => {
            let (r, turns, z0, dz) = (g("r"), g("turns"), g("z0"), g("dz"));
            Rc::new(move |u: f64| {
                let a = turns * 2.0 * PI * u;
                ([r * a.cos(), r * a.sin(), z0 + dz * u], [-r * turns * 2.0 * PI * a.sin(), r * turns * 2.0 * PI * a.cos(), dz])
            })
        }
        _ => Rc::new(|u: f64| {
            let a = 2.0 * PI * u;
            ([3.0 * a.cos(), 3.0 * a.sin(), 0.0], [-3.0 * 2.0 * PI * a.sin(), 3.0 * 2.0 * PI * a.cos(), 0.0])
        }),
    }
}
fn move_of(m: &Value) -> Move {
    match m["k"].as_str().unwrap_or("") {
        "line" => Move::Line { a: v3(&m["a"]), b: v3(&m["b"]) },
        "arc" => Move::Arc { a: v3(&m["a"]), b: v3(&m["b"]), c: p2(&m["c"]), sweep: f(&m["sweep"]) },
        "arc3" => Move::Arc3 { a: v3(&m["a"]), b: v3(&m["b"]), c: v3(&m["c"]), n: v3(&m["n"]), sweep: f(&m["sweep"]) },
        _ => Move::Curve { f: curve_fn(m) },
    }
}
fn fseg_of(s: &Value) -> FSeg {
    if s.get("rho").is_some() {
        FSeg::Arc { c: p2(&s["c"]), rho: f(&s["rho"]), t0: f(&s["t0"]), span: f(&s["span"]) }
    } else {
        FSeg::Line { a: p2(&s["a"]), b: p2(&s["b"]) }
    }
}

/// `brief` of the oracle: a body as it is, or its summary when the JS found it long.
fn summary(s: &Value) -> Value {
    let mut sum = [0.0; 3];
    for v in s["vertices"].as_array().into_iter().flatten() {
        let n = nums(v);
        for i in 0..3 {
            sum[i] += n[i];
        }
    }
    let mut tsum = 0.0;
    for e in s["edges"].as_array().into_iter().flatten() {
        let t = nums(&e["t"]);
        tsum += t[0] + t[1];
    }
    let faces: Vec<Value> = s["faces"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|f| json!({"name": f["name"], "kind": f["s"]["kind"], "out": f["out"], "loops": f["loops"]}))
        .collect();
    json!({
        "summary": true, "nv": s["vertices"].as_array().map_or(0, |a| a.len()), "vsum": sum, "ne": s["edges"].as_array().map_or(0, |a| a.len()),
        "tsum": tsum, "nf": faces.len(), "faces": faces, "box": s["box"], "place": s.get("place").cloned().unwrap_or(Value::Null),
        "ridge": s.get("ridge").cloned().unwrap_or(json!(false)),
    })
}
fn digest(s: &Value) -> Value {
    let Value::Object(o) = summary(s) else { return Value::Null };
    let mut o = o;
    o.remove("summary");
    o.insert("digest".into(), json!(true));
    let fs: Vec<Value> = o["faces"].as_array().into_iter().flatten().map(|f| json!({"name": f["name"], "kind": f["kind"], "out": f["out"], "loops": f["loops"].as_array().map(|l| l.iter().map(|x| x.as_array().map_or(0, |a| a.len())).collect::<Vec<_>>())})).collect();
    let fs = if fs.len() > 24 { fs[..12].iter().chain(fs[fs.len() - 12..].iter()).cloned().collect() } else { fs };
    o.insert("faces".into(), Value::Array(fs));
    o.remove("tsum_");
    Value::Object(o)
}
/// What the oracle wrote for a body: as it is, summarised or digested, as the expected side says.
fn reduce(actual: &Value, expected: &Value) -> Value {
    if expected.get("summary").is_some() {
        summary(actual)
    } else if expected.get("digest").is_some() {
        digest(actual)
    } else {
        actual.clone()
    }
}
fn pieces(list: &[Piece]) -> Value {
    let d: Vec<Value> = list
        .iter()
        .map(|p| json!({"move": p.move_.map_or(Value::Null, |m| json!(m)), "fit": p.fit, "topo": digest(&p.topo.to_json())}))
        .collect();
    let sum = |k: &str| d.iter().map(|p| p["topo"][k].as_f64().unwrap_or(0.0)).sum::<f64>();
    let items: Vec<Value> = if d.len() > 20 { d[..5].iter().chain(d[d.len() - 5..].iter()).cloned().collect() } else { d.clone() };
    json!({"n": d.len(), "nf": sum("nf"), "nv": sum("nv"), "ne": sum("ne"), "items": items})
}
fn topo_list(l: &[Topo], expected: &Value) -> Value {
    Value::Array(l.iter().enumerate().map(|(i, t)| reduce(&t.to_json(), &expected[i])).collect())
}
fn shape_json(s: &ts::Shape) -> Value {
    let kind = match s.kind {
        ts::Kind::Flat => "flat",
        ts::Kind::Ball => "ball",
        ts::Kind::Bull => "bull",
        ts::Kind::Sphere => "sphere",
    };
    json!({"kind": kind, "R": s.r, "a": s.a, "c": s.c})
}

fn run(case: &Value) -> Result<Value, String> {
    let input = &case["input"];
    let expected = &case["out"]["ok"];
    let top = f(&input["top"]);
    let tag = input["tag"].as_str().unwrap_or("tool").to_string();
    let e = |x: ts::SweepRefuse| x.code;
    match case["fn"].as_str().unwrap_or("") {
        "toolShape" => ts::tool_shape(&tool_of(&input["tool"])).map(|s| shape_json(&s)).map_err(e),
        "toolVolume" => ts::tool_volume(&tool_of(&input["tool"]), top).map(|v| json!(v)).map_err(e),
        "linePiece" => ts::line_piece(&tool_of(&input["tool"]), v3(&input["p0"]), v3(&input["p1"]), top, &tag)
            .map(|t| reduce(&t.to_json(), expected))
            .map_err(e),
        "arcPiece" => {
            ts::arc_piece(&tool_of(&input["tool"]), v3(&input["p0"]), v3(&input["p1"]), p2(&input["c"]), f(&input["sweep"]), top, &tag)
                .map(|t| reduce(&t.to_json(), expected))
                .map_err(e)
        }
        "pathPieces" => {
            let moves: Vec<Move> = input["moves"].as_array().into_iter().flatten().map(move_of).collect();
            ts::path_pieces(&tool_of(&input["tool"]), &moves, top, &tag).map(|l| pieces(&l)).map_err(e)
        }
        "regionOutline" => {
            let segs: Vec<FSeg> = input["segs"].as_array().into_iter().flatten().map(fseg_of).collect();
            ts::region_outline(&segs, f(&input["R"]))
                .map(|loops| {
                    Value::Array(
                        loops
                            .iter()
                            .map(|l| {
                                let edges: Vec<Value> = l
                                    .edges
                                    .iter()
                                    .map(|x| {
                                        if x.line {
                                            json!({"line": true, "c": null, "r": null, "t0": null, "t1": null, "from": x.from, "to": x.to, "id": x.prim.id})
                                        } else {
                                            json!({"line": false, "c": x.c, "r": x.r, "t0": x.t0, "t1": x.t1, "from": x.from, "to": x.to, "id": x.prim.id})
                                        }
                                    })
                                    .collect();
                                json!({"edges": edges, "area": l.area, "npoly": l.poly.len(), "points": l.points})
                            })
                            .collect(),
                    )
                })
                .map_err(e)
        }
        "levelRegion" => {
            let segs: Vec<FSeg> = input["segs"].as_array().into_iter().flatten().map(fseg_of).collect();
            ts::level_region(&segs, f(&input["R"]), f(&input["z"]), top, &tag).map(|l| topo_list(&l, expected)).map_err(e)
        }
        "ridgeRegion" => {
            let segs: Vec<FSeg> = input["segs"].as_array().into_iter().flatten().map(fseg_of).collect();
            let shape = ts::tool_shape(&tool_of(&input["tool"])).map_err(e)?;
            ts::ridge_region(&shape, &segs, f(&input["z"]), top, &tag).map(|l| topo_list(&l, expected)).map_err(e)
        }
        "arcPath" => {
            let p = ts::arc_path(v3(&input["a"]), v3(&input["c"]), v3(&input["n"]), f(&input["sweep"]), f(&input["rise"]));
            Ok(Value::Array(nums(&input["us"]).iter().map(|u| json!([p(*u).0, p(*u).1])).collect()))
        }
        "bsPoint" => {
            let knots = [0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
            let cps = [[0.0, 0.0, 0.0], [1.0, 2.0, 0.0], [3.0, 0.0, 1.0]];
            Ok(Value::Array(
                [0.0, 0.3, 1.0]
                    .iter()
                    .map(|u| json!([ts::bs_point(2, &knots, &cps, None, *u), ts::bs_point(2, &knots, &cps, Some(&[1.0, 2.0, 1.0]), *u)]))
                    .collect(),
            ))
        }
        "sectionCurves" => {
            let shape = ts::tool_shape(&tool_of(&input["tool"])).map_err(e)?;
            let (l, r) = ts::section_curves(&shape, v3(&input["p"]), ts::frame_of(v3(&input["dir"])), top);
            let h = |x: &ts::HalfCurves| json!({"floor": x.floor.as_ref().map_or(Value::Null, |c| c.to_json()), "corner": x.corner.as_ref().map_or(Value::Null, |c| c.to_json()), "wall": x.wall.to_json(), "top": x.top.to_json()});
            Ok(json!({"l": h(&l), "r": h(&r)}))
        }
        "cornerPoint" => {
            let shape = ts::tool_shape(&tool_of(&input["tool"])).map_err(e)?;
            Ok(json!(ts::corner_point(&shape, [1.0, 2.0, 3.0], ts::frame_of(v3(&input["dir"])), f(&input["beta"]), f(&input["psi"]))))
        }
        "fitError" => {
            let shape = ts::tool_shape(&tool_of(&input["tool"])).map_err(e)?;
            let p = curve_fn(&input["m"]);
            ts::fit_error(&shape, &*p, 0.0, 1.0, input["n"].as_u64().unwrap_or(0) as usize).map(|v| json!(v)).map_err(e)
        }
        "slopeSpans" => {
            let p = curve_fn(&input["m"]);
            Ok(Value::Array(ts::slope_spans(&*p).iter().map(|s| json!({"u0": s.u0, "u1": s.u1, "slope": s.slope})).collect()))
        }
        "chords" => {
            let p = curve_fn(&input["m"]);
            let c = ts::chords(&*p, 0.1, 0.9);
            let sum = c.iter().fold([0.0, 0.0, 0.0], |a, q| [a[0] + q[0], a[1] + q[1], a[2] + q[2]]);
            Ok(json!({"n": c.len(), "sum": sum, "first": c.first(), "last": c.last()}))
        }
        "bend" => {
            let p = curve_fn(&input["m"]);
            Ok(json!(ts::bend(&*p, 0.0, 1.0, input["level"].as_bool().unwrap_or(false))))
        }
        "turnOf" => Ok(json!(ts::turn_of(v3(&input["t1"]), v3(&input["t2"])))),
        "arcBs" => {
            let d = ts::arc_bs(v3(&input["c"]), v3(&input["x"]), v3(&input["y"]), f(&input["r"]), f(&input["t0"]), f(&input["t1"]));
            Ok(json!({"deg": d.deg, "knots": d.knots, "cps": d.cps, "w": d.w}))
        }
        "ballFollows" => {
            let pair = |v: &Value| [v3(&v[0]), v3(&v[1])];
            Ok(json!(ts::ball_follows(f(&input["R"]), pair(&input["g"]), pair(&input["h"]), f(&input["gl"]), f(&input["hl"]))))
        }
        "segDist" => Ok(json!(ts::seg_dist(&fseg_of(&input["g"]), p2(&input["p"])))),
        "meets" => {
            let prim = |v: &Value| {
                if v.get("c").is_some() {
                    ts::circle_prim(p2(&v["c"]), f(&v["r"]), f(&v["t0"]), f(&v["span"]))
                } else {
                    ts::line_prim(p2(&v["a"]), p2(&v["b"]), String::new(), p2(&v["a"]), p2(&v["b"]), 0.0)
                }
            };
            Ok(json!(ts::meets(&prim(&input["g"]), &prim(&input["h"]))))
        }
        "nurbsSide" => {
            let fr = ts::frame_of(v3(&input["dir"]));
            let g = ts::arc_bs([0.0, 0.0, 0.0], fr.x, fr.y, 3.0, PI / 2.0, 3.0 * PI / 2.0);
            let sf = ts::drawn(&g, [4.0, 0.0, -1.0]);
            Ok(json!([
                ts::nurbs_side(&sf, ts::under(fr, f(&input["beta"]))),
                ts::nurbs_side(&sf, [0.0, 0.0, -1.0]),
                ts::nurbs_side(&sf, [0.0, 0.0, 1.0])
            ]))
        }
        "consts" => Ok(json!({"FIT_TOL": ts::FIT_TOL, "KINDS": ts::KINDS})),
        other => Err(format!("unknown fn {other}")),
    }
}

#[test]
fn tool_sweep_matches_the_js() {
    let data: Value = serde_json::from_str(DATA).expect("oracle json");
    let cases = data["cases"].as_array().expect("cases");
    let mut bad = vec![];
    let mut ok_count = 0;
    for (i, case) in cases.iter().enumerate() {
        let name = format!("#{i} {} {}", case["fn"].as_str().unwrap_or(""), case["input"]["name"].as_str().unwrap_or(""));
        let got = run(case);
        match (&case["out"]["ok"], case["out"].get("error"), got) {
            (_, Some(code), Err(c)) => {
                if code.as_str() != Some(c.as_str()) {
                    bad.push(format!("{name}: error {code} != {c}"));
                }
            }
            (_, Some(code), Ok(_)) => bad.push(format!("{name}: JS refused {code}, Rust answered")),
            (_, None, Err(c)) => bad.push(format!("{name}: Rust refused {c}, JS answered")),
            (want, None, Ok(g)) => {
                ok_count += 1;
                let mut b = vec![];
                close(want, &g, &name, &mut b);
                bad.extend(b.into_iter().take(4));
            }
        }
    }
    assert!(cases.len() > 200);
    assert!(
        bad.is_empty(),
        "{} of {} cases differ ({ok_count} answered):\n{}",
        bad.len(),
        cases.len(),
        bad.iter().take(40).cloned().collect::<Vec<_>>().join("\n")
    );
}
