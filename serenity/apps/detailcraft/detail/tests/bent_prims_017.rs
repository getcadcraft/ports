//! `bentPrims` of drawings.js (0.17.0) against the JS run under Node: four bent plates (one bend along x, two bends along y with a turn, a sloped one, a standing one with a
//! radius) in eight views; the outline of the true side when the view looks along the bend lines, else each leg and bend, with the mark along the longest leg.
//! Oracle: `DC_APP=<0.17.0 app folder> DC_TMP=<scratch folder> node --import ./reg.mjs tests/oracle_js/o_bent_prims.mjs tests/data/bent_prims_017_oracle.json tests/data/marks_017_oracle.json`
//! (run from tests/oracle_js).

use cc_detail::bent_prims::{BentView, bent_prims};
use cc_detail::build::build_017;
use cc_detail::model::read_model_json;
use serde_json::Value;

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9 * (1.0 + a.abs().max(b.abs()))
}
fn v3(v: &Value) -> [f64; 3] {
    let f = |i: usize| v.get(i).and_then(Value::as_f64).unwrap_or(f64::NAN);
    [f(0), f(1), f(2)]
}
fn pt(v: &Value) -> [f64; 2] {
    [v.get(0).and_then(Value::as_f64).unwrap_or(f64::NAN), v.get(1).and_then(Value::as_f64).unwrap_or(f64::NAN)]
}
fn same(a: [f64; 2], b: [f64; 2], at: &str) {
    assert!(close(a[0], b[0]) && close(a[1], b[1]), "{at}: {a:?} vs {b:?}");
}

#[test]
fn bent_plates_in_views() {
    let o: Value = serde_json::from_str(include_str!("data/bent_prims_017_oracle.json")).unwrap_or(Value::Null);
    let (state, _) = read_model_json(o["text"].as_str().unwrap_or("")).unwrap_or_else(|_| panic!("read"));
    let built = build_017(&state).unwrap_or_else(|e| panic!("{e}"));
    let (mut cases, mut single) = (0, 0);
    for c in o["cases"].as_array().cloned().unwrap_or_default() {
        let id = c["part"].as_str().unwrap_or("");
        let at = format!("{id} {}", c["view"].as_str().unwrap_or(""));
        let part = built.parts.iter().find(|p| p.id == id).unwrap_or_else(|| panic!("{at}: part"));
        let view = BentView { r: v3(&c["R"]), u: v3(&c["U"]), n: v3(&c["N"]) };
        let got = bent_prims(part, &view, &format!("B{id}"));
        let want = c["prims"].as_array().cloned().unwrap_or_default();
        assert_eq!(got.len(), want.len(), "{at}: prims");
        single += usize::from(want.len() == 1);
        for (k, (g, w)) in got.iter().zip(&want).enumerate() {
            let at = format!("{at} #{k}");
            let pts = w["pts"].as_array().cloned().unwrap_or_default();
            assert_eq!(g.pts.len(), pts.len(), "{at}: points");
            for (a, b) in g.pts.iter().zip(&pts) {
                same(*a, pt(b), &at);
            }
            same(g.depth, pt(&w["depth"]), &at);
            assert_eq!(g.tag, w["tag"].as_str().unwrap_or(""), "{at}: tag");
            match (&g.along, w["along"].as_array()) {
                (None, None) => {}
                (Some(a), Some(b)) => {
                    same(a[0], pt(&b[0]), &at);
                    same(a[1], pt(&b[1]), &at);
                }
                _ => panic!("{at}: along"),
            }
        }
        cases += 1;
    }
    assert_eq!((cases, single), (32, 6));
}
