//! The pure parts of cam-waterline.js against the JS (`tests/cam_waterline_a2_oracle.mjs`). The drop cutter is a closed-form
//! height function, written the same on both sides. Numbers at 1e-9.

mod a2_common;
use a2_common::replay;
use cc_part::cam_finish::CutDropper;
use cc_part::cam_waterline as w;
use cc_part::jv;
use serde_json::{Value, json};

const DATA: &str = include_str!("data/cam_waterline_a2_oracle.json");

struct Dr {
    kind: String,
    r: f64,
}
impl CutDropper for Dr {
    fn r(&self) -> f64 {
        self.r
    }
    fn ok(&self, _x: f64, _y: f64) -> bool {
        true
    }
    fn tip(&self, x: f64, y: f64) -> f64 {
        let h = |cx: f64, cy: f64, k: f64, top: f64| top - k * (x - cx).hypot(y - cy);
        match self.kind.as_str() {
            "hill" => f64::max(-5.0, h(6.0, 5.0, 0.8, 10.0)),
            "two" => f64::max(f64::max(-5.0, h(3.0, 3.0, 1.2, 8.0)), h(10.0, 8.0, 0.6, 9.0)),
            "step" => {
                if (x - 6.0).abs() < 3.0 && (y - 5.0).abs() < 2.5 {
                    6.0
                } else {
                    0.0
                }
            }
            "ramp" => 0.5 * x + 0.1 * y,
            "flat" => 2.0,
            "ring" => {
                let r = (x - 6.0).hypot(y - 5.0);
                if r > 2.0 && r < 4.0 { 5.0 } else { 1.0 }
            }
            _ => 0.0,
        }
    }
}
fn dr(kind: &str) -> Dr {
    Dr { kind: kind.to_string(), r: 2.0 }
}
fn n(v: &Value, k: &str) -> f64 {
    jv::as_num(v.get(k)).unwrap_or(f64::NAN)
}
fn nv(x: f64) -> Value {
    jv::num(x)
}
fn nums(v: Option<&Value>) -> Vec<f64> {
    jv::arr(v).iter().map(|x| jv::as_num(Some(x)).unwrap_or(f64::NAN)).collect()
}
fn p2s(v: Option<&Value>) -> Vec<[f64; 2]> {
    jv::arr(v)
        .iter()
        .map(|p| {
            let a = nums(Some(p));
            [a.first().copied().unwrap_or(f64::NAN), a.get(1).copied().unwrap_or(f64::NAN)]
        })
        .collect()
}
fn pv(a: &[[f64; 2]]) -> Value {
    Value::Array(a.iter().map(|p| json!([nv(p[0]), nv(p[1])])).collect())
}
fn fl(a: &[f64]) -> Value {
    Value::Array(a.iter().map(|x| nv(*x)).collect())
}
fn ol(o: &w::Outline) -> Value {
    jv::obj(vec![("pts", pv(&o.pts)), ("closed", Value::Bool(o.closed))])
}
fn model_box() -> ([f64; 3], [f64; 3]) {
    ([0.0, 0.0, -2.0], [14.0, 11.0, 10.0])
}
fn grid(kind: &str) -> w::TipGrid {
    let (a, b) = model_box();
    w::outline_grid(&dr(kind), a, b, Some(0.5))
}
fn rloops(kind: &str, z: f64) -> Vec<w::RLoop> {
    w::level_outlines(&dr(kind), &grid(kind), z, 0.02)
        .into_iter()
        .map(|l| w::RLoop { sense: if l.closed { w::area_sign(&l.pts) } else { 0.0 }, pts: l.pts, closed: l.closed })
        .collect()
}

fn answer(f: &str, i: &Value) -> Result<Value, String> {
    let kind = jv::s(i, "kind");
    Ok(match f {
        "outlineGrid" => {
            let small = jv::as_num(i.get("cell")) == Some(0.001);
            let cell = jv::as_num(i.get("cell"));
            let g = if small {
                w::outline_grid(&dr(kind), [0.0; 3], [3.0, 2.0, 1.0], cell)
            } else {
                let (a, b) = model_box();
                w::outline_grid(&dr(kind), a, b, cell)
            };
            if small {
                jv::obj(vec![
                    ("nx", nv(g.nx as f64)),
                    ("ny", nv(g.ny as f64)),
                    ("c", nv(g.c)),
                    ("z", Value::Array(g.z.iter().enumerate().filter(|(k, _)| k % 997 == 0).map(|(_, v)| nv(*v)).collect())),
                ])
            } else {
                jv::obj(vec![
                    ("nx", nv(g.nx as f64)),
                    ("ny", nv(g.ny as f64)),
                    ("x", fl(&g.x)),
                    ("y", fl(&g.y)),
                    ("z", fl(&g.z)),
                    ("c", nv(g.c)),
                ])
            }
        }
        "levelOutlines" => Value::Array(w::level_outlines(&dr(kind), &grid(kind), n(i, "z"), n(i, "tol")).iter().map(ol).collect()),
        "levelThin" => {
            let tol = n(i, "tol");
            Value::Array(
                w::level_outlines(&dr(kind), &grid(kind), n(i, "z"), tol)
                    .iter()
                    .map(|l| {
                        let mut o = ol(l);
                        jv::set(&mut o, "thin", pv(&w::thin(&l.pts, l.closed, tol / 4.0)));
                        jv::set(&mut o, "len", nv(w::length_of(&l.pts, l.closed)));
                        jv::set(&mut o, "sign", nv(w::area_sign(&l.pts)));
                        o
                    })
                    .collect(),
            )
        }
        "steepPieces" => {
            let (d, g, tol) = (dr(kind), grid(kind), n(i, "tol"));
            Value::Array(
                w::level_outlines(&d, &g, n(i, "z"), tol)
                    .iter()
                    .flat_map(|l| w::steep_pieces(&d, l, n(i, "limit"), tol, g.c))
                    .map(|o| ol(&o))
                    .collect(),
            )
        }
        "relate" => {
            let (a, b) = (rloops(kind, n(i, "za")), rloops(kind, n(i, "zb")));
            let gs = w::relate(&a, &b, n(i, "reach"));
            jv::obj(vec![
                ("a", nv(a.len() as f64)),
                ("b", nv(b.len() as f64)),
                (
                    "groups",
                    Value::Array(
                        gs.iter()
                            .map(|g| {
                                jv::obj(vec![
                                    ("up", fl(&g.up.iter().map(|x| *x as f64).collect::<Vec<_>>())),
                                    ("down", fl(&g.down.iter().map(|x| *x as f64).collect::<Vec<_>>())),
                                ])
                            })
                            .collect(),
                    ),
                ),
            ])
        }
        "thin" => pv(&w::thin(&p2s(i.get("pts")), jv::truthy(i.get("closed")), n(i, "eps"))),
        "arcParam" => {
            let pts = p2s(i.get("pts"));
            let closed = jv::truthy(i.get("closed"));
            let a = w::arc_param(&pts, closed, n(i, "from") as usize);
            jv::obj(vec![
                ("length", nv(a.length)),
                ("shares", fl(&a.shares)),
                (
                    "pts",
                    Value::Array(
                        [-1.0, 0.0, 0.1, 0.37, 0.5, 0.99, 1.0, 2.0]
                            .iter()
                            .map(|u| json!([nv(a.point(*u)[0]), nv(a.point(*u)[1])]))
                            .collect(),
                    ),
                ),
            ])
        }
        "lengthOf" => {
            let pts = p2s(i.get("pts"));
            let mut rev = pts.clone();
            rev.reverse();
            json!([nv(w::length_of(&pts, jv::truthy(i.get("closed")))), nv(w::area_sign(&pts)), nv(w::area_sign(&rev))])
        }
        "distSeg" => json!([
            nv(w::dist_seg([1.0, 1.0], [0.0, 0.0], [2.0, 0.0])),
            nv(w::dist_seg([5.0, 1.0], [0.0, 0.0], [2.0, 0.0])),
            nv(w::dist_seg([-3.0, 4.0], [0.0, 0.0], [2.0, 0.0])),
            nv(w::dist_seg([1.0, 1.0], [3.0, 3.0], [3.0, 3.0])),
            nv(w::area_sign(&[])),
            nv(w::area_sign(&[[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]])),
            nv(w::eps_of(0.01)),
            nv(w::eps_of(0.0001)),
            nv(w::eps_of(1.0))
        ]),
        "cutHeights" => {
            let m = i.get("mesh").cloned().unwrap_or(Value::Null);
            let idx: Vec<u32> = nums(m.get("indices")).iter().map(|x| *x as u32).collect();
            fl(&w::cut_heights(&nums(m.get("positions")), &idx, n(i, "top"), n(i, "bottom"), n(i, "step"), n(i, "leave")))
        }
        other => return Err(format!("unknown fn {other}")),
    })
}

#[test]
fn waterline_matches_the_js() {
    let (n, bad) = replay(DATA, &answer);
    assert!(n > 300, "cases: {n}");
    assert!(bad.is_empty(), "{} differ, first: {:#?}", bad.len(), bad.iter().take(6).collect::<Vec<_>>());
}
