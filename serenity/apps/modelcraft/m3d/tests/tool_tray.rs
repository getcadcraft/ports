//! tool-tray-record.js and the pure half of tool-tray-solid.js against the JS run under node. Oracle data: tests/data/tool_tray_oracle.json, made with
//! `MC_APP=<ModelCraft 0.17.0 app folder> node o_tray.mjs tool_tray_oracle.json` (o_tray.mjs imports tool-tray-record.js and tool-tray-solid.js of ModelCraft 0.17.0:
//! `cleanSettings`, `cleanItem` and `cleanTray` on 44 settings, 142 tools and 11 records, many of them hostile (strings for numbers, hex, arrays and objects for
//! points, control characters, limits), and `transform`, `pointAt`, `nearestShare`, `smallestBox`, `autoRecess`, `recessPoints`, `bodyOf`, `depthOf` and
//! `holesOf` on eleven outlines (a line and a point among them) and every cleaned setting). The manifold-based half is not in Rust.

use cc_m3d::tool_tray::{
    HOLES, Item, MAX_HEIGHT, MAX_POINTS, MAX_TOOLS, Settings, auto_recess, body_of, clean_item, clean_settings, clean_tray, depth_of,
    holes_of, nearest_share, point_at, recess_points, smallest_box, transform,
};
use serde_json::{Value, json};

/// The oracle writes NaN and infinities as '@nan' / '@inf' / '@-inf'.
fn num(v: &Value) -> f64 {
    match v {
        Value::String(s) if s == "@inf" => f64::INFINITY,
        Value::String(s) if s == "@-inf" => f64::NEG_INFINITY,
        Value::String(_) => f64::NAN,
        x => x.as_f64().unwrap_or(f64::NAN),
    }
}
fn eq(a: f64, b: f64) -> bool {
    (a.is_nan() && b.is_nan()) || a == b || (a - b).abs() <= 1e-9 * (1.0 + b.abs())
}
fn pt(v: &Value) -> [f64; 2] {
    [num(&v[0]), num(&v[1])]
}
fn pts(v: &Value) -> Vec<[f64; 2]> {
    v.as_array().map(|a| a.iter().map(pt).collect()).unwrap_or_default()
}
/// The input as the Rust gets it (the oracle's '@undef' is JS undefined).
fn input(v: &Value) -> Value {
    if v.as_str() == Some("@undef") { Value::Null } else { v.clone() }
}
fn opt(v: &Value) -> Option<f64> {
    if v.is_null() { None } else { Some(num(v)) }
}

fn same_item(g: &Item, w: &Value, tag: &str) {
    assert_eq!(g.name, w["name"].as_str().unwrap_or(""), "{tag}: name");
    let wp = pts(&w["pts"]);
    assert_eq!(g.pts.len(), wp.len(), "{tag}: pts");
    for (a, b) in g.pts.iter().zip(&wp) {
        assert!(eq(a[0], b[0]) && eq(a[1], b[1]), "{tag}: pt {a:?} {b:?}");
    }
    for (a, k) in [(g.x, "x"), (g.y, "y"), (g.angle, "angle")] {
        assert!(eq(a, num(&w[k])), "{tag}: {k} {a} {}", w[k]);
    }
    assert_eq!(g.mirror, w["mirror"] == Value::Bool(true), "{tag}: mirror");
    assert_eq!(g.cut, w["cut"] == Value::Bool(true), "{tag}: cut");
    assert_eq!(g.depth.is_some(), !w["depth"].is_null(), "{tag}: depth");
    if let Some(d) = g.depth {
        assert!(eq(d, num(&w["depth"])), "{tag}: depth {d}");
    }
    assert_eq!(f64::from(g.recess), num(&w["recess"]), "{tag}: recess");
    for k in 0..2 {
        assert_eq!(g.at[k].is_some(), !w["at"][k].is_null(), "{tag}: at {k}");
        if let (Some(a), Some(b)) = (g.at[k], opt(&w["at"][k])) {
            assert!(eq(a, b), "{tag}: at {k}");
        }
    }
}
fn same_settings(g: &Settings, w: &Value, tag: &str) {
    assert_eq!(g.block, w["kind"].as_str() == Some("block"), "{tag}: kind");
    assert_eq!(g.holes, w["holes"].as_str().unwrap_or(""), "{tag}: holes");
    for (a, k) in [
        (g.l, "l"),
        (g.w, "w"),
        (g.h, "h"),
        (g.radius, "radius"),
        (g.floor, "floor"),
        (g.u, "u"),
        (g.v, "v"),
        (g.n, "n"),
        (g.clearance, "clearance"),
        (g.depth, "depth"),
        (g.gap, "gap"),
        (g.recess_d, "recessD"),
        (g.magnet_d, "magnetD"),
        (g.magnet_h, "magnetH"),
        (g.screw_d, "screwD"),
        (g.screw_h, "screwH"),
    ] {
        assert!(eq(a, num(&w[k])), "{tag}: {k} {a} {}", w[k]);
    }
}
fn oracle() -> Value {
    serde_json::from_str(include_str!("data/tool_tray_oracle.json")).expect("oracle")
}

#[test]
fn records_are_cleaned_as_the_js_cleans_them() {
    let o = oracle();
    assert_eq!(MAX_TOOLS as i64, o["limits"]["TRAY"]["maxTools"].as_i64().unwrap_or(-1));
    assert_eq!(MAX_POINTS as i64, o["limits"]["TRAY"]["maxPoints"].as_i64().unwrap_or(-1));
    assert!(eq(MAX_HEIGHT, num(&o["limits"]["TRAY"]["maxHeight"])));
    assert_eq!(
        HOLES.to_vec(),
        o["limits"]["HOLES"].as_array().map(|a| a.iter().map(|x| x.as_str().unwrap_or("")).collect::<Vec<_>>()).unwrap_or_default()
    );
    let settings = o["settings"].as_array().cloned().unwrap_or_default();
    assert_eq!(settings.len(), 44);
    for (i, c) in settings.iter().enumerate() {
        same_settings(&clean_settings(&input(&c["in"])), &c["out"], &format!("settings {i}"));
    }
    let items = o["items"].as_array().cloned().unwrap_or_default();
    assert_eq!(items.len(), 142);
    let mut kept = 0;
    for (i, c) in items.iter().enumerate() {
        let got = clean_item(&input(&c["in"]));
        match (&got, &c["out"]) {
            (Some(g), w) if w.is_object() => {
                same_item(g, w, &format!("item {i}"));
                kept += 1;
            }
            (None, w) => assert!(w.is_null(), "item {i} should read"),
            _ => panic!("item {i} should not read"),
        }
    }
    assert!(kept >= 120, "{kept}");
    let trays = o["trays"].as_array().cloned().unwrap_or_default();
    assert_eq!(trays.len(), 11);
    for (i, c) in trays.iter().enumerate() {
        match (clean_tray(&input(&c["in"])), &c["out"]) {
            (Some(g), w) if w.is_object() => {
                same_settings(&g.settings, &w["settings"], &format!("tray {i}"));
                let wi = w["items"].as_array().cloned().unwrap_or_default();
                assert_eq!(g.items.len(), wi.len(), "tray {i}: items");
                for (a, b) in g.items.iter().zip(&wi) {
                    same_item(a, b, &format!("tray {i}"));
                }
                assert_eq!(g.source, w["source"].as_str().unwrap_or(""), "tray {i}: source");
                for k in 0..3 {
                    assert!(eq(g.sig[k], num(&[&w["sig"]["f"], &w["sig"]["v"], &w["sig"]["c"]][k].clone())), "tray {i}: sig");
                }
            }
            (None, w) => assert!(w.is_null(), "tray {i} should read"),
            _ => panic!("tray {i} should not read"),
        }
    }
}

#[test]
fn outlines_recesses_and_bodies_are_as_the_js_has_them() {
    let o = oracle();
    for b in o["boxes"].as_array().cloned().unwrap_or_default() {
        let k = b["k"].as_str().unwrap_or("");
        let shape = pts(&o["shapes"][k]);
        let g = smallest_box(&shape);
        let w = &b["box"];
        for (a, key) in [(g.area, "area"), (g.long, "long"), (g.short, "short")] {
            assert!(eq(a, num(&w[key])), "{k}: {key} {a} {}", w[key]);
        }
        assert!(eq(g.c[0], num(&w["c"][0])) && eq(g.c[1], num(&w["c"][1])), "{k}: c");
        assert!(eq(g.u[0], num(&w["u"][0])) && eq(g.u[1], num(&w["u"][1])), "{k}: u");
        for s in b["shares"].as_array().cloned().unwrap_or_default() {
            let p = point_at(&shape, num(&s[0]));
            assert!(eq(p[0], num(&s[1][0])) && eq(p[1], num(&s[1][1])), "{k}: pointAt {s}");
        }
        for s in b["near"].as_array().cloned().unwrap_or_default() {
            assert!(eq(nearest_share(&shape, pt(&s[0])), num(&s[1])), "{k}: nearestShare {s}");
        }
        for (n, want) in b["auto"].as_array().cloned().unwrap_or_default().iter().enumerate() {
            let got = auto_recess(&shape, n);
            let w = want.as_array().cloned().unwrap_or_default();
            assert_eq!(got.len(), w.len(), "{k}: autoRecess {n}");
            for (a, b) in got.iter().zip(&w) {
                assert!(eq(*a, num(b)), "{k}: autoRecess {n} {a} {b}");
            }
        }
    }
    let places = o["places"].as_array().cloned().unwrap_or_default();
    assert_eq!(places.len(), 77);
    for (i, c) in places.iter().enumerate() {
        let item = clean_item(&c["item"]).expect("item");
        let t = transform(&item);
        for (p, w) in [[0.0, 0.0], [10.0, 0.0], [1.0, 2.0], [-5.0, 7.0]].iter().zip(c["p"].as_array().cloned().unwrap_or_default()) {
            let g = t(*p);
            assert!(eq(g[0], num(&w[0])) && eq(g[1], num(&w[1])), "place {i}");
        }
        let r = recess_points(&item);
        let w = c["recess"].as_array().cloned().unwrap_or_default();
        assert_eq!(r.len(), w.len(), "place {i}: recess");
        for (a, b) in r.iter().zip(&w) {
            assert!(eq(a[0], num(&b[0])) && eq(a[1], num(&b[1])), "place {i}: recess {a:?} {b}");
        }
    }
    let bodies = o["body"].as_array().cloned().unwrap_or_default();
    assert_eq!(bodies.len(), 44);
    let mut holed = 0;
    for (i, c) in bodies.iter().enumerate() {
        let s = clean_settings(&json!({
            "kind": c["s"]["kind"], "l": c["s"]["l"], "w": c["s"]["w"], "h": c["s"]["h"], "radius": c["s"]["radius"], "floor": c["s"]["floor"], "u": c["s"]["u"], "v": c["s"]["v"],
            "n": c["s"]["n"], "clearance": c["s"]["clearance"], "depth": c["s"]["depth"], "gap": c["s"]["gap"], "recessD": c["s"]["recessD"], "holes": c["s"]["holes"],
            "magnetD": c["s"]["magnetD"], "magnetH": c["s"]["magnetH"], "screwD": c["s"]["screwD"], "screwH": c["s"]["screwH"],
        }));
        let b = body_of(&s);
        for (a, k) in [(b.w, "w"), (b.d, "d"), (b.h, "h"), (b.r, "r"), (b.floor_z, "floorZ"), (b.max_depth, "maxDepth")] {
            assert!(eq(a, num(&c["b"][k])), "body {i}: {k} {a} {}", c["b"][k]);
        }
        match (holes_of(&s), &c["holes"]) {
            (Some(h), w) if w.is_object() => {
                assert_eq!(h.kind, w["kind"].as_str().unwrap_or(""), "holes {i}");
                for (a, k) in [(h.magnets, "magnets"), (h.screws, "screws"), (h.deep, "deep")] {
                    assert!(eq(a, num(&w[k])), "holes {i}: {k} {a} {}", w[k]);
                }
                for (a, k) in [
                    (h.fit.clearance, "clearance"),
                    (h.fit.magnet_d, "magnetD"),
                    (h.fit.magnet_h, "magnetH"),
                    (h.fit.screw_d, "screwD"),
                    (h.fit.screw_h, "screwH"),
                ] {
                    assert!(eq(a, num(&w["fit"][k])), "holes {i}: fit {k} {a} {}", w["fit"][k]);
                }
                holed += 1;
            }
            (None, w) => assert!(w.is_null(), "holes {i}"),
            _ => panic!("holes {i}"),
        }
        let items: Vec<Item> =
            o["items"].as_array().cloned().unwrap_or_default().iter().take(3).filter_map(|c| clean_item(&c["in"])).collect();
        for (it, w) in items.iter().zip(c["d"].as_array().cloned().unwrap_or_default()) {
            assert!(eq(depth_of(&s, it), num(&w)), "depth {i}");
        }
    }
    assert!(holed >= 5, "{holed}");
}
