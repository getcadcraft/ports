//! JS-oracle tests for `cc_m3d_tools::tool_hints` (tools.js at modelcraft-v0.16.0, Node, run with the page's real English
//! catalog so every tip is compared as the person reads it): `pieceOf` on 53 face ids of four definitions (a box, a ring
//! with a hole, loose squares, a cylinder; a missing and a negative id), `planeText` on ten tool states, `stoppedWords` on
//! nine paths of a model, `boxLines` on three boxes under three matrices, `previewHint` on twelve previews and
//! `liveArrayTip` on nine hosts and selections.
//! The oracle holds each result twice: with the page's English catalog (`en`) and without any (`key`, the keys as text).
//! A `m3d.tool.*` key that the Rust catalog lacks makes the Rust text the key; those keys are listed by `missing_keys`.
//! Oracle: `CAT=1 node hints.mjs` and `node hints.mjs` (run in the sandbox), merged as {en, key} in data/tool_hints_oracle.json.

mod m4common;
use cc_m3d::Model;
use cc_m3d::beginner::build_shape;
use cc_m3d::ops::{add_polygon, rect_pts};
use cc_m3d::vec::{BBox, IDENT};
use cc_m3d_tools::tool_hints::*;
use m4common::{oracle, same};
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/tool_hints_oracle.json");

fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
fn nums(v: &Value) -> Vec<f64> {
    list(v).iter().map(|x| x.as_f64().unwrap_or(f64::NAN)).collect()
}

#[test]
fn pieces() {
    let o = oracle(ORACLE)["en"].clone();
    let mut m = Model::new();
    let mut defs: Vec<(&str, String)> = Vec::new();
    m.change("x", |m| {
        defs.push(("box", build_shape(m, "box", "b")?));
        let ring = m.new_def("group", Some("ring"));
        let d = m.def_mut(&ring).ok_or(cc_m3d::Error::Type)?;
        add_polygon(d, &rect_pts([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], 4.0, 4.0), None)?;
        add_polygon(d, &rect_pts([1.0, 1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], 2.0, 2.0), None)?;
        defs.push(("ring", ring));
        let two = m.new_def("group", Some("two"));
        let d = m.def_mut(&two).ok_or(cc_m3d::Error::Type)?;
        add_polygon(d, &rect_pts([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], 1.0, 1.0), None)?;
        add_polygon(d, &rect_pts([1.0, 1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], 1.0, 1.0), None)?;
        add_polygon(d, &rect_pts([5.0, 5.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], 1.0, 1.0), None)?;
        defs.push(("two", two));
        defs.push(("cyl", build_shape(m, "cylinder", "c")?));
        Ok(())
    })
    .expect("defs");
    let rows = list(&o["piece"]);
    assert_eq!(rows.len(), 53);
    for r in rows {
        let id = &defs.iter().find(|d| d.0 == r[0].as_str().unwrap_or("")).expect("def").1;
        let def = m.def(id).expect("def");
        let got = match piece_of(def, r[1].as_f64().unwrap_or(f64::NAN)) {
            Some(v) => json!(v.iter().map(|s| json!({"t": s.t, "id": s.id})).collect::<Vec<_>>()),
            None => json!({"error": "throws"}),
        };
        same(&got, &r[2], &format!("pieceOf {} {}", r[0], r[1]));
    }
}

/// The Rust text is the JS text with the page's catalog, or the JS text without any when the Rust catalog lacks the key.
fn said(got: &str, en: &Value, key: &Value, what: &str) {
    let (e, k) = (en.as_str().unwrap_or("\u{0}null"), key.as_str().unwrap_or("\u{0}null"));
    assert!(got == e || got == k, "{what}: got {got:?}, page text {e:?}, key text {k:?}");
    if got != e {
        eprintln!("catalog lacks a key for: {k}");
    }
}

#[test]
fn texts() {
    let all = oracle(ORACLE);
    let (en, key) = (&all["en"], &all["key"]);
    for (r, k) in list(&en["plane"]).iter().zip(list(&key["plane"])) {
        let kind = r[0]["kind"].as_str();
        let (shift, truthy) = match &r[1] {
            Value::Object(m) => (m.get("shift").and_then(Value::as_bool), true),
            _ => (None, false),
        };
        match plane_text(kind, shift, truthy) {
            Some(g) => said(&g, &r[2], &k[2], &format!("planeText {} {}", r[0], r[1])),
            None => assert!(r[2].is_null(), "planeText {} {}", r[0], r[1]),
        }
    }
    for (r, k) in list(&en["preview"]).iter().zip(list(&key["preview"])) {
        let pv = r[0].as_object().map(|m| Preview {
            mode: m.get("mode").and_then(Value::as_str).map(String::from),
            tri_count: m.get("triCount").map_or(0.0, |v| if v.is_string() { f64::NAN } else { v.as_f64().unwrap_or(0.0) }),
            seg_count: m.get("segCount").and_then(Value::as_f64).unwrap_or(0.0),
        });
        said(&preview_hint("tip", pv.as_ref()), &r[1], &k[1], &format!("previewHint {}", r[0]));
    }
    for (r, k) in list(&en["live"]).iter().zip(list(&key["live"])) {
        let live = match &r[0] {
            Value::String(s) if s == "none" => None,
            Value::Bool(b) => Some(*b),
            Value::Number(n) => Some(n.as_f64().unwrap_or(0.0) != 0.0),
            _ => Some(true),
        };
        let kinds: Option<Vec<String>> = r[1].as_array().map(|a| a.iter().map(|x| x["t"].as_str().unwrap_or("").to_string()).collect());
        let refs: Option<Vec<&str>> = kinds.as_ref().map(|k| k.iter().map(String::as_str).collect());
        said(&live_array_tip(live, refs.as_deref(), "tip"), &r[2], &k[2], &format!("liveArrayTip {} {}", r[0], r[1]));
    }
}

#[test]
fn stopped_and_boxes() {
    let all = oracle(ORACLE);
    let (en, key) = (&all["en"], &all["key"]);
    let mut m = Model::new();
    let mut ids = [0.0; 3];
    m.change("p", |m| {
        let g = m.new_def("group", Some("Grp"));
        let bx = build_shape(m, "box", "in")?;
        let gd = m.def_mut(&g).ok_or(cc_m3d::Error::Type)?;
        let inner = cc_m3d::model::place(gd, &bx, &IDENT);
        let root = m.def_mut("root").ok_or(cc_m3d::Error::Type)?;
        let gi = cc_m3d::model::place(root, &g, &IDENT);
        let c = m.new_def("component", Some(""));
        let root = m.def_mut("root").ok_or(cc_m3d::Error::Type)?;
        let ci = cc_m3d::model::place(root, &c, &IDENT);
        if let Some(i) = root.insts.get_mut(gi) {
            i.name = Some("Named".into());
        }
        ids = [inner, gi, ci];
        Ok(())
    })
    .expect("model");
    same(&json!([ids[0], ids[1], ids[2]]), &json!([en["ids"]["inner"], en["ids"]["g"], en["ids"]["c"]]), "ids");
    for (r, k) in list(&en["stopped"]).iter().zip(list(&key["stopped"])) {
        let plain = r[1].as_str().unwrap_or("");
        let by: Option<Option<Vec<f64>>> = if r[0].is_null() { None } else { Some(r[0].get("path").map(nums)) };
        let by_ref = by.as_ref().map(|b| b.as_deref());
        let got = stopped_words(&m, by_ref, plain);
        said(&got, &r[2], &k[2], &format!("stoppedWords {}", r[0]));
        // the name itself: the page's text is " \u{2014} stopped where it touches <name>"
        if let (Some(path), Some(text)) = (by_ref, r[2].as_str()) {
            let want = text.strip_prefix(" \u{2014} stopped where it touches ").unwrap_or("?");
            let name = stopped_name(&m, path);
            assert!(name == want || name.starts_with("m3d.tool.touch_"), "stoppedWords name {}: {name:?} vs {want:?}", r[0]);
        }
    }
    for r in list(&en["box"]) {
        let bb = (!r[0].is_null()).then(|| BBox {
            min: [nums(&r[0]["min"])[0], nums(&r[0]["min"])[1], nums(&r[0]["min"])[2]],
            max: [nums(&r[0]["max"])[0], nums(&r[0]["max"])[1], nums(&r[0]["max"])[2]],
        });
        let mm: [f64; 16] = nums(&r[1]).try_into().expect("16");
        let got: Vec<Value> = box_lines(bb.as_ref(), &mm)
            .iter()
            .map(|l| json!({"a": l.a.to_vec(), "b": l.b.to_vec(), "kind": "axis", "dash": true}))
            .collect();
        same(&Value::Array(got), &r[2], "boxLines");
    }
}
