//! Dividers where you want them and the drawer helpers of grid-bin-solid.js (0.17.0) against the JS run under Node: layoutRects with shares, dividerCentres, cellSpans,
//! moveDivider (every layout, both axes, every divider and a spread of places, the limits), lineHidden, equalDividers, joinCells / splitCell / resizeLayout carrying the
//! shares, drawerFit and drawerMargins. Oracle: `MC_APP=<ModelCraft 0.17.0 app folder> node tests/oracle_js/o_gridbin_dividers.mjs tests/data/gridbin_dividers_017_oracle.json`.

mod m4common;
use cc_m3d::gridbin_dividers::*;
use cc_m3d::gridbin_layout::{Layout, layout_rects};
use m4common::same;
use serde_json::{Value, json};

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/gridbin_dividers_017_oracle.json")).expect("oracle")
}
fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
fn num(v: &Value) -> f64 {
    match v {
        Value::String(s) => match s.as_str() {
            "NaN" => f64::NAN,
            "Infinity" => f64::INFINITY,
            "-Infinity" => f64::NEG_INFINITY,
            _ => f64::NAN,
        },
        x => x.as_f64().unwrap_or(f64::NAN),
    }
}
fn lay(v: &Value) -> Layout {
    Layout {
        cols: v["cols"].as_i64().unwrap_or(0),
        rows: v["rows"].as_i64().unwrap_or(0),
        cells: list(&v["cells"]).iter().map(|r| list(r).iter().map(|x| x.as_i64().unwrap_or(0)).collect()).collect(),
    }
}
fn shares(v: &Value, k: &str) -> Option<Vec<f64>> {
    v.get(k).and_then(Value::as_array).map(|a| a.iter().map(num).collect())
}
fn divs(v: &Value) -> Dividers {
    Dividers { xs: shares(v, "xs"), ys: shares(v, "ys") }
}
fn out_json(l: &Layout, d: &Dividers) -> Value {
    let mut o = json!({"cols": l.cols, "rows": l.rows, "cells": l.cells});
    if let Some(x) = &d.xs {
        o["xs"] = json!(x);
    }
    if let Some(y) = &d.ys {
        o["ys"] = json!(y);
    }
    o
}
fn code(e: &cc_m3d::Error) -> Value {
    match e {
        cc_m3d::Error::Msg(s) => json!({"error": s.split(": ").next().unwrap_or(""), "msg": s.split_once(": ").map_or("", |x| x.1)}),
        _ => json!({"error": "type", "msg": ""}),
    }
}
fn res(r: cc_m3d::Res<(Layout, Dividers)>) -> Value {
    match r {
        Ok((l, d)) => out_json(&l, &d),
        Err(e) => code(&e),
    }
}

#[test]
fn shares_and_rects() {
    let o = oracle();
    for r in list(&o["rects"]) {
        let name = r[0].as_str().unwrap_or("");
        let l = &o["layouts"][name];
        let got = match layout_rects17(l) {
            Ok(v) => json!(v.iter().map(|q| json!({"id": q.id, "c0": q.c0, "c1": q.c1, "r0": q.r0, "r1": q.r1})).collect::<Vec<_>>()),
            Err(e) => code(&e),
        };
        same(&got, &r[1], &format!("rects {name}"));
    }
    // the plain layoutRects of 0.16 knows no shares: the same layouts with bad shares pass it
    assert!(layout_rects(&o["layouts"]["badLength"]).is_ok());
    for c in list(&o["centres"]) {
        let l = shares(&json!({"l": c["l"]}), "l");
        let (n, span, div) = (c["n"].as_i64().unwrap_or(0), num(&c["span"]), num(&c["div"]));
        same(&json!(divider_centres(l.as_deref(), n, span, div)), &c["c"], "centres");
        same(&json!(cell_spans(l.as_deref(), n, span, div)), &c["s"], "spans");
    }
}

#[test]
fn moving_dividers() {
    let o = oracle();
    let (mut limits, mut moved, mut stayed) = (0, 0, 0);
    for m in list(&o["moves"]) {
        let name = m["layout"].as_str().unwrap_or("");
        let l = &o["layouts"][name];
        let axis = m["axis"].as_str().unwrap_or("x").chars().next().unwrap_or('x');
        let (span, div, min) = (m.get("span").map_or(160.0, num), m.get("div").map_or(1.2, num), m.get("min").map_or(10.0, num));
        let got = move_divider(&lay(l), &divs(l), axis, m["i"].as_i64().unwrap_or(0), num(&m["pos"]), span, div, min);
        let want = &m["r"];
        let at = format!("{name} {axis} {} {}", m["i"], m["pos"]);
        same(&json!(got.dividers.xs), &want["layout"]["xs"], &at);
        same(&json!(got.dividers.ys), &want["layout"]["ys"], &at);
        match (&want["pos"], got.pos) {
            (Value::Null, None) => stayed += 1,
            (w, Some(p)) => {
                same(&json!(p), w, &at);
                moved += 1;
            }
            _ => panic!("{at}: moved or not"),
        }
        assert_eq!(got.limit.map(str::to_string), want["limit"].as_str().map(str::to_string), "{at}: limit");
        limits += usize::from(got.limit.is_some());
    }
    assert_eq!((limits, moved, stayed), (262, 362, 658));
    for h in list(&o["hidden"]) {
        let l = lay(&o["layouts"][h["layout"].as_str().unwrap_or("")]);
        let axis = h["axis"].as_str().unwrap_or("x").chars().next().unwrap_or('x');
        let got = line_hidden(&l, axis, h["i"].as_i64().unwrap_or(0));
        match (got, &h["r"]) {
            (Some(b), Value::Bool(w)) => assert_eq!(b, *w, "hidden {h}"),
            (None, r) => assert_eq!(r["error"], "type", "hidden {h}"),
            (g, r) => panic!("hidden {h}: {g:?} vs {r}"),
        }
    }
    for e in list(&o["equal"]) {
        let l = &o["layouts"][e[0].as_str().unwrap_or("")];
        same(&out_json(&lay(l), &equal_dividers(&divs(l))), &e[1], "equal");
    }
}

#[test]
fn edits_carry_the_shares() {
    let o = oracle();
    for e in list(&o["edits"]) {
        let name = e["layout"].as_str().unwrap_or("");
        let l = &o["layouts"][name];
        let (lay0, d) = (lay(l), divs(l));
        let (op, at) = (e["op"].as_str().unwrap_or(""), format!("{name} {}", e["op"]));
        let pair = |v: &Value| [v[0].as_i64().unwrap_or(0), v[1].as_i64().unwrap_or(0)];
        let (got, want) = match op {
            "join" => (res(join_cells17(&lay0, &d, pair(&e["a"]), pair(&e["b"]))), &e["r"]),
            "split" => (
                split_cell17(&lay0, &d, pair(&e["at"])).map_or_else(|| json!({"error": "type", "msg": ""}), |(l, d)| out_json(&l, &d)),
                &e["r"],
            ),
            _ => (res(resize_layout17(&lay0, &d, num(&e["c"]), num(&e["r"]))), &e["r2"]),
        };
        same(&got, want, &format!("{at} {} {}", e["c"], e["r"]));
    }
}

#[test]
fn drawers() {
    let o = oracle();
    let (mut fits, mut margins) = (0, 0);
    let mut last: Option<DrawerFit> = None;
    for f in list(&o["fit"]) {
        if f.get("margins").is_some() {
            // a margins row follows the fit row it is made from
            let g = last.as_ref().expect("a fit before its margins");
            let side = f["side"].as_str().unwrap_or("share");
            let mm = drawer_margins(g, side);
            same(&json!({"l": mm.l, "r": mm.r, "f": mm.f, "b": mm.b}), &f["r"], &format!("margins {} {side}", f["of"]));
            margins += 1;
            continue;
        }
        let (u, lim) = (f["u"].as_f64().unwrap_or(42.0), f["lim"].as_f64().unwrap_or(12.0));
        let g = drawer_fit(num(&f["w"]), num(&f["d"]), u, lim);
        let got = json!({"nx": g.nx, "ny": g.ny, "wholeX": g.whole_x, "wholeY": g.whole_y, "leftX": g.left_x, "leftY": g.left_y, "restX": g.rest_x, "restY": g.rest_y, "plates": g.plates});
        same(&got, &f["r"], &format!("fit {} {}", f["w"], f["d"]));
        fits += 1;
        last = Some(g);
    }
    assert_eq!(fits, 16);
    assert!(margins > 40, "{margins}");
}
