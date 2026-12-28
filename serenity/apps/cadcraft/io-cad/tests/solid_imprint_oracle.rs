//! solid_imprint.rs (solid-imprint.js; CadCraft 0.17.0) against the JavaScript. `tests/data/solid_imprint_oracle.json` was made by
//! running the reference under node: `node solid_imprint_oracle.mjs <0.17.0 app dir> > data/solid_imprint_oracle.json`
//! (the script builds the solids with model3d.js, calls each function on the inputs it records, and keeps the results; long
//! point lists are summarised: count, first, last, sums).

use cc_cad::entity::Obj;
use cc_cad_geom::geom::Prim;
use cc_io_cad::m3dmodel::{make_box, make_cylinder, make_prism};
use cc_io_cad::solid_imprint::*;
use cc_m3d::def::face_area;
use cc_m3d::model::Model;
use cc_m3d::vec::P3;
use serde_json::{Value, json};

fn same(a: &Value, b: &Value, path: &str) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap(), y.as_f64().unwrap());
            assert!((x - y).abs() <= 1e-9 * (1.0 + x.abs().max(y.abs())), "{path}: {x} vs {y}");
        }
        (Value::Array(x), Value::Array(y)) => {
            assert_eq!(x.len(), y.len(), "{path}: length\n got  {a}\n want {b}");
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                same(p, q, &format!("{path}[{i}]"));
            }
        }
        (Value::Object(x), Value::Object(y)) => {
            let mut kx: Vec<&String> = x.keys().collect();
            let mut ky: Vec<&String> = y.keys().collect();
            kx.sort();
            ky.sort();
            assert_eq!(kx, ky, "{path}: keys\n got  {a}\n want {b}");
            for (k, p) in x {
                same(p, &y[k], &format!("{path}.{k}"));
            }
        }
        (Value::String(x), Value::String(y))
            if (x == "$NaN" && y == "NaN") || (x == "$Inf" && y == "Infinity") || (x == "$-Inf" && y == "-Infinity") => {}
        _ => assert_eq!(a, b, "{path}"),
    }
}

fn t(k: &str) -> String {
    k.to_string()
}
fn p3(v: &Value) -> P3 {
    let a = v.as_array().unwrap();
    [a[0].as_f64().unwrap(), a[1].as_f64().unwrap(), a[2].as_f64().unwrap()]
}
fn sum_pts(p: &[P3]) -> Value {
    let mut s = [0.0; 3];
    for q in p {
        for i in 0..3 {
            s[i] += q[i];
        }
    }
    json!({ "n": p.len(), "first": p.first(), "last": p.last(), "sum": s })
}
fn ser_shape(s: &Shape) -> Value {
    match s {
        Shape::Line { a, b } => json!({ "type": "line", "a": a, "b": b }),
        Shape::Circle { c, r, n } => json!({ "type": "circle", "c": c, "r": r, "n": n }),
        Shape::Arc { c, r, n, a, m, b } => json!({ "type": "arc", "c": c, "r": r, "n": n, "a": a, "m": m, "b": b }),
        Shape::Ellipse { fit, closed, pts } => json!({
            "type": "ellipse", "c": fit.c, "major": fit.major, "n": fit.n, "ratio": fit.ratio, "closed": closed, "pts": sum_pts(pts),
            "params": { "n": fit.params.len(), "sum": fit.params.iter().sum::<f64>() }
        }),
        Shape::Spline { pts, closed, n } => json!({ "type": "spline", "n": n, "closed": closed, "pts": sum_pts(pts) }),
    }
}
fn res(r: Result<usize, ImprintError>) -> Value {
    match r {
        Ok(n) => json!({ "faces": n }),
        Err(e) => json!({ "error": e.key() }),
    }
}
fn edges_of(m: &Model, iid: f64, pick: Option<&Pick>) -> Value {
    let sh = solid_edges(m, &SolidRef::Inst(iid), pick);
    json!({ "shapes": sh.iter().map(ser_shape).collect::<Vec<_>>(), "entities": edge_entities(&sh, 1.0) })
}
fn summary(m: &Model) -> Value {
    let mut out: Vec<Value> = Vec::new();
    for (id, d) in m.defs.iter() {
        let mut curves = serde_json::Map::new();
        for e in d.edges.values() {
            if let Some(c) = &e.curve {
                let k = c.split(':').next().unwrap().to_string();
                let n = curves.get(&k).and_then(Value::as_u64).unwrap_or(0) + 1;
                curves.insert(k, json!(n));
            }
        }
        let area: f64 = d.faces.values().fold(0.0, |s, f| s + face_area(d, f));
        out.push(json!({ "id": id, "verts": d.verts.len(), "edges": d.edges.len(), "faces": d.faces.len(),
            "soft": d.edges.values().filter(|e| e.soft).count(), "curves": curves, "area": area }));
    }
    out.sort_by(|a, b| a["id"].as_str().cmp(&b["id"].as_str()));
    Value::Array(out)
}
fn lp(pts: &[P3], closed: bool, kind: Option<&str>) -> Vec<Path> {
    vec![Path { pts: pts.to_vec(), closed, kind: kind.map(str::to_string) }]
}
fn ent(v: Value) -> Obj {
    v.as_object().unwrap().clone()
}
fn cp(v: Value) -> Vec<Path> {
    curve_paths(&ent(v), 1.0).unwrap()
}
fn prims_json(v: &[Path]) -> Value {
    Value::Array(v.iter().map(|p| json!({ "closed": p.closed, "kind": p.kind, "pts": sum_pts(&p.pts) })).collect())
}
fn all_json(v: &[Path]) -> Value {
    Value::Array(
        v.iter()
            .map(|p| json!({ "closed": p.closed, "kind": p.kind, "pts": if p.pts.len() <= 120 { json!(p.pts) } else { Value::Null } }))
            .collect(),
    )
}
fn boxm(m: &mut Model, a: [f64; 2], b: [f64; 2], z0: f64, h: f64) -> f64 {
    make_box(m, a, b, z0, h, &t).unwrap()
}

fn load() -> Value {
    serde_json::from_str(&std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/solid_imprint_oracle.json")).unwrap())
        .unwrap()
}

#[test]
fn curve_paths_match() {
    let want = &load()["curvePaths"];
    let ents: Vec<(&str, Value)> = vec![
        ("line", json!({ "type": "line", "x1": 0, "y1": 0, "x2": 100, "y2": 50, "z1": 10 })),
        ("line0", json!({ "type": "line", "x1": 1, "y1": 2, "x2": 3, "y2": 4 })),
        ("circle", json!({ "type": "circle", "cx": 100, "cy": 50, "r": 30 })),
        ("circleZ", json!({ "type": "circle", "cx": 100, "cy": 50, "r": 30, "z": 20 })),
        ("circleTilt", json!({ "type": "circle", "cx": 10, "cy": 5, "r": 3, "z": 2, "ext": [0.6, 0, 0.8] })),
        ("circleFlip", json!({ "type": "circle", "cx": 10, "cy": 5, "r": 3, "z": 2, "ext": [0, 0, -1] })),
        ("arc", json!({ "type": "arc", "cx": 0, "cy": 0, "r": 10, "a0": 0.3, "a1": 2.1 })),
        ("arcWrap", json!({ "type": "arc", "cx": 0, "cy": 0, "r": 10, "a0": 5, "a1": 1 })),
        ("arcZero", json!({ "type": "arc", "cx": 0, "cy": 0, "r": 10, "a0": 1, "a1": 1 })),
        ("ellipse", json!({ "type": "ellipse", "cx": 5, "cy": 5, "mx": 10, "my": 0, "ratio": 0.5, "t0": 0, "t1": 0 })),
        ("ellipsePart", json!({ "type": "ellipse", "cx": 5, "cy": 5, "mx": 10, "my": 3, "ratio": 0.4, "t0": 0.5, "t1": 2.5 })),
        (
            "spline",
            json!({ "type": "spline", "degree": 3, "ctrl": [{"x":0,"y":0},{"x":10,"y":20},{"x":30,"y":-10},{"x":50,"y":10}], "knots": [0,0,0,0,1,1,1,1] }),
        ),
        ("polyStraight", json!({ "type": "poly", "closed": true, "pts": [{"x":0,"y":0},{"x":10,"y":0},{"x":10,"y":10},{"x":0,"y":10}] })),
        (
            "polyBulge",
            json!({ "type": "poly", "closed": false, "pts": [{"x":0,"y":0,"b":0},{"x":10,"y":0,"b":0.5},{"x":20,"y":10,"b":0},{"x":30,"y":10,"b":-0.3},{"x":40,"y":0}] }),
        ),
        (
            "polyBulgeClosed",
            json!({ "type": "poly", "closed": true, "pts": [{"x":0,"y":0,"b":0.4},{"x":10,"y":0,"b":0},{"x":10,"y":10,"b":0.2},{"x":0,"y":10}] }),
        ),
        ("polyOne", json!({ "type": "poly", "pts": [{"x":0,"y":0}] })),
        ("text", json!({ "type": "text", "x": 0, "y": 0, "h": 1, "s": "a" })),
    ];
    let mut checked = 0;
    for (name, e) in &ents {
        let got = curve_paths(&ent(e.clone()), 0.001);
        let w = &want[name];
        match got {
            None => assert!(w.is_null(), "{name}: wanted {w}"),
            Some(g) => {
                same(&prims_json(&g), w, name);
                same(&all_json(&g), &want[format!("{name}_all")], &format!("{name}_all"));
                checked += 1;
            }
        }
    }
    assert!(checked >= 14);
    assert!(curve_paths(&ent(json!({ "type": "line" })), 1.0).is_some());
    assert_eq!(want["null_"], json!(true));
}

fn sq() -> Vec<[f64; 2]> {
    vec![[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]]
}

#[test]
fn clip_functions_match() {
    let w = &load()["inner"];
    let loops_a = vec![sq(), vec![[3.0, 3.0], [3.0, 7.0], [7.0, 7.0], [7.0, 3.0]]];
    let segs = [
        ([-5.0, 5.0], [15.0, 5.0]),
        ([-5.0, 1.0], [15.0, 1.0]),
        ([0.0, -2.0], [0.0, 12.0]),
        ([5.0, -2.0], [5.0, 12.0]),
        ([2.0, 5.0], [8.0, 5.0]),
        ([-5.0, -5.0], [15.0, 15.0]),
        ([1.0, 1.0], [1.0000001, 1.0]),
        ([11.0, 11.0], [20.0, 20.0]),
        ([5.0, 0.0], [5.0, 10.0]),
    ];
    let got: Vec<Value> = segs
        .iter()
        .map(|(a, b)| {
            let (out, on) = clip(*a, *b, &loops_a, 1e-6);
            json!({ "out": out.iter().map(|(x, y)| json!([x, y])).collect::<Vec<_>>(), "on": on })
        })
        .collect();
    same(&Value::Array(got), &w["clip"], "clip");
    let mut outl = Vec::new();
    for l in &loops_a {
        for i in 0..l.len() {
            outl.push((l[i], l[(i + 1) % l.len()]));
        }
    }
    let segs2 = [(segs[0]), (segs[1]), (segs[2]), (segs[4]), (segs[5]), (segs[8])];
    let got: Vec<Value> = segs2
        .iter()
        .map(|(a, b)| {
            let (out, on) = clip_edges(*a, *b, &outl, 1e-6);
            json!({ "out": out.iter().map(|(x, y)| json!([x, y])).collect::<Vec<_>>(), "on": on })
        })
        .collect();
    same(&Value::Array(got), &w["clipEdges"], "clipEdges");
}

fn line_p(n: usize) -> Vec<P3> {
    (0..n).map(|i| [i as f64 * 0.1, i as f64 * 0.2, i as f64 * 0.3]).collect()
}
fn circ_p(n: usize, r: f64, z: f64) -> Vec<P3> {
    (0..n)
        .map(|i| {
            [r * (2.0 * std::f64::consts::PI * i as f64 / n as f64).cos(), r * (2.0 * std::f64::consts::PI * i as f64 / n as f64).sin(), z]
        })
        .collect()
}
fn arc_p(n: usize, r: f64) -> Vec<P3> {
    (0..n).map(|i| [r * (1.5 * i as f64 / (n as f64 - 1.0)).cos(), r * (1.5 * i as f64 / (n as f64 - 1.0)).sin(), 0.0]).collect()
}
fn el_p(n: usize) -> Vec<P3> {
    (0..n)
        .map(|i| {
            let a = 2.0 * std::f64::consts::PI * i as f64 / n as f64;
            [0.8 * a.cos() + 1.0, 0.4 * a.sin() + 2.0, 0.3]
        })
        .collect()
}
fn l_shape() -> Vec<P3> {
    vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 0.5, 0.0], [0.5, 0.5, 0.0], [0.5, 1.0, 0.0], [0.0, 1.0, 0.0]]
}

#[test]
fn point_functions_match() {
    let w = &load()["inner"];
    let mut l7 = l_shape();
    l7.push([0.5, 0.0, 0.0]);
    let cases: Vec<(Vec<P3>, bool)> = vec![
        (line_p(5), false),
        (line_p(2), false),
        (line_p(1), false),
        (circ_p(8, 0.5, 0.1), true),
        (l7, true),
        (vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [2.0, 0.0, 0.0], [2.0, 1.0, 0.0], [2.0, 2.0, 0.0], [0.0, 0.0, 0.0]], true),
        (vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [2.0, 0.0, 0.0], [2.0, 1.0, 0.0], [2.0, 2.0, 0.0]], false),
        (vec![[0.0, 0.0, 0.0], [1.0, 1e-9, 0.0], [2.0, 0.0, 0.0]], false),
    ];
    let got: Vec<Value> = cases.iter().map(|(p, c)| json!(straighten(p, *c))).collect();
    same(&Value::Array(got), &w["straighten"], "straighten");
    let cf = |p: &[P3], tol: f64| circle_fit(p, tol).map_or(Value::Null, |c| json!({ "c": c.c, "n": c.n, "r": c.r }));
    let got = vec![
        cf(&circ_p(12, 0.5, 0.1), 1.5e-6),
        cf(&circ_p(12, 2.0, 0.5), 1.5e-6),
        cf(&arc_p(7, 0.5), 1.5e-6),
        cf(&line_p(5), 1.5e-6),
        cf(&circ_p(2, 0.5, 0.1), 1.5e-6),
        cf(&el_p(12), 1.5e-6),
    ];
    same(&Value::Array(got), &w["circleFit"], "circleFit");
    let ef = |p: &[P3]| {
        ellipse_fit(p, [0.0, 0.0, 1.0])
            .map_or(Value::Null, |r| json!({ "c": r.c, "major": r.major, "n": r.n, "ratio": r.ratio, "params": r.params }))
    };
    let got = vec![ef(&el_p(16)), ef(&el_p(6)), ef(&line_p(8)), ef(&el_p(5))];
    same(&Value::Array(got), &w["ellipseFit"], "ellipseFit");
    let kinds = [None, Some("circle"), Some("arc"), Some("curve")];
    let mut got = Vec::new();
    for (p, c) in [
        (line_p(5), false),
        (circ_p(12, 0.5, 0.1), true),
        (circ_p(12, 0.5, 0.1), false),
        (arc_p(9, 0.5), false),
        (el_p(24), true),
        (el_p(10), false),
        (l_shape(), true),
        (l_shape(), false),
        (circ_p(4, 0.5, 0.0), true),
    ] {
        for k in kinds {
            got.push(json!({ "closed": c, "kind": k, "shapes": shapes_of(&p, c, k).iter().map(ser_shape).collect::<Vec<_>>() }));
        }
    }
    same(&Value::Array(got), &w["shapesOf"], "shapesOf");
    let got = vec![
        json!(max_turn(&l_shape(), true)),
        json!(max_turn(&l_shape(), false)),
        json!(max_turn(&circ_p(12, 0.5, 0.1), true)),
        json!(max_turn(&line_p(4), false)),
    ];
    same(&Value::Array(got), &w["maxTurn"], "maxTurn");
    let got = vec![json!(newell_n(&l_shape())), json!(newell_n(&circ_p(10, 0.5, 0.1))), json!(newell_n(&line_p(4)))];
    same(&Value::Array(got), &w["newellN"], "newellN");
    let got: Vec<Value> = [
        ([0.0, 0.0, 1.0], [1.0, 2.0, 3.0], 0.001),
        ([1.0, 0.0, 0.0], [1.0, 2.0, 3.0], 0.001),
        ([0.6, 0.0, -0.8], [1.0, 2.0, 3.0], 0.001),
        ([0.0, 0.0, -1.0], [1.0, 2.0, 3.0], 1.0),
    ]
    .iter()
    .map(|(n, p, k)| {
        let r = plane_for(*n, *p, *k).unwrap();
        json!({ "level": r.level, "ext": r.ext, "z": r.z, "to": r.to([4.0, 5.0, 6.0]) })
    })
    .collect();
    let want_pf: Vec<Value> = w["planeFor"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| json!({ "level": v["level"], "ext": v["ext"], "z": v["z"], "to": v["to"] }))
        .collect();
    same(&Value::Array(got), &Value::Array(want_pf), "planeFor");
    let ts: Vec<[P3; 3]> = vec![
        [[0.0, 0.0, -1.0], [1.0, 0.0, 1.0], [0.0, 1.0, 1.0]],
        [[0.0, 0.0, 0.5], [1.0, 0.0, 0.5], [0.0, 1.0, 0.5]],
        [[0.0, 0.0, 0.0], [1.0, 0.0, 1.0], [0.0, 1.0, 1.0]],
        [[0.2, 0.2, 0.2], [0.4, 0.2, 0.2], [0.2, 0.4, 0.2]],
        [[0.0, 0.0, -1.0], [1.0, 0.0, -1.0], [0.0, 1.0, 1.0]],
    ];
    let got: Vec<Value> = [(0.0, 0.0, 1.0, 0.0), (0.0, 0.0, 1.0, 0.5), (0.0, 0.0, 1.0, 0.2), (1.0, 0.0, 0.0, 0.3)]
        .iter()
        .map(|(a, b, c, d)| json!(sections(&ts, &cc_m3d::vec::Plane { n: [*a, *b, *c], d: *d }, 1e-6)))
        .collect();
    same(&Value::Array(got), &w["sections"], "sections");
    let segs: Vec<[P3; 2]> = vec![
        [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0]],
        [[1.0, 0.0, 0.0], [2.0, 0.0, 0.0]],
        [[2.0, 0.0, 0.0], [2.0, 1.0, 0.0]],
        [[5.0, 5.0, 0.0], [6.0, 5.0, 0.0]],
        [[9.0, 9.0, 9.0], [8.0, 9.0, 9.0]],
    ];
    let ring_pts = circ_p(16, 0.5, 0.2);
    let ring: Vec<[P3; 2]> = (0..16).map(|i| [ring_pts[i], ring_pts[(i + 1) % 16]]).collect();
    let mut rev = ring.clone();
    rev.reverse();
    let cases: Vec<Vec<[P3; 2]>> = vec![segs, ring.clone(), rev, ring[..10].to_vec(), vec![]];
    let got: Vec<Value> = cases
        .iter()
        .map(|s| {
            json!(join_segments(s, 1e-6).iter().map(|p| json!({ "pts": p.pts, "closed": p.closed, "kind": p.kind })).collect::<Vec<_>>())
        })
        .collect();
    same(&Value::Array(got), &w["joinSegments"], "joinSegments");
    let _ = (Prim::l(0.0, 0.0, 0.0, 0.0), p3(&json!([0, 0, 0])));
}

#[test]
fn solids_match() {
    let want = load();
    let scen = want["scen"].as_array().unwrap();
    let find = |n: &str| scen.iter().find(|s| s["name"] == n).unwrap_or_else(|| panic!("no scenario {n}"));
    let mut seen = 0;
    let check = |name: &str, m: &Model, got: Vec<Value>| {
        let s = find(name);
        let steps = s["steps"].as_array().unwrap();
        assert_eq!(steps.len(), got.len(), "{name}: steps");
        for (i, (g, w)) in got.iter().zip(steps).enumerate() {
            same(g, w, &format!("{name}.steps[{i}]"));
        }
        same(&summary(m), &s["after"], &format!("{name}.after"));
    };
    // box scenarios
    let new_box = || {
        let mut m = Model::new();
        let a = boxm(&mut m, [0.0, 0.0], [1.0, 1.0], 0.0, 0.5);
        (m, a)
    };
    {
        let (mut m, a) = new_box();
        let g = vec![res(imprint_paths(&mut m, a, &lp(&[[-0.1, 0.5, 0.5], [1.1, 0.5, 0.5]], false, None))), edges_of(&m, a, None)];
        check("box_line_across", &m, g);
        seen += 1;
    }
    for (name, pts) in [
        ("box_line_ends_inside", [[0.3, 0.5, 0.5], [0.6, 0.5, 0.5]]),
        ("box_line_off", [[0.3, 0.5, 0.7], [0.6, 0.5, 0.7]]),
        ("box_line_on_edge", [[0.0, 0.0, 0.5], [1.0, 0.0, 0.5]]),
    ] {
        let (mut m, a) = new_box();
        let g = vec![res(imprint_paths(&mut m, a, &lp(&pts, false, None)))];
        check(name, &m, g);
        seen += 1;
    }
    {
        let (mut m, a) = new_box();
        let g1 = res(imprint_paths(&mut m, a, &cp(json!({ "type": "circle", "cx": 0.5, "cy": 0.5, "r": 0.2, "z": 0.5 }))));
        let g2 = edges_of(&m, a, None);
        let g3 = res(imprint_paths(
            &mut m,
            a,
            &cp(json!({ "type": "line", "x1": 0.5, "y1": -0.2, "x2": 0.5, "y2": 1.2, "z1": 0.5, "z2": 0.5 })),
        ));
        let g4 = edges_of(&m, a, None);
        check("box_circle", &m, vec![g1, g2, g3, g4]);
        seen += 1;
    }
    for (name, e) in [
        ("box_circle_cut", json!({ "type": "circle", "cx": 0.9, "cy": 0.5, "r": 0.3, "z": 0.5 })),
        ("box_arc", json!({ "type": "arc", "cx": 0.5, "cy": 0.5, "r": 0.8, "a0": 0, "a1": std::f64::consts::PI, "z": 0.5 })),
        (
            "box_arc_edge",
            json!({ "type": "arc", "cx": 1, "cy": 0.5, "r": 0.3, "a0": std::f64::consts::PI / 2.0, "a1": 3.0 * std::f64::consts::PI / 2.0, "z": 0.5 }),
        ),
        (
            "box_poly",
            json!({ "type": "poly", "closed": true, "z": 0.5, "pts": [{"x":0.2,"y":0.2,"b":0},{"x":0.8,"y":0.2,"b":0.3},{"x":0.8,"y":0.8,"b":0},{"x":0.2,"y":0.8,"b":0}] }),
        ),
    ] {
        let (mut m, a) = new_box();
        let g = vec![res(imprint_paths(&mut m, a, &cp(e))), edges_of(&m, a, None)];
        check(name, &m, g);
        seen += 1;
    }
    {
        let (mut m, a) = new_box();
        let g1 = res(imprint_paths(&mut m, a, &lp(&[[0.0, 0.5, 0.1], [0.0, 0.5, 0.4]], false, None)));
        let g2 = res(imprint_paths(&mut m, a, &lp(&[[0.0, -0.5, 0.25], [0.0, 1.5, 0.25]], false, None)));
        let g3 = edges_of(&m, a, None);
        check("box_side_line", &m, vec![g1, g2, g3]);
        seen += 1;
    }
    {
        let (mut m, _) = new_box();
        let g = vec![res(imprint_paths(&mut m, 9999.0, &lp(&[[0.0, 0.0, 0.0], [1.0, 1.0, 1.0]], false, None)))];
        check("box_missing", &m, g);
        seen += 1;
    }
    {
        let mut m = Model::new();
        let a = make_cylinder(&mut m, [0.0, 0.0], 0.4, 0.0, 1.0, &t).unwrap();
        let g1 = res(imprint_paths(&mut m, a, &lp(&[[-1.0, 0.0, 1.0], [1.0, 0.0, 1.0]], false, None)));
        let g2 = edges_of(&m, a, None);
        let g3 = res(imprint_paths(&mut m, a, &lp(&[[0.4, -0.05, 0.5], [0.4, 0.05, 0.5]], false, None)));
        let g4 = res(imprint_paths(&mut m, a, &cp(json!({ "type": "circle", "cx": 0, "cy": 0, "r": 0.2, "z": 1 }))));
        let g5 = edges_of(&m, a, None);
        check("cylinder", &m, vec![g1, g2, g3, g4, g5]);
        seen += 1;
    }
    {
        let mut m = Model::new();
        let a = boxm(&mut m, [0.0, 0.0], [1.0, 1.0], 0.0, 0.5);
        let b = boxm(&mut m, [0.5, 0.5], [1.5, 1.5], 0.25, 0.5);
        let g1 = res(imprint_solid(&mut m, a, b));
        let g2 = edges_of(&m, a, None);
        let g3 = res(imprint_solid(&mut m, a, b));
        let g4 = res(imprint_solid(&mut m, a, a));
        let g5 = res(imprint_solid(&mut m, a, 777.0));
        check("two_boxes", &m, vec![g1, g2, g3, g4, g5]);
        seen += 1;
    }
    {
        let mut m = Model::new();
        let a = boxm(&mut m, [0.0, 0.0], [2.0, 2.0], 0.0, 1.0);
        let b = make_cylinder(&mut m, [1.0, 1.0], 0.5, 0.5, 1.0, &t).unwrap();
        let g1 = res(imprint_solid(&mut m, a, b));
        let g2 = edges_of(&m, a, None);
        let g3 = res(imprint_solid(&mut m, b, a));
        check("box_and_cylinder", &m, vec![g1, g2, g3]);
        seen += 1;
    }
    {
        let mut m = Model::new();
        let a = boxm(&mut m, [0.0, 0.0], [1.0, 1.0], 0.0, 0.5);
        let b = boxm(&mut m, [5.0, 5.0], [6.0, 6.0], 0.0, 0.5);
        let g = vec![res(imprint_solid(&mut m, a, b))];
        check("apart_boxes", &m, g);
        seen += 1;
    }
    {
        let mut m = Model::new();
        let ring = [[0.0, 0.0], [2.0, 0.0], [2.0, 1.0], [1.0, 1.0], [1.0, 2.0], [0.0, 2.0]];
        let a = make_prism(&mut m, &ring, 0.0, 1.0, "L", &t).unwrap();
        let g1 = edges_of(&m, a, None);
        let (fid, eid) = {
            let root = m.root().unwrap();
            let d = m.def(&root.insts.get(a).unwrap().def).unwrap();
            (d.faces.keys().next().unwrap(), d.edges.keys().nth(2).unwrap())
        };
        let g2 = json!({ "faces": fid,
            "pickFace": edges_of(&m, a, Some(&Pick { faces: vec![fid], edges: vec![] })),
            "pickEdge": edges_of(&m, a, Some(&Pick { faces: vec![], edges: vec![eid] })) });
        let g3 = res(imprint_paths(&mut m, a, &lp(&[[0.5, 0.5, 1.0], [0.5, 0.5, 1.0], [0.5, 1.5, 1.0]], false, None)));
        let g4 = res(imprint_paths(&mut m, a, &lp(&[[-1.0, 0.5, 1.0], [3.0, 0.5, 1.0]], false, None)));
        let g5 = edges_of(&m, a, None);
        check("L_prism", &m, vec![g1, g2, g3, g4, g5]);
        seen += 1;
    }
    {
        let mut m = Model::new();
        let ring: Vec<[f64; 2]> =
            (0..6).map(|i| [(i as f64 * std::f64::consts::PI / 3.0).cos(), (i as f64 * std::f64::consts::PI / 3.0).sin()]).collect();
        let a = make_prism(&mut m, &ring, 0.0, 0.5, "Hex", &t).unwrap();
        let g = vec![edges_of(&m, a, None)];
        check("hex_prism", &m, g);
        seen += 1;
    }
    assert_eq!(seen, scen.len(), "every scenario of the oracle is run");
}
