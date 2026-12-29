//! The 0.17.0 sheet builder of drawings.js (`drawings_sheet17.rs`) against the JS under node: 15 sequences of calls on one builder (dimensions with the
//! tracker, chains, rows, labels, labels with leader lines, marks, weld symbols with grooves) on five sheets, with other dimension styles and in feet and
//! inches. Oracle: `DC_APP=<0.17.0 app folder> DC_TMP=<a scratch folder> node --import ./reg.mjs o_sheet17.mjs ../data/drawings_sheet17_oracle.json`,
//! run in tests/oracle_js (the JS i18n is the echo stub, as in every DetailCraft oracle).

mod common;
use cc_detail::dim_style::with_dims;
use cc_detail::dimrows::{Row, row_h, row_v};
use cc_detail::display::To;
use cc_detail::drawings::BoxP;
use cc_detail::drawings_sheet17::{PO, S17, Sheet17, WeldOpts};
use cc_detail::sheet_units::set_sheet_units;
use common::{arr, deq, n};
use serde_json::{Value, json};

fn to(o: &Value) -> To {
    let align = match o["align"].as_str() {
        Some("center") => "center",
        Some("right") => "right",
        _ => "",
    };
    To { align, rot: o.get("rot").map_or(0.0, n), bold: o["bold"].as_bool().unwrap_or(false) }
}
fn pt(v: &Value) -> [f64; 2] {
    [n(&v[0]), n(&v[1])]
}
fn nums(v: &Value) -> Vec<f64> {
    arr(v).iter().map(n).collect()
}
fn weld_opts(o: &Value) -> WeldOpts {
    let mut w = WeldOpts::default();
    w.all_around = o["allAround"].as_bool().unwrap_or(false);
    w.both = o["both"].as_bool().unwrap_or(false);
    w.pending = o["pending"].as_bool().unwrap_or(false);
    w.tail = o["tail"].as_str().unwrap_or("").to_string();
    w.cjp = o.get("cjp").cloned();
    w.pjp = o.get("pjp").cloned();
    if let Some(r) = o.get("reach") {
        w.reach = n(r);
    }
    if let Some(r) = o.get("lift") {
        w.lift = n(r);
    }
    w.dir = o.get("dir").map_or(1.0, n);
    w
}

fn replay(sc: &Value) -> S17 {
    let sheet = Sheet17::use_paper(sc["paper"].as_str().unwrap_or("A3"), sc["block"].as_str().unwrap_or("corner"));
    let mut s = S17::new(sheet);
    let mut avoid: Vec<BoxP> = Vec::new();
    for q in arr(&sc["ops"]) {
        let view = q["view"].as_str().unwrap_or("").to_string();
        let (k, b) = (q.get("k").map_or(0.0, n), q.get("b").map_or(0.0, n));
        let xf = move |v: f64| v * k + b;
        match q["op"].as_str().unwrap_or("") {
            "P" => s.p(arr(&q["pts"]).iter().map(pt).collect(), PO::w(n(&q["w"]))),
            "rect" => {
                let a = nums(&q["a"]);
                s.p(vec![[a[0], a[1]], [a[2], a[1]], [a[2], a[3]], [a[0], a[3]]], PO::w(0.35).closed());
            }
            "C" => s.c(pt(&q["c"]), n(&q["r"]), 0.3, false),
            "dimH" => {
                let av = if q["avoid"].as_bool().unwrap_or(false) { Some(&mut avoid) } else { None };
                s.dim_h(n(&q["x1"]), n(&q["x2"]), n(&q["y"]), n(&q["from"]), n(&q["value"]), &view, n(&q["out"]), av);
            }
            "dimV" => {
                let av = if q["avoid"].as_bool().unwrap_or(false) { Some(&mut avoid) } else { None };
                s.dim_v(n(&q["y1"]), n(&q["y2"]), n(&q["x"]), n(&q["from"]), n(&q["value"]), &view, n(&q["out"]), av);
            }
            "chainH" => s.chain_h(&nums(&q["vals"]), &xf, n(&q["y"]), n(&q["from"]), n(&q["step"]), &view),
            "chainV" => s.chain_v(&nums(&q["vals"]), &xf, n(&q["y"]), n(&q["from"]), n(&q["step"]), &view),
            d @ ("rowH" | "rowV") => {
                let vals = nums(&q["vals"]);
                let ord = q["ord"].as_str().unwrap_or("always").to_string();
                let row =
                    Row { vals: &vals, at: &xf, line: n(&q["line"]), from: n(&q["from"]), ord: &ord, lo: n(&q["lo"]), hi: n(&q["hi"]) };
                if d == "rowH" {
                    row_h(&mut s.row("h", &view), &row);
                } else {
                    row_v(&mut s.row("v", &view), &row);
                }
            }
            "label" => s.label(q["s"].as_str().unwrap_or(""), n(&q["x"]), n(&q["y"]), n(&q["h"]), to(&q["o"])),
            "labelFree" => {
                let cands: Vec<(f64, f64, To)> = arr(&q["cands"]).iter().map(|c| (n(&c[0]), n(&c[1]), to(&c[2]))).collect();
                let at: Option<Vec<[f64; 2]>> = q["at"].as_array().map(|a| a.iter().map(pt).collect());
                s.label_free(q["s"].as_str().unwrap_or(""), &cands, n(&q["h"]), at.as_deref());
            }
            "marksAt" => {
                let marks: Vec<String> = arr(&q["marks"]).iter().map(|m| m.as_str().unwrap_or("").to_string()).collect();
                let y = if q["y"].is_null() { None } else { Some(n(&q["y"])) };
                s.marks_at(&marks, n(&q["x"]), n(&q["top"]), y, n(&q["side"]), n(&q["h"]), to(&q["o"]));
            }
            "weld" => s.weld_symbol(pt(&q["tip"]), n(&q["size"]), &weld_opts(&q["o"])),
            other => panic!("op {other}"),
        }
    }
    s
}

fn group_json(g: &cc_detail::dim_adjust::Group) -> Value {
    json!({ "view": g.view, "dir": g.dir, "from": g.from, "sig": g.sig, "i0": g.i0, "d0": g.d0, "i1": g.i1, "d1": g.d1, "conns": g.conns, "by": [] })
}

#[test]
fn sheet_builder_as_the_js_builds_it() {
    let all: Vec<Value> = serde_json::from_str::<Value>(include_str!("data/drawings_sheet17_oracle.json"))
        .ok()
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default();
    assert_eq!(all.len(), 15);
    let (mut items, mut welds, mut groups, mut leaders) = (0, 0, 0, 0);
    for (i, sc) in all.iter().enumerate() {
        set_sheet_units(sc["units"].as_str().unwrap_or("mm"));
        let s = if sc["dims"].is_null() { replay(sc) } else { with_dims(&sc["dims"], || replay(sc)) };
        set_sheet_units("mm");
        let got: Vec<Value> = s.items.iter().map(|it| it.j()).collect();
        let want = arr(&sc["items"]);
        assert_eq!(got.len(), want.len(), "sequence {i}: number of items");
        for (j, (g, w)) in got.iter().zip(&want).enumerate() {
            deq(g, w, &format!("sequence {i} item {j}"));
        }
        deq(&Value::Array(s.dims.clone()), &sc["dimsOut"], &format!("sequence {i} dims"));
        deq(&json!(s.labels), &sc["labels"], &format!("sequence {i} labels"));
        deq(&Value::Array(s.welds.clone()), &sc["welds"], &format!("sequence {i} welds"));
        let taken: Vec<Value> = s.taken.iter().map(|b| json!({ "x0": b.x0, "x1": b.x1, "y0": b.y0, "y1": b.y1 })).collect();
        deq(&Value::Array(taken), &sc["taken"], &format!("sequence {i} taken"));
        let gs: Vec<Value> = s.track.groups.iter().map(group_json).collect();
        deq(&Value::Array(gs), &sc["groups"], &format!("sequence {i} tracker groups"));
        items += got.len();
        welds += s.welds.len();
        groups += s.track.groups.len();
        leaders += got.iter().filter(|g| g["k"] == "circle" && n(&g["r"]) == 0.4).count();
    }
    assert!(items > 2000 && welds > 80 && groups > 50 && leaders > 0, "{items} items {welds} welds {groups} groups {leaders} leaders");
}
