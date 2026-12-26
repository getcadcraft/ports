//! JS-oracle tests for `cc_m3d::gridbin_layout` (grid-bin-solid.js at modelcraft-v0.16.0, Node): evenLayout (ten
//! inputs), layoutRects on thirteen layouts (junk tables included), joinCells / splitCell / resizeLayout on every valid
//! one, labelWords / pocketWords on 23 texts (decimal commas, non-ASCII space, 24 and 25 labels), prismXZ, and
//! labelSolid with a fake font and a fake join/cut handed to both languages (front, back, pocket, cut style, shrinking,
//! hostile weight and height, no slot, blank lines).
//! Oracle: `node glayout.mjs > data/gridbin_layout_oracle.json` (run in the sandbox).

mod m4common;
use cc_m3d::gridbin::BoolOps;
use cc_m3d::gridbin_layout::*;
use m4common::{oracle, same};
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/gridbin_layout_oracle.json");

fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
fn code(e: &cc_m3d::Error) -> String {
    match e {
        cc_m3d::Error::Msg(s) => s.split(": ").next().unwrap_or("").to_string(),
        _ => "type".into(),
    }
}
fn msg(e: &cc_m3d::Error) -> String {
    match e {
        cc_m3d::Error::Msg(s) => s.split_once(": ").map_or("", |x| x.1).to_string(),
        _ => String::new(),
    }
}
fn err_json(e: &cc_m3d::Error) -> Value {
    json!({"error": code(e), "msg": msg(e)})
}
fn lay_json(l: &Layout) -> Value {
    json!({"cols": l.cols, "rows": l.rows, "cells": l.cells})
}
fn lay_of(v: &Value) -> Layout {
    Layout {
        cols: v["cols"].as_i64().unwrap_or(0),
        rows: v["rows"].as_i64().unwrap_or(0),
        cells: list(&v["cells"]).iter().map(|r| list(r).iter().map(|x| x.as_i64().unwrap_or(0)).collect()).collect(),
    }
}
fn num_in(v: &Value) -> f64 {
    match v {
        Value::String(s) if s == "NaN" => f64::NAN,
        Value::String(s) => s.parse().unwrap_or(f64::NAN),
        x => x.as_f64().unwrap_or(f64::NAN),
    }
}
fn res_json<T>(r: cc_m3d::Res<T>, f: impl FnOnce(T) -> Value) -> Value {
    match r {
        Ok(x) => f(x),
        Err(e) => err_json(&e),
    }
}

#[test]
fn layouts() {
    let o = oracle(ORACLE);
    for r in list(&o["even"]) {
        let (c, rr) = (num_in(&r[0][0]), num_in(&r[0][1]));
        same(&res_json(even_layout(c, rr), |l| lay_json(&l)), &r[1], &format!("even {}", r[0]));
    }
    for r in list(&o["rects"]) {
        let got = res_json(layout_rects(&r[1]), |v| {
            json!(v.iter().map(|q| json!({"id": q.id, "c0": q.c0, "c1": q.c1, "r0": q.r0, "r1": q.r1})).collect::<Vec<_>>())
        });
        same(&got, &r[2], &format!("rects {}", r[0]));
    }
    let rects = list(&o["rects"]);
    let find = |k: &Value| rects.iter().find(|r| &r[0] == k).map(|r| lay_of(&r[1])).unwrap_or(Layout { cols: 0, rows: 0, cells: vec![] });
    for r in list(&o["join"]) {
        let (a, b) = (
            [r[1][0].as_i64().unwrap_or(0), r[1][1].as_i64().unwrap_or(0)],
            [r[2][0].as_i64().unwrap_or(0), r[2][1].as_i64().unwrap_or(0)],
        );
        same(&res_json(join_cells(&find(&r[0]), a, b), |l| lay_json(&l)), &r[3], &format!("join {} {a:?} {b:?}", r[0]));
    }
    for r in list(&o["split"]) {
        let at = [r[1][0].as_i64().unwrap_or(0), r[1][1].as_i64().unwrap_or(0)];
        match split_cell(&find(&r[0]), at) {
            Some(l) => same(&lay_json(&l), &r[2], &format!("split {} {at:?}", r[0])),
            None => assert!(r[2].get("error").is_some(), "split {} {at:?} should fail in JS too: {}", r[0], r[2]),
        }
    }
    for r in list(&o["resize"]) {
        same(
            &res_json(resize_layout(&find(&r[0]), num_in(&r[1]), num_in(&r[2])), |l| lay_json(&l)),
            &r[3],
            &format!("resize {} {} {}", r[0], r[1], r[2]),
        );
    }
}

#[test]
fn words_and_prisms() {
    let o = oracle(ORACLE);
    for r in list(&o["words"]) {
        let text = r[0].as_str().unwrap_or("");
        same(&res_json(label_words(text), |w| json!(w)), &r[1], &format!("labelWords {}", r[0]));
        if r[2] != json!(0) {
            same(&res_json(pocket_words(text), |w| json!(w)), &r[2], &format!("pocketWords {}", r[0]));
        }
    }
    for r in list(&o["prism"]) {
        let poly: Vec<[f64; 2]> = list(&r[0]).iter().map(|p| [p[0].as_f64().unwrap_or(0.0), p[1].as_f64().unwrap_or(0.0)]).collect();
        let got: Vec<Value> = prism_xz(&poly, r[1].as_f64().unwrap_or(0.0), r[2].as_f64().unwrap_or(0.0))
            .iter()
            .map(|t| json!(t.iter().map(|p| p.to_vec()).collect::<Vec<_>>()))
            .collect();
        same(&Value::Array(got), &r[3], "prismXZ");
    }
}

struct Fake;
impl LabelFont for Fake {
    fn strokes(&self, s: &str, h: f64) -> (Vec<Vec<[f64; 2]>>, f64) {
        let n = s.encode_utf16().count() as f64;
        let lines = if n > 0.0 { vec![vec![[0.0, -0.3 * h], [0.6 * n * h, 0.3 * h]], vec![[0.0, h], [0.6 * n * h, h]]] } else { vec![] };
        (lines, s.chars().filter(|c| *c == 'x').count() as f64)
    }
    fn solid(&self, s: &str, h: f64, _w: f64) -> Vec<[[f64; 3]; 3]> {
        let x1 = 0.6 * s.encode_utf16().count() as f64 * h;
        let (y0, y1) = (-0.3 * h, h);
        let v =
            [[0.0, y0, 0.0], [x1, y0, 0.0], [x1, y1, 0.0], [0.0, y1, 0.0], [0.0, y0, 1.0], [x1, y0, 1.0], [x1, y1, 1.0], [0.0, y1, 1.0]];
        [[0, 2, 1], [0, 3, 2], [4, 5, 6], [4, 6, 7], [0, 1, 5], [0, 5, 4], [1, 2, 6], [1, 6, 5], [2, 3, 7], [2, 7, 6], [3, 0, 4], [3, 4, 7]]
            .iter()
            .map(|t| [v[t[0]], v[t[1]], v[t[2]]])
            .collect()
    }
}
struct Fake3;
impl BoolOps for Fake3 {
    fn join(&mut self, parts: &[Vec<[[f64; 3]; 3]>]) -> cc_m3d::Res<Vec<[[f64; 3]; 3]>> {
        Ok(parts.concat())
    }
    fn cut(&mut self, keep: &[[[f64; 3]; 3]], c: &[[[f64; 3]; 3]]) -> cc_m3d::Res<Vec<[[f64; 3]; 3]>> {
        let mut out = keep.to_vec();
        out.extend(c.iter().map(|[a, b, d]| [*a, *d, *b]));
        Ok(out)
    }
}

fn slot_of(name: &str) -> Slot {
    match name {
        "front" => Slot { side: "front", w: 36.0, d: 12.0, t: 1.2, gap: 0.2, over: 1.0, hidden: 0.8 },
        "back" => Slot { side: "back", w: 20.0, d: 8.0, t: 1.2, gap: 0.2, over: 1.0, hidden: 0.8 },
        _ => Slot { side: "front", w: 6.0, d: 12.0, t: 1.2, gap: 0.2, over: 1.0, hidden: 0.8 },
    }
}

#[test]
fn label_plates() {
    let o = oracle(ORACLE);
    // the same twelve cases as glayout.mjs, in order
    let cases: Vec<(Option<Slot>, Option<Slot>, Vec<&str>, &str, Option<f64>, Option<f64>)> = {
        let pocket = Slot { side: "pocket", w: 40.0, d: 14.0, t: 1.2, gap: 0.2, over: 1.0, hidden: 0.0 };
        vec![
            (Some(slot_of("front")), None, vec!["AB"], "", None, None),
            (Some(slot_of("front")), None, vec!["ABCDEFGHIJ", "xx"], "", None, None),
            (Some(slot_of("back")), None, vec!["Hi", "there", "third"], "cut", None, None),
            (Some(slot_of("narrow")), None, vec!["Wide label"], "", None, None),
            (Some(slot_of("front")), None, vec![], "", None, None),
            (Some(slot_of("front")), None, vec![], "", None, None),
            (None, Some(pocket), vec!["Pocket"], "", Some(40.0), Some(0.3)),
            (None, Some(pocket), vec!["P"], "", Some(0.0), Some(0.01)),
            (None, Some(pocket), vec!["P"], "weird", None, None),
            (None, None, vec!["A"], "", None, None),
            (Some(slot_of("front")), None, vec!["", ""], "", None, None),
            (Some(slot_of("front")), None, vec!["", "B"], "", None, None),
        ]
    };
    let rows = list(&o["label"]);
    assert_eq!(rows.len(), cases.len());
    for (c, r) in cases.iter().zip(rows) {
        let opts =
            LabelOpts { slot: c.0, pocket: c.1, lines: c.2.iter().map(|s| s.to_string()).collect(), style: c.3, height: c.4, weight: c.5 };
        let got = match label_solid(&opts, &Fake, &mut Fake3) {
            Ok((tris, st)) => {
                let t: Vec<Value> = tris.iter().map(|t| json!(t.iter().map(|p| p.to_vec()).collect::<Vec<_>>())).collect();
                json!({"tris": t, "stats": {"width": st.ext.width, "depth": st.ext.depth, "height": st.ext.height, "triangles": st.triangles, "volume": st.volume, "style": st.style, "letter": st.letter, "asked": st.asked, "shrunk": st.shrunk, "missing": st.missing, "room": st.room.to_vec(), "weight": st.weight}})
            }
            Err(e) => json!({"error": code(&e)}),
        };
        let mut want = r[1].clone();
        if let Some(s) = want.get_mut("stats").and_then(Value::as_object_mut) {
            for k in ["size", "lo", "hi", "pieces"] {
                s.remove(k);
            }
        }
        if want.get("error").is_some() {
            want = json!({"error": want["error"]});
        }
        same(&got, &want, &format!("label {}", r[0]));
    }
}
