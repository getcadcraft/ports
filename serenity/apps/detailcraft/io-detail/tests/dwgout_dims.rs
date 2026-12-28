//! dwgout.js `dimRec`, `lineElements` and `styleVars` against the JS run under node. Oracle data: tests/data/dwgout_dims_oracle.json,
//! made with `node --import ./reg.mjs o_dwg.mjs dwgout_dims_oracle.json` (o_dwg.mjs imports app/dwgout.js of DetailCraft 0.17.0:
//! `dimRec` directly, the linetype elements through `sheetModel`, and `styleVars` (module-private) by evaluating its own line of source).

use cc_io_detail::dwgout::{dim_rec, line_elements, style_vars};
use serde_json::Value;

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/dwgout_dims_oracle.json")).unwrap_or(Value::Null)
}
fn arr(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
fn num(v: &Value) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}
fn close(a: f64, b: f64) -> bool {
    a == b || (a - b).abs() <= 1e-9 * (1.0 + b.abs())
}

#[test]
fn dim_rec_matches() {
    let rows = arr(&oracle()["dimRec"]);
    assert_eq!(rows.len(), 5);
    for r in rows {
        let i = arr(&r["in"]);
        let got = dim_rec(i[0].as_str().unwrap_or(""), num(&i[1]), num(&i[2]), num(&i[3]));
        assert_eq!(got["dir"], r["out"]["dir"]);
        assert!(close(num(&got["from"]), num(&r["out"]["from"])));
        assert!(close(num(&got["lfac"]), num(&r["out"]["lfac"])), "{i:?}");
    }
}
#[test]
fn line_elements_and_style_vars() {
    let o = oracle();
    let lts = arr(&o["linetypes"]);
    assert_eq!(lts.len(), 2);
    for (dash, lt) in [(vec![2.5, 0.75, 1.0], &lts[0]), (vec![4.0, 1.0], &lts[1])] {
        let got = line_elements(&dash);
        let want = arr(&lt["elements"]);
        assert_eq!(got.len(), want.len());
        for (g, w) in got.iter().zip(want.iter()) {
            assert!(close(num(&g["length"]), num(&w["length"])));
        }
    }
    for r in arr(&o["styleVars"]) {
        let i = arr(&r["in"]);
        let got = style_vars(num(&i[0]), num(&i[1]));
        let keys: Vec<&String> = got.as_object().map(|m| m.keys().collect()).unwrap_or_default();
        let wk: Vec<&String> = r["out"].as_object().map(|m| m.keys().collect()).unwrap_or_default();
        assert_eq!(keys.len(), wk.len());
        for (k, w) in r["out"].as_object().cloned().unwrap_or_default() {
            match &w {
                Value::String(s) => assert_eq!(got[&k].as_str(), Some(s.as_str())),
                w => assert!(close(num(&got[&k]), num(w)), "{k}"),
            }
        }
    }
}
