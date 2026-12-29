//! mline_edit.rs (`planMledit`, `runOf`, `marksOf` of mline-edit.js; CadCraft 0.17.0) against the JavaScript.
//! `tests/data/mline_edit_oracle.json` was made by `node mline_edit_oracle.mjs <0.17.0 app dir> > data/mline_edit_oracle.json`:
//! runs of 1 to 3 parallel lines (marked and by shape), tees, corners, skewed crossings, polylines, closed polylines, arcs,
//! other layers, the same object twice and a bad kind, for each of the seven kinds and three picks. The mark ids the JavaScript
//! drew (Math.random replaced by a counter) are handed out in the same order.

use cc_cad::entity::Entity;
use cc_cad_geom::mline_edit::*;
use serde_json::Value;

fn same(a: &Value, b: &Value, path: &str) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap(), y.as_f64().unwrap());
            assert!(x == y || (x - y).abs() <= 1e-9 * (1.0 + x.abs().max(y.abs())), "{path}: {x} vs {y}");
        }
        (Value::Array(x), Value::Array(y)) => {
            assert_eq!(x.len(), y.len(), "{path}: length");
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                same(p, q, &format!("{path}[{i}]"));
            }
        }
        (Value::Object(x), Value::Object(y)) => {
            let mut kx: Vec<&String> = x.keys().filter(|k| !x[*k].is_null()).collect();
            let mut ky: Vec<&String> = y.keys().filter(|k| !y[*k].is_null()).collect();
            kx.sort();
            ky.sort();
            assert_eq!(kx, ky, "{path}: keys");
            for k in kx {
                same(&x[k], &y[k], &format!("{path}.{k}"));
            }
        }
        _ => assert_eq!(a, b, "{path}"),
    }
}

#[test]
fn plan_matches() {
    let o: Value = serde_json::from_str(include_str!("data/mline_edit_oracle.json")).unwrap();
    let mut errors = 0;
    for c in o["cases"].as_array().unwrap() {
        let name = c["name"].as_str().unwrap();
        let pool: Vec<Entity> = c["pool"].as_array().unwrap().iter().map(Entity::from_value).collect();
        let pick = |p: &Value| Pick { id: p["id"].as_u64().unwrap(), x: p["x"].as_f64().unwrap(), y: p["y"].as_f64().unwrap() };
        let mut ids: Vec<String> = c["drawn"].as_array().unwrap().iter().map(|x| x.as_str().unwrap().to_string()).collect();
        ids.reverse();
        let mut handed = 0usize;
        let mut next_id = || {
            handed += 1;
            ids.pop().unwrap_or_else(|| "?".to_string())
        };
        let r = plan_mledit(c["kind"].as_str().unwrap(), pick(&c["first"]), pick(&c["second"]), &pool, &mut next_id);
        let w = &c["r"];
        if let Some(e) = w.get("error") {
            errors += 1;
            assert_eq!(r.err(), e.as_str(), "{name}");
            continue;
        }
        let r = r.unwrap_or_else(|e| panic!("{name}: error {e}"));
        assert_eq!(handed, c["drawn"].as_array().unwrap().len(), "{name}: ids drawn");
        let wu = w["update"].as_array().unwrap();
        assert_eq!(r.update.len(), wu.len(), "{name}: update count");
        for (i, ((id, e), wv)) in r.update.iter().zip(wu).enumerate() {
            assert_eq!(*id as f64, wv[0].as_f64().unwrap(), "{name}: update[{i}] id");
            same(&e.to_value(), &wv[1], &format!("{name}.update[{i}]"));
        }
        let wr: Vec<u64> = w["remove"].as_array().unwrap().iter().map(|x| x.as_u64().unwrap()).collect();
        assert_eq!(r.remove, wr, "{name}: remove");
        let wa = w["add"].as_array().unwrap();
        assert_eq!(r.add.len(), wa.len(), "{name}: add count");
        for (i, (e, wv)) in r.add.iter().zip(wa).enumerate() {
            same(&e.to_value(), wv, &format!("{name}.add[{i}]"));
        }
    }
    assert!(errors >= 5);
    for c in o["runs"].as_array().unwrap() {
        let pool: Vec<Entity> = c["pool"].as_array().unwrap().iter().map(Entity::from_value).collect();
        let id = c["id"].as_u64().unwrap();
        let e = pool.iter().find(|e| e.id == Some(id)).unwrap();
        let want: Vec<u64> = c["r"].as_array().unwrap().iter().map(|x| x.as_u64().unwrap()).collect();
        assert_eq!(run_of(e, &pool), want, "runOf {id}");
    }
}
