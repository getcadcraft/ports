//! coord-grid.js (0.17.0) against the module run under Node. Expected values are the JavaScript's own:
//!   node cg_oracle.mjs > tests/data/coord_grid_oracle.json
//! (windows and untrusted grids cleaned; round spacings and the smallest allowed one for boxes from 0.2 to 5e6 wide; typed and
//! automatic spacing; decimals; line values; counts; the covered box; items of lines and crosses with the default, a bare
//! and a custom label, including a refused spacing; the box with room for labels). Large item lists are compared by
//! count, a weighted sum of the segments, the first and last, and the labels joined. The file holds the inputs.

mod oracle_util;
use cc_civil::coord_grid as cg;
use cc_civil::js::jnum;
use oracle_util::assert_same;
use serde_json::{Value, json};

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/coord_grid_oracle.json")).expect("oracle")
}
fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
fn bx(v: &Value) -> cg::Box2 {
    let f = |k: &str| v[k].as_f64().unwrap_or(f64::NAN);
    cg::Box2 { min_x: f("minX"), max_x: f("maxX"), min_y: f("minY"), max_y: f("maxY") }
}
fn sum_items(items: &[Value]) -> Vec<Value> {
    items
        .iter()
        .map(|it| match it.get("segs").and_then(Value::as_array) {
            Some(s) => {
                let sum = s.iter().fold(0.0, |a, q| {
                    let g = |i: usize| q[i].as_f64().unwrap_or(f64::NAN);
                    a + g(0) + g(1) * 3.0 + g(2) * 5.0 + g(3) * 7.0
                });
                json!({"layer": it["layer"], "kind": it["kind"], "n": s.len(), "sum": jnum(sum), "first": s.first(), "last": s.last()})
            }
            None => it.clone(),
        })
        .collect()
}
fn items_json(r: &cg::GridItems) -> Value {
    let mut v = r.to_json();
    let its = sum_items(&r.items);
    v["items"] = if its.len() > 40 {
        let text_sum = its[1..].iter().fold(0.0, |s, x| s + x["x"].as_f64().unwrap_or(f64::NAN) + x["y"].as_f64().unwrap_or(f64::NAN));
        let strs: Vec<String> = its[1..].iter().map(|t| t["text"].as_str().unwrap_or("").to_string()).collect();
        json!({"n": its.len(), "first": its[0], "last": its[its.len() - 1], "textSum": jnum(text_sum), "texts": its[1..its.len().min(6)], "textStr": strs.join("|")})
    } else {
        Value::Array(its)
    };
    v
}

#[test]
fn cleaning_and_spacing() {
    let o = oracle();
    let wins = list(&o["in"]["wins"]);
    assert_same(&o["win"], &Value::Array(wins.iter().map(|w| cg::clean_window(w).unwrap_or(Value::Null)).collect()), "window");
    let grids = list(&o["in"]["grids"]);
    let cleaned: Vec<Value> = grids.iter().map(cg::clean_grid).collect();
    assert_same(&o["grid"], &Value::Array(cleaned.clone()), "grid");
    let boxes: Vec<cg::Box2> = list(&o["in"]["boxes"]).iter().map(bx).collect();
    assert_same(&o["auto"], &json!(boxes.iter().map(cg::auto_spacing).collect::<Vec<_>>()), "auto spacing");
    assert_same(&o["minsp"], &json!(boxes.iter().map(cg::min_spacing).collect::<Vec<_>>()), "min spacing");
    let gs = [
        cleaned[3].clone(),
        cleaned[4].clone(),
        cleaned[7].clone(),
        cleaned[8].clone(),
        json!({"auto": false, "spacing": 0}),
        json!({"auto": false}),
    ];
    let sp: Vec<f64> = gs.iter().flat_map(|g| boxes.iter().map(move |b| cg::spacing_of(g, b))).collect();
    assert_same(&o["spacingOf"], &json!(sp), "spacingOf");
    let dec: Vec<usize> =
        [100.0, 2.5, 0.05, 0.001, 1.0 / 3.0, 1e-6, 12345.678, 0.125, 7e-7, 1e6].iter().map(|s| cg::decimals_of(*s)).collect();
    assert_same(&o["decimals"], &json!(dec), "decimals");
    let lv: Vec<Vec<f64>> = [
        (0.0, 100.0, 25.0),
        (0.5, 10.0, 2.0),
        (-3.0, 3.0, 1.0),
        (0.0, 0.37, 0.05),
        (1.0, 1.5, 2.0),
        (500000.0, 500123.4, 20.0),
        (-1e-9, 1.0, 0.1),
        (10.0, 5.0, 1.0),
        (0.0, 1.0, 0.3),
    ]
    .iter()
    .map(|(a, b, s)| cg::line_values(*a, *b, *s))
    .collect();
    assert_same(&o["lv"], &json!(lv), "line values");
    let counts: Vec<Value> = boxes
        .iter()
        .map(|b| {
            let (e, n) = cg::counts(b, 50.0);
            json!({"nE": e, "nN": n})
        })
        .collect();
    assert_same(&o["counts"], &json!(counts), "counts");
    let ext = Some(bx(&o["in"]["ext"]));
    let nan_ext = Some(cg::Box2 { min_x: 1.0, max_x: f64::NAN, min_y: 0.0, max_y: 1.0 });
    let cb = |g: &Value, e: Option<cg::Box2>| cg::cover_box(g, e).map_or(Value::Null, |b| b.to_json());
    let cover = json!([
        cb(&cleaned[4], ext),
        cb(&cleaned[3], ext),
        cb(&cleaned[3], None),
        cb(&cleaned[3], nan_ext),
        cb(&cleaned[9], None),
        cb(&json!({"cover": "window", "window": null}), ext)
    ]);
    assert_same(&o["cover"], &cover, "cover box");
}

#[test]
fn items_and_label_box() {
    let o = oracle();
    let cleaned: Vec<Value> = list(&o["in"]["grids"]).iter().map(cg::clean_grid).collect();
    let boxes: Vec<cg::Box2> = list(&o["in"]["boxes"]).iter().map(bx).collect();
    let with = |g: &Value, k: &str, v: Value| {
        let mut x = g.clone();
        x[k] = v;
        x
    };
    let g3 = &cleaned[3];
    let mut shown = g3.clone();
    shown["show"] = json!(true);
    let crosses = with(g3, "style", json!("crosses"));
    let bare = with(g3, "labels", json!("bare"));
    let mut fine = with(&crosses, "auto", json!(false));
    fine["spacing"] = json!(0.5);
    let mut tiny = with(g3, "auto", json!(false));
    tiny["spacing"] = json!(0.01);
    let lab = |a: &str, t: &str| format!("{a}:{t}");
    let mut got = Vec::new();
    for g in [&shown, &cleaned[4], &crosses, &bare, &fine, &tiny] {
        for b in &boxes[..5] {
            got.push(items_json(&cg::grid_items(g, b, 0.5, &cg::ne_label)));
            got.push(items_json(&cg::grid_items(g, b, 2.5, &lab)));
        }
    }
    assert_same(&o["items"], &Value::Array(got), "items");
    let mut lb = Vec::new();
    for g in [g3, &cleaned[4], &bare, &tiny] {
        for b in &boxes {
            lb.push(cg::label_box(g, b, 0.5).to_json());
        }
    }
    assert_same(&o["lbox"], &Value::Array(lb), "label box");
    assert_same(&o["consts"], &json!([cg::LAYER, cg::MAX_LINES, cg::CROSS_MM, cg::GAP_MM, cg::DEF_TEXT_MM]), "consts");
}
