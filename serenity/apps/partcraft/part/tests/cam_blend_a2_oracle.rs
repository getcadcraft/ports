//! cam-blend.js (+ chain, edgePoints of flow-curve.js) against the JS: `tests/cam_blend_a2_oracle.mjs` ran the 0.17.0 module
//! under node and saved what it answered (`tests/data/cam_blend_a2_oracle.json`); every case is replayed, numbers at 1e-9.

mod a2_common;
use a2_common::replay;
use cc_part::cam_blend as b;
use cc_part::cam_finish::CutDropper;
use cc_part::jv;
use serde_json::{Value, json};

const DATA: &str = include_str!("data/cam_blend_a2_oracle.json");

fn p3(v: &Value) -> [f64; 3] {
    let g = |i: usize| v.get(i).and_then(Value::as_f64).unwrap_or(0.0);
    [g(0), g(1), g(2)]
}
fn pts3(v: &Value) -> Vec<[f64; 3]> {
    jv::arr(Some(v)).iter().map(p3).collect()
}
fn pts_json(p: &[[f64; 3]]) -> Value {
    Value::Array(p.iter().map(|q| jv::pt3(*q)).collect())
}
fn gline_json(l: &b::GLine) -> Value {
    jv::obj(vec![
        ("pts", pts_json(&l.pts)),
        ("closed", json!(l.closed)),
        ("rev", json!(l.rev)),
        ("edges", Value::Array(l.edges.iter().map(|e| jv::num(*e as f64)).collect())),
        ("length", jv::num(l.length)),
        ("error", l.error.map_or(Value::Null, |e| json!(e))),
    ])
}
struct Dr {
    r: f64,
    cx: f64,
    cy: f64,
    rad2: f64,
    wave: f64,
}
impl CutDropper for Dr {
    fn r(&self) -> f64 {
        self.r
    }
    fn ok(&self, x: f64, y: f64) -> bool {
        (x - self.cx) * (x - self.cx) + (y - self.cy) * (y - self.cy) < self.rad2
    }
    fn tip(&self, x: f64, y: f64) -> f64 {
        2.0 + 0.03 * x * y - 0.012 * x * x + 0.008 * y * y + self.wave * ((x - self.cx) % 3.0 - 1.5).abs()
    }
}
fn summary(r: &b::Blended) -> Value {
    let sum: f64 = r.passes.iter().map(|p| p.iter().fold(0.0, |a, q| a + q[0] + 2.0 * q[1])).sum();
    let mut o = jv::obj(vec![
        ("closed", json!(r.closed)),
        ("spacing", jv::num(r.spacing)),
        ("twisted", Value::Array(r.twisted.iter().map(|t| jv::num(*t as f64)).collect())),
        ("error", r.error.map_or(Value::Null, |e| json!(e))),
    ]);
    if let Some((a, c)) = r.lines {
        jv::set(&mut o, "lines", json!([a, c]));
    }
    if let Some(c) = r.count {
        jv::set(&mut o, "count", json!(c));
    }
    jv::set(&mut o, "n", json!(r.passes.len()));
    jv::set(&mut o, "len0", json!(r.passes.first().map_or(0, Vec::len)));
    jv::set(&mut o, "sum", jv::num(sum));
    let pj = |p: Option<&Vec<[f64; 2]>>| p.map_or(Value::Null, |p| Value::Array(p.iter().map(|q| jv::pt2(*q)).collect()));
    jv::set(&mut o, "first", pj(r.passes.first()));
    jv::set(&mut o, "last", pj(r.passes.last()));
    o
}

fn answer(f: &str, i: &Value) -> Result<Value, String> {
    Ok(match f {
        "edgePoints" => b::edge_points(&i["e"]).map_or(Value::Null, |p| pts_json(&p)),
        "edgePath" => b::edge_path(&i["e"]).map_or(Value::Null, |p| pts_json(&p)),
        "chain" => {
            let pieces: Vec<Vec<[f64; 3]>> = jv::arr(i.get("pieces")).iter().map(|p| pts3(&p["pts"])).collect();
            match b::chain(&pieces) {
                Ok(c) => jv::obj(vec![("pts", pts_json(&c.pts)), ("closed", json!(c.closed))]),
                Err((k, at)) => {
                    let vars = match k {
                        "deform.err.flow_branch" => jv::obj(vec![("at", json!(at))]),
                        "deform.err.flow_gap" => jv::obj(vec![("n", jv::num(at.parse::<f64>().unwrap_or(0.0)))]),
                        _ => jv::obj(vec![]),
                    };
                    jv::obj(vec![("error", json!(k)), ("vars", vars)])
                }
            }
        }
        "gatherLines" => {
            let pieces: Vec<b::Piece> =
                jv::arr(i.get("pieces")).iter().map(|p| b::Piece { i: jv::n(p, "i") as i64, pts: pts3(&p["pts"]) }).collect();
            let prefs: Vec<(i64, bool)> =
                jv::arr(i.get("prefs")).iter().map(|p| (jv::n(p, "i") as i64, jv::truthy(p.get("rev")))).collect();
            Value::Array(b::gather_lines(&pieces, &prefs).iter().map(gline_json).collect())
        }
        "nearMiss" => {
            let l = b::gather_lines(
                &[
                    b::Piece { i: 0, pts: vec![[0.0, 0.0, 0.0], [5.0, 0.0, 0.0]] },
                    b::Piece { i: 1, pts: vec![[5.4, 0.0, 0.0], [9.0, 0.0, 0.0]] },
                ],
                &[],
            );
            b::near_miss(&l, jv::n(i, "gap")).map_or(Value::Null, |(a, c)| json!([a, c]))
        }
        "blendPasses" => {
            let lines: Vec<b::BlendIn> = jv::arr(i.get("lines"))
                .iter()
                .map(|l| b::BlendIn { pts: pts3(&l["pts"]), closed: jv::truthy(l.get("closed")), rev: jv::truthy(l.get("rev")) })
                .collect();
            let o = &i["opts"];
            let along = o.get("along").is_none_or(|v| jv::truthy(Some(v)));
            let ds = o.get("ds").and_then(Value::as_f64).unwrap_or(1.0);
            let step = jv::as_num(o.get("stepover")).unwrap_or(f64::NAN);
            summary(&b::blend_passes(&lines, step, along, ds))
        }
        "blendProblem" => {
            let info = &i["info"];
            let pair = info
                .get("lines")
                .and_then(Value::as_array)
                .map(|a| (a[0].as_f64().unwrap_or(0.0) as usize, a[1].as_f64().unwrap_or(0.0) as usize));
            let line = info.get("line").and_then(Value::as_f64).unwrap_or(0.0) as usize;
            json!(b::blend_problem(i["e"].as_str().unwrap_or(""), pair, line))
        }
        "cutPass" => {
            let spec: &[f64] = match jv::s(i, "dn") {
                "smooth" => &[4.0, 10.0, 8.0, 60.0, 0.0],
                "rough" => &[2.0, 10.0, 8.0, 80.0, 0.4],
                "tiny" => &[1.0, 3.0, 3.0, 4.0, 0.1],
                _ => &[8.0, 10.0, 8.0, 500.0, 0.0],
            };
            let dr = Dr { r: spec[0], cx: spec[1], cy: spec[2], rad2: spec[3], wave: spec[4] };
            let pts: Vec<[f64; 2]> = match jv::s(i, "pn") {
                "across" => vec![[0.0, 8.0], [20.0, 8.0]],
                "bent" => vec![[0.0, 0.0], [10.0, 12.0], [20.0, 4.0], [20.0, 16.0]],
                "dup" => vec![[3.0, 3.0], [3.0, 3.0], [15.0, 9.0]],
                "out" => vec![[-30.0, 0.0], [-20.0, 0.0]],
                "short" => vec![[10.0, 8.0]],
                _ => (0..30).map(|k| [k as f64 * 0.7, 8.0 + 4.0 * (k as f64 / 3.0).sin()]).collect(),
            };
            Value::Array(b::cut_pass(&dr, &pts, jv::n(i, "tol")).iter().map(|r| pts_json(r)).collect())
        }
        other => return Err(format!("unknown fn {other}")),
    })
}

#[test]
fn blend_matches_the_js() {
    let (n, bad) = replay(DATA, &answer);
    assert!(n > 100, "cases: {n}");
    assert!(bad.is_empty(), "{} differ, first: {:#?}", bad.len(), bad.iter().take(8).collect::<Vec<_>>());
}
