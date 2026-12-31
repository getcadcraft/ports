//! outline-svg.js (0.17.0) against the JS: `node tests/oracle_js/outline_svg.mjs <partcraft-0.17.0>/app <manifold-3d>/manifold.js >
//! tests/data/outline_svg_oracle.json`. fromLoops and faces.js loopCircles on twelve loop sets (arcs on cylinders, circles, a rounded
//! rectangle, a plate with a hole, hostile ones), fromSketch on four sketches (lines, arcs, circles, fit and control splines, conics,
//! whole and partial ellipses, construction lines, text loops and strokes), chain, faceWithMiddles and topLoops on three meshes (topLoops
//! on the real manifold-3d wasm: loops compared by count, area and sums, not by start vertex), withBridges on nine outlines and eight
//! bridge settings (including the refusal), svgText and dxfParts. Floats to 1e-9.

mod p1common;

use cc_part::faces::{Mesh, planar_groups};
use cc_part::outline_svg::*;
use cc_part::vec::Frame;
use p1common::same;
use serde_json::{Value, json};

const DATA: &str = include_str!("data/outline_svg_oracle.json");

fn f(v: &Value) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}
fn p2(v: &Value) -> [f64; 2] {
    [f(&v[0]), f(&v[1])]
}
fn v3(v: &Value) -> [f64; 3] {
    [f(&v[0]), f(&v[1]), f(&v[2])]
}
fn seg_of(v: &Value) -> Seg {
    match v["k"].as_str() {
        Some("line") => Seg::Line { a: p2(&v["a"]), b: p2(&v["b"]) },
        Some("arc") => Seg::Arc { c: p2(&v["c"]), r: f(&v["r"]), a0: f(&v["a0"]), sweep: f(&v["sweep"]) },
        _ => Seg::Bez { p: [p2(&v["P"][0]), p2(&v["P"][1]), p2(&v["P"][2]), p2(&v["P"][3])] },
    }
}
fn segs_of(v: &Value) -> Vec<Seg> {
    v.as_array().map_or_else(Vec::new, |a| a.iter().map(seg_of).collect())
}
fn outline_of(v: &Value) -> Outline {
    Outline {
        loops: v["loops"].as_array().map_or_else(Vec::new, |a| {
            a.iter().map(|l| OLoop { closed: l["closed"].as_bool().unwrap_or(false), segs: segs_of(&l["segs"]) }).collect()
        }),
    }
}
fn paths_of(v: &Value) -> Vec<OPath> {
    v.as_array().map_or_else(Vec::new, |a| {
        a.iter()
            .map(|p| OPath {
                segs: segs_of(&p["segs"]),
                closed: p["closed"].as_bool().unwrap_or(false),
                group: if p["group"] == "inner" { Part::Inner } else { Part::Outer },
            })
            .collect()
    })
}
fn j_seg(s: &Seg) -> Value {
    match s {
        Seg::Line { a, b } => json!({ "k": "line", "a": a, "b": b }),
        Seg::Arc { c, r, a0, sweep } => json!({ "k": "arc", "c": c, "r": r, "a0": a0, "sweep": sweep }),
        Seg::Bez { p } => json!({ "k": "bez", "P": p }),
    }
}
fn j_loops(o: &Outline) -> Value {
    json!({ "loops": o.loops.iter().map(|l| json!({ "closed": l.closed, "segs": l.segs.iter().map(j_seg).collect::<Vec<_>>() })).collect::<Vec<_>>() })
}
fn j_paths(ps: &[OPath]) -> Value {
    Value::Array(
        ps.iter()
            .map(|p| json!({ "segs": p.segs.iter().map(j_seg).collect::<Vec<_>>(), "closed": p.closed, "group": p.group.id() }))
            .collect(),
    )
}
fn j_bounds(b: &Bounds) -> Value {
    json!({ "x0": b.x0, "y0": b.y0, "x1": b.x1, "y1": b.y1 })
}
fn frame_of(v: &Value) -> Frame {
    Frame { o: v3(&v["o"]), x: v3(&v["x"]), y: v3(&v["y"]), n: v3(&v["n"]) }
}
fn loops_of(v: &Value) -> Vec<Vec<[f64; 2]>> {
    v.as_array().map_or_else(Vec::new, |a| a.iter().map(|l| l.as_array().map_or_else(Vec::new, |q| q.iter().map(p2).collect())).collect())
}
fn mesh_of(tris: &Value) -> Mesh {
    // the JS builder shares equal vertices between triangles; so does this
    let mut positions: Vec<f64> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();
    let mut seen: Vec<[f64; 3]> = Vec::new();
    for t in tris.as_array().map_or(&[][..], Vec::as_slice) {
        for p in t.as_array().map_or(&[][..], Vec::as_slice) {
            let q = v3(p);
            let at = seen.iter().position(|s| *s == q).unwrap_or_else(|| {
                seen.push(q);
                positions.extend(q);
                seen.len() - 1
            });
            indices.push(u32::try_from(at).unwrap_or(0));
        }
    }
    Mesh { positions, indices, tri_face: None }
}
/// (n, |area|, sum x, sum y) of each loop, largest first.
fn summary(loops: &[Vec<[f64; 2]>]) -> Vec<[f64; 4]> {
    let mut out: Vec<[f64; 4]> = loops
        .iter()
        .map(|l| {
            let a = area_of(l).abs();
            [l.len() as f64, a, l.iter().map(|p| p[0]).sum(), l.iter().map(|p| p[1]).sum()]
        })
        .collect();
    out.sort_by(|a, b| {
        b[1].partial_cmp(&a[1]).unwrap_or(std::cmp::Ordering::Equal).then(b[0].partial_cmp(&a[0]).unwrap_or(std::cmp::Ordering::Equal))
    });
    out
}

#[test]
fn outline_svg_matches_the_js() {
    let cases: Vec<Value> = serde_json::from_str(DATA).expect("oracle json");
    let mut bad: Vec<String> = Vec::new();
    let mut counts: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
    for (n, c) in cases.iter().enumerate() {
        let op = c["op"].as_str().unwrap_or("?");
        let inp = &c["input"];
        let want = &c["out"];
        let id = format!("#{n} {op} {}", inp["name"].as_str().unwrap_or(""));
        *counts.entry(op.to_string()).or_default() += 1;
        let mut here: Vec<String> = Vec::new();
        match op {
            "fromLoops" | "loopCircles" => {
                let frame = frame_of(&inp["frame"]);
                let loops = loops_of(&inp["loops"]);
                let faces: Vec<Value> = inp["faces"].as_array().cloned().unwrap_or_default();
                let got = if op == "fromLoops" {
                    j_loops(&from_loops(&frame, &loops, &faces))
                } else {
                    Value::Array(
                        loop_circles(&frame, &loops, &faces)
                            .iter()
                            .map(|x| x.map_or(Value::Null, |(c, r)| json!({ "c": c, "r": r })))
                            .collect(),
                    )
                };
                same(&want["ok"], &got, &id, &mut here);
            }
            "fromSketch" => same(&want["ok"], &j_loops(&from_sketch(&inp["sk"])), &id, &mut here),
            "chain" => {
                let segs = segs_of(&inp["segs"]);
                let o = Outline { loops: chain(&segs, f(&inp["tol"])) };
                same(&want["ok"], &Value::Array(j_loops(&o)["loops"].as_array().cloned().unwrap_or_default()), &id, &mut here);
            }
            "groups" => {
                let (_, groups) = planar_groups(&mesh_of(&inp["tris"]), 1e-5);
                let got: Vec<Value> = groups.iter().map(|g| json!({ "n": g.n, "d": g.d, "tris": g.tris.len() })).collect();
                same(&want["ok"], &Value::Array(got), &id, &mut here);
            }
            "faceWithMiddles" => {
                let mesh = mesh_of(&inp["tris"]);
                let (_, groups) = planar_groups(&mesh, 1e-5);
                let i = usize::try_from(inp["i"].as_u64().unwrap_or(0)).unwrap_or(0);
                match (face_with_middles(&mesh, &groups, i), want.get("err")) {
                    (None, Some(_)) => {}
                    (Some((fr, loops)), None) => {
                        let got = json!({ "frame": { "o": fr.o, "x": fr.x, "y": fr.y, "n": fr.n }, "loops": loops });
                        same(&want["ok"], &got, &id, &mut here);
                    }
                    _ => here.push(format!("{id}: threw / not")),
                }
            }
            "topLoops" => {
                let mesh = mesh_of(&inp["tris"]);
                let got = summary(&top_loops(&mesh));
                let w: Vec<Vec<[f64; 2]>> = want["ok"]
                    .as_array()
                    .map_or_else(Vec::new, |a| a.iter().map(|l| loops_of(&l["pts"]).into_iter().next().unwrap_or_default()).collect());
                let w: Vec<Vec<[f64; 2]>> = want["ok"]
                    .as_array()
                    .map_or(w, |a| a.iter().map(|l| l["pts"].as_array().map_or_else(Vec::new, |q| q.iter().map(p2).collect())).collect());
                let ws = summary(&w);
                if ws.len() != got.len() {
                    here.push(format!("{id}: {} loops, JS {}", got.len(), ws.len()));
                } else {
                    for (a, b) in ws.iter().zip(&got) {
                        if a.iter().zip(b).any(|(x, y)| (x - y).abs() > 1e-6 * (1.0 + x.abs())) {
                            here.push(format!("{id}: loop summary JS {a:?} Rust {b:?}"));
                        }
                    }
                }
            }
            "withBridges" => {
                let o = outline_of(&inp["outline"]);
                let br = inp["bridges"].as_object().map(|b| (f(&b["count"]), f(&b["width"])));
                match (with_bridges(&o, br), want.get("err")) {
                    (Err(e), Some(code)) => {
                        if code != e.code()
                            || (f(&want["width"]) - e.width).abs() > 1e-9
                            || p2(&want["at"]).iter().zip(e.at).any(|(a, b)| (a - b).abs() > 1e-9)
                        {
                            here.push(format!("{id}: refusal differs"));
                        }
                    }
                    (Ok(r), None) => {
                        let b = if r.paths.is_empty() { Value::Null } else { j_bounds(&bounds_of(&r.paths)) };
                        let got = json!({ "paths": j_paths(&r.paths), "outlines": r.outlines, "bridges": r.bridges, "bounds": b });
                        same(&want["ok"], &got, &id, &mut here);
                    }
                    (Ok(_), Some(e)) => here.push(format!("{id}: JS refuses ({e}), Rust does not")),
                    (Err(_), None) => here.push(format!("{id}: Rust refuses, JS does not")),
                }
            }
            "svgText" => {
                let got = svg_text(&paths_of(&inp["paths"]), inp["title"].as_str().unwrap_or(""));
                if want["ok"].as_str() != Some(got.as_str()) {
                    here.push(format!("{id}: svg text differs"));
                }
            }
            "dxfParts" => {
                let d = dxf_parts(&paths_of(&inp["paths"]));
                let segs: Vec<Value> = d
                    .segs
                    .iter()
                    .map(|s| match s {
                        DxfSeg::Circle { c, r } => json!({ "type": "circle", "c": c, "r": r }),
                        DxfSeg::Line { a, b } => json!({ "type": "line", "a": a, "b": b }),
                        DxfSeg::Arc { c, r, a0, a1 } => json!({ "type": "arc", "c": c, "r": r, "a0": a0, "a1": a1 }),
                        DxfSeg::Poly { pts } => json!({ "type": "poly", "pts": pts }),
                    })
                    .collect();
                same(&want["ok"], &json!({ "segs": segs, "bends": [], "box": j_bounds(&d.bx) }), &id, &mut here);
            }
            "boundsOf" => same(&want["ok"], &j_bounds(&bounds_of(&[])), &id, &mut here),
            other => here.push(format!("unknown op {other}")),
        }
        bad.extend(here.into_iter().take(3));
    }
    eprintln!("{counts:?}");
    assert!(bad.is_empty(), "{} differences:\n{}", bad.len(), bad.iter().take(25).cloned().collect::<Vec<_>>().join("\n"));
}
