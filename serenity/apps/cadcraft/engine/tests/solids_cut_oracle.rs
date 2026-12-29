//! bool3d.rs `boolean_solids_full` and the figure it keeps with a solid it cut a circle into (`def.exactCut`: the true volume,
//! the shape's signature and the operand tree; boolean3d.js, curves/round.js `fromCut`; CadCraft 0.17.0) against the JavaScript.
//! `tests/data/solids_cut_oracle.json` was made by `node solids_cut_oracle.mjs <0.17.0 app dir> <manifold-3d dir>
//! > data/solids_cut_oracle.json`: chains of booleans on tagged cylinders and boxes, each result read by the next (a solid the
//! first one cut into a circle has its circles drawn finer again from the tree kept with it). After every step the model is also
//! written and read back (the file carries `exactCut`), and the solid's volume is read through `solids_volume`.

use cc_engine::cmd::solid3d::bool3d::boolean_solids_full;
use cc_engine::cmd::solid3d::solids_volume;
use cc_engine::curves_round::{cut_of, exact_solid};
use cc_m3d::Model;
use cc_m3d::model::SnapRef;
use serde_json::Value;
use std::rc::Rc;

fn close(x: f64, y: f64, what: &str) {
    assert!(x == y || (x - y).abs() <= 1e-9 * (1.0 + x.abs().max(y.abs())), "{what}: {x} vs {y}");
}
fn ids(v: &Value) -> Vec<f64> {
    v.as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect()
}
/// The same JSON, numbers to 1e-12.
fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => (x.as_f64().unwrap() - y.as_f64().unwrap()).abs() <= 1e-12,
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(p, q)| same(p, q)),
        (Value::Object(x), Value::Object(y)) => x.len() == y.len() && x.iter().all(|(k, p)| y.get(k).is_some_and(|q| same(p, q))),
        _ => a == b,
    }
}
/// (triangles, circles) of a kept tree.
fn stat(n: &Value) -> (u64, u64) {
    if n.get("op").is_some() {
        let mut t = (0, 0);
        for x in n["a"].as_array().unwrap().iter().chain(n["b"].as_array().unwrap()) {
            let s = stat(x);
            t = (t.0 + s.0, t.1 + s.1);
        }
        t
    } else {
        (n["tris"].as_array().unwrap().len() as u64, n["circles"].as_array().unwrap().len() as u64)
    }
}

#[test]
fn kept_cut_figures_match() {
    let o: Value = serde_json::from_str(include_str!("data/solids_cut_oracle.json")).unwrap();
    let tv = |k: &str, _: &[(&str, String)]| k.to_string();
    let (mut kept, mut trees, mut reads, mut reordered) = (0, 0, 0, 0);
    for c in o["cases"].as_array().unwrap() {
        let name = c["name"].as_str().unwrap();
        let mut m = Model::new();
        m.restore(&SnapRef::Str(Rc::from(c["snap"].as_str().unwrap()))).unwrap();
        for (k, s) in c["steps"].as_array().unwrap().iter().enumerate() {
            let what = format!("{name} step {k}");
            let r = boolean_solids_full(&mut m, s["op"].as_str().unwrap(), &ids(&s["a"]), &ids(&s["b"]), &tv);
            let w = &s["r"];
            if let Some(e) = w.get("error") {
                assert_eq!(r.unwrap_err(), e.as_str().unwrap(), "{what}");
                continue;
            }
            let got = r.unwrap_or_else(|e| panic!("{what}: {e}"));
            let res = &w["res"];
            assert_eq!(got.iid, res["iid"].as_f64().unwrap(), "{what} iid");
            assert_eq!(got.faces, res["faces"].as_f64().unwrap(), "{what} faces");
            assert_eq!(got.closed, res["closed"].as_bool().unwrap(), "{what} closed");
            assert_eq!(got.curve, res["curve"].as_bool().unwrap(), "{what} curve");
            close(got.volume, res["volume"].as_f64().unwrap(), &format!("{what} volume"));
            // what is kept with the new definition
            let def = m.def(&m.root().unwrap().insts.get(got.iid).unwrap().def).unwrap();
            match (&w["cut"], &def.exact_cut) {
                (Value::Null, None) => {}
                (j, Some(c)) => {
                    kept += 1;
                    close(c.v, j["v"].as_f64().unwrap(), &format!("{what} kept volume"));
                    // the signature hashes the corners in their order: another order of the same corners (the union's) gives another
                    let vsum: f64 = def.verts.values().map(|p| p[0] + 2.0 * p[1] + 3.0 * p[2]).sum();
                    close(vsum, w["vsum"].as_f64().unwrap(), &format!("{what} corners"));
                    if c.sig != j["sig"].as_str().unwrap() {
                        reordered += 1;
                    }
                    assert_eq!(c.tree.is_some(), j["tree"].as_bool().unwrap(), "{what} tree kept");
                    if let (Some(t), Value::Object(f)) = (&c.tree, &w["file"]) {
                        trees += 1;
                        let (tt, tc) = stat(t);
                        let want = f["tree"].as_array().unwrap();
                        assert_eq!((tt, tc), (want[0].as_u64().unwrap(), want[1].as_u64().unwrap()), "{what} tree size");
                    }
                }
                (j, c) => panic!("{what}: kept {j} vs {c:?}"),
            }
            // `exactSolid(def)` and `solidsOf` see it
            let ex = exact_solid(&def.verts, &def.faces, &def.edges, cut_of(def).as_ref());
            match w["ex"].as_f64() {
                Some(v) => close(ex.unwrap_or_else(|| panic!("{what}: no exact")).volume, v, &format!("{what} exactSolid")),
                None => assert!(ex.is_none(), "{what}: exact where the JavaScript has none"),
            }
            for q in w["solids"].as_array().unwrap() {
                let (v, curve) = solids_volume(&m, &[q["iid"].as_f64().unwrap()]);
                assert_eq!(curve, q["curve"].as_bool().unwrap(), "{what} solidsOf curve");
                close(v, q["volume"].as_f64().unwrap(), &format!("{what} solidsOf volume"));
                reads += 1;
            }
            // the file carries it
            let kept_cut = def.exact_cut.clone();
            let snap = m.snapshot();
            let mut again = Model::new();
            again.restore(&SnapRef::Str(Rc::from(snap.as_str()))).unwrap();
            let d2 = again.def(&again.root().unwrap().insts.get(got.iid).unwrap().def).unwrap();
            match (kept_cut.as_ref(), d2.exact_cut.as_ref()) {
                (None, None) => {}
                (Some(a), Some(b)) => {
                    assert_eq!((a.v, &a.sig), (b.v, &b.sig), "{what}: written and read back");
                    assert!(
                        same(a.tree.as_ref().unwrap_or(&Value::Null), b.tree.as_ref().unwrap_or(&Value::Null)),
                        "{what}: tree written and read back"
                    );
                }
                _ => panic!("{what}: written and read back"),
            }
        }
    }
    assert!(kept >= 7 && trees >= 7 && reads >= 7, "{kept} {trees} {reads}");
    assert!(reordered <= 3, "{reordered} signatures differ");
}
