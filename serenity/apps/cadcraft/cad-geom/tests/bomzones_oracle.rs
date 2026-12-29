//! bomzones.rs (bomzones/bomzones.js, CadCraft 0.17.0) against the JavaScript: `tests/data/bomzones_oracle.json` came from
//! `node bomzones_oracle.mjs <0.17.0 app dir> > data/bomzones_oracle.json`; inputs and expected results are in the JSON.
use cc_cad::js;
use cc_cad_geom::bomzones::*;
use cc_geom::P2;
use serde_json::{Map, Value, json};

fn same(a: &Value, b: &Value, path: &str) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap_or(f64::NAN), y.as_f64().unwrap_or(f64::NAN));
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
fn f(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) if s == "NaN" => Some(f64::NAN),
        Value::String(s) if s == "Infinity" => Some(f64::INFINITY),
        Value::String(s) if s == "-Infinity" => Some(f64::NEG_INFINITY),
        _ => None,
    }
}
fn item(v: &Value) -> Item {
    let attrs = v["attrs"].as_object().cloned().unwrap_or_default();
    let keys = js_order(attrs.keys().cloned().collect());
    Item {
        id: v["id"].as_u64().unwrap_or(0),
        kind: v["kind"].as_str().unwrap_or("").into(),
        name: v["name"].as_str().unwrap_or("").into(),
        layer: v["layer"].as_str().unwrap_or("").into(),
        x: f(&v["x"]).unwrap_or(f64::NAN),
        y: f(&v["y"]).unwrap_or(f64::NAN),
        attrs: keys.iter().map(|k| (k.clone(), attrs[k].as_str().unwrap_or("").to_string())).collect(),
        length: f(&v["length"]),
        area: f(&v["area"]),
    }
}
fn poly(v: &Value) -> Option<Vec<P2>> {
    v.as_array().map(|a| a.iter().map(|p| P2::new(p["x"].as_f64().unwrap_or(f64::NAN), f(&p["y"]).unwrap_or(f64::NAN))).collect())
}
fn lay(l: &Layout) -> Value {
    json!({ "lines": l.lines.iter().map(|x| json!({ "x1": x.x1, "y1": x.y1, "x2": x.x2, "y2": x.y2 })).collect::<Vec<_>>(),
        "texts": l.texts.iter().map(|t| json!({ "x": t.x, "y": t.y, "h": t.h, "s": t.s, "align": t.align })).collect::<Vec<_>>(), "width": l.width, "height": l.height })
}
fn diff(d: &Diff) -> Value {
    json!({ "added": d.added, "removed": d.removed, "changed": d.changed, "same": d.same })
}
fn nums_value(n: &[(String, i64)]) -> Value {
    Value::Object(n.iter().map(|x| (x.0.clone(), Value::from(x.1))).collect::<Map<String, Value>>())
}

#[test]
fn bomzones_against_javascript() {
    let w: Value = serde_json::from_str(include_str!("data/bomzones_oracle.json")).unwrap();
    let items: Vec<Item> = w["items"].as_array().unwrap().iter().map(item).collect();
    let zones: Vec<Option<Vec<P2>>> = w["zones"].as_array().unwrap().iter().map(poly).collect();
    for (z, c) in zones.iter().zip(w["collect"].as_array().unwrap()) {
        let got: Vec<u64> = collect(&items, z.as_deref()).iter().map(|i| i.id).collect();
        same(&json!(got), &c["ids"], "collect");
    }
    for c in w["pin"].as_array().unwrap() {
        let p = P2::new(c["p"]["x"].as_f64().unwrap_or(f64::NAN), f(&c["p"]["y"]).unwrap_or(f64::NAN));
        let p = if f(&c["p"]["x"]).is_some_and(f64::is_nan) { P2::new(f64::NAN, p.y) } else { p };
        let z = poly(&c["z"]);
        assert_eq!(point_in_zone(p, z.as_deref()), c["r"].as_bool().unwrap(), "pointInZone {c}");
    }
    for c in w["clean"].as_array().unwrap() {
        let got = clean_table(&c["raw"]).map_or(Value::Null, |t| t.to_value());
        same(&got, &c["r"], &format!("cleanTable {}", c["raw"]));
    }
    let d = w["default"].as_array().unwrap();
    let over = |v: Value| v.as_object().cloned().unwrap_or_default();
    let got = [
        default_table(&Map::new()),
        default_table(&over(json!({"id": "q", "totals": true, "group": "name"}))),
        default_table(&over(json!({"id": "!"}))),
    ];
    for (g, e) in got.iter().zip(d) {
        same(&g.as_ref().map_or(Value::Null, Table::to_value), e, "defaultTable");
    }
    for c in w["hash"].as_array().unwrap() {
        assert_eq!(hash_key(c["k"].as_str().unwrap()), c["h"].as_str().unwrap(), "hashKey {c}");
    }
    let low = |t: &str| t.to_lowercase();
    let mut built = 0;
    for c in w["build"].as_array().unwrap() {
        let li = c["li"].as_i64() == Some(1);
        let zone = zones.get(c["z"].as_u64().unwrap() as usize).cloned().flatten();
        let mut v = c["v"].as_object().cloned().unwrap_or_default();
        v.insert("id".into(), json!("b"));
        let its = collect(&items, zone.as_deref());
        let t = sync_columns(&default_table(&v).unwrap(), &its, 6);
        let fl = |x: f64| format!("{} m", js::to_fixed(x, 1));
        let fa = |x: f64| format!("{} m2", js::to_fixed(x, 0));
        let pl = |x: f64| plain(x, 2);
        let al = |t: &str| low(t);
        let labels =
            vec![("title".to_string(), "BOM".to_string()), ("objects".into(), "Objs {layer}".into()), ("varies".into(), "*".into())];
        let o = if li {
            BuildOpts { labels, fmt_length: &fl, fmt_area: &fa, attr_label: Some(&al) }
        } else {
            BuildOpts { labels: vec![], fmt_length: &pl, fmt_area: &pl, attr_label: None }
        };
        let res = build_table(&t, &its, &o);
        let what = format!("build {} {} {}", c["z"], c["v"], li);
        same(&res.to_value(), &c["res"], &what);
        let mut rows = group_rows(&its, &t);
        let rn = renumber(&mut rows, &Table { nums: res.nums.clone(), ..t.clone() });
        same(&json!({ "nums": nums_value(&rn.0), "next": rn.1 }), &c["rn"], &format!("{what} renumber"));
        let mut nums = res.nums.clone();
        nums.push(("dead".into(), 77));
        let stale = Table { nums, next: res.next, ..t.clone() };
        let res2 = build_table(&stale, &its.iter().take(20).cloned().collect::<Vec<_>>(), &o);
        same(&res2.to_value(), &c["res2"], &format!("{what} stale"));
        let meas = |s: &str, h: f64| s.encode_utf16().count() as f64 * h * 0.5 + 1.0;
        let lays: Vec<Value> = if li {
            vec![lay(&layout_table(&res, 1.0, Some(&meas))), lay(&layout_table(&res2, 3.0, None))]
        } else {
            vec![lay(&layout_table(&res, 2.5, None))]
        };
        same(&Value::Array(lays), &c["lay"], &format!("{what} layout"));
        assert_eq!(to_csv(&res), c["csv"][0].as_str().unwrap(), "{what} csv");
        same(&diff(&diff_tables(Some(&res), Some(&res2))), &c["diff"], &format!("{what} diff"));
        let d0 = [diff_tables(None, Some(&res)), diff_tables(Some(&res), Some(&res)), diff_tables(Some(&res), None)];
        same(&Value::Array(d0.iter().map(diff).collect()), &c["diff0"], &format!("{what} diff0"));
        built += 1;
    }
    assert!(built >= 20);
    for c in w["pack"].as_array().unwrap() {
        if c.get("table").is_some() {
            let t = clean_table(&c["table"]).unwrap();
            let p = pack_table(&t);
            same(&p.as_ref().map_or(Value::Null, |p| json!(p)), &c["packed"], "packTable");
            if let Some(p) = p {
                same(&unpack(&p).map_or(Value::Null, Value::Object), &c["un"], "unpack");
            }
        } else if c.get("strings").is_some() {
            let s: Vec<String> =
                c["strings"].as_array().map(|a| a.iter().map(|x| x.as_str().unwrap_or("").to_string()).collect()).unwrap_or_default();
            same(&unpack(&s).map_or(Value::Null, Value::Object), &c["un"], &format!("unpack {c}"));
        } else {
            same(&pack(&json!({ "a": "é\u{2603}" })).map_or(Value::Null, |p| json!(p)), &c["packed"], "pack");
            assert!(pack(&json!({ "a": "x".repeat(13000) })).is_none() && c["toolong"].is_null());
        }
    }
}
