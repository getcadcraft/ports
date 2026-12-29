//! prep-draw.js of 0.17.0 (edgeMarks, coneMarks, coneLines, endBevelRows, prepBlockHeight, prepBlock, assemblyNotes) against the JS run under node. Oracle
//! data: tests/data/prep_draw_oracle.json, made with `node --import ./reg.mjs o_prepdraw.mjs conn17_raw.json prep_draw_oracle.json` (o_prepdraw.mjs imports
//! model.js, build.js and prep-draw.js of DetailCraft 0.17.0, builds plates with edge preparations and cone holes and the groove-welded end plate models of
//! tests/conn_017.rs, and records each call; the JS text is the 0.17 English except for the bevel keys the Rust catalogs lack, which come as
//! `key#[[name, value]]` and are said here by the Rust catalogs; numbers are rounded to nine decimals).

use cc_detail::i18n::{F, t};
use cc_detail::prep_draw::*;
use serde_json::Value;

fn render(s: &str) -> String {
    match s.split_once("#[[") {
        Some((k, f)) if !k.contains(' ') => {
            let fills: Vec<(String, String)> = serde_json::from_str(&format!("[[{f}")).unwrap_or_default();
            let said: Vec<(String, String)> = fills.into_iter().map(|(a, b)| (a, render(&b))).collect();
            let fs: Vec<(&str, F)> = said.iter().map(|(a, b)| (a.as_str(), F::from(b.as_str()))).collect();
            t(k, &fs)
        }
        _ => s.to_string(),
    }
}
fn n(v: &Value) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}
fn close(a: f64, b: f64, what: &str) {
    assert!((a - b).abs() < 1e-6, "{what}: {a} vs {b}");
}
fn opts_same(o: &Opts, w: &Value, what: &str) {
    let g = |k: &str| &w[k];
    match (o.w, g("w").as_f64()) {
        (Some(a), Some(b)) => close(a, b, what),
        (None, None) => {}
        x => panic!("{what}: w {x:?}"),
    }
    assert_eq!(o.dash.is_some(), g("dash").is_array(), "{what}: dash");
    assert_eq!(o.closed, g("closed").as_bool().unwrap_or(false), "{what}: closed");
    assert_eq!(o.bold, g("bold").as_bool().unwrap_or(false), "{what}: bold");
    assert_eq!(o.align, g("align").as_str(), "{what}: align");
}
type Lines = Vec<(Vec<[f64; 2]>, Opts)>;
type Circle = ([f64; 2], f64, Opts);
type Texts = Vec<(String, f64, f64, f64, Opts)>;
fn texts_same(g: &Texts, w: &Value, what: &str) {
    let w = w.as_array().cloned().unwrap_or_default();
    assert_eq!(g.len(), w.len(), "{what}: count");
    for (a, b) in g.iter().zip(&w) {
        assert_eq!(a.0, render(b[0].as_str().unwrap_or("")), "{what}: text");
        close(a.1, n(&b[1]), what);
        close(a.2, n(&b[2]), what);
        close(a.3, n(&b[3]), what);
        opts_same(&a.4, &b[4], what);
    }
}
fn strs(w: &Value) -> Vec<String> {
    w.as_array().into_iter().flatten().map(|s| render(s.as_str().unwrap_or(""))).collect()
}

#[test]
fn drawing_notes_read_as_the_js_reads_them() {
    let cases: Vec<Value> = serde_json::from_str(include_str!("data/prep_draw_oracle.json")).unwrap_or_default();
    assert!(cases.len() >= 6);
    let ex = |x: f64| 10.0 + x * 0.1;
    let ey = |y: f64| 50.0 + y * 0.1;
    let (mut lines, mut bevels, mut marks) = (0, 0, 0);
    for c in &cases {
        let p = &c["part"];
        let what = c["name"].as_str().unwrap_or("");
        let (mut et, mut ep): (Texts, Lines) = (vec![], vec![]);
        edge_marks(p, "M7", &ex, &ey, &mut |s, x, y, h, o| et.push((s.into(), x, y, h, o)), &mut |q, o| ep.push((q.to_vec(), o)));
        texts_same(&et, &c["edgeT"], what);
        let wp = c["edgeP"].as_array().cloned().unwrap_or_default();
        assert_eq!(ep.len(), wp.len(), "{what}: edge lines");
        for ((pts, o), e) in ep.iter().zip(&wp) {
            opts_same(o, &e[1], what);
            for (q, r) in pts.iter().zip(e[0].as_array().into_iter().flatten()) {
                close(q[0], n(&r[0]), what);
                close(q[1], n(&r[1]), what);
            }
        }
        let (mut cc, mut ct): (Vec<Circle>, Texts) = (vec![], vec![]);
        cone_marks(p, "M7", &ex, &ey, 0.1, &mut |q, r, o| cc.push((q, r, o)), &mut |s, x, y, h, o| ct.push((s.into(), x, y, h, o)));
        texts_same(&ct, &c["coneT"], what);
        let wc = c["coneC"].as_array().cloned().unwrap_or_default();
        assert_eq!(cc.len(), wc.len(), "{what}: circles");
        for ((q, r, o), e) in cc.iter().zip(&wc) {
            close(q[0], n(&e[0][0]), what);
            close(q[1], n(&e[0][1]), what);
            close(*r, n(&e[1]), what);
            opts_same(o, &e[2], what);
        }
        assert_eq!(cone_lines(p), strs(&c["coneLines"]), "{what}: cone lines");
        assert_eq!(end_bevel_rows(p), strs(&c["bevels"]), "{what}: bevel rows");
        close(prep_block_height(p), n(&c["height"]), what);
        for (min_y, y, key, tk, pk) in [(14.0, 200.0, "block", "blockT", "blockP"), (25.0, 40.0, "block2", "blockT2", "blockP2")] {
            let (mut bt, mut bp): (Texts, Lines) = (vec![], vec![]);
            let r = prep_block(
                p,
                "M7",
                &mut |s, x, y, h, o| bt.push((s.into(), x, y, h, o)),
                &mut |q, o| bp.push((q.to_vec(), o)),
                20.0,
                y,
                min_y,
            );
            close(r, n(&c[key]), what);
            texts_same(&bt, &c[tk], what);
            assert_eq!(bp.len(), c[pk].as_array().map_or(0, Vec::len), "{what}: block lines");
        }
        let notes = assembly_notes(&[(p.clone(), "M7".into()), (p.clone(), "M8".into())]);
        assert_eq!(notes, strs(&c["notes"]), "{what}: notes");
        lines += notes.len();
        bevels += end_bevel_rows(p).len();
        marks += et.len() + ct.len();
    }
    assert!(lines >= 10 && bevels >= 3 && marks >= 6, "{lines} {bevels} {marks}");
}
