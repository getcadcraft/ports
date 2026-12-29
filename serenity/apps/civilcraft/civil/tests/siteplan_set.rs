//! siteplan-set.js and plant helpers (0.17.0) against the module run under Node, on a fake project. Expected values are the
//! JavaScript's own:
//!   node sp_oracle.mjs > tests/data/siteplan_set_oracle.json
//! (the module is loaded with its private functions exposed; the project's ground, contours and network check are fixed
//! answers that the oracle file carries). The landscape and hardscape scene items are the caller's in the Rust, so those are
//! checked here as empty lists.

mod oracle_util;
use cc_civil::geo::P2;
use cc_civil::pipes::{Analysis, PipeInfo, StructInfo};
use cc_civil::plant_labels::Box4;
use cc_civil::siteplan_set as sp;
use cc_civil::siteplan_words::w;
use cc_civil::tin::Contour;
use oracle_util::assert_same;
use serde_json::{Value, json};

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/siteplan_set_oracle.json")).expect("oracle")
}
fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
fn pts(v: &Value) -> Vec<P2> {
    list(v).iter().map(|p| P2 { x: p["x"].as_f64().unwrap_or(0.0), y: p["y"].as_f64().unwrap_or(0.0) }).collect()
}
fn contours(v: &Value) -> Vec<Contour> {
    list(v)
        .iter()
        .map(|c| Contour { z: c["z"].as_f64().unwrap_or(0.0), pts: pts(&c["pts"]), closed: c["closed"].as_bool().unwrap_or(false) })
        .collect()
}
fn elev(x: f64, y: f64) -> f64 {
    if x > 150.0 { f64::NAN } else { 100.0 + x * 0.01 + y * 0.02 }
}
fn bx(b: &Box4) -> Value {
    json!({ "x0": b.x0, "y0": b.y0, "x1": b.x1, "y1": b.y1 })
}
fn boxes(v: &[Box4]) -> Value {
    Value::Array(v.iter().map(bx).collect())
}
fn ext(e: Option<sp::Extents>) -> Value {
    e.map_or(Value::Null, |e| json!({ "minX": e.min_x, "maxX": e.max_x, "minY": e.min_y, "maxY": e.max_y }))
}
fn outline() -> Vec<Vec<P2>> {
    vec![vec![P2 { x: 0.0, y: 0.0 }, P2 { x: 100.0, y: 0.0 }, P2 { x: 100.0, y: 100.0 }]]
}
fn check() -> Analysis {
    let pipe = |slope: Option<f64>| PipeInfo { len: 0.0, slope, cover: None, cover_at: None, ground: vec![] };
    let st = |rim: Option<f64>, ins: &[&str], outs: &[&str]| StructInfo {
        rim,
        rim_from: None,
        ins: ins.iter().map(|s| s.to_string()).collect(),
        outs: outs.iter().map(|s| s.to_string()).collect(),
        sump: None,
    };
    Analysis {
        structs: vec![
            ("s1".into(), st(Some(100.2), &[], &["q1"])),
            ("s2".into(), st(None, &["q1"], &["q2", "zz"])),
            ("s3".into(), st(None, &["q2"], &[])),
        ],
        pipes: vec![("q1".into(), pipe(Some(0.005))), ("q2".into(), pipe(None)), ("q3".into(), pipe(Some(0.01)))],
        problems: vec![],
    }
}
fn sum_item(it: &Value) -> Value {
    if let Some(segs) = it.get("segs").and_then(Value::as_array) {
        let s: f64 = segs
            .iter()
            .map(|q| {
                q[0].as_f64().unwrap_or(0.0)
                    + q[1].as_f64().unwrap_or(0.0) * 3.0
                    + q[2].as_f64().unwrap_or(0.0) * 5.0
                    + q[3].as_f64().unwrap_or(0.0) * 7.0
            })
            .sum();
        return json!({ "layer": it["layer"], "kind": it["kind"], "n": segs.len(), "sum": s, "first": segs.first(), "last": segs.last() });
    }
    it.clone()
}
fn summ(items: &[Value]) -> Value {
    if items.len() > 60 {
        let n = items.len();
        json!({ "n": n, "first": items[..20].iter().map(sum_item).collect::<Vec<_>>(), "last": items[n - 20..].iter().map(sum_item).collect::<Vec<_>>() })
    } else {
        Value::Array(items.iter().map(sum_item).collect())
    }
}
fn drop_nulls(v: &Value) -> Value {
    // the JS drops `undefined` fields when it writes JSON; these are the keys the oracle never has
    v.clone()
}

#[test]
fn words() {
    let o = oracle();
    use cc_civil::i18n::F;
    let vars: Vec<(&str, F)> = vec![
        ("z", F::from("1.00")),
        ("n", F::from(3.0)),
        ("a", F::from(1.0)),
        ("total", F::from(9.0)),
        ("file", F::from("f")),
        ("scale", F::from("s")),
    ];
    let got: Vec<String> =
        ["sp.why.site", "sp.padz", "sp.stalls", "sp.tb.of", "sp.nope", "sp.ui.done"].iter().map(|k| w(k, &vars)).collect();
    assert_same(&o["words"], &json!(got), "words");
}

#[test]
fn has_and_availability() {
    let o = oracle();
    let states = list(&o["in"]["states"]);
    let got: Vec<Value> = states
        .iter()
        .map(|s| json!({ "u": sp::has_utility(s), "s": sp::has_site(s), "p": sp::has_planting(s.get("landscape")), "e": sp::on_erosion(s).len() }))
        .collect();
    assert_same(&o["has"], &json!(got), "has");
    let base = &o["in"]["base"];
    let lighting = json!({ "luminaires": [{ "x": 1 }] });
    let got = vec![
        sp::availability(base, true, Some(&lighting), "noaddon"),
        sp::availability(&json!({}), false, None, "nolayout"),
        sp::availability(&json!({ "ponds": [1] }), true, Some(&json!({ "luminaires": [] })), "noaddon"),
        sp::availability(&json!({ "erosion": [{ "on": true }] }), false, None, "x"),
    ];
    assert_same(&o["avail"], &json!(got), "avail");
}

#[test]
fn extents_tiles_lighting_plan() {
    let o = oracle();
    let base = &o["in"]["base"];
    let raw = &o["in"]["raw"];
    let none = || Vec::<Vec<P2>>::new();
    let e0 = sp::site_extents(base, None, &none);
    assert_same(&o["ext0"], &ext(e0), "ext0");
    let metric = {
        let mut m = base.clone();
        m["units"] = json!("m");
        m
    };
    let lp = vec![
        sp::lighting_plan(base, raw, e0),
        sp::lighting_plan(
            base,
            &{
                let mut r = raw.clone();
                r["origin"] = json!({ "x": 10, "y": 20, "units": "m" });
                r
            },
            e0,
        ),
        sp::lighting_plan(
            base,
            &{
                let mut r = raw.clone();
                r["origin"] = json!({ "x": 5000, "y": 5000, "units": "ft" });
                r
            },
            e0,
        ),
        sp::lighting_plan(base, &Value::Null, e0),
        sp::lighting_plan(base, &json!({ "origin": raw["origin"], "luminaires": [] }), e0),
        sp::lighting_plan(
            &metric,
            &{
                let mut r = raw.clone();
                r["origin"] = json!({ "x": 10, "y": 20, "units": "m" });
                r
            },
            e0,
        ),
    ];
    let got: Vec<Value> = lp.into_iter().map(|p| p.unwrap_or(Value::Null)).collect();
    assert_same(&o["lp"], &json!(got), "lighting plan");
    let plan = sp::lighting_plan(base, raw, e0);
    let got = vec![
        ext(sp::site_extents(base, None, &outline)),
        ext(sp::site_extents(base, plan.as_ref(), &outline)),
        ext(sp::site_extents(&json!({}), None, &outline)),
        ext(sp::site_extents(&json!({ "erosion": [{ "geom": { "pts": [[1, 2], [3, 4]], "at": [9, 9] } }] }), None, &outline)),
        ext(sp::site_extents(&json!({ "parcels": [{ "pts": [{ "x": 5, "y": 5 }] }] }), None, &outline)),
        ext(sp::site_extents(
            &json!({ "pads": [{ "pts": [{ "x": 5, "y": null }, { "x": 6, "y": 8 }] }], "landscape": { "plants": [{ "x": 1, "y": 1 }], "beds": [{ "pts": [{ "x": 2, "y": 3 }] }], "hardscape": [{ "pts": [{ "x": 9, "y": 4 }] }] } }),
            None,
            &outline,
        )),
    ];
    assert_same(&o["ext"], &json!(got), "extents");
    for (i, t) in list(&o["tiles"]).iter().enumerate() {
        let b = &t["in"][0];
        let e = sp::Extents {
            min_x: b["minX"].as_f64().unwrap_or(0.0),
            max_x: b["maxX"].as_f64().unwrap_or(0.0),
            min_y: b["minY"].as_f64().unwrap_or(0.0),
            max_y: b["maxY"].as_f64().unwrap_or(0.0),
        };
        let (cols, rows, tiles) = sp::tile_grid(&e, t["in"][1].as_f64().unwrap_or(1.0), t["in"][2].as_f64().unwrap_or(1.0));
        let tv: Vec<Value> = tiles
            .iter()
            .map(|q| json!({ "index": q.index, "r": q.r, "c": q.c, "minX": q.min_x, "maxX": q.max_x, "minY": q.min_y, "maxY": q.max_y }))
            .collect();
        assert_same(&t["out"], &json!({ "cols": cols, "rows": rows, "tiles": tv }), &format!("tiles {i}"));
    }
    let _ = drop_nulls(&Value::Null);
}

#[test]
fn path_and_labels() {
    let o = oracle();
    let pa = vec![P2 { x: 0.0, y: 0.0 }, P2 { x: 10.0, y: 0.0 }, P2 { x: 10.0, y: 10.0 }];
    let at = |f: f64| sp::point_at(&pa, f).map_or(Value::Null, |p| json!({ "x": p.x, "y": p.y, "dir": p.dir }));
    let ats: Vec<Value> = [0.0, 0.25, 0.5, 0.75, 1.0, 1.5, -1.0].iter().map(|f| at(*f)).collect();
    let got = json!({
        "len": [sp::path_len(&pa), sp::path_len(&[]), sp::path_len(&[P2 { x: 1.0, y: 1.0 }])],
        "at": ats,
        "atDeg": [
            sp::point_at(&[P2 { x: 0.0, y: 0.0 }, P2 { x: 0.0, y: 0.0 }], 0.5).map_or(Value::Null, |p| json!({ "x": p.x, "y": p.y, "dir": p.dir })),
            sp::point_at(&[P2 { x: 3.0, y: 3.0 }], 0.5).map_or(Value::Null, |p| json!({ "x": p.x, "y": p.y, "dir": p.dir })),
        ],
    });
    assert_same(&o["path"], &got, "path");
    let rd: Vec<f64> = [
        0.0,
        1.0,
        2.0,
        3.2,
        -std::f64::consts::FRAC_PI_2,
        std::f64::consts::FRAC_PI_2,
        -3.0,
        4.7,
        std::f64::consts::PI,
        -std::f64::consts::FRAC_PI_2 + 1e-12,
    ]
    .iter()
    .map(|a| sp::readable(*a))
    .collect();
    assert_same(&o["readable"], &json!(rd), "readable");
    let rb: Vec<Value> = [(0.0, 0.0, 0.0, 10.0, 2.0), (5.0, 5.0, 0.5, 4.0, 1.0), (1.0, 1.0, std::f64::consts::FRAC_PI_2, 3.0, 3.0)]
        .iter()
        .map(|a| bx(&sp::rot_box(a.0, a.1, a.2, a.3, a.4)))
        .collect();
    assert_same(&o["rotBox"], &json!(rb), "rotBox");
    let mut taken: Vec<Box4> = Vec::new();
    let mut got: Vec<Value> = Vec::new();
    let line2 = vec![P2 { x: 0.0, y: 0.0 }, P2 { x: 100.0, y: 50.0 }];
    let line3 = vec![P2 { x: 100.0, y: 50.0 }, P2 { x: 0.0, y: 0.0 }];
    for (p, s, mm, off, color) in [
        (&pa, "Hello", 1.7, 1.4, "#000000"),
        (&pa, "Hello", 1.7, 1.4, "#000000"),
        (&pa, "A very long label indeed", 2.4, -0.9, "#000000"),
        (&line2, "12.5", 1.7, 1.4, "#000000"),
        (&line3, "12.5", 1.7, 1.4, "#123456"),
    ] {
        got.push(sp::along_label(p, s, 1.0, mm, off, &mut taken, "L", color));
        got.push(boxes(&taken));
    }
    assert_same(&o["along"], &json!(got), "along");
    let mut tk = vec![Box4 { x0: 0.0, y0: 0.0, x1: 3.0, y1: 2.0 }];
    let reqs: Vec<sp::PointReq> = list(&o["in"]["reqs"])
        .iter()
        .map(|r| sp::PointReq {
            x: r["x"].as_f64().unwrap_or(0.0),
            y: r["y"].as_f64().unwrap_or(0.0),
            r: r["r"].as_f64(),
            lines: list(&r["lines"]).iter().map(|s| s.as_str().unwrap_or("").to_string()).collect(),
        })
        .collect();
    let got = json!([
        sp::point_labels(&reqs, 1.0, 1.8, &mut tk, "T", "#222"),
        boxes(&tk),
        sp::point_labels(&[], 1.0, 1.8, &mut Vec::new(), "T", "#000000")
    ]);
    assert_same(&o["plabels"], &got, "plabels");
}

#[test]
fn contours_and_items() {
    let o = oracle();
    let base = o["in"]["base"].clone();
    let ex = contours(&o["in"]["exCont"]);
    let fg = contours(&o["in"]["fgCont"]);
    let rj = |r: Vec<Vec<P2>>| -> Value {
        Value::Array(r.iter().map(|x| Value::Array(x.iter().map(|p| json!({ "x": p.x, "y": p.y })).collect())).collect())
    };
    let mut runs: Vec<Value> = fg.iter().map(|c| rj(sp::changed_runs(&c.pts, c.closed, c.z, &elev, 0.02))).collect();
    runs.push(rj(sp::changed_runs(&[P2 { x: 0.0, y: 0.0 }, P2 { x: 1.0, y: 0.0 }, P2 { x: 2.0, y: 0.0 }], true, 100.0, &elev, 1000.0)));
    assert_same(&o["runs"], &json!(runs), "runs");
    let disp = |d: Value| d;
    let sets = vec![
        sp::contour_sets(&base["display"], Some(&ex), Some(&fg), &elev),
        sp::contour_sets(&base["display"], Some(&ex), None, &elev),
        sp::contour_sets(&base["display"], None, Some(&fg), &elev),
        sp::contour_sets(&disp(json!({ "interval": 0.5, "major": 2 })), Some(&ex), Some(&fg), &elev),
        sp::contour_sets(&json!({}), Some(&ex), Some(&fg), &elev),
    ];
    assert_same(&o["sets"], &json!(sets), "sets");
    let scene = list(&o["in"]["scene"]);
    // landscape: nothing drawn in these cases
    let hard = || Vec::<Value>::new();
    let ls = json!({ "hardscape": [], "plants": [], "beds": [], "hedges": [], "areas": [] });
    let mut with = base.clone();
    with["landscape"] = ls;
    let got = vec![
        json!(sp::landscape_items(&with, true, true, &hard, &hard)),
        json!(sp::landscape_items(&base, true, true, &hard, &hard)),
        json!(sp::landscape_items(&with, false, false, &hard, &hard)),
    ];
    assert_same(&o["landscape"], &json!(got), "landscape");
    let stalls = sp::lot_stalls(&base);
    let pitems = sp::parking_items(&base, 0.5);
    assert_same(&o["parking"]["stalls"], &json!(stalls), "stalls");
    assert_same(&o["parking"]["items"], &json!(pitems.len()), "parking item count");
    assert_same(&o["parking"]["itemsSum"], &summ(&pitems), "parking items");
    let mut b2 = base.clone();
    b2["parking"] = json!([]);
    b2["zoning"] = json!([]);
    b2["masses"] = json!([]);
    let site = vec![summ(&sp::site_items(&base, &scene, 0.5, vec![])), summ(&sp::site_items(&b2, &scene, 2.0, vec![]))];
    assert_same(&o["site"], &json!(site), "site items");
    let s1 = sp::contour_sets(&base["display"], Some(&ex), Some(&fg), &elev);
    let (gi, gs) = sp::grading_items(&base, &scene, 0.5, s1);
    let s2 = sp::contour_sets(&json!({ "interval": 0.5, "major": 2 }), Some(&ex), Some(&fg), &elev);
    let mut b3 = base.clone();
    b3["display"] = json!({ "interval": 0.5, "major": 2 });
    let (gi2, gs2) = sp::grading_items(&b3, &scene, 1.0, s2);
    assert_same(&o["grading"], &json!([{ "items": summ(&gi), "sets": gs }, { "items": summ(&gi2), "sets": gs2 }]), "grading");
}

#[test]
fn utilities() {
    let o = oracle();
    let base = o["in"]["base"].clone();
    let chk = check();
    let mut metric = base.clone();
    metric["units"] = json!("m");
    metric["network"]["type"] = json!("sanitary");
    let got = vec![
        sp::utility_data(&base, Some(&chk)),
        sp::utility_data(&metric, Some(&chk)),
        sp::utility_data(&json!({}), None),
        sp::utility_data(&json!({ "network": { "structures": [] }, "water": { "nodes": [] } }), None),
    ];
    assert_same(&o["udata"], &json!(got), "utility data");
    let scene = list(&o["in"]["scene"]);
    let named = o["in"]["named"].clone();
    let (items, data) = sp::utility_items(&named, &scene, 0.5, sp::utility_data(&named, Some(&chk)));
    assert_same(&o["uitems"], &json!({ "items": summ(&items), "data": data }), "utility items");
}

#[test]
fn erosion_lighting_sheet() {
    let o = oracle();
    let base = o["in"]["base"].clone();
    let scene = list(&o["in"]["scene"]);
    let mut lc: Vec<(String, String)> = sp::layer_colors(&base).into_iter().collect();
    lc.sort();
    let want: Vec<(String, String)> = {
        let mut v: Vec<(String, String)> = list(&o["lcolors"])
            .iter()
            .map(|p| (p[0].as_str().unwrap_or("").to_string(), p[1].as_str().unwrap_or("").to_string()))
            .collect();
        v.sort();
        v.dedup_by(|a, b| a.0 == b.0);
        v
    };
    assert_eq!(lc, want, "layer colors");
    let mut metric = base.clone();
    metric["units"] = json!("m");
    let got = vec![summ(&sp::erosion_plan_items(&base, &scene, 2.0)), summ(&sp::erosion_plan_items(&metric, &scene, 0.5))];
    assert_same(&o["eplan"], &json!(got), "erosion plan");
    assert_same(&o["plant"], &summ(&sp::planting_items(&base, vec![])), "planting items");
    let plan = o["in"]["plan"].clone();
    let got = vec![
        summ(&sp::lighting_items(&base, &plan, 0.5, 2.0)),
        summ(&sp::lighting_items(&base, &json!({ "luminaires": [], "iso": [], "grid": [], "outline": [] }), 1.0, 1.0)),
    ];
    assert_same(&o["light"], &json!(got), "lighting items");
    let mut sh = sp::Sheet::default();
    sp::north_arrow(&mut sh, 10.0, 20.0);
    sp::box_(&mut sh, 1.0, 2.0, 3.0, 4.0, 0.25, "#000000");
    sp::box_(&mut sh, 1.0, 2.0, 3.0, 4.0, 0.5, "#fff");
    let colors: std::collections::HashMap<String, String> =
        [("A", "#aa0000"), ("Z", "#00ff00")].iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
    sp::mm_items(&mut sh, &list(&o["in"]["mi"]), &colors);
    assert_same(&o["sheet"], &json!({ "chrome": sh.chrome, "chromeTexts": sh.chrome_texts }), "sheet");
}
