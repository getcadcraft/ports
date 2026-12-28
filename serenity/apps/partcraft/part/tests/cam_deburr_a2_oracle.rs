//! The model-free parts of cam-deburr.js against the JS (`tests/cam_deburr_a2_oracle.mjs`). Numbers at 1e-9.

mod a2_common;
use a2_common::replay;
use cc_part::cam_deburr as d;
use cc_part::jv;
use serde_json::{Value, json};

const DATA: &str = include_str!("data/cam_deburr_a2_oracle.json");

fn nv(x: f64) -> Value {
    jv::num(x)
}
fn n(v: &Value, k: &str) -> f64 {
    jv::as_num(v.get(k)).unwrap_or(f64::NAN)
}
fn p3(v: Option<&Value>) -> d::P3 {
    let a = jv::arr(v);
    let g = |i: usize| jv::as_num(a.get(i)).unwrap_or(f64::NAN);
    [g(0), g(1), g(2)]
}
fn pv(p: d::P3) -> Value {
    json!([nv(p[0]), nv(p[1]), nv(p[2])])
}
fn cutter(v: &Value) -> d::Cutter {
    if jv::s(v, "kind") == "ball" {
        d::Cutter::Ball { r: n(v, "R") }
    } else {
        d::Cutter::Chamfer { beta: n(v, "beta"), rt: n(v, "rt"), tip_offset: n(v, "tipOffset") }
    }
}
fn edge(v: &Value) -> d::DebEdge {
    d::DebEdge {
        i: n(v, "i") as usize,
        line: jv::arr(v.get("line")).iter().map(|p| p3(Some(p))).collect(),
        at: jv::arr(v.get("at"))
            .iter()
            .map(|a| if a.is_null() { None } else { Some(d::Placed { t: p3(a.get("T")), l: n(a, "L"), depth: n(a, "depth") }) })
            .collect(),
    }
}
fn edge_json(e: &d::DebEdge) -> Value {
    jv::obj(vec![
        ("i", nv(e.i as f64)),
        ("line", Value::Array(e.line.iter().map(|p| pv(*p)).collect())),
        (
            "at",
            Value::Array(
                e.at.iter().map(|a| a.map_or(Value::Null, |x| json!({"T": pv(x.t), "L": nv(x.l), "depth": nv(x.depth)}))).collect(),
            ),
        ),
    ])
}
fn opt_pts(v: Option<&Value>) -> Vec<Option<d::P3>> {
    jv::arr(v).iter().map(|p| if p.is_null() { None } else { Some(p3(Some(p))) }).collect()
}

fn answer(f: &str, i: &Value) -> Result<Value, String> {
    Ok(match f {
        "placeAt" => {
            let e = i.get("e").cloned().unwrap_or(Value::Null);
            match d::place_at(
                p3(e.get("E")),
                p3(e.get("tan")),
                p3(e.get("n1")),
                p3(e.get("n2")),
                p3(e.get("u1")),
                p3(e.get("u2")),
                n(i, "width"),
                cutter(i.get("cu").unwrap_or(&Value::Null)),
            ) {
                d::Place::Why(w) => json!({"why": w}),
                d::Place::At { t, l, depth } => json!({"T": pv(t), "L": nv(l), "depth": nv(depth)}),
            }
        }
        "helpers" => {
            let circ = |a: d::P3, b: d::P3, c: d::P3| {
                d::circle_through(a, b, c).map_or(Value::Null, |(c, r, nn)| json!({"c": pv(c), "r": nv(r), "n": pv(nn)}))
            };
            let tri: Vec<Value> = [
                [0.2, 0.2, 1.0],
                [-1.0, -1.0, 0.0],
                [3.0, 0.0, 0.0],
                [0.0, 3.0, 0.0],
                [2.0, 2.0, 0.0],
                [0.5, 0.5, 4.0],
                [1.2, -0.5, 0.0],
                [-0.5, 1.2, 0.0],
                [5.0, 5.0, 5.0],
            ]
            .iter()
            .map(|p| pv(d::closest_on_tri(*p, [0.0; 3], [2.0, 0.0, 0.0], [0.0, 2.0, 0.0])))
            .collect();
            let l = |s: [f64; 2], e: [f64; 2]| json!({"k": "L", "s": s, "e": e});
            let a = |c: [f64; 2], r: f64, a0: f64, sw: f64| json!({"k": "A", "c": c, "r": r, "a0": a0, "sw": sw});
            let pp = |v: [f64; 2]| json!([nv(v[0]), nv(v[1])]);
            let tau = 6.283_185_307_179_586;
            json!({
                "circle": [circ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [-1.0, 0.0, 0.0]), circ([0.0; 3], [1.0, 0.0, 0.0], [2.0, 0.0, 0.0]), circ([2.0, 1.0, 0.0], [5.0, 3.0, 1.0], [4.0, -2.0, 2.0])],
                "tri": tri,
                "prim": [pp(d::point_on_prim(&l([0.0, 0.0], [4.0, 2.0]), 0.25)), pp(d::point_on_prim(&a([1.0, 1.0], 2.0, 0.5, 2.0), 0.5))],
                "area": [
                    nv(d::loop_area(&[l([0.0, 0.0], [4.0, 0.0]), l([4.0, 0.0], [4.0, 3.0]), l([4.0, 3.0], [0.0, 3.0]), l([0.0, 3.0], [0.0, 0.0])])),
                    nv(d::loop_area(&[a([0.0, 0.0], 2.0, 0.0, tau)])),
                    nv(d::loop_area(&[a([0.0, 0.0], 2.0, 0.0, -tau)]))
                ],
                "seg": [nv(d::seg_distance([1.0, 1.0, 0.0], [0.0; 3], [2.0, 0.0, 0.0])), nv(d::seg_distance([5.0, 1.0, 1.0], [0.0; 3], [2.0, 0.0, 0.0])), nv(d::seg_distance([1.0, 1.0, 1.0], [0.0; 3], [0.0; 3]))],
                "cross": [
                    d::crossing([0.0; 3], [2.0, 2.0, 2.0], [0.0, 2.0, 4.0], [2.0, 0.0, 0.0]).map_or(Value::Null, pv),
                    d::crossing([0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [1.0, 1.0, 0.0]).map_or(Value::Null, pv),
                    d::crossing([0.0; 3], [1.0, 0.0, 0.0], [2.0, -1.0, 0.0], [2.0, 1.0, 0.0]).map_or(Value::Null, pv),
                    d::crossing([0.0; 3], [2.0, 0.0, 0.0], [1.0, -1.0, 6.0], [1.0, 1.0, 2.0]).map_or(Value::Null, pv)
                ],
                "joinTol": [nv(d::join_tol(0.0)), nv(d::join_tol(0.01)), nv(d::join_tol(1e-5))],
            })
        }
        "chainEdges" | "chainPath" => {
            let es: Vec<d::DebEdge> = jv::arr(i.get("es")).iter().map(edge).collect();
            let chains = d::chain_edges(&es, n(i, "tol"));
            if f == "chainEdges" {
                Value::Array(
                    chains
                        .iter()
                        .map(|c| {
                            jv::obj(vec![
                                ("closed", Value::Bool(c.closed)),
                                ("parts", Value::Array(c.parts.iter().map(edge_json).collect())),
                            ])
                        })
                        .collect(),
                )
            } else {
                Value::Array(
                    chains
                        .iter()
                        .map(|c| Value::Array(d::chain_path(c).into_iter().map(|p| p.map_or(Value::Null, pv)).collect()))
                        .collect(),
                )
            }
        }
        "splitPath" => {
            let pts = opt_pts(i.get("pts"));
            let lim = n(i, "lim");
            let (pieces, cut) =
                d::split_path(&pts, jv::truthy(i.get("closed")), &|p| p[2] > lim * 1.4, jv::as_num(i.get("minLen")).unwrap_or(1.0));
            json!({"pieces": pieces.iter().map(|p| json!({"pts": p.pts.iter().map(|q| pv(*q)).collect::<Vec<_>>(), "closed": p.closed})).collect::<Vec<_>>(), "cut": cut})
        }
        "thin" => Value::Array(
            d::thin(&jv::arr(i.get("pts")).iter().map(|p| p3(Some(p))).collect::<Vec<_>>(), n(i, "tol")).into_iter().map(pv).collect(),
        ),
        "deburrCutter" => match d::deburr_cutter(i.get("tool").unwrap_or(&Value::Null), i.get("p").unwrap_or(&Value::Null))? {
            d::Cutter::Ball { r } => json!({"kind": "ball", "R": nv(r)}),
            d::Cutter::Chamfer { beta, rt, tip_offset } => {
                json!({"kind": "chamfer", "beta": nv(beta), "rt": nv(rt), "tipOffset": nv(tip_offset)})
            }
        },
        "surfaceGuard" => {
            let (pos, idx) = mesh(jv::s(i, "mn"));
            let zones: Vec<d::Zone> = zones(jv::s(i, "zn"));
            let r = n(i, "R");
            let all = jv::s(i, "near") == "all";
            let near = move |x0: f64, y0: f64, x1: f64, y1: f64| all || (x1 >= 2.0 && x0 <= 12.0 && y1 >= 1.0 && y0 <= 8.0);
            let g = d::surface_guard(&pos, &idx, &zones, r, &near);
            let mut out = Vec::new();
            for k in 0..24usize {
                let t = [(k % 6) as f64 * 4.0 - 1.0, (k / 6) as f64 * 3.0 - 0.5, [-1.0, 2.5, 6.1, 9.0][k % 4]];
                out.push(Value::Bool(g.hits(t, &|_| 0.0)));
                out.push(Value::Bool(g.hits(t, &|p| r - (r * r - p * p).max(0.0).sqrt())));
            }
            Value::Array(out)
        }
        other => return Err(format!("unknown fn {other}")),
    })
}

fn bx(x0: f64, y0: f64, z0: f64, x1: f64, y1: f64, z1: f64) -> (Vec<f64>, Vec<u32>) {
    (
        vec![x0, y0, z0, x1, y0, z0, x1, y1, z0, x0, y1, z0, x0, y0, z1, x1, y0, z1, x1, y1, z1, x0, y1, z1],
        vec![0, 2, 1, 0, 3, 2, 4, 5, 6, 4, 6, 7, 0, 1, 5, 0, 5, 4, 1, 2, 6, 1, 6, 5, 2, 3, 7, 2, 7, 6, 3, 0, 4, 3, 4, 7],
    )
}
fn mesh(name: &str) -> (Vec<f64>, Vec<u32>) {
    match name {
        "box" => bx(0.0, 0.0, 0.0, 20.0, 12.0, 6.0),
        "step" => {
            let (mut p, mut i) = bx(0.0, 0.0, 0.0, 20.0, 12.0, 3.0);
            let (p2, i2) = bx(6.0, 3.0, 3.0, 14.0, 9.0, 8.0);
            i.extend(i2.iter().map(|k| k + 8));
            p.extend(p2);
            (p, i)
        }
        _ => (vec![0.0, 0.0, 0.0, 30.0, 0.0, 0.0, 0.0, 0.3, 4.0], vec![0, 1, 2]),
    }
}
fn zones(name: &str) -> Vec<d::Zone> {
    match name {
        "top" => {
            vec![d::Zone { a: [0.0, 0.0, 6.0], b: [20.0, 0.0, 6.0], l: 0.5 }, d::Zone { a: [20.0, 0.0, 6.0], b: [20.0, 12.0, 6.0], l: 0.5 }]
        }
        "all" => vec![d::Zone { a: [-5.0, -5.0, 0.0], b: [40.0, 20.0, 9.0], l: 2.0 }],
        _ => vec![],
    }
}

#[test]
fn deburr_geometry_matches_the_js() {
    let (n, bad) = replay(DATA, &answer);
    assert!(n > 500, "cases: {n}");
    assert!(bad.is_empty(), "{} differ, first: {:#?}", bad.len(), bad.iter().take(8).collect::<Vec<_>>());
}
