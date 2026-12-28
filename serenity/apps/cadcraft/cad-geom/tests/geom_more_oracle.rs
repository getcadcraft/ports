//! geom_snap.rs and block_box.rs (geom.js, CadCraft 0.17.0) against the JavaScript. `tests/data/geom_more_oracle.json` was made by
//! running the reference under node: `node geom_more_oracle.mjs <0.17.0 app dir> > data/geom_more_oracle.json` (the script records
//! the inputs it used in the file, and the results).

use cc_cad::Block;
use cc_cad::entity::{Entity, Inf};
use cc_cad::omap::OMap;
use cc_cad_geom::block_box::*;
use cc_cad_geom::geom::*;
use cc_cad_geom::geom_snap::*;
use cc_cad_geom::pick::{Circ, entity_bounds};
use cc_geom::P2;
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
        (Value::Null, Value::String(y)) if y == "NaN" || y == "Infinity" || y == "-Infinity" => {}
        _ => assert_eq!(a, b, "{path}"),
    }
}
fn fl(v: &Value) -> f64 {
    match v {
        Value::String(s) if s == "NaN" => f64::NAN,
        Value::String(s) if s == "Infinity" => f64::INFINITY,
        Value::String(s) if s == "-Infinity" => f64::NEG_INFINITY,
        _ => v.as_f64().unwrap(),
    }
}
fn pt(v: &Value) -> P2 {
    P2::new(fl(&v["x"]), fl(&v["y"]))
}
fn pj(q: P2) -> Value {
    json!({ "x": q.x, "y": q.y })
}
fn opt_pt(q: Option<P2>) -> Value {
    q.map_or(Value::Null, pj)
}
fn piece(v: &Value) -> Piece {
    if v["k"] == "L" {
        Piece::L { x1: fl(&v["x1"]), y1: fl(&v["y1"]), x2: fl(&v["x2"]), y2: fl(&v["y2"]) }
    } else {
        Piece::A { cx: fl(&v["cx"]), cy: fl(&v["cy"]), r: fl(&v["r"]) }
    }
}
fn piece_j(c: &Piece) -> Value {
    match c {
        Piece::L { x1, y1, x2, y2 } => json!({ "k": "L", "x1": x1, "y1": y1, "x2": x2, "y2": y2 }),
        Piece::A { cx, cy, r } => json!({ "k": "A", "cx": cx, "cy": cy, "r": r }),
    }
}
fn circ(v: &Value) -> Circ {
    Circ { cx: fl(&v["cx"]), cy: fl(&v["cy"]), r: fl(&v["r"]) }
}
fn per(v: &Value) -> Per {
    Per { c: piece(&v["c"]), near: pt(&v["near"]) }
}
fn tan(v: &Value) -> Tan {
    Tan { c: circ(&v["c"]), near: pt(&v["near"]) }
}
fn load() -> Value {
    serde_json::from_str(&std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/geom_more_oracle.json")).unwrap())
        .unwrap()
}
fn resolved_j(r: Resolved) -> Value {
    match r {
        Resolved::Nothing => Value::Null,
        Resolved::NoParallel => json!({ "no": "parallel" }),
        Resolved::One(a) => pj(a),
        Resolved::Two(a, b) => json!([pj(a), pj(b)]),
    }
}

#[test]
fn deferred_snaps_match() {
    let w = load();
    let pieces = w["pieces"].as_object().unwrap();
    for c in w["footOnLine"].as_array().unwrap() {
        let got = foot_on_line(pt(&c["q"]), &piece(&pieces[c["piece"].as_str().unwrap()]));
        same(&opt_pt(got), &c["r"], "footOnLine");
    }
    for c in w["diameterEnds"].as_array().unwrap() {
        let got = diameter_ends(&circ(&pieces[c["c"].as_str().unwrap()]), fl(&c["ux"]), fl(&c["uy"]));
        same(&Value::Array(got.into_iter().map(pj).collect()), &c["r"], "diameterEnds");
    }
    for c in w["nearestTo"].as_array().unwrap() {
        let list: Vec<P2> = c["list"].as_array().unwrap().iter().map(pt).collect();
        same(&opt_pt(nearest_to(&list, pt(&c["q"]))), &c["r"], "nearestTo");
    }
    let pers = w["pers"].as_object().unwrap();
    let tans = w["tans"].as_object().unwrap();
    for c in w["perpFoot"].as_array().unwrap() {
        let got = perp_foot(&per(&pers[c["per"].as_str().unwrap()]), pt(&c["q"]));
        same(&opt_pt(got), &c["r"], "perpFoot");
    }
    for c in w["perpPair"].as_array().unwrap() {
        let got = match perp_pair(&per(&pers[c["a"].as_str().unwrap()]), &per(&pers[c["b"].as_str().unwrap()])) {
            PerpPair::Nothing => Value::Null,
            PerpPair::NoParallel => json!({ "no": "parallel" }),
            PerpPair::Pair(a, b) => json!([pj(a), pj(b)]),
        };
        same(&got, &c["r"], &format!("perpPair {} {}", c["a"], c["b"]));
    }
    for c in w["tanPerp"].as_array().unwrap() {
        let got = tan_perp(&tan(&tans[c["t"].as_str().unwrap()]), &per(&pers[c["per"].as_str().unwrap()]));
        same(&got.map_or(Value::Null, |(a, b)| json!([pj(a), pj(b)])), &c["r"], "tanPerp");
    }
    let end = |name: &str, at: P2| {
        let mut e = End { x: at.x, y: at.y, ..End::default() };
        if let Some(n) = name.strip_prefix("per") {
            e.per = Some(per(&pers[n]));
        } else if let Some(n) = name.strip_prefix("tan") {
            e.tan = Some(tan(&tans[n]));
        }
        e
    };
    let mut n = 0;
    for c in w["resolveDeferred"].as_array().unwrap() {
        let at = pt(&c["otherPt"]);
        let first = end(c["first"].as_str().unwrap(), P2::new(0.0, 0.0));
        let other = match c["other"].as_str() {
            Some(o) => end(o, at),
            None => End { x: at.x, y: at.y, ..End::default() },
        };
        same(&resolved_j(resolve_deferred(&first, &other)), &c["r"], &format!("resolveDeferred {} {} {}", c["first"], c["other"], at.x));
        n += 1;
    }
    assert!(n > 100);
    for c in w["deferPerp"].as_array().unwrap() {
        let mut out = Vec::new();
        let r = fl(&c["r"]);
        let q = pt(&c["q"]);
        if c["p"].is_null() {
            let l = &c["line"];
            let line = Inf { x: fl(&l["x"]), y: fl(&l["y"]), dx: fl(&l["dx"]), dy: fl(&l["dy"]) };
            let pr = Prim::l(line.x - 1e9 * line.dx, line.y - 1e9 * line.dy, line.x + 1e9 * line.dx, line.y + 1e9 * line.dy);
            defer_perp(&mut out, &pr, q, r, Some(&line));
        } else {
            let pv = &c["p"];
            let pr = if pv["k"] == "L" {
                Prim::l(fl(&pv["x1"]), fl(&pv["y1"]), fl(&pv["x2"]), fl(&pv["y2"]))
            } else {
                Prim::a(fl(&pv["cx"]), fl(&pv["cy"]), fl(&pv["r"]), fl(&pv["a0"]), fl(&pv["a1"]))
            };
            defer_perp(&mut out, &pr, q, r, None);
        }
        let got = Value::Array(
            out.iter().map(|d| json!({ "kind": d.kind, "x": d.x, "y": d.y, "defer": piece_j(&d.defer), "pr": d.pr })).collect(),
        );
        same(&got, &c["out"], "deferPerp");
    }
}

fn ent(v: &Value) -> Entity {
    Entity::from_value(v)
}

#[test]
fn centres_match() {
    let w = load();
    for (n, e) in w["polys"].as_object().unwrap() {
        same(&opt_pt(geometric_centre(&ent(e))), &w["geometricCentre"][n], &format!("geometricCentre {n}"));
    }
    let ents = w["ents"].as_object().unwrap();
    for c in w["centreCue"].as_array().unwrap() {
        let kinds: Vec<&str> = c["kinds"].as_array().unwrap().iter().map(|k| k.as_str().unwrap()).collect();
        let got = centre_cue(&ent(&ents[c["ent"].as_str().unwrap()]), pt(&c["q"]), fl(&c["r"]), &kinds, None);
        let gv = got.map_or(Value::Null, |g| json!({ "kind": g.kind, "x": g.x, "y": g.y, "d": g.d }));
        same(&gv, &c["res"], &format!("centreCue {} {:?}", c["ent"], kinds));
    }
}

fn flat(v: &Value) -> Vec<f64> {
    v.as_array().unwrap().iter().map(fl).collect()
}

#[test]
fn loops_and_small_helpers_match() {
    let w = load();
    let sets: Vec<Vec<Vec<f64>>> =
        w["loopSets"].as_array().unwrap().iter().map(|s| s.as_array().unwrap().iter().map(flat).collect()).collect();
    let got: Vec<Value> = sets.iter().map(|s| json!(nonzero_loops(s))).collect();
    same(&Value::Array(got), &w["nonzeroLoops"], "nonzeroLoops");
    let got: Vec<Value> = sets.iter().flatten().map(|l| json!(loop_area2(l))).collect();
    same(&Value::Array(got), &w["loopArea2"], "loopArea2");
    for c in w["loopInside"].as_array().unwrap() {
        assert_eq!(json!(loop_inside(&flat(&c["l"]), fl(&c["x"]), fl(&c["y"]))), c["r"], "loopInside");
    }
    for c in w["solidOutline"].as_array().unwrap() {
        let p: Vec<Option<[f64; 2]>> = c["p"].as_array().unwrap().iter().map(|q| q.as_array().map(|a| [fl(&a[0]), fl(&a[1])])).collect();
        let got = solid_outline(p[0].unwrap(), p[1].unwrap(), p.get(2).copied().flatten(), p.get(3).copied().flatten());
        same(&json!(got), &c["r"], "solidOutline");
    }
    for c in w["vp"].as_array().unwrap() {
        let g = |v: &Value, k: &str| match v.get(k) {
            Some(Value::Number(n)) => n.as_f64().unwrap(),
            _ => f64::NAN,
        };
        let (dc, t) = (&c["dc"], &c["t"]);
        let tw = fl(&c["tw"]);
        let got = vp_model_centre(g(dc, "x"), g(dc, "y"), g(t, "x"), g(t, "y"), tw);
        same(&pj(got), &c["model"], "vpModelCentre");
        same(&pj(vp_dcs_centre(5.0, 7.0, tw)), &c["dcs"], "vpDcsCentre");
    }
    for c in w["attdef"].as_array().unwrap() {
        let b = &c["blk"];
        let blk = if b.is_object() {
            let mut v = json!({ "name": "x", "base": {"x":0,"y":0}, "entities": [] });
            if let Some(d) = b.get("dyn") {
                v["dyn"] = d.clone();
            }
            Some(Block::from_value(&v))
        } else {
            None
        };
        let j = c["j"].as_u64().unwrap() as usize;
        assert_eq!(json!(attdef_hidden(blk.as_ref(), j)), c["r"], "attdefHidden {c}");
    }
    for c in w["mats"].as_array().unwrap() {
        let m: Vec<f64> = flat(&c["m"]);
        let m6: M = [m[0], m[1], m[2], m[3], m[4], m[5]];
        same(&similarity_scale(&m6).map_or(Value::Null, |s| json!(s)), &c["sim"], "similarityScale");
        same(&json!(min_stretch(&m6)), &c["min"], "minStretch");
    }
}

fn blocks_of(w: &Value) -> Blocks {
    let mut b: Blocks = OMap::new();
    for (n, v) in w["blocks"].as_object().unwrap() {
        b.insert(n.clone(), Block::from_value(v));
    }
    b
}
fn sum_prims(ps: &[Prim]) -> Value {
    let (mut l, mut a, mut bx, mut dx, mut fu, mut sum) = (0, 0, 0, 0, 0, 0.0);
    for p in ps {
        if p.is_l() {
            l += 1;
            sum += p.x1 + p.y1 + p.x2 + p.y2;
        } else {
            a += 1;
            sum += p.cx + p.cy + p.r + p.a0 + p.a1;
        }
        bx += i32::from(p.boxed);
        dx += i32::from(p.dext);
        fu += i32::from(p.full);
    }
    json!({ "n": ps.len(), "L": l, "A": a, "box": bx, "dext": dx, "full": fu, "sum": sum })
}
fn bounds_j(b: &Bounds) -> Value {
    json!({ "minX": b.min_x, "minY": b.min_y, "maxX": b.max_x, "maxY": b.max_y })
}

#[test]
fn block_measuring_matches() {
    let w = load();
    let blocks = blocks_of(&w);
    let qs: Vec<P2> = w["qs"].as_array().unwrap().iter().map(pt).collect();
    for (n, v) in w["inserts"].as_object().unwrap() {
        let e = ent(v);
        let got: Vec<Value> = qs.iter().map(|q| json!(dist_insert(&e, *q, &blocks, f64::INFINITY, 0))).collect();
        same(&Value::Array(got), &w["distInsert"][n], &format!("distInsert {n}"));
        let near: Vec<Value> = [(5.0, 5.0, 3.0), (30.0, 40.0, 10.0), (150.0, 150.0, 50.0), (1000.0, 1000.0, 5.0), (0.0, 0.0, 100.0)]
            .iter()
            .map(|(x, y, r)| sum_prims(&prims_near(&e, Some(&blocks), P2::new(*x, *y), *r, 0)))
            .collect();
        same(&Value::Array(near), &w["primsNear"][n], &format!("primsNear {n}"));
        let steps = entity_bounds_steps(&e, Some(&blocks));
        same(&bounds_j(&steps), &w["bounds"][n]["steps"], &format!("entityBoundsSteps {n}"));
        same(&bounds_j(&entity_bounds(&e, Some(&blocks))), &w["bounds"][n]["plain"], &format!("entityBounds {n}"));
    }
    for (n, v) in w["blockBox"].as_object().unwrap() {
        let blk = blocks.get(n).unwrap();
        let bb = block_box(blk, &blocks, 0).unwrap();
        let want = v;
        same(&Value::Array(bb.boxes.iter().map(bounds_j).collect()), &want["boxes"], &format!("blockBox {n} boxes"));
        same(&bounds_j(&bb.all), &want["all"], &format!("blockBox {n} all"));
        same(&Value::Array(bb.ext_boxes.iter().map(bounds_j).collect()), &want["extBoxes"], &format!("blockBox {n} extBoxes"));
        same(&bounds_j(&bb.ext), &want["ext"], &format!("blockBox {n} ext"));
        same(&json!(block_child_boxes(Some(blk), &blocks).map(|b| b.len())), &want["children"], "blockChildBoxes");
        same(&bounds_j(&block_extents(Some(blk), &blocks).unwrap()), &want["extents"], "blockExtents");
        let g = box_grid(&bb);
        match (&g, &want["grid"]) {
            (None, Value::Null) => {}
            (Some(g), wg) => {
                same(
                    &json!({ "nx": g.nx, "ny": g.ny, "cw": g.cw, "ch": g.ch, "x0": g.x0, "y0": g.y0, "loose": g.loose,
                    "cells": g.cells.iter().map(Vec::len).collect::<Vec<_>>() }),
                    wg,
                    &format!("boxGrid {n}"),
                );
            }
            (None, wg) => panic!("boxGrid {n}: none, wanted {wg}"),
        }
    }
    for c in w["boxDist"].as_array().unwrap() {
        let b = if c["b"].is_null() { None } else { Some(Bounds::from_value(&c["b"])) };
        same(&json!(box_dist(b.as_ref(), pt(&c["q"]))), &c["r"], "boxDist");
    }
}

#[test]
fn dimension_extension_lines_match() {
    let w = load();
    let blocks = blocks_of(&w);
    for (n, v) in w["dims"].as_object().unwrap() {
        let e = ent(v);
        let got: Vec<Value> = prims(&e, Some(&blocks))
            .iter()
            .map(|p| {
                json!({ "k": if p.is_l() { "L" } else { "A" }, "box": p.boxed, "dext": p.dext,
                "s": if p.is_l() { p.x1 + p.y1 + p.x2 + p.y2 } else { p.cx + p.cy + p.r } })
            })
            .collect();
        same(&Value::Array(got), &w["dimPrims"][n], &format!("dim prims {n}"));
    }
}
