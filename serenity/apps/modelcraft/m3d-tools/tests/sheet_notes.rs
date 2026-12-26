//! JS-oracle tests for `cc_m3d_tools::sheet_notes` (sheet-notes.js at modelcraft-v0.16.0, Node): `sectionCode` on 17
//! names, `chainDir`, `endMark`, `bubble`, `bubbleR`, and for five parallel views (axes from the JS camera) the chain
//! geometry and offset, the SVG of chains in the three end styles, callouts and notes (markup characters and control
//! characters in ids and text), the section marks the view sees edge on (three margins) and their SVG, plus `callouts`
//! and `calloutOf`. Oracle: `node sn.mjs > data/sheet_notes_oracle.json`; the view maps are built in the script as
//! `viewMap` builds them (the camera, `resolveSource` and `extent` of sheet-views.js are not in this crate).

mod m4common;
use cc_m3d::model::Section;
use cc_m3d_tools::sheet_notes::*;
use m4common::{oracle, same};
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/sheet_notes_oracle.json");

fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
fn n(v: &Value) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}
fn p3(v: &Value) -> [f64; 3] {
    [n(&v[0]), n(&v[1]), n(&v[2])]
}
fn p2(v: &Value) -> [f64; 2] {
    [n(&v[0]), n(&v[1])]
}
fn style(v: &Value) -> Style {
    Style { text: n(&v["text"]), end: v["end"].as_str().unwrap_or("").to_string(), size: n(&v["size"]) }
}
fn map(r: &Value) -> ViewMap {
    let v = &r["v"];
    ViewMap {
        k: 1000.0 / n(&v["scale"]),
        x: n(&v["x"]),
        y: n(&v["y"]),
        w: n(&v["w"]),
        h: n(&v["h"]),
        ext: p2(&v["ext"]),
        ax: [p3(&r["ax"]["x"]), p3(&r["ax"]["y"]), p3(&r["ax"]["z"])],
        target: p3(&v["target"]),
    }
}
fn pts(v: &Value) -> Vec<[f64; 3]> {
    list(v).iter().map(p3).collect()
}
fn fmt(m: f64) -> String {
    format!("L{}", cc_m3d::js::num_str(cc_m3d::js::round(m * 1000.0)))
}

#[test]
fn small() {
    let o = oracle(ORACLE);
    for r in list(&o["code"]) {
        assert_eq!(json!(section_code(r[0].as_str().unwrap_or_default())), r[1], "sectionCode {}", r[0]);
    }
    for r in list(&o["dir"]) {
        let p: Vec<[f64; 2]> = list(&r[1]).iter().map(p2).collect();
        same(&json!(chain_dir(r[0].as_str().unwrap_or(""), &p)), &r[2], &format!("chainDir {}", r[0]));
    }
    for r in list(&o["end"]) {
        assert_eq!(json!(end_mark(p2(&r[1]), p2(&r[2]), &style(&r[0]))), r[3], "endMark {} {}", r[0], r[1]);
    }
    for r in list(&o["bubble"]) {
        assert_eq!(
            json!(bubble(p2(&r[0]), n(&r[1]), r[2].as_str().unwrap_or(""), r[3].as_str().unwrap_or(""), n(&r[4]))),
            r[5],
            "bubble {}",
            r[2]
        );
    }
    for r in list(&o["bubbleR"]) {
        same(&json!(bubble_r(&style(&r[0]))), &r[1], "bubbleR");
    }
    let sheets: Vec<SheetNotes> = vec![
        SheetNotes {
            id: "s1".into(),
            notes: vec![
                ("chain".into(), "a".into(), "".into()),
                ("callout".into(), "c1".into(), "v2".into()),
                ("note".into(), "n".into(), "".into()),
                ("callout".into(), "c2".into(), "v3".into()),
            ],
        },
        SheetNotes { id: "s2".into(), notes: vec![] },
        SheetNotes { id: "s3".into(), notes: vec![("callout".into(), "c3".into(), "v2".into())] },
    ];
    let got: Vec<Value> = callouts(&sheets).iter().map(|c| json!({"n": c.n, "sheet": c.sheet, "note": c.note})).collect();
    same(&Value::Array(got), &o["callouts"], "callouts");
    for r in list(&o["calloutOf"]) {
        let g = callout_of(&sheets, r[0].as_str().unwrap_or(""), r[1].as_str().unwrap_or(""));
        same(&json!(g.map(|c| json!({"n": c.n, "note": c.note}))), &r[2], &format!("calloutOf {} {}", r[0], r[1]));
    }
}

#[test]
fn maps() {
    let o = oracle(ORACLE);
    let sections: Vec<(f64, Section)> = list(&o["sections"])
        .iter()
        .map(|s| (n(&s[0]), Section { p: p3(&s[1]["p"]), n: p3(&s[1]["n"]), name: s[1]["name"].as_str().unwrap_or("").to_string() }))
        .collect();
    for r in list(&o["maps"]) {
        let m = map(&r);
        for c in list(&r["chains"]) {
            let (p, axis, off) = (pts(&c[0]), c[1].as_str().unwrap_or(""), n(&c[2]));
            if c[3].is_null() {
                let g = chain_geometry(&m, &p, axis, off);
                same(
                    &json!({"pts": g.pts, "on": g.on, "u": g.u, "n": g.n, "lengths": g.lengths}),
                    &c[4],
                    &format!("chainGeometry {} {axis} {off}", c[0]),
                );
                same(&json!([chain_offset(&m, &p, axis, 8.0), chain_offset(&m, &p, axis, 3.5)]), &json!([c[5], c[6]]), "chainOffset");
            } else {
                // the id the script gave: 'n<i>"<&>' is rebuilt from the svg's own data-note attribute
                let svg = c[4].as_str().unwrap_or("");
                let raw = svg
                    .split("data-note=\"")
                    .nth(1)
                    .and_then(|s| s.split("\" data-kind").next())
                    .unwrap_or("")
                    .replace("&quot;", "\"")
                    .replace("&lt;", "<")
                    .replace("&gt;", ">")
                    .replace("&amp;", "&");
                assert_eq!(json!(chain_svg(&m, &raw, &p, axis, off, &style(&c[3]), &fmt)), c[4], "chainSvg {} {axis} {off}", c[0]);
            }
        }
        for c in list(&r["callout"]) {
            assert_eq!(
                json!(callout_svg(&m, "c\"1", p3(&c[0]), n(&c[1]), &style(&c[2]), &num_text(&c[3]), c[4].as_str().unwrap_or(""))),
                c[5],
                "calloutSvg {}",
                c[0]
            );
        }
        for c in list(&r["note"]) {
            assert_eq!(
                json!(note_svg(&m, "n<1", p3(&c[0]), n(&c[1]), n(&c[2]), c[3].as_str().unwrap_or(""), &style(&c[4]))),
                c[5],
                "noteSvg {}",
                c[0]
            );
        }
        for c in list(&r["marks"]) {
            let marks = section_marks::<()>(&sections, &m, n(&c[0]), &|_| None);
            let got: Vec<Value> =
                marks.iter().map(|k| json!({"id": k.id, "code": k.code, "a": k.a, "b": k.b, "look": k.look, "place": null})).collect();
            same(&Value::Array(got), &c[1], &format!("sectionMarks over {}", c[0]));
            let svgs: Vec<Value> =
                marks.iter().map(|k| json!(mark_svg(k, &Style { text: 2.5, end: "tick".into(), size: 2.0 }, "7"))).collect();
            assert_eq!(Value::Array(svgs), c[2], "markSvg over {}", c[0]);
        }
    }
}

fn num_text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}
