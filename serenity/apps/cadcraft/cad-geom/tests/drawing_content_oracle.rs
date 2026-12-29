//! drawing_content.rs (drawing-content.js; CadCraft 0.17.0) against the JavaScript. `tests/data/drawing_content_oracle.json`
//! was made by `node drawing_content_oracle.mjs > drawing_content_oracle.json` (fillsOf over drawings with gradients, patterns,
//! built-in and real-size ones and hostile entries; fillScale over units; takeFills over maps; the name rules).

use cc_cad::i18n::Catalog;
use cc_cad_geom::drawing_content::*;
use cc_cad_geom::hatch_gradient::{clean_gradient, to_json};
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/drawing_content_oracle.json");

fn same(a: &Value, b: &Value, path: &str) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap(), y.as_f64().unwrap());
            assert!(x == y || (x - y).abs() <= 1e-9 * (1.0 + x.abs().max(y.abs())), "{path}: {x} vs {y}");
        }
        (Value::Array(x), Value::Array(y)) => {
            assert_eq!(x.len(), y.len(), "{path}: length\n got  {a}\n want {b}");
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                same(p, q, &format!("{path}[{i}]"));
            }
        }
        (Value::Object(x), Value::Object(y)) => {
            let mut kx: Vec<&String> = x.keys().collect();
            let mut ky: Vec<&String> = y.keys().collect();
            kx.sort();
            ky.sort();
            assert_eq!(kx, ky, "{path}: keys\n got  {a}\n want {b}");
            for (k, p) in x {
                same(p, &y[k], &format!("{path}.{k}"));
            }
        }
        _ => assert_eq!(a, b, "{path}"),
    }
}
fn lines_json(l: &[PatLine]) -> Value {
    Value::Array(l.iter().map(|f| json!({"angle": f.angle, "x": f.x, "y": f.y, "dx": f.dx, "dy": f.dy, "dashes": f.dashes})).collect())
}
fn grad_json(g: &cc_cad_geom::hatch_gradient::Gradient) -> Value {
    serde_json::from_str(&to_json(g)).unwrap()
}
fn fills_json(f: &Fills) -> Value {
    let h: Vec<Value> = f
        .hatches
        .iter()
        .map(|r| {
            let mut m = json!({"name": r.name, "description": r.description, "uses": r.uses, "usable": r.usable});
            if r.usable {
                m["lines"] = lines_json(&r.lines);
                if let Some(real) = &r.real {
                    m["real"] = Value::Object(real.clone());
                }
            } else {
                m["why"] = json!(r.why);
            }
            if r.differs {
                m["differs"] = json!(true);
            }
            m
        })
        .collect();
    let g: Vec<Value> =
        f.gradients.iter().map(|r| json!({"key": r.key, "name": r.name, "gradient": grad_json(&r.gradient), "uses": r.uses})).collect();
    json!({"hatches": h, "gradients": g})
}
fn fv_json(v: &FillValue) -> Value {
    let mut m = json!({"description": v.description, "lines": lines_json(&v.lines)});
    if let Some(r) = &v.real {
        m["real"] = r.as_ref().map(|o| Value::Object(o.clone())).unwrap_or(Value::Null);
    }
    m
}
fn fv_from(v: &Value) -> FillValue {
    let lines = v["lines"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| PatLine { angle: f["angle"].as_f64().unwrap_or(0.0), x: 0.0, y: 0.0, dx: 0.0, dy: 0.0, dashes: vec![] })
        .collect();
    FillValue { description: v["description"].as_str().unwrap_or("").to_string(), lines, real: None }
}
fn map_json<V>(m: &NamedMap<V>, f: impl Fn(&V) -> Value) -> Value {
    Value::Array(m.items.iter().map(|(k, v)| json!([k, f(v)])).collect())
}
fn items(v: &[Item]) -> Value {
    Value::Array(v.iter().map(|i| json!({"kind": i.kind, "name": i.name})).collect())
}

#[test]
fn names_bytes_and_keys_match_the_javascript() {
    let o: Value = serde_json::from_str(ORACLE).unwrap();
    for p in o["preds"]["names"].as_array().unwrap() {
        let n = p["n"].as_str().unwrap();
        assert_eq!(is_system_block(n), p["block"].as_bool().unwrap(), "block {n:?}");
        assert_eq!(is_system_layer(n), p["layer"].as_bool().unwrap(), "layer {n:?}");
        assert_eq!(is_built_linetype(n), p["lt"].as_bool().unwrap(), "lt {n:?}");
        assert_eq!(good_name(n), p["good"].as_bool().unwrap(), "good {n:?}");
    }
    for p in o["preds"]["bytes"].as_array().unwrap() {
        let b = |k: &str| p[k].as_array().unwrap().iter().map(|x| x.as_u64().unwrap() as u8).collect::<Vec<u8>>();
        // the JavaScript's `a === b` identity case is the caller's: two distinct records of empty bytes are not the same
        assert_eq!(same_bytes(&b("a"), &b("b")), p["r"].as_bool().unwrap(), "{p}");
    }
    for p in o["preds"]["find"].as_array().unwrap() {
        let ks: Vec<String> = p["ks"].as_array().unwrap().iter().map(|k| k.as_str().unwrap().to_string()).collect();
        let r = find_key(ks.iter(), p["n"].as_str().unwrap());
        assert_eq!(r.map(String::as_str), p["r"].as_str(), "{p}");
    }
}

#[test]
fn fills_match_the_javascript() {
    let o: Value = serde_json::from_str(ORACLE).unwrap();
    let cat = Catalog::new(&json!({}));
    for (k, v) in o["fills"].as_object().unwrap() {
        let got = fills_json(&fills_of(&v["src"], &cat));
        same(&got, &v["fills"], k);
    }
    let names: Vec<Value> = o["gname"].as_array().unwrap().clone();
    let gs = [
        json!({"n": "LINEAR", "a": 0.5, "c": 1, "o": 0, "t": 0, "c1": "#ff0000", "c2": "#0000ff"}),
        json!({"n": "SPHERICAL", "a": 0, "c": 0, "o": 1, "t": 0.4, "c1": "#00ff00", "c2": "#000000"}),
        json!({"n": "LINEAR", "a": 0, "c": 0, "o": 0, "t": 0, "c1": "#112233", "c2": "#445566", "s": [[0, "#112233"], [0.5, "#778899"], [1, "#445566"]]}),
    ];
    for (g, want) in gs.iter().zip(&names) {
        let g = clean_gradient(g).unwrap();
        assert_eq!(&json!(gradient_name(&cat, &g)), want);
    }
}

#[test]
fn scale_matches_the_javascript() {
    let o: Value = serde_json::from_str(ORACLE).unwrap();
    for c in o["scale"].as_array().unwrap() {
        let src = json!({ "meta": c["meta"] });
        let got = fill_scale(&src, c["mm"].as_f64().unwrap());
        same(&json!(got), &c["k"], &format!("{c}"));
    }
}

#[test]
fn taking_fills_matches_the_javascript() {
    let o: Value = serde_json::from_str(ORACLE).unwrap();
    let cat = Catalog::new(&json!({}));
    for (n, t) in o["take"].as_array().unwrap().iter().enumerate() {
        let mut src = o["fills"][t["srcKey"].as_str().unwrap()]["src"].clone();
        if let Some(m) = t["srcMeta"].as_object()
            && let Some(meta) = m.get("meta")
        {
            src["meta"] = meta.clone();
        }
        let op = &t["opts"];
        let has = &op["has"];
        let mut mine: NamedMap<FillValue> = NamedMap::new();
        let mut lib: NamedMap<FillValue> = NamedMap::new();
        let mut grads: NamedMap<cc_cad_geom::hatch_gradient::Gradient> = NamedMap::new();
        for (k, v) in t["before"]["mine"].as_array().map(|a| a.as_slice()).unwrap_or(&[]).iter().map(|p| (p[0].as_str().unwrap(), &p[1])) {
            mine.set(k, fv_from(v));
        }
        for (k, v) in t["before"]["lib"].as_array().map(|a| a.as_slice()).unwrap_or(&[]).iter().map(|p| (p[0].as_str().unwrap(), &p[1])) {
            lib.set(k, fv_from(v));
        }
        for p in t["before"]["grads"].as_array().map(|a| a.as_slice()).unwrap_or(&[]) {
            grads.set(p[0].as_str().unwrap(), clean_gradient(&p[1]).unwrap());
        }
        let hatches: Vec<String> =
            t["picks"]["hatches"].as_array().map(|a| a.iter().map(|x| x.as_str().unwrap().to_string()).collect()).unwrap_or_default();
        let gradients: Vec<String> =
            t["picks"]["gradients"].as_array().map(|a| a.iter().map(|x| x.as_str().unwrap().to_string()).collect()).unwrap_or_default();
        let res = take_fills(
            &hatches,
            &gradients,
            &src,
            &cat,
            TakeOpts {
                mm_per_unit: op["mmPerUnit"].as_f64().unwrap(),
                replace: op["replace"].as_bool().unwrap(),
                mine: if has["mine"].as_bool().unwrap() { Some(&mut mine) } else { None },
                file_lib: if has["lib"].as_bool().unwrap() { Some(&mut lib) } else { None },
                grads: if has["grads"].as_bool().unwrap() { Some(&mut grads) } else { None },
                keep_mine: op["keepMine"].as_bool().unwrap(),
                max_mine: op["maxMine"].as_u64().unwrap() as usize,
                max_grads: op["maxGrads"].as_u64().unwrap() as usize,
            },
        );
        let r = &t["res"];
        let w = format!("take[{n}]");
        same(&items(&res.added), &r["added"], &format!("{w}.added"));
        same(&items(&res.kept), &r["kept"], &format!("{w}.kept"));
        same(&items(&res.replaced), &r["replaced"], &format!("{w}.replaced"));
        same(&items(&res.full), &r["full"], &format!("{w}.full"));
        same(
            &Value::Array(res.unusable.iter().map(|(n, y)| json!({"name": n, "why": y})).collect()),
            &r["unusable"],
            &format!("{w}.unusable"),
        );
        same(&json!(res.scale), &r["scale"], &format!("{w}.scale"));
        let after = &t["after"];
        if has["mine"].as_bool().unwrap() {
            same(&map_json(&mine, fv_json), &after["mine"], &format!("{w}.mine"));
        }
        if has["lib"].as_bool().unwrap() {
            same(&map_json(&lib, fv_json), &after["lib"], &format!("{w}.lib"));
        }
        if has["grads"].as_bool().unwrap() {
            same(&map_json(&grads, grad_json), &after["grads"], &format!("{w}.grads"));
        }
    }
}

#[test]
fn natural_order_of_names() {
    use core::cmp::Ordering::*;
    assert_eq!(locale_numeric_cmp("P2", "P10"), Less);
    assert_eq!(locale_numeric_cmp("P10", "P10B"), Less);
    assert_eq!(locale_numeric_cmp("a", "A"), Less);
    assert_eq!(locale_numeric_cmp("MYPAT", "mypat"), Greater);
    assert_eq!(locale_numeric_cmp("x", "x"), Equal);
}

#[test]
fn a_block_that_holds_itself_refuses() {
    // checkNoLoop is not exported by the JavaScript: the expected values come from reading it (a chain A→B→A refuses with the
    // root's name; a chain that ends, or a block that is not there, does not)
    use cc_cad::doc::{Block, Doc};
    use cc_cad::entity::Entity;
    let ins = |b: &str| Entity::from_value(&json!({"type": "insert", "block": b, "x": 0, "y": 0}));
    let mut d = Doc::new();
    let add = |d: &mut Doc, n: &str, to: &[&str]| {
        let p = d.blocks.get(&"A".to_string()).map(|b| b.base).unwrap_or_default();
        d.blocks.insert(n.to_string(), Block::new(n, p, to.iter().map(|t| ins(t)).collect()));
    };
    add(&mut d, "A", &["B"]);
    add(&mut d, "B", &["C", "A"]);
    add(&mut d, "C", &[]);
    add(&mut d, "D", &["C", "Missing"]);
    assert_eq!(check_no_loop(&d, "A"), Err("A".to_string()));
    assert_eq!(check_no_loop(&d, "B"), Err("B".to_string()));
    assert_eq!(check_no_loop(&d, "C"), Ok(()));
    assert_eq!(check_no_loop(&d, "D"), Ok(()));
    assert_eq!(check_no_loop(&d, "Nope"), Ok(()));
}
