//! walls_cut.rs (walls/cut.js, and cloneWall / writeParts / styleFits of walls-tools.js, CadCraft 0.17.0) against the JavaScript.
//! `tests/data/walls_cut_oracle.json` was made by `node tests/oracle_js/walls_cut_oracle.mjs <0.17.0 app dir> > tests/data/walls_cut_oracle.json`:
//! cut.js called on straight, diagonal and curved walls (every cut, gap, segment, station, crossing, rejoin, and the doors a cut moves); the three
//! private helpers of walls-tools.js run from their own source text on four drawn walls (the objects they write are compared whole).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic)]

use cc_cad_geom::plan2d_walls::{P, WallModel, model};
use cc_cad_geom::walls_cut::*;
use serde_json::{Value, json};

fn same(a: &Value, b: &Value, path: &str) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap(), y.as_f64().unwrap());
            assert!((x - y).abs() <= 1e-7 * (1.0 + x.abs().max(y.abs())), "{path}: {x} vs {y}");
        }
        (Value::Array(x), Value::Array(y)) => {
            assert_eq!(x.len(), y.len(), "{path}: length\n got  {a}\n want {b}");
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                same(p, q, &format!("{path}[{i}]"));
            }
        }
        (Value::Object(x), Value::Object(y)) => {
            let (mut kx, mut ky): (Vec<&String>, Vec<&String>) = (x.keys().collect(), y.keys().collect());
            kx.sort();
            ky.sort();
            assert_eq!(kx, ky, "{path}: keys\n got  {a}\n want {b}");
            for (k, p) in x {
                same(p, &y[k], &format!("{path}.{k}"));
            }
        }
        // numbers inside the wall data text are compared as text by the caller
        _ => assert_eq!(a, b, "{path}"),
    }
}
fn v2(v: &Value) -> [f64; 2] {
    [v[0].as_f64().unwrap(), v[1].as_f64().unwrap()]
}
fn cut_wall(v: &Value) -> CutWall {
    CutWall {
        guid: v["guid"].as_str().unwrap().into(),
        a: v2(&v["a"]),
        b: v2(&v["b"]),
        bulge: v["bulge"].as_f64().unwrap(),
        t: v["t"].as_f64().unwrap(),
        type_key: v.get("typeKey").and_then(Value::as_str).map(str::to_string),
        join_off: [v["joinOff"]["a"].as_bool().unwrap(), v["joinOff"]["b"].as_bool().unwrap()],
    }
}
fn cut_json(r: &Result<Cut, Key>) -> Value {
    match r {
        Err(k) => json!({ "key": k }),
        Ok(c) => json!({
            "parts": c.parts.iter().map(|p| json!({ "a": p.a, "b": p.b, "bulge": p.bulge, "keep": p.keep, "joinOff": { "a": p.join_off[0], "b": p.join_off[1] } })).collect::<Vec<_>>(),
            "cut": c.cut,
        }),
    }
}
fn rejoin_json(r: Option<Rejoined>) -> Value {
    r.map_or(Value::Null, |r| json!({ "a": r.a, "b": r.b, "bulge": r.bulge }))
}

#[test]
fn cut_recipes_like_the_javascript() {
    let o: Value = serde_json::from_str(include_str!("data/walls_cut_oracle.json")).unwrap();
    let walls = |n: &str| -> CutWall {
        let w = |a: [f64; 2], b: [f64; 2], bulge: f64, jo: [bool; 2]| CutWall {
            guid: "g".into(),
            a,
            b,
            bulge,
            t: 200.0,
            type_key: None,
            join_off: jo,
        };
        match n {
            "straight" => w([0.0, 0.0], [4000.0, 0.0], 0.0, [false, false]),
            "diag" => w([0.0, 0.0], [3000.0, 4000.0], 0.0, [true, false]),
            "curved" => w([0.0, 0.0], [4000.0, 0.0], 0.4, [false, false]),
            _ => w([0.0, 0.0], [4000.0, 0.0], -0.7, [false, true]),
        }
    };
    let mut count = 0;
    for row in o["cut"].as_array().unwrap() {
        let f = row["fn"].as_str().unwrap();
        let want = &row["result"];
        let what = format!("{} {} {}", row["w"], f, row["args"]);
        match f {
            "wallLength" => same(&json!(wall_length(&walls(row["w"].as_str().unwrap()))), want, &what),
            "splitAt" => {
                let a = &row["args"];
                let r =
                    split_at(&walls(row["w"].as_str().unwrap()), a[0].as_f64().unwrap(), a[1].as_f64().unwrap(), a[2].as_bool().unwrap());
                same(&cut_json(&r), want, &what);
            }
            "deleteSegment" => {
                let a = &row["args"];
                let r = delete_segment(&walls(row["w"].as_str().unwrap()), a[0].as_f64().unwrap(), a[1].as_f64().unwrap());
                same(&cut_json(&r), want, &what);
            }
            "station" => {
                let s = station(&walls(row["w"].as_str().unwrap()), v2(&row["args"][0]));
                same(&json!({ "s": s.s, "off": s.off }), want, &what);
            }
            "crossingAt" => {
                let other = cut_wall(&row["other"]);
                same(&crossing_at(&walls(row["w"].as_str().unwrap()), &other).map_or(Value::Null, |s| json!(s)), want, &what);
            }
            "canRejoin" => {
                let (w1, w2) = (cut_wall(&row["w1"]), cut_wall(&row["w2"]));
                same(&rejoin_json(can_rejoin(&w1, &w2, 1.0, 5000.0)), want, &format!("{what} #1"));
                // the oracle's second answer: the straight pairs with tol 6 and maxGap 100; the curved pair the other way round with tol 1
                let second = if row["args"][0] == "curved" { can_rejoin(&w2, &w1, 1.0, 5000.0) } else { can_rejoin(&w1, &w2, 6.0, 100.0) };
                same(&rejoin_json(second), &row["result5"], &format!("{what} #2"));
            }
            "openingsAfter" => {
                let ops = [(100.0, 900.0), (1500.0, 900.0), (2400.0, 600.0), (3500.0, 400.0), (1900.0, 500.0)];
                let list: Vec<Opening> = ops.iter().enumerate().map(|(i, (o, w))| Opening { guid: i, offset: *o, width: *w }).collect();
                let c = &row["args"][0];
                let r = openings_after(&list, [c[0].as_f64().unwrap(), c[1].as_f64().unwrap()]);
                same(
                    &json!({ "stay": r.stay, "move": r.moved.iter().map(|(g, off)| json!({ "guid": g, "offset": off })).collect::<Vec<_>>(), "cut": r.cut }),
                    want,
                    &what,
                );
            }
            "MIN_PART" => assert_eq!(MIN_PART, want.as_f64().unwrap()),
            other => panic!("{other}"),
        }
        count += 1;
    }
    assert!(count > 250, "{count}");
}

fn lib(w: &WallModel, k: f64) -> CutWall {
    CutWall {
        guid: if w.g.is_empty() { "x".into() } else { w.g.clone() },
        a: [w.a.x * k, w.a.y * k],
        b: [w.b.x * k, w.b.y * k],
        bulge: 0.0,
        t: w.t * k,
        type_key: None,
        join_off: [w.jo.contains('a'), w.jo.contains('b')],
    }
}
/// The wall data of an object, as text (the numbers inside it are compared as numbers).
fn data_of(e: &Value) -> Value {
    let rows = e["xd"]["CADCRAFT_WALL"].as_array().unwrap();
    let text: String = rows.iter().map(|r| r[1].as_str().unwrap()).collect();
    serde_json::from_str(&text).unwrap()
}
fn same_object(got: &Value, want: &Value, what: &str) {
    let strip = |v: &Value| -> Value {
        let mut o = v.clone();
        o.as_object_mut().unwrap().remove("xd");
        o
    };
    same(&strip(got), &strip(want), what);
    same(&data_of(got), &data_of(want), &format!("{what} wall data"));
}

#[test]
fn helpers_of_walls_tools_like_the_javascript() {
    let o: Value = serde_json::from_str(include_str!("data/walls_cut_oracle.json")).unwrap();
    for rec in o["tools"]["cases"].as_array().unwrap() {
        let (e, k) = (&rec["e"], rec["k"].as_f64().unwrap());
        let w = model(e).unwrap();
        let wl = lib(&w, k);
        for item in rec["splits"].as_array().unwrap() {
            let (s, gap, free) = (item["s"].as_f64().unwrap(), item["gap"].as_f64().unwrap(), item["free"].as_bool().unwrap());
            let r = split_at(&wl, s, gap, free);
            same(&cut_json(&r), &item["cut"], "split");
            let Ok(res) = r else { continue };
            let list: Vec<Opening> =
                w.ops.iter().enumerate().map(|(i, o)| Opening { guid: i, offset: (o.at - o.w / 2.0) * k, width: o.w * k }).collect();
            let through = openings_after(&list, res.cut).cut;
            assert_eq!(json!(through), item["through"]);
            if !through.is_empty() {
                continue;
            }
            let wr = write_parts_plan(e, &w, k, &res.parts, res.cut).unwrap();
            let log = item["log"].as_array().unwrap();
            same_object(&wr.updated, &log[0][2], "updated");
            assert_eq!(wr.added.len(), log.len() - 1);
            for (i, a) in wr.added.iter().enumerate() {
                same_object(a, &log[i + 1][1], "added");
            }
        }
        let del = delete_segment(&wl, wl_len(&wl) * 0.4, wl_len(&wl) * 0.6);
        same(&cut_json(&del), &rec["del"]["cut"], "delete");
        let res = del.unwrap();
        let wr = write_parts_plan(e, &w, k, &res.parts, res.cut).unwrap();
        let log = rec["del"]["log"].as_array().unwrap();
        same_object(&wr.updated, &log[0][2], "del updated");
        for (i, a) in wr.added.iter().enumerate() {
            same_object(a, &log[i + 1][1], "del added");
        }
        let pa = P { x: 7.0, y: 8.0 };
        let pb = P { x: 9.0, y: 11.0 };
        same_object(&clone_wall(e, &w, pa, pb, Vec::new(), Some("b"), NEW_BLOCK), &rec["clone"], "clone");
        same_object(&clone_wall(e, &w, pa, pb, Vec::new(), Some(""), NEW_BLOCK), &rec["clone0"], "clone0");
        same_object(&clone_wall(e, &w, pa, pb, w.ops.iter().take(1).cloned().collect(), None, NEW_BLOCK), &rec["clone2"], "clone2");
    }
    for f in o["tools"]["fits"].as_array().unwrap() {
        let mk = |v: &Value| -> WallModel {
            let src = json!({ "type": "insert", "layer": "0", "block": "W", "x": 0, "y": 0, "rot": 0, "sx": 1, "sy": 1 });
            let data = json!({ "v": 1, "a": [0, 0], "b": [v["b"]["x"].as_f64().unwrap() - v["a"]["x"].as_f64().unwrap(), v["b"]["y"].as_f64().unwrap() - v["a"]["y"].as_f64().unwrap()], "t": v["t"], "f": "" });
            let mut w = model(&cc_cad_geom::plan2d_walls::with_wall_data(&src, &data)).unwrap();
            w.a = P { x: v["a"]["x"].as_f64().unwrap(), y: v["a"]["y"].as_f64().unwrap() };
            w.b = P { x: v["b"]["x"].as_f64().unwrap(), y: v["b"]["y"].as_f64().unwrap() };
            w
        };
        let (a, b) = (mk(&f["A"]), mk(&f["B"]));
        let got = style_fits(
            f["k"].as_f64().unwrap(),
            &a,
            f["ea"].as_str().unwrap().chars().next().unwrap(),
            &b,
            f["eb"].as_str().unwrap().chars().next().unwrap(),
            f["style"].as_str().unwrap(),
            f["through"].as_bool().unwrap(),
        );
        assert_eq!(json!(got), f["result"], "{f}");
    }
}
fn wl_len(w: &CutWall) -> f64 {
    wall_length(w)
}
